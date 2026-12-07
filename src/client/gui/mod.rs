//! Cross-platform native GUI frontend (`winit` + `softbuffer` + `cosmic-text`).
//!
//! Runs `winit` on the OS main thread via `EventLoopExtRunOnDemand` so a single
//! `EventLoop` instance is reused across repeated TUI ⇄ GUI switches in one process.
//! The existing Tokio client loop runs on a background thread and pushes `FrameData`
//! frames through a non-blocking latest-frame slot.

use std::sync::{Arc, Mutex};

use crate::protocol::FrameData;

#[cfg(feature = "gui")]
mod input;
#[cfg(feature = "gui")]
mod renderer;

/// Wake signal sent from the client worker thread to the GUI event loop.
#[derive(Debug, Clone)]
pub(crate) enum GuiWake {
    Frame,
    Title,
    Config,
    SwitchToTui,
    #[cfg(feature = "gui")]
    WorkerExited(Option<String>),
}

/// Theme-derived default `Color::Reset` colors forwarded to the GUI renderer.
// Fields are only read by the software renderer when the `gui` feature is enabled.
#[cfg_attr(not(feature = "gui"), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct GuiSurfaceColors {
    pub(crate) fg: (u8, u8, u8),
    pub(crate) bg: (u8, u8, u8),
    pub(crate) dark: bool,
}

// Read by the GUI event loop when the `gui` feature is enabled.
#[cfg_attr(not(feature = "gui"), allow(dead_code))]
struct PendingGuiFrame {
    frame: FrameData,
    colors: Option<GuiSurfaceColors>,
}

/// Non-blocking sink owned by `ClientState` when rendering into a GUI window.
#[derive(Clone)]
pub(crate) struct GuiSink {
    latest_frame: Arc<Mutex<Option<PendingGuiFrame>>>,
    latest_title: Arc<Mutex<Option<Option<String>>>>,
    latest_config: Arc<Mutex<Option<crate::config::GuiConfig>>>,
    wake: Arc<dyn Fn(GuiWake) + Send + Sync>,
}

impl GuiSink {
    #[cfg(feature = "gui")]
    fn new(wake: impl Fn(GuiWake) + Send + Sync + 'static) -> Self {
        Self {
            latest_frame: Arc::new(Mutex::new(None)),
            latest_title: Arc::new(Mutex::new(None)),
            latest_config: Arc::new(Mutex::new(None)),
            wake: Arc::new(wake),
        }
    }

    pub(crate) fn present(&self, frame: FrameData, colors: Option<GuiSurfaceColors>) -> bool {
        let mut guard = self
            .latest_frame
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *guard = Some(PendingGuiFrame { frame, colors });
        drop(guard);
        (self.wake)(GuiWake::Frame);
        true
    }

    pub(crate) fn set_title(&self, title: Option<&str>) {
        let mut guard = self
            .latest_title
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *guard = Some(title.map(str::to_owned));
        drop(guard);
        (self.wake)(GuiWake::Title);
    }

    pub(crate) fn update_config(&self, config: crate::config::GuiConfig) {
        let mut guard = self
            .latest_config
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *guard = Some(config);
        drop(guard);
        (self.wake)(GuiWake::Config);
    }

    pub(crate) fn request_switch_to_tui(&self) {
        (self.wake)(GuiWake::SwitchToTui);
    }

    #[cfg(feature = "gui")]
    pub(crate) fn notify_worker_exited(&self, error: Option<String>) {
        (self.wake)(GuiWake::WorkerExited(error));
    }

    #[cfg(feature = "gui")]
    fn take_latest_frame(&self) -> Option<PendingGuiFrame> {
        self.latest_frame
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
    }

    #[cfg(feature = "gui")]
    fn take_latest_title(&self) -> Option<Option<String>> {
        self.latest_title
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
    }

