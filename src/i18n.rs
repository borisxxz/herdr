//! Minimal UI language support: English (the original strings) and
//! Simplified Chinese.
//!
//! English source text is the lookup key. Entries without a translation
//! fall back to the English text, so partial translations never break a
//! screen. The active language is process-wide state that defaults to
//! English, keeping upstream behavior unchanged until a language is
//! chosen. The unit tests are the one exception: they share a process,
//! so a test build keeps the language per thread (`set_lang`). A
//! running process takes it from the config: the `language`
//! entry decides when it is present, then the `HERDR_LANGUAGE`
//! environment variable, then the OS UI language (so a Chinese system
//! starts in Chinese). The first-run picker writes the config entry.
//!
//! The table has two blocks. UI entries replace the English text with
//! Chinese. Diagnostic entries (errors, failures, warnings) keep the
//! English text verbatim and append a Chinese note in full-width
//! parentheses, because the same text also reaches logs, protocol
//! payloads and scripts that match on the English wording.

use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    En,
    Zh,
}

impl Lang {
    /// Parse a `language` config value. Common aliases are accepted so a
    /// hand-edited config does not silently fall back to the OS default.
    pub fn parse(value: &str) -> Option<Lang> {
        match value.trim().to_ascii_lowercase().as_str() {
            "en" | "en-us" | "english" => Some(Lang::En),
            "zh" | "zh-cn" | "zh-hans" | "zh-sg" | "chinese" | "simplified-chinese" => {
                Some(Lang::Zh)
            }
            _ => None,
        }
    }

    /// Canonical config spelling.
    pub fn as_str(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Zh => "zh",
        }
    }

    /// Guess a language from the OS UI setting. Only Windows carries a
    /// probe today; other platforms answer English.
    ///
    /// The unit tests of this crate must read the same on every machine, so
    /// the test build reports English unless a test chooses another system
    /// language through `testing::set_system_language`.
    pub fn from_system() -> Lang {
        if let Some(pinned) = pinned_system_language() {
            return pinned;
        }
        if crate::platform::system_ui_language_is_zh() {
            Lang::Zh
        } else {
            Lang::En
        }
    }

    /// The language named by the `HERDR_LANGUAGE` environment variable,
    /// or `None` when it is unset or holds a value `Lang::parse` rejects.
    /// Test builds ignore the variable unless a test opts in through
    /// `testing::env_language`, so the machine running the tests cannot
    /// change what a test reads.
    pub fn from_env() -> Option<Lang> {
        if !env_language_allowed() {
            return None;
        }
        std::env::var(LANGUAGE_ENV_VAR)
            .ok()
            .and_then(|value| Lang::parse(&value))
    }

    /// The language to use when the config names none: `HERDR_LANGUAGE`
    /// when it holds a recognized value, otherwise the OS UI language.
    pub fn from_env_or_system() -> Lang {
        Lang::from_env().unwrap_or_else(Lang::from_system)
    }
}

/// The OS language a test has pinned in place of the real probe. Always
/// `None` outside test builds, so production code always reads the OS.
#[inline]
fn pinned_system_language() -> Option<Lang> {
    #[cfg(test)]
    {
        Some(testing::system_language())
    }
    #[cfg(not(test))]
    {
        None
    }
}

/// Whether `HERDR_LANGUAGE` is read at all. Always so outside test
/// builds.
#[inline]
fn env_language_allowed() -> bool {
    #[cfg(not(test))]
    {
        true
    }
    #[cfg(test)]
    {
        testing::env_language_enabled()
    }
}

/// Environment variable that stands in for the OS UI language when the
/// config file has no `language` entry.
pub const LANGUAGE_ENV_VAR: &str = "HERDR_LANGUAGE";

const LANG_EN: u8 = 0;
const LANG_ZH: u8 = 1;

static CURRENT_LANG: AtomicU8 = AtomicU8::new(LANG_EN);

#[cfg(test)]
thread_local! {
    // The language switched to on the calling thread in the test build.
    // `None` reads the process-wide default.
    static THREAD_LANG: std::cell::Cell<Option<Lang>> = const { std::cell::Cell::new(None) };
}

/// Switch the UI language.
///
/// The language is process-wide: every thread reads the same value. The
/// unit tests are the one exception. They share one process, so a test
/// that switches to Chinese would otherwise change the text that the
/// tests running next to it read. A test build therefore keeps the
/// language per thread: a switch applies to the calling thread only,
/// and every thread starts out in English.
pub fn set_lang(lang: Lang) {
    #[cfg(test)]
    {
        THREAD_LANG.with(|thread| thread.set(Some(lang)));
    }
    #[cfg(not(test))]
    {
        let encoded = match lang {
            Lang::En => LANG_EN,
            Lang::Zh => LANG_ZH,
        };
        CURRENT_LANG.store(encoded, Ordering::Relaxed);
    }
}

/// The UI language of the calling thread. Defaults to English.
pub fn lang() -> Lang {
    #[cfg(test)]
    {
        if let Some(lang) = THREAD_LANG.with(std::cell::Cell::get) {
            return lang;
        }
    }
    match CURRENT_LANG.load(Ordering::Relaxed) {
        LANG_ZH => Lang::Zh,
        _ => Lang::En,
    }
}

/// Parses an interactive yes/no confirmation answer.
///
/// Accepts English `y`/`yes` and `n`/`no` (case-insensitive); Simplified
/// Chinese `是`/`否` is additionally accepted only while the Chinese UI
/// language is active, so the English mode keeps the upstream behavior.
/// Blank input returns `Some(default)`.
pub(crate) fn parse_confirmation_answer(input: &str, default: bool) -> Option<bool> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Some(default);
    }
    if matches!(lang(), Lang::Zh) {
        if trimmed == "是" {
            return Some(true);
        }
        if trimmed == "否" {
            return Some(false);
        }
    }
    if trimmed.eq_ignore_ascii_case("y") || trimmed.eq_ignore_ascii_case("yes") {
        Some(true)
    } else if trimmed.eq_ignore_ascii_case("n") || trimmed.eq_ignore_ascii_case("no") {
        Some(false)
    } else {
        None
    }
}

