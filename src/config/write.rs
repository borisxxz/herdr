use std::path::Path;

/// Preserve the exact input, including the distinction between an empty file and
/// no file. Only the copy passed to the TOML editor has its BOM normalized.
pub(crate) struct ConfigSnapshot<'a> {
    path: &'a Path,
    original: Option<String>,
}

impl<'a> ConfigSnapshot<'a> {
    pub(crate) fn read(path: &'a Path) -> std::io::Result<Self> {
        Ok(Self {
            path,
            original: super::io::read_raw_config(path)?,
        })
    }

    pub(crate) fn content(&self) -> String {
        super::io::normalize_utf8_bom(self.original.as_deref().unwrap_or_default())
    }

    /// Back up exactly the bytes we validated, including a possible BOM.
    /// Never overwrite an earlier reset or follow a pre-existing backup link.
    pub(crate) fn backup_keys_at(&self, timestamp: u64) -> std::io::Result<std::path::PathBuf> {
        use std::io::{Error, ErrorKind, Write};

        let contents = self.original.as_ref().ok_or(ErrorKind::NotFound)?;
        let base = self.path.file_name().ok_or(ErrorKind::InvalidInput)?;
        for sequence in 0..128 {
            let mut name = base.to_os_string();
            name.push(format!(".bak-keybind-v2-{timestamp}"));
            if sequence != 0 {
                name.push(format!("-{sequence}"));
            }
            let backup = self.path.with_file_name(name);
            let mut file = match crate::platform::create_config_temporary(&backup, true) {
                Ok(file) => file,
                Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error),
            };
            if let Err(error) = file
                .write_all(contents.as_bytes())
                .and_then(|()| file.sync_all())
            {
                drop(file);
                let _ = std::fs::remove_file(&backup);
                return Err(error);
            }
            let parent = backup
                .parent()
                .filter(|dir| !dir.as_os_str().is_empty())
                .unwrap_or(Path::new("."));
            crate::platform::sync_parent_directory(parent)?;
            return Ok(backup);
        }
        Err(Error::new(
            ErrorKind::AlreadyExists,
            crate::i18n::tr("could not create a unique keybinding backup; retry the reset"),
        ))
    }

    // Optimistic check for edits made during parsing or validation. There is
    // no cross-process lock between this comparison and the filesystem write.
    pub(crate) fn save(self, updated: &str) -> std::io::Result<()> {
        if super::io::read_raw_config(self.path)? != self.original {
            return Err(std::io::Error::other(crate::i18n::tr(
                "config changed on disk; reload it and retry",
            )));
        }
        crate::integration::write_user_config(self.path, updated)
    }
}

#[derive(Clone, Copy)]
pub(crate) enum ConfigEdit<'a> {
    Theme(&'a str),
    StatusIndicators(super::StatusIndicatorStyle),
    Sound(bool),
    ToastDelivery(super::ToastDelivery),
    Language(crate::i18n::Lang),
}

