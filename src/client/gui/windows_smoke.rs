//! Exercise the Windows surface and our IME event handlers without focusing
//! a window, touching the system keyboard/clipboard, or starting a terminal.
use super::*;
use crate::client::events::ClientLoopEvent;
use crate::raw_input::RawInputEvent;
use winit::application::ApplicationHandler;
use winit::event::{Ime, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::platform::run_on_demand::EventLoopExtRunOnDemand as _;
use winit::platform::windows::EventLoopBuilderExtWindows as _;
use winit::raw_window_handle::{HasWindowHandle as _, RawWindowHandle};
use winit::window::{Window, WindowId};

type TestApp = GuiApp<fn(GuiWorkerBootstrap) -> std::thread::JoinHandle<()>>;

struct Probe {
    session: u64,
    app: Option<TestApp>,
    hwnd: Option<isize>,
    destroyed: bool,
}

impl ApplicationHandler<GuiWakeEvent> for Probe {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.app.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("hmux IME regression check")
            .with_visible(false)
            .with_active(false)
            .with_inner_size(winit::dpi::PhysicalSize::new(360u32, 220u32));
        let window = Arc::new(event_loop.create_window(attrs).unwrap());
        assert_eq!(window.is_visible(), Some(false));
        let id = window.id();
        let size = window.inner_size();
        let RawWindowHandle::Win32(handle) = window.window_handle().unwrap().as_raw() else {
            panic!("expected a Win32 window");
        };
        self.hwnd = Some(handle.hwnd.get());
        let context = softbuffer::Context::new(window.clone()).unwrap();
        let surface = softbuffer::Surface::new(&context, window.clone()).unwrap();
        window.set_ime_allowed(true);
        window.set_ime_purpose(winit::window::ImePurpose::Terminal);
        let config = crate::config::GuiConfig::default();
        let renderer = renderer::GridRenderer::new(&config, window.scale_factor(), true);
        let (cw, ch) = renderer.cell_size();
        let cols = (size.width / cw) as u16;
        let rows = (size.height / ch) as u16;
        let buf = ratatui::buffer::Buffer::empty(ratatui::layout::Rect::new(0, 0, cols, rows));
        let frame = FrameData::from_ratatui_buffer_with_hyperlinks(&buf, None, &[]);
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let mut app: TestApp = GuiApp {
            session_id: self.session,
            gui_config: config,
            default_title: String::new(),
            sink: GuiSink::new(|_| {}),
            input_tx: tx,
            pending_bootstrap: None,
            should_quit: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            worker: None,
            console_guard: None,
            window: Some(window),
            _context: Some(context),
            surface: Some(surface),
            surface_size: (0, 0),
            renderer: Some(renderer),
            current_frame: Some(frame),
            current_ime_cursor: Some((cols - 1, rows - 1)),
            grid_size: (cols, rows),
            modifiers: winit::keyboard::ModifiersState::empty(),
            last_mouse_cell: (0, 0),
            pressed_button: None,
            scroll_accum_y: 0.0,
            scroll_accum_x: 0.0,
            preedit: renderer::ImePreedit::default(),
            last_ime_rect: None,
            last_window_theme: None,
            focused: false,
            cursor_inside: false,
            last_cursor_kind: GuiCursorKind::Default,
            saved_geometry: None,
            exiting: false,
            pending_destroy_window_id: None,
            pending_destroy_deadline: None,
            exit_reason: None,
        };
        for text in ["English", "拼音输入法候选框定位检查", "中英e\u{301}混排"] {
            app.window_event(event_loop, id, WindowEvent::Ime(Ime::Enabled));
            assert_eq!(app.last_ime_rect, None);
            let long = text.repeat(10);
            let end = long.len();
            app.window_event(
                event_loop,
                id,
                WindowEvent::Ime(Ime::Preedit(long, Some((end, end)))),
            );
            app.render_now();
            let rect = app.last_ime_rect.expect("IME caret reached the surface");
            assert!(rect.x >= 0 && rect.x as u32 + rect.width <= size.width);
            assert_eq!(rect.y as u32, u32::from(rows - 1) * ch);
            assert!(rect.y as u32 + rect.height <= size.height);
            assert!(rx.try_recv().is_err());
            app.window_event(event_loop, id, WindowEvent::Ime(Ime::Commit(text.into())));
            assert!(app.preedit.text.is_empty());
            let ClientLoopEvent::GuiEvents(events) = rx.try_recv().unwrap() else {
                panic!("expected a GUI event");
            };
            assert!(matches!(events.as_slice(), [RawInputEvent::Text(t)] if t.as_str() == text));
            app.window_event(event_loop, id, WindowEvent::Ime(Ime::Disabled));
            assert!(rx.try_recv().is_err());
        }
        // A stale worker must not tear down the window created by the next session.
        for session_id in [self.session - 1, self.session] {
            app.user_event(
                event_loop,
                GuiWakeEvent {
                    session_id,
                    kind: GuiWake::SwitchToTui,
                },
            );
            assert_eq!(app.window.is_none(), session_id == self.session);
        }
        self.app = Some(app);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if let Some(app) = &mut self.app {
            if app.pending_destroy_window_id == Some(id) && matches!(event, WindowEvent::Destroyed)
            {
                self.destroyed = true;
                app.window_event(event_loop, id, event);
            }
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(app) = &mut self.app {
            app.about_to_wait(event_loop);
        }
    }
}

// Winit accepts one event loop per process. Run just this test on a graphical
// host so a missing desktop is reported rather than silently counted as a pass.
#[test]
#[ignore = "requires an interactive Windows desktop and its own test process"]
fn hidden_window_ime_and_switch_to_tui() {
    let mut event_loop = EventLoop::<GuiWakeEvent>::with_user_event()
        .with_any_thread(true)
        .build()
        .unwrap();
    for session in 1..=8 {
        let mut probe = Probe {
            session,
            app: None,
            hwnd: None,
            destroyed: false,
        };
        prepare_event_loop_for_session(&event_loop);
        event_loop.run_app_on_demand(&mut probe).unwrap();
        assert!(probe.destroyed);
        assert!(matches!(
            probe.app.unwrap().exit_reason,
            Some(GuiExit::SwitchToTui)
        ));
        let hwnd = probe.hwnd.unwrap();
        assert_eq!(
            unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::IsWindow(hwnd as *mut std::ffi::c_void)
            },
            0,
            "hidden GUI window must be destroyed before returning to the terminal"
        );
    }
}
