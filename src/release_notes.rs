use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

const LEGACY_RELEASE_NOTES_PATH: &str = "release-notes.json";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseNotes {
    pub version: String,
    pub body: String,
    pub preview: bool,
}

#[derive(Debug, Serialize, Deserialize)]
struct StoredReleaseNotes {
    version: String,
    body: String,
    #[serde(default = "default_show_on_startup")]
    show_on_startup: bool,
}

fn default_show_on_startup() -> bool {
    true
}

pub fn pending_path() -> PathBuf {
    notes_path(
        &crate::config::config_path(),
        std::env::consts::OS,
        std::env::consts::ARCH,
        cfg!(target_env = "musl"),
    )
}

// Two builds can share a config directory but receive different updates.
fn notes_path(config: &Path, os: &str, arch: &str, musl: bool) -> PathBuf {
    let suffix = if musl { "-musl" } else { "" };
    config.with_file_name(format!("release-notes-{os}-{arch}{suffix}.json"))
}

fn read_path(path: &Path) -> PathBuf {
    if matches!(path.try_exists(), Ok(false)) {
        path.with_file_name(LEGACY_RELEASE_NOTES_PATH)
    } else {
        path.to_owned()
    }
}

pub fn save_pending(version: &str, body: &str) -> std::io::Result<()> {
    save_pending_to_path(&pending_path(), version, body)
}

fn save_pending_to_path(path: &Path, version: &str, body: &str) -> std::io::Result<()> {
    let body = normalize_body(body);
    if body.is_empty() {
        return clear_pending_at(path);
    }

    write_stored_to_path(
        path,
        &StoredReleaseNotes {
            version: version.to_string(),
            body,
            show_on_startup: true,
        },
    )
}

fn write_stored_to_path(path: &Path, stored: &StoredReleaseNotes) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }

    let json = serde_json::to_string_pretty(stored).map_err(std::io::Error::other)?;
    let tmp_path = path.with_extension(format!("json.tmp.{}", std::process::id()));
    fs::write(&tmp_path, json)?;
    if let Err(err) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }
    Ok(())
}

fn load_stored_from_path(path: &Path) -> Option<StoredReleaseNotes> {
    let content = fs::read_to_string(path).ok()?;
    serde_json::from_str(&content).ok()
}

pub fn load_latest() -> Option<ReleaseNotes> {
    load_latest_from_path(&pending_path(), &crate::build_info::version())
}

fn load_latest_from_path(path: &Path, current_version: &str) -> Option<ReleaseNotes> {
    let source = read_path(path);
    let stored = load_stored_from_path(&source)?;
    let notes = release_notes_from_stored(stored, current_version)?;
    // Legacy notes can document an installed release, but cannot tell us
    // which target a pending update was meant for.
    (source == path || !notes.preview).then_some(notes)
}

fn release_notes_from_stored(
    stored: StoredReleaseNotes,
    current_version: &str,
) -> Option<ReleaseNotes> {
    let body = normalize_body(&stored.body);
    if body.is_empty() {
        return None;
    }

    let preview = match (
        crate::update::Version::parse(&stored.version),
        crate::update::Version::parse(current_version),
    ) {
        (Some(stored_version), Some(current_version)) => stored_version > current_version,
        _ => false,
    };

    Some(ReleaseNotes {
        preview,
        version: stored.version,
        body,
    })
}

pub fn mark_current_version_seen() -> std::io::Result<()> {
    mark_current_version_seen_at(&pending_path(), &crate::build_info::version())
}

fn mark_current_version_seen_at(path: &Path, current_version: &str) -> std::io::Result<()> {
    // Dismissing a legacy note writes only to this build's own cache.
    let Some(mut stored) = load_stored_from_path(&read_path(path)) else {
        return Ok(());
    };
    if stored.version != current_version || !stored.show_on_startup {
        return Ok(());
    }
    stored.show_on_startup = false;
    write_stored_to_path(path, &stored)
}

fn clear_pending_at(path: &Path) -> std::io::Result<()> {
    if path.exists() {
        fs::remove_file(path)
    } else {
        Ok(())
    }
}

pub fn load_preview_from_local_changelog(version: &str) -> Option<ReleaseNotes> {
    let path = Path::new("CHANGELOG.md");
    let content = fs::read_to_string(path).ok()?;
    let body = extract_version_section(&content, version)?;
    Some(ReleaseNotes {
        version: version.to_string(),
        body: normalize_body(&body),
        preview: true,
    })
}

fn extract_version_section(content: &str, version: &str) -> Option<String> {
    let header = format!("## [{version}]");
    let mut collecting = false;
    let mut lines = Vec::new();

    for line in content.lines() {
        if !collecting {
            if line.starts_with(&header) {
                collecting = true;
            }
            continue;
        }

        if line.starts_with("## [") {
            break;
        }

        lines.push(line);
    }

    let body = lines.join("\n").trim().to_string();
    (!body.is_empty()).then_some(body)
}

