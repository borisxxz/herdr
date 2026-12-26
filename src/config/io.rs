use std::path::{Path, PathBuf};

use tracing::warn;

use super::{model::LoadedConfig, Config, CONFIG_PATH_ENV_VAR};

const KNOWN_TOP_LEVEL_CONFIG_KEYS: &[&str] = &[
    "advanced",
    "experimental",
    "keys",
    "language",
    "onboarding",
    "remote",
    "server",
    "session",
    "terminal",
    "theme",
    "ui",
    "update",
    "worktrees",
];

const PORTABLE_MARKER_FILE: &str = "herdr.portable";
#[cfg(windows)]
const PORTABLE_ENV_VAR: &str = "HERDR_PORTABLE";

pub fn app_dir_name() -> &'static str {
    if cfg!(debug_assertions) {
        "herdr-dev"
    } else {
        "herdr"
    }
}

fn portable_sub_dir_for_exe(exe_path: Option<&Path>, bucket: &str) -> Option<PathBuf> {
    let exe_dir = exe_path?.parent()?;
    exe_dir
        .join(PORTABLE_MARKER_FILE)
        .exists()
        .then(|| exe_dir.join("data").join(bucket).join(app_dir_name()))
}

#[cfg(windows)]
fn env_flag_is_truthy(value: Option<&std::ffi::OsStr>) -> bool {
    value.and_then(std::ffi::OsStr::to_str).is_some_and(|raw| {
        matches!(
            raw.trim().to_ascii_lowercase().as_str(),
            "1" | "true" | "yes" | "on"
        )
    })
}

#[cfg(windows)]
fn normalize_windows_path_for_prefix(path: &Path) -> PathBuf {
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|cwd| cwd.join(path))
            .unwrap_or_else(|_| path.to_path_buf())
    };
    let mut tail = Vec::new();
    let mut probe = abs.as_path();
    let resolved_base = loop {
        if let Ok(canon) = std::fs::canonicalize(probe) {
            break canon;
        }
        match (probe.parent(), probe.file_name()) {
            (Some(parent), Some(name)) => {
                tail.push(name.to_os_string());
                probe = parent;
            }
            _ => break abs.clone(),
        }
    };
    let mut combined = resolved_base;
    for part in tail.into_iter().rev() {
        combined.push(part);
    }
    let raw = combined.to_string_lossy();
    let stripped = raw
        .strip_prefix(r"\\?\UNC\")
        .map(|rest| format!(r"\\{rest}"))
        .or_else(|| raw.strip_prefix(r"\\?\").map(str::to_owned))
        .unwrap_or_else(|| raw.into_owned());
    let mut out = PathBuf::new();
    for comp in Path::new(&stripped).components() {
        match comp {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

#[cfg(windows)]
fn path_is_within_dir(candidate: &Path, dir: &Path) -> bool {
    let dir_norm = normalize_windows_path_for_prefix(dir);
    let cand_norm = normalize_windows_path_for_prefix(candidate);
    let dir_comps: Vec<String> = dir_norm
        .components()
        .map(|c| c.as_os_str().to_string_lossy().to_ascii_lowercase())
        .collect();
    let cand_comps: Vec<String> = cand_norm
        .components()
        .map(|c| c.as_os_str().to_string_lossy().to_ascii_lowercase())
        .collect();
    !dir_comps.is_empty()
        && cand_comps.len() >= dir_comps.len()
        && cand_comps[..dir_comps.len()] == dir_comps[..]
}

#[cfg(windows)]
fn is_portable_install_with_env(
    exe_path: Option<&Path>,
    portable_env: Option<&std::ffi::OsStr>,
    xdg_config_home: Option<&std::ffi::OsStr>,
    xdg_state_home: Option<&std::ffi::OsStr>,
) -> bool {
    if env_flag_is_truthy(portable_env) {
        return true;
    }
    let Some(exe_dir) = exe_path.and_then(Path::parent) else {
        return false;
    };
    if exe_dir.join(PORTABLE_MARKER_FILE).exists() {
        return true;
    }
    [xdg_config_home, xdg_state_home]
        .into_iter()
        .flatten()
        .filter(|val| !val.is_empty())
        .any(|val| path_is_within_dir(Path::new(val), exe_dir))
}

#[cfg(windows)]
pub(crate) fn is_portable_install() -> bool {
    let exe = std::env::current_exe().ok();
    is_portable_install_with_env(
        exe.as_deref(),
        std::env::var_os(PORTABLE_ENV_VAR).as_deref(),
        std::env::var_os("XDG_CONFIG_HOME").as_deref(),
        std::env::var_os("XDG_STATE_HOME").as_deref(),
    )
}

fn portable_sub_dir(bucket: &str) -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    portable_sub_dir_for_exe(Some(exe.as_path()), bucket)
}

pub fn config_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("XDG_CONFIG_HOME").filter(|dir| !dir.is_empty()) {
        return PathBuf::from(dir).join(app_dir_name());
    }
    if let Some(dir) = portable_sub_dir("config") {
        return dir;
    }
    platform_config_dir()
}

pub fn state_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("XDG_STATE_HOME").filter(|dir| !dir.is_empty()) {
        return PathBuf::from(dir).join(app_dir_name());
    }
    if let Some(dir) = portable_sub_dir("state") {
        return dir;
    }
    platform_state_dir()
}

#[cfg(windows)]
fn platform_config_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("APPDATA") {
        return PathBuf::from(dir).join(app_dir_name());
    }
    if let Ok(profile) = std::env::var("USERPROFILE") {
        return PathBuf::from(profile)
            .join("AppData")
            .join("Roaming")
            .join(app_dir_name());
    }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home).join(format!(".config/{}", app_dir_name()));
    }
    std::env::temp_dir().join(app_dir_name())
}

#[cfg(not(windows))]
fn platform_config_dir() -> PathBuf {
    if let Ok(home) = std::env::var("HOME") {
        PathBuf::from(home).join(format!(".config/{}", app_dir_name()))
    } else {
        std::env::temp_dir().join(app_dir_name())
    }
}

#[cfg(windows)]
fn platform_state_dir() -> PathBuf {
    if let Ok(dir) = std::env::var("LOCALAPPDATA") {
        return PathBuf::from(dir).join(app_dir_name());
    }
    if let Ok(profile) = std::env::var("USERPROFILE") {
        return PathBuf::from(profile)
            .join("AppData")
            .join("Local")
            .join(app_dir_name());
    }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home).join(format!(".local/state/{}", app_dir_name()));
    }
    std::env::temp_dir().join(format!("{}-state", app_dir_name()))
}

#[cfg(not(windows))]
fn platform_state_dir() -> PathBuf {
    if let Ok(home) = std::env::var("HOME") {
        PathBuf::from(home).join(format!(".local/state/{}", app_dir_name()))
    } else {
        std::env::temp_dir().join(format!("{}-state", app_dir_name()))
    }
}

/// Normalize UTF-8 byte-order marks in config text.
///
/// TOML tolerates a single BOM at the very start of the document, but a BOM at
/// the start of a later line makes the parser reject the whole file. A
/// line-oriented edit can displace a leading BOM into the middle of the file,
/// so drop line-start BOMs that the TOML parser actually rejects. A U+FEFF that
/// is valid string data is kept, because its parse error would not point at it.
pub(super) fn normalize_utf8_bom(content: &str) -> String {
    let content = content.strip_prefix('\u{feff}').unwrap_or(content);
    if !content.contains('\u{feff}') {
        return content.to_owned();
    }

    let mut normalized = content.to_owned();
    while let Err(error) = normalized.parse::<toml::Value>() {
        let Some(span) = error.span() else {
            break;
        };
        if normalized.get(span.clone()) != Some("\u{feff}") {
            break;
        }
        normalized.replace_range(span, "");
    }
    normalized
}

pub(super) fn read_raw_config(path: &Path) -> std::io::Result<Option<String>> {
    match std::fs::read_to_string(path) {
        Ok(content) => Ok(Some(content)),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err),
    }
}

fn read_optional_config(path: &Path) -> std::io::Result<Option<String>> {
    Ok(read_raw_config(path)?.as_deref().map(normalize_utf8_bom))
}

impl Config {
    pub fn load() -> LoadedConfig {
        let path = config_path();
        let content = match read_optional_config(&path) {
            Ok(Some(content)) => content,
            Ok(None) => {
                return LoadedConfig {
                    config: Self::default(),
                    diagnostics: Vec::new(),
                    invalid_sections: Vec::new(),
                };
            }
            Err(err) => {
                warn!(err = %err, "config read error, using defaults");
                return LoadedConfig {
                    config: Self::default(),
                    diagnostics: vec![format!("config read error: {err}; using defaults")],
                    invalid_sections: Vec::new(),
                };
            }
        };

        match deserialize_with_ignored::<Config, _>(toml::Deserializer::new(&content)) {
            Ok((config, ignored_keys)) => {
                let (unknown_sections, mut diagnostics) =
                    unknown_top_level_sections_from_str(&content);
                diagnostics.extend(unknown_config_key_diagnostics(
                    ignored_keys
                        .into_iter()
                        .filter(|path| {
                            !matches!(path.as_slice(), [ConfigKeyPathSegment::Key(key)] if unknown_sections.contains(key))
                        })
                        .collect(),
                    None,
                ));
                diagnostics.extend(config.collect_diagnostics());
                LoadedConfig {
                    config,
                    diagnostics,
                    invalid_sections: Vec::new(),
                }
            }
            Err(err) => {
                warn!(err = %err, "config parse error, using defaults");
                LoadedConfig {
                    config: Self::default(),
                    diagnostics: vec![format!("config parse error: {err}; using defaults")],
                    invalid_sections: Vec::new(),
                }
            }
        }
    }
}

pub(super) fn resolve_config_relative_path(path: &Path) -> PathBuf {
    if path.is_absolute() {
        return path.to_path_buf();
    }

    config_path()
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join(path)
}

pub fn config_path() -> PathBuf {
    if let Ok(path) = std::env::var(CONFIG_PATH_ENV_VAR) {
        return PathBuf::from(path);
    }
    config_dir().join("config.toml")
}

