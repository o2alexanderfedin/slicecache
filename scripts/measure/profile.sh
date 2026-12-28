#!/usr/bin/env bash
# The profile harness (plan 11-05, MEAS-01, docs/measurements/profile.md): one budget item per
# call, each build behind measure_gate, with PROFILE=1, 4 jobs and nice 15.
#   profile.sh MODE
# Modes:
#   tiny-smoke   cmake-front.sh PROJECT=tiny cold (sampled), warm, hits-fill and hits-warm
#                (SAMPLE_K=2), [sccache-ref-cold when SCCACHE_REF_BIN is set], then
#                rust-matrix.sh cold (sampled) and warm (NO_TESTS=1) of a two-crate cargo
#                workspace made here. Rows stay in the work folder; nothing goes to docs.
#   abseil-pair  needs SCCACHE_REF_BIN (stock sccache 0.21.0) and ABSEIL_COMMIT: cmake-front.sh
#                PROJECT=abseil cold (slicecache), then sccache-ref-cold (stock), with the same
#                SAMPLE_AT and SAMPLE_SECS (defaults 120 and 30); then the pair check (load_rule
#                with both mean loads) and the copy to docs/measurements/profile/abseil.jsonl.
#   c2r-hits     needs fill-choice.txt (sampled-fill or full-fill) in its work folder; clang2rust
#                hits-fill then hits-warm, or cold (the full fill) then hits-warm of all outputs;
#                the rows are scanned for paths, SHAs and sampled names, then copied to
#                docs/measurements/profile/clang2rust.jsonl.
#   rust-warm    needs fill-choice.txt; rust-matrix.sh cold (the fill), then warm with NO_TESTS=1
#                and a sample; both rows go to docs/measurements/profile/slicefs.jsonl.
# Work folder: ${PROFILE_ROOT:-$HOME/slicecache-measure/profile}/MODE. A mode runs once: the
# marker MODE.started (or the docs rows file of the mode) makes a second call refuse, unless
# FORCE=1. The driver never repeats a call: a gate refusal (gate-refused.txt) or a failed build
# ends it with exit 1 and a line with the steps that ran and the steps that did not.
# Expected minutes (EXPECT_*): the gate gets them, and each script call gets them as EXPECT_MIN.
# Load (owner's decision of 2026-12-27: the machine is almost always busy): MEASURE_NO_LOAD_WAIT
# defaults to 1 here, so each build starts at once at any load; the quiet hours and the check for
# other measurements stay. The arms run in turn; each row records its mean load. A pair whose
# mean loads differ by more than 8 is kept: its rows get "pair_flags", and "valid" stays as is.
set -euo pipefail
NICE=15
nice_now=$(ps -o nice= -p $$ | tr -d ' ')
if [ "${nice_now:-0}" -lt "$NICE" ]; then
  exec nice -n $((NICE - ${nice_now:-0})) bash "$0" "$@"
fi
here=$(cd "$(dirname "$0")" && pwd -P)
repo=$(cd "$here/../.." && pwd -P)
# shellcheck source=lib.sh
. "$here/lib.sh"
unset GATE_TEST # the test hooks of measure_gate are for test-lib.sh only

MODE=${1:-}
case "$MODE" in
  tiny-smoke | abseil-pair | c2r-hits | rust-warm) ;;
  *) die "usage: $0 tiny-smoke|abseil-pair|c2r-hits|rust-warm" ;;
esac

# Expected minutes per gated build (plan 11-05 interfaces).
EXPECT_SMOKE=${EXPECT_SMOKE:-5}
EXPECT_ABSEIL_COLD=${EXPECT_ABSEIL_COLD:-25}
EXPECT_ABSEIL_REF=${EXPECT_ABSEIL_REF:-20}
# EXPECT_HITS_FILL is the time of K = 64 compiles. The fill also builds what the K outputs wait
# for (411 compiles in about 120 minutes in plan 11-07), so cmake-front.sh scales it to the
# compiles that ninja lists before its gate runs.
EXPECT_HITS_FILL=${EXPECT_HITS_FILL:-20}
EXPECT_C2R_COLD=${EXPECT_C2R_COLD:-180}
EXPECT_HITS_WARM=${EXPECT_HITS_WARM:-10}
EXPECT_HITS_WARM_ALL=${EXPECT_HITS_WARM_ALL:-40}
EXPECT_SLICEFS_COLD=${EXPECT_SLICEFS_COLD:-20}
EXPECT_SLICEFS_WARM=${EXPECT_SLICEFS_WARM:-10}

