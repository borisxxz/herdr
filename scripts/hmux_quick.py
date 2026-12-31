"""Portable hmux checks shared by local development and both CI providers."""
import argparse
import json
from pathlib import Path
import sys
import unittest


ROOT = Path(__file__).resolve().parents[1]
MODULES = (
    "scripts.test_package_windows_conpty",
    "scripts.test_sync_release_github_to_cnb",
    "scripts.test_hmux_release_workflow",
    "scripts.test_hmux_native",
    "scripts.test_hmux_verify_set",
    "scripts.test_windows_input",
    "scripts.test_hmux_quick",
)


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
    parser.add_argument("step", nargs="?", choices=("metadata", "tests"))
    step = parser.parse_args(argv).step
    try:
        if step != "tests":
            metadata(ROOT)
        if step != "metadata":
            tests()
    except (OSError, ValueError) as exc:
        print(f"hmux quick checks failed: {exc}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
