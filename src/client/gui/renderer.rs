//! Software cell-grid renderer backed by `cosmic-text` shaping/rasterization and `softbuffer`.
//!
//! Renders `FrameData` row-by-row with dirty-row diffing, a bounded glyph bitmap cache,
//! seamless geometric box-drawing / block elements, DECSCUSR cursor shapes, and inline IME
//! preedit composition underlines.

use std::collections::HashMap;

use cosmic_text::{
    Attrs, Buffer, Family, FontSystem, Metrics, Shaping, Style, SwashCache, SwashContent, Weight,
};
use ratatui::style::Modifier;
use unicode_segmentation::UnicodeSegmentation as _;
use unicode_width::UnicodeWidthStr as _;

use crate::config::GuiConfig;
use crate::protocol::{underline_style_from_modifier, CellData, FrameData};

const MAX_GLYPH_CACHE_ENTRIES: usize = 4096;
const MIN_FONT_SIZE_PT: f32 = 8.0;
const MAX_FONT_SIZE_PT: f32 = 48.0;
const MIN_COLS: u16 = 20;
const MIN_ROWS: u16 = 6;

const DEFAULT_DARK_FG: (u8, u8, u8) = (0xCD, 0xD6, 0xF4);
const DEFAULT_DARK_BG: (u8, u8, u8) = (0x1E, 0x1E, 0x2E);
const DEFAULT_LIGHT_FG: (u8, u8, u8) = (0x4C, 0x4F, 0x69);
const DEFAULT_LIGHT_BG: (u8, u8, u8) = (0xEF, 0xF1, 0xF5);
const PREEDIT_ACCENT_RGB: (u8, u8, u8) = (0x89, 0xB4, 0xFA);
const PREEDIT_DARK_BG: (u8, u8, u8) = (0x31, 0x32, 0x44);
const PREEDIT_LIGHT_BG: (u8, u8, u8) = (0xDC, 0xE0, 0xE8);

const ANSI_16: [(u8, u8, u8); 16] = [
    (0x45, 0x47, 0x5A), // Black
    (0xF3, 0x8B, 0xA8), // Red
    (0xA6, 0xE3, 0xA1), // Green
    (0xF9, 0xE2, 0xAF), // Yellow
    (0x89, 0xB4, 0xFA), // Blue
    (0xF5, 0xC2, 0xE7), // Magenta
    (0x94, 0xE2, 0xD5), // Cyan
    (0xBA, 0xC2, 0xDE), // Gray (White)
    (0x58, 0x5B, 0x70), // DarkGray (Bright Black)
    (0xF3, 0x8B, 0xA8), // LightRed
    (0xA6, 0xE3, 0xA1), // LightGreen
    (0xF9, 0xE2, 0xAF), // LightYellow
    (0x89, 0xB4, 0xFA), // LightBlue
    (0xF5, 0xC2, 0xE7), // LightMagenta
    (0x94, 0xE2, 0xD5), // LightCyan
    (0xCD, 0xD6, 0xF4), // White (Bright White)
];

const FALLBACK_MONO_FAMILIES: &[&str] = &[
    "Cascadia Mono",
    "Cascadia Code",
    "JetBrains Mono",
    "Consolas",
    "SF Mono",
    "Menlo",
    "Ubuntu Mono",
    "DejaVu Sans Mono",
    "Noto Sans Mono",
];

const UNDERLINE_STYLE_MASK: u16 = 0xF000;

/// Active IME preedit text rendered inline at the cursor anchor.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct ImePreedit {
    pub(super) text: String,
    pub(super) cursor_bytes: Option<(usize, usize)>,
}

struct PreeditLine<'a> {
    visible: &'a str,
    start: usize,
    caret: usize,
}

fn preedit_span(grapheme: &str) -> usize {
    grapheme.width().clamp(1, 2)
}

impl ImePreedit {
    fn line(&self, anchor: u16, columns: usize) -> Option<PreeditLine<'_>> {
        if columns == 0 {
            return None;
        }
        // Winit reports UTF-8 byte offsets. Never slice inside a partially
        // composed character, even when a platform reports an invalid offset.
        let offset = self.cursor_bytes.map_or(0, |(start, _)| start);
        let cursor = self
            .text
            .grapheme_indices(true)
            .find(|(index, g)| index + g.len() > offset)
            .map_or(self.text.len(), |(index, _)| index);
        let mut left = cursor;
        let mut before = 0;
        for (index, g) in self.text[..cursor].grapheme_indices(true).rev() {
            let span = preedit_span(g);
            if before + span > columns {
                break;
            }
            before += span;
            left = index;
        }
        let mut right = cursor;
        let mut used = before;
        for g in self.text[cursor..].graphemes(true) {
            let span = preedit_span(g);
            if used + span > columns {
                break;
            }
            used += span;
            right += g.len();
        }
        let start = usize::from(anchor).min(columns - used.max(1));
        Some(PreeditLine {
            visible: &self.text[left..right],
            start,
            caret: start + before,
        })
    }
}

/// Physical pixel rectangle for positioning the OS IME candidate window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct PixelRect {
    pub(super) x: i32,
    pub(super) y: i32,
    pub(super) width: u32,
    pub(super) height: u32,
}

#[derive(Hash, PartialEq, Eq)]
struct GlyphCacheKey {
    symbol: String,
    bold: bool,
    italic: bool,
    span_cols: u8,
}

#[derive(Clone, Copy)]
enum RasterKind {
    Mask,
    SubpixelMask,
    ColorRgba,
}

struct CachedSubGlyph {
    offset_x: i32,
    offset_y: i32,
    width: u32,
    height: u32,
    kind: RasterKind,
    data: Vec<u8>,
}

struct CachedCellGlyph {
    glyphs: Vec<CachedSubGlyph>,
}

pub(super) struct GridRenderer {
    font_system: FontSystem,
    swash_cache: SwashCache,
    scratch: Buffer,
    chosen_family: Option<String>,
    base_font_size_pt: f32,
    font_size_delta_pt: f32,
    line_height_mult: f32,
    scale_factor: f64,
    font_size_px: f32,
    cell_width: u32,
    cell_height: u32,
    dark_mode: bool,
    theme_colors: Option<super::GuiSurfaceColors>,
    glyph_cache: HashMap<GlyphCacheKey, CachedCellGlyph>,
    backbuffer: Vec<u32>,
    buf_width: u32,
    buf_height: u32,
    prev_frame: Option<FrameData>,
    prev_preedit: ImePreedit,
    prev_preedit_row: Option<u16>,
    force_full: bool,
}

impl GridRenderer {
    pub(super) fn new(config: &GuiConfig, scale_factor: f64, dark_mode: bool) -> Self {
        let mut font_system = FontSystem::new();
        let chosen_family = select_mono_family(&font_system, config.font_family.trim());
        let base_font_size_pt = config.effective_font_size();
        let line_height_mult = config.effective_line_height();
        let safe_scale = sanitize_scale(scale_factor);
        let initial_metrics = Metrics::new(14.0, 18.0);
        let scratch = Buffer::new(&mut font_system, initial_metrics);
        let mut renderer = Self {
            font_system,
            swash_cache: SwashCache::new(),
            scratch,
            chosen_family,
            base_font_size_pt,
            font_size_delta_pt: 0.0,
            line_height_mult,
            scale_factor: safe_scale,
            font_size_px: 14.0,
            cell_width: 8,
            cell_height: 18,
            dark_mode,
            theme_colors: None,
            glyph_cache: HashMap::new(),
            backbuffer: Vec::new(),
            buf_width: 0,
            buf_height: 0,
            prev_frame: None,
            prev_preedit: ImePreedit::default(),
            prev_preedit_row: None,
            force_full: true,
        };
        renderer.recompute_metrics();
        renderer
    }

