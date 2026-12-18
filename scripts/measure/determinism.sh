#!/usr/bin/env bash
# MEAS-04 (builds): build one SliceFS commit twice from a removed target/ into two empty sccache
# caches, at the same clone path and with the same toolchain, then compare the caches at shell level.
#
# usage: determinism.sh [--commit SHA] [--fresh] [--source DIR] [--dry-run]
#
#   --commit SHA   commit to build (default: 7cc309de11763952febce324ba9b6cbe0a0876bd)
#   --fresh        remove both caches and the det logs first (otherwise non-empty caches are refused)
#   --source DIR   SliceFS repo, read only (default: $HOME/projects/slicefs)
#   --dry-run      print the plan and exit; no clone, no build, no server
#
# Runs: a = port 4301, cache $ROOT/det/cache-a; b = port 4302, cache $ROOT/det/cache-b.
# The member-level analysis of differing entries is done by the measure tool (plan 01-04).
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)"
# shellcheck source=lib.sh
. "$SCRIPT_DIR/lib.sh"

COMMIT=7cc309de11763952febce324ba9b6cbe0a0876bd
FRESH=0
SOURCE="$HOME/projects/slicefs"
DRY=0
PORT_A=4301
PORT_B=4302
BUILD_CMD="cargo build --workspace --all-targets"

while [ $# -gt 0 ]; do
  case "$1" in
    --commit) COMMIT="${2:-}"; shift 2 ;;
    --fresh) FRESH=1; shift ;;
    --source) SOURCE="${2:-}"; shift 2 ;;
    --dry-run) DRY=1; shift ;;
    -h | --help) sed -n '2,13p' "$0"; exit 0 ;;
    *) die "unknown argument: $1" ;;
  esac
done

case "$COMMIT" in
  "" | *[!0-9a-f]*) die "bad --commit '$COMMIT'" ;;
esac
[ "${#COMMIT}" -eq 40 ] || die "--commit needs a full 40 character SHA"
[ -d "$SOURCE/.git" ] || die "source $SOURCE is not a git repo"
SOURCE="$(phys "$SOURCE")"
git -C "$SOURCE" cat-file -e "$COMMIT^{commit}" 2>/dev/null || die "commit $COMMIT is missing in $SOURCE"

require_toolchain
ROOT="$(measure_root)"
CLONE="$ROOT/slicefs-det"
CACHE_A="$ROOT/det/cache-a"
CACHE_B="$ROOT/det/cache-b"
LOG="$ROOT/logs/det"

if [ "$DRY" -eq 1 ]; then
  echo "dry run, nothing is cloned, built or started"
  echo "root:      $(display_path "$ROOT")"
  echo "source:    $(display_path "$SOURCE") (read only)"
  echo "clone:     $(display_path "$CLONE")"
  echo "cache a:   $(display_path "$CACHE_A") (port $PORT_A)"
  echo "cache b:   $(display_path "$CACHE_B") (port $PORT_B)"
  echo "logs:      $(display_path "$LOG")"
  echo "commit:    $COMMIT"
  echo "toolchain: $(rustc -V)"
  echo "sccache:   $(sccache --version)"
  echo "build:     $BUILD_CMD (target/ removed before each run)"
  exit 0
fi

nonempty() { [ -d "$1" ] && [ -n "$(ls -A "$1" 2>/dev/null)" ]; }

if [ "$FRESH" -eq 1 ]; then
  safe_rm_under_root "$CACHE_A"
  safe_rm_under_root "$CACHE_B"
  safe_rm_under_root "$LOG"
else
  if nonempty "$CACHE_A" || nonempty "$CACHE_B"; then
    die "$CACHE_A or $CACHE_B is not empty; use --fresh (both caches must be empty at the start)"
  fi
fi
mkdir -p "$LOG" "$ROOT/det"

if [ ! -d "$CLONE/.git" ]; then
  [ ! -e "$CLONE" ] || die "$CLONE exists but is not a git clone"
  git clone --quiet --local --no-checkout "$SOURCE" "$CLONE"
fi
git -C "$CLONE" cat-file -e "$COMMIT^{commit}" 2>/dev/null || git -C "$CLONE" fetch --quiet origin
git -C "$CLONE" checkout --quiet --force --detach "$COMMIT"
CLONE_RUSTC="$(cd "$CLONE" && rustc -V)"
case "$CLONE_RUSTC" in
  "rustc 1.100.1 "*) ;;
  *) die "inside the clone rustc is '$CLONE_RUSTC', need 1.100.1" ;;
esac

cleanup() {
  if [ "$SERVER_UP" -eq 1 ]; then server_stop || true; fi
}
trap cleanup EXIT

