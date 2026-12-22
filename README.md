# Codex Guard

Codex Guard 可以在 macOS 和 Windows 上管理 Codex 的启动配置和代理。Windows 10 / 11 还支持安装诊断、启动路径修复。两个平台均支持应用内更新。

应用标识为 `com.codexbootguard.desktop`。Windows 继续使用 `%LOCALAPPDATA%\CodexBootGuard`，兼容已有配置与日志。

技术栈：Tauri 2、React、TypeScript、Vite、Rust。Mac 版 **0.5.5**，Windows 版 **0.5.2**。

## 在 Mac 上使用

[下载 Mac 版（Apple 芯片，DMG）](https://github.com/Hessel2333/codex-guard/releases/download/v0.5.5-macos/Codex-Guard-0.5.5-macos-arm64.dmg) · [ZIP 备用下载](https://github.com/Hessel2333/codex-guard/releases/download/v0.5.5-macos/Codex-Guard-0.5.5-macos-arm64.zip) · [版本说明及 SHA-256 校验文件](https://github.com/Hessel2333/codex-guard/releases/tag/v0.5.5-macos)

打开 DMG，在访达中将 **Codex Guard.app** 拖入 **Applications（应用程序）**，推出磁盘映像，然后从「应用程序」打开。当前版本使用本地签名，尚未经过 Apple 公证，macOS 可能会阻止首次打开。也可以在本机从源码构建。

**旧版更新报只读错误（Read-only file system / os error 30）** 时，先退出 Guard，保留正在运行的 Codex。在访达中将下载或解压得到的 Guard 拖入「应用程序」，从新位置打开后再次检查更新。也可以直接用上面的 DMG 替换旧版。已保存的代理和配置目录会保留。

**设置 → 应用更新** 支持手动检查和自动检查。默认启动时检查一次，运行期间每 6 小时检查一次。发现更新后会显示版本说明，确认后才会下载安装。Guard 会校验更新包签名，安装后重启自身，保留 Codex 会话。Mac 版 0.5.2 的本地试用包需要手动替换一次。

### 从源码构建

首次构建需安装 Xcode 命令行工具、Node.js、npm 和 Rust。进入项目根目录运行以下命令，脚本会构建并打开本地签名的应用。

```sh
./script/build_and_run.sh --verify
```

以后可直接打开 `src-tauri/target/release/bundle/macos/Codex Guard.app`。签名与后续发布流程见 [Mac 版更新说明](docs/release-signing.md#macos)。

### 使用启动配置和代理

1. 打开「代理」，确认 HTTP / HTTPS、ALL_PROXY 和绕过代理的地址。默认使用本机 7890 端口。可以点「检查代理端口」分别测试两处 TCP 连接，改动后点「保存设置」。端口连通并不能确认代理协议、认证或外网访问成功。
2. 打开「启动配置」，核对配置目录（通常是 `~/.codex`）。需要独立配置时，可在「选择其他配置目录」中选择已有文件夹。新目录可能需要重新登录。更改指令或运行偏好后先预览，确认后才写入并备份。
3. 在「启动配置」中勾选「使用已保存的代理」，点击「启动此配置」即可同时指定配置目录和代理。只需用代理启动时，也可直接在「代理」页操作。启动或重启可能中断现有任务，请在确认前保存工作。

Guard 自动查找包含 Codex 的 `ChatGPT.app` 和旧版 `Codex.app`。找不到时可在「代理」里手动选择。仅管理当前用户、与所选应用主程序路径匹配的进程。通过「代理」或「启动配置」退出前会复核进程启动时间，这两个页面不会直接结束独立 CLI 或辅助进程。若桌面应用无法正常退出，Guard 会提示手动处理。

Mac 版通过系统打开所选应用，并将大写和小写两套代理变量传给新启动的 Codex。取消勾选后，两套代理变量的值均为空。系统代理保持不变。使用旧版启动器的用户可以在「代理」查看其日志，Guard 不执行或自动导入旧版的 `config.env`。

### 清理残留指针（Mac 版）

电脑或浏览器操控结束后，若屏幕上还留着额外的鼠标指针，打开 **诊断与修复**，点「刷新」。确认所有操控任务都已结束，再点「清理残留指针」。任务进行时也会显示虚拟指针，单凭数量无法判断任务是否已结束。

- 手动清理会请求对应的电脑操控辅助服务退出，可能中断共享该服务的其他操作。Codex 和浏览器保持打开。清理后会重新检查。
- 「退出 Codex 后自动清理残留指针」默认关闭。开启后，Guard 运行期间每 30 秒检查一次。仅当辅助服务的父进程已退出、未检测到相关客户端，且连续两次检查的可见指针相同时，才会尝试清理。Codex 仍打开时请使用手动清理。
- 切回 Guard 会重新检测当前用户的 OpenAI 签名服务拥有的指针窗口。切换应用时指针可能隐藏，隐藏窗口仅支持手动清理，其存在本身不能证明有残留。Guard 不截屏，不读取对话。指针移动、进程更换、签名无法核验或存在多个目标服务时，清理会停止。未匹配的网页指针和系统鼠标不在处理范围内。

### 后台进程与能耗（Mac 版）

打开 **诊断与修复 → 后台进程与能耗**，查看 Codex 桌面版和 CLI 关联的进程。按运行时间、CPU、内存、每秒唤醒次数或估算功率排序，也可以搜索进程名、工作目录名、PID 或 TCP 监听端口。筛选「运行满 1 小时」「同名工具」可以定位长时间运行的服务。不同任务可能使用同名工具，建议结合资源占用和工作目录判断。

- 默认只采样一次。勾选「每 5 秒刷新」可连续观察，切到后台或打开确认框时暂停。功率是 macOS 提供的进程能量计数在约 1 秒内的平均值，无法反映整机耗电或长期趋势。无法读取的指标显示为「—」，不计入汇总。休眠列表覆盖整台 Mac。
- 「仅项目匹配」列出已脱离原启动进程、工作目录与当前配置下未归档会话的项目目录相同的部分工具。这些进程也可能由其他应用启动，不计入 Codex 汇总。Guard 只在本机读取项目路径，不读取对话内容。
- 要清理单个服务，点「结束」，核对 PID、目录和端口后确认。只允许请求当前用户的部分 Node、Python 等工具正常退出。主程序、有子进程的工具和仅项目匹配但没有监听端口的工具均仅供查看。Guard 会复核进程身份并重新检测，不会自动清理、批量结束或强制退出。

## 指令增强与会话核对（Mac 版 0.5.4）

在「启动配置」的「指令与运行配置」里选择预设，预览并保存。在新会话中发送消息后，点击「检测当前会话」，可查看最近一轮的自定义指令匹配情况、推理强度、操作确认和文件访问范围。多个会话同时打开时请核对项目和会话 ID。详见[检测范围与限制](docs/desktop-configuration.md#指令增强与会话生效检测)。

## 功能说明

### 按对话活动排列项目

在 Mac 版的 **设置 → Codex 侧边栏** 中开启「按最近对话活动自动排列项目」。Guard 运行时每 30 秒检查一次。最近有对话的本地项目排在前面，置顶项目、ChatGPT 项目和自定义分区保持原位。在 Codex 中改用手动排序后，Guard 会暂停自动调整。

展开「查看活动顺序」可核对最近对话时间。Codex 可能缓存当前窗口的列表，若顺序未刷新，可在任务完成后重新打开 Codex。关闭开关会保留当前顺序，「恢复原顺序」会同时关闭自动排序。详见[排序与恢复](docs/desktop-configuration.md#侧边栏项目排序)。

### 启动健康检测（Windows）

- 原生 Windows PackageManager 查询当前用户 OpenAI.Codex，按四段数字版本选择最新 main package。
- 查看安装位置、PackageFullName、PackageFamilyName、bundled CLI 大小/修改时间/可读性及可获取的文件版本。
- 从 HKCU 持久化用户环境读取 CODEX_CLI_PATH，并与当前版本 bundled CLI 路径比较。
- Overview、Diagnostics、Refresh、浅色/深色/跟随系统设置。

### 桌面配置管理

「桌面配置」（Mac 上为「启动配置」）页面可核对桌面程序、内置引擎和配置目录，编辑用户级自定义指令、推理强度、操作确认与文件访问范围。先预览，再使用同一安装的内置 app-server 进行隔离兼容性检查；确认后自动备份并写入，不要求额外安装 Node.js 或 npm CLI。

「启动此配置」支持同时勾选「使用已保存的代理」：所选 CODEX_HOME 与代理环境一起传入新进程，现有指令配置保持原样。配置与代理不是二选一；实际重启前会单独确认。Windows 上运行 `npm run package:local` 可生成本地 EXE、安装包和便携 ZIP，不需要自动更新签名私钥。

支持逐项恢复、原文件字节级恢复、保留无关编辑、冲突拒绝和中断快照诊断。重复应用不覆盖已有状态。不会修改桌面安装包、全局启动器或项目 AGENTS.md；外部 codex-purge 受管块不会被静默接管。配置目录可能与 CLI 共用，界面会明确提示。

兼容性检查不调用模型、不证明运行中会话或云端任务已生效，也不会自动重启 Codex。实现边界、备份位置和测试命令见[桌面配置管理](docs/desktop-configuration.md)。

### 一键修复启动路径（Windows）

运行概览提示“建议修复启动路径”时，点击“一键修复路径”，确认旧路径和目标路径后，将当前用户 `HKCU\Environment\CODEX_CLI_PATH` 持久化为最新已安装 Codex 的内置 CLI 路径。无需管理员权限。

后端重新检测安装包与文件，并拒绝过期确认、缺失或不可读的 CLI，以及无法读取的环境变量。写入后读回核验、通知 Windows 环境变更，再重新检测健康状态。写入失败或后续核验失败会显示实际错误。

修复不会关闭 Codex；已运行的 Codex 和终端需重新打开，必要时注销后登录。路径已经正确时无需修复。代理启动仍可为新进程单独提供正确路径。

### Proxy Launcher（Windows）

已把 `D:\Codes\codex\_proxy` 原有脚本功能移入 Tauri 应用的 **Proxy Launcher** 页面，使用 Rust / Windows 原生 API 实现。原目录保持不变，运行新应用不依赖该目录或 PowerShell 脚本。

| 原功能 | Tauri 中的入口 |
| --- | --- |
| 普通代理启动 start | Launch with proxy |
| 管理员代理启动 | Administrator launch，确认后由 Windows 请求 UAC |
| restart | Restart，关闭已验证会话后以代理配置重新启动 |
| stop | Stop Codex，确认后先请求正常关闭，再结束仍存活的目标进程 |
| status | Processes，显示 PID、路径、启动时间及是否归本应用管理 |
| log | Proxy logs，实时查看新日志或 Original launcher 原日志 |
| 创建/刷新快捷方式 | Create / refresh shortcuts，普通 P 图标及管理员 A 图标 |
| CODEX_HTTP_PROXY / CODEX_ALL_PROXY / CODEX_NO_PROXY | 可编辑并保存的代理设置 |
| CODEX_APP | Desktop executable override |

默认配置与旧脚本一致：

```text
HTTP_PROXY / HTTPS_PROXY = http://127.0.0.1:7890
ALL_PROXY                = socks5://127.0.0.1:7890
NO_PROXY                 = localhost,127.0.0.1,::1
```

首次没有保存配置时，读取启动 Boot Guard 进程继承的 CODEX_HTTP_PROXY、CODEX_ALL_PROXY、CODEX_NO_PROXY、CODEX_APP；保存后以应用配置为准。

代理变量通过 Rust Command 的子进程环境传入，Windows 环境变量名不区分大小写。不修改系统代理、不启用 TUN、不写全局 HTTP_PROXY。若桌面程序旁的 resources/codex.exe 存在，也会把这一 CLI 路径传给新进程，避免继承旧路径；代理启动本身不会改用户 CODEX_CLI_PATH，持久化修改由运行概览中的一键修复完成。

启动和重启都可能关闭现有 Codex，会先展示确认框。原生后端也拒绝没有确认的停止/启动请求。只管理当前 Windows 会话中，路径匹配选定桌面 EXE 或其 resources 子目录的相关进程；无法验证的进程不会按名称强制结束。退出前再次验证进程路径及创建时间，防止 PID 被复用。

管理员启动仅提升同一 EXE 的短生命周期 helper，主界面保留原权限；helper 在创建 WebView 前处理请求。UAC 必须使用同一个 Windows 账户，取消/失败会返回实际错误。快捷方式先打开相应启动确认框，再执行；原脚本创建的快捷方式不被替换。

## 数据和日志

macOS 使用 `~/Library/Application Support/Codex Guard/` 保存代理设置（`proxy-settings.json`）、日志（`proxy.log`）、启动记录和配置备份（`desktop-config/`）。代理地址中的密码会随设置保存在本机文件中。旧日志 `~/Library/Logs/codex-proxy-launcher.log` 仅供查看，分享日志前请检查敏感信息。

Windows 使用以下路径。

```text
%LOCALAPPDATA%\CodexBootGuard\proxy-settings.json
%LOCALAPPDATA%\CodexBootGuard\proxy.log
%LOCALAPPDATA%\CodexBootGuard\proxy.previous.log
%LOCALAPPDATA%\CodexBootGuard\proxy-last-launch.json
```

旧脚本日志只读显示：`%LOCALAPPDATA%\codex-proxy\codex-proxy.log`。

日志每次读取最近 64 KiB；新日志超过 512 KiB 时轮转。应用操作使用跨进程文件锁，JSON 先写临时文件再替换。新日志不记录代理密码。

## Windows 下载和安装

### 应用更新（0.4.0）

在“设置 → 应用更新”中手动检查、查看新版说明、下载并安装更新。默认启动后检查一次，运行期间每 6 小时检查，可关闭自动检查。自动检查只提示，不会自动安装。

更新完成后首次启动弹出当前安装版本的更新内容；关闭后不再重复显示，也可以在设置中再次查看。更新说明随安装包分发，离线可看。首次安装同样显示当前版本说明。

0.5.0 及更早版本需手动安装 0.5.1 或更新版本一次，完成更新签名链迁移；之后可应用内更新。更新安装会关闭 Codex Guard，安装器默认重启应用。便携版使用更新功能会启动安装程序，转为安装版。

从 [GitHub Releases](https://github.com/Hessel2333/codex-guard/releases/latest) 下载 Windows x64 版本：

- `*-setup.exe`：交互式安装程序，推荐普通用户使用。
- `*.msi`：Windows Installer 安装包。
- `*-portable.zip`：解压后运行 `codex-guard.exe`，需要已安装 Microsoft Edge WebView2 Runtime。
- `SHA256SUMS.txt`：发布文件的 SHA-256 校验值，可用 PowerShell `Get-FileHash -Algorithm SHA256 <文件路径>` 核对。

支持 Windows 10 / Windows 11。当前发布文件未进行代码签名。

## Windows 运行和构建

直接运行：`src-tauri\target\release\codex-guard.exe`。

本地构建需要 Node.js、Rust MSVC 工具链和 Visual Studio C++ Build Tools；运行需要 WebView2 Runtime。

```powershell
npm ci
npm run tauri dev
```

仅 `npm run dev` 是浏览器预览，系统检测和代理操作需要桌面运行时。

```powershell
cargo check --manifest-path src-tauri/Cargo.toml
npm run build
cargo test --manifest-path src-tauri/Cargo.toml --lib
npm run test:ui
npm run build:desktop:debug
npm run test:native
npm run tauri build -- --no-bundle
```

生成安装包：

```powershell
npm run tauri build
```

安装包输出到 `src-tauri/target/release/bundle/`，便携 EXE 位于 `src-tauri/target/release/codex-guard.exe`。

### 发布带签名的更新

**0.5.0 及更早版本需手动安装 0.5.1 或更新版本一次，以迁移更新签名链；之后可应用内更新。** 本机加密建钥、备份与发布命令见[签名发布说明](docs/release-signing.md)。

```powershell
npm run release:windows
npm run release:verify
```

更新 `src/release.json` 的版本和更新说明，并同步 package.json、package-lock.json、Cargo.toml、Cargo.lock、tauri.conf.json 版本。公钥固定在 Tauri 配置中，后续版本必须使用同一私钥签名。

```powershell
npm run release:windows
```

脚本生成 `release-artifacts/v<版本>/` 下的安装包、签名、`latest.json`、校验文件和发布说明。发布 GitHub Release 时必须同时上传安装包、`.sig` 和 `latest.json`，并设为最新正式版本。私钥保存在项目外，应安全备份；不能提交到 Git。更新器签名与 Windows Authenticode 代码签名不同。

验证最终 Release：

```powershell
$env:GUARD_EXE = 'src-tauri/target/release/codex-guard.exe'
npm run test:native
Remove-Item Env:GUARD_EXE
```

`test:native` 使用独立 WebView2 测试目录和临时 CDP 端口 19327。它读取本机真实状态、验证拒绝未确认命令并取消启动确认框，不结束真实 Codex。代理启动/重启/停止的原生生命周期由 Rust 测试在临时目录中的小程序验证；Windows .lnk 快捷方式也在临时目录验证，不改真实桌面。

项目使用各平台默认的 npm 脚本环境。Windows 发布脚本显式调用 PowerShell。所有系统逻辑位于 `src-tauri`，React 不拼接或执行 PowerShell。

## 代码结构

```text
src/components/             Overview / Diagnostics / ProxyLauncher / Settings / ConfirmDialog
src/lib/                    类型化 Tauri invoke 接口
src-tauri/src/windows.rs    AppX、用户环境与文件只读检测
src-tauri/src/model.rs      健康规则
src-tauri/src/proxy/        配置、启动、进程、UAC、快捷方式、日志
src-tauri/src/proxy_commands.rs
                           异步 Tauri command
src-tauri/test-fixtures/    无害子进程测试探针
```

更多内容：[架构](docs/architecture.md)、[代理功能验收](docs/proxy-verification.md)。

计划任务、更新后自动修复、完整 Repair History 尚未实现。当前支持手动一键修复 CODEX_CLI_PATH。
