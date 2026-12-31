"""Build and test one trusted hmux commit on this host, without a CI service."""

from __future__ import annotations

import argparse
from contextlib import contextmanager
import gzip
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile

from scripts import package_windows_conpty as conpty_tools
from scripts.hmux_verify_set import CHECKS, archive_names, expected_binary_checks, source_release

ROOT = Path(__file__).resolve().parents[1]
RUST = "1.96.1"
ZIG = "0.16.0"
TARGETS = {
    "windows": {"windows-x86_64": "x86_64-pc-windows-msvc"},
    "linux": {
        "linux-x86_64": "x86_64-unknown-linux-gnu",
        "linux-x86_64-cli-musl": "x86_64-unknown-linux-musl",
    },
    "macos": {
        "macos-aarch64": "aarch64-apple-darwin",
        "macos-x86_64": "x86_64-apple-darwin",
    },
}
WINDOWS_FILTERS = (
    "client::gui::", "client::input::", "raw_input::tests::", "session_thread_guard",
    "config::io::tests::", "config::write::tests::",
    "remote::attach::tests::remote_release_asset", "i18n::tests::", "update::",
)


def require(ok, message):
    if not ok:
        raise ValueError(message)


def host():
    os_name = {"Linux": "linux", "Windows": "windows", "Darwin": "macos"}.get(platform.system())
    arch = platform.machine().lower()
    if arch == "amd64":
        arch = "x86_64"
    require(os_name and (arch == "x86_64" or (os_name == "macos" and arch == "arm64")),
            "requires a supported native host")
    return os_name, arch


def command(root, *args, capture=False, env=None, expected=0, timeout=None):
    result = subprocess.run(
        args, cwd=root, env=env, stdin=subprocess.DEVNULL, timeout=timeout,
        stdout=subprocess.PIPE if capture else None,
        stderr=subprocess.STDOUT if capture else None,
    )
    if result.returncode != expected:
        if capture and result.stdout:
            print(result.stdout.decode("utf-8", "replace")[-4096:], file=sys.stderr)
        raise ValueError(f"{args[0]} {args[1]} returned {result.returncode}, expected {expected}")
    return result.stdout.decode("utf-8", "replace").strip() if capture else ""


def output(root, *args, env=None):
    return command(root, *args, capture=True, env=env, timeout=90)


def runtime_env():
    """Release binaries must find their libraries outside the build SDK."""
    env = os.environ.copy()
    for name in list(env):
        if name in ("LD_LIBRARY_PATH", "LD_PRELOAD", "LD_AUDIT") or name.startswith("DYLD_"):
            del env[name]
    return env


def copy_source(source, commit, work):
    # Do not copy local changes, ignored files, build products or Git configuration.
    command(work, "git", "clone", "--quiet", "--local", "--no-hardlinks", "--no-checkout",
            str(source), "src")
    src = work / "src"
    command(src, "git", "-c", "core.autocrlf=false", "switch", "-q", "--detach", commit)
    clean_source(src, commit)
    return src


def clean_source(src, commit):
    require(output(src, "git", "rev-parse", "HEAD") == commit, "source revision changed")
    require(not output(src, "git", "status", "--porcelain", "--untracked-files=normal"),
            "source tree changed during validation")


def verify_tools(src, system, arch):
    tools = output(src, "rustc", "-vV").splitlines()
    triple = next(t for t in TARGETS[system].values()
                  if t.startswith("aarch64" if arch == "arm64" else "x86_64"))
    require("release: " + RUST in tools and "host: " + triple in tools,
            f"need Rust {RUST} for the native host {triple}")
    require(output(src, "cargo", "--version").startswith("cargo " + RUST + " "),
            f"need Cargo {RUST}")
    require(output(src, os.environ.get("ZIG", "zig"), "version") == ZIG, f"need Zig {ZIG}")
    for target in TARGETS[system].values():
        lib = Path(output(src, "rustc", "--print", "target-libdir", "--target", target))
        require(any(lib.glob("libstd-*.rlib")), f"missing Rust target {target}")
    if system != "windows":
        output(src, "cargo", "nextest", "--version")
    if system == "macos":
        require(output(src, "sysctl", "-in", "sysctl.proc_translated") in ("", "0"),
                "use native Python and a native terminal on Apple silicon")
        os.environ["SDKROOT"] = output(src, "xcrun", "--sdk", "macosx", "--show-sdk-path")
        os.environ["MACOSX_DEPLOYMENT_TARGET"] = "13.0"


