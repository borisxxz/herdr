"""Exercise local release verification with inert, temporary format fixtures."""

from __future__ import annotations

import contextlib
import hashlib
import io
import json
import os
from pathlib import Path
import shutil
import stat
import struct
import subprocess
import tarfile
import tempfile
import unittest
from unittest import mock
import warnings
import zipfile

from scripts import hmux_verify_set as verify
from scripts import package_windows_conpty as conpty
from scripts import test_package_windows_conpty as pe_fixtures


VERSION = "0.10.9"
DESKTOP, STATIC = verify.archive_names(VERSION, "linux")
ARM, INTEL = verify.archive_names(VERSION, "macos")
WINDOWS, = verify.archive_names(VERSION, "windows")


def elf(dynamic: bool) -> bytes:
    data = bytearray(256)
    data[:7] = b"\x7fELF\x02\x01\x01"
    base = 4096  # Virtual address and file offset are deliberately different.
    struct.pack_into("<HHIQQ", data, 16, 3, 62, 1, base + 224, 64)
    struct.pack_into("<HHH", data, 52, 64, 56, 2)
    struct.pack_into("<II6Q", data, 64, 1, 5, 0, base, base, len(data), 512, 4096)
    if dynamic:
        loader = b"/lib64/ld-linux-x86-64.so.2\0"
        struct.pack_into("<II6Q", data, 120, 3, 4, 192, base + 192, 0, len(loader), len(loader), 1)
        data[192:192 + len(loader)] = loader
    else:
        # Rust static PIE contains a dynamic table but no DT_NEEDED entries.
        struct.pack_into("<II6Q", data, 120, 2, 4, 192, base + 192, 0, 32, 32, 8)
        struct.pack_into("<QQQQ", data, 192, 0x6FFFFFFB, 0x08000000, 0, 0)
    return bytes(data)


def macho(arm: bool) -> bytes:
    # Inert layout fixture. The released Intel binary uses the legacy
    # LC_VERSION_MIN_MACOSX, while arm64 uses LC_BUILD_VERSION.
    base, entry, size = 0x100000000, 256, 272
    segment = struct.pack("<II16s4Q4I", 0x19, 152, b"__TEXT", base, 4096, 0, size, 5, 5, 1, 0)
    section = struct.pack("<16s16sQQ8I", b"__text", b"__TEXT", base + entry, size - entry,
                          entry, 2, 0, 0, 0x80000400, 0, 0, 0)
    main = struct.pack("<IIQQ", 0x80000028, 24, entry, 0)
    platform = (struct.pack("<8I", 0x32, 32, 1, 0xB0000, 0xF0500, 1, 3, 1) if arm
                else struct.pack("<4I", 0x24, 16, 0xA0C00, 0xF0500))
    commands = segment + section + main + platform
    header = struct.pack("<8I", 0xFEEDFACF, 0x0100000C if arm else 0x01000007,
                         0 if arm else 3, 2, 3, len(commands), 0, 0)
    return (header + commands).ljust(size, b"\0")


def write_unix(path: Path, data: bytes, names=("herdr",), mode=0o755, kind=tarfile.REGTYPE):
    with tarfile.open(path, "w:gz") as archive:
        for name in names:
            member = tarfile.TarInfo(name)
            member.size = len(data)
            member.mode = mode
            member.type = kind
            archive.addfile(member, io.BytesIO(data))


def write_windows(path: Path, files: dict[str, bytes], *, link=False, duplicate=False):
    with zipfile.ZipFile(path, "w", compression=zipfile.ZIP_DEFLATED) as archive:
        for name, data in files.items():
            if link and name == "herdr.exe":
                entry = zipfile.ZipInfo(name)
                entry.create_system = 3
                entry.external_attr = (stat.S_IFLNK | 0o777) << 16
                archive.writestr(entry, data)
            else:
                archive.writestr(name, data)
        if duplicate:
            with warnings.catch_warnings():
                warnings.simplefilter("ignore", UserWarning)
                archive.writestr("herdr.exe", files["herdr.exe"])


