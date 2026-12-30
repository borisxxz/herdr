use super::*;
use crate::i18n::Lang;
use crate::protocol::{SemanticNotification, SemanticNotificationKind};
use crossterm::event::{MouseButton, MouseEventKind};

/// The language page and the language picker switch the process-wide UI
/// language. A test that drives them holds the language lock for as long as
/// it runs and restores the previous value when it ends; the restore guard
/// is dropped before the lock is released.
fn language_only() -> (
    crate::i18n::testing::RestoreLang,
    std::sync::MutexGuard<'static, ()>,
) {
    let lock = crate::i18n::testing::lock_lang();
    let restore = crate::i18n::testing::RestoreLang::new(Lang::En);
    (restore, lock)
}

fn temp_path(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!(
        "herdr-client-language-{name}-{}-{}.toml",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos()
    ))
}

/// A file that is removed when dropped.
struct TempFile(std::path::PathBuf);

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// A test that saves a setting must not touch the config file of the
/// machine that runs it. The config path is a temporary file, and the
/// config environment lock keeps every other test that reads the path out
/// until this one ends. The fields drop in declaration order after the
/// code in the Drop impl: the language is restored while its lock is still
/// held.
struct Sandbox {
    _restore: crate::i18n::testing::RestoreLang,
    _lang_lock: std::sync::MutexGuard<'static, ()>,
    file: TempFile,
    _config_env_lock: std::sync::MutexGuard<'static, ()>,
}

impl Sandbox {
    fn new(config_text: &str) -> Self {
        // Locks are taken in the same order everywhere: the language lock
        // first, then the config environment lock.
        let lang_lock = crate::i18n::testing::lock_lang();
        let restore = crate::i18n::testing::RestoreLang::new(Lang::En);
        let config_env_lock = crate::config::lock_test_config_env();
        let path = temp_path("settings");
        std::fs::write(&path, config_text).expect("write the sandbox config");
        std::env::set_var(crate::config::CONFIG_PATH_ENV_VAR, &path);
        Self {
            _restore: restore,
            _lang_lock: lang_lock,
            file: TempFile(path),
            _config_env_lock: config_env_lock,
        }
    }

    fn saved(&self) -> String {
        std::fs::read_to_string(&self.file.0).expect("read the sandbox config")
    }

    fn path(&self) -> &std::path::Path {
        &self.file.0
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        // The config path is cleared while the environment lock is held.
        std::env::remove_var(crate::config::CONFIG_PATH_ENV_VAR);
    }
}

/// The section and the highlighted choice of the settings page.
fn settings_selection(state: &ClientShellState) -> Option<(ClientSettingsSection, usize)> {
    match state.overlay.as_ref()? {
        ClientShellOverlay::Settings(settings) => Some((settings.section, settings.selected)),
        _ => None,
    }
}

/// Whether an action asks the server to read its config file again.
fn is_config_reload(action: &ClientShellAction) -> bool {
    matches!(
        action,
        ClientShellAction::Endpoint { request, .. }
            if matches!(request.method, crate::api::schema::Method::ServerReloadConfig(_))
    )
}

/// Whether an action asks the server for the list of integrations.
fn is_integration_list(action: &ClientShellAction) -> bool {
    matches!(
        action,
        ClientShellAction::Endpoint { request, .. }
            if matches!(request.method, crate::api::schema::Method::IntegrationList(_))
    )
}

fn click(state: &mut ClientShellState, rect: Rect) -> ClientShellInput {
    state.handle_raw_events(vec![RawInputEvent::Mouse(crossterm::event::MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: rect.x,
        row: rect.y,
        modifiers: crossterm::event::KeyModifiers::NONE,
    })])
}

/// Opens the settings page and moves to its last tab with the tab key.
fn open_language_section_by_keyboard(state: &mut ClientShellState) {
    state.open_settings_overlay();
    for _ in 0..5 {
        state.handle_input_bytes(b"\t");
    }
}

fn is_wide(ch: char) -> bool {
    unicode_width::UnicodeWidthChar::width(ch) == Some(2)
}

