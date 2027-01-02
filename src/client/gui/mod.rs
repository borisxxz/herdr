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
#[cfg(all(test, windows, feature = "gui"))]
mod windows_smoke;

/// Wake signal sent from the client worker thread to the GUI event loop.
#[derive(Debug, Clone)]
pub(crate) enum GuiWake {
    Frame,
    Title,
    Config,
    Cursor,
    Bell,
    #[cfg(feature = "gui")]
    SwitchToTui,
    #[cfg(feature = "gui")]
    WorkerExited(Option<String>),
}

/// Session-tagged wake event posted to the reused `winit` `EventLoop`.
///
/// Tagging each wake with the active GUI session ID guarantees that any late event
/// posted by a finishing worker can never leak into a subsequent GUI session.
#[cfg(feature = "gui")]
#[derive(Debug, Clone)]
struct GuiWakeEvent {
    session_id: u64,
    kind: GuiWake,
}

#[cfg(feature = "gui")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AboutToWaitExitAction {
    ExitNow,
    WaitUntil(std::time::Instant),
}

#[cfg(feature = "gui")]
fn about_to_wait_exit_action(
    waiting_for_window_destroy: bool,
    destroy_deadline: Option<std::time::Instant>,
    now: std::time::Instant,
) -> AboutToWaitExitAction {
    if !waiting_for_window_destroy {
        return AboutToWaitExitAction::ExitNow;
    }
    match destroy_deadline {
        Some(deadline) if now < deadline => AboutToWaitExitAction::WaitUntil(deadline),
        _ => AboutToWaitExitAction::ExitNow,
    }
}

#[cfg(feature = "gui")]
fn wake_belongs_to_session(active_session_id: u64, event: &GuiWakeEvent) -> bool {
    event.session_id == active_session_id
}

/// OS mouse cursor shape requested by the client shell for the GUI window.
// Variants are converted to `winit::window::CursorIcon` when the `gui` feature is enabled.
#[cfg_attr(not(feature = "gui"), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum GuiCursorKind {
    #[default]
    Default,
    Text,
    Pointer,
    ColResize,
    RowResize,
}

impl GuiCursorKind {
    fn as_u8(self) -> u8 {
        match self {
            Self::Default => 0,
            Self::Text => 1,
            Self::Pointer => 2,
            Self::ColResize => 3,
            Self::RowResize => 4,
        }
    }

    #[cfg(feature = "gui")]
    fn to_winit(self) -> winit::window::CursorIcon {
        match self {
            Self::Default => winit::window::CursorIcon::Default,
            Self::Text => winit::window::CursorIcon::Text,
            Self::Pointer => winit::window::CursorIcon::Pointer,
            Self::ColResize => winit::window::CursorIcon::ColResize,
            Self::RowResize => winit::window::CursorIcon::RowResize,
        }
    }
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
    ime_cursor: Option<(u16, u16)>,
}

/// Non-blocking sink owned by `ClientState` when rendering into a GUI window.
#[derive(Clone)]
pub(crate) struct GuiSink {
    latest_frame: Arc<Mutex<Option<PendingGuiFrame>>>,
    latest_title: Arc<Mutex<Option<Option<String>>>>,
    latest_config: Arc<Mutex<Option<crate::config::GuiConfig>>>,
    latest_cursor: Arc<Mutex<Option<GuiCursorKind>>>,
    last_sent_cursor: Arc<std::sync::atomic::AtomicU8>,
    wake: Arc<dyn Fn(GuiWake) + Send + Sync>,
}

impl GuiSink {
    #[cfg(feature = "gui")]
    fn new(wake: impl Fn(GuiWake) + Send + Sync + 'static) -> Self {
        Self {
            latest_frame: Arc::new(Mutex::new(None)),
            latest_title: Arc::new(Mutex::new(None)),
            latest_config: Arc::new(Mutex::new(None)),
            latest_cursor: Arc::new(Mutex::new(None)),
            last_sent_cursor: Arc::new(std::sync::atomic::AtomicU8::new(
                GuiCursorKind::Default.as_u8(),
            )),
            wake: Arc::new(wake),
        }
    }

