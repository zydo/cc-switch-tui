#!/usr/bin/env bash
# Run cc-switch-tui tests or commands in a disposable Linux container that
# cannot see the host HOME, live app configs, ignored files or Git metadata.
#
# The source snapshot is streamed into the container as a tar archive; no host
# directory is bind-mounted. Only named Docker volumes for the Cargo registry
# and build output persist between runs.
#
# Known limitation: code running in the sandbox can modify the shared Cargo
# registry volume. That never reaches the host; remove the volume
# (docker volume rm cc-switch-tui-sandbox-cargo) if you suspect it.

set -euo pipefail

usage() {
  cat <<'EOF'
Usage: scripts/sandbox.sh [options] [-- command ...]

Runs inside src-tauri/ as the unprivileged user "tester" with an isolated HOME
and every app config override pointing into it.

Without a command, runs the CI test suite: library unit tests, binary unit
tests and all integration tests, serialized. Every stage runs even if an
earlier one fails.

Options:
  --ref REF             Snapshot a commit (git archive) instead of the working
                        tree. Use it to run the same tests on a baseline.
  --target-volume NAME  Docker volume for CARGO_TARGET_DIR
                        (default: cc-switch-tui-sandbox-target). Runs sharing
                        a volume wait for each other.
  --shell               Open an interactive shell instead of running a command.
  -h, --help            Show this help.

Examples:
  scripts/sandbox.sh
  scripts/sandbox.sh -- cargo test --test provider_commands
  scripts/sandbox.sh -- cargo run -- provider list
  scripts/sandbox.sh --ref main --target-volume cc-switch-tui-sandbox-base \
    -- cargo test --lib -- --test-threads=1
EOF
}

RUST_VERSION="1.91.1"
CARGO_VOLUME="cc-switch-tui-sandbox-cargo"
TARGET_VOLUME="cc-switch-tui-sandbox-target"
LABEL="cc-switch-tui-sandbox=1"
REF=""
SHELL_MODE=0

while [ $# -gt 0 ]; do
  case "$1" in
    --ref) REF="${2:?--ref needs a value}"; shift 2 ;;
    --target-volume) TARGET_VOLUME="${2:?--target-volume needs a value}"; shift 2 ;;
    --shell) SHELL_MODE=1; shift ;;
    -h|--help) usage; exit 0 ;;
    --) shift; break ;;
    *) printf 'Unknown option: %s\n\n' "$1" >&2; usage >&2; exit 2 ;;
  esac
done

if [ "$SHELL_MODE" -eq 1 ]; then
  if [ $# -gt 0 ]; then
    printf '%s\n' '--shell does not take a command.' >&2
    exit 2
  fi
  if [ ! -t 0 ] || [ ! -t 1 ]; then
    printf '%s\n' '--shell needs an interactive terminal.' >&2
    exit 2
  fi
fi

# The name ends up inside a comma-separated --mount option, so allow only
# plain volume names.
case "$TARGET_VOLUME" in
  ''|[!A-Za-z0-9]*|*[!A-Za-z0-9_.-]*) volume_name_ok=0 ;;
  *) volume_name_ok=1 ;;
esac
if [ "$volume_name_ok" -eq 0 ] \
  || [ "$TARGET_VOLUME" = "$CARGO_VOLUME" ] \
  || [ "${TARGET_VOLUME#cc-switch-tui-sandbox-src-}" != "$TARGET_VOLUME" ]; then
  printf 'Invalid --target-volume name: %s\n' "$TARGET_VOLUME" >&2
  exit 2
fi

REPO_ROOT="$(git -C "$(dirname "$0")" rev-parse --show-toplevel)"
cd "$REPO_ROOT"

toolchain="$(sed -n 's/^channel *= *"\(.*\)"/\1/p' src-tauri/rust-toolchain.toml)"
if [ "$toolchain" != "$RUST_VERSION" ]; then
  printf 'rust-toolchain.toml pins %s but this script uses %s; update RUST_VERSION.\n' \
    "$toolchain" "$RUST_VERSION" >&2
  exit 1
fi

# Paths that must never reach the container, even if someone tracks them by
# mistake. Ignored files are already excluded because only tracked paths are sent.
SECRET_PATTERN='(^|/)(\.release-keys|\.env|\.env\.local|\.npmrc|\.git)(/|$)|\.(pem|key|p12|pfx)$|(^|/)[^/]*secret[^/]*$'

