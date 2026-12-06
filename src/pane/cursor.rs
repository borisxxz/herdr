use std::time::{Duration, Instant};

use super::terminal::TerminalCursorState;

pub(crate) const CURSOR_POSITION_SETTLE: Duration = Duration::from_millis(20);
const CURSOR_POSITION_MAX_HOLD: Duration = Duration::from_millis(100);

/// 用户输入回显的时间窗：写入 PTY 后这么久以内，同行右移按回显对待（#5595）。
const INPUT_ECHO_WINDOW: Duration = Duration::from_millis(150);
/// 同一窗口内连续写入的累加时限，过期后重新开始累计。
const INPUT_ECHO_ACCUMULATE: Duration = Duration::from_millis(250);

/// 最近一次用户输入写入 PTY 的回显预报：写入时刻与该输入预期占用的显示列数。
/// 输入转发路径（PaneRuntime::try_send_bytes）在 server 线程记录，settle 状态机
/// 在输出处理线程读取，内部用锁互斥。
#[derive(Debug, Default)]
pub(crate) struct InputEchoStamp {
    inner: std::sync::Mutex<Option<(Instant, u16)>>,
}

impl InputEchoStamp {
    /// 记录一次输入写入。短时间内的连续写入（IME 分段上屏、多段粘贴）把预期
    /// 列数累加到同一窗口；窗口过期后重新开始累计。0 列输入（方向键、鼠标上报、
    /// 单独 Esc 等）不刷新时间戳，避免延长旧的回显列数预算。
    pub(crate) fn record(&self, at: Instant, columns: u16) {
        if columns == 0 {
            return;
        }
        if let Ok(mut guard) = self.inner.lock() {
            match guard.as_mut() {
                Some(entry) if at.duration_since(entry.0) <= INPUT_ECHO_ACCUMULATE => {
                    entry.0 = at;
                    entry.1 = entry.1.saturating_add(columns);
                }
                _ => *guard = Some((at, columns)),
            }
        }
    }

    /// 窗口内则返回预期显示列数，过期返回 None。
    pub(crate) fn recent(&self, now: Instant, max_age: Duration) -> Option<u16> {
        let guard = self.inner.lock().ok()?;
        let (at, columns) = guard.as_ref()?;
        if now.duration_since(*at) <= max_age {
            Some(*columns)
        } else {
            None
        }
    }
}

/// 估算一段 PTY 输入字节上屏后的显示宽度（列数）：转义序列与控制字符占 0 列，
/// 其余字符按 Unicode 显示宽度（CJK 全宽算 2）。只用于回显预报的窗口上限，
/// 不要求逐字符精确。
///
/// `ESC [`（CSI）到 `0x40..=0x7E` 结束（括号粘贴 `ESC [ 200 ~` / `ESC [ 201 ~`、
/// 鼠标上报 `ESC [ < … M`）；`ESC O`（SS3）跳过紧随的一个 ASCII 字符；
/// `ESC ]`（OSC）及 `ESC P`/`_`/`^`/`X`（DCS/APC/PM/SOS）到 BEL（`0x07`）或
/// ST（`ESC \`）结束，避免把剪贴板/终端应答负载误算为显示列数；其余 `ESC` 序列
/// 跳过中间字节 `0x20..=0x2F` 并在 `0x30..=0x7E` 结束。若 `ESC` 后紧跟非 ASCII
/// 字符（例如单独按 Esc 后同批上屏中文），退出转义并按普通字符计宽。
pub(crate) fn pty_input_display_columns(bytes: &[u8]) -> u16 {
    #[derive(Clone, Copy)]
    enum EscState {
        Ground,
        Escape,
        Csi,
        Ss3,
        StringSeq,
        StringSeqEsc,
    }

    let text = String::from_utf8_lossy(bytes);
    let mut columns: u16 = 0;
    let mut state = EscState::Ground;
    for ch in text.chars() {
        match state {
            EscState::Ground => {
                if ch == '\u{1b}' {
                    state = EscState::Escape;
                } else if !ch.is_control() {
                    columns = columns.saturating_add(
                        unicode_width::UnicodeWidthChar::width(ch).unwrap_or(0) as u16,
                    );
                }
            }
            EscState::Escape => match ch {
                '[' => state = EscState::Csi,
                'O' => state = EscState::Ss3,
                ']' | 'P' | '_' | '^' | 'X' => state = EscState::StringSeq,
                '\u{1b}' => state = EscState::Escape,
                '\u{20}'..='\u{2f}' => {}
                '\u{30}'..='\u{7e}' | '\u{7}' => state = EscState::Ground,
                _ if ch.is_control() => state = EscState::Ground,
                _ => {
                    state = EscState::Ground;
                    columns = columns.saturating_add(
                        unicode_width::UnicodeWidthChar::width(ch).unwrap_or(0) as u16,
                    );
                }
            },
            EscState::Csi => {
                if ch == '\u{1b}' {
                    state = EscState::Escape;
                } else if ('\u{40}'..='\u{7e}').contains(&ch) {
                    state = EscState::Ground;
                }
            }
            EscState::Ss3 => {
                if ch == '\u{1b}' {
                    state = EscState::Escape;
                } else {
                    state = EscState::Ground;
                    if !ch.is_ascii() && !ch.is_control() {
                        columns = columns.saturating_add(
                            unicode_width::UnicodeWidthChar::width(ch).unwrap_or(0) as u16,
                        );
                    }
                }
            }
            EscState::StringSeq => {
                if ch == '\u{7}' {
                    state = EscState::Ground;
                } else if ch == '\u{1b}' {
                    state = EscState::StringSeqEsc;
                }
            }
            EscState::StringSeqEsc => {
                if ch == '\\' {
                    state = EscState::Ground;
                } else if ch != '\u{1b}' {
                    state = EscState::StringSeq;
                }
            }
        }
    }
    columns
}

