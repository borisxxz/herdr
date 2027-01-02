# herdr


<p align="center">
  <img src="assets/logo.png" alt="herdr" width="100" />
</p>

<p align="center">
  <a href="https://herdr.dev">herdr.dev</a> · <a href="#hmux-下载">hmux 下载</a> · <a href="https://herdr.dev/zh-cn/docs/quick-start/">上游快速开始</a> · <a href="https://herdr.dev/zh-cn/docs/">上游文档</a></p>

<p align="center">
  <a href="README.md">English</a> · 简体中文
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

## hmux 下载

**[hmux v0.10.11](https://github.com/borisxxz/herdr/releases/tag/v0.10.11)** 是 herdr 的双语分支，支持在终端与原生 GUI 之间切换。按平台选择一行，从同一站点下载安装包和同名 `.sha256` 校验文件。

| 平台 | CNB | GitHub |
| --- | --- | --- |
| Windows x64，含 ConPTY | [ZIP](https://cnb.cool/boris007/herdr/-/releases/download/v0.10.11/herdr-v0.10.11-windows-x86_64.zip) · [SHA-256](https://cnb.cool/boris007/herdr/-/releases/download/v0.10.11/herdr-v0.10.11-windows-x86_64.zip.sha256) | [ZIP](https://github.com/borisxxz/herdr/releases/download/v0.10.11/herdr-v0.10.11-windows-x86_64.zip) · [SHA-256](https://github.com/borisxxz/herdr/releases/download/v0.10.11/herdr-v0.10.11-windows-x86_64.zip.sha256) |
| Linux x64 桌面版，glibc 2.39 起 | [tar.gz](https://cnb.cool/boris007/herdr/-/releases/download/v0.10.11/herdr-v0.10.11-linux-x86_64.tar.gz) · [SHA-256](https://cnb.cool/boris007/herdr/-/releases/download/v0.10.11/herdr-v0.10.11-linux-x86_64.tar.gz.sha256) | [tar.gz](https://github.com/borisxxz/herdr/releases/download/v0.10.11/herdr-v0.10.11-linux-x86_64.tar.gz) · [SHA-256](https://github.com/borisxxz/herdr/releases/download/v0.10.11/herdr-v0.10.11-linux-x86_64.tar.gz.sha256) |
| Linux x64 静态命令行版，无 GUI | [tar.gz](https://cnb.cool/boris007/herdr/-/releases/download/v0.10.11/herdr-v0.10.11-linux-x86_64-cli-musl.tar.gz) · [SHA-256](https://cnb.cool/boris007/herdr/-/releases/download/v0.10.11/herdr-v0.10.11-linux-x86_64-cli-musl.tar.gz.sha256) | [tar.gz](https://github.com/borisxxz/herdr/releases/download/v0.10.11/herdr-v0.10.11-linux-x86_64-cli-musl.tar.gz) · [SHA-256](https://github.com/borisxxz/herdr/releases/download/v0.10.11/herdr-v0.10.11-linux-x86_64-cli-musl.tar.gz.sha256) |
| macOS 13 起，Apple Silicon | [tar.gz](https://cnb.cool/boris007/herdr/-/releases/download/v0.10.11/herdr-v0.10.11-macos-aarch64.tar.gz) · [SHA-256](https://cnb.cool/boris007/herdr/-/releases/download/v0.10.11/herdr-v0.10.11-macos-aarch64.tar.gz.sha256) | [tar.gz](https://github.com/borisxxz/herdr/releases/download/v0.10.11/herdr-v0.10.11-macos-aarch64.tar.gz) · [SHA-256](https://github.com/borisxxz/herdr/releases/download/v0.10.11/herdr-v0.10.11-macos-aarch64.tar.gz.sha256) |
| macOS 13 起，Intel | [tar.gz](https://cnb.cool/boris007/herdr/-/releases/download/v0.10.11/herdr-v0.10.11-macos-x86_64.tar.gz) · [SHA-256](https://cnb.cool/boris007/herdr/-/releases/download/v0.10.11/herdr-v0.10.11-macos-x86_64.tar.gz.sha256) | [tar.gz](https://github.com/borisxxz/herdr/releases/download/v0.10.11/herdr-v0.10.11-macos-x86_64.tar.gz) · [SHA-256](https://github.com/borisxxz/herdr/releases/download/v0.10.11/herdr-v0.10.11-macos-x86_64.tar.gz.sha256) |

**使用 0.10.7 或 Windows 0.10.10 的用户需[手动升级一次](HMUX-USAGE.zh-CN.md#42-升级方式)。** 为兼容旧版，两站默认发行版和[旧版清单入口](latest.json)仍保留 `0.10.7`，所以旧客户端可能提示已是最新。

- Windows 安装版可重新运行下方安装脚本。便携版请先保存工作、停止服务，再手动替换程序和配套文件，保留 `herdr.portable`、`data/` 和自定义启动脚本。
- Linux 和 macOS 直接安装版请[校验并替换原程序](HMUX-USAGE.zh-CN.md#23-linux--macos-预编译包安装)。通过包管理器安装的用户请用原工具升级。
- 从 0.10.11 起，直接安装版启用检查后会按平台和安装包类型提示更新。运行 `herdr update` 才会安装。

首次启动时可选择简体中文或 English，之后可在设置中切换。仅在配置中尚未选择语言时，`HERDR_LANGUAGE`（`en` 或 `zh`）才会生效。

[使用指南](HMUX-USAGE.zh-CN.md) · [构建与发布指南](HMUX-BUILD-RELEASE.zh-CN.md) · [0.10.11 验收范围](HMUX-BUILD-RELEASE.zh-CN.md#01011-三平台发布记录)

## 本分支用法（Windows 安装版 / 便携版 / GUI）

### 1. 安装版（写入 `PATH`，支持版本目录管理）

从 [CNB](https://cnb.cool/boris007/herdr/-/git/raw/hmux/distribution/install.ps1) 或 [GitHub](https://raw.githubusercontent.com/borisxxz/herdr/hmux/distribution/install.ps1) 下载本分支的 [安装脚本](distribution/install.ps1)，保存为 `install.ps1`。在该目录打开 PowerShell。若已下载源码，可在仓库根目录把命令中的 `.\install.ps1` 换成 `.\distribution\install.ps1`。

**在线安装或升级**时，脚本优先读取 CNB 清单，下载失败会尝试 GitHub。目前 `windows-x86_64` 对应 0.10.11。

```powershell
powershell.exe -NoProfile -ExecutionPolicy Bypass -File .\install.ps1 -Channel stable
```

**离线安装 0.10.11** 时，将上表中的 Windows ZIP 与脚本放在同一目录。下列命令用[清单](latest.json)中记录的 SHA-256 核对原包。

```powershell
$pkg = '.\herdr-v0.10.11-windows-x86_64.zip'
$sha = '4bed33d5287fb3e1e09c8a40b6d79bfddb487449c57c3b78576b6c171531cb73'
if ((Get-FileHash -LiteralPath $pkg -Algorithm SHA256 -ErrorAction Stop).Hash -ne $sha) {
    throw 'Windows ZIP 校验失败'
}
powershell.exe -NoProfile -ExecutionPolicy Bypass -File .\install.ps1 `
  -Channel stable `
  -LocalPackagePath $pkg `
  -LocalPackageFormat zip `
  -LocalPackageIdentity '0.10.11' `
  -LocalPackageSha256 $sha
```

安装后请重开终端，运行 `herdr --version` 确认版本。

- **实际安装位置：**
  - 版本目录：`%USERPROFILE%\.herdr\packages\standalone\releases\<版本>-x86_64-pc-windows-msvc\`（默认保留最近 `3` 个版本，可用 `-Retain` 调整；根目录可用 `HERDR_HOME` 覆盖）。
  - 目录联接（junction）：`%USERPROFILE%\.herdr\packages\standalone\current` 与 `%LOCALAPPDATA%\Programs\Herdr\bin`（后者可用 `-InstallDir` 或 `HERDR_INSTALL_DIR` 覆盖）。
  - 用户 `PATH`：脚本会自动将当前激活的版本目录前置写入用户 `PATH`；重开终端即可直接运行 `herdr`。
- **桌面 / 开始菜单 GUI 快捷方式：**将目标指向 `%LOCALAPPDATA%\Programs\Herdr\bin\herdr.exe --gui`。无父终端启动时，`herdr.exe` 独占控制台并会自动隐藏空黑框（退出或切回 TUI 时恢复）；在 Windows Terminal / PowerShell / cmd 中启动时不会隐藏父终端。
- 安装版升至 0.10.11 后，可用 `herdr update`。便携版请按下节手动升级。
- **卸载：**先执行 `herdr server stop`（如有命名会话，一并执行 `herdr --session <名称> server stop`），再删除 `%USERPROFILE%\.herdr\packages\standalone` 与 `%LOCALAPPDATA%\Programs\Herdr`，并从用户 `PATH` 移除对应条目（如需一并清空配置和状态，再删 `%APPDATA%\herdr` 与 `%LOCALAPPDATA%\herdr`）。

### 2. 便携版（一包两用、免安装、不修改 `PATH`）

便携版与安装版共用[上表](#hmux-下载)的 `herdr-v0.10.11-windows-x86_64.zip`。程序使用静态 CRT，无需另装 VC++ 运行库。核对 SHA-256 后，完整解压到固定目录（如 `D:\tools\herdr\`），保留 `herdr.exe` 同级的 `conpty/`。

> **重要提醒：项目代码完全不需要放进便携目录！**  
> `herdr.exe` 判定便携模式看的是 **`herdr.exe` 自身所在目录**，而不是你的项目目录。程序只放一处，你的代码项目继续留在磁盘上原本的任意位置（如 `E:\code\app1`、`D:\work\app2`）。

**第一步：激活真便携隔离（一次性）**

直接运行裸 `herdr.exe` 时，默认仍读写系统用户目录（`%APPDATA%\herdr\` 与 `%LOCALAPPDATA%\herdr\`）。如需**完全自包含**（把配置、会话、socket、日志与状态全部锁在 `herdr.exe` 同级 `.\data\`，且自动禁用 `herdr update` 污染系统目录与 `PATH`），任选以下一种方式即可：

- **推荐方式（`v0.10.0+`）：**在 `herdr.exe` 同级新建一个名为 `herdr.portable` 的空文件即可（无需包装脚本，双击或快捷方式直接生效）：

```powershell
# 假设解压在 D:\tools\herdr\
New-Item -ItemType File -Path D:\tools\herdr\herdr.portable -Force | Out-Null
```

**第二步：在任意项目目录日常使用（3 种方式任选）**

- **方式 A（推荐，GUI 快捷方式）**：给 `D:\tools\herdr\herdr.exe --gui` 创建桌面快捷方式双击启动；进入界面后通过左侧边栏 **新建工作区**，指向磁盘上任意项目目录（一个便携程序同时管理全部项目，配置与会话全部留在 `D:\tools\herdr\data\`）。
- **方式 B（在任意项目目录的终端里直接唤起）**：先切到项目目录，再用完整路径启动便携版：

```powershell
cd E:\code\my-project
D:\tools\herdr\herdr.exe          # 启动 TUI（工作目录为 E:\code\my-project，数据仍写入 D:\tools\herdr\data\）
D:\tools\herdr\herdr.exe --gui    # 启动原生 GUI
```

- **方式 C（可选，PowerShell 别名，不改系统 `PATH`）**：在 PowerShell 中执行 `Set-Alias herdr D:\tools\herdr\herdr.exe`（可写入 PowerShell `$PROFILE`），之后在任意项目目录直接敲 `herdr` 或 `herdr --gui` 即可唤起便携版。

- **备用环境变量方式（优先级高于 `herdr.portable`，也适用于早期版本）：**在 `herdr.exe` 同级新建 `herdr-portable.cmd`（显式设置 `HERDR_PORTABLE=1`，同时 `herdr.exe` 也会自动识别位于自身目录下的 `XDG_CONFIG_HOME` / `XDG_STATE_HOME` 以开启便携更新保护）：

```bat
@echo off
setlocal
set "ROOT=%~dp0data"
set "HERDR_PORTABLE=1"
set "XDG_CONFIG_HOME=%ROOT%\config"
set "XDG_STATE_HOME=%ROOT%\state"
"%~dp0herdr.exe" %*
```

- 两种方式共用相同的 `.\data\config\herdr\` 与 `.\data\state\herdr\` 目录结构，可无缝切换，且都会禁用 `herdr update` 自动写入用户目录与 `PATH`。手动替换便携目录中的新版程序前，请先保存窗格中的工作，并**按启动时的同一种方式或环境**停止默认及命名后台服务（仅分离会话仍会占用 `herdr.exe`）：
  - 使用 `herdr.portable` 标记方式：执行 `.\herdr.exe server stop` 与 `.\herdr.exe --session <名称> server stop`；
  - 使用 `herdr-portable.cmd` 或 XDG 环境变量方式：执行 `.\herdr-portable.cmd server stop` 与 `.\herdr-portable.cmd --session <名称> server stop`（或在保持相同 `XDG_CONFIG_HOME` / `XDG_STATE_HOME` 的终端中执行 `.\herdr.exe`），不要在未设置这些变量的终端里直接运行裸 `.\herdr.exe`；
  - 停止全部后台服务后再解压覆盖并保留 `herdr.portable` 与 `data/`。若同时使用托管 worktree，请在 `.\data\config\herdr\config.toml` 中设置 `[worktrees] directory`。
- PowerShell 临时便携启动等价写法：

```powershell
$env:HERDR_PORTABLE = "1"
$env:XDG_CONFIG_HOME = "$PWD\data\config"
$env:XDG_STATE_HOME = "$PWD\data\state"
.\herdr.exe
```

### 3. 日常用法：TUI、GUI 与进程内切换

以下 `herdr` 命令在安装版中直接执行，便携版中替换为 `.\herdr.exe` 或 `.\herdr-portable.cmd`：

- **启动模式与多会话：**
  - `herdr`：默认启动 TUI（或跟随配置 `ui.mode`）。
  - `herdr --gui` / `herdr --tui`：显式指定本次启动模式（优先级高于 `ui.mode`）。
  - `herdr --session <名称>`：使用独立命名会话（配置目录下 `sessions\<名称>\`）。
- **进程内往返切换（后台 `herdr server` 常驻，不中断窗格与编程助手）：**
  - **全局菜单**（含窄屏/移动端菜单）：点击 **切换到图形界面** / **切换到终端界面**。
  - **快捷键**：默认先按 `Ctrl+B`，再按 `Shift+U`（`keys.switch_display_mode`）。
- **GUI 窗口常用快捷键与体验：**
  - 粘贴文本：`Ctrl+Shift+V` 或 `Shift+Insert`（macOS 另支持 `Cmd+V`）；从文件管理器拖入文件可自动粘贴路径（远程会话支持图片粘贴与图片拖拽桥接）。
  - 临时缩放字号：`Ctrl+=` 放大、`Ctrl+-` 缩小、`Ctrl+0` 重置（macOS 使用 `Cmd`）。
  - 复制模式与中文输入法：复制模式下按 `/` 或 `?` 搜索时，中文 IME 预编辑串与候选框会自动锚定到搜索栏插入点。
  - 热重载配置：`Ctrl+B` 后按 `Shift+R`（或外部执行 `herdr server reload-config`），`[ui.gui]` 的字体、字号与行高会立即生效；窗口位置与尺寸会自动保存到状态目录的 `gui-window.json` 并在下次启动时安全恢复。
- **分离与退出服务：**
  - 关闭 GUI 窗口（点 `X`）或按 `Ctrl+B` 再按 `q` **只会分离客户端**，后台服务继续运行；再次执行 `herdr` 或 `herdr --gui` 即可重连。
  - 真正停止后台服务：执行 `herdr server stop`（命名会话用 `herdr --session <名称> server stop`），或在全局菜单点击 **退出服务** 并在红色确认框回车确认。命令行交互式确认提问支持 `y`/`yes`/`n`/`no`；中文模式下还支持 `是`/`否`。
- **常用命令行维护：**
  - `herdr status server [--json]`：查看后台服务运行状态。
  - `herdr server reload-config`：热重载 `config.toml`（无需重启后台服务）。
  - `herdr update` / `herdr channel set stable`：更新安装版或切换稳定更新通道（配置文件修改前会自动做完整 TOML 语义校验，不破坏原有注释、引号表头、点分键或内联表）。
  - `herdr config reset-keys`：重置自定义快捷键配置并自动生成备份文件。
  - `herdr --remote <SSH主机>`：连接远端机器（始终以 TUI 模式接入，即使本地配置了 `ui.mode = "gui"` 也不受影响；远端自动部署支持 CNB → GitHub 镜像回退）。
- **无图形环境与限制：**
  - 通过 SSH、无头会话或设置 `HERDR_DISABLE_GUI=1` 时，`herdr --gui`（及 `ui.mode = "gui"`）会在创建目录或拉起服务前直接报错退出（退出码 `1`）。
  - TUI → GUI 检测到无图形环境时原地弹出 **无法切换界面模式** 提示并留在 TUI；若创窗失败也会自动回退到 TUI。
  - GUI → TUI 在未附着交互式终端（无 TTY）时原地弹出提示并留在 GUI。
  - `--gui --tui` 同时传入及 `--remote <主机> --gui` 暂不支持（退出码 `2`）；仅配置 `ui.mode = "gui"` 不会影响普通的 `herdr --remote <主机>`。

### 4. 配置、数据目录与常用环境变量

执行 `herdr --default-config` 可打印完整默认配置注释（中文模式下输出简体中文注释，英文模式输出英文注释）。常用示例：

```toml
language = "zh" # "zh" 或 "en"

[ui]
mode = "tui"    # 默认启动模式："tui" 或 "gui"；--gui / --tui 参数优先

[ui.gui]
font_family = ""      # 留空使用内置等宽字体回退列表
font_size = 14.0      # 逻辑字号（8.0–48.0），支持热重载
line_height = 1.25    # 行高倍率（1.0–2.0），支持热重载
window_width = 1280   # 初始窗口逻辑宽度
window_height = 800   # 初始窗口逻辑高度

[keys]
switch_display_mode = "prefix+shift+u" # 设为空字符串 "" 可禁用
```

- **默认数据目录（release 构建；debug 构建目录名为 `herdr-dev`）：**
  - 配置、会话、socket 与日志（`herdr.log`、`herdr-client.log`、`herdr-server.log`）：Windows 为 `%APPDATA%\herdr\`，Linux/macOS 为 `~/.config/herdr/`。
  - 状态与缓存（界面偏好、远端机器目录、插件状态、编程助手检测缓存）：Windows 为 `%LOCALAPPDATA%\herdr\`，Linux/macOS 为 `~/.local/state/herdr/`。
- **常用环境变量：**
  - `HERDR_LANGUAGE`：`en` 或 `zh`（仅配置文件未设置 `language` 时生效）。
  - `HERDR_CONFIG_PATH`：覆盖 `config.toml` 单文件路径。
  - `HERDR_PORTABLE=1`：显式启用 Windows 便携自更新保护（禁止 `herdr update` 写入用户安装目录与 `PATH`；存在 `herdr.portable` 或 `XDG_*` 指向程序目录内部时也会自动启用）。
  - `XDG_CONFIG_HOME` / `XDG_STATE_HOME`：覆盖配置/会话/日志根目录与状态缓存根目录（便携隔离）。
  - `HERDR_SESSION`：指定默认会话名（等价于 `--session`）。
  - `HERDR_DISABLE_GUI=1`：强制禁用 GUI 模式（用于无头或测试）。
  - `HERDR_HOME` / `HERDR_INSTALL_DIR`：自定义 `install.ps1` 安装根目录与 `bin` 联接目录。

### 5. 从源码构建

除 Rust 工具链外，构建内置的 `libghostty-vt` 需要 **Zig 0.16.0**（加入 `PATH` 或设置环境变量 `ZIG`）：

```bash
cargo build --locked --release                       # 默认启用 GUI（含 TUI ⇄ GUI 切换）
cargo build --locked --release --no-default-features # 纯 CLI 构建（不编译 GUI 依赖）
```

Windows 打包自带微软 ConPTY 运行组件的完整压缩包可使用仓库内置脚本 `scripts/package_windows_conpty.py`（`stage` + `archive`）。

> 0.10.11 已在 Windows、Linux x64 和 Apple Silicon 上运行。Intel Mac 包在 M2 上交叉构建，未在 Intel 真机运行。Windows 主程序未签名，Mac 包未提供开发者签名或公证证明。详见[验收范围](HMUX-BUILD-RELEASE.zh-CN.md#01011-三平台发布记录)。

---

https://github.com/user-attachments/assets/043ec09f-4bdd-41d5-aee0-8fda6b83e267

**智能体复用器，住在你的终端里。**

- **每个智能体一目了然**——`blocked`、`working`、`done`。真实的终端视图，而不是包装过的转述。
- **分离后工作继续运行**——关闭客户端或 SSH 断线后，后台服务器仍会保持终端运行。服务器或机器重启后，Herdr 会恢复已保存的布局，并可恢复受支持的智能体会话；原有进程不会保留。[会话状态 →](https://herdr.dev/zh-cn/docs/session-state/)
- **多台机器，一个窗口**——将本地工作和已保存的 SSH 机器放在一起，使用汇总的智能体列表，各连接独立重连。[远程机器 →](https://herdr.dev/zh-cn/docs/connecting-machines/)
- **智能体也能使用 herdr**——纯 socket api：智能体可以创建窗格、读取输出、互相等待。[智能体技能 →](https://herdr.dev/zh-cn/docs/agent-skill/) 在开发智能体？[为你的智能体添加 herdr 支持 →](https://herdr.dev/zh-cn/docs/add-herdr-support/)
- **键盘和鼠标都是一等公民**——tmux 风格的前缀键，*以及*点击、拖动、分割。按当下的场景选择，而不是被工具锁死。
- **插件**——扩展窗格和工作流。[浏览插件市场 →](https://herdr.dev/plugins/)
- **单个 rust 二进制，没有 electron**——运行在你已经在用的任何终端里。

---

## 安装

> 本节命令安装上游 herdr。如需本仓库的双语版，请使用 [hmux 下载](#hmux-下载)。

```bash
curl -fsSL https://herdr.dev/install.sh | sh
```

或者 `brew install herdr` · `mise use -g herdr` · Windows：`powershell -ExecutionPolicy Bypass -c "irm https://herdr.dev/install.ps1 | iex"` · [受端点保护的 Windows](https://herdr.dev/zh-cn/docs/windows-beta/) · [二进制文件](https://github.com/herdrdev/herdr/releases)

然后在工作所在的目录启动它：

```bash
herdr
```

运行你的智能体、分割窗格，然后安心离开。`ctrl+b q` 分离，`herdr` 重新连接。[快速开始 →](https://herdr.dev/zh-cn/docs/quick-start/)

## 文档

所有文档都在 [herdr.dev/docs](https://herdr.dev/zh-cn/docs/)：[快速开始](https://herdr.dev/zh-cn/docs/quick-start/) · [核心概念](https://herdr.dev/zh-cn/docs/concepts/) · [受支持的智能体](https://herdr.dev/zh-cn/docs/agents/) · [键盘](https://herdr.dev/zh-cn/docs/keyboard/) · [配置](https://herdr.dev/zh-cn/docs/configuration/) · [会话状态](https://herdr.dev/zh-cn/docs/session-state/) · [连接机器](https://herdr.dev/zh-cn/docs/connecting-machines/) · [远程访问](https://herdr.dev/zh-cn/docs/persistence-remote/) · [集成](https://herdr.dev/zh-cn/docs/integrations/) · [为智能体添加 herdr 支持](https://herdr.dev/zh-cn/docs/add-herdr-support/) · [插件](https://herdr.dev/zh-cn/docs/plugins/) · [socket api](https://herdr.dev/zh-cn/docs/socket-api/)

## 致谢

<a href="https://terminaltrove.com/"><img src="assets/sponsors/terminal-trove.png" alt="Terminal Trove" width="200" /></a>

[Terminal Trove](https://terminaltrove.com/) 以及 [SPONSORS.md](./SPONSORS.md) 中列出的每一位支持者——谢谢 🐑

企业/合作：hey@herdr.dev

## 智能体须知

如果你是协助本仓库的 AI 智能体：在改动代码前阅读 [`AGENTS.md`](./AGENTS.md)，在创建 issue 或 PR 前阅读 [`CONTRIBUTING.md`](./CONTRIBUTING.md)。

## 开发

```bash
git clone https://github.com/herdrdev/herdr
cd herdr
cargo build --release

just test        # 单元测试
just check       # 格式检查、测试和维护性检查
```

## 许可证

herdr 基于 [Apache License 2.0](LICENSE) 许可证发布。