/// Translate a user-facing UI string into the active language.
///
/// `en` must be the exact English source text; entries without a
/// translation fall back to `en` unchanged.
pub fn tr(en: &'static str) -> &'static str {
    match lang() {
        Lang::En => en,
        Lang::Zh => zh_lookup(en).unwrap_or(en),
    }
}

/// Translate text that is not a compile-time literal, such as a title
/// received from the server. Unknown text is returned unchanged.
pub fn tr_str(text: &str) -> String {
    match lang() {
        Lang::En => text.to_string(),
        Lang::Zh => zh_lookup(text).unwrap_or(text).to_string(),
    }
}

/// A usage synopsis such as `usage: herdr tab list`. The synopsis is command
/// syntax and stays as it is; only the leading word follows the language.
/// Text that starts with neither `usage: ` nor `Usage: ` is returned unchanged.
pub fn usage(en: &str) -> String {
    let synopsis = en
        .strip_prefix("usage: ")
        .or_else(|| en.strip_prefix("Usage: "));
    match (lang(), synopsis) {
        (Lang::Zh, Some(synopsis)) => format!("用法：{synopsis}"),
        _ => en.to_string(),
    }
}

/// The Chinese wording of a known English text, whatever the active
/// language. Use it to recognize text that another process may have
/// written in either language. Unknown text comes back unchanged.
pub fn zh(en: &str) -> &str {
    zh_lookup(en).unwrap_or(en)
}

/// The name to show for a machine. The local endpoint keeps its upstream
/// name `Local` as data, because sidebar rules match on it; only what is
/// shown follows the interface language. Every other name belongs to the
/// user who gave it and is shown as it is.
pub fn machine_label(label: &str) -> &str {
    if label == "Local" {
        tr("Local")
    } else {
        label
    }
}

/// Theme names are config values (protocol-level identifiers), so their
/// display keeps the English id and appends a Chinese note.
pub fn theme_display_name(id: &'static str) -> &'static str {
    match lang() {
        Lang::En => id,
        Lang::Zh => match id {
            "catppuccin" => "catppuccin（卡布奇诺）",
            "catppuccin-latte" => "catppuccin-latte（卡布奇诺·拿铁）",
            "terminal" => "terminal（终端默认色）",
            "tokyo-night" => "tokyo-night（东京夜色）",
            "tokyo-night-day" => "tokyo-night-day（东京日色）",
            "dracula" => "dracula（德古拉）",
            "nord" => "nord（北欧）",
            "gruvbox" => "gruvbox（复古格鲁夫）",
            "gruvbox-light" => "gruvbox-light（复古格鲁夫·浅色）",
            "one-dark" => "one-dark（一字·深色）",
            "one-light" => "one-light（一字·浅色）",
            "solarized" => "solarized（日光）",
            "solarized-light" => "solarized-light（日光·浅色）",
            "kanagawa" => "kanagawa（神奈川）",
            "kanagawa-lotus" => "kanagawa-lotus（神奈川·莲）",
            "rose-pine" => "rose-pine（玫瑰松）",
            "rose-pine-dawn" => "rose-pine-dawn（玫瑰松·黎明）",
            "vesper" => "vesper（暮星）",
            _ => id,
        },
    }
}

/// Translate a template and substitute `{0}`, `{1}`, … placeholders. The
/// template is scanned once, so an argument that itself contains `{0}` or
/// `{1}` is shown as it is.
pub fn trf(en: &'static str, args: &[&str]) -> String {
    let template = tr(en);
    if !template.contains('{') {
        return template.to_string();
    }
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let Some(end) = after.find('}') else {
            // The brace is not closed: the rest of the text is shown as it is.
            out.push_str(&rest[start..]);
            return out;
        };
        let index = after[..end]
            .parse::<usize>()
            .ok()
            .filter(|index| *index < args.len());
        match index {
            Some(index) => out.push_str(args[index]),
            None => out.push_str(&rest[start..start + end + 2]),
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

/// The language for the first moments of a process, before the config is
/// loaded in full, so that startup diagnostics already follow it. It
/// applies the rule of `Config::language`: an explicit top-level
/// `language` entry in the config file wins, then `HERDR_LANGUAGE`,
/// then the system language.
pub fn startup_lang() -> Lang {
    let explicit = std::fs::read_to_string(crate::config::config_path())
        .ok()
        .and_then(|text| language_from_config_text(&text));
    explicit
        .or_else(Lang::from_env)
        .unwrap_or_else(Lang::from_system)
}

/// The explicitly configured language in the text of a config file, or
/// `None` when the text is not valid TOML or names no recognized language.
fn language_from_config_text(text: &str) -> Option<Lang> {
    let value = text
        .trim_start_matches('\u{feff}')
        .parse::<toml::Value>()
        .ok()?;
    let language = value.get("language")?.as_str()?;
    Lang::parse(language)
}

/// Simplified Chinese table. Keys are the exact English source strings;
/// a missing key renders the original English.
///
/// Two blocks, each opened by a marker comment: UI entries (Chinese
/// text) and diagnostic entries (`English（中文）`). The tests parse this
/// file to keep both blocks well-formed.
fn zh_lookup(en: &str) -> Option<&'static str> {
    Some(match en {
        // --------------------------------------------------------------------
        // === UI entries =====================================================
        // Screen text. The value replaces the English text, so it is written in
        // Chinese and keeps placeholders, product names and the spaces that
        // matter for layout. Entries that keep their English text belong in the
        // diagnostic block below.
        // --------------------------------------------------------------------
        // Startup onboarding welcome overlay
        "  terminal workspace manager for coding agents" => "  面向编程助手的终端工作区管理器",
        "  this is a mouse-first terminal." => "  这是一个以鼠标为主的终端。",
        "  click the sidebar to switch workspaces, drag pane" => "  点侧边栏切换工作区，拖动窗格",
        "  borders to resize, right-click for context menus." => "  边框调整大小，右键打开菜单。",
        " enters prefix mode · " => " 进入前缀键模式 · ",
        " shows keybinds and settings" => " 查看快捷键与设置",
        "  next: install optional agent integrations for more reliable state" => {
            "  下一步：可选安装编程助手集成，获得更可靠的状态显示"
        }
        " ↵ continue " => " ↵ 继续 ",
        // Language picker overlay (first run)
        "  choose a display language for herdr." => "  请选择 Herdr 的界面语言。",
        "  you can change this later in settings." => "  之后可在设置中更改。",
        " ↑↓ select · ↵ confirm · esc skip " => " ↑↓ 选择 · ↵ 确认 · esc 跳过 ",
        " ↵ confirm " => " ↵ 确认 ",
        // Settings overlay
        " settings" => " 设置",
        "theme" => "主题",
        "indicators" => "状态指示",
        "sound" => "声音",
        "toasts" => "通知",
        "integrations" => "集成",
        "agent status indicators" => "编程助手状态指示",
        "choose color dots or distinct symbols for each state" => "为每种状态选择色点或不同符号",
        "color dots  ● ● ● ○ ·" => "色点  ● ● ● ○ ·",
        "distinct symbols  × ◐ ✓ ○ ·" => "不同符号  × ◐ ✓ ○ ·",
        "sound alerts" => "声音提醒",
        "play sounds when agents change state in background" => "后台编程助手状态变化时播放提示音",
        "on" => "开",
        "off" => "关",
        "notification popups" => "通知弹窗",
        "choose where background popup notifications should appear" => "选择后台弹窗通知显示在哪里",
        "inside herdr" => "Herdr 窗口内",
        "via terminal" => "经终端",
        "via system" => "经系统",
        " ↵ install " => " ↵ 安装 ",
        " ↵ install selected " => " ↵ 安装选中项 ",
        " ↵ install all " => " ↵ 安装全部 ",
        " ↵ apply " => " ↵ 应用 ",
        " esc close " => " esc 关闭 ",
        " ↑↓ select  tab section" => " ↑↓ 选择  tab 切换分区",
        "agent integrations" => "编程助手集成",
        "enable session restore and, where supported, direct status updates" => {
            "启用会话恢复，并在支持时直接同步状态"
        }
        " loading integrations…" => " 正在加载集成…",
        " no integration targets available" => " 没有可用的集成目标",
        "installed" => "已安装",
        "update available" => "有可用更新",
        "available" => "可安装",
        "not found" => "未找到",
        " installing…" => " 正在安装…",
        // Context menu / global menu / rename overlays
        "Rename" => "重命名",
        "Close" => "关闭",
        "New worktree" => "新建 worktree",
        "Open worktree..." => "打开 worktree…",
        "Delete worktree checkout..." => "删除 worktree 检出目录…",
        "Close group" => "关闭分组",
        "Expand" => "展开",
        "Collapse" => "折叠",
        "New tab" => "新建标签页",
        "Rename pane" => "重命名窗格",
        "Clear pane name" => "清除窗格名",
        "Swap with focused pane" => "与当前窗格交换",
        "Split right" => "向右分屏",
        "Split down" => "向下分屏",
        "Zoom" => "放大",
        "Restore" => "还原",
        "Use Herdr right-click menu" => "使用 Herdr 右键菜单",
        "Send right-clicks to pane" => "右键直传窗格",
        "Close pane" => "关闭窗格",
        "rename workspace" => "重命名工作区",
        "new tab" => "新建标签页",
        "rename tab" => "重命名标签页",
        "rename pane" => "重命名窗格",
        "settings" => "设置",
        "search" => "搜索",
        "keybinds" => "快捷键",
        "reload config" => "重载配置",
        "update ready" => "更新就绪",
        "what's new" => "新功能",
        "detach" => "分离会话",
        "exit server" => "退出服务",
        // Worktree overlays
        "new worktree" => "新建 worktree",
        " branch" => " 分支",
        " checkout" => " 检出目录",
        " creating…" => " 正在创建…",
        " ↵ create and open " => " ↵ 创建并打开 ",
        "open worktree" => "打开 worktree",
        " / filter worktrees" => " / 筛选 worktree",
        "checkouts" => "个检出目录",
        " no matching worktrees" => " 没有匹配的 worktree",
        " opening…" => " 正在打开…",
        " ↵ open " => " ↵ 打开 ",
        " delete worktree checkout?" => " 删除 worktree 检出目录？",
        " This removes the checkout folder:" => " 这将移除检出目录：",
        " The branch is not deleted. The Herdr workspace will close." => {
            " 分支不会被删除。Herdr 工作区将关闭。"
        }
        " Dirty or untracked files will be permanently deleted." => {
            " 脏文件与未跟踪文件将被永久删除。"
        }
        " removing…" => " 正在移除…",
        " ↵ delete anyway " => " ↵ 仍要删除 ",
        " ↵ remove " => " ↵ 移除 ",
        " esc cancel " => " esc 取消 ",
        // Rename / confirm-close / help / release-notes / announcement overlays
        " ↵ save " => " ↵ 保存 ",
        " ^c clear " => " ^c 清除 ",
        " / press / to filter by command or shortcut" => " / 按 / 按命令或快捷键筛选",
        "what's new in this release" => "本版本新功能",
        " scroll " => " 滚动 ",
        "wheel ↑↓" => "滚轮 ↑↓",
        "close" => "关闭",
        " esc / enter " => " esc / 回车 ",
        "product announcement preview" => "产品公告预览",
        "product announcement" => "产品公告",
        // Keybind help
        "prefix mode" => "前缀键模式",
        "switch display mode" => "切换界面模式",
        "open notification target" => "打开通知目标",
        "back" => "返回",
        "workspace list" => "工作区列表",
        "move focus" => "移动焦点",
        "cycle pane" => "轮换窗格",
        "open workspace" => "打开工作区",
        "switch workspace" => "切换工作区",
        "workspace navigation" => "工作区导航",
        "session navigator" => "会话导航器",
        "new workspace" => "新建工作区",
        "delete worktree checkout" => "删除 worktree 检出目录",
        "close workspace" => "关闭工作区",
        "previous workspace" => "上一个工作区",
        "next workspace" => "下一个工作区",
        "switch workspace 1-9" => "切换工作区 1-9",
        "previous agent" => "上一个编程助手",
        "next agent" => "下一个编程助手",
        "focus agent 1-9" => "聚焦编程助手 1-9",
        "previous tab" => "上一个标签页",
        "next tab" => "下一个标签页",
        "move tab left" => "左移标签页",
        "move tab right" => "右移标签页",
        "switch tab 1-9" => "切换标签页 1-9",
        "close tab" => "关闭标签页",
        "split vertical" => "垂直分屏",
        "split horizontal" => "水平分屏",
        "close pane" => "关闭窗格",
        "edit scrollback" => "编辑回滚区",
        "clear pane" => "清空窗格",
        "copy mode" => "复制模式",
        "zoom pane" => "放大窗格",
        "resize mode" => "调整大小模式",
        "resize pane left" => "向左调整窗格大小",
        "resize pane down" => "向下调整窗格大小",
        "resize pane up" => "向上调整窗格大小",
        "resize pane right" => "向右调整窗格大小",
        "toggle sidebar" => "开合侧边栏",
        "focus pane left" => "聚焦左侧窗格",
        "focus pane down" => "聚焦下侧窗格",
        "focus pane up" => "聚焦上侧窗格",
        "focus pane right" => "聚焦右侧窗格",
        "cycle pane next" => "下一个窗格",
        "cycle pane previous" => "上一个窗格",
        "last pane" => "最近窗格",
        "custom" => "自定义",
        "custom command" => "自定义命令",
        "unset" => "未设置",
        "global" => "全局",
        "navigation" => "导航",
        "workspaces / tabs" => "工作区 / 标签页",
        "panes" => "窗格",
        // Sidebar / agents / mobile layout
        "tab {0}" => "标签页 {0}",
        "tab {0} · {1}/{2}" => "标签页 {0} · {1}/{2}",
        "agents · {0}" => "编程助手 · {0}",
        "agents" => "编程助手",
        "  no matching agents" => "  没有匹配的编程助手",
        " no matching agents" => " 没有匹配的编程助手",
        "spaces" => "工作区",
        "tabs" => "标签页",
        "  + new workspace" => "  + 新建工作区",
        "  + new tab" => "  + 新建标签页",
        " no workspace" => " 无工作区",
        " no agents" => " 没有编程助手",
        " all idle" => " 全部空闲",
        " spaces" => " 工作区",
        " new" => " 新建",
        "menu" => "菜单",
        "grouped" => "分组",
        "priority" => "优先",
        " machines" => " 机器",
        " new · {0}" => " 新建 · {0}",
        "● menu" => "● 菜单",
        "! auth" => "! 认证",
        "! error" => "! 错误",
        "Workspace is no longer available; select a connected workspace" => {
            "工作区已不可用；请选择一个已连接的工作区"
        }
        " update ready" => " 更新就绪",
        // Endpoint notices
        "{0} is not ready" => "{0} 尚未就绪",
        "Action unavailable" => "操作不可用",
        "This server does not support {0} yet. Update and restart it to enable this action." => {
            "此服务尚不支持 {0}。请更新并重启它以启用该操作。"
        }
        "Paste rejected" => "粘贴被拒绝",
        "Endpoint unavailable" => "终端后端不可用",
        "Display mode unavailable" => "无法切换界面模式",
        "This server action was interrupted. Check its state before retrying." => {
            "此服务操作被中断。重试前请先检查其状态。"
        }
        "Server timed out" => "服务超时",
        "This server did not respond to {0}." => "此服务未响应 {0}。",
        "Action interrupted" => "操作被中断",
        "Server unavailable" => "服务不可用",
        "Action rejected" => "操作被拒绝",
        "endpoint returned an unexpected selection result" => "终端后端返回了意外的选择结果",
        "endpoint returned an unexpected link result" => "终端后端返回了意外的链接结果",
        "endpoint returned an unexpected copy-motion result" => "终端后端返回了意外的复制移动结果",
        "endpoint returned an unexpected copy-search result" => "终端后端返回了意外的复制搜索结果",
        "endpoint returned an unexpected config reload result" => {
            "终端后端返回了意外的配置重载结果"
        }
        "endpoint returned an unexpected integration list result" => {
            "终端后端返回了意外的集成列表结果"
        }
        "endpoint returned an unexpected integration result" => "终端后端返回了意外的集成结果",
        "endpoint returned an unexpected worktree result" => "终端后端返回了意外的 worktree 结果",
        "New and open worktree actions start from the repo parent workspace." => {
            "新建与打开 worktree 操作从仓库父工作区开始。"
        }
        "This workspace is not a Herdr-managed worktree checkout." => {
            "此工作区不是 Herdr 管理的 worktree 检出目录。"
        }
        "branch is required" => "需要分支名",
        "No Git worktrees found for this repo." => "此仓库没有找到 Git worktree。",
        "custom command is not available on this endpoint; reload configuration" => {
            "此终端后端不支持自定义命令；请重载配置"
        }
        "Select an available workspace and press Enter before renaming or closing it" => {
            "请先选择一个可用工作区并按回车，再进行重命名或关闭"
        }
        // Confirm close / navigator
        "1 pane" => "1 个窗格",
        "{0} panes" => "{0} 个窗格",
        "{0} workspaces, {1}" => "{0} 个工作区，{1}",
        "Close worktree group?" => "关闭 worktree 分组？",
        "Close workspace?" => "关闭工作区？",
        " Go to " => " 跳转 ",
        "blocked" => "受阻",
        "working" => "工作中",
        "idle" => "空闲",
        "unknown" => "未知",
        "saved SSH machines require surface lifecycle support" => {
            "已保存的 SSH 机器需要 surface 生命周期支持"
        }
        "the stable endpoint generation is incompatible" => "稳定的终端后端协议代次不兼容",
        "done" => "已完成",
        " / search agents and terminals" => " / 搜索编程助手与终端",
        "terminal" => "终端",
        "terminals" => "个终端",
        " esc back " => " esc 返回 ",
        " PREFIX " => " 前缀键 ",
        " cancel  " => " 取消  ",
        " send prefix  " => " 发送前缀键  ",
        " workspace nav  " => " 工作区导航  ",
        " keybinds" => " 快捷键",
        " NAVIGATE " => " 导航 ",
        " esc back  " => " esc 返回  ",
        " workspace  " => " 工作区  ",
        " pane  " => " 窗格  ",
        " RESIZE " => " 调整大小 ",
        " width  " => " 宽度  ",
        " height  " => " 高度  ",
        " done" => " 完成",
        " COPY " => " 复制 ",
        "  enter search  esc cancel" => "  回车搜索  esc 取消",
        "selecting" => "选择中",
        "select" => "选择",
        " move  " => " 移动  ",
        " search  " => " 搜索  ",
        "repeat" => "重复",
        " copy  " => " 复制  ",
        " exit" => " 退出",
        "needs attention" => "需要关注",
        "finished" => "已完成",
        "updated" => "已更新",
        "connecting" => "连接中",
        "online" => "在线",
        "reconnecting" => "重连中",
        "attention" => "注意",
        "disabled" => "已停用",
        "Local" => "本机",
        "shell" => "终端",
        "open" => "已打开",
        "detached" => "游离检出目录",
        "root" => "主仓库",
        "copied to clipboard" => "已复制到剪贴板",
        "switch" => "切换",
        "machines" => "机器",
        "agent" => "编程助手",
        "workspace" => "工作区",
        "Agent detection rules updated" => "编程助手检测规则已更新",
        "Restored worktree is still loading. Try again shortly." => {
            "已恢复的 worktree 仍在加载，请稍后再试。"
        }
        "disconnected" => "已断开",
        " clear  q exit" => " 清除  q 退出",
        " ↑↓/j/k rows · ←→ workspace · / search · a/b/w/i/d filter · enter open · esc close" => {
            " ↑↓/j/k 选行 · ←→ 工作区 · / 搜索 · a/b/w/i/d 筛选 · 回车打开 · esc 关闭"
        }
        // Agent panel heading (client/shell/agent_sidebar.rs)
        " agents" => " 编程助手",

        // Settings language section (client/shell/settings_overlay.rs)
        "language" => "语言",
        "interface language" => "界面语言",
        "choose the language of the interface" => "选择界面使用的语言",
        // Notification titles (client/shell/notifications.rs)
        "{0} waiting" => "{0} 等待中",
        "{0} done" => "{0} 已完成",

        // Saving a setting (config/write.rs). These messages are built in the
        // client and only reach its own screens.
        "status indicators" => "状态指示",
        "sound setting" => "声音设置",
        "toast setting" => "通知设置",
        "language setting" => "语言设置",
        "failed to create config directory: {0}" => "创建配置目录失败：{0}",
        "failed to read config before saving {0}: {1}" => "读取配置失败，无法保存 {0}：{1}",
        "failed to save {0}: {1}" => "保存 {0} 失败：{1}",
        "config changed on disk; reload it and retry" => "配置文件已被修改，请重新加载后再试",
        "could not create a unique keybinding backup; retry the reset" => "快捷键备份文件名冲突，请稍后重试重置",
        "{0}: {1}. Select a connected machine." => "{0}：{1}。请选择一台已连接的机器。",
        "Unknown endpoint" => "未知终端后端",
        "Confirm workspace first" => "请先确认工作区",
        "Select an available workspace and press Enter before using workspace or pane actions" => {
            "请先选择一个可用工作区并按回车，再使用工作区或窗格操作"
        }
        " switch" => " 切换",
        " ERROR " => " 错误 ",
        " No matching agents or terminals" => " 没有匹配的编程助手或终端",
        " search type · move ↑↓/ctrl+n/p · open enter · back esc" => {
            " 输入即搜索 · ↑↓/ctrl+n/p 移动 · 回车打开 · esc 返回"
        }
        " no matching keybinds" => " 没有匹配的快捷键",
        " edit ←→/home/end · kill ^u/^k · yank ^y · scroll ↑↓ · back esc" => {
            " ←→/home/end 编辑 · ^u/^k 剪切 · ^y 粘贴 · ↑↓ 滚动 · esc 返回"
        }
        " search / · scroll j/k/↑↓/pgup/pgdn · close esc/enter" => {
            " / 搜索 · j/k/↑↓/pgup/pgdn 滚动 · esc/回车 关闭"
        }
        "onboarding setting" => "引导设置",
        "Close target changed; try closing it again" => "关闭目标已变化；请重新关闭",
        "{0} is unavailable" => "{0} 不可用",
        "Endpoint" => "终端后端",
        "Local is reconnecting; selection will resume when it is ready" => {
            "本机正在重连；就绪后将恢复选择"
        }
        "Local is unavailable; reconnecting" => "本机不可用；正在重连",
        "Local is unavailable; start its server to reconnect" => {
            "本机不可用；请启动它的服务以重新连接"
        }
        "Update the Local server before switching between machines" => "切换机器前请先更新本机服务",
        "client + endpoint: {0}" => "客户端 + 终端后端：{0}",
        "client: {0}\nendpoint: {1}" => "客户端：{0}\n终端后端：{1}",
        "{0}; herdr config check" => "{0} 有问题。请运行 herdr config check 查看",
        "{0} has unknown keys; herdr config check" => {
            "{0} 含有未知的配置项。请运行 herdr config check 查看"
        }
        "{0} unreadable; using defaults; herdr config check" => {
            "{0} 无法读取；已改用默认配置。请运行 herdr config check 查看"
        }
        "{0} invalid; using defaults; herdr config check" => {
            "{0} 无效；已改用默认配置。请运行 herdr config check 查看"
        }
        "{0} unreadable; keeping current config; herdr config check" => {
            "{0} 无法读取；沿用当前配置。请运行 herdr config check 查看"
        }
        "{0} invalid; keeping current config; herdr config check" => {
            "{0} 无效；沿用当前配置。请运行 herdr config check 查看"
        }
        "reloaded config" => "已重新加载配置",
        "using config.toml" => "正在使用 config.toml",
        "with warnings" => "有警告",
        "{0}; reconnecting" => "{0}；正在重连",
        // src/app/api/plugins/mod.rs
        "action '{0}'" => "操作“{0}”",
        "plugin pane" => "插件窗格",
        // src/app/{api.rs,api_helpers.rs,custom_commands.rs,creation.rs}, src/app/api/env.rs
        "focused pane {0}" => "当前窗格 {0}",
        // src/server/{client_transport.rs,client_shell.rs}
        "filtered" => "已筛选",
        "ZOOM" => "放大",
        "popup" => "弹窗",
        // src/integration/actions.rs
        "installed letta integration hook to {0}" => "已将 letta 集成钩子安装到 {0}",
        "ensured letta settings at {0}" => "已确保 {0} 处的 letta 设置就绪",
        "removed letta hook at {0}" => "已移除 {0} 处的 letta 钩子",
        "no letta hook found at {0}" => "在 {0} 处未找到 letta 钩子",
        "removed herdr letta hook entry from {0}" => "已从 {0} 移除 Herdr 的 letta 钩子条目",
        "no herdr letta hook entry found in {0}" => "在 {0} 中未找到 Herdr 的 letta 钩子条目",
        "installed pi integration to {0}" => "已将 pi 集成安装到 {0}",
        "removed legacy pi integration from omp extension directory at {0}" => {
            "已从 omp 扩展目录（{0}）移除旧版 pi 集成"
        }
        "installed omp integration to {0}" => "已将 omp 集成安装到 {0}",
        "installed claude integration hook to {0}" => "已将 claude 集成钩子安装到 {0}",
        "ensured claude settings at {0}" => "已确保 {0} 处的 claude 设置就绪",
        "installed codex integration hook to {0}" => "已将 codex 集成钩子安装到 {0}",
        "ensured codex hooks at {0}" => "已确保 {0} 处配置了 codex 钩子",
        "ensured codex config at {0}" => "已确保 {0} 处的 codex 配置就绪",
        "installed copilot integration hook to {0}" => "已将 copilot 集成钩子安装到 {0}",
        "ensured copilot settings at {0}" => "已确保 {0} 处的 copilot 设置就绪",
        "installed devin integration hook to {0}" => "已将 devin 集成钩子安装到 {0}",
        "ensured devin settings at {0}" => "已确保 {0} 处的 devin 设置就绪",
        "installed kimi integration hook to {0}" => "已将 kimi 集成钩子安装到 {0}",
        "ensured kimi config at {0}" => "已确保 {0} 处的 kimi 配置就绪",
        "requires kimi code {0} or newer" => "需要 kimi code {0} 或更新版本",
        "installed droid integration hook to {0}" => "已将 droid 集成钩子安装到 {0}",
        "ensured droid hooks at {0}" => "已确保 {0} 处配置了 droid 钩子",
        "removed legacy herdr droid hook entries from {0}" => {
            "已从 {0} 移除旧版 Herdr droid 钩子条目"
        }
        "installed opencode integration plugin to {0}" => "已将 opencode 集成插件安装到 {0}",
        "installed opencode tui integration plugin to {0}" => {
            "已将 opencode tui 集成插件安装到 {0}"
        }
        "ensured opencode tui plugin config at {0}" => "已确保 {0} 处的 opencode tui 插件配置就绪",
        "to enable OpenCode V2, start opencode2 once, then reinstall this integration" => {
            "要启用 OpenCode V2，请先启动一次 opencode2，然后重新安装此集成"
        }
        "installed kilo integration plugin to {0}" => "已将 kilo 集成插件安装到 {0}",
        "installed hermes integration plugin to {0}" => "已将 hermes 集成插件安装到 {0}",
        "enabled hermes plugin in {0}" => "已在 {0} 中启用 hermes 插件",
        "installed qodercli integration hook to {0}" => "已将 qodercli 集成钩子安装到 {0}",
        "ensured qodercli settings at {0}" => "已确保 {0} 处的 qodercli 设置就绪",
        "installed qwen integration hook to {0}" => "已将 qwen 集成钩子安装到 {0}",
        "ensured qwen settings at {0}" => "已确保 {0} 处的 qwen 设置就绪",
        "installed cursor integration hook to {0}" => "已将 cursor 集成钩子安装到 {0}",
        "updated cursor hooks at {0}" => "已更新 {0} 处的 cursor 钩子",
        "installed mastracode integration hook to {0}" => "已将 mastracode 集成钩子安装到 {0}",
        "ensured mastracode hooks at {0}" => "已确保 {0} 处配置了 mastracode 钩子",
        "installed antigravity-cli integration hook to {0}" => {
            "已将 antigravity-cli 集成钩子安装到 {0}"
        }
        "ensured antigravity-cli hooks at {0}" => "已确保 {0} 处配置了 antigravity-cli 钩子",
        "installed grok integration hook to {0}" => "已将 grok 集成钩子安装到 {0}",
        "registered grok hook config at {0}" => "已在 {0} 登记 grok 钩子配置",
        "removed pi integration extension at {0}" => "已移除 {0} 处的 pi 集成扩展",
        "no pi integration extension found at {0}" => "在 {0} 处未找到 pi 集成扩展",
        "removed omp integration extension at {0}" => "已移除 {0} 处的 omp 集成扩展",
        "no omp integration extension found at {0}" => "在 {0} 处未找到 omp 集成扩展",
        "removed claude hook at {0}" => "已移除 {0} 处的 claude 钩子",
        "no claude hook found at {0}" => "在 {0} 处未找到 claude 钩子",
        "removed herdr claude hook entries from {0}" => "已从 {0} 移除 Herdr 的 claude 钩子条目",
        "no herdr claude hook entries found in {0}" => "在 {0} 中未找到 Herdr 的 claude 钩子条目",
        "removed codex hook at {0}" => "已移除 {0} 处的 codex 钩子",
        "no codex hook found at {0}" => "在 {0} 处未找到 codex 钩子",
        "removed herdr codex hook entries from {0}" => "已从 {0} 移除 Herdr 的 codex 钩子条目",
        "no herdr codex hook entries found in {0}" => "在 {0} 中未找到 Herdr 的 codex 钩子条目",
        "left codex config unchanged at {0}" => "未改动 {0} 处的 codex 配置",
        "removed copilot hook at {0}" => "已移除 {0} 处的 copilot 钩子",
        "no copilot hook found at {0}" => "在 {0} 处未找到 copilot 钩子",
        "removed herdr copilot hook entries from {0}" => "已从 {0} 移除 Herdr 的 copilot 钩子条目",
        "no herdr copilot hook entries found in {0}" => "在 {0} 中未找到 Herdr 的 copilot 钩子条目",
        "removed devin hook at {0}" => "已移除 {0} 处的 devin 钩子",
        "no devin hook found at {0}" => "在 {0} 处未找到 devin 钩子",
        "removed herdr devin hook entries from {0}" => "已从 {0} 移除 Herdr 的 devin 钩子条目",
        "no herdr devin hook entries found in {0}" => "在 {0} 中未找到 Herdr 的 devin 钩子条目",
        "removed kimi hook at {0}" => "已移除 {0} 处的 kimi 钩子",
        "no kimi hook found at {0}" => "在 {0} 处未找到 kimi 钩子",
        "removed herdr kimi hook entries from {0}" => "已从 {0} 移除 Herdr 的 kimi 钩子条目",
        "no herdr kimi hook entries found in {0}" => "在 {0} 中未找到 Herdr 的 kimi 钩子条目",
        "removed droid hook at {0}" => "已移除 {0} 处的 droid 钩子",
        "no droid hook found at {0}" => "在 {0} 处未找到 droid 钩子",
        "no legacy herdr droid hook entries found in {0}" => {
            "在 {0} 中未找到旧版 Herdr droid 钩子条目"
        }
        "removed herdr droid hook entries from {0}" => "已从 {0} 移除 Herdr 的 droid 钩子条目",
        "no herdr droid hook entries found in {0}" => "在 {0} 中未找到 Herdr 的 droid 钩子条目",
        "removed opencode integration plugin at {0}" => "已移除 {0} 处的 opencode 集成插件",
        "no opencode integration plugin found at {0}" => "在 {0} 处未找到 opencode 集成插件",
        "removed opencode tui integration plugin at {0}" => "已移除 {0} 处的 opencode tui 集成插件",
        "no opencode tui integration plugin found at {0}" => {
            "在 {0} 处未找到 opencode tui 集成插件"
        }
        "removed herdr opencode plugin entry from {0}" => {
            "已从 {0} 移除 Herdr 的 opencode 插件条目"
        }
        "removed kilo integration plugin at {0}" => "已移除 {0} 处的 kilo 集成插件",
        "no kilo integration plugin found at {0}" => "在 {0} 处未找到 kilo 集成插件",
        "removed hermes integration plugin at {0}" => "已移除 {0} 处的 hermes 集成插件",
        "no hermes integration plugin found at {0}" => "在 {0} 处未找到 hermes 集成插件",
        "disabled hermes plugin in {0}" => "已在 {0} 中停用 hermes 插件",
        "no hermes plugin entry found in {0}" => "在 {0} 中未找到 hermes 插件条目",
        "removed qodercli hook at {0}" => "已移除 {0} 处的 qodercli 钩子",
        "no qodercli hook found at {0}" => "在 {0} 处未找到 qodercli 钩子",
        "removed herdr qodercli hook entries from {0}" => {
            "已从 {0} 移除 Herdr 的 qodercli 钩子条目"
        }
        "no herdr qodercli hook entries found in {0}" => {
            "在 {0} 中未找到 Herdr 的 qodercli 钩子条目"
        }
        "removed qwen hook at {0}" => "已移除 {0} 处的 qwen 钩子",
        "no qwen hook found at {0}" => "在 {0} 处未找到 qwen 钩子",
        "removed herdr qwen hook entries from {0}" => "已从 {0} 移除 Herdr 的 qwen 钩子条目",
        "no herdr qwen hook entries found in {0}" => "在 {0} 中未找到 Herdr 的 qwen 钩子条目",
        "removed cursor hook at {0}" => "已移除 {0} 处的 cursor 钩子",
        "no cursor hook found at {0}" => "在 {0} 处未找到 cursor 钩子",
        "removed herdr cursor hook entries from {0}" => "已从 {0} 移除 Herdr 的 cursor 钩子条目",
        "no herdr cursor hook entries found in {0}" => "在 {0} 中未找到 Herdr 的 cursor 钩子条目",
        "removed mastracode hook at {0}" => "已移除 {0} 处的 mastracode 钩子",
        "no mastracode hook found at {0}" => "在 {0} 处未找到 mastracode 钩子",
        "removed herdr mastracode hook entries from {0}" => {
            "已从 {0} 移除 Herdr 的 mastracode 钩子条目"
        }
        "no herdr mastracode hook entries found in {0}" => {
            "在 {0} 中未找到 Herdr 的 mastracode 钩子条目"
        }
        "removed antigravity-cli hook at {0}" => "已移除 {0} 处的 antigravity-cli 钩子",
        "no antigravity-cli hook found at {0}" => "在 {0} 处未找到 antigravity-cli 钩子",
        "removed herdr antigravity-cli hook entries from {0}" => {
            "已从 {0} 移除 Herdr 的 antigravity-cli 钩子条目"
        }
        "no herdr antigravity-cli hook entries found in {0}" => {
            "在 {0} 中未找到 Herdr 的 antigravity-cli 钩子条目"
        }
        "removed grok hook at {0}" => "已移除 {0} 处的 grok 钩子",
        "no grok hook found at {0}" => "在 {0} 处未找到 grok 钩子",
        "removed grok hook config at {0}" => "已移除 {0} 处的 grok 钩子配置",
        "no grok hook config found at {0}" => "在 {0} 处未找到 grok 钩子配置",
        // src/integration/targets.rs
        "codex hooks file" => "codex 钩子文件",
        "codex hooks file hooks" => "codex 钩子文件的 hooks 字段",
        "droid hooks file" => "droid 钩子文件",
        "droid hooks file hooks" => "droid 钩子文件的 hooks 字段",
        "cursor hooks file" => "cursor 钩子文件",
        "cursor hooks file hooks" => "cursor 钩子文件的 hooks 字段",
        "copilot settings" => "copilot 设置文件",
        "copilot settings hooks" => "copilot 设置文件的 hooks 字段",
        "devin settings" => "devin 设置文件",
        "devin settings hooks" => "devin 设置文件的 hooks 字段",
        "droid settings" => "droid 设置文件",
        "droid settings hooks" => "droid 设置文件的 hooks 字段",
        "qodercli settings" => "qodercli 设置文件",
        "qodercli settings hooks" => "qodercli 设置文件的 hooks 字段",
        "qwen settings" => "qwen 设置文件",
        "qwen settings hooks" => "qwen 设置文件的 hooks 字段",
        "letta settings" => "letta 设置文件",
        "letta settings hooks" => "letta 设置文件的 hooks 字段",
        // src/integration/{config_edit.rs,claude_settings.rs}
        "claude settings" => "claude 设置文件",
        "claude settings hooks" => "claude 设置文件的 hooks 字段",
        // src/server/headless/bootstrap.rs
        "herdr server running; you can use any herdr CLI command in another terminal.\napi socket: {0}\nclient socket: {1}\nlogs: {2}\ndid you mean to open the Herdr TUI? run `herdr`; you do not need `herdr server`.\n" => {
            "Herdr 服务已在运行；可以在另一个终端中使用任意 Herdr CLI 命令。\napi 套接字：{0}\n客户端套接字：{1}\n日志：{2}\n你是想打开 Herdr TUI 吗？请运行 `herdr`；你不需要运行 `herdr server`。\n"
        }
        // src/remote/attach.rs
        "{0} (session {1})" => "{0}（会话 {1}）",
        "This stops active remote pane processes, including shells, agents, dev servers, and tests." => {
            "这会停止远程机上正在运行的窗格进程，包括 shell、编程助手、开发服务器和测试。"
        }
        // src/cli/target.rs. The protocol mismatch message of src/cli/protocol_guard.rs
        // (a diagnostic entry) ends with this line, so that message mixes the two forms
        // in Chinese. The tests of src/cli/target.rs fix the complete Chinese line.
        "Update Herdr and restart the server on machine '{0}' (session {1}). Stopping the server exits its pane processes." => {
            "请更新 Herdr，并重启机器 '{0}'（会话 {1}）上的服务。停止服务会结束其中的窗格进程。"
        }
        "the current local herdr binary" => "当前本机的 herdr 二进制文件",
        "the {0} {1} asset for {2}" => "适用于 {2} 的 {0} {1} 安装包",
        "falling back to remote server restart." => "回退为重启远程服务。",
        "continue installing the remote herdr binary? [y/N] " => {
            "继续安装远程 herdr 二进制文件？[y/N/是/否] "
        }
        "remote herdr server on {0} is already compatible:" => "{0} 上的远程 Herdr 服务已经兼容：",
        "  server: v{0}" => "  服务：v{0}",
        "Herdr will install {0} without stopping the running remote server." => {
            "Herdr 将安装 {0}，并且不会停止正在运行的远程服务。"
        }
        "remote herdr server on {0} is currently running:" => {
            "{0} 上的远程 Herdr 服务当前正在运行："
        }
        "Herdr will install {0} and hand off live pane processes to the prepared server." => {
            "Herdr 将安装 {0}，并把活动窗格进程实时交接给准备好的服务。"
        }
        "To complete the remote update, Herdr must stop the running remote server after installing." => {
            "要完成远程更新，Herdr 必须在安装后停止正在运行的远程服务。"
        }
        "Install {0} and stop the remote server now? [y/N] " => {
            "立即安装 {0} 并停止远程服务？[y/N/是/否] "
        }
        "  prepared binary: {0}" => "  已准备好的二进制文件：{0}",
        "the remote server predates Herdr's stable endpoint protocol and must update before this client can attach." => {
            "远程服务的版本早于 Herdr 稳定的终端后端协议，必须先更新，本客户端才能连接。"
        }
        "the remote server must restart before it can join saved SSH endpoint federation." => {
            "远程服务必须重启，才能加入已保存 SSH 终端后端的联合。"
        }
        "the remote server must restart to enable saved SSH endpoint health checks." => {
            "远程服务必须重启，才能启用已保存 SSH 终端后端的健康检查。"
        }
        "the remote server was started by a herdr build that may not survive SSH connection loss. restart it so network drops disconnect only this client." => {
            "远程服务是由一个可能在 SSH 连接丢失时无法继续运行的 Herdr 版本启动的。请重启它，这样网络断开时只会断开本客户端。"
        }
        "stop and update the remote server, then continue attaching? [y/N] " => {
            "停止并更新远程服务，然后继续连接？[y/N/是/否] "
        }
        "restart the remote server now? [y/N] " => "现在重启远程服务？[y/N/是/否] ",
        "remote herdr server on {0} is still running v{1}; it will use {2} after it restarts." => {
            "{0} 上的远程 Herdr 服务仍在运行 v{1}；重启后它将使用 {2}。"
        }
        "handed off the remote herdr server on {0}; reconnecting to the prepared server." => {
            "已交接 {0} 上的远程 Herdr 服务；正在重新连接到准备好的服务。"
        }
        "stopped the remote herdr server on {0}; it will restart when the remote client bridge attaches." => {
            "已停止 {0} 上的远程 Herdr 服务；远程客户端桥接连接时它将重新启动。"
        }
        "matching herdr {0} is not installed on {1} for {2}." => {
            "{1} 上未安装适用于 {2} 的匹配 herdr {0}。"
        }
        "Install {0} to {1}? [Y/n] " => "将 {0} 安装到 {1}？[Y/n/是/否] ",

        // Update instruction shared by the release notes, the update toast and the
        // update notification; transient status messages
        "detach, run `herdr update`, then run Herdr again to reconnect" => {
            "分离会话，运行 `herdr update`，然后再次运行 Herdr 以重新连接"
        }
        "detach, run `brew update && brew upgrade herdr`, then run Herdr again to reconnect" => {
            "分离会话，运行 `brew update && brew upgrade herdr`，然后再次运行 Herdr 以重新连接"
        }
        "detach, run `mise upgrade herdr`, then run Herdr again to reconnect" => {
            "分离会话，运行 `mise upgrade herdr`，然后再次运行 Herdr 以重新连接"
        }
        "detach, update through Nix, then run Herdr again to reconnect" => {
            "分离会话，通过 Nix 更新，然后再次运行 Herdr 以重新连接"
        }
        "save pane work, stop default and named servers using the same portable launcher or environment (detach alone keeps servers running), download the new portable zip and extract it over this folder (keeping herdr.portable and data/), then run Herdr again" => {
            "先保存窗格中的工作，按同一种便携启动方式或环境停止默认及命名后台服务（仅分离会话不会停止服务），下载新版便携压缩包并解压覆盖当前目录（保留 herdr.portable 与 data/），然后重新运行 Herdr"
        }
        "detach, run `{0}`, then run Herdr again to reconnect" => {
            "分离会话，运行 `{0}`，然后再次运行 Herdr 以重新连接"
        }
        "inception detected. we need to go deeper... said no one ever." => {
            "检测到梦中梦。我们得再深入一层……这话可从来没人说过。"
        }
        "recursion is a pathway to many abilities some consider to be... unnatural." => {
            "递归是一条路，通向许多能力，有些人认为这些能力……有悖常理。"
        }
        "you were so preoccupied with whether you could, you didn't stop to think if you should. — dr. malcolm" => {
            "你太专注于能不能做到，却没有停下来想一想该不该做。——马尔科姆博士"
        }
        "recursive herdring is disabled. somewhere, a call stack breathes a sigh of relief." => {
            "递归运行 Herdr 已禁用。某处的一个调用栈松了一口气。"
        }
        "recursive descent denied. there is, in fact, such a thing as too much herdr." => {
            "递归进入已被拒绝。Herdr 太多这种事，确实是存在的。"
        }
        "recursion detected. base case not found. aborting." => {
            "检测到递归。未找到基准情形。正在中止。"
        }
        "Run `{0}`, then run `{1}` again." => "运行 `{0}`，然后重新运行 `{1}`。",
        "Run `{0}`, then restart Herdr with the same socket override." => {
            "运行 `{0}`，然后用相同的套接字覆盖设置重新启动 Herdr。"
        }
        "Stop the old server to use the new version.\nStopping exits pane processes.\n{0}" => {
            "停止旧的服务后才能使用新版本。\n停止服务会结束其中的窗格进程。\n{0}"
        }
        "Herdr v{0} available" => "Herdr v{0} 可用",
        "v{0} available" => "v{0} 可用",
        "failed to update release notes status: {0}" => "更新版本说明的已读状态失败：{0}",
        "failed to update announcement status: {0}" => "更新公告的已读状态失败：{0}",
        // src/cli/machine.rs
        "Running sessions on {0}:" => "正在 {0} 上运行的会话：",
        "↑/↓ select · Enter confirm · Esc cancel" => "↑/↓ 选择，Enter 确认，Esc 取消",
        // src/cli/plugin.rs
        "Update this plugin? [y/N] " => "更新此插件？[y/N/是/否] ",
        "Install this plugin? [y/N] " => "安装此插件？[y/N/是/否] ",
        // --------------------------------------------------------------------
        // === Command-line help =============================================
        // Descriptions of commands and options shown by --help, help headings
        // and short messages that the command line prints for the user.
        // --------------------------------------------------------------------
        "Rename a saved SSH machine" => "重命名已保存的 SSH 机器",
        "Remove a saved SSH machine" => "移除已保存的 SSH 机器",
        "Enable a saved SSH machine" => "启用已保存的 SSH 机器",
        "Disable a saved SSH machine" => "停用已保存的 SSH 机器",
        "terminal workspace manager for AI coding agents" => "面向 AI 编程助手的终端工作区管理器",
        "Use or create a named persistent session" => "使用或创建一个具名的持久会话",
        "Run an API command on a saved SSH machine" => "在已保存的 SSH 机器上运行 API 命令",
        "Attach through SSH to a remote Herdr server" => "通过 SSH 连接到远程 Herdr 服务",
        "Choose local or server keybindings for remote attach" => "为远程连接选择 local 或 server 快捷键",
        "Opt into live handoff for update or remote attach" => "为更新或远程连接启用实时交接",
        "Print default configuration and exit" => "打印默认配置并退出",
        "Print the agent skill file and exit" => "打印编程助手 skill 文件并退出",
        "Print version and exit" => "显示版本并退出",
        "Download and install the latest version" => "下载并安装最新版本",
        "Try live handoff after installing" => "安装后尝试实时交接",
        "Show local client and running server status" => "显示本地客户端与运行中服务的状态",
        "Show running server status" => "显示运行中服务的状态",
        "Show local client status" => "显示本地客户端状态",
        "Manage local configuration" => "管理本地配置",
        "Validate config.toml and print diagnostics" => "校验 config.toml 并打印诊断信息",
        "Reset custom keybindings" => "重置自定义快捷键",
        "Manage stable and preview update channels" => "管理稳定与预览更新通道",
        "Print the configured update channel" => "显示已配置的更新通道",
        "Choose the update channel" => "选择更新通道",
        "Hand off live panes to a new local server" => "将运行中的窗格移交给新的本地服务",
        "Run or control the headless server" => "运行或控制无界面服务",
        "Stop the running server" => "停止正在运行的服务",
        "Reload config in the running server" => "让正在运行的服务重载配置",
        "Show active agent detection manifests" => "显示当前生效的编程助手检测清单",
        "Fetch and reload agent detection manifests" => "获取并重载编程助手检测清单",
        "Reload local agent detection manifest overrides" => "重载本地的编程助手检测清单覆盖项",
        "Allow ordinary same-account clients to control this elevated server" => "允许同一账户的普通客户端控制这个以提升权限运行的服务",
        "Inspect socket API metadata and live runtime state" => "查看套接字 API 的元数据与实时运行时状态",
        "Print the live session snapshot" => "打印实时会话快照",
        "Print or write the bundled API schema" => "打印或写入内置的 API schema",
        "Manage workspaces over the socket API" => "通过套接字 API 管理工作区",
        "List workspaces" => "列出工作区",
        "Create a workspace" => "创建工作区",
        "Show a workspace" => "显示工作区",
        "Focus a workspace" => "聚焦工作区",
        "Rename a workspace" => "重命名工作区",
        "Report display-only workspace metadata" => "报告仅用于显示的工作区元数据",
        "Close a workspace" => "关闭工作区",
        "Manage Git worktree-backed workspaces" => "管理基于 Git worktree 的工作区",
        "List worktree workspaces" => "列出 worktree 工作区",
        "Create and open a Git worktree" => "创建并打开 Git worktree",
        "Open an existing Git worktree" => "打开现有的 Git worktree",
        "Remove a worktree checkout" => "移除 worktree 检出目录",
        "Manage tabs over the socket API" => "通过套接字 API 管理标签页",
        "List tabs" => "列出标签页",
        "Create a tab" => "创建标签页",
        "Show a tab" => "显示标签页",
        "Focus a tab" => "聚焦标签页",
        "Rename a tab" => "重命名标签页",
        "Close a tab" => "关闭标签页",
        "Show Herdr notifications" => "显示 Herdr 通知",
        "Show a notification" => "显示通知",
        "Control and inspect agent panes" => "控制并查看编程助手窗格",
        "List agents" => "列出编程助手",
        "Show an agent" => "显示编程助手",
        "Read agent terminal output" => "读取编程助手的终端输出",
        "Send key presses to an agent" => "向编程助手发送按键",
        "Use esc as the canonical Escape key name; escape is also accepted." => "Escape 键的规范名称请使用 esc；也接受 escape。",
        "Submit a prompt to an agent" => "向编程助手提交提示词",
        "Wait for the first matching state observed after submission" => "等待提交后观察到的第一个匹配状态",
        "State to match after --wait; repeat for more than one state" => "--wait 之后要匹配的状态；重复指定可匹配多个状态",
        "Fail after this many milliseconds" => "超过此毫秒数后失败",
        "If the agent is already blocked, submission is rejected with agent_blocked before any input is sent. When an accepted submission starts from another non-working state, --wait requires an observed working or blocked state within 5000ms; otherwise it returns agent_prompt_stalled. A caller timeout that expires first returns timeout. It then matches idle, done, or blocked by default, or any exact --until state. It does not track turns: if the agent is already working, that active turn's completion may match." => "如果编程助手已处于 blocked 状态，提交会在发送任何输入之前被拒绝，并返回 agent_blocked。当被接受的提交从其他非 working 状态开始时，--wait 要求在 5000ms 内观察到 working 或 blocked 状态；否则返回 agent_prompt_stalled。如果调用方的超时先到期，则返回 timeout。随后默认匹配 idle、done 或 blocked，或者匹配任何与 --until 精确一致的状态。它不跟踪轮次：如果编程助手已经在工作，那么当前这一轮的完成也可能被匹配。",
        "Rename an agent" => "重命名编程助手",
        "Focus an agent" => "聚焦编程助手",
        "Wait until an agent reaches one of the requested states" => "等待编程助手进入指定状态之一",
        "State to match; repeat for more than one state" => "要匹配的状态；重复指定可匹配多个状态",
        "Without --until, matches idle, done, or blocked. Use --until unknown explicitly when needed. Without --timeout, waits indefinitely." => "不带 --until 时，匹配 idle、done 或 blocked。需要时请显式使用 --until unknown。不带 --timeout 时会无限期等待。",
        "Attach directly to an agent terminal" => "直接连接到编程助手终端",
        "Start a supported interactive agent in an existing pane" => "在现有窗格中启动受支持的交互式编程助手",
        "Supported agent kind and canonical executable" => "受支持的编程助手类型及其规范可执行文件",
        "Existing pane at an interactive shell prompt" => "处于交互式 shell 提示符下的现有窗格",
        "Wait for interactive readiness (default: 30000; max: 300000)" => "等待交互式就绪的时长（默认：30000；最大：300000）",
        "The pane must be at its interactive shell prompt. Success means the expected agent was detected in the same terminal and is ready for input.\n\nnext: herdr agent prompt <TARGET> <TEXT> --wait" => "窗格必须处于交互式 shell 提示符下。成功表示在同一终端中检测到了预期的编程助手，并且它已准备好接受输入。\n\n下一步：herdr agent prompt <TARGET> <TEXT> --wait",
        "Explain agent detection state" => "解释编程助手检测状态",
        "Control terminal panes" => "控制终端窗格",
        "List panes" => "列出窗格",
        "Show the current pane" => "显示当前窗格",
        "Show a pane" => "显示窗格",
        "Show pane layout information" => "显示窗格布局信息",
        "Show pane process information" => "显示窗格进程信息",
        "Find a pane neighbor" => "查找相邻窗格",
        "Show pane edge information" => "显示窗格边缘信息",
        "Focus a neighboring pane" => "聚焦相邻窗格",
        "Resize a pane split" => "调整窗格分屏大小",
        "Toggle or set pane zoom" => "切换或设置窗格的放大状态",
        "Read pane terminal output" => "读取窗格终端输出",
        "Rename a pane" => "重命名窗格",
        "Set pane input routing" => "设置窗格输入路由",
        "Split a pane" => "对窗格分屏",
        "Swap panes" => "交换窗格",
        "Move a pane" => "移动窗格",
        "Close a pane" => "关闭窗格",
        "Send literal text to a pane" => "向窗格发送字面文本",
        "next: herdr pane run <PANE_ID> <COMMAND> sends text and Enter in one call" => "下一步：herdr pane run <PANE_ID> <COMMAND> 可在一次调用中发送文本和回车",
        "Send key presses to a pane" => "向窗格发送按键",
        "Wait for matching pane output" => "等待窗格出现匹配的输出",
        "Match a literal substring" => "匹配字面子串",
        "Match a Rust regular expression" => "匹配 Rust 正则表达式",
        "Restrict the searched snapshot to N lines" => "将搜索的快照限制为 N 行",
        "Keep ANSI escape sequences while matching" => "匹配时保留 ANSI 转义序列",
        "The selected snapshot is searched immediately, including existing output, then polled. Without --timeout, this waits indefinitely." => "所选快照会立即被搜索一次（包括已有输出），然后进入轮询。不带 --timeout 时，会无限期等待。",
        "Run a command in a pane" => "在窗格中运行命令",
        "Report pane agent lifecycle state" => "上报窗格编程助手的生命周期状态",
        "Report pane agent session identity" => "上报窗格编程助手的会话标识",
        "Command that resumes this session after a Herdr restart; starts with a plain command name" => "Herdr 重启后用于恢复此会话的命令；以纯命令名开头",
        "Release pane agent lifecycle authority" => "释放对窗格编程助手生命周期的管理权",
        "Report display-only pane metadata" => "上报仅用于显示的窗格元数据",
        "Attach to or observe raw terminal streams" => "连接或观察原始终端流",
        "Attach directly to a terminal stream" => "直接连接终端流",
        "Work with terminal sessions" => "操作终端会话",
        "Control a terminal stream" => "控制终端流",
        "Observe a terminal stream" => "观察终端流",
        "Manage the outer terminal title" => "管理外层终端标题",
        "Set the outer terminal title" => "设置外层终端标题",
        "Clear the outer terminal title" => "清除外层终端标题",
        "Manage named persistent sessions" => "管理具名的持久会话",
        "List sessions" => "列出会话",
        "Attach to a session" => "连接到会话",
        "Stop a session" => "停止会话",
        "Delete a stopped session" => "删除已停止的会话",
        "Manage built-in agent integrations" => "管理内置编程助手集成",
        "Install an integration" => "安装集成",
        "Uninstall an integration" => "卸载集成",
        "Show integration status" => "显示集成状态",
        "Install and run workflow plugins" => "安装并运行工作流插件",
        "Install a plugin from GitHub" => "从 GitHub 安装插件",
        "Uninstall a plugin" => "卸载插件",
        "Update GitHub-installed plugins" => "更新从 GitHub 安装的插件",
        "Link a local plugin" => "链接本地插件",
        "Unlink a local plugin" => "取消链接本地插件",
        "Enable a plugin" => "启用插件",
        "Disable a plugin" => "停用插件",
        "List installed plugins" => "列出已安装的插件",
        "Print a plugin config directory" => "打印插件的配置目录",
        "List or invoke plugin actions" => "列出或调用插件操作",
        "List plugin actions" => "列出插件操作",
        "Invoke a plugin action" => "调用插件操作",
        "Inspect plugin command logs" => "查看插件命令日志",
        "List plugin command logs" => "列出插件命令日志",
        "Manage plugin-owned panes" => "管理插件拥有的窗格",
        "Open a plugin pane" => "打开插件窗格",
        "Focus a plugin pane" => "聚焦插件窗格",
        "Close a plugin pane" => "关闭插件窗格",
        "Terminal snapshot source (default: recent)" => "终端快照来源（默认：recent）",
        "Show help" => "显示帮助",
        "Set an environment variable for the launched process" => "为启动的进程设置环境变量",
        "Manage saved SSH machines" => "管理已保存的 SSH 机器",
        "List saved SSH machines" => "列出已保存的 SSH 机器",
        "Check saved machines without prompting for authentication" => "检查已保存的机器，不提示进行身份验证",
        "Authenticate a saved machine in this terminal and verify connectivity" => "在此终端中对已保存的机器进行身份验证，并确认连通性",
        "Prepare the remote Herdr server and save an SSH machine" => "准备远程 Herdr 服务并保存 SSH 机器",
        "Set the machine label shown in the sidebar (defaults to the SSH host, or host/session)" => "设置侧边栏中显示的机器标签（默认为 SSH 主机，或主机/会话）",
        "Select a session explicitly (default without an interactive terminal)" => "显式选择会话（没有交互式终端时使用默认会话）",
        "Set the machine label shown in the sidebar" => "设置侧边栏中显示的机器标签",
        "Generate shell completion scripts" => "生成 shell 补全脚本",
        "Shell to generate completions for" => "要为其生成补全脚本的 shell",
        "Are you an AI? Use these resources ONLY IF your task specifically asks you to:" => "你是 AI 吗？仅当你的任务明确要求时，才使用以下资源：",
        "  Help a human understand or set up Herdr for the first time:" => "  帮助人类用户首次了解或设置 Herdr：",
        "  Debug or investigate a problem with Herdr:" => "  调试或排查 Herdr 的问题：",
        "  Control Herdr panes, agents, or workspaces:" => "  控制 Herdr 的窗格、编程助手或工作区：",
        "    SKIP if a Herdr skill is already in your context. Otherwise run: herdr --skill" => "    如果你的上下文中已有 Herdr skill，请跳过。否则运行：herdr --skill",
        "Common commands:" => "常用命令：",
        "Launch or attach to the persistent session" => "启动或连接到持久会话",
        "Generate shell completions for zsh" => "生成 zsh 的补全脚本",
        "Stop the running server via the API socket" => "通过 API 套接字停止运行中的服务",
        "Choose the stable or preview update channel" => "选择稳定或预览更新通道",
        "Reload config.toml in the running server" => "在运行中的服务中重载 config.toml",
        "Back up config.toml and remove custom keybindings" => "备份 config.toml 并移除自定义快捷键",
        "Manage the stable or preview update channel" => "管理稳定或预览更新通道",
        "Workspace helpers over the socket API" => "基于套接字 API 的工作区辅助命令",
        "Git worktree helpers over the socket API" => "基于套接字 API 的 Git worktree 辅助命令",
        "Tab helpers over the socket API" => "基于套接字 API 的标签页辅助命令",
        "Notification helpers over the socket API" => "基于套接字 API 的通知辅助命令",
        "Agent/terminal helpers over the socket API" => "基于套接字 API 的编程助手/终端辅助命令",
        "Pane control helpers over the socket API" => "基于套接字 API 的窗格控制辅助命令",
        "Advanced commands:" => "高级命令：",
        "Run as headless server" => "作为无界面服务运行",
        "Options:" => "选项：",
        "Keybindings for --remote app attach (default: local)" => "应用通过 --remote 连接时所用的快捷键（默认：local）",
        "Show this help" => "显示此帮助",
        "Config: {0}" => "配置：    {0}",
        "Logs:   {0}" => "日志：    {0}",
        "Home:   https://cnb.cool/boris007/herdr" => "主页：    https://cnb.cool/boris007/herdr",
        "{0} (plus herdr-client.log, herdr-server.log)" => {
            "{0}（另含 herdr-client.log、herdr-server.log）"
        }
        "Env:    HERDR_CONFIG_PATH overrides config file path" => "环境变量：HERDR_CONFIG_PATH 覆盖配置文件路径",
        "        HERDR_LANGUAGE sets the language when the config has none (en, zh)" => "          HERDR_LANGUAGE 在配置未指定语言时设置语言（en, zh）",
        "Herdr update channel set to {0} in {1}." => "Herdr 更新通道已在 {1} 中设置为 {0}。",
        "Could not safely update `update.channel` in {0}; leaving it unchanged." => "无法在 {0} 中安全更新 `update.channel`，已保持原文件不变。",
        "herdr channel commands:" => "herdr channel 命令：",
        "print the configured update channel" => "显示已配置的更新通道",
        "choose the update channel" => "选择更新通道",
        "config: ok" => "配置：正常",
        "config: issues found" => "配置：发现问题",
        "No config file found at {0}. Built-in v2 keybindings already apply." => "在 {0} 未找到配置文件。内置 v2 快捷键已经生效。",
        "No [keys] config found in {0}. Built-in v2 keybindings already apply." => "在 {0} 中未找到 [keys] 配置。内置 v2 快捷键已经生效。",
        "Created backup: {0}" => "已创建备份：{0}",
        "Removed [keys], [keys.indexed], and [[keys.command]] from {0}." => "已从 {0} 中移除 [keys]、[keys.indexed] 和 [[keys.command]]。",
        "Built-in v2 keybindings will apply after Herdr restarts or reloads config." => "Herdr 重启或重载配置后，内置 v2 快捷键将会生效。",
        "If a Herdr server is running, run `herdr server reload-config` to apply this now." => "如果 Herdr 服务正在运行，请运行 `herdr server reload-config` 使更改立即生效。",
        "To restore: cp {0} {1}" => "恢复方法：cp {0} {1}",
        "stopped session {0}" => "已停止会话 {0}",
        "deleted session {0}" => "已删除会话 {0}",
        "herdr config commands:" => "herdr config 命令：",
        "validate config.toml and print diagnostics" => "校验 config.toml 并打印诊断信息",
        "back up config.toml and remove custom keybindings" => "备份 config.toml 并移除自定义快捷键",
        "herdr terminal commands:" => "herdr terminal 命令：",
        "  detach from direct attach with ctrl+b q; send literal ctrl+b with ctrl+b ctrl+b" => "  直接连接时用 ctrl+b q 分离；用 ctrl+b ctrl+b 发送字面的 ctrl+b",
        "herdr session commands:" => "herdr session 命令：",
        "  use 'default' as <name> to target the default session for stop" => "  stop 时可将 'default' 用作 <name>，以默认会话为目标",
        "herdr pane commands:" => "herdr pane 命令：",
        "herdr agent commands:" => "herdr agent 命令：",
        "  targets accept unique agent names and pane ids that currently host agents" => "  目标可写唯一的编程助手名称，或当前运行着编程助手的窗格 id",
        "  kinds: {0}" => "  种类：{0}",
        "herdr plugin commands:" => "herdr plugin 命令：",
        "herdr plugin action commands:" => "herdr plugin action 命令：",
        "herdr plugin pane commands:" => "herdr plugin pane 命令：",
        "No GitHub-managed plugins installed." => "没有安装由 GitHub 管理的插件。",
        "{0} is already up to date." => "{0} 已是最新版本。",
        "Updated {0} from {1}." => "已从 {1} 更新 {0}。",
        "Installed {0} from {1}." => "已从 {1} 安装 {0}。",
        "Uninstalled {0}." => "已卸载 {0}。",
        "No plugins installed." => "没有安装任何插件。",
        "Usage:" => "用法：",
        "Add prepares the remote Herdr installation and starts its server before saving." => "add 会先准备远程 Herdr 安装并启动其服务，再保存。",
        "Missing or incompatible installations require approval in an interactive terminal." => "缺失或不兼容的安装需要在交互式终端中批准。",
        "Changes apply automatically to open local Herdr clients." => "更改会自动应用到已打开的本地 Herdr 客户端。",
        "Removing or disabling a machine leaves its remote sessions running." => "移除或停用机器后，其远程会话仍在运行。",
        "Saved machines contain only a label, SSH target, explicit Herdr session, and enabled state." => "保存的机器只包含标签、SSH 目标、显式 Herdr 会话和启用状态。",
        "SSH credentials and key material remain owned by OpenSSH." => "SSH 凭据和密钥材料仍由 OpenSSH 管理。",
        "No saved SSH machines." => "没有已保存的 SSH 机器。",
        "Machine {0} is reachable. Open Herdr clients retry within 30 seconds." => "机器 {0} 可访问。已打开的 Herdr 客户端会在 30 秒内重试。",
        "Saved SSH machine {0}. Remote server is ready." => "已保存 SSH 机器 {0}。远程服务已就绪。",
        "Open Herdr clients connect automatically." => "已打开的 Herdr 客户端会自动连接。",
        "Renamed SSH machine {0}." => "已重命名 SSH 机器 {0}。",
        "Removed SSH machine {0}." => "已移除 SSH 机器 {0}。",
        "Enabled SSH machine {0}." => "已启用 SSH 机器 {0}。",
        "Disabled SSH machine {0}." => "已停用 SSH 机器 {0}。",
        "wrote API schema to {0}" => "已将 API schema 写入 {0}",
        "Use `herdr api schema --json` to print the full schema." => "使用 `herdr api schema --json` 打印完整 schema。",
        "Use `herdr api schema --output PATH` to write it to a file." => "使用 `herdr api schema --output PATH` 将其写入文件。",
        "herdr api commands:" => "herdr api 命令：",
        "herdr integration commands:" => "herdr integration 命令：",
        "herdr notification commands:" => "herdr notification 命令：",
        "  local override shadows cached remote rules" => "  本地覆盖会遮蔽缓存的远程规则",
        "live handoff complete; server log: {0}" => "实时交接完成；服务日志：{0}",
        "herdr server commands:" => "herdr server 命令：",
        "run as headless server" => "作为无界面服务运行",
        "allow ordinary same-account clients to control an elevated server" => "允许同一账户的普通客户端控制这个以提升权限运行的服务",
        "stop the running server via the API socket" => "通过 API 套接字停止运行中的服务",
        "hand off live panes to a new local server" => "把活动窗格实时交接给新的本地服务",
        "reload config.toml in the running server" => "在运行中的服务中重载 config.toml",
        "show agent detection manifest status" => "显示编程助手检测清单的状态",
        "fetch and reload agent detection manifests" => "获取并重载编程助手检测清单",
        "reload agent detection manifests in the running server" => "在运行中的服务中重载编程助手检测清单",
        "herdr status commands:" => "herdr status 命令：",
        "show local client and running server status" => "显示本地客户端与运行中服务的状态",
        "show running server status" => "显示运行中服务的状态",
        "show local client binary status" => "显示本地客户端二进制文件的状态",
        "herdr tab commands:" => "herdr tab 命令：",
        "herdr workspace commands:" => "herdr workspace 命令：",
        "herdr worktree commands:" => "herdr worktree 命令：",
        "checking {0} channel for updates..." => "正在检查 {0} 通道是否有更新…",
        "already up to date ({0})" => "已是最新版本（{0}）",
        "installing {0} with the Windows installer..." => "正在使用 Windows 安装程序安装 {0}…",
        "downloading {0}..." => "正在下载 {0}…",
        "downloaded {0}" => "已下载 {0}",
        "installed {0}" => "已安装 {0}",
        "Open a new terminal, or reconnect SSH, then start Herdr again to use the updated client. Running servers remain active; restart them later only if you need server-side changes from {0}." => "请打开新的终端，或重新连接 SSH，然后再次启动 Herdr 以使用更新后的客户端。正在运行的服务会保持运行；只有需要 {0} 中的服务端更改时才需重启它们。",
        "Herdr was not updated." => "Herdr 未更新。",
        "Stop running Herdr sessions when ready, then run `herdr update` again." => "准备好后请停止正在运行的 Herdr 会话，然后再次运行 `herdr update`。",
        "your SSH machines run their own herdr and may be older:" => "你的 SSH 机器各自运行着自己的 herdr，版本可能较旧：",
        "run `herdr update` on each one. it will tell you what to restart there." => "请在每台机器上运行 `herdr update`，它会告诉你需要在那里重启什么。",
        "running herdr targets:" => "正在运行的 herdr 目标：",
        "handoff supported" => "支持实时交接",
        "too old for handoff" => "版本过旧，无法实时交接",
        "  {0}: server v{1} ({2})" => "  {0}：服务 v{1}（{2}）",
        "  {0}: server v{1}" => "  {0}：服务 v{1}",
        "  update: {0}" => "  更新：{0}",
        "Running sessions that must stop to use {0}:" => "以下正在运行的会话必须停止才能使用 {0}：",
        "If you choose no, these sessions keep using the old server until you stop them." => "如果选择否，这些会话会继续使用旧的服务，直到你停止它们。",
        "Stop the old server after installing? Stopping exits pane processes." => "安装后停止旧的服务吗？停止会结束窗格进程。",
        "stop after installing? [y/N] " => "安装后停止吗？[y/N/是/否] ",
        "please answer y or n" => "请回答 y 或 n（也可回答 是 或 否）",
        "To complete the update, Herdr must stop {0} running {1}." => "要完成更新，Herdr 必须停止 {0} 个正在运行的{1}。",
        "This stops active pane processes, including shells, dev servers, and tests." => "这会结束活动窗格的进程，包括 shell、开发服务器和测试。",
        "  {0} {1}: server v{2}" => "  {0} {1}：服务 v{2}",
        "Stop running {0} and install {1} now? [y/N] " => "现在停止正在运行的{0}并安装 {1} 吗？[y/N/是/否] ",
        "asking {0} {1} to hand off live panes to the updated server..." => "正在请求{0} {1} 将活动窗格实时交接给更新后的服务…",
        "live handoff complete for {0} {1}; pane processes should still be running." => "{0} {1} 的实时交接已完成；窗格进程应仍在运行。",
        "live handoff failed, but {0} {1} is still running with your panes." => "实时交接失败，但{0} {1} 仍在运行，你的窗格仍在其中。",
        "  installed: {0}" => "  已安装：{0}",
        "you can keep using the old server, or stop it now so the next `herdr` start uses {0}." => "你可以继续使用旧的服务，也可以现在停止它，这样下次启动 `herdr` 时就会使用 {0}。",
        "stopping the old server will exit its pane processes." => "停止旧的服务会结束其中的窗格进程。",
        "not stopping the old server from a non-interactive update; run `{0}` when you are ready." => "非交互式更新不会停止旧的服务；准备好后请运行 `{0}`。",
        "stop the old server now? [y/N] " => "现在停止旧的服务吗？[y/N/是/否] ",
        "live handoff failed for {0} {1}: {2}" => "{0} {1} 的实时交接失败：{2}",
        "the updated server is running for {0} {1}." => "更新后的服务正在为{0} {1} 运行。",
        "no herdr server is responding for session {0}. the binary was updated; run `{1}` to start {2}." => "没有 herdr 服务在为会话 {0} 响应。二进制文件已更新；请运行 `{1}` 以启动 {2}。",
        "no herdr server is responding at {0}. the binary was updated; restart with the same socket override to use {1}." => "{0} 处没有响应的 herdr 服务。二进制文件已更新；请用相同的套接字覆盖设置重新启动，以使用 {1}。",
        "herdr could not determine server state for {0} {1} after the failed handoff: {2}" => "实时交接失败后，herdr 无法确定{0} {1} 的服务状态：{2}",
        "if `{0}` does not reconnect cleanly, stop the old server with `{1}` and run `{0}` again." => "如果 `{0}` 无法顺利重新连接，请使用 `{1}` 停止旧的服务，然后再次运行 `{0}`。",
        "if reconnecting with the same socket override does not work, stop the old server with `{0}`." => "如果用相同的套接字覆盖设置无法重新连接，请使用 `{0}` 停止旧的服务。",
        "stopping herdr {0} {1}..." => "正在停止 herdr {0} {1}…",
        "run herdr again." => "请再次运行 herdr。",
        "session {0} was replaced; reconnect clients with `{1}`." => "会话 {0} 已替换；请使用 `{1}` 重新连接客户端。",
        "server {0} was replaced; reconnect using the same socket override." => "服务 {0} 已替换；请使用相同的套接字覆盖设置重新连接。",
        "{0} {1} kept running." => "{0} {1} 继续运行。",
        "Stopping exits active pane processes." => "停止会结束活动窗格的进程。",
        "Run `{0}`, then run `{1}` when ready to use {2}." => "请运行 `{0}`，准备好后再运行 `{1}` 以使用 {2}。",
        "Run `{0}`, then restart Herdr with the same socket override when ready to use {1}." => "请运行 `{0}`，准备好后用相同的套接字覆盖设置重新启动 Herdr 以使用 {1}。",
        "session {0} is stopped; run `{1}` again." => "会话 {0} 已停止；请再次运行 `{1}`。",
        "server {0} is stopped; restart it with the same socket override." => "服务 {0} 已停止；请用相同的套接字覆盖设置重新启动它。",
        "{0} {1} is still running server v{2}." => "{0} {1} 仍在运行服务 v{2}。",
        "session {0} state is unclear; run `{1}`, or stop the old server with `{2}` if reconnect fails." => "会话 {0} 的状态不明确；请运行 `{1}`，如果重新连接失败，请使用 `{2}` 停止旧的服务。",
        "server {0} state is unclear; reconnect with the same socket override, or stop it with `{1}` if reconnect fails." => "服务 {0} 的状态不明确；请用相同的套接字覆盖设置重新连接，如果重新连接失败，请使用 `{1}` 停止它。",
        "your running server is still v{0}. run {1} to reconnect; everything keeps working." => "你正在运行的服务仍是 v{0}。运行 {1} 即可重新连接；一切照常工作。",
        "server fixes in v{0} apply only after it restarts." => "v{0} 中的服务端修复要在它重启后才生效。",
        "when your agents are idle, run `{0}`, then {1}." => "等编程助手空闲时，请运行 `{0}`，然后 {1}。",
        "this closes running panes and their agents." => "这会关闭正在运行的窗格及其编程助手。",
        "your running servers are still older. reconnect as usual; everything keeps working." => "你正在运行的服务仍是旧版本。照常重新连接即可；一切照常工作。",
        "server fixes in v{0} apply only after each one restarts:" => "v{0} 中的服务端修复要在每个服务重启后才生效：",
        "  {0}  v{1}  `{2}`, then {3}" => "  {0}  v{1}  `{2}`，然后 {3}",
        "restart one when its agents are idle. this closes its panes and their agents." => "等某个服务的编程助手空闲时再重启它。这会关闭它的窗格及其编程助手。",
        "herdr with the same socket override" => "使用相同套接字覆盖设置的 herdr",
        "session" => "会话",
        "sessions" => "会话",
        "server" => "服务",
        "servers" => "服务",
        "target" => "目标",
        "targets" => "目标",
        "Exit server?" => "退出服务？",
        "Stopping the server exits all active pane processes." => {
            "停止服务会结束当前会话中全部活动窗格进程。"
        }
        "switch to GUI" => "切换到图形界面",
        "switch to terminal" => "切换到终端界面",
        "Launch the native GUI window (fails if no display is available)" => {
            "启动原生图形界面窗口（无图形环境时失败）"
        }
        "Launch in terminal (TUI) mode (default)" => "以终端（TUI）模式启动（默认）",


        // --------------------------------------------------------------------
        // === Diagnostic entries =============================================
        // Errors, failures, warnings and other internal messages. The English text
        // stays verbatim because logs, protocol payloads and scripts may match on
        // it; a Chinese note in full-width parentheses follows it. The tests parse
        // everything below this marker and require each value to be its key plus
        // such a note.
        // --------------------------------------------------------------------
        "popup already open" => "popup already open（弹窗已打开）",
        "no active workspace" => "no active workspace（无活动工作区）",
        "active workspace disappeared" => "active workspace disappeared（活动工作区已消失）",
        "active tab disappeared" => "active tab disappeared（活动标签页已消失）",
        "active tab has no focused pane" => {
            "active tab has no focused pane（活动标签页没有当前窗格）"
        }
        "terminal area too small for popup" => {
            "terminal area too small for popup（终端区域太小，放不下弹窗）"
        }
        "command selection does not belong to the requested pane" => {
            "command selection does not belong to the requested pane（命令选择不属于请求的窗格）"
        }
        "command pane does not belong to the requested tab" => {
            "command pane does not belong to the requested tab（命令窗格不属于请求的标签页）"
        }
        "command target does not belong to the requested workspace" => {
            "command target does not belong to the requested workspace（命令目标不属于请求的工作区）"
        }
        "no focused pane" => "no focused pane（无当前窗格）",
        "focused pane has no scrollback runtime" => {
            "focused pane has no scrollback runtime（当前窗格没有回滚区运行时）"
        }
        "workspace must have an active tab" => {
            "workspace must have an active tab（工作区必须有活动标签页）"
        }
        "focused pane disappeared" => "focused pane disappeared（当前窗格已消失）",
        "plugin overlay tab disappeared" => {
            "plugin overlay tab disappeared（插件弹层标签页已消失）"
        }
        "failed to create unique scrollback temp file" => {
            "failed to create unique scrollback temp file（创建回滚区临时文件失败）"
        }
        "opened scrollback" => "opened scrollback（已打开回滚区）",
        "agent name must start with a lowercase letter and contain only lowercase letters, digits, '-' or '_' (1-32 characters)" => {
            "agent name must start with a lowercase letter and contain only lowercase letters, digits, '-' or '_' (1-32 characters)（编程助手名必须以小写字母开头，只能含小写字母、数字、'-' 或 '_'（1-32 个字符））"
        }
        "agent start timeout must be greater than 3000ms and at most 300000ms" => {
            "agent start timeout must be greater than 3000ms and at most 300000ms（编程助手启动超时必须大于 3000 毫秒且不超过 300000 毫秒）"
        }
        "lost connection to remote Herdr: " => {
            "lost connection to remote Herdr（与远程 Herdr 失去连接）: "
        }
        "If the remote server survived the SSH or network drop, its panes may still be running." => {
            "If the remote server survived the SSH or network drop, its panes may still be running.（若远程服务在 SSH 或网络中断后仍存活，其窗格可能还在运行）"
        }
        "Run to reattach: " => "Run to reattach（运行以下命令重新连接）: ",
        "lost connection to server: " => "lost connection to server（与服务失去连接）: ",
        "protocol error: " => "protocol error（协议错误）: ",
        "detached from remote server" => "detached from remote server（已从远程服务分离）",
        "detached from server" => "detached from server（已从服务分离）",
        "server shut down" => "server shut down（服务已关闭）",
        "server closed connection" => "server closed connection（服务关闭了连接）",
        "SSH target must not contain a password" => {
            "SSH target must not contain a password（SSH 目标不能包含密码）"
        }
        "selected SSH endpoint is absent or disabled in the catalog" => {
            "selected SSH endpoint is absent or disabled in the catalog（所选 SSH 终端后端在目录中不存在或已停用）"
        }
        "endpoint catalog exceeds the storage limit" => {
            "endpoint catalog exceeds the storage limit（终端后端目录超出存储上限）"
        }
        "agent prompt must not be empty" => {
            "agent prompt must not be empty（编程助手提示词不能为空）"
        }
        "this server did not respond to the action" => {
            "this server did not respond to the action（此服务未响应该操作）"
        }
        "Herdr worktree actions require a path inside a Git work tree" => {
            "Herdr worktree actions require a path inside a Git work tree（Herdr 的 worktree 操作要求路径位于 Git 工作树内）"
        }
        "exactly one of path or branch is required" => {
            "exactly one of path or branch is required（path 与 branch 必须且只能提供一个）"
        }
        "unsupported interactive agent kind {0}" => {
            "unsupported interactive agent kind {0}（不支持的交互式编程助手类型 {0}）"
        }
        "agent target pane {0} not found" => {
            "agent target pane {0} not found（未找到编程助手目标窗格 {0}）"
        }
        "agent target pane {0} is not an available shell" => {
            "agent target pane {0} is not an available shell（编程助手目标窗格 {0} 不是可用 shell）"
        }

        // Connection diagnostics reported by the client (client/errors.rs)
        "failed to connect to server: " => "failed to connect to server（连接服务失败）: ",
        "\nIs herdr server running? Start it with `herdr server`." => {
            "\nIs herdr server running? Start it with `herdr server`.（Herdr 服务是否在运行？请执行 `herdr server` 启动。）"
        }
        "\nSocket path: " => "\nSocket path（套接字路径）: ",
        "server rejected handshake (version {0}): {1}" => {
            "server rejected handshake (version {0}): {1}（服务拒绝了握手，版本 {0}：{1}）"
        }
        "Run `{0}` to reattach" => "Run `{0}` to reattach（运行 `{0}` 重新连接）",

        // Diagnostics reported by the server process (app/agents.rs, worktrees)
        "agent arguments cannot be encoded safely for the target shell" => {
            "agent arguments cannot be encoded safely for the target shell（编程助手参数无法安全编码为目标 shell 命令）"
        }
        "agent target pane {0} has no live terminal" => {
            "agent target pane {0} has no live terminal（编程助手目标窗格 {0} 没有存活的终端）"
        }
        "agent name {0} is already used; candidates: {1}" => {
            "agent name {0} is already used; candidates: {1}（编程助手名 {0} 已被占用；候选项：{1}）"
        }
        "multiple worktrees matched branch" => {
            "multiple worktrees matched branch（有多个 worktree 匹配该分支）"
        }
        "endpoint returned an unexpected pane-scroll result" => {
            "endpoint returned an unexpected pane-scroll result（终端后端返回了意外的窗格滚动结果）"
        }
        "endpoint returned an unexpected word-selection result" => {
            "endpoint returned an unexpected word-selection result（终端后端返回了意外的选词结果）"
        }
        "invalid client shell state path: {0}" => {
            "invalid client shell state path: {0}（客户端 shell 状态路径无效：{0}）"
        }
        "failed to create client shell state directory: {0}" => {
            "failed to create client shell state directory: {0}（创建客户端 shell 状态目录失败：{0}）"
        }
        "failed to encode client shell state: {0}" => {
            "failed to encode client shell state: {0}（编码客户端 shell 状态失败：{0}）"
        }
        "failed to write client shell state: {0}" => {
            "failed to write client shell state: {0}（写入客户端 shell 状态失败：{0}）"
        }
        "failed to replace client shell state: {0}" => {
            "failed to replace client shell state: {0}（替换客户端 shell 状态失败：{0}）"
        }
        "endpoint did not publish its keybindings" => {
            "endpoint did not publish its keybindings（终端后端未发布其快捷键）"
        }
        "{0}; kept current keybinds" => "{0}; kept current keybinds（{0}；保留了当前快捷键）",
        "{0}; keeping previous [ui] settings" => {
            "{0}; keeping previous [ui] settings（{0}；保留之前的 [ui] 设置）"
        }
        "SSH endpoint label cannot be empty" => {
            "SSH endpoint label cannot be empty（SSH 终端后端标签不能为空）"
        }
        "SSH endpoint label must be at most {0} bytes and contain no control characters" => {
            "SSH endpoint label must be at most {0} bytes and contain no control characters（SSH 终端后端标签最多 {0} 字节，且不能包含控制字符）"
        }
        "SSH target must be at most {0} bytes and contain no control characters" => {
            "SSH target must be at most {0} bytes and contain no control characters（SSH 目标最多 {0} 字节，且不能包含控制字符）"
        }
        "Saved machines could not be reloaded; keeping current connections: {0}" => {
            "Saved machines could not be reloaded; keeping current connections: {0}（无法重载已保存的机器；保留当前连接：{0}）"
        }
        "connection was lost" => "connection was lost（连接已断开）",
        "direct terminal attach is not supported on Windows yet" => {
            "direct terminal attach is not supported on Windows yet（Windows 尚不支持直接连接终端）"
        }
        "duplicate endpoint profile id {0}" => {
            "duplicate endpoint profile id {0}（重复的终端后端配置 id {0}）"
        }
        "endpoint activation completed in an invalid phase" => {
            "endpoint activation completed in an invalid phase（终端后端激活在无效阶段完成）"
        }
        "endpoint activation completed without a surface" => {
            "endpoint activation completed without a surface（终端后端激活已完成，但没有 surface）"
        }
        "endpoint activation completed without a surface acknowledgement" => {
            "endpoint activation completed without a surface acknowledgement（终端后端激活已完成，但没有收到 surface 确认）"
        }
        "endpoint activation could not be sent" => {
            "endpoint activation could not be sent（无法发送终端后端激活请求）"
        }
        "endpoint activation did not include a surface resize" => {
            "endpoint activation did not include a surface resize（终端后端激活未包含 surface 尺寸调整）"
        }
        "endpoint activation lost its acknowledged surface evidence" => {
            "endpoint activation lost its acknowledged surface evidence（终端后端激活丢失了已确认的 surface 证据）"
        }
        "endpoint activation lost its coherent snapshot/surface pair" => {
            "endpoint activation lost its coherent snapshot/surface pair（终端后端激活丢失了连贯的快照/surface 配对）"
        }
        "endpoint batch lock poisoned" => "endpoint batch lock poisoned（终端后端批次锁已中毒）",
        "endpoint became unavailable during activation" => {
            "endpoint became unavailable during activation（激活期间终端后端变得不可用）"
        }
        "endpoint became unavailable during presentation synchronization" => {
            "endpoint became unavailable during presentation synchronization（呈现同步期间终端后端变得不可用）"
        }
        "endpoint catalog contains more than {0} SSH profiles" => {
            "endpoint catalog contains more than {0} SSH profiles（终端后端目录包含多于 {0} 个 SSH 配置）"
        }
        "endpoint connection is unavailable" => {
            "endpoint connection is unavailable（终端后端连接不可用）"
        }
        "endpoint connection task stopped unexpectedly: {0}" => {
            "endpoint connection task stopped unexpectedly: {0}（终端后端连接任务意外停止：{0}）"
        }
        "endpoint connection was lost while activating {0}" => {
            "endpoint connection was lost while activating {0}（激活 {0} 时终端后端连接断开）"
        }
        "endpoint did not acknowledge surface revocation" => {
            "endpoint did not acknowledge surface revocation（终端后端未确认 surface 撤销）"
        }
        "endpoint did not negotiate the semantic client shell" => {
            "endpoint did not negotiate the semantic client shell（终端后端未协商语义化客户端 shell）"
        }
        "endpoint error id {0} did not match {1}" => {
            "endpoint error id {0} did not match {1}（终端后端错误 id {0} 与 {1} 不匹配）"
        }
        "endpoint flush timed out" => "endpoint flush timed out（终端后端刷新超时）",
        "endpoint focus baseline could not be sent" => {
            "endpoint focus baseline could not be sent（无法发送终端后端焦点基线）"
        }
        "endpoint focus could not be sent" => {
            "endpoint focus could not be sent（无法发送终端后端焦点）"
        }
        "endpoint focus returned an unexpected result" => {
            "endpoint focus returned an unexpected result（终端后端焦点返回了意外结果）"
        }
        "endpoint handoff superseded by a newer selection" => {
            "endpoint handoff superseded by a newer selection（终端后端交接已被更新的选择取代）"
        }
        "endpoint handoff was rolled back" => {
            "endpoint handoff was rolled back（终端后端交接已回滚）"
        }
        "endpoint health check timed out" => {
            "endpoint health check timed out（终端后端健康检查超时）"
        }
        "endpoint is unavailable" => "endpoint is unavailable（终端后端不可用）",
        "endpoint metadata is not ready for this connection" => {
            "endpoint metadata is not ready for this connection（此连接的终端后端元数据尚未就绪）"
        }
        "endpoint must be updated before it can join the selected surface" => {
            "endpoint must be updated before it can join the selected surface（终端后端必须先更新，才能加入所选 surface）"
        }
        "Local needs a server update before it can participate in multi-machine viewing" => {
            "Local needs a server update before it can participate in multi-machine viewing（本机需要先更新服务，才能参与多机查看）"
        }
        "server stopped" => "server stopped（服务已停止）",
        "this machine needs a server update before it can participate in multi-machine viewing" => {
            "this machine needs a server update before it can participate in multi-machine viewing（这台机器需要先更新服务，才能参与多机查看）"
        }
        "endpoint output queue is full" => "endpoint output queue is full（终端后端输出队列已满）",
        "endpoint presentation effects fence could not be sent" => {
            "endpoint presentation effects fence could not be sent（无法发送终端后端呈现效果围栏）"
        }
        "endpoint presentation synchronization could not be sent" => {
            "endpoint presentation synchronization could not be sent（无法发送终端后端呈现同步请求）"
        }
        "endpoint profile id must be 32 lowercase hexadecimal characters" => {
            "endpoint profile id must be 32 lowercase hexadecimal characters（终端后端配置 id 必须是 32 个小写十六进制字符）"
        }
        "endpoint reported attention while activating" => {
            "endpoint reported attention while activating（终端后端在激活期间报告了需要关注的状态）"
        }
        "endpoint resize could not be sent" => {
            "endpoint resize could not be sent（无法发送终端后端尺寸调整）"
        }
        "endpoint response id {0} did not match {1}" => {
            "endpoint response id {0} did not match {1}（终端后端响应 id {0} 与 {1} 不匹配）"
        }
        "endpoint returned a chunked activation acknowledgement" => {
            "endpoint returned a chunked activation acknowledgement（终端后端返回了分块的激活确认）"
        }
        "endpoint write timed out" => "endpoint write timed out（终端后端写入超时）",
        "endpoint writer stopped" => "endpoint writer stopped（终端后端写入器已停止）",
        "expected Welcome message" => "expected Welcome message（应为 Welcome 消息）",
        "expected endpoint welcome" => "expected endpoint welcome（应为终端后端欢迎消息）",
        "failed to inspect endpoint catalog: {0}" => {
            "failed to inspect endpoint catalog: {0}（检查终端后端目录失败：{0}）"
        }
        "failed to open endpoint catalog {0}: {1}" => {
            "failed to open endpoint catalog {0}: {1}（打开终端后端目录 {0} 失败：{1}）"
        }
        "failed to read endpoint catalog: {0}" => {
            "failed to read endpoint catalog: {0}（读取终端后端目录失败：{0}）"
        }
        "failed to set up terminal" => "failed to set up terminal（终端初始化失败）",
        "invalid endpoint response: {0}" => {
            "invalid endpoint response: {0}（无效的终端后端响应：{0}）"
        }
        "invalid endpoint snapshot: {0}" => {
            "invalid endpoint snapshot: {0}（无效的终端后端快照：{0}）"
        }
        "invalid endpoint welcome: {0}" => {
            "invalid endpoint welcome: {0}（无效的终端后端欢迎消息：{0}）"
        }
        "notification target restarted" => "notification target restarted（通知目标已重启）",
        "pending endpoint focus baseline could not be sent" => {
            "pending endpoint focus baseline could not be sent（无法发送待处理的终端后端焦点基线）"
        }
        "pending endpoint host theme could not be sent" => {
            "pending endpoint host theme could not be sent（无法发送待处理的终端后端主机主题）"
        }
        "pending endpoint resize could not be sent" => {
            "pending endpoint resize could not be sent（无法发送待处理的终端后端尺寸调整）"
        }
        "server does not support the stable Herdr endpoint protocol; update this machine" => {
            "server does not support the stable Herdr endpoint protocol; update this machine（服务不支持稳定的 Herdr 终端后端协议；请更新本机）"
        }
        "server has no compatible endpoint core; update this machine" => {
            "server has no compatible endpoint core; update this machine（服务没有兼容的终端后端核心；请更新本机）"
        }
        "server sent an unnegotiated binary endpoint snapshot" => {
            "server sent an unnegotiated binary endpoint snapshot（服务发送了未经协商的二进制终端后端快照）"
        }
        "server shut down during handshake" => {
            "server shut down during handshake（握手期间服务已关闭）"
        }
        "source endpoint focus revoke could not be sent" => {
            "source endpoint focus revoke could not be sent（无法发送源终端后端的焦点撤销请求）"
        }
        "source endpoint release could not be sent" => {
            "source endpoint release could not be sent（无法发送源终端后端的释放请求）"
        }
        "stored endpoint catalog is invalid: {0}" => {
            "stored endpoint catalog is invalid: {0}（已存储的终端后端目录无效：{0}）"
        }
        "surface activation returned an invalid acknowledgement" => {
            "surface activation returned an invalid acknowledgement（surface 激活返回了无效的确认）"
        }
        "target endpoint release could not be sent" => {
            "target endpoint release could not be sent（无法发送目标终端后端的释放请求）"
        }
        "the previous endpoint is no longer connected" => {
            "the previous endpoint is no longer connected（上一个终端后端已不再连接）"
        }
        "unsupported endpoint catalog version {0}; expected {1}" => {
            "unsupported endpoint catalog version {0}; expected {1}（不支持的终端后端目录版本 {0}；应为 {1}）"
        }
        "unsupported mandatory endpoint snapshot codec {0}" => {
            "unsupported mandatory endpoint snapshot codec {0}（不支持的强制终端后端快照编解码器 {0}）"
        }
        "{0} did not produce a coherent surface in time" => {
            "{0} did not produce a coherent surface in time（{0} 未及时生成连贯的 surface）"
        }
        "{0}; source endpoint could not be restored" => {
            "{0}; source endpoint could not be restored（{0}；无法恢复源终端后端）"
        }
        "{0}; source endpoint could not be restored safely: {1}" => {
            "{0}; source endpoint could not be restored safely: {1}（{0}；无法安全恢复源终端后端：{1}）"
        }
        "{0}; source endpoint could not resume: {1}" => {
            "{0}; source endpoint could not resume: {1}（{0}；源终端后端无法恢复运行：{1}）"
        }
        "{0}; source endpoint presentation could not be synchronized" => {
            "{0}; source endpoint presentation could not be synchronized（{0}；无法同步源终端后端的呈现）"
        }
        "{0}; target endpoint could not be released safely: {1}" => {
            "{0}; target endpoint could not be released safely: {1}（{0}；无法安全释放目标终端后端：{1}）"
        }
        "{0}; the target connection was closed because no presentation owner could be proven" => {
            "{0}; the target connection was closed because no presentation owner could be proven（{0}；目标连接已关闭，因为无法证明呈现的所有者）"
        }
        // src/app/api/panes.rs
        "agent label must not be empty" => "agent label must not be empty（编程助手标签不能为空）",
        "cannot set and clear the same metadata field" => {
            "cannot set and clear the same metadata field（不能对同一元数据字段同时设置和清除）"
        }
        "closing this pane would close a worktree group" => {
            "closing this pane would close a worktree group（关闭此窗格将关闭整个 worktree 分组）"
        }
        "copy search query is too large" => "copy search query is too large（复制搜索的查询过长）",
        "missing metadata field to set or clear" => {
            "missing metadata field to set or clear（缺少要设置或清除的元数据字段）"
        }
        "missing source_pane_id" => "missing source_pane_id（缺少 source_pane_id）",
        "missing target_pane_id" => "missing target_pane_id（缺少 target_pane_id）",
        "moved pane is unavailable" => "moved pane is unavailable（被移动的窗格不可用）",
        "pane content changed" => "pane content changed（窗格内容已变化）",
        "pane is no longer focused" => "pane is no longer focused（窗格已不再处于聚焦状态）",
        "pane layout unavailable" => "pane layout unavailable（窗格布局不可用）",
        "pane metadata may contain at most {0} tokens" => {
            "pane metadata may contain at most {0} tokens（窗格元数据最多可包含 {0} 个令牌）"
        }
        "pane metadata may track at most {0} sequenced sources" => {
            "pane metadata may track at most {0} sequenced sources（窗格元数据最多可跟踪 {0} 个带序号的来源）"
        }
        "pane not found" => "pane not found（未找到窗格）",
        "pane not found: {0}" => "pane not found: {0}（未找到窗格：{0}）",
        "pane {0} not found" => "pane {0} not found（未找到窗格 {0}）",
        "provide either direction with optional pane_id, or source_pane_id and target_pane_id" => {
            "provide either direction with optional pane_id, or source_pane_id and target_pane_id（请提供 direction 且 pane_id 可选，或同时提供 source_pane_id 与 target_pane_id）"
        }
        "resume_argv requires the reporter to hold the pane; report its state with pane.report_agent first" => {
            "resume_argv requires the reporter to hold the pane; report its state with pane.report_agent first（resume_argv 要求上报者持有该窗格；请先用 pane.report_agent 上报其状态）"
        }
        "selection text is unavailable" => "selection text is unavailable（选区文本不可用）",
        "source pane could not be moved" => "source pane could not be moved（无法移动源窗格）",
        "source pane not found" => "source pane not found（未找到源窗格）",
        "source tab not found" => "source tab not found（未找到源标签页）",
        "tab {0} not found" => "tab {0} not found（未找到标签页 {0}）",
        "target pane could not be split" => "target pane could not be split（无法对目标窗格分屏）",
        "target pane {0} is not in tab {1}" => {
            "target pane {0} is not in tab {1}（目标窗格 {0} 不在标签页 {1} 中）"
        }
        "target pane {0} not found" => "target pane {0} not found（未找到目标窗格 {0}）",
        "target tab disappeared" => "target tab disappeared（目标标签页已消失）",
        "target workspace disappeared" => "target workspace disappeared（目标工作区已消失）",
        "terminal row is unavailable" => "terminal row is unavailable（终端行不可用）",
        "unknown state label: {0}" => "unknown state label: {0}（未知的状态标签：{0}）",
        "workspace {0} not found" => "workspace {0} not found（未找到工作区 {0}）",
        // src/app/api/plugins/mod.rs
        "plugin {0} is disabled" => "plugin {0} is disabled（插件 {0} 已停用）",
        "failed to load plugin registry: {0}" => {
            "failed to load plugin registry: {0}（加载插件注册表失败：{0}）"
        }
        "pane is no longer visible" => "pane is no longer visible（窗格已不再可见）",
        "pane runtime not found" => "pane runtime not found（未找到窗格运行时）",
        "pane viewport changed before link {0}" => {
            "pane viewport changed before link {0}（窗格视口在链接 {0} 之前已变化）"
        }
        "pane content or viewport changed during link {0}" => {
            "pane content or viewport changed during link {0}（窗格内容或视口在链接 {0} 期间已变化）"
        }
        "pane content changed before link {0}" => {
            "pane content changed before link {0}（窗格内容在链接 {0} 之前已变化）"
        }
        "plugin not found" => "plugin not found（未找到插件）",
        "plugin {0} manifest is unavailable" => {
            "plugin {0} manifest is unavailable（插件 {0} 的清单不可用）"
        }
        "invalid entrypoint id" => "invalid entrypoint id（入口点 id 无效）",
        "plugin pane entrypoint '{0}' not found" => {
            "plugin pane entrypoint '{0}' not found（未找到插件窗格入口点“{0}”）"
        }
        "width and height are only supported when placement is popup" => {
            "width and height are only supported when placement is popup（仅当 placement 为 popup 时才支持 width 与 height）"
        }
        "a popup pane is already open" => {
            "a popup pane is already open（已有一个弹窗窗格处于打开状态）"
        }
        "overlay and popup plugin panes target the active pane" => {
            "overlay and popup plugin panes target the active pane（弹层与弹窗插件窗格以活动窗格为目标）"
        }
        "split and zoomed plugin panes target an existing pane; use target_pane_id" => {
            "split and zoomed plugin panes target an existing pane; use target_pane_id（分屏与放大插件窗格以已有窗格为目标；请使用 target_pane_id）"
        }
        "tab plugin panes support workspace_id but not target_pane_id or direction" => {
            "tab plugin panes support workspace_id but not target_pane_id or direction（标签页式插件窗格支持 workspace_id，但不支持 target_pane_id 或 direction）"
        }
        "plugin pane not found" => "plugin pane not found（未找到插件窗格）",
        "invalid plugin id" => "invalid plugin id（插件 id 无效）",
        "invalid action id" => "invalid action id（操作 id 无效）",
        "plugin action not found" => "plugin action not found（未找到插件操作）",
        "plugin action id matches more than one action; include plugin_id" => {
            "plugin action id matches more than one action; include plugin_id（插件操作 id 匹配多个操作；请附上 plugin_id）"
        }
        "plugin id must be non-empty, <= 120 characters, and contain only ASCII letters, digits, colon, dot, underscore, or hyphen" => {
            "plugin id must be non-empty, <= 120 characters, and contain only ASCII letters, digits, colon, dot, underscore, or hyphen（插件 id 不能为空、不超过 120 个字符，且只能包含 ASCII 字母、数字、冒号、点、下划线或连字符）"
        }
        "plugin {0} link handler {1} references missing action {2}" => {
            "plugin {0} link handler {1} references missing action {2}（插件 {0} 的链接处理器 {1} 引用了不存在的操作 {2}）"
        }
        // src/app/api/plugins/{panes.rs,manifest.rs,runtime.rs}
        "plugin popup disappeared" => "plugin popup disappeared（插件弹窗已消失）",
        "plugin pane disappeared" => "plugin pane disappeared（插件窗格已消失）",
        "no active pane" => "no active pane（无活动窗格）",
        "workspace not found" => "workspace not found（未找到工作区）",
        "manifest path has no parent directory" => {
            "manifest path has no parent directory（清单路径没有上级目录）"
        }
        "plugin name is required" => "plugin name is required（必须填写插件名称）",
        "plugin version is required" => "plugin version is required（必须填写插件版本）",
        "plugin min_herdr_version is required" => {
            "plugin min_herdr_version is required（必须填写插件的 min_herdr_version）"
        }
        "plugin min_herdr_version must be a semantic version like {0}" => {
            "plugin min_herdr_version must be a semantic version like {0}（插件的 min_herdr_version 必须是形如 {0} 的语义化版本）"
        }
        "plugin requires Herdr {0} or newer; current Herdr is {1}" => {
            "plugin requires Herdr {0} or newer; current Herdr is {1}（插件要求 Herdr {0} 或更高版本；当前 Herdr 为 {1}）"
        }
        "GitHub plugin source requires managed_path" => {
            "GitHub plugin source requires managed_path（GitHub 插件源需要 managed_path）"
        }
        "GitHub plugin managed_path does not match the plugin id" => {
            "GitHub plugin managed_path does not match the plugin id（GitHub 插件的 managed_path 与插件 id 不匹配）"
        }
        "plugin manifest is not inside the managed checkout" => {
            "plugin manifest is not inside the managed checkout（插件清单不在受管理的检出目录内）"
        }
        "duplicate action id '{0}'" => "duplicate action id '{0}'（操作 id '{0}' 重复）",
        "unknown event '{0}'" => "unknown event '{0}'（未知事件 '{0}'）",
        "duplicate pane id '{0}'" => "duplicate pane id '{0}'（窗格 id '{0}' 重复）",
        "duplicate link handler id '{0}'" => {
            "duplicate link handler id '{0}'（链接处理器 id '{0}' 重复）"
        }
        "link handler '{0}' references unknown action '{1}'" => {
            "link handler '{0}' references unknown action '{1}'（链接处理器 '{0}' 引用了未知操作 '{1}'）"
        }
        "action title is required" => "action title is required（必须填写操作标题）",
        "invalid pane id" => "invalid pane id（窗格 id 无效）",
        "pane title is required" => "pane title is required（必须填写窗格标题）",
        "pane width and height are only supported when placement is popup" => {
            "pane width and height are only supported when placement is popup（仅当 placement 为 popup 时才支持窗格的 width 与 height）"
        }
        "event name is required" => "event name is required（必须填写事件名称）",
        "invalid link handler id" => "invalid link handler id（链接处理器 id 无效）",
        "link handler title is required" => {
            "link handler title is required（必须填写链接处理器标题）"
        }
        "link handler pattern is required" => {
            "link handler pattern is required（必须填写链接处理器 pattern）"
        }
        "invalid link handler action" => "invalid link handler action（链接处理器的操作无效）",
        "platforms must not be an empty array; omit the field to leave platforms undeclared" => {
            "platforms must not be an empty array; omit the field to leave platforms undeclared（platforms 不能为空数组；若不声明平台请省略该字段）"
        }
        "{0} does not support the current platform ({1})" => {
            "{0} does not support the current platform ({1})（当前平台 {1} 不受 {0} 支持）"
        }
        "command must contain non-empty argv strings" => {
            "command must contain non-empty argv strings（command 必须由非空的 argv 字符串组成）"
        }
        "command must not be empty" => "command must not be empty（command 不能为空）",
        "could not start plugin command: {0}" => {
            "could not start plugin command: {0}（无法启动插件命令：{0}）"
        }
        // src/app/api/{agents.rs,agent_view.rs}, src/app/{agent_view.rs,agent_resume.rs,agents.rs}
        "pty actor closed" => "pty actor closed（pty 执行器已关闭）",
        "could not start prompt completion waiter: {0}" => {
            "could not start prompt completion waiter: {0}（无法启动提示词完成等待器：{0}）"
        }
        "agent {0} is blocked and requires interactive input" => {
            "agent {0} is blocked and requires interactive input（编程助手 {0} 处于受阻状态，需要交互输入）"
        }
        "agent {0} is no longer the pane foreground process" => {
            "agent {0} is no longer the pane foreground process（编程助手 {0} 已不是该窗格的前台进程）"
        }
        "agent target {0} does not have a detected agent label" => {
            "agent target {0} does not have a detected agent label（编程助手目标 {0} 没有检测到编程助手标签）"
        }
        "unsupported key {0}" => "unsupported key {0}（不支持的按键 {0}）",
        "agent {0} is not an active named agent" => {
            "agent {0} is not an active named agent（编程助手 {0} 不是活动中的具名编程助手）"
        }
        "agent target {0} not found" => "agent target {0} not found（未找到编程助手目标 {0}）",
        "plugin-owned agent view source has an invalid plugin id" => {
            "plugin-owned agent view source has an invalid plugin id（插件所属的编程助手视图来源含有无效的插件 id）"
        }
        "plugin is disabled" => "plugin is disabled（插件已禁用）",
        "agent view sort may contain at most {0} fields" => {
            "agent view sort may contain at most {0} fields（编程助手视图排序最多包含 {0} 个字段）"
        }
        "agent view source must be non-empty, at most {0} characters, and contain only ASCII letters, digits, colon, dot, underscore, or hyphen" => {
            "agent view source must be non-empty, at most {0} characters, and contain only ASCII letters, digits, colon, dot, underscore, or hyphen（编程助手视图来源不能为空，最多 {0} 个字符，且只能包含 ASCII 字母、数字、冒号、点、下划线或连字符）"
        }
        "agent view label must be non-empty and at most {0} characters" => {
            "agent view label must be non-empty and at most {0} characters（编程助手视图标签不能为空，且最多 {0} 个字符）"
        }
        "agent view filter may be nested at most {0} levels" => {
            "agent view filter may be nested at most {0} levels（编程助手视图过滤器的嵌套不得超过 {0} 层）"
        }
        "agent view filter may contain at most {0} nodes" => {
            "agent view filter may contain at most {0} nodes（编程助手视图过滤器最多包含 {0} 个节点）"
        }
        "agent view all/any filters must not be empty" => {
            "agent view all/any filters must not be empty（编程助手视图的 all/any 过滤器不能为空）"
        }
        "agent view in filters require 1 to {0} values" => {
            "agent view in filters require 1 to {0} values（编程助手视图的 in 过滤器需要 1 到 {0} 个值）"
        }
        "agent view context type does not match the selected field" => {
            "agent view context type does not match the selected field（编程助手视图上下文类型与所选字段不匹配）"
        }
        "unknown agent status `{0}`" => "unknown agent status `{0}`（未知的编程助手状态 `{0}`）",
        "agent view value type does not match the selected field" => {
            "agent view value type does not match the selected field（编程助手视图的值类型与所选字段不匹配）"
        }
        "invalid agent view token `{0}`" => {
            "invalid agent view token `{0}`（无效的编程助手视图令牌 `{0}`）"
        }
        "Saved directory is unavailable. Restore the directory and restart this session." => {
            "Saved directory is unavailable. Restore the directory and restart this session.（保存的目录不可用。请恢复该目录并重启本会话。）"
        }
        "Could not start the saved shell: {0}. Fix the shell configuration and restart this session." => {
            "Could not start the saved shell: {0}. Fix the shell configuration and restart this session.（无法启动保存的 shell：{0}。请修复 shell 配置并重启本会话。）"
        }
        "agent target {0} is ambiguous; candidates: {1}" => {
            "agent target {0} is ambiguous; candidates: {1}（编程助手目标 {0} 不明确；候选项：{1}）"
        }
        "agent target does not currently host an agent" => {
            "agent target does not currently host an agent（编程助手目标当前未托管任何编程助手）"
        }
        "agent name cannot change while startup is pending" => {
            "agent name cannot change while startup is pending（启动尚在进行时无法更改编程助手名）"
        }
        // src/app/api/{layouts.rs,workspaces.rs,tabs.rs}
        "layout target not found" => "layout target not found（未找到布局目标）",
        "layout unavailable" => "layout unavailable（布局不可用）",
        "use either tab_id or workspace_id, not both" => {
            "use either tab_id or workspace_id, not both（请只提供 tab_id 或 workspace_id 其中之一，不能同时提供）"
        }
        "layout has no panes" => "layout has no panes（布局中没有窗格）",
        "tab not found" => "tab not found（未找到标签页）",
        "new layout tab disappeared" => "new layout tab disappeared（新布局标签页已消失）",
        "new layout unavailable" => "new layout unavailable（新布局不可用）",
        "ratio must be finite" => "ratio must be finite（比例必须是有限数值）",
        "split path not found" => "split path not found（未找到分屏路径）",
        "layout pane sizes do not match the layout" => {
            "layout pane sizes do not match the layout（布局窗格尺寸与布局不匹配）"
        }
        "pane command must not be empty" => "pane command must not be empty（窗格命令不能为空）",
        "layout has {0} panes; maximum is {1}" => {
            "layout has {0} panes; maximum is {1}（布局有 {0} 个窗格；最多为 {1} 个）"
        }
        "layout depth is {0}; maximum is {1}" => {
            "layout depth is {0}; maximum is {1}（布局深度为 {0}；最大为 {1}）"
        }
        "layout has more than {0} panes" => {
            "layout has more than {0} panes（布局的窗格数超过 {0} 个）"
        }
        "split ratio must be finite" => "split ratio must be finite（分屏比例必须是有限数值）",
        "insert_index {0} is out of bounds" => {
            "insert_index {0} is out of bounds（insert_index {0} 超出范围）"
        }
        "workspace_ids must not be empty" => {
            "workspace_ids must not be empty（workspace_ids 不能为空）"
        }
        "workspace {0} appears more than once" => {
            "workspace {0} appears more than once（工作区 {0} 出现了多次）"
        }
        "before_workspace_id must not be part of workspace_ids" => {
            "before_workspace_id must not be part of workspace_ids（before_workspace_id 不能包含在 workspace_ids 中）"
        }
        "workspace metadata may contain at most {0} tokens" => {
            "workspace metadata may contain at most {0} tokens（工作区元数据最多包含 {0} 个令牌）"
        }
        "workspace metadata may track at most {0} sequenced sources" => {
            "workspace metadata may track at most {0} sequenced sources（工作区元数据最多跟踪 {0} 个带序号的来源）"
        }
        "workspace has linked worktree workspaces; use --group (close_group=true in the API) to close the group" => {
            "workspace has linked worktree workspaces; use --group (close_group=true in the API) to close the group（该工作区拥有已链接的 worktree 工作区；请使用 --group（API 中为 close_group=true）关闭整个分组）"
        }
        "workspace disappeared" => "workspace disappeared（工作区已消失）",
        "closing this tab would close a worktree group" => {
            "closing this tab would close a worktree group（关闭此标签页将关闭整个 worktree 分组）"
        }
        "tab {0} could not be closed" => "tab {0} could not be closed（无法关闭标签页 {0}）",
        // src/app/api/worktrees.rs, src/app/api/worktrees/{reads.rs,deferred.rs}, src/worktree.rs
        "worktree path must be absolute" => {
            "worktree path must be absolute（worktree 路径必须是绝对路径）"
        }
        "worktree cannot be opened" => "worktree cannot be opened（无法打开 worktree）",
        "worktree checkout changed during discovery; retry the request" => {
            "worktree checkout changed during discovery; retry the request（worktree 检出目录在发现过程中发生了变化；请重试该请求）"
        }
        "source workspace should exist after membership ensure" => {
            "source workspace should exist after membership ensure（确保成员关系后源工作区应当存在）"
        }
        "opened worktree workspace should have an active tab" => {
            "opened worktree workspace should have an active tab（已打开的 worktree 工作区应当有活动标签页）"
        }
        "opened worktree workspace should have an active root pane" => {
            "opened worktree workspace should have an active root pane（已打开的 worktree 工作区应当有活动根窗格）"
        }
        "only one of workspace_id or cwd may be supplied" => {
            "only one of workspace_id or cwd may be supplied（workspace_id 与 cwd 只能提供一个）"
        }
        "workspace_id or cwd is required when no workspace is active" => {
            "workspace_id or cwd is required when no workspace is active（没有活动工作区时必须提供 workspace_id 或 cwd）"
        }
        "Herdr worktree actions require a workspace inside a Git work tree" => {
            "Herdr worktree actions require a workspace inside a Git work tree（Herdr 的 worktree 操作需要位于 Git 工作树内的工作区）"
        }
        "worktree path not found" => "worktree path not found（未找到 worktree 路径）",
        "worktree branch not found" => "worktree branch not found（未找到 worktree 分支）",
        "one match should exist" => "one match should exist（应当恰好有一个匹配项）",
        "too many worktree checks are pending; retry shortly" => {
            "too many worktree checks are pending; retry shortly（待处理的 worktree 检查过多；请稍后重试）"
        }
        "could not start worktree discovery: {0}" => {
            "could not start worktree discovery: {0}（无法启动 worktree 发现：{0}）"
        }
        "open discovery selects one worktree" => {
            "open discovery selects one worktree（打开操作的发现阶段应恰好选中一个 worktree）"
        }
        "worktree operation is already in progress for this checkout" => {
            "worktree operation is already in progress for this checkout（此 worktree 检出目录已有 worktree 操作正在进行）"
        }
        "could not start worktree creation: {0}" => {
            "could not start worktree creation: {0}（无法启动 worktree 创建：{0}）"
        }
        "workspace is not a Herdr-managed worktree checkout" => {
            "workspace is not a Herdr-managed worktree checkout（该工作区不是由 Herdr 管理的 worktree 检出目录）"
        }
        "workspace is not a linked worktree checkout" => {
            "workspace is not a linked worktree checkout（该工作区不是链接的 worktree 检出目录）"
        }
        "could not start worktree removal: {0}" => {
            "could not start worktree removal: {0}（无法启动 worktree 移除：{0}）"
        }
        "worktree create completed after the operation was superseded" => {
            "worktree create completed after the operation was superseded（worktree 创建已完成，但该操作已被后续操作取代）"
        }
        "created worktree but failed to open workspace: {0}" => {
            "created worktree but failed to open workspace: {0}（已创建 worktree，但打开工作区失败：{0}）"
        }
        "created worktree but failed to record workspace membership" => {
            "created worktree but failed to record workspace membership（已创建 worktree，但记录工作区成员关系失败）"
        }
        "created worktree workspace should have an active tab" => {
            "created worktree workspace should have an active tab（新建的 worktree 工作区应当有活动标签页）"
        }
        "created worktree workspace should have an active root pane" => {
            "created worktree workspace should have an active root pane（新建的 worktree 工作区应当有活动根窗格）"
        }
        "worktree remove completed after the operation was superseded" => {
            "worktree remove completed after the operation was superseded（worktree 移除已完成，但该操作已被后续操作取代）"
        }
        "removed worktree but lost worktree snapshot" => {
            "removed worktree but lost worktree snapshot（已移除 worktree，但丢失了 worktree 快照）"
        }
        "git status failed with status {0}" => {
            "git status failed with status {0}（git status 失败，退出状态为 {0}）"
        }
        "git show-ref failed with status {0}" => {
            "git show-ref failed with status {0}（git show-ref 失败，退出状态为 {0}）"
        }
        "{0} failed with status {1}" => "{0} failed with status {1}（{0} 失败，退出状态为 {1}）",
        "{0}; failed to remove leftover checkout {1}: {2}" => {
            "{0}; failed to remove leftover checkout {1}: {2}（{0}；移除残留的检出目录 {1} 失败：{2}）"
        }
        "git worktree list failed with status {0}" => {
            "git worktree list failed with status {0}（git worktree list 失败，退出状态为 {0}）"
        }
        // src/app/{api.rs,api_helpers.rs,custom_commands.rs,creation.rs}, src/app/api/env.rs
        "SSH agent registration requires a persistent local JSON API connection" => {
            "SSH agent registration requires a persistent local JSON API connection（SSH 代理注册需要持久的本机 JSON API 连接）"
        }
        "live handoff is only supported by the headless server" => {
            "live handoff is only supported by the headless server（仅无界面服务支持实时交接）"
        }
        "the release notes are no longer current" => {
            "the release notes are no longer current（版本说明已不是当前版本）"
        }
        "the product announcement is no longer current" => {
            "the product announcement is no longer current（产品公告已不是当前版本）"
        }
        "worktree discovery is handled asynchronously by the app runtime" => {
            "worktree discovery is handled asynchronously by the app runtime（worktree 发现由应用运行时异步处理）"
        }
        "worktree.create is handled asynchronously by the app runtime" => {
            "worktree.create is handled asynchronously by the app runtime（worktree.create 由应用运行时异步处理）"
        }
        "worktree.remove is handled asynchronously by the app runtime" => {
            "worktree.remove is handled asynchronously by the app runtime（worktree.remove 由应用运行时异步处理）"
        }
        "agent.prompt is handled asynchronously by the app runtime" => {
            "agent.prompt is handled asynchronously by the app runtime（agent.prompt 由应用运行时异步处理）"
        }
        "agent.wait is handled by the api server" => {
            "agent.wait is handled by the api server（agent.wait 由 api 服务处理）"
        }
        "no popup is open" => "no popup is open（没有打开的弹窗）",
        "method not implemented yet" => "method not implemented yet（方法尚未实现）",
        "env key must not be empty" => "env key must not be empty（环境变量名不能为空）",
        "env key {0} must not contain '='" => {
            "env key {0} must not contain '='（环境变量名 {0} 不能包含 '='）"
        }
        "env key must not contain NUL bytes" => {
            "env key must not contain NUL bytes（环境变量名不能包含 NUL 字节）"
        }
        "env value for {0} must not contain NUL bytes" => {
            "env value for {0} must not contain NUL bytes（环境变量 {0} 的值不能包含 NUL 字节）"
        }
        "metadata source must not be empty" => {
            "metadata source must not be empty（元数据来源不能为空）"
        }
        "metadata source must be 80 characters or fewer" => {
            "metadata source must be 80 characters or fewer（元数据来源最多 80 个字符）"
        }
        "metadata source may contain only ASCII letters, digits, colon, dot, underscore, and hyphen" => {
            "metadata source may contain only ASCII letters, digits, colon, dot, underscore, and hyphen（元数据来源只能包含 ASCII 字母、数字、冒号、点、下划线和连字符）"
        }
        "metadata ttl_ms must be at least 1" => {
            "metadata ttl_ms must be at least 1（元数据 ttl_ms 至少为 1）"
        }
        "metadata ttl_ms must be 86400000 or less" => {
            "metadata ttl_ms must be 86400000 or less（元数据 ttl_ms 至多为 86400000）"
        }
        "missing token to set or clear" => {
            "missing token to set or clear（没有要设置或清除的令牌）"
        }
        "a metadata report may update at most {0} tokens" => {
            "a metadata report may update at most {0} tokens（一次元数据上报最多更新 {0} 个令牌）"
        }
        "invalid metadata token key: {0}" => {
            "invalid metadata token key: {0}（元数据令牌键无效：{0}）"
        }
        "custom command manifest is stale; reload configuration" => {
            "custom command manifest is stale; reload configuration（自定义命令清单已过期；请重载配置）"
        }
        "tab not found: {0}" => "tab not found: {0}（未找到标签页：{0}）",
        "workspace not found: {0}" => "workspace not found: {0}（未找到工作区：{0}）",
        // src/server/headless.rs
        "server is shutting down" => "server is shutting down（服务正在关闭）",
        "terminal session {0} failed: connection is not pending terminal session" => {
            "terminal session {0} failed: connection is not pending terminal session（终端会话 {0} 失败：连接并非待处理的终端会话）"
        }
        "terminal session {0} failed: terminal target {1} not found" => {
            "terminal session {0} failed: terminal target {1} not found（终端会话 {0} 失败：未找到终端目标 {1}）"
        }
        "window title is empty" => "window title is empty（窗口标题为空）",
        "terminal attach failed: connection is not pending terminal attach" => {
            "terminal attach failed: connection is not pending terminal attach（终端连接失败：该连接并非待处理的终端连接）"
        }
        "terminal attach failed: terminal {0} already has an attached client; retry with --takeover" => {
            "terminal attach failed: terminal {0} already has an attached client; retry with --takeover（终端连接失败：终端 {0} 已有连接的客户端；请加 --takeover 重试）"
        }
        "terminal attach taken over" => "terminal attach taken over（终端连接已被接管）",
        "terminal attach failed: terminal {0} not found" => {
            "terminal attach failed: terminal {0} not found（终端连接失败：未找到终端 {0}）"
        }
        "terminal attach failed: terminal {0} has a read in progress; retry" => {
            "terminal attach failed: terminal {0} has a read in progress; retry（终端连接失败：终端 {0} 正在读取；请重试）"
        }
        "terminal attach ended: terminal {0} not found" => {
            "terminal attach ended: terminal {0} not found（终端连接已结束：未找到终端 {0}）"
        }
        "terminal {0} exited" => "terminal {0} exited（终端 {0} 已退出）",
        "live update in progress; reconnect after handoff completes" => {
            "live update in progress; reconnect after handoff completes（实时更新进行中；交接完成后请重新连接）"
        }
        // src/server/headless/{endpoint_requests.rs,lifecycle.rs}, src/server/client_commands.rs
        "this method is not available through the client shell command lane" => {
            "this method is not available through the client shell command lane（此方法不能通过客户端 shell 命令通道使用）"
        }
        "endpoint command targeted an earlier server boot" => {
            "endpoint command targeted an earlier server boot（终端后端命令指向了更早一次启动的服务）"
        }
        "this endpoint is still processing another command" => {
            "this endpoint is still processing another command（此终端后端仍在处理另一条命令）"
        }
        "this method requires an active client shell surface" => {
            "this method requires an active client shell surface（此方法需要处于活动状态的客户端 shell surface）"
        }
        "failed to start endpoint response bridge: {0}" => {
            "failed to start endpoint response bridge: {0}（启动终端后端响应桥接失败：{0}）"
        }
        "failed to serialize endpoint response" => {
            "failed to serialize endpoint response（序列化终端后端响应失败）"
        }
        "endpoint command ended without a response" => {
            "endpoint command ended without a response（终端后端命令结束时没有响应）"
        }
        "live handoff is only supported on Unix" => {
            "live handoff is only supported on Unix（实时交接仅在 Unix 上受支持）"
        }
        // src/server/{client_transport.rs,client_shell.rs}
        "client shell pane surface exceeds the safe geometry limit" => {
            "client shell pane surface exceeds the safe geometry limit（客户端 shell 窗格 surface 超出安全几何限制）"
        }
        "client shell cell pixel size exceeds the safe geometry limit" => {
            "client shell cell pixel size exceeds the safe geometry limit（客户端 shell 单元格像素尺寸超出安全几何限制）"
        }
        "method {0} is not available on this machine" => {
            "method {0} is not available on this machine（方法 {0} 在本机不可用）"
        }
        "invalid endpoint request: {0}" => "invalid endpoint request: {0}（终端后端请求无效：{0}）",
        "invalid endpoint hello: {0}" => "invalid endpoint hello: {0}（终端后端 hello 无效：{0}）",
        "endpoint generation {0} is unsupported; this server supports generation {1}" => {
            "endpoint generation {0} is unsupported; this server supports generation {1}（终端后端协议代次 {0} 不受支持；此服务支持代次 {1}）"
        }
        "client and server have no compatible endpoint core codecs" => {
            "client and server have no compatible endpoint core codecs（客户端与服务没有兼容的终端后端核心编解码器）"
        }
        "this client predates the stable endpoint protocol; upgrade the Herdr client" => {
            "this client predates the stable endpoint protocol; upgrade the Herdr client（此客户端早于稳定的终端后端协议；请升级 Herdr 客户端）"
        }
        "expected TerminalHello or ClientShellHello as first message" => {
            "expected TerminalHello or ClientShellHello as first message（首条消息应为 TerminalHello 或 ClientShellHello）"
        }
        // src/server/autodetect.rs
        "This session needs one final server update before Herdr can attach ({0}).\n\nserver: v{1} endpoint generation {2}\nclient: v{3} endpoint generation {4}\n\n{5}" => {
            "This session needs one final server update before Herdr can attach （此会话需要先完成最后一次服务更新，Herdr 才能连接）({0}).\n\nserver（服务）: v{1} endpoint generation（终端后端协议代次） {2}\nclient（客户端）: v{3} endpoint generation（终端后端协议代次） {4}\n\n{5}"
        }
        "failed to determine herdr executable path: {0}" => {
            "failed to determine herdr executable path: {0}（无法确定 herdr 可执行文件路径：{0}）"
        }
        "failed to spawn herdr server: {0}" => {
            "failed to spawn herdr server: {0}（启动 Herdr 服务失败：{0}）"
        }
        "cannot attach without a usable terminal: {0}; run inside a terminal" => {
            "cannot attach without a usable terminal: {0}; run inside a terminal（没有可用的终端，无法连接：{0}；请在终端中运行）"
        }
        "server did not become ready within {0}s (socket: {1}). The background server may still be starting; try `herdr` again, or check {2}" => {
            "server did not become ready within {0}s (socket: {1})（服务未在 {0} 秒内就绪（套接字：{1}））. The background server may still be starting; try `herdr` again, or check {2}（后台服务可能仍在启动；请重试 `herdr`，或查看 {2}）"
        }
        // src/api/{server.rs,client.rs,status.rs}, src/integration/version.rs
        "unknown method: {0}" => "unknown method: {0}（未知方法：{0}）",
        "herdr is already running (socket busy at {0})" => {
            "herdr is already running (socket busy at {0})（Herdr 已在运行，套接字被占用：{0}）"
        }
        "failed to dispatch request: {0}" => "failed to dispatch request: {0}（请求分发失败：{0}）",
        "timed out waiting for app response after {0} ms" => {
            "timed out waiting for app response after {0} ms（等待应用响应超时，已等待 {0} 毫秒）"
        }
        "app response channel closed" => "app response channel closed（应用响应通道已关闭）",
        "request handling failed: {0}" => "request handling failed: {0}（请求处理失败：{0}）",
        "client_shell.surface.set is only available through a client shell endpoint" => {
            "client_shell.surface.set is only available through a client shell endpoint（client_shell.surface.set 只能经客户端 shell 终端后端使用）"
        }
        "empty api response" => "empty api response（API 响应为空）",
        "unexpected api result: {0}" => "unexpected api result: {0}（意外的 API 结果：{0}）",
        "server status probe timed out" => "server status probe timed out（服务状态探测超时）",
        "server status request returned unexpected result: {0}" => {
            "server status request returned unexpected result: {0}（服务状态请求返回了意外结果：{0}）"
        }
        "{0} could not parse the {1} version from `{2}` output; hooks require {3} {4} or newer" => {
            "{0} could not parse the {1} version from `{2}` output; hooks require {3} {4} or newer（{0} 无法从 `{2}` 的输出中解析 {1} 的版本；钩子要求 {3} {4} 或更高版本）"
        }
        // src/integration/actions.rs
        "{0} integration is not supported on Windows" => {
            "{0} integration is not supported on Windows（{0} 集成在 Windows 上不受支持）"
        }
        // src/integration/targets.rs
        "{0} extension directory not found at {1}. install {0} first" => {
            "{0} extension directory not found at {1}. install {0} first（未在 {1} 找到 {0} 的扩展目录；请先安装 {0}）"
        }
        "Pi and OMP resolve to the same extension directory at {0}; configure separate agent directories before installing OMP" => {
            "Pi and OMP resolve to the same extension directory at {0}; configure separate agent directories before installing OMP（Pi 与 OMP 解析到同一个扩展目录 {0}；安装 OMP 之前请为两者配置各自的编程助手目录）"
        }
        "claude directory not found at {0}. install claude code first" => {
            "claude directory not found at {0}. install claude code first（未在 {0} 找到 claude 目录；请先安装 claude code）"
        }
        "codex config directory not found at {0}. install codex first" => {
            "codex config directory not found at {0}. install codex first（未在 {0} 找到 codex 配置目录；请先安装 codex）"
        }
        "failed to parse {0}: {1}" => "failed to parse {0}: {1}（解析 {0} 失败：{1}）",
        "kimi code config directory not found at {0}. install kimi code first" => {
            "kimi code config directory not found at {0}. install kimi code first（未在 {0} 找到 kimi code 配置目录；请先安装 kimi code）"
        }
        "copilot config directory not found at {0}. install github copilot cli first" => {
            "copilot config directory not found at {0}. install github copilot cli first（未在 {0} 找到 copilot 配置目录；请先安装 github copilot cli）"
        }
        "devin config directory not found at {0}. install devin cli first" => {
            "devin config directory not found at {0}. install devin cli first（未在 {0} 找到 devin 配置目录；请先安装 devin cli）"
        }
        "droid config directory not found at {0}. install droid first" => {
            "droid config directory not found at {0}. install droid first（未在 {0} 找到 droid 配置目录；请先安装 droid）"
        }
        "opencode config directory not found at {0}. install opencode first" => {
            "opencode config directory not found at {0}. install opencode first（未在 {0} 找到 opencode 配置目录；请先安装 opencode）"
        }
        "kilo config directory not found at {0}. install kilo first" => {
            "kilo config directory not found at {0}. install kilo first（未在 {0} 找到 kilo 配置目录；请先安装 kilo）"
        }
        "hermes config directory not found at {0}. install hermes agent first" => {
            "hermes config directory not found at {0}. install hermes agent first（未在 {0} 找到 hermes 配置目录；请先安装 hermes agent）"
        }
        "failed to remove {0}: {1}" => "failed to remove {0}: {1}（删除 {0} 失败：{1}）",
        "qodercli config directory not found at {0}. install qodercli first" => {
            "qodercli config directory not found at {0}. install qodercli first（未在 {0} 找到 qodercli 配置目录；请先安装 qodercli）"
        }
        "qwen code config directory not found at {0}. install qwen code first" => {
            "qwen code config directory not found at {0}. install qwen code first（未在 {0} 找到 qwen code 配置目录；请先安装 qwen code）"
        }
        "invalid install path: {0}" => "invalid install path: {0}（无效的安装路径：{0}）",
        "install target is not a file: {0}" => {
            "install target is not a file: {0}（安装目标不是文件：{0}）"
        }
        "stale install artifact exists for {0}" => {
            "stale install artifact exists for {0}（{0} 存在残留的安装产物）"
        }
        "{0}; rollback failed: {1}" => "{0}; rollback failed: {1}（{0}；回滚失败：{1}）",
        "hook entries for SessionStart must be an array" => {
            "hook entries for SessionStart must be an array（SessionStart 的钩子条目必须是数组）"
        }
        "letta code config directory not found at {0}. install letta code first" => {
            "letta code config directory not found at {0}. install letta code first（未在 {0} 找到 letta code 配置目录；请先安装 letta code）"
        }
        "cursor config directory not found at {0}. install cursor agent cli first" => {
            "cursor config directory not found at {0}. install cursor agent cli first（未在 {0} 找到 cursor 配置目录；请先安装 cursor agent cli）"
        }
        "cursor hooks file at {0} must be a JSON object" => {
            "cursor hooks file at {0} must be a JSON object（位于 {0} 的 cursor 钩子文件必须是 JSON 对象）"
        }
        "mastracode hooks file at {0} must be a JSON object" => {
            "mastracode hooks file at {0} must be a JSON object（位于 {0} 的 mastracode 钩子文件必须是 JSON 对象）"
        }
        "antigravity cli config directory not found at {0}. install antigravity cli first" => {
            "antigravity cli config directory not found at {0}. install antigravity cli first（未在 {0} 找到 antigravity cli 配置目录；请先安装 antigravity cli）"
        }
        "antigravity cli hooks file at {0} must be a JSON object" => {
            "antigravity cli hooks file at {0} must be a JSON object（位于 {0} 的 antigravity cli 钩子文件必须是 JSON 对象）"
        }
        "grok config directory not found at {0}. install grok cli first" => {
            "grok config directory not found at {0}. install grok cli first（未在 {0} 找到 grok 配置目录；请先安装 grok cli）"
        }
        // src/integration/{config_edit.rs,claude_settings.rs}
        "{0} at {1} must be a JSON object" => {
            "{0} at {1} must be a JSON object（位于 {1} 的 {0} 必须是 JSON 对象）"
        }
        "claude settings at {0} must be a JSON object" => {
            "claude settings at {0} must be a JSON object（位于 {0} 的 Claude 设置必须是 JSON 对象）"
        }
        "claude settings hooks at {0} must be a JSON object" => {
            "claude settings hooks at {0} must be a JSON object（位于 {0} 的 Claude 设置的 hooks 必须是 JSON 对象）"
        }
        "failed to create claude settings hooks object" => {
            "failed to create claude settings hooks object（无法创建 Claude 设置的 hooks 对象）"
        }
        "failed to create SessionStart hook array" => {
            "failed to create SessionStart hook array（无法创建 SessionStart 钩子数组）"
        }
        "failed to safely update claude settings at {0}" => {
            "failed to safely update claude settings at {0}（无法安全更新位于 {0} 的 Claude 设置）"
        }
        "JSON object property is missing a name" => {
            "JSON object property is missing a name（JSON 对象的属性缺少名称）"
        }
        "failed to decode JSON key: {0}" => {
            "failed to decode JSON key: {0}（解码 JSON 键失败：{0}）"
        }
        // src/detect/manifest.rs
        "bundled {0} manifest could not be compiled: {1}" => {
            "bundled {0} manifest could not be compiled: {1}（内置的 {0} 编程助手检测清单无法编译：{1}）"
        }
        "bundled {0} manifest is invalid: {1}" => {
            "bundled {0} manifest is invalid: {1}（内置的 {0} 编程助手检测清单无效：{1}）"
        }
        // src/remote/saved.rs
        "invalid SSH endpoint profile id" => {
            "invalid SSH endpoint profile id（SSH 终端后端配置 id 无效）"
        }
        // src/persist/{restore.rs,plugin_registry.rs}
        "too many plugin registry symlinks" => {
            "too many plugin registry symlinks（插件注册表符号链接层数过多）"
        }
        // src/config/io.rs
        "invalid onboarding setting: {0}; keeping current onboarding state" => {
            "invalid onboarding setting: {0}; keeping current onboarding state（引导设置无效：{0}；保留当前引导状态）"
        }
        "invalid language setting: expected a string; keeping current language state" => {
            "invalid language setting: expected a string; keeping current language state（语言设置无效：应为字符串；保留当前语言状态）"
        }
        // src/config/keybinds.rs
        "invalid endpoint command binding: {0}" => {
            "invalid endpoint command binding: {0}（终端后端命令的快捷键无效：{0}）"
        }
        "empty custom command: {0}; disabling custom command" => {
            "empty custom command: {0}; disabling custom command（自定义命令为空：{0}；已停用该自定义命令）"
        }
        "popup size on non-popup custom command: keys.command[{0}]; ignoring width and height" => {
            "popup size on non-popup custom command: keys.command[{0}]; ignoring width and height（非弹窗类型的自定义命令上设置了弹窗大小：keys.command[{0}]；已忽略 width 与 height）"
        }
        "range keybinding is only valid for indexed actions: {0} = {1}; disabling binding" => {
            "range keybinding is only valid for indexed actions: {0} = {1}; disabling binding（范围快捷键只适用于带序号的操作：{0} = {1}；已停用该快捷键）"
        }
        "invalid keybinding: {0} = {1}; disabling binding" => {
            "invalid keybinding: {0} = {1}; disabling binding（快捷键无效：{0} = {1}；已停用该快捷键）"
        }
        "indexed keybinding must use 1..9: {0} = {1}; disabling binding" => {
            "indexed keybinding must use 1..9: {0} = {1}; disabling binding（带序号的快捷键必须使用 1..9：{0} = {1}；已停用该快捷键）"
        }
        "invalid indexed keybinding: {0} = {1}; disabling binding" => {
            "invalid indexed keybinding: {0} = {1}; disabling binding（带序号的快捷键无效：{0} = {1}；已停用该快捷键）"
        }
        "navigate keybinding must not include prefix: {0} = {1}; disabling binding" => {
            "navigate keybinding must not include prefix: {0} = {1}; disabling binding（导航快捷键不能带前缀键：{0} = {1}；已停用该快捷键）"
        }
        "navigate keybinding cannot use esc: {0} = {1}; disabling binding" => {
            "navigate keybinding cannot use esc: {0} = {1}; disabling binding（导航快捷键不能使用 esc：{0} = {1}；已停用该快捷键）"
        }
        "{0}: kept {1}, disabled {2}" => "{0}: kept {1}, disabled {2}（{0}：保留 {1}，停用 {2}）",
        "reserved keybinding: {0} = {1} uses keys.prefix as the prefix-mode key; pressing the prefix twice sends a literal prefix key, so this binding is disabled" => {
            "reserved keybinding: {0} = {1} uses keys.prefix as the prefix-mode key; pressing the prefix twice sends a literal prefix key, so this binding is disabled（预留的快捷键：{0} = {1} 把 keys.prefix 用作前缀键模式的按键；连按两次前缀键会发送一个字面的前缀键，因此该快捷键已停用）"
        }
        "unsafe direct keybinding: {0} = {1} would intercept typing; use {2} to require the prefix; disabling binding" => {
            "unsafe direct keybinding: {0} = {1} would intercept typing; use {2} to require the prefix; disabling binding（不安全的直接快捷键：{0} = {1} 会拦截正常输入；请改用 {2} 以要求先按前缀；已停用该快捷键）"
        }
        "invalid keybinding: keys.prefix = {0}; ignoring prefix" => {
            "invalid keybinding: keys.prefix = {0}; ignoring prefix（快捷键无效：keys.prefix = {0}；已忽略该前缀）"
        }
        "invalid keybinding: keys.prefix; using fallback {0}" => {
            "invalid keybinding: keys.prefix; using fallback {0}（快捷键无效：keys.prefix；改用后备 {0}）"
        }
        // src/config/model.rs
        "right_click_passthrough_modifier must be empty, off, none, disabled, ctrl/control, alt/option, cmd/command/super, meta, hyper, or a + separated combination without shift" => {
            "right_click_passthrough_modifier must be empty, off, none, disabled, ctrl/control, alt/option, cmd/command/super, meta, hyper, or a + separated combination without shift（right_click_passthrough_modifier 必须为空、off、none、disabled、ctrl/control、alt/option、cmd/command/super、meta、hyper 之一，或为由 + 分隔且不含 shift 的组合）"
        }
        // src/config/{sidebar.rs,tab_bar.rs,window_title.rs}, src/config/sidebar/rules.rs
        "sidebar layouts may contain at most {0} rows" => {
            "sidebar layouts may contain at most {0} rows（侧边栏布局最多包含 {0} 行）"
        }
        "sidebar rows may contain at most {0} tokens" => {
            "sidebar rows may contain at most {0} tokens（侧边栏每行最多包含 {0} 个令牌）"
        }
        "sidebar token fg must be #RGB or #RRGGBB" => {
            "sidebar token fg must be #RGB or #RRGGBB（侧边栏令牌的 fg 必须是 #RGB 或 #RRGGBB）"
        }
        "sidebar tokens may contain at most 16 rules" => {
            "sidebar tokens may contain at most 16 rules（侧边栏令牌最多包含 16 条规则）"
        }
        "sidebar rules require a text-valued token" => {
            "sidebar rules require a text-valued token（侧边栏规则要求使用取值为文本的令牌）"
        }
        "unknown sidebar token `{0}`; custom tokens must start with `$`" => {
            "unknown sidebar token `{0}`; custom tokens must start with `$`（未知的侧边栏令牌 `{0}`；自定义令牌必须以 `$` 开头）"
        }
        "invalid custom sidebar token `{0}`" => {
            "invalid custom sidebar token `{0}`（无效的自定义侧边栏令牌 `{0}`）"
        }
        "unknown canonical agent id `{0}` in sidebar rows_by_agent" => {
            "unknown canonical agent id `{0}` in sidebar rows_by_agent（侧边栏 rows_by_agent 中出现未知的规范编程助手 id `{0}`）"
        }
        "sidebar rule requires exactly one of equals, contains, starts_with, gt, lt" => {
            "sidebar rule requires exactly one of equals, contains, starts_with, gt, lt（侧边栏规则必须且只能设置 equals、contains、starts_with、gt、lt 之一）"
        }
        "sidebar numeric rule threshold must be finite" => {
            "sidebar numeric rule threshold must be finite（侧边栏数值规则的阈值必须是有限数）"
        }
        "ignore_case applies only to sidebar text conditions" => {
            "ignore_case applies only to sidebar text conditions（ignore_case 只适用于侧边栏的文本条件）"
        }
        "datetime format is empty" => "datetime format is empty（日期时间格式为空）",
        "ui.tab_bar_right may contain at most {0} entries; ignoring extras" => {
            "ui.tab_bar_right may contain at most {0} entries; ignoring extras（ui.tab_bar_right 最多包含 {0} 个条目；多出的条目已忽略）"
        }
        "ui.tab_bar_right[{0}] datetime format is empty; hiding entry" => {
            "ui.tab_bar_right[{0}] datetime format is empty; hiding entry（ui.tab_bar_right[{0}] 的日期时间格式为空；已隐藏该条目）"
        }
        "ui.tab_bar_right[{0}] has {1}; hiding entry" => {
            "ui.tab_bar_right[{0}] has {1}; hiding entry（ui.tab_bar_right[{0}] 存在问题：{1}；已隐藏该条目）"
        }
        "ui.window_title {0}; leaving the outer terminal title alone" => {
            "ui.window_title {0}; leaving the outer terminal title alone（ui.window_title {0}；保持外层终端标题不变）"
        }
        "invalid sound file: {0} = {1} resolves to {2}; using default sound" => {
            "invalid sound file: {0} = {1} resolves to {2}; using default sound（无效的声音文件：{0} = {1} 解析为 {2}；改用默认声音）"
        }
        // src/{workspace.rs,pane.rs}
        "workspace must always have at least one active tab" => {
            "workspace must always have at least one active tab（工作区必须始终至少有一个活动标签页）"
        }
        "workspace must always have at least one tab" => {
            "workspace must always have at least one tab（工作区必须始终至少有一个标签页）"
        }
        "login shell {0} is not executable" => {
            "login shell {0} is not executable（登录 shell {0} 不可执行）"
        }
        "login shell {0} was not found on PATH" => {
            "login shell {0} was not found on PATH（在 PATH 中找不到登录 shell {0}）"
        }
        "argv must not be empty" => "argv must not be empty（argv 不能为空）",
        // src/session.rs
        "usage: herdr session attach <name>" => {
            "usage: herdr session attach <name>（用法：herdr session attach <name>）"
        }
        "missing value for --session" => "missing value for --session（--session 缺少参数值）",
        "{0} is not running or cannot be reached at {1}: {2}" => {
            "{0} is not running or cannot be reached at {1}: {2}（{0} 未运行或无法连接到 {1}：{2}）"
        }
        "session name cannot be empty" => "session name cannot be empty（会话名不能为空）",
        "session name cannot be longer than {0} bytes" => {
            "session name cannot be longer than {0} bytes（会话名不能超过 {0} 字节）"
        }
        "session name cannot be . or .." => {
            "session name cannot be . or ..（会话名不能为 . 或 ..）"
        }
        "session name may only contain ASCII letters, numbers, '.', '_' and '-'" => {
            "session name may only contain ASCII letters, numbers, '.', '_' and '-'（会话名只能包含 ASCII 字母、数字、'.'、'_' 和 '-'）"
        }
        // src/popup_size.rs
        "string sizes must be percentages like 80%; use a number for cells" => {
            "string sizes must be percentages like 80%; use a number for cells（字符串形式的大小必须是百分比，如 80%；单元格数请直接写数字）"
        }
        "a cell count or percentage string like 80%" => {
            "a cell count or percentage string like 80%（单元格数或百分比字符串，如 80%）"
        }
        "cell count must fit in u16" => "cell count must fit in u16（单元格数必须在 u16 范围内）",
        "cell count must be between 0 and 65535" => {
            "cell count must be between 0 and 65535（单元格数必须在 0 到 65535 之间）"
        }
        "must be a number of cells or a percentage like 80%" => {
            "must be a number of cells or a percentage like 80%（必须是单元格数，或写成 80% 这样的百分比）"
        }
        "percentage must be between 1% and 100%" => {
            "percentage must be between 1% and 100%（百分比必须在 1% 到 100% 之间）"
        }
        // src/server/headless/bootstrap.rs
        "missing handoff socket" => "missing handoff socket（缺少交接套接字）",
        "missing handoff token" => "missing handoff token（缺少交接令牌）",
        "error: herdr server is already running" => {
            "error: herdr server is already running（错误：Herdr 服务已在运行）"
        }
        "api socket: {0}" => "api socket: {0}（api 套接字：{0}）",
        "client socket: {0}" => "client socket: {0}（客户端套接字：{0}）",
        // src/pty/actor.rs, src/remote.rs, src/remote/{process.rs,host.rs,args.rs}
        "queued write returned another command" => {
            "queued write returned another command（排队写入返回了另一条命令）"
        }
        "pty input queue is full" => "pty input queue is full（pty 输入队列已满）",
        "agent prompt timed out before input submission" => {
            "agent prompt timed out before input submission（编程助手提示词在提交输入前已超时）"
        }
        "failed to connect to remote Herdr API socket {0}: {1}" => {
            "failed to connect to remote Herdr API socket {0}: {1}（连接远程 Herdr API 套接字 {0} 失败：{1}）"
        }
        "usage: herdr remote-api-bridge [--check]" => {
            "usage: herdr remote-api-bridge [--check]（用法：herdr remote-api-bridge [--check]）"
        }
        "SSH command stdout was not captured" => {
            "SSH command stdout was not captured（未捕获 SSH 命令的标准输出）"
        }
        "SSH command stderr was not captured" => {
            "SSH command stderr was not captured（未捕获 SSH 命令的错误输出）"
        }
        "noninteractive SSH command timed out" => {
            "noninteractive SSH command timed out（非交互 SSH 命令已超时）"
        }
        "SSH stdout reader panicked" => "SSH stdout reader panicked（读取 SSH 标准输出的线程崩溃）",
        "SSH stderr reader panicked" => "SSH stderr reader panicked（读取 SSH 错误输出的线程崩溃）",
        "unsupported remote client bridge option" => {
            "unsupported remote client bridge option（不支持的远程客户端桥接选项）"
        }
        "failed to connect to remote Herdr client socket {0}: {1}" => {
            "failed to connect to remote Herdr client socket {0}: {1}（连接远程 Herdr 客户端套接字 {0} 失败：{1}）"
        }
        "remote server status API is unavailable" => {
            "remote server status API is unavailable（远程服务状态 API 不可用）"
        }
        "remote herdr server needs one final update before this bridge can attach; rerun `herdr --remote` from an interactive terminal to approve it" => {
            "remote herdr server needs one final update before this bridge can attach; rerun `herdr --remote` from an interactive terminal to approve it（远程 Herdr 服务需要再更新一次，此桥接才能连接；请在交互式终端中重新运行 `herdr --remote` 以批准更新）"
        }
        "--remote-keybindings must be 'local' or 'server'" => {
            "--remote-keybindings must be 'local' or 'server'（--remote-keybindings 必须为 'local' 或 'server'）"
        }
        "missing value for --remote-keybindings" => {
            "missing value for --remote-keybindings（--remote-keybindings 缺少值）"
        }
        "argument {0} is not valid UTF-8" => {
            "argument {0} is not valid UTF-8（参数 {0} 不是有效的 UTF-8）"
        }
        "--remote can only be used with the default launch command" => {
            "--remote can only be used with the default launch command（--remote 只能与默认的启动命令一起使用）"
        }
        "unknown option: {0}" => "unknown option: {0}（未知的选项：{0}）",
        "note: " => "note（提示）: ",
        "failed to read agent explain file {0}: " => {
            "failed to read agent explain file {0}（读取编程助手 explain 文件 {0} 失败）: "
        }
        "agent start response did not include terminal_id" => {
            "agent start response did not include terminal_id（启动编程助手失败：回应里没有 terminal_id）"
        }
        "agent attach failed: response did not include terminal_id" => {
            "agent attach failed: response did not include terminal_id（连接编程助手失败：回应里没有 terminal_id）"
        }
        "expected {0}, detected {1}" => "expected {0}, detected {1}（预期 {0}，检测到 {1}）",
        "agent {0} is blocked during startup and is not ready for prompts" => {
            "agent {0} is blocked during startup and is not ready for prompts（编程助手 {0} 在启动期间处于阻塞状态，尚未准备好接收提示词）"
        }
        "agent process exited before becoming interactive" => {
            "agent process exited before becoming interactive（编程助手进程在进入交互状态之前已经退出）"
        }
        "named agent {0} no longer owns the target terminal" => {
            "named agent {0} no longer owns the target terminal（名为 {0} 的编程助手不再拥有目标终端）"
        }
        "timed out waiting for agent startup" => {
            "timed out waiting for agent startup（等待编程助手启动超时）"
        }
        "no herdr server is running at {0}; run `{1}` to start or attach it" => {
            "no herdr server is running at {0}; run `{1}` to start or attach it（没有正在运行的 herdr 服务：{0}；请运行 `{1}` 来启动或连接）"
        }
        "plugin not installed: {0}" => "plugin not installed: {0}（插件 {0} 没有安装）",
        "plugin is locally linked and cannot be updated: {0}" => {
            "plugin is locally linked and cannot be updated: {0}（插件 {0} 是本地链接的，无法更新）"
        }
        "error updating {0}" => "error updating {0}（更新 {0} 失败）",
        "update source now contains plugin {0}, expected {1}" => {
            "update source now contains plugin {0}, expected {1}（更新来源现在包含插件 {0}，预期为 {1}）"
        }
        "plugin update cancelled" => "plugin update cancelled（已取消插件更新）",
        "plugin install cancelled" => "plugin install cancelled（已取消插件安装）",
        "Plugin was not updated." => "Plugin was not updated.（插件没有更新。）",
        "Plugin was not installed." => "Plugin was not installed.（插件没有安装。）",
        "plugin files retained at {0}" => "plugin files retained at {0}（插件文件保留在 {0}）",
        "could not remove failed installation at {0}: " => {
            "could not remove failed installation at {0}（无法删除位于 {0} 的失败安装）: "
        }
        "Plugin cleanup deferred: " => "Plugin cleanup deferred（插件清理已推迟）: ",
        "installed GitHub plugin has no source owner" => {
            "installed GitHub plugin has no source owner（已安装的 GitHub 插件没有来源所有者）"
        }
        "installed GitHub plugin has no source repository" => {
            "installed GitHub plugin has no source repository（已安装的 GitHub 插件没有来源仓库）"
        }
        "plugin {0} is already linked from a local path; uninstall/unlink it before installing from GitHub" => {
            "plugin {0} is already linked from a local path; uninstall/unlink it before installing from GitHub（插件 {0} 已经从本地路径链接；请先卸载或解除链接，再从 GitHub 安装）"
        }
        "plugin {0} changed while its update was in progress; retry the update" => {
            "plugin {0} changed while its update was in progress; retry the update（插件 {0} 在更新过程中被改动；请重新更新）"
        }
        "expected plugin_list response" => {
            "expected plugin_list response（预期收到 plugin_list 响应）"
        }
        "Plugin update preview:" => "Plugin update preview:（插件更新预览：）",
        "Plugin install preview:" => "Plugin install preview:（插件安装预览：）",
        "  id: {0}" => "  id: {0}（标识）",
        "  name: {0}" => "  name: {0}（名称）",
        "  version: {0}" => "  version: {0}（版本）",
        "  source: {0}/{1}{2}" => "  source: {0}/{1}{2}（来源）",
        "  ref: {0}" => "  ref: {0}（引用）",
        "  commit: {0}" => "  commit: {0}（提交）",
        "  actions: {0}" => "  actions: {0}（操作数）",
        "  startup commands: {0}" => "  startup commands: {0}（启动命令数）",
        "  events: {0}" => "  events: {0}（事件数）",
        "  panes: {0}" => "  panes: {0}（窗格数）",
        "  link handlers: {0}" => "  link handlers: {0}（链接处理器数）",
        "  build commands: {0}" => "  build commands: {0}（构建命令数）",
        " (skipped on {0})" => " (skipped on {0})（在 {0} 上跳过）",
        "    build{0}: {1}" => "    build{0}: {1}（构建）",
        "    startup: {0}" => "    startup: {0}（启动）",
        "    action {0}: {1}" => "    action {0}: {1}（操作）",
        "    event {0}: {1}" => "    event {0}: {1}（事件）",
        "    pane {0}: {1}" => "    pane {0}: {1}（窗格）",
        "  replaces: {0} from {1}" => "  replaces: {0} from {1}（替换来自 {1} 的 {0}）",
        "  warning: {0}" => "  warning（警告）: {0}",
        "plugin build changed herdr-plugin.toml after install preview; aborting install" => {
            "plugin build changed herdr-plugin.toml after install preview; aborting install（插件构建在安装预览之后改动了 herdr-plugin.toml；中止安装）"
        }
        "build command must not be empty" => "build command must not be empty（构建命令不能为空）",
        "error: plugin build failed" => "error: plugin build failed（错误：插件构建失败）",
        "  error: failed to start: " => "  error: failed to start（错误：启动失败）: ",
        "  error: failed to wait for command: " => {
            "  error: failed to wait for command（错误：等待命令结束失败）: "
        }
        "  status: {0}" => "  status: {0}（退出状态）",
        "  plugin: {0}" => "  plugin: {0}（插件）",
        "  build: {0}/{1}" => "  build: {0}/{1}（第 {0} 个构建，共 {1} 个）",
        "  cwd: {0}" => "  cwd: {0}（工作目录）",
        "  command: {0}" => "  command: {0}（命令）",
        "{0}: showing last {1} bytes; earlier output omitted" => {
            "{0}: showing last {1} bytes; earlier output omitted（{0} 的输出只保留最后 {1} 字节，更早的输出已省略）"
        }
        "unknown shell: {0}" => "unknown shell: {0}（未知的 shell：{0}）",
        "unknown integration target: {0}" => {
            "unknown integration target: {0}（未知的集成目标：{0}）"
        }
        "currently supported: pi, omp, claude, codex, copilot, devin, droid, kimi, opencode, kilo, hermes, qodercli, qwen, letta, cursor, mastracode, antigravity-cli, grok" => {
            "currently supported: pi, omp, claude, codex, copilot, devin, droid, kimi, opencode, kilo, hermes, qodercli, qwen, letta, cursor, mastracode, antigravity-cli, grok（以上为当前支持的目标）"
        }
        "SSH authentication failed; the saved machine was not changed." => {
            "SSH authentication failed; the saved machine was not changed.（SSH 身份验证失败；已保存的机器没有改动。）"
        }
        "error: " => "error（错误）: ",
        "error:" => "error（错误）:",
        "; machine was not saved" => "; machine was not saved（机器没有保存）",
        "remote prepared, but machine was not saved: " => {
            "remote prepared, but machine was not saved（远程端已准备好，但机器没有保存）: "
        }
        "remote session selection cancelled" => {
            "remote session selection cancelled（已取消选择远程会话）"
        }
        "machine profile {0} was not found" => {
            "machine profile {0} was not found（找不到机器配置 {0}）"
        }
        "failed to update agent detection manifests: " => {
            "failed to update agent detection manifests（更新编程助手检测清单失败）: "
        }
        "config file at {0} is invalid TOML: " => {
            "config file at {0} is invalid TOML（位于 {0} 的配置文件不是有效的 TOML）: "
        }
        ". Fix it before changing the update channel." => {
            ". Fix it before changing the update channel.（请先修复它，再更改更新通道。）"
        }
        "changing the update channel would make {0} invalid TOML: " => {
            "changing the update channel would make {0} invalid TOML（更改更新通道会让 {0} 变成无效的 TOML）: "
        }
        "; leaving config unchanged" => "; leaving config unchanged（配置保持不变）",
        // main.rs prints the update-failed line of the herdr update command through this entry as well.
        "update failed: " => "update failed（更新失败）: ",
        "Run `herdr update` to retry." => {
            "Run `herdr update` to retry.（请运行 `herdr update` 重试。）"
        }
        ". Fix it manually or move it aside to use defaults." => {
            ". Fix it manually or move it aside to use defaults.（请手动修复，或者把它移走以使用默认设置。）"
        }
        "config file at {0} is invalid TOML: top-level config must be a table." => {
            "config file at {0} is invalid TOML: top-level config must be a table.（位于 {0} 的配置文件不是有效的 TOML：顶层配置必须是一个表。）"
        }
        "could not safely remove keybinding config from {0} without rewriting comments; edit the file manually or remove the top-level keys setting." => {
            "could not safely remove keybinding config from {0} without rewriting comments; edit the file manually or remove the top-level keys setting.（无法在不改写注释的前提下安全地从 {0} 中移除快捷键配置；请手动编辑该文件，或者删除顶层的 keys 设置。）"
        }
        "removing keybinding config would make {0} invalid TOML: " => {
            "removing keybinding config would make {0} invalid TOML（移除快捷键配置会让 {0} 变成无效的 TOML）: "
        }
        "server ping did not include a protocol version" => {
            "server ping did not include a protocol version（服务的心跳回应里没有协议版本）"
        }
        "preview channel is only available for direct Herdr installs; Homebrew installs update through `brew update && brew upgrade herdr`." => {
            "preview channel is only available for direct Herdr installs; Homebrew installs update through `brew update && brew upgrade herdr`.（预览通道只适用于直接安装的 Herdr；通过 Homebrew 安装的版本请用 `brew update && brew upgrade herdr` 更新）"
        }
        "preview channel is only available for direct Herdr installs; mise installs update through `mise upgrade herdr`." => {
            "preview channel is only available for direct Herdr installs; mise installs update through `mise upgrade herdr`.（预览通道只适用于直接安装的 Herdr；通过 mise 安装的版本请用 `mise upgrade herdr` 更新）"
        }
        "preview channel is only available for direct Herdr installs; Nix installs update through Nix." => {
            "preview channel is only available for direct Herdr installs; Nix installs update through Nix.（预览通道只适用于直接安装的 Herdr；通过 Nix 安装的版本请通过 Nix 更新）"
        }
        "nested herdr is disabled by default." => {
            "nested herdr is disabled by default.（默认不允许在 herdr 里面再运行 herdr。）"
        }
        "see configuration if you want to enable it." => {
            "see configuration if you want to enable it.（如果想启用，请查看配置说明。）"
        }
        // src/remote.rs: hints printed after an SSH failure.
        "hint: saved machines use strict host-key checking; add the host key to the configured known_hosts file, then retry." => {
            "hint: saved machines use strict host-key checking; add the host key to the configured known_hosts file, then retry.（提示：已保存的机器使用严格的主机密钥检查；请把主机密钥加入配置的 known_hosts 文件，然后重试。）"
        }
        "hint: verify SSH access first with `{0}`." => {
            "hint: verify SSH access first with `{0}`.（提示：请先运行 `{0}` 验证 SSH 访问。）"
        }
        "hint: if your SSH key has a passphrase, load it into ssh-agent with `ssh-add` before running `herdr --remote`." => {
            "hint: if your SSH key has a passphrase, load it into ssh-agent with `ssh-add` before running `herdr --remote`.（提示：如果你的 SSH 密钥设置了口令，请先运行 `ssh-add` 将其加载到 ssh-agent，然后再运行 `herdr --remote`。）"
        }
        // src/remote/attach.rs
        "Windows ARM64 support is best-effort and uses x64 emulation; bugs and issues are expected." => {
            "Windows ARM64 support is best-effort and uses x64 emulation; bugs and issues are expected.（Windows ARM64 支持是尽力而为的，使用 x64 模拟；预计会出现缺陷和问题。）"
        }
        "missing value for {0}" => "missing value for {0}（{0} 缺少值）",
        "invalid amount: {0}" => "invalid amount: {0}（无效的数量：{0}）",
        "provide only one of --toggle, --on, or --off" => {
            "provide only one of --toggle, --on, or --off（--toggle、--on、--off 只能提供一个）"
        }
        "unexpected argument: {0}" => "unexpected argument: {0}（多余的参数：{0}）",
        "provide only one pane selector" => {
            "provide only one pane selector（窗格选择参数只能提供一个）"
        }
        "--current requires HERDR_PANE_ID" => {
            "--current requires HERDR_PANE_ID（--current 需要环境变量 HERDR_PANE_ID）"
        }
        "invalid right-click target: {0}" => {
            "invalid right-click target: {0}（无效的右键目标：{0}）"
        }
        "invalid ratio: {0}" => "invalid ratio: {0}（无效的比例：{0}）",
        "invalid split direction: {0} (expected right or down)" => {
            "invalid split direction: {0} (expected right or down)（无效的分屏方向：{0}（应为 right 或 down））"
        }
        "invalid pane direction: {0} (expected left, right, up, or down)" => {
            "invalid pane direction: {0} (expected left, right, up, or down)（无效的窗格方向：{0}（应为 left、right、up、down 之一））"
        }
        "--match and --regex are mutually exclusive" => {
            "--match and --regex are mutually exclusive（--match 和 --regex 不能同时使用）"
        }
        "missing required --match or --regex" => {
            "missing required --match or --regex（缺少必需的 --match 或 --regex）"
        }
        "missing required {0}" => "missing required {0}（缺少必需的 {0}）",
        "expected --state-label STATUS=TEXT" => {
            "expected --state-label STATUS=TEXT（--state-label 的值应写成 STATUS=TEXT）"
        }
        "invalid --format: {0} (expected text or json)" => {
            "invalid --format: {0} (expected text or json)（无效的 --format：{0}（应为 text 或 json））"
        }
        "herdr agent explain --file requires --agent LABEL" => {
            "herdr agent explain --file requires --agent LABEL（herdr agent explain 的 --file 需要配合 --agent LABEL）"
        }
        "--agent is only valid with --file" => {
            "--agent is only valid with --file（--agent 只能与 --file 一起使用）"
        }
        "unsupported interactive agent kind: {0}" => {
            "unsupported interactive agent kind: {0}（不支持的交互式编程助手类型：{0}）"
        }
        "--until requires at least one status" => {
            "--until requires at least one status（--until 后面至少要有一个状态）"
        }
        "agent prompt requires text" => "agent prompt requires text（agent prompt 需要文本参数）",
        "--until requires --wait" => "--until requires --wait（--until 需要配合 --wait）",
        "--timeout requires --wait" => "--timeout requires --wait（--timeout 需要配合 --wait）",
        "remote worktree paths must be absolute or start with ~/" => {
            "remote worktree paths must be absolute or start with ~/（远程 worktree 路径必须是绝对路径，或者以 ~/ 开头）"
        }
        "token must use NAME=VALUE" => "token must use NAME=VALUE（令牌必须写成 NAME=VALUE）",
        "token name must not be empty" => "token name must not be empty（令牌名不能为空）",
        "env must use KEY=VALUE" => "env must use KEY=VALUE（环境变量必须写成 KEY=VALUE）",
        "env must not contain NUL bytes" => {
            "env must not contain NUL bytes（环境变量不能包含 NUL 字节）"
        }
        "unknown terminal session {0} option: {1}" => {
            "unknown terminal session {0} option: {1}（未知的终端会话 {0} 选项：{1}）"
        }
        "{0} must be an integer between 1 and {1}" => {
            "{0} must be an integer between 1 and {1}（{0} 必须是 1 到 {1} 之间的整数）"
        }
        "{0} must be greater than 0" => "{0} must be greater than 0（{0} 必须大于 0）",
        "invalid split direction: {0}" => "invalid split direction: {0}（无效的分屏方向：{0}）",
        "invalid read source: {0}" => "invalid read source: {0}（无效的读取来源：{0}）",
        "invalid read format: {0}" => "invalid read format: {0}（无效的读取格式：{0}）",
        "invalid agent status: {0} (expected idle, working, blocked, done, or unknown)" => {
            "invalid agent status: {0} (expected idle, working, blocked, done, or unknown)（无效的编程助手状态：{0}（应为 idle、working、blocked、done 或 unknown））"
        }
        "invalid pane agent state: {0} (expected idle, working, blocked, or unknown)" => {
            "invalid pane agent state: {0} (expected idle, working, blocked, or unknown)（无效的窗格编程助手状态：{0}（应为 idle、working、blocked 或 unknown））"
        }
        "invalid value for {0}: {1}" => "invalid value for {0}: {1}（{0} 的值无效：{1}）",
        "invalid position: {0} (expected top-left, top-right, bottom-left, or bottom-right)" => {
            "invalid position: {0} (expected top-left, top-right, bottom-left, or bottom-right)（无效的位置：{0}（应为 top-left、top-right、bottom-left、bottom-right 之一））"
        }
        "invalid sound: {0} (expected none, done, or request)" => {
            "invalid sound: {0} (expected none, done, or request)（无效的声音选项：{0}（应为 none、done 或 request））"
        }
        "reconnect requires an interactive terminal; use herdr machine status for noninteractive checks" => {
            "reconnect requires an interactive terminal; use herdr machine status for noninteractive checks（reconnect 需要交互式终端；非交互式的检查请用 herdr machine status）"
        }
        "unknown machine add option: {0}" => {
            "unknown machine add option: {0}（未知的 machine add 选项：{0}）"
        }
        "{0} can only be specified once" => "{0} can only be specified once（{0} 只能指定一次）",
        "default machine name '{0}' is longer than {1} bytes; pass --label to choose a name" => {
            "default machine name '{0}' is longer than {1} bytes; pass --label to choose a name（默认的机器名 '{0}' 超过 {1} 字节；请用 --label 另选一个名字）"
        }
        "a machine named '{0}' already exists; pass --label to choose another name" => {
            "a machine named '{0}' already exists; pass --label to choose another name（已有名为 '{0}' 的机器；请用 --label 另选一个名字）"
        }
        "--machine requires a saved machine label or profile ID" => {
            "--machine requires a saved machine label or profile ID（--machine 需要已保存机器的标签或配置 ID）"
        }
        "--machine cannot be combined with other launch options; it uses the saved machine's session" => {
            "--machine cannot be combined with other launch options; it uses the saved machine's session（--machine 不能与其他启动选项一起使用；它会使用已保存机器的会话）"
        }
        "unknown machine '{0}'; use `herdr machine list`" => {
            "unknown machine '{0}'; use `herdr machine list`（未知的机器 '{0}'；请用 `herdr machine list` 查看）"
        }
        "machine label '{0}' is ambiguous; use its profile ID" => {
            "machine label '{0}' is ambiguous; use its profile ID（机器标签 '{0}' 不明确；请改用它的配置 ID）"
        }
        "machine '{0}' is disabled" => "machine '{0}' is disabled（机器 '{0}' 已停用）",
        // src/cli/target.rs
        "machine '{0}': " => "machine '{0}'（机器 '{0}'）: ",
        "machine '{0}' (session {1}): " => "machine '{0}' (session {1})（机器 '{0}'，会话 {1}）: ",
        "machine bridge unavailable" => "machine bridge unavailable（机器桥接不可用）",
        // src/cli/protocol_guard.rs
        "client protocol {0} is newer than server protocol {1}; restart the Herdr server before using this command." => {
            "client protocol {0} is newer than server protocol {1}; restart the Herdr server before using this command.（客户端协议 {0} 比服务协议 {1} 新；请先重启 Herdr 服务，再使用此命令。）"
        }
        "client protocol {0} is older than server protocol {1}; upgrade the Herdr client before using this command" => {
            "client protocol {0} is older than server protocol {1}; upgrade the Herdr client before using this command（客户端协议 {0} 比服务协议 {1} 旧；请先升级 Herdr 客户端，再使用此命令）"
        }
        "`{0} {1}` is not an API-backed machine command; --machine does not run local management commands or attach a TUI" => {
            "`{0} {1}` is not an API-backed machine command; --machine does not run local management commands or attach a TUI（`{0} {1}` 不是由 API 支持的 machine 命令；--machine 不会运行本地的管理命令，也不会连接终端界面）"
        }
        "remote plugin install requires --yes when stdin is not interactive" => {
            "remote plugin install requires --yes when stdin is not interactive（标准输入不是交互式终端时，远程插件安装需要 --yes）"
        }
        "plugin update requires --yes when stdin is not interactive" => {
            "plugin update requires --yes when stdin is not interactive（标准输入不是交互式终端时，插件更新需要 --yes）"
        }
        "invalid --limit value: {0}" => "invalid --limit value: {0}（无效的 --limit 值：{0}）",
        "invalid pane placement: {0}" => "invalid pane placement: {0}（无效的窗格放置方式：{0}）",
        "remote plugin paths must be absolute" => {
            "remote plugin paths must be absolute（远程插件路径必须是绝对路径）"
        }
        "plugin install v1 accepts only owner/repo[/subdir] shorthand" => {
            "plugin install v1 accepts only owner/repo[/subdir] shorthand（plugin install v1 只接受 owner/repo[/subdir] 这种简写）"
        }
        "GitHub {0} must not be empty" => "GitHub {0} must not be empty（GitHub {0} 不能为空）",
        "GitHub {0} is invalid: {1}" => "GitHub {0} is invalid: {1}（GitHub {0} 无效：{1}）",
        "GitHub {0} contains invalid characters: {1}" => {
            "GitHub {0} contains invalid characters: {1}（GitHub {0} 含有无效的字符：{1}）"
        }
        "invalid plugin subdir segment: {0}" => {
            "invalid plugin subdir segment: {0}（无效的插件子目录片段：{0}）"
        }
        "unknown command: {0}" => "unknown command: {0}（未知的命令：{0}）",
        "--remote can only be specified once" => {
            "--remote can only be specified once（--remote 只能指定一次）"
        }
        "missing value for --remote" => "missing value for --remote（--remote 缺少值）",
        "--remote-keybindings can only be specified once" => {
            "--remote-keybindings can only be specified once（--remote-keybindings 只能指定一次）"
        }
        "--remote-keybindings requires --remote" => {
            "--remote-keybindings requires --remote（--remote-keybindings 需要同时指定 --remote）"
        }
        "--remote target must not start with '-'" => {
            "--remote target must not start with '-'（--remote 的目标不能以 '-' 开头）"
        }
        "{0} did not stop within {1}ms; sockets are still reachable at {2}" => {
            "{0} did not stop within {1}ms; sockets are still reachable at {2}（{0} 没有在 {1} 毫秒内停止；以下套接字仍可访问：{2}）"
        }
        "a herdr server is listening, but its status API is unavailable.\n\n{0}\nIf that fails, stop the old server process manually." => {
            "a herdr server is listening, but its status API is unavailable.（a herdr 服务正在监听，但它的状态接口不可用。）\n\n{0}\nIf that fails, stop the old server process manually.（如果仍然不行，请手动停止旧的服务进程。）"
        }
        // src/server/socket_paths.rs, src/integration/{opencode_config.rs,env.rs}
        "herdr server is already running (socket busy at {0})" => {
            "herdr server is already running (socket busy at {0})（Herdr 服务已在运行，套接字被占用：{0}）"
        }
        "OpenCode TUI config at {0} must be a JSON object" => {
            "OpenCode TUI config at {0} must be a JSON object（位于 {0} 的 OpenCode TUI 配置必须是 JSON 对象）"
        }
        "home directory is not set; cannot locate home directory" => {
            "home directory is not set; cannot locate home directory（未设置主目录；无法定位主目录）"
        }
        // src/remote/attach.rs
        "remote Herdr server is stopped or incompatible; run `{0}`" => {
            "remote Herdr server is stopped or incompatible; run `{0}`（远程 Herdr 服务已停止或版本不兼容；请运行 `{0}`）"
        }
        "remote SSH connection failed" => "remote SSH connection failed（远程 SSH 连接失败）",
        "remote session query failed" => "remote session query failed（远程会话查询失败）",
        "invalid remote session list: {0}" => {
            "invalid remote session list: {0}（远程会话列表无效：{0}）"
        }
        "could not discover remote Herdr sessions: {0}; specify --remote-session to continue" => {
            "could not discover remote Herdr sessions: {0}; specify --remote-session to continue（无法发现远程 Herdr 会话：{0}；请指定 --remote-session 以继续）"
        }
        "remote server startup failed" => "remote server startup failed（远程服务启动失败）",
        "remote server is not ready for saved machines" => {
            "remote server is not ready for saved machines（远程服务尚未就绪，无法用于已保存的机器）"
        }
        "invalid SSH target" => "invalid SSH target（SSH 目标无效）",
        "interactive SSH recovery requires Unix OpenSSH multiplexing; authenticate outside Herdr on this platform" => {
            "interactive SSH recovery requires Unix OpenSSH multiplexing; authenticate outside Herdr on this platform（交互式 SSH 恢复需要 Unix OpenSSH 连接复用；请在此平台上于 Herdr 之外完成身份验证）"
        }
        "interactive SSH recovery requires remote.manage_ssh_config=true" => {
            "interactive SSH recovery requires remote.manage_ssh_config=true（交互式 SSH 恢复需要 remote.manage_ssh_config=true）"
        }
        "ssh bootstrap stdin missing" => "ssh bootstrap stdin missing（ssh 引导的标准输入缺失）",
        "remote install preparation failed" => {
            "remote install preparation failed（远程安装准备失败）"
        }
        "failed to start ssh install: {0}" => {
            "failed to start ssh install: {0}（启动 ssh 安装失败：{0}）"
        }
        "ssh install stdin missing" => "ssh install stdin missing（ssh 安装的标准输入缺失）",
        "remote install commit failed" => "remote install commit failed（远程安装提交失败）",
        "remote install exited with {0}" => {
            "remote install exited with {0}（远程安装已退出，退出状态：{0}）"
        }
        "failed to start scp: {0}" => "failed to start scp: {0}（启动 scp 失败：{0}）",
        "scp exited with {0}" => "scp exited with {0}（scp 已退出，退出状态：{0}）",
        "remote Windows install failed" => "remote Windows install failed（远程 Windows 安装失败）",
        "remote install cleanup failed" => "remote install cleanup failed（远程安装清理失败）",
        "ssh command stderr missing" => "ssh command stderr missing（ssh 命令的标准错误输出缺失）",
        "ssh stderr relay panicked" => "ssh stderr relay panicked（ssh 标准错误转发线程崩溃）",
        "remote install preparation did not return destination paths" => {
            "remote install preparation did not return destination paths（远程安装准备未返回目标路径）"
        }
        "remote install temporary path is not valid UTF-8: {0}" => {
            "remote install temporary path is not valid UTF-8: {0}（远程安装临时路径不是有效的 UTF-8：{0}）"
        }
        "remote install destination path is not valid UTF-8: {0}" => {
            "remote install destination path is not valid UTF-8: {0}（远程安装目标路径不是有效的 UTF-8：{0}）"
        }
        "remote command did not return {0}" => {
            "remote command did not return {0}（远程命令未返回 {0}）"
        }
        "remote path result is not valid base64: {0}" => {
            "remote path result is not valid base64: {0}（远程路径结果不是有效的 base64：{0}）"
        }
        "remote path result is not valid UTF-8: {0}" => {
            "remote path result is not valid UTF-8: {0}（远程路径结果不是有效的 UTF-8：{0}）"
        }
        "remote path result is empty" => "remote path result is empty（远程路径结果为空）",
        "installed remote herdr at {0}, but it does not support saved SSH endpoint federation" => {
            "installed remote herdr at {0}, but it does not support saved SSH endpoint federation（已在 {0} 安装远程 herdr，但它不支持已保存 SSH 终端后端的联合）"
        }
        "matching Herdr is not ready on {0}; run `herdr --remote {1}` interactively to install or update it" => {
            "matching Herdr is not ready on {0}; run `herdr --remote {1}` interactively to install or update it（{0} 上没有匹配且已就绪的 Herdr；请在交互式终端中运行 `herdr --remote {1}` 来安装或更新）"
        }
        "installed remote herdr at {0}, but it does not support the required remote hosting capabilities" => {
            "installed remote herdr at {0}, but it does not support the required remote hosting capabilities（已在 {0} 安装远程 herdr，但它不支持所需的远程托管功能）"
        }
        "remote binary discovery failed" => {
            "remote binary discovery failed（远程 herdr 二进制文件发现失败）"
        }
        "invalid remote Herdr executable path" => {
            "invalid remote Herdr executable path（无效的远程 Herdr 可执行文件路径）"
        }
        "remote Herdr does not support machine API forwarding; update Herdr on this machine" => {
            "remote Herdr does not support machine API forwarding; update Herdr on this machine（远程 Herdr 不支持机器 API 转发；请更新本机上的 Herdr）"
        }
        "unsupported remote platform: {0} {1}" => {
            "unsupported remote platform: {0} {1}（不支持的远程平台：{0} {1}）"
        }
        "remote platform detection failed" => {
            "remote platform detection failed（远程平台检测失败）"
        }
        "unsupported remote platform: Windows {0}" => {
            "unsupported remote platform: Windows {0}（不支持的远程平台：Windows {0}）"
        }
        "{0} must not be empty" => "{0} must not be empty（{0} 不能为空）",
        "failed to inspect {0} path {1}: {2}" => {
            "failed to inspect {0} path {1}: {2}（检查 {0} 路径 {1} 失败：{2}）"
        }
        "{0} path is not a file: {1}" => "{0} path is not a file: {1}（{0} 路径不是文件：{1}）",
        "remote live handoff failed: {0}" => {
            "remote live handoff failed: {0}（远程实时交接失败：{0}）"
        }
        "could not inspect the running remote herdr server on {0} before installing: {1}; run from an interactive terminal to approve updating the remote binary" => {
            "could not inspect the running remote herdr server on {0} before installing: {1}; run from an interactive terminal to approve updating the remote binary（安装前无法检查 {0} 上正在运行的远程 Herdr 服务：{1}；请在交互式终端中运行，以便批准更新远程二进制文件）"
        }
        "could not inspect the running remote herdr server on {0} before installing: {1}" => {
            "could not inspect the running remote herdr server on {0} before installing: {1}（安装前无法检查 {0} 上正在运行的远程 Herdr 服务：{1}）"
        }
        "remote herdr install cancelled" => {
            "remote herdr install cancelled（远程 herdr 安装已取消）"
        }
        "remote herdr server on {0} is running v{1}; run from an interactive terminal to approve stopping it for the update" => {
            "remote herdr server on {0} is running v{1}; run from an interactive terminal to approve stopping it for the update（{0} 上的远程 Herdr 服务正在运行 v{1}；请在交互式终端中运行，以便批准为更新而停止它）"
        }
        "remote server status failed" => "remote server status failed（远程服务状态查询失败）",
        "could not parse remote server status JSON from `{0}`: {1}" => {
            "could not parse remote server status JSON from `{0}`: {1}（无法从 `{0}` 解析远程服务状态 JSON：{1}）"
        }
        "remote herdr server on {0} needs one final update before this client can attach; run from an interactive terminal to approve updating it" => {
            "remote herdr server on {0} needs one final update before this client can attach; run from an interactive terminal to approve updating it（{0} 上的远程 Herdr 服务需要最后一次更新，本客户端才能连接；请在交互式终端中运行，以便批准更新）"
        }
        "remote herdr server stop cancelled" => {
            "remote herdr server stop cancelled（远程 Herdr 服务停止已取消）"
        }
        "could not inspect the prepared remote herdr binary before live handoff" => {
            "could not inspect the prepared remote herdr binary before live handoff（实时交接前无法检查已准备好的远程 herdr 二进制文件）"
        }
        "prepared remote herdr did not report its private protocol" => {
            "prepared remote herdr did not report its private protocol（已准备好的远程 herdr 未报告其私有协议）"
        }
        "prepared remote herdr did not report its version" => {
            "prepared remote herdr did not report its version（已准备好的远程 herdr 未报告其版本）"
        }
        "remote server live handoff failed" => {
            "remote server live handoff failed（远程服务实时交接失败）"
        }
        "remote server stop failed" => "remote server stop failed（远程服务停止失败）",
        "shutdown was requested, but the old remote herdr server on {0} is still responding after {1} seconds" => {
            "shutdown was requested, but the old remote herdr server on {0} is still responding after {1} seconds（已请求关停，但 {0} 上的旧远程 Herdr 服务在 {1} 秒后仍在响应）"
        }
        "herdr: installed remote binary to ~/.local/bin/herdr, but the remote shell does not resolve `herdr` to that path" => {
            "herdr: installed remote binary to ~/.local/bin/herdr, but the remote shell does not resolve `herdr` to that path（herdr：远程二进制文件已安装到 ~/.local/bin/herdr，但远程 shell 不会把 `herdr` 解析到该路径）"
        }
        "download failed: {0}" => "download failed: {0}（下载失败：{0}）",
        "download failed" => "download failed（下载失败）",
        "downloaded remote asset checksum verification failed: {0}" => {
            "downloaded remote asset checksum verification failed: {0}（下载的远程资源文件校验和验证失败：{0}）"
        }
        "curl failed: {0}" => "curl failed: {0}（curl 失败：{0}）",
        "failed to fetch update manifest" => "failed to fetch update manifest（获取更新清单失败）",
        "preview manifest no longer includes build {0}; run `herdr update` locally or set {1}=target/release/herdr" => {
            "preview manifest no longer includes build {0}; run `herdr update` locally or set {1}=target/release/herdr（预览清单不再包含构建 {0}；请在本地运行 `herdr update`，或设置 {1}=target/release/herdr）"
        }
        "preview client has no build id; set HERDR_REMOTE_BINARY or install Herdr on the remote manually" => {
            "preview client has no build id; set HERDR_REMOTE_BINARY or install Herdr on the remote manually（预览客户端没有构建 id；请设置 HERDR_REMOTE_BINARY，或在远程主机上手动安装 Herdr）"
        }
        "failed to parse preview manifest JSON: {0}" => {
            "failed to parse preview manifest JSON: {0}（解析预览清单 JSON 失败：{0}）"
        }
        "preview manifest has build {0} protocol {1}, but this client needs protocol {2}; set {3}=target/release/herdr or install a matching Herdr on the remote host manually" => {
            "preview manifest has build {0} protocol {1}, but this client needs protocol {2}; set {3}=target/release/herdr or install a matching Herdr on the remote host manually（预览清单中构建 {0} 的协议为 {1}，但本客户端需要协议 {2}；请设置 {3}=target/release/herdr，或在远程主机上手动安装匹配的 Herdr）"
        }
        "no {0} binary in the preview manifest for build {1}" => {
            "no {0} binary in the preview manifest for build {1}（预览清单中没有构建 {1} 的 {0} 二进制文件）"
        }
        "failed to parse update manifest JSON: {0}" => {
            "failed to parse update manifest JSON: {0}（解析更新清单 JSON 失败：{0}）"
        }
        "release manifest does not include herdr {0}; build herdr for {1} or install it there manually" => {
            "release manifest does not include herdr {0}; build herdr for {1} or install it there manually（发布清单不含 herdr {0}；请为 {1} 构建 herdr，或在该平台上手动安装）"
        }
        "release manifest has herdr {0} protocol {1}, but this client needs protocol {2}; set {3}=target/release/herdr or install a matching herdr on the remote host manually" => {
            "release manifest has herdr {0} protocol {1}, but this client needs protocol {2}; set {3}=target/release/herdr or install a matching herdr on the remote host manually（发布清单中 herdr {0} 的协议为 {1}，但本客户端需要协议 {2}；请设置 {3}=target/release/herdr，或在远程主机上手动安装匹配的 herdr）"
        }
        "no {0} binary in the release manifest for herdr {1}" => {
            "no {0} binary in the release manifest for herdr {1}（发布清单中没有 herdr {1} 的 {0} 二进制文件）"
        }
        "release manifest asset {0} is missing a SHA-256 checksum" => {
            "release manifest asset {0} is missing a SHA-256 checksum（发布清单中的资源 {0} 缺少 SHA-256 校验和）"
        }
        "failed to create private herdr remote download directory" => {
            "failed to create private herdr remote download directory（创建私有的 Herdr 远程下载目录失败）"
        }
        "remote setup cancelled" => "remote setup cancelled（远程设置已取消）",
        "remote setup cancelled: expected yes or no" => {
            "remote setup cancelled: expected yes or no（远程设置已取消：应回答 yes/no 或 是/否）"
        }
        "remote herdr installation cancelled" => {
            "remote herdr installation cancelled（远程 herdr 安装已取消）"
        }
        "matching remote herdr {0} is not installed at {1}; run from an interactive terminal to approve installation" => {
            "matching remote herdr {0} is not installed at {1}; run from an interactive terminal to approve installation（匹配的远程 herdr {0} 未安装在 {1}；请在交互式终端中运行，以便批准安装）"
        }
        "remote bridge is already listening at {0}" => {
            "remote bridge is already listening at {0}（远程桥接已在 {0} 监听）"
        }
        "herdr: remote bridge failed: {0}" => {
            "herdr: remote bridge failed: {0}（远程桥接失败：{0}）"
        }
        "herdr: remote bridge listener failed: {0}" => {
            "herdr: remote bridge listener failed: {0}（远程桥接监听失败：{0}）"
        }
        "failed to start ssh bridge: {0}" => {
            "failed to start ssh bridge: {0}（启动 ssh 桥接失败：{0}）"
        }
        "ssh bridge stdin missing" => "ssh bridge stdin missing（ssh 桥接的标准输入缺失）",
        "ssh bridge stdout missing" => "ssh bridge stdout missing（ssh 桥接的标准输出缺失）",
        "ssh bridge stderr missing" => "ssh bridge stderr missing（ssh 桥接的标准错误输出缺失）",
        "remote bridge upload worker panicked" => {
            "remote bridge upload worker panicked（远程桥接上传工作线程崩溃）"
        }
        "remote bridge download worker panicked" => {
            "remote bridge download worker panicked（远程桥接下载工作线程崩溃）"
        }
        "remote bridge upload failed: {0}" => {
            "remote bridge upload failed: {0}（远程桥接上传失败：{0}）"
        }
        "remote bridge download failed: {0}" => {
            "remote bridge download failed: {0}（远程桥接下载失败：{0}）"
        }
        "ssh bridge exited with {0}" => {
            "ssh bridge exited with {0}（ssh 桥接已退出，退出状态：{0}）"
        }
        "remote SSH connection failed: {0}" => {
            "remote SSH connection failed: {0}（远程 SSH 连接失败：{0}）"
        }
        "remote command exited before producing its output marker" => {
            "remote command exited before producing its output marker（远程命令在产生输出标记之前就已退出）"
        }
        "remote client exited with {0}" => {
            "remote client exited with {0}（远程客户端已退出，退出状态：{0}）"
        }
        // Errors and hints of the update command
        "run 'herdr --help' for usage" => {
            "run 'herdr --help' for usage（运行 'herdr --help' 查看用法）"
        }
        "unknown update option: {0}" => {
            "unknown update option: {0}（未知的更新选项：{0}）"
        }
        "run `herdr update` outside herdr after detaching from the session" => {
            "run `herdr update` outside herdr after detaching from the session（请先脱离会话，再在 herdr 之外运行 `herdr update`）"
        }
        "self-update is disabled for Homebrew installs; preview is only available for direct Herdr installs" => {
            "self-update is disabled for Homebrew installs; preview is only available for direct Herdr installs（通过 Homebrew 安装的版本不支持软件内更新；预览通道只适用于直接安装的 Herdr）"
        }
        "self-update is disabled for Homebrew installs; run `{0}`" => {
            "self-update is disabled for Homebrew installs; run `{0}`（通过 Homebrew 安装的版本不支持软件内更新；请运行 `{0}`）"
        }
        "self-update is disabled for mise installs; preview is only available for direct Herdr installs" => {
            "self-update is disabled for mise installs; preview is only available for direct Herdr installs（通过 mise 安装的版本不支持软件内更新；预览通道只适用于直接安装的 Herdr）"
        }
        "self-update is disabled for mise installs; run `{0}`" => {
            "self-update is disabled for mise installs; run `{0}`（通过 mise 安装的版本不支持软件内更新；请运行 `{0}`）"
        }
        "self-update is disabled for Nix installs; preview is only available for direct Herdr installs" => {
            "self-update is disabled for Nix installs; preview is only available for direct Herdr installs（通过 Nix 安装的版本不支持软件内更新；预览通道只适用于直接安装的 Herdr）"
        }
        "self-update is disabled for Nix installs; update with `nix profile upgrade` or update the flake input that provides Herdr" => {
            "self-update is disabled for Nix installs; update with `nix profile upgrade` or update the flake input that provides Herdr（通过 Nix 安装的版本不支持软件内更新；请用 `nix profile upgrade` 更新，或更新提供 Herdr 的 flake 输入）"
        }
        "self-update is disabled for Windows portable installs; save pane work and stop default and named servers using the same portable launcher or environment (`herdr.exe server stop` / `herdr.exe --session <name> server stop` with `herdr.portable`, or `herdr-portable.cmd server stop` / `herdr-portable.cmd --session <name> server stop` when launched via the XDG script; detach alone keeps herdr.exe locked), then download the new zip from https://cnb.cool/boris007/herdr/-/releases or https://github.com/borisxxz/herdr/releases and extract it over this folder while keeping `herdr.portable` and `data/`" => {
            "self-update is disabled for Windows portable installs; save pane work and stop default and named servers using the same portable launcher or environment (`herdr.exe server stop` / `herdr.exe --session <name> server stop` with `herdr.portable`, or `herdr-portable.cmd server stop` / `herdr-portable.cmd --session <name> server stop` when launched via the XDG script; detach alone keeps herdr.exe locked), then download the new zip from https://cnb.cool/boris007/herdr/-/releases or https://github.com/borisxxz/herdr/releases and extract it over this folder while keeping `herdr.portable` and `data/`（Windows 便携版已禁用自动更新，避免写入用户安装目录与 PATH；请先保存窗格中的工作，并按启动时的同一种便携方式或环境停止默认及命名后台服务：使用 `herdr.portable` 标记时运行 `herdr.exe server stop` / `herdr.exe --session <名称> server stop`，使用 XDG 包装脚本时运行 `herdr-portable.cmd server stop` / `herdr-portable.cmd --session <名称> server stop`；仅分离会话仍会占用 herdr.exe；随后前往 https://cnb.cool/boris007/herdr/-/releases 或 https://github.com/borisxxz/herdr/releases 下载新版压缩包，解压覆盖当前目录并保留 `herdr.portable` 与 `data/`）"
        }
        "preview channel is not published by this fork; use the stable channel instead." => {
            "preview channel is not published by this fork; use the stable channel instead.（本仓库未发布预览通道版本，请改用 stable 稳定通道。）"
        }
        "cannot combine --gui and --tui" => {
            "cannot combine --gui and --tui（不能同时使用 --gui 和 --tui）"
        }
        "--gui cannot be combined with --remote yet" => {
            "--gui cannot be combined with --remote yet（暂不支持将 --gui 与 --remote 同时使用）"
        }
        "gui mode is not included in this build" => {
            "gui mode is not included in this build（当前构建未包含图形界面模式）"
        }
        "gui mode is disabled by HERDR_DISABLE_GUI" => {
            "gui mode is disabled by HERDR_DISABLE_GUI（图形界面模式已被环境变量 HERDR_DISABLE_GUI 禁用）"
        }
        "gui mode is unavailable over an SSH session without a local desktop" => {
            "gui mode is unavailable over an SSH session without a local desktop（当前处于无本地桌面的 SSH 会话，无法使用图形界面模式）"
        }
        "gui mode requires an interactive desktop session" => {
            "gui mode requires an interactive desktop session（图形界面模式需要交互式桌面会话）"
        }
        "gui mode requires a graphical display (DISPLAY or WAYLAND_DISPLAY is not set)" => {
            "gui mode requires a graphical display (DISPLAY or WAYLAND_DISPLAY is not set)（图形界面模式需要图形显示环境，未设置 DISPLAY 或 WAYLAND_DISPLAY）"
        }
        "gui mode is not supported on this platform" => {
            "gui mode is not supported on this platform（当前平台不支持图形界面模式）"
        }
        "cannot switch to terminal mode without an attached interactive terminal" => {
            "cannot switch to terminal mode without an attached interactive terminal（当前未连接到交互式终端，无法切换到终端界面）"
        }
        "failed to initialize graphical event loop" => {
            "failed to initialize graphical event loop（初始化图形事件循环失败）"
        }
        "graphical event loop failed" => {
            "graphical event loop failed（图形事件循环运行失败）"
        }
        "failed to create GUI window" => {
            "failed to create GUI window（创建图形界面窗口失败）"
        }
        "failed to initialize GUI graphics context" => {
            "failed to initialize GUI graphics context（初始化图形渲染上下文失败）"
        }
        "failed to create GUI drawing surface" => {
            "failed to create GUI drawing surface（创建图形绘制 surface 失败）"
        }
_ => return None,
    })
}

/// Test support for the process-wide UI language. A test that switches
/// the language holds `lock_lang` for as long as it runs and restores the
/// previous value through `RestoreLang`. Any other test that asserts on
/// translated text must hold the same lock, or run in a single-threaded
/// test harness (`--test-threads=1`). Test builds ignore
/// `HERDR_LANGUAGE` unless a test opts in through `env_language`.
#[cfg(test)]
pub(crate) mod testing {
    use std::sync::{Mutex, MutexGuard};

    use super::{lang, set_lang, Lang};

    static LANG_TEST_LOCK: Mutex<()> = Mutex::new(());

    /// Serialize the language tests that change what the whole test
    /// process reads, such as the `HERDR_LANGUAGE` variable. The language
    /// itself is per thread in a test build (see `set_lang`), so a test that
    /// only switches language needs no lock. A test that failed earlier
    /// while holding this lock does not fail the tests that take it
    /// afterwards.
    pub(crate) fn lock_lang() -> MutexGuard<'static, ()> {
        LANG_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    thread_local! {
        // Whether the calling thread is a test that opted in.
        static ENV_LANGUAGE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    /// Make `Lang::from_env` read `HERDR_LANGUAGE` on the calling thread
    /// until the returned guard is dropped. The environment belongs to
    /// the whole test process: a test that sets the variable holds
    /// `crate::config::lock_test_config_env()` as well, taken after
    /// `lock_lang`.
    pub(crate) fn env_language() -> EnvLanguageGuard {
        ENV_LANGUAGE.with(|enabled| enabled.set(true));
        EnvLanguageGuard
    }

    /// Whether the calling thread opted in through `env_language`.
    pub(crate) fn env_language_enabled() -> bool {
        ENV_LANGUAGE.with(std::cell::Cell::get)
    }

    /// Switch the calling thread back to ignoring the variable.
    pub(crate) struct EnvLanguageGuard;

    impl Drop for EnvLanguageGuard {
        fn drop(&mut self) {
            ENV_LANGUAGE.with(|enabled| enabled.set(false));
        }
    }

    thread_local! {
        // What `Lang::from_system` reports on the calling thread: `0` and
        // `1` are English (the default, and English chosen by a test), `2` is
        // Chinese. Tests assert English text unless they pick a language,
        // so the test build must not depend on the language of the
        // machine. The pin is per thread because the unit tests share
        // one process.
        static SYSTEM_LANGUAGE: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
    }

    pub(crate) fn system_language() -> Lang {
        match SYSTEM_LANGUAGE.with(std::cell::Cell::get) {
            2 => Lang::Zh,
            _ => Lang::En,
        }
    }

    /// Make `Lang::from_system` report `system` on the calling thread
    /// until the returned guard is dropped.
    pub(crate) fn set_system_language(system: Lang) -> RestoreSystemLang {
        let guard = RestoreSystemLang(system_language());
        store_system_language(system);
        guard
    }

    fn store_system_language(system: Lang) {
        let encoded = match system {
            Lang::En => 1,
            Lang::Zh => 2,
        };
        SYSTEM_LANGUAGE.with(|pinned| pinned.set(encoded));
    }

    /// Report the previous system language again when dropped.
    pub(crate) struct RestoreSystemLang(Lang);

    impl Drop for RestoreSystemLang {
        fn drop(&mut self) {
            store_system_language(self.0);
        }
    }

    /// The regex of a Chinese note: the full-width parentheses and what they
    /// hold. It is compiled once on purpose: the source scans ask about every
    /// entry of the table.
    fn note_regex() -> &'static regex::Regex {
        static NOTE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
        NOTE.get_or_init(|| regex::Regex::new(r"（[^（）]*）").expect("valid note regex"))
    }

    /// The parts of `template` between its placeholders, for example the
    /// text before and after `{0}`, looked up in `text` in the same order
    /// starting at `from`. Returns the position in `text` after the last part.
    fn find_parts_in_order(template: &str, text: &str, from: usize, key: &str) -> usize {
        static PLACEHOLDER: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
        let placeholder = PLACEHOLDER
            .get_or_init(|| regex::Regex::new(r"\{\d+\}").expect("valid placeholder regex"));
        let mut end = from;
        for part in placeholder.split(template).filter(|part| !part.is_empty()) {
            match text[end..].find(part) {
                Some(at) => end += at + part.len(),
                None => panic!("the Chinese message lacks the part {part:?} of {key:?}: {text}"),
            }
        }
        end
    }

    /// Remove the Chinese notes of a diagnostic, leaving its English text.
    pub(crate) fn strip_notes(text: &str) -> String {
        let note = note_regex();
        let mut out = text.to_string();
        loop {
            let next = note.replace_all(&out, "").into_owned();
            if next == out {
                return next;
            }
            out = next;
        }
    }

    /// Check a message that production code builds from translated parts
    /// around a text of its own, such as "error: {err}".
    ///
    /// "message" builds the message. In English it must equal "upstream", the
    /// sentence of the upstream Herdr source. In Chinese every part named in
    /// "keys", listed in the order of the message, must come from its table
    /// entry, and removing the Chinese notes must give `upstream` again.
    #[track_caller]
    pub(crate) fn assert_two_part_message(
        message: impl Fn() -> String,
        keys: &[&'static str],
        upstream: &str,
    ) {
        let _restore = RestoreLang::new(lang());
        set_lang(Lang::En);
        assert_eq!(
            message(),
            upstream,
            "the English message differs from upstream"
        );
        assert!(
            !keys.is_empty(),
            "the message has no translated parts listed"
        );
        set_lang(Lang::Zh);
        let chinese = message();
        let mut notes = 0;
        let mut end = 0;
        for key in keys {
            let Some(translated) = super::zh_lookup(key) else {
                panic!("the part {key:?} has no Chinese entry");
            };
            assert_ne!(translated, *key, "the part {key:?} has no Chinese note");
            notes += translated.matches('（').count();
            // A part with placeholders holds values in the message, so the text
            // between its placeholders is looked up instead of the whole part.
            end = find_parts_in_order(translated, &chinese, end, key);
        }
        assert_eq!(
            chinese.matches('（').count(),
            notes,
            "the Chinese message has notes from outside the listed parts: {chinese}"
        );
        assert_eq!(
            strip_notes(&chinese),
            upstream,
            "the Chinese notes changed the English text"
        );
    }

    /// Switch to `target` and restore the previous language when dropped.
    pub(crate) struct RestoreLang(Lang);

    impl RestoreLang {
        pub(crate) fn new(target: Lang) -> Self {
            let guard = Self(lang());
            set_lang(target);
            guard
        }
    }

    impl Drop for RestoreLang {
        fn drop(&mut self) {
            set_lang(self.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::testing::{lock_lang, strip_notes, RestoreLang};

    #[test]
    fn a_test_build_keeps_the_language_per_thread() {
        let _restore = RestoreLang::new(Lang::Zh);
        let _system = crate::i18n::testing::set_system_language(Lang::Zh);
        assert_eq!(lang(), Lang::Zh);
        assert_eq!(Lang::from_system(), Lang::Zh);

        let other = std::thread::spawn(|| {
            // A thread starts in English, whatever another thread chose.
            let seen = (lang(), Lang::from_system());
            let _own = RestoreLang::new(Lang::Zh);
            (seen, lang())
        })
        .join()
        .unwrap();
        assert_eq!(other, ((Lang::En, Lang::En), Lang::Zh));

        // A switch made on another thread stays on that thread.
        assert_eq!(lang(), Lang::Zh);
        assert_eq!(Lang::from_system(), Lang::Zh);
        assert_eq!(tr(" settings"), " 设置");
    }

    #[test]
    fn usage_follows_the_language_only_in_the_leading_word() {
        assert_eq!(usage("usage: herdr tab list"), "usage: herdr tab list");

        let _chinese = RestoreLang::new(Lang::Zh);
        assert_eq!(usage("usage: herdr tab list"), "用法：herdr tab list");
        assert_eq!(usage("Usage: herdr [options]"), "用法：herdr [options]");
        assert_eq!(usage("herdr tab list"), "herdr tab list");
    }

    /// The template is scanned once: an argument that itself contains
    /// `{0}` or `{1}` is shown as it is, and a placeholder without an
    /// argument stays in the text.
    #[test]
    fn trf_replaces_each_placeholder_once() {
        let _restore = RestoreLang::new(Lang::En);
        assert_eq!(trf("a {0} b {1}", &["{1}", "{0}"]), "a {1} b {0}");
        assert_eq!(trf("only {0}", &["{0}"]), "only {0}");
        assert_eq!(trf("missing {3}", &[]), "missing {3}");
        assert_eq!(trf("{0}{1}{0}", &["x", "y"]), "xyx");
        assert_eq!(trf("tail {1}", &["a", "b"]), "tail b");
        assert_eq!(trf("no placeholder", &["x"]), "no placeholder");
        assert_eq!(trf("open { brace", &["x"]), "open { brace");
    }

    #[test]
    fn parse_accepts_common_aliases() {
        assert_eq!(Lang::parse("en"), Some(Lang::En));
        assert_eq!(Lang::parse(" zh-CN "), Some(Lang::Zh));
        assert_eq!(Lang::parse("chinese"), Some(Lang::Zh));
        assert_eq!(Lang::parse("fr"), None);
        assert_eq!(Lang::parse(""), None);
    }

    #[test]
    fn as_str_round_trips_through_parse() {
        for lang in [Lang::En, Lang::Zh] {
            assert_eq!(Lang::parse(lang.as_str()), Some(lang));
        }
    }

    #[test]
    fn startup_language_reads_the_top_level_entry() {
        assert_eq!(
            language_from_config_text("language = \"zh\"\n"),
            Some(Lang::Zh)
        );
        assert_eq!(
            language_from_config_text("\u{feff}language = 'en-US'\n"),
            Some(Lang::En)
        );
        // A key inside a section is not the top-level setting.
        assert_eq!(language_from_config_text("[ui]\nlanguage = \"zh\"\n"), None);
        // An unrecognized or malformed value falls back to the system language.
        assert_eq!(language_from_config_text("language = \"fr\"\n"), None);
        assert_eq!(language_from_config_text("language = =\n"), None);
        assert_eq!(language_from_config_text(""), None);
    }

    #[test]
    fn tr_defaults_to_english_identity() {
        let _lock = lock_lang();
        let _restore = RestoreLang::new(Lang::En);
        assert_eq!(tr(" ↵ continue "), " ↵ continue ");
    }

    /// Sets `HERDR_LANGUAGE` for one test and removes it when dropped.
    struct LanguageEnv;

    impl LanguageEnv {
        fn set(value: &str) -> Self {
            std::env::set_var(LANGUAGE_ENV_VAR, value);
            Self
        }
    }

    impl Drop for LanguageEnv {
        fn drop(&mut self) {
            std::env::remove_var(LANGUAGE_ENV_VAR);
        }
    }

    #[test]
    fn language_env_var_accepts_the_config_spellings() {
        let _language_env = crate::i18n::testing::env_language();
        let _env = crate::config::lock_test_config_env();
        assert_eq!(Lang::from_env(), None);
        let _variable = LanguageEnv::set(" zh-CN ");
        assert_eq!(Lang::from_env(), Some(Lang::Zh));
        std::env::set_var(LANGUAGE_ENV_VAR, "klingon");
        assert_eq!(Lang::from_env(), None);
    }

    #[test]
    fn language_env_var_is_ignored_unless_the_test_opts_in() {
        let _lock = lock_lang();
        let _env = crate::config::lock_test_config_env();
        let _variable = LanguageEnv::set("zh");
        // The machine that runs the tests may have the variable set. A
        // test that did not opt in must not see it.
        assert_eq!(Lang::from_env(), None);
        assert_eq!(Lang::from_env_or_system(), Lang::En);
        {
            let _language_env = crate::i18n::testing::env_language();
            assert_eq!(Lang::from_env(), Some(Lang::Zh));
        }
        assert_eq!(Lang::from_env(), None);
    }

    #[test]
    fn system_language_is_english_in_tests_unless_a_test_overrides_it() {
        let _lock = lock_lang();
        let _env = crate::config::lock_test_config_env();
        std::env::remove_var(LANGUAGE_ENV_VAR);
        assert_eq!(Lang::from_system(), Lang::En);
        let _override = crate::i18n::testing::set_system_language(Lang::Zh);
        assert_eq!(Lang::from_system(), Lang::Zh);
        assert_eq!(Lang::from_env_or_system(), Lang::Zh);
        drop(_override);
        assert_eq!(Lang::from_system(), Lang::En);
    }

    #[test]
    fn startup_language_prefers_config_then_environment_then_system() {
        let _lock = lock_lang();
        let _override = crate::i18n::testing::set_system_language(Lang::Zh);
        let _language_env = crate::i18n::testing::env_language();
        let _env = crate::config::lock_test_config_env();
        std::env::remove_var(LANGUAGE_ENV_VAR);
        let dir =
            std::env::temp_dir().join(format!("herdr-startup-language-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        struct Remove(std::path::PathBuf);

        impl Drop for Remove {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
                std::env::remove_var(crate::config::CONFIG_PATH_ENV_VAR);
            }
        }

        let _remove = Remove(dir.clone());
        let path = dir.join("config.toml");
        std::env::set_var(crate::config::CONFIG_PATH_ENV_VAR, &path);

        // No config file and no environment variable: the system decides.
        assert_eq!(startup_lang(), Lang::Zh);

        // The environment variable stands in for the system language.
        let _variable = LanguageEnv::set("en");
        assert_eq!(startup_lang(), Lang::En);

        // An explicit config entry wins over both.
        std::fs::write(&path, "language = \"zh\"\n").unwrap();
        assert_eq!(startup_lang(), Lang::Zh);
    }

    #[test]
    fn tr_translates_known_entries_and_falls_back_for_unknown() {
        let _lock = lock_lang();
        let _restore = RestoreLang::new(Lang::Zh);
        assert_eq!(tr(" ↵ continue "), " ↵ 继续 ");
        assert_eq!(tr("no such entry"), "no such entry");
        set_lang(Lang::En);
        assert_eq!(tr(" ↵ continue "), " ↵ continue ");
    }

    fn has_cjk(text: &str) -> bool {
        text.chars()
            .any(|ch| ('\u{4E00}'..='\u{9FFF}').contains(&ch))
    }

    /// Decode the body of a Rust string literal (the text between the
    /// quotes).
    fn unescape_rust_string(literal: &str) -> String {
        let mut out = String::with_capacity(literal.len());
        let mut chars = literal.chars();
        while let Some(ch) = chars.next() {
            if ch != '\\' {
                out.push(ch);
                continue;
            }
            match chars.next() {
                // A backslash at the end of a line continues the literal on the
                // next line, without the newline and the indentation after it.
                Some('\n' | '\r') => {
                    while chars.clone().next().is_some_and(char::is_whitespace) {
                        chars.next();
                    }
                }
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some('0') => out.push('\0'),
                Some('x') => {
                    let digits: String = chars.by_ref().take(2).collect();
                    let code = u8::from_str_radix(&digits, 16).expect("two hex digits");
                    out.push(code as char);
                }
                Some('u') => {
                    let digits: String = chars
                        .by_ref()
                        .skip(1)
                        .take_while(|next| *next != '}')
                        .collect();
                    let code = u32::from_str_radix(&digits, 16).expect("hex digits");
                    out.push(char::from_u32(code).expect("a Unicode scalar value"));
                }
                Some(other) => out.push(other),
                None => out.push('\\'),
            }
        }
        out
    }

    /// One row of the Simplified Chinese table, as written in this file.
    struct TableEntry {
        key: String,
        value: String,
        diagnostic: bool,
    }

    /// The comment line that opens the diagnostic block of `zh_lookup`.
    const DIAGNOSTIC_BLOCK_MARKER: &str = "// === Diagnostic entries";

    /// Parse the match arms of `zh_lookup` out of the source of this file.
    fn table_entries() -> Vec<TableEntry> {
        let arm =
            regex::Regex::new(r#"^\s*"((?:[^"\\]|\\.)*)"\s*=>\s*(.*)$"#).expect("valid arm regex");
        let value = regex::Regex::new(r#"^\s*"((?:[^"\\]|\\.)*)"\s*$"#).expect("valid value regex");
        let literal_body = |text: &str| -> String {
            value.captures(text).expect("a string literal value")[1].to_string()
        };
        let mut lines = include_str!("i18n.rs")
            .lines()
            .skip_while(|line| !line.starts_with("fn zh_lookup"));
        lines.next();
        let mut entries = Vec::new();
        let mut diagnostic = false;
        while let Some(line) = lines.next() {
            if line.contains(DIAGNOSTIC_BLOCK_MARKER) {
                assert!(!diagnostic, "the diagnostic marker appears once");
                diagnostic = true;
                continue;
            }
            if line.trim_start().starts_with("_ =>") {
                break;
            }
            let Some(caps) = arm.captures(line) else {
                continue;
            };
            let rest = caps[2].trim();
            let literal = if rest == "{" {
                // `"key" => {` puts the value on the next line.
                let following = lines
                    .by_ref()
                    .map(str::trim)
                    .find(|next| !next.is_empty())
                    .expect("a value after `=> {`");
                literal_body(following)
            } else {
                literal_body(rest.trim_end_matches(','))
            };
            entries.push(TableEntry {
                key: unescape_rust_string(&caps[1]),
                value: unescape_rust_string(&literal),
                diagnostic,
            });
        }
        assert!(diagnostic, "the table has a diagnostic block");
        entries
    }

    #[test]
    fn diagnostics_are_english_only_in_english_and_bilingual_in_chinese() {
        let _lock = lock_lang();
        let _restore = RestoreLang::new(Lang::En);
        let diagnostics: Vec<TableEntry> = table_entries()
            .into_iter()
            .filter(|entry| entry.diagnostic)
            .collect();
        assert!(!diagnostics.is_empty(), "the diagnostic block is not empty");
        for entry in &diagnostics {
            let TableEntry { key, value, .. } = entry;
            assert_eq!(
                tr_str(key),
                *key,
                "English mode returns the source text: {key:?}"
            );
            assert_eq!(
                strip_notes(value),
                *key,
                "the diagnostic block keeps the English text: {key:?}"
            );
            assert!(
                value.contains('（') && value.contains('）') && has_cjk(value),
                "a Chinese note is appended: {key:?}"
            );
        }
        set_lang(Lang::Zh);
        for entry in &diagnostics {
            assert_eq!(
                tr_str(&entry.key),
                entry.value,
                "Chinese mode returns the table value: {:?}",
                entry.key
            );
        }
    }

    /// A description followed by the untouched text of an error keeps its
    /// colon last, so the Chinese note sits before that colon. A heading is
    /// printed on its own line and takes its note after the whole heading.
    ///
    /// Diagnostic keys that end with a colon fall into three kinds, and each key
    /// has one fixed form. A key that ends with `": "` starts a message: the note
    /// sits before the colon. A key that ends with a bare colon is a label,
    /// which a message follows on the same line (note before the colon), or a
    /// heading, which the lines of a list follow (note after the heading).
    const DIAGNOSTIC_LABEL_KEYS: [&str; 1] = ["error:"];
    const DIAGNOSTIC_HEADING_KEYS: [&str; 2] =
        ["Plugin update preview:", "Plugin install preview:"];

    #[test]
    fn diagnostic_prefixes_keep_the_note_before_the_trailing_colon() {
        let note = "[^（）]+";
        let shape = |key: &str, rest: &str| {
            regex::Regex::new(&format!(r"^{}（{note}）{rest}$", regex::escape(key)))
                .expect("valid regex")
        };
        let mut prefixes = 0;
        let mut labels = Vec::new();
        let mut headings = Vec::new();
        for entry in table_entries().into_iter().filter(|entry| entry.diagnostic) {
            if let Some(stem) = entry.key.strip_suffix(": ") {
                assert!(
                    shape(stem, ": ").is_match(&entry.value),
                    "the note sits before the trailing colon: {:?} => {:?}",
                    entry.key,
                    entry.value
                );
                prefixes += 1;
            } else if let Some(stem) = entry.key.strip_suffix(":") {
                if DIAGNOSTIC_LABEL_KEYS.contains(&entry.key.as_str()) {
                    assert!(
                        shape(stem, ":").is_match(&entry.value),
                        "the note sits before the colon of the label: {:?} => {:?}",
                        entry.key,
                        entry.value
                    );
                    labels.push(entry.key.clone());
                } else {
                    assert!(
                        DIAGNOSTIC_HEADING_KEYS.contains(&entry.key.as_str()),
                        "a new key ends with a bare colon; add it to one of the two lists: {:?}",
                        entry.key
                    );
                    assert!(
                        shape(&entry.key, "").is_match(&entry.value),
                        "the note follows the whole heading: {:?} => {:?}",
                        entry.key,
                        entry.value
                    );
                    headings.push(entry.key.clone());
                }
            }
        }
        for key in DIAGNOSTIC_LABEL_KEYS {
            assert!(
                labels.iter().any(|found| found == key),
                "the table lost the label key {key:?}"
            );
        }
        for key in DIAGNOSTIC_HEADING_KEYS {
            assert!(
                headings.iter().any(|found| found == key),
                "the table lost the heading key {key:?}"
            );
        }
        assert!(
            prefixes >= 21,
            "the rule still covers the prefix entries: {prefixes}"
        );
    }

    #[test]
    fn ui_entries_are_written_in_chinese() {
        let entries: Vec<TableEntry> = table_entries()
            .into_iter()
            .filter(|entry| !entry.diagnostic)
            .collect();
        assert!(!entries.is_empty(), "the UI block is not empty");
        for TableEntry { key, value, .. } in entries {
            assert!(has_cjk(&value), "a UI entry is translated: {key:?}");
            assert_ne!(
                strip_notes(&value),
                key,
                "an entry that keeps its English text belongs to the diagnostic block: {key:?}"
            );
        }
    }

    #[test]
    fn table_keys_are_unique() {
        let entries = table_entries();
        let mut keys: Vec<&str> = entries.iter().map(|entry| entry.key.as_str()).collect();
        let total = keys.len();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(
            keys.len(),
            total,
            "a key appears twice in the Simplified Chinese table"
        );
    }

    #[test]
    fn table_placeholders_match_between_key_and_value() {
        let placeholder = regex::Regex::new(r"\{[0-9]+\}").expect("valid placeholder regex");
        let indices = |text: &str| -> std::collections::BTreeSet<String> {
            placeholder
                .find_iter(text)
                .map(|found| found.as_str().to_string())
                .collect()
        };
        for TableEntry { key, value, .. } in table_entries() {
            assert_eq!(
                indices(&value),
                indices(&key),
                "the placeholders of key and value differ: {key:?}"
            );
        }
    }

    #[test]
    fn table_keys_are_the_english_source_text() {
        for line in include_str!("i18n.rs").lines() {
            let Some(rest) = line.trim().strip_prefix('"') else {
                continue;
            };
            let Some((key, _)) = rest.split_once("\" =>") else {
                continue;
            };
            assert!(!has_cjk(key), "table keys must be English: {key:?}");
            assert!(
                !key.chars().any(|ch| {
                    ('\u{3000}'..='\u{303F}').contains(&ch)
                        || ('\u{FF00}'..='\u{FFEF}').contains(&ch)
                }),
                "table keys must use ASCII punctuation: {key:?}"
            );
        }
    }

    /// A call of a translation helper with a literal key, up to the end of
    /// that literal. The literal may continue on the next line after a
    /// backslash. The first group is the body of the literal.
    fn literal_translation_call() -> regex::Regex {
        regex::Regex::new(r#"\btr(?:f|_str)?\(\s*"((?:[^"\\]|\\(?:.|\n))*)""#).expect("valid regex")
    }

    #[test]
    fn helper_reads_a_literal_that_continues_on_the_next_line() {
        // A backslash at the end of a line joins the two lines.
        assert_eq!(unescape_rust_string("a\\\n   b"), "ab");
        let call = literal_translation_call();
        let source = "tr(\n    \"one \\\n    two\",\n)";
        let found = call
            .captures(source)
            .and_then(|caps| caps.get(1))
            .map(|body| unescape_rust_string(body.as_str()));
        assert_eq!(found.as_deref(), Some("one two"));
    }

    /// Matches `#[cfg(test)]` and `#[cfg(all(test, unix))]`, in either order:
    /// the attributes that make an item part of the test build only. A
    /// predicate such as `not(test)` does not count.
    const TEST_ONLY_CFG: &str = r"#\[cfg\((?:test|all\((?:[^()]*\([^()]*\))*[^()]*\btest\b[^()]*(?:\([^()]*\)[^()]*)*\))\)]";

    /// The directory that holds the Rust sources of the crate.
    fn src_root() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src")
    }

    /// Every Rust source file below `src`, in a stable order.
    fn source_files() -> Vec<std::path::PathBuf> {
        fn visit(directory: &std::path::Path, files: &mut Vec<std::path::PathBuf>) {
            let mut entries = std::fs::read_dir(directory)
                .and_then(|entries| entries.collect::<Result<Vec<_>, _>>())
                .expect("readable source directory");
            entries.sort_by_key(|entry| entry.file_name());
            for entry in entries {
                let path = entry.path();
                if path.is_dir() {
                    visit(&path, files);
                } else if path.extension().is_some_and(|ext| ext == "rs") {
                    files.push(path);
                }
            }
        }
        let mut files = Vec::new();
        visit(&src_root(), &mut files);
        files
    }

    /// The path of a source file, relative to `src`.
    fn source_relative(path: &std::path::Path) -> std::path::PathBuf {
        path.strip_prefix(src_root())
            .expect("path under src")
            .to_path_buf()
    }

    fn source_text(path: &std::path::Path) -> String {
        std::fs::read_to_string(path).expect("readable source file")
    }

    /// The source of the module that owns `directory`: its `mod.rs`, the file of
    /// that name one level up, or the crate root.
    fn parent_module_text(directory: &std::path::Path) -> Option<String> {
        let name = directory.file_name()?.to_str()?;
        [
            directory.join("mod.rs"),
            directory.with_file_name(format!("{name}.rs")),
            directory.join("main.rs"),
        ]
        .into_iter()
        .find_map(|path| std::fs::read_to_string(path).ok())
    }

    /// A file that holds test code only: a `tests` directory, a name ending in
    /// `_tests`, or the body of a module that its parent declares for tests
    /// only, as in `#[cfg(test)] mod tests;`.
    fn is_test_path(path: &std::path::Path) -> bool {
        let named_as_tests = path.components().any(|part| part.as_os_str() == "tests")
            || path
                .file_stem()
                .is_some_and(|stem| stem.to_string_lossy().ends_with("_tests"));
        if named_as_tests {
            return true;
        }
        let stem = path.file_stem().and_then(|stem| stem.to_str());
        let Some((stem, directory)) = stem.zip(path.parent()) else {
            return false;
        };
        if stem == "mod" {
            return false;
        }
        thread_local! {
            /// The test-only modules of each parent module read so far.
            static TEST_ONLY_MODULES: std::cell::RefCell<
                std::collections::HashMap<std::path::PathBuf, Vec<String>>,
            > = std::cell::RefCell::new(std::collections::HashMap::new());
        }
        let declared = TEST_ONLY_MODULES.with(|cache| {
            cache
                .borrow_mut()
                .entry(directory.to_path_buf())
                .or_insert_with(|| test_only_modules_of(directory))
                .clone()
        });
        declared.iter().any(|found| found.as_str() == stem)
    }

    /// The modules that the parent of `directory` declares for tests only, as
    /// in `#[cfg(test)] mod tests;`, with or without a visibility such as
    /// `pub(super)`. The regex is compiled once and each parent is read once
    /// on purpose: the source scans ask about every file of the crate.
    fn test_only_modules_of(directory: &std::path::Path) -> Vec<String> {
        static DECLARATION: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
        let declaration = DECLARATION.get_or_init(|| {
            regex::Regex::new(&format!(
                r"(?m)^\s*{TEST_ONLY_CFG}\s*\n\s*(?:#\[[^\n]*\]\s*)*(?:pub(?:\([^)]*\))?\s+)?mod\s+(\w+)\s*;",
                TEST_ONLY_CFG = TEST_ONLY_CFG
            ))
            .expect("valid regex")
        });
        let Some(parent) = parent_module_text(directory) else {
            return Vec::new();
        };
        let shape = blank_literals_and_comments(&parent, |_, _| {});
        declaration
            .captures_iter(&shape)
            .map(|found| found[1].to_string())
            .collect()
    }

    /// Literal keys passed to the translation helpers by production code.
    /// Test code is skipped: it may look up keys on purpose.
    fn literal_keys_in_production_source() -> Vec<(std::path::PathBuf, String)> {
        let call = literal_translation_call();
        // The shared projection translates these strings when building the clap tree.
        let binding = regex::Regex::new(r#"(?:\babout:|\.help\(|\bleaf!\(\s*"[^"]+",|\bleaf\(\s*"[^"]+",[^,]+,)\s*"((?:[^"\\]|\\(?:.|\n))*)""#)
            .expect("valid regex");
        let mut binding_count = 0;
        let mut keys = Vec::new();
        for path in source_files() {
            if is_test_path(&path) {
                continue;
            }
            let production = without_test_modules(&source_text(&path));
            let relative = source_relative(&path);
            if relative.starts_with("cli") && relative.to_string_lossy().ends_with("bindings.rs") {
                for caps in binding.captures_iter(&production) {
                    keys.push((relative.clone(), unescape_rust_string(&caps[1])));
                    binding_count += 1;
                }
            }
            for caps in call.captures_iter(&production) {
                keys.push((source_relative(&path), unescape_rust_string(&caps[1])));
            }
        }
        assert!(
            binding_count >= 75,
            "CLI binding keys scanned: {binding_count}"
        );
        assert!(
            keys.len() - binding_count >= 1718,
            "direct keys scanned: {}",
            keys.len() - binding_count
        );
        keys
    }

    /// Every key has a Chinese entry, and the scan saw as many keys as
    /// when this test was written.
    #[test]
    fn every_literal_translation_key_has_a_chinese_entry() {
        let keys = literal_keys_in_production_source();
        // The CLI projection replaced repeated help and usage call sites with
        // shared bindings. Check the two sources independently in the scanner.
        let mut missing = keys
            .into_iter()
            .filter(|(_, key)| zh_lookup(key).is_none())
            .map(|(path, key)| format!("{}: {key:?}", path.display()))
            .collect::<Vec<_>>();
        missing.sort();
        missing.dedup();
        assert!(
            missing.is_empty(),
            "literal keys without a Chinese entry:\n{}",
            missing.join("\n")
        );
    }

    /// Code written after a test module is production code. An earlier scan
    /// stopped at the first test module and never saw the keys of these files.
    #[test]
    fn literal_keys_written_after_a_test_module_are_scanned() {
        let keys = literal_keys_in_production_source();
        for (file, key) in [
            ("client/mod.rs", "failed to set up terminal"),
            ("app/api_helpers.rs", "metadata source must not be empty"),
        ] {
            assert!(
                keys.iter().any(|(path, found)| {
                    path.as_path() == std::path::Path::new(file) && found == key
                }),
                "the scan no longer sees {key:?} in {file}"
            );
        }
    }

    /// The scans read all production code and no test code: a test function
    /// left in the production text may report a key it looks up on purpose, and
    /// code dropped with a test module is not checked at all.
    #[test]
    fn production_source_drops_test_code_and_keeps_what_follows_it() {
        let test_attribute =
            regex::Regex::new(r"(?m)^[ \t]*#\[(?:[a-z_]+::)*test(?:\(|\])").expect("valid regex");
        let mut files_with_tests = 0;
        let mut leftover = Vec::new();
        for path in source_files() {
            if is_test_path(&path) {
                continue;
            }
            let text = source_text(&path);
            if !test_attribute.is_match(&text) {
                continue;
            }
            files_with_tests += 1;
            if test_attribute.is_match(&without_test_modules(&text)) {
                leftover.push(source_relative(&path).display().to_string());
            }
        }
        assert!(
            files_with_tests >= 200,
            "files with tests: {files_with_tests}"
        );
        assert!(
            leftover.is_empty(),
            "test functions left in the production text of {leftover:?}"
        );
        // The test module of this file holds a string literal with a closing brace
        // at the start of one of its lines. That brace used to end the module early.
        let attach = production_text("remote/attach.rs");
        assert!(attach.contains("fn sanitize_path_component("));
        assert!(!attach.contains("fn setup_note_line_keeps_the_upstream_sentence("));
        // Both files hold production code after their last test module.
        for (file, code) in [
            ("integration/config_file.rs", "fn check_config_target"),
            ("platform/windows/config_backup.rs", "fn check_recovery"),
        ] {
            assert!(
                production_text(file).contains(code),
                "{file} lost the code written after its test module"
            );
        }
    }

    #[test]
    fn tr_str_translates_borrowed_text_and_falls_back() {
        let _lock = lock_lang();
        let _restore = RestoreLang::new(Lang::En);
        let owned = String::from("needs attention");
        assert_eq!(tr_str(&owned), "needs attention");
        set_lang(Lang::Zh);
        assert!(tr_str(&owned).contains("需要关注"));
        assert_eq!(tr_str("no such entry"), "no such entry");
    }

    /// The protocol mismatch message joins a diagnostic template, a translated
    /// requirement and restart guidance; check the whole sentence.
    #[test]
    fn protocol_mismatch_message_keeps_its_shape_in_both_languages() {
        const TEMPLATE: &str = "This session needs one final server update before Herdr can attach ({0}).\n\nserver: v{1} endpoint generation {2}\nclient: v{3} endpoint generation {4}\n\n{5}";
        const REQUIREMENT: &str = "saved SSH machines require surface lifecycle support";
        let guidance = || crate::session::restart_after_update_guidance("herdr server stop", None);
        let render = || {
            trf(
                TEMPLATE,
                &[tr(REQUIREMENT), "0.9.6", "3", "0.9.7", "4", &guidance()],
            )
        };

        // English stays exactly as the upstream format! call produced it.
        let upstream = format!(
            "This session needs one final server update before Herdr can attach ({requirement}).\n\nserver: v{} endpoint generation {}\nclient: v{} endpoint generation {}\n\n{}",
            "0.9.6",
            "3",
            "0.9.7",
            "4",
            guidance(),
            requirement = REQUIREMENT
        );
        assert_eq!(render(), upstream);

        // Chinese: a note follows each phrase; the requirement and the guidance
        // are interface text, so they are Chinese only.
        let _restore = RestoreLang::new(Lang::Zh);
        assert_eq!(render(), "This session needs one final server update before Herdr can attach （此会话需要先完成最后一次服务更新，Herdr 才能连接）(已保存的 SSH 机器需要 surface 生命周期支持).\n\nserver（服务）: v0.9.6 endpoint generation（终端后端协议代次） 3\nclient（客户端）: v0.9.7 endpoint generation（终端后端协议代次） 4\n\n停止旧的服务后才能使用新版本。\n停止服务会结束其中的窗格进程。\n运行 `herdr server stop`，然后用相同的套接字覆盖设置重新启动 Herdr。");
    }

    /// Source text without its test code, which may look up keys on purpose:
    /// modules that are compiled for tests only, and functions with a test
    /// attribute. Braces inside string literals and comments do not count, so
    /// a test module ends at its own closing brace, and code written after a
    /// test module is kept.
    fn without_test_modules(text: &str) -> String {
        static MODULE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
        let module = MODULE.get_or_init(|| {
            regex::Regex::new(&format!(
                concat!(
                    r"(?m)^[ \t]*{TEST_ONLY_CFG}\s*\n\s*",
                    r"(?:#\[[^\n]*\]\s*)*(?:pub(?:\([^)]*\))?\s+)?mod\s+\w+"
                ),
                TEST_ONLY_CFG = TEST_ONLY_CFG
            ))
            .expect("valid regex")
        });
        static FUNCTION: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
        let function = FUNCTION.get_or_init(|| {
            regex::Regex::new(
                r"(?m)^[ \t]*(?:#\[[^\n]*\][ \t]*\n[ \t]*)*#\[[a-z_:]*test(?:\([^()\n]*\))?\]",
            )
            .expect("valid regex")
        });
        remove_test_items(&remove_test_items(text, module), function)
    }

    /// The text without each item that `attribute` matches, from the attribute
    /// to the closing brace of the item's body and the end of that line. An
    /// item without a body, such as `mod tests;`, stays.
    fn remove_test_items(text: &str, attribute: &regex::Regex) -> String {
        let shape = blank_literals_and_comments(text, |_, _| {});
        let mut kept = String::with_capacity(text.len());
        let mut cursor = 0;
        for found in attribute.find_iter(&shape) {
            if found.start() < cursor {
                continue;
            }
            let mut depth = 0usize;
            let mut end = None;
            for (at, ch) in shape[found.end()..].char_indices() {
                match ch {
                    '{' => depth += 1,
                    '}' if depth > 0 => {
                        depth -= 1;
                        if depth == 0 {
                            end = Some(found.end() + at + 1);
                            break;
                        }
                    }
                    ';' if depth == 0 => break,
                    _ => {}
                }
            }
            let Some(mut end) = end else { continue };
            if text[end..].starts_with("\r\n") {
                end += 2;
            } else if text[end..].starts_with("\n") {
                end += 1;
            }
            kept.push_str(&text[cursor..found.start()]);
            cursor = end;
        }
        kept.push_str(&text[cursor..]);
        kept
    }

    /// A copy of the source in which the contents of string literals, char
    /// literals and comments are spaces, so that the braces left in it belong to
    /// the code itself. Each string literal is passed to `literal` as the range
    /// of its contents.
    fn blank_literals_and_comments(text: &str, mut literal: impl FnMut(usize, usize)) -> String {
        let bytes = text.as_bytes();
        let mut shape = bytes.to_vec();
        let mut at = 0;
        while at < bytes.len() {
            if bytes[at..].starts_with(b"//") {
                let line_end = bytes[at..].iter().position(|byte| *byte == b'\n');
                let end = line_end.map_or(bytes.len(), |found| at + found);
                shape[at + 2..end].fill(b' ');
                at = end;
            } else if bytes[at..].starts_with(b"/*") {
                let mut depth = 1;
                let mut end = at + 2;
                while end < bytes.len() && depth > 0 {
                    if bytes[end..].starts_with(b"/*") {
                        depth += 1;
                        end += 2;
                    } else if bytes[end..].starts_with(b"*/") {
                        depth -= 1;
                        end += 2;
                    } else {
                        end += 1;
                    }
                }
                let last = if depth == 0 { end - 2 } else { end };
                shape[at + 2..last].fill(b' ');
                at = end;
            } else if bytes[at] == b'\'' {
                match char_literal_end(text, at) {
                    Some(end) => {
                        shape[at + 1..end - 1].fill(b' ');
                        at = end;
                    }
                    None => at += 1,
                }
            } else if let Some((content, end)) = string_literal(text, at) {
                literal(content.start, content.end);
                shape[content].fill(b' ');
                at = end;
            } else {
                at += 1;
            }
        }
        String::from_utf8(shape).expect("blanking keeps the text valid UTF-8")
    }

    /// The char literal that starts at `at`, as the position just past its
    /// closing quote. A lifetime or a loop label gives `None`.
    fn char_literal_end(text: &str, at: usize) -> Option<usize> {
        let bytes = text.as_bytes();
        let mut end = at + 1;
        if bytes.get(end) == Some(&b'\\') {
            end += 2;
            if bytes[end - 1] == b'u' {
                while bytes.get(end).is_some_and(|byte| *byte != b'}') {
                    end += 1;
                }
                end += 1;
            }
        } else {
            end += 1;
            while !text.is_char_boundary(end) {
                end += 1;
            }
        }
        (bytes.get(end) == Some(&b'\'')).then_some(end + 1)
    }

    /// The contents of the string literal that starts at `at` (plain, byte or
    /// raw), as a range of the text, and the position just past the literal.
    fn string_literal(text: &str, at: usize) -> Option<(std::ops::Range<usize>, usize)> {
        let bytes = text.as_bytes();
        let mut start = at;
        if bytes.get(start) == Some(&b'b') {
            start += 1;
        }
        match bytes.get(start).copied()? {
            b'"' => {
                let mut end = start + 1;
                while end < bytes.len() && bytes[end] != b'"' {
                    if bytes[end] == b'\\' {
                        end += 1;
                    }
                    end += 1;
                }
                Some((start + 1..end, (end + 1).min(bytes.len())))
            }
            b'r' => {
                let hashes = bytes[start + 1..]
                    .iter()
                    .take_while(|byte| **byte == b'#')
                    .count();
                if bytes.get(start + 1 + hashes) != Some(&b'"') {
                    return None;
                }
                let content = start + hashes + 2;
                let closing = format!("\"{}", "#".repeat(hashes));
                let end = text[content..]
                    .find(&closing)
                    .map_or(text.len(), |found| content + found);
                Some((content..end, (end + closing.len()).min(text.len())))
            }
            _ => None,
        }
    }

    fn production_text(relative: &str) -> String {
        let text = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("src")
                .join(relative),
        )
        .expect("readable source file");
        without_test_modules(&text)
    }

    #[test]
    fn without_test_modules_keeps_code_after_a_test_module() {
        let source = "fn first() {}\n\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn t() {}\n}\n\nfn last() {}\n";
        assert_eq!(
            without_test_modules(source),
            "fn first() {}\n\n\nfn last() {}\n"
        );
    }

    #[test]
    fn without_test_modules_ignores_braces_inside_strings_and_comments() {
        // A closing brace at the start of a line inside a string literal, a
        // brace inside a comment of the module and a brace in a char literal:
        // none of them ends the module.
        let source = concat!(
            "#[cfg(test)]\n",
            "mod tests {\n",
            "    const SAMPLE: &str = \"name\n}\nstatus: ok\";\n",
            "    // } is not the end either\n",
            "    const OPEN: char = '{';\n",
            "    fn brace() { SAMPLE; OPEN }\n",
            "}\n",
            "fn after() {}\n"
        );
        assert_eq!(without_test_modules(source), "fn after() {}\n");

        // A test function outside a test module is dropped with its attributes,
        // and the code around it stays.
        let source = concat!(
            "fn first() {}\n\n",
            "#[cfg(all(test, unix))]\n",
            "#[test]\n",
            "fn unix_only() {}\n\n",
            "#[tokio::test(flavor = \"current_thread\")]\n",
            "async fn other() {}\n\n",
            "fn last() {}\n"
        );
        let production = without_test_modules(source);
        assert!(
            production.starts_with("fn first() {}\n\n"),
            "{production:?}"
        );
        assert!(production.ends_with("\n\nfn last() {}\n"), "{production:?}");
        assert!(!production.contains("unix_only") && !production.contains("other"));
    }

    #[test]
    fn blanking_replaces_strings_and_comments_with_spaces_of_the_same_length() {
        let text = concat!(
            "fn a() { \"x{y\" } // }\n",
            "/* { */ let c = '{'; let d = '\"'; r#\"}\"#; b\"z\"; f(\"a {\", \"b\");",
            " fn g<'a>(x: &'a str) {}\n"
        );
        assert_eq!(
            blank_literals_and_comments(text, |_, _| {}),
            concat!(
                "fn a() { \"   \" } //  \n",
                "/*   */ let c = ' '; let d = ' '; r#\" \"#; b\" \"; f(\"   \", \" \");",
                " fn g<'a>(x: &'a str) {}\n"
            )
        );
        let mut literals = Vec::new();
        blank_literals_and_comments(text, |start, end| literals.push(&text[start..end]));
        assert_eq!(literals, ["x{y", "}", "z", "a {", "b"]);
    }

    /// The `error: `, `note: `, `warning: ` and `hint: ` labels of the command
    /// line go through the table: no production code prints one as the start of
    /// a plain string literal. The result lines that `herdr agent explain`
    /// prints on standard output keep their English keys for now; each is
    /// listed here, so that a change to one of them is noticed.
    #[test]
    fn command_line_labels_are_not_printed_as_plain_format_text() {
        let labels = ["error: ", "\\x1b[1merror:", "note: ", "warning: ", "hint: "];
        let mut translated = 0;
        let mut listed = 0;
        let mut plain = Vec::new();
        for path in source_files() {
            let file = source_relative(&path);
            if is_test_path(&path) || file.to_str() == Some("i18n.rs") {
                continue;
            }
            let production = without_test_modules(&source_text(&path));
            blank_literals_and_comments(&production, |start, end| {
                let literal = &production[start..end];
                if !labels.iter().any(|label| literal.starts_with(*label)) {
                    return;
                }
                let before = production[..start - 1].trim_end();
                let through_table = ["tr(", "trf(", "tr_str("].iter().any(|call| {
                    before.strip_suffix(*call).is_some_and(|head| {
                        head.chars()
                            .next_back()
                            .is_none_or(|last| !last.is_alphanumeric() && last != '_')
                    })
                });
                if through_table {
                    translated += 1;
                } else if file == std::path::Path::new("cli/agent.rs")
                    && literal == "warning: {warning}"
                {
                    listed += 1;
                } else {
                    plain.push(format!("{}: {literal}", file.display()));
                }
            });
        }
        assert!(
            plain.is_empty(),
            "labels printed without the table:\n{}",
            plain.join("\n")
        );
        assert_eq!(listed, 1, "the listed result line changed; update the list");
        // The count went down to 17 when the startup error call sites in src/main.rs
        // began to share one function, and down to 11 when the machine error call sites
        // in src/cli/machine.rs and src/cli/target.rs began to share one function.
        assert!(translated >= 11, "labels found: {translated}");
    }

    #[test]
    fn test_only_attributes_allow_any_predicate_order() {
        let attribute = regex::Regex::new(TEST_ONLY_CFG).expect("valid cfg regex");
        for text in [
            "#[cfg(test)]",
            "#[cfg(all(test, unix))]",
            "#[cfg(all(unix, test))]",
            "#[cfg(all(test, target_os = \"linux\"))]",
        ] {
            assert!(attribute.is_match(text), "{text} is not recognized");
        }
        for text in [
            "#[cfg(unix)]",
            "#[cfg(all(unix, windows))]",
            "#[cfg(not(test))]",
            "#[cfg(any(windows, test))]",
            "#[cfg(all(unix, not(test)))]",
        ] {
            assert!(!attribute.is_match(text), "{text} is recognized");
        }
    }

    #[test]
    fn test_only_module_declarations_allow_a_visibility() {
        let directory = src_root().join("workspace").join("git");
        assert!(
            test_only_modules_of(&directory)
                .iter()
                .any(|name| name == "test_support"),
            "a test-only module declared with a visibility is scanned as production code"
        );
    }

    #[test]
    fn parse_confirmation_answer_accepts_english_and_chinese() {
        assert_eq!(parse_confirmation_answer("", true), Some(true));
        assert_eq!(parse_confirmation_answer("  \n", false), Some(false));
        for yes in ["y", "Y", "yes", "YES", "Yes"] {
            assert_eq!(parse_confirmation_answer(yes, false), Some(true), "{yes:?}");
        }
        for no in ["n", "N", "no", "NO", "No"] {
            assert_eq!(parse_confirmation_answer(no, true), Some(false), "{no:?}");
        }
        assert_eq!(parse_confirmation_answer("maybe", false), None);
        // The Chinese answers only apply to the Chinese UI language, so the
        // English mode keeps the upstream confirmation behavior.
        for chinese in ["是", " 是 \r\n"] {
            assert_eq!(
                parse_confirmation_answer(chinese, false),
                None,
                "{chinese:?}"
            );
        }
        let _restore = RestoreLang::new(Lang::Zh);
        for yes in ["是", " 是 \r\n"] {
            assert_eq!(parse_confirmation_answer(yes, false), Some(true), "{yes:?}");
        }
        for no in ["否", " 否 \n"] {
            assert_eq!(parse_confirmation_answer(no, true), Some(false), "{no:?}");
        }
    }

    #[test]
    fn chinese_confirmation_prompts_mention_the_chinese_answers() {
        let prompts = [
            "continue installing the remote herdr binary? [y/N] ",
            "Install {0} and stop the remote server now? [y/N] ",
            "stop and update the remote server, then continue attaching? [y/N] ",
            "restart the remote server now? [y/N] ",
            "Install {0} to {1}? [Y/n] ",
            "Update this plugin? [y/N] ",
            "Install this plugin? [y/N] ",
            "stop after installing? [y/N] ",
            "Stop running {0} and install {1} now? [y/N] ",
            "stop the old server now? [y/N] ",
        ];
        let _restore_en = RestoreLang::new(Lang::En);
        for prompt in prompts {
            assert!(!tr(prompt).contains('是'), "{prompt:?}");
            assert!(!tr(prompt).contains('否'), "{prompt:?}");
        }
        let _restore_zh = RestoreLang::new(Lang::Zh);
        for prompt in prompts {
            let translated = tr(prompt);
            assert!(translated.contains("是/否"), "{translated:?}");
        }
    }
}
