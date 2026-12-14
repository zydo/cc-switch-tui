#!/usr/bin/env bash
set -Eeuo pipefail

REPO="zydo/cc-switch-tui"
BIN_NAME="cc-switch-tui"
INSTALL_DIR="${CC_SWITCH_TUI_INSTALL_DIR:-$HOME/.local/bin}"
TARGET="${INSTALL_DIR}/${BIN_NAME}"
RELEASES_URL="${CC_SWITCH_TUI_RELEASES_URL:-https://github.com/${REPO}/releases}"
FORCE_OVERWRITE="${CC_SWITCH_TUI_FORCE:-0}"
LINUX_LIBC="${CC_SWITCH_TUI_LINUX_LIBC:-auto}"
VERSION="${1:-latest}"
[[ "${VERSION}" == "latest" || "${VERSION}" =~ ^v ]] || VERSION="v${VERSION}"
if [[ "${VERSION}" != "latest" && ! "${VERSION}" =~ ^v[0-9]+\.[0-9]+\.[0-9]+(-[A-Za-z0-9.-]+)?$ ]]; then
  printf 'Invalid release version.\n' >&2
  exit 1
fi

TMP_DIR=""
STAGED_TARGET=""
ASSET_NAME=""

# ── helpers ──────────────────────────────────────────────────────────

info()  { printf '  \033[1;32minfo\033[0m: %s\n' "$*"; }
warn()  { printf '  \033[1;33mwarn\033[0m: %s\n' "$*" >&2; }
err()   { printf '  \033[1;31merror\033[0m: %s\n' "$*" >&2; }

cleanup() {
  if [[ -n "${STAGED_TARGET}" ]]; then
    rm -f "${STAGED_TARGET}"
  fi
  if [[ -n "${TMP_DIR}" && -d "${TMP_DIR}" ]]; then
    rm -rf "${TMP_DIR}"
  fi
}

on_error() {
  err "Installation failed (line ${1:-?})"
  err "If the problem persists, download manually: ${RELEASES_URL}"
}

need_cmd() {
  if ! command -v "$1" >/dev/null 2>&1; then
    err "Required command not found: $1"
    exit 1
  fi
}

installed_version() {
  local candidate="${1:-}"

  if [[ -z "${candidate}" || ! -x "${candidate}" ]]; then
    return 0
  fi

  "${candidate}" --version 2>/dev/null | head -n 1 || true
}

confirm_overwrite_if_needed() {
  local target_version reply

  if [[ -d "${TARGET}" ]]; then
    err "Installation target is a directory: ${TARGET}"
    exit 1
  fi
  if [[ ! -e "${TARGET}" ]]; then
    return 0
  fi

  target_version="$(installed_version "${TARGET}")"

  if [[ "${FORCE_OVERWRITE}" == "1" ]]; then
    warn "Existing installation detected at ${TARGET}${target_version:+ (${target_version})}; continuing because CC_SWITCH_TUI_FORCE=1"
    return 0
  fi

  if ! exec 3<> /dev/tty 2>/dev/null; then
    err "Existing installation detected at ${TARGET}${target_version:+ (${target_version})}."
    err "Nothing was overwritten. Re-run interactively to confirm the update, or set CC_SWITCH_TUI_FORCE=1 to allow overwrite."
    exit 1
  fi

  printf '  Existing installation detected at %s' "${TARGET}" >&3
  if [[ -n "${target_version}" ]]; then
    printf ' (%s)' "${target_version}" >&3
  fi
  printf '.\n\n  [U]pdate or [C]ancel? [U/c] ' >&3
  IFS= read -r reply <&3
  exec 3>&-

  case "${reply:-u}" in
    u|U|update|UPDATE|"")
      return 0
      ;;
    c|C|cancel|CANCEL)
      info "Installation canceled."
      exit 0
      ;;
    *)
      err "Unrecognized choice: ${reply}"
      err "Nothing was overwritten. Re-run and choose Update, or set CC_SWITCH_TUI_FORCE=1 to allow overwrite."
      exit 1
      ;;
  esac
}

linux_libc_mode() {
  case "${LINUX_LIBC}" in
    auto|AUTO|"")
      printf 'auto'
      ;;
    musl|MUSL)
      printf 'musl'
      ;;
    glibc|GLIBC|gnu|GNU)
      printf 'glibc'
      ;;
    *)
      err "Unsupported CC_SWITCH_TUI_LINUX_LIBC value: ${LINUX_LIBC}"
      err "Use one of: auto, musl, glibc"
      exit 1
      ;;
  esac
}

