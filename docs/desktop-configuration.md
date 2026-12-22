# 桌面配置管理

macOS 的入口为「启动配置」，Windows 的入口为「桌面配置」。运行时为现有 Tauri / Rust，不要求用户安装 Node.js 或 npm 版 Codex。

## 配置和代理同时启动

点击「启动此配置」后，Codex 会使用所选目录作为 `CODEX_HOME`。「使用已保存的代理」默认勾选，启动时会同时传入 `HTTP_PROXY`、`HTTPS_PROXY`、`ALL_PROXY` 和 `NO_PROXY`。你可以独立选择配置目录和代理，原有指令和外部 codex-purge 配置保持不变。

启动必须再次确认，后端在关闭旧会话之前重新核对安装、配置版本和代理设置。未保存的编辑会阻止启动。取消确认不会重启 Codex。取消勾选后，新启动的 Codex 不使用 Guard 提供的代理地址，系统代理设置保持不变。启动回执分别记录配置目录和是否注入代理，不能把未启用代理的会话显示为代理启动。

仅「保存配置」仍不会重启；只有明确确认「启动此配置」才会替换已验证的现有会话。外部受管配置虽禁止写入，但允许按原样启动并同时使用代理。

Windows 本地重新打包可运行 `npm run package:local`：输出独立的 EXE、NSIS、MSI、便携 ZIP 与校验文件，位于 release-artifacts/local-<版本>-<时间>。本地包不生成自动更新签名，也不修改正式发布的公钥配置。

## macOS

- 在「代理」中可选择 `ChatGPT.app` 或 `Codex.app`。自动发现会检查系统与用户的「应用程序」目录、当前用户的运行实例，以及 macOS 根据应用标识 `com.openai.codex` 找到的安装。
- 在所选应用的 `Contents/Resources` 内依次查找 `codex-cli/CodexCLI.app/Contents/MacOS/codex`、`codex-cli/bin/codex`、`codex`。兼容性检查在临时目录运行内置 CLI。
- 可在「启动配置」中使用系统文件选择器选取目录。启动时目录必须已存在，也可先通过保存配置创建目录。单独点击「代理」中的启动按钮不会指定该目录。
- 「代理」和「启动配置」均通过 macOS 打开所选应用。系统会向 ChatGPT 或 Codex 核对麦克风权限，Guard 无需使用麦克风。若升级前已经打开了 Codex，请先保存工作，再用原来的启动配置重新启动一次。
- 代理变量以大写和小写两种形式传给新应用。Guard 会核对系统返回的进程编号、所属用户、程序路径和启动时间。退出请求超时会中止重启。
- 配置快照在 `~/Library/Application Support/Codex Guard/desktop-config/` 中按目录与操作分别保存。替换现有配置会保留文件权限，新文件仅供当前用户读写。

## 使用范围

- 自动复用代理启动器的桌面安装发现和手动路径选择，定位同一安装的内置 CLI（Windows 上为 `resources/codex.exe`）。
- 配置目录按手动选择、Guard 继承的 `CODEX_HOME`、当前用户 `.codex` 依次确定。界面明确显示来源，**不声称它就是运行中桌面的实际数据目录**。
- 仅编辑用户配置中的 `developer_instructions`、`model_reasoning_effort`、`approval_policy`、`sandbox_mode`。未明确选择的项、项目文件、提供商凭据和其他表保持不变。
- 同一配置目录可能供 CLI 和桌面端共用。不会创建或接管全局 shim，不修改 WindowsApps、app.asar、Codex 二进制或项目 AGENTS.md。
- 检测到 codex-purge 的受管配置块时禁止接管写入；需先由原工具恢复。
- 不自动停止或重启桌面应用。保存后可在方便时重开 Codex 并创建新会话。云端编排、会话覆盖、项目覆盖与组织要求仍需单独确认。

## 指令增强与会话生效检测

在「指令与运行配置」里选择「执行与验证」「故障排查」或「代码审查」。预设追加到原有自定义指令末尾，只有预览并确认后才会写入用户配置。切换预设会替换上一个完整预设。选择「关闭」只移除完整的预设段。如果手动改过增强段，自动替换会停用以保护修改。可继续编辑全文或从快照恢复。

指令增强仅使用 `developer_instructions`。选择预设不会改变操作确认、文件访问范围、系统指令、安装包或其他项目的 AGENTS.md。请在新会话发一条消息，然后点击「检测当前会话」。

