#!/usr/bin/env python3
"""Mirror release assets byte-for-byte from GitHub Releases to CNB Releases.

Usage examples:
    python3 scripts/sync_release_github_to_cnb.py --tag v0.10.7 --verify-only
    python3 scripts/sync_release_github_to_cnb.py --tag v0.10.7 --dry-run
    python3 scripts/sync_release_github_to_cnb.py --tag v0.10.8 --create-missing-release

Credentials are resolved in memory from GITHUB_TOKEN / CNB_TOKEN environment
variables first, falling back to `git credential fill` for github.com and
cnb.cool. Tokens are never logged or written to disk.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import pathlib
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request
from dataclasses import dataclass
from typing import Dict, Iterable, List, Optional, Tuple


DEFAULT_GITHUB_REPO = "borisxxz/herdr"
DEFAULT_CNB_REPO = "boris007/herdr"
USER_AGENT = "herdr-hmux-release-sync"


@dataclass(frozen=True)
class SyncPlan:
    to_upload: List[str]
    already_synced: List[str]
    size_conflicts: List[Tuple[str, int, int]]


def parse_git_credential_output(stdout: str) -> Optional[str]:
    for line in stdout.splitlines():
        if line.startswith("password="):
            value = line.split("=", 1)[1].strip()
            if value:
                return value
    return None


def resolve_token(env_name: str, host: str, *, required: bool = True) -> Optional[str]:
    from_env = os.environ.get(env_name, "").strip()
    if from_env:
        return from_env
    try:
        proc = subprocess.run(
            ["git", "credential", "fill"],
            input=f"protocol=https\nhost={host}\n\n",
            text=True,
            capture_output=True,
            check=True,
        )
    except (FileNotFoundError, subprocess.CalledProcessError):
        if required:
            raise RuntimeError(
                f"missing credential for {host}: set {env_name} or configure git credential helper"
            )
        return None
    token = parse_git_credential_output(proc.stdout)
    if not token and required:
        raise RuntimeError(
            f"empty credential for {host}: set {env_name} or configure git credential helper"
        )
    return token


def parse_sha256_text(text: str) -> str:
    tokens = text.strip().split()
    if not tokens:
        raise ValueError("empty .sha256 file")
    digest = tokens[0].lower()
    if len(digest) != 64 or any(ch not in "0123456789abcdef" for ch in digest):
        raise ValueError(f"invalid SHA-256 digest: {digest!r}")
    return digest


def plan_asset_sync(
    gh_assets: Dict[str, int],
    cnb_assets: Dict[str, int],
) -> SyncPlan:
    to_upload: List[str] = []
    already_synced: List[str] = []
    size_conflicts: List[Tuple[str, int, int]] = []
    for name in sorted(gh_assets):
        gh_size = gh_assets[name]
        if name not in cnb_assets:
            to_upload.append(name)
        elif cnb_assets[name] == gh_size:
            already_synced.append(name)
        else:
            size_conflicts.append((name, gh_size, cnb_assets[name]))
    return SyncPlan(
        to_upload=to_upload,
        already_synced=already_synced,
        size_conflicts=size_conflicts,
    )


def release_digests(assets: Iterable[dict], *, github: bool) -> Dict[str, str]:
    """Require unambiguous provider checksums before skipping equal-size assets."""
    digests: Dict[str, str] = {}
    for asset in assets:
        name = asset["name"]
        if not name or pathlib.PureWindowsPath(name).name != name or name in (".", ".."):
            raise ValueError(f"invalid release filename: {name!r}")
        if name in digests:
            raise ValueError(f"duplicate release filename: {name}")
        if github:
            algorithm, _, value = (asset.get("digest") or "").partition(":")
        else:
            algorithm, value = asset.get("hash_algo") or "", asset.get("hash_value") or ""
        if algorithm.lower() != "sha256" or len(value) != 64:
            raise ValueError(f"missing SHA-256 metadata for {name}")
        digests[name] = parse_sha256_text(value)
    return digests


def verify_common_assets(expected: Dict[str, str], assets: Iterable[dict]) -> None:
    actual = release_digests(assets, github=False)
    for name, digest in actual.items():
        if name not in expected:
            raise ValueError(f"unexpected asset on CNB: {name}")
        if expected[name] != digest:
            raise ValueError(f"SHA-256 conflict for {name}: existing CNB asset left untouched")


def companion(name: str) -> str:
    return name.removesuffix(".sha256") if name.endswith(".sha256") else name + ".sha256"


def verify_downloaded_sha256_pairs(
    directory: pathlib.Path,
    filenames: Iterable[str],
) -> Dict[str, str]:
    """Validate every `<file>` against its companion `<file>.sha256` if present."""
    names = set(filenames)
    verified: Dict[str, str] = {}
    for sha_name in sorted(n for n in names if n.endswith(".sha256")):
        target_name = sha_name[: -len(".sha256")]
        if target_name not in names:
            continue
        expected = parse_sha256_text((directory / sha_name).read_text(encoding="ascii"))
        actual = hashlib.sha256((directory / target_name).read_bytes()).hexdigest()
        if actual != expected:
            raise ValueError(
                f"SHA-256 mismatch for {target_name}: actual={actual} expected={expected}"
            )
        verified[target_name] = actual
    return verified


def _urlopen_with_retry(
    request: urllib.request.Request,
    *,
    timeout: int = 30,
    retries: int = 4,
) -> Tuple[int, bytes]:
    last_err: Optional[Exception] = None
    for attempt in range(retries):
        try:
            with urllib.request.urlopen(request, timeout=timeout) as resp:
                return resp.status, resp.read()
        except urllib.error.HTTPError as err:
            if err.code in (429, 500, 502, 503, 504) and attempt + 1 < retries:
                time.sleep(2 * (attempt + 1))
                last_err = err
                continue
            raise
        except Exception as err:  # noqa: BLE001 - network / TLS handshake timeouts
            last_err = err
            if attempt + 1 < retries:
                time.sleep(2 * (attempt + 1))
                continue
            raise
    assert last_err is not None
    raise last_err


def _get_json(url: str, headers: Dict[str, str]) -> dict:
    _, body = _urlopen_with_retry(urllib.request.Request(url, headers=headers), timeout=30)
    return json.loads(body.decode("utf-8"))


def _github_headers(token: Optional[str]) -> Dict[str, str]:
    headers = {
        "Accept": "application/vnd.github+json",
        "User-Agent": USER_AGENT,
    }
    if token:
        headers["Authorization"] = f"Bearer {token}"
    return headers


def _cnb_headers(token: Optional[str]) -> Dict[str, str]:
    headers = {
        "Accept": "application/json",
        "User-Agent": USER_AGENT,
    }
    if token:
        headers["Authorization"] = f"Bearer {token}"
    return headers


def fetch_github_release(repo: str, tag: str, token: Optional[str]) -> dict:
    url = f"https://api.github.com/repos/{repo}/releases/tags/{tag}"
    return _get_json(url, _github_headers(token))


def fetch_cnb_release(repo: str, tag: str, token: Optional[str]) -> Optional[dict]:
    url = f"https://api.cnb.cool/{repo}/-/releases/tags/{tag}"
    try:
        return _get_json(url, _cnb_headers(token))
    except urllib.error.HTTPError as err:
        if err.code == 404:
            return None
        raise


def create_cnb_release(repo: str, gh_release: dict, token: str) -> dict:
    payload = json.dumps(
        {
            "tag_name": gh_release["tag_name"],
            "name": gh_release.get("name") or gh_release["tag_name"],
            "body": gh_release.get("body") or "",
            "draft": bool(gh_release.get("draft", False)),
            "prerelease": bool(gh_release.get("prerelease", False)),
            "make_latest": "true",
        }
    ).encode("utf-8")
    req = urllib.request.Request(
        f"https://api.cnb.cool/{repo}/-/releases",
        data=payload,
        headers={**_cnb_headers(token), "Content-Type": "application/json"},
        method="POST",
    )
    _, body = _urlopen_with_retry(req, timeout=30)
    return json.loads(body.decode("utf-8"))


def download_file(url: str, dest: pathlib.Path, *, headers: Optional[Dict[str, str]] = None) -> int:
    req = urllib.request.Request(url, headers=headers or {"User-Agent": USER_AGENT})
    _, data = _urlopen_with_retry(req, timeout=180)
    dest.write_bytes(data)
    return len(data)


def upload_asset_to_cnb(
    repo: str,
    release_id: str,
    file_path: pathlib.Path,
    token: str,
) -> None:
    data = file_path.read_bytes()
    req_body = json.dumps(
        {"asset_name": file_path.name, "size": len(data), "overwrite": False}
    ).encode("utf-8")
    url_req = urllib.request.Request(
        f"https://api.cnb.cool/{repo}/-/releases/{release_id}/asset-upload-url",
        data=req_body,
        headers={**_cnb_headers(token), "Content-Type": "application/json"},
        method="POST",
    )
    _, info_raw = _urlopen_with_retry(url_req, timeout=30)
    info = json.loads(info_raw.decode("utf-8"))

    put_req = urllib.request.Request(
        info["upload_url"],
        data=data,
        headers={
            "Content-Type": "application/octet-stream",
            "Content-Length": str(len(data)),
        },
        method="PUT",
    )
    status, _ = _urlopen_with_retry(put_req, timeout=240)
    if status not in (200, 201, 204):
        raise RuntimeError(f"unexpected CNB object storage PUT status {status} for {file_path.name}")

    confirm_req = urllib.request.Request(
        info["verify_url"],
        data=b"",
        headers=_cnb_headers(token),
        method="POST",
    )
    confirm_status, _ = _urlopen_with_retry(confirm_req, timeout=30)
    if confirm_status not in (200, 201, 204):
        raise RuntimeError(f"CNB asset confirm failed ({confirm_status}) for {file_path.name}")


def verify_sha256_parity_anonymously(
    gh_repo: str,
    cnb_repo: str,
    tag: str,
    digests: Dict[str, str],
) -> None:
    for name in sorted(n for n in digests if n.endswith(".sha256")):
        gh_url = f"https://github.com/{gh_repo}/releases/download/{tag}/{name}"
        cnb_url = f"https://cnb.cool/{cnb_repo}/-/releases/download/{tag}/{name}"
        _, gh_bytes = _urlopen_with_retry(
            urllib.request.Request(gh_url, headers={"User-Agent": "curl/8.0"}),
            timeout=60,
        )
        _, cnb_bytes = _urlopen_with_retry(
            urllib.request.Request(cnb_url, headers={"User-Agent": "curl/8.0"}),
            timeout=60,
        )
        if gh_bytes != cnb_bytes:
            raise RuntimeError(f"anonymous .sha256 mismatch between GitHub and CNB for {name}")
        digest = parse_sha256_text(gh_bytes.decode("ascii"))
        if hashlib.sha256(gh_bytes).hexdigest() != digests[name]:
            raise RuntimeError(f"checksum file differs from release metadata: {name}")
        if digest != digests[name.removesuffix(".sha256")]:
            raise RuntimeError(f"checksum does not match the published archive: {name}")
        print(f"  OK .sha256 (GH == CNB): {name} ({digest[:16]}...)")


def main(argv: Optional[List[str]] = None) -> int:
    parser = argparse.ArgumentParser(
        description="Sync release assets byte-for-byte from GitHub Releases to CNB Releases."
    )
    parser.add_argument("--tag", required=True, help="Release tag name, e.g. v0.10.7")
    parser.add_argument(
        "--github-repo", default=DEFAULT_GITHUB_REPO, help="GitHub owner/repo"
    )
    parser.add_argument("--cnb-repo", default=DEFAULT_CNB_REPO, help="CNB group/repo")
    parser.add_argument(
        "--create-missing-release",
        action="store_true",
        help="Create the CNB Release from GitHub metadata if it does not exist yet",
    )
    parser.add_argument(
        "--dry-run",
        action="store_true",
        help="Inspect asset diff without downloading or uploading anything",
    )
    parser.add_argument(
        "--verify-only",
        action="store_true",
        help="Verify asset names, sizes, provider SHA-256 digests, and published checksum files",
    )
    args = parser.parse_args(argv)

    needs_write = not (args.dry_run or args.verify_only)
    gh_token = resolve_token("GITHUB_TOKEN", "github.com", required=False)
    cnb_token = resolve_token("CNB_TOKEN", "cnb.cool", required=needs_write)

    gh_rel = fetch_github_release(args.github_repo, args.tag, gh_token)
    gh_digests = release_digests(gh_rel.get("assets") or [], github=True)
    if not gh_digests:
        raise ValueError("empty GitHub release, refusing to sync")
    for name in gh_digests:
        partner = companion(name)
        if partner not in gh_digests:
            raise ValueError(f"missing release asset or checksum: {partner}")
    cnb_rel = fetch_cnb_release(args.cnb_repo, args.tag, cnb_token)

    if cnb_rel is None:
        if args.verify_only:
            print(f"ERROR: CNB release {args.tag} does not exist", file=sys.stderr)
            return 1
        if args.dry_run:
            print(f"DRY-RUN: CNB release {args.tag} does not exist yet")
            cnb_assets: Dict[str, int] = {}
        elif args.create_missing_release:
            # Verify every source download before making a new release visible.
            cnb_assets = {}
        else:
            print(
                f"ERROR: CNB release {args.tag} does not exist (pass --create-missing-release to create it)",
                file=sys.stderr,
            )
            return 1
    else:
        cnb_assets = {a["name"]: int(a["size"]) for a in cnb_rel.get("assets") or []}

    gh_assets_by_name = {a["name"]: a for a in gh_rel.get("assets", [])}
    gh_sizes = {name: int(asset["size"]) for name, asset in gh_assets_by_name.items()}
    plan = plan_asset_sync(gh_sizes, cnb_assets)

    if cnb_rel is not None:
        verify_common_assets(gh_digests, cnb_rel.get("assets") or [])
    print(
        f"Release {args.tag}: GitHub={len(gh_sizes)} assets, CNB={len(cnb_assets)} assets, "
        f"synced={len(plan.already_synced)}, missing={len(plan.to_upload)}, conflicts={len(plan.size_conflicts)}"
    )

    if plan.size_conflicts:
        for name, gh_sz, cnb_sz in plan.size_conflicts:
            print(
                f"ERROR: size conflict for {name}: GitHub={gh_sz} bytes, CNB={cnb_sz} bytes",
                file=sys.stderr,
            )
        return 1

    if args.verify_only:
        if plan.to_upload:
            print(f"ERROR: missing on CNB: {', '.join(plan.to_upload)}", file=sys.stderr)
            return 1
        verify_sha256_parity_anonymously(
            args.github_repo, args.cnb_repo, args.tag, gh_digests
        )
        print(f"VERIFIED: {args.tag} matches across GitHub and CNB ({len(gh_sizes)} assets).")
        return 0

    if args.dry_run:
        for name in plan.already_synced:
            print(f"  SKIP (matched): {name} ({gh_sizes[name]} bytes)")
        for name in plan.to_upload:
            print(f"  WOULD UPLOAD:   {name} ({gh_sizes[name]} bytes)")
        return 0

    if not plan.to_upload:
        verify_sha256_parity_anonymously(args.github_repo, args.cnb_repo, args.tag, gh_digests)
        print(f"Nothing to upload: all {len(gh_sizes)} assets already exist on CNB with matching SHA-256.")
        return 0

    assert cnb_token is not None

    with tempfile.TemporaryDirectory(prefix="herdr-sync-") as tmp:
        tmp_dir = pathlib.Path(tmp)
        to_download = set(plan.to_upload)
        to_download.update(companion(name) for name in plan.to_upload)

        for name in sorted(to_download):
            url = gh_assets_by_name[name]["browser_download_url"]
            size = download_file(url, tmp_dir / name)
            if size != gh_sizes[name]:
                raise RuntimeError(
                    f"downloaded size mismatch for {name}: got {size}, expected {gh_sizes[name]}"
                )
            if hashlib.sha256((tmp_dir / name).read_bytes()).hexdigest() != gh_digests[name]:
                raise RuntimeError(f"downloaded SHA-256 differs from GitHub metadata: {name}")
            print(f"  Downloaded: {name} ({size} bytes)")

        verified = verify_downloaded_sha256_pairs(tmp_dir, to_download)
        for name, digest in verified.items():
            print(f"  Verified SHA-256: {name} == {digest}")

        if cnb_rel is None:
            cnb_rel = create_cnb_release(args.cnb_repo, gh_rel, cnb_token)
            print(f"Created CNB release {args.tag} (id={cnb_rel['id']})")
        cnb_release_id = str(cnb_rel["id"])
        for name in plan.to_upload:
            upload_asset_to_cnb(args.cnb_repo, cnb_release_id, tmp_dir / name, cnb_token)
            print(f"  Uploaded to CNB: {name} ({gh_sizes[name]} bytes)")

    cnb_after = fetch_cnb_release(args.cnb_repo, args.tag, cnb_token)
    assert cnb_after is not None
    verify_common_assets(gh_digests, cnb_after.get("assets") or [])
    after_sizes = {a["name"]: int(a["size"]) for a in cnb_after.get("assets") or []}
    after_plan = plan_asset_sync(gh_sizes, after_sizes)
    if after_plan.to_upload or after_plan.size_conflicts:
        raise RuntimeError(f"post-upload verification failed: {after_plan}")
    verify_sha256_parity_anonymously(
        args.github_repo, args.cnb_repo, args.tag, gh_digests
    )
    print(f"DONE: synced {len(plan.to_upload)} assets; GitHub and CNB now match ({len(gh_sizes)} assets).")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