#[derive(Debug, Default)]
pub(crate) struct DecscusrTracker {
    state: DecscusrParseState,
    cursor_shape_overridden: bool,
}

#[derive(Debug, Default)]
enum DecscusrParseState {
    #[default]
    Ground,
    Escape,
    Csi {
        first_param: Option<u16>,
        collecting_first_param: bool,
        has_space_intermediate: bool,
    },
}

impl DecscusrTracker {
    pub(crate) fn observe(&mut self, mut bytes: &[u8]) {
        while !bytes.is_empty() {
            if matches!(self.state, DecscusrParseState::Ground) {
                let Some(escape) = bytes.iter().position(|&byte| byte == 0x1b) else {
                    return;
                };
                bytes = &bytes[escape..];
            }
            self.observe_byte(bytes[0]);
            bytes = &bytes[1..];
        }
    }

    fn observe_byte(&mut self, byte: u8) {
        match &mut self.state {
            DecscusrParseState::Ground => {
                if byte == 0x1b {
                    self.state = DecscusrParseState::Escape;
                }
            }
            DecscusrParseState::Escape => {
                self.state = if byte == b'[' {
                    DecscusrParseState::Csi {
                        first_param: None,
                        collecting_first_param: true,
                        has_space_intermediate: false,
                    }
                } else if byte == 0x1b {
                    DecscusrParseState::Escape
                } else {
                    DecscusrParseState::Ground
                };
            }
            DecscusrParseState::Csi {
                first_param,
                collecting_first_param,
                has_space_intermediate,
            } => {
                if byte == 0x1b {
                    self.state = DecscusrParseState::Escape;
                } else if byte.is_ascii_digit() && *collecting_first_param {
                    let digit = u16::from(byte - b'0');
                    *first_param = Some(first_param.unwrap_or(0).saturating_mul(10) + digit);
                } else if byte == b';' || byte == b':' {
                    *collecting_first_param = false;
                } else if byte == b' ' {
                    *has_space_intermediate = true;
                    *collecting_first_param = false;
                } else if (0x40..=0x7e).contains(&byte) {
                    if byte == b'q' && *has_space_intermediate {
                        let param = first_param.unwrap_or(0);
                        if param <= 6 {
                            self.cursor_shape_overridden = param != 0;
                        }
                    }
                    self.state = DecscusrParseState::Ground;
                } else if !(0x20..=0x3f).contains(&byte) {
                    self.state = DecscusrParseState::Ground;
                }
            }
        }
    }

    pub(crate) fn cursor_shape_overridden(&self) -> bool {
        self.cursor_shape_overridden
    }
}

#[derive(Debug, Default)]
pub(crate) struct CursorPositionSettleState {
    settled: Option<TerminalCursorState>,
    candidate: Option<TerminalCursorState>,
    pending_since: Option<Instant>,
    candidate_since: Option<Instant>,
    /// True when this candidate jumped away from the settled caret (a different
    /// row, or a large same-row column move).
    ///
    /// Those are the shape of a redraw parking the cursor on a temporary cell,
    /// so they are held for the max window before being shown. Ordinary caret
    /// steps are small and same-row, and settle on the normal window.
    candidate_jump: bool,
    input_echo: Option<std::sync::Arc<InputEchoStamp>>,
}

