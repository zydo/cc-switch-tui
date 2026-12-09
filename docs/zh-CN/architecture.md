# 架构与存储

[文档](../../README.zh-CN.md#文档) · [项目首页](../../README.zh-CN.md)

[English](../architecture.md) · 简体中文 · [日本語](../ja/architecture.md)

<a id="core-design"></a>

## 核心设计

- **SQLite 持久化**：核心数据默认存放在 `~/.cc-switch-tui/cc-switch-tui.db`（若设置 `CC_SWITCH_TUI_CONFIG_DIR` 则改为 `$CC_SWITCH_TUI_CONFIG_DIR/` 下）；旧版 `config.json` 仅保留给兼容与迁移路径使用
- **Skills SSOT**：技能源文件默认保存在 `~/.cc-switch-tui/skills/`（若设置 `CC_SWITCH_TUI_CONFIG_DIR` 则改为 `$CC_SWITCH_TUI_CONFIG_DIR/skills/`），安装状态和启用状态由数据库统一记录
- **供应商池**：供应商在数据库中只保存一份（`pool_providers`、`pool_endpoints`），包含凭据、每种线路格式一个端点及其方言；`app_bindings` 将供应商添加到应用，并保存该应用自己的设置。各应用的 live 配置由池和绑定生成（`src-tauri/src/pool/`），因此多个应用共用的供应商只需编辑一次
- **转换中枢**：本地代理通过同一个中间表示在各线路格式之间转换（`src-tauri/src/proxy/hub/`）；端点的方言说明厂商在标准格式之外还接受什么
- **安全 Live 同步（默认）**：若目标应用尚未初始化，将跳过写入 live 文件（避免意外创建 `~/.claude`、`~/.codex`、`~/.gemini`、`~/.grok`、`~/.config/opencode`、`~/.hermes` 或 `~/.openclaw`）
- **原子写入**：临时文件 + 重命名模式防止损坏
- **共享服务**：CLI 和 TUI 工作流共用 `src-tauri/src/services/` 中的业务逻辑
- **写入协调**：进程内锁与文件锁共同协调状态和实时配置更新

<a id="configuration-files"></a>

## 配置文件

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
- Grok Build: `~/.grok/config.toml`（模型档案、默认模型和 MCP）
- Antigravity：`~/.gemini/config/`（MCP、提示词、技能），`~/.gemini/antigravity-cli/`（原生会话和设置）。原生凭据保留在 Antigravity 的系统钥匙串或其文件存储模式中；托管账号副本保存在 CC-Switch TUI 私有目录。
- OpenCode: `~/.config/opencode/opencode.json`（供应商 + MCP + 运行时配置）, `~/.config/opencode/AGENTS.md`（提示词）
- Hermes: `<Hermes home>/config.yaml`（供应商、MCP 和内存设置）、`AGENTS.md`（提示词）、`skills/` 和 `memories/`。目录优先级依次为 CC-Switch TUI 设置中的 `hermesConfigDir`、非空的 `HERMES_HOME`、平台默认路径（macOS/Linux 为 `~/.hermes`，Windows 为 `%LOCALAPPDATA%\hermes`）。启动 CC-Switch TUI 时，请使用与 Hermes 相同的 `HERMES_HOME` 环境变量。
- OpenClaw: `~/.openclaw/openclaw.json`（供应商 + Env/Tools/Agents Defaults）, `~/.openclaw/AGENTS.md`（提示词）
- Pi: `~/.pi/agent/models.json`（增量供应商）, `~/.pi/agent/settings.json`（只读默认项 / 会话位置）, `~/.pi/agent/AGENTS.md`、`SYSTEM.md`、`APPEND_SYSTEM.md`、`prompts/`、`skills/` 与 `sessions/`