ROOT=${PROFILE_ROOT:-$HOME/slicecache-measure/profile}
W=$(phys_any "$ROOT/$MODE")
[ -n "$W" ] && [ "$W" != / ] || die "empty work folder"
path_within "$W" "$repo" && die "the work folder $W lies in the repo $repo"
in_aged_cache "$W" && die "the work folder $W lies in the aged cache"
mkdir -p "$W"
chmod 700 "$W"
echo "profile.sh $MODE: work folder $W"
DOCS=$repo/docs/measurements/profile
export PROFILE=1 JOBS=4 NICE=15
export MEASURE_NO_LOAD_WAIT=${MEASURE_NO_LOAD_WAIT:-1}

PLANNED=""  # the steps of this mode, in order
DONE=""     # the steps that ran
stop() { # reason: the report line, then exit 1 (never a retry)
  local left="" s
  for s in $PLANNED; do
    case " $DONE " in *" $s "*) ;; *) left="$left $s" ;; esac
  done
  echo "profile.sh $MODE stopped: $1" >&2
  echo "steps that ran:${DONE:- none}; steps that did not run:${left:- none}" >&2
  exit 1
}

# gate MINUTES STEP: measure_gate with the load wait; a refusal writes gate-refused.txt and stops.
gate() {
  local out rc=0
  out=$(measure_gate "$1") || rc=$?
  [ -z "$out" ] || printf '%s\n' "$out"
  if [ "$rc" != 0 ]; then
    {
      printf '%s\n' "$out"
      echo "time_utc: $(now_iso)"
      echo "driver: profile.sh $MODE, step $2 (not run)"
    } >"$W/gate-refused.txt"
    stop "measure_gate refused step $2 (see $W/gate-refused.txt)"
  fi
}

# call STEP MINUTES WORKDIR SCRIPT ARGS... (with the env of the caller): gate, then one call.
call() {
  local step=$1 min=$2 wd=$3 script=$4 rc=0
  shift 4
  gate "$min" "$step"
  echo "== profile.sh $MODE: $step ($(now_iso), expected $min min)"
  rm -f "${wd:?}/gate-overrun.txt"
  EXPECT_MIN=$min WORK=$wd bash "$here/$script" "$@" || rc=$?
  if [ -e "$wd/gate-refused.txt" ] && [ "$wd" != "$W" ]; then
    cp "$wd/gate-refused.txt" "$W/gate-refused.txt"
  fi
  [ "$rc" = 0 ] || stop "step $step failed (exit $rc)"
  DONE="$DONE $step"
  # The build ran into the quiet hours (its expected minutes were too few): no further step.
  if [ -e "$wd/gate-overrun.txt" ]; then
    [ "$wd" = "$W" ] || cp "$wd/gate-overrun.txt" "$W/gate-overrun.txt"
    stop "step $step ran into the quiet hours (see $W/gate-overrun.txt)"
  fi
}

# The rows that a call appended: lines after the first N of FILE.
lines_of() { if [ -e "$1" ]; then wc -l <"$1" | tr -d ' '; else echo 0; fi; }
new_rows() { tail -n +"$(($2 + 1))" "$1"; } # file count

# Run-once rule: the marker and the docs rows file of the mode.
once() { # docs-file or ""
  if [ "${FORCE:-0}" != 1 ]; then
    [ ! -e "$W/$MODE.started" ] || die "$MODE ran already ($W/$MODE.started); FORCE=1 runs it again (owner's OK)"
    [ -z "$1" ] || [ ! -e "$1" ] || die "$1 exists already; FORCE=1 runs $MODE again (owner's OK)"
  fi
  now_iso >"$W/$MODE.started"
}

# The owner's fill answer (plan 11-07): the first line of fill-choice.txt.
fill_choice() {
  local f=$W/fill-choice.txt c
  [ -s "$f" ] || die "$MODE needs the owner's answer in $f (first line sampled-fill or full-fill); no fill without it"
  c=$(sed -n 1p "$f" | tr -d ' \r')
  case "$c" in
    sampled-fill | full-fill) echo "$c" ;;
    *) die "$f must start with sampled-fill or full-fill, not '$c'" ;;
  esac
}

