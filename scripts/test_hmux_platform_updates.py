"""Offline fork feed projection, including old clients and installer selection."""
from copy import deepcopy
import json
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

from scripts import hmux_platform_updates as feeds
from scripts import hmux_quick
from scripts import test_hmux_verify_set as fixtures


KEY = feeds.WINDOWS
BASELINE = {
    "version": "0.10.7", "notes": "legacy",
    "assets": {KEY: feeds.urls(KEY, "0.10.7")}, "sha256": {KEY: "0" * 64},
    "releases": {"0.10.8": {"sha256": {KEY: "8" * 64}}},
}


def all_targets():
    return feeds.project(BASELINE, "0.10.11", "new", 22, 1, {key: "a" * 64 for key in feeds.FORMATS})


class PlatformUpdates(unittest.TestCase):
    def test_partial_update_keeps_legacy_clients_and_unrelated_builds_on_their_versions(self):
        before = all_targets()
        after = feeds.project(before, "0.10.12", "fix", 23, 2, {KEY: "b" * 64})
        for name in ("version", "notes", "assets", "sha256"):
            self.assertEqual(after[name], BASELINE[name])
        self.assertEqual(len(after["platform_updates"]), 5)
        self.assertEqual(before["platform_updates"][KEY]["version"], "0.10.11")
        for key, item in after["platform_updates"].items():
            if key == KEY:
                self.assertEqual(item["version"], "0.10.12")
                self.assertEqual(item["format"], "zip")
                self.assertEqual(item["protocol"], 23)
                self.assertEqual(item["endpoint_generation"], 2)
                for field, url in feeds.urls(KEY, "0.10.12").items():
                    self.assertEqual(item[field], url)
            else:
                self.assertEqual(item, before["platform_updates"][key])
                self.assertEqual(item["format"], "tar.gz")
        for version, record in before["releases"].items():
            self.assertEqual(record, after["releases"][version])
        self.assertEqual(after["releases"]["0.10.12"]["sha256"][KEY], "b" * 64)
        self.assertEqual(list(after["releases"]["0.10.11"]["assets"]), [KEY])

    def test_no_rollback_repin_or_malformed_entries(self):
        doc = all_targets()
        for field, bad in (("releases", []), ("platform_updates", None)):
            with self.subTest(field=field), self.assertRaises(ValueError):
                feeds.project({**BASELINE, field: bad}, "0.10.11", "notes", 22, 1, {KEY: "a" * 64})
        for version in ("0.10.9", "0.10.11", "v0.10.12", "0.10.012", "0.10.4294967296"):
            with self.subTest(version=version), self.assertRaises(ValueError):
                feeds.project(doc, version, "notes", 22, 1, {KEY: "b" * 64})
        for field, bad in (("notes", " "), ("url", "https://example.com/unrelated"),
                           ("format", "exe"), ("fallback_url", None), ("sha256", "x" * 64),
                           ("protocol", True), ("endpoint_generation", 0)):
            copy = deepcopy(doc)
            copy["platform_updates"]["macos-x86_64"][field] = bad
            with self.subTest(field=field), self.assertRaises(ValueError):
                feeds.validate(copy)
        doc["releases"]["0.10.11"]["sha256"][KEY] = "b" * 64
        with self.assertRaisesRegex(ValueError, "index digest"):
            feeds.validate(doc)

    def test_quick_check_validates_even_another_platform(self):
        with tempfile.TemporaryDirectory() as directory:
            folder = Path(directory)
            (folder / "docs/next").mkdir(parents=True)
            for name in ("CHANGELOG.md", "docs/next/CHANGELOG.md"):
                (folder / name).write_bytes(b"fixture")
            path = folder / "latest.json"
            doc = all_targets()
            path.write_text(json.dumps(doc), encoding="utf-8")
            hmux_quick.metadata(folder)
            doc["platform_updates"]["linux-x86_64-cli-musl"]["url"] = doc["platform_updates"]["linux-x86_64"]["url"]
            path.write_text(json.dumps(doc), encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "linux-x86_64-cli-musl"):
                hmux_quick.metadata(folder)

    @unittest.skipUnless(shutil.which("pwsh") or shutil.which("powershell"), "requires PowerShell")
    def test_installer_selects_same_package_and_never_uses_legacy_on_invalid_input(self):
        # Load only pure definitions. Never run the installation or change PATH.
        probe = r"""
$ErrorActionPreference = "Stop"
Set-StrictMode -Version Latest
$tokens = $null
$parseErrors = $null
$ast = [System.Management.Automation.Language.Parser]::ParseFile(
    (Resolve-Path "distribution/install.ps1").Path, [ref]$tokens, [ref]$parseErrors)
if ($parseErrors.Count) { throw "invalid installer" }
foreach ($name in @("Select-HerdrPlatformManifest", "Get-ManifestAsset", "Resolve-HerdrVersion",
                    "Get-HerdrLocalPackageVersion")) {
    $func = $ast.Find({param($node)
        $node -is [System.Management.Automation.Language.FunctionDefinitionAst] -and $node.Name -eq $name
    }, $false)
    . ([scriptblock]::Create($func.Extent.Text))
}
$custom = "0.10.11-custom." + ("a" * 64)
if ((Get-HerdrLocalPackageVersion "stable" "0.10.11") -cne "0.10.11" -or
    $null -ne (Get-HerdrLocalPackageVersion "stable" $custom) -or
    $null -ne (Get-HerdrLocalPackageVersion "preview" "0.10.11")) {
    throw "SSH directory identity or preview mistaken for a stable CLI version"
}
$key = "windows-x86_64"
$doc = [Console]::In.ReadToEnd() | ConvertFrom-Json
$m = Select-HerdrPlatformManifest $doc $key
$a = Get-ManifestAsset $m $key
if ((Resolve-HerdrVersion $m "stable") -ne "0.10.11" -or $a.Sha256 -ne ("a" * 64) -or
    $a.Url -ne $doc.platform_updates.$key.url -or $a.FallbackUrl -ne $doc.platform_updates.$key.fallback_url) {
    throw "unexpected platform choice"
}
$valid = $doc.platform_updates.$key.url
foreach ($invalid in @("https:///", "https://example.com/?to=/", "https://example.com/{a,b}/")) {
    $doc.platform_updates.$key.url = $invalid + "herdr-v0.10.11-windows-x86_64.zip"
    try { $null = Select-HerdrPlatformManifest $doc $key } catch { continue }
    throw "unexpected URL accepted"
}
$doc.platform_updates.$key.url = $valid
foreach ($bad in @(@{}, $null, [PSCustomObject]@{}, [PSCustomObject]@{$key = $null})) {
    $doc.platform_updates = $bad
    try { $null = Select-HerdrPlatformManifest $doc $key } catch { continue }
    throw "unexpected legacy fallback"
}
$doc.PSObject.Properties.Remove("platform_updates")
$m = Select-HerdrPlatformManifest $doc $key
if ((Resolve-HerdrVersion $m "stable") -ne "0.10.7") { throw "legacy manifest failed" }
"""
        for tool in ("pwsh", "powershell"):
            if exe := shutil.which(tool):
                with self.subTest(shell=tool):
                    subprocess.run([exe, "-NoProfile", "-NonInteractive", "-Command", probe],
                                   cwd=feeds.verify.ROOT, timeout=60, check=True,
                                   input=json.dumps(all_targets()).encode("ascii"))