    pub(super) fn cell_size(&self) -> (u32, u32) {
        (self.cell_width, self.cell_height)
    }

    pub(super) fn grid_size_for_pixels(&self, width_px: u32, height_px: u32) -> (u16, u16) {
        let cols = (width_px / self.cell_width.max(1))
            .clamp(u32::from(MIN_COLS), u32::from(u16::MAX)) as u16;
        let rows = (height_px / self.cell_height.max(1))
            .clamp(u32::from(MIN_ROWS), u32::from(u16::MAX)) as u16;
        (cols, rows)
    }

    pub(super) fn set_scale_factor(&mut self, scale_factor: f64) -> bool {
        let next = sanitize_scale(scale_factor);
        if (next - self.scale_factor).abs() < 0.001 {
            return false;
        }
        self.scale_factor = next;
        self.recompute_metrics();
        true
    }

    pub(super) fn set_dark_mode(&mut self, dark_mode: bool) -> bool {
        if self.dark_mode == dark_mode {
            return false;
        }
        self.dark_mode = dark_mode;
        if self.theme_colors.is_none() {
            self.force_full = true;
            return true;
        }
        false
    }

    pub(super) fn set_theme_colors(&mut self, colors: Option<super::GuiSurfaceColors>) -> bool {
        if self.theme_colors == colors {
            return false;
        }
        self.theme_colors = colors;
        self.force_full = true;
        true
    }

    pub(super) fn adjust_font_size(&mut self, delta_pt: f32) -> bool {
        let current = self.effective_pt();
        let next = (current + delta_pt).clamp(MIN_FONT_SIZE_PT, MAX_FONT_SIZE_PT);
        if (next - current).abs() < 0.01 {
            return false;
        }
        self.font_size_delta_pt = next - self.base_font_size_pt;
        self.recompute_metrics();
        true
    }

    pub(super) fn reset_font_size(&mut self) -> bool {
        if self.font_size_delta_pt.abs() < 0.01 {
            return false;
        }
        self.font_size_delta_pt = 0.0;
        self.recompute_metrics();
        true
    }

    pub(super) fn apply_config(&mut self, config: &GuiConfig) -> bool {
        let next_family = select_mono_family(&self.font_system, config.font_family.trim());
        let next_size = config.effective_font_size();
        let next_line_height = config.effective_line_height();
        let family_changed = next_family != self.chosen_family;
        let size_changed = (next_size - self.base_font_size_pt).abs() >= 0.01;
        let line_height_changed = (next_line_height - self.line_height_mult).abs() >= 0.001;
        if !family_changed && !size_changed && !line_height_changed {
            return false;
        }
        self.chosen_family = next_family;
        if size_changed {
            self.base_font_size_pt = next_size;
            self.font_size_delta_pt = 0.0;
        }
        self.line_height_mult = next_line_height;
        self.recompute_metrics();
        true
    }

    pub(super) fn mark_full_repaint(&mut self) {
        self.force_full = true;
    }

    fn effective_pt(&self) -> f32 {
        (self.base_font_size_pt + self.font_size_delta_pt).clamp(MIN_FONT_SIZE_PT, MAX_FONT_SIZE_PT)
    }

    fn is_dark_surface(&self) -> bool {
        self.theme_colors.map_or(self.dark_mode, |c| c.dark)
    }

    fn default_colors(&self) -> ((u8, u8, u8), (u8, u8, u8)) {
        if let Some(colors) = self.theme_colors {
            (colors.fg, colors.bg)
        } else if self.dark_mode {
            (DEFAULT_DARK_FG, DEFAULT_DARK_BG)
        } else {
            (DEFAULT_LIGHT_FG, DEFAULT_LIGHT_BG)
        }
    }

    fn recompute_metrics(&mut self) {
        let font_px = (self.effective_pt() * self.scale_factor as f32).clamp(8.0, 144.0);
        let line_px = (font_px * self.line_height_mult).round().max(font_px + 1.0);
        let metrics = Metrics::new(font_px, line_px);
        self.font_size_px = font_px;
        self.cell_height = (line_px as u32).max(8);

        self.scratch.set_metrics(metrics);
        self.scratch
            .set_size(Some(line_px * 32.0), Some(line_px * 2.0));
        let attrs = make_attrs(self.chosen_family.as_deref(), false, false);
        self.scratch
            .set_text("MMMMMMMMMM", &attrs, Shaping::Advanced, None);
        self.scratch
            .shape_until_scroll(&mut self.font_system, false);

        let measured_advance = self
            .scratch
            .layout_runs()
            .next()
            .map(|run| run.line_w / 10.0)
            .filter(|w| w.is_finite() && *w >= 3.0)
            .unwrap_or(font_px * 0.6);

        self.cell_width = (measured_advance.round() as u32).max(4);
        self.glyph_cache.clear();
        self.force_full = true;
    }

    /// Fills the surface with the default background before the first frame arrives.
    pub(super) fn render_blank(&mut self, width_px: u32, height_px: u32, target: &mut [u32]) {
        let (_, default_bg) = self.default_colors();
        let packed = pack_rgb(default_bg);
        let pixel_count = (width_px as usize).saturating_mul(height_px as usize);
        if self.buf_width != width_px || self.buf_height != height_px {
            self.buf_width = width_px;
            self.buf_height = height_px;
            self.backbuffer.resize(pixel_count, packed);
        }
        self.backbuffer.fill(packed);
        self.force_full = true;
        let len = target.len().min(self.backbuffer.len());
        target[..len].copy_from_slice(&self.backbuffer[..len]);
    }

