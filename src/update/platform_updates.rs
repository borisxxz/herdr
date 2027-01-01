//! Per-target stable updates share the legacy feed, but never its version or asset.
use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer};
use serde_json::Value;

use super::{AssetRef, UpdateManifest, Version};

// Absence means a legacy feed. A present but broken map must not silently
// reactivate its legacy version. Decode individual records only on their host.
pub(super) fn deserialize<'de, D>(
    deserializer: D,
) -> Result<Option<BTreeMap<String, Value>>, D::Error>
where
    D: Deserializer<'de>,
{
    BTreeMap::deserialize(deserializer).map(Some)
}

#[derive(Deserialize)]
struct PlatformUpdate {
    version: String,
    notes: String,
    announcement: Option<Value>,
    protocol: u32,
    endpoint_generation: u32,
    format: String,
    url: String,
    fallback_url: Option<String>,
    sha256: String,
}

impl PlatformUpdate {
    fn validate(&self, key: &str) -> Result<(), String> {
        let version = Version::parse(&self.version)
            .ok_or_else(|| format!("invalid platform update version for {key}"))?;
        if version.to_string() != self.version
            || self.notes.trim().is_empty()
            || self.protocol == 0
            || self.endpoint_generation == 0
        {
            return Err(format!("invalid platform update metadata for {key}"));
        }
        if self.sha256.len() != 64 || !self.sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(format!("invalid platform update SHA-256 for {key}"));
        }
        let format = if key.starts_with("windows-") {
            "zip"
        } else {
            "tar.gz"
        };
        let suffix = format!("/herdr-v{version}-{key}.{format}");
        if self.format != format
            || std::iter::once(&self.url)
                .chain(&self.fallback_url)
                .any(|url| {
                    !url.strip_prefix("https://")
                        .and_then(|s| s.split_once('/'))
                        .is_some_and(|(host, _)| !host.is_empty() && !host.contains('@'))
                        || !url.ends_with(&suffix)
                        || url.contains(['?', '#', '\\', '{', '}', '[', ']'])
                        || url.contains(|c: char| c.is_whitespace() || c.is_control())
                })
        {
            return Err(format!(
                "invalid platform update package for {key} v{version}"
            ));
        }
        Ok(())
    }
}

