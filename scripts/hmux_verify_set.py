"""Check a full hmux distribution or an explicitly pinned Windows-only batch.

This is an offline consistency check. It never executes artifacts and cannot
authenticate a report or establish which source produced an unpinned binary.
"""

from __future__ import annotations

import argparse
from dataclasses import dataclass
import gzip
import json
import os
from pathlib import Path
import re
import shutil
import stat
import struct
import subprocess
import sys
import tarfile
import tempfile
import tomllib
import zipfile
import zlib

from scripts import package_windows_conpty as conpty

ROOT = Path(__file__).resolve().parents[1]
CHECKS = (
    "fmt", "metadata", "clippy_gui", "clippy_cli", "build_cli", "build_gui",
    "smoke", "cli_language", "unit",
)
TARGETS = {
    "linux": ("linux-x86_64.tar.gz", "linux-x86_64-cli-musl.tar.gz"),
    "macos": ("macos-aarch64.tar.gz", "macos-x86_64.tar.gz"),
    "windows": ("windows-x86_64.zip",),
}
WINDOWS = "windows-x86_64"
SHA256 = re.compile(r"[0-9a-f]{64}")
MAX_BINARY = 512 * 1024 * 1024
MAX_METADATA = 1024 * 1024


def archive_names(version: str, platform: str) -> tuple[str, ...]:
    return tuple(f"herdr-v{version}-{suffix}" for suffix in TARGETS[platform])


def expected_binary_checks(version: str, platform: str, host_arch: str) -> dict[str, str]:
    """Do not accept cross-target inspection as native execution."""
    names = archive_names(version, platform)
    if platform == "windows":
        return {names[0]: "native version, ConPTY and isolated smoke"}
    modes = dict.fromkeys(names, "native version and linkage")
    if platform == "macos":
        arm, intel = names
        modes[intel if host_arch == "arm64" else arm] = "cross-compiled, architecture and linkage only"
    return modes


def require(condition: bool, message: str) -> None:
    if not condition:
        raise ValueError(message)


def add_windows_only_argument(parser: argparse.ArgumentParser) -> None:
    def digest(value: str) -> str:
        if not SHA256.fullmatch(value):
            raise argparse.ArgumentTypeError("expected 64 lowercase hex characters")
        return value

    parser.add_argument(
        "--windows-only-sha256", metavar="SHA256", type=digest,
        help="select only Windows x64 and require the independently recorded ZIP digest",
    )


def release_platforms(windows_only_sha256: str | None) -> tuple[str, ...]:
    if windows_only_sha256 is None:
        return tuple(TARGETS)
    require(isinstance(windows_only_sha256, str) and SHA256.fullmatch(windows_only_sha256),
            "invalid Windows SHA-256")
    return ("windows",)


def json_object(data: bytes) -> dict:
    def unique(pairs):
        result = {}
        for key, value in pairs:
            require(key not in result, f"duplicate JSON key {key!r}")
            result[key] = value
        return result

    result = json.loads(data.decode("utf-8"), object_pairs_hook=unique)
    require(isinstance(result, dict), "expected a JSON object")
    return result


def git(source: Path, *args: str) -> bytes:
    # Never let ambient index/worktree settings or replacement refs redirect
    # the source, and never fetch missing objects from a partial clone.
    env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
    env.update(GIT_NO_LAZY_FETCH="1", GIT_ALLOW_PROTOCOL="", GIT_TERMINAL_PROMPT="0")
    result = subprocess.run(
        ["git", "--no-pager", "--no-replace-objects", "-C", str(source), *args],
        env=env, stdin=subprocess.DEVNULL, capture_output=True, timeout=30,
    )
    if result.returncode and b"dubious ownership" in result.stderr.lower():
        raise ValueError("Git rejected repository ownership; use --source with a clone owned "
                         "by the current account (for WSL, clone in its Linux home directory)")
    require(result.returncode == 0, f"local Git lookup failed: {args[-1]}")
    return result.stdout