    /// Renders `frame` (plus optional inline IME `preedit`) into `target` (`0x00RRGGBB`).
    /// Returns the physical pixel rectangle of the active cursor for IME candidate placement.
    pub(super) fn render(
        &mut self,
        frame: &FrameData,
        ime_cursor: Option<(u16, u16)>,
        preedit: &ImePreedit,
        width_px: u32,
        height_px: u32,
        target: &mut [u32],
    ) -> Option<PixelRect> {
        let (default_fg, default_bg) = self.default_colors();
        let bg_packed = pack_rgb(default_bg);
        let pixel_count = (width_px as usize).saturating_mul(height_px as usize);
        let resized = self.buf_width != width_px
            || self.buf_height != height_px
            || self.backbuffer.len() != pixel_count;
        if resized {
            self.buf_width = width_px;
            self.buf_height = height_px;
            self.backbuffer.resize(pixel_count, bg_packed);
            self.force_full = true;
        }

        let prev_matches_dims = !self.force_full
            && self
                .prev_frame
                .as_ref()
                .is_some_and(|prev| prev.width == frame.width && prev.height == frame.height);
        if !prev_matches_dims {
            self.backbuffer.fill(bg_packed);
        }

        let cols = usize::from(frame.width);
        let rows = usize::from(frame.height);
        let expected_cells = cols.saturating_mul(rows);
        if frame.cells.len() < expected_cells {
            let len = target.len().min(self.backbuffer.len());
            target[..len].copy_from_slice(&self.backbuffer[..len]);
            return None;
        }

        let prev_cursor = self.prev_frame.as_ref().and_then(|f| f.cursor.clone());
        let cursor = frame.cursor.clone();
        let ime_anchor = ime_cursor.or_else(|| cursor.as_ref().map(|c| (c.x, c.y)));
        let preedit_changed = *preedit != self.prev_preedit;
        let cur_preedit_row = (!preedit.text.is_empty())
            .then(|| ime_anchor.map_or(0, |(_, y)| y.min(frame.height.saturating_sub(1))));

        let cw = self.cell_width;
        let ch = self.cell_height;

        for row in 0..rows {
            let row_u16 = row as u16;
            let row_start = row * cols;
            let row_end = row_start + cols;

            let row_dirty = if !prev_matches_dims {
                true
            } else {
                let cells_changed = self.prev_frame.as_ref().is_none_or(|prev| {
                    prev.cells[row_start..row_end] != frame.cells[row_start..row_end]
                });
                let cursor_touched = (prev_cursor != cursor)
                    && (prev_cursor.as_ref().is_some_and(|c| c.y == row_u16)
                        || cursor.as_ref().is_some_and(|c| c.y == row_u16));
                let preedit_touched = (preedit_changed || self.prev_preedit_row != cur_preedit_row)
                    && (self.prev_preedit_row == Some(row_u16) || cur_preedit_row == Some(row_u16));
                let preedit_active_here = cur_preedit_row == Some(row_u16);
                cells_changed || cursor_touched || preedit_touched || preedit_active_here
            };

            if !row_dirty {
                continue;
            }

            let y_px = (row as u32).saturating_mul(ch);
            if y_px >= height_px {
                break;
            }

            let mut col = 0usize;
            while col < cols {
                let cell = &frame.cells[row_start + col];
                if cell.skip {
                    col += 1;
                    continue;
                }
                let span = cell_column_span(&frame.cells[row_start..row_end], col);
                let x_px = (col as u32).saturating_mul(cw);
                if x_px >= width_px {
                    break;
                }
                let is_block_cursor = cursor.as_ref().is_some_and(|c| {
                    c.visible
                        && c.y == row_u16
                        && usize::from(c.x) == col
                        && matches!(c.shape, 0..=2)
                });
                self.draw_cell(
                    cell,
                    x_px,
                    y_px,
                    span,
                    is_block_cursor,
                    default_fg,
                    default_bg,
                );
                col += usize::from(span);
            }

            // Fill trailing right margin beyond the last column when clearing a dirty row.
            let right_edge = (cols as u32).saturating_mul(cw);
            if right_edge < width_px {
                fill_rect(
                    &mut self.backbuffer,
                    width_px,
                    height_px,
                    right_edge,
                    y_px,
                    width_px - right_edge,
                    ch,
                    bg_packed,
                );
            }

            // Draw non-block cursor (underline or vertical bar) on top of the row.
            if let Some(c) = cursor.as_ref() {
                if c.visible && c.y == row_u16 && usize::from(c.x) < cols {
                    let cx = u32::from(c.x).saturating_mul(cw);
                    let cell = &frame.cells[row_start + usize::from(c.x)];
                    let cursor_rgb = decode_color(cell.fg, true, default_fg, default_bg);
                    let cursor_packed = pack_rgb(cursor_rgb);
                    match c.shape {
                        3 | 4 => {
                            let thick = ((ch / 8).max(2)).min(ch);
                            fill_rect(
                                &mut self.backbuffer,
                                width_px,
                                height_px,
                                cx,
                                y_px + ch.saturating_sub(thick),
                                cw,
                                thick,
                                cursor_packed,
                            );
                        }
                        5 | 6 => {
                            let thick = ((cw / 5).max(2)).min(cw);
                            fill_rect(
                                &mut self.backbuffer,
                                width_px,
                                height_px,
                                cx,
                                y_px,
                                thick,
                                ch,
                                cursor_packed,
                            );
                        }
                        _ => {}
                    }
                }
            }
        }

        // Fill bottom margin beyond the last grid row on full repaints.
        if !prev_matches_dims {
            let bottom_edge = (rows as u32).saturating_mul(ch);
            if bottom_edge < height_px {
                fill_rect(
                    &mut self.backbuffer,
                    width_px,
                    height_px,
                    0,
                    bottom_edge,
                    width_px,
                    height_px - bottom_edge,
                    bg_packed,
                );
            }
        }

        let ime_rect = if !preedit.text.is_empty() {
            let anchor_col = ime_anchor.map_or(0, |(x, _)| x.min(frame.width.saturating_sub(1)));
            let anchor_row = cur_preedit_row.unwrap_or(0);
            self.draw_ime_preedit(preedit, anchor_col, anchor_row, default_fg)
        } else {
            ime_anchor.map(|(x, y)| {
                let cx = u32::from(x.min(frame.width.saturating_sub(1))).saturating_mul(cw);
                let cy = u32::from(y.min(frame.height.saturating_sub(1))).saturating_mul(ch);
                PixelRect {
                    x: cx as i32,
                    y: cy as i32,
                    width: cw,
                    height: ch,
                }
            })
        };

        self.prev_frame = Some(frame.clone());
        self.prev_preedit = preedit.clone();
        self.prev_preedit_row = cur_preedit_row;
        self.force_full = false;

        let len = target.len().min(self.backbuffer.len());
        target[..len].copy_from_slice(&self.backbuffer[..len]);
        ime_rect
    }