fn squeeze_wide_gaps(row: &str) -> String {
    let chars = row.chars().collect::<Vec<_>>();
    let mut out = String::new();
    for (index, ch) in chars.iter().enumerate() {
        let gap_between_wide = *ch == ' '
            && index > 0
            && is_wide(chars[index - 1])
            && chars.get(index + 1).is_some_and(|next| is_wide(*next));
        if !gap_between_wide {
            out.push(*ch);
        }
    }
    out
}

/// The text of a frame as the terminal shows it. A wide character leaves
/// the cell after it empty, so the gap between two wide characters is not
/// a space in the text and is removed.
fn frame_text(frame: &FrameData) -> String {
    frame_rows(frame)
        .iter()
        .map(|row| squeeze_wide_gaps(row))
        .collect::<Vec<_>>()
        .join("\n")
}

fn language_state() -> ClientShellState {
    let mut state = ClientShellState::new(ClientShellConfig::from_config(&Config::default()));
    state.set_snapshot(Box::new(snapshot()));
    state.set_pane_surface(surface());
    state
}

#[test]
fn settings_language_section_names_each_language_in_its_own_words() {
    let (_ui_lang, _lang_lock) = language_only();
    let mut state = language_state();
    open_language_section_by_keyboard(&mut state);
    assert_eq!(
        settings_selection(&state),
        Some((ClientSettingsSection::Language, 0))
    );

    let frame = state.compose(106, 30).expect("settings frame");
    let text = frame_text(&frame);
    assert!(text.contains("interface language"), "{text}");
    assert!(
        text.contains("choose the language of the interface"),
        "{text}"
    );
    assert!(text.contains("English"), "{text}");
    assert!(text.contains("简体中文"), "{text}");
    // The page is the sixth tab, and both of its choices can be clicked.
    assert_eq!(state.hits.settings_tabs.len(), 6);
    assert_eq!(
        state.hits.settings_tabs.last().map(|(_, section)| *section),
        Some(ClientSettingsSection::Language)
    );
    assert_eq!(state.hits.settings_choices.len(), 2);

    crate::i18n::set_lang(Lang::Zh);
    let frame = state.compose(106, 30).expect("settings frame in Chinese");
    let text = frame_text(&frame);
    assert!(text.contains("界面语言"), "{text}");
    assert!(text.contains("选择界面使用的语言"), "{text}");
    // Each language keeps its own name.
    assert!(text.contains("English"), "{text}");
    assert!(text.contains("简体中文"), "{text}");
    // The page itself is named in Chinese, like the tabs before it.
    assert!(text.contains(" 语言 "), "{text}");
    assert!(text.contains(" 主题 "), "{text}");
}

/// The width of the tab of the language page in a terminal of the given
/// width, or None when the row of tabs ends before it.
fn language_tab_width(integration_badge: bool, width: u16) -> Option<u16> {
    let mut endpoint_snapshot = snapshot();
    endpoint_snapshot.integration_updates_available = integration_badge;
    let mut state = ClientShellState::new(ClientShellConfig::from_config(&Config::default()));
    state.set_snapshot(Box::new(endpoint_snapshot));
    state.set_pane_surface(surface());
    state.open_settings_overlay();
    drop(state.compose(width, 30).expect("settings frame"));
    state
        .hits
        .settings_tabs
        .iter()
        .find(|(_, section)| *section == ClientSettingsSection::Language)
        .map(|(rect, _)| rect.width)
}

