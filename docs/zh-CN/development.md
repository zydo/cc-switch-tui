# 开发与贡献

[文档](../../README.zh-CN.md#文档) · [项目首页](../../README.zh-CN.md)

[English](../development.md) · 简体中文 · [日本語](../ja/development.md)

本指南对应 `main` 分支；最新发行版包含的功能请参阅[发布说明](https://github.com/zydo/cc-switch-tui/releases/latest)。

<a id="requirements"></a>

## 环境要求

- **Rust**：1.91.1+（[rustup](https://rustup.rs/)）
- **Cargo**：与 Rust 捆绑

<a id="commands"></a>

## 开发命令

以下命令均从仓库根目录执行。构建、格式检查和静态分析可以在宿主机上运行。

```bash
(cd src-tauri && cargo build --release)
(cd src-tauri && cargo fmt --check)
(cd src-tauri && cargo clippy)
```

**运行程序和测试时请使用 Docker 沙箱。** 即使只运行 `provider list`，启动时也可能导入实际配置或恢复代理设置。测试也可能写入你的主目录。沙箱使用独立的主目录，只复制 Git 跟踪的文件。新增源码请先执行 `git add -N <path>`。

```bash
scripts/sandbox.sh -- cargo run
scripts/sandbox.sh -- cargo run -- provider list
scripts/sandbox.sh
```

<a id="library-only-builds"></a>

## 仅构建核心库

嵌入式调用方可以排除 CLI/TUI 依赖：

```toml
cc-switch-tui = { git = "https://github.com/zydo/cc-switch-tui.git", default-features = false }
```

`cli` 功能默认启用，并且是构建 `cc-switch-tui` 二进制文件的必要条件。

<a id="code-structure"></a>

## 代码结构

```
src-tauri/src/
├── cli/
│   ├── commands/          # CLI subcommands (provider, mcp, prompts, skills, proxy, env, ...)
│   ├── tui/               # Interactive TUI mode (ratatui)
│   ├── interactive/       # Interactive entrypoint / TTY gate
│   └── ui/                # UI utilities (tables, colors)
├── services/              # Business logic (provider, mcp, prompt, webdav, ...)
├── database/              # SQLite storage, migrations, backup
├── main.rs                # CLI entry point
└── ...                    # App-specific configs, proxy, error handling
```


<a id="contributing"></a>

## 贡献

欢迎为这个独立维护分支贡献改进，交互式 TUI 和可脚本化 CLI 的使用场景均在维护范围内。

提交新的原创贡献即表示你同意按 [MITNC-1.0](../../LICENSE) 授权该贡献。请确保你有权授予此许可，并注明上游或第三方材料的来源，保留原有声明。修改 MIT 文件时，只有你新增的原创内容适用新许可证。

**提交 PR 前：**
- 通过格式检查：`cargo fmt --check`
- 通过代码检查：`cargo clippy`
- 通过测试：`scripts/sandbox.sh`
- 先开 issue 讨论

## GitHub 工作流

`CI` 在 main 推送、拉取请求或手动触发时运行代码及工具检查。只改动 Markdown、`docs/` 或 `assets/` 时会跳过这些检查：这类推送不会触发运行，这类拉取请求仍会报告 `Required CI`。`Release validation` 是独立的手动工作流，用于基准测试、未签名打包和安装验证。`Release` 仅由版本 tag 推送触发，负责签名、发布和 Homebrew 更新。运行前两个验证工作流都不会发布版本。