    #[allow(clippy::too_many_arguments)] // Internal per-cell draw helper keeping values in registers.
    fn draw_cell(
        &mut self,
        cell: &CellData,
        x_px: u32,
        y_px: u32,
        span_cols: u8,
        invert_for_cursor: bool,
        default_fg: (u8, u8, u8),
        default_bg: (u8, u8, u8),
    ) {
        let modifier = Modifier::from_bits_truncate(cell.modifier & !UNDERLINE_STYLE_MASK);
        let underline_style = underline_style_from_modifier(cell.modifier);
        let mut fg = decode_color(cell.fg, true, default_fg, default_bg);
        let mut bg = decode_color(cell.bg, false, default_fg, default_bg);

        if modifier.contains(Modifier::REVERSED) ^ invert_for_cursor {
            std::mem::swap(&mut fg, &mut bg);
        }
        if modifier.contains(Modifier::DIM) {
            fg = blend_rgb(fg, bg, 155);
        }
        if modifier.contains(Modifier::HIDDEN) {
            fg = bg;
        }

        let cell_w = self.cell_width.saturating_mul(u32::from(span_cols));
        let cell_h = self.cell_height;
        fill_rect(
            &mut self.backbuffer,
            self.buf_width,
            self.buf_height,
            x_px,
            y_px,
            cell_w,
            cell_h,
            pack_rgb(bg),
        );

        let sym = cell.symbol.as_str();
        if !sym.is_empty() && sym != " " && !modifier.contains(Modifier::HIDDEN) {
            let mut drew_geo = false;
            let mut chars = sym.chars();
            if let (Some(single), None) = (chars.next(), chars.next()) {
                drew_geo = try_draw_geometric_glyph(
                    &mut self.backbuffer,
                    self.buf_width,
                    self.buf_height,
                    x_px,
                    y_px,
                    cell_w,
                    cell_h,
                    single,
                    fg,
                    bg,
                );
            }
            if !drew_geo {
                let bold = modifier.contains(Modifier::BOLD);
                let italic = modifier.contains(Modifier::ITALIC);
                self.ensure_glyph_cached(sym, bold, italic, span_cols);
                let key = GlyphCacheKey {
                    symbol: sym.to_owned(),
                    bold,
                    italic,
                    span_cols,
                };
                if let Some(cached) = self.glyph_cache.get(&key) {
                    blit_cached_glyph(
                        &mut self.backbuffer,
                        self.buf_width,
                        self.buf_height,
                        x_px,
                        y_px,
                        cell_w,
                        cell_h,
                        cached,
                        fg,
                        bg,
                    );
                }
            }
        }

        if modifier.contains(Modifier::UNDERLINED) || underline_style != 0 {
            draw_underline(
                &mut self.backbuffer,
                self.buf_width,
                self.buf_height,
                x_px,
                y_px,
                cell_w,
                cell_h,
                underline_style,
                pack_rgb(fg),
            );
        }
        if modifier.contains(Modifier::CROSSED_OUT) {
            let mid_y = y_px + cell_h / 2;
            let thick = (cell_h / 14).max(1);
            fill_rect(
                &mut self.backbuffer,
                self.buf_width,
                self.buf_height,
                x_px,
                mid_y,
                cell_w,
                thick,
                pack_rgb(fg),
            );
        }
    }

    fn draw_ime_preedit(
        &mut self,
        preedit: &ImePreedit,
        anchor_col: u16,
        anchor_row: u16,
        default_fg: (u8, u8, u8),
    ) -> Option<PixelRect> {
        let cw = self.cell_width;
        let ch = self.cell_height;
        let y_px = u32::from(anchor_row).saturating_mul(ch);
        if y_px >= self.buf_height {
            return None;
        }
        let max_cols = (self.buf_width / cw.max(1)) as usize;
        let line = preedit.line(anchor_col, max_cols)?;
        let bg = if self.is_dark_surface() {
            PREEDIT_DARK_BG
        } else {
            PREEDIT_LIGHT_BG
        };
        let bg_packed = pack_rgb(bg);
        let accent_packed = pack_rgb(PREEDIT_ACCENT_RGB);

        let mut col = line.start;
        for sym in line.visible.graphemes(true) {
            let span = preedit_span(sym) as u8;
            let x_px = (col as u32).saturating_mul(cw);
            let w_px = cw.saturating_mul(u32::from(span));
            fill_rect(
                &mut self.backbuffer,
                self.buf_width,
                self.buf_height,
                x_px,
                y_px,
                w_px,
                ch,
                bg_packed,
            );
            if !sym.chars().any(char::is_control) && sym != " " {
                self.ensure_glyph_cached(sym, false, false, span);
                let key = GlyphCacheKey {
                    symbol: sym.to_owned(),
                    bold: false,
                    italic: false,
                    span_cols: span,
                };
                if let Some(cached) = self.glyph_cache.get(&key) {
                    blit_cached_glyph(
                        &mut self.backbuffer,
                        self.buf_width,
                        self.buf_height,
                        x_px,
                        y_px,
                        w_px,
                        ch,
                        cached,
                        default_fg,
                        bg,
                    );
                }
            }
            let thick = (ch / 10).max(2).min(ch);
            fill_rect(
                &mut self.backbuffer,
                self.buf_width,
                self.buf_height,
                x_px,
                y_px + ch.saturating_sub(thick),
                w_px,
                thick,
                accent_packed,
            );
            col += usize::from(span);
        }
        // At the last insertion point the caret sits immediately after the
        // final glyph. Keep its stroke and candidate rectangle on the surface.
        let caret_x_px = (line.caret as u32)
            .saturating_mul(cw)
            .min(self.buf_width.saturating_sub(2));
        if preedit.cursor_bytes.is_some() {
            fill_rect(
                &mut self.backbuffer,
                self.buf_width,
                self.buf_height,
                caret_x_px,
                y_px,
                2.min(self.buf_width - caret_x_px),
                ch,
                accent_packed,
            );
        }

        Some(PixelRect {
            x: caret_x_px as i32,
            y: y_px as i32,
            width: cw.min(self.buf_width - caret_x_px),
            height: ch.min(self.buf_height - y_px),
        })
    }

    fn ensure_glyph_cached(&mut self, sym: &str, bold: bool, italic: bool, span_cols: u8) {
        let key = GlyphCacheKey {
            symbol: sym.to_owned(),
            bold,
            italic,
            span_cols,
        };
        if self.glyph_cache.contains_key(&key) {
            return;
        }
        if self.glyph_cache.len() >= MAX_GLYPH_CACHE_ENTRIES {
            self.glyph_cache.clear();
        }
        let max_w = self.cell_width.saturating_mul(u32::from(span_cols)) as f32 * 2.0;
        let max_h = self.cell_height as f32 * 2.0;
        self.scratch.set_size(Some(max_w), Some(max_h));
        let attrs = make_attrs(self.chosen_family.as_deref(), bold, italic);
        self.scratch.set_text(sym, &attrs, Shaping::Advanced, None);
        self.scratch
            .shape_until_scroll(&mut self.font_system, false);

        let mut sub_glyphs = Vec::new();
        for run in self.scratch.layout_runs() {
            for glyph in run.glyphs {
                let physical = glyph.physical((0.0, run.line_y), 1.0);
                if let Some(image) = self
                    .swash_cache
                    .get_image(&mut self.font_system, physical.cache_key)
                    .as_ref()
                {
                    if image.placement.width == 0 || image.placement.height == 0 {
                        continue;
                    }
                    let kind = match image.content {
                        SwashContent::Mask => RasterKind::Mask,
                        SwashContent::SubpixelMask => RasterKind::SubpixelMask,
                        SwashContent::Color => RasterKind::ColorRgba,
                    };
                    sub_glyphs.push(CachedSubGlyph {
                        offset_x: physical.x + image.placement.left,
                        offset_y: physical.y - image.placement.top,
                        width: image.placement.width,
                        height: image.placement.height,
                        kind,
                        data: image.data.clone(),
                    });
                }
            }
        }
        self.glyph_cache
            .insert(key, CachedCellGlyph { glyphs: sub_glyphs });
    }
}

fn make_attrs(chosen_family: Option<&str>, bold: bool, italic: bool) -> Attrs<'_> {
    let family = match chosen_family {
        Some(name) => Family::Name(name),
        None => Family::Monospace,
    };
    let weight = if bold { Weight::BOLD } else { Weight::NORMAL };
    let style = if italic { Style::Italic } else { Style::Normal };
    Attrs::new().family(family).weight(weight).style(style)
}

