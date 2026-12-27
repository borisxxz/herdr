"""Local regression tests for hmux_native. No builder, sign-in or network needed."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import sys
import tarfile
import tempfile
import unittest
from unittest import mock

from scripts import check_hmux_windows
from scripts import hmux_native as native
from scripts import hmux_verify_set as gate


class NativeChecks(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.home = Path(scratch.name).resolve()
        self.src = self.home / "trusted source"
        self.src.mkdir()
        self.out = self.home / "results"
        clean = {k: v for k, v in os.environ.items() if not k.startswith(("GIT_", "CARGO_"))}
        clean.update(GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull, GIT_ALLOW_PROTOCOL="file")
        env = mock.patch.dict(os.environ, clean, clear=True)
        env.start()
        self.addCleanup(env.stop)

    def repository(self):
        def git(*args):
            return native.output(self.src, "git", "-c", "user.name=Native Test",
                                 "-c", "user.email=fixture@localhost", *args)
        git("init", "-q")
        for name in (".gitignore", "Cargo.toml", "packaging/windows/conpty.json", "latest.json"):
            dest = self.src / name
            dest.parent.mkdir(exist_ok=True, parents=True)
            dest.write_bytes((native.ROOT / name).read_bytes())
        git("add", ".")
        git("commit", "-qm", "fixture")
        return git("rev-parse", "HEAD")

    def test_clean_source_is_detached_even_with_dirty_original(self):
        rev = self.repository()
        (self.src / "Cargo.toml").write_text("dirty")
        (self.src / "temp.txt").write_text("untracked")
        copy = native.copy_source(self.src, rev, self.home)
        self.assertEqual(native.output(copy, "git", "rev-parse", "--abbrev-ref", "HEAD"), "HEAD")
        self.assertNotEqual((copy / "Cargo.toml").read_text(), "dirty")
        self.assertFalse((copy / "temp.txt").exists())
        (copy / "latest.json").write_text("{}")
        with self.assertRaisesRegex(ValueError, "changed"):
            native.clean_source(copy, rev)

    def test_plan_and_failure_never_create_distribution(self):
        rev = self.repository()
        a = argparse.Namespace(commit=rev, source=self.src, dist=self.out, plan=True,
                               offline=False, conpty=None)
        with mock.patch.object(native, "verify_tools", side_effect=ValueError("missing")) as tools:
            native.run(a)
            tools.assert_not_called()
            a.plan = False
            with self.assertRaisesRegex(ValueError, "missing"):
                native.run(a)
            self.assertFalse(self.out.exists())
            self.out.mkdir()
            (self.out / "existing").write_text("keep")
            with self.assertRaisesRegex(ValueError, "new output"):
                native.run(a)
            self.assertEqual((self.out / "existing").read_text(), "keep")

    def test_matrix_is_complete(self):
        for system, targets in native.TARGETS.items():
            ext = ".zip" if system == "windows" else ".tar.gz"
            names = {"herdr-v1.2.3-" + suffix + ext for suffix in targets}
            self.assertEqual(names, set(gate.archive_names("1.2.3", system)))
        self.assertEqual(sum(map(len, native.TARGETS.values())), 5)

    def test_ci_keeps_both_features_and_real_test_runners(self):
        for system in native.TARGETS:
            with self.subTest(system=system), mock.patch.object(native, "metadata"), \
                    mock.patch.object(native, "smoke") as smoke, mock.patch.object(native, "command") as cmd:
                result = native.native_checks(self.src, "0.10.9", system)
                self.assertEqual(result, dict.fromkeys(gate.CHECKS, True))
                steps = [x.args[2:] for x in cmd.call_args_list]
                self.assertEqual(steps[0], ("fmt", "--check"))
                self.assertIn(("clippy", "--all-targets", "--locked", "--", "-D", "warnings"), steps)
                self.assertIn(("clippy", "--no-default-features", "--locked", "--", "-D", "warnings"), steps)
                self.assertLess(steps.index(("build", "--locked", "--no-default-features")),
                                steps.index(("build", "--locked")))
                self.assertIn(("test", "--locked", "--test", "cli_language"), steps)
                self.assertEqual(steps[-1][0], "test" if system == "windows" else "nextest")
                if system == "windows":
                    for item in native.WINDOWS_FILTERS:
                        self.assertIn(item, steps[-1])
                smoke.assert_called_once()

    def test_metadata_cannot_pass_when_a_required_case_is_skipped(self):
        fixture = self.src / "test_probe.py"
        working = "import unittest\nclass Probe(unittest.TestCase):\n    def test_ok(self): pass\n"
        for line, status in [("", 0), ("    @unittest.skip('missing tool')\n    def test_x(self): pass\n", 1)]:
            fixture.write_text(working + line, encoding="utf8")
            native.command(self.src, sys.executable, "-B", "-c", native.STRICT_TESTS,
                           "test_probe", capture=True, expected=status)

    def test_short_windows_usernames_do_not_match_unrelated_binary_text(self):
        for encoding in ("utf-8", "utf-16le"):
            for user in ("win", "user", "使用者"):
                profile = "D:\\People\\" + user
                check_hmux_windows.check_profile_paths(
                    r"USERPROFILE C:\Windows\System32\cmd.exe".encode(encoding), profile, user)
                for path in (profile, profile.replace("\\", "/"), "C:/Users/" + user + "/src"):
                    with self.assertRaisesRegex(RuntimeError, "profile path"):
                        check_hmux_windows.check_profile_paths(path.encode(encoding), profile, user)

    def test_failure_stops_before_build_and_test(self):
        with mock.patch.object(native, "metadata"), mock.patch.object(native, "command",
                side_effect=[None, ValueError("clippy failed")]) as cmd:
            with self.assertRaisesRegex(ValueError, "clippy failed"):
                native.native_checks(self.src, "0.10.9", "linux")
            self.assertEqual(cmd.call_count, 2)

    def test_linux_link_checks(self):
        for symbols, ok in [("GLIBC_2.9 GLIBC_2.39", True), ("GLIBC_2.40", False), ("none", False)]:
            with self.subTest(symbols=symbols), mock.patch.object(
                    native, "output", side_effect=["libc", symbols, "herdr 1.2.3"]):
                if ok:
                    native.inspect_unix(self.src, "herdr", "x86_64-unknown-linux-gnu", "x86_64", "1.2.3")
                else:
                    with self.assertRaisesRegex(ValueError, "glibc"):
                        native.inspect_unix(self.src, "herdr", "x86_64-unknown-linux-gnu", "x86_64", "1.2.3")
        with mock.patch.object(native, "output", return_value="dynamically linked"):
            with self.assertRaisesRegex(ValueError, "static"):
                native.inspect_unix(self.src, "herdr", "x86_64-unknown-linux-musl", "x86_64", "1.2.3")

    def test_windows_pin_mismatch_cannot_leave_a_passing_report(self):
        rev = self.repository()
        a = argparse.Namespace(source=self.src, commit=rev, offline=False, conpty=None,
                               plan=False, dist=self.out)
        release = gate.Release("1.2.3", {}, "a" * 64, None)
        fake = {"herdr-v1.2.3-windows-x86_64.zip": "b" * 64}
        with mock.patch.object(native, "host", return_value=("windows", "x86_64")), \
                mock.patch.object(native, "source_release", return_value=release), \
                mock.patch.object(native, "verify_tools"), mock.patch.object(native, "native_checks"), \
                mock.patch.object(native, "build", return_value=(self.home, fake, {})):
            with self.assertRaisesRegex(ValueError, "pinned original"):
                native.run(a)
        self.assertFalse(self.out.exists())

    def test_offline_build_requires_zig_inputs_before_copying_source(self):
        rev = self.repository()
        a = argparse.Namespace(source=self.src, commit=rev, offline=True, conpty=None,
                               plan=False, dist=self.out)
        os.environ.pop("LIBGHOSTTY_VT_ZIG_SYSTEM_DIR", None)
        with mock.patch.object(native, "copy_source") as clone:
            with self.assertRaisesRegex(ValueError, "Zig packages"):
                native.run(a)
            clone.assert_not_called()

    def test_cross_apple_binaries_always_check_abi_without_claiming_native_execution(self):
        for arch, other, triple in [("arm64", "x86_64", "x86_64"), ("x86_64", "arm64", "aarch64")]:
            calls = [other, "herdr:\n  /usr/lib/libSystem.B.dylib (compatibility version 1.0.0)",
                     "Load command 4\n  cmd LC_BUILD_VERSION\n platform MACOS\n minos 13.0"]
            with mock.patch.object(native, "output", side_effect=calls) as tool:
                result = native.inspect_unix(self.src, "herdr", triple + "-apple-darwin", arch, "1.2.3")
                self.assertIn("cross-compiled", result)
                self.assertEqual([x.args[2] for x in tool.call_args_list], ["lipo", "otool", "otool"])

    def test_mac_rejects_bad_arch_dependencies_and_minimum(self):
        for calls in [["arm64"], ["x86_64", "herdr:\n  /tmp/nonportable.dylib"],
                      ["x86_64", "herdr:\n  /usr/lib/libSystem.B.dylib",
                       "cmd LC_BUILD_VERSION\nplatform IOS\nminos 13.0"],
                      ["x86_64", "herdr:\n  /usr/lib/libSystem.B.dylib",
                       "cmd LC_BUILD_VERSION\nplatform 1\nminos 14.1"]]:
            with mock.patch.object(native, "output", side_effect=calls):
                with self.assertRaises(ValueError):
                    native.inspect_unix(self.src, "herdr", "x86_64-apple-darwin", "arm64", "1.2.3")

    def test_unix_archive_contains_only_the_executable(self):
        binary = self.src / "program"
        binary.write_bytes(b"fixture data")
        first, second = (self.home / n for n in ("one.tar.gz", "two.tar.gz"))
        native.unix_archive(binary, first)
        native.unix_archive(binary, second)
        self.assertEqual(first.read_bytes(), second.read_bytes())
        with tarfile.open(first) as tar:
            self.assertEqual(tar.getnames(), ["herdr"])
            self.assertEqual(tar.getmember("herdr").mode, 0o755)
            self.assertEqual(tar.extractfile("herdr").read(), binary.read_bytes())
        with self.assertRaises(FileExistsError):
            native.unix_archive(binary, first)

    def test_build_writes_a_checkable_report_and_locked_static_cli(self):
        rev = self.repository()
        version = gate.source_release(self.src, rev).version
        a = argparse.Namespace(source=self.src, commit=rev, offline=False, conpty=None,
                               plan=False, dist=self.out)
        builds = []

        def stub(src, *args, env):
            self.assertEqual(args[:4], ("cargo", "build", "--release", "--locked"))
            target = args[5]
            builds.append((target, args[6:]))
            binary = src / "target" / target / "release/herdr"
            binary.parent.mkdir(parents=True)
            binary.write_bytes(target.encode("ascii"))

        real = native.command

        def commands(src, *args, **kwargs):
            if args[:2] == ("cargo", "build"):
                return stub(src, *args, **kwargs)
            return real(src, *args, **kwargs)

        with mock.patch.object(native, "host", return_value=("linux", "x86_64")), \
                mock.patch.object(native, "command", side_effect=commands), \
                mock.patch.object(native, "verify_tools"), \
                mock.patch.object(native, "native_checks", return_value=dict.fromkeys(gate.CHECKS, True)), \
                mock.patch.object(native, "inspect_unix", return_value="native version and linkage"):
            native.run(a)
        self.assertEqual(builds, [("x86_64-unknown-linux-gnu", ()),
                                  ("x86_64-unknown-linux-musl", ("--no-default-features",))])
        data = json.loads((self.out / "linux.json").read_bytes())
        hashes = {n: hashlib.sha256((self.out / n).read_bytes()).hexdigest()
                  for n in gate.archive_names(version, "linux")}
        gate.check_report(self.out / "linux.json", rev, version, hashes)
        self.assertEqual(data["archives"], hashes)
        for name, digest in hashes.items():
            self.assertEqual((self.out / (name + ".sha256")).read_bytes(),
                             f"{digest}  {name}\n".encode("ascii"))


if __name__ == "__main__":
    unittest.main()