    #[cfg(feature = "gui")]
    fn take_latest_config(&self) -> Option<crate::config::GuiConfig> {
        self.latest_config
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
    }
}

/// Parameters handed to the background client worker once the GUI window is ready.
#[cfg(feature = "gui")]
pub(crate) struct GuiWorkerBootstrap {
    pub(crate) cols: u16,
    pub(crate) rows: u16,
    pub(crate) cell_width_px: u32,
    pub(crate) cell_height_px: u32,
    pub(crate) sink: GuiSink,
    pub(crate) input_rx: tokio::sync::mpsc::UnboundedReceiver<super::events::ClientLoopEvent>,
    pub(crate) should_quit: Arc<std::sync::atomic::AtomicBool>,
}

/// Outcome returned when a GUI frontend session ends.
// When the `gui` feature is disabled, only `InitFailed` is constructed by the stub host.
#[cfg_attr(not(feature = "gui"), allow(dead_code))]
#[derive(Debug)]
pub(crate) enum GuiExit {
    /// Window closed or user requested detach (server stays running).
    Detached,
    /// User requested switching back into the terminal (TUI) frontend.
    SwitchToTui,
    /// Graphical environment or window/surface creation failed before attaching.
    InitFailed(String),
    /// The client worker terminated with an error.
    WorkerError(String),
}

/// Persistent host holding the single `winit` `EventLoop` across TUI ⇄ GUI switches.
#[derive(Default)]
pub(crate) struct GuiSessionHost {
    #[cfg(feature = "gui")]
    event_loop: Option<winit::event_loop::EventLoop<GuiWake>>,
}

#[cfg(not(feature = "gui"))]
impl GuiSessionHost {
    pub(crate) fn run<F>(
        &mut self,
        _gui_config: &crate::config::GuiConfig,
        _default_title: String,
        _spawn_worker: F,
    ) -> GuiExit {
        GuiExit::InitFailed(
            crate::platform::GraphicalEnvUnavailable::NotCompiled
                .message()
                .to_string(),
        )
    }
}

#[cfg(feature = "gui")]
impl GuiSessionHost {
    pub(crate) fn run<F>(
        &mut self,
        gui_config: &crate::config::GuiConfig,
        default_title: String,
        spawn_worker: F,
    ) -> GuiExit
    where
        F: FnOnce(GuiWorkerBootstrap) -> std::thread::JoinHandle<()>,
    {
        use std::sync::atomic::{AtomicBool, Ordering};
        use winit::event_loop::EventLoop;
        use winit::platform::run_on_demand::EventLoopExtRunOnDemand as _;

        if let Err(err) = crate::platform::probe_graphical_environment() {
            return GuiExit::InitFailed(err.message().to_string());
        }

        if self.event_loop.is_none() {
            match EventLoop::<GuiWake>::with_user_event().build() {
                Ok(created) => self.event_loop = Some(created),
                Err(err) => {
                    return GuiExit::InitFailed(format!(
                        "{}: {err}",
                        crate::i18n::tr("failed to initialize graphical event loop")
                    ));
                }
            }
        }
        let Some(event_loop) = self.event_loop.as_mut() else {
            return GuiExit::InitFailed(
                crate::i18n::tr("failed to initialize graphical event loop").to_string(),
            );
        };

        let proxy = event_loop.create_proxy();
        let sink = GuiSink::new(move |wake| {
            let _ = proxy.send_event(wake);
        });
        let (input_tx, input_rx) = tokio::sync::mpsc::unbounded_channel();
        let should_quit = Arc::new(AtomicBool::new(false));

        let mut app = GuiApp {
            gui_config: gui_config.clone(),
            default_title,
            sink: sink.clone(),
            input_tx,
            pending_bootstrap: Some((input_rx, spawn_worker)),
            should_quit: should_quit.clone(),
            worker: None,
            console_guard: None,
            window: None,
            _context: None,
            surface: None,
            surface_size: (0, 0),
            renderer: None,
            current_frame: None,
            grid_size: (80, 24),
            modifiers: winit::keyboard::ModifiersState::empty(),
            last_mouse_cell: (0, 0),
            pressed_button: None,
            scroll_accum_y: 0.0,
            scroll_accum_x: 0.0,
            preedit: renderer::ImePreedit::default(),
            last_ime_rect: None,
            last_window_theme: None,
            exit_reason: None,
        };

        let run_result = event_loop.run_app_on_demand(&mut app);

        // Close OS window & surface immediately before restoring console or re-entering TUI.
        app.surface = None;
        app._context = None;
        app.window = None;
        if let Some(mut guard) = app.console_guard.take() {
            guard.restore();
        }

        should_quit.store(true, Ordering::Release);
        let _ = app.input_tx.send(super::events::ClientLoopEvent::GuiClosed);
        if let Some(handle) = app.worker.take() {
            let _ = handle.join();
        }

        if let Some(reason) = app.exit_reason.take() {
            return reason;
        }
        if let Err(err) = run_result {
            return GuiExit::InitFailed(format!(
                "{}: {err}",
                crate::i18n::tr("graphical event loop failed")
            ));
        }
        GuiExit::Detached
    }
}

