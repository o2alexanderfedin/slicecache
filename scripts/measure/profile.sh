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
#   pair-smoke   (plan 15-03) a test of the pair path on tiny projects, not a measurement: each
#                call makes a new run folder WORK/run-<UTC time> and runs pair_run three times, each
#                with its own sub folder as state folder, arm work folder and rows file
#                (<sub>/rows.jsonl, never in PROFILE_DOCS): abs = the cold-abseil shape with
#                PROJECT=tiny (cold, sccache-ref-cold; needs SCCACHE_REF_BIN), cc = the
#                cold-ccache shape with PROJECT=tiny (ccache-cold, ccache-ref-cold), rust = the
#                cold-rust shape on the two-crate workspace of tiny-smoke (nocache, then cold).
#                After the rust pair, rust-matrix.sh edit and nocache-edit (plan 15-09) run on the
#                same workspace with WORK = the rust sub folder, so that the edit-loop code runs
#                once on tiny projects before the timed runs; their rows stay in rust/runs.jsonl.
#                EXPECT_SMOKE minutes per step, SAMPLE_AT=0 and SAMPLE_SECS=1. The sub folder
#                names are short because the sockets of the arms are in them (the limit of a
#                socket path is 103 bytes).
# Pair modes of Phase 15 (profile.md, "Rules for Phase 15"). Each call runs one pair: the pair
# that pair_verdict (lib.sh) names next, in the order that it names (ab: the slicecache arm
# first; ba: the reference arm first). When pair_verdict says "next: stop", the call refuses.
# Never more than 3 pairs. Each pair has its marker pairN.started in the work folder; the new row
# of each arm stays as pairN-slicecache.json and pairN-reference.json, and the verdict after the
# pair as verdict-pairN.txt. pair_copy appends the slicecache row first, then the reference row.
# A pair whose gate refuses (the minutes of both arms) writes no marker and uses up no pair. When
# the first arm fails or runs into the quiet hours, the second arm does not run; the pair is still
# copied (an arm with no row gets a placeholder row, "arm failed: no row"), so it counts.
#   cold-ccache  COLD-02: cmake-front.sh PROJECT=sqlite ccache-cold (ccache with slicecache as
#                its remote storage) and ccache-ref-cold (stock ccache), EXPECT_SQLITE minutes
#                each; rows to docs/measurements/profile/sqlite-ccache-15.jsonl.
#   cold-abseil  COLD-01: needs SCCACHE_REF_BIN (stock sccache 0.21.0) and ABSEIL_COMMIT (also in a
#                dry run). cmake-front.sh PROJECT=abseil cold (slicecache, EXPECT_ABSEIL_COLD) and
#                sccache-ref-cold (stock, EXPECT_ABSEIL_REF), SAMPLE_AT 120 and SAMPLE_SECS 30 by
#                default; the abseil clone of the work folder serves each pair; rows to
#                docs/measurements/profile/abseil-15.jsonl.
#   cold-rust    RUST-02: one pair only, no cache first: rust-matrix.sh nocache
#                (EXPECT_SLICEFS_NOCACHE), then cold (slicecache, EXPECT_SLICEFS_COLD), with WORK =
#                the work folder/rust; rows to docs/measurements/profile/$COLD_RUST_ROWS.
#                COLD_RUST_ROWS (plan 15-09) is a file name in PROFILE_DOCS that ends in .jsonl,
#                with no folder part (default slicefs-15.jsonl); profile.sh refuses another value
#                before it makes the work folder. The pair markers are in the work folder, so a new
#                rows file needs a new PROFILE_ROOT (the gap closure of RUST-02 uses
#                $HOME/slicecache-measure/profile-15b with COLD_RUST_ROWS=slicefs-15b.jsonl).
#                COLD_RUST_STOP (plan 15-13) is empty or rest; profile.sh refuses another value
#                before it makes the work folder. Empty: one pair, as above (the rows of
#                slicefs-15.jsonl and slicefs-15b.jsonl keep their pair_mode cold-rust and their
#                verdict text). rest: pair_verdict mode cold-rust-rest, which names up to 3 pairs by
#                the stop rule on G wall rest (pair 1 ORDER=ba, pair 2 ORDER=ab, pair 3 ORDER=ba).
#                Round 2 of the gap closure (profile.md, "Gap closure round 2 of RUST-02") uses
#                $HOME/slicecache-measure/profile-15c with COLD_RUST_ROWS=slicefs-15c.jsonl and
#                COLD_RUST_STOP=rest, in this order: cold-rust (pair 1), edit-rust, then cold-rust
#                again for pair 2 and pair 3 when the rule names them.
#   edit-rust    (plan 15-09) the edit loop, after a complete cold-rust pair of the same
#                PROFILE_ROOT and COLD_RUST_ROWS (the marker cold-rust/pair1.started and 2 rows in
#                the rows file; else it refuses): rust-matrix.sh edit (slicecache, in the target
#                folder and store of the cold arm, EXPECT_SLICEFS_EDIT), then nocache-edit (a full
#                no-cache base build, then the same edit, EXPECT_SLICEFS_NOCACHE_EDIT), each behind
#                the gate, with WORK = PROFILE_ROOT/cold-rust/rust; the new rows go to
#                docs/measurements/profile/<rows file without .jsonl>-edit.jsonl, also when a step
#                fails or is refused (the mode then stops). It runs once. A dry run works too.
#                In round 2 (COLD_RUST_STOP=rest, plan 15-13) it runs right after pair 1: a ba pair
#                ends with the slicecache cold arm, whose target folder and store it needs. It
#                cannot run after pair 2, because it needs exactly 2 rows in the rows file.
#   warm-abseil  DIR-08 (plan 16-03): the pair mode of Phase 16, with the rule of pair_verdict
#                warm-abseil (profile.md, "Rules for Phase 16": at most +5.00% met and +15.00% or
#                more not met after pair 1 or 2, at most +10.00% met after 3 pairs; pair 1 ORDER=ab,
#                pair 2 ORDER=ba, pair 3 ORDER=ab). Needs SCCACHE_REF_BIN (stock sccache 0.21.0) and
#                ABSEIL_COMMIT; in the work folder PROFILE_ROOT/c-abseil the markers of c-verify
#                (step-cold.copied, step-verify-warm.copied, step-verify-folder.copied), of the c-rows
#                step sccache-ref-cold (step-sccache-ref-cold.copied) and the file
#                sccache-ref-cold.done; and in PROFILE_MATRIX_DOCS/cpp-abseil-16.jsonl a last
#                sccache-ref-cold row with the arm "plain sccache (default)". These checks also run in
#                a dry run, before any marker or gate. Then cmake-front.sh warm (slicecache, DIRECT
#                empty: the binary of the switch commit at its default) and sccache-ref-warm (stock,
#                out of the box), EXPECT_ABSEIL_WARM minutes each, on the fills of the matrix cold
#                rows in the same work folder, with REF_DEFAULT=1, WARM_RUNS=1, STORE_LIMIT=default
#                and PROFILE=0; PAIR_FILL_ROWS is the matrix rows file. Rows to
#                docs/measurements/profile/abseil-warm-16.jsonl. The rows of the first usable pair
#                (normally pair 1) are also the abseil warm rows of the matrix.
# Step lists of Phase 16 (plan 16-01). step_run runs one step of a list: a call runs each step of
# the list that is not done yet, in order, each behind the gate, and stops at the first step that
# does not complete. The markers are in the work folder: step-NAME.started (written after the gate
# passed), step-NAME.built (the build ended with exit 0 and wrote rows) and step-NAME.copied (the
# rows are in their rows file). A step with .copied is done and does not run again. A gate refusal
# writes no marker, so the step runs at the next call. A step with .started and no .built makes the
# next call refuse (FORCE=1 runs it again, owner's OK). A step with .built and no .copied (the copy
# was refused, for example by privacy_scan) is only copied again at the next call: no gate, no
# build. Each copied row gets driver_step (the step name) and bin_commit (BIN_COMMIT, or null). A
# row that is not valid is copied, gets the .copied marker and stops the mode (the owner reads it
# first; the next call goes on with the next step). The knobs DIRECT, VERIFY and STORE_LIMIT of
# the caller are removed; only the step lists set them, per step.
#   c-verify     DIR-02 (D9): PROJECT sqlite, abseil (needs ABSEIL_COMMIT, also in a dry run) or
#                clang2rust (always C2R_TESTS=OFF; another value is refused), work folder
#                PROFILE_ROOT/c-PROJECT. With STORE_LIMIT=default, WARM_RUNS=1 and SAMPLE_SECS=0:
#                cold (DIRECT=true, PROFILE=0; the fill, a matrix row), then verify-warm (the step
#                warm with DIRECT=true, VERIFY=true and PROFILE=1, so the verify warnings are in the
#                server log), then verify-folder (the step folder with DIRECT=true, VERIFY=true and
#                PROFILE=0). The warm build runs before the folder build, so its verify checks the
#                entries of the fill. The cold row goes to PROFILE_MATRIX_DOCS/c-sqlite-16.jsonl,
#                cpp-abseil-16.jsonl or cpp-clang2rust-16.jsonl; the two verify rows go to
#                PROFILE_DOCS/verify-16.jsonl (a verify row is never a matrix row). Minutes:
#                EXPECT_SQLITE for each sqlite step; EXPECT_ABSEIL_COLD, EXPECT_ABSEIL_WARM and
#                EXPECT_ABSEIL_FOLDER; EXPECT_C2R_COLD, EXPECT_C2R_WARM and EXPECT_C2R_FOLDER. The
#                clang2rust rows stay in WORK/private/step-NAME.jsonl and reach a docs file only
#                after privacy_scan (WORK/private/shas.txt; an empty no-hits.txt when it is missing).
#                After the three steps (plan 16-03): verify_verdict (lib.sh) on the two rows files,
#                printed and written to WORK/verify-verdict.txt. A verdict other than "pass" does not
#                make the exit status 1 (the report reads it); the default switch waits.
#   c-rows       MEAS-05 (D5, D7): after c-verify of the same PROJECT and PROFILE_ROOT (it needs
#                the three .copied markers of c-verify), in the same work folder. Needs
#                SCCACHE_REF_BIN (stock sccache 0.21.0), `ccache --version` with the first line
#                `ccache version 4.14.3` (the stock ccache arm uses the ccache of PATH), and
#                ABSEIL_COMMIT for abseil; these checks also run in a dry run. With REF_DEFAULT=1
#                (each stock arm out of the box), WARM_RUNS=1, STORE_LIMIT=default and PROFILE=0.
#                sqlite and clang2rust: warm (slicecache, at the default of the binary: DIRECT is
#                empty), sccache-ref-cold, ccache-ref-cold, sccache-ref-warm, ccache-ref-warm.
#                abseil: sccache-ref-cold, ccache-ref-cold, ccache-ref-warm (its slicecache warm and
#                stock sccache warm are the DIR-08 pairs of plan 16-03). Before warm: the fill row
#                (the last row with driver_step cold in the matrix rows file) must have
#                slicecache.direct_puts above 0. After warm: its direct_hits must be at least 90% of
#                the direct_puts of the fill, and direct_misses_changed + direct_misses_fault must
#                be 0, else the mode stops before the stock steps (misses with no entry are by
#                design). The next call goes on with the stock steps, as after a row that is not
#                valid. Minutes: the cold minutes of the project for the stock colds (abseil
#                EXPECT_ABSEIL_REF), the warm minutes for the warms. Rows to the matrix rows file
#                of the project (as in c-verify).
#   rust-rows    MEAS-05 (D7): needs SCCACHE_REF_BIN (also in a dry run). rust-matrix.sh in the work
#                folder PROFILE_ROOT/rust-rows/rust, with PLAIN_SCCACHE=SCCACHE_REF_BIN,
#                STORE_LIMIT=default, NO_TESTS=1 and PROFILE=0: cold (slicecache, DIRECT empty,
#                EXPECT_SLICEFS_COLD), default-cold (stock sccache out of the box,
#                EXPECT_SLICEFS_REF), warm (slicecache, EXPECT_SLICEFS_WARM), default-warm
#                (EXPECT_SLICEFS_WARM). SLICEFS_TAG is the default of rust-matrix.sh. Rows to
#                PROFILE_MATRIX_DOCS/rust-slicefs-16.jsonl.
#   smoke-16     (plan 16-03) a test of the Phase 16 paths on tiny projects, not a measurement. Needs
#                SCCACHE_REF_BIN (stock sccache 0.21.0) and ccache 4.14.3 on PATH. Each call makes a
#                new run folder WORK/run-<UTC time> and, with PROJECT=tiny and EXPECT_SMOKE minutes per
#                step, runs in <run>/c: the c-verify steps (rows to <run>/c/matrix.jsonl and
#                <run>/c/verify.jsonl) with the verify verdict, the c-rows steps of the sqlite list
#                with DIRECT=true for the slicecache warm (the binary of the smoke is the one before
#                the switch), one warm-abseil pair (DIRECT=true; rows to <run>/c/pair.jsonl); then
#                the rust-rows steps in <run>/r (EXPECT_SMOKE minutes each, too) on the two-crate
#                workspace of tiny-smoke (<run>/ws, tag smoke-1; rows to <run>/r/matrix.jsonl). No
#                row goes to the docs. A dry run is refused. The sub folder names are short because
#                the sockets of the arms are in them (the limit of a socket path is 103 bytes; with
#                PROFILE_ROOT=$HOME/slicecache-measure/profile-16 the run folder has 78 characters).
# PROFILE_DOCS (default docs/measurements/profile) is the folder of the rows files.
# PROFILE_MATRIX_DOCS (default docs/measurements/matrix) is the folder of the matrix rows files.
# PROFILE_DRY_RUN=1 (pair modes, edit-rust and the step lists): print the pair (or the steps) that would run,
# its order, its steps and its rows file, then exit 0 before any marker, gate or build. It writes
# nothing.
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
  tiny-smoke | abseil-pair | c2r-hits | rust-warm | cold-ccache | cold-abseil | cold-rust | edit-rust | pair-smoke | c-verify | c-rows | rust-rows | warm-abseil | smoke-16) ;;
  *) die "usage: $0 tiny-smoke|abseil-pair|c2r-hits|rust-warm|cold-ccache|cold-abseil|cold-rust|edit-rust|pair-smoke|c-verify|c-rows|rust-rows|warm-abseil|smoke-16" ;;
