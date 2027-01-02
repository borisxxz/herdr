use std::io;

pub(crate) const HERDR_ENV_VAR: &str = "HERDR_ENV";
pub(crate) const HERDR_ENV_VALUE: &str = "1";
const NESTED_HERDR_MESSAGES: [&str; 6] = [
    "inception detected. we need to go deeper... said no one ever.",
    "recursion is a pathway to many abilities some consider to be... unnatural.",
    "you were so preoccupied with whether you could, you didn't stop to think if you should. — dr. malcolm",
    "recursive herdring is disabled. somewhere, a call stack breathes a sigh of relief.",
    "recursive descent denied. there is, in fact, such a thing as too much herdr.",
    "recursion detected. base case not found. aborting.",
];

mod agent_resume;
mod agent_view_eval;
mod api;
mod app;
mod build_info;
mod checksum;
mod cli;
mod client;
mod config;
mod copy_mode;
mod detect;
mod events;
use ghostty_vt as ghostty;
mod handoff_runtime;
mod i18n;
mod input;
mod integration;
mod ipc;
mod kitty_graphics;
mod layout;
mod logging;
mod metadata_tokens;
mod noninteractive_process;
mod pane;
use ghostty_vt::pane_graphics_files;
mod persist;
mod platform;
mod plugin_command;
mod plugin_installations;
mod plugin_paths;
mod popup_size;
mod product_announcements;
mod protocol;
mod pty;
mod raw_input;
mod release_notes;
mod remote;
mod render_prof;
mod render_signal;
mod selection;
mod server;
mod session;
mod sound;
mod terminal;
mod terminal_effects;
mod terminal_modes;
mod terminal_notify;
mod terminal_theme;
mod thread_spawn;
mod ui;
mod update;
mod workspace;
mod worktree;

const DEFAULT_CONFIG: &str = r##"# herdr configuration
# Place this file at ~/.config/herdr/config.toml

# Show first-run notification setup on startup.
# Missing also shows onboarding; set false after you've chosen.
# onboarding = true

[theme]
# Built-in themes: catppuccin, terminal, tokyo-night, dracula, nord,
#                  gruvbox, one-dark, solarized, kanagawa, rose-pine,
#                  vesper
# name = "catppuccin"

# Follow host terminal light/dark appearance and switch Herdr UI themes.
# Existing manual behavior is unchanged unless this is true.
# auto_switch = false
# dark_name = "catppuccin"
# light_name = "catppuccin-latte"

# Override individual color tokens on top of the base theme.
# Accepts: hex (#rrggbb), named colors, rgb(r,g,b), or panel_bg = "reset"
# [theme.custom]
# sidebar_bg = "#181825"
# active_row_bg = "#1e1e2e"
# selection_bg = "#313244"
# panel_bg = "reset"
# accent = "#f5c2e7"
# red = "#ff6188"
# green = "#a6e3a1"

# Layer appearance-specific overrides on top when auto_switch is enabled.
# [theme.custom.light]
# panel_bg = "#eff1f5"
# text = "#4c4f69"
#
# [theme.custom.dark]
# panel_bg = "#1e1e2e"
# text = "#cdd6f4"

[terminal]
# Executable used for new interactive panes.
# Empty means $SHELL, then /bin/sh.
# default_shell = ""

# Startup mode for new interactive pane shells: "auto", "login", or "non_login".
# "auto" uses login shells on macOS and keeps the current behavior elsewhere.
# shell_mode = "auto"

# CWD policy for new panes, tabs, and workspaces when no explicit --cwd is provided.
# Use "follow" to inherit the source pane/workspace, "home" for $HOME,
# "current" for Herdr's process directory, or a fixed path such as "~/Projects".
# new_cwd = "follow"

# Render pane images in Kitty graphics-compatible outer terminals.
# kitty_graphics = true

[update]
# Update channel used by background version checks and `herdr update`.
# Stable builds default to "stable". Windows preview builds default to "preview"
# so existing preview installs stay there until explicitly switched.
# channel = "stable"

# Check this fork's update manifest for new Herdr versions in the background.
# version_check = true

# Check herdr.dev for remote agent-detection manifest updates in the background.
# manifest_check = true

[keys]
# Prefix key to enter prefix mode (default: "ctrl+b")
# Examples: "ctrl+b", "f12", "esc", "-"
# Action bindings use explicit syntax: "prefix+n" requires the prefix;
# "ctrl+alt+n" is a direct terminal-mode shortcut.
# Accepted key syntax: plain keys, ctrl/shift/alt/cmd/super modifiers, and special keys like enter/tab/esc/left/right/up/down.
# Named punctuation such as minus, comma, ampersand, plus, and backtick is also accepted.
# Most reliable direct bindings are ctrl+letter, function keys, and explicit modified chords.
# alt+..., cmd/super, and punctuation-with-modifiers may depend on your terminal/tmux setup.
# prefix = "ctrl+b"