STRICT_TESTS = """
import sys, unittest
suite = unittest.TestSuite()
for name in sys.argv[1:]:
    cases = unittest.defaultTestLoader.loadTestsFromName(name)
    if not cases.countTestCases():
        sys.exit(f"no tests discovered in {name}")
    suite.addTest(cases)
result = unittest.TextTestRunner().run(suite)
sys.exit(0 if result.wasSuccessful() and result.testsRun and not result.skipped else 1)
"""


def metadata(src):
    require((src / "CHANGELOG.md").read_bytes() == (src / "docs/next/CHANGELOG.md").read_bytes(),
            "changelogs disagree")
    manifest = json.loads((src / "latest.json").read_bytes())
    asset = manifest["assets"]["windows-x86_64"]
    require(manifest["version"] and asset["url"] and asset["fallback_url"], "invalid update feed")
    env = os.environ.copy()
    if os.name == "nt":
        # Some project revisions locate Git Bash via the cmd/git.exe layout.
        # Normalize PATH for the test process only, never for the whole host.
        for install in Path(shutil.which("git")).resolve().parents:
            if (install / "bin/bash.exe").is_file() and (install / "cmd/git.exe").is_file():
                env["PATH"] = str(install / "cmd") + os.pathsep + env["PATH"]
                break
    command(src, sys.executable, "-B", "-c", STRICT_TESTS, "scripts.test_package_windows_conpty",
            "scripts.test_sync_release_github_to_cnb", "scripts.test_hmux_release_workflow", env=env)


def smoke(src, binary, version, system):
    check_version(src, binary, version)
    message = command(src, binary, "--gui", env={**runtime_env(), "HERDR_DISABLE_GUI": "1"},
                      capture=True, expected=1, timeout=30)
    require("HERDR_DISABLE_GUI" in message, "missing GUI disable diagnostic")
    command(src, binary, "--gui", "--tui", capture=True, env=runtime_env(), expected=2, timeout=30)
    if system == "windows":
        command(src, "powershell.exe", "-NoProfile", "-NonInteractive", "-Command",
                "$ErrorActionPreference='Stop';$tokens=$null;$e=$null;"
                "[void][Management.Automation.Language.Parser]::ParseFile("
                "(Resolve-Path -LiteralPath 'distribution/install.ps1').Path,"
                "[ref]$tokens,[ref]$e);if($e.Count -ne 0){exit 1}")


def check_version(src, binary, version):
    require(output(src, binary, "--version", env=runtime_env()) == "herdr " + version,
            "binary version mismatch")


def check_test_summary(text, nextest):
    if nextest:
        pattern = r"(?m)^.*\bSummary\s+\[[^\]]+\]\s+[1-9]\d* tests? run: [1-9]\d* passed\b"
    else:
        pattern = r"(?m)^test result: ok\. [1-9]\d* passed; 0 failed;"
    require(re.search(pattern, text), "no successful Rust tests found in the runner output")