esac
# The knobs of the arm scripts (plan 16-01): only the step lists of Phase 16 set them, per step.
unset DIRECT VERIFY STORE_LIMIT

# Expected minutes per gated build (plan 11-05 interfaces).
EXPECT_SMOKE=${EXPECT_SMOKE:-5}
EXPECT_ABSEIL_COLD=${EXPECT_ABSEIL_COLD:-25}
EXPECT_ABSEIL_REF=${EXPECT_ABSEIL_REF:-25}
# EXPECT_HITS_FILL is the time of K = 64 compiles. The fill also builds what the K outputs wait
# for (411 compiles in about 120 minutes in plan 11-07), so cmake-front.sh scales it to the
# compiles that ninja lists before its gate runs.
EXPECT_HITS_FILL=${EXPECT_HITS_FILL:-20}
EXPECT_C2R_COLD=${EXPECT_C2R_COLD:-180}
EXPECT_HITS_WARM=${EXPECT_HITS_WARM:-10}
EXPECT_HITS_WARM_ALL=${EXPECT_HITS_WARM_ALL:-40}
EXPECT_SLICEFS_COLD=${EXPECT_SLICEFS_COLD:-30}
EXPECT_SLICEFS_NOCACHE=${EXPECT_SLICEFS_NOCACHE:-20}
EXPECT_SLICEFS_WARM=${EXPECT_SLICEFS_WARM:-10}
EXPECT_SLICEFS_EDIT=${EXPECT_SLICEFS_EDIT:-10}
EXPECT_SLICEFS_NOCACHE_EDIT=${EXPECT_SLICEFS_NOCACHE_EDIT:-25}
EXPECT_SQLITE=${EXPECT_SQLITE:-5}
# Phase 16 (plan 16-01).
EXPECT_ABSEIL_WARM=${EXPECT_ABSEIL_WARM:-10}
EXPECT_ABSEIL_FOLDER=${EXPECT_ABSEIL_FOLDER:-10}
EXPECT_C2R_WARM=${EXPECT_C2R_WARM:-40}
EXPECT_C2R_FOLDER=${EXPECT_C2R_FOLDER:-40}
EXPECT_SLICEFS_REF=${EXPECT_SLICEFS_REF:-30}
DRY=${PROFILE_DRY_RUN:-0}
case "$DRY:$MODE" in
  1:cold-ccache | 1:cold-abseil | 1:cold-rust | 1:warm-abseil | 1:edit-rust | 1:c-verify | 1:c-rows | 1:rust-rows | 0:*) ;;
  *) die "PROFILE_DRY_RUN=1 works only in the pair modes (cold-ccache, cold-abseil, cold-rust, warm-abseil), in edit-rust and in the step lists (c-verify, c-rows, rust-rows), not in $MODE" ;;
