//! Minimal UI language support: English (the original strings) and
//! Simplified Chinese.
//!
//! English source text is the lookup key. Entries without a translation
//! fall back to the English text, so partial translations never break a
//! screen. The active language is process-wide state that defaults to
//! English, keeping upstream behavior unchanged until the user picks a
//! language (first-run picker or a `language` config entry).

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
    pub fn from_system() -> Lang {
        if crate::platform::system_ui_language_is_zh() {
            Lang::Zh
        } else {
            Lang::En
        }
    }
}

const LANG_EN: u8 = 0;
const LANG_ZH: u8 = 1;

static CURRENT_LANG: AtomicU8 = AtomicU8::new(LANG_EN);

/// Switch the process-wide UI language.
pub fn set_lang(lang: Lang) {
    let encoded = match lang {
        Lang::En => LANG_EN,
        Lang::Zh => LANG_ZH,
    };
    CURRENT_LANG.store(encoded, Ordering::Relaxed);
}

/// The process-wide UI language. Defaults to English.
pub fn lang() -> Lang {
    match CURRENT_LANG.load(Ordering::Relaxed) {
        LANG_ZH => Lang::Zh,
        _ => Lang::En,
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

/// Bilingual display for internal diagnostics that stay English-only at
/// the protocol level: shows `en（中文）` when Chinese is active, the
/// original text when English is active or no note exists.
pub fn trb(en: &'static str, zh: &'static str) -> &'static str {
    match lang() {
        Lang::En => en,
        Lang::Zh => zh,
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

/// Translate a template and substitute `{0}`, `{1}`, … placeholders.
pub fn trf(en: &'static str, args: &[&str]) -> String {
    let mut out = tr(en).to_string();
    for (index, arg) in args.iter().enumerate() {
        out = out.replace(&format!("{{{index}}}"), arg);
    }
    out
}

/// Simplified Chinese table. Keys are the exact English source strings;
/// a missing key renders the original English.
fn zh_lookup(en: &'static str) -> Option<&'static str> {
    Some(match en {
        // Startup onboarding welcome overlay
        "  terminal workspace manager for coding agents" => "  面向编程助手的终端工作区管理器",
        "  this is a mouse-first terminal." => "  这是一个以鼠标为主的终端。",
        "  click the sidebar to switch workspaces, drag pane" => "  点侧边栏切换工作区，拖动窗格",
        "  borders to resize, right-click for context menus." => "  边框调整大小，右键打开菜单。",
        " enters prefix mode · " => " 进入前缀模式 · ",
        " shows keybinds and settings" => " 查看快捷键与设置",
        "  next: install optional agent integrations for more reliable state" => {
            "  下一步：可选安装编程助手集成，获得更可靠的状态显示"
        }
        " ↵ continue " => " ↵ 继续 ",
        // Language picker overlay (first run)
        "  choose a display language for herdr." => "  请选择 herdr 的界面语言。",
        "  you can change this later in settings." => "  之后可在设置中更改。",
        " ↑↓ select · ↵ confirm · esc skip " => " ↑↓ 选择 · ↵ 确认 · esc 跳过 ",
        " ↵ confirm " => " ↵ 确认 ",
        // Settings overlay
        " settings" => " 设置",
        "theme" => "主题",
        "indicators" => "指示",
        "sound" => "声音",
        "toasts" => "通知",
        "integrations" => "集成",
        "agent status indicators" => "代理状态指示",
        "choose color dots or distinct symbols for each state" => "为每种状态选择色点或异形符号",
        "color dots  ● ● ● ○ ·" => "色点  ● ● ● ○ ·",
        "distinct symbols  × ◐ ✓ ○ ·" => "异形符号  × ◐ ✓ ○ ·",
        "sound alerts" => "声音提醒",
        "play sounds when agents change state in background" => "后台代理状态变化时播放提示音",
        "on" => "开",
        "off" => "关",
        "notification popups" => "通知弹窗",
        "choose where background popup notifications should appear" => "选择后台弹窗通知显示在哪里",
        "inside herdr" => "herdr 窗口内",
        "via terminal" => "经终端",
        "via system" => "经系统",
        " ↵ install " => " ↵ 安装 ",
        " ↵ install selected " => " ↵ 安装选中项 ",
        " ↵ install all " => " ↵ 安装全部 ",
        " ↵ apply " => " ↵ 应用 ",
        " esc close " => " esc 关闭 ",
        " ↑↓ select  tab section" => " ↑↓ 选择  tab 切换分区",
        "agent integrations" => "代理集成",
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
        "Delete worktree checkout..." => "删除 worktree 检出…",
        "Close group" => "关闭分组",
        "Expand" => "展开",
        "Collapse" => "折叠",
        "New tab" => "新建标签页",
        "Rename pane" => "重命名窗格",
        "Clear pane name" => "清除窗格名",
        "Swap with focused pane" => "与聚焦窗格交换",
        "Split right" => "向右分屏",
        "Split down" => "向下分屏",
        "Zoom" => "放大",
        "Restore" => "还原",
        "Use Herdr right-click menu" => "使用 herdr 右键菜单",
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
        " checkout" => " 检出",
        " creating…" => " 正在创建…",
        " ↵ create and open " => " ↵ 创建并打开 ",
        "open worktree" => "打开 worktree",
        " / filter worktrees" => " / 筛选 worktree",
        "checkouts" => "个检出",
        " no matching worktrees" => " 没有匹配的 worktree",
        " opening…" => " 正在打开…",
        " ↵ open " => " ↵ 打开 ",
        " delete worktree checkout?" => " 删除 worktree 检出？",
        " This removes the checkout folder:" => " 这将移除检出文件夹：",
        " The branch is not deleted. The Herdr workspace will close." => {
            " 分支不会被删除。herdr 工作区将关闭。"
        }
        " Dirty or untracked files will be permanently deleted." => {
            " 脏文件与未跟踪文件将被永久删除。"
        }
        " removing…" => " 正在移除…",
        " ↵ delete anyway " => " ↵ 仍要删除 ",
        " ↵ remove " => " ↵ 移除 ",
        " esc cancel " => " esc 取消",
        // Rename / confirm-close / help / release-notes / announcement overlays
        " ↵ save " => " ↵ 保存 ",
        " ^c clear " => " ^c 清除 ",
        " / press / to filter by command or shortcut" => " / 按 / 按命令或快捷键筛选",
        "what's new in this release" => "本版本新功能",
        " scroll " => " 滚动 ",
        "wheel ↑↓" => "滚轮 ↑↓",
        "close" => "关闭",
        " esc / enter " => " esc / 回车",
        "product announcement preview" => "产品公告预览",
        "product announcement" => "产品公告",
        // Keybind help
        "prefix mode" => "前缀模式",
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
        "delete worktree checkout" => "删除 worktree 检出",
        "close workspace" => "关闭工作区",
        "previous workspace" => "上一工作区",
        "next workspace" => "下一工作区",
        "switch workspace 1-9" => "切换工作区 1-9",
        "previous agent" => "上一个代理",
        "next agent" => "下一个代理",
        "focus agent 1-9" => "聚焦代理 1-9",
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
        "zoom pane" => "缩放窗格",
        "resize mode" => "调整大小模式",
        "resize pane left" => "向左调窗格大小",
        "resize pane down" => "向下调窗格大小",
        "resize pane up" => "向上调窗格大小",
        "resize pane right" => "向右调窗格大小",
        "toggle sidebar" => "开合侧边栏",
        "focus pane left" => "焦点左移窗格",
        "focus pane down" => "焦点下移窗格",
        "focus pane up" => "焦点上移窗格",
        "focus pane right" => "焦点右移窗格",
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
        "agents · {0}" => "代理 · {0}",
        "agents" => "代理",
        "  no matching agents" => "  没有匹配的代理",
        " no matching agents" => " 没有匹配的代理",
        "spaces" => "工作区",
        "tabs" => "标签页",
        "  + new workspace" => "  + 新建工作区",
        "  + new tab" => "  + 新建标签页",
        " no workspace" => " 无工作区",
        " no agents" => " 无代理",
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
            "此 server 尚不支持 {0}。请更新并重启它以启用该操作。"
        }
        "Paste rejected" => "粘贴被拒绝",
        "Endpoint unavailable" => "终端后端不可用",
        "This server action was interrupted. Check its state before retrying." => {
            "此 server 操作被中断。重试前请先检查其状态。"
        }
        "Server timed out" => "服务器超时",
        "This server did not respond to {0}." => "此 server 未响应 {0}。",
        "Action interrupted" => "操作被中断",
        "Server unavailable" => "服务器不可用",
        "Action rejected" => "操作被拒绝",
        "endpoint returned an unexpected selection result" => "终端后端返回了意外的选择结果",
        "endpoint returned an unexpected link result" => "终端后端返回了意外的链接结果",
        "endpoint returned an unexpected copy-motion result" => "终端后端返回了意外的复制移动结果",
        "endpoint returned an unexpected copy-search result" => "终端后端返回了意外的复制搜索结果",
        "endpoint returned an unexpected config reload result" => "终端后端返回了意外的配置重载结果",
        "endpoint returned an unexpected integration list result" => "终端后端返回了意外的集成列表结果",
        "endpoint returned an unexpected integration result" => "终端后端返回了意外的集成结果",
        "endpoint returned an unexpected worktree result" => "终端后端返回了意外的 worktree 结果",
        "New and open worktree actions start from the repo parent workspace." => {
            "新建与打开 worktree 操作从仓库父工作区开始。"
        }
        "This workspace is not a Herdr-managed worktree checkout." => {
            "此工作区不是 herdr 管理的 worktree 检出。"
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
        "done" => "已完成",
        " / search agents and terminals" => " / 搜索代理与终端",
        "terminal" => "终端",
        "terminals" => "个终端",
        " esc back " => " esc 返回",
        " PREFIX " => " 前缀 ",
        " cancel  " => " 取消  ",
        " send prefix  " => " 发送前缀  ",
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
        "detached" => "游离检出",
        "root" => "主仓库",
        "copied to clipboard" => "已复制到剪贴板",
        "switch" => "切换",
        "machines" => "机器",
        "agent" => "代理",
        "workspace" => "工作区",
        "Agent detection rules updated" => "代理检测规则已更新",
        "Restored worktree is still loading. Try again shortly." => "worktree 恢复中，请稍后再试。",
        "disconnected" => "已断开",
        // Bilingual internal diagnostics (English preserved, Chinese appended)
        "popup already open" => "popup already open（弹窗已打开）",
        "no active workspace" => "no active workspace（无活动工作区）",
        "active workspace disappeared" => "active workspace disappeared（活动工作区已消失）",
        "active tab disappeared" => "active tab disappeared（活动标签页已消失）",
        "active tab has no focused pane" => "active tab has no focused pane（活动标签页没有聚焦窗格）",
        "terminal area too small for popup" => "terminal area too small for popup（终端区域太小，放不下弹窗）",
        "command selection does not belong to the requested pane" => {
            "command selection does not belong to the requested pane（命令选择不属于请求的窗格）"
        }
        "command pane does not belong to the requested tab" => {
            "command pane does not belong to the requested tab（命令窗格不属于请求的标签页）"
        }
        "command target does not belong to the requested workspace" => {
            "command target does not belong to the requested workspace（命令目标不属于请求的工作区）"
        }
        "no focused pane" => "no focused pane（无聚焦窗格）",
        "focused pane has no scrollback runtime" => {
            "focused pane has no scrollback runtime（聚焦窗格没有回滚区运行时）"
        }
        "workspace must have an active tab" => "workspace must have an active tab（工作区必须有活动标签页）",
        "focused pane disappeared" => "focused pane disappeared（聚焦窗格已消失）",
        "plugin overlay tab disappeared" => "plugin overlay tab disappeared（插件弹层标签页已消失）",
        "failed to create unique scrollback temp file" => {
            "failed to create unique scrollback temp file（创建回滚区临时文件失败）"
        }
        "opened scrollback" => "opened scrollback（已打开回滚区）",
        "agent name must start with a lowercase letter and contain only lowercase letters, digits, '-' or '_' (1-32 characters)" => {
            "agent name must start with a lowercase letter and contain only lowercase letters, digits, '-' or '_' (1-32 characters)（代理名必须以小写字母开头，只能含小写字母、数字、'-' 或 '_'（1-32 个字符））"
        }
        "agent start timeout must be greater than 3000ms and at most 300000ms" => {
            "agent start timeout must be greater than 3000ms and at most 300000ms（代理启动超时必须大于 3000 毫秒且不超过 300000 毫秒）"
        }
        "lost connection to remote Herdr（与远程 herdr 失去连接）: " => "lost connection to remote Herdr（与远程 herdr 失去连接）: ",
        "If the remote server survived the SSH or network drop, its panes may still be running.（若远程服务在 SSH 或网络中断后仍存活，其窗格可能还在运行）" => {
            "If the remote server survived the SSH or network drop, its panes may still be running.（若远程服务在 SSH 或网络中断后仍存活，其窗格可能还在运行）"
        }
        "Run to reattach（运行以下命令重新连接）:" => "Run to reattach（运行以下命令重新连接）:",
        "lost connection to server（与服务失去连接）: " => "lost connection to server（与服务失去连接）: ",
        "protocol error（协议错误）: " => "protocol error（协议错误）: ",
        "detached from remote server（已从远程服务分离）" => "detached from remote server（已从远程服务分离）",
        "detached from server（已从服务分离）" => "detached from server（已从服务分离）",
        "server shut down（服务已关闭）" => "server shut down（服务已关闭）",
        "server closed connection（服务端关闭了连接）" => "server closed connection（服务端关闭了连接）",
        "SSH target must not contain a password（SSH 目标不能包含密码）" => "SSH target must not contain a password（SSH 目标不能包含密码）",
        "selected SSH endpoint is absent or disabled in the catalog（所选 SSH 终端在目录中不存在或已停用）" => {
            "selected SSH endpoint is absent or disabled in the catalog（所选 SSH 终端在目录中不存在或已停用）"
        }
        "endpoint catalog exceeds the storage limit（终端目录超出存储上限）" => "endpoint catalog exceeds the storage limit（终端目录超出存储上限）",
        "agent prompt must not be empty（代理提示词不能为空）" => "agent prompt must not be empty（代理提示词不能为空）",
        "this server did not respond to the action（此服务未响应该操作）" => "this server did not respond to the action（此服务未响应该操作）",
        "Herdr worktree actions require a path inside a Git work tree（herdr 的 worktree 操作要求路径位于 Git 工作树内）" => {
            "Herdr worktree actions require a path inside a Git work tree（herdr 的 worktree 操作要求路径位于 Git 工作树内）"
        }
        "exactly one of path or branch is required（path 与 branch 必须且只能提供一个）" => {
            "exactly one of path or branch is required（path 与 branch 必须且只能提供一个）"
        }
        " clear  q exit" => " 清除  q 退出",
        "unsupported interactive agent kind {0}（不支持的交互代理类型）" => "unsupported interactive agent kind {0}（不支持的交互代理类型）",
        "agent target pane {0} not found（未找到目标代理窗格 {0}）" => "agent target pane {0} not found（未找到目标代理窗格 {0}）",
        "agent target pane {0} is not an available shell（目标代理窗格 {0} 不是可用 shell）" => "agent target pane {0} is not an available shell（目标代理窗格 {0} 不是可用 shell）",
        " ↑↓/j/k rows · ←→ workspace · / search · a/b/w/i/d filter · enter open · esc close" => {
            " ↑↓/j/k 选行 · ←→ 工作区 · / 搜索 · a/b/w/i/d 筛选 · 回车打开 · esc 关闭"
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    static LANG_TEST_LOCK: Mutex<()> = Mutex::new(());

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
    fn tr_defaults_to_english_identity() {
        let _guard = LANG_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        set_lang(Lang::En);
        assert_eq!(tr(" ↵ continue "), " ↵ continue ");
    }

    #[test]
    fn tr_translates_known_entries_and_falls_back_for_unknown() {
        let _guard = LANG_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        set_lang(Lang::Zh);
        assert_eq!(tr(" ↵ continue "), " ↵ 继续 ");
        assert_eq!(tr("no such entry"), "no such entry");
        set_lang(Lang::En);
        assert_eq!(tr(" ↵ continue "), " ↵ continue ");
    }
}
