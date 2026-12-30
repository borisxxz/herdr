use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, Paragraph, Widget},
};

use super::text::display_width;
use crate::{
    app::state::{CopyFeedback, Palette},
    config::ToastClipboardPosition,
};

pub(crate) fn copy_feedback_rect(
    area: Rect,
    feedback: &CopyFeedback,
    offset_rows: u16,
    position: ToastClipboardPosition,
) -> Rect {
    if area.is_empty() {
        return Rect::default();
    }

    let content_width = display_width(&feedback.message)
        .saturating_add(4)
        .min(u16::MAX as usize) as u16;
    let width = content_width.min(area.width);
    let height = 3u16.min(area.height);
    let x = match position {
        ToastClipboardPosition::TopLeft | ToastClipboardPosition::BottomLeft => area.x,
        ToastClipboardPosition::TopCenter | ToastClipboardPosition::BottomCenter => {
            area.x + area.width.saturating_sub(width) / 2
        }
        ToastClipboardPosition::TopRight | ToastClipboardPosition::BottomRight => {
            area.x + area.width.saturating_sub(width)
        }
    };
    let y = match position {
        ToastClipboardPosition::TopLeft
        | ToastClipboardPosition::TopCenter
        | ToastClipboardPosition::TopRight => area.y + offset_rows.min(area.height),
        ToastClipboardPosition::BottomLeft
        | ToastClipboardPosition::BottomCenter
        | ToastClipboardPosition::BottomRight => {
            area.y + area.height.saturating_sub(height + offset_rows)
        }
    };
    Rect::new(x, y, width, height)
}

pub(crate) fn render_copy_feedback_buffer(
    buffer: &mut Buffer,
    area: Rect,
    feedback: &CopyFeedback,
    offset_rows: u16,
    position: ToastClipboardPosition,
    palette: &Palette,
) -> Rect {
    let feedback_area = copy_feedback_rect(area, feedback, offset_rows, position);
    if feedback_area.is_empty() {
        return feedback_area;
    }

    Clear.render(feedback_area, buffer);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(palette.green))
        .style(Style::default().bg(palette.panel_bg));
    let inner = block.inner(feedback_area);
    block.render(feedback_area, buffer);

    if inner.height == 0 {
        return feedback_area;
    }

    let text = Line::from(vec![
        Span::styled("●", Style::default().fg(palette.green).bg(palette.panel_bg)),
        Span::raw(" "),
        Span::styled(
            &feedback.message,
            Style::default()
                .fg(palette.text)
                .bg(palette.panel_bg)
                .add_modifier(Modifier::BOLD),
        ),
    ]);
    Paragraph::new(text).render(inner, buffer);
    feedback_area
}

pub(crate) fn render_config_diagnostic_buffer(
    buffer: &mut Buffer,
    area: Rect,
    message: &str,
    palette: &Palette,
    mut covered: impl FnMut(Rect),
) -> u16 {
    let style = Style::default()
        .fg(palette.fill_foreground())
        .bg(palette.yellow)
        .add_modifier(Modifier::BOLD);
    let mut rendered_rows = 0u16;

    for (row, line) in message
        .lines()
        .filter(|line| !line.trim().is_empty())
        .take(area.height as usize)
        .enumerate()
    {
        let text = format!(" {line} ");
        // The banner follows the interface language, so its width is that of
        // the characters it shows, not the number of its bytes.
        let width = (display_width(&text) as u16).min(area.width);
        let diagnostic_area = Rect::new(
            area.x + area.width.saturating_sub(width),
            area.y + row as u16,
            width,
            1,
        );

        covered(diagnostic_area);
        Clear.render(diagnostic_area, buffer);
        Paragraph::new(Span::styled(text, style)).render(diagnostic_area, buffer);
        rendered_rows = rendered_rows.saturating_add(1);
    }

    rendered_rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_diagnostic_uses_non_accent_fill_foreground() {
        use crate::terminal_theme::{RgbColor, TerminalTheme};
        let mut host = TerminalTheme {
            foreground: Some(RgbColor {
                r: 238,
                g: 238,
                b: 238,
            }),
            background: Some(RgbColor {
                r: 16,
                g: 16,
                b: 16,
            }),
            ..Default::default()
        };
        host.palette[4] = Some(RgbColor {
            r: 20,
            g: 20,
            b: 245,
        });
        host.palette[8] = Some(RgbColor {
            r: 24,
            g: 24,
            b: 24,
        });
        let palette = Palette::terminal_for_host(&host);
        assert_ne!(palette.accent_foreground(), palette.fill_foreground());
        let area = Rect::new(0, 0, 40, 1);
        let mut buffer = Buffer::empty(area);
        let mut diagnostic = Rect::default();
        render_config_diagnostic_buffer(&mut buffer, area, "invalid config", &palette, |rect| {
            diagnostic = rect;
        });
        let cell = &buffer[(diagnostic.x + 2, diagnostic.y)];
        assert_eq!(cell.bg, palette.yellow);
        assert_eq!(cell.fg, palette.fill_foreground());
    }

    #[test]
    fn copy_feedback_rect_uses_configured_position() {
        let area = Rect::new(10, 20, 100, 40);
        let feedback = CopyFeedback {
            message: "copied to clipboard".to_owned(),
        };

        let top = copy_feedback_rect(area, &feedback, 0, ToastClipboardPosition::TopCenter);
        assert_eq!(top.y, area.y);
        assert_eq!(top.x, area.x + area.width.saturating_sub(top.width) / 2);

        let bottom = copy_feedback_rect(area, &feedback, 0, ToastClipboardPosition::BottomCenter);
        assert_eq!(bottom.bottom(), area.bottom());
        assert_eq!(
            bottom.x,
            area.x + area.width.saturating_sub(bottom.width) / 2
        );
    }

    /// The banner shows text in the interface language. Its width is that of
    /// the characters, so a Chinese banner covers exactly the cells it draws.
    #[test]
    fn config_diagnostic_banner_is_as_wide_as_its_text() {
        let palette = Palette::catppuccin();
        let area = Rect::new(0, 0, 80, 3);
        for line in [
            "config.toml invalid; using defaults; herdr config check",
            "配置有问题。请运行 herdr config check 查看",
        ] {
            let mut buffer = Buffer::empty(area);
            let mut covered = Vec::new();
            let rows = render_config_diagnostic_buffer(&mut buffer, area, line, &palette, |rect| {
                covered.push(rect)
            });
            let text = format!(" {line} ");
            let width = display_width(&text) as u16;
            assert_eq!(rows, 1);
            assert_eq!(covered, vec![Rect::new(80 - width, 0, width, 1)]);
            // English text keeps the width it had before, one cell per byte.
            // A wide character holds two cells and the second one is blank.
            let mut x = 80 - width;
            for ch in text.chars() {
                assert_eq!(buffer[(x, 0)].symbol(), ch.to_string());
                x += unicode_width::UnicodeWidthChar::width(ch).unwrap_or(0) as u16;
            }
            assert_eq!(x, 80);
            if line.is_ascii() {
                assert_eq!(width as usize, text.len());
            }
            assert_eq!(buffer[(80 - width, 0)].bg, palette.yellow);
        }
    }
}
