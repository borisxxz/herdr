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

    def test_explicit_scratch_is_exclusive_and_never_removed(self):
        scratch = self.home / "chosen path"
        with native.scratch_directory(scratch) as path:
            self.assertEqual(path, scratch)
            (path / "keep").write_text("test", encoding="ascii")
        with self.assertRaises(FileExistsError), native.scratch_directory(scratch):
            self.fail("adopted an existing folder")
        self.assertEqual((scratch / "keep").read_text(), "test")

    def test_overlapping_work_and_results_rejected_before_build(self):
        rev = self.repository()
        for work, out in [(self.src / "x", self.out), (self.out, self.out / "zip"),
                          (self.out / "job", self.out), (Path("relative"), self.out)]:
            args = argparse.Namespace(source=self.src, commit=rev, work_dir=work, dist=out,
                                      conpty=None, offline=False, plan=False)
            with self.subTest(work=work), self.assertRaisesRegex(ValueError, "work"):
                native.run(args)
        self.assertFalse(self.out.exists())

    def test_release_paths_use_controlled_flags_and_keep_nested_roots_last(self):
        cargo = self.home / "cargo cache"
        os.environ.update(CARGO_HOME=str(cargo), RUSTFLAGS="untrusted", CARGO_ENCODED_RUSTFLAGS="other")
        args = native.release_flags(self.home, False).split("\x1f")
        self.assertEqual(args, [f"--remap-path-prefix={self.home}=/build/hmux",
                                f"--remap-path-prefix={cargo}=/build/cargo"])
        for invalid in ("relative", str(self.home) + "\x1farg"):
            os.environ["CARGO_HOME"] = invalid
            with self.assertRaises(ValueError):
                native.release_flags(self.home, False)

    def test_windows_repro_applies_to_final_link_only(self):
        os.environ["USERPROFILE"] = r"C:\Users\Build Account"
        with mock.patch.object(native, "command", side_effect=ValueError("stop after build")) as cmd:
            with self.assertRaisesRegex(ValueError, "stop after build"):
                native.build(self.src, self.home, "windows", "x86_64", "0.10.9", None)
        self.assertEqual(cmd.call_args.args[1:], (
            "cargo", "rustc", "--release", "--locked", "--target", "x86_64-pc-windows-msvc",
            "-p", "herdr", "--bin", "herdr", "--", "-C", "link-arg=/Brepro",
        ))
        flags = cmd.call_args.kwargs["env"]["CARGO_ENCODED_RUSTFLAGS"].split("\x1f")
        self.assertEqual(flags, ["-C", "target-feature=+crt-static",
                                 r"--remap-path-prefix=C:\Users\Build Account=C:\herdr-build"])

    def test_ci_keeps_both_features_and_real_test_runners(self):
        for system in native.TARGETS:
            with self.subTest(system=system), mock.patch.object(native, "metadata"), \
                    mock.patch.object(native, "smoke") as smoke, mock.patch.object(native, "command") as cmd:
                cmd.return_value = ("test result: ok. 1 passed; 0 failed; 0 ignored;\n"
                                    "Summary [ 0.314s] 1 test run: 1 passed\n")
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
                    self.assertEqual(steps[-1], ("test", "--locked", "--bin", "herdr", "--",
                                                 "--test-threads=1", *native.WINDOWS_FILTERS))
                smoke.assert_called_once()

    def test_windows_ci_matches_native_input_coverage(self):
        filters = native.WINDOWS_FILTERS
        self.assertCountEqual(filters, (
            "client::gui::", "client::input::", "raw_input::tests::", "session_thread_guard",
            "config::io::tests::", "config::write::tests::",
            "remote::attach::tests::remote_release_asset", "i18n::tests::", "update::",
        ))
        workflow = (native.ROOT / ".github/workflows/hmux-ci.yml").read_text(encoding="utf-8")
        marker = "      - name: Run targeted unit tests (Windows)\n"
        self.assertEqual(workflow.count(marker), 1)
        step = workflow.split(marker)[1].split("\n      - name:", 1)[0]
        settings, command = step.split("        run: |\n")
        self.assertEqual(settings.splitlines(), ["        if: matrix.kind == 'windows'", "        shell: pwsh"])
        clear_trace, command = command.split("\n", 1)
        self.assertEqual(clear_trace, "          $env:HERDR_WINDOWS_INPUT_TRACE_FILE = $null")
        # PowerShell requires the backtick to be the final character on the line.
        self.assertEqual(command.strip().split(" `\n            "),
                         ["cargo test --locked --bin herdr -- --test-threads=1", *filters])

    def test_metadata_cannot_pass_when_a_required_case_is_skipped(self):
        fixture = self.src / "test_probe.py"
        working = "import unittest\nclass Probe(unittest.TestCase):\n    def test_ok(self): pass\n"
        for line, status in [("", 0), ("    @unittest.skip('missing tool')\n    def test_x(self): pass\n", 1)]:
            fixture.write_text(working + line, encoding="utf8")
            native.command(self.src, sys.executable, "-B", "-c", native.STRICT_TESTS,
                           "test_probe", capture=True, expected=status)

    def test_metadata_rejects_missing_tests_even_if_other_modules_pass(self):
        (self.src / "test_empty.py").write_text("# no test cases\n", encoding="utf8")
        (self.src / "test_other.py").write_text(
            "import unittest\nclass Suite(unittest.TestCase):\n    def test_ok(self): pass\n",
            encoding="utf8")
        native.command(self.src, sys.executable, "-B", "-c", native.STRICT_TESTS,
                       "test_other", "test_empty", capture=True, expected=1)

    def test_cargo_success_with_no_selected_tests_is_rejected(self):
        for text, nextest in [("", False), ("test result: ok. 0 passed; 0 failed; 43 filtered out", False),
                              ("Summary [ 0.1s] 0 tests run: 0 passed", True)]:
            with self.subTest(output=text), self.assertRaisesRegex(ValueError, "no successful"):
                native.check_test_summary(text, nextest)
        native.check_test_summary("test result: ok. 114 passed; 0 failed; 1 ignored;", False)
        native.check_test_summary(" Summary [ 101.072s] 3824 tests run: 3824 passed, 12 skipped", True)

    def test_build_environment_local_only_and_restored(self):
        overrides = dict(HERDR_BUILD_CHANNEL="preview", HERDR_SESSION="fixture",
                         HERDR_WINDOWS_INPUT_TRACE_FILE="fixture",
                         CARGO_REGISTRY_TOKEN="fixture", CARGO_REGISTRIES_OTHER_TOKEN="fixture",
                         CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUNNER="fixture",
                         RUSTFLAGS="fixture", RUSTC_WRAPPER="fixture", GITHUB_TOKEN="fixture")
        os.environ.update(overrides)
        previous = os.environ.copy()
        with native.build_environment(True):
            self.assertEqual(os.environ["CARGO_NET_OFFLINE"], "true")
            self.assertEqual(os.environ["GIT_ALLOW_PROTOCOL"], "file")
            self.assertFalse(overrides.keys() & os.environ.keys())
        self.assertEqual(os.environ, previous)
        os.environ["GIT_ALLOW_PROTOCOL"] = ""
        with self.assertRaisesRegex(ValueError, "file protocol"), native.build_environment(True):
            self.fail("unexpectedly enabled local Git")
        self.assertEqual(os.environ["GIT_ALLOW_PROTOCOL"], "")

    def test_windows_package_rejected_before_source_copy(self):
        rev = self.repository()
        bad = self.home / "wrong.nupkg"
        bad.write_bytes(b"wrong file")
        args = argparse.Namespace(source=self.src, commit=rev, offline=True, conpty=bad,
                                  plan=False, dist=self.out)
        with mock.patch.object(native, "host", return_value=("windows", "x86_64")), \
                mock.patch.object(native, "copy_source") as clone, \
                self.assertRaisesRegex(ValueError, "hash mismatch before build"):
            native.run(args)
        clone.assert_not_called()
        self.assertFalse(self.out.exists())

    def test_preflight_checks_dependencies_without_building(self):
        rev = self.repository()
        args = argparse.Namespace(source=self.src, commit=rev, offline=False, conpty=None,
                                  plan=False, preflight=True, dist=None)
        with mock.patch.object(native, "verify_tools"), mock.patch.object(native, "metadata") as meta, \
                mock.patch.object(native, "resolve_cargo") as resolve, mock.patch.object(native, "build") as build:
            native.run(args)
            meta.assert_called_once()
            resolve.assert_called_once()
            build.assert_not_called()
        with mock.patch.object(native, "command") as cmd:
            native.resolve_cargo(self.src, "linux", True)
            self.assertEqual(cmd.call_count, 2)
            for call in cmd.call_args_list:
                self.assertIn("--offline", call.args)
                self.assertIn("--locked", call.args)
                self.assertEqual("--no-default-features" in call.args,
                                 "x86_64-unknown-linux-musl" in call.args)

    def test_linux_sdk_paths_only_used_for_build(self):
        os.environ.update(LD_LIBRARY_PATH="/some/sdk", LD_PRELOAD="test.so", LD_AUDIT="audit.so")
        with mock.patch.object(native, "output", side_effect=["libc", "GLIBC_2.39", "herdr 1.2.3"]) as tool:
            native.inspect_unix(self.src, "herdr", "x86_64-unknown-linux-gnu", "x86_64", "1.2.3")
            for i in (0, 2):
                env = tool.call_args_list[i].kwargs["env"]
                self.assertFalse({"LD_PRELOAD", "LD_LIBRARY_PATH", "LD_AUDIT"} & env.keys())
            self.assertEqual(os.environ["LD_LIBRARY_PATH"], "/some/sdk")

    def test_offline_zig_resolves_all_release_targets(self):
        zig = self.src / "vendor/libghostty-vt"
        zig.mkdir(parents=True)
        (zig / "VERSION").write_text("1.3.2-test\n", encoding="utf8")
        os.environ["LIBGHOSTTY_VT_ZIG_SYSTEM_DIR"] = str(self.home)
        libc = self.home / "libc.txt"
        libc.write_text("fixture", encoding="utf8")
        os.environ["LIBGHOSTTY_VT_WINDOWS_LIBC"] = str(libc)
        for os_name, targets in {
            "windows": ("x86_64-windows-msvc",),
            "linux": ("x86_64-linux-gnu", "x86_64-linux-musl"),
            "macos": ("aarch64-macos", "x86_64-macos"),
        }.items():
            with mock.patch.object(native, "command") as cmd:
                native.resolve_zig(self.src, os_name)
                self.assertEqual(cmd.call_count, len(targets))
                for target, call in zip(targets, cmd.call_args_list, strict=True):
                    self.assertEqual(call.args[0], zig)
                    self.assertEqual(call.args[-4:], ("--system", str(self.home), "-j1", "--help"))
                    self.assertIn("-Dtarget=" + target, call.args)
                    self.assertIn("-Dversion-string=1.3.2-test", call.args)
                    self.assertEqual(str(libc) in call.args, os_name == "windows")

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