def manifest(version: str, stable: str, candidate: str | None = None) -> dict:
    releases = {}
    if candidate is not None:
        releases[VERSION] = {"sha256": {verify.WINDOWS: candidate}}
    return {"version": version, "sha256": {verify.WINDOWS: stable}, "releases": releases}


class ReleaseFixtures:
    """Temporary Git source, synthetic cross-platform archives and host reports."""
    @classmethod
    def git(cls, *args, data=None):
        env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
        env.update(GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull)
        return subprocess.run(
            ["git", "-C", str(cls.repo), *args], env=env, input=data, capture_output=True,
            check=True, timeout=20,
        ).stdout.decode().strip()

    @classmethod
    def snapshot(cls, latest, repository="https://github.com/borisxxz/herdr", message="fixture"):
        (cls.repo / "Cargo.toml").write_text(
            f'[package]\nname = "herdr"\nrepository = "{repository}"\nversion = "{VERSION}"\n',
            encoding="utf-8",
        )
        (cls.repo / "latest.json").write_text(json.dumps(latest), encoding="utf-8")
        cls.git("add", "-f", "Cargo.toml", "latest.json", "packaging/windows/conpty.json")
        # Create only an unreferenced object in this temporary Git repository.
        # Different messages produce distinct commit IDs even for the same tree.
        tree = cls.git("write-tree")
        who = "Fixture <test@example.invalid> 1700000000 +0000"
        raw = f"tree {tree}\nauthor {who}\ncommitter {who}\n\n{message}\n".encode()
        return cls.git("hash-object", "-w", "-t", "commit", "--stdin", data=raw)

    @classmethod
    def setUpClass(cls):
        tmp = tempfile.TemporaryDirectory()
        cls.addClassCleanup(tmp.cleanup)
        cls.repo = Path(tmp.name) / "source"
        cls.repo.mkdir()
        cls.git("init", "-q", "--template=", "--object-format=sha1")
        cls.base = Path(tmp.name) / "base"
        cls.base.mkdir()
        for name, data in ((DESKTOP, elf(True)), (STATIC, elf(False)), (ARM, macho(True)), (INTEL, macho(False))):
            write_unix(cls.base / name, data)
        metadata = conpty.load_metadata(conpty.DEFAULT_METADATA)
        cls.files = {}
        for entry in metadata["bundles"]["x86_64"]["files"] + metadata["notices"]:
            key = entry["destination"]
            cls.files[key] = b"test fixture " + key.encode()
            entry["sha256"] = hashlib.sha256(cls.files[key]).hexdigest()
        cls.files[conpty.MARKER_PATH.as_posix()] = conpty.marker_data(metadata, "x86_64")
        cls.files["herdr.exe"] = pe_fixtures.WindowsConptyPackageTests._pe_with_imports(0x8664, ["KERNEL32.dll"])
        write_windows(cls.base / WINDOWS, cls.files)
        metadata_file = cls.repo / "packaging/windows/conpty.json"
        metadata_file.parent.mkdir(parents=True)
        metadata_file.write_text(json.dumps(metadata), encoding="utf-8")
        cls.pin = conpty.sha256_file(cls.base / WINDOWS)
        cls.manifest = manifest("0.10.7", "0" * 64, cls.pin)
        cls.commit = cls.snapshot(cls.manifest)
        cls.other = cls.snapshot(cls.manifest, message="same version and files, different commit")
        cls.release = verify.source_release(cls.repo, cls.commit)
        for platform in verify.TARGETS:
            archives = {}
            for name in verify.archive_names(VERSION, platform):
                archives[name] = conpty.sha256_file(cls.base / name)
                newline = "\r\n" if name == WINDOWS else "\n"
                (cls.base / (name + ".sha256")).write_bytes(f"{archives[name]}  {name}{newline}".encode())
            report = {
                "schema": 1, "platform": platform, "version": VERSION, "commit": cls.commit,
                "host_arch": "arm64" if platform == "macos" else "x86_64",
                "binary_checks": verify.expected_binary_checks(
                    VERSION, platform, "arm64" if platform == "macos" else "x86_64"),
                "rustc": "1.96.1", "zig": "0.16.0", "archives": archives,
                "checks": {**dict.fromkeys(verify.CHECKS, True), "extra": True},
                "additional": "fixture",
            }
            (cls.base / f"{platform}.json").write_text(json.dumps(report), encoding="utf-8")


