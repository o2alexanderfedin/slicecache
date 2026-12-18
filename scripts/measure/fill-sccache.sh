#!/usr/bin/env bash
# MEAS-01: fill one fresh sccache cache from consecutive first-parent commits of SliceFS develop.
#
# usage: fill-sccache.sh [--name NAME] [--commits N] [--clean] [--source DIR] [--dry-run]
#
#   --name NAME    run name; cache $ROOT/sccache-NAME, logs $ROOT/logs/NAME (default: fill)
#   --commits N    build only the first N commits of the list (default: 20)
#   --clean        remove target/ before every commit (default: persistent target/)
#   --source DIR   SliceFS repo, read only (default: $HOME/projects/slicefs)
#   --dry-run      print the plan and exit; no clone, no build, no server
#
# Resumable: run the same command again after an interruption. Rows with rc 0 in fill.tsv are
# kept, the next commit is built, and neither target/ nor the cache is cleaned.
# The data root is $SLICECACHE_MEASURE_ROOT (default $HOME/slicecache-measure), outside the repo.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)"
# shellcheck source=lib.sh
. "$SCRIPT_DIR/lib.sh"

NAME=fill
NCOMMITS=20
CLEAN=0
SOURCE="$HOME/projects/slicefs"
DRY=0
PORT=4297
BUILD_CMD="cargo build --workspace --all-targets"
LAST_SHA=7cc309de11763952febce324ba9b6cbe0a0876bd

while [ $# -gt 0 ]; do
  case "$1" in
    --name) NAME="${2:-}"; shift 2 ;;
    --commits) NCOMMITS="${2:-}"; shift 2 ;;
    --clean) CLEAN=1; shift ;;
    --source) SOURCE="${2:-}"; shift 2 ;;
    --dry-run) DRY=1; shift ;;
    -h | --help) sed -n '2,15p' "$0"; exit 0 ;;
    *) die "unknown argument: $1" ;;
  esac
done