# Prefix-mode actions
# help = "prefix+?"
# settings = "prefix+s"
# detach = "prefix+q"
# reload_config = "prefix+shift+r"
# switch_display_mode = "prefix+shift+u" # toggle between terminal (TUI) and native GUI window; empty disables
# open_notification_target = "prefix+o"
# workspace_picker = "prefix+w"
# goto = "prefix+g"
# new_workspace = "prefix+shift+n"
# new_worktree = "prefix+shift+g"
# open_worktree = ""    # optional, unset by default
# remove_worktree = ""  # optional, unset by default; opens confirmation
# rename_workspace = "prefix+shift+w"
# close_workspace = "prefix+shift+d"
# previous_workspace = "" # optional, unset by default
# next_workspace = ""     # optional, unset by default
# previous_agent = ""     # optional, unset by default
# next_agent = ""         # optional, unset by default
# focus_agent = ""        # optional indexed binding, e.g. "prefix+alt+1..9"
# remote_image_paste = "ctrl+v" # only active in herdr --remote; empty disables raw-key image paste
# new_tab = "prefix+c"
# rename_tab = "prefix+shift+t"
# previous_tab = "prefix+p"
# next_tab = "prefix+n"
# move_tab_previous = ""   # optional, e.g. "alt+shift+left" moves the tab toward the front
# move_tab_next = ""       # optional, e.g. "alt+shift+right" moves the tab toward the back
# switch_tab = "prefix+1..9"
# switch_workspace = ""   # optional indexed binding, e.g. "prefix+shift+1..9"
# close_tab = "prefix+shift+x"
# rename_pane = "prefix+shift+p"
# edit_scrollback = "prefix+e"
# clear_pane = ""                  # unbound; e.g. "prefix+ctrl+k"
# focus_pane_left = "prefix+h"
# focus_pane_down = "prefix+j"
# focus_pane_up = "prefix+k"
# focus_pane_right = "prefix+l"
# cycle_pane_next = "prefix+tab"
# cycle_pane_previous = "prefix+shift+tab"
# last_pane = ""          # optional, unset by default; bind e.g. "prefix+tab" for global back-and-forth
# split_vertical = "prefix+v"
# split_horizontal = "prefix+minus"
# close_pane = "prefix+x"
# zoom = "prefix+z"       # legacy alias: fullscreen
# resize_mode = "prefix+r"
# resize_pane_left = ""   # optional, e.g. "ctrl+shift+alt+left" resizes without entering resize mode
# resize_pane_down = ""   # optional, e.g. "ctrl+shift+alt+down"
# resize_pane_up = ""     # optional, e.g. "ctrl+shift+alt+up"
# resize_pane_right = ""  # optional, e.g. "ctrl+shift+alt+right"
# toggle_sidebar = "prefix+b"

# Navigate-mode movement. These local shortcuts win while navigate mode is open.
# They are independent from focus_pane_*. Do not include prefix+, esc, enter, tab, or 1..9 here.
# navigate_workspace_up = "up"
# navigate_workspace_down = "down"
# navigate_pane_left = "h"      # left arrow always focuses the pane to the left
# navigate_pane_down = "j"
# navigate_pane_up = "k"
# navigate_pane_right = "l"     # right arrow always focuses the pane to the right

# Custom commands use the same binding syntax.
# type = "shell" runs detached in the background.
# type = "pane" opens a temporary pane and closes it when the command exits.
# type = "popup" opens a session-modal terminal without changing the tab layout.
# Popup width and height accept terminal cells or percentages such as "80%".
# On Windows, command strings run through cmd.exe /d /c.
# [[keys.command]]
# key = "prefix+alt+g"
# type = "popup"
# command = "lazygit"
# width = "80%"
# height = "80%"

# Legacy indexed shortcut config is still parsed for compatibility.
# Prefer switch_tab, switch_workspace, and focus_agent for new configs.
# [keys.indexed]
# tabs = ""       # e.g. "ctrl" makes ctrl+1..9 switch tabs directly
# workspaces = "" # e.g. "ctrl+shift" makes ctrl+shift+1..9 switch workspaces directly
# agents = ""     # e.g. "alt" makes alt+1..9 focus agent rows directly

# Size of the virtual terminal used when no client is attached.
# Attached clients always use their own terminal size.
[server]
# Windows only: allow ordinary same-account clients to control an elevated server.
# Requires a server restart.
# allow_unelevated_clients = false
# headless_cols = 120
# headless_rows = 40

# [worktrees]
# directory = "~/.herdr/worktrees"

[ui]
# Default interactive display mode when neither --gui nor --tui is passed: "tui" or "gui".
# CLI flags --gui and --tui override this setting.
# mode = "tui"

# Sidebar width (auto-scaled based on workspace names, this sets the default)
# sidebar_width = 26

# Minimum sidebar width when expanded (columns)
# sidebar_min_width = 18

# Maximum sidebar width when expanded (columns)
# sidebar_max_width = 36

# Start with the sidebar collapsed. Changes take effect on the next launch.
# sidebar_start_collapsed = false

# Collapsed sidebar presentation: "compact" keeps the narrow status rail, "hidden" uses zero width.
# sidebar_collapsed_mode = "compact"

# Terminal width at or below which Herdr uses the mobile single-column layout.
# Increase this for foldables, tablets, or wide phone terminals.
# mobile_width_threshold = 64

# Capture mouse input for Herdr's mouse UI.
# Set false to let the terminal handle normal clicks, such as Cmd-clicking URLs.
# Pane apps like lazygit and btop can still receive mouse when they request it.
# mouse_capture = true

# Automatically copy text selected with the mouse.
# Set false to retain drag or double-click word selection until Ctrl+C,
# or Cmd+C when the host forwards it, copies and clears it.
# copy_on_select = true

