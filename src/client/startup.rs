use super::*;

/// Active presentation frontend for an interactive Herdr client session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DisplayMode {
    #[default]
    Tui,
    Gui,
}

/// Runs the thin client starting in `initial_mode`, supporting in-process TUI ⇄ GUI transfers.
///
/// The background `herdr server` stays alive across mode transfers so panes and running agents
/// are never interrupted. If a TUI → GUI transfer fails to open a window or detect a graphical
/// session, control returns smoothly to TUI with a localized notice.
/// Start the server once, when the initial TUI or the GUI worker is ready to connect.
pub fn run_client_in_mode(
    initial_mode: DisplayMode,
    ensure_server: impl FnOnce() -> io::Result<()> + Send + 'static,
) -> io::Result<()> {
    let mut gui_host = gui::GuiSessionHost::default();
    let mut pending_start = Some(ensure_server);

    let mut mode = initial_mode;
    let mut startup_notice: Option<String> = None;

    loop {
        match mode {
            DisplayMode::Tui => {
                if let Some(start) = pending_start.take() {
                    start()?;
                }
                match run_client_with_mode(
                    None,
                    None,
                    "connecting to server",
                    startup_notice.take(),
                )? {
                    ClientSessionExit::Detached => return Ok(()),
                    ClientSessionExit::SwitchDisplayMode(DisplayMode::Gui) => {
                        mode = DisplayMode::Gui;
                    }
                    ClientSessionExit::SwitchDisplayMode(DisplayMode::Tui) => {}
                }
            }
            DisplayMode::Gui => {
                let initial_launch = pending_start.is_some();
                match run_gui_client(&mut gui_host, startup_notice.take(), pending_start.take()) {
                    gui::GuiExit::Detached => return Ok(()),
                    gui::GuiExit::SwitchToTui => {}
                    gui::GuiExit::InitFailed(reason) if initial_launch => {
                        return Err(io::Error::new(io::ErrorKind::Unsupported, reason));
                    }
                    gui::GuiExit::InitFailed(reason) => startup_notice = Some(reason),
                    gui::GuiExit::WorkerError(reason) => return Err(io::Error::other(reason)),
                }
                mode = DisplayMode::Tui;
            }
        }
    }
}

#[cfg(unix)]
pub fn run_terminal_attach(terminal_id: String, takeover: bool) -> io::Result<()> {
    let _ = run_client_with_mode(
        Some((terminal_id, takeover)),
        Some(AttachEscapeState::default()),
        "attaching to terminal",
        None,
    )?;
    Ok(())
}

#[cfg(windows)]
pub fn run_terminal_attach(_terminal_id: String, _takeover: bool) -> io::Result<()> {
    debug_assert!(!crate::platform::capabilities().direct_terminal_attach);
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        crate::i18n::tr("direct terminal attach is not supported on Windows yet"),
    ))
}