@dataclass(frozen=True)
class Release:
    version: str
    metadata: dict
    windows_pin: str | None
    old_pin: str | None


def windows_digest(entry: dict) -> str | None:
    require(isinstance(entry, dict), "invalid latest.json release")
    pins = entry.get("sha256", {})
    require(isinstance(pins, dict), "invalid latest.json sha256")
    assets = entry.get("assets", {})
    require(isinstance(assets, dict), "invalid latest.json assets")
    if WINDOWS not in pins:
        require(WINDOWS not in assets, "missing Windows pin for an existing download")
        return None
    pin = pins[WINDOWS]
    require(isinstance(pin, str) and SHA256.fullmatch(pin), "invalid Windows pin")
    return pin


def source_release(source: Path, commit: str) -> Release:
    require(re.fullmatch(r"[0-9a-f]{40}", commit) is not None, "expected a full 40-hex commit SHA")
    root = git(source, "rev-parse", "--show-toplevel").decode("utf-8").rstrip("\r\n")
    require(Path(root).samefile(source), "--source must be the repository root")
    resolved = git(source, "rev-parse", "--verify", f"{commit}^{{commit}}").decode().strip()
    require(resolved == commit, "expected a commit object, not a tag or a tree")

    def show(name: str) -> bytes:
        return git(source, "show", "--no-textconv", "--no-ext-diff", f"{commit}:{name}")

    package = tomllib.loads(show("Cargo.toml").decode("utf-8"))["package"]
    require(
        package.get("name") == "herdr" and package.get("repository") == "https://github.com/borisxxz/herdr",
        "unexpected Cargo package or repository",
    )
    version = package["version"]
    require(
        isinstance(version, str) and re.fullmatch(r"\d+\.\d+\.\d+(?:[+-][0-9A-Za-z.+-]+)?", version, re.ASCII),
        "invalid package version",
    )
    manifest = json_object(show("latest.json"))
    stable = manifest["version"]
    require(isinstance(stable, str) and stable, "invalid latest.json version")
    releases = manifest.get("releases", {})
    require(isinstance(releases, dict), "invalid latest.json releases")
    current = windows_digest(releases.get(version, {}))
    top = windows_digest(manifest)
    if version == stable:
        require(not (current and top and current != top), "conflicting Windows pins for this version")
        current, top = current or top, None
    metadata = json_object(show("packaging/windows/conpty.json"))
    require(type(metadata["schema_version"]) is int and metadata["schema_version"] == 1,
            "invalid ConPTY schema")
    require(metadata["package"]["id"] == "Microsoft.Windows.Console.ConPTY", "unexpected ConPTY package")
    return Release(version, metadata, current, top)


def check_published_windows_digest(source: Path, release: Release, digest: str) -> None:
    """For uploads and mirrors, honor pins recorded after a historical tag too."""
    feed = json_object(git(source, "show", "--no-textconv", "--no-ext-diff", "HEAD:latest.json"))
    releases = feed.get("releases", {})
    require(isinstance(releases, dict), "invalid latest.json releases")
    pins = [release.windows_pin, windows_digest(releases.get(release.version, {}))]
    if feed["version"] == release.version:
        pins.append(windows_digest(feed))
    require(digest != release.old_pin and all(pin is None or pin == digest for pin in pins),
            f"Windows pin mismatch for v{release.version}")


def checksum_lines(name: str, digest: str) -> tuple[bytes, bytes]:
    line = f"{digest}  {name}".encode("ascii")
    return line + b"\n", line + b"\r\n"