# Host cursor policy: "auto", "native", or "drawn".
# "auto" draws Herdr's own cursor on native Windows builds and WSL to avoid ConPTY cursor flicker, and uses the native terminal cursor elsewhere.
# "native" always uses the outer terminal cursor. "drawn" always draws Herdr's cursor as terminal cell content.
# host_cursor = "auto"

# Optional modifier that forwards right-click hold/drag gestures to pane apps instead of opening Herdr's pane menu.
# Empty/off disables this. Shift is intentionally unsupported because terminals commonly reserve Shift+mouse.
# right_click_passthrough_modifier = ""

# Force a full redraw when the outer terminal regains focus.
# Set false to reduce visible flashing when switching back to Herdr.
# Trade-off: rare host terminal surface corruption may persist until the next full redraw.
# redraw_on_focus_gained = true

# Pane scrollback lines to scroll per mouse wheel notch.
# mouse_scroll_lines = 3

# Ask for confirmation before closing a workspace
# confirm_close = true

# Ask for a tab name before creating a new tab.
# Set false to create tabs immediately with generated names.
# prompt_new_tab_name = true

# Ask for a workspace name before interactive creation.
# prompt_new_workspace_name = false

# Draw borders around split panes.
# "auto" draws them only for split panes, "always" also frames a lone pane
# (only while pane_outer_borders is enabled), "off" disables them.
# Legacy booleans still parse: true = "auto", false = "off".
# pane_borders = "auto"

# Draw borders along the outside edge of the pane area.
# Disable for tmux-style internal splitters without an outside frame.
# pane_outer_borders = true

# Draw interactive scrollbars beside terminal panes.
# Set false to reclaim the scrollbar column and keep it out of terminal-native selections.
# pane_scrollbars = true

# Keep split panes visually separated instead of sharing divider borders.
# pane_gaps = true

# Show detected/reported agent labels in split pane borders when no manual pane name is set.
# show_agent_labels_on_pane_borders = false

# Hide the tab row when a workspace has exactly one tab.
# New tabs can still be created with the configured keybinding.
# hide_tab_bar_when_single_tab = false

# Desktop tab row placement: "top" or "bottom".
# tab_bar_position = "top"

# Ordered status entries at the right edge of the desktop tab bar.
# Supported types: zoom, hostname, datetime, text, and command.
# Hostname, datetime, and command entries resolve on the Herdr server.
# tab_bar_right = []
# tab_bar_right_separator = " "

# Title Herdr writes to the terminal it runs in, which is what window managers
# show in title, tab, and group bars. Tokens are {hostname}, {workspace}, {tab},
# {pane}, and {terminal_title}; {{ and }} are literal braces.
# The title renders on the Herdr server, so {hostname} names the host the panes
# run on even when attaching from a remote client.
# Set to "" to leave the outer terminal title alone.
# window_title = "{hostname}: {workspace}"

# Agent panel ordering: "spaces" (grouped by space) or "priority" (attention queue).
# "workspaces" is accepted as an alias for "spaces".
# agent_panel_sort = "spaces"

# Agent status indicators: "dots" preserves the compact color marks; "symbols" uses
# distinct static glyphs for blocked, working, done, idle, and unknown states.
# status_indicators = "dots"

# Accent color for highlights, borders, and navigation UI.
# Accepts: hex (#89b4fa), named colors (cyan, blue, magenta), or rgb(r,g,b)
# accent = "cyan"

# Expanded agent rows. Built-ins are state_icon, state_text, machine, workspace, tab,
# pane, agent, terminal_title, and terminal_title_stripped.
# Custom values reported through pane metadata use a $name token.
# A token occurrence may be styled with { token = "workspace", fg = "#89b4fa", bold = true, dim = false }.
# Omitted style fields preserve the contextual default.
# [ui.sidebar.agents]
# Blank rows between agent entries. Set to 1 to restore the previous spacing.
# row_gap = 0
# rows = [["state_icon", "machine", "workspace", "tab"], ["agent"]]
# Optional canonical agent IDs replace the default rows for matching agents.
# [ui.sidebar.agents.rows_by_agent]
# claude = [["state_icon", "machine", "workspace", "tab"], ["terminal_title_stripped"], ["agent"]]

# Expanded space rows. Built-ins are state_icon, state_text, workspace, branch, and git_status.
# Custom values reported through workspace metadata use a $name token, for example $jj_status.
# Inline token styles accept strict #RGB/#RRGGBB foregrounds plus bold and dim booleans.
# [ui.sidebar.spaces]
# Blank rows between space entries. Set to 1 to restore the previous spacing.
# row_gap = 0
# rows = [["state_icon", "workspace"], ["branch", "git_status"]]

# Background notification popup delivery
[ui.toast]
# off = disable pop-up notifications
# herdr = show in-app toasts
# terminal = ask the outer terminal to show a desktop notification
# system = ask the OS notification service directly
# delivery = "off"
# delay_seconds = 1

[ui.toast.herdr]
# position = "bottom-right"

[ui.toast.clipboard]
# enabled = true
# position = "bottom-center"

# Play sounds when agents change state in background workspaces
[ui.sound]
# enabled = true
# Optional custom mp3 sound files. Relative paths are resolved from this config file's directory.
# path = "sounds/notification.mp3"   # one mp3 file for all sound notifications
# done_path = "sounds/done.mp3"      # overrides only finished notifications
# request_path = "sounds/request.mp3" # overrides only needs-attention notifications