- **选择会话**　Mac 上会检查所选应用内置 CLI 当前打开的会话文件。优先匹配启动 Guard 时继承的会话 ID。没有 ID 且只发现一个打开的会话时，自动核对该记录。多个会话同时打开时，按项目、时间和 ID 选择，也可输入完整 ID。打开的文件不一定对应前台标签页。Windows 和无法定位进程时可手动选择本地记录。
- **核对指令**　将已保存的完整指令与本轮明确记录的指令或开发者消息正文比对。用户消息、工具输出、部分文字相同均不计为匹配。此前上下文存在、本轮没有直接证据、压缩前曾出现、未配置和明确不一致分别显示。上下文压缩或回退后重新判定。记录缺失不能作为未生效的证明。
- **核对运行参数**　逐项比较所选记录最近一轮的推理强度、操作确认与文件访问范围。值一致只能说明记录与文件相符，无法判断具体来自哪一层。检测结果附时间，发送新消息或切换会话后需再次检查。
- **本地读取范围**　操作时读取所选目录下 `sessions/YYYY/MM/DD` 的会话文件头和所选记录，列表优先显示已打开的会话及最近记录。检测不上传对话、不发起模型请求，不把对话正文写入日志或返回界面。单条记录超过 8 MiB、文件超过 192 MiB、格式损坏或检测期间配置改变时停止判定。

## 侧边栏项目排序

在「设置 → Codex 侧边栏」中，先核对目录和活动顺序，再开启自动排序或点「立即排序」。自动排序只管理一个目录。要切换目录，先关闭开关，再从启动配置中选择新目录并启用。Guard 运行时每 30 秒同步一次，关闭窗口后如已退出 Guard，下次打开时继续。没有登录启动项，也不会自动重启 Codex。

- 每个项目取未归档、非子任务的最新对话活动时间。优先使用明确的项目归属，缺少归属时按最近的项目根目录匹配。无对话的项目排在最后，同一时间保持原有相对顺序。
- 使用 Codex 本地数据库中的项目与对话元数据，不读取聊天正文，不调用模型。只读访问 `state_5.sqlite`，在 `.codex-global-state.sqlite` 中只更新 `project-order` 和 `unified-sidebar-project-order-v1`。两个列表在同一事务中更新，只替换普通本地项目的位置。若检测到侧边栏被同时编辑，本轮不会覆盖修改。
- 这个功能依赖桌面版的本地存储格式。无法确认账户、项目归属列表或排序格式时，Guard 会停止写入。若 Codex 当前窗口没有重新加载已保存的顺序，可先在 Guard 查看活动顺序，完成任务后再重新打开 Codex。
- Guard 在应用数据目录的 `sidebar-sort.json` 保存开关、目标目录、账户标识摘要、原始项目 ID 顺序和最近调整时间。关闭开关不会还原当前顺序。选择「恢复原顺序」会关闭自动排序，恢复仍在普通分区的原项目相对顺序，保留新项目、置顶和自定义分区。再次开启会以当时的列表为新的备份。

也可用可执行文件的 `--sidebar-sort` 参数。子命令 `status` 预览，`once` 单次排序，`enable` 开启并执行，`disable` 关闭，`restore` 恢复。未打开 Guard 窗口时，可以在启用后运行 `watch` 以前台进程持续检查，关闭开关或终止进程即可停止。Windows 发行版默认不分配终端，建议从设置页操作。

## 状态证据

1. **实例**：依据桌面安装和进程路径识别实例。Windows 限当前会话，Mac 限当前用户。
2. **文件**：区分缺失、格式错误、无法读取、外部受管；不把错误当成健康。
3. **引擎兼容性**：由选中安装的内置 CLI，在临时 CODEX_HOME 中执行 `initialize` / `config/read`。只复制四个允许的配置项（高级值也参与类型检查），字符串值逐项读回比较；不复制其他配置项、凭据、登录、MCP、插件、提供商或其他用户目录内容。清空继承环境中的 API 密钥与代理。
4. **会话**　兼容性检查仍返回 `active_session_verified: false`。独立的会话检测使用本地记录，无法证明模型一定遵循指令或云端任务已采用同一组参数。

版本探测最多 5 秒，配置 RPC 最多 15 秒。限制输出大小；Windows 检测进程置于 kill-on-close Job Object 中，完成或超时后关闭。此过程不调用模型。