pub fn config_diagnostic_summary(diagnostics: &[String]) -> Option<String> {
    if diagnostics.is_empty() {
        return None;
    }

    let target = config_path()
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("config.toml")
        .to_string();
    let read_error = diagnostics
        .iter()
        .any(|diagnostic| diagnostic.starts_with("config read error:"));
    let template = if diagnostics
        .iter()
        .any(|diagnostic| diagnostic.contains("using defaults"))
    {
        if read_error {
            "{0} unreadable; using defaults; herdr config check"
        } else {
            "{0} invalid; using defaults; herdr config check"
        }
    } else if diagnostics
        .iter()
        .any(|diagnostic| diagnostic.contains("keeping current config"))
    {
        if read_error {
            "{0} unreadable; keeping current config; herdr config check"
        } else {
            "{0} invalid; keeping current config; herdr config check"
        }
    } else if diagnostics
        .iter()
        .all(|diagnostic| diagnostic.starts_with("unknown config key "))
    {
        "{0} has unknown keys; herdr config check"
    } else {
        "{0}; herdr config check"
    };

    // The banner is interface text and follows the interface language. The
    // impact above is chosen from the diagnostics themselves, which stay in
    // English for logs and scripts.
    Some(crate::i18n::trf(template, &[&target]))
}

pub fn load_live_config() -> Result<LoadedConfig, Vec<String>> {
    let path = config_path();
    let content = match read_optional_config(&path) {
        Ok(Some(content)) => content,
        Ok(None) => {
            return Ok(LoadedConfig {
                config: Config::default(),
                diagnostics: Vec::new(),
                invalid_sections: Vec::new(),
            });
        }
        Err(err) => {
            return Err(vec![format!(
                "config read error: {err}; keeping current config"
            )]);
        }
    };
    load_live_config_from_str(&content)
}

fn load_live_config_from_str(content: &str) -> Result<LoadedConfig, Vec<String>> {
    let value = content
        .parse::<toml::Value>()
        .map_err(|err| vec![format!("config parse error: {err}; keeping current config")])?;
    let table = value.as_table().ok_or_else(|| {
        vec![
            "config parse error: top-level config must be a table; keeping current config"
                .to_string(),
        ]
    })?;

    let mut config = Config::default();
    let mut diagnostics = unknown_top_level_section_diagnostics(table);
    diagnostics.extend(unknown_top_level_config_key_diagnostics(table));
    let mut invalid_sections = Vec::new();

    if let Some(value) = table.get("onboarding") {
        match value.clone().try_into::<Option<bool>>() {
            Ok(onboarding) => config.onboarding = onboarding,
            Err(err) => diagnostics.push(crate::i18n::trf(
                "invalid onboarding setting: {0}; keeping current onboarding state",
                &[&err.to_string()],
            )),
        }
    }

    if let Some(value) = table.get("language") {
        match value.as_str() {
            Some(language) => config.language = Some(language.to_string()),
            None => diagnostics.push(
                crate::i18n::tr(
                    "invalid language setting: expected a string; keeping current language state",
                )
                .to_string(),
            ),
        }
    }

    load_live_section(
        table,
        "theme",
        "theme config",
        &mut diagnostics,
        &mut invalid_sections,
        |section| config.theme = section,
    );
    load_live_section(
        table,
        "keys",
        "keybinding config",
        &mut diagnostics,
        &mut invalid_sections,
        |section| config.keys = section,
    );
    load_live_section(
        table,
        "terminal",
        "terminal config",
        &mut diagnostics,
        &mut invalid_sections,
        |section| config.terminal = section,
    );
    load_live_section(
        table,
        "session",
        "session config",
        &mut diagnostics,
        &mut invalid_sections,
        |section| config.session = section,
    );
    load_live_section(
        table,
        "server",
        "server config",
        &mut diagnostics,
        &mut invalid_sections,
        |section| config.server = section,
    );
    load_live_section(
        table,
        "update",
        "update config",
        &mut diagnostics,
        &mut invalid_sections,
        |section| config.update = section,
    );
    load_live_section(
        table,
        "ui",
        "ui config",
        &mut diagnostics,
        &mut invalid_sections,
        |section| config.ui = section,
    );
    load_live_section(
        table,
        "advanced",
        "advanced config",
        &mut diagnostics,
        &mut invalid_sections,
        |section| config.advanced = section,
    );
    load_live_section(
        table,
        "worktrees",
        "worktree config",
        &mut diagnostics,
        &mut invalid_sections,
        |section| config.worktrees = section,
    );
    load_live_section(
        table,
        "experimental",
        "experimental config",
        &mut diagnostics,
        &mut invalid_sections,
        |section| config.experimental = section,
    );
    load_live_section(
        table,
        "remote",
        "remote config",
        &mut diagnostics,
        &mut invalid_sections,
        |section| config.remote = section,
    );

    diagnostics.extend(config.theme.diagnostics());

    Ok(LoadedConfig {
        config,
        diagnostics,
        invalid_sections,
    })
}

fn unknown_top_level_sections_from_str(content: &str) -> (Vec<String>, Vec<String>) {
    let Ok(value) = content.parse::<toml::Value>() else {
        return (Vec::new(), Vec::new());
    };
    let Some(table) = value.as_table() else {
        return (Vec::new(), Vec::new());
    };

    let mut keys = Vec::new();
    let mut diagnostics = Vec::new();
    for (key, value) in table {
        if let Some(diagnostic) = unknown_top_level_section_diagnostic(key, value) {
            keys.push(key.clone());
            diagnostics.push(diagnostic);
        }
    }
    (keys, diagnostics)
}

fn unknown_top_level_section_diagnostics(
    table: &toml::map::Map<String, toml::Value>,
) -> Vec<String> {
    table
        .iter()
        .filter_map(|(key, value)| unknown_top_level_section_diagnostic(key, value))
        .collect()
}

fn unknown_top_level_section_diagnostic(key: &str, value: &toml::Value) -> Option<String> {
    if KNOWN_TOP_LEVEL_CONFIG_KEYS.contains(&key) {
        return None;
    }

    let header = if value.is_table() {
        format!("[{key}]")
    } else if value
        .as_array()
        .is_some_and(|items| !items.is_empty() && items.iter().all(toml::Value::is_table))
    {
        format!("[[{key}]]")
    } else {
        return None;
    };

    if key == "toast" {
        Some(format!(
            "unknown config section {header}; did you mean [ui.toast]? ignoring section"
        ))
    } else {
        Some(format!("unknown config section {header}; ignoring section"))
    }
}

fn unknown_top_level_config_key_diagnostics(
    table: &toml::map::Map<String, toml::Value>,
) -> Vec<String> {
    let paths = table
        .iter()
        .filter(|(key, value)| {
            !KNOWN_TOP_LEVEL_CONFIG_KEYS.contains(&key.as_str())
                && unknown_top_level_section_diagnostic(key, value).is_none()
        })
        .map(|(key, _)| vec![ConfigKeyPathSegment::Key(key.clone())])
        .collect();
    unknown_config_key_diagnostics(paths, None)
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum ConfigKeyPathSegment {
    Key(String),
    Index(usize),
}

fn config_key_path(path: &serde_ignored::Path<'_>) -> Vec<ConfigKeyPathSegment> {
    fn visit(path: &serde_ignored::Path<'_>, segments: &mut Vec<ConfigKeyPathSegment>) {
        match path {
            serde_ignored::Path::Root => {}
            serde_ignored::Path::Seq { parent, index } => {
                visit(parent, segments);
                segments.push(ConfigKeyPathSegment::Index(*index));
            }
            serde_ignored::Path::Map { parent, key } => {
                visit(parent, segments);
                segments.push(ConfigKeyPathSegment::Key(key.clone()));
            }
            serde_ignored::Path::Some { parent }
            | serde_ignored::Path::NewtypeStruct { parent }
            | serde_ignored::Path::NewtypeVariant { parent } => visit(parent, segments),
        }
    }

    let mut segments = Vec::new();
    visit(path, &mut segments);
    segments
}

fn format_config_key_path(path: &[ConfigKeyPathSegment]) -> String {
    path.iter()
        .map(|segment| match segment {
            ConfigKeyPathSegment::Key(key)
                if !key.is_empty()
                    && key.bytes().all(|byte| {
                        byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-')
                    }) =>
            {
                key.clone()
            }
            ConfigKeyPathSegment::Key(key) => toml::Value::String(key.clone()).to_string(),
            ConfigKeyPathSegment::Index(index) => index.to_string(),
        })
        .collect::<Vec<_>>()
        .join(".")
}

fn unknown_config_key_diagnostics(
    paths: Vec<Vec<ConfigKeyPathSegment>>,
    section: Option<&str>,
) -> Vec<String> {
    let mut paths: Vec<Vec<ConfigKeyPathSegment>> = paths
        .into_iter()
        .map(|mut path| {
            if let Some(section) = section {
                path.insert(0, ConfigKeyPathSegment::Key(section.to_string()));
            }
            path
        })
        .collect();
    paths.sort();
    paths.dedup();
    paths
        .into_iter()
        .map(|path| {
            format!(
                "unknown config key {}; ignoring key",
                format_config_key_path(&path)
            )
        })
        .collect()
}

fn deserialize_with_ignored<'de, T, D>(
    deserializer: D,
) -> Result<(T, Vec<Vec<ConfigKeyPathSegment>>), D::Error>
where
    T: serde::Deserialize<'de>,
    D: serde::Deserializer<'de>,
{
    let mut ignored = Vec::new();
    let value = serde_ignored::deserialize(deserializer, |path| {
        ignored.push(config_key_path(&path));
    })?;
    Ok((value, ignored))
}

