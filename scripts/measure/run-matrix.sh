#!/usr/bin/env bash
# Phase 1 measurement matrix runner (MEAS-02, MEAS-03).
#
# Stores one sccache cache in SliceFS stores, in both modes at three chunk profiles, and
# writes one JSON per run. The aged cache is read through an APFS clone snapshot taken under
# the data root, so the original is only read.
#
#   scripts/measure/run-matrix.sh --cache fresh|aged [--jobs N] [--aged-source DIR]
#                                 [--publish DIR] [--dry-run]
#
# Resumable: a cell whose result file exists with identities_ok true is kept; an unfinished
# store is removed and redone. Compatible with macOS bash 3.2.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO="$(cd "$SCRIPT_DIR/../.." && pwd -P)"
# shellcheck source=lib.sh
. "$SCRIPT_DIR/lib.sh"

CACHE=""
JOBS=4
AGED_SOURCE="$AGED_CACHE"
PUBLISH="$REPO/docs/measurements/phase-01-dedup"
DRY_RUN=0
MIN_FREE_KIB=$((20 * 1024 * 1024))

usage() {
  echo "usage: $0 --cache fresh|aged [--jobs N] [--aged-source DIR] [--publish DIR] [--dry-run]" >&2
  exit 2
}

while [ $# -gt 0 ]; do
  case "$1" in
    --cache) CACHE="${2:-}"; shift 2 ;;
    --jobs) JOBS="${2:-}"; shift 2 ;;
    --aged-source) AGED_SOURCE="${2:-}"; shift 2 ;;
    --publish) PUBLISH="${2:-}"; shift 2 ;;
    --dry-run) DRY_RUN=1; shift ;;
    *) usage ;;
  esac
done
case "$CACHE" in fresh | aged) ;; *) usage ;; esac
case "$JOBS" in '' | *[!0-9]*) die "--jobs needs a number" ;; esac
[ "$JOBS" -ge 1 ] || die "--jobs must be at least 1"

require_toolchain
ROOT="$(measure_root)" || die "cannot resolve the data root"
mkdir -p "$ROOT/stores" "$ROOT/results" "$ROOT/logs/runs" "$ROOT/logs/aged"
refuse_aged_dir "$ROOT/stores"

BIN="$REPO/target/release/slicecache-measure"

# Cells: "mode profile level check_reencode". The run id is <cache>-<mode>-<min>-<avg>-<max>-z<level>.
cells() {
  local mode prof
  for mode in raw decoded; do
    for prof in 2/4/16 4/8/32 16/64/256; do
      if [ "$mode" = decoded ] && [ "$prof" = 4/8/32 ]; then
        echo "$mode $prof 1 1"
      else
        echo "$mode $prof 1 0"
      fi
    done
  done
  if [ "$CACHE" = aged ]; then
    echo "decoded 4/8/32 3 0"
  fi
}

run_id_of() { # cache mode profile level
  printf '%s-%s-%s-z%s\n' "$1" "$2" "$(printf '%s' "$3" | tr '/' '-')" "$4"
}

result_ok() { # run_id
  [ -f "$ROOT/results/$1.json" ] && jq -e '.identities_ok == true' "$ROOT/results/$1.json" >/dev/null 2>&1
}

if [ "$CACHE" = fresh ]; then
  INPUT="$ROOT/sccache-fill"
  SUMMARY="$ROOT/logs/fill/fill-summary.json"
  [ -f "$SUMMARY" ] || die "missing $SUMMARY (run scripts/measure/fill-sccache.sh first)"
  jq -e '(.steps | length) == 20 and all(.steps[]; .rc == 0)' "$SUMMARY" >/dev/null ||
    die "the fill summary does not show 20 steps with rc 0"
  [ -d "$INPUT" ] || die "missing the fresh cache $INPUT"
else
  INPUT="$ROOT/aged-snapshot"
  [ -d "$AGED_SOURCE" ] || [ -d "$INPUT" ] || die "missing the aged cache $AGED_SOURCE"
fi
refuse_aged_dir "$INPUT"

if [ "$DRY_RUN" = 1 ]; then
  echo "cache      $CACHE"
  echo "input dir  $(display_path "$INPUT")"
  [ "$CACHE" = aged ] && echo "source     $(display_path "$AGED_SOURCE") (read only, cloned once)"
  echo "jobs       $JOBS"
  echo "publish    $(display_path "$PUBLISH")"
  cells | while read -r mode prof level chk; do
    id="$(run_id_of "$CACHE" "$mode" "$prof" "$level")"
    echo "cell       $id  store=$(display_path "$ROOT/stores/$id")  result=$(display_path "$ROOT/results/$id.json")  check_reencode=$chk"
  done
  exit 0