## 写入与恢复

应用和恢复均需独立预览与确认。后端重新确认目标 CLI 身份（路径、大小、修改时间）和原文件 SHA-256，兼容性检查后再次验证目标，并在最终提交前重新检查文件版本。

Windows 在 `%LOCALAPPDATA%\CodexBootGuard\desktop-config\<目录标识>\<操作编号>\` 下保存：

- `entry.json`：操作类型、目标目录、变更键、前后哈希、`prepared` / `committed` 阶段。
- `before.toml` / `after.toml`：存在时保存原始字节；文件缺失与空文件分别记录。

先保存并核验快照，再以同目录临时文件原子替换配置。Windows 使用 ReplaceFile 保留原目标的 DACL，文件占用时有限重试。跨 Guard 进程使用独立配置操作锁。预览与写入间文件发生变化则拒绝，不覆盖并发编辑；非协作外部编辑器在最终检查与系统替换之间仍存在极小的竞态窗口。

- 当前文件未变化：字节级恢复，包含原 BOM、CRLF 和格式。
- 当前仅有无关修改：核对本次拥有的配置值后，仅恢复这些键，保留其他表和新增内容。
- 同一配置项有冲突：拒绝恢复，保留当前文件与全部快照，不静默覆盖。
- 重复应用相同配置：不产生新快照、不覆盖所有权记录。
- 写入后记录提交中断：保留 prepared 快照，刷新后可核对并恢复。
- 恢复本身也建立新快照，因此可再恢复。历史显示最近 30 项，不自动删除旧快照。
- 路径中的符号链接、junction/reparse point、越界编号、损坏或哈希不匹配的快照会被拒绝。

备份可能含原文件中的敏感信息，仅留在当前用户本机数据目录，不自动上传或导出。

## 测试

macOS 默认使用 Chrome 运行界面测试。下面的命令会运行真实内置 CLI 的隔离检查和配置往返测试。进程启停测试使用临时构建的测试应用，不会关闭已安装的 Codex。若内置 CLI 路径不同，请使用「启动配置」显示的路径。

```sh
npm ci
npm run build
npm run test:ui
export GUARD_TEST_CODEX_CLI="/Applications/ChatGPT.app/Contents/Resources/codex-cli/CodexCLI.app/Contents/MacOS/codex"
cargo test --manifest-path src-tauri/Cargo.toml --lib -- --include-ignored
./script/build_and_run.sh --verify
```

Windows 测试命令如下。

```powershell
npm ci
npm run build
cargo test --manifest-path src-tauri/Cargo.toml --lib
npm run test:ui

# 显式真实引擎与完整事务测试；用户配置及 Guard 数据均隔离。
$env:GUARD_TEST_CODEX_CLI = (Get-Command codex.exe).Source
cargo test --manifest-path src-tauri/Cargo.toml --lib desktop:: -- --include-ignored --nocapture
Remove-Item Env:GUARD_TEST_CODEX_CLI

npm run build:desktop:debug
npm run test:desktop:native
npm run test:native
```

原生 UI 测试采用临时 CODEX_HOME、WebView2 用户目录与 CDP 端口 19329，验证真实 Tauri IPC、兼容性、取消预览和拒绝路径，不执行确认写入；完整保存/重复应用/并发编辑/恢复由 Rust 的真实桌面事务测试验证。新测试的截图和结果在系统临时目录，不包含真实用户配置。现有原生测试继续使用独立端口 19327。

## 参考与实现取舍

- [codex-purge](https://github.com/bandageok/codex-purge/tree/294f8f9d3dcbee54717dea8cb0eebf25a2b22be1)：配置层思路；未复制默认指令、shim 或二进制修改逻辑。
- [mmparko/dsh-purge](https://github.com/mmparko/dsh-purge/tree/033e6bd1e0f101352b39075ecd0d758ffef26b76)：桌面实例和资源定位的分层思路。
- [DSH 社区版](https://github.com/kingcharleslzy-ai/dsh-purge/tree/126caa2c99297223a7e0e87e604aecfc802f396e)：区分磁盘与运行证据、当前实例范围、事务快照和恢复验证的设计。
- [OpenAI app-server 文档](https://learn.chatgpt.com/docs/app-server)：公开配置 RPC。

本模块为 Rust / React 原生实现，没有直接嵌入上述第三方源码、提示词、补丁或运行时。