fn load_live_section<T>(
    table: &toml::map::Map<String, toml::Value>,
    section: &'static str,
    label: &str,
    diagnostics: &mut Vec<String>,
    invalid_sections: &mut Vec<String>,
    apply: impl FnOnce(T),
) where
    T: serde::de::DeserializeOwned,
{
    let Some(value) = table.get(section) else {
        return;
    };

    match deserialize_with_ignored(value.clone()) {
        Ok((section_config, ignored_keys)) => {
            diagnostics.extend(unknown_config_key_diagnostics(ignored_keys, Some(section)));
            apply(section_config);
        }
        Err(err) => {
            diagnostics.push(format!(
                "invalid {label}: {err}; keeping current {section} settings"
            ));
            invalid_sections.push(section.to_string());
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum TomlMultiline {
    #[default]
    None,
    Basic,
    Literal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct TomlScanState {
    multiline: TomlMultiline,
    bracket_depth: usize,
}

impl TomlScanState {
    fn is_statement_start(self) -> bool {
        self.multiline == TomlMultiline::None && self.bracket_depth == 0
    }

    fn advance(mut self, line: &str) -> Self {
        let bytes = line.as_bytes();
        let mut i = 0;
        let mut in_single_line_basic = false;
        let mut in_single_line_literal = false;
        while i < bytes.len() {
            match self.multiline {
                TomlMultiline::Basic => {
                    if bytes[i] == b'\\' {
                        i = (i + 2).min(bytes.len());
                    } else if bytes[i] == b'"' {
                        let mut run = 1;
                        while i + run < bytes.len() && bytes[i + run] == b'"' {
                            run += 1;
                        }
                        if run >= 3 {
                            self.multiline = TomlMultiline::None;
                            i += run.min(5);
                        } else {
                            i += run;
                        }
                    } else {
                        i += 1;
                    }
                }
                TomlMultiline::Literal => {
                    if bytes[i] == b'\'' {
                        let mut run = 1;
                        while i + run < bytes.len() && bytes[i + run] == b'\'' {
                            run += 1;
                        }
                        if run >= 3 {
                            self.multiline = TomlMultiline::None;
                            i += run.min(5);
                        } else {
                            i += run;
                        }
                    } else {
                        i += 1;
                    }
                }
                TomlMultiline::None => {
                    if in_single_line_basic {
                        if bytes[i] == b'\\' {
                            i = (i + 2).min(bytes.len());
                        } else {
                            if bytes[i] == b'"' {
                                in_single_line_basic = false;
                            }
                            i += 1;
                        }
                    } else if in_single_line_literal {
                        if bytes[i] == b'\'' {
                            in_single_line_literal = false;
                        }
                        i += 1;
                    } else {
                        match bytes[i] {
                            b'#' => break,
                            b'"' if bytes[i..].starts_with(b"\"\"\"") => {
                                self.multiline = TomlMultiline::Basic;
                                i += 3;
                            }
                            b'\'' if bytes[i..].starts_with(b"'''") => {
                                self.multiline = TomlMultiline::Literal;
                                i += 3;
                            }
                            b'"' => {
                                in_single_line_basic = true;
                                i += 1;
                            }
                            b'\'' => {
                                in_single_line_literal = true;
                                i += 1;
                            }
                            b'[' | b'{' => {
                                self.bracket_depth = self.bracket_depth.saturating_add(1);
                                i += 1;
                            }
                            b']' | b'}' => {
                                self.bracket_depth = self.bracket_depth.saturating_sub(1);
                                i += 1;
                            }
                            _ => i += 1,
                        }
                    }
                }
            }
        }
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct TomlTableHeader {
    is_array: bool,
    path: Vec<String>,
}

fn extract_toml_probe_path(table: &toml::Table) -> Option<Vec<String>> {
    let mut path = Vec::new();
    let mut current = table;
    loop {
        if current.len() != 1 {
            return None;
        }
        let (key, value) = current.iter().next()?;
        if key == "__herdr_probe" && matches!(value, toml::Value::Integer(0)) {
            return (!path.is_empty()).then_some(path);
        }
        path.push(key.clone());
        match value {
            toml::Value::Table(sub) => current = sub,
            toml::Value::Array(items) if items.len() == 1 => {
                let toml::Value::Table(sub) = &items[0] else {
                    return None;
                };
                current = sub;
            }
            _ => return None,
        }
    }
}

fn toml_table_header_info(trimmed: &str) -> Option<TomlTableHeader> {
    let without_comment = strip_toml_comment(trimmed);
    if !without_comment.starts_with('[') || !without_comment.ends_with(']') {
        return None;
    }
    let is_array = without_comment.starts_with("[[") && without_comment.ends_with("]]");
    let parsed =
        toml::from_str::<toml::Table>(&format!("{without_comment}\n__herdr_probe = 0")).ok()?;
    let path = extract_toml_probe_path(&parsed)?;
    Some(TomlTableHeader { is_array, path })
}

fn strip_toml_comment(line: &str) -> &str {
    let mut in_double = false;
    let mut in_single = false;
    let mut escaped = false;
    for (idx, ch) in line.char_indices() {
        if in_double {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_double = false;
            }
        } else if in_single {
            if ch == '\'' {
                in_single = false;
            }
        } else {
            match ch {
                '"' => in_double = true,
                '\'' => in_single = true,
                '#' => return line[..idx].trim_end(),
                _ => {}
            }
        }
    }
    line.trim_end()
}

fn toml_assignment_path(trimmed: &str) -> Option<Vec<String>> {
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return None;
    }
    let mut in_double = false;
    let mut in_single = false;
    let mut escaped = false;
    let mut eq_pos = None;
    for (idx, ch) in trimmed.char_indices() {
        if in_double {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_double = false;
            }
        } else if in_single {
            if ch == '\'' {
                in_single = false;
            }
        } else {
            match ch {
                '"' => in_double = true,
                '\'' => in_single = true,
                '#' => break,
                '=' => {
                    eq_pos = Some(idx);
                    break;
                }
                _ => {}
            }
        }
    }
    let lhs = trimmed[..eq_pos?].trim();
    if lhs.is_empty() {
        return None;
    }
    let parsed = toml::from_str::<toml::Table>(&format!("{lhs} = 0")).ok()?;
    let mut path = Vec::new();
    let mut current = &parsed;
    loop {
        if current.len() != 1 {
            return None;
        }
        let (key, value) = current.iter().next()?;
        path.push(key.clone());
        match value {
            toml::Value::Integer(0) => return Some(path),
            toml::Value::Table(sub) => current = sub,
            _ => return None,
        }
    }
}

fn toml_assignment_matches_path(trimmed: &str, expected: &[&str]) -> bool {
    toml_assignment_path(trimmed).is_some_and(|path| {
        path.len() == expected.len()
            && path
                .iter()
                .zip(expected.iter())
                .all(|(actual, want)| actual == want)
    })
}

fn skip_multiline_continuation(lines: &[&str], index: &mut usize, mut state: TomlScanState) {
    while !state.is_statement_start() && *index < lines.len() {
        state = state.advance(lines[*index]);
        *index += 1;
    }
}

fn collect_statement_lines<'a>(
    lines: &[&'a str],
    index: &mut usize,
    first_line: &'a str,
    mut state: TomlScanState,
) -> Vec<&'a str> {
    let mut collected = vec![first_line];
    while !state.is_statement_start() && *index < lines.len() {
        let next_line = lines[*index];
        collected.push(next_line);
        state = state.advance(next_line);
        *index += 1;
    }
    collected
}

fn split_assignment_lhs_rhs(statement: &str) -> Option<(&str, &str)> {
    let mut in_double = false;
    let mut in_single = false;
    let mut escaped = false;
    let mut eq_pos = None;
    for (idx, ch) in statement.char_indices() {
        if in_double {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_double = false;
            }
        } else if in_single {
            if ch == '\'' {
                in_single = false;
            }
        } else {
            match ch {
                '"' => in_double = true,
                '\'' => in_single = true,
                '#' => break,
                '=' => {
                    eq_pos = Some(idx);
                    break;
                }
                _ => {}
            }
        }
    }
    let eq = eq_pos?;
    let after_eq = &statement[eq + 1..];
    let lead_ws = after_eq.len() - after_eq.trim_start().len();
    Some((&statement[..eq + 1 + lead_ws], &after_eq[lead_ws..]))
}

fn advance_toml_string(bytes: &[u8], start: usize) -> Option<usize> {
    if bytes[start..].starts_with(b"\"\"\"") {
        let mut i = start + 3;
        while i < bytes.len() {
            if bytes[i] == b'\\' {
                if i + 1 >= bytes.len() {
                    return None;
                }
                i += 2;
            } else if bytes[i] == b'"' {
                let mut run = 0;
                while i + run < bytes.len() && bytes[i + run] == b'"' {
                    run += 1;
                }
                if run >= 3 {
                    return (run <= 5).then_some(i + run);
                }
                i += run;
            } else {
                i += 1;
            }
        }
        return None;
    }
    if bytes[start..].starts_with(b"'''") {
        let mut i = start + 3;
        while i < bytes.len() {
            if bytes[i] == b'\'' {
                let mut run = 0;
                while i + run < bytes.len() && bytes[i + run] == b'\'' {
                    run += 1;
                }
                if run >= 3 {
                    return (run <= 5).then_some(i + run);
                }
                i += run;
            } else {
                i += 1;
            }
        }
        return None;
    }
    if bytes.get(start) == Some(&b'"') {
        let mut i = start + 1;
        while i < bytes.len() {
            if bytes[i] == b'\\' {
                if i + 1 >= bytes.len() {
                    return None;
                }
                i += 2;
            } else if bytes[i] == b'"' {
                return Some(i + 1);
            } else if bytes[i] == b'\n' {
                return None;
            } else {
                i += 1;
            }
        }
        return None;
    }
    if bytes.get(start) == Some(&b'\'') {
        let mut i = start + 1;
        while i < bytes.len() {
            if bytes[i] == b'\'' {
                return Some(i + 1);
            } else if bytes[i] == b'\n' {
                return None;
            } else {
                i += 1;
            }
        }
        return None;
    }
    None
}

fn trim_subslice_span(src: &str, start: usize, end: usize) -> (usize, usize) {
    let slice = &src[start..end];
    let lead = slice.len() - slice.trim_start().len();
    let trimmed = slice[lead..].trim_end();
    let trimmed_start = start + lead;
    (trimmed_start, trimmed_start + trimmed.len())
}

fn split_value_and_trailing_comment(rest: &str) -> (&str, &str) {
    let bytes = rest.as_bytes();
    let mut brace_depth = 0usize;
    let mut bracket_depth = 0usize;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'"' | b'\'' => {
                if let Some(next) = advance_toml_string(bytes, i) {
                    i = next;
                } else {
                    return (rest.trim_end(), "");
                }
            }
            b'{' => {
                brace_depth += 1;
                i += 1;
            }
            b'}' => {
                brace_depth = brace_depth.saturating_sub(1);
                i += 1;
            }
            b'[' => {
                bracket_depth += 1;
                i += 1;
            }
            b']' => {
                bracket_depth = bracket_depth.saturating_sub(1);
                i += 1;
            }
            b'#' => {
                if brace_depth == 0 && bracket_depth == 0 {
                    let val = rest[..i].trim_end();
                    return (val, &rest[val.len()..]);
                }
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
            }
            _ => i += 1,
        }
    }
    (rest.trim_end(), "")
}

