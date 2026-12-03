# HEAD on Intel macOS uses an existing upstream Rust toolchain: Homebrew no
# longer ships Intel compiler bottles. Stable installs never need this compiler.
class CcSwitchTuiRustRequirement < Requirement
  fatal true

  satisfy(build_env: false) do
    cargo = which("cargo")
    rustc = which("rustc")
    @rustup_home = ENV["RUSTUP_HOME"] || "#{Dir.home}/.rustup"
    @rustup_toolchain = ENV["RUSTUP_TOOLCHAIN"]
    if cargo && rustc && Version.new(Utils.safe_popen_read(rustc, "--version").split[1]) >= Version.new("1.91.1")
      cargo
    end
  end

  env do
    ENV["RUSTUP_HOME"] = @rustup_home
    ENV["RUSTUP_TOOLCHAIN"] = @rustup_toolchain if @rustup_toolchain
  end

  def message
    "Intel macOS HEAD builds require Rust 1.91.1+ on PATH (rustup toolchain install 1.91.1). Stable binaries need no Rust."
  end

  def tap
    Tap.fetch("zydo/tap")
  end
end