#[test]
fn settings_language_tab_is_clipped_only_in_narrow_terminals() {
    let (_ui_lang, _lang_lock) = language_only();
    // The tabs are laid out from the left and the language page comes last,
    // so its tab is the first to be clipped in a narrow terminal.
    let full = unicode_width::UnicodeWidthStr::width(" language ") as u16;
    assert_eq!(full, 10);
    // The row of tabs starts 53 columns before the tab of the language page,
    // and the page is 6 columns narrower than the terminal: the tab shows
    // from 60 columns and whole from 69.
    for (width, expected) in [
        (106u16, Some(full)),
        (80, Some(full)),
        (69, Some(full)),
        (68, Some(full - 1)),
        (60, Some(1)),
        (59, None),
        (40, None),
    ] {
        assert_eq!(
            language_tab_width(false, width),
            expected,
            "width {width} without the integrations badge"
        );
    }
    // The badge on the integrations tab makes the row two columns wider.
    for (width, expected) in [
        (106u16, Some(full)),
        (80, Some(full)),
        (71, Some(full)),
        (70, Some(full - 1)),
        (62, Some(1)),
        (61, None),
    ] {
        assert_eq!(
            language_tab_width(true, width),
            expected,
            "width {width} with the integrations badge"
        );
    }

    // The Chinese tabs are narrower: every tab fits in these widths.
    crate::i18n::set_lang(Lang::Zh);
    let full_chinese = unicode_width::UnicodeWidthStr::width(" 语言 ") as u16;
    assert_eq!(language_tab_width(false, 68), Some(full_chinese));
    assert_eq!(language_tab_width(true, 70), Some(full_chinese));
}

#[test]
fn settings_language_page_is_reachable_by_keyboard_when_its_tab_is_clipped() {
    let (_ui_lang, _lang_lock) = language_only();
    for integration_badge in [false, true] {
        // The page does not fit, its tab is missing or only a sliver of the
        // tab is left: the tab key still reaches the page.
        for width in [40u16, 58, 64, 67] {
            let mut endpoint_snapshot = snapshot();
            endpoint_snapshot.integration_updates_available = integration_badge;
            let mut state =
                ClientShellState::new(ClientShellConfig::from_config(&Config::default()));
            state.set_snapshot(Box::new(endpoint_snapshot));
            state.set_pane_surface(surface());
            open_language_section_by_keyboard(&mut state);
            assert_eq!(
                settings_selection(&state),
                Some((ClientSettingsSection::Language, 0)),
                "width {width}"
            );
            let frame = state.compose(width, 30).expect("language settings frame");
            let text = frame_text(&frame);
            assert!(text.contains("interface language"), "width {width}: {text}");
            assert!(text.contains("English"), "width {width}: {text}");
            assert!(text.contains("简体中文"), "width {width}: {text}");
            state.handle_input_bytes(b"\x1b");
            assert!(state.overlay.is_none(), "width {width}");
        }
    }
}
#[test]
fn settings_language_choice_is_saved_and_applied_by_keyboard_and_mouse() {
    let sandbox = Sandbox::new("[terminal]\ndefault_shell = \"fish\"\n");
    let mut state = language_state();
    open_language_section_by_keyboard(&mut state);

    // Enter applies the highlighted language and keeps the page open.
    let applied = state.handle_input_bytes(b"\r");
    assert!(applied.repaint);
    assert_eq!(crate::i18n::lang(), Lang::En);
    assert!(sandbox.saved().contains("language = \"en\""));
    assert_eq!(
        settings_selection(&state),
        Some((ClientSettingsSection::Language, 0))
    );
    // The server is asked to read the config file again, as after any
    // other setting.
    assert_eq!(
        applied
            .actions
            .iter()
            .filter(|action| is_config_reload(action))
            .count(),
        1
    );

    // A click on the second row switches to Chinese at once.
    state.compose(106, 30).expect("settings frame");
    let (second, index) = state.hits.settings_choices[1];
    assert_eq!(index, 1);
    let clicked = click(&mut state, second);
    assert!(clicked.repaint);
    assert_eq!(crate::i18n::lang(), Lang::Zh);
    assert!(sandbox.saved().contains("language = \"zh\""));
    assert!(sandbox.saved().contains("default_shell = \"fish\""));
    assert_eq!(
        settings_selection(&state),
        Some((ClientSettingsSection::Language, 1))
    );
    let frame = state.compose(106, 30).expect("settings frame in Chinese");
    assert!(frame_text(&frame).contains("界面语言"));

    // Moving up and applying goes back to English.
    let mut outcome = ClientShellInput::default();
    state.move_settings_selection(-1);
    state.apply_settings_choice(&mut outcome);
    assert_eq!(crate::i18n::lang(), Lang::En);
    assert!(sandbox.saved().contains("language = \"en\""));
    assert_eq!(
        settings_selection(&state),
        Some((ClientSettingsSection::Language, 0))
    );
    // The file holds one language entry, not one per change.
    assert_eq!(sandbox.saved().matches("language =").count(), 1);
}