def native_checks(src, version, system):
    debug = src / "target/debug" / ("herdr.exe" if system == "windows" else "herdr")
    tests = (["test", "--locked", "--bin", "herdr", "--", "--test-threads=1", *WINDOWS_FILTERS]
             if system == "windows" else
             ["nextest", "run", "--locked", "--bin", "herdr", "--status-level", "leak",
              "--final-status-level", "slow", "--failure-output", "final", "--success-output", "never"])
    steps = {
        "fmt": ["fmt", "--check"],
        "metadata": lambda: metadata(src),
        "clippy_gui": ["clippy", "--all-targets", "--locked", "--", "-D", "warnings"],
        "clippy_cli": ["clippy", "--no-default-features", "--locked", "--", "-D", "warnings"],
        "build_cli": ["build", "--locked", "--no-default-features"],
        "build_gui": ["build", "--locked"],
        "smoke": lambda: smoke(src, debug, version, system),
        "cli_language": ["test", "--locked", "--test", "cli_language"],
        "unit": tests,
    }
    require(set(steps) == set(CHECKS), "native check list changed")
    done = {}
    for key, step in steps.items():
        print(f"Checking {key}", flush=True)
        if callable(step):
            step()
        elif key in ("cli_language", "unit"):
            # cargo test exits successfully even when a filter selects zero tests.
            text = command(src, "cargo", *step, capture=True,
                           env={**os.environ, "CARGO_TERM_COLOR": "never", "NO_COLOR": "1"})
            print(text, flush=True)
            check_test_summary(text, step[0] == "nextest")
        else:
            command(src, "cargo", *step)
        done[key] = True
    return done


def inspect_unix(src, binary, target, arch, version):
    if target.endswith("darwin"):
        cpu = "arm64" if target.startswith("aarch64") else "x86_64"
        require(output(src, "xcrun", "lipo", "-archs", binary) == cpu, "Mach-O CPU mismatch")
        linked = output(src, "xcrun", "otool", "-L", binary).splitlines()[1:]
        require(linked and all(lib.strip().startswith(("/usr/lib/", "/System/Library/"))
                               for lib in linked), "non-system macOS library")
        loads = output(src, "xcrun", "otool", "-l", binary)
        blocks = [b for b in re.split(r"(?m)^Load command \d+\s*$", loads)
                  if re.search(r"(?m)^\s*cmd LC_BUILD_VERSION\s*$", b)]
        require(len(blocks) == 1 and re.search(r"(?mi)^\s*platform\s+(macos|1)\s*$", blocks[0]),
                "expected a macOS build")
        require(re.search(r"(?m)^\s*minos\s+13\.0(?:\.0)?\s*$", blocks[0]),
                "unexpected macOS deployment target")
        if cpu != arch:
            return "cross-compiled, architecture and linkage only"
    elif target.endswith("musl"):
        description = output(src, "file", "-b", binary).lower()
        require("statically linked" in description or "static-pie linked" in description,
                "expected a static musl executable")
    else:
        require("not found" not in output(src, "ldd", binary, env=runtime_env()), "missing Linux shared library")
        symbols = output(src, "readelf", "--version-info", binary)
        versions = [tuple(map(int, v.split("."))) for v in re.findall(r"GLIBC_(\d+(?:\.\d+)+)", symbols)]
        require(versions and max(versions) <= (2, 39), "unsupported glibc requirement")
    check_version(src, binary, version)
    return "native version and linkage"


def unix_archive(binary, archive):
    info = tarfile.TarInfo("herdr")
    info.mode = 0o755
    info.size = binary.stat().st_size
    with archive.open("xb") as dest, gzip.GzipFile(filename="", fileobj=dest, mode="wb", mtime=0) as gz:
        with tarfile.open(fileobj=gz, mode="w") as out, binary.open("rb") as data:
            out.addfile(info, data)