fi

# ---- aged snapshot (APFS clone, source only read) ----
take_snapshot() {
  local tmp="$ROOT/aged-snapshot.tmp" method before after snap try
  [ -d "$AGED_SOURCE" ] || die "missing the aged cache $AGED_SOURCE"
  for try in 1 2; do
    safe_rm_under_root "$tmp"
    before="$(plain_size "$AGED_SOURCE")"
    method=clone
    if ! cp -cRp "$AGED_SOURCE" "$tmp" 2>/dev/null; then
      safe_rm_under_root "$tmp"
      method=copy
      need_kib=$(($(jq -r '.allocated_bytes' <<<"$before") / 1024 + MIN_FREE_KIB))
      [ "$(df -k "$ROOT" | awk 'NR == 2 {print $4}')" -ge "$need_kib" ] || die "not enough space for a full copy of the aged cache"
      cp -Rp "$AGED_SOURCE" "$tmp" || die "cannot copy the aged cache"
    fi
    after="$(plain_size "$AGED_SOURCE")"
    snap="$(plain_size "$tmp")"
    if jq -ne --argjson b "$before" --argjson a "$after" --argjson s "$snap" \
      '$b.files == $a.files and $b.apparent_bytes == $a.apparent_bytes and $s.files == $b.files and $s.apparent_bytes == $b.apparent_bytes' >/dev/null; then
      mv "$tmp" "$INPUT"
      jq -n --arg source "$(display_path "$AGED_SOURCE")" --arg taken_at "$(now_iso)" --arg method "$method" \
        --argjson source_before "$before" --argjson source_after "$after" --argjson snapshot "$snap" \
        '{source: $source, taken_at: $taken_at, method: $method, source_before: $source_before, source_after: $source_after, snapshot: $snapshot}' \
        >"$ROOT/logs/aged/snapshot.json"
      echo "snapshot taken ($method): $(echo "$snap" | jq -c '{files, apparent_bytes}')"
      return 0
    fi
    echo "snapshot attempt $try: source or snapshot changed while copying; before=$before after=$after snap=$snap" >&2
  done
  safe_rm_under_root "$tmp"
  die "the aged cache changed during both snapshot attempts"
}

if [ "$CACHE" = aged ]; then
  if [ -d "$INPUT" ] && [ -f "$ROOT/logs/aged/snapshot.json" ]; then
    echo "reusing the existing snapshot $(display_path "$INPUT")"
  else
    if [ -d "$INPUT" ]; then die "$INPUT exists without logs/aged/snapshot.json; remove it by hand"; fi
    take_snapshot
  fi
fi

# ---- build once ----
(cd "$REPO" && env -u RUSTC_WRAPPER cargo build --release --locked -p slicecache-measure) ||
  die "release build failed"
[ -x "$BIN" ] || die "missing $BIN"
TOOL_SHA="$(git -C "$REPO" rev-parse HEAD)"
TOOL_TREE="$(git -C "$REPO" rev-parse HEAD:crates/slicecache-measure)"
if [ -n "$(git -C "$REPO" status --porcelain -- crates Cargo.toml Cargo.lock)" ]; then
  TOOL_DIRTY=true
else
  TOOL_DIRTY=false
fi
echo "tool: sha=$TOOL_SHA tree=$TOOL_TREE dirty=$TOOL_DIRTY"