fn split_inline_table_entry_spans(inline_src: &str) -> Option<Vec<(usize, usize)>> {
    let bytes = inline_src.as_bytes();
    if bytes.len() < 2 || bytes[0] != b'{' || bytes[bytes.len() - 1] != b'}' {
        return None;
    }
    let inner_end = bytes.len() - 1;
    if inline_src[1..inner_end].trim().is_empty() {
        return Some(Vec::new());
    }

    let mut spans = Vec::new();
    let mut brace_depth = 0usize;
    let mut bracket_depth = 0usize;
    let mut seg_start = 1usize;
    let mut i = 1usize;

    while i < inner_end {
        match bytes[i] {
            b'"' | b'\'' => {
                let next = advance_toml_string(bytes, i)?;
                if next > inner_end {
                    return None;
                }
                i = next;
            }
            b'#' => {
                while i < inner_end && bytes[i] != b'\n' {
                    i += 1;
                }
            }
            b'{' => {
                brace_depth += 1;
                i += 1;
            }
            b'}' => {
                brace_depth = brace_depth.checked_sub(1)?;
                i += 1;
            }
            b'[' => {
                bracket_depth += 1;
                i += 1;
            }
            b']' => {
                bracket_depth = bracket_depth.checked_sub(1)?;
                i += 1;
            }
            b',' if brace_depth == 0 && bracket_depth == 0 => {
                let (t_start, t_end) = trim_subslice_span(inline_src, seg_start, i);
                if t_start == t_end {
                    return None;
                }
                spans.push((t_start, t_end));
                seg_start = i + 1;
                i += 1;
            }
            _ => i += 1,
        }
    }
    if brace_depth != 0 || bracket_depth != 0 {
        return None;
    }
    let (t_start, t_end) = trim_subslice_span(inline_src, seg_start, inner_end);
    if t_start == t_end {
        return None;
    }
    spans.push((t_start, t_end));
    Some(spans)
}

fn upsert_inline_table_path(
    inline_src: &str,
    remaining_path: &[&str],
    value: &str,
) -> Option<String> {
    if remaining_path.is_empty() {
        return None;
    }
    let spans = split_inline_table_entry_spans(inline_src)?;

    if remaining_path.len() == 1 {
        let target = remaining_path[0];
        for &(start, end) in &spans {
            let entry = &inline_src[start..end];
            if toml_assignment_matches_path(entry, &[target]) {
                let (lhs_prefix, _) = split_assignment_lhs_rhs(entry)?;
                return Some(format!(
                    "{}{lhs_prefix}{value}{}",
                    &inline_src[..start],
                    &inline_src[end..]
                ));
            }
        }
        let new_entry = format!("{target} = {value}");
        return match spans.last() {
            None => Some(format!("{{ {new_entry} }}")),
            Some(&(_, last_end)) => Some(format!(
                "{}, {new_entry}{}",
                &inline_src[..last_end],
                &inline_src[last_end..]
            )),
        };
    }

    let head = remaining_path[0];
    let tail = &remaining_path[1..];
    for &(start, end) in &spans {
        let entry = &inline_src[start..end];
        if toml_assignment_matches_path(entry, remaining_path) {
            let (lhs_prefix, _) = split_assignment_lhs_rhs(entry)?;
            return Some(format!(
                "{}{lhs_prefix}{value}{}",
                &inline_src[..start],
                &inline_src[end..]
            ));
        }
        if toml_assignment_matches_path(entry, &[head]) {
            let (lhs_prefix, rhs) = split_assignment_lhs_rhs(entry)?;
            let updated_sub = upsert_inline_table_path(rhs.trim(), tail, value)?;
            return Some(format!(
                "{}{lhs_prefix}{updated_sub}{}",
                &inline_src[..start],
                &inline_src[end..]
            ));
        }
    }
    let new_entry = format!("{} = {value}", remaining_path.join("."));
    match spans.last() {
        None => Some(format!("{{ {new_entry} }}")),
        Some(&(_, last_end)) => Some(format!(
            "{}, {new_entry}{}",
            &inline_src[..last_end],
            &inline_src[last_end..]
        )),
    }
}

fn try_upsert_inline_table_assignment(
    statement: &str,
    remaining_path: &[&str],
    value: &str,
) -> Option<String> {
    let (lhs_prefix, rest) = split_assignment_lhs_rhs(statement)?;
    let (rhs, trailing_comment) = split_value_and_trailing_comment(rest);
    if !rhs.starts_with('{') || !rhs.ends_with('}') {
        return None;
    }
    let updated_inline = upsert_inline_table_path(rhs, remaining_path, value)?;
    let candidate = format!("{lhs_prefix}{updated_inline}{trailing_comment}");
    toml::from_str::<toml::Table>(&candidate).ok()?;
    Some(candidate)
}

fn remove_inline_table_span(
    inline_src: &str,
    spans: &[(usize, usize)],
    remove_idx: usize,
) -> String {
    if spans.len() <= 1 {
        return "{}".to_string();
    }
    if remove_idx + 1 < spans.len() {
        format!(
            "{}{}",
            &inline_src[..spans[remove_idx].0],
            &inline_src[spans[remove_idx + 1].0..]
        )
    } else {
        format!(
            "{}{}",
            &inline_src[..spans[remove_idx - 1].1],
            &inline_src[spans[remove_idx].1..]
        )
    }
}

fn remove_inline_table_path(inline_src: &str, remaining_path: &[&str]) -> Option<String> {
    if remaining_path.is_empty() {
        return None;
    }
    let spans = split_inline_table_entry_spans(inline_src)?;
    if remaining_path.len() == 1 {
        let target = remaining_path[0];
        let idx = spans.iter().position(|&(start, end)| {
            toml_assignment_matches_path(&inline_src[start..end], &[target])
        })?;
        return Some(remove_inline_table_span(inline_src, &spans, idx));
    }
    let head = remaining_path[0];
    let tail = &remaining_path[1..];
    if let Some(idx) = spans.iter().position(|&(start, end)| {
        toml_assignment_matches_path(&inline_src[start..end], remaining_path)
    }) {
        return Some(remove_inline_table_span(inline_src, &spans, idx));
    }
    for &(start, end) in &spans {
        let entry = &inline_src[start..end];
        if toml_assignment_matches_path(entry, &[head]) {
            let (lhs_prefix, rhs) = split_assignment_lhs_rhs(entry)?;
            let updated_sub = remove_inline_table_path(rhs.trim(), tail)?;
            return Some(format!(
                "{}{lhs_prefix}{updated_sub}{}",
                &inline_src[..start],
                &inline_src[end..]
            ));
        }
    }
    None
}

fn try_remove_inline_table_assignment(statement: &str, remaining_path: &[&str]) -> Option<String> {
    let (lhs_prefix, rest) = split_assignment_lhs_rhs(statement)?;
    let (rhs, trailing_comment) = split_value_and_trailing_comment(rest);
    if !rhs.starts_with('{') || !rhs.ends_with('}') {
        return None;
    }
    let updated_inline = remove_inline_table_path(rhs, remaining_path)?;
    let candidate = format!("{lhs_prefix}{updated_inline}{trailing_comment}");
    toml::from_str::<toml::Table>(&candidate).ok()?;
    Some(candidate)
}

fn toml_values_semantically_equal(left: &toml::Value, right: &toml::Value) -> bool {
    match (left, right) {
        (toml::Value::Float(a), toml::Value::Float(b)) => (a.is_nan() && b.is_nan()) || (a == b),
        (toml::Value::Array(a), toml::Value::Array(b)) => {
            a.len() == b.len()
                && a.iter()
                    .zip(b.iter())
                    .all(|(x, y)| toml_values_semantically_equal(x, y))
        }
        (toml::Value::Table(a), toml::Value::Table(b)) => toml_tables_semantically_equal(a, b),
        _ => left == right,
    }
}

pub(crate) fn toml_tables_semantically_equal(left: &toml::Table, right: &toml::Table) -> bool {
    left.len() == right.len()
        && left.iter().all(|(key, left_val)| {
            right
                .get(key)
                .is_some_and(|right_val| toml_values_semantically_equal(left_val, right_val))
        })
}

pub(crate) fn set_toml_table_path(
    table: &mut toml::Table,
    path: &[&str],
    value: toml::Value,
) -> bool {
    let Some((first, rest)) = path.split_first() else {
        return false;
    };
    if rest.is_empty() {
        table.insert((*first).to_string(), value);
        return true;
    }
    let entry = table
        .entry((*first).to_string())
        .or_insert_with(|| toml::Value::Table(toml::Table::new()));
    let Some(sub) = entry.as_table_mut() else {
        return false;
    };
    set_toml_table_path(sub, rest, value)
}

pub(crate) fn remove_toml_table_path(table: &mut toml::Table, path: &[&str]) {
    let Some((first, rest)) = path.split_first() else {
        return;
    };
    if rest.is_empty() {
        table.remove(*first);
        return;
    }
    if let Some(toml::Value::Table(sub)) = table.get_mut(*first) {
        remove_toml_table_path(sub, rest);
    }
}

fn upsert_top_level_raw(content: &str, key: &str, replacement: &str) -> String {
    let normalized = normalize_utf8_bom(content);
    let lines: Vec<&str> = normalized.lines().collect();
    let mut result = Vec::with_capacity(lines.len() + 1);
    let mut scan_state = TomlScanState::default();
    let mut in_section = false;
    let mut replaced = false;
    let mut i = 0;

    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();
        let at_statement_start = scan_state.is_statement_start();
        let next_state = scan_state.advance(line);

        if at_statement_start {
            if toml_table_header_info(trimmed).is_some() {
                in_section = true;
            } else if !in_section && !replaced && toml_assignment_matches_path(trimmed, &[key]) {
                result.push(replacement.to_string());
                replaced = true;
                i += 1;
                skip_multiline_continuation(&lines, &mut i, next_state);
                scan_state = TomlScanState::default();
                continue;
            }
        }

        result.push(line.to_string());
        scan_state = next_state;
        i += 1;
    }

    if replaced {
        return result.join("\n") + "\n";
    }
    if lines.is_empty() {
        format!("{replacement}\n")
    } else {
        format!("{replacement}\n{}\n", lines.join("\n").trim_end())
    }
}

