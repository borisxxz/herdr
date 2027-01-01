# herdr（`hmux` 分支）完整使用说明

本分支基于上游 `herdr`，重点面向中文与 Windows 用户提供：

- **中英双语界面**（首次启动选择、设置页切换、全量 `--help` 与简体中文注释 `--default-config`、交互确认支持 `是`/`否`）
- **跨平台原生 GUI 模式**与**进程内 TUI ⇄ GUI 往返切换**（后台 `herdr server` 常驻，不中断窗格与 AI 编程助手）
- **Windows 便携模式**（`herdr.portable` 标记文件或 `XDG_*` + `HERDR_PORTABLE=1`，自包含不污染系统目录与 `PATH`）
- **CNB（国内直连）→ GitHub 自动镜像回退**（安装、更新与 Windows 远端部署共享同一 SHA-256 强校验）

---

### 当前分支与已发布安装包

`hmux` 源码已合入 [上游 master 的 fc0f99a5](https://github.com/herdrdev/herdr/commit/fc0f99a5c54e40e60270c4f91c20ebaef03bb924)。三平台默认下载和旧版更新入口仍为 `0.10.7`。[v0.10.10](https://github.com/borisxxz/herdr/releases/tag/v0.10.10) 另提供 Windows x64 手动下载包。`0.10.11` 正在验收，尚未发布。

- 终端和 GUI 共用首次启动的语言选择页。按 ↑ 或 ↓ 选择，按 Enter 确认，也可以先单击选项，再单击确认。窗口较矮时会隐藏辅助说明，给选项和确认键留出空间。
- 在导航器内按 `/` 开始输入，使用 ↑ 和 ↓ 选择目标，按 Enter 跳转。宽度不足时，搜索框会优先使用可用空间，隐藏终端计数。
- 新版支持 OSC 7501 程序状态报告，并更新了 Copilot 状态识别、慢速终端刷新和远端连接处理。命令名保持英文，可用 `herdr workspace --help` 查看当前语言的参数说明。

## 1. 部署方式选型对比

| 维度 | 安装版（`install.ps1`） | 便携版：标记文件（推荐） | 便携版：包装脚本 / XDG |
|---|---|---|---|
| **是否写入 `PATH`** | 是（重开终端直接敲 `herdr`） | 否 | 否 |
| **数据目录** | `%APPDATA%\herdr` + `%LOCALAPPDATA%\herdr` | `.\data\config\herdr` + `.\data\state\herdr` | `.\data\config\herdr` + `.\data\state\herdr` |
| **启用方式** | 运行 `install.ps1` | 在 `herdr.exe` 同级建空文件 `herdr.portable` | 通过 `herdr-portable.cmd` 或设置 `XDG_*` + `HERDR_PORTABLE=1` |
| **双击 / 桌面快捷方式** | `%LOCALAPPDATA%\Programs\Herdr\bin\herdr.exe --gui` | 直接指向 `herdr.exe --gui` 即可落盘到 `.\data\` | 需通过 `herdr-portable.cmd --gui` 启动 |
| **升级方式** | 执行 `herdr update` 自动升级（保留含当前版本在内的 3 个版本） | 保存工作 → 停服 → 解压覆盖（保留 `herdr.portable` 与 `data/`） | 保存工作 → **用同脚本停服** → 解压覆盖（保留 `data/` 与脚本） |
| **`herdr update` 行为** | 正常在线升级（CNB 优先，自动回退 GitHub） | 安全拦截并提示手动替换（不污染系统目录/PATH） | 安全拦截并提示手动替换（不污染系统目录/PATH） |

> 提示：如果直接解压运行裸 `herdr.exe`（既没有 `herdr.portable`，也未设置 `HERDR_PORTABLE=1` 或程序目录内 `XDG_*`），数据仍写入系统用户目录，且 `herdr update` 会走系统安装流程。需要严格便携隔离时，请优先使用 `herdr.portable` 标记文件。

### v0.10.9 候选版的快捷键备份

运行 `herdr config reset-keys` 时，先在配置文件同一目录保存原件。默认备份名称为 `config.toml.bak-keybind-v2-<秒级时间戳>`。同名文件已存在时保留旧文件，新备份依次添加 `-1`、`-2` 等编号。命令成功后会输出本次新备份的实际路径。备份保留原来的 BOM 和换行符。

同一秒的 128 个备份名称都已占用，或无法完整保存备份时，程序会停止重置。请核对原配置和目录权限后再试。恢复前先确认程序输出的备份路径，保留当前文件的独立副本。

### v0.10.8 的使用变化

- 在其他项目目录启动便携版时，如果启动器传入了空的 `XDG_CONFIG_HOME` 或 `XDG_STATE_HOME`，程序会像未设置这些变量一样处理，继续按便携标记定位目录。非空变量仍有优先权。
- GUI 窄窗口中的长中文组合串会随插入点调整可见区。组合附标随基字移动，候选框的定位矩形限制在可绘制区域内。
- 保存设置、切换更新通道或重置快捷键时，如果配置已损坏或发现文件在编辑期间发生变化，请先重新载入、核对并修复原文件。若文件有多个硬链接，请先改为独立文件或指向目标文件的符号链接。
- Windows 写入异常时，有可能留下 `config.toml.herdr-backup` 或 `.pending`。先停止对该配置的写入，另存当前配置及备份并检查内容。`.pending` 可能不完整，不能直接用它覆盖原文件。确认保留哪份内容后，再移走冲突的备份并重试。

---

## 2. 安装与初始化

### 2.1 Windows 安装版

在线一键安装（默认优先读 CNB `latest.json`，异常时自动回退 GitHub 镜像）：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -c "irm https://cnb.cool/boris007/herdr/-/git/raw/hmux/distribution/install.ps1 | iex"
```

离线安装本地压缩包（适合内网或预先下载的 Release 包）：

```powershell
$pkg = "D:\path\to\herdr-v0.10.7-windows-x86_64.zip"
$sha = (Get-FileHash -Algorithm SHA256 $pkg).Hash.ToLower()
powershell -NoProfile -ExecutionPolicy Bypass -File .\distribution\install.ps1 `
  -Channel stable `
  -LocalPackagePath $pkg `
  -LocalPackageFormat zip `
  -LocalPackageIdentity "0.10.7" `
  -LocalPackageSha256 $sha
```

安装完成后重开终端即可运行 `herdr`。目录结构：

- 版本目录：`%USERPROFILE%\.herdr\packages\standalone\releases\<版本>-x86_64-pc-windows-msvc\`（默认保留含当前版本在内的 3 个版本，可用 `-Retain` 调整；可用 `HERDR_HOME` 改根目录）
- 入口联接：`%USERPROFILE%\.herdr\packages\standalone\current` 与 `%LOCALAPPDATA%\Programs\Herdr\bin`（可用 `-InstallDir` 或 `HERDR_INSTALL_DIR` 覆盖）

**`hmux` 分支安装脚本的旧版清理规则**（不改变已发布的压缩包）：`-Retain` 包含当前启用的版本。即使重新启用了磁盘上日期较早的版本，`-Retain 1` 也只保留它，`-Retain 3` 还保留按目录修改时间排序的另外两个受管版本。`-Retain 0` 跳过旧版清理。

清理时只考虑带有 `herdr.exe` 且目录名和文件布局符合 Windows 安装包规则的旧版。无关目录、带 `herdr.portable` 或额外文件的目录、包含联接的目录会跳过，不占旧版名额。因此磁盘目录总数可能超过指定值。请将个人数据另行存放。

同名版本修复使用独立的 `.staging.*` 暂存目录。安装器只尝试清理本次失败的暂存目录，以及本次安装通过命令检查后对应的 `.backup.*` 备份。以前中断留下的目录会保留。遇到额外文件或内部联接时，安装器会保留整个目录并提示位置。此时原来的自定义文件可能位于备份中，请先检查并另存所需文件。版本根目录或 `releases` 本身是联接时不执行替换。

维护者可在仓库根目录运行 `powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\windows_install_retention_test.ps1`。测试使用独立临时目录，拦截旧版删除命令，并在合成目录上验证暂存与备份清理、保留名额和额外文件保护，不写注册表和用户 PATH。

### 2.2 Windows 便携版（一包两用，项目代码无需放进便携目录）

Windows 安装版与便携版**共用同一份** `herdr-v0.10.7-windows-x86_64.zip`（静态 CRT，免 VC++ 运行库）。从 [CNB Releases](https://cnb.cool/boris007/herdr/-/releases) 或 [GitHub Releases](https://github.com/borisxxz/herdr/releases) 下载后完整解压到任意固定目录（例如 `D:\tools\herdr\`，**务必保留同级 `conpty/` 目录**）。

> **重要**：`herdr.portable` 判定依据是 **`herdr.exe` 自身所在路径**，而非当前项目目录。你的代码项目完全不需要放进便携目录，留在各自原本的位置即可。

**方式 A（推荐）：`herdr.portable` 标记文件**

1. **一次性激活便携隔离**：在 `herdr.exe` 同级新建空文件 `herdr.portable`：

```powershell
New-Item -ItemType File -Path D:\tools\herdr\herdr.portable -Force | Out-Null
```

2. **在任意项目目录日常使用（3 种方式任选）**：
   - **桌面 GUI 快捷方式（推荐）**：目标填 `D:\tools\herdr\herdr.exe --gui`，打开后用左侧边栏 **新建工作区** 指向磁盘上任意项目目录（`E:\code\app1`、`D:\work\app2` 等），所有配置与会话数据自动落在 `D:\tools\herdr\data\`。
   - **在任意项目终端直接唤起**：先 `cd E:\code\my-project`，再运行 `D:\tools\herdr\herdr.exe`（或加 `--gui`）；窗格会打开在 `E:\code\my-project`，便携数据仍自动写回 `D:\tools\herdr\data\`。
   - **PowerShell 别名（可选，不改系统 `PATH`）**：执行 `Set-Alias herdr D:\tools\herdr\herdr.exe`（可加入 `$PROFILE`），之后在任意目录直接敲 `herdr` 即可。

**方式 B：包装脚本 `herdr-portable.cmd`（XDG 环境变量优先级高于 `herdr.portable`）**

```bat
@echo off
setlocal
set "ROOT=%~dp0data"
set "HERDR_PORTABLE=1"
set "XDG_CONFIG_HOME=%ROOT%\config"
set "XDG_STATE_HOME=%ROOT%\state"
"%~dp0herdr.exe" %*
```

或 PowerShell 当前窗口临时启动：

```powershell
$env:HERDR_PORTABLE = "1"
$env:XDG_CONFIG_HOME = "$PWD\data\config"
$env:XDG_STATE_HOME = "$PWD\data\state"
.\herdr.exe
```

### 2.3 Linux / macOS 预编译包安装

从 [CNB Releases](https://cnb.cool/boris007/herdr/-/releases) 或 [GitHub Releases](https://github.com/borisxxz/herdr/releases) 下载对应平台 `.tar.gz` 与 `.sha256`（两仓逐字节一致）：

- Linux GUI + TUI（glibc）：`herdr-v0.10.7-linux-x86_64.tar.gz`
- Linux 纯终端 CLI-only（静态 musl）：`herdr-v0.10.7-linux-x86_64-cli-musl.tar.gz`
- macOS Apple Silicon（GUI + TUI）：`herdr-v0.10.7-macos-aarch64.tar.gz`
- macOS Intel（GUI + TUI）：`herdr-v0.10.7-macos-x86_64.tar.gz`

校验并解压至 `PATH` 目录即可运行：

```bash
sha256sum -c herdr-v0.10.7-linux-x86_64.tar.gz.sha256   # macOS 可用 shasum -a 256 -c
tar -xzf herdr-v0.10.7-linux-x86_64.tar.gz
install -m 0755 ./herdr ~/.local/bin/herdr
herdr --version
```

> 开发者如需自行编译、跑三平台 CI 或同步发布双仓，请参阅 [HMUX-BUILD-RELEASE.zh-CN.md](HMUX-BUILD-RELEASE.zh-CN.md)。

### 2.4 首次启动与语言设置

- 首次运行会弹出语言选择（`简体中文` / `English`），确认后写入 `config.toml` 的顶层 `language`。
- 后续可在应用内设置页的 **语言** 分区切换，或在 `config.toml` 中设置 `language = "zh"` / `language = "en"`。
- `HERDR_LANGUAGE=zh` 或 `HERDR_LANGUAGE=en` 仅在配置文件尚未写入 `language` 时生效。

---

## 3. 日常使用：TUI、GUI 与进程内切换

> 以下示例以安装版命令 `herdr` 为例；便携版请对应替换为 `.\herdr.exe`（标记方式）或 `.\herdr-portable.cmd`（脚本方式）。

### 3.1 启动与多会话

```powershell
herdr                           # 默认启动 TUI（或跟随 config.toml 中 ui.mode）
herdr --gui                     # 强制以原生 GUI 窗口启动
herdr --tui                     # 强制以终端 TUI 启动
herdr --session work            # 启动/连接到独立命名会话 "work"
herdr --session work --gui      # 以 GUI 方式连接命名会话 "work"
```

- **Windows 桌面 / 开始菜单 GUI 快捷方式**：目标填 `%LOCALAPPDATA%\Programs\Herdr\bin\herdr.exe --gui`（便携标记版填 `...\herdr.exe --gui`）。双击无父终端启动时，`herdr.exe` 会自动隐藏独占空黑框，退出或切回 TUI 时自动恢复；从 Windows Terminal / PowerShell / cmd 启动时不会隐藏父终端。

### 3.2 进程内 TUI ⇄ GUI 无缝切换

切换过程**复用同一个后台 `herdr server`**，不会关闭任何窗格或正在运行的 AI 编程助手：

- **全局菜单**（含窄屏/移动端菜单）：点击 **切换到图形界面** / **切换到终端界面**。
- **快捷键**：默认先按 `Ctrl+B`，再按 `Shift+U`（可通过 `[keys] switch_display_mode` 修改，设为 `""` 可禁用）。

安全回退策略：

- 无图形环境（SSH、无头会话或 `HERDR_DISABLE_GUI=1`）下直接执行 `herdr --gui` 或配置 `ui.mode = "gui"`，会在创建目录与拉起服务前以退出码 `1` 报错退出。
- 在 TUI 中触发切 GUI 但无图形环境或创窗失败时，自动留在/回退到 TUI 并弹出 **无法切换界面模式** 通知。
- 在 GUI 中触发切 TUI 但未附着交互式 TTY 时，自动留在 GUI 并弹出同一提示。
- `--gui --tui` 同时传入或 `--remote <主机> --gui` 会以退出码 `2` 拒绝。

### 3.3 GUI 窗口快捷键与桌面交互

| 操作 | Windows / Linux | macOS | 说明 |
|---|---|---|---|
| 切换 TUI / GUI | `Ctrl+B` → `Shift+U` | `Ctrl+B` → `Shift+U` | 可在 `[keys] switch_display_mode` 自定义 |
| 分离客户端（不关服务） | `Ctrl+B` → `q` 或点窗口 `X` | `Ctrl+B` → `q` 或点窗口 `X` | 后台服务继续运行，重新执行 `herdr` 即可重连 |
| 粘贴文本 | `Ctrl+Shift+V` / `Shift+Insert` | `Cmd+V` / `Ctrl+Shift+V` | 远程会话无纯文本时会桥接剪贴板图片 |
| 拖拽文件 / 图片 | 从资源管理器拖入窗口 | 从 Finder 拖入窗口 | 自动粘贴路径（含空格自动加引号）；远程会话支持图片拖拽桥接 |
| 临时缩放字号 | `Ctrl+=` / `Ctrl+-` / `Ctrl+0` | `Cmd+=` / `Cmd+-` / `Cmd+0` | 放大 / 缩小 / 重置，同步触发窗格重排 |
| 热重载配置 | `Ctrl+B` → `Shift+R` | `Ctrl+B` → `Shift+R` | 立即应用 `[ui.gui]` 字体、字号与行高变更 |
| 链接悬停点击 | 按住 `Ctrl` 悬停 OSC 8 链接 | 按住 `Ctrl` 悬停 OSC 8 链接 | 即时切换手型光标并高亮链接 |
| 复制模式搜索中文 IME | 复制模式下按 `/` 或 `?` | 复制模式下按 `/` 或 `?` | IME 组合串与候选框自动锚定至搜索栏插入点 |

- 窗口位置与尺寸会在关闭或切换时保存到状态目录的 `gui-window.json`，下次启动前按当前可用显示器边界校验后恢复（忽略最小化/最大化状态）。
- 窗口失焦时若终端触发响铃（`BEL`），会自动触发系统任务栏提醒。

---

## 4. 后台服务生命周期与升级操作

### 4.1 分离 vs 真正停止服务

- **分离（Detach）**：关窗口或按 `Ctrl+B` → `q` 仅断开前端界面，后台 `herdr server` 继续保持终端与智能体运行。
- **彻底停止服务**：
  - 在界面内：打开全局菜单 → **退出服务** → 红色确认弹窗回车确认。
  - 在命令行：按启动方式执行对应停服命令：

| 启动方式 | 停止默认服务 | 停止命名服务（如 `work`） |
|---|---|---|
| 安装版 | `herdr server stop` | `herdr --session work server stop` |
| 便携版（`herdr.portable` 标记） | `.\herdr.exe server stop` | `.\herdr.exe --session work server stop` |
| 便携版（`herdr-portable.cmd`） | `.\herdr-portable.cmd server stop` | `.\herdr-portable.cmd --session work server stop` |
| 便携版（PowerShell `XDG_*`） | 在**相同 `XDG_*` 环境**执行 `.\herdr.exe server stop` | 在**相同 `XDG_*` 环境**执行 `.\herdr.exe --session work server stop` |

> **关键注意事项**：`herdr-portable.cmd` 使用 `setlocal` 设置 `XDG_*`，脚本退出后在普通 PowerShell 中直接运行裸 `.\herdr.exe server stop` 会去查找 `%APPDATA%\herdr\`，无法停止脚本启动的便携服务。务必使用同一种启动方式或环境停服。

### 4.2 升级方式

**首次升级到分平台更新版本。** 等 `0.10.11` 正式发布后，旧客户端需要手动升级一次。Windows 安装版可在分平台清单启用后重新运行[最新版安装脚本](#21-windows-安装版)。Linux 和 macOS 按[预编译包安装步骤](#23-linux--macos-预编译包安装)下载对应架构和版本，核对校验文件再解压。Linux 静态命令行版请选带 `cli-musl` 的文件。使用系统包管理器的用户继续通过原工具升级。

**后续升级。** 从 `0.10.11` 起，开启更新检查的直接安装版会提示本机可用的新版本，执行 `herdr update` 才会安装。默认优先访问 CNB，下载失败时尝试 GitHub 镜像，安装前核对 SHA-256 和版本。其他平台先发布时，本机可以保持当前版本。升级前先保存工作，按提示处理运行中的服务，随后重新打开终端并用 `herdr --version` 确认。

- **便携版**（Windows 覆盖 `herdr.exe` 前必须释放进程锁）：
  1. 先保存各窗格内未保存的工作。
  2. 按上表停止由此目录启动的**默认服务及全部命名服务**（可通过 `status server --json` 核验）。
  3. 下载新版 `herdr-vX.Y.Z-windows-x86_64.zip` 解压覆盖当前目录，**保留 `herdr.portable`、`data/` 与自定义启动脚本**。
  4. 重新运行 `herdr`。

### 4.3 远程连接（`herdr --remote`）

```powershell
herdr --remote user@host
```

- 即使本地配置了 `ui.mode = "gui"`，远程连接子进程也始终强制使用 `--tui` 客户端，不会误弹 GUI 或在无头环境下异常退出。
- 为新 Windows 远端自动部署时，清单拉取与解析会先尝试 CNB，若网络失败或返回非 JSON 错误页会自动回退至 GitHub 镜像；`latest.json` 同时保留历史版本条目以便不同版本客户端匹配对应远端包。

---

## 5. 配置项与环境变量速查

执行 `herdr --default-config` 可打印完整默认配置模板（中文模式输出简体中文注释，英文模式输出英文注释）。常用配置片段：

```toml
language = "zh" # "zh" 或 "en"

[ui]
mode = "tui"    # 默认启动模式："tui" 或 "gui"；命令行 --gui / --tui 优先

[ui.gui]
font_family = ""      # 留空使用内置等宽字体回退列表
font_size = 14.0      # 逻辑字号（8.0–48.0），支持热重载
line_height = 1.25    # 行高倍率（1.0–2.0），支持热重载
window_width = 1280   # 初始窗口逻辑宽度
window_height = 800   # 初始窗口逻辑高度

[keys]
switch_display_mode = "prefix+shift+u" # 置空 "" 可禁用快捷键

[update]
channel = "stable" # 本仓库当前仅发布 stable 稳定通道
```

常用配置维护命令：

- `herdr server reload-config`：热重载配置文件，不重启后台服务。
- `herdr channel set stable`：切换更新通道（写入前会自动进行完整 TOML 解析与语义一致性校验，保留原有注释、UTF-8 BOM 归一化处理，并兼容引号表头、多行字符串、点分键及内联表）。
- `herdr config reset-keys`：自动备份原 `config.toml` 并移除全部 `[keys]` 配置恢复默认按键。

常用环境变量一览：

| 变量 | 取值示例 | 作用 |
|---|---|---|
| `HERDR_LANGUAGE` | `zh` / `en` | 配置文件未设置 `language` 时的界面语言 |
| `HERDR_CONFIG_PATH` | `D:\cfg\herdr.toml` | 指定单个配置文件路径 |
| `HERDR_PORTABLE` | `1` / `true` | 显式开启 Windows 便携自更新保护 |
| `XDG_CONFIG_HOME` | `.\data\config` | 覆盖配置/会话/socket/日志根目录（优先级高于 `herdr.portable`） |
| `XDG_STATE_HOME` | `.\data\state` | 覆盖状态/缓存/`gui-window.json` 根目录（优先级高于 `herdr.portable`） |
| `HERDR_SESSION` | `work` | 默认命名会话（等价于 `--session`） |
| `HERDR_DISABLE_GUI` | `1` | 强制禁用 GUI 模式（无头/自动化测试） |
| `HERDR_HOME` | `D:\herdr-home` | 覆盖 `install.ps1` 安装根目录（默认 `%USERPROFILE%\.herdr`） |
| `HERDR_INSTALL_DIR` | `D:\bin\herdr` | 覆盖 `install.ps1` 的 `bin` 联接目录（默认 `%LOCALAPPDATA%\Programs\Herdr\bin`） |

---

## 6. 常见排障 FAQ

1. **覆盖解压便携版时 Windows 提示 `herdr.exe` 被占用、拒绝访问**
   - 原因：仍有默认或命名后台 `herdr server` 在运行（关闭窗口只是 `detach`，不会停服）。
   - 解决：按第 4.1 节表格，用与启动时**完全相同的便携方式/环境**执行 `server stop`（以及每个命名会话的 `--session <名称> server stop`），等待进程退出后再覆盖。
2. **便携版执行 `herdr update` 报错退出**
   - 原因：检测到 `herdr.portable`、`HERDR_PORTABLE=1` 或位于程序目录内的 `XDG_*`，为防止自更新器写入 `%USERPROFILE%` 与用户 `PATH` 而主动拦截。
   - 解决：按提示保存工作、停服后下载新版压缩包覆盖解压，保留 `herdr.portable` 与 `data/`。
3. **执行 `herdr --gui` 直接以退出码 `1` 退出**
   - 原因：当前处于 SSH 会话、无交互式桌面（如 Session 0 / 无 `DISPLAY` 与 `WAYLAND_DISPLAY`）或设置了 `HERDR_DISABLE_GUI=1`。
   - 解决：在本地桌面会话运行，或改用 `herdr --tui`；检查环境变量中是否残留 `HERDR_DISABLE_GUI=1` 或 `SSH_CONNECTION`。
4. **修改 `config.toml` 后界面提示配置诊断或设置回退默认值**
   - 原因：TOML 语法错误（如重复表、未闭合引号）或未知键名。
   - 解决：根据日志（`herdr.log` / `herdr-client.log` / `herdr-server.log`）或提示行号修正 `config.toml`，然后执行 `herdr server reload-config`（无需重启服务）。