# Per-agent overrides: default | on | off
# By default, droid is muted.
# [ui.sound.agents]
# droid = "off"

# Native GUI window and font settings (used by --gui, ui.mode = "gui", or in-process switching).
# font_family, font_size, and line_height apply on live config reload.
# [ui.gui]
# font_family = ""
# font_size = 14.0
# line_height = 1.25
# window_width = 1280
# window_height = 800

[session]
# Resume supported AI-agent panes into their native conversation sessions after
# a Herdr server restart. Requires official integrations that report session refs.
# resume_agents_on_restore = true
# Milliseconds between automatic agent restores; 0 starts them without spacing.
# startup_per_agent_delay_ms = 100

[remote]
# Whether herdr manages the ssh config used for `herdr --remote`.
# When true (default), herdr runs remote ssh through a generated config that
# includes your ~/.ssh/config first and adds ServerAliveInterval/
# ServerAliveCountMax as fallbacks (so any keepalive values you set yourself
# still win) to survive idle network/NAT timeouts. Herdr also uses a private
# per-attach OpenSSH control socket to reuse the first authenticated connection.
# Set false to run plain ssh against your ssh config unchanged — this does not
# force keepalive or multiplexing off, it only stops herdr from adding its own.
# manage_ssh_config = true

[experimental]
# Allow launching herdr from inside a herdr-managed pane.
# allow_nested = false
# Save recent pane screen history across full server restarts.
pane_history = false
# While prefix mode is active, temporarily switch the host input source to
# an ASCII-capable mode so prefix commands register even when an IME is
# active, then restore the previous input source when prefix mode exits. On
# macOS this selects the ASCII-capable keyboard layout; on Windows it toggles
# a Korean IME between Hangul and English (other IME languages are left
# unchanged). macOS and Windows only; best-effort. Default: false.
# switch_ascii_input_source_in_prefix = false
# Expose the focused pane's cursor to the outer terminal so macOS input
# methods keep tracking the candidate window when TUIs paint their own
# cursor (Claude Code, pi, codex). Trade-off: extra cursor visible for
# apps that hide it without painting a replacement (vim normal mode, etc.).
# reveal_hidden_cursor_for_cjk_ime = false
# Optional allow-list: only reveal for focused panes whose detected agent
# matches one of these names. Empty means apply to any focused pane.
# If the list contains no valid names, the reveal does not apply.
# Accepted: pi, claude, codex, gemini, cursor, devin, cline, opencode,
# copilot, kimi, kiro, droid, amp, grok, hermes, kilo, qodercli, qoder, qwen,
# qwen-code, letta, letta-code, maki.
# cjk_ime_agents = []
# Cursor shape rendered when reveal_hidden_cursor_for_cjk_ime is true.
# Values: block, steady_block (default), underline, steady_underline, bar, steady_bar.
# cjk_ime_cursor_shape = "steady_block"

[advanced]
# Maximum scrollback buffer size in bytes retained per pane terminal.
# Matches Ghostty's default scrollback-limit behavior.
# scrollback_limit_bytes = 10000000
"##;

// Bundled at build time so the printed skill always matches this binary's release.
const DEFAULT_CONFIG_ZH: &str = include_str!("default_config_zh.toml");
const SKILL: &str = include_str!("../skills/herdr/SKILL.md");

fn default_config_template() -> &'static str {
    match i18n::lang() {
        i18n::Lang::Zh => DEFAULT_CONFIG_ZH,
        i18n::Lang::En => DEFAULT_CONFIG,
    }
}

fn should_block_nested(config: &config::Config) -> bool {
    should_block_nested_for_env(config, std::env::var(HERDR_ENV_VAR).ok().as_deref())
}

fn should_block_nested_for_env(config: &config::Config, herdr_env: Option<&str>) -> bool {
    !config.experimental.allow_nested && herdr_env == Some(HERDR_ENV_VALUE)
}

fn random_nested_message() -> &'static str {
    use std::time::{SystemTime, UNIX_EPOCH};

    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.subsec_nanos() as usize)
        .unwrap_or(0);
    let index = (nanos ^ (std::process::id() as usize)) % NESTED_HERDR_MESSAGES.len();
    NESTED_HERDR_MESSAGES[index]
}

/// The first line of the message that blocks a nested Herdr session.
fn nested_session_error() -> String {
    format!(
        "\x1b[1m{}\x1b[0m {}",
        i18n::tr("error:"),
        i18n::tr("nested herdr is disabled by default.")
    )
}

fn exit_if_nested_disabled(config: &config::Config) {
    if should_block_nested(config) {
        eprintln!("{}", nested_session_error());
        eprintln!(
            "{}",
            i18n::tr("see configuration if you want to enable it.")
        );
        eprintln!();
        eprintln!("\x1b[2m\"{}\"\x1b[0m", i18n::tr(random_nested_message()));
        std::process::exit(1);
    }
}

fn args_as_utf8<I>(args: I) -> Result<Vec<String>, String>
where
    I: IntoIterator<Item = std::ffi::OsString>,
{
    args.into_iter()
        .enumerate()
        .map(|(index, arg)| {
            arg.into_string()
                .map_err(|_| i18n::trf("argument {0} is not valid UTF-8", &[&index.to_string()]))
        })
        .collect()
}

