"""Plan a new GitHub draft or check an existing complete draft.

This module makes no network calls or writes. Emit paths only after the entire
batch has passed packaging checks. Never emit paths for an existing release.
The default batch has five targets. Windows-only plans additionally require
the independent ZIP digest and a matching private windows.json host report.
This does not establish native test provenance or authorize publication.
"""

import argparse
import hashlib
from pathlib import Path
import sys

from scripts import hmux_verify_set as gate


def source_for_tag(source: Path, commit: str, tag: str) -> gate.Release:
    release = gate.source_release(source, commit)
    gate.require(tag == "v" + release.version, "release tag differs from the build version")
    # Peel annotated tags. A different commit may declare the very same version.
    ref = f"refs/tags/{tag}^{{commit}}"
    tagged = gate.git(source, "rev-parse", "--verify", ref).decode("ascii").strip()
    gate.require(tagged == commit, f"tag {tag} does not point to the build commit")
    return release


def remote_digests(data: bytes, tag: str, expected: set[str], *,
                   sizes: dict[str, int] | None = None) -> dict[str, str]:
    release = gate.json_object(data)
    gate.require(release.get("tagName") == tag, "unexpected GitHub Release tag")
    gate.require(release.get("isDraft") is True and release.get("isPrerelease") is False,
                 "expected an unpublished GitHub draft with explicit release status")
    assets = release.get("assets")
    gate.require(isinstance(assets, list), "missing GitHub asset list")
    result = {}
    for asset in assets:
        name = asset.get("name") if isinstance(asset, dict) else None
        gate.require(isinstance(name, str) and name in expected, f"unexpected GitHub asset: {name!r}")
        gate.require(name not in result, f"duplicate GitHub asset: {name}")
        gate.require(asset.get("state") == "uploaded" and type(asset.get("size")) is int and asset["size"] > 0,
                     f"incomplete GitHub asset: {name}")
        if sizes is not None:
            gate.require(asset["size"] == sizes[name], f"GitHub asset size mismatch: {name}")
        digest = asset.get("digest")
        gate.require(isinstance(digest, str) and digest.startswith("sha256:")
                     and gate.SHA256.fullmatch(digest[7:]), f"missing GitHub SHA-256 for {name}")
        result[name] = digest[7:]
    return result


def checksum_digests(name: str, digest: str) -> set[str]:
    # The existing sidecar must contain the original archive digest and exact
    # filename. Both the Windows and Unix line endings are supported.
    return {hashlib.sha256(line).hexdigest() for line in gate.checksum_lines(name, digest)}


def plan_uploads(source: Path, commit: str, tag: str, dist: Path, existing: bytes | None, *,
                 windows_only_sha256: str | None = None) -> list[Path]:
    release = source_for_tag(source, commit, tag)
    if windows_only_sha256 is not None:
        errors = gate.verify_set(commit, dist, source, windows_only_sha256=windows_only_sha256)
        gate.require(not errors, "Windows verification failed: " + ", ".join(errors))
        name, = gate.archive_names(release.version, "windows")
        pair = [dist / name, dist / (name + ".sha256")]
        if existing is None:
            return pair
        # This path must preserve the exact native pair, including line endings.
        local = {name: windows_only_sha256, pair[1].name: gate.conpty.sha256_file(pair[1])}
        sizes = {path.name: path.stat().st_size for path in pair}
        gate.require(remote_digests(existing, tag, set(local), sizes=sizes) == local,
                     "existing draft differs from the verified Windows pair")
        return []

    archives = [name for platform in gate.TARGETS
                for name in gate.archive_names(release.version, platform)]
    expected = {asset for name in archives for asset in (name, name + ".sha256")}
    gate.require(gate.safe_entry(dist, directory=True), "unsafe build directory")
    difference = expected ^ {p.name for p in dist.iterdir()}
    gate.require(not difference, f"missing or unexpected release files: {sorted(difference)}")
    remote = {} if existing is None else remote_digests(existing, tag, expected)
    pending = []
    for name in archives:
        checksum = name + ".sha256"
        archive, sidecar = dist / name, dist / checksum
        gate.require(gate.safe_entry(archive), f"unsafe release archive: {name}")
        local = gate.conpty.sha256_file(archive)
        gate.require(gate.read_checksum(sidecar, name) == local, f"local checksum mismatch: {name}")
        if name.endswith(".zip"):
            gate.check_windows(archive, release.metadata)
        else:
            gate.check_unix(archive)

        # A valid, completed pair may come from an earlier build. Check the
        # original pair against itself and the Windows pin, not the new ZIP.
        effective = remote.get(name, local)
        if name.endswith(".zip"):
            gate.check_published_windows_digest(source, release, effective)
        if checksum in remote:
            gate.require(remote[checksum] in checksum_digests(name, effective),
                         f"GitHub checksum does not match {name}: {checksum}")
        if name not in remote:
            pending.append(archive)
        if checksum not in remote:
            gate.require(effective == local, f"need the original build to repair {name}")
            pending.append(sidecar)
    gate.require(existing is None or not pending,
                 "incomplete GitHub draft: existing releases are read-only")
    return pending


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--commit", required=True)
    parser.add_argument("--tag", required=True)
    parser.add_argument("--dist", type=Path, required=True)
    parser.add_argument("--existing", type=Path, help="gh release view --json tagName,isDraft,isPrerelease,assets")
    gate.add_windows_only_argument(parser)
    args = parser.parse_args()
    try:
        pending = plan_uploads(gate.ROOT, args.commit, args.tag, args.dist,
                               args.existing.read_bytes() if args.existing else None,
                               windows_only_sha256=args.windows_only_sha256)
    except (ValueError, OSError, KeyError, TypeError, RuntimeError) as error:
        print(f"Release upload stopped: {error}", file=sys.stderr)
        return 1
    # Bash mapfile strips LF only, including when run by Git Bash on Windows.
    sys.stdout.buffer.write("".join(f"{path.as_posix()}\n" for path in pending).encode("utf-8"))
    return 0


if __name__ == "__main__":
    sys.exit(main())