pub(crate) fn upsert_top_level_string(content: &str, key: &str, value: &str) -> String {
    let escaped = value.replace('\\', "\\\\").replace('"', "\\\"");
    let replacement = format!("{key} = \"{escaped}\"");
    upsert_top_level_raw(content, key, &replacement)
}

pub(crate) fn upsert_top_level_bool(content: &str, key: &str, value: bool) -> String {
    let replacement = format!("{key} = {value}");
    upsert_top_level_raw(content, key, &replacement)
}

/// Write a key = value pair in a TOML section (creates section if missing).
pub fn upsert_section_value(content: &str, section: &str, key: &str, value: &str) -> String {
    upsert_section_raw(content, section, key, value)
}

pub fn upsert_section_bool(content: &str, section: &str, key: &str, value: bool) -> String {
    upsert_section_raw(content, section, key, &value.to_string())
}

pub fn remove_section_key(content: &str, section: &str, key: &str) -> String {
    let normalized = normalize_utf8_bom(content);
    let section_path: Vec<&str> = section.split('.').collect();
    let mut full_path = section_path.clone();
    full_path.push(key);

    let lines: Vec<&str> = normalized.lines().collect();
    let mut result = Vec::new();
    let mut scan_state = TomlScanState::default();
    let mut current_table: Option<TomlTableHeader> = None;
    let mut i = 0;

    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();
        let at_statement_start = scan_state.is_statement_start();
        let next_state = scan_state.advance(line);

        if at_statement_start {
            if let Some(header) = toml_table_header_info(trimmed) {
                current_table = Some(header);
                result.push(line.to_string());
                scan_state = next_state;
                i += 1;
                continue;
            }

            let table_prefix: Option<&[String]> = match current_table.as_ref() {
                None => Some(&[][..]),
                Some(header) if !header.is_array => Some(header.path.as_slice()),
                Some(_) => None,
            };
            if let (Some(table_prefix), Some(rel_path)) =
                (table_prefix, toml_assignment_path(trimmed))
            {
                let abs_path: Vec<&str> = table_prefix
                    .iter()
                    .map(String::as_str)
                    .chain(rel_path.iter().map(String::as_str))
                    .collect();
                if abs_path == full_path {
                    i += 1;
                    skip_multiline_continuation(&lines, &mut i, next_state);
                    scan_state = TomlScanState::default();
                    continue;
                }
                if abs_path.len() <= section_path.len()
                    && section_path[..abs_path.len()] == abs_path[..]
                {
                    let mut next_idx = i + 1;
                    let stmt_lines =
                        collect_statement_lines(&lines, &mut next_idx, line, next_state);
                    let stmt = stmt_lines.join("\n");
                    let remaining: Vec<&str> = section_path[abs_path.len()..]
                        .iter()
                        .copied()
                        .chain(std::iter::once(key))
                        .collect();
                    if let Some(updated_stmt) =
                        try_remove_inline_table_assignment(&stmt, &remaining)
                    {
                        result.push(updated_stmt);
                        i = next_idx;
                        scan_state = TomlScanState::default();
                        continue;
                    }
                }
            }
        }

        result.push(line.to_string());
        scan_state = next_state;
        i += 1;
    }

    result.join("\n") + "\n"
}

pub fn remove_keybinding_config_sections(content: &str) -> (String, bool) {
    let normalized = normalize_utf8_bom(content);
    let lines: Vec<&str> = normalized.lines().collect();
    let mut result = Vec::new();
    let mut removed = false;
    let mut skipping_key_section = false;
    let mut in_table = false;
    let mut scan_state = TomlScanState::default();
    let mut i = 0;

    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();
        let at_statement_start = scan_state.is_statement_start();
        let next_state = scan_state.advance(line);

        if at_statement_start {
            if let Some(header) = toml_table_header_info(trimmed) {
                in_table = true;
                skipping_key_section = header.path.first().map(String::as_str) == Some("keys");
                if skipping_key_section {
                    removed = true;
                    scan_state = next_state;
                    i += 1;
                    continue;
                }
            } else if skipping_key_section {
                removed = true;
                scan_state = next_state;
                i += 1;
                continue;
            } else if !in_table
                && toml_assignment_path(trimmed)
                    .is_some_and(|path| path.first().map(String::as_str) == Some("keys"))
            {
                removed = true;
                i += 1;
                skip_multiline_continuation(&lines, &mut i, next_state);
                scan_state = TomlScanState::default();
                continue;
            }
        } else if skipping_key_section {
            removed = true;
            scan_state = next_state;
            i += 1;
            continue;
        }

        result.push(line.to_string());
        scan_state = next_state;
        i += 1;
    }

    let mut updated = result.join("\n");
    if normalized.ends_with('\n') || !updated.is_empty() {
        updated.push('\n');
    }
    (updated, removed)
}

