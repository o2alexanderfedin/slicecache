#!/usr/bin/env bash
# Shared guards for the Phase 1 measurement scripts (fill-sccache.sh, determinism.sh).
# Sourced, never run. It defines functions only. Compatible with macOS bash 3.2 and BSD tools.
#
# Safety rules enforced here (threat model T-01-06 to T-01-10 of plan 01-02):
#   - no sccache server ever uses the aged cache as its directory
#   - the default sccache port 4226 is never started, checked or stopped
#   - rm -rf runs only on strict descendants of the data root
#   - the data root is never "/", $HOME, inside the repo, or inside the aged cache

AGED_CACHE="${HOME}/Library/Caches/Mozilla.sccache"
DEFAULT_SCCACHE_PORT=4226
EXPECTED_CACHE_SIZE=53687091200
SERVER_UP=0

die() {
  echo "ERROR: $*" >&2
  exit 1
}

# Physical absolute path of an existing directory.
phys() {
  (cd "$1" 2>/dev/null && pwd -P)
}

# Physical absolute path of any path, even when it does not exist yet: the nearest
# existing ancestor is resolved with pwd -P and the missing tail is appended as written.
phys_any() {
  local p="$1" tail="" base parent
  case "$p" in
    /*) ;;
    *) p="$(pwd -P)/$p" ;;
  esac
  while [ ! -d "$p" ]; do
    base="$(basename "$p")"
    parent="$(dirname "$p")"
    case "$base" in
      "" | "." | "..") die "refusing a path with a '.' or '..' tail: $1" ;;
    esac
    tail="/$base$tail"
    p="$parent"
    [ "$p" = "/" ] && break
  done
  p="$(phys "$p")" || die "cannot resolve $1"
  if [ "$p" = "/" ]; then
    printf '%s\n' "${tail:-/}"
  else
    printf '%s%s\n' "$p" "$tail"
  fi
}

# path_within CHILD PARENT: success when CHILD equals PARENT or lies inside it.
path_within() {
  case "$1" in
    "$2" | "$2"/*) return 0 ;;
  esac
  return 1
}

# True when the (resolved) path equals or lies inside the aged cache.
in_aged_cache() {
  local p aged
  p="$(phys_any "$1")" || die "cannot resolve $1"
  aged="$(phys_any "$AGED_CACHE")" || die "cannot resolve the aged cache path"
  [ -n "$p" ] && [ -n "$aged" ] || die "empty resolved path"
  path_within "$p" "$aged" || path_within "$p" "$AGED_CACHE"
}

# Print the data root. Created when missing, after all refusal checks passed.
measure_root() {
  local root repo home
  root="${SLICECACHE_MEASURE_ROOT:-$HOME/slicecache-measure}"
  [ -n "$root" ] || die "empty data root"
  root="$(phys_any "$root")" || die "cannot resolve the data root"
  [ -n "$root" ] || die "empty resolved data root"
  home="$(phys "$HOME")" || die "cannot resolve HOME"
  [ "$root" != "/" ] || die "data root must not be /"
  [ "$root" != "$home" ] || die "data root must not be HOME"
  repo="$(cd "$(dirname "${BASH_SOURCE[0]}")" && git rev-parse --show-toplevel 2>/dev/null || true)"
  if [ -n "$repo" ]; then
    repo="$(phys "$repo")" || die "cannot resolve the repo root"
    if path_within "$root" "$repo"; then
      die "data root $root lies inside the repo $repo"
    fi
  fi
  if in_aged_cache "$root"; then
    die "data root $root equals or lies inside the aged cache"
  fi
  mkdir -p "$root" || die "cannot create the data root $root"
  printf '%s\n' "$root"
}

# Pin the toolchain and check it: rustc 1.100.1 and sccache 0.20.x (RESEARCH Pitfall 1).
require_toolchain() {
  export PATH="$HOME/.cargo/bin:$PATH"
  export RUSTUP_TOOLCHAIN=1.100.1
  local r s
  r="$(rustc -V 2>&1)" || die "rustc not usable: $r"
  case "$r" in
    "rustc 1.100.1 "*) ;;
    *) die "wrong toolchain: '$r' (need rustc 1.100.1)" ;;
  esac
  s="$(sccache --version 2>&1)" || die "sccache not usable: $s"
  case "$s" in
    "sccache 0.20."*) ;;
    *) die "wrong sccache: '$s' (need sccache 0.20.x)" ;;
  esac
}

# Die when DIR equals or lies inside the aged cache.
refuse_aged_dir() {
  if in_aged_cache "$1"; then
    die "$1 equals or lies inside the aged cache; it is read-only input and never an SCCACHE_DIR"
  fi
}

# Remove PATH only when it is a strict descendant of the data root. Absent is fine.
safe_rm_under_root() {
  local p="$1" root target
  [ -n "$p" ] || die "safe_rm_under_root: empty path"
  [ -e "$p" ] || [ -L "$p" ] || return 0
  root="$(measure_root)" || die "cannot resolve the data root"
  target="$(phys_any "$p")" || die "cannot resolve $p"
  [ -n "$root" ] && [ -n "$target" ] || die "safe_rm_under_root: empty root or target"
  case "$target" in
    "$root"/*) ;;
    *) die "refusing to delete $target: not a strict descendant of the data root $root" ;;
  esac
  if in_aged_cache "$target"; then
    die "refusing to delete $target: inside the aged cache"
  fi
  rm -rf -- "$target"
}

# Stop the server on SCCACHE_SERVER_PORT; "not running" is fine. Never port 4226.
server_stop() {
  [ -n "${SCCACHE_SERVER_PORT:-}" ] || die "server_stop: SCCACHE_SERVER_PORT is not set"
  [ "$SCCACHE_SERVER_PORT" != "$DEFAULT_SCCACHE_PORT" ] || die "server_stop: refusing the default port $DEFAULT_SCCACHE_PORT"
  sccache --stop-server >/dev/null 2>&1 || true
  SERVER_UP=0
}

# Print "<cache_location>|<max_cache_size>" from the server on SCCACHE_SERVER_PORT.
server_info() {
  sccache --show-stats --stats-format json 2>/dev/null | jq -r '"\(.cache_location)|\(.max_cache_size)"'
}

# Silent check: success when the running server uses DIR and the 50G limit.
server_location_ok() {
  local dir info loc size
  dir="$(phys "$1")" || return 1
  info="$(server_info)" || return 1
  loc="${info%|*}"
  size="${info##*|}"
  case "$loc" in
    *"\"$dir\""*) ;;   # sccache prints: Local disk: "<dir>"; the quotes stop a prefix match
    *) return 1 ;;
  esac
  [ "$size" = "$EXPECTED_CACHE_SIZE" ]
}

# Die unless the running server writes to DIR (Pitfall 3: the server fixes its settings at start).
server_check() {
  local dir info
  dir="$(phys "$1")" || die "server_check: $1 does not exist"
  info="$(server_info)" || die "server_check: cannot read server stats on port ${SCCACHE_SERVER_PORT:-?}"
  echo "server check: port ${SCCACHE_SERVER_PORT:-?} cache_location='${info%|*}' max_cache_size=${info##*|}"
  server_location_ok "$dir" || die "server on port ${SCCACHE_SERVER_PORT:-?} does not use $dir with a 50G limit"
}

# Start a dedicated server on PORT with cache directory DIR and export the build environment.
server_start() {
  local port="${1:-}" dir="${2:-}"
  [ -n "$port" ] || die "server_start: empty port"
  [ "$port" != "$DEFAULT_SCCACHE_PORT" ] || die "server_start: refusing the default port $DEFAULT_SCCACHE_PORT"
  [ -n "$dir" ] || die "server_start: empty directory"
  refuse_aged_dir "$dir"
  mkdir -p "$dir"
  dir="$(phys "$dir")"
  export SCCACHE_SERVER_PORT="$port"
  export SCCACHE_DIR="$dir"
  export SCCACHE_CACHE_SIZE=50G
  export SCCACHE_IDLE_TIMEOUT=0
  export RUSTC_WRAPPER=sccache
  export CARGO_INCREMENTAL=0
  # A server left by a killed run may hold another directory: stop it, then start ours.
  sccache --stop-server >/dev/null 2>&1 || true
  sccache --start-server >/dev/null 2>&1 || die "could not start the sccache server on port $port"
  SERVER_UP=1
  server_check "$dir"
}

# One JSON object {files, apparent_bytes, allocated_bytes, du_k} over regular files except CACHEDIR.TAG.
plain_size() {
  local dir="$1" du_k
  if [ ! -d "$dir" ]; then
    printf '{"files":0,"apparent_bytes":0,"allocated_bytes":0,"du_k":0}\n'
    return 0
  fi
  du_k="$(du -sk "$dir" | awk '{print $1}')"
  find "$dir" -type f ! -name CACHEDIR.TAG -exec stat -f '%z %b' {} + 2>/dev/null |
    awk -v duk="$du_k" '
      { n++; a += $1; b += $2 }
      END { printf "{\"files\":%d,\"apparent_bytes\":%.0f,\"allocated_bytes\":%.0f,\"du_k\":%d}\n", n, a, b * 512, duk }'
}

# Replace a leading $HOME with ~.
display_path() {
  case "$1" in
    "$HOME") printf '~\n' ;;
    "$HOME"/*) printf '~%s\n' "${1#"$HOME"}" ;;
    *) printf '%s\n' "$1" ;;
  esac
}

# Replace every occurrence of the $HOME value in FILE with ~ (published files must not carry home paths).
scrub_home() {
  HOME_V="$HOME" perl -pi -e 's/\Q$ENV{HOME_V}\E/~/g' "$1"
}

now_iso() {
  date -u +"%Y-%m-%dT%H:%M:%SZ"
}

load_avg() {
  sysctl -n vm.loadavg | tr -d '{}' | awk '{$1=$1; print}'
}