#[test]
fn client_config_reload_applies_the_configured_language() {
    let sandbox = Sandbox::new("language = \"zh\"\n");
    let mut state = ClientShellState::new(ClientShellConfig::from_config(&Config::default()));
    assert_eq!(crate::i18n::lang(), Lang::En);

    // The reload key, the settings page and a server notice all end here.
    state.reload_client_config();
    assert_eq!(crate::i18n::lang(), Lang::Zh);

    std::fs::write(sandbox.path(), "language = \"en\"\n").expect("rewrite the sandbox config");
    state.reload_client_config();
    assert_eq!(crate::i18n::lang(), Lang::En);

    // An entry the config does not recognize leaves the choice to the
    // defaults, which name English in the test build.
    std::fs::write(sandbox.path(), "language = \"klingon\"\n").expect("rewrite the sandbox config");
    state.reload_client_config();
    assert_eq!(crate::i18n::lang(), Lang::En);
}

/// A client that shows the language picker, with a config file of its own.
fn picking_state(path: std::path::PathBuf) -> ClientShellState {
    std::fs::write(&path, "[terminal]\ndefault_shell = \"fish\"\n").expect("write the config");
    let mut config = ClientShellConfig::from_config(&Config::default())
        .with_startup_onboarding(true)
        .with_language_pick(true, true);
    config.local_config_path = path;
    let mut state = ClientShellState::new(config);
    state.set_pane_surface(surface());
    assert!(matches!(
        state.overlay,
        Some(ClientShellOverlay::OnboardingLanguage { selected: 1 })
    ));
    state
}

#[test]
fn language_pick_tells_a_connected_server_to_read_the_config_again() {
    let (_ui_lang, _lang_lock) = language_only();
    let file = TempFile(temp_path("pick-connected"));
    let mut state = picking_state(file.0.clone());
    state.set_snapshot(Box::new(snapshot()));

    let confirmed = state.handle_input_bytes(b"\r");
    assert!(confirmed.repaint);
    assert!(matches!(
        state.overlay,
        Some(ClientShellOverlay::Onboarding)
    ));
    let saved = std::fs::read_to_string(&file.0).expect("read the config");
    assert!(saved.contains("language = \"zh\""), "{saved}");
    assert_eq!(
        confirmed
            .actions
            .iter()
            .filter(|action| is_config_reload(action))
            .count(),
        1
    );

    // The welcome screen is completed as before: the integrations page
    // opens and asks for its list. The reload is not repeated.
    let completed = state.handle_input_bytes(b"\r");
    assert!(matches!(
        settings_selection(&state),
        Some((ClientSettingsSection::Integrations, _))
    ));
    assert_eq!(completed.actions.len(), 1);
    assert!(completed.actions.iter().any(is_integration_list));
    assert!(completed
        .actions
        .iter()
        .all(|action| !is_config_reload(action)));
}

