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

from scripts import hmux_publish
from scripts import test_hmux_verify_set as fixtures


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


class GitBashTests(unittest.TestCase):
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


class HmuxReleaseWorkflow(GitBashTests):
    def test_only_explicit_full_builds_from_hmux_can_create_drafts(self):
        workflow = WORKFLOW.read_text(encoding="utf-8")
        build, draft = workflow.split("  github-draft:\n")
        self.assertNotIn("contents: write", build)
        self.assertEqual(workflow.count("contents: write"), 1)
        condition = draft.split("    if: >-\n", 1)[1].split("    concurrency:", 1)[0]
        self.assertEqual(" ".join(condition.split()), (
            "github.repository == 'borisxxz/herdr' && github.event_name == 'workflow_dispatch' && "
            "github.ref == 'refs/heads/hmux' && inputs.upload_to_release && "
            "inputs.tag_name != '' && inputs.target_filter == ''"
        ))
        self.assertIn("group: hmux-draft-${{ needs.plan.outputs.tag }}", draft)
        self.assertNotIn("gh release upload", workflow)
        self.assertNotIn("gh release edit", workflow)
        self.assertNotIn("--clobber", workflow)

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

    def test_target_filter_is_for_internal_builds_only(self):
        select = step_script("Select targets")
        code = select.split("<<'PY'\n", 1)[1].rsplit("\nPY", 1)[0]
        for target, upload, tag, count in [
            ("windows-x86_64", "false", "", 1),
            ("windows-x86_64", "true", "v0.10.9", 0),
            ("", "true", "", 0),
            ("", "true", "v0.10.9", 5),
            ("unknown", "false", "", 0),
        ]:
            with self.subTest(target=target, upload=upload, tag=tag), tempfile.TemporaryDirectory() as tmp:
                result = subprocess.run(
                    [sys.executable, "-c", code], cwd=tmp, text=True, capture_output=True, timeout=15,
                    env={**os.environ, "TARGET_FILTER": target, "REQUEST_UPLOAD": upload,
                         "INPUT_TAG": tag, "GITHUB_OUTPUT": "output"},
                )
                output = Path(tmp, "output")
                self.assertEqual(result.returncode == 0, bool(count), result.stderr)
                self.assertEqual(output.exists(), bool(count))
                if count:
                    self.assertEqual(len(json.loads(output.read_text().removeprefix("matrix="))["include"]), count)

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


