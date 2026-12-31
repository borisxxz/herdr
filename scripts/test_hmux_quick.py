"""Contracts for the offline checks shared by the hmux workflows."""
import contextlib
import io
import json
from pathlib import Path
import tempfile
import unittest
from unittest import mock

from scripts import hmux_quick as quick


class QuickChecks(unittest.TestCase):
    def test_metadata_requires_matching_bytes_and_windows_strings(self):
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            docs = root / "docs/next"
            docs.mkdir(parents=True)
            (root / "CHANGELOG.md").write_bytes(b"fixture\n")
            (docs / "CHANGELOG.md").write_bytes(b"fixture\n")
            feed = root / "latest.json"
            asset = {"url": "primary", "fallback_url": "secondary"}
            manifest = {"version": "0.1", "assets": {"windows-x86_64": asset}}
            feed.write_text(json.dumps(manifest), encoding="utf-8")
            quick.metadata(root)
            for section, field in ((manifest, "version"), (asset, "url"), (asset, "fallback_url")):
                for value in (None, False, True, "   ", ""):
                    with self.subTest(field=field, value=value), mock.patch.dict(section, {field: value}):
                        feed.write_text(json.dumps(manifest), encoding="utf-8")
                        with self.assertRaises(ValueError):
                            quick.metadata(root)
            for contents in ("{", "[]", '{"version":"0.1","assets":{}}'):
                feed.write_text(contents, encoding="utf-8")
                with self.assertRaises(ValueError):
                    quick.metadata(root)
            feed.write_text(json.dumps(manifest), encoding="utf-8")
            (docs / "CHANGELOG.md").write_bytes(b"fixture\r\n")
            with self.assertRaisesRegex(ValueError, "CHANGELOG"):
                quick.metadata(root)

    def test_empty_skipped_or_failing_module_cannot_pass(self):
        def skipped():
            raise unittest.SkipTest("missing dependency")

        cases = (([], 1), ([skipped], 1), ([lambda: self.fail("fixture")], 1), ([lambda: None], 0))
        for functions, status in cases:
            suite = unittest.TestSuite(unittest.FunctionTestCase(f) for f in functions)
            with self.subTest(functions=functions), mock.patch.object(quick, "MODULES", ("fixture",)), \
                    mock.patch.object(unittest.defaultTestLoader, "loadTestsFromName", return_value=suite), \
                    contextlib.redirect_stderr(io.StringIO()):
                self.assertEqual(quick.main(["tests"]), status)

    def test_default_stops_before_tests_on_metadata_failure(self):
        with mock.patch.object(quick, "metadata", side_effect=ValueError("invalid")), \
                mock.patch.object(quick, "tests") as tests, contextlib.redirect_stderr(io.StringIO()):
            self.assertEqual(quick.main([]), 1)
            tests.assert_not_called()

    def test_early_exit_in_discovery_cannot_report_success(self):
        with mock.patch.object(unittest.defaultTestLoader, "loadTestsFromName", side_effect=SystemExit(0)), \
                contextlib.redirect_stderr(io.StringIO()):
            self.assertEqual(quick.main(["tests"]), 1)

    def test_one_skipped_class_does_not_hide_an_active_test(self):
        class Inactive(unittest.TestCase):
            @classmethod
            def setUpClass(cls):
                raise unittest.SkipTest("unsupported platform")

            def test_inactive(self):
                self.fail("unreachable")

        suite = unittest.TestSuite([Inactive("test_inactive"), unittest.FunctionTestCase(lambda: None)])
        with mock.patch.object(quick, "MODULES", ("fixture",)), \
                mock.patch.object(unittest.defaultTestLoader, "loadTestsFromName", return_value=suite), \
                contextlib.redirect_stderr(io.StringIO()):
            self.assertEqual(quick.main(["tests"]), 0)

    def test_both_ci_providers_keep_the_portable_checks_after_formatting(self):
        self.assertEqual(set(quick.MODULES), {
            "scripts.test_package_windows_conpty", "scripts.test_sync_release_github_to_cnb",
            "scripts.test_hmux_release_workflow", "scripts.test_hmux_native",
            "scripts.test_hmux_verify_set", "scripts.test_windows_input", "scripts.test_hmux_quick",
        })
        github = (quick.ROOT / ".github/workflows/hmux-ci.yml").read_text(encoding="utf-8")
        cnb = (quick.ROOT / ".cnb.yml").read_text(encoding="utf-8")
        push, pull = cnb.split("  pull_request:\n")
        for job in (github.split("  platform-check:\n")[0], push, pull):
            commands = [line.strip().removeprefix("run: ") for line in job.splitlines()]
            expected = ["cargo fmt --check", "python3 -B -m scripts.hmux_quick metadata",
                        "python3 -B -m scripts.hmux_quick tests"]
            self.assertEqual([line for line in commands if line in expected], expected)