def release_flags(work, windows):
    """Map temporary source/cache paths without accepting ambient Cargo flags."""
    if windows:
        # Keep the existing MSVC dependency flags and cache keys. The build
        # root can be held fixed separately with --work-dir.
        home = os.environ["USERPROFILE"]
        require("\x1f" not in home, "unexpected Cargo argument separator in profile")
        return "\x1f".join(["-C", "target-feature=+crt-static",
                            "--remap-path-prefix=" + home + r"=C:\herdr-build"])
    cargo = Path(os.environ.get("CARGO_HOME") or Path.home() / ".cargo")
    require(cargo.is_absolute(), "CARGO_HOME must be absolute for release builds")
    locations = [(work, "/build/hmux"), (cargo, "/build/cargo")]
    flags = []
    prefixes = {}
    for path, replacement in locations:
        for prefix in (str(path), str(path.resolve())):
            require("\x1f" not in prefix, "unexpected Cargo argument separator in path")
            prefixes[prefix] = replacement
    # rustc uses the last matching prefix. Map nested roots after their parents.
    for prefix in sorted(prefixes, key=len):
        flags.append(f"--remap-path-prefix={prefix}={prefixes[prefix]}")
    return "\x1f".join(flags)


def build(src, work, system, arch, version, conpty):
    staged = work / "packages"
    staged.mkdir()
    results = {}
    checks = {}
    for suffix, target in TARGETS[system].items():
        print("Building", target, flush=True)
        env = dict(os.environ)
        flags = ["--no-default-features"] if target.endswith("musl") else []
        windows = system == "windows"
        env["CARGO_ENCODED_RUSTFLAGS"] = release_flags(work, windows)
        if windows:
            # Apply the linker option only to the final binary. Build scripts and
            # third-party libraries must retain their own link configuration.
            command(src, "cargo", "rustc", "--release", "--locked", "--target", target,
                    "-p", "herdr", "--bin", "herdr", "--", "-C", "link-arg=/Brepro", env=env)
        else:
            command(src, "cargo", "build", "--release", "--locked", "--target", target, *flags, env=env)
        binary = src / "target" / target / "release" / ("herdr.exe" if windows else "herdr")
        name = f"herdr-v{version}-{suffix}" + (".zip" if windows else ".tar.gz")
        dest = staged / name
        if windows:
            check_version(src, binary, version)
            pkg = work / "Microsoft.Windows.Console.ConPTY.nupkg"
            if conpty:
                shutil.copyfile(conpty, pkg)
            command(src, "powershell.exe", "-NoProfile", "-NonInteractive", "-File",
                    "scripts/package_windows_conpty.ps1", "-HerdrExe", binary,
                    "-PackagePath", pkg, "-StageDir", work / "stage", "-OutputPath", dest)
            require((src / "packaging/windows/conpty.json").read_bytes()
                    == (ROOT / "packaging/windows/conpty.json").read_bytes(),
                    "use the smoke-test tools matching the source ConPTY metadata")
            command(ROOT, sys.executable, "-B", "-m", "scripts.check_hmux_windows",
                    dest, "--exe", binary, "--version", version)
            checks[name] = "native version, ConPTY and isolated smoke"
        else:
            checks[name] = inspect_unix(src, binary, target, arch, version)
            unix_archive(binary, dest)
        with dest.open("rb") as f:
            digest = hashlib.file_digest(f, "sha256").hexdigest()
        (staged / (name + ".sha256")).write_bytes(f"{digest}  {name}\n".encode("ascii"))
        results[name] = digest
    require(set(results) == set(archive_names(version, system)), "unexpected build matrix")
    require(checks == expected_binary_checks(version, system, arch), "incomplete binary verification")
    return staged, results, checks