fn sanitize_scale(scale: f64) -> f64 {
    if scale.is_finite() {
        scale.clamp(0.5, 4.0)
    } else {
        1.0
    }
}

fn select_mono_family(font_system: &FontSystem, preferred: &str) -> Option<String> {
    let db = font_system.db();
    let has_family = |name: &str| {
        db.faces().any(|face| {
            face.families
                .iter()
                .any(|(family, _)| family.eq_ignore_ascii_case(name))
        })
    };
    if !preferred.is_empty() && has_family(preferred) {
        return Some(preferred.to_owned());
    }
    for candidate in FALLBACK_MONO_FAMILIES {
        if has_family(candidate) {
            return Some((*candidate).to_owned());
        }
    }
    None
}

fn cell_column_span(row: &[CellData], col: usize) -> u8 {
    let sym = row[col].symbol.as_str();
    if col + 1 < row.len()
        && sym.width() >= 2
        && (row[col + 1].skip || row[col + 1].symbol.is_empty() || row[col + 1].symbol == " ")
    {
        return 2;
    }
    1
}

#[inline]
pub(super) fn pack_rgb((r, g, b): (u8, u8, u8)) -> u32 {
    (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b)
}

#[inline]
fn blend_channel(fg: u8, bg: u8, alpha: u8) -> u8 {
    let a = u16::from(alpha);
    let inv = 255 - a;
    ((u16::from(fg) * a + u16::from(bg) * inv + 127) / 255) as u8
}

#[inline]
fn blend_rgb(fg: (u8, u8, u8), bg: (u8, u8, u8), alpha: u8) -> (u8, u8, u8) {
    (
        blend_channel(fg.0, bg.0, alpha),
        blend_channel(fg.1, bg.1, alpha),
        blend_channel(fg.2, bg.2, alpha),
    )
}

/// Decodes Herdr's packed wire color (`src/protocol/wire.rs::color_to_u32`) into RGB.
pub(super) fn decode_color(
    packed: u32,
    is_fg: bool,
    default_fg: (u8, u8, u8),
    default_bg: (u8, u8, u8),
) -> (u8, u8, u8) {
    match packed >> 24 {
        0x00 => match packed & 0xFF {
            0x00 => {
                if is_fg {
                    default_fg
                } else {
                    default_bg
                }
            }
            index @ 0x01..=0x10 => ANSI_16[(index - 1) as usize],
            _ => {
                if is_fg {
                    default_fg
                } else {
                    default_bg
                }
            }
        },
        0x01 => xterm_256_rgb((packed & 0xFF) as u8),
        0x02 => (
            ((packed >> 16) & 0xFF) as u8,
            ((packed >> 8) & 0xFF) as u8,
            (packed & 0xFF) as u8,
        ),
        _ => {
            if is_fg {
                default_fg
            } else {
                default_bg
            }
        }
    }
}

fn xterm_256_rgb(index: u8) -> (u8, u8, u8) {
    if index < 16 {
        return ANSI_16[usize::from(index)];
    }
    if index >= 232 {
        let level = 8 + (index - 232) * 10;
        return (level, level, level);
    }
    let offset = index - 16;
    let r = offset / 36;
    let g = (offset % 36) / 6;
    let b = offset % 6;
    let component = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
    (component(r), component(g), component(b))
}

// Geometry helper mirrors `try_draw_geometric_glyph` pixel buffer arguments without extra wrapper structs.
#[allow(clippy::too_many_arguments)]
fn draw_rounded_corner(
    buf: &mut [u32],
    stride: u32,
    buf_h: u32,
    x: u32,
    y: u32,
    w: u32,
    h: u32,
    thickness: u32,
    go_right: bool,
    go_down: bool,
    fg: (u8, u8, u8),
    bg: (u8, u8, u8),
) {
    let cx = x + w / 2;
    let cy = y + h / 2;
    let cx_f = cx.saturating_sub(thickness / 2) as f32 + thickness as f32 * 0.5;
    let cy_f = cy.saturating_sub(thickness / 2) as f32 + thickness as f32 * 0.5;
    let sx = if go_right { 1.0_f32 } else { -1.0_f32 };
    let sy = if go_down { 1.0_f32 } else { -1.0_f32 };
    let max_rx = if go_right {
        (x + w) as f32 - cx_f
    } else {
        cx_f - x as f32
    };
    let max_ry = if go_down {
        (y + h) as f32 - cy_f
    } else {
        cy_f - y as f32
    };
    let radius = max_rx.min(max_ry).max(1.0);
    let acx = cx_f + sx * radius;
    let acy = cy_f + sy * radius;
    let half_t = thickness as f32 * 0.5;
    let x_end = (x + w).min(stride);
    let y_end = (y + h).min(buf_h);

    for py_u in y..y_end {
        let py = py_u as f32 + 0.5;
        let ly = (py - acy) * sy;
        let row_off = (py_u as usize) * (stride as usize);
        for px_u in x..x_end {
            let px = px_u as f32 + 0.5;
            let lx = (px - acx) * sx;
            let dist = if lx <= 0.0 && ly <= 0.0 {
                (lx.hypot(ly) - radius).abs()
            } else if lx > 0.0 && ly <= 0.0 {
                (py - cy_f).abs()
            } else if lx <= 0.0 && ly > 0.0 {
                (px - cx_f).abs()
            } else {
                continue;
            };
            let coverage = (half_t + 0.5 - dist).clamp(0.0, 1.0);
            if coverage <= 0.0 {
                continue;
            }
            let alpha = (coverage * 255.0).round() as u8;
            let idx = row_off + (px_u as usize);
            if let Some(slot) = buf.get_mut(idx) {
                *slot = pack_rgb(blend_rgb(fg, bg, alpha));
            }
        }
    }
}

// Fast clipped software rectangle fill.
#[allow(clippy::too_many_arguments)]
fn fill_rect(buf: &mut [u32], stride: u32, buf_h: u32, x: u32, y: u32, w: u32, h: u32, color: u32) {
    if x >= stride || y >= buf_h || w == 0 || h == 0 {
        return;
    }
    let x_end = x.saturating_add(w).min(stride) as usize;
    let y_end = y.saturating_add(h).min(buf_h) as usize;
    let x_start = x as usize;
    let stride_usize = stride as usize;
    for row in (y as usize)..y_end {
        let base = row * stride_usize;
        if let Some(slice) = buf.get_mut(base + x_start..base + x_end) {
            slice.fill(color);
        }
    }
}

