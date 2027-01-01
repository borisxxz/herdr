"""Portable hmux checks shared by local development and both CI providers."""
import argparse
from collections import Counter
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[1]
MODULES = (
    "scripts.test_package_windows_conpty",
    "scripts.test_sync_release_github_to_cnb",
    "scripts.test_hmux_release_workflow",
    "scripts.test_hmux_native",
    "scripts.test_hmux_platform_updates",
    "scripts.test_hmux_verify_set",
    "scripts.test_windows_input",
    "scripts.test_hmux_quick",
)

# Minimum passing cases per source module. Extend coverage without pinning
# the exact total, but never accept a silently removed or skipped suite.
RUST_MINIMUMS = {
    "direct_graphics": 6, "health": 6, "kitty_keyboard": 4, "metadata_tokens": 7,
    "terminal_effects": 2, "terminal_theme": 5, "thread_spawn": 1, "timer": 2,
}


def verify_rust_tests(output):
    """Validate the pinned Rust toolchain's single-threaded libtest output."""
    passed = re.findall(r"^test (\w+::\S+) \.\.\. ok$", output, re.MULTILINE)
    counts = Counter(name.partition("::")[0] for name in passed)
    if len(set(passed)) != len(passed) or any(
        counts[module] < minimum for module, minimum in RUST_MINIMUMS.items()
    ):
        raise ValueError("incomplete portable Rust test coverage")
    summary = (f"test result: ok. {len(passed)} passed; 0 failed; 0 ignored; "
               "0 measured; 0 filtered out;")
    lines = [line for line in output.splitlines() if line]
    if (len(lines) != len(passed) + 2 or not lines[-1].startswith(summary)
            or lines[0] != f"running {len(passed)} tests"):
        raise ValueError("missing or inconsistent portable Rust test result")


def rust_tests():
    # Validate workspace manifests without resolving registry dependencies or
    # running build.rs. Only the native matrix checks the full dependency graph.
    subprocess.run(["cargo", "metadata", "--offline", "--locked", "--no-deps", "--format-version=1"],
                   cwd=ROOT, stdout=subprocess.DEVNULL, check=True, timeout=60)
    with tempfile.TemporaryDirectory(prefix="hmux-rust-") as folder:
        runner = Path(folder).resolve() / ("tests.exe" if os.name == "nt" else "tests")
        subprocess.run(["rustc", "--edition=2021", "--test", "scripts/hmux_portable.rs",
                        "-o", str(runner)], cwd=ROOT, check=True, timeout=120)
        # A successful exit alone is insufficient: libtest also exits 0 when
        # no tests were discovered, and a test could exit the process early.
        run = subprocess.run([str(runner), "--test-threads=1", "--color=never", "--format=pretty"],
                             cwd=ROOT, stdout=subprocess.PIPE, text=True, encoding="utf-8", timeout=60)
        print(run.stdout, end="", flush=True)
        run.check_returncode()
        verify_rust_tests(run.stdout)


def metadata(root):
    if (root / "CHANGELOG.md").read_bytes() != (root / "docs/next/CHANGELOG.md").read_bytes():
        raise ValueError("CHANGELOG.md and docs/next/CHANGELOG.md differ")
    try:
        feed = json.loads((root / "latest.json").read_text(encoding="utf-8"))
        asset = feed["assets"]["windows-x86_64"]
        required = (feed["version"], asset["url"], asset["fallback_url"])
    except (KeyError, TypeError, ValueError) as exc:
        raise ValueError("invalid latest.json or missing Windows update fields") from exc
    if not all(isinstance(value, str) and value.strip() for value in required):
        raise ValueError("latest.json requires nonblank version, url and fallback_url strings")
    if "platform_updates" in feed:
        from scripts.hmux_platform_updates import validate
        from scripts.hmux_verify_set import json_object
        validate(json_object((root / "latest.json").read_bytes()))


class QuickResult(unittest.TextTestResult):
    # A skipped class adds one skip without incrementing testsRun.
    has_success = False

    def addSuccess(self, test):
        super().addSuccess(test)
        self.has_success = True


def tests():
    # Check discovery per module. A green suite must not hide an empty module
    # or a missing prerequisite such as Git Bash on Windows.
    for name in MODULES:
        print(f"Running {name}", file=sys.stderr, flush=True)
        try:
            suite = unittest.defaultTestLoader.loadTestsFromName(name)
            if not suite.countTestCases():
                raise ValueError(f"no tests discovered in {name}")
            result = unittest.TextTestRunner(resultclass=QuickResult).run(suite)
        except SystemExit as exc:
            raise ValueError(f"{name} exited before completing the checks") from exc
        if not result.wasSuccessful() or not result.has_success:
            raise ValueError(f"{name} failed or ran no active tests")


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("step", nargs="?", choices=("metadata", "tests", "rust"))
    step = parser.parse_args(argv).step
    try:
        if step in (None, "metadata"):
            metadata(ROOT)
        if step in (None, "tests"):
            tests()
        if step == "rust":
            rust_tests()
    except (OSError, ValueError, subprocess.SubprocessError) as exc:
        print(f"hmux quick checks failed: {exc}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