    pub(crate) fn present(
        &self,
        frame: FrameData,
        colors: Option<GuiSurfaceColors>,
        ime_cursor: Option<(u16, u16)>,
    ) -> bool {
        let mut guard = self
            .latest_frame
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *guard = Some(PendingGuiFrame {
            frame,
            colors,
            ime_cursor,
        });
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

    pub(crate) fn set_cursor_kind(&self, kind: GuiCursorKind) {
        let prev = self
            .last_sent_cursor
            .swap(kind.as_u8(), std::sync::atomic::Ordering::AcqRel);
        if prev == kind.as_u8() {
            return;
        }
        let mut guard = self
            .latest_cursor
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *guard = Some(kind);
        drop(guard);
        (self.wake)(GuiWake::Cursor);
    }

    pub(crate) fn ring_bell(&self) {
        (self.wake)(GuiWake::Bell);
    }

    #[cfg(feature = "gui")]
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

    #[cfg(feature = "gui")]
    fn take_latest_cursor(&self) -> Option<GuiCursorKind> {
        self.latest_cursor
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
    event_loop: Option<winit::event_loop::EventLoop<GuiWakeEvent>>,
    #[cfg(feature = "gui")]
    next_session_id: u64,
}

#[cfg(feature = "gui")]
impl GuiSessionHost {
    /// Resolve the display on the main thread before trying to start a local server.
    /// Keep the event loop for the window and future switches. Winit only permits one.
    fn prepare(&mut self) -> Result<(), String> {
        crate::platform::probe_graphical_environment().map_err(|err| err.message().to_string())?;

        if self.event_loop.is_none() {
            let event_loop = winit::event_loop::EventLoop::<GuiWakeEvent>::with_user_event()
                .build()
                .map_err(|err| {
                    format!(
                        "{}: {err}",
                        crate::i18n::tr("failed to initialize graphical event loop")
                    )
                })?;
            self.event_loop = Some(event_loop);
        }
        Ok(())
    }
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
        use winit::platform::run_on_demand::EventLoopExtRunOnDemand as _;

        if let Err(reason) = self.prepare() {
            return GuiExit::InitFailed(reason);
        }
        let Some(event_loop) = self.event_loop.as_mut() else {
            return GuiExit::InitFailed(
                crate::i18n::tr("failed to initialize graphical event loop").to_string(),
            );
        };

        self.next_session_id = self.next_session_id.saturating_add(1);
        let session_id = self.next_session_id;
        let proxy = event_loop.create_proxy();
        let sink = GuiSink::new(move |kind| {
            let _ = proxy.send_event(GuiWakeEvent { session_id, kind });
        });
        let (input_tx, input_rx) = tokio::sync::mpsc::unbounded_channel();
        let should_quit = Arc::new(AtomicBool::new(false));

        let mut app = GuiApp {
            session_id,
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
            current_ime_cursor: None,
            grid_size: (80, 24),
            modifiers: winit::keyboard::ModifiersState::empty(),
            last_mouse_cell: (0, 0),
            pressed_button: None,
            scroll_accum_y: 0.0,
            scroll_accum_x: 0.0,
            preedit: renderer::ImePreedit::default(),
            last_ime_rect: None,
            last_window_theme: None,
            focused: true,
            cursor_inside: false,
            last_cursor_kind: GuiCursorKind::Default,
            saved_geometry: load_saved_window_geometry(),
            exiting: false,
            pending_destroy_window_id: None,
            pending_destroy_deadline: None,
            exit_reason: None,
        };

        prepare_event_loop_for_session(event_loop);
        let run_result = event_loop.run_app_on_demand(&mut app);

        // A failed bootstrap must not overwrite geometry saved by another session.
        if let Some(geom) = app.saved_geometry.filter(|_| app.worker.is_some()) {
            save_window_geometry(geom);
        }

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
fn prepare_event_loop_for_session(event_loop: &winit::event_loop::EventLoop<GuiWakeEvent>) {
    // A previous session's teardown may have left ControlFlow::WaitUntil(deadline) active on the
    // reused EventLoop. Resetting to Wait prevents the next session from busy-spinning on an
    // expired deadline in AboutToWait.
    event_loop.set_control_flow(winit::event_loop::ControlFlow::Wait);
}

#[cfg(feature = "gui")]
struct GuiApp<F> {
    session_id: u64,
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
    current_ime_cursor: Option<(u16, u16)>,
    grid_size: (u16, u16),
    modifiers: winit::keyboard::ModifiersState,
    last_mouse_cell: (u16, u16),
    pressed_button: Option<crossterm::event::MouseButton>,
    scroll_accum_y: f64,
    scroll_accum_x: f64,
    preedit: renderer::ImePreedit,
    last_ime_rect: Option<renderer::PixelRect>,
    last_window_theme: Option<winit::window::Theme>,
    focused: bool,
    cursor_inside: bool,
    last_cursor_kind: GuiCursorKind,
    saved_geometry: Option<SavedWindowGeometry>,
    exiting: bool,
    pending_destroy_window_id: Option<winit::window::WindowId>,
    pending_destroy_deadline: Option<std::time::Instant>,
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

    fn start_window_teardown(&mut self, window: Arc<winit::window::Window>) {
        let window_id = window.id();
        window.set_visible(false);
        drop(window);
        // On Windows, `winit::window::Window::drop` posts `DESTROY_MSG_ID` asynchronously;
        // retain the WindowId so `about_to_wait` does not exit before `WindowEvent::Destroyed`.
        self.pending_destroy_window_id = Some(window_id);
        self.pending_destroy_deadline =
            Some(std::time::Instant::now() + std::time::Duration::from_millis(500));
    }

    fn begin_exit(&mut self, event_loop: &winit::event_loop::ActiveEventLoop, reason: GuiExit) {
        if self.exit_reason.is_none() {
            self.exit_reason = Some(reason);
        }
        self.exiting = true;
        self.surface = None;
        self._context = None;
        if let Some(window) = self.window.take() {
            self.start_window_teardown(window);
        } else if self.pending_destroy_window_id.is_none() {
            event_loop.exit();
        }
    }

    fn render_now(&mut self) {
        if let Some(PendingGuiFrame {
            frame,
            colors,
            ime_cursor,
        }) = self.sink.take_latest_frame()
        {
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
            self.current_ime_cursor = ime_cursor;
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
            renderer.render(
                frame,
                self.current_ime_cursor,
                &self.preedit,
                size.width,
                size.height,
                &mut buffer,
            )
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
impl<F> winit::application::ApplicationHandler<GuiWakeEvent> for GuiApp<F>
where
    F: FnOnce(GuiWorkerBootstrap) -> std::thread::JoinHandle<()>,
{
    fn resumed(&mut self, event_loop: &winit::event_loop::ActiveEventLoop) {
        if self.window.is_some() || self.exiting {
            return;
        }
        event_loop.set_control_flow(winit::event_loop::ControlFlow::Wait);
        let (default_w, default_h) = self.gui_config.effective_window_size();
        let (win_w, win_h) = self
            .saved_geometry
            .map_or((default_w, default_h), |g| (g.width, g.height));
        let mut attrs = winit::window::Window::default_attributes()
            .with_title(self.default_title.clone())
            .with_inner_size(winit::dpi::LogicalSize::new(win_w, win_h))
            .with_min_inner_size(winit::dpi::LogicalSize::new(320u32, 200u32));
        if let Some((x, y)) = self
            .saved_geometry
            .and_then(|g| g.x.zip(g.y))
            .filter(|&(x, y)| position_on_available_monitor(event_loop, x, y))
        {
            attrs = attrs.with_position(winit::dpi::PhysicalPosition::new(x, y));
        }
        if let Some(icon) = load_window_icon() {
            #[cfg(windows)]
            {
                use winit::platform::windows::WindowAttributesExtWindows as _;
                attrs = attrs.with_taskbar_icon(Some(icon.clone()));
            }
            attrs = attrs.with_window_icon(Some(icon));
        }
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
                self.exiting = true;
                self.start_window_teardown(window);
                return;
            }
        };
        let surface = match softbuffer::Surface::new(&context, window.clone()) {
            Ok(surface) => surface,
            Err(err) => {
                drop(context);
                self.exit_reason = Some(GuiExit::InitFailed(format!(
                    "{}: {err}",
                    crate::i18n::tr("failed to create GUI drawing surface")
                )));
                self.exiting = true;
                self.start_window_teardown(window);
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

    fn about_to_wait(&mut self, event_loop: &winit::event_loop::ActiveEventLoop) {
        if !self.exiting || self.window.is_some() {
            return;
        }
        match about_to_wait_exit_action(
            self.pending_destroy_window_id.is_some(),
            self.pending_destroy_deadline,
            std::time::Instant::now(),
        ) {
            AboutToWaitExitAction::ExitNow => {
                self.pending_destroy_window_id = None;
                self.pending_destroy_deadline = None;
                event_loop.set_control_flow(winit::event_loop::ControlFlow::Wait);
                event_loop.exit();
            }
            AboutToWaitExitAction::WaitUntil(deadline) => {
                event_loop.set_control_flow(winit::event_loop::ControlFlow::WaitUntil(deadline));
            }
        }
    }

    fn user_event(&mut self, event_loop: &winit::event_loop::ActiveEventLoop, event: GuiWakeEvent) {
        if self.exiting || !wake_belongs_to_session(self.session_id, &event) {
            return;
        }
        match event.kind {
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
            GuiWake::Cursor => {
                if let (Some(window), Some(kind)) =
                    (self.window.as_ref(), self.sink.take_latest_cursor())
                {
                    if kind != self.last_cursor_kind {
                        self.last_cursor_kind = kind;
                        window.set_cursor(kind.to_winit());
                    }
                }
            }
            GuiWake::Bell => {
                if !self.focused {
                    if let Some(window) = self.window.as_ref() {
                        window.request_user_attention(Some(
                            winit::window::UserAttentionType::Informational,
                        ));
                    }
                }
            }
            GuiWake::SwitchToTui => {
                self.begin_exit(event_loop, GuiExit::SwitchToTui);
            }
            GuiWake::WorkerExited(error) => {
                let reason = match error {
                    Some(msg) => GuiExit::WorkerError(msg),
                    None => GuiExit::Detached,
                };
                self.begin_exit(event_loop, reason);
            }
        }
    }

    fn window_event(
        &mut self,
        event_loop: &winit::event_loop::ActiveEventLoop,
        window_id: winit::window::WindowId,
        event: winit::event::WindowEvent,
    ) {
        use crossterm::event::{MouseEvent, MouseEventKind};
        use winit::event::{ElementState, Ime, MouseScrollDelta, WindowEvent};

        match event {
            WindowEvent::CloseRequested => {
                let _ = self
                    .input_tx
                    .send(super::events::ClientLoopEvent::GuiClosed);
                self.begin_exit(event_loop, GuiExit::Detached);
            }
            WindowEvent::Destroyed => {
                if self.pending_destroy_window_id == Some(window_id) {
                    self.pending_destroy_window_id = None;
                    self.pending_destroy_deadline = None;
                }
                if self.exiting && self.window.is_none() && self.pending_destroy_window_id.is_none()
                {
                    event_loop.set_control_flow(winit::event_loop::ControlFlow::Wait);
                    event_loop.exit();
                }
            }
            WindowEvent::Resized(phys) => {
                if let Some(renderer) = self.renderer.as_mut() {
                    renderer.mark_full_repaint();
                }
                if let Some(window) = self.window.as_ref() {
                    let minimized = window.is_minimized().unwrap_or(false);
                    if !minimized && !window.is_maximized() && phys.width > 0 && phys.height > 0 {
                        let logical: winit::dpi::LogicalSize<u32> =
                            phys.to_logical(window.scale_factor());
                        if let Some(valid) = sanitize_window_size(logical.width, logical.height) {
                            let existing = self.saved_geometry.unwrap_or(SavedWindowGeometry {
                                width: valid.0,
                                height: valid.1,
                                x: None,
                                y: None,
                            });
                            self.saved_geometry = Some(SavedWindowGeometry {
                                width: valid.0,
                                height: valid.1,
                                x: existing.x,
                                y: existing.y,
                            });
                        }
                    }
                }
                self.emit_resize_if_changed(phys.width, phys.height);
                if let Some(window) = self.window.as_ref() {
                    window.request_redraw();
                }
            }
            WindowEvent::Moved(pos) => {
                if let Some(window) = self.window.as_ref() {
                    let minimized = window.is_minimized().unwrap_or(false);
                    if !minimized
                        && !window.is_maximized()
                        && (-16384..=16384).contains(&pos.x)
                        && (-16384..=16384).contains(&pos.y)
                    {
                        let (fallback_w, fallback_h) = self.gui_config.effective_window_size();
                        let existing = self.saved_geometry.unwrap_or(SavedWindowGeometry {
                            width: fallback_w,
                            height: fallback_h,
                            x: None,
                            y: None,
                        });
                        self.saved_geometry = Some(SavedWindowGeometry {
                            width: existing.width,
                            height: existing.height,
                            x: Some(pos.x),
                            y: Some(pos.y),
                        });
                    }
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
                self.focused = focused;
                self.send_raw(if focused {
                    crate::raw_input::RawInputEvent::OuterFocusGained
                } else {
                    crate::raw_input::RawInputEvent::OuterFocusLost
                });
            }
            WindowEvent::CursorEntered { .. } => {
                self.cursor_inside = true;
            }
            WindowEvent::CursorLeft { .. } => {
                self.cursor_inside = false;
            }
            WindowEvent::ModifiersChanged(modifiers) => {
                let prev_ctrl = self.modifiers.control_key();
                self.modifiers = modifiers.state();
                if self.cursor_inside
                    && self.pressed_button.is_none()
                    && self.modifiers.control_key() != prev_ctrl
                {
                    let (column, row) = self.last_mouse_cell;
                    self.send_raw(crate::raw_input::RawInputEvent::Mouse(MouseEvent {
                        kind: MouseEventKind::Moved,
                        column,
                        row,
                        modifiers: input::winit_modifiers_to_crossterm(self.modifiers),
                    }));
                }
            }
            WindowEvent::DroppedFile(path) => {
                if let Some(text) = input::format_dropped_path(&path) {
                    self.send_raw(crate::raw_input::RawInputEvent::Paste(text));
                }
            }
            WindowEvent::Ime(ime) => match ime {
                Ime::Enabled | Ime::Disabled => {
                    // A restarted IME context no longer knows the previous
                    // candidate rectangle, even if the terminal cursor is idle.
                    self.last_ime_rect = None;
                    self.preedit = renderer::ImePreedit::default();
                    if let Some(window) = self.window.as_ref() {
                        window.request_redraw();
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
                            let text = crate::platform::read_clipboard_text().unwrap_or_default();
                            // Sending an empty Paste when no text is on the clipboard lets the
                            // worker bridge clipboard images to remote endpoints.
                            self.send_raw(crate::raw_input::RawInputEvent::Paste(text));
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

#[cfg(feature = "gui")]
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct SavedWindowGeometry {
    width: u32,
    height: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    x: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    y: Option<i32>,
}

#[cfg(feature = "gui")]
fn sanitize_window_size(width: u32, height: u32) -> Option<(u32, u32)> {
    ((320..=7680).contains(&width) && (200..=4320).contains(&height)).then_some((width, height))
}

#[cfg(feature = "gui")]
fn sanitize_window_geometry(geom: SavedWindowGeometry) -> Option<SavedWindowGeometry> {
    let (width, height) = sanitize_window_size(geom.width, geom.height)?;
    let (x, y) = match (geom.x, geom.y) {
        (Some(x), Some(y)) if (-16384..=16384).contains(&x) && (-16384..=16384).contains(&y) => {
            (Some(x), Some(y))
        }
        _ => (None, None),
    };
    Some(SavedWindowGeometry {
        width,
        height,
        x,
        y,
    })
}

#[cfg(feature = "gui")]
fn window_geometry_path() -> std::path::PathBuf {
    crate::config::state_dir().join("gui-window.json")
}

#[cfg(feature = "gui")]
fn load_saved_window_geometry() -> Option<SavedWindowGeometry> {
    let bytes = std::fs::read(window_geometry_path()).ok()?;
    let parsed: SavedWindowGeometry = serde_json::from_slice(&bytes).ok()?;
    sanitize_window_geometry(parsed)
}

#[cfg(feature = "gui")]
fn save_window_geometry(geom: SavedWindowGeometry) {
    let Some(geom) = sanitize_window_geometry(geom) else {
        return;
    };
    let path = window_geometry_path();
    if let Some(parent) = path.parent() {
        if let Err(err) = std::fs::create_dir_all(parent) {
            tracing::warn!(%err, "failed to create state dir for GUI window geometry");
            return;
        }
    }
    if let Ok(json) = serde_json::to_vec(&geom) {
        if let Err(err) = std::fs::write(&path, json) {
            tracing::warn!(%err, "failed to persist GUI window geometry");
        }
    }
}

#[cfg(feature = "gui")]
fn position_on_available_monitor(
    event_loop: &winit::event_loop::ActiveEventLoop,
    x: i32,
    y: i32,
) -> bool {
    event_loop.available_monitors().any(|monitor| {
        let pos = monitor.position();
        let size = monitor.size();
        let right = pos.x.saturating_add(size.width as i32);
        let bottom = pos.y.saturating_add(size.height as i32);
        x >= pos.x.saturating_sub(64)
            && x < right.saturating_sub(64)
            && y >= pos.y.saturating_sub(32)
            && y < bottom.saturating_sub(64)
    })
}

#[cfg(feature = "gui")]
fn downscale_rgba_box(src: &[u8], src_w: u32, src_h: u32, dst_w: u32, dst_h: u32) -> Vec<u8> {
    let mut dst = vec![0u8; (dst_w as usize) * (dst_h as usize) * 4];
    for dy in 0..dst_h {
        let sy0 = (u64::from(dy) * u64::from(src_h) / u64::from(dst_h)) as u32;
        let sy1 = ((u64::from(dy + 1) * u64::from(src_h) / u64::from(dst_h)) as u32)
            .max(sy0 + 1)
            .min(src_h);
        for dx in 0..dst_w {
            let sx0 = (u64::from(dx) * u64::from(src_w) / u64::from(dst_w)) as u32;
            let sx1 = ((u64::from(dx + 1) * u64::from(src_w) / u64::from(dst_w)) as u32)
                .max(sx0 + 1)
                .min(src_w);
            let mut acc = [0u64; 4];
            let mut count = 0u64;
            for sy in sy0..sy1 {
                let row_off = (sy as usize) * (src_w as usize) * 4;
                for sx in sx0..sx1 {
                    let idx = row_off + (sx as usize) * 4;
                    if let Some(px) = src.get(idx..idx + 4) {
                        for c in 0..4 {
                            acc[c] += u64::from(px[c]);
                        }
                        count += 1;
                    }
                }
            }
            let out_idx = ((dy as usize) * (dst_w as usize) + (dx as usize)) * 4;
            for (c, &sum) in acc.iter().enumerate() {
                dst[out_idx + c] = sum.checked_div(count).unwrap_or(0) as u8;
            }
        }
    }
    dst
}

#[cfg(feature = "gui")]
fn load_window_icon() -> Option<winit::window::Icon> {
    const LOGO_PNG: &[u8] = include_bytes!("../../../assets/logo.png");
    let mut decoder = png::Decoder::new(std::io::Cursor::new(LOGO_PNG));
    decoder.set_transformations(
        png::Transformations::EXPAND | png::Transformations::STRIP_16 | png::Transformations::ALPHA,
    );
    let mut reader = decoder.read_info().ok()?;
    let mut raw = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut raw).ok()?;
    let bytes = &raw[..info.buffer_size()];
    let rgba: Vec<u8> = match info.color_type {
        png::ColorType::Rgba => bytes.to_vec(),
        png::ColorType::Rgb => bytes
            .chunks_exact(3)
            .flat_map(|rgb| [rgb[0], rgb[1], rgb[2], 255])
            .collect(),
        png::ColorType::GrayscaleAlpha => bytes
            .chunks_exact(2)
            .flat_map(|ga| [ga[0], ga[0], ga[0], ga[1]])
            .collect(),
        png::ColorType::Grayscale => bytes.iter().flat_map(|&g| [g, g, g, 255]).collect(),
        png::ColorType::Indexed => return None,
    };
    let (w, h, pixels) = if info.width > 64 || info.height > 64 {
        (
            64,
            64,
            downscale_rgba_box(&rgba, info.width, info.height, 64, 64),
        )
    } else {
        (info.width, info.height, rgba)
    };
    winit::window::Icon::from_rgba(pixels, w, h).ok()
}

#[cfg(all(test, feature = "gui"))]
mod tests {
    use super::*;

    #[test]
    fn embedded_window_icon_decodes_cleanly() {
        assert!(load_window_icon().is_some());
    }

    #[test]
    fn saved_window_geometry_sanitizes_bounds() {
        assert_eq!(
            sanitize_window_geometry(SavedWindowGeometry {
                width: 1280,
                height: 800,
                x: Some(100),
                y: Some(200),
            }),
            Some(SavedWindowGeometry {
                width: 1280,
                height: 800,
                x: Some(100),
                y: Some(200),
            })
        );
        assert_eq!(
            sanitize_window_geometry(SavedWindowGeometry {
                width: 0,
                height: 0,
                x: Some(-32000),
                y: Some(-32000),
            }),
            None
        );
        assert_eq!(
            sanitize_window_geometry(SavedWindowGeometry {
                width: 1000,
                height: 700,
                x: Some(-32000),
                y: Some(100),
            }),
            Some(SavedWindowGeometry {
                width: 1000,
                height: 700,
                x: None,
                y: None,
            })
        );
    }

    #[test]
    fn stale_session_wake_events_are_ignored() {
        let stale_switch = GuiWakeEvent {
            session_id: 1,
            kind: GuiWake::SwitchToTui,
        };
        let stale_exit = GuiWakeEvent {
            session_id: 1,
            kind: GuiWake::WorkerExited(None),
        };
        let current_switch = GuiWakeEvent {
            session_id: 2,
            kind: GuiWake::SwitchToTui,
        };
        assert!(!wake_belongs_to_session(2, &stale_switch));
        assert!(!wake_belongs_to_session(2, &stale_exit));
        assert!(wake_belongs_to_session(2, &current_switch));
    }

    #[test]
    fn about_to_wait_waits_for_pending_window_destroy_before_exiting() {
        let now = std::time::Instant::now();
        let deadline = now + std::time::Duration::from_millis(500);

        // Immediately after init failure drops the window, `about_to_wait` must wait
        // rather than exiting before `DESTROY_MSG_ID` / `WindowEvent::Destroyed` arrives.
        assert_eq!(
            about_to_wait_exit_action(true, Some(deadline), now),
            AboutToWaitExitAction::WaitUntil(deadline)
        );
        // Once `WindowEvent::Destroyed` clears `pending_destroy_window_id`, exit immediately.
        assert_eq!(
            about_to_wait_exit_action(false, None, now),
            AboutToWaitExitAction::ExitNow
        );
        // Safety cap exits if a platform compositor never delivers `Destroyed`.
        assert_eq!(
            about_to_wait_exit_action(
                true,
                Some(deadline),
                deadline + std::time::Duration::from_millis(1)
            ),
            AboutToWaitExitAction::ExitNow
        );
    }

    #[cfg(windows)]
    #[test]
    fn windows_init_failure_destroys_hwnd_and_reused_event_loop_stays_idle() {
        use winit::application::ApplicationHandler;
        use winit::event::WindowEvent;
        use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
        use winit::platform::run_on_demand::EventLoopExtRunOnDemand as _;
        use winit::platform::windows::EventLoopBuilderExtWindows as _;
        use winit::raw_window_handle::{HasWindowHandle as _, RawWindowHandle};

        if crate::platform::probe_graphical_environment().is_err() {
            return;
        }

        // winit permits only one EventLoop per process, so exercise both init-failure HWND
        // teardown (Round 1) and reused-EventLoop idle ControlFlow reset (Round 2) in sequence.
        let mut event_loop = EventLoop::<GuiWakeEvent>::with_user_event()
            .with_any_thread(true)
            .build()
            .expect("build Windows winit EventLoop on test thread");
        let proxy = event_loop.create_proxy();

        // Round 1: simulate softbuffer failure after window creation; enter WaitUntil(deadline)
        // during teardown and exit on Destroyed without resetting control flow in the handler so
        // Round 2 directly verifies prepare_event_loop_for_session.
        struct InitFailProbe {
            exiting: bool,
            created_hwnd: Option<isize>,
            entered_wait_until: bool,
            pending_destroy_window_id: Option<winit::window::WindowId>,
            pending_destroy_deadline: Option<std::time::Instant>,
            destroyed_seen: bool,
            exit_reason: Option<GuiExit>,
        }

        impl ApplicationHandler<GuiWakeEvent> for InitFailProbe {
            fn resumed(&mut self, event_loop: &ActiveEventLoop) {
                if self.exiting {
                    return;
                }
                let attrs = winit::window::Window::default_attributes()
                    .with_title("herdr-init-fail-test")
                    .with_visible(false)
                    .with_inner_size(winit::dpi::LogicalSize::new(320u32, 200u32));
                let window = Arc::new(event_loop.create_window(attrs).expect("create window"));
                if let Ok(handle) = window.window_handle() {
                    if let RawWindowHandle::Win32(win32) = handle.as_raw() {
                        self.created_hwnd = Some(win32.hwnd.get());
                    }
                }
                let window_id = window.id();
                window.set_visible(false);
                drop(window);
                self.exit_reason = Some(GuiExit::InitFailed("simulated surface failure".into()));
                self.exiting = true;
                self.pending_destroy_window_id = Some(window_id);
                self.pending_destroy_deadline =
                    Some(std::time::Instant::now() + std::time::Duration::from_millis(20));
            }

            fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
                if !self.exiting {
                    return;
                }
                match about_to_wait_exit_action(
                    self.pending_destroy_window_id.is_some(),
                    self.pending_destroy_deadline,
                    std::time::Instant::now(),
                ) {
                    AboutToWaitExitAction::ExitNow => {
                        self.pending_destroy_window_id = None;
                        self.pending_destroy_deadline = None;
                        event_loop.exit();
                    }
                    AboutToWaitExitAction::WaitUntil(deadline) => {
                        self.entered_wait_until = true;
                        event_loop.set_control_flow(ControlFlow::WaitUntil(deadline));
                    }
                }
            }

            fn window_event(
                &mut self,
                event_loop: &ActiveEventLoop,
                window_id: winit::window::WindowId,
                event: WindowEvent,
            ) {
                if matches!(event, WindowEvent::Destroyed) {
                    if self.pending_destroy_window_id == Some(window_id) {
                        self.destroyed_seen = true;
                        self.pending_destroy_window_id = None;
                        self.pending_destroy_deadline = None;
                    }
                    if self.exiting && self.pending_destroy_window_id.is_none() {
                        event_loop.exit();
                    }
                }
            }
        }

        let mut probe = InitFailProbe {
            exiting: false,
            created_hwnd: None,
            entered_wait_until: false,
            pending_destroy_window_id: None,
            pending_destroy_deadline: None,
            destroyed_seen: false,
            exit_reason: None,
        };
        prepare_event_loop_for_session(&event_loop);
        event_loop
            .run_app_on_demand(&mut probe)
            .expect("run_app_on_demand should exit cleanly");

        let hwnd = probe.created_hwnd.expect("should capture Win32 HWND");
        assert!(
            probe.entered_wait_until,
            "round 1 must enter the WaitUntil teardown branch to exercise control-flow reset"
        );
        assert!(
            probe.destroyed_seen,
            "WindowEvent::Destroyed must arrive before returning from init failure"
        );
        assert!(matches!(probe.exit_reason, Some(GuiExit::InitFailed(_))));
        let still_alive = unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::IsWindow(hwnd as *mut std::ffi::c_void)
        };
        assert_eq!(
            still_alive, 0,
            "Win32 HWND must already be destroyed when run_app_on_demand returns to TUI"
        );

        // Ensure Round 1's WaitUntil deadline has definitely expired before starting Round 2.
        std::thread::sleep(std::time::Duration::from_millis(30));

        // Round 2: sit idle for 150ms with no input and verify prepare_event_loop_for_session
        // prevents AboutToWait from busy-spinning on Round 1's expired WaitUntil deadline.
        struct Round2IdleProbe {
            window: Option<Arc<winit::window::Window>>,
            about_to_wait_calls: usize,
            woken: bool,
        }

        impl ApplicationHandler<GuiWakeEvent> for Round2IdleProbe {
            fn resumed(&mut self, event_loop: &ActiveEventLoop) {
                if self.window.is_some() {
                    return;
                }
                let attrs = winit::window::Window::default_attributes()
                    .with_title("herdr-reuse-round2")
                    .with_visible(false)
                    .with_inner_size(winit::dpi::LogicalSize::new(320u32, 200u32));
                self.window = Some(Arc::new(
                    event_loop
                        .create_window(attrs)
                        .expect("create round2 window"),
                ));
            }

            fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
                self.about_to_wait_calls += 1;
            }

            fn user_event(&mut self, event_loop: &ActiveEventLoop, _event: GuiWakeEvent) {
                self.woken = true;
                self.window = None;
                event_loop.set_control_flow(ControlFlow::Wait);
                event_loop.exit();
            }

            fn window_event(
                &mut self,
                _event_loop: &ActiveEventLoop,
                _window_id: winit::window::WindowId,
                _event: WindowEvent,
            ) {
            }
        }

        let wake_thread = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(150));
            let _ = proxy.send_event(GuiWakeEvent {
                session_id: 2,
                kind: GuiWake::SwitchToTui,
            });
        });

        let mut round2 = Round2IdleProbe {
            window: None,
            about_to_wait_calls: 0,
            woken: false,
        };
        prepare_event_loop_for_session(&event_loop);
        event_loop
            .run_app_on_demand(&mut round2)
            .expect("round 2 exits cleanly");
        wake_thread.join().expect("wake thread joins");

        assert!(round2.woken, "round 2 should exit on scheduled wake event");
        assert!(
            round2.about_to_wait_calls <= 20,
            "reused EventLoop spun {} times in 150ms idle (round1 WaitUntil={})",
            round2.about_to_wait_calls,
            probe.entered_wait_until
        );
    }
}