set_linux_asset() {
  local arch="$1"
  local mode
  mode="$(linux_libc_mode)"

  case "${arch}" in
    x86_64|amd64)
      case "${mode}" in
        auto|musl)
          ASSET_NAME="cc-switch-tui-linux-x64-musl.tar.gz"
          ;;
        glibc)
          ASSET_NAME="cc-switch-tui-linux-x64.tar.gz"
          ;;
      esac
      ;;
    aarch64|arm64)
      case "${mode}" in
        auto|musl)
          ASSET_NAME="cc-switch-tui-linux-arm64-musl.tar.gz"
          ;;
        glibc)
          ASSET_NAME="cc-switch-tui-linux-arm64.tar.gz"
          ;;
      esac
      ;;
    *)
      err "Unsupported Linux architecture: ${arch}"
      err "See available assets: ${RELEASES_URL}"
      exit 1
      ;;
  esac

  case "${mode}" in
    auto)
      info "Linux auto mode uses the static musl build and does not fall back to glibc."
      ;;
    musl)
      info "Using Linux musl build because CC_SWITCH_TUI_LINUX_LIBC=${LINUX_LIBC}."
      ;;
    glibc)
      info "Using Linux glibc build because CC_SWITCH_TUI_LINUX_LIBC=${LINUX_LIBC}."
      ;;
  esac
}

# ── platform detection ───────────────────────────────────────────────

detect_asset() {
  local os arch
  os="$(uname -s 2>/dev/null || true)"
  arch="$(uname -m 2>/dev/null || true)"
  ASSET_NAME=""

  case "${os}" in
    Darwin)
      # Universal binary works on both Apple Silicon and Intel
      ASSET_NAME="cc-switch-tui-darwin-universal.tar.gz"
      ;;
    Linux)
      set_linux_asset "${arch}"
      ;;
    MINGW*|MSYS*|CYGWIN*|Windows_NT)
      err "This script does not support Windows."
      err "Download cc-switch-tui-windows-x64.zip from: ${RELEASES_URL}"
      exit 1
      ;;
    *)
      err "Unsupported OS: ${os}"
      err "See available assets: ${RELEASES_URL}"
      exit 1
      ;;
  esac

}

# ── download & extract ───────────────────────────────────────────────

download_asset() {
  local url="$1"
  local dest="$2"

  if command -v curl >/dev/null 2>&1; then
    curl --fail --location --silent --show-error --output "${dest}" "${url}"
  elif command -v wget >/dev/null 2>&1; then
    wget --quiet --output-document="${dest}" "${url}"
  else
    err "Neither curl nor wget found. Please install one and retry."
    exit 1
  fi
}

download() {
  local url dest

  if [[ "${VERSION}" == "latest" ]]; then
    url="${RELEASES_URL}/latest/download/${ASSET_NAME}"
  else
    url="${RELEASES_URL}/download/${VERSION}/${ASSET_NAME}"
  fi
  dest="${TMP_DIR}/${ASSET_NAME}"

  info "Downloading ${ASSET_NAME}"

  if download_asset "${url}" "${dest}"; then
    return 0
  fi

  rm -f "${dest}"
  warn "Download failed: ${url}"
  err "Unable to download the selected release asset."
  err "No binary was installed or replaced."
  err "See available assets: ${RELEASES_URL}"
  exit 1
}

verify_download() {
  local expected actual checksum_url
  if [[ "${VERSION}" == "latest" ]]; then
    checksum_url="${RELEASES_URL}/latest/download/checksums.txt"
  else
    checksum_url="${RELEASES_URL}/download/${VERSION}/checksums.txt"
  fi
  download_asset "${checksum_url}" "${TMP_DIR}/checksums.txt"
  expected="$(awk -v asset="${ASSET_NAME}" '$2 == asset { print $1 }' "${TMP_DIR}/checksums.txt")"
  if [[ ! "${expected}" =~ ^[0-9a-fA-F]{64}$ ]]; then
    err "Missing or ambiguous SHA-256 for ${ASSET_NAME}; nothing was installed."
    exit 1
  fi
  if command -v sha256sum >/dev/null 2>&1; then
    actual="$(sha256sum "${TMP_DIR}/${ASSET_NAME}")"
  elif command -v shasum >/dev/null 2>&1; then
    actual="$(shasum -a 256 "${TMP_DIR}/${ASSET_NAME}")"
  else
    err "SHA-256 verification requires sha256sum or shasum; nothing was installed."
    exit 1
  fi
  actual="${actual%% *}"
  if [[ "${actual}" != "${expected}" ]]; then
    err "SHA-256 verification failed; nothing was installed or replaced."
    exit 1
  fi
}

extract() {
  info "Extracting verified binary"
  local names details mode
  # List the whole archive: some tar implementations stop listing after the first
  # requested-name match even though -xO would concatenate duplicate members.
  names="$(LC_ALL=C tar -tzf "${TMP_DIR}/${ASSET_NAME}")"
  if ! printf '%s\n' "${names}" | awk -v binary="${BIN_NAME}" '
      $0 == binary { binaries++; next }
      $0 == "LICENSE" { licenses++; next }
      { bad = 1 }
      END { exit !(binaries == 1 && licenses <= 1 && !bad) }'; then
    err "Archive must contain exactly one root regular executable ${BIN_NAME}; nothing replaced."
    exit 1
  fi
  details="$(LC_ALL=C tar -tvzf "${TMP_DIR}/${ASSET_NAME}" "${BIN_NAME}")"
  mode="${details%% *}"
  if [[ "${mode}" != -??x* ]]; then
    err "Archive must contain exactly one root regular executable ${BIN_NAME}; nothing replaced."
    exit 1
  fi
  # Stream only the validated regular entry; never extract archive paths or links.
  LC_ALL=C tar -xOzf "${TMP_DIR}/${ASSET_NAME}" "${BIN_NAME}" > "${TMP_DIR}/${BIN_NAME}"

  if [[ ! -s "${TMP_DIR}/${BIN_NAME}" ]]; then
    err "Binary '${BIN_NAME}' not found in archive."
    exit 1
  fi
}