#[cfg(feature = "gui")]
struct GuiApp<F> {
    gui_config: crate::config::GuiConfig,
    default_title: String,
    sink: GuiSink,
    input_tx: tokio::sync::mpsc::UnboundedSender<super::events::ClientLoopEvent>,
    pending_bootstrap: Option<(
        tokio::sync::mpsc::UnboundedReceiver<super::events::ClientLoopEvent>,
        F,
    )>,
    should_quit: Arc<std::sync::atomic::AtomicBool>,
    worker: Option<std::thread::JoinHandle<()>>,
    console_guard: Option<crate::platform::OwnedConsoleGuard>,
    window: Option<Arc<winit::window::Window>>,
    _context: Option<softbuffer::Context<Arc<winit::window::Window>>>,
    surface: Option<softbuffer::Surface<Arc<winit::window::Window>, Arc<winit::window::Window>>>,
    surface_size: (u32, u32),
    renderer: Option<renderer::GridRenderer>,
    current_frame: Option<FrameData>,
    grid_size: (u16, u16),
    modifiers: winit::keyboard::ModifiersState,
    last_mouse_cell: (u16, u16),
    pressed_button: Option<crossterm::event::MouseButton>,
    scroll_accum_y: f64,
    scroll_accum_x: f64,
    preedit: renderer::ImePreedit,
    last_ime_rect: Option<renderer::PixelRect>,
    last_window_theme: Option<winit::window::Theme>,
    exit_reason: Option<GuiExit>,
}

#[cfg(feature = "gui")]
impl<F> GuiApp<F> {
    fn send_raw(&self, event: crate::raw_input::RawInputEvent) {
        let _ = self
            .input_tx
            .send(super::events::ClientLoopEvent::GuiEvents(vec![event]));
    }

    fn emit_resize_if_changed(&mut self, width_px: u32, height_px: u32) {
        let Some(renderer) = self.renderer.as_ref() else {
            return;
        };
        if width_px == 0 || height_px == 0 {
            return;
        }
        let next_grid = renderer.grid_size_for_pixels(width_px, height_px);
        let (cell_w, cell_h) = renderer.cell_size();
        if next_grid != self.grid_size {
            self.grid_size = next_grid;
            let _ = self.input_tx.send(super::events::ClientLoopEvent::Resize(
                next_grid.0,
                next_grid.1,
                cell_w,
                cell_h,
                false,
            ));
        }
    }

