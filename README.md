# herdr


<p align="center">
  <img src="assets/logo.png" alt="herdr" width="100" />
</p>

<p align="center">
  <a href="https://herdr.dev">herdr.dev</a> · <a href="#install">install</a> · <a href="https://herdr.dev/docs/quick-start/">quick start</a> · <a href="https://herdr.dev/docs/">docs</a>
</p>

<p align="center">
  English · <a href="README.zh-CN.md">简体中文</a>
</p>

<p align="center">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-Apache--2.0-666666?labelColor=333333" alt="Apache 2.0 license" /></a>
  <a href="https://github.com/herdrdev/herdr/releases"><img src="https://img.shields.io/github/downloads/herdrdev/herdr/total?labelColor=333333&color=666666" alt="total GitHub release downloads" /></a>
  <a href="https://github.com/herdrdev/herdr/stargazers"><img src="https://img.shields.io/github/stars/herdrdev/herdr?labelColor=333333&color=666666&logo=github" alt="GitHub stars" /></a>
  <a href="https://github.com/herdrdev/herdr/releases/latest"><img src="https://img.shields.io/github/v/release/herdrdev/herdr?label=release&labelColor=333333&color=666666" alt="latest stable release" /></a>
  <a href="https://formulae.brew.sh/formula/herdr"><img src="https://img.shields.io/homebrew/v/herdr?label=homebrew&labelColor=333333&color=666666" alt="Homebrew version" /></a>
  <a href="https://x.com/herdrdev"><img src="https://img.shields.io/badge/follow-%40herdrdev-000000?logo=x&logoColor=white" alt="follow @herdrdev on X" /></a>
</p>

---

> **This repository is a fork of herdr with a bilingual (Chinese / English) UI and a native GUI mode with in-process TUI ⇄ GUI switching.**
>
> - **Downloads (synced on both repos):** download prebuilt archives with matching `.sha256` files from [CNB Releases](https://cnb.cool/boris007/herdr/-/releases) or [GitHub Releases](https://github.com/borisxxz/herdr/releases):
>   - Windows: `herdr-v0.10.7-windows-x86_64.zip` (**dual-purpose archive**: static-CRT `herdr.exe` + bundled Microsoft ConPTY runtime — install via `install.ps1` below, or drop an empty `herdr.portable` file beside `herdr.exe` for true self-contained portable mode; SHA-256 in [latest.json](latest.json)).
>   - Linux: `herdr-v0.10.7-linux-x86_64.tar.gz` (GUI + TUI, glibc) and `herdr-v0.10.7-linux-x86_64-cli-musl.tar.gz` (static CLI-only).
>   - macOS: `herdr-v0.10.7-macos-aarch64.tar.gz` (Apple Silicon) and `herdr-v0.10.7-macos-x86_64.tar.gz` (Intel).
> - **Language:** the first start asks for the language (简体中文 or English). Change it later in the language section of the settings page. `HERDR_LANGUAGE` (`en` or `zh`) is used only while no language has been chosen yet.
> - **Updates:** Windows update checks and `herdr update` follow this fork's `stable` manifest (CNB primary with automatic GitHub mirror fallback; `preview` channel is not published yet). On Linux and macOS, download and extract new release archives from Releases.
> - **Docs:** see [HMUX-USAGE.zh-CN.md](HMUX-USAGE.zh-CN.md) (usage, shortcuts, portable guide, troubleshooting), [HMUX-BUILD-RELEASE.zh-CN.md](HMUX-BUILD-RELEASE.zh-CN.md) (machine migration, three-platform build/CI, GitHub-to-CNB sync script, and roadmap), and [CHANGELOG.md](CHANGELOG.md).
> - **Apart from the changes listed above and in the fork usage section below, this is upstream herdr.** The installation commands further down come from the upstream README and install the official English-only version.

## fork usage (Windows installed / portable / GUI)

### 1. installed (managed releases + `PATH`)

Use this repository's [distribution/install.ps1](distribution/install.ps1) (defaults to this fork's CNB `stable` manifest with automatic GitHub mirror fallback; `preview` requires an explicit `-ManifestUrl` until published):