class WindowsOnlyTests(ReleaseFixtures, unittest.TestCase):
    def setUp(self):
        self.dist = Path(self.enterContext(tempfile.TemporaryDirectory()))
        for name in (WINDOWS, WINDOWS + ".sha256", "windows.json"):
            shutil.copyfile(self.base / name, self.dist / name)
        self.git("update-ref", "HEAD", self.commit)

    def verify(self, pin=None, commit=None):
        return "\n".join(verify.verify_set(
            commit or self.commit, self.dist, self.repo, windows_only_sha256=pin or self.pin,
        ))

    def test_windows_is_explicit_and_requires_the_exact_three_files(self):
        args = ["--source", str(self.repo), "--commit", self.commit, "--dist", str(self.dist)]
        with contextlib.redirect_stdout(io.StringIO()) as output, contextlib.redirect_stderr(io.StringIO()):
            self.assertEqual(verify.main(args), 1)
            self.assertEqual(verify.main([*args, "--windows-only-sha256", self.pin]), 0)
            self.assertIn("Windows only", output.getvalue())
            self.assertNotIn("5 archives", output.getvalue())
            for option in (["--windows-only-sha256", "bad"], ["--windows", self.pin]):
                with self.subTest(option=option), self.assertRaises(SystemExit):
                    verify.main([*args, *option])
            with self.assertRaises(SystemExit):
                verify.main(["--commit", self.commit, "--audit-windows", str(self.dist / WINDOWS),
                             "--windows-only-sha256", self.pin])
        for name in (WINDOWS, WINDOWS + ".sha256", "windows.json"):
            path = self.dist / name
            path.unlink()
            self.assertIn("missing: " + name, self.verify())
            shutil.copyfile(self.base / name, path)
        (self.dist / "linux.json").touch()
        self.assertIn("unexpected", self.verify())

    def test_windows_rejects_wrong_report_and_checksum(self):
        self.assertIn("wrong commit", self.verify(commit=self.other))
        path = self.dist / "windows.json"
        report = json.loads(path.read_bytes())
        report["checks"]["smoke"] = False
        path.write_text(json.dumps(report), encoding="utf-8")
        self.assertIn("failed checks", self.verify())
        (self.dist / (WINDOWS + ".sha256")).write_text("0" * 64 + "  " + WINDOWS + "\n", encoding="ascii")
        self.assertIn("archive checksum mismatch", self.verify())

    def test_first_build_needs_independent_digest_and_checks_later_registrations(self):
        unpinned = self.snapshot(manifest("0.10.7", "0" * 64))
        self.git("update-ref", "HEAD", unpinned)
        path = self.dist / "windows.json"
        report = json.loads(path.read_bytes())
        report["commit"] = unpinned
        path.write_text(json.dumps(report), encoding="utf-8")
        self.assertEqual(self.verify(commit=unpinned), "")
        self.assertIn("Windows SHA-256", self.verify("a" * 64, unpinned))
        self.git("update-ref", "HEAD", self.snapshot(manifest("0.10.7", "0" * 64, "a" * 64)))
        self.assertIn("pin mismatch", self.verify(commit=unpinned))

    def test_whole_same_commit_rebuild_cannot_replace_the_selected_zip(self):
        commit = self.snapshot(manifest("0.10.7", "0" * 64))
        self.git("update-ref", "HEAD", commit)
        path = self.dist / WINDOWS
        write_windows(path, {**self.files, "herdr.exe": self.files["herdr.exe"] + b"second build"})
        other = conpty.sha256_file(path)
        self.assertNotEqual(other, self.pin)
        (self.dist / (WINDOWS + ".sha256")).write_bytes(f"{other}  {WINDOWS}\n".encode())
        report = self.dist / "windows.json"
        data = json.loads(report.read_bytes())
        data.update(commit=commit, archives={WINDOWS: other})
        report.write_text(json.dumps(data), encoding="utf-8")
        self.assertEqual(self.verify(other, commit), "")
        self.assertIn("Windows SHA-256", self.verify(self.pin, commit))