    fn render_now(&mut self) {
        if let Some(PendingGuiFrame { frame, colors }) = self.sink.take_latest_frame() {
            if let Some(renderer) = self.renderer.as_mut() {
                renderer.set_theme_colors(colors);
            }
            if let Some(window) = self.window.as_ref() {
                let desired = colors.map(|c| {
                    if c.dark {
                        winit::window::Theme::Dark
                    } else {
                        winit::window::Theme::Light
                    }
                });
                if desired != self.last_window_theme {
                    self.last_window_theme = desired;
                    window.set_theme(desired);
                }
            }
            self.current_frame = Some(frame);
        }
        let (Some(window), Some(surface), Some(renderer)) = (
            self.window.as_ref(),
            self.surface.as_mut(),
            self.renderer.as_mut(),
        ) else {
            return;
        };
        let size = window.inner_size();
        let (Some(nw), Some(nh)) = (
            std::num::NonZeroU32::new(size.width),
            std::num::NonZeroU32::new(size.height),
        ) else {
            return;
        };
        if self.surface_size != (size.width, size.height) {
            if let Err(err) = surface.resize(nw, nh) {
                tracing::warn!(%err, "failed to resize GUI surface");
                return;
            }
            self.surface_size = (size.width, size.height);
            renderer.mark_full_repaint();
        }
        let mut buffer = match surface.buffer_mut() {
            Ok(buffer) => buffer,
            Err(err) => {
                tracing::warn!(%err, "failed to acquire GUI surface buffer");
                return;
            }
        };
        let ime_rect = if let Some(frame) = self.current_frame.as_ref() {
            renderer.render(frame, &self.preedit, size.width, size.height, &mut buffer)
        } else {
            renderer.render_blank(size.width, size.height, &mut buffer);
            None
        };
        if let Err(err) = buffer.present() {
            tracing::warn!(%err, "failed to present GUI frame");
        }
        if let Some(rect) = ime_rect {
            if self.last_ime_rect != Some(rect) {
                self.last_ime_rect = Some(rect);
                window.set_ime_cursor_area(
                    winit::dpi::PhysicalPosition::new(rect.x, rect.y),
                    winit::dpi::PhysicalSize::new(rect.width, rect.height),
                );
            }
        }
    }
}

