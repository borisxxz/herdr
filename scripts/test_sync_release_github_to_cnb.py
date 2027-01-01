import hashlib
import io
import json
import pathlib
import subprocess
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from unittest.mock import patch

from scripts import sync_release_github_to_cnb as sync
from scripts import test_hmux_verify_set as fixtures
from scripts.sync_release_github_to_cnb import (
    parse_git_credential_output,
    parse_sha256_text,
    plan_asset_sync,
    verify_downloaded_sha256_pairs,
)


class SyncReleaseGithubToCnbTests(unittest.TestCase):
    def test_same_size_assets_must_have_matching_provider_digests(self):
        gh = {"name": "package.zip", "size": 42, "digest": "sha256:" + "a" * 64}
        cnb = {"name": "package.zip", "size": 42, "hash_algo": "sha256", "hash_value": "A" * 64}
        expected = sync.release_digests([gh], github=True)
        sync.verify_common_assets(expected, [cnb])
        with self.assertRaisesRegex(ValueError, "SHA-256 conflict"):
            sync.verify_common_assets(expected, [dict(cnb, hash_value="b" * 64)])
        with self.assertRaisesRegex(ValueError, "missing SHA-256"):
            sync.verify_common_assets(expected, [dict(cnb, hash_algo="")])
        with self.assertRaisesRegex(ValueError, "unexpected asset"):
            sync.verify_common_assets(expected, [dict(cnb, name="other.zip")])
        with self.assertRaisesRegex(ValueError, "duplicate"):
            sync.release_digests([gh, gh], github=True)

    def test_empty_or_unpaired_release_never_creates_a_cnb_release(self):
        with (
            patch.object(sync, "resolve_token", return_value="test"),
            patch.object(sync, "fetch_github_release") as source,
            patch.object(sync, "fetch_cnb_release", return_value=None),
            patch.object(sync, "create_cnb_release") as create,
        ):
            for assets in ([], [{"name": "package.zip", "digest": "sha256:" + "a" * 64}]):
                source.return_value = {"tag_name": "v0.10.8", "assets": assets}
                with self.assertRaisesRegex(ValueError, "missing or unexpected release assets"):
                    sync.main(["--tag", "v0.10.8", "--publish-verified", "unused", "--create-missing-release"])
            create.assert_not_called()

    def test_checksum_text_must_identify_the_archive_reported_by_both_hosts(self):
        sidecar = b"a" * 64 + b"  package.zip\n"
        digests = {
            "package.zip": "b" * 64,
            "package.zip.sha256": hashlib.sha256(sidecar).hexdigest(),
        }
        with patch.object(sync, "_urlopen_with_retry", return_value=(200, sidecar)):
            with self.assertRaisesRegex(RuntimeError, "published archive"):
                sync.verify_sha256_parity_anonymously("a/b", "c/d", "v1", digests)
            digests["package.zip"] = "a" * 64
            sync.verify_sha256_parity_anonymously("a/b", "c/d", "v1", digests)

    def test_plan_identifies_missing_synced_and_size_conflicts(self):
        gh = {
            "herdr-v0.10.7-windows-x86_64.zip": 1000,
            "herdr-v0.10.7-linux-x86_64.tar.gz": 2000,
            "herdr-v0.10.7-macos-aarch64.tar.gz": 3000,
        }
        cnb = {
            "herdr-v0.10.7-windows-x86_64.zip": 1000,
            "herdr-v0.10.7-macos-aarch64.tar.gz": 2999,
        }
        plan = plan_asset_sync(gh, cnb)
        self.assertEqual(plan.already_synced, ["herdr-v0.10.7-windows-x86_64.zip"])
        self.assertEqual(plan.to_upload, ["herdr-v0.10.7-linux-x86_64.tar.gz"])
        self.assertEqual(
            plan.size_conflicts,
            [("herdr-v0.10.7-macos-aarch64.tar.gz", 3000, 2999)],
        )

    def test_verify_downloaded_sha256_pairs_accepts_matching_digest(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            payload = b"herdr release archive bytes"
            digest = hashlib.sha256(payload).hexdigest()
            (root / "herdr-v0.10.7-linux-x86_64.tar.gz").write_bytes(payload)
            (root / "herdr-v0.10.7-linux-x86_64.tar.gz.sha256").write_text(
                f"{digest}  herdr-v0.10.7-linux-x86_64.tar.gz\n",
                encoding="ascii",
            )
            verified = verify_downloaded_sha256_pairs(
                root,
                [
                    "herdr-v0.10.7-linux-x86_64.tar.gz",
                    "herdr-v0.10.7-linux-x86_64.tar.gz.sha256",
                ],
            )
            self.assertEqual(verified, {"herdr-v0.10.7-linux-x86_64.tar.gz": digest})

    def test_verify_downloaded_sha256_pairs_rejects_mismatch(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            (root / "pkg.tar.gz").write_bytes(b"corrupted")
            (root / "pkg.tar.gz.sha256").write_text("0" * 64 + "  pkg.tar.gz\n", encoding="ascii")
            with self.assertRaises(ValueError):
                verify_downloaded_sha256_pairs(root, ["pkg.tar.gz", "pkg.tar.gz.sha256"])

    def test_parse_sha256_text_and_git_credential_output(self):
        digest = "A" * 64
        self.assertEqual(parse_sha256_text(f"{digest}  foo.zip\n"), "a" * 64)
        with self.assertRaises(ValueError):
            parse_sha256_text("not-a-sha256")
        self.assertEqual(
            parse_git_credential_output("protocol=https\nhost=cnb.cool\nusername=u\npassword=secret-val\n"),
            "secret-val",
        )
        self.assertIsNone(parse_git_credential_output("protocol=https\nhost=cnb.cool\n"))


class OfflineReleaseTests(fixtures.ReleaseFixtures, unittest.TestCase):
    """Only simulated providers and Git responses, including the write paths."""

    tag = "v" + fixtures.VERSION
    windows = fixtures.WINDOWS

    def setUp(self):
        self.sha = self.commit
        self.dist = pathlib.Path(self.enterContext(tempfile.TemporaryDirectory()))
        self.files = {p.name: p.read_bytes() for p in self.base.iterdir() if p.suffix != ".json"}
        for p in self.base.iterdir():
            (self.dist / p.name).write_bytes(p.read_bytes())
        self.github = {"id": 42, "tag_name": self.tag, "draft": False, "prerelease": False,
                       "assets": [self.asset(n, github=True) for n in self.files]}
        self.cnb = None
        self.writes = []
        self.downloads = []
        self.local_tag = self.sha
        self.feed = fixtures.manifest("0.10.7", "0" * 64, self.pin)
        self.source = self.release
        self.tags = [self.sha] * 4
        self.enterContext(redirect_stdout(io.StringIO()))
        self.enterContext(patch.object(sync, "resolve_token", return_value="unused"))
        self.enterContext(patch.object(sync.urllib.request, "urlopen", side_effect=AssertionError("network")))
        self.remote = self.enterContext(patch.object(sync.subprocess, "run", side_effect=self.ls_remote))
        self.enterContext(patch.object(sync.policy, "git", side_effect=self.local_git))
        self.enterContext(patch.object(sync.policy, "source_release", side_effect=self.local_release))
        self.enterContext(patch.object(sync, "fetch_github_release", return_value=self.github))
        self.enterContext(patch.object(sync, "fetch_cnb_release", side_effect=lambda *args: self.cnb))
        self.enterContext(patch.object(sync, "_urlopen_with_retry", side_effect=self.request))
        self.enterContext(patch.object(sync, "download_file", side_effect=self.download))
        self.enterContext(patch.object(sync, "upload_asset_to_cnb", side_effect=self.upload))

    def asset(self, name, *, github=False):
        raw = self.files[name]
        sha = hashlib.sha256(raw).hexdigest()
        attrs = ({"digest": "sha256:" + sha, "browser_download_url": name, "state": "uploaded"} if github
                 else {"hash_value": sha, "hash_algo": "sha256"})
        return {"name": name, "size": len(raw), **attrs}

    def ls_remote(self, args, **kwargs):
        self.assertEqual(args[:2], ["git", "ls-remote"])
        ref = f"refs/tags/{self.tag}"
        self.assertEqual(args[-2:], [ref, ref + "^{}"])
        commit = self.tags.pop(0)
        if not commit:
            return subprocess.CompletedProcess(args, 2, stdout="")
        if "github.com" in args[-3]:
            # The annotated tag object is distinct from the target commit.
            output = f"{'b' * 40}\t{ref}\n{commit}\t{ref}^{{}}\n"
        else:
            self.assertIn("cnb.cool", args[-3])
            output = f"{commit}\t{ref}\n"
        return subprocess.CompletedProcess(args, 0, stdout=output)

    def local_git(self, root, *cmd):
        if cmd[0] == "tag":
            return self.tag.encode() if self.local_tag else b""
        if cmd[0] == "rev-parse":
            self.assertEqual(cmd[-1], f"refs/tags/{self.tag}^{{commit}}")
            return self.local_tag.encode()
        self.assertEqual(cmd[-1], "HEAD:latest.json")
        return json.dumps(self.feed).encode()

    def local_release(self, root, revision):
        self.assertEqual(revision, self.sha)
        return self.source

    def request(self, req, **kwargs):
        if req.data is not None:
            self.assertEqual(req.get_method(), "POST")
            self.assertIsNone(self.cnb)
            self.writes.append(json.loads(req.data))
            self.cnb = {"id": 7, "tag_name": self.tag, "assets": []}
            return 201, json.dumps(self.cnb).encode()
        return 200, self.files[req.full_url.rsplit("/", 1)[1]]

    def download(self, name, path):
        self.downloads.append(name)
        return path.write_bytes(self.files[name])

    def upload(self, repo, release_id, path, token):
        self.assertEqual(path.read_bytes(), self.files[path.name])
        self.writes.append(path.name)
        self.cnb["assets"].append(self.asset(path.name))

    def run_sync(self, *options):
        return sync.main(["--tag", self.tag, *options])

    def expect_no_write(self, reason):
        with self.assertRaisesRegex((ValueError, RuntimeError), reason):
            self.run_sync("--publish-verified", str(self.dist), "--create-missing-release")
        self.assertEqual(self.writes, [])

    def test_backfill_all_five_pairs_without_promoting_to_latest(self):
        self.assertEqual(self.run_sync("--publish-verified", str(self.dist), "--create-missing-release"), 0)
        self.assertEqual(self.remote.call_count, 4)
        self.assertEqual(self.writes[0]["make_latest"], "false")
        self.assertEqual(self.writes[0]["tag_name"], self.tag)
        self.assertEqual(self.writes[1:], sorted(self.files))

    def windows_batch(self):
        pair = [self.windows, self.windows + ".sha256"]
        self.github["assets"] = [self.asset(name, github=True) for name in pair]
        for path in self.dist.iterdir():
            if path.name not in (*pair, "windows.json"):
                path.unlink()
        return pair

    def test_windows_only_is_opt_in_and_keeps_host_report_private(self):
        pair = self.windows_batch()
        self.expect_no_write("missing or unexpected")
        with self.assertRaisesRegex(ValueError, "Windows SHA-256"):
            self.run_sync("--windows-only-sha256", "a" * 64, "--publish-verified", str(self.dist))
        self.assertEqual(self.writes, [])
        args = ["--windows-only-sha256", self.pin]
        self.assertEqual(self.run_sync(*args, "--publish-verified", str(self.dist),
                                       "--create-missing-release"), 0)
        self.assertEqual(self.writes[0]["make_latest"], "false")
        self.assertEqual(self.writes[1:], pair)
        self.assertEqual(self.downloads, pair)
        self.writes.clear()
        self.tags = [self.sha] * 2
        self.assertEqual(self.run_sync(*args), 0)
        self.assertEqual(self.writes, [])

    def test_windows_only_refuses_mixed_batches_and_wrong_reports(self):
        args = ["--windows-only-sha256", self.pin, "--publish-verified", str(self.dist),
                "--create-missing-release"]
        with self.assertRaisesRegex(ValueError, "missing or unexpected"):
            self.run_sync(*args)
        self.windows_batch()
        report = self.dist / "windows.json"
        info = json.loads(report.read_bytes())
        info["commit"] = self.other
        report.write_text(json.dumps(info), encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "wrong commit"):
            self.run_sync(*args)
        self.assertEqual(self.writes, [])
        self.assertEqual(self.downloads, [])

    def test_windows_only_reads_back_both_public_archives(self):
        pair = self.windows_batch()
        self.cnb = {"tag_name": self.tag, "id": 7, "assets": [self.asset(n) for n in pair]}
        for host in ("github.com", "cnb.cool"):
            def read(req, **kwargs):
                if req.host == host and req.full_url.endswith(".zip"):
                    return 200, b"unexpected bytes"
                return self.request(req, **kwargs)

            self.tags = [self.sha] * 2
            with self.subTest(host=host), patch.object(sync, "_urlopen_with_retry", side_effect=read):
                with self.assertRaisesRegex(RuntimeError, "Windows download"):
                    self.run_sync("--windows-only-sha256", self.pin, "--verify-only")
                self.assertEqual(self.writes, [])

    def test_windows_only_never_reports_a_private_release_as_public(self):
        pair = self.windows_batch()
        self.cnb = {"tag_name": self.tag, "id": 7, "assets": [self.asset(n) for n in pair]}
        for site in (self.github, self.cnb):
            for field in ("draft", "prerelease"):
                with self.subTest(site=site["id"], field=field):
                    site[field] = True
                    self.tags = [self.sha] * 2
                    with self.assertRaisesRegex(ValueError, "release"):
                        self.run_sync("--windows-only-sha256", self.pin)
                    site[field] = False
        self.assertEqual(self.writes, [])

    def test_partial_pair_repair_preserves_every_complete_pair(self):
        for missing in (self.windows, self.windows + ".sha256"):
            with self.subTest(missing=missing):
                self.tags = [self.sha] * 4
                self.writes.clear()
                self.downloads.clear()
                self.cnb = {"tag_name": self.tag, "id": 7,
                            "assets": [self.asset(k) for k in self.files if k != missing]}
                self.assertEqual(self.run_sync("--publish-verified", str(self.dist)), 0)
                self.assertEqual(self.writes, [missing])
                self.assertEqual(sorted(self.downloads), [self.windows, self.windows + ".sha256"])

    def test_default_is_read_only_and_ambiguous_write_flags_fail_before_lookup(self):
        self.cnb = {"tag_name": self.tag, "id": 7, "assets": []}
        with redirect_stderr(io.StringIO()):
            self.assertEqual(self.run_sync(), 1)
            calls = self.remote.call_count
            for options in (("--create-missing-release",), ("--pub", str(self.dist)),
                            ("--publish-verified", str(self.dist), "--verify-only"),
                            ("--dry-run", "--publish-verified", str(self.dist))):
                with self.subTest(options=options), self.assertRaises(SystemExit) as stopped:
                    self.run_sync(*options)
                self.assertEqual(stopped.exception.code, 2)
                self.assertEqual(self.remote.call_count, calls)
        self.assertEqual(self.writes, [])
        self.assertEqual(self.downloads, [])

    def test_unpublished_or_unknown_github_status_stops_mirroring(self):
        for field in ("draft", "prerelease"):
            for value in (True, None, "false", 0):
                self.github[field] = value
                self.expect_no_write("explicitly published")
            del self.github[field]
            self.expect_no_write("explicitly published")
            self.github[field] = False

    def test_known_cnb_drafts_and_prereleases_reject_mirroring(self):
        for field in ("draft", "prerelease"):
            self.cnb = {"id": 7, "tag_name": self.tag, "assets": [], field: True}
            self.expect_no_write("CNB release status")
        self.assertEqual(self.downloads, [])

    def test_native_reports_must_pass_for_the_exact_commit_even_on_partial_repair(self):
        self.cnb = {"tag_name": self.tag, "id": 7, "assets": [self.asset(self.windows)]}
        report = self.dist / "macos.json"
        data = json.loads(report.read_bytes())
        report.unlink()
        self.expect_no_write("missing: macos.json")
        report.write_text(json.dumps(dict(data, commit=self.other)))
        self.expect_no_write("wrong commit")
        self.tags = [self.sha] * 2
        data["checks"]["unit"] = False
        report.write_text(json.dumps(data))
        self.expect_no_write("missing or failed checks")
        self.assertEqual(self.downloads, [])

    def test_github_must_match_every_verified_byte_including_sidecars_and_existing_pairs(self):
        name = fixtures.ARM
        original = self.files[name]
        for payload in (original + b"other", original):
            self.files[name] = payload
            self.files[name + ".sha256"] = f"{hashlib.sha256(payload).hexdigest()}  {name}\r\n".encode()
            self.github["assets"] = [self.asset(k, github=True) for k in self.files]
            self.cnb = {"tag_name": self.tag, "id": 7,
                        "assets": [self.asset(name), self.asset(name + ".sha256")]}
            self.expect_no_write("differs from the verified native distribution")
        self.assertEqual(self.downloads, [])

    def test_missing_different_or_moved_git_tags_prevent_writes(self):
        for tags in ([None], [self.sha, None], [self.sha, "c" * 40],
                     [self.sha, self.sha, "c" * 40, "c" * 40]):
            with self.subTest(tags=tags):
                self.tags = list(tags)
                self.expect_no_write("cannot resolve|different commits|moved")

    def test_release_changes_during_download_stop_writes_even_if_tags_do_not_move(self):
        changed_asset = dict(self.github["assets"][0], digest="sha256:" + "f" * 64)
        for change in ({"draft": True}, {"prerelease": True}, {"tag_name": "v0.10.8"},
                       {"id": 43}, {"assets": [changed_asset, *self.github["assets"][1:]]}):
            self.tags = [self.sha] * 4
            with self.subTest(change=change), patch.object(
                sync, "fetch_github_release", side_effect=[self.github, dict(self.github, **change)]
            ):
                self.expect_no_write("GitHub release changed")
        target = {"id": 7, "tag_name": self.tag, "assets": []}
        for before, after in ((None, target), (target, None), (target, dict(target, id=8)),
                              (target, dict(target, assets=[self.asset(self.windows)]))):
            self.tags = [self.sha] * 4
            with self.subTest(before=before, after=after), patch.object(
                sync, "fetch_cnb_release", side_effect=[before, after]
            ):
                self.expect_no_write("CNB release changed")

    def test_mismatched_source_and_local_tag(self):
        self.local_tag = "d" * 40
        self.expect_no_write("local tag")
        self.local_tag = None
        self.source = sync.policy.Release("0.10.7", {}, self.pin, None)
        self.expect_no_write("source version")

    def test_reject_wrong_release_names(self):
        self.github["tag_name"] = "v0.10.8"
        self.expect_no_write("GitHub release tag")
        self.github["tag_name"] = self.tag
        self.cnb = {"tag_name": "v0.10.7", "assets": []}
        self.expect_no_write("CNB release tag")

    def test_validate_both_tag_and_later_registered_windows_hashes(self):
        self.source = sync.policy.Release(fixtures.VERSION, {}, "2" * 64, None)
        self.expect_no_write("Windows pin")
        self.source = sync.policy.Release(fixtures.VERSION, {}, None, None)
        self.feed["releases"][fixtures.VERSION]["sha256"]["windows-x86_64"] = "3" * 64
        self.expect_no_write("Windows pin")

    def test_reject_partial_wrong_version_and_unexpected_pairs(self):
        full = self.github["assets"]
        for assets in (full[:2], full + [dict(full[0], name="unexpected.tar.gz")],
                       [dict(row, name=row["name"].replace(self.tag, "v0.10.7")) for row in full]):
            self.github["assets"] = assets
            self.expect_no_write("missing or unexpected")
        self.assertEqual(self.downloads, [])

    def test_bad_sidecar_even_for_already_present_assets(self):
        name = self.windows + ".sha256"
        valid = self.files[name]
        for invalid in (valid.replace(b"windows", b"not-win"), valid.rstrip(), valid + b"other\n"):
            self.files[name] = invalid
            self.github["assets"] = [self.asset(k, github=True) for k in self.files]
            self.cnb = {"tag_name": self.tag, "assets": [self.asset(self.windows), self.asset(name)]}
            self.expect_no_write("checksum metadata")
        self.assertEqual(self.downloads, [])

    def test_invalid_download_does_not_create_or_upload_anything(self):
        self.files[self.windows] = b"x" * len(self.files[self.windows])
        self.expect_no_write("downloaded SHA-256")

    def test_verify_and_dry_run_never_write(self):
        self.assertEqual(self.run_sync("--dry-run"), 0)
        self.cnb = {"tag_name": self.tag, "assets": [self.asset(k) for k in self.files]}
        self.assertEqual(self.run_sync("--verify-only"), 0)
        self.assertEqual(self.writes, [])
        self.assertEqual(self.downloads, [])


if __name__ == "__main__":
    unittest.main()