fn upsert_section_raw(content: &str, section: &str, key: &str, value: &str) -> String {
    let normalized = normalize_utf8_bom(content);
    let section_path: Vec<&str> = section.split('.').collect();
    let mut full_path = section_path.clone();
    full_path.push(key);
    let header_line = format!("[{section}]");
    let assignment = format!("{key} = {value}");

    let lines: Vec<&str> = normalized.lines().collect();
    let mut result = Vec::new();
    let mut scan_state = TomlScanState::default();
    let mut current_table: Option<TomlTableHeader> = None;
    let mut in_target_section = false;
    let mut found_target = false;
    let mut inserted = false;
    let mut last_dotted_sibling: Option<(usize, String)> = None;
    let mut i = 0;

    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();
        let at_statement_start = scan_state.is_statement_start();
        let next_state = scan_state.advance(line);

        if at_statement_start {
            if let Some(header) = toml_table_header_info(trimmed) {
                if in_target_section && !inserted {
                    result.push(assignment.clone());
                    inserted = true;
                }
                let is_exact_target = !header.is_array
                    && header.path.len() == section_path.len()
                    && header
                        .path
                        .iter()
                        .zip(section_path.iter())
                        .all(|(actual, want)| actual == want);
                in_target_section = is_exact_target;
                if is_exact_target {
                    found_target = true;
                }
                current_table = Some(header);
                result.push(line.to_string());
                scan_state = next_state;
                i += 1;
                continue;
            }

            if in_target_section && toml_assignment_matches_path(trimmed, &[key]) {
                result.push(assignment.clone());
                inserted = true;
                i += 1;
                skip_multiline_continuation(&lines, &mut i, next_state);
                scan_state = TomlScanState::default();
                continue;
            }

            if !in_target_section && !inserted {
                let table_prefix: Option<&[String]> = match current_table.as_ref() {
                    None => Some(&[][..]),
                    Some(header) if !header.is_array => Some(header.path.as_slice()),
                    Some(_) => None,
                };
                if let (Some(table_prefix), Some(rel_path)) =
                    (table_prefix, toml_assignment_path(trimmed))
                {
                    let abs_path: Vec<&str> = table_prefix
                        .iter()
                        .map(String::as_str)
                        .chain(rel_path.iter().map(String::as_str))
                        .collect();

                    if abs_path == full_path {
                        let relative_key = full_path[table_prefix.len()..].join(".");
                        result.push(format!("{relative_key} = {value}"));
                        found_target = true;
                        inserted = true;
                        i += 1;
                        skip_multiline_continuation(&lines, &mut i, next_state);
                        scan_state = TomlScanState::default();
                        continue;
                    }

                    if abs_path.len() <= section_path.len()
                        && section_path[..abs_path.len()] == abs_path[..]
                    {
                        let mut next_idx = i + 1;
                        let stmt_lines =
                            collect_statement_lines(&lines, &mut next_idx, line, next_state);
                        let stmt = stmt_lines.join("\n");
                        let remaining: Vec<&str> = section_path[abs_path.len()..]
                            .iter()
                            .copied()
                            .chain(std::iter::once(key))
                            .collect();
                        if let Some(updated_stmt) =
                            try_upsert_inline_table_assignment(&stmt, &remaining, value)
                        {
                            result.push(updated_stmt);
                            found_target = true;
                            inserted = true;
                            i = next_idx;
                            scan_state = TomlScanState::default();
                            continue;
                        }
                    }

                    if table_prefix.len() < section_path.len()
                        && abs_path.len() > section_path.len()
                        && abs_path[..section_path.len()] == section_path[..]
                    {
                        let mut next_idx = i + 1;
                        let stmt_lines =
                            collect_statement_lines(&lines, &mut next_idx, line, next_state);
                        for stmt_line in stmt_lines {
                            result.push(stmt_line.to_string());
                        }
                        let sibling_prefix = section_path[table_prefix.len()..].join(".");
                        last_dotted_sibling =
                            Some((result.len(), format!("{sibling_prefix}.{key} = {value}")));
                        i = next_idx;
                        scan_state = TomlScanState::default();
                        continue;
                    }
                }
            }
        }

        result.push(line.to_string());
        scan_state = next_state;
        i += 1;
    }

    if !found_target {
        if let Some((insert_at, dotted_line)) = last_dotted_sibling {
            result.insert(insert_at, dotted_line);
        } else {
            if !result.is_empty() && !result.last().is_some_and(|line| line.trim().is_empty()) {
                result.push(String::new());
            }
            result.push(header_line);
            result.push(assignment);
        }
    } else if in_target_section && !inserted {
        result.push(assignment);
    }

    result.join("\n") + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upsert_top_level_bool_replaces_existing_value() {
        let content = "onboarding = true\n[keys]\nprefix = \"ctrl+b\"\n";
        let updated = upsert_top_level_bool(content, "onboarding", false);
        assert!(updated.contains("onboarding = false"));
        assert!(!updated.contains("onboarding = true"));
    }

    #[test]
    fn upsert_top_level_string_replaces_existing_value() {
        let content = "language = \"en\"\n[keys]\nprefix = \"ctrl+b\"\n";
        let updated = upsert_top_level_string(content, "language", "zh");
        assert!(updated.contains("language = \"zh\""));
        assert!(!updated.contains("\"en\""));
    }

    #[test]
    fn upsert_top_level_string_prepends_missing_key() {
        let updated =
            upsert_top_level_string("[terminal]\ndefault_shell = \"fish\"\n", "language", "zh");
        assert!(updated.contains("language = \"zh\""));
        assert!(updated.contains("default_shell = \"fish\""));
    }

    #[test]
    fn upsert_section_bool_adds_missing_section() {
        let updated = upsert_section_bool("", "ui.toast", "enabled", true);
        assert!(updated.contains("[ui.toast]"));
        assert!(updated.contains("enabled = true"));
    }

    #[test]
    fn remove_section_key_removes_matching_key_from_section() {
        let content =
            "[ui.toast]\nenabled = true\ndelivery = \"herdr\"\n[ui.sound]\nenabled = true\n";
        let updated = remove_section_key(content, "ui.toast", "enabled");
        assert!(!updated.contains("[ui.toast]\nenabled = true"));
        assert!(updated.contains("delivery = \"herdr\""));
        assert!(updated.contains("[ui.sound]\nenabled = true"));
    }

    #[test]
    fn config_diagnostic_summary_uses_compact_actionable_banner() {
        let diagnostics = vec![
            "one".to_string(),
            "two".to_string(),
            "three".to_string(),
            "four".to_string(),
            "five".to_string(),
        ];

        assert_eq!(
            config_diagnostic_summary(&diagnostics).as_deref(),
            Some("config.toml; herdr config check")
        );
    }

    #[test]
    fn config_diagnostic_summary_reports_unknown_keys_compactly() {
        let diagnostics = vec![
            "unknown config key ui.mouse_captur; ignoring key".to_string(),
            "unknown config key keys.new_tabb; ignoring key".to_string(),
        ];

        assert_eq!(
            config_diagnostic_summary(&diagnostics).as_deref(),
            Some("config.toml has unknown keys; herdr config check")
        );
    }

    #[test]
    fn config_diagnostic_summary_keeps_mixed_diagnostics_generic() {
        let diagnostics = vec![
            "invalid ui config: invalid type: string; keeping current ui settings".to_string(),
            "unknown config key keys.new_tabb; ignoring key".to_string(),
        ];

        assert_eq!(
            config_diagnostic_summary(&diagnostics).as_deref(),
            Some("config.toml; herdr config check")
        );
    }

    #[test]
    fn config_diagnostic_summary_reports_default_fallback() {
        let diagnostics = vec![
            "config parse error: TOML parse error at line 33, column 8\n   |\n33 | type = \"popup\"\n   |        ^^^^^^^\nunknown variant `popup`; using defaults"
                .to_string(),
        ];

        assert_eq!(
            config_diagnostic_summary(&diagnostics).as_deref(),
            Some("config.toml invalid; using defaults; herdr config check")
        );
    }

    #[test]
    fn config_diagnostic_summary_reports_unreadable_config_impact() {
        let startup = vec!["config read error: permission denied; using defaults".to_string()];
        assert_eq!(
            config_diagnostic_summary(&startup).as_deref(),
            Some("config.toml unreadable; using defaults; herdr config check")
        );

        let reload =
            vec!["config read error: permission denied; keeping current config".to_string()];
        assert_eq!(
            config_diagnostic_summary(&reload).as_deref(),
            Some("config.toml unreadable; keeping current config; herdr config check")
        );
    }

    #[test]
    fn config_diagnostic_summary_reports_retained_live_config() {
        let diagnostics = vec![
            "config parse error: TOML parse error at line 7, column 4; keeping current config"
                .to_string(),
        ];

        assert_eq!(
            config_diagnostic_summary(&diagnostics).as_deref(),
            Some("config.toml invalid; keeping current config; herdr config check")
        );
    }

    /// The banner follows the interface language. The name of the command to
    /// run is kept as it is.
    #[test]
    fn config_diagnostic_summary_follows_the_interface_language() {
        let _restore = crate::i18n::testing::RestoreLang::new(crate::i18n::Lang::Zh);
        let summary = |diagnostics: &[&str]| {
            config_diagnostic_summary(
                &diagnostics
                    .iter()
                    .map(|diagnostic| diagnostic.to_string())
                    .collect::<Vec<_>>(),
            )
        };

        assert_eq!(
            summary(&["config read error: permission denied; using defaults"]).as_deref(),
            Some("config.toml 无法读取；已改用默认配置。请运行 herdr config check 查看")
        );
        assert_eq!(
            summary(&["config parse error: unexpected key; using defaults"]).as_deref(),
            Some("config.toml 无效；已改用默认配置。请运行 herdr config check 查看")
        );
        assert_eq!(
            summary(&["config read error: permission denied; keeping current config"]).as_deref(),
            Some("config.toml 无法读取；沿用当前配置。请运行 herdr config check 查看")
        );
        assert_eq!(
            summary(&["config parse error: unexpected key; keeping current config"]).as_deref(),
            Some("config.toml 无效；沿用当前配置。请运行 herdr config check 查看")
        );
        assert_eq!(
            summary(&[
                "unknown config key ui.mouse_captur; ignoring key",
                "unknown config key keys.new_tabb; ignoring key",
            ])
            .as_deref(),
            Some("config.toml 含有未知的配置项。请运行 herdr config check 查看")
        );
        assert_eq!(
            summary(&["invalid ui config: invalid type: string"]).as_deref(),
            Some("config.toml 有问题。请运行 herdr config check 查看")
        );
    }

    #[test]
    fn config_loaders_report_unreadable_path() {
        let _guard = crate::config::test_config_env_lock().lock().unwrap();
        let path =
            std::env::temp_dir().join(format!("herdr-config-unreadable-{}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        std::env::set_var(CONFIG_PATH_ENV_VAR, &path);

        let startup = Config::load();
        assert!(startup
            .diagnostics
            .iter()
            .any(|diagnostic| diagnostic.contains("config read error")
                && diagnostic.contains("using defaults")));

        let reload = load_live_config().unwrap_err();
        assert!(reload.iter().any(|diagnostic| {
            diagnostic.contains("config read error")
                && diagnostic.contains("keeping current config")
        }));

        std::env::remove_var(CONFIG_PATH_ENV_VAR);
        let _ = std::fs::remove_dir_all(path);
    }

    #[test]
    fn load_live_config_parses_session_section() {
        let loaded = load_live_config_from_str(
            r#"
[session]
resume_agents_on_restore = true
"#,
        )
        .unwrap();

        assert!(loaded.config.session.resume_agents_on_restore);
        assert!(loaded.diagnostics.is_empty());
        assert!(loaded.invalid_sections.is_empty());
    }

    #[test]
    fn load_live_config_warns_about_unknown_theme_names() {
        let loaded = load_live_config_from_str(
            r#"
[theme]
name = "catppucin"
"#,
        )
        .unwrap();

        assert_eq!(loaded.diagnostics.len(), 1);
        assert!(loaded.diagnostics[0].contains("theme.name = \"catppucin\""));
    }

    #[test]
    fn load_live_config_warns_about_unknown_top_level_sections() {
        let loaded = load_live_config_from_str(
            r#"
[toast]
delivery = "system"

[ui.toast]
delivery = "herdr"
"#,
        )
        .unwrap();

        assert_eq!(
            loaded.diagnostics,
            vec!["unknown config section [toast]; did you mean [ui.toast]? ignoring section"]
        );
        assert!(loaded.invalid_sections.is_empty());
        assert_eq!(
            loaded.config.ui.toast.delivery,
            super::super::ToastDelivery::Herdr
        );
    }

    #[test]
    fn load_live_config_warns_about_unknown_keys_and_applies_known_siblings() {
        let loaded = load_live_config_from_str(
            r##"
plugin = []

[theme.custom]
accentt = "#ffffff"

[advanced]
scrollback_lines = 42

[keys]
fullscreen = "prefix+z"
new_tabb = "prefix+t"

[[keys.command]]
key = "prefix+g"
command = "git status"
descrption = "status"

[ui]
mouse_capture = false
mouse_captur = true
"foo.bar" = true
"foo.?.bar" = false

[ui.toast]
enabled = true
delivry = "system"

[ui.sidebar.agents.rows_by_agent]
claude = [["terminal_title"]]
"##,
        )
        .unwrap();

        assert_eq!(
            loaded.diagnostics,
            vec![
                "unknown config key plugin; ignoring key",
                "unknown config key theme.custom.accentt; ignoring key",
                "unknown config key keys.command.0.descrption; ignoring key",
                "unknown config key keys.new_tabb; ignoring key",
                "unknown config key ui.\"foo.?.bar\"; ignoring key",
                "unknown config key ui.\"foo.bar\"; ignoring key",
                "unknown config key ui.mouse_captur; ignoring key",
                "unknown config key ui.toast.delivry; ignoring key",
            ]
        );
        assert!(loaded.invalid_sections.is_empty());
        assert_eq!(loaded.config.advanced.scrollback_limit_bytes, 42);
        assert!(!loaded.config.ui.mouse_capture);
        assert_eq!(
            loaded.config.ui.toast.delivery,
            super::super::ToastDelivery::Herdr
        );
        assert!(loaded
            .config
            .keybinds()
            .zoom
            .bindings
            .iter()
            .any(|binding| binding.label == "prefix+z"));
    }

    #[test]
    fn load_live_config_accepts_legacy_agent_panel_scope_without_warning() {
        let loaded = load_live_config_from_str(
            r#"
[ui]
agent_panel_scope = "current"
agent_panel_sort = "priority"
"#,
        )
        .unwrap();

        assert!(loaded.diagnostics.is_empty());
        assert!(loaded.invalid_sections.is_empty());
        assert_eq!(
            loaded.config.ui.agent_panel_sort,
            super::super::AgentPanelSortConfig::Priority
        );
    }

    #[test]
    fn load_live_config_discards_ignored_keys_from_an_invalid_section() {
        let loaded = load_live_config_from_str(
            r#"
[ui]
mouse_capture = "yes"
mouse_captur = true
"#,
        )
        .unwrap();

        assert_eq!(loaded.diagnostics.len(), 1);
        assert!(loaded.diagnostics[0].contains("invalid ui config"));
        assert!(!loaded.diagnostics[0].starts_with("unknown config key"));
        assert_eq!(loaded.invalid_sections, vec!["ui"]);
    }

    #[test]
    fn startup_config_accepts_legacy_agent_panel_scope_without_warning() {
        let _guard = crate::config::test_config_env_lock().lock().unwrap();
        let path = std::env::temp_dir().join(format!(
            "herdr-config-legacy-agent-panel-scope-{}.toml",
            std::process::id()
        ));
        std::fs::write(&path, "[ui]\nagent_panel_scope = \"all\"\n").unwrap();
        std::env::set_var(CONFIG_PATH_ENV_VAR, &path);

        let loaded = Config::load();

        std::env::remove_var(CONFIG_PATH_ENV_VAR);
        let _ = std::fs::remove_file(path);

        assert!(loaded.diagnostics.is_empty(), "{:?}", loaded.diagnostics);
    }

    #[test]
    fn startup_config_load_warns_about_unknown_top_level_sections() {
        let _guard = crate::config::test_config_env_lock().lock().unwrap();
        let path = std::env::temp_dir().join(format!(
            "herdr-config-unknown-section-{}.toml",
            std::process::id()
        ));
        std::fs::write(
            &path,
            r#"
[[plugin]]
id = "example"

[ui.toast]
delivery = "system"
"#,
        )
        .unwrap();
        std::env::set_var(CONFIG_PATH_ENV_VAR, &path);

        let loaded = Config::load();

        assert_eq!(
            loaded.diagnostics,
            vec!["unknown config section [[plugin]]; ignoring section"]
        );
        assert_eq!(
            loaded.config.ui.toast.delivery,
            super::super::ToastDelivery::System
        );

        std::env::remove_var(CONFIG_PATH_ENV_VAR);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn remove_keybinding_config_sections_removes_keys_tables_only() {
        let content = r#"onboarding = false

[theme]
name = "catppuccin"

[keys]
prefix = "ctrl+a"
new_tab = "c"

[[keys.command]]
key = "g"
command = "lazygit"

[keys.indexed]
tabs = "ctrl"

[ui]
mouse_capture = false
"#;

        let (updated, removed) = remove_keybinding_config_sections(content);

        assert!(removed);
        assert!(updated.contains("onboarding = false"));
        assert!(updated.contains("[theme]\nname = \"catppuccin\""));
        assert!(updated.contains("[ui]\nmouse_capture = false"));
        assert!(!updated.contains("[keys]"));
        assert!(!updated.contains("[[keys.command]]"));
        assert!(!updated.contains("[keys.indexed]"));
        assert!(toml::from_str::<toml::Value>(&updated).is_ok());
    }

    #[test]
    fn remove_keybinding_config_sections_reports_noop_without_keys() {
        let content = "[ui]\nmouse_capture = true\n";
        let (updated, removed) = remove_keybinding_config_sections(content);
        assert!(!removed);
        assert_eq!(updated, content);
    }

    #[test]
    fn normalize_utf8_bom_removes_a_leading_bom() {
        let content = "\u{feff}onboarding = false\n[terminal]\n";
        assert_eq!(
            normalize_utf8_bom(content),
            "onboarding = false\n[terminal]\n"
        );
    }

    #[test]
    fn normalize_utf8_bom_recovers_from_a_displaced_mid_file_bom() {
        let content = "onboarding = false\n\u{feff}[terminal]\ndefault_shell = \"pwsh.exe\"\n";
        let normalized = normalize_utf8_bom(content);
        assert_eq!(
            normalized,
            "onboarding = false\n[terminal]\ndefault_shell = \"pwsh.exe\"\n"
        );
        assert!(normalized.parse::<toml::Value>().is_ok());
    }

    #[test]
    fn normalize_utf8_bom_preserves_boms_in_multiline_basic_strings() {
        let content = "[theme]\nname = \"\"\"\nfirst\n\u{feff}second\n\"\"\"\n";
        assert!(content.parse::<toml::Value>().is_ok());
        assert_eq!(normalize_utf8_bom(content), content);
    }

    #[test]
    fn normalize_utf8_bom_preserves_boms_in_multiline_literal_strings() {
        let content = "[theme]\nname = '''\nfirst\n\u{feff}second\n'''\n";
        assert!(content.parse::<toml::Value>().is_ok());
        assert_eq!(normalize_utf8_bom(content), content);
    }

    #[test]
    fn normalize_utf8_bom_preserves_string_boms_despite_other_errors() {
        let content = "[theme]\nname = \"\"\"\nfirst\n\u{feff}second\n\"\"\"\nbroken = \n";
        assert!(content.parse::<toml::Value>().is_err());
        assert_eq!(normalize_utf8_bom(content), content);
    }

    #[test]
    fn config_load_recovers_from_a_mid_file_bom() {
        let _guard = crate::config::test_config_env_lock().lock().unwrap();
        let path = std::env::temp_dir().join(format!(
            "herdr-config-mid-file-bom-{}.toml",
            std::process::id()
        ));
        std::fs::write(
            &path,
            b"onboarding = false\n\xEF\xBB\xBF[terminal]\ndefault_shell = \"pwsh.exe\"\n",
        )
        .unwrap();
        std::env::set_var(CONFIG_PATH_ENV_VAR, &path);

        let loaded = Config::load();

        std::env::remove_var(CONFIG_PATH_ENV_VAR);
        let _ = std::fs::remove_file(path);

        assert!(loaded.diagnostics.is_empty(), "{:?}", loaded.diagnostics);
        assert_eq!(loaded.config.terminal.default_shell, "pwsh.exe");
    }

    #[test]
    fn portable_marker_beside_exe_resolves_local_config_and_state_dirs() {
        let root = std::env::temp_dir().join(format!(
            "herdr-portable-marker-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let fake_exe = root.join("herdr.exe");

        assert_eq!(portable_sub_dir_for_exe(Some(&fake_exe), "config"), None);
        assert_eq!(portable_sub_dir_for_exe(Some(&fake_exe), "state"), None);

        std::fs::write(root.join(PORTABLE_MARKER_FILE), b"").unwrap();
        assert_eq!(
            portable_sub_dir_for_exe(Some(&fake_exe), "config"),
            Some(root.join("data").join("config").join(app_dir_name()))
        );
        assert_eq!(
            portable_sub_dir_for_exe(Some(&fake_exe), "state"),
            Some(root.join("data").join("state").join(app_dir_name()))
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn upsert_top_level_string_replaces_quoted_and_tab_aligned_keys_without_duplicating() {
        for input in [
            "\"language\" = \"en\"\n[ui]\nmode = \"tui\"\n",
            "'language' = \"en\"\n[ui] # comment\nmode = \"tui\"\n",
            "language\t= \"en\"\n[ui]\nmode = \"tui\"\n",
            "  \"language\"\t= \"en\" # comment\n",
        ] {
            let updated = upsert_top_level_string(input, "language", "zh");
            let parsed: toml::Table = toml::from_str(&updated)
                .unwrap_or_else(|err| panic!("invalid TOML for {input:?} -> {updated:?}: {err}"));
            assert_eq!(
                parsed.get("language").and_then(toml::Value::as_str),
                Some("zh"),
                "for {input:?} -> {updated:?}"
            );
        }

        // A key inside a commented section header must not be mistaken for top-level.
        let commented_section = "[ui] # section comment\nlanguage = \"en\"\n";
        let updated = upsert_top_level_string(commented_section, "language", "zh");
        let parsed: toml::Table = toml::from_str(&updated).unwrap();
        assert_eq!(
            parsed.get("language").and_then(toml::Value::as_str),
            Some("zh")
        );
        assert_eq!(
            parsed["ui"]["language"].as_str(),
            Some("en"),
            "section key must stay intact"
        );
    }

    #[test]
    fn upsert_section_value_handles_quoted_table_headers_and_multiline_strings() {
        // 1. Quoted table headers (`["update"]`, `['update']`, `["ui"."sound"]`) must be updated in place.
        for input in [
            "[\"update\"]\nchannel = \"preview\"\n",
            "['update'] # comment\n\"channel\"\t= \"preview\"\n",
            "[\"update\"]\ncheck = true\n",
        ] {
            let updated = upsert_section_value(input, "update", "channel", "\"stable\"");
            let parsed: toml::Table = toml::from_str(&updated)
                .unwrap_or_else(|err| panic!("invalid TOML for {input:?} -> {updated:?}: {err}"));
            assert_eq!(
                parsed["update"]["channel"].as_str(),
                Some("stable"),
                "for {input:?} -> {updated:?}"
            );
        }

        // 2. `[update]` and `channel = ...` inside a multi-line string must stay completely untouched.
        let multiline_doc = "note = \"\"\"\n[update]\nchannel = \"literal\"\n\"\"\"\n";
        let updated = upsert_section_value(multiline_doc, "update", "channel", "\"stable\"");
        let parsed: toml::Table = toml::from_str(&updated).unwrap();
        assert_eq!(
            parsed["note"].as_str(),
            Some("[update]\nchannel = \"literal\"\n"),
            "multiline string body must not be corrupted: {updated:?}"
        );
        assert_eq!(
            parsed["update"]["channel"].as_str(),
            Some("stable"),
            "real update.channel must be written: {updated:?}"
        );

        // 3. Literal multi-line string (`'''...'''`) containing `[update]` must also stay untouched.
        let literal_doc = "[notes]\nbanner = '''\n[update]\nchannel = 'inside'\n'''\n";
        let updated = upsert_section_value(literal_doc, "update", "channel", "\"stable\"");
        let parsed: toml::Table = toml::from_str(&updated).unwrap();
        assert_eq!(
            parsed["notes"]["banner"].as_str(),
            Some("[update]\nchannel = 'inside'\n")
        );
        assert_eq!(parsed["update"]["channel"].as_str(), Some("stable"));

        // 4. `["update"]` inside a multi-line array must not be mistaken for a table header.
        let array_doc = "[notes]\nmatrix = [\n  [\"update\"],\n]\n";
        let updated = upsert_section_value(array_doc, "update", "channel", "\"stable\"");
        let parsed: toml::Table = toml::from_str(&updated).unwrap();
        assert_eq!(parsed["update"]["channel"].as_str(), Some("stable"));
        assert_eq!(parsed["notes"]["matrix"][0][0].as_str(), Some("update"));

        // 5. Dotted top-level `update.channel = "preview"` must be replaced in place without duplicate table.
        let dotted_doc = "update.channel = \"preview\"\n";
        let updated = upsert_section_value(dotted_doc, "update", "channel", "\"stable\"");
        let parsed: toml::Table = toml::from_str(&updated).unwrap();
        assert_eq!(parsed["update"]["channel"].as_str(), Some("stable"));

        // 6. Top-level language inside a multi-line string must not be touched by upsert_top_level_string.
        let top_multiline = "banner = \"\"\"\nlanguage = \"en\"\n\"\"\"\n";
        let updated = upsert_top_level_string(top_multiline, "language", "zh");
        let parsed: toml::Table = toml::from_str(&updated).unwrap();
        assert_eq!(parsed["language"].as_str(), Some("zh"));
        assert_eq!(parsed["banner"].as_str(), Some("language = \"en\"\n"));
    }

    #[test]
    fn upsert_section_value_handles_dotted_siblings_and_inline_tables() {
        // 1. Dotted sibling without [update] table header must insert a dotted sibling key.
        let dotted_only = "update.version_check = false\n";
        let updated = upsert_section_value(dotted_only, "update", "channel", "\"stable\"");
        let parsed: toml::Table = toml::from_str(&updated)
            .unwrap_or_else(|err| panic!("invalid TOML: {updated:?}: {err}"));
        assert_eq!(parsed["update"]["version_check"].as_bool(), Some(false));
        assert_eq!(parsed["update"]["channel"].as_str(), Some("stable"));

        // 2. Dotted sibling before another table must stay in root scope (before [ui]).
        let dotted_before_section = "update.version_check = false\n\n[ui]\nmode = \"tui\"\n";
        let updated =
            upsert_section_value(dotted_before_section, "update", "channel", "\"stable\"");
        let parsed: toml::Table = toml::from_str(&updated)
            .unwrap_or_else(|err| panic!("invalid TOML: {updated:?}: {err}"));
        assert_eq!(parsed["update"]["version_check"].as_bool(), Some(false));
        assert_eq!(parsed["update"]["channel"].as_str(), Some("stable"));
        assert_eq!(parsed["ui"]["mode"].as_str(), Some("tui"));

        // 3. Inline table with existing channel must update channel in place and preserve siblings.
        let inline_existing = "update = { channel = \"preview\", version_check = false } # keep\n";
        let updated = upsert_section_value(inline_existing, "update", "channel", "\"stable\"");
        assert!(updated.contains("# keep"), "comment lost: {updated:?}");
        let parsed: toml::Table = toml::from_str(&updated)
            .unwrap_or_else(|err| panic!("invalid TOML: {updated:?}: {err}"));
        assert_eq!(parsed["update"]["channel"].as_str(), Some("stable"));
        assert_eq!(parsed["update"]["version_check"].as_bool(), Some(false));

        // 4. Inline table missing channel or empty inline table must insert inside `{ ... }`.
        for input in [
            "update = { version_check = false }\n",
            "update = {}\n",
            "\u{feff}update = { version_check = false }\n",
        ] {
            let updated = upsert_section_value(input, "update", "channel", "\"stable\"");
            let parsed: toml::Table = toml::from_str(&updated)
                .unwrap_or_else(|err| panic!("invalid TOML for {input:?} -> {updated:?}: {err}"));
            assert_eq!(parsed["update"]["channel"].as_str(), Some("stable"));
        }

        // 5. Nested inline table and dotted sibling inside parent section.
        let nested_inline = "ui = { toast = { enabled = true }, mode = \"gui\" }\n";
        let updated = upsert_section_value(nested_inline, "ui.toast", "delivery", "\"herdr\"");
        let updated = remove_section_key(&updated, "ui.toast", "enabled");
        let parsed: toml::Table = toml::from_str(&updated)
            .unwrap_or_else(|err| panic!("invalid TOML: {updated:?}: {err}"));
        assert_eq!(parsed["ui"]["toast"]["delivery"].as_str(), Some("herdr"));
        assert!(parsed["ui"]["toast"].get("enabled").is_none());
        assert_eq!(parsed["ui"]["mode"].as_str(), Some("gui"));

        let parent_dotted = "[ui]\ntoast.enabled = false\n";
        let updated = upsert_section_value(parent_dotted, "ui.toast", "delivery", "\"herdr\"");
        let parsed: toml::Table = toml::from_str(&updated)
            .unwrap_or_else(|err| panic!("invalid TOML: {updated:?}: {err}"));
        assert_eq!(parsed["ui"]["toast"]["enabled"].as_bool(), Some(false));
        assert_eq!(parsed["ui"]["toast"]["delivery"].as_str(), Some("herdr"));

        // 6. Inline tables containing triple-quoted strings with embedded quotes, commas, and `#`
        // must preserve every sibling value bit-for-bit identically.
        let tricky_inline = concat!(
            "update = { channel = \"preview\", ",
            "note = \"\"\"CSV \"left,right\" example\"\"\", ",
            "lit = '''a'b,c''', ",
            "endq = \"\"\"say \"hi,there\"\"\"\"\", ",
            "hash = \"\"\"a # b,c\"\"\" } # trailing\n",
        );
        let before: toml::Table = toml::from_str(tricky_inline).unwrap();
        let updated = upsert_section_value(tricky_inline, "update", "channel", "\"stable\"");
        assert!(updated.contains("# trailing"), "comment lost: {updated:?}");
        assert!(
            updated.contains("note = \"\"\"CSV \"left,right\" example\"\"\""),
            "sibling triple-quoted string was altered: {updated:?}"
        );
        let after: toml::Table = toml::from_str(&updated)
            .unwrap_or_else(|err| panic!("invalid TOML: {updated:?}: {err}"));
        let mut expected = before.clone();
        assert!(set_toml_table_path(
            &mut expected,
            &["update", "channel"],
            toml::Value::String("stable".to_string()),
        ));
        assert!(
            toml_tables_semantically_equal(&after, &expected),
            "unrelated keys changed!\nexpected: {expected:#?}\nafter: {after:#?}"
        );

        // 7. Inserting a missing key into an inline table with a triple-quoted sibling also
        // leaves all existing siblings untouched.
        let tricky_missing =
            "update = { note = \"\"\"CSV \"left,right\" example\"\"\", version_check = false }\n";
        let before_m: toml::Table = toml::from_str(tricky_missing).unwrap();
        let updated_m = upsert_section_value(tricky_missing, "update", "channel", "\"stable\"");
        let after_m: toml::Table = toml::from_str(&updated_m).unwrap();
        let mut expected_m = before_m;
        assert!(set_toml_table_path(
            &mut expected_m,
            &["update", "channel"],
            toml::Value::String("stable".to_string()),
        ));
        assert!(toml_tables_semantically_equal(&after_m, &expected_m));

        // 8. Inline table containing a multi-line array with element-end comments must distinguish
        // inner array comments from the trailing comment after the closing `}`.
        let array_comment_inline = concat!(
            "update = { channel = \"preview\", tags = [\n",
            "  \"a\", # comment with ], }, \" and ,\n",
            "  \"b\", # another comment\n",
            "] } # outer trailing\n",
        );
        let before_ac: toml::Table = toml::from_str(array_comment_inline).unwrap();
        let updated_ac =
            upsert_section_value(array_comment_inline, "update", "channel", "\"stable\"");
        assert!(
            updated_ac.contains("# comment with ], }, \" and ,")
                && updated_ac.contains("# outer trailing"),
            "array or trailing comments lost: {updated_ac:?}"
        );
        let after_ac: toml::Table = toml::from_str(&updated_ac)
            .unwrap_or_else(|err| panic!("invalid TOML: {updated_ac:?}: {err}"));
        let mut expected_ac = before_ac;
        assert!(set_toml_table_path(
            &mut expected_ac,
            &["update", "channel"],
            toml::Value::String("stable".to_string()),
        ));
        assert!(toml_tables_semantically_equal(&after_ac, &expected_ac));
    }

    #[test]
    fn remove_keybinding_config_sections_strips_leading_utf8_bom() {
        let with_bom =
            "\u{feff}[keys]\nprefix = \"ctrl+a\"\n\n[keys.indexed]\n1 = \"select_window_1\"\n\n[ui]\nmode = \"tui\"\n";
        let (updated, removed) = remove_keybinding_config_sections(with_bom);
        assert!(removed);
        assert!(!updated.contains('\u{feff}'), "unexpected BOM: {updated:?}");
        let parsed: toml::Table = toml::from_str(&updated)
            .unwrap_or_else(|err| panic!("invalid TOML: {updated:?}: {err}"));
        assert!(
            !parsed.contains_key("keys"),
            "keys should be completely removed: {updated:?}"
        );
        assert_eq!(parsed["ui"]["mode"].as_str(), Some("tui"));
    }

    #[cfg(windows)]
    #[test]
    fn windows_portable_detection_covers_marker_env_and_exe_local_xdg() {
        use std::ffi::OsStr;

        let base = std::env::temp_dir().join(format!(
            "herdr-portable-detect-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let app_dir = base.join("herdr");
        let sibling_dir = base.join("herdr-backup");
        std::fs::create_dir_all(&app_dir).unwrap();
        std::fs::create_dir_all(&sibling_dir).unwrap();
        let fake_exe = app_dir.join("herdr.exe");

        // Plain unmanaged exe without marker/env/local-XDG is not portable.
        assert!(!is_portable_install_with_env(
            Some(&fake_exe),
            None,
            None,
            None
        ));

        // Explicit HERDR_PORTABLE=1 enables portable protection regardless of XDG paths.
        assert!(is_portable_install_with_env(
            Some(&fake_exe),
            Some(OsStr::new("1")),
            None,
            None
        ));

        // README herdr-portable.cmd XDG layout (even before `data\config` exists) enables protection.
        let local_xdg = app_dir.join("data").join("config");
        assert!(is_portable_install_with_env(
            Some(&fake_exe),
            None,
            Some(local_xdg.as_os_str()),
            None
        ));
        let local_state = app_dir.join("data").join("state");
        assert!(is_portable_install_with_env(
            Some(&fake_exe),
            None,
            None,
            Some(local_state.as_os_str())
        ));

        // Sibling prefix directory (`herdr-backup`) and parent traversal must NOT false-positive.
        let sibling_xdg = sibling_dir.join("data").join("config");
        assert!(!is_portable_install_with_env(
            Some(&fake_exe),
            None,
            Some(sibling_xdg.as_os_str()),
            None
        ));
        let escaped_xdg = app_dir.join("..").join("herdr-backup").join("data");
        assert!(!is_portable_install_with_env(
            Some(&fake_exe),
            None,
            Some(escaped_xdg.as_os_str()),
            None
        ));

        // Marker file `herdr.portable` enables protection.
        std::fs::write(app_dir.join(PORTABLE_MARKER_FILE), b"").unwrap();
        assert!(is_portable_install_with_env(
            Some(&fake_exe),
            None,
            None,
            None
        ));

        let _ = std::fs::remove_dir_all(&base);
    }
}