@contextmanager
def build_environment(offline):
    """Isolate the tool invocation without modifying the caller's configuration."""
    previous = os.environ.copy()
    try:
        for name in previous:
            if (name.startswith(("GH_", "GITHUB_", "CNB_", "GIT_", "HERDR_", "CARGO_PROFILE_"))
                    or name in {"CARGO_ENCODED_RUSTFLAGS", "CARGO_REGISTRY_TOKEN", "RUSTFLAGS",
                                "RUSTC_WRAPPER", "RUSTC_WORKSPACE_WRAPPER", "RUSTDOCFLAGS",
                                "CARGO_BUILD_RUSTC_WRAPPER", "CARGO_BUILD_RUSTC_WORKSPACE_WRAPPER",
                                "CARGO_BUILD_RUSTFLAGS", "CARGO_BUILD_RUSTC", "RUSTC"}
                    or re.fullmatch(r"CARGO_(?:REGISTRIES_.+_TOKEN|TARGET_.+_(?:RUNNER|RUSTFLAGS))", name)):
                del os.environ[name]
        os.environ.update(GIT_NO_REPLACE_OBJECTS="1", GIT_NO_LAZY_FETCH="1", GIT_TERMINAL_PROMPT="0")
        if offline:
            allowed = previous.get("GIT_ALLOW_PROTOCOL", "file").split(":")
            require("file" in allowed, "local Git copies require the file protocol")
            os.environ.update(CARGO_NET_OFFLINE="true", GIT_ALLOW_PROTOCOL="file")
        elif "GIT_ALLOW_PROTOCOL" in previous:
            os.environ["GIT_ALLOW_PROTOCOL"] = previous["GIT_ALLOW_PROTOCOL"]
        yield
    finally:
        os.environ.clear()
        os.environ.update(previous)


def verify_inputs(args, system, release):
    if args.conpty is not None:
        require(system == "windows", "--conpty applies only to Windows")
        require(args.conpty.is_file(), "ConPTY package not found")
        require(conpty_tools.sha256_file(args.conpty) == release.metadata["package"]["sha256"],
                "ConPTY package hash mismatch before build")
    if args.offline:
        packages = Path(os.environ.get("LIBGHOSTTY_VT_ZIG_SYSTEM_DIR", ""))
        require(packages.is_absolute() and packages.is_dir() and any(packages.iterdir()),
                "offline builds need LIBGHOSTTY_VT_ZIG_SYSTEM_DIR with the Zig packages")
        require(system != "windows" or args.conpty is not None, "offline Windows builds need --conpty PATH")
    require(not os.environ.get("CARGO_BUILD_TARGET"), "unset CARGO_BUILD_TARGET for native tests")


def resolve_cargo(src, system, offline):
    for suffix, triple in TARGETS[system].items():
        flags = ["--no-default-features"] if suffix.endswith("-musl") else []
        if offline:
            flags.append("--offline")
        command(src, "cargo", "metadata", "--format-version", "1", "--locked",
                "--filter-platform", triple, *flags, capture=True)


def resolve_zig(src, system):
    """Resolve the same vendored graph as build.rs without building the terminal library."""
    folder = src / "vendor/libghostty-vt"
    version = (folder / "VERSION").read_text(encoding="utf8").strip()
    system_dir = os.environ["LIBGHOSTTY_VT_ZIG_SYSTEM_DIR"]
    extra = []
    if system == "windows" and "LIBGHOSTTY_VT_WINDOWS_LIBC" in os.environ:
        libc = Path(os.environ["LIBGHOSTTY_VT_WINDOWS_LIBC"])
        require(libc.is_absolute() and libc.is_file(), "expected an absolute path to the Windows libc file")
        extra = ["--libc", str(libc)]
    for triple in TARGETS[system].values():
        zig_target = triple.replace("-unknown-", "-").replace("-pc-", "-").replace("-apple-darwin", "-macos")
        print("Resolving Zig dependencies for", zig_target, flush=True)
        command(folder, os.environ.get("ZIG", "zig"), "build", "--prefix", src.parent / "zig-out",
                "-Demit-lib-vt", "-Doptimize=ReleaseFast", "-Dsimd=true", "-Dtarget=" + zig_target,
                "-Dversion-string=" + version, "-Demit-xcframework=false", *extra,
                "--system", system_dir, "-j1", "--help", capture=True)


@contextmanager
def scratch_directory(path):
    if path is None:
        with tempfile.TemporaryDirectory(prefix="hmux-") as tmp:
            yield Path(tmp).resolve()
        return
    # No recursive deletion at a user-supplied path. A failed build also keeps
    # its evidence. A pre-existing directory is never adopted.
    path.mkdir(mode=0o700, parents=True, exist_ok=False)
    yield path


