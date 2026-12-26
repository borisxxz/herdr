import hashlib
import pathlib
import tempfile
import unittest
from unittest.mock import patch

from scripts import sync_release_github_to_cnb as sync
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
                source.return_value = {"assets": assets}
                with self.assertRaises(ValueError):
                    sync.main(["--tag", "v0.10.8", "--create-missing-release"])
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

    def test_invalid_download_does_not_create_or_upload_anything(self):
        assets = [
            {"name": name, "size": 4, "digest": "sha256:" + "b" * 64, "browser_download_url": "test"}
            for name in ("package.zip", "package.zip.sha256")
        ]

        def corrupt_download(url, path):
            return path.write_bytes(b"oops")

        with (
            patch.object(sync, "resolve_token", return_value="test"),
            patch.object(sync, "fetch_github_release", return_value={"assets": assets}),
            patch.object(sync, "fetch_cnb_release", return_value=None),
            patch.object(sync, "download_file", side_effect=corrupt_download),
            patch.object(sync, "create_cnb_release") as create,
            patch.object(sync, "upload_asset_to_cnb") as upload,
        ):
            with self.assertRaisesRegex(RuntimeError, "downloaded SHA-256"):
                sync.main(["--tag", "v0.10.8", "--create-missing-release"])
            create.assert_not_called()
            upload.assert_not_called()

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


if __name__ == "__main__":
    unittest.main()