def check_elf(header: bytes, size: int, musl: bool, *,
              stream: gzip.GzipFile | None = None, payload_start: int = 0) -> None:
    require(len(header) >= 64 and header[:7] == b"\x7fELF\x02\x01\x01", "expected a little-endian ELF64")
    kind, machine, version = struct.unpack_from("<HHI", header, 16)
    require(machine == 62 and kind in (2, 3) and version == 1, "expected an x86_64 ELF executable")
    entry, offset = struct.unpack_from("<QQ", header, 24)
    stride, count = struct.unpack_from("<HH", header, 54)
    require(offset >= 64 and stride == 56 and count > 0 and offset + stride * count <= min(size, len(header)),
            "invalid ELF program header table")
    loaders = []
    entry_mapped = False
    dynamic = None
    for i in range(count):
        kind, flags, start, address, _, length, memory, _ = struct.unpack_from("<II6Q", header, offset + stride * i)
        require(start + length <= size, "ELF segment outside executable")
        if kind == 1:  # PT_LOAD. Entry is a virtual address, not a file offset.
            require(length <= memory, "ELF load segment exceeds its memory mapping")
            if flags & 1 and address <= entry < address + length:  # PF_X, excluding zero-filled memory
                entry_mapped = True
        elif kind == 2 and musl:  # PT_DYNAMIC
            require(dynamic is None and 0 < length <= MAX_METADATA and length % 16 == 0,
                    "invalid ELF dynamic table")
            dynamic = start, length
        elif kind == 3:  # PT_INTERP
            require(start + length <= len(header), "invalid ELF interpreter")
            loaders.append(header[start:start + length])
    require(entry and entry_mapped, "ELF entry point is outside executable file data")
    if musl:
        require(not loaders, "static musl target has an ELF interpreter")
        # Rust static PIE uses PT_DYNAMIC for relocations. Its table can be
        # well beyond the initial header buffer, so read just that range.
        if dynamic is not None:
            start, length = dynamic
            if start + length <= len(header):
                table = header[start:start + length]
            else:
                if stream is None:
                    raise ValueError("missing ELF dynamic table")
                stream.seek(payload_start + start)
                table = stream.read(length)
                require(len(table) == length, "truncated ELF dynamic table")
            for tag, _ in struct.iter_unpack("<qQ", table):
                if tag == 0:  # DT_NULL
                    break
                require(tag != 1, "static musl ELF has a DT_NEEDED dependency")
            else:
                raise ValueError("unterminated ELF dynamic table")
    else:
        require(len(loaders) == 1 and loaders[0].endswith(b"/ld-linux-x86-64.so.2\0"),
                "desktop target lacks the x86_64 glibc interpreter")


def check_macho(header: bytes, size: int, arm: bool) -> None:
    """Check the thin macOS executable layout produced by the hmux builders."""
    require(len(header) >= 32, "truncated Mach-O header")
    magic, cpu, _, kind, count, length, _, _ = struct.unpack_from("<8I", header)
    require(magic == 0xFEEDFACF and cpu == (0x0100000C if arm else 0x01000007) and kind == 2,
            "wrong Mach-O architecture or file type")
    pos, end = 32, 32 + length
    require(0 < count <= length // 8 and end <= min(size, len(header), MAX_METADATA),
            "invalid Mach-O load command table")
    text = entry = None
    macos = False
    for _ in range(count):
        require(pos + 8 <= end, "truncated Mach-O load command")
        cmd, width = struct.unpack_from("<II", header, pos)
        require(width >= 8 and width % 8 == 0 and pos + width <= end, "invalid Mach-O command size")
        if cmd == 0x19:  # LC_SEGMENT_64
            require(width >= 72, "short Mach-O segment command")
            name, addr, memory, start, length, maximum, initial, sections, _ = struct.unpack_from(
                "<16s4Q4I", header, pos + 8
            )
            require(width == 72 + 80 * sections and start + length <= size, "invalid Mach-O segment")
            if name.rstrip(b"\0") == b"__TEXT":
                require(text is None and start == 0 and end < length <= memory and maximum & initial & 4,
                        "missing or invalid executable Mach-O __TEXT")
                for offset in range(pos + 72, pos + width, 80):
                    section, owner, address, extent, fileoff = struct.unpack_from("<16s16sQQI", header, offset)
                    if section.rstrip(b"\0") == b"__text":
                        require(text is None and owner == name and address == addr + fileoff
                                and end <= fileoff < fileoff + extent <= length,
                                "invalid Mach-O __text section")
                        text = (fileoff, fileoff + extent)
                require(text is not None, "Mach-O __TEXT lacks a code section")
        elif cmd == 0x80000028:  # LC_MAIN
            require(width == 24 and entry is None, "invalid or duplicate Mach-O LC_MAIN")
            entry = struct.unpack_from("<Q", header, pos + 8)[0]
        elif cmd == 0x32:  # LC_BUILD_VERSION, followed by ntools records
            require(width >= 24 and not macos, "invalid or duplicate Mach-O platform")
            platform, _, _, tools = struct.unpack_from("<4I", header, pos + 8)
            require(platform == 1 and width == 24 + tools * 8, "invalid Mach-O macOS build version")
            macos = True
        elif cmd in (0x24, 0x25, 0x2F, 0x30):  # LC_VERSION_MIN_* on older deployment targets
            require(cmd == 0x24 and width == 16 and not macos, "invalid or conflicting Mach-O platform")
            macos = True
        pos += width
    require(pos == end and macos, "invalid Mach-O command count or missing macOS platform")
    require(text is not None and entry is not None and text[0] <= entry < text[1]
            and (not arm or (entry % 4 == 0 and entry + 4 <= text[1])), "invalid Mach-O entry point")