esac

# cold_rust_rows: the rows file name of cold-rust and edit-rust (COLD_RUST_ROWS, default slicefs-15.jsonl). It
# must end in .jsonl and hold only letters, digits, '.', '_' and '-', with no '/' and no '.' first.
cold_rust_rows() {
  local n=${COLD_RUST_ROWS:-slicefs-15.jsonl}
  case "$n" in
    .* | */* | *[!A-Za-z0-9._-]*) n="" ;;
    ?*.jsonl) ;;
    *) n="" ;;
  esac
  [ -n "$n" ] || die "COLD_RUST_ROWS must be a file name that ends in .jsonl, with no folder part: '${COLD_RUST_ROWS:-}'"
  echo "$n"
}
RUST_ROWS=""
case "$MODE" in
  cold-rust | edit-rust) RUST_ROWS=$(cold_rust_rows) || exit 1 ;; # before the work folder, a marker or a gate
esac
# COLD_RUST_STOP (plan 15-13, mode cold-rust only): empty gives the pair_verdict mode cold-rust (one
# pair), rest gives cold-rust-rest (up to 3 pairs by the stop rule on G wall rest). Checked before
# the work folder, a marker or a gate.
RUST_VMODE=cold-rust
if [ "$MODE" = cold-rust ]; then
  case "${COLD_RUST_STOP:-}" in
    "") ;;
    rest) RUST_VMODE=cold-rust-rest ;;
    *) die "COLD_RUST_STOP must be empty or rest: '${COLD_RUST_STOP:-}'" ;;
  esac
fi

# The C/C++ step lists (plan 16-01): PROJECT sqlite, abseil or clang2rust; clang2rust only with
# C2R_TESTS=OFF. Checked before the work folder, a marker or a gate.
case "$MODE" in
  c-verify | c-rows)
    case "${PROJECT:-}" in
      sqlite | abseil) ;;
      clang2rust)
        case "${C2R_TESTS:-}" in
          "" | OFF) ;;
          *) die "$MODE builds clang2rust with C2R_TESTS=OFF only, not '${C2R_TESTS:-}'" ;;
        esac
        export C2R_TESTS=OFF
        ;;
      *) die "$MODE needs PROJECT sqlite, abseil or clang2rust, not '${PROJECT:-}'" ;;
    esac
    export PROJECT
    ;;
esac

ROOT=${PROFILE_ROOT:-$HOME/slicecache-measure/profile}
case "$MODE" in
  c-verify | c-rows) W=$(phys_any "$ROOT/c-$PROJECT") ;; # one work folder per project for all its steps (D2)
  warm-abseil) W=$(phys_any "$ROOT/c-abseil") ;;          # the fills of c-verify and c-rows of abseil
  *) W=$(phys_any "$ROOT/$MODE") ;;
esac
[ -n "$W" ] && [ "$W" != / ] || die "empty work folder"
path_within "$W" "$repo" && die "the work folder $W lies in the repo $repo"
in_aged_cache "$W" && die "the work folder $W lies in the aged cache"
if [ "$DRY" != 1 ]; then
  mkdir -p "$W"
  chmod 700 "$W"
fi
echo "profile.sh $MODE: work folder $W"
DOCS=${PROFILE_DOCS:-$repo/docs/measurements/profile}
MDOCS=${PROFILE_MATRIX_DOCS:-$repo/docs/measurements/matrix}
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
  # A file of an earlier run must not report a refusal or an overrun of this call.
  [ "$wd" = "$W" ] || rm -f "${wd:?}/gate-refused.txt"
  rm -f "${wd:?}/gate-overrun.txt"
  EXPECT_MIN=$min WORK=$wd bash "$here/$script" "$@" || rc=$?
  if [ "$rc" != 0 ] && [ -e "$wd/gate-refused.txt" ] && [ "$wd" != "$W" ]; then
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
new_rows() { [ ! -e "$1" ] || tail -n +"$(($2 + 1))" "$1"; } # file count (a missing file: no rows)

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

# smoke_workspace WS: a two-crate cargo workspace in WS (b uses a, both libs, no other
# dependency), committed and tagged smoke-1. An existing one is kept.
smoke_workspace() {
  local ws=$1
  [ ! -d "$ws/.git" ] || return 0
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
  smoke_workspace "$ws"
  export SLICEFS_URL=$ws SLICEFS_TAG=smoke-1
  SAMPLE_AT=0 SAMPLE_SECS=1 call rust-cold "$EXPECT_SMOKE" "$rw" rust-matrix.sh cold
  SAMPLE_SECS=0 NO_TESTS=1 call rust-warm "$EXPECT_SMOKE" "$rw" rust-matrix.sh warm
  echo "tiny-smoke rows: $cw/runs.jsonl and $rw/runs.jsonl (not copied to docs)"
}

# The check of stock sccache 0.21.0 in SCCACHE_REF_BIN (the abseil modes and pair-smoke).
need_stock_sccache() {
  local v
  [ -n "${SCCACHE_REF_BIN:-}" ] && [ -x "$SCCACHE_REF_BIN" ] || die "$MODE needs SCCACHE_REF_BIN (stock sccache 0.21.0)"
  v=$("$SCCACHE_REF_BIN" --version 2>/dev/null | sed -n 1p)
  [ "$v" = "sccache 0.21.0" ] || die "SCCACHE_REF_BIN prints '$v', not 'sccache 0.21.0'"
}

# The checks of the abseil modes: stock sccache 0.21.0 and the abseil pin.
need_stock_abseil() {
  need_stock_sccache
  [ -n "${ABSEIL_COMMIT:-}" ] || die "$MODE needs ABSEIL_COMMIT (the abseil pin)"
}

mode_abseil_pair() {
  local out=$DOCS/abseil.jsonl rows=$W/runs.jsonl n0 n1
  PLANNED="abseil-cold sccache-ref-cold"
  need_stock_abseil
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

# pair_copy A B OUT [PAIR_MODE PAIR_N PAIR_ORDER]: the pair check of the load rule, then both rows
# (or the one row that exists, with "pair incomplete") to OUT. A is the slicecache arm, B the
# reference arm. With the pair fields, each row gets pair_mode, pair_n, pair_order, pair_arm and
# bin_commit (BIN_COMMIT, or null).
pair_copy() {
  local a=$1 b=$2 out=$3 ma mb reasons=""
  [ -s "$a" ] || [ -s "$b" ] || stop "no arm wrote a row"
  if [ -s "$a" ] && [ -s "$b" ]; then
    ma=$(python3 -I -c 'import json,sys; v=json.load(open(sys.argv[1])).get("load_mean"); print("" if v is None else v)' "$a")
    mb=$(python3 -I -c 'import json,sys; v=json.load(open(sys.argv[1])).get("load_mean"); print("" if v is None else v)' "$b")
    reasons=$(load_rule 4 15 "${ma:-none}" "${mb:-none}" | paste -sd '|' - || true)
  fi
  mkdir -p "$(dirname "$out")"
  python3 -I - "$a" "$b" "$out" "$reasons" "${4:-}" "${5:-}" "${6:-}" "${BIN_COMMIT:-}" <<'PY'
import json, os, sys
a, b, out, reasons, pmode, pn, porder, bincommit = sys.argv[1:9]
def load(f):
    return json.load(open(f)) if os.path.exists(f) and os.path.getsize(f) else None
ra, rb = load(a), load(b)
rs = [x for x in reasons.split("|") if x]
rows = [r for r in (ra, rb) if r is not None]
if pmode:
    for r, armname in ((ra, "slicecache"), (rb, "reference")):
        if r is not None:
            r["pair_mode"] = pmode
            r["pair_n"] = int(pn)
            r["pair_order"] = porder
            r["pair_arm"] = armname
            r["bin_commit"] = bincommit or None
for r in rows:
    if ra is None or rb is None:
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

# pair_run VMODE ROWS S WD SCRIPT STEP_S MIN_S STEP_R MIN_R: one pair of a Phase 15 pair mode.
# VMODE is the pair_verdict mode, ROWS the rows file in docs, S the folder of the markers, arm
# files and verdict files, WD the work folder of the arm script SCRIPT (its rows file is
# WD/runs.jsonl), STEP_S and STEP_R the steps of the slicecache arm and of the reference arm, MIN_S
# and MIN_R their expected minutes. Only the pair that pair_verdict names runs.
pair_run() {
  local vmode=$1 rows=$2 s=$3 wd=$4 script=$5 step_s=$6 min_s=$7 step_r=$8 min_r=$9
  local out last n order first second min1 min2 arm1 arm2 n0 n1 f1 f2 rc1=0 rc2=0
  out=$(pair_verdict "$rows" "$vmode") || die "pair_verdict failed on $rows"
  last=$(printf '%s\n' "$out" | tail -n 1)
  case "$last" in
    "next: stop") die "the stop rule says stop: $(printf '%s\n' "$out" | grep '^verdict:' || true)" ;;
  esac
  n=$(printf '%s\n' "$last" | sed -En 's/^next: pair ([1-3]) ORDER=(ab|ba)$/\1/p')
  order=$(printf '%s\n' "$last" | sed -En 's/^next: pair [1-3] ORDER=(ab|ba)$/\1/p')
  case "$n:$order" in
    [123]:ab | [123]:ba) ;;
    *) die "pair_verdict gave '$last', not a pair 1 to 3 with ORDER=ab or ba" ;;
  esac
  if [ "${FORCE:-0}" != 1 ] && [ -e "$s/pair$n.started" ]; then
    die "pair $n of $MODE ran already ($s/pair$n.started); FORCE=1 runs it again (owner's OK)"
  fi
  if [ "$order" = ab ]; then
    first=$step_s min1=$min_s arm1=slicecache second=$step_r min2=$min_r arm2=reference
  else
    first=$step_r min1=$min_r arm1=reference second=$step_s min2=$min_s arm2=slicecache
  fi
  if [ "$DRY" = 1 ]; then
    printf '%s\n' "$out"
    echo "dry run: pair $n ORDER=$order: $first then $second ($min1 + $min2 min); rows to $rows"
    exit 0
  fi
  PLANNED="$first $second"
  # The gate for the whole pair first: a refusal then leaves no marker and uses up no pair. Each
  # arm still has its own gate in call.
  gate $((min1 + min2)) "pair $n ($first then $second)"
  mkdir -p "$s"
  now_iso >"$s/pair$n.started"
  rm -f "${s:?}/pair$n-slicecache.json" "${s:?}/pair$n-reference.json"
  f1=$s/pair$n-$arm1.json f2=$s/pair$n-$arm2.json
  # Each arm in a subshell: a refusal, a failure or an overrun (call then stops) still copies
  # what exists, so that the pair counts toward the 3 (profile.md: "A pair counts toward the 3
  # also when it is incomplete"). The second arm runs only when the first arm completed.
  n0=$(lines_of "$wd/runs.jsonl")
  (call "$first" "$min1" "$wd" "$script" "$first") || rc1=$?
  n1=$(lines_of "$wd/runs.jsonl")
  new_rows "$wd/runs.jsonl" "$n0" | sed -n 1p >"$f1"
  if [ "$rc1" = 0 ] || [ -s "$f1" ]; then DONE="$DONE $first"; fi
  if [ ! -s "$f1" ]; then
    # No row: a placeholder row, so that pair_verdict counts the pair.
    printf '{"step": "%s", "valid": false, "invalid_reasons": ["arm failed: no row (exit %s)"]}\n' \
      "$first" "$rc1" >"$f1"
  fi
  : >"$f2"
  if [ "$rc1" = 0 ]; then
    (call "$second" "$min2" "$wd" "$script" "$second") || rc2=$?
    new_rows "$wd/runs.jsonl" "$n1" | sed -n 1p >"$f2"
    if [ "$rc2" = 0 ] || [ -s "$f2" ]; then DONE="$DONE $second"; fi
  fi
  pair_copy "$s/pair$n-slicecache.json" "$s/pair$n-reference.json" "$rows" "$vmode" "$n" "$order"
  pair_verdict "$rows" "$vmode" | tee "$s/verdict-pair$n.txt"
  # The last message comes from the files, not from the exit status alone.
  if [ "$rc1" != 0 ]; then
    if grep -q '"arm failed: no row' "$f1"; then
      stop "the first arm ($first) stopped (exit $rc1) and wrote no row; a placeholder row counts the pair; the second arm did not run"
    fi
    stop "the first arm ($first) stopped (exit $rc1) after it wrote its row; the row copied with 'pair incomplete'; the second arm did not run"
  fi
  if [ "$rc2" != 0 ]; then
    [ -s "$f2" ] || stop "the second arm ($second) stopped (exit $rc2) and wrote no row; the first arm copied with 'pair incomplete'"
    stop "the second arm ($second) wrote its row but stopped (exit $rc2); the pair is complete"
  fi
}

mode_cold_ccache() {
  export PROJECT=sqlite SAMPLE_AT=${SAMPLE_AT:-5} SAMPLE_SECS=${SAMPLE_SECS:-20}
  pair_run cold-ccache "$DOCS/sqlite-ccache-15.jsonl" "$W" "$W" cmake-front.sh \
    ccache-cold "$EXPECT_SQLITE" ccache-ref-cold "$EXPECT_SQLITE"
}

mode_cold_abseil() {
  need_stock_abseil
  export PROJECT=abseil ABSEIL_COMMIT SAMPLE_AT=${SAMPLE_AT:-120} SAMPLE_SECS=${SAMPLE_SECS:-30}
  pair_run cold-abseil "$DOCS/abseil-15.jsonl" "$W" "$W" cmake-front.sh \
    cold "$EXPECT_ABSEIL_COLD" sccache-ref-cold "$EXPECT_ABSEIL_REF"
}

# One pair, no cache first: pair_verdict in mode cold-rust gives ORDER=ba, then stop. With
# COLD_RUST_STOP=rest, the mode cold-rust-rest names up to 3 pairs (ba, ab, ba).
mode_cold_rust() {
  export SAMPLE_AT=${SAMPLE_AT:-120} SAMPLE_SECS=${SAMPLE_SECS:-30}
  pair_run "$RUST_VMODE" "$DOCS/$RUST_ROWS" "$W" "$W/rust" rust-matrix.sh \
    cold "$EXPECT_SLICEFS_COLD" nocache "$EXPECT_SLICEFS_NOCACHE"
}

# The edit loop after the cold-rust pair (plan 15-09): edit, then nocache-edit, in the arm work
# folder of cold-rust. Each step in a subshell, so that the rows that exist are appended also when
# a step fails or is refused; nocache-edit runs only when edit completed.
mode_edit_rust() {
  local cw rows out pairs n0 rc=0
  cw=$(phys_any "$ROOT/cold-rust")
  rows=$cw/rust/runs.jsonl
  out=$DOCS/${RUST_ROWS%.jsonl}-edit.jsonl
  pairs=$(lines_of "$DOCS/$RUST_ROWS")
  if [ ! -e "$cw/pair1.started" ] || [ "$pairs" != 2 ]; then
    die "edit-rust runs after the cold-rust pair: it needs $cw/pair1.started and 2 rows in $DOCS/$RUST_ROWS (it has $pairs)"
  fi
  if [ "$DRY" = 1 ]; then
    echo "dry run: edit-rust: edit then nocache-edit ($EXPECT_SLICEFS_EDIT + $EXPECT_SLICEFS_NOCACHE_EDIT min); work folder $cw/rust; rows to $out"
    exit 0
  fi
  PLANNED="edit nocache-edit"
  once "$out"
  n0=$(lines_of "$rows")
  (SAMPLE_SECS=0 call edit "$EXPECT_SLICEFS_EDIT" "$cw/rust" rust-matrix.sh edit) || rc=$?
  if [ "$rc" = 0 ]; then
    DONE="$DONE edit"
    (SAMPLE_SECS=0 call nocache-edit "$EXPECT_SLICEFS_NOCACHE_EDIT" "$cw/rust" rust-matrix.sh nocache-edit) || rc=$?
    [ "$rc" != 0 ] || DONE="$DONE nocache-edit"
  fi
  mkdir -p "$DOCS"
  new_rows "$rows" "$n0" >>"$out"
  echo "rows to $out"
  [ "$rc" = 0 ] || stop "an edit-loop step failed or was refused (exit $rc); the rows that exist are in $out"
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
  # No path, no SHA of the clone (full or 7-character prefix) and no sampled name may reach the
  # public rows (lib.sh privacy_scan).
  privacy_scan "$W/private/rows.jsonl" "$W/private/shas.txt" "$W/private/hits.txt" ||
    stop "the clang2rust rows hold private text, or a list for the check is missing; nothing copied"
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

# The pair path once on tiny projects (plan 15-03): the three pair shapes through pair_run, each
# in its own sub folder of a new run folder. A failed step stops the mode (no retry).
mode_pair_smoke() {
  local run
  need_stock_sccache
  run=$W/run-$(date -u +%y%m%d-%H%M%S)
  [ ! -e "$run" ] || die "the run folder $run exists already"
  # The longest socket path: abs/sccache-ref.sock of the stock server (limit 103 bytes).
  [ $((${#run} + 21)) -le 103 ] || die "the run folder $run is too long for the socket paths"
  mkdir -p "$run"
  echo "pair-smoke run folder: $run"
  smoke_workspace "$run/ws"
  export SAMPLE_AT=0 SAMPLE_SECS=1
  PROJECT=tiny pair_run cold-abseil "$run/abs/rows.jsonl" "$run/abs" "$run/abs" cmake-front.sh \
    cold "$EXPECT_SMOKE" sccache-ref-cold "$EXPECT_SMOKE"
  PROJECT=tiny pair_run cold-ccache "$run/cc/rows.jsonl" "$run/cc" "$run/cc" cmake-front.sh \
    ccache-cold "$EXPECT_SMOKE" ccache-ref-cold "$EXPECT_SMOKE"
  SLICEFS_URL=$run/ws SLICEFS_TAG=smoke-1 pair_run cold-rust "$run/rust/rows.jsonl" "$run/rust" \
    "$run/rust" rust-matrix.sh cold "$EXPECT_SMOKE" nocache "$EXPECT_SMOKE"
  # The edit loop of edit-rust on the same workspace, after the cold arm (plan 15-09).
  PLANNED="smoke-edit smoke-nocache-edit"
  export SLICEFS_URL=$run/ws SLICEFS_TAG=smoke-1
  SAMPLE_SECS=0 call smoke-edit "$EXPECT_SMOKE" "$run/rust" rust-matrix.sh edit
  SAMPLE_SECS=0 call smoke-nocache-edit "$EXPECT_SMOKE" "$run/rust" rust-matrix.sh nocache-edit
  echo "pair-smoke rows: $run/abs/rows.jsonl, $run/cc/rows.jsonl and $run/rust/rows.jsonl; edit rows (edit, nocache-base, nocache-edit): $run/rust/runs.jsonl (not copied to docs)"
}

# ---------------------------------------------------------------- step lists (plan 16-01)
# step_run S WD SCRIPT NAME MIN ARMSTEP DEST: one step of a resumable step list (see the header).
# The prefix assignments of the caller are the env of the step. S is the folder of the markers, WD
# the work folder of SCRIPT (its rows file is WD/runs.jsonl), ARMSTEP the step of SCRIPT, MIN its
# expected minutes and DEST the rows file of the step.
step_run() {
  local s=$1 wd=$2 script=$3 name=$4 min=$5 armstep=$6 dest=$7
  local keep private=0 rc=0 n0
  if [ "$script" = cmake-front.sh ] && [ "${PROJECT:-}" = clang2rust ]; then
    private=1
    keep=$W/private/step-$name.jsonl
  else
    keep=$s/step-$name.rows
  fi
  if [ -e "$s/step-$name.copied" ]; then
    echo "step $name: done ($s/step-$name.copied)"
    return 0
  fi
  if [ -e "$s/step-$name.built" ]; then
    # A copy-only retry: the build ended, the copy did not. No gate and no build.
    if [ "$DRY" = 1 ]; then
      echo "dry run: step $name: built already; only the copy of its rows to $dest"
      return 0
    fi
    echo "step $name: the build ended in an earlier call; only the copy of $keep (no gate, no build)"
    step_finish "$s" "$name" "$keep" "$dest" "$private" 0
    return 0
  fi
  if [ -e "$s/step-$name.started" ] && [ "${FORCE:-0}" != 1 ]; then
    die "step $name ran already and did not finish ($s/step-$name.started); FORCE=1 runs it again (owner's OK)"
  fi
  if [ "$DRY" = 1 ]; then
    echo "dry run: step $name: $script $armstep ($min min); rows to $dest"
    return 0
  fi
  gate "$min" "$name" # a refusal stops here, before the marker
  mkdir -p "$s"
  now_iso >"$s/step-$name.started"
  rm -f "${W:?}/gate-refused.txt"
  n0=$(lines_of "$wd/runs.jsonl")
  (call "$name" "$min" "$wd" "$script" "$armstep") || rc=$?
  if [ "$private" = 1 ]; then
    mkdir -p "$W/private"
    chmod 700 "$W/private"
  fi
  new_rows "$wd/runs.jsonl" "$n0" | python3 -I -c '
import json, sys
name, bincommit = sys.argv[1:3]
for line in sys.stdin:
    if line.strip():
        r = json.loads(line)
        r["driver_step"] = name
        r["bin_commit"] = bincommit or None
        print(json.dumps(r, sort_keys=True))
' "$name" "${BIN_COMMIT:-}" >"$keep"
  if [ "$rc" != 0 ] && [ ! -s "$keep" ] && [ -e "$W/gate-refused.txt" ]; then
    # The gate of call or of the arm script refused: no build ran, so no marker stays.
    rm -f "${s:?}/step-$name.started"
    stop "measure_gate refused step $name before its build (see $W/gate-refused.txt); no marker: it runs at the next call"
  fi
  if [ "$rc" = 0 ] && [ -s "$keep" ]; then now_iso >"$s/step-$name.built"; fi
  step_finish "$s" "$name" "$keep" "$dest" "$private" "$rc"
}

# step_finish S NAME KEEP DEST PRIVATE RC: the privacy scan (PRIVATE=1, clang2rust), the copy of
# the kept rows KEEP to DEST, then the checks: the exit status RC of the build, at least one row,
# and valid rows.
step_finish() {
  local s=$1 name=$2 keep=$3 dest=$4 private=$5 rc=$6 n bad
  n=$(lines_of "$keep")
  if [ "$n" -gt 0 ]; then
    if [ "$private" = 1 ]; then
      # Full builds have no sampled names; a missing shas.txt still refuses.
      [ -e "$W/private/no-hits.txt" ] || : >"$W/private/no-hits.txt"
      privacy_scan "$keep" "$W/private/shas.txt" "$W/private/no-hits.txt" ||
        stop "the clang2rust rows of step $name hold private text; nothing copied; fix the rows file or the cause, then call again"
    fi
    mkdir -p "$(dirname "$dest")"
    cat "$keep" >>"$dest"
    echo "step $name: $n rows to $dest"
  fi
  [ "$rc" = 0 ] || stop "step $name failed (exit $rc); $n rows copied to $dest"
  [ "$n" -gt 0 ] || stop "step $name wrote no row"
  bad=$(python3 -I -c '
import json, sys
bad = []
for line in open(sys.argv[1]):
    r = json.loads(line)
    if r.get("valid") is not True:
        bad.append("%s %s" % (r.get("step"), r.get("invalid_reasons")))
print("; ".join(bad))
' "$keep")
  now_iso >"$s/step-$name.copied"
  DONE="$DONE $name"
  [ -z "$bad" ] ||
    stop "step $name wrote a row that is not valid ($bad); the owner decides; the next call goes on with the next step"
}

# c_min KIND: the expected minutes of a step of PROJECT. KIND is cold, warm, folder or ref (the
# cold build of a stock arm).
c_min() {
  case "$PROJECT:$1" in
    sqlite:*) echo "$EXPECT_SQLITE" ;;
    tiny:*) echo "$EXPECT_SMOKE" ;;
    abseil:cold) echo "$EXPECT_ABSEIL_COLD" ;;
    abseil:ref) echo "$EXPECT_ABSEIL_REF" ;;
    abseil:warm) echo "$EXPECT_ABSEIL_WARM" ;;
    abseil:folder) echo "$EXPECT_ABSEIL_FOLDER" ;;
    clang2rust:cold | clang2rust:ref) echo "$EXPECT_C2R_COLD" ;;
    clang2rust:warm) echo "$EXPECT_C2R_WARM" ;;
    clang2rust:folder) echo "$EXPECT_C2R_FOLDER" ;;
    *) die "no expected minutes for a $1 step of PROJECT '$PROJECT'" ;;
  esac
}

# c_rows_file: the name of the matrix rows file of PROJECT.
c_rows_file() {
  case "$PROJECT" in
    sqlite) echo c-sqlite-16.jsonl ;;
    abseil) echo cpp-abseil-16.jsonl ;;
    clang2rust) echo cpp-clang2rust-16.jsonl ;;
    *) echo "c-$PROJECT-16.jsonl" ;;
  esac
}

# flow_c_verify S WD MROWS VROWS: the steps of c-verify (see the header). MROWS gets the cold row,
# VROWS the two verify rows. PROJECT tiny uses EXPECT_SMOKE (for the smoke of plan 16-03).
flow_c_verify() {
  local s=$1 wd=$2 mrows=$3 vrows=$4 mc mw mf
  mc=$(c_min cold)
  mw=$(c_min warm)
  mf=$(c_min folder)
  export STORE_LIMIT=default WARM_RUNS=1 SAMPLE_SECS=0
  PLANNED="cold verify-warm verify-folder"
  DIRECT=true PROFILE=0 step_run "$s" "$wd" cmake-front.sh cold "$mc" cold "$mrows"
  DIRECT=true VERIFY=true PROFILE=1 step_run "$s" "$wd" cmake-front.sh verify-warm "$mw" warm "$vrows"
  DIRECT=true VERIFY=true PROFILE=0 step_run "$s" "$wd" cmake-front.sh verify-folder "$mf" folder "$vrows"
  [ "$DRY" != 1 ] || return 0
  # The verify rule of D9 (plan 16-03). Each verdict returns 0; the report reads the verdict.
  verify_verdict "$mrows" "$vrows" "$PROJECT" >"$s/verify-verdict.txt" || stop "verify_verdict failed on $mrows and $vrows"
  cat "$s/verify-verdict.txt"
  if [ "$(tail -n 1 "$s/verify-verdict.txt")" != "verify: pass" ]; then
    echo "the verify verdict of $PROJECT is not pass: the default switch waits (profile.md, \"Rules for Phase 16\")"
  fi
}

mode_c_verify() {
  if [ "$PROJECT" = abseil ]; then
    [ -n "${ABSEIL_COMMIT:-}" ] || die "$MODE of abseil needs ABSEIL_COMMIT (the abseil pin)"
    export ABSEIL_COMMIT
  fi
  flow_c_verify "$W" "$W" "$MDOCS/$(c_rows_file)" "$DOCS/verify-16.jsonl"
}

# direct_fill_check MROWS: the fill row (the last row with driver_step cold) wrote direct entries.
direct_fill_check() {
  local msg
  msg=$(python3 -I -c '
import json, os, sys
fill = None
if os.path.exists(sys.argv[1]):
    for line in open(sys.argv[1]):
        r = json.loads(line)
        if r.get("driver_step") == "cold":
            fill = r
if fill is None:
    sys.exit("no fill row (driver_step cold) in " + sys.argv[1])
if not ((fill.get("slicecache") or {}).get("direct_puts") or 0) > 0:
    sys.exit("the fill wrote no direct entry (slicecache.direct_puts is 0 or missing in its row)")
' "$1" 2>&1) || stop "$msg"
}

# direct_hit_check MROWS: the slicecache warm row (the last row with driver_step warm) against the
# fill row: direct_hits at least 90% of the direct_puts of the fill, and no changed or fault miss.
# Misses with no entry do not count: a compile whose entry a rule refused is such a miss in each
# warm build, by design.
direct_hit_check() {
  local msg
  msg=$(python3 -I -c '
import json, sys
fill = warm = None
for line in open(sys.argv[1]):
    r = json.loads(line)
    if r.get("driver_step") == "cold":
        fill = r
    elif r.get("driver_step") == "warm":
        warm = r
if fill is None or warm is None:
    sys.exit("no fill row or no warm row in " + sys.argv[1])
puts = (fill.get("slicecache") or {}).get("direct_puts") or 0
s = warm.get("slicecache") or {}
hits = s.get("direct_hits") or 0
changed = s.get("direct_misses_changed") or 0
fault = s.get("direct_misses_fault") or 0
bad = []
if hits * 10 < puts * 9:
    bad.append("the warm build got %d direct hits for %d direct entries of the fill (below 90%%)" % (hits, puts))
if changed + fault:
    bad.append("the warm build has changed or fault misses (direct_misses_changed %d, direct_misses_fault %d)" % (changed, fault))
if bad:
    sys.exit("; ".join(bad) + "; the binary or the store is not what the rules say: read the warm row first")
' "$1" 2>&1) || stop "$msg"
}

# flow_c_rows S WD MROWS DIRECTVAL: the steps of c-rows (see the header). DIRECTVAL is the DIRECT of
# the slicecache warm step (the modes pass an empty value: the default of the binary).
flow_c_rows() {
  local s=$1 wd=$2 mrows=$3 directval=$4 mref mw
  mref=$(c_min ref)
  mw=$(c_min warm)
  export REF_DEFAULT=1 WARM_RUNS=1 STORE_LIMIT=default PROFILE=0 SAMPLE_SECS=0
  unset VERIFY
  if [ "$PROJECT" = abseil ]; then
    PLANNED="sccache-ref-cold ccache-ref-cold ccache-ref-warm"
  else
    PLANNED="warm sccache-ref-cold ccache-ref-cold sccache-ref-warm ccache-ref-warm"
    if [ "$DRY" != 1 ] && [ ! -e "$s/step-warm.copied" ]; then direct_fill_check "$mrows"; fi
    DIRECT=$directval step_run "$s" "$wd" cmake-front.sh warm "$mw" warm "$mrows"
    case " $DONE " in *" warm "*) direct_hit_check "$mrows" ;; esac
  fi
  step_run "$s" "$wd" cmake-front.sh sccache-ref-cold "$mref" sccache-ref-cold "$mrows"
  step_run "$s" "$wd" cmake-front.sh ccache-ref-cold "$mref" ccache-ref-cold "$mrows"
  if [ "$PROJECT" != abseil ]; then
    step_run "$s" "$wd" cmake-front.sh sccache-ref-warm "$mw" sccache-ref-warm "$mrows"
  fi
  step_run "$s" "$wd" cmake-front.sh ccache-ref-warm "$mw" ccache-ref-warm "$mrows"
}

# The check of stock ccache 4.14.3 on PATH (c-rows and smoke-16).
need_stock_ccache() {
  local v
  command -v ccache >/dev/null 2>&1 || die "$MODE needs ccache 4.14.3 on PATH (the stock ccache arm)"
  v=$(ccache --version 2>/dev/null | sed -n 1p)
  [ "$v" = "ccache version 4.14.3" ] || die "the ccache of PATH prints '$v', not 'ccache version 4.14.3'"
}

mode_c_rows() {
  local f
  for f in step-cold.copied step-verify-warm.copied step-verify-folder.copied; do
    [ -e "$W/$f" ] || die "c-rows runs after c-verify of $PROJECT: $W/$f is missing"
  done
  need_stock_sccache
  if [ "$PROJECT" = abseil ]; then
    [ -n "${ABSEIL_COMMIT:-}" ] || die "$MODE of abseil needs ABSEIL_COMMIT (the abseil pin)"
    export ABSEIL_COMMIT
  fi
  need_stock_ccache
  flow_c_rows "$W" "$W" "$MDOCS/$(c_rows_file)" ""
}

# flow_rust_rows S WD ROWS DIRECTVAL: the steps of rust-rows (see the header). DIRECTVAL is the
# DIRECT of the slicecache steps (the mode passes an empty value).
flow_rust_rows() {
  local s=$1 wd=$2 rows=$3 directval=$4
  export PLAIN_SCCACHE=$SCCACHE_REF_BIN STORE_LIMIT=default NO_TESTS=1 PROFILE=0 SAMPLE_SECS=0
  unset VERIFY
  PLANNED="cold default-cold warm default-warm"
  DIRECT=$directval step_run "$s" "$wd" rust-matrix.sh cold "$EXPECT_SLICEFS_COLD" cold "$rows"
  step_run "$s" "$wd" rust-matrix.sh default-cold "$EXPECT_SLICEFS_REF" default-cold "$rows"
  DIRECT=$directval step_run "$s" "$wd" rust-matrix.sh warm "$EXPECT_SLICEFS_WARM" warm "$rows"
  step_run "$s" "$wd" rust-matrix.sh default-warm "$EXPECT_SLICEFS_WARM" default-warm "$rows"
}

mode_rust_rows() {
  need_stock_sccache
  flow_rust_rows "$W" "$W/rust" "$MDOCS/rust-slicefs-16.jsonl" ""
}

# The DIR-08 pairs of abseil (plan 16-03, see the header). The checks come first, also in a dry run.
mode_warm_abseil() {
  local f msg
  need_stock_abseil
  for f in step-cold.copied step-verify-warm.copied step-verify-folder.copied step-sccache-ref-cold.copied sccache-ref-cold.done; do
    [ -e "$W/$f" ] || die "warm-abseil runs after c-verify and the c-rows step sccache-ref-cold of abseil: $W/$f is missing"
  done
  msg=$(python3 -I -c '
import json, os, sys
ref = None
if os.path.exists(sys.argv[1]):
    for line in open(sys.argv[1]):
        if line.strip():
            r = json.loads(line)
            if r.get("driver_step") == "sccache-ref-cold":
                ref = r
if ref is None:
    sys.exit("no sccache-ref-cold row in " + sys.argv[1])
if ref.get("arm") != "plain sccache (default)":
    sys.exit("the sccache-ref-cold row in %s has the arm %r, not \"plain sccache (default)\"" % (sys.argv[1], ref.get("arm")))
' "$MDOCS/cpp-abseil-16.jsonl" 2>&1) || die "warm-abseil needs the stock fill out of the box: $msg"
  export PROJECT=abseil ABSEIL_COMMIT REF_DEFAULT=1 WARM_RUNS=1 STORE_LIMIT=default PROFILE=0 SAMPLE_SECS=0
  unset DIRECT VERIFY
  export PAIR_FILL_ROWS=$MDOCS/cpp-abseil-16.jsonl
  pair_run warm-abseil "$DOCS/abseil-warm-16.jsonl" "$W" "$W" cmake-front.sh \
    warm "$EXPECT_ABSEIL_WARM" sccache-ref-warm "$EXPECT_ABSEIL_WARM"
}

# The Phase 16 paths once on tiny projects (plan 16-03, see the header). A failed step stops the
# mode (no retry).
mode_smoke_16() {
  local run c r
  need_stock_sccache
  need_stock_ccache
  run=$W/run-$(date -u +%y%m%d-%H%M%S)
  [ ! -e "$run" ] || die "the run folder $run exists already"
  # The longest socket path: r/sccache-default.sock of the stock arm of rust-matrix.sh (23
  # characters after the run folder; limit 103 bytes).
  [ $((${#run} + 23)) -le 103 ] || die "the run folder $run is too long for the socket paths"
  mkdir -p "$run"
  echo "smoke-16 run folder: $run"
  c=$run/c r=$run/r
  export PROJECT=tiny SAMPLE_SECS=0
  # The rust steps of flow_rust_rows use these minutes; the smoke builds tiny projects.
  EXPECT_SLICEFS_COLD=$EXPECT_SMOKE EXPECT_SLICEFS_REF=$EXPECT_SMOKE EXPECT_SLICEFS_WARM=$EXPECT_SMOKE
  flow_c_verify "$c" "$c" "$c/matrix.jsonl" "$c/verify.jsonl"
  flow_c_rows "$c" "$c" "$c/matrix.jsonl" true
  # flow_c_rows exported REF_DEFAULT=1, WARM_RUNS=1, STORE_LIMIT=default and PROFILE=0.
  DIRECT=true PAIR_FILL_ROWS=$c/matrix.jsonl pair_run warm-abseil "$c/pair.jsonl" "$c" "$c" cmake-front.sh \
    warm "$EXPECT_SMOKE" sccache-ref-warm "$EXPECT_SMOKE"
  smoke_workspace "$run/ws"
  export SLICEFS_URL=$run/ws SLICEFS_TAG=smoke-1
  flow_rust_rows "$r" "$r" "$r/matrix.jsonl" true
  echo "smoke-16 rows: $c/matrix.jsonl, $c/verify.jsonl, $c/pair.jsonl and $r/matrix.jsonl (not copied to docs)"
}

case "$MODE" in
  tiny-smoke) mode_tiny_smoke ;;
  abseil-pair) mode_abseil_pair ;;
  c2r-hits) mode_c2r_hits ;;
  rust-warm) mode_rust_warm ;;
  cold-ccache) mode_cold_ccache ;;
  cold-abseil) mode_cold_abseil ;;
  cold-rust) mode_cold_rust ;;
  edit-rust) mode_edit_rust ;;
  pair-smoke) mode_pair_smoke ;;
  c-verify) mode_c_verify ;;
  c-rows) mode_c_rows ;;
  rust-rows) mode_rust_rows ;;
  warm-abseil) mode_warm_abseil ;;
  smoke-16) mode_smoke_16 ;;
esac
echo "profile.sh $MODE: done ($(now_iso)); steps:$DONE"
