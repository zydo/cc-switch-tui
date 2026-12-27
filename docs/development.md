# Development and contributing

[Documentation](../README.md#documentation) · [Project home](../README.md)

English · [简体中文](zh-CN/development.md) · [日本語](ja/development.md)

This guide tracks `main`; see the [release notes](https://github.com/zydo/cc-switch-tui/releases/latest) for features available in the latest release.

## Requirements

- **Rust**: 1.91.1+ ([rustup](https://rustup.rs/))
- **Cargo**: Bundled with Rust

## Commands

Run these commands from the repository root. Building, formatting and linting are safe on the host.

```bash
(cd src-tauri && cargo build --release)
(cd src-tauri && cargo fmt --check)
(cd src-tauri && cargo clippy)
```

**Use the Docker sandbox for the app and tests.** Even `provider list` can import live configurations or recover proxy settings at startup. Tests can also write to your home directory. The sandbox uses an isolated home and copies only Git-tracked files. Include new source files with `git add -N <path>`.

```bash
scripts/sandbox.sh -- cargo run
scripts/sandbox.sh -- cargo run -- provider list
scripts/sandbox.sh
```

## Library-only Builds

Embedding consumers can omit CLI/TUI dependencies:

```toml
cc-switch-tui = { git = "https://github.com/zydo/cc-switch-tui.git", default-features = false }
```

The `cli` feature is enabled by default and is required for the `cc-switch-tui` binary.

## Code Structure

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


## Contributing

Contributions to this independently maintained fork are welcome. Both interactive TUI and scriptable CLI workflows are in scope.

By submitting a new original contribution, you agree to license it under [MITNC-1.0](../LICENSE). Submit only work you have the right to license. Identify any upstream or third-party material and preserve its notices. In a patch to an MIT file, only your new original work takes the new license.

**Before submitting PRs:**
- Pass format check: `cargo fmt --check`
- Pass linter: `cargo clippy`
- Pass tests: `scripts/sandbox.sh`
- Open an issue for discussion first

## GitHub workflows

`CI` runs code and tooling checks on pushes to main, pull requests, or manual dispatch. Changes limited to Markdown, `docs/` or `assets/` skip them: such pushes start no run, and such pull requests still report `Required CI`. `Release validation` is a separate manual workflow for benchmarks, unsigned packages and installer tests. `Release` runs only on version-tag pushes and handles signing, publication and Homebrew updates. Running either validation workflow cannot publish a release.
