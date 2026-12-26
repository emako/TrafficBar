<p align="center">
  <img src="src/assets/icons/app.svg" width="88" alt="TrafficBar">
</p>


# TrafficBar

<p align="center">
  <a href="https://996.icu/#/en_US"><img src="https://img.shields.io/badge/link-996.icu-%23FF4D5B.svg?style=flat-square" alt="996.icu"></a>
  <a href="https://github.com/emako/TrafficBar/blob/master/LICENSE"><img src="https://img.shields.io/badge/license-Anti%20996-blue.svg?style=flat-square" alt="Anti 996 License"></a>
  <a href="https://github.com/emako/TrafficBar/actions?query=workflow:%22release%22"><img src="https://img.shields.io/github/actions/workflow/status/emako/TrafficBar/release.yml?branch=master&label=Release%20CI&logo=github&style=flat-square" alt="Release CI"></a>
  <a href="https://github.com/emako/TrafficBar/releases/latest"><img src="https://img.shields.io/github/release/emako/TrafficBar.svg?style=flat-square" alt="GitHub release"></a>
  <img src="https://img.shields.io/badge/platform-Windows-0078D6?style=flat-square&logo=windows&logoColor=white" alt="Windows">
</p>

[TrafficMonitor](https://github.com/zhongyang219/TrafficMonitor) 的任务栏窗口，用 Rust + GPUI 重写：同样常驻任务栏，内存占用比原版低得多。此外支持深色模式、去掉桌面悬浮窗，并可在 Windows 11 开启效率模式进一步压低 CPU 占用。

- 任务栏窗口嵌入 Windows 系统任务栏 Direct2D 高性能绘制。
- 在“选项 → 任务栏窗口设置 → 显示设置”中可同时勾选多个本地固定盘，分别显示已使用百分比、已用空间或可用空间。右键菜单的“显示设置”可调整各盘顺序。悬停可查看各盘的已用、总计和可用空间，无需管理员权限。
- 选项设置、显示设置、更改通知区图标、鼠标提示、历史流量、连接详情、关于、检查更新、插件管理都是 [GPUI](https://github.com/longbridge/gpui-component) 窗口。
- 通知区图标和右键菜单是 Win32 原生实现，菜单跟随系统深浅色。
- 极致混合架构，最终仍是单文件 `TrafficBar.exe` 运行：兼容原版 C++ 插件；硬件监控嵌入 [LibreHardwareMonitorLib](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor) C# 组件库，启动时从内存加载，运行目录不额外散落 DLL。

## AI 额度

右键任务栏上的 TrafficBar，打开「显示设置」。每个来源的「额度汇总」和分项都能单独勾选、排序，也可以同时显示。只勾分项就会查询对应来源。所有来源默认关闭，同一来源的多个显示项共用一次后台查询，每 5 分钟刷新，额度重置时提前刷新。无需安装或运行 Orca。

- **Cursor** 可分别勾选「套餐总计」「Grok / Auto」「API」和「按需用量」。Grok / Auto 对应 Cursor Models 共享额度，API 对应其他模型。套餐总计直接取自 Cursor，与「额度汇总」的最高已用比例可能不同。
- **Claude、Codex、OpenCode Go、Grok、Kimi、Muse** 可按时段显示。Claude 还支持模型周额度和额外用量，Codex 支持代码审查及接口返回的其他限额。**Copilot** 可分开显示 AIC、聊天和代码补全，**ZCode** 区分额度类型和时段。
- **Gemini、MiniMax、Antigravity** 的模型或分组由账号决定。首次使用请先勾选该来源的「额度汇总」并确定，等查到数据后重新打开「显示设置」，选择具体模型或时段。此时可以取消勾选汇总。其他来源的非标准时段也会按同样方式出现。
- **DeepSeek** 可按币种选择总余额、赠送余额和充值余额。

「额度汇总」保留原有算法，例如 5 小时已用 20%、7 天已用 65% 时显示 65%。在「选项 → 任务栏窗口设置」勾选「显示 AI 额度剩余百分比」后，汇总显示 35%，两个时段分别显示 80% 和 35%。悬停可看各项明细，↻ 后为本地重置时间。套餐未提供的分项显示 `--`。

| 来源 | 本机登录或配置 |
| --- | --- |
| Claude | Claude Code 登录、`CLAUDE_CODE_OAUTH_TOKEN` 或 OpenCode 的 Anthropic OAuth |
| Codex | Codex 的 ChatGPT 登录，支持 `CODEX_HOME` |
| Gemini | Gemini CLI 登录或 OpenCode 的 Google OAuth |
| OpenCode Go | OpenCode 的 Go 密钥或 `OPENCODE_API_KEY` |
| MiniMax | `MINIMAX_API_KEY`、国内站 `MINIMAX_CN_API_KEY` 或 OpenCode 对应密钥 |
| Grok、Muse | 已登录且提供 `usage --json` 的 CLI |
| Antigravity | 已登录且提供 `agy usage --output-format json` 的 CLI |
| Cursor | Cursor CLI 或 Cursor 桌面版登录 |
| Copilot | GitHub CLI 登录或 Copilot CLI 的本机额度缓存 |
| Kimi | Kimi Code CLI 默认站点登录 |
| ZCode | ZCode CLI 配置中的 GLM Coding Plan 密钥、`ZAI_API_KEY` 或 `ZHIPUAI_API_KEY` |
| DeepSeek | `DEEPSEEK_API_KEY` 或 OpenCode 的 DeepSeek 密钥 |

看到 `--` 时，请检查对应客户端的登录状态、套餐和网络。登录过期后请在原客户端续签。CLI 需在 PATH 中或位于用户目录下的 `.local/bin`。修改环境变量后需重新启动 TrafficBar。TrafficBar 不把令牌或密钥写入配置文件和日志。

## 截图

<p align="center">
  <img src="branding/screenshot_001.png" alt="任务栏窗口：上行下行网速、CPU、内存和温度"><br>
  <sub>任务栏窗口</sub>
</p>

<p align="center">
  <img src="branding/screenshot_002.png" width="283" alt="右键菜单：网络连接、历史流量、显示设置、插件和选项"><br>
  <sub>右键菜单</sub>
</p>

<p align="center">
  <img src="branding/screenshot_003.png" width="760" alt="选项设置的任务栏窗口设置：颜色、字体、显示项目和单位"><br>
  <sub>选项设置 · 任务栏窗口设置</sub>
</p>

<p align="center">
  <img src="branding/screenshot_004.png" width="760" alt="选项设置的常规设置：更新、语言、管理员运行、效率模式、开机启动和通知"><br>
  <sub>选项设置 · 常规设置</sub>
</p>

## 构建

需要 MSVC 工具链（Visual Studio 生成工具，含 Windows SDK）、Rust stable、[.NET SDK 10+](https://dotnet.microsoft.com/download)，以及 [.NET Framework 4.7.2](https://dotnet.microsoft.com/download/dotnet-framework)。

支持的 Rust target：

| Target | 说明 |
| --- | --- |
| `x86_64-pc-windows-msvc` | 常规 x64 默认宿主 |
| `aarch64-pc-windows-msvc` | Windows on Arm 原生 ARM64；需在 Visual Studio Installer 勾选 **MSVC C++ ARM64 生成工具**（`Microsoft.VisualStudio.Component.VC.Tools.ARM64`，提供 `Hostx64\arm64\cl.exe`）与 Windows 11 SDK |

```powershell
# x64：
cargo build --release
# ARM64：
rustup target add aarch64-pc-windows-msvc
cargo build --release --target aarch64-pc-windows-msvc
```

## 安装包

同样需要 .NET SDK 10+ 用于全局工具 `vpk`。在仓库根目录执行：

```powershell
# x64：
cargo setup
# ARM64：
cargo setup -- -Target aarch64-pc-windows-msvc
```

（等价于 `.\setup.ps1` / `.\setup.ps1 -Target …`。）

脚本会先 release 编译，再用 [Velopack](https://docs.velopack.io/) 把 `TrafficBar.exe` 打成安装包，输出到 `target\publish\`：

安装包文件名里的版本取自 `Cargo.toml`。当前版本的发布文件是：

| 文件 | 用途 |
| --- | --- |
| `TrafficBar-1.2.5-x64.exe` | x64 一键安装（当前用户，`%LocalAppData%\TrafficBar`） |
| `TrafficBar-1.2.5-x64.msi` | x64 MSI，当前用户安装 |
| `TrafficBar-1.2.5-x64.zip` | x64 Velopack 便携包（含 `Update.exe`） |
| `TrafficBar-1.2.5-single-x64.zip` | x64 单文件绿色版，仅 `TrafficBar.exe` |
| `TrafficBar-1.2.5-arm64.exe` / `.msi` / `.zip` / `single-arm64.zip` | 同上，原生 ARM64（Windows 11 on Arm） |
| `releases.win-x64.json`、`releases.win-arm64.json`、`*-full.nupkg`（及可选 delta） | 程序内「检查更新」用的更新源（channel 与 runtime 同名：`win-x64` / `win-arm64`） |

发布到 GitHub / Gitee Release 时请附上上述安装包与更新源文件。安装包目前未代码签名，SmartScreen 可能拦截。

`packId` 固定为 `TrafficBar`，请勿更改，否则已安装用户无法收到后续更新。

## 温度监控

温度监控依赖 [LibreHardwareMonitorLib](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor)，需要管理员权限。在“选项设置 > 常规设置 > 硬件监控”中勾选要监控的硬件。

未以管理员身份运行时，温度相关的项目和选项后面会显示红色的 `!`，任务栏上对应的数值也显示 `!`；可以在右键菜单中选择“以管理员身份重新启动”。

## 效率模式

可在“选项设置 > 常规设置”中开启。会降低本进程优先级并启用 EcoQoS，任务管理器会显示绿叶；仅 Windows 11 生效。

## 插件

兼容原版 **x64** C++ 插件（仅 x64 主程序）。直接运行时，dll 放在程序目录的 `plugins` 文件夹。用安装包装上之后改放到 `%AppData%\TrafficBar\plugins`：安装包重装会删掉整个 `%LocalAppData%\TrafficBar`（含 `Update.exe` 旁的文件），放在 Roaming 里才不会丢。程序内更新本来就不会动这个目录。启动时会把安装目录、`current`、`app-*` 以及安装包重装时留下的旧目录里的插件搬过来。插件项目只显示插件提供的标签和数值文本，不调用插件自绘（`DrawItem` / `DrawItemEx`）；插件的鼠标、键盘事件、命令和选项对话框照常转发。

Windows on Arm 使用 **原生 ARM64** 安装包；原生 ARM64 进程不能加载原版 x64 插件 DLL。

## 数据和配置

默认保存在 `%AppData%\TrafficBar`（`config.ini`、`history_traffic.dat`）。只有便携版（没有 `Update.exe` 的 zip）能改成保存到程序目录，对应程序目录下 `global_cfg.ini` 的 `portable_mode = true`。安装版会忽略这个选项，并把它改回 AppData。

## 许可证

[Anti 996 License](LICENSE)

## 更新日志

[CHANGELOG.md](CHANGELOG.md)