# ── install ──────────────────────────────────────────────────────────

install_binary() {
  mkdir -p "${INSTALL_DIR}"
  STAGED_TARGET="$(mktemp "${TARGET}.new.XXXXXX")"
  cp "${TMP_DIR}/${BIN_NAME}" "${STAGED_TARGET}"
  chmod 755 "${STAGED_TARGET}"
  mv -f "${STAGED_TARGET}" "${TARGET}"
  STAGED_TARGET=""
  if [[ ! -f "${TARGET}" || ! -x "${TARGET}" ]]; then
    err "Expected an executable at ${TARGET}"
    exit 1
  fi

  # macOS: clear Gatekeeper quarantine flag
  if [[ "$(uname -s)" == "Darwin" ]] && command -v xattr >/dev/null 2>&1; then
    xattr -cr "${TARGET}" 2>/dev/null || true
  fi
}

check_path_shadow() {
  local resolved
  resolved="$(command -v "${BIN_NAME}" 2>/dev/null || true)"

  if [[ -n "${resolved}" && "${resolved}" != "${TARGET}" ]]; then
    warn "${BIN_NAME} currently resolves to ${resolved}, so ${TARGET} may be shadowed."
  fi
}

check_path() {
  case ":${PATH}:" in
    *":${INSTALL_DIR}:"*)
      return 0
      ;;
  esac

  local shell_name profile cmd
  shell_name="$(basename "${SHELL:-bash}")"

  case "${shell_name}" in
    zsh)
      profile="\$HOME/.zshrc"
      cmd="export PATH=\"${INSTALL_DIR}:\$PATH\""
      ;;
    fish)
      profile="\$HOME/.config/fish/config.fish"
      cmd="fish_add_path ${INSTALL_DIR}"
      ;;
    *)
      profile="\$HOME/.bashrc"
      cmd="export PATH=\"${INSTALL_DIR}:\$PATH\""
      ;;
  esac

  warn "${INSTALL_DIR} is not in your PATH"
  printf '\n  Add this to %s:\n\n    %s\n\n' "${profile}" "${cmd}"
  printf '  Then restart your shell or run:\n\n    %s\n\n' "${cmd}"
}

detect_current_shell_name() {
  local shell_name
  shell_name="$(basename "${SHELL:-}")"

  if [[ -n "${shell_name}" ]]; then
    printf '%s' "${shell_name}"
  fi
}

print_completions_hint() {
  local shell_name="$1"

  case "${shell_name}" in
    bash|zsh)
      printf '  Optional: run \033[1m%s completions install --activate\033[0m to install and activate shell completions.\n' "${BIN_NAME}"
      printf '  Conservative path: \033[1m%s completions install\033[0m\n' "${BIN_NAME}"
      ;;
    "")
      printf '  Optional: run \033[1m%s completions install --activate\033[0m for managed bash/zsh completions, or use \033[1m%s completions <shell>\033[0m for raw generation.\n' "${BIN_NAME}" "${BIN_NAME}"
      ;;
    *)
      printf '  Managed completion install currently supports bash and zsh.\n'
      printf '  For %s, use the raw generator path: \033[1m%s completions %s\033[0m\n' "${shell_name}" "${BIN_NAME}" "${shell_name}"
      ;;
  esac
}

# ── main ─────────────────────────────────────────────────────────────

main() {
  trap cleanup EXIT
  trap 'on_error "${LINENO}"' ERR

  need_cmd uname
  need_cmd tar
  need_cmd mktemp

  case "${RELEASES_URL}" in
    https://*|http://127.0.0.1:*|http://localhost:*) ;;
    *) err "Release URLs require HTTPS (or a loopback test server)."; exit 1 ;;
  esac
  detect_asset
  confirm_overwrite_if_needed

  TMP_DIR="$(mktemp -d "${TMPDIR:-/tmp}/cc-switch-tui-install.XXXXXX")"

  download
  verify_download
  extract
  install_binary

  info "Installed ${BIN_NAME} to ${TARGET}"
  check_path_shadow
  check_path
  local shell_name
  shell_name="$(detect_current_shell_name)"
  if [[ -n "${shell_name}" ]]; then
    info "Detected shell: ${shell_name}"
  fi
  print_completions_hint "${shell_name}"
  printf '  Run \033[1m%s --version\033[0m to verify.\n\n' "${BIN_NAME}"
}

main "$@"
