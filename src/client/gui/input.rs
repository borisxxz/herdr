//! Input translation from `winit` window events to Herdr's platform-neutral `RawInputEvent`.

use crossterm::event::{KeyCode, KeyEventKind, KeyModifiers, MouseButton as CtMouseButton};
use winit::event::{ElementState, KeyEvent, MouseButton as WinitMouseButton};
use winit::keyboard::{Key, ModifiersState, NamedKey};

use crate::input::{TerminalKey, TextCommit};
use crate::raw_input::RawInputEvent;

/// GUI-local shortcut actions intercepted before forwarding to the shell/PTY.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum GuiShortcut {
    ZoomIn,
    ZoomOut,
    ZoomReset,
    Paste,
}

/// Formats a dropped filesystem path for pasting into a shell or prompt input.
pub(super) fn format_dropped_path(path: &std::path::Path) -> Option<String> {
    let raw = path.to_string_lossy();
    let trimmed = raw.as_ref();
    if trimmed.is_empty() {
        return None;
    }
    let needs_quote = trimmed.chars().any(|c| {
        c.is_whitespace()
            || matches!(
                c,
                '&' | '|' | ';' | '(' | ')' | '$' | '`' | '"' | '\'' | '<' | '>' | '#' | '!'
            )
    });
    if !needs_quote {
        return Some(trimmed.to_string());
    }
    #[cfg(windows)]
    {
        let escaped = trimmed.replace('"', "\\\"");
        Some(format!("\"{escaped}\""))
    }
    #[cfg(not(windows))]
    {
        let escaped = trimmed.replace('\'', "'\\''");
        Some(format!("'{escaped}'"))
    }
}

/// Converts `winit` modifier state into `crossterm::event::KeyModifiers`.
pub(super) fn winit_modifiers_to_crossterm(mods: ModifiersState) -> KeyModifiers {
    let mut out = KeyModifiers::NONE;
    if mods.shift_key() {
        out |= KeyModifiers::SHIFT;
    }
    if mods.control_key() {
        out |= KeyModifiers::CONTROL;
    }
    if mods.alt_key() {
        out |= KeyModifiers::ALT;
    }
    if mods.super_key() {
        out |= KeyModifiers::SUPER;
    }
    out
}

/// Converts physical pixel coordinates into clamped 0-based terminal `(col, row)`.
pub(super) fn px_to_cell(
    x: f64,
    y: f64,
    cell_w: u32,
    cell_h: u32,
    cols: u16,
    rows: u16,
) -> (u16, u16) {
    if cols == 0 || rows == 0 || cell_w == 0 || cell_h == 0 {
        return (0, 0);
    }
    let col = if x <= 0.0 || !x.is_finite() {
        0
    } else {
        ((x as u64) / u64::from(cell_w)).min(u64::from(cols.saturating_sub(1))) as u16
    };
    let row = if y <= 0.0 || !y.is_finite() {
        0
    } else {
        ((y as u64) / u64::from(cell_h)).min(u64::from(rows.saturating_sub(1))) as u16
    };
    (col, row)
}

/// Maps `winit` mouse buttons to `crossterm` mouse buttons.
pub(super) fn map_mouse_button(button: WinitMouseButton) -> Option<CtMouseButton> {
    match button {
        WinitMouseButton::Left => Some(CtMouseButton::Left),
        WinitMouseButton::Right => Some(CtMouseButton::Right),
        WinitMouseButton::Middle => Some(CtMouseButton::Middle),
        WinitMouseButton::Back | WinitMouseButton::Forward | WinitMouseButton::Other(_) => None,
    }
}

fn primary_shortcut_modifier(mods: ModifiersState) -> bool {
    #[cfg(target_os = "macos")]
    {
        mods.super_key() && !mods.control_key() && !mods.alt_key()
    }
    #[cfg(not(target_os = "macos"))]
    {
        mods.control_key() && !mods.super_key() && !mods.alt_key()
    }
}