class VerifiedFeed(fixtures.ReleaseFixtures, unittest.TestCase):
    @classmethod
    def snapshot(cls, latest, **kwargs):
        folder = cls.repo / "src/protocol"
        folder.mkdir(parents=True, exist_ok=True)
        (folder / "wire.rs").write_bytes(b"pub const PROTOCOL_VERSION: u32 = 22;\r\n")
        (folder / "endpoint.rs").write_bytes(b"pub const ENDPOINT_PROTOCOL_GENERATION: u32 = 1;\n")
        cls.git("add", "src/protocol")
        return super().snapshot(BASELINE, **kwargs)

    def test_verified_set_projects_all_targets_without_writing_to_source(self):
        self.git("update-ref", "HEAD", self.commit)
        result = feeds.prepare(self.repo, self.commit, self.base, "notes", None)
        self.assertEqual(len(result["platform_updates"]), 5)
        self.assertEqual(result["platform_updates"][KEY]["sha256"], self.pin)
        self.assertEqual(json.loads((self.repo / "latest.json").read_bytes()), BASELINE)
        with self.assertRaisesRegex(ValueError, "commit"):
            feeds.prepare(self.repo, self.other, self.base, "notes", None)

    def test_target_filter_cannot_excuse_missing_reports(self):
        self.git("update-ref", "HEAD", self.commit)
        with tempfile.TemporaryDirectory() as directory:
            dist = Path(directory)
            for file in (fixtures.WINDOWS, fixtures.WINDOWS + ".sha256", "windows.json"):
                shutil.copyfile(self.base / file, dist / file)
            with self.assertRaisesRegex(ValueError, "macos.json"):
                feeds.prepare(self.repo, self.commit, dist, "notes", [KEY])
            with self.assertRaisesRegex(ValueError, "target mismatch"):
                feeds.prepare(self.repo, self.commit, dist, "notes", ["linux-x86_64"], self.pin)
            result = feeds.prepare(self.repo, self.commit, dist, "notes", None, self.pin)
            self.assertEqual(list(result["platform_updates"]), [KEY])


if __name__ == "__main__":
    unittest.main()