case "$NAME" in
  "" | */* | . | ..) die "bad --name '$NAME'" ;;
esac
case "$NCOMMITS" in
  "" | *[!0-9]*) die "bad --commits '$NCOMMITS'" ;;
esac
[ "$NCOMMITS" -ge 1 ] && [ "$NCOMMITS" -le 20 ] || die "--commits must be 1 to 20"
[ -d "$SOURCE/.git" ] || die "source $SOURCE is not a git repo"
SOURCE="$(phys "$SOURCE")"

require_toolchain
ROOT="$(measure_root)"
CLONE="$ROOT/slicefs-fill"
CACHE="$ROOT/sccache-$NAME"
LOG="$ROOT/logs/$NAME"
TSV="$LOG/fill.tsv"

# --- commit list: 20 lines, last one fixed -----------------------------------------------------
LIST="$SCRIPT_DIR/fill-commits.txt"
ALL=()
while IFS= read -r line || [ -n "$line" ]; do
  case "$line" in "" | "#"*) continue ;; esac
  case "$line" in
    *[!0-9a-f]*) die "bad line in fill-commits.txt: $line" ;;
  esac
  [ "${#line}" -eq 40 ] || die "bad SHA length in fill-commits.txt: $line"
  ALL+=("$line")
done <"$LIST"
[ "${#ALL[@]}" -eq 20 ] || die "fill-commits.txt must hold 20 commits, found ${#ALL[@]}"
[ "${ALL[19]}" = "$LAST_SHA" ] || die "fill-commits.txt must end at $LAST_SHA"
COMMITS=("${ALL[@]:0:$NCOMMITS}")
for c in "${COMMITS[@]}"; do
  git -C "$SOURCE" cat-file -e "$c^{commit}" 2>/dev/null || die "commit $c is missing in $SOURCE"
done
TREE_C="$(git -C "$SOURCE" rev-parse "$LAST_SHA^{tree}")"
TREE_T="$(git -C "$SOURCE" rev-parse "v2.7.0^{tree}")"
TREE_EQ=false
[ "$TREE_C" = "$TREE_T" ] && TREE_EQ=true

TARGET_MODE=persistent
[ "$CLEAN" -eq 1 ] && TARGET_MODE=clean

if [ "$DRY" -eq 1 ]; then
  echo "dry run, nothing is cloned, built or started"
  echo "root:        $(display_path "$ROOT")"
  echo "source:      $(display_path "$SOURCE") (read only)"
  echo "clone:       $(display_path "$CLONE")"
  echo "cache:       $(display_path "$CACHE")"
  echo "logs:        $(display_path "$LOG")"
  echo "port:        $PORT"
  echo "target mode: $TARGET_MODE"
  echo "tree of $LAST_SHA equals tag v2.7.0: $TREE_EQ"
  echo "env:"
  echo "  PATH=\$HOME/.cargo/bin:\$PATH"
  echo "  RUSTUP_TOOLCHAIN=$RUSTUP_TOOLCHAIN"
  echo "  RUSTC_WRAPPER=sccache"
  echo "  CARGO_INCREMENTAL=0"
  echo "  SCCACHE_DIR=$(display_path "$CACHE")"
  echo "  SCCACHE_CACHE_SIZE=50G"
  echo "  SCCACHE_SERVER_PORT=$PORT"
  echo "  SCCACHE_IDLE_TIMEOUT=0"
  echo "build:       $BUILD_CMD"
  echo "toolchain:   $(rustc -V)"
  echo "sccache:     $(sccache --version)"
  echo "commits (${#COMMITS[@]}):"
  for c in "${COMMITS[@]}"; do echo "  $c"; done
  exit 0
fi

# --- clone: one fixed path, the source working tree is never touched ---------------------------
if [ ! -d "$CLONE/.git" ]; then
  [ ! -e "$CLONE" ] || die "$CLONE exists but is not a git clone"
  git clone --quiet --local --no-checkout "$SOURCE" "$CLONE"
fi
for c in "${COMMITS[@]}"; do
  git -C "$CLONE" cat-file -e "$c^{commit}" 2>/dev/null || git -C "$CLONE" fetch --quiet origin
  git -C "$CLONE" cat-file -e "$c^{commit}" 2>/dev/null || die "commit $c is missing in the clone"
done
CLONE_RUSTC="$(cd "$CLONE" && rustc -V)"
case "$CLONE_RUSTC" in
  "rustc 1.100.1 "*) ;;
  *) die "inside the clone rustc is '$CLONE_RUSTC', need 1.100.1" ;;
esac

cache_file_list() {
  # sorted relative paths of all files in the cache, for the resume check
  (cd "$1" && find . -type f | LC_ALL=C sort)
}

# --- resume or cold start ---------------------------------------------------------------------
DONE=0
if [ -f "$TSV" ]; then
  [ "$(cat "$LOG/target_mode" 2>/dev/null || true)" = "$TARGET_MODE" ] ||
    die "this run used target mode '$(cat "$LOG/target_mode" 2>/dev/null || echo unknown)'; do not switch inside one fill"
  # keep the header and the rows with rc 0; a failed step is retried, never appended twice
  awk -F'\t' 'NR == 1 || $3 == "0"' "$TSV" >"$TSV.tmp"
  mv "$TSV.tmp" "$TSV"
  DONE=$(($(wc -l <"$TSV") - 1))
  [ "$DONE" -le "${#COMMITS[@]}" ] || die "$TSV has $DONE rows, more than the ${#COMMITS[@]} commits requested"
  i=0
  while [ "$i" -lt "$DONE" ]; do
    row_commit="$(awk -F'\t' -v n="$((i + 2))" 'NR == n {print $2}' "$TSV")"
    [ "$row_commit" = "${COMMITS[$i]}" ] || die "row $((i + 1)) of $TSV is $row_commit, expected ${COMMITS[$i]}"
    i=$((i + 1))
  done
  if [ "$DONE" -gt 0 ]; then
    # the cache must still hold every file the last kept step left, or the "fresh" cache is not a
    # full fill. A count is not enough: an interrupted step adds files that hide lost ones.
    [ -d "$CACHE" ] || die "cache $CACHE is missing; refusing to resume"
    list="$LOG/files-after-$(printf '%02d' "$DONE").txt"
    if [ -f "$list" ]; then
      missing="$(cache_file_list "$CACHE" | LC_ALL=C comm -23 "$list" - | wc -l | tr -d ' ')"
      [ "$missing" -eq 0 ] || die "cache lost $missing file(s) that step $DONE left; refusing to resume"
    else
      # runs started before the file lists existed: fall back to the count
      want="$(awk -F'\t' -v n="$((DONE + 1))" 'NR == n {print $5}' "$TSV")"
      have="$(jq -r '.files' <<<"$(plain_size "$CACHE")")"
      [ "$have" -ge "$want" ] || die "cache has $have files, but step $DONE ended with $want; refusing to resume"
    fi
  fi
  echo "resuming after step $DONE of ${#COMMITS[@]}"
else
  if [ -d "$CACHE" ] && [ -n "$(ls -A "$CACHE" 2>/dev/null)" ]; then
    die "$CACHE exists and is not empty, but there is no $TSV; refusing to mix runs"
  fi
  safe_rm_under_root "$CLONE/target"
  mkdir -p "$LOG"
  now_iso >"$LOG/started_at"
  echo "$TARGET_MODE" >"$LOG/target_mode"
  load_avg >"$LOG/load_avg_start"
  printf 'step\tcommit\trc\tseconds\tfiles_after\tapparent_bytes_after\n' >"$TSV"
fi

cleanup() {
  if [ "$SERVER_UP" -eq 1 ]; then server_stop || true; fi
}
trap cleanup EXIT

server_start "$PORT" "$CACHE"

# --- build loop --------------------------------------------------------------------------------
i="$DONE"
while [ "$i" -lt "${#COMMITS[@]}" ]; do
  step=$((i + 1))
  sha="${COMMITS[$i]}"
  stepname="$(printf '%02d' "$step")"
  echo "step $step/${#COMMITS[@]}: $sha"
  git -C "$CLONE" checkout --quiet --force --detach "$sha"
  if [ "$CLEAN" -eq 1 ]; then safe_rm_under_root "$CLONE/target"; fi
  t0="$(date +%s)"
  rc=0
  (cd "$CLONE" && $BUILD_CMD) >"$LOG/build-$stepname.log" 2>&1 || rc=$?
  secs=$(($(date +%s) - t0))
  sz="$(plain_size "$CACHE")"
  files="$(jq -r '.files' <<<"$sz")"
  apparent="$(jq -r '.apparent_bytes' <<<"$sz")"
  # the file list is written before the row, so a kept row always has its list
  cache_file_list "$CACHE" >"$LOG/files-after-$stepname.txt"
  printf '%s\t%s\t%s\t%s\t%s\t%s\n' "$step" "$sha" "$rc" "$secs" "$files" "$apparent" >>"$TSV"
  echo "  rc=$rc seconds=$secs files=$files apparent_bytes=$apparent"
  server_check "$CACHE"
  if [ "$rc" -ne 0 ]; then
    die "build failed for commit $sha (step $step); see $(display_path "$LOG/build-$stepname.log"); run the same command again to resume"
  fi
  i=$((i + 1))
done

# --- summary -----------------------------------------------------------------------------------
LOC_OK=false
server_location_ok "$CACHE" && LOC_OK=true
sccache --show-stats --stats-format json >"$LOG/stats.json"
server_stop
load_avg >"$LOG/load_avg_end"
FINISHED="$(now_iso)"

STEPS="$(tail -n +2 "$TSV" | jq -R -s '
  split("\n") | map(select(length > 0) | split("\t") | {
    step: (.[0] | tonumber), commit: .[1], rc: (.[2] | tonumber), seconds: (.[3] | tonumber),
    files_after: (.[4] | tonumber), apparent_bytes_after: (.[5] | tonumber) })')"
COMMITS_JSON="$(printf '%s\n' "${COMMITS[@]}" | jq -R . | jq -s .)"
SIZE="$(plain_size "$CACHE")"

jq -n \
  --arg name "$NAME" \
  --arg started_at "$(cat "$LOG/started_at")" \
  --arg finished_at "$FINISHED" \
  --arg source "$SOURCE" \
  --argjson commits "$COMMITS_JSON" \
  --arg last_commit "${COMMITS[$((${#COMMITS[@]} - 1))]}" \
  --argjson tree_eq "$TREE_EQ" \
  --arg clone "$CLONE" \
  --arg cache "$CACHE" \
  --arg toolchain "$CLONE_RUSTC" \
  --arg sccache_version "$(sccache --version)" \
  --arg build_command "$BUILD_CMD" \
  --arg wrapper "$RUSTC_WRAPPER" \
  --arg cache_size "$SCCACHE_CACHE_SIZE" \
  --argjson port "$PORT" \
  --arg idle "$SCCACHE_IDLE_TIMEOUT" \
  --arg incr "$CARGO_INCREMENTAL" \
  --arg target_mode "$TARGET_MODE" \
  --argjson loc_ok "$LOC_OK" \
  --arg load_start "$(cat "$LOG/load_avg_start")" \
  --arg load_end "$(cat "$LOG/load_avg_end")" \
  --argjson steps "$STEPS" \
  --argjson size "$SIZE" \
  --slurpfile stats "$LOG/stats.json" \
  '{
    name: $name, started_at: $started_at, finished_at: $finished_at,
    source: $source, branch: "develop, first-parent",
    commits: $commits, last_commit: $last_commit, tree_equals_tag_v2_7_0: $tree_eq,
    clone_path: $clone, cache_dir: $cache,
    toolchain: $toolchain, sccache_version: $sccache_version, build_command: $build_command,
    env: { CARGO_INCREMENTAL: $incr, RUSTC_WRAPPER: $wrapper, SCCACHE_CACHE_SIZE: $cache_size,
           SCCACHE_SERVER_PORT: $port, SCCACHE_IDLE_TIMEOUT: $idle },
    target_mode: $target_mode, cache_location_ok: $loc_ok,
    load_avg_start: $load_start, load_avg_end: $load_end,
    steps: $steps, total_seconds: ($steps | map(.seconds) | add // 0),
    cache: $size,
    stats_scope: "last server session (a resumed run restarts the server and resets its counters)",
    sccache_stats: $stats[0] }' >"$LOG/fill-summary.json"
scrub_home "$LOG/fill-summary.json"

echo "summary: $(display_path "$LOG/fill-summary.json")"
echo "cache plain size: $SIZE"
