# herdr（`hmux` 分支）构建、三平台 CI 与双仓发布指南

本文整理本分支在 Windows 本地打包、Linux / macOS / Windows 三平台自动化 CI 与双仓（CNB + GitHub）同步发布中经过实机与云端验证的工程经验，方便后续维护与复现构建。

---

## 1. 环境与工具链要求

| 工具 | 版本 / 要求 | 说明 |
|---|---|---|
| Rust 工具链 | `1.96.1`（见 `rust-toolchain.toml`） | 含 `rustfmt` 与 `clippy` 组件；提交前必须保持 `cargo fmt --check` 通过 |
| Zig | `0.16.0` | 用于构建内置 `vendor/libghostty-vt`，可通过环境变量 `ZIG` 指定路径 |
| Windows 构建环境 | Visual Studio 2022 Build Tools（MSVC x64 + Windows SDK） | 建议在 `vcvarsall.bat x64` 环境执行构建 |
| Linux 构建环境 | `ubuntu-latest` / Debian bookworm 等 glibc 宿主 | 构建静态 CLI-only musl 目标时额外需要 `musl-tools` |
| macOS 构建环境 | macOS 15 + Xcode Command Line Tools | Xcode SDK 原生通用，在 `macos-15-intel` 上可同时构建 `x86_64-apple-darwin` 与 `aarch64-apple-darwin` |
| Python 3 | 3.10+ | 运行 ConPTY 打包脚本单测与校验清单 |

---

## 2. Windows 本地构建、路径脱敏与 ConPTY 打包

### 2.1 编译与门禁经验

- **关闭增量编译避免 Windows 文件锁/陈旧产物**：本地执行构建或检查前统一设置 `$env:CARGO_INCREMENTAL = "0"`。
- **单线程运行依赖全局环境变量或临时文件的单测**：本地 `cargo test` 统一带 `-- --test-threads=1`，避免测试间互相干扰环境变量或端口。
- **双特性零告警门禁**：`gui` 为默认开启 feature，本地与 CI 均需同时通过默认配置与关闭 GUI 两种 Clippy 检查：

```powershell
$env:CARGO_INCREMENTAL = "0"
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo clippy --all-targets --locked --no-default-features -- -D warnings
cargo test --locked --test cli_language
python -m unittest discover -s scripts -t . -p "test_package_windows_conpty.py"
```

### 2.2 静态 CRT + 路径脱敏发布构建

`.cargo/config.toml` 默认开启 `-C target-feature=+crt-static`（使产物不依赖外部 VC++ 运行库）。为避免 Cargo 依赖路径把本机用户目录名编入 release 二进制，发布构建需通过 `CARGO_ENCODED_RUSTFLAGS` 同时传入静态 CRT 与 `--remap-path-prefix`（使用 `0x1f` 分隔符，免疫 Windows 路径反斜杠与空格转义问题）：

```powershell
$ErrorActionPreference = "Stop"
$env:CARGO_INCREMENTAL = "0"
$env:LIBGHOSTTY_VT_OPTIMIZE = "ReleaseFast"
$env:LIBGHOSTTY_VT_SIMD = "true"

$sep = [char]0x1f
$env:CARGO_ENCODED_RUSTFLAGS = (@(
  "-C", "target-feature=+crt-static",
  "--remap-path-prefix=$($env:USERPROFILE)=C:\herdr-build"
) -join $sep)

cargo build --release --locked --target x86_64-pc-windows-msvc
```

### 2.3 ConPTY 打包与发布前校验

使用仓库内置的 [scripts/package_windows_conpty.ps1](scripts/package_windows_conpty.ps1) 将 `herdr.exe` 与微软 ConPTY 运行时一并打包，并核验：

```powershell
$tag = "v0.10.7"
$exe = "target\x86_64-pc-windows-msvc\release\herdr.exe"
$outZip = "dist-artifacts\herdr-$tag-windows-x86_64.zip"

.\scripts\package_windows_conpty.ps1 `
  -HerdrExe $exe `
  -PackagePath "$env:TEMP\Microsoft.Windows.Console.ConPTY.nupkg" `
  -StageDir "$env:TEMP\herdr-windows-x86_64-stage" `
  -OutputPath $outZip

(Get-FileHash -Algorithm SHA256 $outZip).Hash.ToLowerInvariant()
```