class VerifySetTests(ReleaseFixtures, unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.dist = shutil.copytree(self.base, Path(tmp.name) / "dist")

    def errors(self, release=None):
        with mock.patch.object(verify, "source_release", return_value=release or self.release):
            return "\n".join(verify.verify_set(self.commit, self.dist, self.repo))

    def test_full_cli_uses_committed_metadata_and_native_reports(self):
        self.assertEqual(len(list(self.dist.iterdir())), 13)
        (self.repo / "latest.json").write_text("invalid dirty file", encoding="utf-8")
        with contextlib.redirect_stdout(io.StringIO()), mock.patch.object(
            conpty.urllib.request, "urlopen", side_effect=AssertionError("network access")
        ):
            self.assertEqual(verify.main(["--dist", str(self.dist), "--source", str(self.repo),
                                          "--commit", self.commit]), 0)
        self.assertEqual(set(p.name for p in self.dist.iterdir()), set(p.name for p in self.base.iterdir()))

    def test_reject_invalid_sources(self):
        wrong = self.snapshot(self.manifest, repository="https://example.invalid/herdr")
        for commit in ("HEAD", self.commit[:8], "0" * 40, self.git("write-tree"), wrong):
            with self.subTest(commit=commit), self.assertRaises(ValueError):
                verify.source_release(self.repo, commit)
        with self.assertRaisesRegex(ValueError, "root"):
            verify.source_release(self.repo / "packaging", self.commit)

    def test_same_version_different_commit(self):
        self.assertNotEqual(self.commit, self.other)
        errors = verify.verify_set(self.other, self.dist, self.repo)
        self.assertEqual(len(errors), 3)
        self.assertTrue(all("wrong commit" in error for error in errors))

    def test_pin_choice_and_old_archive_reuse(self):
        for latest, expected in (
            (manifest("0.10.7", "1" * 64), ""),
            (manifest(VERSION, self.pin), ""),
            (manifest("0.10.7", "2" * 64, "3" * 64), "Windows pin mismatch"),
            (manifest(VERSION, "4" * 64), "Windows pin mismatch"),
            (manifest("0.10.7", self.pin), "different stable version"),
        ):
            with self.subTest(expected=expected):
                release = verify.source_release(self.repo, self.snapshot(latest))
                errors = self.errors(release)
                if expected:
                    self.assertIn(expected, errors)
                else:
                    self.assertEqual(errors, "")
        for invalid in (manifest(VERSION, self.pin, "1" * 64), manifest("0.10.7", "2" * 64, "short")):
            with self.assertRaisesRegex(ValueError, "Windows pin"):
                verify.source_release(self.repo, self.snapshot(invalid))

    def test_existing_download_requires_a_pin_for_its_platform(self):
        for candidate in (False, True):
            doc = manifest("0.10.7", "9" * 64)
            entry = doc.setdefault("releases", {}).setdefault(VERSION, {}) if candidate else doc
            entry["assets"] = {verify.WINDOWS: {"url": "https://example.invalid/file.zip"}}
            entry.pop("sha256", None)
            with self.subTest(candidate=candidate), self.assertRaisesRegex(ValueError, "missing Windows pin"):
                verify.source_release(self.repo, self.snapshot(doc))

    def test_single_archive_check_requires_matching_pin_and_sidecar(self):
        path = self.dist / WINDOWS
        self.assertEqual(verify.audit_pinned_windows(self.commit, path, self.repo), self.pin)
        missing = self.snapshot(manifest("0.10.7", "1" * 64))
        with self.assertRaisesRegex(ValueError, "no Windows pin"):
            verify.audit_pinned_windows(missing, path, self.repo)
        sidecar = self.dist / (WINDOWS + ".sha256")
        sidecar.write_text("2" * 64 + "  " + WINDOWS + "\n", encoding="ascii")
        with self.assertRaisesRegex(ValueError, "checksum mismatch"):
            verify.audit_pinned_windows(self.commit, path, self.repo)
        path.write_bytes(b"wrong")
        with self.assertRaisesRegex(ValueError, "pin mismatch"):
            verify.audit_pinned_windows(self.commit, path, self.repo)

    def test_missing_list_and_inspect_remaining_files(self):
        leftover = {ARM, WINDOWS + ".sha256", "windows.json"}
        for path in self.dist.iterdir():
            if path.name not in leftover:
                path.unlink()
        (self.dist / ARM).write_bytes(b"invalid archive")
        (self.dist / (WINDOWS + ".sha256")).write_bytes(b"bad")
        (self.dist / "windows.json").write_bytes(b"[]")
        stderr = io.StringIO()
        with contextlib.redirect_stderr(stderr):
            status = verify.main(["--source", str(self.repo), "--dist", str(self.dist), "--commit", self.commit])
        self.assertNotEqual(status, 0)
        output = stderr.getvalue()
        self.assertEqual(output.count("missing: "), 10)
        for path in self.base.iterdir():
            self.assertIn(path.name + ":" if path.name in leftover else "missing: " + path.name, output)

    def test_partial_windows_delivery_still_compares_pin(self):
        (self.dist / WINDOWS).unlink()
        wrong_pin = verify.Release(VERSION, self.release.metadata, "a" * 64, None)
        self.assertIn("Windows pin mismatch", self.errors(wrong_pin))
        (self.dist / (WINDOWS + ".sha256")).unlink()
        self.assertIn("Windows pin mismatch", self.errors(wrong_pin))

    def test_reports_check_each_field_and_exact_platform_names(self):
        path = self.dist / "linux.json"
        report = json.loads(path.read_bytes())
        for key, value in (
            ("schema", True), ("platform", "macos"), ("host_arch", "arm64"), ("version", "0.10.7"),
            ("rustc", "nightly"), ("zig", "0.15.2"), ("checks", {}),
            ("checks", {**report["checks"], "unit": 1}), ("checks", {**report["checks"], "smoke": False}),
            ("archives", {**report["archives"], INTEL: self.pin}),
            ("archives", {**report["archives"], DESKTOP: "0" * 64}),
        ):
            with self.subTest(key=key, value=value):
                path.write_text(json.dumps({**report, key: value}), encoding="utf-8")
                self.assertIn("linux.json:", self.errors())
        path.write_text('{"schema": 1, "schema": 1}', encoding="utf-8")
        self.assertIn("duplicate JSON key", self.errors())

    def test_cross_architecture_cannot_be_reported_as_native(self):
        path = self.dist / "macos.json"
        report = json.loads(path.read_bytes())
        checks = report["binary_checks"]
        self.assertEqual(checks[ARM], "native version and linkage")
        self.assertIn("cross-compiled", checks[INTEL])
        for change in ({"binary_checks": None}, {"binary_checks": {}}, {"host_arch": "x86_64"},
                       {"binary_checks": dict.fromkeys(checks, checks[ARM])},
                       {"binary_checks": {ARM: checks[INTEL], INTEL: checks[ARM]}}):
            with self.subTest(change=change):
                path.write_text(json.dumps({**report, **change}), encoding="utf8")
                self.assertIn("macos.json:", self.errors())

    def test_checksum_lines_and_recomputed_archive_digest(self):
        path = self.dist / (INTEL + ".sha256")
        line = path.read_bytes()
        for data in (line[:-1], line + b"\n", line.replace(b"  ", b" "), line.replace(b"x86_64", b"aarch64"),
                     b"0" * 64 + line[64:], b"\xef\xbb\xbf" + line):
            with self.subTest(data=data):
                path.write_bytes(data)
                self.assertIn(path.name, self.errors())
        path.write_bytes(line)
        with (self.dist / INTEL).open("ab") as archive:
            archive.write(b"broken")
        errors = self.errors()
        self.assertIn("archive checksum mismatch", errors)
        self.assertIn("macos.json: wrong digest", errors)

    def test_tar_layout_and_architecture(self):
        for names, mode, kind in ((("../herdr",), 0o755, tarfile.REGTYPE), (("herdr",), 0o644, tarfile.REGTYPE),
                                  (("herdr", "extra"), 0o755, tarfile.REGTYPE), (("herdr",), 0o755, tarfile.SYMTYPE)):
            write_unix(self.dist / INTEL, macho(False), names, mode, kind)
            self.assertIn(INTEL + ":", self.errors())
        for name, data in ((ARM, macho(False)), (INTEL, macho(True)), (DESKTOP, elf(False)),
                           (STATIC, elf(True)), (STATIC, macho(False)), (ARM, b"\xcf\xfa\xed\xfe")):
            with self.subTest(name=name), self.assertRaises(ValueError):
                write_unix(self.dist / name, data)
                verify.check_unix(self.dist / name)
        other = bytearray(elf(True))
        struct.pack_into("<H", other, 18, 183)
        with self.assertRaisesRegex(ValueError, "x86_64"):
            verify.check_elf(other, len(other), False)

    def test_elf_requires_an_entry_in_file_backed_executable_code(self):
        for dynamic in (False, True):
            for label, offset, fmt, value in (
                ("shared library without entry", 24, "Q", 0),
                ("entry before mapping", 24, "Q", 4095),
                ("entry in zero-filled tail", 24, "Q", 4096 + 256),
                ("non-executable mapping", 68, "I", 4),
                ("file exceeds memory", 104, "Q", 248),
            ):
                with self.subTest(label=label, dynamic=dynamic):
                    data = bytearray(elf(dynamic))
                    struct.pack_into("<" + fmt, data, offset, value)
                    with self.assertRaisesRegex(ValueError, "ELF"):
                        verify.check_elf(data, len(data), not dynamic)

    def test_elf_static_pie_and_fixed_address_executable(self):
        data = bytearray(elf(False))
        verify.check_elf(data, len(data), True)
        struct.pack_into("<H", data, 16, 2)  # ET_EXEC without PT_DYNAMIC
        struct.pack_into("<H", data, 56, 1)
        verify.check_elf(data, len(data), True)

    def test_elf_rejects_invalid_static_dynamic_table(self):
        for label, offset, value in (
            ("DT_NEEDED", 192, 1), ("missing terminator", 208, 5),
            ("misaligned table size", 152, 31), ("empty table", 152, 0),
        ):
            with self.subTest(label=label):
                data = bytearray(elf(False))
                struct.pack_into("<Q", data, offset, value)
                with self.assertRaisesRegex(ValueError, "ELF"):
                    verify.check_elf(data, len(data), True)

    def test_elf_checks_static_pie_dependencies_beyond_header_buffer(self):
        # The Rust musl artifacts place PT_DYNAMIC near the end of the image.
        data = bytearray(elf(False))
        offset = verify.MAX_METADATA + 64
        data.extend(bytes(offset - len(data)))
        data.extend(data[192:224])
        struct.pack_into("<QQ", data, 96, len(data), len(data))
        struct.pack_into("<QQ", data, 128, offset, 4096 + offset)
        write_unix(self.dist / STATIC, data)
        verify.check_unix(self.dist / STATIC)
        struct.pack_into("<Q", data, offset, 1)
        write_unix(self.dist / STATIC, data)
        with self.assertRaisesRegex(ValueError, "DT_NEEDED"):
            verify.check_unix(self.dist / STATIC)

    def test_macho_rejects_empty_header_and_invalid_commands(self):
        path = self.dist / ARM
        with self.assertRaisesRegex(ValueError, "Mach-O"):
            write_unix(path, struct.pack("<8I", 0xFEEDFACF, 0x0100000C, 0, 2, 0, 0, 0, 0))
            verify.check_unix(path)
        segment, section, main, platform = 32, 104, 184, 208
        for label, offset, value in (
            ("too many commands", 16, 0xFFFFFFFF),
            ("unused command bytes", 16, 2),
            ("table exceeds file", 20, 4096),
            ("zero cmdsize", segment + 4, 0),
            ("unaligned cmdsize", segment + 4, 151),
            ("wrong section count", segment + 64, 2),
            ("segment past EOF", segment + 48, 273),
            ("non-executable segment", segment + 60, 1),
            ("section past segment", section + 40, 17),
            ("missing __TEXT", segment + 8, 0),
            ("missing LC_MAIN", main, 0x1B),
            ("entry in commands", main + 8, 64),
            ("entry past text", main + 8, 272),
            ("unaligned arm64 entry", main + 8, 257),
            ("unknown platform", platform, 0x1B),
            ("iOS platform", platform + 8, 2),
            ("bad build tool count", platform + 20, 2),
            ("command crosses table", platform + 4, 40),
        ):
            with self.subTest(label=label):
                data = bytearray(macho(True))
                struct.pack_into("<I", data, offset, value)
                write_unix(path, data)
                with self.assertRaisesRegex(ValueError, "Mach-O"):
                    verify.check_unix(path)

    def test_macho_rejects_conflicting_platforms_and_duplicate_entries(self):
        for command in (struct.pack("<4I", 0x25, 16, 0xB0000, 0xF0500),
                        struct.pack("<4I", 0x24, 16, 0xB0000, 0xF0500),
                        struct.pack("<IIQQ", 0x80000028, 24, 256, 0)):
            with self.subTest(command=command):
                data = bytearray(macho(False))
                data[224:224 + len(command)] = command
                struct.pack_into("<II", data, 16, 4, 192 + len(command))
                write_unix(self.dist / INTEL, data)
                with self.assertRaisesRegex(ValueError, "Mach-O"):
                    verify.check_unix(self.dist / INTEL)

    def test_reject_hidden_tar_member_and_truncated_gzip(self):
        path = self.dist / STATIC
        payload = path.read_bytes()
        path.write_bytes(payload + payload)
        self.assertIn(STATIC + ":", self.errors())
        path.write_bytes(payload[:-4])
        self.assertIn(STATIC + ":", self.errors())

    def test_windows_stage_validation_and_entry_safety(self):
        path = self.dist / WINDOWS
        for update, opts, reason in (
            ({"conpty/conpty.dll": b"modified"}, {}, "hash mismatch"),
            ({"herdr.exe": pe_fixtures.WindowsConptyPackageTests._pe_with_imports(0xAA64, [])}, {}, "x86_64"),
            ({"../escaped": b"blocked"}, {}, "unexpected"),
            ({}, {"link": True}, "unsafe"), ({}, {"duplicate": True}, "duplicate"),
        ):
            with self.subTest(reason=reason), self.assertRaisesRegex(ValueError, reason):
                write_windows(path, {**self.files, **update}, **opts)
                verify.check_windows(path, self.release.metadata)

    def test_extra_entries_and_non_files(self):
        (self.dist / "extra.txt").touch()
        (self.dist / ARM).unlink()
        (self.dist / ARM).mkdir()
        errors = self.errors()
        self.assertIn("extra.txt", errors)
        self.assertIn("missing: " + ARM, errors)

    def test_symbolic_link(self):
        path = self.dist / "linux.json"
        path.unlink()
        try:
            path.symlink_to(self.base / path.name)
        except OSError:
            self.skipTest("creating symlinks is not available to this process")
        self.assertIn("unsafe entry: 'linux.json'", self.errors())


if __name__ == "__main__":
    unittest.main()
