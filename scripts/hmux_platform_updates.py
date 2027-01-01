"""Prepare an offline review copy of the fork feed. Never publish it or move the legacy pointer."""

import argparse
from copy import deepcopy
import json
from pathlib import Path
import re
import subprocess
import sys

from scripts import hmux_verify_set as verify
from scripts.sync_release_github_to_cnb import DEFAULT_CNB_REPO, DEFAULT_GITHUB_REPO

WINDOWS = verify.WINDOWS
FORMATS = {suffix.split(".", 1)[0]: suffix.split(".", 1)[1]
           for group in verify.TARGETS.values() for suffix in group}


def version_tuple(version):
    if not isinstance(version, str) or not re.fullmatch(r"(?:0|[1-9][0-9]{0,9})(?:\.(?:0|[1-9][0-9]{0,9})){2}", version):
        raise ValueError("expected a stable x.y.z version")
    parts = tuple(map(int, version.split(".")))
    verify.require(max(parts) <= 0xFFFFFFFF, "version number out of range")
    return parts


def urls(key, version):
    filename = f"herdr-v{version}-{key}.{FORMATS[key]}"
    return {
        "url": f"https://cnb.cool/{DEFAULT_CNB_REPO}/-/releases/download/v{version}/{filename}",
        "fallback_url": f"https://github.com/{DEFAULT_GITHUB_REPO}/releases/download/v{version}/{filename}",
    }


def validate(feed):
    """Validate every published target, including those not used by this CI host."""
    verify.require(isinstance(feed, dict), "invalid release feed")
    releases = feed.get("releases", {})
    verify.require(isinstance(releases, dict), "invalid release index")
    updates = feed.get("platform_updates", {})
    verify.require(isinstance(updates, dict), "invalid platform_updates")
    for key, entry in updates.items():
        verify.require(key in FORMATS and isinstance(entry, dict), f"invalid platform {key}")
        version = entry.get("version")
        version_tuple(version)
        verify.require(entry.get("format") == FORMATS[key], f"wrong package format for {key}")
        for field, url in urls(key, version).items():
            verify.require(entry.get(field) == url, f"wrong {field} for {key} v{version}")
        for field in ("protocol", "endpoint_generation"):
            n = entry.get(field)
            verify.require(type(n) is int and 0 < n <= 0xFFFFFFFF, f"invalid {field} for {key}")
        notes, digest = entry.get("notes"), entry.get("sha256")
        verify.require(isinstance(notes, str) and notes.strip(), f"missing notes for {key}")
        verify.require(isinstance(digest, str) and verify.SHA256.fullmatch(digest),
                       f"invalid SHA-256 for {key}")
        if key == WINDOWS:
            # The SSH client still looks up its exact version in the legacy index.
            record = feed if version == feed.get("version") else releases.get(version)
            verify.require(verify.windows_digest(record) == digest, "Windows release index digest mismatch")
            asset = record.get("assets", {}).get(WINDOWS)
            verify.require(isinstance(asset, dict) and asset.get("sha256", digest) == digest and
                           all(asset.get(k) == url for k, url in urls(key, version).items()),
                           "Windows release index URLs or inline digest mismatch")


def project(feed, version, notes, protocol, generation, packages):
    """Only change selected records. Keep previously published pins immutable."""
    validate(feed)
    version_tuple(version)
    verify.require(isinstance(notes, str) and notes.strip(), "missing release notes")
    verify.require(packages and set(packages) <= FORMATS.keys(), "invalid package selection")
    proposed = deepcopy(feed)
    updates = proposed.setdefault("platform_updates", {})
    for key, digest in packages.items():
        prior = updates.get(key)
        if prior:
            verify.require(version_tuple(version) >= version_tuple(prior["version"]),
                           f"refusing to roll back {key}")
            verify.require(version != prior["version"] or digest == prior["sha256"],
                           f"conflicting digest for {key} v{version}")
        paths = urls(key, version)
        updates[key] = dict(version=version, notes=notes.strip(), protocol=protocol,
                            endpoint_generation=generation, format=FORMATS[key], sha256=digest, **paths)
        if key == WINDOWS and version != feed["version"]:
            proposed.setdefault("releases", {}).setdefault(version, {
                "assets": {WINDOWS: paths}, "sha256": {WINDOWS: digest},
                "protocol": protocol, "endpoint_generation": generation, "notes": notes.strip(),
            })
    validate(proposed)
    return proposed


def prepare(repo, commit, dist, notes, targets, windows_only_sha256=None):
    release = verify.source_release(repo, commit)
    version_tuple(release.version)
    errors = verify.verify_set(commit, dist, repo, windows_only_sha256=windows_only_sha256)
    if errors:
        raise ValueError("\n".join(errors))

    def constant(path, name):
        text = verify.git(repo, "show", f"{commit}:src/protocol/{path}.rs").decode().replace("\r\n", "\n")
        match = re.findall(rf"^pub const {name}: u32 = ([0-9]+);$", text, re.MULTILINE)
        verify.require(len(match) == 1, f"cannot read {name} at build commit")
        return int(match[0])

    selected = targets or ([WINDOWS] if windows_only_sha256 else FORMATS)
    verify.require(not windows_only_sha256 or set(selected) == {WINDOWS}, "Windows-only target mismatch")
    payload = verify.git(repo, "show", "HEAD:latest.json")
    verify.require((repo / "latest.json").read_bytes() == payload, "uncommitted update feed")
    packages = {}
    for key in selected:
        name = f"herdr-v{release.version}-{key}.{FORMATS[key]}"
        digest = verify.read_checksum(dist / (name + ".sha256"), name)
        verify.require(verify.conpty.sha256_file(dist / name) == digest, f"changed archive {name}")
        if key == WINDOWS:
            verify.check_published_windows_digest(repo, release, digest)
        packages[key] = digest
    return project(verify.json_object(payload), release.version, notes,
                   constant("wire", "PROTOCOL_VERSION"),
                   constant("endpoint", "ENDPOINT_PROTOCOL_GENERATION"), packages)


def main():
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--commit", required=True)
    parser.add_argument("--dist", required=True, type=Path)
    parser.add_argument("--notes", required=True, type=Path, help="plain UTF-8 release notes")
    parser.add_argument("--target", choices=sorted(FORMATS), action="append",
                        help="only advance this target, repeatable. Default: all verified targets")
    verify.add_windows_only_argument(parser)
    args = parser.parse_args()
    try:
        doc = prepare(verify.ROOT, args.commit, args.dist, args.notes.read_text(encoding="utf-8"),
                      args.target, args.windows_only_sha256)
    except (OSError, ValueError, subprocess.SubprocessError) as exc:
        parser.error(str(exc))
    sys.stdout.buffer.write((json.dumps(doc, indent=2, ensure_ascii=False) + "\n").encode("utf-8"))


if __name__ == "__main__":
    main()