def check_unix(path: Path) -> None:
    # Read a bounded header, then consume the stream through its gzip CRC. A
    # second member after a zero block is also invalid, even if tar hides it.
    with gzip.open(path, "rb") as stream, tarfile.open(fileobj=stream, mode="r:") as archive:
        member = archive.next()
        require(member is not None and member.name == "herdr"
                and member.type in (tarfile.REGTYPE, tarfile.AREGTYPE) and member.sparse is None
                and member.mode & 0o100 and 0 < member.size <= MAX_BINARY,
                "expected one executable regular file named herdr")
        stream.seek(member.offset_data)
        header = stream.read(min(member.size, MAX_METADATA))
        if path.name.endswith(TARGETS["linux"]):
            check_elf(header, member.size, path.name.endswith("-cli-musl.tar.gz"),
                      stream=stream, payload_start=member.offset_data)
        else:
            check_macho(header, member.size, path.name.endswith("-aarch64.tar.gz"))
        end = member.offset_data + member.size
        require(stream.seek(end) == end, "truncated executable")
        tail = stream.read(MAX_METADATA + 1)
        require((-end % 512) + 1024 <= len(tail) <= MAX_METADATA
                and (end + len(tail)) % 512 == 0 and not any(tail), "invalid tar ending or extra member")


def check_windows(path: Path, metadata: dict) -> None:
    # Only construct paths from this fixed allowlist. Never extract paths
    # supplied by a ZIP or by a manifest in another worktree.
    expected = {
        "herdr.exe", conpty.MARKER_PATH.as_posix(), "conpty/conpty.dll",
        "conpty/x64/OpenConsole.exe", "conpty/arm64/OpenConsole.exe",
        "THIRD-PARTY-NOTICES/Microsoft.Windows.Console.ConPTY-LICENSE.txt",
        "THIRD-PARTY-NOTICES/Microsoft.Windows.Console.ConPTY-NOTICE.md",
    }
    require(conpty.expected_stage_files(metadata, "x86_64") == expected, "unexpected ConPTY layout")
    with tempfile.TemporaryDirectory(prefix="hmux-check-") as tmp, zipfile.ZipFile(path) as archive:
        metadata_path = Path(tmp) / "conpty.json"
        metadata_path.write_text(json.dumps(metadata), encoding="utf-8")
        stage = Path(tmp) / "stage"
        names = archive.namelist()
        require(len(names) == len(expected) and set(names) == expected, "unexpected or duplicate ZIP entries")
        for name in sorted(expected):
            entry = archive.getinfo(name)
            require(entry.orig_filename == name and stat.S_IFMT(entry.external_attr >> 16) in (0, stat.S_IFREG)
                    and not entry.external_attr & 0x410 and 0 < entry.file_size <= MAX_BINARY
                    and entry.compress_type in (zipfile.ZIP_DEFLATED, zipfile.ZIP_STORED),
                    f"unsafe ZIP entry {name}")
            target = stage / name
            target.parent.mkdir(parents=True, exist_ok=True)
            with archive.open(entry) as src, target.open("xb") as out:
                shutil.copyfileobj(src, out)
                require(out.tell() == entry.file_size, f"truncated ZIP entry {name}")
        with (stage / "herdr.exe").open("rb") as exe:
            require(conpty.pe_machine(exe.read(MAX_METADATA)) == 0x8664, "expected x86_64 herdr.exe")
        conpty.validate_stage(metadata_path, "x86_64", stage)