# ---------------------------------------------------------------- modes
mode_tiny_smoke() {
  local ws=$W/smoke-ws cw=$W/cmake rw=$W/rust
  PLANNED="cmake-cold cmake-warm cmake-hits-fill cmake-hits-warm"
  [ -z "${SCCACHE_REF_BIN:-}" ] || PLANNED="$PLANNED cmake-sccache-ref-cold"
  PLANNED="$PLANNED rust-cold rust-warm"
  once ""
  export PROJECT=tiny WARM_RUNS=1
  SAMPLE_AT=0 SAMPLE_SECS=1 call cmake-cold "$EXPECT_SMOKE" "$cw" cmake-front.sh cold
  SAMPLE_SECS=0 call cmake-warm "$EXPECT_SMOKE" "$cw" cmake-front.sh warm
  SAMPLE_SECS=0 SAMPLE_K=2 call cmake-hits-fill "$EXPECT_SMOKE" "$cw" cmake-front.sh hits-fill
  SAMPLE_SECS=0 SAMPLE_K=2 call cmake-hits-warm "$EXPECT_SMOKE" "$cw" cmake-front.sh hits-warm
  if [ -n "${SCCACHE_REF_BIN:-}" ]; then
    SAMPLE_AT=0 SAMPLE_SECS=1 call cmake-sccache-ref-cold "$EXPECT_SMOKE" "$cw" cmake-front.sh sccache-ref-cold
  fi
  # A two-crate cargo workspace (b uses a, both libs, no other dependency), committed and tagged.
  if [ ! -d "$ws/.git" ]; then
    mkdir -p "$ws/a/src" "$ws/b/src"
    printf '[workspace]\nmembers = ["a", "b"]\nresolver = "2"\n' >"$ws/Cargo.toml"
    printf '[package]\nname = "smoke-a"\nversion = "0.1.0"\nedition = "2021"\n' >"$ws/a/Cargo.toml"
    printf 'pub fn add(x: u64, y: u64) -> u64 {\n    x + y\n}\n' >"$ws/a/src/lib.rs"
    printf '[package]\nname = "smoke-b"\nversion = "0.1.0"\nedition = "2021"\n\n[dependencies]\nsmoke-a = { path = "../a" }\n' >"$ws/b/Cargo.toml"
    printf 'pub fn twice(x: u64) -> u64 {\n    smoke_a::add(x, x)\n}\n\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn twice() {\n        assert_eq!(super::twice(2), 4);\n    }\n}\n' >"$ws/b/src/lib.rs"
    printf 'target/\n' >"$ws/.gitignore"
    (cd "$ws" && RUSTC_WRAPPER= cargo generate-lockfile -q)
    git -C "$ws" init -q
    git -C "$ws" add -A
    git -c user.name=measure -c user.email=measure@invalid -c commit.gpgsign=false -C "$ws" commit -qm smoke
    git -C "$ws" tag smoke-1
  fi
  export SLICEFS_URL=$ws SLICEFS_TAG=smoke-1
  SAMPLE_AT=0 SAMPLE_SECS=1 call rust-cold "$EXPECT_SMOKE" "$rw" rust-matrix.sh cold
  SAMPLE_SECS=0 NO_TESTS=1 call rust-warm "$EXPECT_SMOKE" "$rw" rust-matrix.sh warm
  echo "tiny-smoke rows: $cw/runs.jsonl and $rw/runs.jsonl (not copied to docs)"
}

mode_abseil_pair() {
  local out=$DOCS/abseil.jsonl rows=$W/runs.jsonl n0 n1 v
  PLANNED="abseil-cold sccache-ref-cold"
  [ -n "${SCCACHE_REF_BIN:-}" ] && [ -x "$SCCACHE_REF_BIN" ] || die "abseil-pair needs SCCACHE_REF_BIN (stock sccache 0.21.0)"
  v=$("$SCCACHE_REF_BIN" --version 2>/dev/null | sed -n 1p)
  [ "$v" = "sccache 0.21.0" ] || die "SCCACHE_REF_BIN prints '$v', not 'sccache 0.21.0'"
  [ -n "${ABSEIL_COMMIT:-}" ] || die "abseil-pair needs ABSEIL_COMMIT (the abseil pin)"
  once "$out"
  export PROJECT=abseil ABSEIL_COMMIT SAMPLE_AT=${SAMPLE_AT:-120} SAMPLE_SECS=${SAMPLE_SECS:-30}
  n0=$(lines_of "$rows")
  call abseil-cold "$EXPECT_ABSEIL_COLD" "$W" cmake-front.sh cold # a failure stops here
  n1=$(lines_of "$rows")
  new_rows "$rows" "$n0" | sed -n 1p >"$W/arm-a.json"
  # Arm B, in a subshell so that a refusal or a failure still copies arm A ("pair incomplete").
  local rc=0
  (call sccache-ref-cold "$EXPECT_ABSEIL_REF" "$W" cmake-front.sh sccache-ref-cold) || rc=$?
  [ "$rc" != 0 ] || DONE="$DONE sccache-ref-cold"
  new_rows "$rows" "$n1" | sed -n 1p >"$W/arm-b.json"
  pair_copy "$W/arm-a.json" "$W/arm-b.json" "$out"
  [ "$rc" = 0 ] || stop "arm B (sccache-ref-cold) did not complete; arm A copied with 'pair incomplete'"
}