#[allow(clippy::too_many_arguments)] // Clipped per-glyph alpha/subpixel/color blit.
fn blit_cached_glyph(
    buf: &mut [u32],
    stride: u32,
    buf_h: u32,
    cell_x: u32,
    cell_y: u32,
    cell_w: u32,
    cell_h: u32,
    cached: &CachedCellGlyph,
    fg: (u8, u8, u8),
    bg: (u8, u8, u8),
) {
    let clip_x0 = cell_x as i32;
    let clip_y0 = cell_y as i32;
    let clip_x1 = cell_x.saturating_add(cell_w).min(stride) as i32;
    let clip_y1 = cell_y.saturating_add(cell_h).min(buf_h) as i32;
    let stride_usize = stride as usize;

    for g in &cached.glyphs {
        let gx0 = clip_x0 + g.offset_x;
        let gy0 = clip_y0 + g.offset_y;
        let gw = g.width as i32;
        let gh = g.height as i32;

        let draw_x0 = gx0.max(clip_x0);
        let draw_y0 = gy0.max(clip_y0);
        let draw_x1 = (gx0 + gw).min(clip_x1);
        let draw_y1 = (gy0 + gh).min(clip_y1);
        if draw_x0 >= draw_x1 || draw_y0 >= draw_y1 {
            continue;
        }

        for py in draw_y0..draw_y1 {
            let sy = (py - gy0) as usize;
            let dst_row = (py as usize) * stride_usize;
            for px in draw_x0..draw_x1 {
                let sx = (px - gx0) as usize;
                let dst_idx = dst_row + (px as usize);
                match g.kind {
                    RasterKind::Mask => {
                        let alpha = g
                            .data
                            .get(sy * (g.width as usize) + sx)
                            .copied()
                            .unwrap_or(0);
                        if alpha == 0 {
                            continue;
                        }
                        if let Some(slot) = buf.get_mut(dst_idx) {
                            *slot = pack_rgb(blend_rgb(fg, bg, alpha));
                        }
                    }
                    RasterKind::SubpixelMask => {
                        let base = (sy * (g.width as usize) + sx) * 3;
                        let (Some(&ar), Some(&ag), Some(&ab)) =
                            (g.data.get(base), g.data.get(base + 1), g.data.get(base + 2))
                        else {
                            continue;
                        };
                        if ar == 0 && ag == 0 && ab == 0 {
                            continue;
                        }
                        if let Some(slot) = buf.get_mut(dst_idx) {
                            *slot = pack_rgb((
                                blend_channel(fg.0, bg.0, ar),
                                blend_channel(fg.1, bg.1, ag),
                                blend_channel(fg.2, bg.2, ab),
                            ));
                        }
                    }
                    RasterKind::ColorRgba => {
                        let base = (sy * (g.width as usize) + sx) * 4;
                        let (Some(&cr), Some(&cg), Some(&cb), Some(&ca)) = (
                            g.data.get(base),
                            g.data.get(base + 1),
                            g.data.get(base + 2),
                            g.data.get(base + 3),
                        ) else {
                            continue;
                        };
                        if ca == 0 {
                            continue;
                        }
                        if let Some(slot) = buf.get_mut(dst_idx) {
                            *slot = pack_rgb(blend_rgb((cr, cg, cb), bg, ca));
                        }
                    }
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_underline(
    buf: &mut [u32],
    stride: u32,
    buf_h: u32,
    x: u32,
    y: u32,
    w: u32,
    h: u32,
    style: u8,
    color: u32,
) {
    let thick = (h / 14).max(1);
    let base_y = y + h.saturating_sub(thick.saturating_add(1));
    match style {
        2 => {
            // Double underline
            fill_rect(
                buf,
                stride,
                buf_h,
                x,
                base_y.saturating_sub(thick + 1),
                w,
                thick,
                color,
            );
            fill_rect(buf, stride, buf_h, x, base_y, w, thick, color);
        }
        3 => {
            // Curly / wavy approximation
            for dx in 0..w {
                let offset = match (dx / 2) % 4 {
                    1 => 1u32,
                    3 => 0u32,
                    _ => 0u32,
                };
                let wave_y = if (dx / 2) % 4 == 1 {
                    base_y.saturating_sub(1)
                } else {
                    base_y + offset
                };
                fill_rect(buf, stride, buf_h, x + dx, wave_y, 1, thick, color);
            }
        }
        4 => {
            // Dotted
            let mut dx = 0;
            while dx < w {
                fill_rect(buf, stride, buf_h, x + dx, base_y, 1, thick, color);
                dx += 2;
            }
        }
        5 => {
            // Dashed
            let dash = (w / 3).max(2);
            let mut dx = 0;
            while dx < w {
                fill_rect(
                    buf,
                    stride,
                    buf_h,
                    x + dx,
                    base_y,
                    dash.min(w - dx),
                    thick,
                    color,
                );
                dx += dash + 2;
            }
        }
        _ => {
            fill_rect(buf, stride, buf_h, x, base_y, w, thick, color);
        }
    }
}

/// Draws core Unicode box-drawing (`U+2500..=U+257F`) and block elements (`U+2580..=U+259F`)
/// edge-to-edge so TUI borders connect seamlessly without inter-row gaps.
#[allow(clippy::too_many_arguments)]
fn try_draw_geometric_glyph(
    buf: &mut [u32],
    stride: u32,
    buf_h: u32,
    x: u32,
    y: u32,
    w: u32,
    h: u32,
    ch: char,
    fg: (u8, u8, u8),
    bg: (u8, u8, u8),
) -> bool {
    let fg_px = pack_rgb(fg);
    // Block elements & shades
    match ch {
        '█' => {
            fill_rect(buf, stride, buf_h, x, y, w, h, fg_px);
            return true;
        }
        '▀' => {
            fill_rect(buf, stride, buf_h, x, y, w, h / 2, fg_px);
            return true;
        }
        '▄' => {
            let top = h / 2;
            fill_rect(buf, stride, buf_h, x, y + top, w, h - top, fg_px);
            return true;
        }
        '▌' => {
            fill_rect(buf, stride, buf_h, x, y, w / 2, h, fg_px);
            return true;
        }
        '▐' => {
            let left = w / 2;
            fill_rect(buf, stride, buf_h, x + left, y, w - left, h, fg_px);
            return true;
        }
        '▔' => {
            let t = (h / 8).max(1);
            fill_rect(buf, stride, buf_h, x, y, w, t, fg_px);
            return true;
        }
        '▕' => {
            let t = (w / 8).max(1);
            fill_rect(buf, stride, buf_h, x + w - t, y, t, h, fg_px);
            return true;
        }
        '▁'..='▇' => {
            let eighths = (ch as u32) - ('▁' as u32) + 1;
            let bh = ((h * eighths) / 8).max(1);
            fill_rect(buf, stride, buf_h, x, y + h - bh, w, bh, fg_px);
            return true;
        }
        '▉'..='▏' => {
            let eighths = 8 - ((ch as u32) - ('█' as u32));
            let bw = ((w * eighths) / 8).max(1);
            fill_rect(buf, stride, buf_h, x, y, bw, h, fg_px);
            return true;
        }
        '░' => {
            fill_rect(
                buf,
                stride,
                buf_h,
                x,
                y,
                w,
                h,
                pack_rgb(blend_rgb(fg, bg, 64)),
            );
            return true;
        }
        '▒' => {
            fill_rect(
                buf,
                stride,
                buf_h,
                x,
                y,
                w,
                h,
                pack_rgb(blend_rgb(fg, bg, 128)),
            );
            return true;
        }
        '▓' => {
            fill_rect(
                buf,
                stride,
                buf_h,
                x,
                y,
                w,
                h,
                pack_rgb(blend_rgb(fg, bg, 192)),
            );
            return true;
        }
        _ => {}
    }

    // Light / heavy / rounded single-stroke box drawing: (left, right, up, down) weights (0=none, 1=light, 2=heavy)
    let light = (h / 16).max(1);
    let heavy = (light * 2).min(w.min(h) / 2).max(light + 1);
    if matches!(ch, '╭' | '╮' | '╰' | '╯') {
        draw_rounded_corner(
            buf,
            stride,
            buf_h,
            x,
            y,
            w,
            h,
            light,
            matches!(ch, '╭' | '╰'),
            matches!(ch, '╭' | '╮'),
            fg,
            bg,
        );
        return true;
    }
    let stroke = match ch {
        '─' => Some((1, 1, 0, 0)),
        '━' => Some((2, 2, 0, 0)),
        '│' => Some((0, 0, 1, 1)),
        '┃' => Some((0, 0, 2, 2)),
        '┌' => Some((0, 1, 0, 1)),
        '┏' => Some((0, 2, 0, 2)),
        '┐' => Some((1, 0, 0, 1)),
        '┓' => Some((2, 0, 0, 2)),
        '└' => Some((0, 1, 1, 0)),
        '┗' => Some((0, 2, 2, 0)),
        '┘' => Some((1, 0, 1, 0)),
        '┛' => Some((2, 0, 2, 0)),
        '├' => Some((0, 1, 1, 1)),
        '┣' => Some((0, 2, 2, 2)),
        '┤' => Some((1, 0, 1, 1)),
        '┫' => Some((2, 0, 2, 2)),
        '┬' => Some((1, 1, 0, 1)),
        '┳' => Some((2, 2, 0, 2)),
        '┴' => Some((1, 1, 1, 0)),
        '┻' => Some((2, 2, 2, 0)),
        '┼' => Some((1, 1, 1, 1)),
        '╋' => Some((2, 2, 2, 2)),
        '╴' => Some((1, 0, 0, 0)),
        '╵' => Some((0, 0, 1, 0)),
        '╶' => Some((0, 1, 0, 0)),
        '╷' => Some((0, 0, 0, 1)),
        '╸' => Some((2, 0, 0, 0)),
        '╹' => Some((0, 0, 2, 0)),
        '╺' => Some((0, 2, 0, 0)),
        '╻' => Some((0, 0, 0, 2)),
        _ => None,
    };
    if let Some((l, r, u, d)) = stroke {
        let th = |weight: u8| if weight == 2 { heavy } else { light };
        let cx = x + w / 2;
        let cy = y + h / 2;
        if l > 0 {
            let t = th(l);
            let y0 = cy.saturating_sub(t / 2);
            let end_x = cx + t.div_ceil(2);
            fill_rect(buf, stride, buf_h, x, y0, end_x.saturating_sub(x), t, fg_px);
        }
        if r > 0 {
            let t = th(r);
            let y0 = cy.saturating_sub(t / 2);
            let x0 = cx.saturating_sub(t / 2);
            fill_rect(
                buf,
                stride,
                buf_h,
                x0,
                y0,
                (x + w).saturating_sub(x0),
                t,
                fg_px,
            );
        }
        if u > 0 {
            let t = th(u);
            let x0 = cx.saturating_sub(t / 2);
            let end_y = cy + t.div_ceil(2);
            fill_rect(buf, stride, buf_h, x0, y, t, end_y.saturating_sub(y), fg_px);
        }
        if d > 0 {
            let t = th(d);
            let x0 = cx.saturating_sub(t / 2);
            let y0 = cy.saturating_sub(t / 2);
            fill_rect(
                buf,
                stride,
                buf_h,
                x0,
                y0,
                t,
                (y + h).saturating_sub(y0),
                fg_px,
            );
        }
        return true;
    }

    // Dashed box lines
    let cx = x + w / 2;
    let cy = y + h / 2;
    match ch {
        '┄' | '┈' => {
            let y0 = cy.saturating_sub(light / 2);
            let seg = (w / 3).max(1);
            let mut dx = 0;
            while dx < w {
                fill_rect(
                    buf,
                    stride,
                    buf_h,
                    x + dx,
                    y0,
                    seg.min(w - dx),
                    light,
                    fg_px,
                );
                dx += seg + 1;
            }
            return true;
        }
        '┆' | '┊' => {
            let x0 = cx.saturating_sub(light / 2);
            let seg = (h / 3).max(1);
            let mut dy = 0;
            while dy < h {
                fill_rect(
                    buf,
                    stride,
                    buf_h,
                    x0,
                    y + dy,
                    light,
                    seg.min(h - dy),
                    fg_px,
                );
                dy += seg + 1;
            }
            return true;
        }
        '═' | '║' | '╔' | '╗' | '╚' | '╝' | '╠' | '╣' | '╦' | '╩' | '╬' => {
            let gap = (light * 2).min(w.min(h) / 3).max(2);
            let left_x = cx.saturating_sub(gap / 2 + light);
            let right_x = cx + gap.div_ceil(2);
            let top_y = cy.saturating_sub(gap / 2 + light);
            let bot_y = cy + gap.div_ceil(2);
            let has_l = matches!(ch, '═' | '╗' | '╝' | '╣' | '╦' | '╩' | '╬');
            let has_r = matches!(ch, '═' | '╔' | '╚' | '╠' | '╦' | '╩' | '╬');
            let has_u = matches!(ch, '║' | '╚' | '╝' | '╠' | '╣' | '╩' | '╬');
            let has_d = matches!(ch, '║' | '╔' | '╗' | '╠' | '╣' | '╦' | '╬');
            if has_l {
                fill_rect(
                    buf,
                    stride,
                    buf_h,
                    x,
                    top_y,
                    right_x + light - x,
                    light,
                    fg_px,
                );
                fill_rect(
                    buf,
                    stride,
                    buf_h,
                    x,
                    bot_y,
                    right_x + light - x,
                    light,
                    fg_px,
                );
            }
            if has_r {
                fill_rect(
                    buf,
                    stride,
                    buf_h,
                    left_x,
                    top_y,
                    (x + w).saturating_sub(left_x),
                    light,
                    fg_px,
                );
                fill_rect(
                    buf,
                    stride,
                    buf_h,
                    left_x,
                    bot_y,
                    (x + w).saturating_sub(left_x),
                    light,
                    fg_px,
                );
            }
            if has_u {
                fill_rect(
                    buf,
                    stride,
                    buf_h,
                    left_x,
                    y,
                    light,
                    bot_y + light - y,
                    fg_px,
                );
                fill_rect(
                    buf,
                    stride,
                    buf_h,
                    right_x,
                    y,
                    light,
                    bot_y + light - y,
                    fg_px,
                );
            }
            if has_d {
                fill_rect(
                    buf,
                    stride,
                    buf_h,
                    left_x,
                    top_y,
                    light,
                    (y + h).saturating_sub(top_y),
                    fg_px,
                );
                fill_rect(
                    buf,
                    stride,
                    buf_h,
                    right_x,
                    top_y,
                    light,
                    (y + h).saturating_sub(top_y),
                    fg_px,
                );
            }
            return true;
        }
        _ => {}
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::color_to_u32;
    use ratatui::style::Color;

    #[test]
    fn decode_color_matches_wire_encoding() {
        let fg = (10, 20, 30);
        let bg = (40, 50, 60);
        assert_eq!(decode_color(color_to_u32(Color::Reset), true, fg, bg), fg);
        assert_eq!(decode_color(color_to_u32(Color::Reset), false, fg, bg), bg);
        assert_eq!(
            decode_color(color_to_u32(Color::Rgb(0x12, 0x34, 0x56)), true, fg, bg),
            (0x12, 0x34, 0x56)
        );
        assert_eq!(
            decode_color(color_to_u32(Color::Red), true, fg, bg),
            ANSI_16[1]
        );
        assert_eq!(
            decode_color(color_to_u32(Color::Indexed(196)), true, fg, bg),
            (255, 0, 0)
        );
        assert_eq!(
            decode_color(color_to_u32(Color::Indexed(232)), true, fg, bg),
            (8, 8, 8)
        );
    }

    #[test]
    fn geometric_glyph_draws_seamless_borders_and_blocks() {
        let mut buf = vec![0u32; 8 * 16];
        assert!(try_draw_geometric_glyph(
            &mut buf,
            8,
            16,
            0,
            0,
            8,
            16,
            '█',
            (255, 255, 255),
            (0, 0, 0)
        ));
        assert!(buf.iter().all(|&px| px == 0x00FF_FFFF));

        buf.fill(0);
        assert!(try_draw_geometric_glyph(
            &mut buf,
            8,
            16,
            0,
            0,
            8,
            16,
            '│',
            (0x11, 0x22, 0x33),
            (0, 0, 0)
        ));
        // Connects top pixel row to bottom pixel row with zero gap.
        assert_eq!(buf[4], 0x0011_2233);
        assert_eq!(buf[15 * 8 + 4], 0x0011_2233);
        assert!(!try_draw_geometric_glyph(
            &mut buf,
            8,
            16,
            0,
            0,
            8,
            16,
            'A',
            (255, 255, 255),
            (0, 0, 0)
        ));
    }

    #[test]
    fn rounded_corners_draw_smooth_arcs_connected_to_cell_edges() {
        for ch in ['╭', '╮', '╰', '╯'] {
            let mut buf = vec![0u32; 12 * 24];
            assert!(try_draw_geometric_glyph(
                &mut buf,
                12,
                24,
                0,
                0,
                12,
                24,
                ch,
                (0xFF, 0xFF, 0xFF),
                (0, 0, 0),
            ));
            assert!(buf.iter().any(|&px| px != 0), "corner {ch} drew no pixels");
            // Outer extreme corner pixel must stay clear background for a rounded arc.
            let outer_idx = match ch {
                '╭' => 0,
                '╮' => 11,
                '╰' => 23 * 12,
                '╯' => 23 * 12 + 11,
                _ => unreachable!(),
            };
            assert_eq!(buf[outer_idx], 0, "outer corner of {ch} should be rounded");
        }
    }

    #[test]
    fn preedit_keeps_the_caret_and_complete_graphemes_in_narrow_views() {
        let mut preedit = ImePreedit {
            text: "中文e\u{301}输入".into(),
            cursor_bytes: Some((usize::MAX, usize::MAX)),
        };
        assert!(preedit.line(0, 0).is_none());
        let line = preedit.line(19, 5).unwrap();
        assert_eq!(line.visible, "e\u{301}输入");
        assert_eq!((line.start, line.caret), (0, 5));

        // The reported byte is inside the combining mark. Snap to the start
        // of the grapheme instead of splitting the mark from its base.
        let offset = "中文e".len() + 1;
        preedit.cursor_bytes = Some((offset, offset));
        let line = preedit.line(10, 8).unwrap();
        assert_eq!(line.visible, "中文e\u{301}输");
        assert_eq!((line.start, line.caret), (1, 5));

        preedit.cursor_bytes = Some((1, 1));
        let line = preedit.line(2, 3).unwrap();
        assert_eq!(line.visible, "中");
        assert_eq!((line.start, line.caret), (1, 1));
        assert!(preedit.line(4, 1).unwrap().visible.is_empty());
    }

    #[test]
    fn preedit_keeps_the_visible_suffix_at_the_end_of_a_long_phrase() {
        let text = "甲乙丙丁戊己庚辛壬癸";
        let mut preedit = ImePreedit {
            text: text.into(),
            cursor_bytes: None,
        };
        for (index, _) in text.char_indices().chain([(text.len(), ' ')]) {
            preedit.cursor_bytes = Some((index, index));
            for width in 1..=24 {
                let line = preedit.line(18, width).unwrap();
                assert!(line.caret <= width);
                assert!(line.start + line.visible.width() <= width);
                assert!(line.visible.width().is_multiple_of(2));
                if width >= 2 && index >= 3 {
                    assert!(line.visible.contains(&text[index - 3..index]));
                }
            }
        }
    }

    #[test]
    fn ime_cursor_override_anchors_ime_when_frame_cursor_is_hidden() {
        let mut renderer = GridRenderer::new(&crate::config::GuiConfig::default(), 1.0, true);
        let (cw, ch) = renderer.cell_size();
        let cols = 40u16;
        let rows = 10u16;
        let width_px = u32::from(cols) * cw;
        let height_px = u32::from(rows) * ch;
        let mut target = vec![0u32; (width_px * height_px) as usize];
        let buf = ratatui::buffer::Buffer::empty(ratatui::layout::Rect::new(0, 0, cols, rows));
        let frame = FrameData::from_ratatui_buffer_with_hyperlinks(&buf, None, &[]);

        let anchor = (12u16, 9u16);
        let rect = renderer
            .render(
                &frame,
                Some(anchor),
                &ImePreedit::default(),
                width_px,
                height_px,
                &mut target,
            )
            .expect("ime rect should be reported from ime_cursor");
        assert_eq!(rect.x, (u32::from(anchor.0) * cw) as i32);
        assert_eq!(rect.y, (u32::from(anchor.1) * ch) as i32);

        let blank = target.clone();
        let preedit = ImePreedit {
            text: "搜索".to_string(),
            cursor_bytes: None,
        };
        let preedit_rect = renderer
            .render(
                &frame,
                Some(anchor),
                &preedit,
                width_px,
                height_px,
                &mut target,
            )
            .expect("preedit rect should be reported at search bar anchor");
        assert_eq!(preedit_rect.y, (u32::from(anchor.1) * ch) as i32);
        assert!(preedit_rect.x >= (u32::from(anchor.0) * cw) as i32);

        let long = "请在左侧窗口输入中文".repeat(5);
        let preedit = ImePreedit {
            cursor_bytes: Some((long.len(), long.len())),
            text: long,
        };
        let rect = renderer
            .render(
                &frame,
                Some((cols - 1, rows - 1)),
                &preedit,
                width_px,
                height_px,
                &mut target,
            )
            .unwrap();
        assert!(rect.x as u32 + rect.width <= width_px);
        assert!(rect.y as u32 + rect.height <= height_px);
        assert_eq!(rect.x as u32, width_px - 2);
        assert_ne!(target, blank);

        // A cancelled composition must leave no underline or caret on the
        // previous row, even if the frame's terminal cells never changed.
        renderer.render(
            &frame,
            Some((0, 0)),
            &ImePreedit::default(),
            width_px,
            height_px,
            &mut target,
        );
        assert_eq!(target, blank);
    }
}
