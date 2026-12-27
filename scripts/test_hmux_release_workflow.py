"""Exercise the fork's release workflow scripts without network access."""
import hashlib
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

    def run_publish(self, files, existing, *, targets=("windows-x86_64",), lookup_error="release not found"):
        # Stub gh in the shell so even unexpected invocations cannot reach a real release.
        script = r"""
        python3() { "$PYTHON" "$@"; }
        gh() {
          case "$1 $2" in
            "release view")
              if [[ ! -f remote.json ]]; then
                echo "$LOOKUP_ERROR" >&2
                return 1
              fi
              cat remote.json ;;
            "release upload"|"release create") echo "$2 ${*:3}" >> writes ;;
            *) exit 99 ;;
          esac
        }
        """ + step_script("Upload missing assets to GitHub Release")
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            artifacts = root / "all-artifacts"
            artifacts.mkdir()
            for name, data in files.items():
                (artifacts / name).write_bytes(data)
            if existing is not None:
                assets = [
                    {"name": name, "digest": "sha256:" + hashlib.sha256(data).hexdigest() if data is not None else None}
                    for name, data in existing.items()
                ]
                (root / "remote.json").write_text(json.dumps({"assets": assets}), encoding="ascii")
            matrix = {"include": [
                {"artifact_suffix": suffix, "kind": "windows" if suffix.startswith("windows") else "unix"}
                for suffix in targets
            ]}
            result = subprocess.run(
                [self.bash, "--noprofile", "--norc", "-c", script],
                cwd=root, text=True, capture_output=True, timeout=15,
                env={
                    **os.environ, "PYTHON": Path(sys.executable).as_posix(),
                    "LOOKUP_ERROR": lookup_error,
                    "GITHUB_EVENT_NAME": "workflow_dispatch", "INPUT_TAG": "v1.2.3",
                    "GITHUB_REPOSITORY": "example/offline", "BUILD_MATRIX": json.dumps(matrix),
                },
            )
            writes = root / "writes"
            return result, writes.read_text().splitlines() if writes.exists() else []

    def test_release_retry_checks_pinned_half_before_any_upload(self):
        win = "herdr-v1.2.3-windows-x86_64.zip"
        linux = "herdr-v1.2.3-linux-x86_64.tar.gz"
        digest = hashlib.sha256(b"build").hexdigest()
        files = {
            win: b"build", win + ".sha256": f"{digest}  {win}\r\n".encode(),
            linux: b"build", linux + ".sha256": f"{digest}  {linux}\n".encode(),
        }
        for name in (win, win + ".sha256"):
            for pinned in (b"previous build", None):
                with self.subTest(name=name, pinned=pinned):
                    result, writes = self.run_publish(
                        files, {name: pinned}, targets=("linux-x86_64", "windows-x86_64")
                    )
                    self.assertNotEqual(result.returncode, 0)
                    self.assertIn(name, result.stderr)
                    self.assertEqual(writes, [])

    def test_release_retry_preserves_complete_pairs_and_repairs_matching_halves(self):
        name = "herdr-v1.2.3-windows-x86_64.zip"
        sidecar = name + ".sha256"
        checksum = f"{hashlib.sha256(b'new').hexdigest()}  {name}\r\n".encode()
        files = {name: b"new", sidecar: checksum}
        old_checksum = f"{hashlib.sha256(b'old').hexdigest()}  {name}\r\n".encode()
        for existing, expected in [
            ({name: b"old", sidecar: old_checksum}, []),
            ({name: b"new"}, [sidecar]),
            ({sidecar: checksum}, [name]),
            ({}, [name, sidecar]),
        ]:
            with self.subTest(expected=expected):
                result, writes = self.run_publish(files, existing)
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertEqual([line.split()[2] for line in writes], ["all-artifacts/" + n for n in expected])

    def test_draft_requires_all_planned_archives_and_exact_checksums(self):
        name = "herdr-v1.2.3-windows-x86_64.zip"
        sidecar = name + ".sha256"
        digest = hashlib.sha256(b"archive").hexdigest()
        files = {name: b"archive", sidecar: f"{digest}  {name}\r\n".encode()}
        result, writes = self.run_publish(files, None, lookup_error="HTTP 503")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("HTTP 503", result.stderr)
        self.assertEqual(writes, [])
        for bad, targets in [
            ({name: b"archive"}, ("windows-x86_64",)),
            (dict(files, extra=b"unexpected"), ("windows-x86_64",)),
            ({**files, name: b"corrupt"}, ("windows-x86_64",)),
            ({**files, sidecar: f"{digest}  other.zip\n".encode()}, ("windows-x86_64",)),
            (files, ("windows-x86_64", "linux-x86_64")),
        ]:
            with self.subTest(files=bad, targets=targets):
                result, writes = self.run_publish(bad, None, targets=targets)
                self.assertNotEqual(result.returncode, 0)
                self.assertEqual(writes, [])
        result, writes = self.run_publish(files, None)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(len(writes), 1)
        self.assertIn(f"create v1.2.3 all-artifacts/{name} all-artifacts/{sidecar}", writes[0])
        self.assertIn("--draft", writes[0])
