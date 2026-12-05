use super::*;

/// Send the update notification from a server with a client that receives
/// system notifications, and return what the client was sent.
fn update_notification() -> protocol::SemanticNotification {
    let mut server = test_headless_server();
    let (client_tx, client_control_rx, _client_rx) = test_client_writer();

    server.clients.insert(
        1,
        ClientConnection::new(
            (80, 24),
            crate::kitty_graphics::HostCellSize::default(),
            1,
            RenderEncoding::SemanticFrame,
            Some(client_tx),
        ),
    );
    server.foreground_client_id = Some(1);
    server.app.state.toast_config.delivery = crate::config::ToastDelivery::System;

    server.handle_internal_event_with_forwarding(AppEvent::UpdateReady {
        version: "9.9.9".to_string(),
        install_command: "herdr update".into(),
    });

    match read_server_message(
        client_control_rx
            .recv_timeout(Duration::from_millis(500))
            .expect("semantic update notification"),
    ) {
        ServerMessage::SemanticNotification(notification) => notification,
        other => panic!("expected semantic update notification, got {other:?}"),
    }
}

#[test]
fn update_notification_is_english_while_the_server_is_english() {
    let notification = update_notification();

    assert_eq!(notification.title, "Herdr v9.9.9 available");
    assert_eq!(
        notification.body.as_deref(),
        Some("detach, run `herdr update`, then run Herdr again to reconnect")
    );
}

#[test]
fn update_notification_follows_the_language_of_the_server() {
    // The server writes the title and the instruction itself: a client
    // shows them as they arrive, so a Chinese server must send Chinese.
    let _restore = crate::i18n::testing::RestoreLang::new(crate::i18n::Lang::Zh);

    let notification = update_notification();

    assert_eq!(notification.title, "Herdr v9.9.9 可用");
    assert_eq!(
        notification.body.as_deref(),
        Some("分离会话，运行 `herdr update`，然后再次运行 Herdr 以重新连接")
    );
}

#[test]
fn chinese_server_keeps_the_sound_message_in_english() {
    // Terminals match on the notify message, so it is protocol text.
    let _restore = crate::i18n::testing::RestoreLang::new(crate::i18n::Lang::Zh);

    assert_eq!(
        super::super::sound_notify_message(crate::sound::Sound::Done),
        "agent done"
    );
    assert_eq!(
        super::super::sound_notify_message(crate::sound::Sound::Request),
        "agent attention"
    );
}

/// Connect a client and ask it to attach to a terminal that does not
/// exist, then return the reason of the shutdown message it is sent.
fn attach_missing_terminal_reason() -> Option<String> {
    let mut server = test_headless_server();
    let (writer, control_rx, _render_rx) = test_client_writer();

    assert!(!server.handle_server_event(ServerEvent::ClientConnected {
        client_id: 7,
        cols: 80,
        rows: 24,
        cell_width_px: 0,
        cell_height_px: 0,
        pixel_mouse: false,
        writer,
    }));
    assert!(
        !server.handle_server_event(ServerEvent::ClientAttachTerminal {
            client_id: 7,
            terminal_id: "term_missing".to_owned(),
            takeover: false,
        })
    );

    read_server_shutdown_reason(control_rx.recv().expect("shutdown message"))
}

#[test]
fn terminal_attach_failure_is_english_while_the_server_is_english() {
    assert_eq!(
        attach_missing_terminal_reason(),
        Some("terminal attach failed: terminal term_missing not found".to_owned())
    );
}

#[test]
fn terminal_attach_failure_follows_the_language_of_the_server() {
    // The reason reaches scripts as `terminal.closed`. It keeps the English
    // text they may match on and adds a Chinese note.
    let _restore = crate::i18n::testing::RestoreLang::new(crate::i18n::Lang::Zh);

    assert_eq!(
        attach_missing_terminal_reason(),
        Some(
            "terminal attach failed: terminal term_missing not found（终端连接失败：未找到终端 term_missing）"
                .to_owned(),
        )
    );
}

#[test]
fn terminal_detach_reason_is_never_translated() {
    // The client compares this reason with "detached" for equality.
    let _restore = crate::i18n::testing::RestoreLang::new(crate::i18n::Lang::Zh);
    let mut server = test_headless_server();
    let (client_tx, client_control_rx, _client_rx) = test_client_writer();
    let mut client = ClientConnection::new(
        (80, 24),
        crate::kitty_graphics::HostCellSize::default(),
        1,
        RenderEncoding::SemanticFrame,
        Some(client_tx),
    );
    client.mode = ClientConnectionMode::TerminalObserve {
        terminal_id: "term_1".to_owned(),
    };
    server.clients.insert(1, client);

    server.send_terminal_stream_detach_shutdown(1);

    let reason = read_server_shutdown_reason(client_control_rx.recv().expect("shutdown message"));
    assert_eq!(reason, Some("detached".to_owned()));
}