fn finish_cli(outcome: io::Result<cli::CommandOutcome>) -> io::Result<()> {
    match outcome {
        Ok(cli::CommandOutcome::Handled(code)) => std::process::exit(code),
        Ok(cli::CommandOutcome::NotCli) => Ok(()),
        Err(err) if cli::protocol_mismatch_was_reported(&err) => std::process::exit(1),
        Err(err) if cli::server_not_running_was_reported(&err) => {
            if let Some(response) = cli::server_not_running_reported_response(&err) {
                if let Ok(json) = serde_json::to_string(response) {
                    eprintln!("{json}");
                }
            }
            std::process::exit(1);
        }
        Err(err) => Err(err),
    }
}

/// The startup error of Herdr. The error text stands for what the failing step
/// reports.
fn startup_error(err: impl std::fmt::Display) -> String {
    format!("{}{err}", i18n::tr("error: "))
}

/// The error of a `--remote` launch that names another command as well.
fn remote_with_command_error() -> String {
    format!(
        "{}{}",
        i18n::tr("error: "),
        i18n::tr("--remote can only be used with the default launch command")
    )
}

fn main() -> io::Result<()> {
    // Startup messages follow the configured language from the first line on.
    i18n::set_lang(i18n::startup_lang());
    let raw_args: Vec<String> = match args_as_utf8(std::env::args_os()) {
        Ok(args) => args,
        Err(err) => {
            eprintln!("{}", startup_error(&err));
            eprintln!("{}", i18n::tr("run 'herdr --help' for usage"));
            std::process::exit(2);
        }
    };
    #[cfg(windows)]
    if let Some(result) = platform::maybe_activate_desktop_notification(&raw_args) {
        return result;
    }
    if let Some(outcome) = cli::maybe_run_machine(&raw_args) {
        return finish_cli(outcome);
    }
    let args = match session::configure_from_args(&raw_args) {
        Ok(args) => args,
        Err(err) => {
            eprintln!("{}", startup_error(&err));
            eprintln!("{}", i18n::tr("run 'herdr --help' for usage"));
            std::process::exit(2);
        }
    };
    let (args, remote_launch) = match remote::extract_remote_args(&args) {
        Ok(parsed) => parsed,
        Err(err) => {
            eprintln!("{}", startup_error(&err));
            eprintln!("{}", i18n::tr("run 'herdr --help' for usage"));
            std::process::exit(2);
        }
    };

    if remote_launch.is_some()
        && args.get(1).is_some()
        && !args
            .iter()
            .skip(1)
            .all(|a| matches!(a.as_str(), "--gui" | "--tui"))
        && !args.iter().any(|a| {
            matches!(
                a.as_str(),
                "--help" | "-h" | "--version" | "-V" | "--default-config" | "--skill"
            )
        })
    {
        eprintln!("{}", remote_with_command_error());
        eprintln!("{}", i18n::tr("run 'herdr --help' for usage"));
        std::process::exit(2);
    }

    finish_cli(cli::maybe_run(&args))?;

    if args.get(1).map(String::as_str) == Some("remote-api-bridge") {
        return remote::run_remote_api_bridge(&args[2..]);
    }

    // Subcommands and flags (no TUI, no logging needed)
    if args.get(1).map(|s| s.as_str()) == Some("remote-client-bridge") {
        return remote::run_remote_client_bridge(&args[2..]);
    }

    if args.get(1).map(|s| s.as_str()) == Some("server") {
        return server::headless::run_server();
    }

    // Hidden client mode: connect to an existing server's client socket.
    if args.get(1).map(|s| s.as_str()) == Some("client") {
        let explicit_mode = match parse_display_mode_flags(&args[2..]) {
            Ok(mode) => mode,
            Err(err) => {
                eprintln!("{}", startup_error(&err));
                std::process::exit(2);
            }
        };
        if explicit_mode == Some(client::DisplayMode::Gui) {
            if let Err(err) = platform::probe_graphical_environment() {
                eprintln!("herdr: {}", err.message());
                std::process::exit(1);
            }
        }
        let loaded_config = config::Config::load();
        let display_mode =
            explicit_mode.unwrap_or_else(|| loaded_config.config.ui.mode.to_display_mode());
        if display_mode == client::DisplayMode::Gui && explicit_mode.is_none() {
            if let Err(err) = platform::probe_graphical_environment() {
                eprintln!("herdr: {}", err.message());
                std::process::exit(1);
            }
        }
        exit_if_nested_disabled(&loaded_config.config);
        return client::run_client_in_mode(display_mode, || Ok(()));
    }

    if args.get(1).map(|s| s.as_str()) == Some("update") {
        let options = match update::parse_self_update_args(&args[2..]) {
            Ok(options) => options,
            Err(err) if err.starts_with("usage:") => {
                eprintln!("{}", crate::i18n::usage(&err));
                std::process::exit(0);
            }
            Err(err) => {
                eprintln!("{err}");
                eprintln!("{}", crate::i18n::usage("usage: herdr update [--handoff]"));
                std::process::exit(2);
            }
        };
        match update::self_update(options) {
            Ok(_) => return Ok(()),
            Err(e) => {
                if e.starts_with("self-update is disabled") {
                    eprintln!("{e}");
                } else {
                    eprintln!("{}{e}", i18n::tr("update failed: "));
                }
                std::process::exit(1);
            }
        }
    }

    if args.iter().any(|a| a == "--help" || a == "-h") {
        platform::begin_cli_output();
        println!(
            "herdr — {}",
            crate::i18n::tr("terminal workspace manager for AI coding agents")
        );
        println!();
        println!("{}", crate::i18n::usage("Usage: herdr [options]"));
        println!("       herdr --session <name> [options]");
        println!("       herdr --machine <label-or-id> <command>");
        println!("       herdr --remote <ssh-target> [--session <name>]");
        println!("       herdr session attach <name>");
        println!("       herdr completion zsh");
        println!("       herdr update [--handoff]");
        println!("       herdr channel set <stable|preview>");
        println!("       herdr machine <subcommand> ...");
        println!("       herdr server stop");
        println!("       herdr server reload-config");
        println!("       herdr api <subcommand> ...");
        println!("       herdr completion <shell>");
        println!("       herdr config <subcommand> ...");
        println!("       herdr channel <subcommand> ...");
        println!("       herdr workspace <subcommand> ...");
        println!("       herdr worktree <subcommand> ...");
        println!("       herdr tab <subcommand> ...");
        println!("       herdr notification <subcommand> ...");
        println!("       herdr agent <subcommand> ...");
        println!("       herdr pane <subcommand> ...");
        println!("       herdr session <subcommand> ...");
        println!("       herdr integration <subcommand> ...");
        println!();
        println!("{}", crate::i18n::tr("Common commands:"));
        for (command, description) in [
            (
                "herdr",
                crate::i18n::tr("Launch or attach to the persistent session"),
            ),
            (
                "herdr status [server|client]",
                crate::i18n::tr("Show local client and running server status"),
            ),
            (
                "herdr update",
                crate::i18n::tr("Download and install the latest version"),
            ),
            (
                "herdr completion zsh",
                crate::i18n::tr("Generate shell completions for zsh"),
            ),
            (
                "herdr server stop",
                crate::i18n::tr("Stop the running server via the API socket"),
            ),
            (
                "herdr channel set <stable|preview>",
                crate::i18n::tr("Choose the stable or preview update channel"),
            ),
            (
                "herdr server reload-config",
                crate::i18n::tr("Reload config.toml in the running server"),
            ),
            (
                "herdr config reset-keys",
                crate::i18n::tr("Back up config.toml and remove custom keybindings"),
            ),
            (
                "herdr channel <subcommand>",
                crate::i18n::tr("Manage the stable or preview update channel"),
            ),
            (
                "herdr machine <subcommand>",
                crate::i18n::tr("Manage saved SSH machines"),
            ),
            (
                "herdr api <subcommand>",
                crate::i18n::tr("Inspect socket API metadata and live runtime state"),
            ),
            (
                "herdr workspace <subcommand>",
                crate::i18n::tr("Workspace helpers over the socket API"),
            ),
            (
                "herdr worktree <subcommand>",
                crate::i18n::tr("Git worktree helpers over the socket API"),
            ),
            (
                "herdr tab <subcommand>",
                crate::i18n::tr("Tab helpers over the socket API"),
            ),
            (
                "herdr notification <subcommand>",
                crate::i18n::tr("Notification helpers over the socket API"),
            ),
            (
                "herdr agent <subcommand>",
                crate::i18n::tr("Agent/terminal helpers over the socket API"),
            ),
            (
                "herdr pane <subcommand>",
                crate::i18n::tr("Pane control helpers over the socket API"),
            ),
            (
                "herdr session <subcommand>",
                crate::i18n::tr("Manage named persistent sessions"),
            ),
            (
                "herdr integration <subcommand>",
                crate::i18n::tr("Manage built-in agent integrations"),
            ),
        ] {
            println!("  {command:<32} {description}");
        }
        println!();
        println!("{}", crate::i18n::tr("Advanced commands:"));
        println!(
            "  {:<32} {}",
            "herdr server",
            crate::i18n::tr("Run as headless server")
        );
        println!();
        println!("{}", crate::i18n::tr("Options:"));
        println!(
            "  --session <name>    {}",
            crate::i18n::tr("Use or create a named persistent session")
        );
        println!(
            "  --machine <label-or-id>  {}",
            crate::i18n::tr("Run an API command on a saved SSH machine")
        );
        println!(
            "  --remote <target>   {}",
            crate::i18n::tr("Attach through SSH to a remote Herdr server")
        );
        println!("  --remote-keybindings <local|server>");
        println!(
            "                      {}",
            crate::i18n::tr("Keybindings for --remote app attach (default: local)")
        );
        println!(
            "  --handoff           {}",
            crate::i18n::tr("Opt into live handoff for update or remote attach")
        );
        println!(
            "  --gui               {}",
            crate::i18n::tr("Launch the native GUI window (fails if no display is available)")
        );
        println!(
            "  --tui               {}",
            crate::i18n::tr("Launch in terminal (TUI) mode (default)")
        );
        println!(
            "  --default-config    {}",
            crate::i18n::tr("Print default configuration and exit")
        );
        println!(
            "  --skill             {}",
            crate::i18n::tr("Print the agent skill file and exit")
        );
        println!(
            "  --version, -V       {}",
            crate::i18n::tr("Print version and exit")
        );
        println!(
            "  --help, -h          {}",
            crate::i18n::tr("Show this help")
        );
        println!();
        println!(
            "{}",
            crate::i18n::trf(
                "Config: {0}",
                &[&config::config_path().display().to_string()]
            )
        );
        println!(
            "{}",
            crate::i18n::trf("Logs:   {0}", &[&logging::help_log_paths_summary()])
        );
        println!(
            "{}",
            crate::i18n::tr("Env:    HERDR_CONFIG_PATH overrides config file path")
        );
        println!(
            "{}",
            crate::i18n::tr(
                "        HERDR_LANGUAGE sets the language when the config has none (en, zh)"
            )
        );
        println!(
            "{}",
            crate::i18n::tr("Home:   https://cnb.cool/boris007/herdr")
        );
        println!();
        println!("{}", cli::agent_help_footer());
        return Ok(());
    }

    if args.iter().any(|a| a == "--version" || a == "-V") {
        platform::begin_cli_output();
        println!("herdr {}", crate::build_info::version());
        return Ok(());
    }

    if args.iter().any(|a| a == "--default-config") {
        platform::begin_cli_output();
        print!("{}", default_config_template());
        return Ok(());
    }

    if args.iter().any(|a| a == "--skill") {
        platform::begin_cli_output();
        print!("{SKILL}");
        return Ok(());
    }

    // Reject unknown flags
    let known_flags = [
        "--session",
        "--machine",
        "--remote",
        "--remote-keybindings",
        "--gui",
        "--tui",
        "--version",
        "-V",
        "--default-config",
        "--skill",
        "--help",
        "-h",
    ];
    for arg in &args[1..] {
        let arg_name = arg.split_once('=').map(|(name, _)| name).unwrap_or(arg);
        if arg.starts_with('-') && !known_flags.contains(&arg_name) {
            eprintln!("{}", i18n::trf("unknown option: {0}", &[arg.as_str()]));
            eprintln!("{}", i18n::tr("run 'herdr --help' for usage"));
            std::process::exit(2);
        }
        if !arg.starts_with('-')
            && ![
                "server",
                "client",
                "remote-client-bridge",
                "update",
                "status",
                "config",
                "channel",
                "machine",
                "workspace",
                "worktree",
                "pane",
                "session",
                "integration",
            ]
            .contains(&arg.as_str())
        {
            eprintln!("{}", i18n::trf("unknown command: {0}", &[arg.as_str()]));
            eprintln!("{}", i18n::tr("run 'herdr --help' for usage"));
            std::process::exit(2);
        }
    }

    let explicit_mode = match parse_display_mode_flags(&args[1..]) {
        Ok(mode) => mode,
        Err(err) => {
            eprintln!("{}", startup_error(&err));
            eprintln!("{}", i18n::tr("run 'herdr --help' for usage"));
            std::process::exit(2);
        }
    };

    if let Some(remote_launch) = remote_launch {
        if explicit_mode == Some(client::DisplayMode::Gui) {
            eprintln!(
                "{}",
                startup_error(i18n::tr("--gui cannot be combined with --remote yet"))
            );
            std::process::exit(2);
        }
        let remote_target = remote_launch.target.clone();
        if let Err(err) = remote::run_remote(remote_launch) {
            eprintln!("{}", startup_error(&err));
            remote::print_remote_error_hint(&err, &remote_target);
            std::process::exit(1);
        }
        return Ok(());
    }

    if explicit_mode == Some(client::DisplayMode::Gui) {
        if let Err(err) = platform::probe_graphical_environment() {
            eprintln!("herdr: {}", err.message());
            std::process::exit(1);
        }
    }

    let loaded_config = config::Config::load();
    let display_mode =
        explicit_mode.unwrap_or_else(|| loaded_config.config.ui.mode.to_display_mode());
    if display_mode == client::DisplayMode::Gui && explicit_mode.is_none() {
        if let Err(err) = platform::probe_graphical_environment() {
            eprintln!("herdr: {}", err.message());
            std::process::exit(1);
        }
    }
    exit_if_nested_disabled(&loaded_config.config);

    let saved_federation =
        client::endpoint::EndpointCatalog::load().is_ok_and(|catalog| catalog.has_enabled_ssh());
    if let Err(err) =
        server::autodetect::auto_detect_launch_with_mode(saved_federation, display_mode)
    {
        eprintln!("herdr: {err}");
        std::process::exit(1);
    }
    Ok(())
}