impl UpdateManifest {
    /// Select before version comparison. An omitted target is deliberately on
    /// hold. The legacy keys stay intact for pre-0.10.11 clients and SSH.
    pub(super) fn for_platform(
        mut self,
        os: &str,
        arch: &str,
        musl: bool,
    ) -> Result<Option<Self>, String> {
        let Some(mut updates) = self.platform_updates.take() else {
            return Ok(Some(self));
        };
        let asset_key = format!("{os}-{arch}");
        let key = if os == "linux" && musl {
            format!("{asset_key}-cli-musl")
        } else {
            asset_key.clone()
        };
        let Some(value) = updates.remove(&key) else {
            return Ok(None);
        };
        let entry: PlatformUpdate = serde_json::from_value(value)
            .map_err(|e| format!("invalid platform update for {key}: {e}"))?;
        entry.validate(&key)?;

        // Project one complete record onto the existing channel, notes and
        // handoff logic. In particular, never inherit a legacy checksum.
        self.version = entry.version;
        self.notes = entry.notes;
        self.announcement = entry.announcement;
        #[cfg(not(windows))]
        {
            self.protocol = Some(entry.protocol);
            self.endpoint_generation = Some(entry.endpoint_generation);
        }
        self.sha256.clear();
        self.assets = BTreeMap::from([(
            asset_key,
            AssetRef {
                url: entry.url,
                fallback_url: entry.fallback_url,
                sha256: Some(entry.sha256),
                format: Some(entry.format),
            },
        )]);
        Ok(Some(self))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::update::{platform_target, release_info_from_manifests};
    use serde_json::json;

    fn item(key: &str, version: &str) -> Value {
        let format = if key.starts_with("windows-") {
            "zip"
        } else {
            "tar.gz"
        };
        let file = format!("herdr-v{version}-{key}.{format}");
        json!({
            "version": version, "notes": format!("notes for {key}"),
            "protocol": 22, "endpoint_generation": 1,
            "url": format!("https://example.com/{file}"),
            "fallback_url": format!("https://mirror.example.com/{file}"),
            "format": format, "sha256": "1".repeat(64),
        })
    }

    fn feed() -> Value {
        json!({
            "version": "99.0.0", "notes": "older clients only",
            "announcement": {"id": "legacy"}, "protocol": 77, "endpoint_generation": 9,
            "assets": {"windows-x86_64": "https://example.com/legacy.zip"},
            "sha256": {"windows-x86_64": "a".repeat(64)},
            "platform_updates": {
                "windows-x86_64": item("windows-x86_64", "0.10.13"),
                "linux-x86_64": item("linux-x86_64", "0.10.12"),
                "linux-x86_64-cli-musl": item("linux-x86_64-cli-musl", "0.10.11"),
                "macos-aarch64": item("macos-aarch64", "0.10.14"),
                "macos-x86_64": item("macos-x86_64", "0.10.10")
            }
        })
    }

    fn select(
        doc: Value,
        os: &str,
        arch: &str,
        musl: bool,
    ) -> Result<Option<UpdateManifest>, String> {
        serde_json::from_value::<UpdateManifest>(doc)
            .map_err(|e| e.to_string())?
            .for_platform(os, arch, musl)
    }

    #[test]
    fn each_build_uses_its_own_pinned_package_and_metadata() {
        for (os, arch, musl, version) in [
            ("windows", "x86_64", false, "0.10.13"),
            ("linux", "x86_64", false, "0.10.12"),
            ("linux", "x86_64", true, "0.10.11"),
            ("macos", "aarch64", false, "0.10.14"),
            ("macos", "x86_64", false, "0.10.10"),
        ] {
            let m = select(feed(), os, arch, musl).unwrap().unwrap();
            let target = format!("{os}-{arch}");
            let key = if musl {
                "linux-x86_64-cli-musl"
            } else {
                &target
            };
            assert_eq!(m.version, version);
            assert!(m.announcement.is_none());
            assert_eq!(m.notes, format!("notes for {key}"));
            assert_eq!(m.assets.len(), 1);
            let asset = &m.assets[&target];
            let expected = item(key, version);
            assert_eq!(asset.url, expected["url"]);
            assert_eq!(
                asset.fallback_url.as_ref().unwrap(),
                expected["fallback_url"].as_str().unwrap()
            );
            assert_eq!(
                asset.format.as_ref().unwrap(),
                expected["format"].as_str().unwrap()
            );
            assert_eq!(asset.sha256.as_ref().unwrap(), &"1".repeat(64));
            assert!(m.sha256.is_empty());
            #[cfg(not(windows))]
            assert_eq!((m.protocol, m.endpoint_generation), (Some(22), Some(1)));
        }
    }

    #[test]
    fn legacy_feed_and_explicit_holds_have_different_behavior() {
        let mut doc = feed();
        doc.as_object_mut().unwrap().remove("platform_updates");
        let m = select(doc, "windows", "x86_64", false).unwrap().unwrap();
        assert_eq!(m.version, "99.0.0");
        assert_eq!(
            m.assets["windows-x86_64"].url,
            "https://example.com/legacy.zip"
        );
        let mut doc = feed();
        doc["platform_updates"] = json!({});
        assert!(select(doc, "windows", "x86_64", false).unwrap().is_none());
        assert!(select(feed(), "linux", "aarch64", false).unwrap().is_none());
        let mut doc = feed();
        doc["platform_updates"]
            .as_object_mut()
            .unwrap()
            .remove("linux-x86_64-cli-musl");
        assert!(select(doc, "linux", "x86_64", true).unwrap().is_none());
    }

    #[test]
    fn reject_invalid_target_without_using_other_targets_or_root() {
        for bad in [json!(null), json!([]), json!(5)] {
            let mut doc = feed();
            doc["platform_updates"] = bad;
            assert!(select(doc, "windows", "x86_64", false).is_err());
        }
        for (field, value) in [
            ("version", json!("v0.10.13")),
            ("version", json!("0.10.99")),
            ("sha256", json!("f".repeat(63))),
            ("sha256", json!("z".repeat(64))),
            ("sha256", Value::Null),
            ("format", json!("exe")),
            ("notes", json!("  ")),
            ("url", json!("--help")),
            ("url", json!("https:///herdr-v0.10.13-windows-x86_64.zip")),
            (
                "url",
                json!("https://example.com/?to=/herdr-v0.10.13-windows-x86_64.zip"),
            ),
            (
                "url",
                json!("https://example.com/{a,b}/herdr-v0.10.13-windows-x86_64.zip"),
            ),
            (
                "fallback_url",
                item("macos-aarch64", "0.10.13")["url"].clone(),
            ),
            ("endpoint_generation", json!(0)),
            ("protocol", json!(-1)),
        ] {
            let mut doc = feed();
            doc["platform_updates"]["windows-x86_64"][field] = value;
            assert!(
                select(doc.clone(), "windows", "x86_64", false).is_err(),
                "{field}"
            );
            assert!(select(doc, "macos", "aarch64", false).unwrap().is_some());
        }
    }

    #[test]
    fn platform_version_controls_both_update_paths_without_downgrade() {
        let (os, arch) = platform_target();
        let key = format!("{os}-{arch}");
        let mut doc = feed();
        doc["platform_updates"][&key] = item(&key, "0.10.11");
        let m = select(doc, os, arch, false).unwrap().unwrap();
        for current in ["0.10.11", "0.10.12"] {
            let v = Version::parse(current).unwrap();
            assert!(release_info_from_manifests(&m, None, &v, false, None)
                .unwrap()
                .is_none());
        }
        let v = Version::parse("0.10.10").unwrap();
        let release = release_info_from_manifests(&m, None, &v, false, None)
            .unwrap()
            .unwrap();
        assert_eq!(release.label(), "0.10.11");
        assert_eq!(release.notes_body, format!("notes for {key}"));
        #[cfg(windows)]
        assert_eq!(release.package_format, "zip");
        #[cfg(unix)]
        assert!(release.is_tar_gz);
    }
}