发布前必检清单：
1. `herdr.exe --version` 与目标版本号一致；
2. 扫描二进制中不应残留本机用户名（ASCII 与 UTF-16LE 均应为 0 命中）；
3. 压缩包全部条目 CRC 通过，且包含 `conpty/` 目录；
4. `CHANGELOG.md` 与 `docs/next/CHANGELOG.md` 逐字节一致（`cmp -s` / SHA-256 相同）；
5. 压缩包体积与 SHA-256 写入 `.sha256` 及 `latest.json`（保留历史版本 `releases["0.10.x"]` 条目以便旧客户端远端部署）。

---

## 3. Linux 与 macOS 平台构建要点

### 3.1 Linux：GUI 必须走 glibc，静态 CLI 走 musl

- 默认 `gui` feature 使用 `winit` + `softbuffer` + `cosmic-text`，其中 Linux 下的 X11 / Wayland / xkbcommon 运行时加载依赖动态链接器 `dlopen`。
- 因此 Linux 发布产物分为两条独立目标：
  - **GUI + TUI（glibc）**：`cargo build --release --locked --target x86_64-unknown-linux-gnu` → `herdr-vX.Y.Z-linux-x86_64.tar.gz`
  - **纯终端 CLI-only（静态 musl）**：安装 `musl-tools` 后执行 `cargo build --release --locked --target x86_64-unknown-linux-musl --no-default-features` → `herdr-vX.Y.Z-linux-x86_64-cli-musl.tar.gz`（现代 Rust musl 产物默认带 PIE，通过 `file` 校验需同时接受 `statically linked` 与 `static-pie linked`）

### 3.2 macOS：通用 SDK 同机产出 `x86_64` 与 `aarch64`

- 在 macOS 15 宿主上，Xcode SDK 原生支持双架构链接，Zig `0.16.0` 也内置 `aarch64-macos` / `x86_64-macos` 目标支持。
- 实测 GitHub 公共 `macos-latest`（Apple Silicon arm64）Runner 池在高峰期常因容量受限排队超时（15 分钟自动取消）；因此 CI 与发布工作流均使用 `macos-15-intel`：
  - 本机原生构建并运行测试 `x86_64-apple-darwin`；
  - 同机交叉构建 `aarch64-apple-darwin`，并用 `file` 校验 `arm64` Mach-O 架构与 `otool -L` 校验系统动态库依赖。

---

## 4. 自动化 CI 与发布工作流分工

本分支保留上游 `.github/workflows/{ci,preview,release}.yml` 不动（确保 `scripts/release-workflows.test.ts` 边界测试不破裂），并新增三份分支专属工作流：

| 文件 | 平台与触发条件 | 职责与经验要点 |
|---|---|---|
| [.github/workflows/hmux-ci.yml](.github/workflows/hmux-ci.yml) | GitHub Actions（`push` / `pull_request` 到 `hmux` 或手动触发） | `Hygiene & metadata` + Linux / macOS / Windows 三平台原生双特性 Clippy、双特性原生链接、标志冒烟、`cli_language` 集成、Unix 全量 `cargo nextest` 与 Windows 定向单测 + `install.ps1` AST 校验 |
| [.github/workflows/hmux-release-artifacts.yml](.github/workflows/hmux-release-artifacts.yml) | GitHub Actions（推送 `v*` 标签或手动 `workflow_dispatch`） | 并行构建五目标三平台发布归档并生成 `.sha256`；支持指定 `source_ref` 精确回溯标签源码补打包；回传 GitHub Release 时**自动跳过已有同名资产**，绝不覆盖已定稿的 Windows 校验和 |
| [.cnb.yml](.cnb.yml) | CNB 云原生构建（`push` / `pull_request` 到 `hmux`） | 快速卫生门禁（`cargo fmt --check`、双 `CHANGELOG` 校验、`latest.json` 校验、`test_package_windows_conpty.py`）。实测 CNB 机房出口访问 `codeberg.org` 拉取 `libghostty-vt` 的 `translate-c` 依赖会稳定返回 `429`，故完整 Rust + Zig 原生编译交由 GitHub Actions 承担 |

### CI 踩坑备忘

1. **PowerShell（`pwsh`）冒烟步骤务必重置 `$LASTEXITCODE`**：在验证预期返回非零退出码（如 `--gui --tui` 返回 `2`）后，后续 .NET 静态方法不会清零 `$LASTEXITCODE`，脚本末尾需显式 `$global:LASTEXITCODE = 0; exit 0`。
2. **先编译 `--no-default-features` 再编译默认 GUI**：同一 `target/debug/` 目录下连续构建两种 feature 时，必须把默认 GUI 放在后面，确保后续冒烟测试跑的是带 GUI 的二进制。
3. **CNB 容器默认以 POSIX `/bin/sh`（`dash`）执行脚本**：脚本内使用 `set -eu`，不要写 bash 专属的 `set -o pipefail`。
4. **向 GitHub 推送 `.github/workflows/`**：细粒度 HTTPS PAT 若未勾选 `workflows: write` 会拒推，可使用 SSH 远端（`git@github.com:borisxxz/herdr.git`）完成同步。