```powershell
# Option A: one-line online install (uses this fork's latest.json, currently v0.10.7)
powershell -NoProfile -ExecutionPolicy Bypass -c "irm https://cnb.cool/boris007/herdr/-/git/raw/hmux/distribution/install.ps1 | iex"
```

```powershell
# Option B: install a local archive or source-built release\herdr.exe (use -LocalPackageFormat exe for a bare .exe)
$pkg = "D:\path\to\herdr-v0.10.7-windows-x86_64.zip"
$sha = (Get-FileHash -Algorithm SHA256 $pkg).Hash.ToLower()
powershell -NoProfile -ExecutionPolicy Bypass -File .\distribution\install.ps1 `
  -Channel stable `
  -LocalPackagePath $pkg `
  -LocalPackageFormat zip `
  -LocalPackageIdentity "0.10.7" `
  -LocalPackageSha256 $sha
```

- **Install layout:**
  - Versioned releases: `%USERPROFILE%\.herdr\packages\standalone\releases\<version>-x86_64-pc-windows-msvc\` (retains `3` versions by default via `-Retain`; override root with `HERDR_HOME`).
  - Directory junctions: `%USERPROFILE%\.herdr\packages\standalone\current` and `%LOCALAPPDATA%\Programs\Herdr\bin` (override alias dir with `-InstallDir` or `HERDR_INSTALL_DIR`).
  - User `PATH`: the installer prepends the active release folder to user `PATH`; open a new terminal and run `herdr`.
- **Desktop / Start Menu GUI shortcut:** target `%LOCALAPPDATA%\Programs\Herdr\bin\herdr.exe --gui`. When started without a parent terminal, `herdr.exe` owns its console exclusively and hides the empty console window automatically (restoring it on exit or when switching back to TUI). Starting from Windows Terminal / PowerShell / cmd keeps the parent terminal open.
- **Updating:** run `herdr update` on an installed setup (CNB primary with automatic GitHub fallback and SHA-256 verification; running servers stay active). Portable setups disable `herdr update` automatically — see Section 2 below.
- **Uninstall:** run `herdr server stop` (and `herdr --session <name> server stop` for any named sessions), delete `%USERPROFILE%\.herdr\packages\standalone` and `%LOCALAPPDATA%\Programs\Herdr`, and remove the entry from user `PATH` (optionally delete `%APPDATA%\herdr` and `%LOCALAPPDATA%\herdr` to wipe config and state).

### 2. portable (dual-purpose archive, no install, no `PATH` changes)

Windows builds use a static CRT (no external VC++ runtime DLL needed) and **share the exact same archive** (`herdr-v0.10.7-windows-x86_64.zip`) for both installed and portable setups. Download it from [CNB Releases](https://cnb.cool/boris007/herdr/-/releases) or [GitHub Releases](https://github.com/borisxxz/herdr/releases) and extract the full archive into any fixed folder (for example `D:\tools\herdr\`, keeping `conpty/` alongside `herdr.exe`).

> **Your project folders do NOT need to live inside the portable directory.**  
> `herdr.exe` checks for `herdr.portable` next to **the executable itself**, not your current working directory. Keep the portable binary in one folder while your repositories stay anywhere on disk.

**Step 1 — enable self-contained portable isolation (one-time)**

Running bare `herdr.exe` still stores config and state under `%APPDATA%\herdr\` and `%LOCALAPPDATA%\herdr\` by default. To lock config, sessions, sockets, logs, and state under `.\data\` beside `herdr.exe` (and automatically disable `herdr update` from touching `%USERPROFILE%` or `PATH`):

- **Recommended (`v0.10.0+`):** create an empty file named `herdr.portable` beside `herdr.exe` (no wrapper script required):

```powershell
New-Item -ItemType File -Path D:\tools\herdr\herdr.portable -Force | Out-Null
```

**Step 2 — activate and use from any project directory (pick any method)**

- **Option A (recommended, GUI shortcut):** create a desktop shortcut targeting `D:\tools\herdr\herdr.exe --gui`, then use the sidebar to add workspaces pointing to any project directory on disk (all config/state stays in `D:\tools\herdr\data\`).
- **Option B (launch directly from any project shell):** `cd` into your repository and invoke the portable binary by path:

```powershell
cd E:\code\my-project
D:\tools\herdr\herdr.exe          # TUI in E:\code\my-project; portable data stays in D:\tools\herdr\data\
D:\tools\herdr\herdr.exe --gui    # native GUI
```

- **Option C (optional PowerShell alias without editing `PATH`):** add `Set-Alias herdr D:\tools\herdr\herdr.exe` to your PowerShell `$PROFILE`, then run `herdr` or `herdr --gui` from any directory.

- **Fallback environment-variable method (overrides `herdr.portable` and also works on earlier releases):** place a `herdr-portable.cmd` beside `herdr.exe` (explicitly sets `HERDR_PORTABLE=1`; `herdr.exe` also detects `XDG_CONFIG_HOME` / `XDG_STATE_HOME` pointing inside its own folder to keep portable self-update protection active):

```bat
@echo off
setlocal
set "ROOT=%~dp0data"
set "HERDR_PORTABLE=1"
set "XDG_CONFIG_HOME=%ROOT%\config"
set "XDG_STATE_HOME=%ROOT%\state"
"%~dp0herdr.exe" %*
```

- Both methods use the exact same `.\data\config\herdr\` and `.\data\state\herdr\` layout and keep `herdr update` from installing into the user profile or modifying `PATH`. Before extracting a new zip over a portable folder, save pane work and stop default and named servers **using the same launcher or environment** that started them (detaching alone keeps `herdr.exe` locked):
  - With the `herdr.portable` marker: run `.\herdr.exe server stop` and `.\herdr.exe --session <name> server stop`.
  - With `herdr-portable.cmd` or custom `XDG_*` variables: run `.\herdr-portable.cmd server stop` and `.\herdr-portable.cmd --session <name> server stop` (or run `.\herdr.exe` in a shell with the same `XDG_CONFIG_HOME` / `XDG_STATE_HOME`; running bare `.\herdr.exe` without those variables looks in the default user directory instead).
  - Once all servers are stopped, extract the new archive over the folder while keeping `herdr.portable` and `data/`. If you also use managed worktrees, set `[worktrees] directory` in `.\data\config\herdr\config.toml`.
- PowerShell equivalent:

```powershell
$env:HERDR_PORTABLE = "1"
$env:XDG_CONFIG_HOME = "$PWD\data\config"
$env:XDG_STATE_HOME = "$PWD\data\state"
.\herdr.exe
```

### 3. daily usage: TUI, GUI, and switching

Run `herdr` for an installed setup, or replace with `.\herdr.exe` / `.\herdr-portable.cmd` for portable usage:

- **Launch & named sessions:** `herdr` (default TUI, or follows `ui.mode`), `herdr --gui`, `herdr --tui`, `herdr --session <name>`.
- **In-process switching (persistent `herdr server`, panes and agents keep running):**
  - **Global menu** (desktop and narrow/mobile): **switch to GUI** / **switch to terminal**.
  - **Keybind:** `Ctrl+B` then `Shift+U` by default (`keys.switch_display_mode`).
- **GUI window shortcuts & desktop polish:**
  - Paste text: `Ctrl+Shift+V` or `Shift+Insert` (`Cmd+V` on macOS); dragging files onto the window pastes their paths (remote panes also bridge clipboard images and dropped image files).
  - Live font zoom: `Ctrl+=` / `Ctrl+-` / `Ctrl+0` (`Cmd` on macOS).
  - Copy-mode search & IME: pressing `/` or `?` in copy mode anchors the IME preedit and candidate window directly to the search bar caret.
  - Reload config (applies `[ui.gui]` `font_family`, `font_size`, and `line_height` live): `Ctrl+B` then `Shift+R`, or `herdr server reload-config`. Window position and size are saved to `gui-window.json` in the state directory and restored safely on startup.
- **Detach vs stop server:**
  - Closing the GUI window (`X`) or pressing `Ctrl+B` then `q` only **detaches**; the background server keeps running.
  - To stop the server completely: run `herdr server stop` (or `herdr --session <name> server stop`), or choose **exit server** in the global menu and confirm. CLI confirmation prompts accept `y`/`yes`/`n`/`no`; `是`/`否` additionally works while the Chinese UI language is active.
- **Common CLI commands:**
  - `herdr status server [--json]`: inspect background server state.
  - `herdr server reload-config`: reload `config.toml` without restarting servers.
  - `herdr update` / `herdr channel set stable`: update managed installs or switch update channel (edits preserve comments, quoted tables, dotted keys, and inline tables with full semantic TOML verification before writing).
  - `herdr config reset-keys`: back up `config.toml` and remove custom `[keys]` sections.
  - `herdr --remote <ssh-host>`: attach to a remote machine (always launches the TUI client even when `ui.mode = "gui"`; automatic Windows remote installs fall back from CNB to GitHub).
- **Non-graphical environments & limits:**
  - Under SSH, headless sessions, or `HERDR_DISABLE_GUI=1`, `herdr --gui` (and `ui.mode = "gui"`) exits with code `1` before creating directories or spawning a server.
  - TUI → GUI without a graphical environment stays in TUI with a `Display mode unavailable` toast (and falls back to TUI if window creation fails).
  - GUI → TUI without an attached interactive TTY stays in GUI with the same toast.
  - `--gui --tui` and `--remote <host> --gui` exit with code `2`; setting `ui.mode = "gui"` does not break plain `herdr --remote <host>`.

### 4. config, data directories, and environment variables

Run `herdr --default-config` for the full commented reference (Chinese comments in Chinese mode, English in English mode). Common options:

```toml
language = "en" # "en" or "zh"

