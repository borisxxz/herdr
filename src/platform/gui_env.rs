//! Graphical environment detection and optional host-console hiding for GUI mode.

use std::ffi::OsStr;

/// Environment variable that disables GUI mode (useful for headless testing and automation).
pub const DISABLE_GUI_ENV_VAR: &str = "HERDR_DISABLE_GUI";

/// Reason why native GUI mode cannot be activated in the current environment.
// Platform-specific variants are only constructed on their respective target OSes.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraphicalEnvUnavailable {
    NotCompiled,
    DisabledByEnv,
    SshSession,
    NoInteractiveDesktop,
    NoDisplayServer,
    UnsupportedPlatform,
}

impl GraphicalEnvUnavailable {
    /// Localized diagnostic description suitable for stderr output and in-app notices.
    pub fn message(self) -> &'static str {
        match self {
            Self::NotCompiled => crate::i18n::tr("gui mode is not included in this build"),
            Self::DisabledByEnv => crate::i18n::tr("gui mode is disabled by HERDR_DISABLE_GUI"),
            Self::SshSession => crate::i18n::tr(
                "gui mode is unavailable over an SSH session without a local desktop",
            ),
            Self::NoInteractiveDesktop => {
                crate::i18n::tr("gui mode requires an interactive desktop session")
            }
            Self::NoDisplayServer => crate::i18n::tr(
                "gui mode requires a graphical display (DISPLAY or WAYLAND_DISPLAY is not set)",
            ),
            Self::UnsupportedPlatform => {
                crate::i18n::tr("gui mode is not supported on this platform")
            }
        }
    }
}

fn env_is_truthy(value: Option<&OsStr>) -> bool {
    let Some(raw) = value.and_then(OsStr::to_str) else {
        return false;
    };
    matches!(
        raw.trim().to_ascii_lowercase().as_str(),
        "1" | "true" | "yes" | "on"
    )
}

fn env_is_non_empty(value: Option<&OsStr>) -> bool {
    value.is_some_and(|raw| !raw.is_empty())
}

#[cfg(any(windows, target_os = "macos", test))]
fn ssh_session_from_env(
    ssh_connection: Option<&OsStr>,
    ssh_client: Option<&OsStr>,
    ssh_tty: Option<&OsStr>,
) -> bool {
    env_is_non_empty(ssh_connection) || env_is_non_empty(ssh_client) || env_is_non_empty(ssh_tty)
}

/// Checks whether the current process can attempt to open a native GUI window.
///
/// This is a fast, side-effect-free preflight before touching server state or
/// tearing down an active TUI session. Actual window/surface creation remains
/// the final authoritative check.
pub fn probe_graphical_environment() -> Result<(), GraphicalEnvUnavailable> {
    if !cfg!(feature = "gui") {
        return Err(GraphicalEnvUnavailable::NotCompiled);
    }
    if env_is_truthy(std::env::var_os(DISABLE_GUI_ENV_VAR).as_deref()) {
        return Err(GraphicalEnvUnavailable::DisabledByEnv);
    }
    probe_platform_graphical_environment()
}

#[cfg(windows)]
fn probe_platform_graphical_environment() -> Result<(), GraphicalEnvUnavailable> {
    if ssh_session_from_env(
        std::env::var_os("SSH_CONNECTION").as_deref(),
        std::env::var_os("SSH_CLIENT").as_deref(),
        std::env::var_os("SSH_TTY").as_deref(),
    ) {
        return Err(GraphicalEnvUnavailable::SshSession);
    }
    if !windows_has_interactive_desktop() {
        return Err(GraphicalEnvUnavailable::NoInteractiveDesktop);
    }
    Ok(())
}