# pair_copy A B OUT: the pair check of the load rule, then both rows (or arm A alone) to OUT.
pair_copy() {
  local a=$1 b=$2 out=$3 ma mb reasons=""
  [ -s "$a" ] || stop "arm A wrote no row"
  ma=$(python3 -I -c 'import json,sys; v=json.load(open(sys.argv[1])).get("load_mean"); print("" if v is None else v)' "$a")
  if [ -s "$b" ]; then
    mb=$(python3 -I -c 'import json,sys; v=json.load(open(sys.argv[1])).get("load_mean"); print("" if v is None else v)' "$b")
    reasons=$(load_rule 4 15 "${ma:-none}" "${mb:-none}" | paste -sd '|' - || true)
  fi
  mkdir -p "$(dirname "$out")"
  python3 -I - "$a" "$b" "$out" "$reasons" <<'PY'
import json, os, sys
a, b, out, reasons = sys.argv[1:5]
ra = json.load(open(a))
rb = json.load(open(b)) if os.path.exists(b) and os.path.getsize(b) else None
rs = [x for x in reasons.split("|") if x]
rows = [ra] if rb is None else [ra, rb]
for r in rows:
    if rb is None:
        r["pair_load_diff"] = None
        r["valid"] = False
        r.setdefault("invalid_reasons", []).append("pair incomplete")
    else:
        la, lb = ra.get("load_mean"), rb.get("load_mean")
        r["pair_load_diff"] = None if la is None or lb is None else round(abs(la - lb), 2)
        # Owner's decision of 2026-12-27: a pair with a load difference above 8 is kept and
        # flagged, not made not valid.
        r["pair_flags"] = ["pair: " + x for x in rs]
with open(out, "a") as f:
    for r in rows:
        f.write(json.dumps(r, sort_keys=True) + "\n")
print("pair rows to", out, "valid", [r.get("valid") for r in rows], rs)
PY
}

mode_c2r_hits() {
  local choice out=$DOCS/clang2rust.jsonl rows=$W/runs.jsonl n0
  choice=$(fill_choice)
  export PROJECT=clang2rust
  if [ "$choice" = sampled-fill ]; then
    PLANNED="hits-fill hits-warm"
    once "$out"
    n0=$(lines_of "$rows")
    SAMPLE_SECS=0 call hits-fill "$EXPECT_HITS_FILL" "$W" cmake-front.sh hits-fill
    SAMPLE_AT=2 SAMPLE_SECS=15 call hits-warm "$EXPECT_HITS_WARM" "$W" cmake-front.sh hits-warm
  else
    PLANNED="cold hits-warm"
    once "$out"
    n0=$(lines_of "$rows")
    SAMPLE_SECS=0 call cold "$EXPECT_C2R_COLD" "$W" cmake-front.sh cold
    HITS_FROM_COLD=1 SAMPLE_K=0 SAMPLE_AT=2 SAMPLE_SECS=15 \
      call hits-warm "$EXPECT_HITS_WARM_ALL" "$W" cmake-front.sh hits-warm
  fi
  new_rows "$rows" "$n0" >"$W/private/rows.jsonl"
  # No path, no SHA of the clone and no sampled name may reach the public rows.
  python3 -I - "$W/private/rows.jsonl" "$W/private/shas.txt" "$W/private/hits.txt" <<'PY' || stop "the clang2rust rows hold private text; nothing copied"
import os, sys
text = open(sys.argv[1]).read()
bad = []
if "/Users/" in text or "/home/" in text:
    bad.append("a home path")
if os.path.exists(sys.argv[2]):
    for s in open(sys.argv[2]).read().split():
        if len(s) == 40 and s in text:
            bad.append("a commit SHA")
            break
if os.path.exists(sys.argv[3]):
    for line in open(sys.argv[3]).read().splitlines():
        line = line.strip()
        if line and (line in text or os.path.basename(line) in text):
            bad.append("a sampled output name")
            break
if bad:
    sys.exit("refusing the copy: " + ", ".join(bad))
PY
  mkdir -p "$DOCS"
  cat "$W/private/rows.jsonl" >>"$out"
  echo "rows to $out"
}

mode_rust_warm() {
  local out=$DOCS/slicefs.jsonl rw=$W/rust n0
  fill_choice >/dev/null
  PLANNED="cold warm"
  once "$out"
  n0=$(lines_of "$rw/runs.jsonl")
  SAMPLE_SECS=0 call cold "$EXPECT_SLICEFS_COLD" "$rw" rust-matrix.sh cold
  SAMPLE_AT=10 SAMPLE_SECS=30 NO_TESTS=1 call warm "$EXPECT_SLICEFS_WARM" "$rw" rust-matrix.sh warm
  mkdir -p "$DOCS"
  new_rows "$rw/runs.jsonl" "$n0" >>"$out"
  echo "rows to $out (the cold row is the fill)"
}

case "$MODE" in
  tiny-smoke) mode_tiny_smoke ;;
  abseil-pair) mode_abseil_pair ;;
  c2r-hits) mode_c2r_hits ;;
  rust-warm) mode_rust_warm ;;
esac
echo "profile.sh $MODE: done ($(now_iso)); steps:$DONE"