class HmuxPublishWorkflow(fixtures.ReleaseFixtures, GitBashTests):
    tag = "v" + fixtures.VERSION
    win = fixtures.WINDOWS

    @classmethod
    def setUpClass(cls):
        super().setUpClass()
        # Like a manual backfill, the verifier is from a different revision
        # than the tested tag. Never import the verifier from the source ref.
        scripts = cls.repo / "scripts"
        scripts.mkdir()
        for name in ("__init__.py", "hmux_publish.py", "hmux_verify_set.py", "package_windows_conpty.py"):
            shutil.copyfile(Path(__file__).with_name(name), scripts / name)
        cls.git("update-ref", "HEAD", cls.commit)
        cls.git("-c", "user.name=Test", "-c", "user.email=test@example.invalid",
                "tag", "-a", cls.tag, "-m", "fixture", cls.commit)
        cls.later = cls.snapshot(fixtures.manifest("0.10.7", "0" * 64, "9" * 64),
                                 message="later registration conflicts with the tagged pin")
        cls.git("update-ref", "HEAD", cls.other)
        (cls.repo / "latest.json").write_text("not the tagged manifest")

    def setUp(self):
        super().setUp()
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.work = shutil.copytree(self.repo, Path(tmp.name, "work"))
        self.dist = shutil.copytree(self.base, self.work / "all-artifacts", ignore=shutil.ignore_patterns("*.json"))

    def shell(self, script, **settings):
        env = {k: v for k, v in os.environ.items() if not k.startswith(("GH_", "GITHUB_", "GIT_", "PYTHON"))}
        env.update(GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull, GIT_ALLOW_PROTOCOL="file",
                   PYTHON=Path(sys.executable).as_posix(), GITHUB_REPOSITORY="example/offline",
                   GH_TOKEN="fixture", **settings)
        return subprocess.run([self.bash, "--noprofile", "--norc", "-c", script],
                              cwd=self.work, text=True, capture_output=True, timeout=25, env=env)

    def publish(self, assets=None, *, commit=None, tag=None, remote_tag=None, error="release not found",
                status=None, partial_output=""):
        # Exercise the actual Bash step. Only gh is stubbed, even on failure.
        stub = r"""
        python3() { [[ -z "${GH_TOKEN:-}" ]] || return 99; "$PYTHON" "$@"; }
        gh() {
          case "$1 $2" in
            "release view")
              [[ "$6 $7" == "--json tagName,isDraft,isPrerelease,assets" ]] || exit 98
              if [[ ! -f remote.json ]]; then
                printf '%s' "$PARTIAL_OUTPUT"
                printf '%s\n' "$LOOKUP_ERROR" >&2
                return 1
              fi
              cat remote.json ;;
            "release upload"|"release create") echo "$2 ${*:3}" >> writes ;;
            *) exit 99 ;;
          esac
        }
        """
        remote = self.work / "remote.json"
        written = self.work / "writes"
        written.unlink(missing_ok=True)
        if assets is None:
            remote.unlink(missing_ok=True)
        else:
            if status is None:
                status = {"isDraft": True, "isPrerelease": False}
            remote.write_text(json.dumps({"tagName": remote_tag or self.tag, "assets": assets, **status}),
                              encoding="ascii")
        result = self.shell(stub + step_script("Create or verify draft"), PARTIAL_OUTPUT=partial_output,
                            LOOKUP_ERROR=error, BUILD_COMMIT=commit or self.commit, TAG=tag or self.tag)
        return result, written.read_text().splitlines() if written.exists() else []

    def rejected(self, message, *args, **kwargs):
        result, writes = self.publish(*args, **kwargs)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn(message, result.stderr)
        self.assertEqual(writes, [])

    def asset(self, name, data=None):
        if data is None:
            data = (self.base / name).read_bytes()
        return {"name": name, "state": "uploaded", "size": len(data),
                "digest": "sha256:" + hashlib.sha256(data).hexdigest()}

    def rebuild_windows(self):
        # An independently packaged, structurally valid ZIP with a different executable.
        exe = self.files["herdr.exe"] + b"rebuilt"
        path = self.dist / self.win
        fixtures.write_windows(path, {**self.files, "herdr.exe": exe})
        digest = hashlib.sha256(path.read_bytes()).hexdigest()
        self.assertNotEqual(digest, self.pin)
        (self.dist / (self.win + ".sha256")).write_bytes(f"{digest}  {self.win}\n".encode())

    def test_windows_plan_only_emits_verified_public_files(self):
        folder = self.work / "windows"
        folder.mkdir()
        pair = [self.win, self.win + ".sha256"]
        for name in [*pair, "windows.json"]:
            shutil.copyfile(self.base / name, folder / name)

        def plan(assets=None):
            existing = None if assets is None else json.dumps({
                "tagName": self.tag, "isDraft": True, "isPrerelease": False, "assets": assets,
            }).encode()
            return hmux_publish.plan_uploads(self.work, self.commit, self.tag, folder, existing,
                                             windows_only_sha256=self.pin)

        with self.assertRaisesRegex(ValueError, "missing or unexpected"):
            hmux_publish.plan_uploads(self.work, self.commit, self.tag, folder, None)
        self.assertEqual(plan(), [folder / name for name in pair])
        complete = [self.asset(name) for name in pair]
        self.assertEqual(plan(complete), [])
        for assets in (complete[:1], [dict(complete[0], digest="sha256:" + "a" * 64), complete[1]],
                       [dict(complete[0], size=1), complete[1]],
                       [*complete, self.asset("windows.json")]):
            with self.subTest(names=[a["name"] for a in assets]), self.assertRaises(ValueError):
                plan(assets)
        (folder / "windows.json").unlink()
        with self.assertRaisesRegex(ValueError, "windows.json"):
            plan()

    def test_matrix_checkout_is_locked_and_a_moved_tag_or_wrong_version_is_rejected(self):
        workflow = WORKFLOW.read_text(encoding="utf-8")
        self.assertIn("ref: ${{ needs.plan.outputs.commit }}", workflow)
        self.assertIn("ref: ${{ github.sha }}", workflow)
        self.assertEqual(workflow.count("persist-credentials: false"), 3)
        result = self.shell(step_script("Lock build commit"), GITHUB_OUTPUT="locked")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual((self.work / "locked").read_text().strip(), "commit=" + self.other)
        for commit in (self.other, self.commit):
            result = self.shell(step_script("Verify build commit"), BUILD_COMMIT=commit)
            self.assertEqual(result.returncode == 0, commit == self.other, result.stderr)
        self.rejected("does not point", [], commit=self.other)
        self.rejected("build version", [], tag="v0.10.8")
        self.rejected("unexpected GitHub Release tag", [], remote_tag="v0.10.8")
        self.rejected("HTTP 503", error="HTTP 503")
        self.rejected("HTTP 503", error="release not found\nHTTP 503")
        self.rejected("release not found", partial_output="{}")

    def test_published_prerelease_and_ambiguous_release_states_never_write(self):
        for status in (
            {}, {"isDraft": True}, {"isPrerelease": False},
            {"isDraft": False, "isPrerelease": False}, {"isDraft": False, "isPrerelease": True},
            {"isDraft": True, "isPrerelease": True}, {"isDraft": "true", "isPrerelease": False},
            {"isDraft": 1, "isPrerelease": False}, {"isDraft": None, "isPrerelease": False},
            {"isDraft": True, "isPrerelease": 0},
        ):
            with self.subTest(status=status):
                self.rejected("unpublished GitHub draft", [], status=status)
        self.rejected("unpublished GitHub draft", [self.asset(p.name) for p in self.dist.iterdir()],
                      status={"isDraft": False, "isPrerelease": False})

    def test_draft_requires_all_five_pairs_and_an_existing_tag(self):
        result, writes = self.publish()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(len(writes), 1)
        self.assertTrue(writes[0].startswith(f"create {self.tag} "))
        self.assertIn("--draft --verify-tag", writes[0])
        for path in self.dist.iterdir():
            self.assertIn("all-artifacts/" + path.name, writes[0])
        for name in (fixtures.ARM, fixtures.INTEL + ".sha256"):
            (self.dist / name).unlink()
            self.rejected("missing or unexpected")
            shutil.copyfile(self.base / name, self.dist / name)
        (self.dist / "extra").touch()
        self.rejected("unexpected")
        (self.dist / "extra").unlink()
        self.shell('git update-ref -d "refs/tags/$TAG"', TAG=self.tag).check_returncode()
        self.rejected("refs/tags/")

    def test_draft_checks_the_workflow_commits_registration_too(self):
        self.shell('git update-ref HEAD "$LATER"', LATER=self.later).check_returncode()
        self.rejected("Windows pin mismatch", [])

    def test_wrong_architecture_cannot_be_hidden_by_a_matching_sidecar(self):
        path = self.dist / fixtures.ARM
        shutil.copyfile(self.dist / fixtures.INTEL, path)
        digest = hashlib.sha256(path.read_bytes()).hexdigest()
        (self.dist / (path.name + ".sha256")).write_bytes(f"{digest}  {path.name}\n".encode())
        self.rejected("Mach-O architecture")

    def test_rebuild_must_not_replace_or_supplement_a_different_pinned_archive(self):
        self.rebuild_windows()
        checksum = self.win + ".sha256"
        self.rejected("pin mismatch")
        self.rejected("pin mismatch", [])
        self.rejected("pin mismatch", [self.asset(checksum)])
        self.rejected("original build", [self.asset(self.win)])
        for end in ("\n", "\r\n"):
            pair = [self.asset(self.win), self.asset(checksum, f"{self.pin}  {self.win}{end}".encode())]
            self.rejected("incomplete GitHub draft", pair)
            result, writes = self.publish(pair + [self.asset(p.name) for p in self.dist.iterdir()
                                                  if p.name not in (self.win, checksum)])
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(writes, [])

    def test_complete_pairs_require_matching_remote_checksums_and_pins(self):
        side = self.win + ".sha256"
        wrong = b"other original"
        digest = hashlib.sha256(wrong).hexdigest()
        self.rejected("pin mismatch", [self.asset(self.win, wrong),
                                       self.asset(side, f"{digest}  {self.win}\n".encode())])
        self.rejected("checksum does not match", [self.asset(self.win),
                                                  self.asset(side, f"{self.pin}  other.zip\n".encode())])
        for name in (self.win, side):
            for changes in ({"digest": None}, {"state": "starter"}, {"size": 0}):
                pair = [self.asset(self.win), self.asset(side)]
                next(item for item in pair if item["name"] == name).update(changes)
                self.rejected(name, pair)
        self.rejected("duplicate", [self.asset(self.win)] * 2)
        self.rejected("unexpected GitHub asset", [self.asset("other.zip", wrong)])

    def test_existing_drafts_only_allow_verification_and_reject_missing_assets(self):
        assets = [self.asset(p.name) for p in self.dist.iterdir()]
        result, writes = self.publish(assets)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(writes, [])
        for missing in (self.win, self.win + ".sha256", fixtures.ARM, fixtures.STATIC + ".sha256"):
            self.rejected("incomplete GitHub draft", [a for a in assets if a["name"] != missing])
        self.rejected("checksum does not match", [self.asset(fixtures.INTEL + ".sha256", b"incorrect")])
        self.rejected("original build", [self.asset(fixtures.ARM, b"incorrect")])
        checksum = self.dist / (self.win + ".sha256")
        checksum.write_bytes(f"{self.pin}  other.zip\n".encode())
        self.rejected("invalid checksum")
        checksum.write_bytes(f"{'0' * 64}  {self.win}\n".encode())
        self.rejected("checksum mismatch", assets)