impl ConfigEdit<'_> {
    pub(crate) fn description(self) -> &'static str {
        match self {
            Self::Theme(_) => "theme",
            Self::StatusIndicators(_) => "status indicators",
            Self::Sound(_) => "sound setting",
            Self::ToastDelivery(_) => "toast setting",
            Self::Language(_) => "language setting",
        }
    }

    pub(crate) fn apply(self, content: &str) -> String {
        match self {
            Self::Theme(name) => {
                let content =
                    super::upsert_section_value(content, "theme", "name", &format!("\"{name}\""));
                super::upsert_section_bool(&content, "theme", "auto_switch", false)
            }
            Self::StatusIndicators(style) => super::upsert_section_value(
                content,
                "ui",
                "status_indicators",
                &format!("\"{}\"", style.as_str()),
            ),
            Self::Sound(enabled) => {
                super::upsert_section_bool(content, "ui.sound", "enabled", enabled)
            }
            Self::ToastDelivery(delivery) => {
                let value = match delivery {
                    super::ToastDelivery::Off => "\"off\"",
                    super::ToastDelivery::Herdr => "\"herdr\"",
                    super::ToastDelivery::Terminal => "\"terminal\"",
                    super::ToastDelivery::System => "\"system\"",
                };
                let content = super::upsert_section_value(content, "ui.toast", "delivery", value);
                super::remove_section_key(&content, "ui.toast", "enabled")
            }
            Self::Language(language) => {
                super::upsert_top_level_string(content, "language", language.as_str())
            }
        }
    }

    fn matches_expected_edit(self, before: &toml::Table, after: &toml::Table) -> bool {
        let mut expected = before.clone();
        let applied = match self {
            Self::Theme(name) => {
                super::set_toml_table_path(
                    &mut expected,
                    &["theme", "name"],
                    toml::Value::String(name.to_string()),
                ) && super::set_toml_table_path(
                    &mut expected,
                    &["theme", "auto_switch"],
                    toml::Value::Boolean(false),
                )
            }
            Self::StatusIndicators(style) => super::set_toml_table_path(
                &mut expected,
                &["ui", "status_indicators"],
                toml::Value::String(style.as_str().to_string()),
            ),
            Self::Sound(enabled) => super::set_toml_table_path(
                &mut expected,
                &["ui", "sound", "enabled"],
                toml::Value::Boolean(enabled),
            ),
            Self::ToastDelivery(delivery) => {
                let expected_val = match delivery {
                    super::ToastDelivery::Off => "off",
                    super::ToastDelivery::Herdr => "herdr",
                    super::ToastDelivery::Terminal => "terminal",
                    super::ToastDelivery::System => "system",
                };
                let ok = super::set_toml_table_path(
                    &mut expected,
                    &["ui", "toast", "delivery"],
                    toml::Value::String(expected_val.to_string()),
                );
                super::remove_toml_table_path(&mut expected, &["ui", "toast", "enabled"]);
                ok
            }
            Self::Language(language) => super::set_toml_table_path(
                &mut expected,
                &["language"],
                toml::Value::String(language.as_str().to_string()),
            ),
        };
        applied && super::toml_tables_semantically_equal(after, &expected)
    }
}

fn update_file_at_checked(
    path: &std::path::Path,
    description: &str,
    update: impl FnOnce(&str) -> Result<String, String>,
    verify: Option<impl FnOnce(&toml::Table, &toml::Table) -> bool>,
) -> Result<(), String> {
    // A description names the setting inside a message shown by the settings
    // UI, so it follows the interface language. Callers pass the English
    // spelling; it is never shown on its own.
    let description = crate::i18n::tr_str(description);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| {
            crate::i18n::trf(
                "failed to create config directory: {0}",
                &[&error.to_string()],
            )
        })?;
    }
    let snapshot = ConfigSnapshot::read(path).map_err(|error| {
        crate::i18n::trf(
            "failed to read config before saving {0}: {1}",
            &[&description, &error.to_string()],
        )
    })?;
    let content = snapshot.content();
    let before = toml::from_str::<toml::Table>(&content).map_err(|error| {
        crate::i18n::trf(
            "failed to save {0}: {1}",
            &[&description, &error.to_string()],
        )
    })?;
    let updated = update(&content)?;
    let parsed = toml::from_str::<toml::Table>(&updated).map_err(|error| {
        crate::i18n::trf(
            "failed to save {0}: {1}",
            &[&description, &error.to_string()],
        )
    })?;
    if let Some(verify) = verify {
        if !verify(&before, &parsed) {
            return Err(crate::i18n::trf(
                "failed to save {0}: {1}",
                &[&description, "updated TOML did not contain expected value"],
            ));
        }
    }
    snapshot.save(&updated).map_err(|error| {
        crate::i18n::trf(
            "failed to save {0}: {1}",
            &[&description, &error.to_string()],
        )
    })
}

pub(crate) fn update_file_at(
    path: &std::path::Path,
    description: &str,
    update: impl FnOnce(&str) -> String,
) -> Result<(), String> {
    try_update_file_at(path, description, |content| Ok(update(content)))
}

pub(crate) fn try_update_file_at(
    path: &std::path::Path,
    description: &str,
    update: impl FnOnce(&str) -> Result<String, String>,
) -> Result<(), String> {
    update_file_at_checked(
        path,
        description,
        update,
        None::<fn(&toml::Table, &toml::Table) -> bool>,
    )
}