run_cell() { # run_id mode profile level check
  local id="$1" mode="$2" prof="$3" level="$4" chk="$5"
  local store="$ROOT/stores/$id" raw="$ROOT/results/$id.raw.json"
  local log="$ROOT/logs/runs/$id.log" st="$ROOT/logs/runs/$id.status"
  local rc rss wall du extra=""
  [ "$chk" = 1 ] && extra="--check-reencode"
  rm -f "${raw:?}" "${st:?}"
  set +e
  # shellcheck disable=SC2086
  /usr/bin/time -l "$BIN" ingest --cache "$INPUT" --store "$store" --mode "$mode" \
    --profile "$prof" --zstd-level "$level" $extra --json "$raw" >"$ROOT/logs/runs/$id.out" 2>"$log"
  rc=$?
  set -e
  echo "$rc" >"$st"
  [ "$rc" = 0 ] || return 0
  rss="$(awk '/maximum resident set size/ {print $1}' "$log" | tail -n 1)"
  wall="$(awk '$2 == "real" {print $1}' "$log" | tail -n 1)"
  du="$(du -sk "$store" | awk '{print $1}')"
  [ -n "$rss" ] && [ -n "$wall" ] || { echo "no time -l figures in $log" >&2; echo 99 >"$st"; return 0; }
  jq --arg run_id "$id" --arg cache_label "$CACHE" --arg sha "$TOOL_SHA" --arg tree "$TOOL_TREE" \
    --argjson dirty "$TOOL_DIRTY" --argjson jobs "$JOBS" --argjson rss "$rss" --argjson wall "$wall" --argjson du "$du" \
    '. + {run_id: $run_id, cache_label: $cache_label, tool_git_sha: $sha, tool_tree: $tree, tool_dirty: $dirty,
          parallel_jobs: $jobs, max_rss_bytes: $rss, wall_s: $wall, store_du_k: $du}' \
    "$raw" >"$ROOT/results/$id.json.tmp" && mv "$ROOT/results/$id.json.tmp" "$ROOT/results/$id.json" && rm -f "${raw:?}"
}

IDS=""
while read -r mode prof level chk; do
  id="$(run_id_of "$CACHE" "$mode" "$prof" "$level")"
  IDS="$IDS $id"
  if result_ok "$id"; then
    echo "skip $id (result exists)"
    continue
  fi
  free_kib="$(df -k "$ROOT" | awk 'NR == 2 {print $4}')"
  # the stores of the jobs already running are still growing, so keep 20 GiB per job
  [ "$free_kib" -ge $((MIN_FREE_KIB * JOBS)) ] || die "less than 20 GiB per job free under the data root"
  safe_rm_under_root "$ROOT/stores/$id"
  safe_rm_under_root "$ROOT/results/$id.json"
  while [ "$(jobs -rp | wc -l | tr -d ' ')" -ge "$JOBS" ]; do
    sleep 2
  done
  echo "start $id  ($(now_iso), load $(load_avg))"
  run_cell "$id" "$mode" "$prof" "$level" "$chk" </dev/null &
done < <(cells)
wait

FAILED=""
for id in $IDS; do
  result_ok "$id" || FAILED="$FAILED $id"
done
[ -z "$FAILED" ] || die "failed or incomplete runs:$FAILED (logs: $ROOT/logs/runs)"

# ---- consistency gate over this cache's results ----
FILES=""
for id in $IDS; do FILES="$FILES $ROOT/results/$id.json"; done
# shellcheck disable=SC2086
jq -s -e '
  ([.[].input_digest] | unique | length) == 1 and
  ([.[].files.counted] | unique | length) == 1 and
  ([.[].orig_bytes] | unique | length) == 1 and
  all(.[]; .identities_ok == true) and
  ([.[].tool_tree] | unique | length) == 1 and
  all(.[]; .tool_dirty == false)' $FILES >/dev/null ||
  die "results of this cache disagree (input_digest, files, orig_bytes, identities, tool_tree or tool_dirty)"

# ---- publish ----
mkdir -p "$PUBLISH/runs"
for id in $IDS; do
  cp "$ROOT/results/$id.json" "$PUBLISH/runs/$id.json"
  scrub_home "$PUBLISH/runs/$id.json"
done
if [ "$CACHE" = aged ]; then
  cp "$ROOT/logs/aged/snapshot.json" "$PUBLISH/aged-snapshot.json"
  scrub_home "$PUBLISH/aged-snapshot.json"
fi
# shellcheck disable=SC2046
jq -s 'sort_by(.run_id)' "$PUBLISH"/runs/*.json >"$PUBLISH/matrix.json.tmp"
jq -e '([.[].tool_tree] | unique | length) == 1' "$PUBLISH/matrix.json.tmp" >/dev/null ||
  { rm -f "${PUBLISH:?}/matrix.json.tmp"; die "published runs come from more than one tool_tree; re-run the other cache"; }
mv "$PUBLISH/matrix.json.tmp" "$PUBLISH/matrix.json"
echo "published $(jq 'length' "$PUBLISH/matrix.json") runs to $(display_path "$PUBLISH")"
