# shellcheck shell=bash
# Source with a disposable directory: . scripts/isolated-test-env.sh DIR
#
# Points HOME and every managed app's configuration root into DIR so tests that
# miss an override fail there instead of reaching real user state. Cargo and
# rustup keep their original locations. Shared by CI and scripts/sandbox.sh.
cc_switch_test_home="${1:?usage: . scripts/isolated-test-env.sh <directory>}"
export CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}"
export RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}"
export HOME="$cc_switch_test_home" USERPROFILE="$cc_switch_test_home"
export CC_SWITCH_TUI_CONFIG_DIR="$cc_switch_test_home/.cc-switch-tui"
export CLAUDE_CONFIG_DIR="$cc_switch_test_home/.claude"
export CODEX_HOME="$cc_switch_test_home/.codex"
export XDG_CONFIG_HOME="$cc_switch_test_home/.config"
export XDG_RUNTIME_DIR="$cc_switch_test_home/.runtime"
export XDG_STATE_HOME="$cc_switch_test_home/.state"
export RUST_TEST_THREADS=1
mkdir -p "$XDG_RUNTIME_DIR" && chmod 700 "$XDG_RUNTIME_DIR"
unset cc_switch_test_home