#[test]
fn language_pick_before_the_server_connects_is_saved_and_the_server_is_told_later() {
    let (_ui_lang, _lang_lock) = language_only();
    let file = TempFile(temp_path("pick-before-server"));
    let mut state = picking_state(file.0.clone());

    // The choice is written at once, so the next start already uses it
    // even when the server never connects.
    let confirmed = state.handle_input_bytes(b"\r");
    assert!(confirmed.repaint);
    assert!(confirmed.actions.is_empty());
    assert!(matches!(
        state.overlay,
        Some(ClientShellOverlay::Onboarding)
    ));
    let saved = std::fs::read_to_string(&file.0).expect("read the config");
    assert!(saved.contains("language = \"zh\""), "{saved}");

    // The welcome screen waits for the server, as it does without the
    // language picker.
    let early = state.handle_input_bytes(b"\r");
    assert!(early.actions.is_empty());
    assert!(matches!(
        state.overlay,
        Some(ClientShellOverlay::Onboarding)
    ));

    // The server may have read the config file before the choice reached
    // it, so it is asked to read the file again once it is connected.
    state.set_snapshot(Box::new(snapshot()));
    let completed = state.handle_input_bytes(b"\r");
    assert_eq!(
        completed
            .actions
            .iter()
            .filter(|action| is_config_reload(action))
            .count(),
        1
    );
    assert!(completed.actions.iter().any(is_integration_list));
    let saved = std::fs::read_to_string(&file.0).expect("read the config");
    assert!(saved.contains("onboarding = false"), "{saved}");
    assert!(saved.contains("language = \"zh\""), "{saved}");
}

fn notification(kind: SemanticNotificationKind, title: &str) -> ClientVisibleNotification {
    ClientVisibleNotification {
        endpoint_id: ClientEndpointId::Local,
        event: SemanticNotification {
            kind,
            title: title.into(),
            body: None,
            sound: None,
            agent: None,
            workspace_id: None,
            tab_id: None,
            pane_id: None,
            position: None,
        },
        deadline: std::time::Instant::now(),
    }
}

/// The text of the banner that the narrow layout shows for a notification.
fn banner_text(notification: &ClientVisibleNotification) -> String {
    let palette = crate::app::client_palette_from_config(&Config::default());
    let area = Rect::new(0, 0, 44, 20);
    let mut buffer = Buffer::empty(area);
    let _ = crate::client::shell::notifications::render_mobile_notification_banner(
        &mut buffer,
        area,
        notification,
        false,
        &palette,
    );
    squeeze_wide_gaps(
        &buffer
            .content
            .iter()
            .map(|cell| cell.symbol())
            .collect::<String>(),
    )
}

#[test]
fn notification_titles_follow_the_language_of_the_client() {
    let (_ui_lang, _lang_lock) = language_only();
    let title = crate::client::shell::notifications::notification_title;

    // An English client keeps the wording of the upstream interface,
    // whichever language the server wrote its title in.
    assert_eq!(
        title(
            &notification(
                SemanticNotificationKind::NeedsAttention,
                "pi needs attention"
            )
            .event
        ),
        "pi needs attention"
    );
    assert_eq!(
        title(&notification(SemanticNotificationKind::NeedsAttention, "pi 需要关注").event),
        "pi needs attention"
    );
    assert_eq!(
        title(&notification(SemanticNotificationKind::Finished, "droid finished").event),
        "droid finished"
    );
    assert!(banner_text(&notification(
        SemanticNotificationKind::NeedsAttention,
        "pi needs attention"
    ))
    .contains("pi waiting"));
    assert!(banner_text(&notification(
        SemanticNotificationKind::NeedsAttention,
        "pi 需要关注"
    ))
    .contains("pi waiting"));
    assert!(banner_text(&notification(
        SemanticNotificationKind::Finished,
        "droid finished"
    ))
    .contains("droid done"));

    crate::i18n::set_lang(Lang::Zh);
    assert_eq!(
        title(
            &notification(
                SemanticNotificationKind::NeedsAttention,
                "pi needs attention"
            )
            .event
        ),
        "pi 需要关注"
    );
    assert_eq!(
        title(&notification(SemanticNotificationKind::NeedsAttention, "pi 需要关注").event),
        "pi 需要关注"
    );
    assert!(banner_text(&notification(
        SemanticNotificationKind::NeedsAttention,
        "pi needs attention"
    ))
    .contains("pi 等待中"));
    assert!(banner_text(&notification(
        SemanticNotificationKind::Finished,
        "droid finished"
    ))
    .contains("droid 已完成"));

    // A custom title is shown as it came.
    assert_eq!(
        title(&notification(SemanticNotificationKind::Custom, "custom title").event),
        "custom title"
    );
    assert!(banner_text(&notification(
        SemanticNotificationKind::Custom,
        "custom title"
    ))
    .contains("custom title"));

    // An event title without the name of an agent is translated as a whole.
    assert_eq!(
        title(&notification(SemanticNotificationKind::NeedsAttention, "needs attention").event),
        "需要关注"
    );
    assert!(banner_text(&notification(
        SemanticNotificationKind::NeedsAttention,
        "needs attention"
    ))
    .contains("需要关注"));
}