[ui]
mode = "tui"    # default mode: "tui" or "gui"; --gui / --tui flags override

[ui.gui]
font_family = ""      # empty uses the built-in monospace fallback list
font_size = 14.0      # logical pt (8.0–48.0), hot-reloads
line_height = 1.25    # multiplier (1.0–2.0), hot-reloads
window_width = 1280   # initial logical width
window_height = 800   # initial logical height

[keys]
switch_display_mode = "prefix+shift+u" # set "" to disable
```

- **Default directories (release builds; debug builds use `herdr-dev`):**
  - Config, sessions, sockets, and logs (`herdr.log`, `herdr-client.log`, `herdr-server.log`): `%APPDATA%\herdr\` on Windows, `~/.config/herdr/` on Linux/macOS.
  - State and caches: `%LOCALAPPDATA%\herdr\` on Windows, `~/.local/state/herdr/` on Linux/macOS.
- **Key environment variables:** `HERDR_LANGUAGE` (`en` / `zh`, when unset in config), `HERDR_CONFIG_PATH`, `HERDR_PORTABLE=1` (explicitly enables Windows portable self-update protection; also auto-enabled by `herdr.portable` or exe-local `XDG_*`), `XDG_CONFIG_HOME`, `XDG_STATE_HOME`, `HERDR_SESSION`, `HERDR_DISABLE_GUI=1`, `HERDR_HOME`, `HERDR_INSTALL_DIR`.

### 5. building from source

In addition to Rust, vendored `libghostty-vt` requires **Zig 0.16.0** (on `PATH` or via `ZIG`):

```bash
cargo build --locked --release                       # default: GUI enabled (TUI <-> GUI switching)
cargo build --locked --release --no-default-features # CLI-only build (no GUI dependencies)
```

To package a Windows archive with the bundled Microsoft ConPTY runtime, use `scripts/package_windows_conpty.py` (`stage` + `archive`).

> Note: Windows 11 has passed real-machine GUI rendering, interaction, portable mode, and `TUI ⇄ GUI` roundtrip testing; Linux (`x86_64-unknown-linux-gnu`) and macOS (`aarch64-apple-darwin`) have passed cross-target `cargo clippy -- -D warnings` checks (both default and `--no-default-features`) and still await native linking and desktop runtime testing.

---

https://github.com/user-attachments/assets/043ec09f-4bdd-41d5-aee0-8fda6b83e267

**the runtime your coding agents live on.**

- **detach without stopping work** — herdr keeps terminals running in a background server when you close the client or lose your SSH connection. after a server or machine restart, herdr restores the saved layout and can resume supported agent sessions; the original processes do not survive. [session state →](https://herdr.dev/docs/session-state/)
- **several machines, one window** — keep local work and saved ssh machines together, with a combined agent list and independent reconnects. [remote machines →](https://herdr.dev/docs/connecting-machines/)
- **never hunt for the stuck one** — every pane is marked working, blocked, or idle. when an agent stops and needs an answer, herdr says so.
- **agent-native** — agents drive herdr through the cli and socket api: they can spawn panes, prompt each other, and wait until another agent is genuinely blocked. [agent skill →](https://herdr.dev/docs/agent-skill/)
- **runs what you already run** — claude code, codex, cursor, opencode, grok and the rest. herdr doesn't wrap or replace them; it owns their terminals. building an agent? [add herdr support →](https://herdr.dev/docs/add-herdr-support/)
- **keyboard and mouse, both first-class** — tmux-style prefix keys *and* click, drag, split. pick per moment, not per tool.
- **plugins** — extend panes and workflows. [browse the marketplace →](https://herdr.dev/plugins/)
- **one rust binary, no electron** — runs in whatever terminal you already use.

---

## install

```bash
curl -fsSL https://herdr.dev/install.sh | sh
```

or `brew install herdr` · `mise use -g herdr` · windows: `powershell -ExecutionPolicy Bypass -c "irm https://herdr.dev/install.ps1 | iex"` · [endpoint-protected Windows](https://herdr.dev/docs/windows-beta/) · [binaries](https://github.com/herdrdev/herdr/releases)

then start it where the work lives:

```bash
herdr
```

run your agents, split panes, walk away. `ctrl+b q` detaches, `herdr` reattaches. [quick start →](https://herdr.dev/docs/quick-start/)

## docs

everything lives at [herdr.dev/docs](https://herdr.dev/docs/): [quick start](https://herdr.dev/docs/quick-start/) · [concepts](https://herdr.dev/docs/concepts/) · [supported agents](https://herdr.dev/docs/agents/) · [keyboard](https://herdr.dev/docs/keyboard/) · [configuration](https://herdr.dev/docs/configuration/) · [session state](https://herdr.dev/docs/session-state/) · [connecting machines](https://herdr.dev/docs/connecting-machines/) · [remote](https://herdr.dev/docs/persistence-remote/) · [integrations](https://herdr.dev/docs/integrations/) · [add herdr support to your agent](https://herdr.dev/docs/add-herdr-support/) · [plugins](https://herdr.dev/docs/plugins/) · [socket api](https://herdr.dev/docs/socket-api/)

## thanks

every past sponsor and backer is listed in [SPONSORS.md](./SPONSORS.md) — thank you 🐑

enterprise / partnership: hey@herdr.dev

## agent instructions

if you are an ai agent helping with this repository, read [`AGENTS.md`](./AGENTS.md) before making changes and read [`CONTRIBUTING.md`](./CONTRIBUTING.md) before opening issues or PRs.

## development

```bash
git clone https://github.com/herdrdev/herdr
cd herdr
cargo build --release

just test        # unit tests
just check       # formatting, tests, and maintenance checks
```

## license

Herdr is licensed under the [Apache License 2.0](LICENSE).
