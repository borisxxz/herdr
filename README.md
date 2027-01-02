# herdr


<p align="center">
  <img src="assets/logo.png" alt="herdr" width="100" />
</p>

<p align="center">
  <a href="https://herdr.dev">herdr.dev</a> · <a href="#hmux-downloads">hmux downloads</a> · <a href="https://herdr.dev/docs/quick-start/">upstream quick start</a> · <a href="https://herdr.dev/docs/">upstream docs</a>
</p>

<p align="center">
  English · <a href="README.zh-CN.md">简体中文</a>
</p>

<p align="center">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-Apache--2.0-666666?labelColor=333333" alt="Apache 2.0 license" /></a>
  <a href="https://github.com/herdrdev/herdr/releases"><img src="https://img.shields.io/github/downloads/herdrdev/herdr/total?labelColor=333333&color=666666" alt="total GitHub release downloads" /></a>
  <a href="https://github.com/herdrdev/herdr/stargazers"><img src="https://img.shields.io/github/stars/herdrdev/herdr?labelColor=333333&color=666666&logo=github" alt="GitHub stars" /></a>
  <a href="https://github.com/borisxxz/herdr/releases/tag/v0.10.11"><strong>hmux v0.10.11</strong></a>
  <a href="https://formulae.brew.sh/formula/herdr"><img src="https://img.shields.io/homebrew/v/herdr?label=homebrew&labelColor=333333&color=666666" alt="Homebrew version" /></a>
  <a href="https://x.com/herdrdev"><img src="https://img.shields.io/badge/follow-%40herdrdev-000000?logo=x&logoColor=white" alt="follow @herdrdev on X" /></a>
</p>

---

## hmux downloads