impl CursorPositionSettleState {
    pub(crate) fn observe(&mut self, current: Option<TerminalCursorState>, now: Instant) {
        // A return to the caret's position or row ends the redraw hold, even
        // when typing advanced its column. Otherwise the accumulated typing
        // deadline can settle a later repair cell and anchor redraws there.
        if let (Some(candidate), Some(since)) = (self.candidate, self.candidate_since) {
            let expired = now.duration_since(since) >= self.candidate_hold();
            let restored = self.settled.zip(current).is_some_and(|(settled, current)| {
                settled.visible
                    && current.visible
                    && (candidate.visible || !expired)
                    && (same_cursor_position(settled, current)
                        || (candidate.y != settled.y && current.y == settled.y && !expired))
            });
            if restored {
                self.settle(current);
                return;
            }
            // Preserve an eligible caret before a later redraw moves it away.
            if expired {
                self.settle(Some(candidate));
            }
        }
        let Some(current) = current else {
            self.settle(None);
            return;
        };
        if !current.visible {
            // A PTY can briefly hide a stationary caret during a redraw.
            // Keep the last visible cell until the existing max hold expires.
            if self.candidate.is_some_and(|candidate| {
                !candidate.visible && same_cursor_position(candidate, current)
            }) {
                return;
            }
            if self.candidate.is_none()
                && self.settled.is_some_and(|settled| {
                    settled.visible && same_cursor_position(settled, current)
                })
            {
                self.candidate = Some(current);
                self.pending_since = Some(now);
                self.candidate_since = Some(now);
                return;
            }
            self.settle(Some(current));
            return;
        }
        if self.candidate.is_some_and(|candidate| !candidate.visible) {
            self.settle(self.settled);
        }
        let Some(settled) = self.settled else {
            self.settle(Some(current));
            return;
        };
        if same_cursor_position(settled, current) && settled.visible {
            self.settle(Some(current));
            return;
        }

        let Some(candidate) = self.candidate else {
            self.candidate = Some(current);
            self.pending_since = Some(now);
            self.candidate_since = Some(now);
            self.candidate_jump =
                is_jump(settled, current) && !self.echo_covers(&settled, &current, now);
            return;
        };

        let pending_since = self.pending_since.unwrap_or(now);
        if now.duration_since(pending_since) >= CURSOR_POSITION_MAX_HOLD {
            self.settle(Some(current));
        } else {
            if !same_cursor_position(candidate, current) {
                self.candidate_since = Some(now);
                self.candidate_jump =
                    is_jump(settled, current) && !self.echo_covers(&settled, &current, now);
            }
            self.candidate = Some(current);
        }
    }

    pub(crate) fn reported_cursor(
        &self,
        current: Option<TerminalCursorState>,
        now: Instant,
    ) -> Option<TerminalCursorState> {
        let current = current?;
        let Some(candidate) = self.candidate else {
            return Some(current);
        };
        let candidate_since = self.candidate_since.unwrap_or(now);
        let pending_since = self.pending_since.unwrap_or(now);
        // A jump-shaped candidate is treated as a redraw park until proven
        // otherwise, so it waits for the max window. An ordinary caret step only
        // waits the normal settle window; the max hold bounds either case.
        if now.duration_since(candidate_since) >= self.candidate_hold()
            || now.duration_since(pending_since) >= CURSOR_POSITION_MAX_HOLD
        {
            return Some(TerminalCursorState {
                visible: current.visible && candidate.visible,
                shape: current.shape,
                ..candidate
            });
        }
        self.settled
            .map(|settled| TerminalCursorState {
                visible: settled.visible
                    && (current.visible
                        || (!candidate.visible && same_cursor_position(candidate, current))),
                shape: current.shape,
                ..settled
            })
            .or(Some(TerminalCursorState {
                visible: false,
                shape: current.shape,
                ..candidate
            }))
    }

    pub(crate) fn pending(&self) -> bool {
        self.candidate.is_some()
    }

    pub(crate) fn render_delay(&self) -> Option<Duration> {
        self.pending().then(|| self.candidate_hold())
    }

    fn candidate_hold(&self) -> Duration {
        if self.candidate_jump || self.candidate.is_some_and(|candidate| !candidate.visible) {
            CURSOR_POSITION_MAX_HOLD
        } else {
            CURSOR_POSITION_SETTLE
        }
    }

    /// 附加输入回显预报（生产路径由 GhosttyPaneTerminal 构造时装配）。
    pub(crate) fn set_input_echo(&mut self, stamp: std::sync::Arc<InputEchoStamp>) {
        self.input_echo = Some(stamp);
    }

    /// 打字回显豁免（#5595）：紧随用户输入的同行向右前进是回显推动的光标，
    /// 不是重绘停泊——两个 CJK 字符一次上屏前进 4 列，会被 is_jump 的 >2 列
    /// 阈值误判为跳形移动。只豁免同行右移且增量不超过该输入预期显示宽度的
    /// 情形；换行、后退、超宽与无近期输入的移动保持 jump 判定，#4303 的重绘
    /// 停泊保护不回退。
    fn echo_covers(
        &self,
        settled: &TerminalCursorState,
        current: &TerminalCursorState,
        now: Instant,
    ) -> bool {
        let Some(stamp) = self.input_echo.as_ref() else {
            return false;
        };
        let Some(columns) = stamp.recent(now, INPUT_ECHO_WINDOW) else {
            return false;
        };
        current.y == settled.y && current.x > settled.x && current.x - settled.x <= columns
    }

    fn settle(&mut self, cursor: Option<TerminalCursorState>) {
        let input_echo = self.input_echo.take();
        *self = Self {
            settled: cursor,
            input_echo,
            ..Self::default()
        };
    }
}

fn same_cursor_position(left: TerminalCursorState, right: TerminalCursorState) -> bool {
    left.x == right.x && left.y == right.y
}