---

## 5. 双仓同步与 `latest.json` 资产边界

### 5.1 双仓完全一致原则

- `cnb`（`https://cnb.cool/boris007/herdr`）与 `fork`（`https://github.com/borisxxz/herdr`）必须保持分支提交、附注标签、Release 正文与全部发布附件（逐字节一致，同一 SHA-256）同步；切勿向 `origin`（上游 `herdrdev/herdr`）推送。
- 回填某已有版本（例如 `v0.10.7`）的 Linux / macOS 预编译包时：
  1. 在 GitHub Actions 手动触发 `hmux Release Artifacts`，填入 `tag_name = v0.10.7`、`source_ref = v0.10.7`、`upload_to_release = true`（确保 Linux / macOS 二进制与已发布的 Windows 包严格同源）；
  2. 工作流自动跳过已有的 `herdr-v0.10.7-windows-x86_64.zip` 与 `.sha256`，仅补传缺失的 Linux / macOS `.tar.gz` 与 `.sha256`；
  3. 将同一批附件下载校验 SHA-256 后，原字节同步上传至 CNB 对应 Release，最后对两仓做匿名下载字节长度与 SHA-256 一致性核验。

### 5.2 `latest.json` 与 Unix 自动更新格式约束（重要）

- Windows 端 `herdr update` 与 `install.ps1` 按 `.zip` 解压安装并核对 `latest.json` 中的 `windows-x86_64` SHA-256。
- **Unix 端 `src/update.rs`（`#[cfg(not(windows))]`）与 `herdr --remote` 直接将下载文件 `chmod 0755` 并原子替换可执行文件，不会自动解压 `.tar.gz`。**
- 因此：
  - Release 附件中的 Linux / macOS `.tar.gz` 供用户手工下载解压使用；
  - `latest.json` 当前仅登记 `windows-x86_64`（与 `src/update.rs` 中 `FORK_PUBLISHED_ASSET_KEYS` 一致），**切勿将 `.tar.gz` 链接直接填入 `latest.json` 的 `linux-*` / `macos-*` 条目**；
  - 未来若要开启 Linux / macOS 的 fork 自更新或 `herdr --remote` 自动部署，需同时在双仓 Release 上传未压缩的裸可执行文件（如 `herdr-vX.Y.Z-linux-x86_64`）并同步扩展 `FORK_PUBLISHED_ASSET_KEYS`。

---

## 6. 关键工程防回归要点（来自多轮外部复审）

1. **TOML 配置安全写盘**（`src/config/io.rs`、`src/config/write.rs`、`src/cli.rs`）：
   - 读取前统一剥离 UTF-8 BOM；写入前校验原配置合法（拒绝覆盖已损坏配置）并在写入后做整表语义等价断言，确保不会破坏三引号字符串、引号表头、点分键、内联表及数组内注释。
2. **Win32 `EventLoop` 复用与窗口销毁**（`src/client/gui/mod.rs`）：
   - 退场隐藏并释放窗口后，记录 `pending_destroy_window_id` 并等待 `WindowEvent::Destroyed` 到达（带 500ms 安全上限），防止切回 TUI 时残留无响应窗口；
   - 每次进入 `run_app_on_demand` 前及退出前恢复 `ControlFlow::Wait`，避免上一轮 `WaitUntil` 截止时间泄漏导致下一轮 GUI 空闲空转。
3. **TUI 会话线程回收**（`src/client/mod.rs`、`src/client/input.rs`）：
   - 离开 TUI 恢复终端前，统一取消并回收当轮 `stdin`、尺寸和配置轮询线程（Unix 通过唤醒管道退出阻塞 `poll`，Windows 释放 `CONIN$` 并复检退出标志），避免跨轮次抢占按键。
4. **便携模式识别与停服隔离**（`src/config/io.rs`、`src/update.rs`）：
   - 同时识别 `herdr.portable`、`HERDR_PORTABLE=1` 及程序目录内的规范化 `XDG_CONFIG_HOME` / `XDG_STATE_HOME`；拦截 `herdr update` 并按启动方式给出对应的停服命令（避免裸 `herdr.exe` 停不掉 `herdr-portable.cmd` 拉起的后台服务）。