/// An entry of the integrations list as the server reports it.
fn integration(
    target: crate::api::schema::IntegrationTarget,
    label: &str,
    state: crate::api::schema::IntegrationState,
) -> crate::api::schema::IntegrationInfo {
    crate::api::schema::IntegrationInfo {
        target,
        label: label.into(),
        command: label.into(),
        available: true,
        state,
    }
}

/// The settings page on its integrations tab with the list loaded: Codex
/// is not installed and Claude is up to date.
fn integrations_settings() -> ClientShellState {
    let mut state = language_state();
    state.open_settings_overlay();
    state.compose(106, 30).expect("settings overlay");
    for _ in 0..3 {
        assert!(state.handle_input_bytes(b"\t").actions.is_empty());
    }
    let shown = state.handle_input_bytes(b"\t");
    let [ClientShellAction::Endpoint { request, .. }] = &shown.actions[..] else {
        panic!("the integrations tab asks for the list");
    };
    assert!(is_integration_list(&shown.actions[0]));
    let request_id = request.id.clone();
    let (listed, _) = state.handle_endpoint_result(
        "boot-1",
        &request_id,
        Ok(crate::api::schema::ResponseResult::IntegrationList {
            integrations: vec![
                integration(
                    crate::api::schema::IntegrationTarget::Codex,
                    "codex",
                    crate::api::schema::IntegrationState::NotInstalled,
                ),
                integration(
                    crate::api::schema::IntegrationTarget::Claude,
                    "claude",
                    crate::api::schema::IntegrationState::Current,
                ),
            ],
        }),
    );
    assert!(listed, "the loaded list repaints");
    state
}

/// The buttons of the settings page are as wide as their labels, so the
/// install button can name one entry or every entry in either language.
#[test]
fn settings_page_buttons_are_as_wide_as_their_labels() {
    let (_ui_lang, _lang_lock) = language_only();

    // A page whose button applies the highlighted choice.
    let mut state = language_state();
    state.open_settings_overlay();
    let text = frame_text(&state.compose(106, 30).expect("settings frame"));
    assert!(text.contains(" ↵ apply "), "{text}");
    assert!(text.contains(" esc close "), "{text}");

    // The highlighted entry needs an install, so the button names it.
    let mut state = integrations_settings();
    let frame = state.compose(106, 30).expect("integrations frame");
    assert_eq!(state.hits.overlay_primary.width, 20);
    let text = frame_text(&frame);
    assert!(text.contains(" ↵ install selected "), "{text}");
    assert!(text.contains(" esc close "), "{text}");

    // The other entry is installed, so the button names every entry.
    state.handle_input_bytes(b"j");
    let frame = state.compose(106, 30).expect("integrations frame");
    assert_eq!(state.hits.overlay_primary.width, 15);
    assert!(
        frame_text(&frame).contains(" ↵ install all "),
        "{}",
        frame_text(&frame)
    );

    // The same button in Chinese.
    crate::i18n::set_lang(Lang::Zh);
    let frame = state
        .compose(106, 30)
        .expect("integrations frame in Chinese");
    assert_eq!(state.hits.overlay_primary.width, 12);
    let text = frame_text(&frame);
    assert!(text.contains(" ↵ 安装全部 "), "{text}");
    assert!(text.contains(" esc 关闭 "), "{text}");
    state.handle_input_bytes(b"k");
    let frame = state
        .compose(106, 30)
        .expect("integrations frame in Chinese");
    assert_eq!(state.hits.overlay_primary.width, 14);
    assert!(
        frame_text(&frame).contains(" ↵ 安装选中项 "),
        "{}",
        frame_text(&frame)
    );
}