def check_report(path: Path, commit: str, version: str, digests: dict[str, str]) -> None:
    require(path.stat().st_size <= MAX_METADATA, "oversized build report")
    data = json_object(path.read_bytes())
    platform = path.stem
    hosts = ("x86_64", "arm64") if platform == "macos" else ("x86_64",)
    require(type(data.get("schema")) is int and data["schema"] == 1, "wrong schema")
    for key, value in (("commit", commit), ("version", version), ("platform", platform),
                       ("rustc", "1.96.1"), ("zig", "0.16.0")):
        require(data.get(key) == value, f"wrong {key}, expected {value}")
    require(data.get("host_arch") in hosts, "wrong native host_arch")
    require(data.get("binary_checks") == expected_binary_checks(version, platform, data["host_arch"]),
            "missing or incorrect per-archive platform checks")
    checks = data.get("checks")
    require(isinstance(checks, dict) and all(checks.get(k) is True for k in CHECKS), "missing or failed checks")
    supplied = data.get("archives")
    require(isinstance(supplied, dict) and set(supplied) == set(archive_names(version, platform)),
            "wrong platform archive set")
    for name, digest in supplied.items():
        require(isinstance(digest, str) and SHA256.fullmatch(digest)
                and (name not in digests or digest == digests[name]), f"wrong digest for {name}")
        digests.setdefault(name, digest)