/// Detects host-level GUI shortcuts (clipboard paste and font zoom).
pub(super) fn detect_shortcut(event: &KeyEvent, mods: ModifiersState) -> Option<GuiShortcut> {
    if event.state != ElementState::Pressed {
        return None;
    }
    if mods.shift_key()
        && !mods.control_key()
        && !mods.alt_key()
        && !mods.super_key()
        && matches!(event.logical_key, Key::Named(NamedKey::Insert))
    {
        return Some(GuiShortcut::Paste);
    }
    #[cfg(target_os = "macos")]
    if primary_shortcut_modifier(mods)
        && !mods.shift_key()
        && matches!(&event.logical_key, Key::Character(ch) if ch.eq_ignore_ascii_case("v"))
    {
        return Some(GuiShortcut::Paste);
    }
    if mods.control_key()
        && mods.shift_key()
        && !mods.alt_key()
        && !mods.super_key()
        && matches!(&event.logical_key, Key::Character(ch) if ch.eq_ignore_ascii_case("v"))
    {
        return Some(GuiShortcut::Paste);
    }
    if primary_shortcut_modifier(mods) {
        if let Key::Character(ch) = &event.logical_key {
            match ch.as_str() {
                "=" | "+" => return Some(GuiShortcut::ZoomIn),
                "-" | "_" if !mods.shift_key() => return Some(GuiShortcut::ZoomOut),
                "0" if !mods.shift_key() => return Some(GuiShortcut::ZoomReset),
                _ => {}
            }
        }
    }
    None
}

fn is_pure_modifier_key(named: NamedKey) -> bool {
    matches!(
        named,
        NamedKey::Shift
            | NamedKey::Control
            | NamedKey::Alt
            | NamedKey::AltGraph
            | NamedKey::Super
            | NamedKey::Meta
            | NamedKey::Hyper
            | NamedKey::Symbol
            | NamedKey::CapsLock
            | NamedKey::NumLock
            | NamedKey::ScrollLock
            | NamedKey::Fn
            | NamedKey::FnLock
            | NamedKey::Process
            | NamedKey::Compose
    )
}

fn map_named_key(named: NamedKey, shift: bool) -> Option<KeyCode> {
    Some(match named {
        NamedKey::Enter => KeyCode::Enter,
        NamedKey::Tab => {
            if shift {
                KeyCode::BackTab
            } else {
                KeyCode::Tab
            }
        }
        NamedKey::Space => KeyCode::Char(' '),
        NamedKey::Backspace => KeyCode::Backspace,
        NamedKey::Escape => KeyCode::Esc,
        NamedKey::Delete => KeyCode::Delete,
        NamedKey::Insert => KeyCode::Insert,
        NamedKey::Home => KeyCode::Home,
        NamedKey::End => KeyCode::End,
        NamedKey::PageUp => KeyCode::PageUp,
        NamedKey::PageDown => KeyCode::PageDown,
        NamedKey::ArrowUp => KeyCode::Up,
        NamedKey::ArrowDown => KeyCode::Down,
        NamedKey::ArrowLeft => KeyCode::Left,
        NamedKey::ArrowRight => KeyCode::Right,
        NamedKey::F1 => KeyCode::F(1),
        NamedKey::F2 => KeyCode::F(2),
        NamedKey::F3 => KeyCode::F(3),
        NamedKey::F4 => KeyCode::F(4),
        NamedKey::F5 => KeyCode::F(5),
        NamedKey::F6 => KeyCode::F(6),
        NamedKey::F7 => KeyCode::F(7),
        NamedKey::F8 => KeyCode::F(8),
        NamedKey::F9 => KeyCode::F(9),
        NamedKey::F10 => KeyCode::F(10),
        NamedKey::F11 => KeyCode::F(11),
        NamedKey::F12 => KeyCode::F(12),
        NamedKey::F13 => KeyCode::F(13),
        NamedKey::F14 => KeyCode::F(14),
        NamedKey::F15 => KeyCode::F(15),
        NamedKey::F16 => KeyCode::F(16),
        NamedKey::F17 => KeyCode::F(17),
        NamedKey::F18 => KeyCode::F(18),
        NamedKey::F19 => KeyCode::F(19),
        NamedKey::F20 => KeyCode::F(20),
        NamedKey::F21 => KeyCode::F(21),
        NamedKey::F22 => KeyCode::F(22),
        NamedKey::F23 => KeyCode::F(23),
        NamedKey::F24 => KeyCode::F(24),
        _ => return None,
    })
}

