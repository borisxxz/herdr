"""Exercise the fork workflow's real release-label and matrix scripts without network access."""
import itertools
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import textwrap
import unittest


WORKFLOW = Path(__file__).resolve().parents[1] / ".github/workflows/hmux-release-artifacts.yml"


def step_script(name: str) -> str:
    text = WORKFLOW.read_text(encoding="utf-8")
    block = text.split(f"      - name: {name}\n", 1)[1].split("        run: |\n", 1)[1]
    lines = []
    for line in block.splitlines():
        if line.strip() and not line.startswith("          "):
            break
        lines.append(line)
    return textwrap.dedent("\n".join(lines))


class HmuxReleaseWorkflow(unittest.TestCase):
    def setUp(self):
        if os.name == "nt":
            git = shutil.which("git")
            if not git:
                self.skipTest("requires Git Bash")
            bash = Path(git).resolve().parents[1] / "bin/bash.exe"
            if not bash.exists():
                self.skipTest("requires Git Bash")
        else:
            bash = "bash"
        self.bash = bash

    def test_release_label_matches_source_before_packaging(self):
        script = step_script("Resolve release label")
        cases = [
            ("workflow_dispatch", "", "v0.10.7"),
            ("workflow_dispatch", "v0.10.7", "v0.10.7"),
            ("workflow_dispatch", "v0.10.9", None),
            ("push", "v0.10.7", "v0.10.7"),
            ("push", "v0.10.9", None),
        ]
        for (event, tag, expected), newline in itertools.product(cases, ("\n", "\r\n")):
            with self.subTest(event=event, tag=tag, newline=newline), tempfile.TemporaryDirectory() as tmp:
                root = Path(tmp)
                (root / "Cargo.toml").write_text(
                    '[package]\nname = "herdr"\nversion = "0.10.7"\n', encoding="utf-8", newline=newline
                )
                env = {
                    **os.environ,
                    "GITHUB_EVENT_NAME": event,
                    "GITHUB_REF": f"refs/tags/{tag}" if event == "push" else "refs/heads/hmux",
                    "GITHUB_REF_NAME": tag if event == "push" else "hmux",
                    "INPUT_TAG": tag if event == "workflow_dispatch" else "",
                    "GITHUB_OUTPUT": "output",
                }
                result = subprocess.run(
                    [self.bash, "--noprofile", "--norc", "-e", "-c", script],
                    cwd=root, env=env, text=True, capture_output=True, timeout=15,
                )
                if expected is None:
                    self.assertNotEqual(result.returncode, 0)
                    self.assertFalse((root / "output").exists())
                    self.assertIn("differs", result.stderr)
                else:
                    self.assertEqual(result.returncode, 0, result.stderr)
                    self.assertEqual((root / "output").read_text().strip(), f"tag={expected}")

    def test_desktop_build_is_pinned_without_changing_the_static_target(self):
        select = step_script("Select targets")
        python_code = select.split("<<'PY'\n", 1)[1].rsplit("\nPY", 1)[0]
        with tempfile.TemporaryDirectory() as tmp:
            result = subprocess.run(
                [sys.executable, "-c", python_code],
                cwd=tmp, env={**os.environ, "TARGET_FILTER": "", "GITHUB_OUTPUT": "output"},
                text=True, capture_output=True, timeout=15,
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            matrix = json.loads((Path(tmp) / "output").read_text().removeprefix("matrix="))
        targets = {entry["target"]: entry for entry in matrix["include"]}
        self.assertEqual(len(targets), 5)
        self.assertEqual(targets["x86_64-unknown-linux-gnu"]["os"], "ubuntu-24.04")
        self.assertEqual(targets["x86_64-unknown-linux-musl"]["features_args"], "--no-default-features")

    def test_actual_glibc_gate_rejects_newer_symbols(self):
        # Keep the real Bash comparison, including version sort. Stub only
        # readelf so this runs even without a Linux build on the test host.
        pack = step_script("Package & verify archive (Unix)")
        start = pack.index("glibc=$(")
        comparison = pack[start:pack.index("\nfi", start)]
        script = (
            "set -euo pipefail\n"
            'readelf() { printf "%s\\n" "Name: GLIBC_2.9" "Name: $SYMBOL"; }\n'
            + comparison
        )
        for symbol, ok in [("GLIBC_2.9", True), ("GLIBC_2.39", True), ("GLIBC_2.43", False)]:
            with self.subTest(symbol=symbol):
                result = subprocess.run(
                    [self.bash, "--noprofile", "--norc", "-c", script],
                    env={**os.environ, "SYMBOL": symbol}, text=True, capture_output=True, timeout=15,
                )
                self.assertEqual(result.returncode == 0, ok, result.stderr)
                self.assertIn(symbol, result.stdout)