FILE_LIST=""
STAGING_VOLUME=""
CONTAINER=""
cleanup() {
  if [ -n "$CONTAINER" ]; then docker rm -f "$CONTAINER" > /dev/null 2>&1 || true; fi
  if [ -n "$STAGING_VOLUME" ]; then docker volume rm -f "$STAGING_VOLUME" > /dev/null 2>&1 || true; fi
  if [ -n "$FILE_LIST" ]; then rm -f "$FILE_LIST"; fi
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

if [ -z "$REF" ]; then
  FILE_LIST="$(mktemp)"
  # Tracked paths (including intent-to-add) that exist in the working tree as
  # regular files or symlinks. A tracked path replaced by a directory would
  # pull in untracked contents, and a symlinked parent directory would read
  # files from outside the repository, so both are refused.
  bad_paths=""
  while IFS= read -r -d '' path; do
    if [ -L "$path" ] || [ -f "$path" ]; then
      printf '%s\0' "$path" >> "$FILE_LIST"
    elif [ -e "$path" ]; then
      bad_paths="${bad_paths}${path} (not a regular file)"$'\n'
    fi
  done < <(git ls-files -z --cached)
  while IFS= read -r dir; do
    if [ -L "$dir" ]; then bad_paths="${bad_paths}${dir} (symlinked directory)"$'\n'; fi
  done < <(git ls-files --cached | awk -F/ '{p=""; for (i=1;i<NF;i++) {p=p (i>1?"/":"") $i; print p}}' | sort -u)
  if [ -n "$bad_paths" ]; then
    printf 'Refusing to snapshot these tracked paths:\n%s' "$bad_paths" >&2
    exit 1
  fi
  leaked="$(tr '\0' '\n' < "$FILE_LIST" | grep -E "$SECRET_PATTERN" || true)"
  untracked="$(git ls-files --others --exclude-standard)"
  if [ -n "$untracked" ]; then
    printf 'sandbox: untracked files are not sent; mark new ones with git add -N:\n%s\n' \
      "$untracked" >&2
  fi
else
  # Resolve once so the checked tree and the archived tree are the same commit.
  COMMIT="$(git rev-parse --verify --quiet "${REF}^{commit}")" \
    || { printf 'Unknown ref: %s\n' "$REF" >&2; exit 1; }
  leaked="$(git ls-tree -r --name-only "$COMMIT" | grep -E "$SECRET_PATTERN" || true)"
fi
if [ -n "$leaked" ]; then
  printf 'Refusing to send secret-looking tracked paths to the container:\n%s\n' "$leaked" >&2
  exit 1
fi

# The pinned Rust image plus zsh (needed by shell integration tests) and an
# unprivileged user. The tag carries a hash of this definition, so editing it
# builds a new image instead of silently reusing an old one.
DOCKERFILE="FROM rust:${RUST_VERSION}
RUN apt-get update \\
 && apt-get install -y --no-install-recommends zsh passwd \\
 && rm -rf /var/lib/apt/lists/* \\
 && useradd --create-home --uid 1000 --shell /bin/bash tester \\
 && rustup component add rustfmt clippy
"
IMAGE="cc-switch-tui-sandbox:${RUST_VERSION}-$(printf '%s' "$DOCKERFILE" | shasum -a 256 | cut -c1-12)"
if ! docker image inspect "$IMAGE" > /dev/null 2>&1; then
  printf '%s' "$DOCKERFILE" | docker build --label "$LABEL" -t "$IMAGE" -
fi

if [ "$SHELL_MODE" -eq 1 ]; then
  RUN_CMD='exec bash'
elif [ $# -gt 0 ]; then
  RUN_CMD="$(printf '%q ' "$@")"
else
  # Run every stage like CI's separate jobs, then summarize. Expanded by the
  # container shell.
  # shellcheck disable=SC2016
  RUN_CMD='status=0
for stage in "--lib" "--bin cc-switch-tui" "--no-fail-fast --test *"; do
  set +e
  set -f; cargo test --locked $stage -- --test-threads=1; code=$?; set +f
  set -e
  summary="${summary:-}cargo test $stage: exit $code
"
  [ "$code" -eq 0 ] || status=1
done
printf "\nsandbox suite summary:\n%s" "$summary"
exit "$status"'
fi

# A unique name per run; refuse to reuse a leftover volume, which could carry
# files from an older snapshot.
RUN_ID="$$-${RANDOM}${RANDOM}-$(date +%s)"
STAGING_VOLUME="cc-switch-tui-sandbox-src-${RUN_ID}"
if docker volume inspect "$STAGING_VOLUME" > /dev/null 2>&1; then
  printf 'Staging volume %s already exists; refusing to reuse it.\n' "$STAGING_VOLUME" >&2
  STAGING_VOLUME=""
  exit 1
fi
docker volume create --label "$LABEL" "$STAGING_VOLUME" > /dev/null

CONTAINER="cc-switch-tui-sandbox-stage-${RUN_ID}"
if [ -z "$REF" ]; then
  COPYFILE_DISABLE=1 tar -cf - -n --null -T "$FILE_LIST"
else
  git archive --format=tar "$COMMIT"
fi | docker run --rm -i --name "$CONTAINER" --label "$LABEL" \
  --mount "type=volume,src=${STAGING_VOLUME},dst=/work" "$IMAGE" \
  tar -xf - -C /work --no-same-owner --warning=no-unknown-keyword

# Runs as root only to check isolation, take the build lock and fix ownership,
# then drops to tester. Expansions are meant for the container shell, hence
# the single quotes.
# shellcheck disable=SC2016
CONTAINER_SCRIPT='
set -eu
for forbidden in /work/.git /work/.release-keys /work/.env /work/.localonly; do
  if [ -e "$forbidden" ]; then echo "sandbox: $forbidden must not exist" >&2; exit 1; fi
done
if awk "{print \$4}" /proc/self/mountinfo \
  | grep -qE "^/(Users|home|root|host_mnt|run/host_mark)(/|$)"; then
  echo "sandbox: a host directory is mounted" >&2; exit 1
fi
# Runs sharing a target volume take turns. Source mtimes are reset only after
# the lock is held, so they are newer than any build output from another
# snapshot and Cargo rebuilds instead of reusing it.
exec 9> /cache/target/.sandbox.lock
if ! flock -n 9; then
  echo "sandbox: waiting for another run using this target volume" >&2
  flock 9
fi
find /work -exec touch -h {} +
chown -R tester:tester /work
for cache in /cache/cargo /cache/target; do
  [ "$(stat -c %U "$cache")" = tester ] || chown -R tester:tester "$cache"
done
exec runuser -u tester -- bash -c '"'"'
set -eu
export HOME=/home/tester USERPROFILE=/home/tester
export CC_SWITCH_TUI_CONFIG_DIR="$HOME/.cc-switch-tui"
export CLAUDE_CONFIG_DIR="$HOME/.claude"
export CODEX_HOME="$HOME/.codex"
export XDG_CONFIG_HOME="$HOME/.config"
export XDG_RUNTIME_DIR="$HOME/.runtime"
export XDG_STATE_HOME="$HOME/.state"
export CARGO_HOME=/cache/cargo CARGO_TARGET_DIR=/cache/target
export PATH="/usr/local/cargo/bin:$PATH" RUST_TEST_THREADS=1
mkdir -p "$XDG_RUNTIME_DIR" && chmod 700 "$XDG_RUNTIME_DIR"
cd /work/src-tauri
eval "$RUN_CMD"
'"'"'
'

CONTAINER="cc-switch-tui-sandbox-run-${RUN_ID}"
docker_args=(run --rm -i --init --name "$CONTAINER" --label "$LABEL"
  --mount "type=volume,src=${STAGING_VOLUME},dst=/work"
  --mount "type=volume,src=${CARGO_VOLUME},dst=/cache/cargo"
  --mount "type=volume,src=${TARGET_VOLUME},dst=/cache/target"
  -e "RUN_CMD=${RUN_CMD}")
# With a terminal, run in the foreground so `cargo run` can drive the TUI;
# docker forwards terminal signals itself. Otherwise run in the background and
# wait, so a signal reaches the traps promptly and cleanup removes the
# container before its volume.
if [ -t 0 ] && [ -t 1 ]; then
  docker_args+=(-t)
  docker "${docker_args[@]}" "$IMAGE" sh -c "$CONTAINER_SCRIPT"
else
  docker "${docker_args[@]}" "$IMAGE" sh -c "$CONTAINER_SCRIPT" <&0 &
  wait $! || exit $?
fi