# run_build RUN PORT CACHE: one cold build into an empty cache on its own server.
run_build() {
  local run="$1" port="$2" cache="$3" t0 rc=0 secs
  if nonempty "$cache"; then die "cache for run $run is not empty at the start: $cache"; fi
  server_start "$port" "$cache"
  safe_rm_under_root "$CLONE/target"
  echo "run $run: building $COMMIT on port $port"
  t0="$(date +%s)"
  (cd "$CLONE" && $BUILD_CMD) >"$LOG/build-$run.log" 2>&1 || rc=$?
  secs=$(($(date +%s) - t0))
  sccache --show-stats --stats-format json >"$LOG/stats-$run.json"
  server_check "$cache"
  server_stop
  plain_size "$cache" >"$LOG/size-$run.json"
  echo "$rc $secs" >"$LOG/result-$run.txt"
  echo "run $run: rc=$rc seconds=$secs"
  [ "$rc" -eq 0 ] || die "build $run failed; see $(display_path "$LOG/build-$run.log")"
}

run_build a "$PORT_A" "$CACHE_A"
run_build b "$PORT_B" "$CACHE_B"

# --- shell-level comparison --------------------------------------------------------------------
list_keys() {
  (cd "$1" && find . -type f ! -name CACHEDIR.TAG | sed 's|^\./||' | LC_ALL=C sort)
}
list_keys "$CACHE_A" >"$LOG/keys-a.txt"
list_keys "$CACHE_B" >"$LOG/keys-b.txt"
LC_ALL=C comm -12 "$LOG/keys-a.txt" "$LOG/keys-b.txt" >"$LOG/keys-common.txt"
LC_ALL=C comm -23 "$LOG/keys-a.txt" "$LOG/keys-b.txt" >"$LOG/keys-only-a.txt"
LC_ALL=C comm -13 "$LOG/keys-a.txt" "$LOG/keys-b.txt" >"$LOG/keys-only-b.txt"
KA="$(wc -l <"$LOG/keys-a.txt" | tr -d ' ')"
KB="$(wc -l <"$LOG/keys-b.txt" | tr -d ' ')"
KC="$(wc -l <"$LOG/keys-common.txt" | tr -d ' ')"
KOA="$(wc -l <"$LOG/keys-only-a.txt" | tr -d ' ')"
KOB="$(wc -l <"$LOG/keys-only-b.txt" | tr -d ' ')"

: >"$LOG/differ.txt"
SAME=0
DIFF=0
while IFS= read -r key || [ -n "$key" ]; do
  if cmp -s "$CACHE_A/$key" "$CACHE_B/$key"; then
    SAME=$((SAME + 1))
  else
    DIFF=$((DIFF + 1))
    printf '%s\n' "$key" >>"$LOG/differ.txt"
  fi
done <"$LOG/keys-common.txt"

if [ "$KOA" -ne 0 ] || [ "$KOB" -ne 0 ]; then
  VERDICT=keys_differ
elif [ "$DIFF" -eq 0 ]; then
  VERDICT=identical
else
  VERDICT=keys_equal_bytes_differ
fi

run_json() {
  local run="$1" port="$2" rc secs
  read -r rc secs <"$LOG/result-$run.txt"
  jq -n --argjson port "$port" --argjson rc "$rc" --argjson seconds "$secs" \
    --slurpfile size "$LOG/size-$run.json" --slurpfile stats "$LOG/stats-$run.json" \
    '{port: $port, rc: $rc, seconds: $seconds, files: $size[0].files,
      apparent_bytes: $size[0].apparent_bytes, sccache_stats: $stats[0]}'
}

jq -n \
  --arg commit "$COMMIT" \
  --arg clone "$CLONE" \
  --arg toolchain "$CLONE_RUSTC" \
  --arg sccache_version "$(sccache --version)" \
  --arg build_command "$BUILD_CMD" \
  --arg target_note "target/ removed before each build; both caches empty at start; same clone path, same toolchain; one server per run" \
  --argjson run_a "$(run_json a "$PORT_A")" \
  --argjson run_b "$(run_json b "$PORT_B")" \
  --argjson ka "$KA" --argjson kb "$KB" --argjson kc "$KC" --argjson koa "$KOA" --argjson kob "$KOB" \
  --argjson same "$SAME" --argjson diff "$DIFF" \
  --arg verdict "$VERDICT" \
  --arg cache_a "$CACHE_A" --arg cache_b "$CACHE_B" \
  '{commit: $commit, clone_path: $clone, toolchain: $toolchain, sccache_version: $sccache_version,
    build_command: $build_command, target_note: $target_note,
    runs: {a: $run_a, b: $run_b},
    keys: {a: $ka, b: $kb, common: $kc, only_a: $koa, only_b: $kob},
    byte_identical: $same, differ: $diff, verdict: $verdict,
    cache_a: $cache_a, cache_b: $cache_b}' >"$LOG/determinism-builds.json"
scrub_home "$LOG/determinism-builds.json"

echo "verdict: $VERDICT (keys a=$KA b=$KB common=$KC only_a=$KOA only_b=$KOB, byte-identical=$SAME, differ=$DIFF)"
echo "record: $(display_path "$LOG/determinism-builds.json")"
