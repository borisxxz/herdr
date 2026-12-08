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

    fn matches_parsed(self, parsed: &toml::Table) -> bool {
        match self {
            Self::Theme(name) => parsed
                .get("theme")
                .and_then(toml::Value::as_table)
                .is_some_and(|table| {
                    table.get("name").and_then(toml::Value::as_str) == Some(name)
                        && table.get("auto_switch").and_then(toml::Value::as_bool) == Some(false)
                }),
            Self::StatusIndicators(style) => {
                parsed
                    .get("ui")
                    .and_then(toml::Value::as_table)
                    .and_then(|table| table.get("status_indicators"))
                    .and_then(toml::Value::as_str)
                    == Some(style.as_str())
            }
            Self::Sound(enabled) => {
                parsed
                    .get("ui")
                    .and_then(toml::Value::as_table)
                    .and_then(|table| table.get("sound"))
                    .and_then(toml::Value::as_table)
                    .and_then(|table| table.get("enabled"))
                    .and_then(toml::Value::as_bool)
                    == Some(enabled)
            }
            Self::ToastDelivery(delivery) => {
                let expected = match delivery {
                    super::ToastDelivery::Off => "off",
                    super::ToastDelivery::Herdr => "herdr",
                    super::ToastDelivery::Terminal => "terminal",
                    super::ToastDelivery::System => "system",
                };
                parsed
                    .get("ui")
                    .and_then(toml::Value::as_table)
                    .and_then(|table| table.get("toast"))
                    .and_then(toml::Value::as_table)
                    .is_some_and(|table| {
                        table.get("delivery").and_then(toml::Value::as_str) == Some(expected)
                            && !table.contains_key("enabled")
                    })
            }
            Self::Language(language) => {
                parsed.get("language").and_then(toml::Value::as_str) == Some(language.as_str())
            }
        }
    }
}

fn update_file_at_checked(
    path: &std::path::Path,
    description: &str,
    update: impl FnOnce(&str) -> String,
    verify: Option<impl FnOnce(&toml::Table) -> bool>,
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
    let content = match super::io::read_optional_config(path) {
        Ok(Some(content)) => content,
        Ok(None) => String::new(),
        Err(error) => {
            return Err(crate::i18n::trf(
                "failed to read config before saving {0}: {1}",
                &[&description, &error.to_string()],
            ));
        }
    };
    let updated = update(&content);
    if toml::from_str::<toml::Table>(&content).is_ok() {
        let parsed = toml::from_str::<toml::Table>(&updated).map_err(|error| {
            crate::i18n::trf(
                "failed to save {0}: {1}",
                &[&description, &error.to_string()],
            )
        })?;
        if let Some(verify) = verify {
            if !verify(&parsed) {
                return Err(crate::i18n::trf(
                    "failed to save {0}: {1}",
                    &[&description, "updated TOML did not contain expected value"],
                ));
            }
        }
    }
    std::fs::write(path, updated).map_err(|error| {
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
    update_file_at_checked(path, description, update, None::<fn(&toml::Table) -> bool>)
}

pub(crate) fn write_edit(edit: ConfigEdit<'_>) -> Result<(), String> {
    update_file_at_checked(
        &super::config_path(),
        edit.description(),
        |content| edit.apply(content),
        Some(|parsed: &toml::Table| edit.matches_parsed(parsed)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