fn parse_display_mode_flags(args: &[String]) -> Result<Option<client::DisplayMode>, String> {
    let want_gui = args.iter().any(|arg| arg == "--gui");
    let want_tui = args.iter().any(|arg| arg == "--tui");
    if want_gui && want_tui {
        return Err(i18n::tr("cannot combine --gui and --tui").to_string());
    }
    if want_gui {
        Ok(Some(client::DisplayMode::Gui))
    } else if want_tui {
        Ok(Some(client::DisplayMode::Tui))
    } else {
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::testing::assert_two_part_message;

    #[test]
    fn default_config_lists_ui_accent_before_nested_tables() {
        let accent_marker = "# accent = \"cyan\"";
        assert_eq!(DEFAULT_CONFIG.matches(accent_marker).count(), 1);

        let accent = DEFAULT_CONFIG.find(accent_marker).unwrap();
        let sidebar = DEFAULT_CONFIG.find("# [ui.sidebar.agents]").unwrap();

        assert!(accent < sidebar);
    }

    #[test]
    fn default_config_zh_parses_and_preserves_key_markers() {
        let parsed_en: config::Config =
            toml::from_str(DEFAULT_CONFIG).expect("english default config should parse");
        let parsed_zh: config::Config =
            toml::from_str(DEFAULT_CONFIG_ZH).expect("chinese default config should parse");
        assert_eq!(
            parsed_en.experimental.pane_history,
            parsed_zh.experimental.pane_history
        );
        for marker in [
            "# accent = \"cyan\"",
            "# [ui.sidebar.agents]",
            "# mode = \"tui\"",
            "# [ui.gui]",
            "# switch_display_mode = \"prefix+shift+u\"",
        ] {
            assert!(
                DEFAULT_CONFIG_ZH.contains(marker),
                "missing marker {marker} in DEFAULT_CONFIG_ZH"
            );
        }
        assert!(DEFAULT_CONFIG_ZH.contains("配置文件"));
    }

    #[test]
    fn nested_herdr_blocks_when_env_is_set() {
        let config = config::Config::default();
        assert!(should_block_nested_for_env(&config, Some(HERDR_ENV_VALUE)));
    }

    #[test]
    fn nested_herdr_does_not_block_when_allowed() {
        let config: config::Config =
            toml::from_str("[experimental]\nallow_nested = true\n").unwrap();
        assert!(!should_block_nested_for_env(&config, Some(HERDR_ENV_VALUE)));
    }

    #[test]
    fn nested_herdr_does_not_block_without_env() {
        let config = config::Config::default();
        assert!(!should_block_nested_for_env(&config, None));
    }

    #[test]
    fn random_nested_message_comes_from_known_set() {
        let message = random_nested_message();
        assert!(NESTED_HERDR_MESSAGES.contains(&message));
    }

    #[test]
    fn nested_message_strings_no_longer_repeat_herdr_prefix() {
        assert!(NESTED_HERDR_MESSAGES
            .iter()
            .all(|message| !message.starts_with("herdr:")));
    }

    #[test]
    fn nested_messages_follow_the_interface_language() {
        let _restore = i18n::testing::RestoreLang::new(i18n::Lang::Zh);
        for message in NESTED_HERDR_MESSAGES.iter().copied() {
            let translated = i18n::tr(message);
            assert_ne!(translated, message);
            let without_product_name = translated.replace("Herdr", "");
            assert!(
                !without_product_name
                    .chars()
                    .any(|ch| ch.is_ascii_alphabetic()),
                "{translated}"
            );
        }
    }

    #[test]
    fn command_line_errors_keep_the_english_text_and_add_a_chinese_note() {
        let _restore = i18n::testing::RestoreLang::new(i18n::Lang::Zh);

        assert_eq!(
            args_as_utf8(vec![std::ffi::OsString::from("herdr"), invalid_utf8_arg(),]).unwrap_err(),
            "argument 1 is not valid UTF-8（参数 1 不是有效的 UTF-8）"
        );
        assert_eq!(
            i18n::trf("unknown option: {0}", &["--no-such-option"]),
            "unknown option: --no-such-option（未知的选项：--no-such-option）"
        );
        assert_eq!(
            i18n::trf("unknown command: {0}", &["no-such-command"]),
            "unknown command: no-such-command（未知的命令：no-such-command）"
        );
        assert_eq!(
            i18n::tr("--remote can only be used with the default launch command"),
            "--remote can only be used with the default launch command（--remote 只能与默认的启动命令一起使用）"
        );
    }

    #[cfg(unix)]
    fn invalid_utf8_arg() -> std::ffi::OsString {
        use std::os::unix::ffi::OsStringExt;
        std::ffi::OsString::from_vec(vec![0xff])
    }

    #[cfg(windows)]
    fn invalid_utf8_arg() -> std::ffi::OsString {
        use std::os::windows::ffi::OsStringExt;
        std::ffi::OsString::from_wide(&[0xd800])
    }

    #[test]
    fn args_as_utf8_passes_through_valid_arguments() {
        let args = ["herdr", "pane", "get", "pane-1"].map(std::ffi::OsString::from);
        assert_eq!(
            args_as_utf8(args).unwrap(),
            ["herdr", "pane", "get", "pane-1"]
        );
    }

    #[test]
    fn args_as_utf8_reports_the_offending_argument_instead_of_panicking() {
        let args = vec![
            std::ffi::OsString::from("herdr"),
            std::ffi::OsString::from("pane"),
            invalid_utf8_arg(),
        ];
        assert_eq!(
            args_as_utf8(args).unwrap_err(),
            "argument 2 is not valid UTF-8"
        );
    }

    // The expected English text is the sentence of the upstream Herdr source: the
    // functions in src/main.rs that start Herdr. The error text stands for what
    // the failing step reports.
    #[test]
    fn startup_error_messages_keep_the_upstream_sentences() {
        let err = "argument 2 is not valid UTF-8";
        assert_two_part_message(
            || startup_error(err),
            &["error: "],
            &format!("error: {err}"),
        );
        assert_two_part_message(
            remote_with_command_error,
            &[
                "error: ",
                "--remote can only be used with the default launch command",
            ],
            "error: --remote can only be used with the default launch command",
        );
        assert_two_part_message(
            nested_session_error,
            &["error:", "nested herdr is disabled by default."],
            "\x1b[1merror:\x1b[0m nested herdr is disabled by default.",
        );
    }
}