def safe_entry(path: Path, directory: bool = False) -> bool:
    info = path.lstat()
    expected_type = stat.S_ISDIR if directory else stat.S_ISREG
    return expected_type(info.st_mode) and not getattr(info, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT


def read_checksum(path: Path, archive: str) -> str:
    require(safe_entry(path) and path.stat().st_size <= 512, "unsafe or oversized checksum")
    data = path.read_bytes().decode("ascii")
    require(re.fullmatch(r"[0-9a-f]{64}  " + re.escape(archive) + r"\r?\n", data),
            "invalid checksum line or filename")
    return data[:64]


def audit_pinned_windows(commit: str, path: Path, source: Path = ROOT) -> str:
    """Inspect an already pinned ZIP without running it or producing a host report."""
    release = source_release(source, commit.lower())
    archive, = archive_names(release.version, "windows")
    require(path.name == archive and safe_entry(path), "expected a regular Windows archive for this version")
    require(release.windows_pin is not None, "this version has no Windows pin")
    require(release.windows_pin != release.old_pin, "reused Windows pin from a different stable version")
    digest = conpty.sha256_file(path)
    require(digest == release.windows_pin, "Windows pin mismatch")
    require(read_checksum(path.with_name(archive + ".sha256"), archive) == digest,
            "archive checksum mismatch")
    check_windows(path, release.metadata)
    return digest


def verify_set(commit: str, dist: Path, source: Path = ROOT, *,
               windows_only_sha256: str | None = None) -> list[str]:
    commit = commit.lower()
    release = source_release(source, commit)
    platforms = release_platforms(windows_only_sha256)
    archives = [name for platform in platforms for name in archive_names(release.version, platform)]
    reports = [f"{platform}.json" for platform in platforms]
    expected = set(archives + [name + ".sha256" for name in archives] + reports)
    errors = []
    files = {}
    if dist.exists() or dist.is_symlink():
        require(safe_entry(dist, directory=True), "dist must be a real directory")
        for path in dist.iterdir():
            if path.name not in expected or not safe_entry(path):
                errors.append(f"unexpected or unsafe entry: {path.name!r}")
            else:
                files[path.name] = path
    errors.extend(f"missing: {name}" for name in sorted(expected - files.keys()))

    digests = {}
    for name in archives:
        if name in files:
            path = files[name]
            try:
                digests[name] = conpty.sha256_file(path)
                if name.endswith(".zip"):
                    check_windows(path, release.metadata)
                else:
                    check_unix(path)
            except (ValueError, OSError, EOFError, RuntimeError, KeyError, TypeError, struct.error,
                    tarfile.TarError, zipfile.BadZipFile, zlib.error) as exc:
                errors.append(f"{name}: {exc}")
        checksum = name + ".sha256"
        if checksum in files:
            try:
                digest = read_checksum(files[checksum], name)
                require(name not in digests or digest == digests[name], "archive checksum mismatch")
                digests.setdefault(name, digest)
            except (OSError, ValueError) as exc:
                errors.append(f"{checksum}: {exc}")

    for name in reports:
        if name in files:
            try:
                check_report(files[name], commit, release.version, digests)
            except (ValueError, OSError, RecursionError) as exc:
                errors.append(f"{name}: {exc}")

    # Check the pin even when only the sidecar or native report has arrived.
    # Actual file bytes always take precedence over self-reported digests.
    windows, = archive_names(release.version, "windows")
    if windows in digests:
        if digests[windows] == release.old_pin:
            errors.append(f"{windows}: reused Windows pin from a different stable version")
        if release.windows_pin and digests[windows] != release.windows_pin:
            errors.append(f"{windows}: Windows pin mismatch for v{release.version}")
        if windows_only_sha256 is not None:
            if digests[windows] != windows_only_sha256:
                errors.append(f"{windows}: independent Windows SHA-256 mismatch")
            try:
                check_published_windows_digest(source, release, digests[windows])
            except ValueError as exc:
                errors.append(f"{windows}: {exc}")
    return errors


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, allow_abbrev=False)
    parser.add_argument("--commit", required=True, help="full local Git commit SHA")
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--dist", type=Path, help="verify native reports and archives (all five targets by default)")
    mode.add_argument("--audit-windows", type=Path, metavar="ZIP",
                      help="inspect one already pinned Windows ZIP and its sidecar only")
    parser.add_argument("--source", type=Path, default=ROOT)
    add_windows_only_argument(parser)
    args = parser.parse_args(argv)
    if args.windows_only_sha256 is not None and args.dist is None:
        parser.error("--windows-only-sha256 requires --dist")
    try:
        if args.audit_windows is not None:
            digest = audit_pinned_windows(args.commit, args.audit_windows, args.source)
            print(f"Pinned ZIP verified against {args.commit}: {digest}")
            print("Archive check only. No build provenance or release approval.")
            return 0
        errors = verify_set(args.commit, args.dist, args.source, windows_only_sha256=args.windows_only_sha256)
    except (OSError, ValueError, KeyError, TypeError, AttributeError, RecursionError, RuntimeError,
            zipfile.BadZipFile, zlib.error, struct.error, subprocess.SubprocessError) as exc:
        errors = [f"invalid local source or distribution: {exc}"]
    if errors:
        for error in errors:
            print(error, file=sys.stderr)
        return 1
    if args.windows_only_sha256 is not None:
        print(f"Windows only for {args.commit}: 1 ZIP, 1 checksum, 1 native report. No Linux or macOS checks.")
    else:
        print(f"Local set consistent for {args.commit}: 5 archives, 5 checksums, 3 trusted host reports.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