/// A cursor move that changes row, or jumps more than a couple of columns, is
/// the shape of a redraw parking the cursor rather than an ordinary caret step.
fn is_jump(settled: TerminalCursorState, current: TerminalCursorState) -> bool {
    current.y != settled.y || current.x.abs_diff(settled.x) > 2
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_decscusr_matches_bytewise(chunks: &[&[u8]]) {
        let mut optimized = DecscusrTracker::default();
        let mut bytewise = DecscusrTracker::default();
        for chunk in chunks {
            optimized.observe(chunk);
            for &byte in *chunk {
                bytewise.observe_byte(byte);
            }
            assert_eq!(
                optimized.cursor_shape_overridden(),
                bytewise.cursor_shape_overridden(),
                "chunks: {chunks:?}"
            );
            // Compare the complete parser state, including incomplete CSI parameters.
            assert_eq!(
                format!("{:?}", optimized.state),
                format!("{:?}", bytewise.state),
                "chunks: {chunks:?}"
            );
        }
    }

    #[test]
    fn decscusr_bulk_search_matches_bytewise_control_sequences_and_splits() {
        let cases: &[&[u8]] = &[
            b"",
            b"plain text\n\twithout escapes",
            b"text\x1b[1 qmore\x1b[0 qend",
            b"\x1b[ q\x1b[2 q\x1b[3 q\x1b[4 q\x1b[5 q\x1b[6 q\x1b[7 q",
            b"\x1b\x1b[1 q\x1b[2;9 q\x1b[0:4 q",
            b"\x1b[1q\x1b[? q\x1b[12$ q\x1b[1\x00 q\x1b[2\xff q",
            b"\x1b[12\x1b[5 q\x1b]0;title\x07\x1bPdata\x1b\\",
            b"\x1b[1 q\x1b",
            b"\x1b[1 q\x1b[",
            b"\x1b[1 q\x1b[0 ",
        ];
        for &bytes in cases {
            for split in 0..=bytes.len() {
                assert_decscusr_matches_bytewise(&[&bytes[..split], &[], &bytes[split..]]);
            }
            let chunks: Vec<_> = bytes.chunks(1).collect();
            assert_decscusr_matches_bytewise(&chunks);
        }
    }

    #[test]
    fn decscusr_bulk_search_matches_bytewise_all_byte_values() {
        let all_bytes: Vec<u8> = (0..=255).collect();
        for split in 0..=all_bytes.len() {
            assert_decscusr_matches_bytewise(&[&all_bytes[..split], &all_bytes[split..]]);
        }
        // Exercise every possible byte in ground, escape, and partial CSI states.
        let prefixes: &[&[u8]] = &[b"", b"\x1b", b"\x1b[", b"\x1b[2", b"\x1b[0 ", b"\x1b[2;"];
        for &prefix in prefixes {
            for byte in 0..=255u8 {
                let mut bytes = b"\x1b[1 q".to_vec();
                bytes.extend_from_slice(prefix);
                bytes.push(byte);
                bytes.extend_from_slice(b" qtext\x1b[0 q\x1b[6 q");
                for split in 0..=bytes.len() {
                    assert_decscusr_matches_bytewise(&[&bytes[..split], &bytes[split..]]);
                }
            }
        }
    }

    fn cursor(x: u16, y: u16, visible: bool, shape: u8) -> TerminalCursorState {
        TerminalCursorState {
            x,
            y,
            visible,
            shape,
        }
    }

    #[test]
    fn cursor_settle_holds_position_change_until_quiet_window() {
        let now = Instant::now();
        let mut settle = CursorPositionSettleState::default();
        settle.observe(Some(cursor(1, 0, true, 0)), now);
        settle.observe(Some(cursor(20, 5, true, 0)), now + Duration::from_millis(1));

        let reported = settle
            .reported_cursor(Some(cursor(20, 5, true, 0)), now + Duration::from_millis(2))
            .unwrap();

        assert_eq!((reported.x, reported.y), (1, 0));
    }

    #[test]
    fn cursor_settle_adopts_position_change_after_quiet_window() {
        let now = Instant::now();
        let mut settle = CursorPositionSettleState::default();
        settle.observe(Some(cursor(1, 0, true, 0)), now);
        settle.observe(Some(cursor(2, 0, true, 0)), now + Duration::from_millis(1));

        let reported = settle
            .reported_cursor(
                Some(cursor(2, 0, true, 0)),
                now + CURSOR_POSITION_SETTLE + Duration::from_millis(1),
            )
            .unwrap();

        assert_eq!((reported.x, reported.y), (2, 0));
    }

    #[test]
    fn cursor_settle_keeps_previous_caret_during_next_system_conpty_redraw() {
        let now = Instant::now();
        let caret = cursor(2, 12, true, 0);
        for (next_caret, repair) in [
            (cursor(3, 12, true, 0), cursor(0, 10, true, 0)),
            (cursor(20, 12, true, 0), cursor(0, 10, true, 0)),
            (cursor(2, 13, true, 0), cursor(0, 10, true, 0)),
            (cursor(2, 13, true, 0), cursor(0, 12, true, 0)),
        ] {
            let mut settle = CursorPositionSettleState::default();
            settle.observe(Some(caret), now);
            settle.observe(Some(next_caret), now + Duration::from_millis(1));

            // Preserve real typing, Home/End, and row moves before the next
            // ConPTY redraw parks briefly at its repair cell.
            settle.observe(Some(repair), now + Duration::from_millis(160));
            assert_eq!(
                settle.reported_cursor(Some(repair), now + Duration::from_millis(161)),
                Some(next_caret)
            );
            settle.observe(Some(next_caret), now + Duration::from_millis(170));
            assert_eq!(
                settle.reported_cursor(Some(next_caret), now + Duration::from_millis(171)),
                Some(next_caret)
            );
        }
    }

    #[test]
    fn cursor_settle_recovers_from_a_late_restore_during_continuous_redraws() {
        let now = Instant::now();
        let caret = cursor(6, 9, true, 0);
        let park = cursor(0, 7, true, 0);
        for (restored, first_restore) in [
            (caret, 161),
            (cursor(7, 9, true, 0), 71),
            (cursor(30, 9, true, 0), 71),
        ] {
            let mut settle = CursorPositionSettleState::default();
            settle.observe(Some(caret), now);
            settle.observe(Some(park), now + Duration::from_millis(1));

            // Exact restoration can miss the max hold. A changed column only
            // restores the old row while the new row is still provisional.
            for ms in (first_restore..first_restore + 1800).step_by(30) {
                let restored_at = now + Duration::from_millis(ms);
                settle.observe(Some(restored), restored_at);
                assert_eq!(
                    settle.reported_cursor(Some(restored), restored_at),
                    Some(restored),
                    "the repair cell must not become the anchor for later redraws"
                );
                settle.observe(Some(park), restored_at + Duration::from_millis(20));
            }
        }
    }

    #[test]
    fn cursor_settle_keeps_typing_deadlines_from_adopting_redraw_positions() {
        let now = Instant::now();
        let mut settle = CursorPositionSettleState::default();
        let park = cursor(0, 37, true, 0);
        settle.observe(Some(cursor(3, 39, true, 0)), now);
        settle.observe(Some(cursor(4, 39, true, 0)), now + Duration::from_millis(1));

        // Fast typing advances the caret while redraws briefly visit another
        // row. A burst's max deadline can fall on one of those repair writes.
        for step in 0..60 {
            let parked_at = now + Duration::from_millis(11 + step * 30);
            settle.observe(Some(park), parked_at);
            assert_eq!(
                settle.reported_cursor(Some(park), parked_at).unwrap().y,
                39,
                "a fresh repair position must not inherit the typing deadline"
            );
            let caret = cursor(6 + step as u16 * 2, 39, true, 0);
            settle.observe(Some(caret), parked_at + Duration::from_millis(10));
        }
    }

    #[test]
    fn cursor_settle_restarts_quiet_window_when_candidate_moves() {
        let now = Instant::now();
        let mut settle = CursorPositionSettleState::default();
        let initial = cursor(1, 0, true, 0);
        let latest = cursor(3, 0, true, 0);
        settle.observe(Some(initial), now);
        settle.observe(Some(cursor(2, 0, true, 0)), now + Duration::from_millis(1));
        settle.observe(Some(latest), now + Duration::from_millis(19));
        assert_eq!(
            settle.reported_cursor(Some(latest), now + Duration::from_millis(22)),
            Some(initial)
        );
        assert_eq!(
            settle.reported_cursor(Some(latest), now + Duration::from_millis(39)),
            Some(latest)
        );
    }

    #[test]
    fn cursor_settle_caps_continuous_position_changes_from_first_pending_time() {
        let now = Instant::now();
        let mut settle = CursorPositionSettleState::default();
        settle.observe(Some(cursor(1, 0, true, 0)), now);
        settle.observe(Some(cursor(2, 0, true, 0)), now + Duration::from_millis(1));
        for ms in (11..=91).step_by(10) {
            settle.observe(
                Some(cursor(ms as u16, 0, true, 0)),
                now + Duration::from_millis(ms),
            );
        }
        settle.observe(
            Some(cursor(3, 0, true, 0)),
            now + CURSOR_POSITION_MAX_HOLD + Duration::from_millis(1),
        );

        assert!(!settle.pending());
        assert_eq!(
            settle.reported_cursor(
                Some(cursor(3, 0, true, 0)),
                now + CURSOR_POSITION_MAX_HOLD + Duration::from_millis(2),
            ),
            Some(cursor(3, 0, true, 0))
        );
    }

    #[test]
    fn cursor_settle_caps_hold_even_without_another_observation() {
        let now = Instant::now();
        for step in [10, 30] {
            let mut settle = CursorPositionSettleState::default();
            settle.observe(Some(cursor(0, 0, true, 0)), now);
            for ms in (1..=91).step_by(step) {
                settle.observe(
                    Some(cursor(ms as u16, 1, true, 0)),
                    now + Duration::from_millis(ms),
                );
            }
            assert_eq!(
                settle.reported_cursor(
                    Some(cursor(91, 1, true, 0)),
                    now + Duration::from_millis(101)
                ),
                Some(cursor(91, 1, true, 0))
            );
        }
    }

    #[test]
    fn cursor_settle_repeated_position_does_not_restart_quiet_window() {
        let now = Instant::now();
        let mut settle = CursorPositionSettleState::default();
        let next = cursor(2, 0, true, 0);
        settle.observe(Some(cursor(1, 0, true, 0)), now);
        settle.observe(Some(next), now + Duration::from_millis(1));
        settle.observe(Some(next), now + Duration::from_millis(19));
        assert_eq!(
            settle.reported_cursor(Some(next), now + Duration::from_millis(21)),
            Some(next)
        );
    }

    #[test]
    fn cursor_settle_repeated_jump_position_does_not_starve() {
        let now = Instant::now();
        let mut settle = CursorPositionSettleState::default();
        let next = cursor(2, 1, true, 0);
        settle.observe(Some(cursor(2, 0, true, 0)), now);
        for ms in [1, 31, 61, 91] {
            settle.observe(Some(next), now + Duration::from_millis(ms));
        }
        assert_eq!(
            settle.reported_cursor(Some(next), now + Duration::from_millis(101)),
            Some(next)
        );
    }

    #[test]
    fn cursor_settle_keeps_render_read_pure() {
        let now = Instant::now();
        let mut settle = CursorPositionSettleState::default();
        settle.observe(Some(cursor(1, 0, true, 0)), now);
        settle.observe(Some(cursor(2, 0, true, 0)), now + Duration::from_millis(1));

        assert!(settle.pending());
        let _ = settle.reported_cursor(
            Some(cursor(2, 0, true, 0)),
            now + CURSOR_POSITION_SETTLE + Duration::from_millis(1),
        );

        assert!(settle.pending());
    }

    #[test]
    fn cursor_settle_passes_shape_through_while_position_is_held() {
        let now = Instant::now();
        let mut settle = CursorPositionSettleState::default();
        settle.observe(Some(cursor(1, 0, true, 2)), now);
        settle.observe(Some(cursor(2, 0, true, 6)), now + Duration::from_millis(1));

        let reported = settle
            .reported_cursor(Some(cursor(2, 0, true, 6)), now + Duration::from_millis(2))
            .unwrap();

        assert_eq!((reported.x, reported.y, reported.shape), (1, 0, 6));
    }

    #[test]
    fn cursor_settle_passes_shape_through_after_quiet_window() {
        let now = Instant::now();
        let mut settle = CursorPositionSettleState::default();
        settle.observe(Some(cursor(1, 0, true, 2)), now);
        settle.observe(Some(cursor(2, 0, true, 2)), now + Duration::from_millis(1));

        let reported = settle
            .reported_cursor(
                Some(cursor(2, 0, true, 6)),
                now + CURSOR_POSITION_SETTLE + Duration::from_millis(1),
            )
            .unwrap();

        assert_eq!((reported.x, reported.y, reported.shape), (2, 0, 6));
    }

    #[test]
    fn cursor_settle_ignores_short_same_position_hides() {
        let now = Instant::now();
        let mut settle = CursorPositionSettleState::default();
        settle.observe(Some(cursor(1, 0, true, 0)), now);
        settle.observe(Some(cursor(1, 0, false, 0)), now + Duration::from_millis(1));

        assert_eq!(
            settle.reported_cursor(Some(cursor(1, 0, false, 0)), now + Duration::from_millis(2)),
            Some(cursor(1, 0, true, 0))
        );
        settle.observe(
            Some(cursor(1, 0, false, 0)),
            now + Duration::from_millis(50),
        );
        assert_eq!(
            settle.reported_cursor(
                Some(cursor(1, 0, false, 0)),
                now + Duration::from_millis(90)
            ),
            Some(cursor(1, 0, true, 0))
        );
        assert!(
            !settle
                .reported_cursor(
                    Some(cursor(2, 0, false, 0)),
                    now + Duration::from_millis(90)
                )
                .unwrap()
                .visible
        );
        settle.observe(Some(cursor(1, 0, true, 0)), now + Duration::from_millis(91));
        assert_eq!(
            settle.reported_cursor(Some(cursor(1, 0, true, 0)), now + Duration::from_millis(92)),
            Some(cursor(1, 0, true, 0))
        );
        assert!(!settle.pending());
    }

    #[test]
    fn cursor_settle_hides_after_deadline_and_waits_to_reveal() {
        let now = Instant::now();
        let mut settle = CursorPositionSettleState::default();
        let visible = cursor(1, 0, true, 0);
        let hidden = cursor(1, 0, false, 0);
        settle.observe(Some(visible), now);
        settle.observe(Some(hidden), now + Duration::from_millis(1));
        assert_eq!(settle.render_delay(), Some(CURSOR_POSITION_MAX_HOLD));
        assert_eq!(
            settle.reported_cursor(Some(hidden), now + Duration::from_millis(100)),
            Some(visible)
        );
        assert_eq!(
            settle.reported_cursor(Some(hidden), now + Duration::from_millis(101)),
            Some(hidden)
        );

        // The pure read above exposes expiry without changing the state.
        settle.observe(Some(visible), now + Duration::from_millis(102));
        assert_eq!(
            settle.reported_cursor(Some(visible), now + Duration::from_millis(103)),
            Some(hidden)
        );
        assert_eq!(
            settle.reported_cursor(Some(visible), now + Duration::from_millis(122)),
            Some(visible)
        );
    }

    #[test]
    fn cursor_settle_hides_immediately_outside_stationary_caret() {
        let now = Instant::now();
        let visible = cursor(1, 0, true, 0);
        let hidden = cursor(2, 0, false, 0);
        let mut settle = CursorPositionSettleState::default();
        settle.observe(Some(visible), now);
        settle.observe(Some(hidden), now + Duration::from_millis(1));
        assert_eq!(
            settle.reported_cursor(Some(hidden), now + Duration::from_millis(2)),
            Some(hidden)
        );

        settle.observe(None, now + Duration::from_millis(3));
        assert_eq!(
            settle.reported_cursor(None, now + Duration::from_millis(4)),
            None
        );

        for hide_at in [visible, cursor(2, 0, true, 0)] {
            let mut settle = CursorPositionSettleState::default();
            settle.observe(Some(visible), now);
            settle.observe(Some(cursor(2, 0, true, 0)), now + Duration::from_millis(1));
            let hidden = TerminalCursorState {
                visible: false,
                ..hide_at
            };
            settle.observe(Some(hidden), now + Duration::from_millis(2));
            assert_eq!(
                settle.reported_cursor(Some(hidden), now + Duration::from_millis(3)),
                Some(hidden)
            );
        }

        // Once the pending move has expired, its destination is the caret to retain.
        let mut settle = CursorPositionSettleState::default();
        settle.observe(Some(visible), now);
        settle.observe(Some(cursor(2, 0, true, 0)), now + Duration::from_millis(1));
        settle.observe(Some(hidden), now + Duration::from_millis(22));
        assert_eq!(
            settle.reported_cursor(Some(hidden), now + Duration::from_millis(23)),
            Some(cursor(2, 0, true, 0))
        );
    }

    #[test]
    fn cursor_settle_does_not_publish_a_jump_before_the_max_hold() {
        let now = Instant::now();
        let mut settle = CursorPositionSettleState::default();
        let caret = cursor(2, 26, true, 0);
        let park = cursor(0, 25, true, 0);
        settle.observe(Some(caret), now);

        // A transition redraw parks the cursor on a cell above the composer and
        // restores the caret in a later write, more than one settle window away.
        // The park must not be published in the meantime.
        settle.observe(Some(park), now + Duration::from_millis(1));
        assert_eq!(
            settle.reported_cursor(
                Some(park),
                now + CURSOR_POSITION_SETTLE + Duration::from_millis(1)
            ),
            Some(caret)
        );
        assert_eq!(
            settle.reported_cursor(Some(park), now + Duration::from_millis(70)),
            Some(caret)
        );

        // An ordinary same-row caret step still settles on the normal window.
        settle.observe(
            Some(cursor(3, 26, true, 0)),
            now + Duration::from_millis(80),
        );
        settle.observe(
            Some(cursor(4, 26, true, 0)),
            now + Duration::from_millis(81),
        );
        assert_eq!(
            settle.reported_cursor(
                Some(cursor(4, 26, true, 0)),
                now + CURSOR_POSITION_SETTLE + Duration::from_millis(82)
            ),
            Some(cursor(4, 26, true, 0))
        );
    }

    #[test]
    fn cursor_settle_treats_typing_echo_as_ordinary_caret_step() {
        // #5595：两个 CJK 字符一次上屏同行前进 4 列，在回显预报的窗口内按普通
        // 步进处理（20ms 短窗），不再按 100ms 的跳形长窗持有。
        let now = Instant::now();
        let stamp = std::sync::Arc::new(InputEchoStamp::default());
        stamp.record(now, 4);
        let mut settle = CursorPositionSettleState::default();
        settle.set_input_echo(stamp);
        settle.observe(Some(cursor(1, 0, true, 0)), now);
        settle.observe(Some(cursor(5, 0, true, 0)), now + Duration::from_millis(1));

        assert_eq!(
            settle.render_delay(),
            Some(Duration::from_millis(20)),
            "echo-covered same-row step settles on the short window",
        );
        let adopted = settle
            .reported_cursor(Some(cursor(5, 0, true, 0)), now + Duration::from_millis(21))
            .unwrap();
        assert_eq!((adopted.x, adopted.y), (5, 0));
    }

    #[test]
    fn cursor_settle_keeps_jump_hold_without_recent_input() {
        // 无回显预报时，同行超过 2 列的移动仍然按 #4303 的跳形长窗持有。
        let now = Instant::now();
        let mut settle = CursorPositionSettleState::default();
        settle.set_input_echo(std::sync::Arc::new(InputEchoStamp::default()));
        settle.observe(Some(cursor(1, 0, true, 0)), now);
        settle.observe(Some(cursor(5, 0, true, 0)), now + Duration::from_millis(1));

        assert_eq!(
            settle.render_delay(),
            Some(CURSOR_POSITION_MAX_HOLD),
            "without an echo stamp the >2 column move still holds",
        );
        let reported = settle
            .reported_cursor(Some(cursor(5, 0, true, 0)), now + Duration::from_millis(2))
            .unwrap();
        assert_eq!((reported.x, reported.y), (1, 0));
    }

    #[test]
    fn cursor_settle_lets_echo_window_expire() {
        // 回显预报过期后，同行前进恢复跳形长窗。
        let now = Instant::now();
        let stamp = std::sync::Arc::new(InputEchoStamp::default());
        stamp.record(now, 4);
        let mut settle = CursorPositionSettleState::default();
        settle.set_input_echo(stamp);
        settle.observe(Some(cursor(1, 0, true, 0)), now);
        settle.observe(
            Some(cursor(5, 0, true, 0)),
            now + Duration::from_millis(200),
        );

        let reported = settle
            .reported_cursor(
                Some(cursor(5, 0, true, 0)),
                now + Duration::from_millis(201),
            )
            .unwrap();
        assert_eq!(
            (reported.x, reported.y),
            (1, 0),
            "expired echo falls back to hold"
        );
    }

    #[test]
    fn cursor_settle_echo_does_not_cover_row_changes() {
        // 回显豁免只覆盖同行右移；换行的移动保持跳形长窗。
        let now = Instant::now();
        let stamp = std::sync::Arc::new(InputEchoStamp::default());
        stamp.record(now, 4);
        let mut settle = CursorPositionSettleState::default();
        settle.set_input_echo(stamp);
        settle.observe(Some(cursor(1, 0, true, 0)), now);
        settle.observe(Some(cursor(5, 1, true, 0)), now + Duration::from_millis(1));

        let reported = settle
            .reported_cursor(Some(cursor(5, 1, true, 0)), now + Duration::from_millis(2))
            .unwrap();
        assert_eq!(
            (reported.x, reported.y),
            (1, 0),
            "row change is not echo-covered"
        );
    }

    #[test]
    fn pty_input_display_columns_counts_bracketed_paste_content() {
        // 括号粘贴：包在外面的 CSI 序列占 0 列，内容按显示宽度计算。
        assert_eq!(pty_input_display_columns(b"\x1b[200~ls\x1b[201~"), 2);
        assert_eq!(
            pty_input_display_columns("\u{1b}[200~中文\u{1b}[201~".as_bytes()),
            4
        );
    }

    #[test]
    fn pty_input_display_columns_skips_key_and_mouse_sequences() {
        assert_eq!(pty_input_display_columns(b"\x1b[A"), 0);
        assert_eq!(pty_input_display_columns(b"\x1b[1;5A"), 0);
        assert_eq!(pty_input_display_columns(b"\x1b[<0;5;6M"), 0);
        assert_eq!(pty_input_display_columns(b"\x1bOA"), 0);
        assert_eq!(pty_input_display_columns(b"\x1b["), 0);
    }

    #[test]
    fn pty_input_display_columns_keeps_plain_text_width() {
        assert_eq!(pty_input_display_columns(b"ls\r\n"), 2);
        assert_eq!(pty_input_display_columns("中文".as_bytes()), 4);
        assert_eq!(pty_input_display_columns(b"\x1b(Bok"), 2);
    }

    #[test]
    fn cursor_settle_treats_bracketed_paste_echo_as_ordinary_caret_step() {
        // 括号粘贴“中文”后同行前进 4 列，预报的列数足够，按回显步进处理（短窗）。
        let now = Instant::now();
        let stamp = std::sync::Arc::new(InputEchoStamp::default());
        stamp.record(
            now,
            pty_input_display_columns("\u{1b}[200~中文\u{1b}[201~".as_bytes()),
        );
        let mut settle = CursorPositionSettleState::default();
        settle.set_input_echo(stamp);
        settle.observe(Some(cursor(1, 0, true, 0)), now);
        settle.observe(Some(cursor(5, 0, true, 0)), now + Duration::from_millis(1));

        assert_eq!(
            settle.render_delay(),
            Some(Duration::from_millis(20)),
            "the echo of a bracketed paste settles on the short window",
        );
    }

    #[test]
    fn zero_column_input_does_not_extend_echo_window() {
        let now = Instant::now();
        let stamp = InputEchoStamp::default();
        stamp.record(now, 4);
        // 鼠标上报、方向键等 0 列输入不应刷新时间戳。
        stamp.record(now + Duration::from_millis(100), 0);
        assert_eq!(
            stamp.recent(now + Duration::from_millis(200), INPUT_ECHO_WINDOW),
            None
        );
    }

    #[test]
    fn pty_input_display_columns_handles_osc_dcs_and_bare_esc_before_cjk() {
        assert_eq!(pty_input_display_columns(b"\x1b]52;c;aGVsbG8=\x1b\\ok"), 2);
        assert_eq!(pty_input_display_columns(b"\x1b]0;title\x07ok"), 2);
        assert_eq!(pty_input_display_columns(b"\x1bP1$r2 q\x1b\\ok"), 2);
        assert_eq!(pty_input_display_columns(b"\x1b\x1b[A"), 0);
        assert_eq!(pty_input_display_columns(b"\x1b[1\x1b[A"), 0);
        assert_eq!(pty_input_display_columns("\u{1b}中文".as_bytes()), 4);
        assert_eq!(pty_input_display_columns("\u{1b}O中文".as_bytes()), 4);
    }
}
