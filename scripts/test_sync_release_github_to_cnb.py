import hashlib
import pathlib
import tempfile
import unittest

from scripts.sync_release_github_to_cnb import (
    parse_git_credential_output,
    parse_sha256_text,
    plan_asset_sync,
    verify_downloaded_sha256_pairs,
)


class SyncReleaseGithubToCnbTests(unittest.TestCase):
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
