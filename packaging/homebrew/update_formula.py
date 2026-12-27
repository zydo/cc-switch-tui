#!/usr/bin/env python3
"""Generate one formula from validated release data, never from downloaded code."""

import argparse
import json
import os
import re
import subprocess
import tempfile
import time
import urllib.error
import urllib.request
import urllib.parse
from pathlib import Path

REPOSITORY = "zydo/cc-switch-tui"
ASSETS = {
    "mac": "cc-switch-tui-darwin-universal.tar.gz",
    "intel": "cc-switch-tui-linux-x64-musl.tar.gz",
    "arm": "cc-switch-tui-linux-arm64-musl.tar.gz",
}


def fetch(url):
    request = urllib.request.Request(
        url, headers={"User-Agent": "homebrew-formula-maintenance"}
    )
    if urllib.parse.urlsplit(url).hostname == "api.github.com":
        if token := os.environ.get("GH_TOKEN"):
            request.add_unredirected_header("Authorization", f"Bearer {token}")
    for attempt in range(3):
        try:
            with urllib.request.urlopen(request, timeout=60) as response:
                data = response.read(2 * 1024 * 1024 + 1)
            if len(data) > 2 * 1024 * 1024:
                raise ValueError("GitHub response exceeds limit")
            return data.decode("utf-8")
        except (urllib.error.URLError, TimeoutError) as error:
            if isinstance(error, urllib.error.HTTPError) and error.code not in {
                404,
                429,
                500,
                502,
                503,
                504,
            }:
                raise
            if attempt == 2:
                raise
            time.sleep(2**attempt)


def verify_checksums(sums, signature):
    public_key = Path(__file__).resolve().parents[2] / "src-tauri/updater/minisign.pub"
    with tempfile.TemporaryDirectory(prefix="formula-checksums-") as tmp:
        root = Path(tmp)
        data = root / "checksums.txt"
        sig = root / "checksums.txt.minisig"
        data.write_text(sums)
        sig.write_text(signature)
        subprocess.run(
            ["minisign", "-Vm", str(data), "-p", str(public_key), "-x", str(sig)],
            check=True,
        )


def formula(version, sums):
    if not re.fullmatch(r"\d+\.\d+\.\d+", version):
        raise ValueError("Only stable x.y.z releases are accepted")
    base = f"https://github.com/{REPOSITORY}/releases/download/v{version}"
    digests = {}
    for line in sums.splitlines():
        match = re.fullmatch(r"([a-f0-9]{64})  ([A-Za-z0-9._-]+)", line)
        if not match:
            raise ValueError("Malformed checksum line")
        digest, name = match.groups()
        if name in digests:
            raise ValueError("Duplicate checksum entry")
        digests[name] = digest
    for name in ASSETS.values():
        if name not in digests:
            raise ValueError(f"Missing checksum for {name}")

    def entry(key, indent):
        name = ASSETS[key]
        return (
            " " * indent
            + f'url "{base}/{name}"\n'
            + " " * indent
            + f'sha256 "{digests[name]}"'
        )

    # Homebrew has one license field for both stable and HEAD. It cannot
    # express different terms per spec or an SPDX identifier for MITNC.
    legacy = tuple(map(int, version.split("."))) <= (0, 1, 4)
    license_dsl = ":cannot_represent" if legacy else 'all_of: ["MIT", :cannot_represent]'
    caveats = ""
    if legacy:
        caveats = """
  def caveats
    "Stable releases through v0.1.4 are MIT. HEAD includes both MIT and MITNC-1.0."
  end
"""
    requirement = Path(__file__).with_name("rust_requirement.rb").read_text()
    return (
        requirement
        + f'''class CcSwitchTui < Formula
  desc "Independent TUI manager for coding assistant configurations"
  homepage "https://github.com/{REPOSITORY}"
  version "{version}"
  license {license_dsl}

  on_macos do
{entry("mac", 4)}
  end
  on_linux do
    on_intel do
{entry("intel", 6)}
    end
    on_arm do
{entry("arm", 6)}
    end
  end

  head do
    url "https://github.com/{REPOSITORY}.git", branch: "main"
    if OS.mac? && Hardware::CPU.intel?
      depends_on CcSwitchTuiRustRequirement => :build
    else
      depends_on "rust" => :build
    end
  end

  def install
    if build.head?
      system "cargo", "install", "--locked", "--path", "src-tauri", "--root", prefix
    else
      bin.install "cc-switch-tui"
    end
    doc.install "LICENSE"
    generate_completions_from_executable(bin/"cc-switch-tui", "completions",
                                         shells: [:bash, :zsh, :fish])
  end
{caveats}
  test do
    ENV["HOME"] = testpath
    ENV["CC_SWITCH_TUI_CONFIG_DIR"] = testpath/".cc-switch-tui"
    ENV["CLAUDE_CONFIG_DIR"] = testpath/".claude"
    ENV["CODEX_HOME"] = testpath/".codex"
    assert_match "Usage:", shell_output("#{{bin}}/cc-switch-tui --help")
    assert_match "cc-switch-tui {version}", shell_output("#{{bin}}/cc-switch-tui --version") unless build.head?
    assert_match "cc-switch-tui", shell_output("#{{bin}}/cc-switch-tui completions bash")
    refute_path_exists testpath/".cc-switch"
  end
end
'''
    )


def generate(version=""):
    requested = version.removeprefix("v")
    if requested and not re.fullmatch(r"\d+\.\d+\.\d+", requested):
        raise ValueError("Invalid stable release version")
    endpoint = f"tags/v{requested}" if requested else "latest"
    release = json.loads(
        fetch(f"https://api.github.com/repos/{REPOSITORY}/releases/{endpoint}")
    )
    tag = release["tag_name"]
    if (
        not re.fullmatch(r"v\d+\.\d+\.\d+", tag)
        or release["draft"]
        or release["prerelease"]
    ):
        raise ValueError("Only published stable releases can update the formula")
    if requested and tag != f"v{requested}":
        raise ValueError("Release version mismatch")
    expected = set(ASSETS.values()) | {"checksums.txt", "checksums.txt.minisig"}
    if not expected <= {item["name"] for item in release["assets"]}:
        raise ValueError("Required release assets are missing")
    sums = fetch(
        f"https://github.com/{REPOSITORY}/releases/download/{tag}/checksums.txt"
    )
    signature = fetch(
        f"https://github.com/{REPOSITORY}/releases/download/{tag}/checksums.txt.minisig"
    )
    verify_checksums(sums, signature)
    return formula(tag[1:], sums)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--version", default="")
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    args.output.write_text(generate(args.version))


if __name__ == "__main__":
    main()