def run(args):
    system, arch = host()
    source = args.source.resolve(strict=True)
    release = source_release(source, args.commit)
    version = release.version
    print(f"herdr {version} | {system} {arch} | {args.commit}", flush=True)
    if args.plan:
        print("Native checks:", ", ".join(CHECKS))
        print("Targets:", ", ".join(TARGETS[system].values()))
        return
    preflight = getattr(args, "preflight", False)
    if not preflight:
        require(args.dist is not None and not os.path.lexists(args.dist), "--dist must be a new output directory")
        require(not args.dist.resolve().is_relative_to(source), "keep --dist outside the source repository")
    scratch = getattr(args, "work_dir", None)
    if scratch is not None:
        require(scratch.is_absolute() and not os.path.lexists(scratch),
                "--work-dir must be a new absolute directory")
        scratch = scratch.resolve()
        require(not scratch.is_relative_to(source), "keep --work-dir outside the source repository")
        if not preflight:
            require(not args.dist.resolve().is_relative_to(scratch)
                    and not scratch.is_relative_to(args.dist.resolve()), "use separate work and output paths")
    verify_inputs(args, system, release)
    with build_environment(args.offline), scratch_directory(scratch) as work:
        src = copy_source(source, args.commit, work)
        os.environ.update(CARGO_TARGET_DIR=str(src / "target"), LIBGHOSTTY_VT_OPTIMIZE="ReleaseFast",
                          CARGO_PROFILE_DEV_DEBUG="1", CARGO_PROFILE_TEST_DEBUG="1",
                          LIBGHOSTTY_VT_SIMD="true", ZIG_GLOBAL_CACHE_DIR=str(work / "zig-global"),
                          LC_ALL="C", PYTHONDONTWRITEBYTECODE="1")
        verify_tools(src, system, arch)
        if args.offline or preflight:
            resolve_cargo(src, system, args.offline)
        if args.offline:
            resolve_zig(src, system)
        if preflight:
            metadata(src)
            clean_source(src, args.commit)
            print("Preflight passed. No application build or release approval.")
            return
        done = native_checks(src, version, system)
        staged, artifacts, checks = build(src, work, system, arch, version, args.conpty)
        clean_source(src, args.commit)
        if system == "windows" and release.windows_pin:
            require(list(artifacts.values()) == [release.windows_pin],
                    "rebuilt Windows archive differs from latest.json; preserve the pinned original")
        report = dict(schema=1, platform=system, host_arch=arch, version=version, commit=args.commit,
                      rustc=RUST, zig=ZIG, checks=done, archives=artifacts, binary_checks=checks)
        args.dist.mkdir(parents=True, exist_ok=False)
        for item in staged.iterdir():
            shutil.copyfile(item, args.dist / item.name)
        (args.dist / (system + ".json")).write_text(json.dumps(report, indent=2) + "\n", encoding="utf8")
        print("Local build complete. Verify all platforms together before publishing.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", type=Path, default=ROOT, help="local trusted Git repository")
    parser.add_argument("--commit", required=True, help="full commit, identical on every builder")
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--plan", action="store_true", help="show targets without checking installed tools")
    mode.add_argument("--preflight", action="store_true",
                      help="check tools, input files, Cargo dependencies and metadata before compiling")
    parser.add_argument("--offline", action="store_true", help="require cached Cargo and Zig inputs")
    parser.add_argument("--conpty", type=Path, help="local pinned Windows ConPTY NuGet package")
    parser.add_argument("--work-dir", type=Path,
                        help="new absolute directory for a stable build path; preserved after exit")
    mode.add_argument("--dist", type=Path, help="build in isolation and write to a new directory")
    try:
        run(parser.parse_args())
    except (OSError, ValueError, KeyError, subprocess.TimeoutExpired) as exc:
        parser.exit(1, f"Native build stopped: {exc}\n")


if __name__ == "__main__":
    main()
