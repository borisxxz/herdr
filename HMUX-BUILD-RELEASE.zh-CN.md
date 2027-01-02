# herdr（`hmux` 分支）构建、三平台 CI 与双仓发布指南

## 0.10.11 三平台发布记录

**[v0.10.11](https://github.com/borisxxz/herdr/releases/tag/v0.10.11) 已在 GitHub 和 [CNB](https://cnb.cool/boris007/herdr/-/releases) 公开。** Windows、Linux、macOS 共五个安装包，均已启用[分平台更新](#53-分平台更新与旧版兼容)。[选择安装包](HMUX-USAGE.zh-CN.md#当前分支与已发布安装包)或查看[首次升级步骤](HMUX-USAGE.zh-CN.md#42-升级方式)。两站的默认发行版和旧清单顶层仍为 `0.10.7`。

| 要核对的内容 | 使用的提交或记录 |
| --- | --- |
| 程序源码和三份主机报告 | 两站附注标签 `v0.10.11` 指向 `49bc8204b0516486d544b066c81cd1e77108594f`，三平台均从此提交构建 |
| 分平台清单和同版 Windows 摘要 | `35659718861f5249baae79f6d3d547dc27d7a182` 仅更新根目录 [latest.json](latest.json)，晚于程序提交 |
| Mac 构建配置 | GitHub 分支 `verify-macos-0.10.11` 的 [codemagic.yaml](https://github.com/borisxxz/herdr/blob/bd7718ba64181cf01e9983df821b6395a6bf2245/codemagic.yaml)，工作流 `hmux 0.10.11 - Mac M2 verification`，程序固定在 `49bc820` |

本次由 Windows x64、Ubuntu 24.04 x64 和 Codemagic Mac mini M2 分别构建。Windows、两个 Linux 包和 Apple Silicon 包在对应环境运行过。Intel Mac 包在 M2 上交叉构建，仅检查架构、最低系统版本和链接，未在 Intel 真机运行。Windows 主程序未签名，三个微软组件签名已核验。Mac 包未提供开发者签名或公证证明。Windows Terminal 真实桌面键鼠观测为 0/72，高负载性能对照未执行。

### 如何复核已发布的版本

- **只有公开下载时**，按[双仓复核步骤](#52-从-github-镜像到-cnb)使用 `--verify-only`。如需核对下载内容，另从两站分别下载五个包及同名校验文件，逐件比较大小和 SHA-256。发布时两站共 20 个下载与本机验收文件逐字节一致。
- **持有完整的 13 份验包文件时**，按[汇总验收](#汇总验收)使用程序提交 `49bc820` 的完整 SHA。两站各公开十个附件，三份主机报告留在构建方。
- **只核对 Windows ZIP 时**，使用[已登记摘要的清单提交](#只核对原先登记的-windows-包)。以上复核均无需重新构建、创建草稿、移动标签或切换清单。

准备后续三平台版本时，从[选定源码](#选定源码)开始。下文 `0.10.10` 的单平台流程及 `0.10.9` 的候选记录仅供历史对照。

## Windows x64 先行交付

[v0.10.10](https://github.com/borisxxz/herdr/releases/tag/v0.10.10) 只交付了 Windows x64。下面以该版本说明单平台流程。只有显式传入 `--windows-only-sha256` 和独立保存的 Windows ZIP 摘要，三个工具才会切换范围。缺件不会触发自动降级。`0.10.11` 使用默认的[五目标验收](#汇总验收)，无需此参数。

### 固定源码和原包

首批 `0.10.10` 使用 `f3d45b03ac9663aa1e54aa596dc390f0e111e968`。同版本旧候选 `70c0698` 没有最后三项修复，不能沿用它的包或报告。请从含新版工具的仓库根目录运行。程序的源提交与工具提交可以不同。

以下命令仅用于复现单平台流程。已收到构建端交付的三份文件时，从验包命令开始。`v0.10.10` 已公开，复核现有发布时直接运行本节末尾的 `--verify-only` 命令，无需再建草稿。

在受信任的 Windows 主机上准备好[工具链](#1-环境与工具链要求)，选择仓库外尚不存在的输出目录。Windows PowerShell 5.1 继承 PowerShell 7 的模块路径时，可能无法加载 `Get-AuthenticodeSignature`。下例临时清除当前进程的 `PSModulePath`，让签名检查使用系统模块。离线构建需给构建命令追加 `--offline --conpty <本机受信的 NuGet 包路径>`，并设置 `LIBGHOSTTY_VT_ZIG_SYSTEM_DIR`。

```powershell
$rev = 'f3d45b03ac9663aa1e54aa596dc390f0e111e968'
$dist = '..\hmux-windows'
$savedModulePath = $env:PSModulePath
try {
    $env:PSModulePath = $null
    python -B -m scripts.hmux_native --commit $rev --dist $dist
    if ($LASTEXITCODE -ne 0) { throw 'Windows 原生构建或签名检查失败' }
} finally {
    $env:PSModulePath = $savedModulePath
}
$zipPath = Join-Path $dist 'herdr-v0.10.10-windows-x86_64.zip'
$digest = (Get-FileHash -LiteralPath $zipPath -Algorithm SHA256 -ErrorAction Stop).Hash.ToLowerInvariant()
Write-Output "$rev $digest"
```

输出目录只应包含原始 ZIP、同名 `.sha256` 和 `windows.json`。由构建端独立记录提交、原始 ZIP 的 SHA-256 和验证结果。接收时从这份记录取得摘要，勿从待验目录重新计算后直接当作期望值。验包命令中的 `$dist` 应指向实际的三文件目录。

```powershell
$rev = 'f3d45b03ac9663aa1e54aa596dc390f0e111e968'
$tag = 'v0.10.10'
$dist = '..\hmux-windows'
$pin = Read-Host '请输入构建端独立记录的 64 位小写 ZIP SHA-256'
python -B -m scripts.hmux_verify_set --commit $rev --dist $dist --windows-only-sha256 $pin
if ($LASTEXITCODE -ne 0) { throw 'Windows 验包失败' }
```

工具核对归档内容、ConPTY、校验行、原生检查结果和同版已登记摘要。它无法证明报告来源，也不代替真实桌面输入、首次安装、升级、配置保留和回退测试。完成 Windows 验收并获得发布授权后再打标签。两个仓库的同名标签必须指向同一份程序源码。

### 草稿和双站复核

先确认 GitHub 上没有同标签的发布或草稿，查询失败时停止。已有本地标签后，用下列只读命令列出新草稿可用的两个附件。保留原始 ZIP 和校验文件，`windows.json` 仅供内部复核。

```powershell
python -B -m scripts.hmux_publish --commit $rev --tag $tag --dist $dist --windows-only-sha256 $pin
if ($LASTEXITCODE -ne 0) { throw '草稿附件检查失败' }
```

取得授权后手工建立仅含这两个文件的草稿，在标题或正文写明本轮仅交付 Windows x64。已有草稿时，保存 `gh release view` 的 `tagName,isDraft,isPrerelease,assets` JSON，给上述命令追加 `--existing <文件>`。成功时不输出待上传路径。缺件、冲突和已公开版本均不自动补写。公开前把草稿附件重新下载到新目录，加入该轮原生报告，用相同 `$rev` 和 `$pin` 复核。

在 GitHub 正式公开后，给[双仓同步命令](#52-从-github-镜像到-cnb)追加相同的 `--windows-only-sha256 $pin`。用 `--dry-run` 先核对差异。只有获得写入授权后才能使用 `--publish-verified $dist`，需要新建公开的 CNB Release 时还须明确指定 `--create-missing-release`。最后在两站执行只读复核。

```powershell
python -B -m scripts.sync_release_github_to_cnb --tag $tag --windows-only-sha256 $pin --verify-only
if ($LASTEXITCODE -ne 0) { throw '两站 Windows 附件复核失败' }
```

单平台模式会匿名回读两站的 ZIP 和校验文件，不写入 `latest.json`。`0.10.10` 只提供 Windows 手动下载。三平台随后以独立版本 `0.10.11` 完成对齐和清单切换。已发布的包和标签保持原样。

## 2026-12-28 发布状态

**当时公开的稳定版为 `v0.10.7`。`0.10.9` 未通过整批发布验收。** [更新清单](latest.json) 的顶层版本仍是 `0.10.7`。`releases["0.10.9"]` 中的 Windows 摘要用于核对原候选，不能据此认定该版本已公开发布。

### 0.10.9 当时的未决项

| 项目 | 当时的证据与处理计划 |
|---|---|
| Windows x64 | 两次同机重建结果完全相同，但与已登记 ZIP 不同。保留原包和原摘要。若要交付不同字节，请另定版本并重新验收。 |
| macOS | 缺少 `herdr-v0.10.9-macos-aarch64.tar.gz`、`herdr-v0.10.9-macos-x86_64.tar.gz`、各自的 `.sha256` 及 `macos.json`。需在受信任的 Mac 上对选定提交完成构建和检查，记录哪个架构在本机实际运行。 |
| 整批验收 | 对 `92b7c6a2` 的三份归档运行[五目标核验器](scripts/hmux_verify_set.py)，同时检出上述五个 macOS 缺件和 Windows 摘要冲突。换用原 Windows ZIP 也无法沿用重建包的主机报告。三平台都要使用同一完整源码提交，备齐 5 个归档、5 份校验文件及 `linux.json`、`macos.json`、`windows.json`，通过下方汇总验收后再申请发布。 |
| GitHub Actions | 之前调度 `hmux CI` 收到 HTTP 422，已提交支持请求。截至本次核对，尚无恢复运行的证据。可继续使用下方独立构建流程。确认恢复时应核对目标提交的实际运行记录和结果。 |

### Windows 同机重建对照

以下为同名 `herdr-v0.10.9-windows-x86_64.zip` 的三组记录。包的来源提交和核验工具的提交分别记录。

| 来源 | 用途 | 字节数 | ZIP 的 SHA-256 |
|---|---|---:|---|
| `80863291` | 已登记原候选 | 11,516,108 | `0e99dd96a6145aa079666edf404d80af90c0e8a1f2cc5d3fad1907f8c34e1d5b` |
| `92b7c6a2` | 独立构建复核 | 11,515,945 | `dde60060c8dd9fbecd8476eb5f051f099b53e782d302786a5edc212765745996` |
| `c8fc2da6` | 同机两次对照 | 11,516,100 | `dc2004ed6c915aac5a124e613ea7c72bcf1378419549f19c4d70ac966199546e` |

同机对照使用同一工作路径、Rust 1.96.1、Zig 0.16.0 和 MSVC 14.44，在最终链接时加入 `/Brepro`。两次 ZIP 逐字节一致，各自通过 ConPTY 组件签名、静态 CRT 和 32 轮隔离重载与重连检查。`herdr.exe` 本身未签名。与原候选相比，仅该成员不同，涉及 `.text`、`.rdata` 和 `.pdata` 节。以上结果只覆盖这两次构建，未重复整套 Windows 原生 CI，也未生成可替代原包的主机报告。

### 当时的工具验证范围

`8bde8648` 固定五个构建任务的源码提交，上传前核对标签、归档、校验文件和 Windows 已登记摘要。Linux 上的 86 项发布工具测试全部通过。Windows 上通过 85 项，1 项因无法创建符号链接跳过。用 `v0.10.7` 的原附件和模拟远端完成 14 组上传检查，覆盖同版本不同提交、缺少 macOS 包、校验文件不匹配与保留已核验原包。

Linux 用该工具提交执行 `--preflight --offline`，GNU 和 musl 依赖图及 39 项维护测试通过。Windows 使用同版工具对 `c8fc2da6` 完成离线预检。两次预检都没有编译应用。此前的两份 Linux 包及 `linux.json` 已按其实际来源 `92b7c6a2` 复核通过。指定另一个提交会被拒绝，即使版本号相同也不能改填报告。

## 2026-12-27 候选记录

**当时 0.10.9 为本地候选版，公开稳定版为 0.10.7。** 应用源码为 `80863291`，Linux 打包流程为 `30a7bb6f`，`7256ed1f` 将版本和兼容性检查接入了 [CNB 构建](https://cnb.cool/boris007/herdr/-/build/logs/cnb-eqg-1kappvpau)。不要将旧草稿、标签或更新指针当成新版交付。

| 已完成的工作 | 验收结果 |
|---|---|
| Windows x64 | 3,619 项 Rust 测试通过，13 项跳过。连续重置快捷键后原有 30 份备份完整保留。 |
| Ubuntu 24.04 上的 Linux x64 候选包 | GNU 版 18 项、静态命令行版 16 项检查通过。GNU 版所需最高 glibc 版本为 2.39。 |
| 真实会话恢复 | 在 WSL 的隔离环境中，两份 Linux 包各通过 8 项检查，包括断开重连、后台输出、坏配置重载、会话恢复和 Git 元数据阻塞。 |
| 与同工具链构建的 0.10.7 对照 | 每次采样 60 秒，交叉运行两轮。隐藏输出和可见输出的 CPU 用量分别变化了 +0.1%、+1.1%（GNU）及 +9.3%、+0.1%（静态命令行版）。两组均通过项目原有门槛。 |

### 0.10.9 独立构建复核

本轮将 `92b7c6a2` 的源码分别导出到 Windows 和 Ubuntu 24.04 WSL2 临时环境，按原工作流执行原生检查。工具的 [CNB 回归](https://cnb.cool/boris007/herdr/-/build/logs/cnb-gqa-1karm32k8)与[后续测试修复](https://cnb.cool/boris007/herdr/-/build/logs/cnb-32s-1karpeb0l)均通过。原生编译和测试在本地完成。

- Windows 两种特性的 Clippy、调试构建、命令行参数和安装脚本语法通过。语言集成 13 项通过，原 CI 选定的单元测试 114 项通过，1 项依赖交互桌面与输入法的测试按原设置跳过。原 Windows 候选和重建包各自通过两版检查器的 32 轮重载与重连。
- GNU 和 musl 归档分别通过 18 和 16 项包检查。每个目标另通过 8 项终端交互和 8 项会话检查。GNU 在独立 X11 图形窗口通过 14 项键盘、鼠标、缩放、切换与重启恢复检查。musl 没有动态加载器，构建时有一条 `libc::time_t` 弃用警告。
- Linux 两种特性的 Clippy、调试构建、启动参数和 10 项语言集成测试通过。原始 nextest 运行 3,824 项通过，12 项跳过。一个测试结束后留下了子进程。提交 `3868f564` 改为直接管理该子进程，连续 12 次定向复测及全量复测均无残留，不改变发布程序。

## 不使用 GitHub Actions 的构建路径

可以直接在三台受信任的原生环境分别执行检查和打包。日常改动继续由 CNB 做快速检查，包含构建工具与五目标核验器的离线回归。GitHub 托管执行恢复后可继续使用原工作流，两种构建方式都使用同一套目标和发布约束。**原生检查和包核验不会创建标签、上传附件或改写更新清单。** 构建不需要 GitHub 或 CNB 的写入令牌。

### 在本地复现两站的快速检查

在仓库根目录使用 Python 3.11+、Git 和 Bash。Windows 使用 Git for Windows 自带的 Bash，并将下列 `python3` 换成 `python`。macOS 请让 `PATH` 中的 `bash` 指向 Bash 5 或更新版本。发布工作流测试会使用 `mapfile`，系统自带的 Bash 3.2 无法完成这组检查。格式检查需要 Rust 1.96.1 和 rustfmt。

```bash
cargo fmt --check
python3 -B -m scripts.hmux_quick
python3 -B -m scripts.hmux_quick rust
```

第二条命令可以拆成 `metadata` 和 `tests` 两步。`metadata` 按字节比较两份变更日志，检查根清单顶层的版本及 Windows 主、备用地址，并在存在 `platform_updates` 时验证分平台条目。`tests` 覆盖 ConPTY 打包、双站同步、发布工作流、原生构建工具、分平台清单、五目标报告、Windows 输入报告和快速检查入口。整组没有测试、全部跳过、加载出错或任一测试失败都会返回非零。个别平台相关用例跳过时，查看该组输出中的跳过数量。

第三条命令由 CNB 的 `hmux` 推送和合并请求检查执行。它需要 Rust 1.96.1、Cargo 和系统链接器。先用 [Cargo 离线读取工作区清单](https://doc.rust-lang.org/cargo/commands/cargo-metadata.html)，再用 [rustc 的测试模式](https://doc.rust-lang.org/rustc/tests/index.html)编译并运行 [8 个原始源码模块](scripts/hmux_portable.rs)的单测，覆盖图形响应、端点心跳、键盘模式、元数据过期、终端效果与主题、线程创建和计时。每个模块都有最低通过数，合计至少 33 项。编译失败、跳过、提前退出或汇总与明细不符均会使步骤失败。测试程序只放在临时目录中。

这一步无需下载依赖，测试范围内没有应用调用方的方法可能显示未使用警告。`--no-deps` 只检查工作区清单，不能验证完整依赖图。涉及 Ghostty、Zig、GUI 或操作系统集成时，仍须执行下方原生检查。GitHub 原生矩阵和发布要求保持不变。

单测使用临时目录、模拟服务响应和合成输入，不需要仓库写权限或真实桌面。快速检查无法证明三平台原生构建、真实键盘输入或发布包验收已经通过。

若 GitHub 没有记录，先从两站核对 `hmux` 的完整提交号，再按该 SHA 查询 [Actions 运行](https://docs.github.com/en/rest/actions/workflow-runs)和检查记录。核对触发分支、[跳过指令](https://docs.github.com/en/actions/how-tos/manage-workflow-runs/skip-workflow-runs)、仓库开关与工作流状态。零记录时保留 CNB 和本地结果并单列 GitHub 待核实。历史 422 禁用提示可能涉及[独立于仓库设置的限制](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/enabling-features-for-your-repository/managing-github-actions-settings-for-a-repository#managing-github-actions-permissions-for-your-repository)，需通过原支持工单确认。无需触发发布工作流。

### 选定源码

三个构建环境必须使用同一个经审核的完整程序提交号。下例选用 `v0.10.11` 对应的 `49bc8204b0516486d544b066c81cd1e77108594f`。复核已有材料可直接跳到[汇总验收](#汇总验收)。准备新版本时将示例中的程序提交号统一换成新版本的固定 SHA。构建工具会从本地 Git 对象检出指定提交，在独立目录运行其中的脚本，不使用工作区修改或已有的 `target` 产物。

需要 Python 3.11+、Git、Rust 和 Cargo 1.96.1、rustfmt、Clippy 与 Zig 0.16.0。具体平台另需以下工具。

| 构建环境 | 附加条件 | 交付文件 |
|---|---|---|
| Windows x64 | MSVC、Windows SDK、.NET SDK、PowerShell、Git for Windows。PATH 中的 python 应对应本次解释器 | 含 ConPTY 的 ZIP、校验文件和 `windows.json` |
| Ubuntu 24.04 x64 | cargo-nextest、GNU 链接工具、file、binutils 和 musl-tools。Rust 安装 x86_64-unknown-linux-musl 标准库 | 桌面 GNU 和静态 musl 两个归档、各自的校验文件和 `linux.json` |
| macOS | 原生终端、Xcode 命令行工具、cargo-nextest、Bash 5 或更新版本。Rust 同时安装 x86_64-apple-darwin 和 aarch64-apple-darwin 标准库 | 两个独立架构归档、各自的校验文件和 `macos.json` |

### 在各主机执行

先用 `--plan` 查看本机目标。它只列出计划，不检查工具和本地缓存。用 `--preflight` 提前核对工具版本、目标标准库、Cargo 依赖及维护测试。只有 `--dist` 会构建应用并尝试写入完整制品。输出目录必须尚不存在，并且位于仓库外。

**Windows** 在仓库根目录打开 PowerShell，先查看计划。

```powershell
$rev = '49bc8204b0516486d544b066c81cd1e77108594f'
python -B -m scripts.hmux_native --commit $rev --plan
```

需要实际构建时，在同一个窗口预检并生成安装包。

```powershell
python -B -m scripts.hmux_native --commit $rev --preflight
if ($LASTEXITCODE -ne 0) { throw '原生预检失败' }
python -B -m scripts.hmux_native --commit $rev --dist ..\hmux-windows
if ($LASTEXITCODE -ne 0) { throw '原生构建失败' }
```

**Linux 和 macOS** 分别在各自主机的仓库根目录查看计划。

```bash
rev=49bc8204b0516486d544b066c81cd1e77108594f
python3 -B -m scripts.hmux_native --commit "$rev" --plan
```

需要实际构建时，在同一终端继续。每台主机使用独立的输出目录。

```bash
python3 -B -m scripts.hmux_native --commit "$rev" --preflight &&
  python3 -B -m scripts.hmux_native --commit "$rev" --dist "../hmux-$(uname -s)"
```

如果源码对象在另一个本地克隆中，可以追加 `--source` 指向其根目录。已有离线缓存时，设置 `LIBGHOSTTY_VT_ZIG_SYSTEM_DIR` 为 Zig 包目录的绝对路径并追加 `--offline`，Rust 和 Zig 依赖需预先备齐。Windows 还需追加 `--conpty` 指向受信的 NuGet 包。NuGet 和 Windows 代码签名验证仍按主机的证书策略执行。内存不足时可限制 `CARGO_BUILD_JOBS` 和 `NEXTEST_TEST_THREADS`。

离线预检会在编译应用前验证 ConPTY 文件摘要，解析各目标的 Cargo 和 Zig 依赖图。Zig 可能编译本地构建工具。选择错误的缓存上层目录、缺少实际依赖或使用空目录时应先补齐依赖。此选项只约束工具的依赖获取，不提供操作系统级网络隔离。请使用受信任的源码与工具链。WSL 如遇 Git 仓库所有者检查失败，请在 Linux 用户自己的目录中克隆，或从可信本地仓库生成 Git bundle 后在 WSL 用户目录克隆，不要关闭全局仓库信任检查。

需要排查两次重建的差异时，可用 `--work-dir` 选择仓库外尚不存在的绝对路径。它与 `--dist` 必须相互独立。工具保留指定工作目录和失败证据，绝不会复用或递归清空已有目录。未传此参数时仍使用自动清理的临时目录。将首次构建材料另存后再用同一路径进行独立复测。原生检查忽略外部 Cargo 运行器、构建包装器、发布通道和常见的凭据环境变量。Unix 程序运行与 Linux 动态链接检查会临时去除 SDK 加载路径。

Windows 仅在最终 MSVC 链接阶段加入 `/Brepro`，不改变已有的静态 CRT 选项。在小型链接对照中该参数可消除时间戳和调试标识差异。实际 Zig 组件的独立编译仍可能产生不同机器码，相同的工作路径或去除调试信息均不能保证字节一致。新旧压缩工具也可能生成不同的压缩流。发布镜像务必从原站下载同一份已验证成品。

### 只核对原先登记的 Windows 包

使用原包及其相邻的 `.sha256` 文件。`--audit-windows` 从指定提交的 `latest.json` 读取已登记摘要。`0.10.11` 的程序标签创建时尚未登记该版摘要，故此处使用后续清单提交。下面的 PowerShell 示例假设文件在仓库旁的 `archive` 目录。

```powershell
$manifestCommit = '35659718861f5249baae79f6d3d547dc27d7a182'
python -B -m scripts.hmux_verify_set --commit $manifestCommit --audit-windows ..\archive\herdr-v0.10.11-windows-x86_64.zip
```

此命令静态检查 Windows 摘要、校验文件和 ConPTY 内容，不启动程序或生成报告。复核完整批次时仍须使用三份报告对应的程序提交。

检查顺序为格式、清单与打包脚本、两种特性的 Clippy 和构建、启动选项、CLI 集成和本机单元测试。Windows 另验安装脚本语法、ConPTY 包的签名和隔离运行结果。Linux 桌面版要求 glibc 不高于 2.39，静态版禁止动态加载器。Mac 会核对两份程序的架构、系统库和最低部署版本。只有宿主架构会执行原生版本检查，交叉构建的另一份只验证架构和链接。需要复核 Intel 原生行为时另用 Intel Mac。

### 汇总验收

把各平台成功输出的文件平铺到仓库外一个全新目录，示例使用 `../hmux-verified`。不要复制日志、旧包或子目录。JSON 报告应来自受信任的构建机，报告本身无法证明构建来源。下面复核 `0.10.11`，Windows PowerShell 将 `python3` 替换为 `python`。

```bash
python3 -B -m scripts.hmux_verify_set --commit 49bc8204b0516486d544b066c81cd1e77108594f --dist ../hmux-verified
```

核验器只读取本地文件，不启动归档中的程序。需要 5 个制品、5 个同名 `.sha256` 文件和 3 份原生检查记录。缺件会列明清单并返回非零，已有附件仍逐个检查。文件缺失、同版本异提交、运行环境或校验和不符、意外的压缩包内容、缺少完整原生检查记录都会阻止通过。可在其他平台继续完成剩余任务，不能把部分结果标成完整发布。

Windows 包已有同版本摘要时，重新链接产生的不同字节不能代替已登记的原包。应保留原始证据并排查差异。如果需要发布不同内容，请按独立版本走完整验收。不要为了通过检查修改已有摘要。工具不保证每次链接都产生相同的 Windows 可执行文件。

验收通过并取得发布授权后，维护者可以从 [GitHub Releases](https://docs.github.com/en/repositories/releasing-projects-on-github/managing-releases-in-a-repository) 建立对应提交的发布草稿，只上传 5 个归档及 5 个配套校验文件。若标签已存在先核对其实际提交。GitHub Actions 恢复后，推送版本标签会再次触发原有构建，发布前应确认同一标签没有其他发布任务。发布前重新下载草稿并复核，按第 5 节同步 CNB，确认两站回读一致后才能按发布计划切换更新指针。不要把 JSON 主机记录当作安装包附件。

本文整理本分支在 Windows 本地打包、Linux / macOS / Windows 三平台自动化 CI 与双仓（CNB + GitHub）同步发布中经过实机与云端验证的工程经验，方便后续维护与复现构建。

---

## 1. 环境与工具链要求

| 工具 | 版本 / 要求 | 说明 |
|---|---|---|
| Rust 工具链 | `1.96.1`（见 `rust-toolchain.toml`） | 含 `rustfmt` 与 `clippy` 组件；提交前必须保持 `cargo fmt --check` 通过 |
| Zig | `0.16.0` | 用于构建内置 `vendor/libghostty-vt`，可通过环境变量 `ZIG` 指定路径 |
| Windows 构建环境 | Visual Studio 2022 Build Tools（MSVC x64 + Windows SDK） | 建议在 `vcvarsall.bat x64` 环境执行构建 |
| Linux 构建环境 | GUI 发布包固定使用 `ubuntu-24.04`，常规 CI 与静态发布包沿用 `ubuntu-latest` | 构建静态 CLI-only musl 目标时额外需要 `musl-tools` |
| macOS 构建环境 | macOS 15 + Xcode Command Line Tools | Xcode SDK 原生通用，在 `macos-15-intel` 上可同时构建 `x86_64-apple-darwin` 与 `aarch64-apple-darwin` |
| Python 3 | 3.11+ | 运行 ConPTY 打包单测、清单校验与双仓 Release 同步脚本 |

### 1.1 新电脑迁移与多远端初始化

换机继续开发或发版时，只需克隆仓库并配置好远端（所有工程脚本、CI 与发布文档均已随仓库同步，不依赖任何本机私有目录）：

```bash
git clone -b hmux https://cnb.cool/boris007/herdr.git herdr-src
cd herdr-src
git remote rename origin cnb
git remote add fork https://github.com/borisxxz/herdr.git
git remote add fork-ssh git@github.com:borisxxz/herdr.git
git remote add origin https://github.com/herdrdev/herdr.git
```

- **凭据安全**：使用系统 `git credential` 管理器或 SSH 密钥认证，**切勿**将 PAT 写入仓库文件、构建脚本或文档；向 GitHub 推送含 `.github/workflows/` 的提交建议走 `fork-ssh`。
- 不向 `origin`（上游 `herdrdev/herdr`）推送。经授权同步正式的 `hmux` 分支和发布标签时，核对 `cnb` 与 `fork` 的提交和标签对象。`verify-macos-0.10.11` 是仅用于 GitHub 验包的配置分支。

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

[打包脚本](scripts/package_windows_conpty.ps1)将 `herdr.exe` 和微软 ConPTY 运行时放入同一 ZIP。下例使用 `v0.10.11` 演示本地打包。请使用与程序版本相符的标签名，保留已发布的原始 ZIP。

```powershell
$tag = "v0.10.11"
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
5. 记录压缩包字节数和 SHA-256。同名 `.sha256` 文件只写摘要、两个空格和文件名。发布并完成双站核验后，另按[清单流程](#53-分平台更新与旧版兼容)登记摘要，保留历史 `releases` 条目。

从项目根目录运行候选包验收脚本，传入本地可信的 Release 可执行文件与上一步打出的 ZIP：

```powershell
python -m scripts.check_hmux_windows $outZip --exe $exe --version $tag.TrimStart('v')
```

验收先核对 ZIP 内容、CRC、静态 CRT、ConPTY 组件、程序哈希、本机用户名和重复打包一致性。全部通过后才在带中文名称的临时目录运行解压后的程序。脚本检查命令行、损坏配置与跨目录便携模式，再启动随机命名的隔离服务器，默认进行 32 轮配置重载和快照重连，最后要求服务正常退出。可用 `--rounds` 指定轮数。该测试不模拟桌面输入法，也不替代真实 GUI 与 TUI 窗口切换验收。

---

### 2.4 Windows 快捷键备份与隐藏窗口检查

`v0.10.8` 的 `config reset-keys` 以秒为单位生成文件名，复制时会覆盖同名旧备份。复现方法是在隔离目录预留当前秒及后续几秒的同名备份，再对有快捷键设置的临时配置执行重置。旧版返回成功但改写已有备份。`v0.10.9` 改用独占创建的用户私有文件，先同步快照原件，保留 BOM 与换行，再复核原配置是否被外部修改。打包验收脚本预放 30 份旧备份，逐份验证保留原始内容，同时要求产生且仅产生一份新备份。

另有 Windows 专属的隐藏窗口检查，需要有桌面的系统并单独运行。命令如下。

```powershell
cargo test --locked --bin herdr -- --ignored --test-threads=1 --exact client::gui::windows_smoke::hidden_window_ime_and_switch_to_tui
```

这个用例复用一个事件循环，在 8 个独立周期中创建不可见、未激活的 Win32 窗口和真实绘制表面，向应用内事件处理函数提供英文、中文和组合附标混排事件。每次核对组合串的候选框区域、单次提交、旧会话事件隔离、切回 TUI 的退出原因和窗口销毁。不会向桌面注入键盘事件，也不会打开真实终端。它不覆盖操作系统输入法候选窗外观和真实终端焦点切换。

2026 年 12 月 26 日，Windows x64 本地验收得到以下结果。

| 检查 | 结果 |
|---|---|
| 对照重置 | 预先放入 30 份旧备份。v0.10.8 覆盖 1 份并返回成功，v0.10.9 全部保留且额外创建 1 份。带 BOM 的 CRLF 原件逐字节一致。 |
| 备份名额耗尽 | 预占同一时间戳下的 128 个候选名称，程序拒绝继续，保留配置与原备份。 |
| 隐藏窗口 | 8 轮复用事件循环、24 组 IME 事件通过，退出均收到窗口销毁通知。 |
| 独立服务 | 实际解压程序完成 32 次配置重载与快照重连，随后正常停止。 |
| Windows 候选包 | `herdr-v0.10.9-windows-x86_64.zip`，11,516,108 字节，SHA-256 为 `0e99dd96a6145aa079666edf404d80af90c0e8a1f2cc5d3fad1907f8c34e1d5b`。同工具链二次打包一致。 |
| 签名范围 | ConPTY 的 NuGet 包和三个 Microsoft 组件签名通过验证。`herdr.exe` 本身没有 Authenticode 签名，ZIP 摘要用于核对文件完整性。 |

v0.10.8 与 v0.10.9 均为候选记录。上一候选的制品仍对应原提交，不能替换为本次新包。完整发布需要三平台检查。仅交付 Windows 时按[Windows x64 先行交付](#windows-x64-先行交付)单独验收。

## 3. Linux 与 macOS 平台构建要点

### 3.1 Linux：GUI 必须走 glibc，静态 CLI 走 musl

- 默认 `gui` feature 使用 `winit` + `softbuffer` + `cosmic-text`，其中 Linux 下的 X11 / Wayland / xkbcommon 运行时加载依赖动态链接器 `dlopen`。
- 因此 Linux 发布产物分为两条独立目标：
  - **GUI + TUI（glibc）**：`cargo build --release --locked --target x86_64-unknown-linux-gnu` → `herdr-vX.Y.Z-linux-x86_64.tar.gz`
  - **纯终端 CLI-only（静态 musl）**：安装 `musl-tools` 后执行 `cargo build --release --locked --target x86_64-unknown-linux-musl --no-default-features` → `herdr-vX.Y.Z-linux-x86_64-cli-musl.tar.gz`（现代 Rust musl 产物默认带 PIE，通过 `file` 校验需同时接受 `statically linked` 与 `static-pie linked`）

Linux 桌面包直接依赖构建机的 glibc。旧版 v0.10.7 的 Linux 桌面包使用了 `GLIBC_2.43`，在 Ubuntu 24.04 上会因缺少对应符号而无法启动。[GitHub 官方镜像清单](https://github.com/actions/runner-images#available-images)中的 `ubuntu-latest` 会随时间变化。桌面发布任务使用明确的 `ubuntu-24.04`，并以 `readelf --version-info` 检查最高 glibc 符号版本不超过 2.39。这个上限不保证旧发行版的窗口系统与其他动态依赖可用。静态 CLI 包继续使用 `file` 验证静态链接。

手动回填旧标签时必须让 `tag_name` 与 `source_ref` 对应的 `Cargo.toml` 中 `[package].version` 一致。推送标签时也会核对。能够在运行器上启动的可执行文件还会检查 `herdr --version` 输出，版本不一致时在打包前退出。可用 `python3 -m unittest scripts.test_hmux_release_workflow` 离线验证工作流的版本检查与构建矩阵。

### 3.2 macOS：通用 SDK 同机产出 `x86_64` 与 `aarch64`

`0.10.11` 在 Codemagic 的 M2 上原生运行 `aarch64-apple-darwin`，交叉构建 `x86_64-apple-darwin`。两个归档均面向 macOS 13 或更高版本，分别核对 Mach-O 架构、最低部署版本和系统动态库。

仓库内的 GitHub Actions 配置使用 `macos-15-intel`，在该环境中原生执行的是 Intel 版，交叉构建的是 Apple Silicon 版。验收时按 `macos.json` 中的 `host_arch` 和 `binary_checks` 记录实际执行范围。

---

## 4. 自动化 CI 与发布工作流分工

本分支保留上游 `.github/workflows/{ci,preview,release}.yml` 不动（确保 `scripts/release-workflows.test.ts` 边界测试不破裂），并新增三份分支专属工作流：

| 文件 | 平台与触发条件 | 职责与经验要点 |
|---|---|---|
| [.github/workflows/hmux-ci.yml](.github/workflows/hmux-ci.yml) | GitHub Actions（`push` / `pull_request` 到 `hmux` 或手动触发） | 格式与 [hmux_quick](scripts/hmux_quick.py) 快速检查，另有 Linux / macOS / Windows 三平台原生双特性 Clippy、双特性原生链接、标志冒烟、`cli_language` 集成、Unix 全量 `cargo nextest` 与 Windows 定向单测及 `install.ps1` AST 校验 |
| [.github/workflows/hmux-release-artifacts.yml](.github/workflows/hmux-release-artifacts.yml) | GitHub Actions（推送 `v*` 标签或手动 `workflow_dispatch`） | 所有目标使用同一提交。推送标签只构建并保存工作流制品。仅允许从 `borisxxz/herdr` 的 `hmux` 分支手动创建草稿或核对完整草稿。 |
| [.cnb.yml](.cnb.yml) | CNB 云原生构建（`push` / `pull_request` 到 `hmux`） | 执行格式与同一套 [hmux_quick](scripts/hmux_quick.py) 快速检查。原生编译和交互检查可在各平台受信主机运行。 |

### CI 踩坑备忘

1. **PowerShell（`pwsh`）冒烟步骤务必重置 `$LASTEXITCODE`**：在验证预期返回非零退出码（如 `--gui --tui` 返回 `2`）后，后续 .NET 静态方法不会清零 `$LASTEXITCODE`，脚本末尾需显式 `$global:LASTEXITCODE = 0; exit 0`。
2. **先编译 `--no-default-features` 再编译默认 GUI**：同一 `target/debug/` 目录下连续构建两种 feature 时，必须把默认 GUI 放在后面，确保后续冒烟测试跑的是带 GUI 的二进制。
3. **CNB 容器默认以 POSIX `/bin/sh`（`dash`）执行脚本**：脚本内使用 `set -eu`，不要写 bash 专属的 `set -o pipefail`。
4. **向 GitHub 推送 `.github/workflows/`**：细粒度 HTTPS PAT 若未勾选 `workflows: write` 会拒推，可使用 SSH 远端（`git@github.com:borisxxz/herdr.git`）完成同步。

---

## 5. 双仓同步与 `latest.json` 资产边界

### 5.1 构建与核对 GitHub 草稿

**只做内部检查时**，手动运行 `hmux Release Artifacts`，关闭 `upload_to_release`。可以指定 `source_ref` 为完整提交号，或填写 `target_filter` 单独检查一个目标。上传开关与单目标筛选不能同时使用。

**新建草稿需单独授权。** 从 `borisxxz/herdr` 的 `hmux` 分支手动运行，填写现有候选标签 `tag_name` 及对应的完整提交号 `source_ref`，留空 `target_filter`，选择 `upload_to_release = true`。同一标签的草稿任务串行运行。仅在查询明确返回 `release not found` 且通过全部打包检查时，工作流才用 `--draft --verify-tag` 新建草稿。

1. 所有构建任务的实际 HEAD 必须等于计划阶段选定的提交。指定标签必须已存在，剥离附注标签后须指向该提交。
2. 五个归档和五个同名 `.sha256` 必须齐全。工作流检查文件名、摘要、可执行文件架构与 Windows ConPTY 内容。Windows 包须符合构建提交和工作流提交中为该版本登记的 SHA-256。
3. 已有 Release 一律只读。只有明确标为草稿且未标为预发布的版本允许继续核对，需具备五对完整附件。工作流核对每对附件的状态和摘要，保留已登记的 Windows 原包。公开版本、预发布、状态不明、查询异常、缺件或冲突均停止。若草稿创建中断，保留现场，按原验收记录逐项核对，禁止通过重跑旧工作流补传。

[草稿检查工具](scripts/hmux_publish.py) 不会发布版本或修改更新指针。**草稿检查通过只说明打包检查通过。** 公开前，维护者应将草稿的十份附件下载到新目录，加入受信主机交付的三份原生报告，按“汇总验收”执行 `hmux_verify_set`。报告中的提交和归档摘要必须与实际草稿相符。若重建结果不同，停止发布并找回经验证的原包。完成真机检查并取得明确发布授权后，由维护者手动公开。工作流没有自动公开步骤。

可在仓库根目录运行 `python3 -B -m unittest scripts.test_hmux_release_workflow scripts.test_sync_release_github_to_cnb` 验证离线回归，远端读写均使用测试替身。

### 5.2 从 GitHub 镜像到 CNB

以下示例和附件数量对应默认的五目标流程。仅交付 Windows 时，须按[单平台步骤](#草稿和双站复核)显式指定摘要，只接受一对 Windows 附件，写入前需要对应的 Windows 原生报告。

- `cnb`（`https://cnb.cool/boris007/herdr`）与 `fork`（`https://github.com/borisxxz/herdr`）的 `hmux` 分支、附注标签、发行说明及附件须一致。发布附件逐字节核对。切勿向上游 `herdrdev/herdr` 推送。
- GitHub 草稿任务只使用内置 `GITHUB_TOKEN`。双仓同步由维护者独立运行 [同步脚本](scripts/sync_release_github_to_cnb.py)，从环境变量 `CNB_TOKEN`、`GITHUB_TOKEN` 或系统 `git credential` 读取凭据。

同步命令会访问两站。请从包含发布工具和相应提交对象的受信本地仓库运行。两站必须已存在同名 Git 标签，解析出的提交必须相同。若本地也有该标签，它必须指向同一提交。脚本读取该提交的 `Cargo.toml` 和 `latest.json` 核对版本与 Windows 摘要，同时检查本地 HEAD 已登记的同版摘要。它不会从工作区的未提交修改取得校验值。

**只读复核 0.10.11** 可选以下任一命令。Windows PowerShell 使用 `python` 代替 `python3`。如果发行版 API 要求登录，请使用本机已配置的仓库凭据。

```bash
# 核对标签、两站各十个附件的元数据和摘要，另回读两站各五份公开校验文件
python3 -B -m scripts.sync_release_github_to_cnb --tag v0.10.11 --verify-only

# 只比较标签和附件元数据，列出同步差异
python3 -B -m scripts.sync_release_github_to_cnb --tag v0.10.11 --dry-run
```

**写入操作另需授权。** 先检查只读结果，再将 `tag` 和 `dist` 分别设为获准同步的版本标签和完整验收目录。`v0.10.11` 已经同步，无需执行下面的写入命令。

```bash
python3 -B -m scripts.sync_release_github_to_cnb --tag "$tag" --publish-verified "$dist"
```

- 仅传 `--tag` 默认执行 `--verify-only`。只有明确传入 `--publish-verified` 才允许写入缺失附件，不能与只读选项混用。脚本要求 GitHub 已公开且未标记为预发布，按两站标签的同一提交重新运行 `hmux_verify_set`，逐一比对十份附件的 SHA-256，包含两站已有的完整附件。历史版 `v0.10.7` 缺少原生报告，仍可只读核验，不能按此流程补传。
- 若 CNB 只有 Git 标签、尚无 Release，可在最后一条命令追加 `--create-missing-release`。这会创建公开的 CNB Release，不创建或移动 Git 标签，也不将补发版本设为最新。若 CNB 已有版本明确标为草稿或预发布，脚本拒绝补传。首次写入前，脚本重新检查两站标签、Release 身份、公开状态及附件清单。若下载期间有变化，立即停止。脚本不会覆盖已有附件。
- GitHub 必须有且仅有同版五个归档和五个同名校验文件。校验行使用小写 SHA-256、两个空格和精确文件名，末尾支持 LF 或 CRLF。GitHub 的 `digest` 与 CNB 的 `hash_algo`、`hash_value` 必须提供 SHA-256。只有文件名、字节数和平台摘要都一致时才跳过上传。摘要不符或 CNB 有多余文件都会中止同步。
- 补传遗漏的校验文件时也会下载对应归档并核验。上传后或仅验证时，再匿名读取两站校验文件，检查内容逐字节相同且与归档的摘要一致。遇到历史版本缺元数据时，应独立核对原始制品，不能把缺失值当作已经匹配。
- Windows ZIP 固定条目顺序、时间戳和文件属性。在同一打包工具链下，对相同输入重复打包应该得到相同的字节流。不同主机独立编译的可执行文件仍可能不同，双站发布必须上传同一份已验证的包。
- 五目标模式的 `--verify-only` 不下载归档本体。需要验证公开下载的实际字节时，另行下载并与验收材料逐个对照。独立构建验收还需三份原生报告。

### 5.3 分平台更新与旧版兼容

从 `0.10.11` 起，直接安装的客户端从根目录 [latest.json](latest.json) 的 `platform_updates` 选择本机稳定版。后台检查只提醒，用户运行 `herdr update` 才安装。新版 PowerShell 安装脚本也按同一规则选择 Windows 包。

本次启用的五条记录均为 `0.10.11`、协议 `22`、端点代次 `1`。客户端默认先读 [CNB 清单](https://cnb.cool/boris007/herdr/-/git/raw/hmux/latest.json)，获取失败时改读 [GitHub 清单](https://raw.githubusercontent.com/borisxxz/herdr/hmux/latest.json)。两站默认发行版和旧版全局入口独立保留在 `0.10.7`。

| 键 | 对应安装 | format |
| --- | --- | --- |
| `windows-x86_64` | Windows x64，含 ConPTY | `zip` |
| `linux-x86_64` | Linux x64 桌面版，glibc 2.39 起 | `tar.gz` |
| `linux-x86_64-cli-musl` | Linux x64 静态命令行版 | `tar.gz` |
| `macos-aarch64` | macOS 13 起，Apple Silicon | `tar.gz` |
| `macos-x86_64` | macOS 13 起，Intel | `tar.gz` |

每条记录独立提供 `version`、`notes`、`protocol`、`endpoint_generation`、`format`、`url`、`fallback_url` 和 `sha256`。客户端先选本机条目，再比较版本。没有整个字段时沿用旧清单。有字段但缺本机条目时暂停该目标更新，Windows 安装脚本会停止并提示。条目损坏时禁止借用其他平台的下载地址、协议号或校验值。

**保留原顶层版本和资产。** 旧客户端只认全局版本，旧 Unix 更新器会把下载文件当成可执行程序。不能直接把归档链接放进顶层 `assets` 或 `releases` 的 Unix 条目。按版本匹配的 SSH 远端部署仍仅登记 Windows，和本机自更新分开。新 Unix 更新器先核对整个归档的 SHA-256，只接收原生打包器产出的单个可执行文件 `herdr`，核对 `--version` 后在同一文件系统原子替换。

#### 离线生成待审清单

在干净的 `hmux` 检出目录运行以下命令。使用同一完整提交、[汇总验收](#汇总验收)通过的 13 份材料以及 UTF-8 更新说明。示例适用于 Bash，输出文件放在仓库外，使用新的文件名并检查退出码。

```bash
python3 -B -m scripts.hmux_platform_updates --commit "$commit" --dist "$dist" \
  --notes "$notes" > "$review_dir/latest.candidate.json"
```

工具从构建提交读取版本和协议，从当前 HEAD 读取旧清单，核对报告和文件摘要，向标准输出写入待审 JSON。保留历史摘要，拒绝同版本替换包或倒退版本。默认选择全部五项目标。后续只推进部分目标时可重复使用 `--target`，仍需完整验收。仅 Windows 交付另有[专用流程](#windows-x64-先行交付)，须显式传入独立的 `--windows-only-sha256`。`0.10.11` 已按五目标流程完成验收。

生成待审文件不会发布。启用前逐站匿名下载每个包和校验文件，确认内容与原生报告一致，复核旧版、同版、缺项和各目标独立升级的结果。取得清单变更授权后再单独提交根清单，并运行 `python3 -B -m scripts.hmux_quick metadata` 核对。上游的 `distribution/latest.json` 与本流程无关。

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

---

## 7. 当前进度、待真机验收项与后续演进路线图

### 7.1 稳定版与历史标签

- **已发布版本**　[`v0.10.11`](#01011-三平台发布记录) 同时提供三平台安装包，五个目标均已启用更新。`v0.10.10` 只提供 Windows x64 手动下载。
- **旧版入口**　`v0.10.7` 的附注标签指向 `ca6d7920`。当时的双站只读核验通过，共有五个归档及五份校验文件。历史包可通过结构和摘要检查，但没有后来引入的三份原生报告。将这些文件交给当前整批核验器会报告缺少 `linux.json`、`macos.json`、`windows.json`。不要补写历史报告。
- **历史标签**　2026-12-28 核对的 17 个本地标签均与 GitHub 对应标签的对象和提交一致。其中 11 个在 CNB 也存在并一致，包含 `v0.10.0` 至 `v0.10.7`。CNB 未列出的六个旧标签为 `v0.8.0`、`v0.8.2`、`v0.9.0` 至 `v0.9.3`，其中 `v0.9.1` 至 `v0.9.3` 的提交不在当前 `hmux` 历史中。保留原状。若日后需要补发这些旧版本，应先逐个核实来源和授权，不要批量补推或移动标签。
- **历史 CI**　`v0.10.7` 发布时的三平台检查记录只适用于当时的提交。后续损坏配置保护、中文组合串和便携目录的变更及验证边界见 [v0.10.8 验收记录](HMUX-0.10.8.zh-CN.md)。

### 7.2 尚未完成的真机 / 桌面人工验收清单

`0.10.11` 尚未完成 Windows Terminal 稳定版和预览版的全套键鼠观测，也未在 Intel Mac 真机运行。普通试用和隐藏窗口测试不能计入真实桌面结果。以下项目按实际设备逐项验证。

1. **中文输入法手感与候选框对齐（最高优先级）**：
   - 在 Windows 微软拼音及常用第三方输入法（搜狗 / 微信 / 小狼毫等）下，实测 GUI 窗格正文、重命名弹窗、复制模式 `/` 搜索栏中的候选框是否紧跟光标；
   - 验证内联 `Ime::Preedit` 组合串、下划线、长句选词、窗口变窄折行、分屏切换窗格与退格是否存在重复上屏或吞键。
2. **真实长会话下的 TUI ⇄ GUI 反复切换**：
   - 在 Windows Terminal / PowerShell 中运行真实多窗格工作流与 AI 编程助手，反复按 `Ctrl+B → Shift+U` 切换，确认后台会话不断连、终端 raw mode 与光标状态恢复正常、无残留窗口。
3. **真实 SSH / 无头环境回归**：
   - 真实 Windows OpenSSH、Session 0，以及 Linux 无 `DISPLAY` / `WAYLAND_DISPLAY` 或失效 `DISPLAY` 环境下验证无头预检与 TUI 回退通知。
4. **Linux（X11 / Wayland）与 macOS 真机桌面 GUI 运行**：
   - Linux 已在隔离的 X11 虚拟显示器上验证键盘、鼠标、分栏和界面往返。仍需在真实 X11、Wayland 和 macOS 桌面验证窗口焦点、反复切换及输入法表现。

### 7.3 后续版本建议

1. 汇总第 7.2 节的真机反馈。下一版本选定程序提交后，重新验证配置保护和桌面交互并完成目标平台验收。
2. 另行评估 Linux 和 macOS 的 SSH 远端自动部署。扩展 `FORK_PUBLISHED_ASSET_KEYS` 前先验证远端能按精确版本下载和安装目标架构的可执行文件。
3. 在 Linux 和 macOS 上补齐并验证 `#[cfg(unix)]` 路径中剩余英文诊断的中文翻译。

### 7.4 长期按需演进项

- **定期合并上游更新**：按需从 `origin/master` 同步上游 `herdr` 新特性与修复至 `hmux`，依托三平台 CI 验证无回归。
- **GUI 进阶特性**（暂不急于提前设计）：`herdr --remote <host> --gui` 支持、Kitty 位图图形协议渲染；仅在 4K 高刷大输出场景实测到 `softbuffer` CPU 瓶颈时，再考虑替换像素提交层为 `wgpu`。