#[cfg(windows)]
fn windows_has_interactive_desktop() -> bool {
    use std::ffi::c_void;
    use std::mem::{size_of, zeroed};
    use windows_sys::Win32::System::StationsAndDesktops::{
        GetProcessWindowStation, GetThreadDesktop, GetUserObjectInformationW, UOI_FLAGS,
        USEROBJECTFLAGS,
    };
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;

    const WSF_VISIBLE: u32 = 0x0001;

    // SAFETY: Win32 station/desktop handles are queried read-only for the current process/thread.
    unsafe {
        let station = GetProcessWindowStation();
        if station.is_null() {
            return false;
        }
        let mut flags: USEROBJECTFLAGS = zeroed();
        let mut needed: u32 = 0;
        let ok = GetUserObjectInformationW(
            station,
            UOI_FLAGS,
            (&mut flags as *mut USEROBJECTFLAGS).cast::<c_void>(),
            size_of::<USEROBJECTFLAGS>() as u32,
            &mut needed,
        );
        if ok == 0 || (flags.dwFlags & WSF_VISIBLE) == 0 {
            return false;
        }
        let desktop = GetThreadDesktop(GetCurrentThreadId());
        !desktop.is_null()
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
fn probe_platform_graphical_environment() -> Result<(), GraphicalEnvUnavailable> {
    let has_wayland = env_is_non_empty(std::env::var_os("WAYLAND_DISPLAY").as_deref());
    let has_x11 = env_is_non_empty(std::env::var_os("DISPLAY").as_deref());
    if !has_wayland && !has_x11 {
        return Err(GraphicalEnvUnavailable::NoDisplayServer);
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn probe_platform_graphical_environment() -> Result<(), GraphicalEnvUnavailable> {
    if ssh_session_from_env(
        std::env::var_os("SSH_CONNECTION").as_deref(),
        std::env::var_os("SSH_CLIENT").as_deref(),
        std::env::var_os("SSH_TTY").as_deref(),
    ) {
        return Err(GraphicalEnvUnavailable::SshSession);
    }
    Ok(())
}

#[cfg(not(any(windows, unix)))]
fn probe_platform_graphical_environment() -> Result<(), GraphicalEnvUnavailable> {
    Err(GraphicalEnvUnavailable::UnsupportedPlatform)
}

/// Restores an exclusive Windows console window hidden while GUI mode is open.
#[cfg(feature = "gui")]
#[derive(Debug, Default)]
pub struct OwnedConsoleGuard {
    #[cfg(windows)]
    hidden_hwnd: Option<isize>,
}

#[cfg(feature = "gui")]
impl OwnedConsoleGuard {
    /// Reveals the console window early (for example before switching back to TUI).
    pub fn restore(&mut self) {
        #[cfg(windows)]
        if let Some(hwnd) = self.hidden_hwnd.take() {
            use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_SHOW};
            // SAFETY: `hwnd` was obtained from `GetConsoleWindow()` for this process.
            unsafe {
                ShowWindow(hwnd as windows_sys::Win32::Foundation::HWND, SW_SHOW);
            }
        }
    }
}

#[cfg(feature = "gui")]
impl Drop for OwnedConsoleGuard {
    fn drop(&mut self) {
        self.restore();
    }
}

/// Hides the Windows console window only when `herdr` is the sole process attached to it
/// (e.g., launched via shortcut or Explorer double-click), leaving shared parent terminals alone.
#[cfg(feature = "gui")]
pub fn hide_exclusive_console_for_gui() -> OwnedConsoleGuard {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Console::{GetConsoleProcessList, GetConsoleWindow};
        use windows_sys::Win32::UI::WindowsAndMessaging::{IsWindowVisible, ShowWindow, SW_HIDE};

        // SAFETY: Read-only Win32 console queries and visibility toggle for our exclusive console.
        unsafe {
            let hwnd = GetConsoleWindow();
            if hwnd.is_null() || IsWindowVisible(hwnd) == 0 {
                return OwnedConsoleGuard::default();
            }
            let mut pids = [0u32; 2];
            let count = GetConsoleProcessList(pids.as_mut_ptr(), pids.len() as u32);
            if count == 1 {
                ShowWindow(hwnd, SW_HIDE);
                return OwnedConsoleGuard {
                    hidden_hwnd: Some(hwnd as isize),
                };
            }
        }
    }
    OwnedConsoleGuard::default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_is_truthy_accepts_standard_boolean_spellings() {
        for raw in ["1", "true", "TRUE", " yes ", "On"] {
            assert!(env_is_truthy(Some(OsStr::new(raw))), "{raw:?}");
        }
        for raw in ["", "0", "false", "no", "off", "maybe"] {
            assert!(!env_is_truthy(Some(OsStr::new(raw))), "{raw:?}");
        }
        assert!(!env_is_truthy(None));
    }

    #[test]
    fn ssh_session_detection_checks_standard_env_vars() {
        assert!(!ssh_session_from_env(None, None, None));
        assert!(!ssh_session_from_env(Some(OsStr::new("")), None, None));
        assert!(ssh_session_from_env(
            Some(OsStr::new("10.0.0.1 1234 10.0.0.2 22")),
            None,
            None
        ));
        assert!(ssh_session_from_env(
            None,
            Some(OsStr::new("10.0.0.1 1234 22")),
            None
        ));
        assert!(ssh_session_from_env(
            None,
            None,
            Some(OsStr::new("/dev/pts/1"))
        ));
    }
}
