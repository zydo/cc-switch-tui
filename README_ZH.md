<div align="center">

## CC-Switch TUI

**通过交互式 TUI 或脚本化 CLI，统一管理 Claude Code、Codex、Gemini、Grok Build、OpenCode、Hermes、OpenClaw 和 Pi。**

[![Version](https://img.shields.io/badge/version-0.1.0-blue.svg)](CHANGELOG.md)
[![Platform](https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-lightgrey.svg)](https://github.com/zydo/cc-switch-tui)
[![Built with Rust](https://img.shields.io/badge/built%20with-Rust-orange.svg)](https://www.rust-lang.org/)
[![License](https://img.shields.io/badge/license-MIT-green.svg)](LICENSE)

[English](README.md) | 中文 | [日本語](README_JA.md)

</div>

---

## 📖 关于本项目

**CC-Switch TUI** 是 [CC-Switch CLI](https://github.com/SaladDay/cc-switch-cli) 的独立维护分支，分叉起点为 **v5.11.4**（`9a2bdf5a`）。CC-Switch CLI 本身又源自最初的 [CC-Switch](https://github.com/farion1231/cc-switch) 桌面项目。本项目不是这两个上游项目的官方发行版。

### 为什么从 CLI 改名为 TUI

上游已经同时提供全屏交互式 TUI 和可脚本化的 CLI 子命令。**本次改名不代表新增或重新实现 TUI，也不意味着移除 CLI。** 两种界面都继承自上游，并继续保留。

选择 `cc-switch-tui`，主要是为了给独立维护和发布的分支提供不同的仓库、命令、软件包及配置命名，避免与上游发生命名冲突，而不是强调上游缺少 TUI。

### 独立安装与数据目录

命令为 `cc-switch-tui`，自身数据默认存放在 `~/.cc-switch-tui/`，仅通过 `CC_SWITCH_TUI_CONFIG_DIR` 覆盖。不会自动读取或迁移 `~/.cc-switch`，也不会回退使用 `CC_SWITCH_CONFIG_DIR`。daemon 运行资源、默认代理端口（15821–15824）及默认远端同步根目录（`cc-switch-tui-sync`）均独立。

**两版仍可能修改同一套编码工具的实际配置文件，不要同时对同一个工具执行切换或代理接管。** 显式导入仍需满足数据格式兼容要求；独立存储不等于自动迁移。

**发布状态：**当前版本 **0.1.0** 尚未发布，尚未创建版本 tag 或 GitHub Release。独立 CI、tag 触发的发布和 Homebrew tap 正在准备；首发前请从源码或 HEAD 公式构建。维护细节见[分叉维护说明](docs/FORK.md)。

**更新日志：** [CC-Switch TUI 的改动](CHANGELOG.md) · [上游历史](https://github.com/SaladDay/cc-switch-cli/blob/v5.11.4/CHANGELOG.md)

---

## 📸 截图预览

以下截图继承自上游，用于展示已有功能，部分界面文字仍使用原项目名称。

<div align="center">
  <h3>首页</h3>
  <img src="assets/screenshots/home-zh.png" alt="首页" width="70%"/>
</div>

<br/>

<table>
  <tr>
    <th>切换</th>
    <th>设置</th>
  </tr>
  <tr>
    <td><img src="assets/screenshots/switch-zh.png" alt="切换" width="100%"/></td>
    <td><img src="assets/screenshots/settings-zh.png" alt="设置" width="100%"/></td>
  </tr>
</table>

## 🚀 快速开始

**TUI 模式（推荐）**
```bash
cc-switch-tui
```
使用全屏界面切换供应商、管理账号、查看会话并检查代理状态。

**命令行模式**
```bash
cc-switch-tui provider list              # 列出供应商
cc-switch-tui provider switch <id>       # 切换供应商
cc-switch-tui use <id>                   # 切换供应商（快捷命令）
cc-switch-tui provider export <id>       # 导出 Claude 供应商为独立 settings 文件
cc-switch-tui provider stream-check <id> # 检查供应商流式健康
cc-switch-tui start claude <id>          # 用指定供应商启动 Claude，不切换全局供应商
cc-switch-tui start codex <id>           # 用指定供应商启动 Codex，不切换全局供应商
cc-switch-tui start codex <id> --shared-sessions # 不同供应商共享持久化 Codex 历史
cc-switch-tui start claude <id> --dry-run # 仅预览启动配置
cc-switch-tui auth list                  # 查看托管的 ChatGPT/Codex OAuth 账号
cc-switch-tui sessions list --all        # 查看历史会话
cc-switch-tui sessions sync-usage --all  # 导入本地会话 token / cost 用量
cc-switch-tui config webdav show         # 查看 WebDAV 同步设置
cc-switch-tui env tools                  # 检查本地 CLI 工具
cc-switch-tui mcp sync                   # 同步 MCP 服务器
cc-switch-tui proxy show                 # 查看代理路由和状态

# 使用全局 `--app` 参数来指定目标应用：
cc-switch-tui --app claude provider list    # 管理 Claude 供应商
cc-switch-tui --app codex mcp sync          # 同步 Codex MCP 服务器
cc-switch-tui --app gemini prompts list     # 列出 Gemini 提示词
cc-switch-tui --app hermes provider list    # 管理 Hermes 供应商
cc-switch-tui --app openclaw provider list  # 管理 OpenClaw 供应商
cc-switch-tui --app grokbuild provider list # 管理 Grok Build 供应商
cc-switch-tui --app pi provider list        # 管理 Pi 供应商

# 支持的应用：`claude`（默认）、`codex`、`gemini`、`opencode`、`hermes`、`openclaw`、`pi`
```

需要在多个终端同时使用不同供应商时，请使用 `cc-switch-tui start`。它只影响由该命令启动的 Claude 或 Codex 会话；`provider switch` 和 `use` 仍会切换全局供应商。在 TUI 的供应商页选中供应商后按 `o`，效果相同。

在 macOS/Linux 上，为 `start codex` 添加 `--shared-sessions`，即可共享当前配置的 Codex 目录中的会话、归档会话和 SQLite 历史索引。各供应商使用该目录下 `.cc-switch-tui-launches/` 中独立、持久化的私有目录；Codex 会通过这些目录记录会话路径，因此请保留它们。不同供应商可以并行运行；同一供应商已有共享实例运行时，会拒绝第二次共享启动。原生 Codex 的会话写锁也会共享，因此切换供应商继续同一会话前，请先退出原会话。登录变更会回写到对应供应商，启动专用配置不会写回供应商设置。支持透传 `--model`、`resume` 和 `fork`；共享模式不支持 `--config`、`--profile` 和 `--oss` 覆盖。

共享启动复用已有的统一 `custom` 供应商标识，不改变全局历史设置。若需纳入旧的官方会话，请使用现有的「统一 Codex 会话历史」设置及其可选迁移。跨供应商继续对话仍取决于上游能否接受原会话内容，包括加密推理内容。默认临时启动和 TUI 的 `o` 快捷键保持原有行为。

完整命令列表请参考「功能特性」章节。

---

## 📥 安装

当前版本 **0.1.0** 尚未发布，不创建版本 tag、独立二进制包或 GitHub Release。目前请从源码或 HEAD 公式构建；首发后脚本下载地址才会生效。

### 从源码构建

**前提条件：**
- Rust 1.91.1+（[通过 rustup 安装](https://rustup.rs/)）

**构建：**
```bash
git clone https://github.com/zydo/cc-switch-tui.git
cd cc-switch-tui/src-tauri
cargo build --release

# 二进制位置：./target/release/cc-switch-tui
```

**安装到系统：**
```bash
# macOS/Linux
sudo cp target/release/cc-switch-tui /usr/local/bin/

# Windows
copy target\release\cc-switch-tui.exe C:\Windows\System32\
```

### Homebrew

权威 formula 位于 [zydo/homebrew-tap](https://github.com/zydo/homebrew-tap)。首个 release 发布前可安装开发源码：

```sh
brew install --HEAD zydo/tap/cc-switch-tui
```

正式 release 发布、稳定版公式生成后：

```sh
brew install zydo/tap/cc-switch-tui
brew upgrade zydo/tap/cc-switch-tui
```

上游 `cc-switch-cli` 是另一个软件包，安装的命令是 `cc-switch`。
Homebrew 安装的版本应通过 Homebrew 更新，不使用内置自更新替换文件。

### 脚本安装（首个 release 发布后）

macOS / Linux：

```sh
curl -fsSL https://github.com/zydo/cc-switch-tui/releases/latest/download/install.sh | bash
```

Windows PowerShell：

```powershell
irm https://github.com/zydo/cc-switch-tui/releases/latest/download/install.ps1 | iex
```

脚本在替换二进制前使用 `checksums.txt` 验证压缩包 SHA-256。
`CC_SWITCH_TUI_INSTALL_DIR` 修改安装目录；显式覆盖使用 `CC_SWITCH_TUI_FORCE=1`。
Unix 脚本支持 `CC_SWITCH_TUI_LINUX_LIBC=glibc`。固定版本时先下载脚本，再执行
`bash install.sh v0.1.0` 或 `pwsh -File install.ps1 -Version v0.1.0`。
首次下载依赖 HTTPS，校验和不能证明已被攻破的发布服务器可信；内置自更新还会验证 minisign 签名。

tag 发布前，各支持平台必须在隔离 CI 中通过真实包安装、版本和补全执行、损坏更新拒绝测试。
main/PR/手动 CI 不创建 tag 或 Release。详见[发布说明](docs/FORK.md)。

---

## ✨ 功能特性

### 🔌 供应商管理

管理 **Claude Code**、**Codex**、**Gemini**、**Grok Build**、**OpenCode**、**Hermes**、**OpenClaw** 与 **Pi** 的 API 配置。Grok Build (xAI) 遵循相同的切换语义：Grok Official 条目保持 `grok login` 的原生 xAI OAuth 不受影响；第三方供应商只把选中的 `[model."<name>"]` 档案和 `[models].default` 写入 `~/.grok/config.toml`，保留全局设置、其它自定义模型和 `[mcp_servers]`。

Pi 供应商遵循原生的增量管理模型：是否启用完全取决于 `models.json.providers` 中的成员关系。CC-Switch TUI 不会修改 Pi 的登录凭据或全局默认供应商/模型。
Pi TUI 延续其他应用的表格、表单与快捷键交互，并将预设、系统提示词和 Prompt Templates 分为独立页面。

**功能：** 一键切换、Claude 独立 settings 导出、多端点支持、API 密钥管理、远端模型发现，以及按应用提供的速度测试、流式健康检查等诊断能力。

```bash
cc-switch-tui provider list              # 列出所有供应商
cc-switch-tui provider current           # 显示当前供应商
cc-switch-tui provider switch <id>       # 切换供应商
cc-switch-tui use <id>                   # 切换供应商（快捷命令）
cc-switch-tui provider add               # 添加新供应商
cc-switch-tui provider edit <id>         # 编辑现有供应商
cc-switch-tui provider duplicate <id>    # 复制供应商
cc-switch-tui provider delete <id>       # 删除供应商
cc-switch-tui provider export <id>       # 导出到当前目录 ./.claude/settings.local.json 并供 Claude 自动加载
cc-switch-tui provider speedtest <id>    # 测试 API 延迟
cc-switch-tui provider stream-check <id> # 执行流式健康检查
cc-switch-tui provider fetch-models <id> # 拉取远端模型列表
cc-switch-tui provider export <id> --output ~/.claude/settings-demo.json # 自定义 settings 文件路径
```

### 🔐 托管账号

本地管理 ChatGPT/Codex OAuth 账号，并在供应商配置中复用；也可以通过本地代理将 Codex OAuth 账号作为 Claude Code 供应商使用。

**功能：** 设备码登录、账号列表、默认账号选择、账号移除，以及无需在每个供应商里复制长期 token 的账号绑定。

```bash
cc-switch-tui auth status                # 查看托管账号状态
cc-switch-tui auth login                 # 使用 ChatGPT/Codex OAuth 登录
cc-switch-tui auth login --account-id <id> # 重新认证已有账号，保留供应商绑定
cc-switch-tui auth list                  # 列出已登录账号
cc-switch-tui auth default <account-id>  # 设置默认账号
cc-switch-tui auth remove <account-id>   # 移除账号
cc-switch-tui auth logout                # 清除全部 ChatGPT/Codex 认证数据
```

不带供应商的 `auth` 子命令管理 ChatGPT/Codex 账号，保持向后兼容。相同的操作也按供应商对称提供：

```bash
cc-switch-tui auth codex login           # 等价于 `auth login`（别名：auth openai ...）
cc-switch-tui auth xai login             # 通过设备码流程登录 xAI (Grok)
cc-switch-tui auth xai status
cc-switch-tui auth xai logout            # 清除全部 xAI 认证数据
```

同一 ChatGPT workspace 的不同成员使用独立的本地账号 ID。旧版托管账号升级后需要重新认证：运行 `cc-switch-tui auth list` 获取 ID，再执行 `cc-switch-tui auth login --account-id <id>`；也可以在 TUI 的账号操作菜单选择「重新认证」。请登录原账号对应的 workspace 和用户，原有供应商绑定会保留。

### xAI / Grok OAuth 路由

用一个托管 xAI 账号同时服务 Claude Code 与 Codex，无需把真实 OAuth 凭据写进任何客户端配置：

```bash
cc-switch-tui auth xai login               # 在浏览器中完成设备授权
cc-switch-tui auth xai status

cc-switch-tui --app claude provider add --name "xAI Grok" --id xai-claude --template xai-oauth
cc-switch-tui --app claude provider switch xai-claude
cc-switch-tui --app claude proxy enable    # 启动托管 worker 并接管 live 配置

cc-switch-tui --app codex provider add --name "xAI Grok" --id xai-codex --template xai-oauth
cc-switch-tui --app codex provider switch xai-codex
cc-switch-tui --app codex proxy enable

cc-switch-tui --app claude provider quota xai-claude
cc-switch-tui --app codex provider quota xai-codex
```

两个模板默认模型均为 `grok-4.7`。Codex 模板会发布 Grok 模型目录，且不要求 ChatGPT 登录。额度查询使用同一个绑定的托管账号，只返回周窗口（不虚构 5 小时窗口），也不需要再执行一次 `grok login`。Grok Build Official 在其代理路由开启时也可使用这一托管登录；关闭路由会移除仅在 live 生效的私有模型档案，恢复原生登录状态，且不触碰 `~/.grok/auth.json`。没有托管账号时，原生态官方额度查询可以只读方式读取 Grok 自己的凭据文件。

```bash
cc-switch-tui --app grokbuild provider switch grokbuild-official
cc-switch-tui --app grokbuild proxy enable
grok -p "Reply with exactly GROK-OK; do not use tools."  # 使用路由后的默认模型档案
cc-switch-tui --app grokbuild proxy disable                # 恢复原生配置
```

单独的 `proxy serve` 只启动调试服务器，**不会**改写客户端配置。请优先使用 `proxy enable`；在没有托管会话时也可显式使用 `proxy serve --takeover claude` / `--takeover codex`。真实 OAuth token 只保存在 CC-Switch 的账号存储中（0600）；各 worker 在跨进程锁下刷新。即使修改了供应商中可编辑的 URL 或 API 格式，API 请求也固定发往 xAI 官方地址。更新二进制后，请重启旧的 TUI 会话并先关闭再开启托管路由，让已有 worker 加载新版本。

额度耗尽的账号预期返回 HTTP 403 `personal-team-blocked:spending-limit`。这说明请求已携带凭据到达 xAI，但不代表模型生成成功；等周额度重置后再用客户端重试即可。

### 🛠️ MCP 服务器管理

跨 Claude、Codex、Gemini、Grok Build、OpenCode 与 Hermes 管理模型上下文协议服务器。

**功能：** 统一管理、多应用支持、stdio/http/sse 传输、远程服务器认证 headers、自动同步，以及 TOML/JSON live 配置适配。

```bash
cc-switch-tui mcp list                   # 列出所有 MCP 服务器
cc-switch-tui mcp add                    # 添加新 MCP 服务器（交互式）
cc-switch-tui mcp edit <id>              # 编辑 MCP 服务器
cc-switch-tui mcp delete <id>            # 删除 MCP 服务器
cc-switch-tui mcp enable <id> --app claude   # 为特定应用启用
cc-switch-tui mcp disable <id> --app claude  # 为特定应用禁用
cc-switch-tui mcp validate <command>     # 验证命令在 PATH 中
cc-switch-tui mcp sync                   # 同步到实时文件
cc-switch-tui mcp import --app claude    # 从实时配置导入
```

### 💬 Prompts 管理

管理 AI 编码助手的系统提示词预设。

**跨应用支持：** Claude (`CLAUDE.md`)、Codex (`AGENTS.md`)、Gemini (`GEMINI.md`)、Grok Build (`AGENTS.md`)、OpenCode (`AGENTS.md`)、Hermes (`AGENTS.md`)、OpenClaw (`AGENTS.md`)、Pi（`AGENTS.md`、原生系统提示词和 prompt templates）。

```bash
cc-switch-tui prompts list               # 列出提示词预设
cc-switch-tui prompts current            # 显示当前活动提示词
cc-switch-tui prompts activate <id>      # 激活提示词
cc-switch-tui prompts deactivate         # 停用当前激活的提示词
cc-switch-tui prompts create [name]      # 创建新提示词预设，可直接指定名称
cc-switch-tui prompts rename <id> [name] # 重命名提示词预设，不传名称时进入交互
cc-switch-tui prompts edit <id>          # 编辑提示词预设
cc-switch-tui prompts show <id>          # 显示完整内容
cc-switch-tui prompts delete <id>        # 删除提示词
cc-switch-tui --app pi prompts system edit append # 编辑 APPEND_SYSTEM.md
cc-switch-tui --app pi prompts templates list     # 列出 Pi prompt templates
```

### 🎯 Skills 管理

通过社区技能扩展 Claude Code/Codex/Gemini/OpenCode/Hermes/Pi 的能力。

**功能：** SSOT 技能仓库、多应用启用/禁用、同步到应用目录、手动检查/执行更新、扫描/导入未管理技能、仓库发现。

```bash
cc-switch-tui skills list                # 列出已安装技能
cc-switch-tui skills discover <query>      # 发现可用技能（别名：search）
cc-switch-tui skills install <name>      # 安装技能
cc-switch-tui skills check-updates       # 手动检查更新
cc-switch-tui skills update <name>       # 更新一个仓库来源的技能
cc-switch-tui skills update --all        # 更新所有检测到的更新
cc-switch-tui skills uninstall <name>    # 卸载技能
cc-switch-tui skills enable <name>       # 为当前应用启用（配合 --app）
cc-switch-tui skills disable <name>      # 为当前应用禁用（配合 --app）
cc-switch-tui skills info <name>         # 显示技能信息
cc-switch-tui skills sync                # 同步已启用技能到应用目录
cc-switch-tui skills sync-method [m]     # 查看/设置同步方式（auto|symlink|copy）
cc-switch-tui skills scan-unmanaged      # 扫描未管理技能
cc-switch-tui skills import-from-apps    # 导入未管理技能到 SSOT
cc-switch-tui skills repos list          # 查看仓库列表
cc-switch-tui skills repos add <repo>    # 添加仓库（owner/name[@branch] 或 GitHub URL）
cc-switch-tui skills repos remove <repo> # 移除仓库（owner/name 或 GitHub URL）
cc-switch-tui skills repos enable <repo> # 启用仓库但保留当前分支
cc-switch-tui skills repos disable <repo> # 禁用仓库但保留当前分支
```

### 📊 用量概览

TUI 首页按应用与模型展示响应式的 30 天视图，包括 token/cost 明细、代理状态和后台刷新。

### 🕘 历史会话与用量统计

查看历史会话，一键 resume，删除旧会话，并将本地会话日志导入 token / cost 统计，方便管理用量。

**功能：** 完整历史分页、跨应用扫描、消息预览、可复制的 resume 命令、安全删除、JSON 输出、当前页 token/cost，以及 Claude、Codex、Gemini、OpenCode、Pi 的用量同步。Hermes cost 可用时也会显示。

```bash
cc-switch-tui sessions list --all        # 列出支持应用的历史会话
cc-switch-tui sessions show <id>         # 查看会话信息和消息
cc-switch-tui sessions resume <id>       # 恢复会话
cc-switch-tui sessions delete <id>       # 删除会话
cc-switch-tui sessions sync-usage --all  # 同步本地日志到用量统计
```

### ⚙️ 配置管理

管理配置文件的备份、导入和导出。

**功能：** 自定义备份命名、交互式备份选择、自动轮换（保留 10 个）、导入/导出、通用配置片段、WebDAV 同步。

```bash
cc-switch-tui config show                # 显示配置
cc-switch-tui config path                # 显示配置文件路径
cc-switch-tui config validate            # 验证配置文件

# Claude：进入 TUI，编辑供应商，再打开 JSON 编辑器修改完整配置
cc-switch-tui --app claude
# 读取旧版通用片段，按需复制到配置编辑器
cc-switch-tui --app claude config common show

# Codex / Gemini 仍支持通用片段
cc-switch-tui --app codex config common set --snippet 'model_reasoning_effort = "high"'
cc-switch-tui --app codex config common clear

# 备份
cc-switch-tui config backup              # 创建备份（自动命名）
cc-switch-tui config backup --name my-backup  # 创建备份（自定义名称）

# 恢复
cc-switch-tui config restore             # 交互式：从备份列表选择
cc-switch-tui config restore --backup <id>    # 通过 ID 恢复特定备份
cc-switch-tui config restore --file <path>    # 从外部文件恢复

# 导入/导出
cc-switch-tui config export <path>       # 导出到外部文件
cc-switch-tui config import <path>       # 从外部文件导入

# WebDAV 同步
cc-switch-tui config webdav show
cc-switch-tui config webdav set --base-url <url> --username <user> --password <password> --enable
cc-switch-tui config webdav jianguoyun --username <user> --password <password>
cc-switch-tui config webdav check-connection
cc-switch-tui config webdav upload
cc-switch-tui config webdav download
cc-switch-tui config webdav migrate-v1-to-v2

cc-switch-tui config reset               # 重置为默认配置
```

### 🌉 代理管理与模型接入

查看并控制由守护进程管理的按应用代理路由。

**功能：** 每个应用可独立启用/禁用代理、每个应用可配置监听端口、由 daemon 管理 worker、当前路由检查、首页遥测、token 统计，以及用于调试的前台运行模式。

本地代理可将 Claude Code、Codex、Gemini 路由到 CC-Switch TUI，适配 OpenAI Responses API 与 Chat Completions 供应商，让 Codex 使用 Anthropic Messages-compatible 供应商，并在支持的路径下接入 DeepSeek、Kimi、Qwen、OpenRouter、xAI、Groq、Mistral 等主流 OpenAI-compatible 模型。

```bash
cc-switch-tui proxy show                              # 显示代理配置、路由和 daemon worker 状态
cc-switch-tui proxy enable                            # 启用 Claude 代理路由（默认应用）
cc-switch-tui --app codex proxy enable                # 启用 Codex 代理路由
cc-switch-tui --app gemini proxy disable              # 禁用 Gemini 代理路由
cc-switch-tui --app claude proxy config --listen-port 15821
cc-switch-tui --app codex proxy config --listen-port 15822
cc-switch-tui proxy serve --takeover claude           # 前台调试模式；存在 daemon 托管路由时会拒绝运行
```

普通 CLI/TUI 的代理启用/禁用操作都会通过 daemon 执行。首次启用任一应用代理路由时 daemon 会自动启动；每个活跃的受支持应用（Claude、Codex、Gemini）各有一个 worker；当没有任何活跃代理路由时 daemon 会自动退出。

> **平台支持：** 由 daemon 托管的代理依赖 Unix 域 socket 的 supervisor，**仅在 macOS 和 Linux 上可用**。在 Windows 上，`proxy enable` / `proxy disable` 以及 `daemon` 子命令不可用，会报错 `managed sessions are only supported on unix`。Windows 上如需本地代理，请改用前台模式直接启动中转（不依赖 supervisor）：
>
> ```bash
> cc-switch-tui proxy serve --takeover claude
> ```
>
> `proxy show` 与 `proxy config` 在所有平台均可用。参见上游 issue [#294](https://github.com/SaladDay/cc-switch-cli/issues/294)。

### 🧪 环境与本地工具

检查环境变量冲突，以及 Claude/Codex/Gemini/OpenCode/Hermes/OpenClaw/Pi CLI 是否已经装好。

```bash
cc-switch-tui env check                  # 检查环境变量冲突
cc-switch-tui env list                   # 列出相关环境变量
cc-switch-tui env tools                  # 检查 Claude/Codex/Gemini/OpenCode/Hermes/OpenClaw/Pi CLI
```

### 🌐 多语言支持

交互模式支持中英文切换，语言设置会自动保存。

- 默认语言：English
- 进入 `⚙️ 设置` 菜单切换语言

### 🔧 实用工具

Shell 补全、环境管理等实用功能。

```bash
# Shell 补全
cc-switch-tui completions install --activate   # 推荐：为 bash/zsh 安装并激活
cc-switch-tui completions install              # 保守模式：只安装，不改 rc
cc-switch-tui completions status               # 查看受管补全状态
cc-switch-tui completions uninstall            # 移除受管补全文件和激活块
cc-switch-tui completions bash                 # 兼容保留的 raw generator 路径
cc-switch-tui completions fish                 # 其他 shell 继续走 raw generate

# 环境管理
cc-switch-tui env check                  # 检查环境冲突
cc-switch-tui env list                   # 列出环境变量

# 自更新（本分支正式发布自己的版本后可用）
cc-switch-tui update                     # 更新到最新版本
cc-switch-tui update --version vX.Y.Z    # 更新到指定版本
```

自动安装 / 激活当前只支持 `bash` 和 `zsh`。其他 shell 仍然可以通过 raw generator 路径使用，例如 `cc-switch-tui completions fish`。

---

## 🏗️ 架构

### 核心设计

- **SQLite 持久化**：核心数据默认存放在 `~/.cc-switch-tui/cc-switch-tui.db`（若设置 `CC_SWITCH_TUI_CONFIG_DIR` 则改为该目录下）；旧版 `config.json` 仅保留给兼容与迁移路径使用
- **Skills SSOT**：技能源文件默认保存在 `~/.cc-switch-tui/skills/`（若设置 `CC_SWITCH_TUI_CONFIG_DIR` 则改为 `$CC_SWITCH_TUI_CONFIG_DIR/skills/`），安装状态和启用状态由数据库统一记录
- **安全 Live 同步（默认）**：若目标应用尚未初始化，将跳过写入 live 文件（避免意外创建 `~/.claude`、`~/.codex`、`~/.gemini`、`~/.config/opencode`、`~/.hermes` 或 `~/.openclaw`）
- **原子写入**：临时文件 + 重命名模式防止损坏
- **服务层复用**：100% 复用原 GUI 版本
- **并发安全**：RwLock 配合作用域守卫

### 配置文件

**CC-Switch TUI 存储**（默认：`~/.cc-switch-tui`，可用 `CC_SWITCH_TUI_CONFIG_DIR` 覆盖）：
- `~/.cc-switch-tui/cc-switch-tui.db` - 供应商、MCP、提示词和应用状态的主数据库
- `~/.cc-switch-tui/settings.json` - 设置
- `~/.cc-switch-tui/skills/` - 已安装技能源码（SSOT）
- `~/.cc-switch-tui/backups/` - 自动轮换（保留 10 个）
- `~/.cc-switch-tui/config.json` - 为兼容与导入流程保留的旧版 JSON

设置 `CC_SWITCH_TUI_CONFIG_DIR` 后，CC-Switch TUI 会改用该目录作为配置根目录；这不会自动迁移 `~/.cc-switch-tui` 中的现有数据。

**实时配置：**
- Claude: `~/.claude/settings.json`（供应商 / 通用配置）, `~/.claude.json`（MCP）, `~/.claude/CLAUDE.md`（提示词）
- Codex: `~/.codex/auth.json`（认证状态）, `~/.codex/config.toml`（供应商 / 通用配置 + MCP）, `~/.codex/AGENTS.md`（提示词）
  - Codex 配置目录优先使用 CC-Switch TUI 的手动覆盖设置；未配置覆盖时，如果 `$CODEX_HOME` 指向已存在的目录则跟随 Codex 使用它，否则使用 `$HOME/.codex`。
- Gemini: `~/.gemini/.env`（供应商环境变量）, `~/.gemini/settings.json`（设置 + MCP）, `~/.gemini/GEMINI.md`（提示词）
- OpenCode: `~/.config/opencode/opencode.json`（供应商 + MCP + 运行时配置）, `~/.config/opencode/AGENTS.md`（提示词）
- Hermes: `~/.hermes/config.yaml`（供应商 + MCP + 记忆设置）, `~/.hermes/AGENTS.md`（提示词）, `~/.hermes/skills/`（技能）, `~/.hermes/memories/`（记忆）
- OpenClaw: `~/.openclaw/openclaw.json`（供应商 + Env/Tools/Agents Defaults）, `~/.openclaw/AGENTS.md`（提示词）
- Pi: `~/.pi/agent/models.json`（增量供应商）, `~/.pi/agent/settings.json`（只读默认项 / 会话位置）, `~/.pi/agent/AGENTS.md`、`SYSTEM.md`、`APPEND_SYSTEM.md`、`prompts/`、`skills/` 与 `sessions/`

---

## ❓ 常见问题 (FAQ)

<details>
<summary><b>为什么切换供应商后配置没有生效？</b></summary>

<br>

首先确认目标 CLI 已经至少运行过一次（即对应配置目录已存在）。如果应用未初始化，CC-Switch TUI 会出于安全原因跳过写入 live 文件，并提示一条 warning。请先运行一次目标 CLI（例如 `claude --help` / `codex --help` / `gemini --help` / `opencode --help` / `openclaw --help`），或为 Hermes 创建 `~/.hermes` 目录，然后再切换一次供应商。

这通常是由**环境变量冲突**引起的。如果你在系统环境变量中设置了 API 密钥（如 `ANTHROPIC_API_KEY`、`OPENAI_API_KEY`），它们会覆盖 CC-Switch TUI 的配置。

**解决方案：**

1. 检查冲突：
   ```bash
   cc-switch-tui env check --app claude
   ```

2. 列出所有相关环境变量：
   ```bash
   cc-switch-tui env list --app claude
   ```

3. 如果发现冲突，手动删除它们：
   - **macOS/Linux**：编辑 shell 配置文件（`~/.bashrc`、`~/.zshrc` 等）
     ```bash
     # 找到环境变量所在行并删除
     nano ~/.zshrc
     # 或使用你喜欢的编辑器：vim、code 等
     ```
   - **Windows**：打开系统属性 → 环境变量，删除冲突的变量

4. 重启终端使更改生效。

</details>

<details>
<summary><b>代理启动时报 `Address already in use`，该怎么处理？</b></summary>

<br>

这表示代理监听端口已经被其他进程占用。常见场景是升级或调试后，旧版 `cc-switch-tui daemon` / `cc-switch-tui proxy serve` 仍在后台运行，但新版进程没有接管到它。

先确认当前代理端口。默认可从 `cc-switch-tui proxy show` 里查看，例如 `配置 15822`。

**macOS / Linux：**

```bash
# 查看哪个进程占用了端口。把 15822 替换成你的代理端口。
lsof -nP -iTCP:15822 -sTCP:LISTEN

# 查看 cc-switch-tui 相关进程，确认 daemon 和 proxy worker。
ps -axo pid,ppid,stat,command | grep '[c]c-switch'

# 如果 daemon 能连上，优先正常停止。
cc-switch-tui daemon stop

# 如果 daemon 不可达，但端口仍被旧进程占用，手动结束对应 PID。
kill <worker-pid> <daemon-pid>

# 仍未退出时再强制结束。
kill -9 <worker-pid> <daemon-pid>
```

只结束命令里明确显示为 `cc-switch-tui daemon start` 或 `cc-switch-tui proxy serve` 的进程。不要按端口号盲目结束其他应用。

**Windows：**

```powershell
netstat -ano | findstr :15822
taskkill /PID <pid> /F
```

清理后重新运行：

```bash
cc-switch-tui proxy show
cc-switch-tui
```

</details>

<details>
<summary><b>支持哪些应用？</b></summary>

<br>

CC-Switch TUI 目前支持七个 AI 编程助手：
- **Claude Code** (`--app claude`，默认)
- **Codex** (`--app codex`)
- **Gemini** (`--app gemini`)
- **OpenCode** (`--app opencode`)
- **Hermes** (`--app hermes`)
- **OpenClaw** (`--app openclaw`)
- **Pi** (`--app pi`)

使用全局 `--app` 参数指定要管理的应用：
```bash
cc-switch-tui --app codex provider list
```

</details>

<details>
<summary><b>如何报告 bug 或请求新功能？</b></summary>

<br>

请在我们的 [GitHub Issues](https://github.com/zydo/cc-switch-tui/issues) 页面提交问题，并包含：
- 问题或功能请求的详细描述
- 复现步骤（针对 bug）
- 你的系统信息（操作系统、版本）
- 相关日志或错误信息

</details>

---

## 🛠️ 开发

### 环境要求

- **Rust**：1.91.1+（[rustup](https://rustup.rs/)）
- **Cargo**：与 Rust 捆绑

### 开发命令

```bash
cd src-tauri

cargo run                            # 开发模式
cargo run -- provider list           # 运行特定命令
cargo build --release                # 构建 release

cargo fmt                            # 代码格式化
cargo clippy                         # 代码检查
cargo test                           # 运行测试
```

### 仅构建核心库

嵌入式调用方可以排除 CLI/TUI 依赖：

```toml
cc-switch-tui = { git = "https://github.com/zydo/cc-switch-tui.git", default-features = false }
```

`cli` 功能默认启用，并且是构建 `cc-switch-tui` 二进制文件的必要条件。

### 代码结构

```
src-tauri/src/
├── cli/
│   ├── commands/          # CLI 子命令（provider, mcp, prompts, skills, proxy, env, ...）
│   ├── tui/               # 交互式 TUI 模式（ratatui）
│   ├── interactive/       # 交互入口 / TTY 检查
│   └── ui/                # UI 实用工具（表格、颜色）
├── services/              # 业务逻辑（provider, mcp, prompt, webdav, ...）
├── database/              # SQLite 存储、迁移、备份
├── main.rs                # CLI 入口点
└── ...                    # 各应用配置、代理、错误处理
```


## 🤝 贡献

欢迎为这个独立维护分支贡献改进，交互式 TUI 和可脚本化 CLI 的使用场景均在维护范围内。

**提交 PR 前：**
- ✅ 通过格式检查：`cargo fmt --check`
- ✅ 通过代码检查：`cargo clippy`
- ✅ 通过测试：`cargo test`
- 💡 先开 issue 讨论

---

## 📜 许可证

- MIT © 原作者：Jason Young
- 上游 CLI 分支维护者：saladday
- CC-Switch TUI 分支贡献：zydo