pub(crate) fn write_edit(edit: ConfigEdit<'_>) -> Result<(), String> {
    update_file_at_checked(
        &super::config_path(),
        edit.description(),
        |content| Ok(edit.apply(content)),
        Some(|before: &toml::Table, after: &toml::Table| edit.matches_expected_edit(before, after)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reset_backups_never_replace_an_earlier_copy_and_preserve_raw_bytes() {
        let dir = std::env::temp_dir().join(format!("herdr-key-reset-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("快捷键.toml");
        let old = dir.join("快捷键.toml.bak-keybind-v2-100");
        std::fs::write(&old, b"prior backup").unwrap();
        let original = b"\xef\xbb\xbf[keys]\r\nprefix = \"ctrl+a\"\r\n";
        std::fs::write(&path, original).unwrap();
        let snapshot = ConfigSnapshot::read(&path).unwrap();
        let backup = snapshot.backup_keys_at(100).unwrap();
        assert_eq!(backup, dir.join("快捷键.toml.bak-keybind-v2-100-1"));
        assert_eq!(std::fs::read(&backup).unwrap(), original);
        assert_eq!(std::fs::read(&old).unwrap(), b"prior backup");

        std::fs::write(&path, b"# external edit").unwrap();
        let second = snapshot.backup_keys_at(100).unwrap();
        assert_ne!(backup, second);
        assert_eq!(std::fs::read(&second).unwrap(), original);
        assert!(snapshot.save("").is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"# external edit");

        // A full reservation set fails closed, without reusing any name.
        for i in 3..128 {
            std::fs::write(
                dir.join(format!("快捷键.toml.bak-keybind-v2-100-{i}")),
                b"busy",
            )
            .unwrap();
        }
        let latest = ConfigSnapshot::read(&path).unwrap();
        assert_eq!(
            latest.backup_keys_at(100).unwrap_err().kind(),
            std::io::ErrorKind::AlreadyExists
        );
        assert_eq!(std::fs::read(&path).unwrap(), b"# external edit");
        assert_eq!(std::fs::read(&old).unwrap(), b"prior backup");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn update_preserves_external_edits_creation_and_deletion() {
        let dir = std::env::temp_dir().join(format!("herdr-snapshot-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        let original = "language = \"zh\"\n";
        let changed = "\u{feff}language = \"zh\"\n";
        std::fs::write(&path, original).unwrap();
        let result = update_file_at(&path, "language setting", |_| {
            std::fs::write(&path, changed).unwrap();
            "language = \"en\"\n".to_owned()
        });
        assert!(result.is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), changed);

        let snapshot = ConfigSnapshot::read(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert!(snapshot.save(original).is_err());
        assert!(!path.exists());

        let snapshot = ConfigSnapshot::read(&path).unwrap();
        std::fs::write(&path, "").unwrap();
        assert!(snapshot.save(original).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn update_does_not_edit_invalid_utf8_or_multiply_linked_files() {
        let dir = std::env::temp_dir().join(format!("herdr-io-guard-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        let damaged = b"language = \"en\"\n\xff";
        std::fs::write(&path, damaged).unwrap();
        let result = update_file_at(&path, "language setting", |_| panic!("must not edit"));
        assert!(result.is_err());
        assert_eq!(std::fs::read(&path).unwrap(), damaged);

        let original = "language = \"zh\"\n";
        std::fs::write(&path, original).unwrap();
        let alias = dir.join("also-config.toml");
        if std::fs::hard_link(&path, &alias).is_ok() {
            let result = update_file_at(&path, "language setting", |_| {
                "language = \"en\"\n".to_owned()
            });
            assert!(result.is_err());
            assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
            assert_eq!(std::fs::read_to_string(&alias).unwrap(), original);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn update_file_at_does_not_move_a_leading_bom_into_the_file() {
        let dir = std::env::temp_dir().join(format!("herdr-config-bom-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        std::fs::write(
            &path,
            b"\xEF\xBB\xBF[terminal]\ndefault_shell = \"pwsh.exe\"\n",
        )
        .unwrap();

        update_file_at(&path, "onboarding setting", |content| {
            crate::config::upsert_top_level_bool(content, "onboarding", false)
        })
        .unwrap();

        let written = std::fs::read_to_string(&path).unwrap();
        let _ = std::fs::remove_dir_all(dir);

        assert!(
            !written.contains('\u{feff}'),
            "unexpected BOM in {written:?}"
        );
        assert!(
            toml::from_str::<toml::Value>(&written).is_ok(),
            "written config is not valid TOML: {written:?}"
        );
    }

    #[test]
    fn language_edit_writes_and_replaces_the_top_level_entry() {
        let written = ConfigEdit::Language(crate::i18n::Lang::Zh).apply("theme.name = \"nord\"\n");
        assert_eq!(
            toml::from_str::<toml::Value>(&written).unwrap()["language"].as_str(),
            Some("zh")
        );

        let replaced = ConfigEdit::Language(crate::i18n::Lang::En).apply(&written);
        assert_eq!(
            toml::from_str::<toml::Value>(&replaced).unwrap()["language"].as_str(),
            Some("en")
        );
        assert_eq!(replaced.matches("language =").count(), 1);
    }

    #[test]
    fn edit_descriptions_stay_english_in_every_language() {
        // A description names the setting inside a message, so it keeps the
        // English text; the message translates it for the reader.
        let _lock = crate::i18n::testing::lock_lang();
        let _restore = crate::i18n::testing::RestoreLang::new(crate::i18n::Lang::Zh);

        assert_eq!(
            ConfigEdit::Language(crate::i18n::Lang::Zh).description(),
            "language setting"
        );
        assert_eq!(ConfigEdit::Sound(true).description(), "sound setting");
        assert_eq!(ConfigEdit::Theme("nord").description(), "theme");
    }

    #[test]
    fn save_errors_name_the_setting_in_the_interface_language() {
        let _lock = crate::i18n::testing::lock_lang();
        let _restore = crate::i18n::testing::RestoreLang::new(crate::i18n::Lang::Zh);

        // A directory cannot be saved as a file, so the save fails after the
        // description has been chosen.
        let dir = std::env::temp_dir().join(format!("herdr-config-save-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let error =
            update_file_at(&dir, "language setting", |content| content.to_string()).unwrap_err();
        let _ = std::fs::remove_dir_all(&dir);

        assert!(error.contains("语言设置"), "unexpected message: {error}");
        assert!(
            !error.contains("language setting"),
            "unexpected message: {error}"
        );
    }

    #[test]
    fn update_file_at_refuses_to_overwrite_valid_config_with_invalid_toml() {
        let dir = std::env::temp_dir().join(format!(
            "herdr-config-validate-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        let original = "language = \"en\"\n[ui]\nmode = \"tui\"\n";
        std::fs::write(&path, original).unwrap();

        let err = update_file_at(&path, "language setting", |content| {
            format!("language = \"zh\"\n{content}")
        })
        .unwrap_err();
        let after = std::fs::read_to_string(&path).unwrap();
        let _ = std::fs::remove_dir_all(&dir);

        assert!(
            err.contains("duplicate key") || err.contains("failed to save"),
            "unexpected error: {err}"
        );
        assert_eq!(
            after, original,
            "original valid config must not be corrupted"
        );
    }

    #[test]
    fn toast_delivery_edit_removes_a_root_level_dotted_key() {
        let updated = ConfigEdit::ToastDelivery(crate::config::ToastDelivery::Off)
            .apply("ui.toast.enabled = true\n");
        let parsed = toml::from_str::<toml::Table>(&updated).unwrap_or_else(|error| {
            panic!("updated config is not valid TOML ({error}): {updated:?}")
        });
        assert_eq!(
            parsed["ui"]["toast"]["delivery"].as_str(),
            Some("off"),
            "updated config: {updated:?}"
        );
        assert!(
            parsed["ui"]["toast"].get("enabled").is_none(),
            "legacy dotted enabled key must be removed, updated config: {updated:?}"
        );
    }

    #[test]
    fn update_refuses_to_write_when_existing_config_is_already_invalid_toml() {
        let dir = std::env::temp_dir().join(format!(
            "herdr-config-invalid-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        let original = "theme.name =\n";
        std::fs::write(&path, original).unwrap();

        let error = update_file_at(&path, "language setting", |content| {
            format!("language = \"zh\"\n{content}")
        })
        .unwrap_err();
        let after = std::fs::read_to_string(&path).unwrap();
        let _ = std::fs::remove_dir_all(dir);

        assert!(
            !error.is_empty(),
            "saving over an invalid config must fail instead of writing blindly"
        );
        assert_eq!(
            after, original,
            "invalid config must not be overwritten without validation"
        );
    }
}