#[cfg(feature = "gui")]
impl<F> winit::application::ApplicationHandler<GuiWake> for GuiApp<F>
where
    F: FnOnce(GuiWorkerBootstrap) -> std::thread::JoinHandle<()>,
{
    fn resumed(&mut self, event_loop: &winit::event_loop::ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let (win_w, win_h) = self.gui_config.effective_window_size();
        let attrs = winit::window::Window::default_attributes()
            .with_title(self.default_title.clone())
            .with_inner_size(winit::dpi::LogicalSize::new(win_w, win_h))
            .with_min_inner_size(winit::dpi::LogicalSize::new(320u32, 200u32));
        let window = match event_loop.create_window(attrs) {
            Ok(window) => Arc::new(window),
            Err(err) => {
                self.exit_reason = Some(GuiExit::InitFailed(format!(
                    "{}: {err}",
                    crate::i18n::tr("failed to create GUI window")
                )));
                event_loop.exit();
                return;
            }
        };
        let context = match softbuffer::Context::new(window.clone()) {
            Ok(context) => context,
            Err(err) => {
                self.exit_reason = Some(GuiExit::InitFailed(format!(
                    "{}: {err}",
                    crate::i18n::tr("failed to initialize GUI graphics context")
                )));
                event_loop.exit();
                return;
            }
        };
        let surface = match softbuffer::Surface::new(&context, window.clone()) {
            Ok(surface) => surface,
            Err(err) => {
                self.exit_reason = Some(GuiExit::InitFailed(format!(
                    "{}: {err}",
                    crate::i18n::tr("failed to create GUI drawing surface")
                )));
                event_loop.exit();
                return;
            }
        };

        window.set_ime_allowed(true);
        window.set_ime_purpose(winit::window::ImePurpose::Terminal);

        let dark_mode = !matches!(window.theme(), Some(winit::window::Theme::Light));
        let renderer =
            renderer::GridRenderer::new(&self.gui_config, window.scale_factor(), dark_mode);
        let phys = window.inner_size();
        let (cols, rows) = renderer.grid_size_for_pixels(phys.width.max(1), phys.height.max(1));
        let (cell_width_px, cell_height_px) = renderer.cell_size();
        self.grid_size = (cols, rows);
        self.console_guard = Some(crate::platform::hide_exclusive_console_for_gui());
        self.window = Some(window.clone());
        self._context = Some(context);
        self.surface = Some(surface);
        self.renderer = Some(renderer);

        if let Some((input_rx, spawn_worker)) = self.pending_bootstrap.take() {
            let bootstrap = GuiWorkerBootstrap {
                cols,
                rows,
                cell_width_px,
                cell_height_px,
                sink: self.sink.clone(),
                input_rx,
                should_quit: self.should_quit.clone(),
            };
            self.worker = Some(spawn_worker(bootstrap));
            if let Some(theme) = window.theme() {
                let appearance = match theme {
                    winit::window::Theme::Dark => crate::terminal_theme::HostAppearance::Dark,
                    winit::window::Theme::Light => crate::terminal_theme::HostAppearance::Light,
                };
                self.send_raw(crate::raw_input::RawInputEvent::HostColorSchemeChanged(
                    appearance,
                ));
            }
        }
        window.request_redraw();
    }

    fn user_event(&mut self, event_loop: &winit::event_loop::ActiveEventLoop, event: GuiWake) {
        match event {
            GuiWake::Frame => {
                if let Some(window) = self.window.as_ref() {
                    window.request_redraw();
                }
            }
            GuiWake::Title => {
                if let (Some(window), Some(title_opt)) =
                    (self.window.as_ref(), self.sink.take_latest_title())
                {
                    let next = title_opt
                        .filter(|t| !t.is_empty())
                        .unwrap_or_else(|| self.default_title.clone());
                    window.set_title(&next);
                }
            }
            GuiWake::Config => {
                if let Some(config) = self.sink.take_latest_config() {
                    self.gui_config = config.clone();
                    let changed = self
                        .renderer
                        .as_mut()
                        .is_some_and(|r| r.apply_config(&config));
                    if changed {
                        self.last_ime_rect = None;
                        if let Some(size) = self.window.as_ref().map(|w| w.inner_size()) {
                            self.emit_resize_if_changed(size.width, size.height);
                        }
                        if let Some(window) = self.window.as_ref() {
                            window.request_redraw();
                        }
                    }
                }
            }
            GuiWake::SwitchToTui => {
                self.exit_reason = Some(GuiExit::SwitchToTui);
                event_loop.exit();
            }
            GuiWake::WorkerExited(error) => {
                self.exit_reason = Some(match error {
                    Some(msg) => GuiExit::WorkerError(msg),
                    None => GuiExit::Detached,
                });
                event_loop.exit();
            }
        }
    }

    fn window_event(
        &mut self,
        event_loop: &winit::event_loop::ActiveEventLoop,
        _window_id: winit::window::WindowId,
        event: winit::event::WindowEvent,
    ) {
        use crossterm::event::{MouseEvent, MouseEventKind};
        use winit::event::{ElementState, Ime, MouseScrollDelta, WindowEvent};

        match event {
            WindowEvent::CloseRequested => {
                self.exit_reason = Some(GuiExit::Detached);
                let _ = self
                    .input_tx
                    .send(super::events::ClientLoopEvent::GuiClosed);
                event_loop.exit();
            }
            WindowEvent::Resized(phys) => {
                if let Some(renderer) = self.renderer.as_mut() {
                    renderer.mark_full_repaint();
                }
                self.emit_resize_if_changed(phys.width, phys.height);
                if let Some(window) = self.window.as_ref() {
                    window.request_redraw();
                }
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                let changed = self
                    .renderer
                    .as_mut()
                    .is_some_and(|r| r.set_scale_factor(scale_factor));
                if changed {
                    self.last_ime_rect = None;
                    if let Some(size) = self.window.as_ref().map(|w| w.inner_size()) {
                        self.emit_resize_if_changed(size.width, size.height);
                    }
                    if let Some(window) = self.window.as_ref() {
                        window.request_redraw();
                    }
                }
            }
            WindowEvent::ThemeChanged(theme) => {
                let dark = !matches!(theme, winit::window::Theme::Light);
                if let Some(renderer) = self.renderer.as_mut() {
                    if renderer.set_dark_mode(dark) {
                        if let Some(window) = self.window.as_ref() {
                            window.request_redraw();
                        }
                    }
                }
                let appearance = if dark {
                    crate::terminal_theme::HostAppearance::Dark
                } else {
                    crate::terminal_theme::HostAppearance::Light
                };
                self.send_raw(crate::raw_input::RawInputEvent::HostColorSchemeChanged(
                    appearance,
                ));
            }
            WindowEvent::Focused(focused) => {
                self.send_raw(if focused {
                    crate::raw_input::RawInputEvent::OuterFocusGained
                } else {
                    crate::raw_input::RawInputEvent::OuterFocusLost
                });
            }
            WindowEvent::ModifiersChanged(modifiers) => {
                self.modifiers = modifiers.state();
            }
            WindowEvent::Ime(ime) => match ime {
                Ime::Enabled => {
                    self.preedit = renderer::ImePreedit::default();
                }
                Ime::Disabled => {
                    if !self.preedit.text.is_empty() {
                        self.preedit = renderer::ImePreedit::default();
                        if let Some(window) = self.window.as_ref() {
                            window.request_redraw();
                        }
                    }
                }
                Ime::Preedit(text, cursor) => {
                    self.preedit = renderer::ImePreedit {
                        text,
                        cursor_bytes: cursor,
                    };
                    if let Some(window) = self.window.as_ref() {
                        window.request_redraw();
                    }
                }
                Ime::Commit(text) => {
                    let had_preedit = !self.preedit.text.is_empty();
                    self.preedit = renderer::ImePreedit::default();
                    if !text.is_empty() {
                        self.send_raw(crate::raw_input::RawInputEvent::Text(
                            crate::input::TextCommit::new(text),
                        ));
                    }
                    if had_preedit {
                        if let Some(window) = self.window.as_ref() {
                            window.request_redraw();
                        }
                    }
                }
            },
            WindowEvent::KeyboardInput {
                event,
                is_synthetic: false,
                ..
            } => {
                if let Some(shortcut) = input::detect_shortcut(&event, self.modifiers) {
                    match shortcut {
                        input::GuiShortcut::Paste => {
                            if let Some(text) = crate::platform::read_clipboard_text() {
                                if !text.is_empty() {
                                    self.send_raw(crate::raw_input::RawInputEvent::Paste(text));
                                }
                            }
                        }
                        input::GuiShortcut::ZoomIn
                        | input::GuiShortcut::ZoomOut
                        | input::GuiShortcut::ZoomReset => {
                            let changed = self.renderer.as_mut().is_some_and(|r| match shortcut {
                                input::GuiShortcut::ZoomIn => r.adjust_font_size(1.0),
                                input::GuiShortcut::ZoomOut => r.adjust_font_size(-1.0),
                                input::GuiShortcut::ZoomReset => r.reset_font_size(),
                                input::GuiShortcut::Paste => false,
                            });
                            if changed {
                                self.last_ime_rect = None;
                                if let Some(size) = self.window.as_ref().map(|w| w.inner_size()) {
                                    self.emit_resize_if_changed(size.width, size.height);
                                }
                                if let Some(window) = self.window.as_ref() {
                                    window.request_redraw();
                                }
                            }
                        }
                    }
                    return;
                }
                let preedit_active = !self.preedit.text.is_empty();
                if let Some(raw) = input::map_key_event(&event, self.modifiers, preedit_active) {
                    self.send_raw(raw);
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                let Some((cw, ch)) = self
                    .renderer
                    .as_ref()
                    .map(renderer::GridRenderer::cell_size)
                else {
                    return;
                };
                let cell = input::px_to_cell(
                    position.x,
                    position.y,
                    cw,
                    ch,
                    self.grid_size.0,
                    self.grid_size.1,
                );
                if cell == self.last_mouse_cell {
                    return;
                }
                self.last_mouse_cell = cell;
                let kind = match self.pressed_button {
                    Some(button) => MouseEventKind::Drag(button),
                    None => MouseEventKind::Moved,
                };
                self.send_raw(crate::raw_input::RawInputEvent::Mouse(MouseEvent {
                    kind,
                    column: cell.0,
                    row: cell.1,
                    modifiers: input::winit_modifiers_to_crossterm(self.modifiers),
                }));
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let Some(ct_button) = input::map_mouse_button(button) else {
                    return;
                };
                let kind = match state {
                    ElementState::Pressed => {
                        self.pressed_button = Some(ct_button);
                        MouseEventKind::Down(ct_button)
                    }
                    ElementState::Released => {
                        if self.pressed_button == Some(ct_button) {
                            self.pressed_button = None;
                        }
                        MouseEventKind::Up(ct_button)
                    }
                };
                self.send_raw(crate::raw_input::RawInputEvent::Mouse(MouseEvent {
                    kind,
                    column: self.last_mouse_cell.0,
                    row: self.last_mouse_cell.1,
                    modifiers: input::winit_modifiers_to_crossterm(self.modifiers),
                }));
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let (dx, dy) = match delta {
                    MouseScrollDelta::LineDelta(x, y) => (f64::from(x), f64::from(y)),
                    MouseScrollDelta::PixelDelta(pos) => {
                        let (cw, ch) = self
                            .renderer
                            .as_ref()
                            .map_or((10, 20), renderer::GridRenderer::cell_size);
                        (pos.x / f64::from(cw.max(1)), pos.y / f64::from(ch.max(1)))
                    }
                };
                self.scroll_accum_y += dy;
                self.scroll_accum_x += dx;
                let modifiers = input::winit_modifiers_to_crossterm(self.modifiers);
                let (column, row) = self.last_mouse_cell;
                let mut events = Vec::new();
                while self.scroll_accum_y >= 1.0 {
                    self.scroll_accum_y -= 1.0;
                    events.push(crate::raw_input::RawInputEvent::Mouse(MouseEvent {
                        kind: MouseEventKind::ScrollUp,
                        column,
                        row,
                        modifiers,
                    }));
                }
                while self.scroll_accum_y <= -1.0 {
                    self.scroll_accum_y += 1.0;
                    events.push(crate::raw_input::RawInputEvent::Mouse(MouseEvent {
                        kind: MouseEventKind::ScrollDown,
                        column,
                        row,
                        modifiers,
                    }));
                }
                while self.scroll_accum_x >= 1.0 {
                    self.scroll_accum_x -= 1.0;
                    events.push(crate::raw_input::RawInputEvent::Mouse(MouseEvent {
                        kind: MouseEventKind::ScrollLeft,
                        column,
                        row,
                        modifiers,
                    }));
                }
                while self.scroll_accum_x <= -1.0 {
                    self.scroll_accum_x += 1.0;
                    events.push(crate::raw_input::RawInputEvent::Mouse(MouseEvent {
                        kind: MouseEventKind::ScrollRight,
                        column,
                        row,
                        modifiers,
                    }));
                }
                if !events.is_empty() {
                    let _ = self
                        .input_tx
                        .send(super::events::ClientLoopEvent::GuiEvents(events));
                }
            }
            WindowEvent::RedrawRequested => self.render_now(),
            _ => {}
        }
    }
}