pub fn normalize_body(body: &str) -> String {
    body.lines()
        .map(str::trim_end)
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_config_keeps_pending_notices_separate_for_each_build() {
        let dir = std::env::temp_dir().join(format!("herdr-note-targets-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let config = dir.join("config.toml");
        let targets = [
            notes_path(&config, "linux", "x86_64", false),
            notes_path(&config, "linux", "x86_64", true),
            notes_path(&config, "macos", "x86_64", false),
            notes_path(&config, "macos", "aarch64", false),
            notes_path(&config, "windows", "x86_64", false),
        ];
        for (n, path) in targets.iter().enumerate() {
            assert!(load_latest_from_path(path, "1.0.0").is_none());
            save_pending_to_path(path, "1.1.0", &format!("target {n}")).unwrap();
        }
        for (n, path) in targets.iter().enumerate() {
            let notes = load_latest_from_path(path, "1.0.0").unwrap();
            assert_eq!(notes.body, format!("target {n}"));
            assert!(notes.preview);
            clear_pending_at(path).unwrap();
        }
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn legacy_notes_are_read_only_history_without_an_update_badge() {
        let dir = std::env::temp_dir().join(format!("herdr-note-migration-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let legacy = dir.join("release-notes.json");
        let path = notes_path(&dir.join("config.toml"), "linux", "x86_64", true);
        fs::write(&legacy, r#"{"version":"1.1.0","body":"history"}"#).unwrap();
        let original = fs::read(&legacy).unwrap();
        assert!(load_latest_from_path(&path, "1.0.0").is_none());
        for current in ["1.1.0", "1.2.0"] {
            let notes = load_latest_from_path(&path, current).unwrap();
            assert_eq!(notes.body, "history");
            assert!(!notes.preview);
        }
        mark_current_version_seen_at(&path, "1.0.0").unwrap();
        assert!(!path.exists());
        mark_current_version_seen_at(&path, "1.1.0").unwrap();
        assert!(!load_stored_from_path(&path).unwrap().show_on_startup);
        save_pending_to_path(&path, "1.3.0", "local").unwrap();
        assert!(load_latest_from_path(&path, "1.1.0").unwrap().preview);
        assert_eq!(fs::read(&legacy).unwrap(), original);
        clear_pending_at(&path).unwrap();
        clear_pending_at(&legacy).unwrap();
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn extracts_version_section() {
        let changelog = "# Changelog\n\n## [0.2.3] - 2026-03-31\n\n### Changed\n- One\n\n## [0.2.2] - 2026-03-30\n\n### Fixed\n- Two\n";
        assert_eq!(
            extract_version_section(changelog, "0.2.3").as_deref(),
            Some("### Changed\n- One")
        );
    }

    #[test]
    fn preserves_headings() {
        assert_eq!(
            normalize_body("### Changed\n- One\n\n### Fixed\n- Two"),
            "### Changed\n- One\n\n### Fixed\n- Two"
        );
    }

    #[test]
    fn load_latest_keeps_future_version_previewable_before_restart() {
        let path = std::env::temp_dir().join(format!(
            "herdr-release-notes-{}-{}.json",
            std::process::id(),
            "preview"
        ));
        let _ = clear_pending_at(&path);
        save_pending_to_path(&path, "0.3.2", "### Changed\n- One").unwrap();

        let notes = load_latest_from_path(&path, "0.3.1").expect("latest notes");
        assert_eq!(notes.version, "0.3.2");
        assert_eq!(notes.body, "### Changed\n- One");
        assert!(notes.preview);

        clear_pending_at(&path).unwrap();
    }

    #[test]
    fn load_latest_does_not_mark_older_saved_version_as_preview() {
        let path = std::env::temp_dir().join(format!(
            "herdr-release-notes-{}-{}.json",
            std::process::id(),
            "stale"
        ));
        let _ = clear_pending_at(&path);
        save_pending_to_path(&path, "0.3.0", "### Changed\n- One").unwrap();

        let notes = load_latest_from_path(&path, "0.3.1").expect("latest notes");
        assert_eq!(notes.version, "0.3.0");
        assert_eq!(notes.body, "### Changed\n- One");
        assert!(!notes.preview);

        clear_pending_at(&path).unwrap();
    }

    #[test]
    fn marking_current_version_seen_preserves_latest_notes() {
        let path = std::env::temp_dir().join(format!(
            "herdr-release-notes-{}-{}.json",
            std::process::id(),
            "seen"
        ));
        let _ = clear_pending_at(&path);
        save_pending_to_path(&path, "0.3.1", "### Changed\n- One").unwrap();

        mark_current_version_seen_at(&path, "0.3.1").unwrap();

        let stored = load_stored_from_path(&path).expect("stored notes");
        assert!(!stored.show_on_startup);
        let latest = load_latest_from_path(&path, "0.3.1").expect("latest notes");
        assert_eq!(latest.version, "0.3.1");
        assert!(!latest.preview);

        clear_pending_at(&path).unwrap();
    }

    #[test]
    fn legacy_notes_without_show_on_startup_remain_available_as_latest() {
        let path = std::env::temp_dir().join(format!(
            "herdr-release-notes-{}-{}.json",
            std::process::id(),
            "legacy"
        ));
        let _ = clear_pending_at(&path);
        fs::write(
            &path,
            "{\n  \"version\": \"0.3.1\",\n  \"body\": \"### Changed\\n- One\"\n}",
        )
        .unwrap();

        assert!(load_latest_from_path(&path, "0.3.1").is_some());

        clear_pending_at(&path).unwrap();
    }
}
