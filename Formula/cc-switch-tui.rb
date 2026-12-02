class CcSwitchTui < Formula
  desc "Independent TUI manager for coding assistant configurations"
  homepage "https://github.com/zydo/cc-switch-tui"
  license "MIT"
  head "https://github.com/zydo/cc-switch-tui.git", branch: "main"

  depends_on "rust" => :build

  def install
    system "cargo", "install", "--locked", "--path", "src-tauri", "--root", prefix
    generate_completions_from_executable(bin/"cc-switch-tui", "completions",
                                         shells: [:bash, :zsh, :fish])
  end

  test do
    ENV["HOME"] = testpath
    ENV["CC_SWITCH_TUI_CONFIG_DIR"] = testpath/".cc-switch-tui"
    ENV["CLAUDE_CONFIG_DIR"] = testpath/".claude"
    ENV["CODEX_HOME"] = testpath/".codex"
    assert_match "cc-switch-tui", shell_output("#{bin}/cc-switch-tui --version")
    assert_match "cc-switch-tui", shell_output("#{bin}/cc-switch-tui completions bash")
    refute_path_exists testpath/".cc-switch"
  end
end