/// The integrations tab marks the entry that the install button acts on,
/// and a click on an entry selects it without installing anything.
#[test]
fn settings_page_highlights_the_selected_integration() {
    let (_ui_lang, _lang_lock) = language_only();
    let mut state = integrations_settings();
    let accent = crate::protocol::color_to_u32(state.config.palette.accent);
    let highlighted = |state: &mut ClientShellState, row: usize| {
        let frame = state.compose(106, 30).expect("integrations frame");
        let (rect, _) = state.hits.settings_choices[row];
        // A cell of each of the three columns of the row, and its last cell.
        [0, 5, 15, rect.width - 1].iter().all(|offset| {
            let cell = rect.y as usize * frame.width as usize + (rect.x + offset) as usize;
            frame.cells[cell].bg == accent
        })
    };

    assert!(highlighted(&mut state, 0), "the first row is highlighted");
    assert!(!highlighted(&mut state, 1), "the second row is not");

    let second = state.hits.settings_choices[1].0;
    let after_click = click(&mut state, second);
    assert!(after_click.actions.iter().all(|action| {
        !matches!(
            action,
            ClientShellAction::Endpoint { request, .. }
                if matches!(
                    request.method,
                    crate::api::schema::Method::IntegrationInstall(_)
                )
        )
    }));
    assert!(!highlighted(&mut state, 0));
    assert!(highlighted(&mut state, 1), "the clicked row is highlighted");

    // The button now names every entry that needs an install.
    let text = frame_text(&state.compose(106, 30).expect("integrations frame"));
    assert!(text.contains(" ↵ install all "), "{text}");
}

/// The language question is asked once. After it is answered a new start
/// of the shell, such as a server that restarts, shows the welcome screen
/// and then the usual interface, never the question again.
#[test]
fn language_pick_is_not_shown_again_once_it_is_answered() {
    let (_ui_lang, _lang_lock) = language_only();
    let file = TempFile(temp_path("pick-once"));
    let mut state = picking_state(file.0.clone());

    state.handle_input_bytes(b"\r");
    assert!(matches!(
        state.overlay,
        Some(ClientShellOverlay::Onboarding)
    ));
    assert!(!state.config.onboarding_language_pick);

    // The server connects or restarts while the welcome screen is up.
    state.set_snapshot(Box::new(snapshot()));
    state.reset_endpoint_projection();
    assert!(matches!(
        state.overlay,
        Some(ClientShellOverlay::Onboarding)
    ));

    // After the welcome screen a new start shows neither of the two.
    let _ = state.handle_input_bytes(b"\r");
    assert!(settings_selection(&state).is_some());
    state.reset_endpoint_projection();
    assert!(
        !matches!(
            state.overlay,
            Some(ClientShellOverlay::Onboarding | ClientShellOverlay::OnboardingLanguage { .. })
        ),
        "{:?}",
        state.overlay
    );
}

#[test]
fn compact_language_picker_keeps_choices_and_confirm_separate_after_resize() {
    let (_ui_lang, _lang_lock) = language_only();
    let file = TempFile(temp_path("compact-picker"));
    let mut state = picking_state(file.0.clone());
    state.set_snapshot(Box::new(snapshot()));
    state.set_pane_surface(surface());
    for (width, height) in [(96, 24), (24, 9), (40, 8), (96, 24)] {
        let frame = state.compose(width, height).expect("language picker");
        let choices = &state.hits.onboarding_language_rows;
        assert_eq!(choices.len(), 2, "{width}x{height}");
        assert!(choices[0].0.bottom() <= choices[1].0.y);
        assert!(choices[1].0.bottom() <= state.hits.overlay_primary.y);
        assert!(state.hits.overlay_primary.width > 0);
        assert!(state.hits.overlay_primary.bottom() <= height);
        let text = frame_text(&frame);
        assert!(
            text.contains("English") && text.contains("简体中文"),
            "{text}"
        );
    }
}
