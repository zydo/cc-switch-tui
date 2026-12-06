<div align="center">

## CC-Switch TUI

[![CI](https://img.shields.io/github/actions/workflow/status/zydo/cc-switch-tui/ci.yml?branch=main&label=CI&logo=githubactions&logoColor=white&style=for-the-badge&labelColor=1f2328)](https://github.com/zydo/cc-switch-tui/actions/workflows/ci.yml)
[![Version](https://img.shields.io/github/v/release/zydo/cc-switch-tui?label=Version&logo=github&logoColor=white&color=2563eb&style=for-the-badge&labelColor=1f2328)](https://github.com/zydo/cc-switch-tui/releases/latest)
[![Platform](https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-8b5cf6?style=for-the-badge&labelColor=1f2328)](docs/zh-CN/installation.md)
[![Built with Rust](https://img.shields.io/badge/built%20with-Rust-e57324?logo=rust&logoColor=white&style=for-the-badge&labelColor=1f2328)](https://www.rust-lang.org/)
[![License](https://img.shields.io/github/license/zydo/cc-switch-tui?label=License&logo=opensourceinitiative&logoColor=white&color=16a34a&style=for-the-badge&labelColor=1f2328)](LICENSE)

[English](README.md) | 简体中文 | [日本語](README.ja.md)

</div>

<h3 align="center">通过交互式 TUI 或脚本化 CLI，统一管理多个编码助手。</h3>

<p align="center"><strong>当前支持的编码助手</strong></p>

<table align="center">
  <tr>
    <td align="center" width="160">
      <a href="assets/agents/claude-code-light.png#gh-light-mode-only"><img src="assets/agents/claude-code-light.png" alt="Claude Code" width="48" height="48"></a>
      <a href="assets/agents/claude-code-dark.png#gh-dark-mode-only"><img src="assets/agents/claude-code-dark.png" alt="Claude Code" width="48" height="48"></a>
      <br><strong>Claude Code</strong>
    </td>
    <td align="center" width="160">
      <a href="assets/agents/codex-light.png#gh-light-mode-only"><img src="assets/agents/codex-light.png" alt="Codex" width="48" height="48"></a>
      <a href="assets/agents/codex-dark.png#gh-dark-mode-only"><img src="assets/agents/codex-dark.png" alt="Codex" width="48" height="48"></a>
      <br><strong>Codex</strong>
    </td>
    <td align="center" width="160">
      <img src="assets/agents/antigravity.svg" alt="Antigravity" width="48" height="48">
      <br><strong>Antigravity</strong>
    </td>
  </tr>
  <tr>
    <td align="center" width="160">
      <a href="assets/agents/grok-light.png#gh-light-mode-only"><img src="assets/agents/grok-light.png" alt="Grok Build" width="48" height="48"></a>
      <a href="assets/agents/grok-dark.png#gh-dark-mode-only"><img src="assets/agents/grok-dark.png" alt="Grok Build" width="48" height="48"></a>
      <br><strong>Grok Build</strong>
    </td>
    <td align="center" width="160">
      <a href="assets/agents/opencode-light.svg#gh-light-mode-only"><img src="assets/agents/opencode-light.svg" alt="OpenCode" width="38" height="48"></a>
      <a href="assets/agents/opencode-dark.svg#gh-dark-mode-only"><img src="assets/agents/opencode-dark.svg" alt="OpenCode" width="38" height="48"></a>
      <br><strong>OpenCode</strong>
    </td>
    <td align="center" width="160">
      <a href="assets/agents/hermes-light.svg#gh-light-mode-only"><img src="assets/agents/hermes-light.svg" alt="Hermes" height="48"></a>
      <a href="assets/agents/hermes-dark.svg#gh-dark-mode-only"><img src="assets/agents/hermes-dark.svg" alt="Hermes" height="48"></a>
      <br><strong>Hermes</strong>
    </td>
  </tr>
  <tr>
    <td align="center" width="160">
      <img src="assets/agents/openclaw.svg" alt="OpenClaw" width="48" height="48">
      <br><strong>OpenClaw</strong>
    </td>
    <td align="center" width="160">
      <a href="assets/agents/pi-light.svg#gh-light-mode-only"><img src="assets/agents/pi-light.svg" alt="Pi" width="48" height="48"></a>
      <a href="assets/agents/pi-dark.svg#gh-dark-mode-only"><img src="assets/agents/pi-dark.svg" alt="Pi" width="48" height="48"></a>
      <br><strong>Pi</strong>
    </td>
    <td align="center" width="160">
      <a href="assets/agents/gemini.svg#gh-light-mode-only"><img src="assets/agents/gemini.svg" alt="Gemini CLI" width="48" height="48"></a>
      <a href="assets/agents/gemini.svg#gh-dark-mode-only"><img src="assets/agents/gemini.svg" alt="Gemini CLI" width="48" height="48"></a>
      <br><strong>Gemini CLI</strong>
    </td>
  </tr>
</table>

Antigravity 官方账号、模型与额度：[配置指南](docs/zh-CN/accounts.md#antigravity-official-accounts)。


CC-Switch TUI 将**供应商切换、托管账号、MCP 服务器、提示词、技能、会话历史和本地代理控制**整合到一个终端界面（CLI 和 TUI）。
本项目是 [CC-Switch CLI](https://github.com/SaladDay/cc-switch-cli) 的独立维护分支，
后者源自 [CC-Switch](https://github.com/farion1231/cc-switch)。
命名、隔离和发布背景见[项目背景](docs/zh-CN/project-background.md)。

<p align="center">
<img src="assets/screenshots/home-en.png" alt="首页" width="100%"/>
</p>

## 发布

提供 macOS、Linux 和 Windows 预编译版本。请查看
[最新发布说明与下载](https://github.com/zydo/cc-switch-tui/releases/latest)。

## 安装

**[Homebrew](https://github.com/zydo/homebrew-tap)（macOS / Linux）**

```sh
brew install zydo/tap/cc-switch-tui
```

**macOS / Linux 安装脚本**

```sh
curl -fsSL https://github.com/zydo/cc-switch-tui/releases/latest/download/install.sh | bash
```

**Windows PowerShell**

```powershell
irm https://github.com/zydo/cc-switch-tui/releases/latest/download/install.ps1 | iex
```

源码构建、升级、指定版本安装和校验方式见[安装指南](docs/zh-CN/installation.md)。

## 快速开始

启动交互式 TUI：

```sh
cc-switch-tui
```

选择编码助手，管理其供应商、账号、提示词、技能和设置。
按 `?` 查看上下文帮助。脚本和单独的命令用法见[命令行指南](docs/zh-CN/cli.md)。

## 功能

- **供应商与账号** — 切换 API 供应商并管理 OAuth 登录。
  [供应商命令](docs/zh-CN/cli.md#provider-management) · [托管账号](docs/zh-CN/accounts.md)
- **MCP、提示词与技能** — 管理编码助手工具和可复用指令。
  [命令与支持的应用](docs/zh-CN/cli.md#mcp-server-management)
- **会话与用量** — 浏览对话历史，查看 token 和费用统计。
  [会话指南](docs/zh-CN/cli.md#session-history--usage-statistics)
- **本地代理** — 管理各应用路由，在支持的 API 格式之间进行转发。
  [代理指南](docs/zh-CN/proxy.md)
- **配置与同步** — 备份、导入、导出配置，并通过 WebDAV 同步。
  [配置指南](docs/zh-CN/configuration.md)

## 文档

- [安装](docs/zh-CN/installation.md)
- [命令行指南](docs/zh-CN/cli.md)
- [托管账号与 xAI 路由](docs/zh-CN/accounts.md)
- [Antigravity API 供应商](docs/zh-CN/antigravity-providers.md)
- [AI 订阅还能用于哪些第三方编程助手？](docs/zh-CN/subscription-compatibility.md)
- [代理管理](docs/zh-CN/proxy.md)
- [配置、备份与同步](docs/zh-CN/configuration.md)
- [故障排查与常见问题](docs/zh-CN/troubleshooting.md)
- [架构与存储](docs/zh-CN/architecture.md)
- [开发与贡献](docs/zh-CN/development.md)
- [维护与发布设置（英文）](docs/FORK.md)
- [更新日志（英文）](CHANGELOG.md)

## 许可证

采用 [MIT 许可证](LICENSE)。

版权所有 © 2025 Jason Young、© 2025 saladday、© 2026 zydo。

[第三方声明（英文）](THIRD_PARTY_NOTICES.md)