/// Converts a `winit` `KeyEvent` into a `RawInputEvent`.
///
/// While an IME preedit composition string is active, printable and editing keys
/// are owned by the IME and suppressed here so characters are never duplicated.
pub(super) fn map_key_event(
    event: &KeyEvent,
    mods: ModifiersState,
    ime_preedit_active: bool,
) -> Option<RawInputEvent> {
    if ime_preedit_active {
        return None;
    }
    let kind = match event.state {
        ElementState::Pressed if event.repeat => KeyEventKind::Repeat,
        ElementState::Pressed => KeyEventKind::Press,
        ElementState::Released => KeyEventKind::Release,
    };
    let ct_mods = winit_modifiers_to_crossterm(mods);
    let plain_text_mods = !mods.control_key() && !mods.alt_key() && !mods.super_key();

    match &event.logical_key {
        Key::Named(named) => {
            if is_pure_modifier_key(*named) {
                return None;
            }
            let code = map_named_key(*named, mods.shift_key())?;
            let generated =
                if *named == NamedKey::Space && plain_text_mods && kind != KeyEventKind::Release {
                    Some(" ".to_string())
                } else {
                    None
                };
            Some(RawInputEvent::Key(
                TerminalKey::new(code, ct_mods)
                    .with_kind(kind)
                    .with_generated_text(generated),
            ))
        }
        Key::Character(text) => {
            let mut chars = text.chars();
            let first = chars.next()?;
            if chars.next().is_some() {
                if plain_text_mods && kind != KeyEventKind::Release {
                    return Some(RawInputEvent::Text(TextCommit::new(text.as_str())));
                }
                return None;
            }
            // Strip SHIFT from printable ASCII letters/symbols only when appropriate;
            // keep `ct_mods` faithful and attach `generated_text` for text input paths.
            let generated = if plain_text_mods && kind != KeyEventKind::Release {
                event
                    .text
                    .as_deref()
                    .filter(|raw| !raw.is_empty() && !raw.chars().all(char::is_control))
                    .map(str::to_owned)
                    .or_else(|| (!first.is_control()).then(|| text.to_string()))
            } else {
                None
            };
            let key_char = if mods.control_key() && !mods.shift_key() {
                first.to_ascii_lowercase()
            } else {
                first
            };
            Some(RawInputEvent::Key(
                TerminalKey::new(KeyCode::Char(key_char), ct_mods)
                    .with_kind(kind)
                    .with_generated_text(generated),
            ))
        }
        Key::Dead(_) | Key::Unidentified(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn px_to_cell_clamps_negative_overflow_and_zero_sizes() {
        assert_eq!(px_to_cell(0.0, 0.0, 10, 20, 80, 24), (0, 0));
        assert_eq!(px_to_cell(-15.0, -3.0, 10, 20, 80, 24), (0, 0));
        assert_eq!(px_to_cell(25.0, 45.0, 10, 20, 80, 24), (2, 2));
        assert_eq!(px_to_cell(9999.0, 9999.0, 10, 20, 80, 24), (79, 23));
        assert_eq!(px_to_cell(f64::NAN, f64::INFINITY, 10, 20, 80, 24), (0, 0));
        assert_eq!(px_to_cell(10.0, 10.0, 0, 20, 80, 24), (0, 0));
        assert_eq!(px_to_cell(10.0, 10.0, 10, 20, 0, 24), (0, 0));
    }

    #[test]
    fn modifiers_and_mouse_buttons_map_faithfully() {
        let mods = ModifiersState::CONTROL | ModifiersState::SHIFT | ModifiersState::ALT;
        assert_eq!(
            winit_modifiers_to_crossterm(mods),
            KeyModifiers::CONTROL | KeyModifiers::SHIFT | KeyModifiers::ALT
        );
        assert_eq!(
            map_mouse_button(WinitMouseButton::Left),
            Some(CtMouseButton::Left)
        );
        assert_eq!(
            map_mouse_button(WinitMouseButton::Right),
            Some(CtMouseButton::Right)
        );
        assert_eq!(
            map_mouse_button(WinitMouseButton::Middle),
            Some(CtMouseButton::Middle)
        );
        assert_eq!(map_mouse_button(WinitMouseButton::Back), None);
    }

    #[test]
    fn shift_tab_maps_to_backtab_and_modifiers_are_ignored() {
        assert_eq!(map_named_key(NamedKey::Tab, false), Some(KeyCode::Tab));
        assert_eq!(map_named_key(NamedKey::Tab, true), Some(KeyCode::BackTab));
        assert!(is_pure_modifier_key(NamedKey::Control));
        assert!(is_pure_modifier_key(NamedKey::Shift));
        assert!(!is_pure_modifier_key(NamedKey::Enter));
    }

    #[test]
    fn format_dropped_path_quotes_spaces_and_leaves_plain_paths_bare() {
        assert_eq!(format_dropped_path(std::path::Path::new("")), None);
        assert_eq!(
            format_dropped_path(std::path::Path::new(r"D:\work\notes.txt")).as_deref(),
            Some(r"D:\work\notes.txt")
        );
        let spaced = format_dropped_path(std::path::Path::new(r"D:\my docs\a b.png")).unwrap();
        assert!(spaced.starts_with('"') || spaced.starts_with('\''));
        assert!(spaced.contains("my docs"));
    }
}