**[hmux v0.10.11](https://github.com/borisxxz/herdr/releases/tag/v0.10.11)** adds a bilingual interface to herdr. You can switch between the terminal and the native GUI without restarting your session. Choose one mirror and download the archive and matching `.sha256` file from the same row.

| Platform | CNB | GitHub |
| --- | --- | --- |
| Windows x64 with ConPTY | [ZIP](https://cnb.cool/boris007/herdr/-/releases/download/v0.10.11/herdr-v0.10.11-windows-x86_64.zip) · [SHA-256](https://cnb.cool/boris007/herdr/-/releases/download/v0.10.11/herdr-v0.10.11-windows-x86_64.zip.sha256) | [ZIP](https://github.com/borisxxz/herdr/releases/download/v0.10.11/herdr-v0.10.11-windows-x86_64.zip) · [SHA-256](https://github.com/borisxxz/herdr/releases/download/v0.10.11/herdr-v0.10.11-windows-x86_64.zip.sha256) |
| Linux x64 desktop, glibc 2.39+ | [tar.gz](https://cnb.cool/boris007/herdr/-/releases/download/v0.10.11/herdr-v0.10.11-linux-x86_64.tar.gz) · [SHA-256](https://cnb.cool/boris007/herdr/-/releases/download/v0.10.11/herdr-v0.10.11-linux-x86_64.tar.gz.sha256) | [tar.gz](https://github.com/borisxxz/herdr/releases/download/v0.10.11/herdr-v0.10.11-linux-x86_64.tar.gz) · [SHA-256](https://github.com/borisxxz/herdr/releases/download/v0.10.11/herdr-v0.10.11-linux-x86_64.tar.gz.sha256) |
| Linux x64 static CLI, no GUI | [tar.gz](https://cnb.cool/boris007/herdr/-/releases/download/v0.10.11/herdr-v0.10.11-linux-x86_64-cli-musl.tar.gz) · [SHA-256](https://cnb.cool/boris007/herdr/-/releases/download/v0.10.11/herdr-v0.10.11-linux-x86_64-cli-musl.tar.gz.sha256) | [tar.gz](https://github.com/borisxxz/herdr/releases/download/v0.10.11/herdr-v0.10.11-linux-x86_64-cli-musl.tar.gz) · [SHA-256](https://github.com/borisxxz/herdr/releases/download/v0.10.11/herdr-v0.10.11-linux-x86_64-cli-musl.tar.gz.sha256) |
| macOS 13+, Apple Silicon | [tar.gz](https://cnb.cool/boris007/herdr/-/releases/download/v0.10.11/herdr-v0.10.11-macos-aarch64.tar.gz) · [SHA-256](https://cnb.cool/boris007/herdr/-/releases/download/v0.10.11/herdr-v0.10.11-macos-aarch64.tar.gz.sha256) | [tar.gz](https://github.com/borisxxz/herdr/releases/download/v0.10.11/herdr-v0.10.11-macos-aarch64.tar.gz) · [SHA-256](https://github.com/borisxxz/herdr/releases/download/v0.10.11/herdr-v0.10.11-macos-aarch64.tar.gz.sha256) |
| macOS 13+, Intel | [tar.gz](https://cnb.cool/boris007/herdr/-/releases/download/v0.10.11/herdr-v0.10.11-macos-x86_64.tar.gz) · [SHA-256](https://cnb.cool/boris007/herdr/-/releases/download/v0.10.11/herdr-v0.10.11-macos-x86_64.tar.gz.sha256) | [tar.gz](https://github.com/borisxxz/herdr/releases/download/v0.10.11/herdr-v0.10.11-macos-x86_64.tar.gz) · [SHA-256](https://github.com/borisxxz/herdr/releases/download/v0.10.11/herdr-v0.10.11-macos-x86_64.tar.gz.sha256) |

**If you use 0.10.7 or Windows 0.10.10, upgrade manually once.** For compatibility, both sites and the [legacy update feed](latest.json) still default to 0.10.7. Older clients may report that they are up to date.

- On Windows, rerun the installer below. For portable installs, save your work, stop all servers and replace the full archive contents. Keep `herdr.portable`, `data/` and any custom launchers.
- On Linux and macOS, verify the archive and replace the existing binary. See the [install commands in the Chinese guide](HMUX-USAGE.zh-CN.md#23-linux--macos-预编译包安装). For package manager installs, use the original package manager.
- Starting with 0.10.11, direct installs with update checks enabled show updates for the current platform and package type. Run `herdr update` to install them.

Choose English or 简体中文 at first launch or in Settings. `HERDR_LANGUAGE` (`en` or `zh`) applies until you save a language preference.

[Usage guide](HMUX-USAGE.zh-CN.md) · [Build and release guide](HMUX-BUILD-RELEASE.zh-CN.md) · [0.10.11 verification notes](HMUX-BUILD-RELEASE.zh-CN.md#01011-三平台发布记录) (in Chinese)

## fork usage (Windows installed / portable / GUI)

### 1. installed (managed releases + `PATH`)

Download this fork’s [installer](distribution/install.ps1) from [CNB](https://cnb.cool/boris007/herdr/-/git/raw/hmux/distribution/install.ps1) or [GitHub](https://raw.githubusercontent.com/borisxxz/herdr/hmux/distribution/install.ps1). Save it as `install.ps1` and open PowerShell in that folder. From a checkout, use `.\distribution\install.ps1` in place of `.\install.ps1`.

For an **online install or upgrade**, run the following command. The installer checks CNB first and falls back to GitHub if the download fails. The `windows-x86_64` entry currently selects 0.10.11.

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File .\install.ps1 -Channel stable
```

To **install 0.10.11 offline**, save the Windows ZIP from the table beside the script. This command checks the ZIP against the SHA-256 recorded in the [manifest](latest.json).

```powershell
$pkg = '.\herdr-v0.10.11-windows-x86_64.zip'
$sha = '4bed33d5287fb3e1e09c8a40b6d79bfddb487449c57c3b78576b6c171531cb73'
if ((Get-FileHash -LiteralPath $pkg -Algorithm SHA256 -ErrorAction Stop).Hash -ne $sha) {
    throw 'Windows ZIP checksum mismatch'
}
powershell.exe -NoProfile -ExecutionPolicy Bypass -File .\install.ps1 `
  -Channel stable `
  -LocalPackagePath $pkg `
  -LocalPackageFormat zip `
  -LocalPackageIdentity '0.10.11' `
  -LocalPackageSha256 $sha
```

After installation, open a new terminal and run `herdr --version` to confirm the version.

- **Install layout:**
  - Versioned releases: `%USERPROFILE%\.herdr\packages\standalone\releases\<version>-x86_64-pc-windows-msvc\` (retains `3` versions by default via `-Retain`; override root with `HERDR_HOME`).
  - Directory junctions: `%USERPROFILE%\.herdr\packages\standalone\current` and `%LOCALAPPDATA%\Programs\Herdr\bin` (override alias dir with `-InstallDir` or `HERDR_INSTALL_DIR`).
  - User `PATH`: the installer prepends the active release folder to user `PATH`; open a new terminal and run `herdr`.
- **Desktop / Start Menu GUI shortcut:** target `%LOCALAPPDATA%\Programs\Herdr\bin\herdr.exe --gui`. When started without a parent terminal, `herdr.exe` owns its console exclusively and hides the empty console window automatically (restoring it on exit or when switching back to TUI). Starting from Windows Terminal / PowerShell / cmd keeps the parent terminal open.
- For **future updates** to installed copies, run `herdr update` from 0.10.11 or later. Follow the next section to replace portable copies manually.
- **Uninstall:** run `herdr server stop` (and `herdr --session <name> server stop` for any named sessions), delete `%USERPROFILE%\.herdr\packages\standalone` and `%LOCALAPPDATA%\Programs\Herdr`, and remove the entry from user `PATH` (optionally delete `%APPDATA%\herdr` and `%LOCALAPPDATA%\herdr` to wipe config and state).

### 2. portable (dual-purpose archive, no install, no `PATH` changes)

Portable and installed copies use the same [Windows ZIP](#hmux-downloads), `herdr-v0.10.11-windows-x86_64.zip`. The ZIP includes a statically linked CRT, so you do not need a separate VC++ runtime. Verify the SHA-256 and extract the full archive to a fixed directory such as `D:\tools\herdr\`. Keep `conpty/` beside `herdr.exe`.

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

> The 0.10.11 builds ran on Windows, Linux x64 and Apple Silicon. The Intel Mac build was cross-compiled on an M2 and has not run on Intel hardware. The Windows executable is unsigned. The macOS archives come without proof of Developer ID signing or notarization. See the [verification notes](HMUX-BUILD-RELEASE.zh-CN.md#01011-三平台发布记录).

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

> These commands install upstream herdr. For this bilingual fork, use [hmux downloads](#hmux-downloads).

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
