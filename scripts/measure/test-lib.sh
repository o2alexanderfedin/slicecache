#!/bin/bash
# Fixture tests of load_rule and measure_gate (lib.sh) and of client-time.sh. No build runs.
# Usage: bash scripts/measure/test-lib.sh   (macOS /bin/bash 3.2 compatible)
# Prints "ok N - name" or "not ok N - name" per case; exits 1 if any case fails.

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# shellcheck source=lib.sh
. "$HERE/lib.sh"

T="$(mktemp -d -t test-lib)" || exit 1
trap 'rm -rf "${T:?}"' EXIT

N=0
FAILED=0
OUT="$T/out"

# check NAME EXPECTED_STATUS EXPECTED_TEXT(grep -F pattern, or "" for none, or "-" for empty output) CMD...
check() {
  local name="$1" want="$2" text="$3" got
  shift 3
  "$@" >"$OUT" 2>&1
  got=$?
  N=$((N + 1))
  if [ "$got" != "$want" ]; then
    echo "not ok $N - $name (status $got, expected $want)"
    sed 's/^/#   /' "$OUT"
    FAILED=1
    return
  fi
  if [ "$text" = "-" ] && [ -s "$OUT" ]; then
    echo "not ok $N - $name (expected no output)"
    sed 's/^/#   /' "$OUT"
    FAILED=1
    return
  fi
  if [ -n "$text" ] && [ "$text" != "-" ] && ! grep -qF -- "$text" "$OUT"; then
    echo "not ok $N - $name (output has no '$text')"
    sed 's/^/#   /' "$OUT"
    FAILED=1
    return
  fi
  echo "ok $N - $name"
}

# Fixed inputs for all gate cases unless a case changes them.
export GATE_TEST=1 GATE_NOW_HM=12:00 GATE_LOAD=1 GATE_WAIT_MIN=0 LOAD_START=24 MEASURE_QUIET_HOURS=00-06
unset LOAD_PAIR_MAX

# --- load_rule ---
check "load_rule 4 jobs at nice 15" 0 - load_rule 4 15 20
check "load_rule 4 jobs need no nice" 0 - load_rule 4 0 20
check "load_rule 8 jobs at nice 15" 0 - load_rule 8 15 20
check "load_rule 8 jobs without nice" 1 "jobs above 4 without nice 15" load_rule 8 0 20
check "load_rule 12 jobs" 1 "jobs above 8" load_rule 12 15 1
check "load_rule pair within 8" 0 - load_rule 4 15 30.0 25.0
check "load_rule pair differs by 8.5" 1 "mean load differs from the other arm by 8.5 (more than 8)" load_rule 4 15 35 26.5
check "load_rule empty mean" 1 "no load value" load_rule 4 15 ""

# --- measure_gate: process fixtures ---
# Own run: login shell 100 -> bash cmake-front.sh (200) -> subshell (201) -> self (300).
# 202 is a forked subshell child of 200 with the same command line; 301 a child of self.
# Second tree: the same login shell 100 -> bash cmake-front.sh (500).
cat >"$T/ps-own" <<'PS'
    1     0 /sbin/launchd
  100     1 -zsh
  200   100 bash scripts/measure/cmake-front.sh cold
  201   200 bash scripts/measure/cmake-front.sh cold
  202   200 bash scripts/measure/cmake-front.sh cold
  300   201 bash scripts/measure/cmake-front.sh cold
  301   300 bash scripts/measure/cmake-front.sh cold
  400   100 /usr/bin/vim notes.txt
PS
cp "$T/ps-own" "$T/ps-two"
echo "  500   100 bash scripts/measure/cmake-front.sh warm" >>"$T/ps-two"
cat >"$T/ps-other" <<'PS'
    1     0 /sbin/launchd
  100     1 -zsh
  300   100 bash
  777     1 bash scripts/measure/cmake-front.sh cold
PS
cat >"$T/ps-quiet" <<'PS'
    1     0 /sbin/launchd
  100     1 -zsh
  300   100 bash
PS
for name in tmp/night2/drive.sh rust-matrix.sh run-matrix.sh cmake-peer.sh; do
  f="$T/ps-$(basename "$name")"
  cp "$T/ps-quiet" "$f"
  echo "  888     1 bash /Users/x/other/$name --go" >>"$f"
done

check "measure_gate without MINUTES" 2 "usage" measure_gate
check "measure_gate other measurement" 1 "pid 777" \
  env GATE_PS_FILE="$T/ps-other" GATE_SELF_PID=300 "$BASH" -c ". '$HERE/lib.sh'; measure_gate 10"
check "measure_gate own ancestor not counted" 0 "" \
  env GATE_PS_FILE="$T/ps-own" GATE_SELF_PID=300 "$BASH" -c ". '$HERE/lib.sh'; measure_gate 10"
check "measure_gate forked children of own run not counted" 0 "" \
  env GATE_PS_FILE="$T/ps-own" GATE_SELF_PID=201 "$BASH" -c ". '$HERE/lib.sh'; measure_gate 10"
check "measure_gate second tree under same login shell counted" 1 "pid 500" \
  env GATE_PS_FILE="$T/ps-two" GATE_SELF_PID=300 "$BASH" -c ". '$HERE/lib.sh'; measure_gate 10"
check "measure_gate night2/drive.sh" 1 "pid 888" \
  env GATE_PS_FILE="$T/ps-drive.sh" GATE_SELF_PID=300 "$BASH" -c ". '$HERE/lib.sh'; measure_gate 10"
check "measure_gate rust-matrix.sh" 1 "pid 888" \
  env GATE_PS_FILE="$T/ps-rust-matrix.sh" GATE_SELF_PID=300 "$BASH" -c ". '$HERE/lib.sh'; measure_gate 10"
check "measure_gate run-matrix.sh" 1 "pid 888" \
  env GATE_PS_FILE="$T/ps-run-matrix.sh" GATE_SELF_PID=300 "$BASH" -c ". '$HERE/lib.sh'; measure_gate 10"
check "measure_gate cmake-peer.sh" 1 "pid 888" \
  env GATE_PS_FILE="$T/ps-cmake-peer.sh" GATE_SELF_PID=300 "$BASH" -c ". '$HERE/lib.sh'; measure_gate 10"

# --- measure_gate: quiet hours ---
export GATE_PS_FILE="$T/ps-quiet" GATE_SELF_PID=300
check "measure_gate 03:00 quiet hours" 1 "quiet hours" env GATE_NOW_HM=03:00 "$BASH" -c ". '$HERE/lib.sh'; measure_gate 10"
check "measure_gate 23:30 + 45 crosses 00:00" 1 "quiet hours" env GATE_NOW_HM=23:30 "$BASH" -c ". '$HERE/lib.sh'; measure_gate 45"
check "measure_gate 23:30 + 20 ends before 00:00" 0 "" env GATE_NOW_HM=23:30 "$BASH" -c ". '$HERE/lib.sh'; measure_gate 20"
check "measure_gate 06:00 + 30" 0 "" env GATE_NOW_HM=06:00 "$BASH" -c ". '$HERE/lib.sh'; measure_gate 30"
check "measure_gate quiet hours none at 03:00" 0 "" \
  env GATE_NOW_HM=03:00 MEASURE_QUIET_HOURS=none "$BASH" -c ". '$HERE/lib.sh'; measure_gate 10"

# A bad MEASURE_QUIET_HOURS value is refused, never read as "no quiet hours" (WR-02).
for q in 06 25-30 06-06 00:60-06 06-07-08 -06 06- 6h-7h; do
  check "measure_gate refuses MEASURE_QUIET_HOURS=$q" 1 "MEASURE_QUIET_HOURS='$q'" \
    env GATE_NOW_HM=03:00 MEASURE_QUIET_HOURS="$q" "$BASH" -c ". '$HERE/lib.sh'; measure_gate 10"
done
check "measure_gate quiet hours 22-02 at 23:00" 1 "quiet hours" \
  env GATE_NOW_HM=23:00 MEASURE_QUIET_HOURS=22-02 "$BASH" -c ". '$HERE/lib.sh'; measure_gate 10"
check "measure_gate quiet hours 22:30-02 at 12:00" 0 "" \
  env GATE_NOW_HM=12:00 MEASURE_QUIET_HOURS=22:30-02 "$BASH" -c ". '$HERE/lib.sh'; measure_gate 10"

# --- measure_overrun and scale_minutes (WR-03) ---
check "measure_overrun 22:30 + 120 min ran into 00-06" 1 "ran into the quiet hours 00-06" measure_overrun 22:30 120
check "measure_overrun 22:30 + 60 min ends before 00:00" 0 - measure_overrun 22:30 60
check "measure_overrun 05:50 + 5 min in the quiet hours" 1 "quiet hours" measure_overrun 05:50 5
check "measure_overrun with quiet hours none" 0 - env MEASURE_QUIET_HOURS=none "$BASH" -c ". '$HERE/lib.sh'; measure_overrun 23:00 600"
check "measure_overrun bad start time" 1 "not HH:MM" measure_overrun 25:00 5
check "scale_minutes 20 for 64, 411 compiles" 0 "129" scale_minutes 20 64 411
check "scale_minutes never below the given minutes" 0 "20" scale_minutes 20 64 10
check "scale_minutes K 0 keeps the minutes" 0 "20" scale_minutes 20 0 411
check "scale_minutes needs whole numbers" 2 "usage" scale_minutes 20 x 411

# --- measure_gate: load ---
t0="$(date +%s)"
check "measure_gate load 30, 0-minute wait" 0 "start at load 30 after a 0-minute wait" \
  env GATE_LOAD=30 "$BASH" -c ". '$HERE/lib.sh'; measure_gate 10"
t1="$(date +%s)"
N=$((N + 1))
if [ $((t1 - t0)) -lt 30 ]; then echo "ok $N - measure_gate with GATE_WAIT_MIN=0 does not sleep"; else
  echo "not ok $N - measure_gate with GATE_WAIT_MIN=0 does not sleep ($((t1 - t0)) s)"; FAILED=1; fi
check "measure_gate load 30 --no-wait prints the load" 0 "load 30" \
  env GATE_LOAD=30 GATE_WAIT_MIN=30 "$BASH" -c ". '$HERE/lib.sh'; measure_gate 10 --no-wait"
check "measure_gate MEASURE_NO_LOAD_WAIT=1 does not wait" 0 "(no wait)" \
  env GATE_LOAD=30 GATE_WAIT_MIN=30 MEASURE_NO_LOAD_WAIT=1 "$BASH" -c ". '$HERE/lib.sh'; sleep() { exit 9; }; measure_gate 10"
check "measure_gate MEASURE_NO_LOAD_WAIT=1 keeps the quiet hours" 1 "quiet hours" \
  env GATE_LOAD=30 MEASURE_NO_LOAD_WAIT=1 GATE_NOW_HM=23:50 "$BASH" -c ". '$HERE/lib.sh'; measure_gate 20"

for v in true yes; do
  check "measure_gate MEASURE_NO_LOAD_WAIT=$v does not wait" 0 "(no wait)" \
    env GATE_LOAD=30 GATE_WAIT_MIN=30 MEASURE_NO_LOAD_WAIT=$v "$BASH" -c ". '$HERE/lib.sh'; sleep() { exit 9; }; measure_gate 10"
done
check "measure_gate MEASURE_NO_LOAD_WAIT=maybe is named" 0 "MEASURE_NO_LOAD_WAIT='maybe' is not 1, true or yes" \
  env GATE_LOAD=1 MEASURE_NO_LOAD_WAIT=maybe "$BASH" -c ". '$HERE/lib.sh'; measure_gate 10"
check "load_rule pair differs by exactly 8" 0 - load_rule 4 15 30.1 22.1
check "measure_gate empty process list refuses" 1 "process list is empty" \
  env GATE_PS_FILE="$T/empty" "$BASH" -c ". '$HERE/lib.sh'; : >'$T/empty'; measure_gate 10"
check "measure_gate quiet hours use the time after the wait" 1 "quiet hours" \
  env GATE_LOAD=30 GATE_WAIT_MIN=3 GATE_NOW_HM=23:50 "$BASH" -c ". '$HERE/lib.sh'; sleep() { :; }; measure_gate 8"
check "measure_gate prints the load after the wait" 0 "start at load 30 after a 3-minute wait" \
  env GATE_LOAD=30 GATE_WAIT_MIN=3 GATE_NOW_HM=12:00 "$BASH" -c ". '$HERE/lib.sh'; sleep() { :; }; measure_gate 8"

# --- measure_gate: the test hooks work only with GATE_TEST=1 (WR-01) ---
# Without GATE_TEST the gate reads the real process list, load and time; the fixture values
# must not appear in its output. Its status depends on this machine, so only the text is checked.
N=$((N + 1))
env -u GATE_TEST GATE_PS_FILE="$T/ps-other" GATE_LOAD=999 GATE_NOW_HM=12:00 MEASURE_QUIET_HOURS=none \
  "$BASH" -c ". '$HERE/lib.sh'; measure_gate 1 --no-wait" >"$OUT" 2>&1
if grep -q 'pid 777' "$OUT" || grep -q 'load 999' "$OUT"; then
  echo "not ok $N - measure_gate ignores GATE_PS_FILE and GATE_LOAD without GATE_TEST=1"
  sed 's/^/#   /' "$OUT"
  FAILED=1
else
  echo "ok $N - measure_gate ignores GATE_PS_FILE and GATE_LOAD without GATE_TEST=1"
fi
check "measure_gate uses the hooks with GATE_TEST=1" 1 "pid 777" \
  env GATE_TEST=1 GATE_PS_FILE="$T/ps-other" GATE_SELF_PID=300 "$BASH" -c ". '$HERE/lib.sh'; measure_gate 10"

# --- privacy_scan (WR-08) ---
P="$T/privacy"
mkdir "$P"
printf 'a1b2c3d4e5f60718293a4b5c6d7e8f9012345678\na1b2c3d\n' >"$P/shas.txt"
printf 'lib/x/part.cpp.o\n' >"$P/hits.txt"
printf '{"n": 64, "commit": "c1"}\n' >"$P/clean.jsonl"
printf '{"n": 64, "note": "built at a1b2c3d"}\n' >"$P/short.jsonl"
printf '{"n": 64, "commit": "a1b2c3d4e5f60718293a4b5c6d7e8f9012345678"}\n' >"$P/full.jsonl"
printf '{"n": 64, "name": "part.cpp.o"}\n' >"$P/name.jsonl"
printf '{"n": 64, "raw": "/Users/x/w"}\n' >"$P/home.jsonl"
check "privacy_scan clean rows pass" 0 - privacy_scan "$P/clean.jsonl" "$P/shas.txt" "$P/hits.txt"
check "privacy_scan a 7-character SHA prefix" 1 "a commit SHA" privacy_scan "$P/short.jsonl" "$P/shas.txt" "$P/hits.txt"
check "privacy_scan a full SHA" 1 "a commit SHA" privacy_scan "$P/full.jsonl" "$P/shas.txt" "$P/hits.txt"
check "privacy_scan a sampled output name" 1 "a sampled output name" privacy_scan "$P/name.jsonl" "$P/shas.txt" "$P/hits.txt"
check "privacy_scan a home path" 1 "a home path" privacy_scan "$P/home.jsonl" "$P/shas.txt" "$P/hits.txt"
check "privacy_scan no shas.txt refuses" 1 "missing" privacy_scan "$P/clean.jsonl" "$P/none.txt" "$P/hits.txt"
check "privacy_scan no hits.txt refuses" 1 "missing" privacy_scan "$P/clean.jsonl" "$P/shas.txt" "$P/none.txt"

# --- client-time.sh ---
CT="$HERE/client-time.sh"
D="$T/times"
mkdir "$D"
check "client-time.sh passes the exit status" 3 "" env CLIENT_TIMES_DIR="$D" "$CT" /bin/sh -c 'exit 3'
N=$((N + 1))
files="$(ls "$D" | grep -c '^c\.[0-9][0-9]*$')"
f="$(ls "$D"/c.* 2>/dev/null | head -1)"
if [ "$files" = 1 ] && grep -q '^real ' "$f" && grep -q '^user ' "$f" && grep -q '^sys ' "$f"; then
  echo "ok $N - client-time.sh writes one c.<pid> file with real, user and sys"
else
  echo "not ok $N - client-time.sh writes one c.<pid> file with real, user and sys ($files files)"; FAILED=1
fi
check "client-time.sh CLIENT_TIME_PROG goes first" 0 "a b" \
  env CLIENT_TIMES_DIR="$D" CLIENT_TIME_PROG=/bin/echo "$CT" a b
mkdir "$T/bin"
ln -s "$CT" "$T/bin/sccache"
check "client-time.sh through a link named sccache (rust-matrix.sh)" 0 "a b" \
  env CLIENT_TIMES_DIR="$D" CLIENT_TIME_PROG=/bin/echo "$T/bin/sccache" a b
check "client-time.sh without CLIENT_TIMES_DIR" 2 "CLIENT_TIMES_DIR" \
  env -u CLIENT_TIMES_DIR "$CT" /bin/sh -c "touch '$T/ran'"
N=$((N + 1))
if [ ! -e "$T/ran" ]; then echo "ok $N - client-time.sh without CLIENT_TIMES_DIR runs nothing"; else
  echo "not ok $N - client-time.sh without CLIENT_TIMES_DIR runs nothing"; FAILED=1; fi
N=$((N + 1))
CLIENT_TIMES_DIR="$D" "$CT" /bin/sh -c 'echo to-out; echo to-err >&2' >"$T/o" 2>"$T/e"
if [ "$(cat "$T/o")" = "to-out" ] && [ "$(cat "$T/e")" = "to-err" ]; then
  echo "ok $N - client-time.sh passes stdout and stderr unchanged"
else
  echo "not ok $N - client-time.sh passes stdout and stderr unchanged"; FAILED=1
fi

# has NAME TEXT: one more case on the output of the last check (grep -F TEXT).
has() {
  N=$((N + 1))
  if grep -qF -- "$2" "$OUT"; then echo "ok $N - $1"; else
    echo "not ok $N - $1 (output has no '$2')"; sed 's/^/#   /' "$OUT"; FAILED=1; fi
}
# hasnt NAME PATH: one more case that PATH does not exist.
hasnt() {
  N=$((N + 1))
  if [ ! -e "$2" ]; then echo "ok $N - $1"; else echo "not ok $N - $1 ($2 exists)"; FAILED=1; fi
}

# --- pair_verdict (Phase 15 stop rule) ---
# row FILE PAIR_N ORDER ARM CPU WALL [VALID] [EXTRA]: one fixture row appended to FILE.
row() {
  printf '{"pair_n": %s, "pair_order": "%s", "pair_arm": "%s", "cpu": %s, "wall": %s, "valid": %s%s}\n' \
    "$2" "$3" "$4" "$5" "$6" "${7:-true}" "${8:-}" >>"$1"
}
V="$T/verdict"
mkdir "$V"
check "pair_verdict no rows file: pair 1 ab" 0 "next: pair 1 ORDER=ab" pair_verdict "$V/none.jsonl" cold-ccache
row "$V/p11.jsonl" 1 ab slicecache 1740.2 765.4
row "$V/p11.jsonl" 1 ab reference 1729.0 720.9
check "pair_verdict Phase 11 numbers: G cpu noise" 0 "G cpu +0.6% (noise)" pair_verdict "$V/p11.jsonl" cold-abseil
has "pair_verdict Phase 11 numbers: G wall cannot tell" "G wall +6.2% (cannot tell)"
has "pair_verdict Phase 11 numbers: verdict cannot tell" "verdict: cannot tell"
has "pair_verdict Phase 11 numbers: next pair 2 ba" "next: pair 2 ORDER=ba"
row "$V/noise.jsonl" 1 ab slicecache 101 98
row "$V/noise.jsonl" 1 ab reference 100 100
check "pair_verdict one pair in noise: verdict" 0 "verdict: the gap was noise" pair_verdict "$V/noise.jsonl" cold-abseil
has "pair_verdict one pair in noise: next stop" "next: stop"

# --- profile.sh pair modes, dry runs (PROFILE_DRY_RUN=1 exits before any marker, gate or build) ---
PR="$T/prof"
mkdir -p "$PR/docs1" "$PR/docs2"
check "profile.sh cold-ccache dry run, no rows: pair 1 ab" 0 "pair 1 ORDER=ab" \
  env PROFILE_DRY_RUN=1 PROFILE_ROOT="$PR/root0" PROFILE_DOCS="$PR/docs0" "$BASH" "$HERE/profile.sh" cold-ccache
has "profile.sh cold-ccache dry run: run order" "ccache-cold then ccache-ref-cold"
has "profile.sh cold-ccache dry run: rows file" "sqlite-ccache-15.jsonl"
hasnt "profile.sh cold-ccache dry run writes no marker" "$PR/root0/cold-ccache/pair1.started"
hasnt "profile.sh cold-ccache dry run makes no docs folder" "$PR/docs0"
cp "$V/p11.jsonl" "$PR/docs1/sqlite-ccache-15.jsonl"
check "profile.sh cold-ccache dry run, one undecided pair: pair 2 ba" 0 "pair 2 ORDER=ba" \
  env PROFILE_DRY_RUN=1 PROFILE_ROOT="$PR/root1" PROFILE_DOCS="$PR/docs1" "$BASH" "$HERE/profile.sh" cold-ccache
has "profile.sh cold-ccache dry run, pair 2: run order" "ccache-ref-cold then ccache-cold"
cp "$V/noise.jsonl" "$PR/docs2/sqlite-ccache-15.jsonl"
check "profile.sh cold-ccache dry run, decided pair: refuses" 1 "the stop rule says stop" \
  env PROFILE_DRY_RUN=1 PROFILE_ROOT="$PR/root2" PROFILE_DOCS="$PR/docs2" "$BASH" "$HERE/profile.sh" cold-ccache

# --- pair_verdict: the edges of the stop rule (Task 2 of plan 15-01) ---
row "$V/nogap.jsonl" 1 ab slicecache 102 92
row "$V/nogap.jsonl" 1 ab reference 100 100
check "pair_verdict cold-abseil G wall -8%: no gap" 0 "verdict: no gap" pair_verdict "$V/nogap.jsonl" cold-abseil
has "pair_verdict cold-abseil no gap: next stop" "next: stop"
row "$V/rep.jsonl" 1 ab slicecache 112 115
row "$V/rep.jsonl" 1 ab reference 100 100
check "pair_verdict cold-abseil +12% and +15%: the gap repeats" 0 "verdict: the gap repeats" pair_verdict "$V/rep.jsonl" cold-abseil
has "pair_verdict cold-abseil repeats: next stop" "next: stop"
for e in "105:+5.0% (noise)" "110:+10.0% (repeats)" "95:-5.0% (noise)" "94.9:-5.1% (no gap)"; do
  s=${e%%:*}
  f="$V/edge-$s.jsonl"
  row "$f" 1 ab slicecache "$s" "$s"
  row "$f" 1 ab reference 100 100
  check "pair_verdict band edge $s against 100" 0 "G wall ${e#*:}" pair_verdict "$f" cold-abseil
done
cp "$V/p11.jsonl" "$V/two.jsonl"
row "$V/two.jsonl" 2 ba reference 100 100
row "$V/two.jsonl" 2 ba slicecache 101 102
check "pair_verdict two pairs: mean" 0 "combined (2 usable, mean)" pair_verdict "$V/two.jsonl" cold-abseil
has "pair_verdict two pairs: mean G wall in noise" "G wall +4.1% (noise)"
has "pair_verdict two pairs: verdict noise" "verdict: the gap was noise"
has "pair_verdict two pairs: next stop" "next: stop"
cp "$V/p11.jsonl" "$V/three.jsonl"
row "$V/three.jsonl" 2 ba reference 100 100
row "$V/three.jsonl" 2 ba slicecache 101 108
row "$V/three.jsonl" 3 ab slicecache 102 99
row "$V/three.jsonl" 3 ab reference 100 100
check "pair_verdict three pairs: median" 0 "combined (3 usable, median)" pair_verdict "$V/three.jsonl" cold-abseil
has "pair_verdict three pairs: median G wall" "G wall +6.2% (cannot tell)"
has "pair_verdict three pairs: verdict cannot tell" "verdict: cannot tell"
has "pair_verdict three pairs: next stop" "next: stop"
row "$V/inc.jsonl" 1 ab slicecache 100 100
check "pair_verdict incomplete pair: not usable" 0 "not usable: incomplete" pair_verdict "$V/inc.jsonl" cold-abseil
has "pair_verdict incomplete pair counts: next pair 2 ba" "next: pair 2 ORDER=ba"
row "$V/inv.jsonl" 1 ab slicecache 100 100
row "$V/inv.jsonl" 1 ab reference 100 100 false
check "pair_verdict row not valid: not usable" 0 "not usable: row not valid" pair_verdict "$V/inv.jsonl" cold-abseil
row "$V/cc.jsonl" 1 ab slicecache 120 101
row "$V/cc.jsonl" 1 ab reference 100 100
check "pair_verdict cold-ccache uses wall alone: noise" 0 "verdict: the gap was noise" pair_verdict "$V/cc.jsonl" cold-ccache
has "pair_verdict cold-ccache wall noise: next stop" "next: stop"
row "$V/helper.jsonl" 1 ab slicecache 50 100 true ', "helper": {"cpu_s": 10}'
row "$V/helper.jsonl" 1 ab reference 50 100
check "pair_verdict cold-ccache adds the helper CPU" 0 "G cpu +20.0%" pair_verdict "$V/helper.jsonl" cold-ccache
row "$V/hnull.jsonl" 1 ab slicecache 50 100 true ', "helper": {"cpu_s": null}'
row "$V/hnull.jsonl" 1 ab reference 50 100
check "pair_verdict cold-ccache null helper CPU adds 0" 0 "G cpu +0.0%" pair_verdict "$V/hnull.jsonl" cold-ccache
check "pair_verdict cold-rust no rows: pair 1 ba" 0 "next: pair 1 ORDER=ba" pair_verdict "$V/none.jsonl" cold-rust
check "pair_verdict cold-rust one pair: verdict not used" 0 "verdict: not used (RUST-02 uses the stage rule)" \
  pair_verdict "$V/p11.jsonl" cold-rust
has "pair_verdict cold-rust one pair: next stop" "next: stop"

# --- pair_verdict cold-rust-rest: the stop rule on G wall rest (plan 15-13) ---
# rrow FILE PAIR_N ORDER SLICECACHE_WALL: one pair against a reference wall of 100, with jobs 4 and
# key + cache_write = 20 + 20 in the slicecache row, so E = 10 s and G wall rest = wall - 110.
rrow() {
  row "$1" "$2" "$3" slicecache 120 "$4" true ', "jobs": 4, "profile": {"stages": {"all": {"key": {"sum_s": 20}, "cache_write": {"sum_s": 20}}}}'
  row "$1" "$2" "$3" reference 100 100 true ', "jobs": 4'
}
check "pair_verdict cold-rust-rest no rows: pair 1 ba" 0 "next: pair 1 ORDER=ba" pair_verdict "$V/none.jsonl" cold-rust-rest
has "pair_verdict cold-rust-rest no rows: no pair yet" "verdict: no pair yet"
rrow "$V/r3.jsonl" 1 ba 113
check "pair_verdict cold-rust-rest +3%: the pair line" 0 "pair 1 ORDER=ba: G cpu +20.0% (repeats), G wall +13.0% (repeats), G wall rest +3.0% (noise)" \
  pair_verdict "$V/r3.jsonl" cold-rust-rest
has "pair_verdict cold-rust-rest +3%: holds" "verdict: condition 3 holds"
has "pair_verdict cold-rust-rest +3%: next stop" "next: stop"
rrow "$V/rm8.jsonl" 1 ba 102
check "pair_verdict cold-rust-rest -8%: no gap, holds" 0 "G wall rest -8.0% (no gap)" pair_verdict "$V/rm8.jsonl" cold-rust-rest
has "pair_verdict cold-rust-rest -8%: verdict holds" "verdict: condition 3 holds"
rrow "$V/r12.jsonl" 1 ba 122
check "pair_verdict cold-rust-rest +12%: fails" 0 "verdict: condition 3 fails" pair_verdict "$V/r12.jsonl" cold-rust-rest
has "pair_verdict cold-rust-rest +12%: next stop" "next: stop"
rrow "$V/r7.jsonl" 1 ba 117
check "pair_verdict cold-rust-rest +7%: cannot tell" 0 "verdict: cannot tell" pair_verdict "$V/r7.jsonl" cold-rust-rest
has "pair_verdict cold-rust-rest +7%: next pair 2 ab" "next: pair 2 ORDER=ab"
cp "$V/r7.jsonl" "$V/r72.jsonl"
rrow "$V/r72.jsonl" 2 ab 112
check "pair_verdict cold-rust-rest +7% and +2%: mean" 0 "combined (2 usable, mean): G wall rest +4.5% (noise)" \
  pair_verdict "$V/r72.jsonl" cold-rust-rest
has "pair_verdict cold-rust-rest mean in noise: holds" "verdict: condition 3 holds"
has "pair_verdict cold-rust-rest mean in noise: next stop" "next: stop"
cp "$V/r7.jsonl" "$V/r79.jsonl"
rrow "$V/r79.jsonl" 2 ab 119
check "pair_verdict cold-rust-rest +7% and +9%: cannot tell" 0 "verdict: cannot tell" pair_verdict "$V/r79.jsonl" cold-rust-rest
has "pair_verdict cold-rust-rest +7% and +9%: next pair 3 ba" "next: pair 3 ORDER=ba"
cp "$V/r7.jsonl" "$V/r782.jsonl"
rrow "$V/r782.jsonl" 2 ab 118
rrow "$V/r782.jsonl" 3 ba 112
check "pair_verdict cold-rust-rest three pairs: median" 0 "combined (3 usable, median): G wall rest +7.0% (cannot tell)" \
  pair_verdict "$V/r782.jsonl" cold-rust-rest
has "pair_verdict cold-rust-rest three pairs: verdict cannot tell" "verdict: cannot tell"
has "pair_verdict cold-rust-rest three pairs: next stop" "next: stop"
row "$V/rns.jsonl" 1 ba slicecache 120 117 true ', "jobs": 4, "profile": {"stages": {"all": {"key": {"sum_s": 20}}}}'
row "$V/rns.jsonl" 1 ba reference 100 100
check "pair_verdict cold-rust-rest no cache_write sum: not usable" 0 "not usable: no stage sums" pair_verdict "$V/rns.jsonl" cold-rust-rest
has "pair_verdict cold-rust-rest not usable pair counts: next pair 2 ab" "next: pair 2 ORDER=ab"
row "$V/rnj.jsonl" 1 ba slicecache 120 117 true ', "jobs": 0, "profile": {"stages": {"all": {"key": {"sum_s": 20}, "cache_write": {"sum_s": 20}}}}'
row "$V/rnj.jsonl" 1 ba reference 100 100
check "pair_verdict cold-rust-rest jobs 0: not usable" 0 "not usable: no jobs" pair_verdict "$V/rnj.jsonl" cold-rust-rest
# The real numbers of round 1 (slicefs-15b.jsonl) as if they were a cold-rust-rest pair.
R15B="$HERE/../../docs/measurements/profile/slicefs-15b.jsonl"
sed 's/"pair_mode": "cold-rust"/"pair_mode": "cold-rust-rest"/' "$R15B" >"$V/r15b.jsonl"
check "pair_verdict cold-rust-rest on the rows of round 1: G wall rest +8.1%" 0 "G wall rest +8.1% (cannot tell)" \
  pair_verdict "$V/r15b.jsonl" cold-rust-rest
has "pair_verdict cold-rust-rest on the rows of round 1: next pair 2 ab" "next: pair 2 ORDER=ab"
check "pair_verdict cold-rust-rest skips the rows of mode cold-rust" 0 "next: pair 1 ORDER=ba" pair_verdict "$R15B" cold-rust-rest
# The old mode is not changed: the cold-rust verdict of slicefs-15b.jsonl is the text block in
# profile.md under "RUST-02 after the jobserver fix".
awk '/^### RUST-02 after the jobserver fix$/{f=1} f && /^```text$/{g=1; next} g && /^```$/{exit} g' \
  "$HERE/../../docs/measurements/profile.md" >"$V/r15b-doc.txt"
pair_verdict "$R15B" cold-rust >"$V/r15b-now.txt" 2>&1
check "pair_verdict cold-rust on slicefs-15b.jsonl: the text of profile.md" 0 - cmp "$V/r15b-doc.txt" "$V/r15b-now.txt"
check "pair_verdict other mode" 2 "usage" pair_verdict "$V/p11.jsonl" cold-other
printf 'not json\n' >"$V/bad.jsonl"
check "pair_verdict line not JSON" 1 "line 1" pair_verdict "$V/bad.jsonl" cold-abseil

# --- pair_verdict warm-abseil: the DIR-08 rule (plan 16-03) ---
# wpair FILE N ORDER SCPU [SEXTRA] [REXTRA]: one warm-abseil pair. The stock row has cpu 100 and
# wall 100, the slicecache row cpu SCPU and wall 102. Both rows have full hits; the slicecache row
# has direct mode true and 400 direct hits (the fill has 400 direct entries). SEXTRA and REXTRA
# are JSON text at the end of the rows (a key there replaces the key before it).
wpair() {
  row "$1" "$2" "$3" slicecache "$4" 102 true \
    ", \"pair_mode\": \"warm-abseil\", \"full_hits\": true, \"direct_setting\": \"true\", \"verify_direct\": false, \"slicecache\": {\"direct_hits\": 400}${5:-}"
  row "$1" "$2" "$3" reference 100 100 true ", \"pair_mode\": \"warm-abseil\", \"full_hits\": true${6:-}"
}
# wv FILE [FILL]: pair_verdict FILE warm-abseil with PAIR_FILL_ROWS=FILL (default the fill of 400
# direct entries), in a subshell, so that the variable does not stay in the test shell.
printf '{"driver_step": "cold", "slicecache": {"direct_puts": 400}}\n' >"$V/wfill.jsonl"
wv() { (PAIR_FILL_ROWS="${2:-$V/wfill.jsonl}" && export PAIR_FILL_ROWS && pair_verdict "$1" warm-abseil); }
check "pair_verdict warm-abseil no rows file: pair 1 ab" 0 "next: pair 1 ORDER=ab" wv "$V/none.jsonl"
has "pair_verdict warm-abseil no rows file: no pair yet" "verdict: no pair yet"
wpair "$V/w1.jsonl" 1 ab 104.9
check "pair_verdict warm-abseil +4.90%: G cpu" 0 "G cpu +4.90%" wv "$V/w1.jsonl"
has "pair_verdict warm-abseil +4.90%: the pair line" \
  "pair 1 ORDER=ab: G cpu +4.90%, G wall +2.00% (not rated); direct hits 400, direct misses 0 (no entry 0, changed 0, fault 0, not allowed 0)"
has "pair_verdict warm-abseil +4.90%: combined one value" "combined (1 usable, one): G cpu +4.90%"
has "pair_verdict warm-abseil +4.90%: met" "verdict: DIR-08 met"
has "pair_verdict warm-abseil +4.90%: next stop" "next: stop"
for e in "105:verdict: DIR-08 met:next: stop" "105.01:verdict: cannot tell yet:next: pair 2 ORDER=ba" \
  "114.99:verdict: cannot tell yet:next: pair 2 ORDER=ba" "115:verdict: DIR-08 not met:next: stop" \
  "80:verdict: DIR-08 met:next: stop"; do
  s=${e%%:*}
  rest=${e#*:}
  f="$V/wedge-$s.jsonl"
  wpair "$f" 1 ab "$s"
  check "pair_verdict warm-abseil one pair at $s against 100: ${rest%%:next*}" 0 "${rest%%:next*}" wv "$f"
  has "pair_verdict warm-abseil one pair at $s against 100: next" "next:${rest#*:next:}"
done
wv "$V/wedge-80.jsonl" >"$OUT" 2>&1
has "pair_verdict warm-abseil -20.00% is met (one-sided)" "G cpu -20.00%"
wpair "$V/w3a.jsonl" 1 ab 112
wpair "$V/w3a.jsonl" 2 ba 108
wpair "$V/w3a.jsonl" 3 ab 109
check "pair_verdict warm-abseil three pairs: median" 0 "combined (3 usable, median)" wv "$V/w3a.jsonl"
has "pair_verdict warm-abseil three pairs: median G cpu" "G cpu +9.00%"
has "pair_verdict warm-abseil three pairs at +9.00%: met" "verdict: DIR-08 met"
has "pair_verdict warm-abseil three pairs: next stop" "next: stop"
wpair "$V/w3b.jsonl" 1 ab 106
wpair "$V/w3b.jsonl" 2 ba 110
wpair "$V/w3b.jsonl" 3 ab 111
check "pair_verdict warm-abseil three pairs at +10.00%: met" 0 "verdict: DIR-08 met" wv "$V/w3b.jsonl"
wpair "$V/w3c.jsonl" 1 ab 106
wpair "$V/w3c.jsonl" 2 ba 110.01
wpair "$V/w3c.jsonl" 3 ab 111
check "pair_verdict warm-abseil three pairs at +10.01%: not met" 0 "verdict: DIR-08 not met" wv "$V/w3c.jsonl"
has "pair_verdict warm-abseil three pairs not met: next stop" "next: stop"
wpair "$V/w2.jsonl" 1 ab 107
wpair "$V/w2.jsonl" 2 ba 109
check "pair_verdict warm-abseil two pairs: mean" 0 "combined (2 usable, mean)" wv "$V/w2.jsonl"
has "pair_verdict warm-abseil two pairs: mean G cpu" "G cpu +8.00%"
has "pair_verdict warm-abseil two pairs: cannot tell yet" "verdict: cannot tell yet"
has "pair_verdict warm-abseil two pairs: next pair 3 ab" "next: pair 3 ORDER=ab"
wpair "$V/wnf.jsonl" 1 ab 100 "" ', "full_hits": false'
check "pair_verdict warm-abseil stock row without full hits: not usable" 0 "not usable: not full hits" wv "$V/wnf.jsonl"
has "pair_verdict warm-abseil not usable pair counts: next pair 2 ba" "next: pair 2 ORDER=ba"
has "pair_verdict warm-abseil not usable pair: combined" "combined: no usable pair"
wpair "$V/wvr.jsonl" 1 ab 100 ', "verify_direct": true'
check "pair_verdict warm-abseil verify row: not usable" 0 "not usable: verify row" wv "$V/wvr.jsonl"
wpair "$V/wdf.jsonl" 1 ab 100 ', "direct_setting": "false"'
check "pair_verdict warm-abseil direct mode off: not usable" 0 "not usable: direct mode off" wv "$V/wdf.jsonl"
wpair "$V/w359.jsonl" 1 ab 100 ', "slicecache": {"direct_hits": 359}'
check "pair_verdict warm-abseil 359 direct hits of 400: not usable" 0 \
  "not usable: direct hits below 90% of the fill entries (359 of 400)" wv "$V/w359.jsonl"
wpair "$V/w360.jsonl" 1 ab 100 ', "slicecache": {"direct_hits": 360, "direct_misses_no_entry": 39}'
check "pair_verdict warm-abseil 360 hits and 39 misses with no entry: met" 0 "verdict: DIR-08 met" wv "$V/w360.jsonl"
has "pair_verdict warm-abseil 360 hits: the direct counts" \
  "direct hits 360, direct misses 39 (no entry 39, changed 0, fault 0, not allowed 0)"
wpair "$V/wch.jsonl" 1 ab 100 ', "slicecache": {"direct_hits": 400, "direct_misses_changed": 1}'
check "pair_verdict warm-abseil a changed miss: not usable" 0 "not usable: changed or fault misses" wv "$V/wch.jsonl"
wpair "$V/wfa.jsonl" 1 ab 100 ', "slicecache": {"direct_hits": 400, "direct_misses_fault": 2, "direct_misses_not_allowed": 3}'
check "pair_verdict warm-abseil a fault miss: not usable" 0 "not usable: changed or fault misses" wv "$V/wfa.jsonl"
has "pair_verdict warm-abseil a fault miss: the counts per kind" \
  "direct misses 5 (no entry 0, changed 0, fault 2, not allowed 3)"
wpair "$V/wno.jsonl" 1 ab 100 ', "slicecache": null'
check "pair_verdict warm-abseil no slicecache object: n/a" 0 "direct hits n/a" wv "$V/wno.jsonl"
has "pair_verdict warm-abseil no slicecache object: below 90%" "not usable: direct hits below 90% of the fill entries (0 of 400)"
wpair "$V/wfirst.jsonl" 1 ab 100 ', "full_hits": false, "verify_direct": true'
check "pair_verdict warm-abseil prints the first reason only" 0 "not usable: not full hits" wv "$V/wfirst.jsonl"
cp "$OUT" "$V/wfirst.out"
check "pair_verdict warm-abseil first reason only: no second reason" 1 - grep -q "verify row" "$V/wfirst.out"
row "$V/winc.jsonl" 1 ab slicecache 100 100 true ', "pair_mode": "warm-abseil", "full_hits": true'
check "pair_verdict warm-abseil one arm only: not usable" 0 "not usable: incomplete" wv "$V/winc.jsonl"
wpair "$V/winv.jsonl" 1 ab 100 ', "valid": false'
check "pair_verdict warm-abseil row not valid: not usable" 0 "not usable: row not valid" wv "$V/winv.jsonl"
wpair "$V/w3n.jsonl" 1 ab 100 ', "verify_direct": true'
wpair "$V/w3n.jsonl" 2 ba 100 "" ', "full_hits": false'
wpair "$V/w3n.jsonl" 3 ab 100 ', "direct_setting": "false"'
check "pair_verdict warm-abseil three pairs, none usable" 0 "verdict: no usable pair" wv "$V/w3n.jsonl"
has "pair_verdict warm-abseil three pairs, none usable: next stop" "next: stop"
wpair "$V/w3o.jsonl" 1 ab 120
wpair "$V/w3o.jsonl" 2 ba 100 ', "verify_direct": true'
wpair "$V/w3o.jsonl" 3 ab 100 ', "verify_direct": true'
check "pair_verdict warm-abseil three counted, one usable at +20.00%: not met" 0 "verdict: DIR-08 not met" wv "$V/w3o.jsonl"
has "pair_verdict warm-abseil three counted, one usable: one value" "combined (1 usable, one): G cpu +20.00%"
cp "$V/p11.jsonl" "$V/wmix.jsonl"
sed -i.bak 's/"pair_n": 1,/"pair_n": 1, "pair_mode": "cold-abseil",/' "$V/wmix.jsonl"
check "pair_verdict warm-abseil skips the rows of mode cold-abseil" 0 "next: pair 1 ORDER=ab" wv "$V/wmix.jsonl"
cat "$V/w1.jsonl" >>"$V/wmix.jsonl"
check "pair_verdict cold-abseil skips the rows of mode warm-abseil" 0 "next: pair 2 ORDER=ba" pair_verdict "$V/wmix.jsonl" cold-abseil
check "pair_verdict warm-abseil without PAIR_FILL_ROWS" 1 "PAIR_FILL_ROWS" \
  env -u PAIR_FILL_ROWS "$BASH" -c '. "$1"; pair_verdict "$2" warm-abseil' _ "$HERE/lib.sh" "$V/w1.jsonl"
cp "$OUT" "$V/wnofill.out"
check "pair_verdict warm-abseil without PAIR_FILL_ROWS: no next line" 1 - grep -q '^next:' "$V/wnofill.out"
printf '{"driver_step": "warm", "slicecache": {"direct_puts": 400}}\n' >"$V/wfill-none.jsonl"
check "pair_verdict warm-abseil with no fill row" 1 "no fill row" wv "$V/w1.jsonl" "$V/wfill-none.jsonl"
cp "$OUT" "$V/wnofill.out"
check "pair_verdict warm-abseil with no fill row: no next line" 1 - grep -q '^next:' "$V/wnofill.out"
printf '{"driver_step": "cold", "slicecache": {"direct_puts": 0}}\n' >"$V/wfill-0.jsonl"
check "pair_verdict warm-abseil with a fill of 0 direct entries" 1 "direct_puts" wv "$V/w1.jsonl" "$V/wfill-0.jsonl"
check "pair_verdict warm-abseil with a missing fill file" 1 "no fill row" wv "$V/w1.jsonl" "$V/wfill-missing.jsonl"
check "pair_verdict usage names warm-abseil" 2 "warm-abseil" pair_verdict "$V/p11.jsonl" warm-other

# --- verify_verdict: the verify rule of D9 (plan 16-03) ---
# vfill FILE PUTS [PROJECT]: a fill row (driver_step cold) with PUTS direct entries, 2 dropped and
# a direct_not_allowed map. vrow FILE STEP SLICECACHE [PROJECT] [VERIFY_DIRECT]: a verify row.
VV="$T/vv"
mkdir -p "$VV"
vfill() {
  printf '{"driver_step": "cold", "project": "%s", "slicecache": {"direct_puts": %s, "direct_dropped": 2, "direct_not_allowed": {"pch": 3}}}\n' \
    "${3:-sqlite}" "$2" >>"$1"
}
vrow() {
  printf '{"driver_step": "%s", "project": "%s", "verify_direct": %s, "slicecache": %s}\n' "$2" "${4:-sqlite}" "${5:-true}" "$3" >>"$1"
}
vfill "$VV/f100.jsonl" 100
vrow "$VV/v95.jsonl" verify-warm '{"verify_checks": 95, "verify_mismatches": 0, "direct_hits": 95, "direct_misses_no_entry": 5}'
vrow "$VV/v95.jsonl" verify-folder '{"verify_checks": 90, "verify_mismatches": 0, "direct_hits": 90}'
check "verify_verdict 95 checks of 100 entries: coverage" 0 "coverage: 95 of 100 direct entries checked (95.0%)" \
  verify_verdict "$VV/f100.jsonl" "$VV/v95.jsonl" sqlite
has "verify_verdict 95 of 100: pass" "verify: pass"
has "verify_verdict the fill line" 'fill: direct_puts 100, direct_dropped 2, direct_not_allowed {"pch": 3}'
has "verify_verdict the verify-warm line" \
  "verify-warm: checks 95, mismatches 0, failed 0, remove failed 0, direct hits 95, direct misses no entry 5, changed 0, fault 0"
has "verify_verdict the verify-folder line" \
  "verify-folder: checks 90, mismatches 0, failed 0, remove failed 0, direct hits 90, direct misses no entry 0, changed 0, fault 0"
tail -n 1 "$OUT" >"$VV/last"
check "verify_verdict the last line is the verdict" 0 - grep -qx "verify: pass" "$VV/last"
check "verify_verdict 95 of 100: no explain line" 1 - grep -q "^explain:" "$VV/last"
vrow "$VV/v89.jsonl" verify-warm '{"verify_checks": 89, "verify_mismatches": 0}'
vrow "$VV/v89.jsonl" verify-folder '{"verify_mismatches": 0}'
check "verify_verdict 89 checks of 100: not covered" 0 "verify: not covered" verify_verdict "$VV/f100.jsonl" "$VV/v89.jsonl" sqlite
vrow "$VV/v90.jsonl" verify-warm '{"verify_checks": 90, "verify_mismatches": 0}'
vrow "$VV/v90.jsonl" verify-folder '{"verify_mismatches": 0}'
check "verify_verdict 90 checks of 100: pass" 0 "verify: pass" verify_verdict "$VV/f100.jsonl" "$VV/v90.jsonl" sqlite
vrow "$VV/vmm.jsonl" verify-warm '{"verify_checks": 95, "verify_mismatches": 0}'
vrow "$VV/vmm.jsonl" verify-folder '{"verify_mismatches": 1}'
check "verify_verdict a mismatch in the folder row" 0 "verify: mismatch" verify_verdict "$VV/f100.jsonl" "$VV/vmm.jsonl" sqlite
vrow "$VV/vmm2.jsonl" verify-warm '{"verify_checks": 10, "verify_mismatches": 1}'
vrow "$VV/vmm2.jsonl" verify-folder '{"verify_mismatches": 0}'
check "verify_verdict a mismatch with low coverage is a mismatch" 0 "verify: mismatch" verify_verdict "$VV/f100.jsonl" "$VV/vmm2.jsonl" sqlite
vfill "$VV/f0.jsonl" 0
check "verify_verdict a fill of 0 direct entries: no fill" 0 "verify: no fill" verify_verdict "$VV/f0.jsonl" "$VV/v95.jsonl" sqlite
: >"$VV/empty.jsonl"
check "verify_verdict no fill row: no fill" 0 "verify: no fill" verify_verdict "$VV/empty.jsonl" "$VV/v95.jsonl" sqlite
has "verify_verdict no fill row: the fill line" "fill: no row"
check "verify_verdict a missing fill file: no fill" 0 "verify: no fill" verify_verdict "$VV/none.jsonl" "$VV/v95.jsonl" sqlite
vrow "$VV/vfo.jsonl" verify-folder '{"verify_mismatches": 0}'
check "verify_verdict no verify-warm row: no verify row" 0 "verify: no verify row" verify_verdict "$VV/f100.jsonl" "$VV/vfo.jsonl" sqlite
has "verify_verdict no verify-warm row: its line" "verify-warm: no row"
vrow "$VV/vwo.jsonl" verify-warm '{"verify_checks": 95, "verify_mismatches": 0}'
check "verify_verdict no verify-folder row: no verify row" 0 "verify: no verify row" verify_verdict "$VV/f100.jsonl" "$VV/vwo.jsonl" sqlite
has "verify_verdict no verify-folder row: its line" "verify-folder: no row"
vrow "$VV/vex.jsonl" verify-warm '{"verify_checks": 95, "verify_mismatches": 0, "verify_failed": 2}'
vrow "$VV/vex.jsonl" verify-folder '{"verify_mismatches": 0, "direct_remove_failed": 1}'
check "verify_verdict failed checks and remove faults: the explain line" 0 \
  "explain: verify_failed 2, direct_remove_failed 1 (read the warning lines in the server log)" \
  verify_verdict "$VV/f100.jsonl" "$VV/vex.jsonl" sqlite
has "verify_verdict the explain line does not change the verdict" "verify: pass"
cp "$VV/v95.jsonl" "$VV/vproj.jsonl"
vrow "$VV/vproj.jsonl" verify-warm '{"verify_checks": 1, "verify_mismatches": 7}' abseil
vrow "$VV/vproj.jsonl" verify-folder '{"verify_mismatches": 7}' abseil
cp "$VV/f100.jsonl" "$VV/fproj.jsonl"
vfill "$VV/fproj.jsonl" 0 abseil
check "verify_verdict uses only the rows of PROJECT" 0 "verify: pass" verify_verdict "$VV/fproj.jsonl" "$VV/vproj.jsonl" sqlite
check "verify_verdict the rows of the other project" 0 "verify: no fill" verify_verdict "$VV/fproj.jsonl" "$VV/vproj.jsonl" abseil
vrow "$VV/vnv.jsonl" verify-warm '{"verify_checks": 95, "verify_mismatches": 0}' sqlite false
vrow "$VV/vnv.jsonl" verify-folder '{"verify_mismatches": 0}'
check "verify_verdict a row with verify_direct false is not a verify row" 0 "verify: no verify row" \
  verify_verdict "$VV/f100.jsonl" "$VV/vnv.jsonl" sqlite
cp "$VV/v95.jsonl" "$VV/vbad.jsonl"
printf 'not json\n' >>"$VV/vbad.jsonl"
check "verify_verdict a line that is not JSON" 1 "line 3" verify_verdict "$VV/f100.jsonl" "$VV/vbad.jsonl" sqlite
check "verify_verdict needs three arguments" 2 "usage" verify_verdict "$VV/f100.jsonl" "$VV/v95.jsonl"

# --- profile.sh cold-abseil and cold-rust dry runs; the pair marker ---
check "profile.sh cold-abseil dry run without SCCACHE_REF_BIN" 1 "SCCACHE_REF_BIN" \
  env -u SCCACHE_REF_BIN PROFILE_DRY_RUN=1 ABSEIL_COMMIT=c0 PROFILE_ROOT="$PR/root3" PROFILE_DOCS="$PR/docs3" \
  "$BASH" "$HERE/profile.sh" cold-abseil
printf '#!/bin/sh\necho "sccache 0.21.0"\n' >"$T/stock-sccache"
chmod +x "$T/stock-sccache"
check "profile.sh cold-abseil dry run: pair 1 ab" 0 "pair 1 ORDER=ab" \
  env PROFILE_DRY_RUN=1 SCCACHE_REF_BIN="$T/stock-sccache" ABSEIL_COMMIT=c0 PROFILE_ROOT="$PR/root3" \
  PROFILE_DOCS="$PR/docs3" "$BASH" "$HERE/profile.sh" cold-abseil
has "profile.sh cold-abseil dry run: run order" "cold then sccache-ref-cold"
has "profile.sh cold-abseil dry run: rows file" "abseil-15.jsonl"
check "profile.sh cold-rust dry run: pair 1 ba" 0 "pair 1 ORDER=ba" \
  env PROFILE_DRY_RUN=1 PROFILE_ROOT="$PR/root4" PROFILE_DOCS="$PR/docs4" "$BASH" "$HERE/profile.sh" cold-rust
has "profile.sh cold-rust dry run: run order" "nocache then cold"
has "profile.sh cold-rust dry run: rows file" "slicefs-15.jsonl"
mkdir -p "$PR/docs5"
cp "$V/p11.jsonl" "$PR/docs5/slicefs-15.jsonl"
check "profile.sh cold-rust dry run after one pair: refuses" 1 "the stop rule says stop" \
  env PROFILE_DRY_RUN=1 PROFILE_ROOT="$PR/root5" PROFILE_DOCS="$PR/docs5" "$BASH" "$HERE/profile.sh" cold-rust
mkdir -p "$PR/root6/cold-ccache"
: >"$PR/root6/cold-ccache/pair1.started"
check "profile.sh cold-ccache pair 1 marker: refuses" 1 "ran already" \
  env PROFILE_DRY_RUN=1 PROFILE_ROOT="$PR/root6" PROFILE_DOCS="$PR/docs6" "$BASH" "$HERE/profile.sh" cold-ccache
check "profile.sh dry run of a mode with no pair refuses" 1 "PROFILE_DRY_RUN=1 works only in the pair modes" \
  env PROFILE_DRY_RUN=1 PROFILE_ROOT="$PR/root7" PROFILE_DOCS="$PR/docs7" "$BASH" "$HERE/profile.sh" tiny-smoke
hasnt "profile.sh refused dry run makes no work folder" "$PR/root7"

# --- profile.sh cold-rust: the rows file COLD_RUST_ROWS (plan 15-09) ---
mkdir -p "$PR/docs10"
cp "$V/p11.jsonl" "$PR/docs10/slicefs-15.jsonl"
check "profile.sh cold-rust COLD_RUST_ROWS=slicefs-15b.jsonl beside a finished pair: pair 1 ba" 0 "pair 1 ORDER=ba" \
  env PROFILE_DRY_RUN=1 COLD_RUST_ROWS=slicefs-15b.jsonl PROFILE_ROOT="$PR/root10" PROFILE_DOCS="$PR/docs10" \
  "$BASH" "$HERE/profile.sh" cold-rust
has "profile.sh cold-rust COLD_RUST_ROWS: rows to the new file" "slicefs-15b.jsonl"
check "profile.sh cold-rust COLD_RUST_ROWS: slicefs-15.jsonl is not changed" 0 - cmp "$V/p11.jsonl" "$PR/docs10/slicefs-15.jsonl"
check "profile.sh cold-rust without COLD_RUST_ROWS: the default file, stop" 1 "the stop rule says stop" \
  env -u COLD_RUST_ROWS PROFILE_DRY_RUN=1 PROFILE_ROOT="$PR/root10" PROFILE_DOCS="$PR/docs10" \
  "$BASH" "$HERE/profile.sh" cold-rust
for e in "../x.jsonl" "a/b.jsonl" "x.txt" ".x.jsonl" "a b.jsonl"; do
  check "profile.sh cold-rust refuses COLD_RUST_ROWS='$e'" 1 "COLD_RUST_ROWS" \
    env PROFILE_DRY_RUN=1 COLD_RUST_ROWS="$e" PROFILE_ROOT="$PR/root11" PROFILE_DOCS="$PR/docs11" \
    "$BASH" "$HERE/profile.sh" cold-rust
done
hasnt "profile.sh cold-rust bad COLD_RUST_ROWS: no work folder" "$PR/root11"
mkdir -p "$PR/root12/cold-rust"
: >"$PR/root12/cold-rust/pair1.started"
check "profile.sh cold-rust COLD_RUST_ROWS with an old pair 1 marker: refuses" 1 "ran already" \
  env PROFILE_DRY_RUN=1 COLD_RUST_ROWS=slicefs-15b.jsonl PROFILE_ROOT="$PR/root12" PROFILE_DOCS="$PR/docs12" \
  "$BASH" "$HERE/profile.sh" cold-rust

# --- profile.sh cold-rust: COLD_RUST_STOP=rest gives the rule cold-rust-rest (plan 15-13) ---
check "profile.sh cold-rust COLD_RUST_STOP=rest dry run: pair 1 ba" 0 "pair 1 ORDER=ba" \
  env PROFILE_DRY_RUN=1 COLD_RUST_STOP=rest COLD_RUST_ROWS=slicefs-15c.jsonl PROFILE_ROOT="$PR/root20" \
  PROFILE_DOCS="$PR/docs20" "$BASH" "$HERE/profile.sh" cold-rust
has "profile.sh cold-rust COLD_RUST_STOP=rest dry run: rows file" "slicefs-15c.jsonl"
has "profile.sh cold-rust COLD_RUST_STOP=rest dry run: no pair yet" "verdict: no pair yet"
hasnt "profile.sh cold-rust COLD_RUST_STOP=rest dry run: no work folder" "$PR/root20"
mkdir -p "$PR/docs21"
cp "$V/r7.jsonl" "$PR/docs21/slicefs-15c.jsonl"
check "profile.sh cold-rust COLD_RUST_STOP=rest after a pair of +7%: pair 2 ab" 0 "pair 2 ORDER=ab" \
  env PROFILE_DRY_RUN=1 COLD_RUST_STOP=rest COLD_RUST_ROWS=slicefs-15c.jsonl PROFILE_ROOT="$PR/root21" \
  PROFILE_DOCS="$PR/docs21" "$BASH" "$HERE/profile.sh" cold-rust
has "profile.sh cold-rust COLD_RUST_STOP=rest pair 2: run order" "cold then nocache"
check "profile.sh cold-rust without COLD_RUST_STOP after the same pair: stop" 1 "the stop rule says stop" \
  env -u COLD_RUST_STOP PROFILE_DRY_RUN=1 COLD_RUST_ROWS=slicefs-15c.jsonl PROFILE_ROOT="$PR/root21" \
  PROFILE_DOCS="$PR/docs21" "$BASH" "$HERE/profile.sh" cold-rust
for e in yes REST 1; do
  check "profile.sh cold-rust refuses COLD_RUST_STOP='$e'" 1 "COLD_RUST_STOP must be empty or rest: '$e'" \
    env PROFILE_DRY_RUN=1 COLD_RUST_STOP="$e" COLD_RUST_ROWS=slicefs-15c.jsonl PROFILE_ROOT="$PR/root22" \
    PROFILE_DOCS="$PR/docs22" "$BASH" "$HERE/profile.sh" cold-rust
done
hasnt "profile.sh cold-rust bad COLD_RUST_STOP: no work folder" "$PR/root22"

# --- profile_needs_stats, helper_facts, cputime_s (plan 15-03) ---
# line NAME TEXT: one more case that the last output has the line TEXT (whole line).
line() {
  N=$((N + 1))
  if grep -qxF -- "$2" "$OUT"; then echo "ok $N - $1"; else
    echo "not ok $N - $1 (output has no line '$2')"; sed 's/^/#   /' "$OUT"; FAILED=1; fi
}
check "profile_needs_stats cache" 0 "-" profile_needs_stats cache
check "profile_needs_stats ccache-helper" 0 "-" profile_needs_stats ccache-helper
check "profile_needs_stats ccache" 1 "-" profile_needs_stats ccache
check "profile_needs_stats sccache" 1 "-" profile_needs_stats sccache
check "profile_needs_stats nocache" 1 "-" profile_needs_stats nocache
H="$T/helper"
mkdir "$H"
printf '%s\n' "990 pid 7: start: endpoint /old, store /old" \
  "1000 pid 4242: start: endpoint /x, store /y" \
  "1001 pid 4242: the store owner did not answer in 8 s" \
  "1002 pid 4242: exit: idle" >"$H/one.log"
check "helper_facts one helper since the start" 0 "pid=4242" helper_facts "$H/one.log" 1000
line "helper_facts one helper: starts" "starts=1"
line "helper_facts one helper: exits" "exits=1"
line "helper_facts one helper: faults" "faults=1"
line "helper_facts one helper: fault text" "fault: the store owner did not answer in 8 s"
printf '%s\n' "1000 pid 10: start: endpoint /x, store /y" "1003 pid 11: start: endpoint /x, store /y" >"$H/two.log"
check "helper_facts two starts: the last pid" 0 "pid=11" helper_facts "$H/two.log" 1000
line "helper_facts two starts: starts" "starts=2"
check "helper_facts missing log" 0 "starts=0" helper_facts "$H/none.log" 1000
line "helper_facts missing log: empty pid" "pid="
line "helper_facts missing log: exits" "exits=0"
line "helper_facts missing log: faults" "faults=0"
: >"$H/many.log"
for i in 1 2 3 4 5 6 7; do printf '100%s pid 5: fault number %s\n' "$i" "$i" >>"$H/many.log"; done
check "helper_facts seven faults: full count" 0 "faults=7" helper_facts "$H/many.log" 1000
N=$((N + 1))
if [ "$(grep -c '^fault: ' "$OUT")" = 5 ] && grep -qxF "fault: fault number 5" "$OUT" &&
  ! grep -qF "fault number 6" "$OUT"; then
  echo "ok $N - helper_facts seven faults: only the first 5 texts"
else
  echo "not ok $N - helper_facts seven faults: only the first 5 texts"; sed 's/^/#   /' "$OUT"; FAILED=1
fi
check "cputime_s minutes" 0 "1.5" cputime_s 0:01.50
line "cputime_s minutes: exact" "1.5"
check "cputime_s hours" 0 "3723.25" cputime_s 1:02:03.25
line "cputime_s hours: exact" "3723.25"
check "cputime_s days" 0 "90061" cputime_s 1-01:01:01.00
check "cputime_s empty" 1 "-" cputime_s ""
check "cputime_s bad text" 1 "-" cputime_s abc

# --- profile.sh pair_run with stub arms (no build, no real gate) ---
# A copy of profile.sh in a stub tree: its lib.sh sources the real lib.sh and replaces
# measure_gate (it refuses more than STUB_GATE_MAX minutes and logs each call), and its
# cmake-front.sh is a stub arm. The stub arm appends a row for its step unless STUB_NOROW names
# the step, writes gate-overrun.txt when STUB_OVERRUN names it, and exits 1 when STUB_FAIL names it.
# It also logs its step and the knobs of its environment to STUB_LOG/arm-env (plan 16-01). Its row
# has "full_hits": true and a "slicecache" object (the JSON text of STUB_SLICECACHE); a step that
# STUB_INVALID names gets "valid": false; STUB_EXTRA is JSON text added at the end of each row.
# The row has "project" when PROJECT is set and "verify_direct": true when VERIFY=true (plan 16-03),
# as the rows of cmake-front.sh.
ST="$T/stub"
SL="$T/stub-log"
mkdir -p "$ST/scripts/measure" "$SL"
cp "$HERE/profile.sh" "$ST/scripts/measure/"
cat >"$ST/scripts/measure/lib.sh" <<EOF
. '$HERE/lib.sh'
measure_gate() {
  echo "\$1" >>"\${STUB_LOG:?}/gate-calls"
  if [ "\$1" -gt "\${STUB_GATE_MAX:-1000}" ]; then echo "gate refused: stub, \$1 minutes"; return 1; fi
  echo "gate: stub, \$1 minutes"
}
EOF
cat >"$ST/scripts/measure/cmake-front.sh" <<'EOF'
step=$1
mkdir -p "${WORK:?}"
echo "$step" >>"${STUB_LOG:?}/arm-calls"
echo "$step $WORK" >>"${STUB_LOG:?}/arm-work"
echo "$step DIRECT=${DIRECT-unset} VERIFY=${VERIFY-unset} STORE_LIMIT=${STORE_LIMIT-unset} REF_DEFAULT=${REF_DEFAULT-unset} WARM_RUNS=${WARM_RUNS-unset} PROFILE=${PROFILE-unset} PROJECT=${PROJECT-unset} C2R_TESTS=${C2R_TESTS-unset} NO_TESTS=${NO_TESTS-unset} PLAIN_SCCACHE=${PLAIN_SCCACHE:+set}" >>"${STUB_LOG:?}/arm-env"
valid=true reasons=""
case " ${STUB_INVALID:-} " in *" $step "*) valid=false reasons='"stub: not valid"' ;; esac
sc=${STUB_SLICECACHE:-}
[ -n "$sc" ] || sc='{"direct_puts": 1, "direct_hits": 1}'
more=""
[ -z "${PROJECT:-}" ] || more="$more, \"project\": \"$PROJECT\""
[ "${VERIFY:-}" != true ] || more="$more, \"verify_direct\": true"
case " ${STUB_NOROW:-} " in
  *" $step "*) ;;
  *) printf '{"step": "%s", "cpu": 100, "wall": 100, "valid": %s, "invalid_reasons": [%s], "load_mean": 1.0, "full_hits": true, "slicecache": %s%s%s}\n' \
    "$step" "$valid" "$reasons" "$sc" "$more" "${STUB_EXTRA:-}" >>"${WORK:?}/runs.jsonl" ;;
esac
case " ${STUB_OVERRUN:-} " in *" $step "*) echo "gate overrun: stub" >"${WORK:?}/gate-overrun.txt" ;; esac
case " ${STUB_FAIL:-} " in *" $step "*) exit 1 ;; esac
exit 0
EOF
# The stub of rust-matrix.sh is the same stub arm (cold-rust, edit-rust and pair-smoke use it).
cp "$ST/scripts/measure/cmake-front.sh" "$ST/scripts/measure/rust-matrix.sh"
# stub NAME: the root, docs and log folder of one stub case.
stub() {
  SR="$T/sroot-$1"
  SD="$T/sdocs-$1"
  SG="$SL/$1"
  mkdir -p "$SG"
}
# field FILE LINE EXPR: prints the Python expression EXPR on row r (line LINE of FILE).
field() {
  python3 -I -c 'import json, sys; r = [json.loads(l) for l in open(sys.argv[1])][int(sys.argv[2]) - 1]; print(eval(sys.argv[3]))' "$@"
}
SP="$ST/scripts/measure/profile.sh"

# A run that is not a dry run refuses a bad COLD_RUST_ROWS before its work folder; the stub gate
# refuses all minutes, so even a missing check cannot start an arm.
stub badrows
check "profile.sh cold-rust refuses a bad COLD_RUST_ROWS also in a real run" 1 "COLD_RUST_ROWS" \
  env STUB_LOG="$SG" STUB_GATE_MAX=0 COLD_RUST_ROWS=../x.jsonl PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" "$BASH" "$SP" cold-rust
hasnt "profile.sh cold-rust bad COLD_RUST_ROWS in a real run: no work folder" "$SR"
hasnt "profile.sh cold-rust bad COLD_RUST_ROWS in a real run: no gate call" "$SG/gate-calls"

stub gate
check "pair_run: the gate refuses the pair (20 + 20 minutes) before the first arm" 1 "refused step pair 1" \
  env STUB_LOG="$SG" STUB_GATE_MAX=30 EXPECT_SQLITE=20 PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" "$BASH" "$SP" cold-ccache
hasnt "pair_run: a pair gate refusal writes no marker" "$SR/cold-ccache/pair1.started"
hasnt "pair_run: a pair gate refusal runs no arm" "$SG/arm-calls"
hasnt "pair_run: a pair gate refusal writes no rows" "$SD/sqlite-ccache-15.jsonl"
cp "$SG/gate-calls" "$OUT"
line "pair_run: the gate got the minutes of the pair" "40"

stub ok
check "pair_run: a complete pair" 0 "verdict: the gap was noise" \
  env STUB_LOG="$SG" PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" "$BASH" "$SP" cold-ccache
cp "$SG/gate-calls" "$OUT"
line "pair_run: the pair gate, then one gate per arm" "10"
check "pair_run: pair_copy adds the pair fields" 0 "1 slicecache ab cold-ccache" \
  field "$SD/sqlite-ccache-15.jsonl" 1 '"%s %s %s %s" % (r["pair_n"], r["pair_arm"], r["pair_order"], r["pair_mode"])'
check "pair_run: the reference row is second" 0 "1 reference" \
  field "$SD/sqlite-ccache-15.jsonl" 2 '"%s %s" % (r["pair_n"], r["pair_arm"])'

# WR-01: a failed or overrun arm still leaves a pair that counts toward the 3.
stub f1
check "pair_run: first arm fails with no row: stops" 1 "the first arm (ccache-cold) stopped (exit 1) and wrote no row" \
  env STUB_LOG="$SG" STUB_FAIL=ccache-cold STUB_NOROW=ccache-cold PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" "$BASH" "$SP" cold-ccache
has "pair_run: first arm fails: the pair counts, next pair 2" "next: pair 2 ORDER=ba"
check "pair_run: first arm fails: the second arm does not run" 1 "-" grep -v '^ccache-cold$' "$SG/arm-calls"
check "pair_run: first arm fails: a placeholder row with the pair fields" 0 "1 slicecache False ['arm failed: no row (exit 1)', 'pair incomplete']" \
  field "$SD/sqlite-ccache-15.jsonl" 1 '"%s %s %s %s" % (r["pair_n"], r["pair_arm"], r["valid"], r["invalid_reasons"])'
check "pair_run: first arm fails: one row only" 0 "1" grep -c . "$SD/sqlite-ccache-15.jsonl"
stub o1
check "pair_run: first arm overrun: stops" 1 "the first arm (ccache-cold) stopped (exit 1) after it wrote its row" \
  env STUB_LOG="$SG" STUB_OVERRUN=ccache-cold PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" "$BASH" "$SP" cold-ccache
has "pair_run: first arm overrun: the pair counts, next pair 2" "next: pair 2 ORDER=ba"
check "pair_run: first arm overrun: its row copied as 'pair incomplete'" 0 "ccache-cold 1 False ['pair incomplete']" \
  field "$SD/sqlite-ccache-15.jsonl" 1 '"%s %s %s %s" % (r["step"], r["pair_n"], r["valid"], r["invalid_reasons"])'
check "pair_run: first arm overrun: the second arm does not run" 1 "-" grep -v '^ccache-cold$' "$SG/arm-calls"
stub o2
check "pair_run: second arm overrun: stops" 1 "the second arm (ccache-ref-cold) wrote its row but stopped (exit 1); the pair is complete" \
  env STUB_LOG="$SG" STUB_OVERRUN=ccache-ref-cold PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" "$BASH" "$SP" cold-ccache
has "pair_run: second arm overrun: the complete pair is used" "verdict: the gap was noise"
check "pair_run: second arm overrun: both rows valid" 0 "True True" \
  python3 -I -c 'import json, sys; print(*[json.loads(l)["valid"] for l in open(sys.argv[1])])' "$SD/sqlite-ccache-15.jsonl"
stub f2
check "pair_run: second arm fails with no row: stops" 1 "the second arm (ccache-ref-cold) stopped (exit 1) and wrote no row; the first arm copied with 'pair incomplete'" \
  env STUB_LOG="$SG" STUB_FAIL=ccache-ref-cold STUB_NOROW=ccache-ref-cold PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" "$BASH" "$SP" cold-ccache
has "pair_run: second arm fails: the pair counts, next pair 2" "next: pair 2 ORDER=ba"

# --- profile.sh edit-rust: the edit loop after the cold-rust pair (plan 15-09) ---
check "profile.sh edit-rust dry run with no pair marker: refuses" 1 "edit-rust runs after the cold-rust pair" \
  env PROFILE_DRY_RUN=1 COLD_RUST_ROWS=slicefs-15b.jsonl PROFILE_ROOT="$PR/root13" PROFILE_DOCS="$PR/docs13" \
  "$BASH" "$HERE/profile.sh" edit-rust
mkdir -p "$PR/root14/cold-rust" "$PR/docs14"
: >"$PR/root14/cold-rust/pair1.started"
sed -n 1p "$V/p11.jsonl" >"$PR/docs14/slicefs-15b.jsonl"
check "profile.sh edit-rust dry run with one row of the pair: refuses" 1 "edit-rust runs after the cold-rust pair" \
  env PROFILE_DRY_RUN=1 COLD_RUST_ROWS=slicefs-15b.jsonl PROFILE_ROOT="$PR/root14" PROFILE_DOCS="$PR/docs14" \
  "$BASH" "$HERE/profile.sh" edit-rust
check "profile.sh edit-rust refuses a bad COLD_RUST_ROWS" 1 "COLD_RUST_ROWS" \
  env PROFILE_DRY_RUN=1 COLD_RUST_ROWS=x/slicefs-15b.jsonl PROFILE_ROOT="$PR/root14" PROFILE_DOCS="$PR/docs14" \
  "$BASH" "$HERE/profile.sh" edit-rust
mkdir -p "$PR/root15/cold-rust" "$PR/docs15"
: >"$PR/root15/cold-rust/pair1.started"
cp "$V/p11.jsonl" "$PR/docs15/slicefs-15b.jsonl"
check "profile.sh edit-rust dry run after the pair: the two steps" 0 "edit then nocache-edit" \
  env PROFILE_DRY_RUN=1 COLD_RUST_ROWS=slicefs-15b.jsonl PROFILE_ROOT="$PR/root15" PROFILE_DOCS="$PR/docs15" \
  "$BASH" "$HERE/profile.sh" edit-rust
has "profile.sh edit-rust dry run: the rows file" "slicefs-15b-edit.jsonl"
hasnt "profile.sh edit-rust dry run writes no marker" "$PR/root15/edit-rust/edit-rust.started"
hasnt "profile.sh edit-rust dry run writes no rows" "$PR/docs15/slicefs-15b-edit.jsonl"

stub er
check "edit-rust stub: the cold-rust pair to slicefs-15b.jsonl" 0 "rows to" \
  env STUB_LOG="$SG" COLD_RUST_ROWS=slicefs-15b.jsonl PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" "$BASH" "$SP" cold-rust
check "edit-rust stub: the edit loop" 0 "rows to $SD/slicefs-15b-edit.jsonl" \
  env STUB_LOG="$SG" COLD_RUST_ROWS=slicefs-15b.jsonl PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" "$BASH" "$SP" edit-rust
check "edit-rust stub: the arm steps in order" 0 "nocache cold edit nocache-edit" paste -sd ' ' "$SG/arm-calls"
SRP="$(cd "$SR" && pwd -P)"
tail -n 2 "$SG/arm-work" >"$OUT"
line "edit-rust stub: edit in the work folder of the cold arm" "edit $SRP/cold-rust/rust"
line "edit-rust stub: nocache-edit in the work folder of the cold arm" "nocache-edit $SRP/cold-rust/rust"
tail -n 2 "$SG/gate-calls" | paste -sd ' ' - >"$OUT"
line "edit-rust stub: one gate per step (10 and 25 minutes)" "10 25"
check "edit-rust stub: the rows of both steps, in order" 0 "edit nocache-edit" \
  python3 -I -c 'import json, sys; print(*[json.loads(l)["step"] for l in open(sys.argv[1])])' "$SD/slicefs-15b-edit.jsonl"
check "edit-rust stub: the rows of the pair are not changed" 0 "2" grep -c . "$SD/slicefs-15b.jsonl"
check "edit-rust stub: a second run refuses" 1 "ran already" \
  env STUB_LOG="$SG" COLD_RUST_ROWS=slicefs-15b.jsonl PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" "$BASH" "$SP" edit-rust
stub ef
check "edit-rust stub, failed edit: the cold-rust pair" 0 "rows to" \
  env STUB_LOG="$SG" COLD_RUST_ROWS=slicefs-15b.jsonl PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" "$BASH" "$SP" cold-rust
check "edit-rust stub, failed edit: stops" 1 "an edit-loop step failed or was refused" \
  env STUB_LOG="$SG" STUB_FAIL=edit COLD_RUST_ROWS=slicefs-15b.jsonl PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" "$BASH" "$SP" edit-rust
check "edit-rust stub, failed edit: nocache-edit does not run" 0 "nocache cold edit" paste -sd ' ' "$SG/arm-calls"
check "edit-rust stub, failed edit: the row that exists is appended" 0 "edit" \
  python3 -I -c 'import json, sys; print(*[json.loads(l)["step"] for l in open(sys.argv[1])])' "$SD/slicefs-15b-edit.jsonl"
line "edit-rust stub, failed edit: only that row" "edit"

# --- round 2 of RUST-02 in the stub tree (plan 15-13): pair 1, the edit loop, pair 2, pair 3 ---
# The stub rows have no stage sums, so each pair is not usable and the rule goes on to pair 3.
stub round2
SRP="$(mkdir -p "$SR" && cd "$SR" && pwd -P)"
rpairs() { # FILE: "pair_n pair_order pair_mode" of each row
  python3 -I -c 'import json, sys; print(*["%s %s %s" % (r["pair_n"], r["pair_order"], r["pair_mode"]) for r in map(json.loads, open(sys.argv[1]))], sep="; ")' "$1"
}
check "round 2 stub: cold-rust call 1 runs pair 1, then names pair 2 ab" 0 "next: pair 2 ORDER=ab" \
  env STUB_LOG="$SG" COLD_RUST_STOP=rest COLD_RUST_ROWS=slicefs-15c.jsonl PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" "$BASH" "$SP" cold-rust
has "round 2 stub: pair 1 has no stage sums" "not usable: no stage sums"
check "round 2 stub: pair 1 is nocache then cold (ba)" 0 "nocache cold" paste -sd ' ' "$SG/arm-calls"
check "round 2 stub: the rows of pair 1" 0 "1 ba cold-rust-rest; 1 ba cold-rust-rest" rpairs "$SD/slicefs-15c.jsonl"
check "round 2 stub: edit-rust right after pair 1" 0 "rows to $SD/slicefs-15c-edit.jsonl" \
  env STUB_LOG="$SG" COLD_RUST_STOP=rest COLD_RUST_ROWS=slicefs-15c.jsonl PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" "$BASH" "$SP" edit-rust
tail -n 2 "$SG/arm-work" >"$OUT"
line "round 2 stub: edit in the work folder of pair 1" "edit $SRP/cold-rust/rust"
line "round 2 stub: nocache-edit in the work folder of pair 1" "nocache-edit $SRP/cold-rust/rust"
check "round 2 stub: the edit rows" 0 "edit nocache-edit" \
  python3 -I -c 'import json, sys; print(*[json.loads(l)["step"] for l in open(sys.argv[1])])' "$SD/slicefs-15c-edit.jsonl"
check "round 2 stub: cold-rust call 2 runs pair 2, then names pair 3 ba" 0 "next: pair 3 ORDER=ba" \
  env STUB_LOG="$SG" COLD_RUST_STOP=rest COLD_RUST_ROWS=slicefs-15c.jsonl PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" "$BASH" "$SP" cold-rust
check "round 2 stub: the rows of pair 1 and pair 2" 0 "1 ba cold-rust-rest; 1 ba cold-rust-rest; 2 ab cold-rust-rest; 2 ab cold-rust-rest" \
  rpairs "$SD/slicefs-15c.jsonl"
check "round 2 stub: edit-rust after pair 2 refuses (4 rows)" 1 "it has 4" \
  env STUB_LOG="$SG" COLD_RUST_STOP=rest COLD_RUST_ROWS=slicefs-15c.jsonl PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" "$BASH" "$SP" edit-rust
check "round 2 stub: cold-rust call 3 runs pair 3, then stop" 0 "next: stop" \
  env STUB_LOG="$SG" COLD_RUST_STOP=rest COLD_RUST_ROWS=slicefs-15c.jsonl PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" "$BASH" "$SP" cold-rust
has "round 2 stub: after 3 pairs with no usable pair: cannot tell" "verdict: cannot tell"
check "round 2 stub: 6 rows, pair 3 is ba" 0 "2 ab cold-rust-rest; 3 ba cold-rust-rest; 3 ba cold-rust-rest" rpairs "$SD/slicefs-15c.jsonl"
check "round 2 stub: cold-rust call 4 refuses" 1 "the stop rule says stop" \
  env STUB_LOG="$SG" COLD_RUST_STOP=rest COLD_RUST_ROWS=slicefs-15c.jsonl PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" "$BASH" "$SP" cold-rust
check "round 2 stub: the arm steps of the whole round, in order" 0 "nocache cold edit nocache-edit cold nocache nocache cold" \
  paste -sd ' ' "$SG/arm-calls"
check "round 2 stub: the edit rows are not changed" 0 "2" grep -c . "$SD/slicefs-15c-edit.jsonl"

# A wrong COLD_RUST_STOP in a real run starts nothing: no work folder, no gate call.
stub badstop
check "profile.sh cold-rust refuses COLD_RUST_STOP=bad in a real run" 1 "COLD_RUST_STOP" \
  env STUB_LOG="$SG" STUB_GATE_MAX=0 COLD_RUST_STOP=bad COLD_RUST_ROWS=slicefs-15c.jsonl PROFILE_ROOT="$SR" \
  PROFILE_DOCS="$SD" "$BASH" "$SP" cold-rust
hasnt "profile.sh cold-rust COLD_RUST_STOP=bad in a real run: no work folder" "$SR"
hasnt "profile.sh cold-rust COLD_RUST_STOP=bad in a real run: no gate call" "$SG/gate-calls"

# --- lib.sh sourced by hand from zsh, and paths with a space (WR-04) ---
# zsh does not split an unquoted parameter, so lib.sh must not depend on word splitting.
ZSH_BIN="$(command -v zsh || true)"
# zcheck NAME STATUS TEXT SCRIPT: check of SCRIPT under zsh -f with lib.sh sourced; a skip line
# when zsh is not on PATH.
zcheck() {
  if [ -z "$ZSH_BIN" ]; then
    N=$((N + 1))
    echo "ok $N - $1 # skip: no zsh"
    return
  fi
  check "$1" "$2" "$3" "$ZSH_BIN" -f -c ". '$HERE/lib.sh'; $4"
}
zcheck "zsh: measure_overrun 01:00 + 30 min in quiet hours 22-06" 1 "ran into the quiet hours 22-06" \
  "MEASURE_QUIET_HOURS=22-06 measure_overrun 01:00 30"
zcheck "zsh: measure_overrun 12:00 + 30 min with the default 00-06" 0 - "measure_overrun 12:00 30"
zcheck "zsh: measure_gate 12:00 + 10 min with the default 00-06" 0 "gate: load 1" "measure_gate 10"
zcheck "zsh: measure_gate 03:00 in quiet hours" 1 "quiet hours" "GATE_NOW_HM=03:00 measure_gate 10"
zcheck "zsh: measure_gate 23:00 in quiet hours 22-02" 1 "quiet hours" \
  "GATE_NOW_HM=23:00 MEASURE_QUIET_HOURS=22-02 measure_gate 10"
SPD="$T/sp ace"
mkdir "$SPD"
printf '%s\n' "900 pid 1: start: endpoint /e, store /s" "901 pid 1: exit: idle" >"$SPD/h.log.1"
printf '%s\n' "1000 pid 2: start: endpoint /e, store /s" "1001 pid 2: a fault" >"$SPD/h.log"
check "helper_facts reads LOG.1 and LOG in a folder with a space" 0 "starts=2" helper_facts "$SPD/h.log" 0
line "helper_facts LOG.1 and LOG: the last pid" "pid=2"
line "helper_facts LOG.1 and LOG: exits" "exits=1"
line "helper_facts LOG.1 and LOG: faults" "faults=1"
check "helper_facts since: only the lines of LOG" 0 "starts=1" helper_facts "$SPD/h.log" 1000
check "helper_facts under set -euo pipefail with no LOG.1" 0 "starts=1" \
  "$BASH" -c "set -euo pipefail; . '$HERE/lib.sh'; helper_facts '$H/one.log' 1000"
zcheck "zsh: helper_facts reads LOG.1 and LOG" 0 "starts=2" "helper_facts '$SPD/h.log' 0"
zcheck "zsh: helper_facts with no LOG.1" 0 "starts=1" "helper_facts '$H/one.log' 1000"
# measure_root finds the repo from the folder of lib.sh, not from the current folder. The path
# lies below a file of the repo, so a mkdir cannot succeed even when the check fails.
REPO_TOP="$(cd "$HERE/../.." && pwd -P)"
check "measure_root refuses a data root in the repo (bash, other folder)" 1 "lies inside the repo" \
  env SLICECACHE_MEASURE_ROOT="$REPO_TOP/README.md/x" "$BASH" -c "cd '$T'; . '$HERE/lib.sh'; measure_root"
zcheck "zsh: measure_root refuses a data root in the repo (other folder)" 1 "lies inside the repo" \
  "cd '$T'; SLICECACHE_MEASURE_ROOT='$REPO_TOP/README.md/x' measure_root"

# --- helper_facts last_exited and helper_cpu (WR-05) ---
check "helper_facts: the last helper logged its exit" 0 "last_exited=1" helper_facts "$H/one.log" 1000
check "helper_facts: the last helper logged no exit" 0 "last_exited=0" helper_facts "$H/two.log" 1000
printf '%s\n' "1000 pid 10: start: a" "1001 pid 11: start: b" "1002 pid 10: exit: idle" >"$H/other-exit.log"
check "helper_facts: the exit of an older helper is not the last exit" 0 "last_exited=0" \
  helper_facts "$H/other-exit.log" 1000
# A live process with a known name: sleep (its pid is killed at the end of the tests). It is
# started from a command substitution, so it is not a job and its end prints no message.
SLEEP_PID=$(sleep 300 >/dev/null 2>&1 & echo $!)
# A live process with the name of the helper: a link named ccache-storage-slicecache to sleep.
ln -s "$(command -v sleep)" "$T/ccache-storage-slicecache"
HELPER_PID=$("$T/ccache-storage-slicecache" 300 >/dev/null 2>&1 & echo $!)
trap 'kill "$SLEEP_PID" "$HELPER_PID" 2>/dev/null; rm -rf "${T:?}"' EXIT
sh -c 'exit 0' &
DEAD_PID=$!
wait "$DEAD_PID"
# facts FILE PID STARTS LAST_EXITED: a helper_facts output.
facts() { printf 'pid=%s\nstarts=%s\nexits=0\nfaults=0\nlast_exited=%s\n' "$2" "$3" "$4" >"$1"; }
facts "$H/f-live" "$SLEEP_PID" 1 0
check "helper_cpu: one helper, alive, its name: reads the CPU" 0 "cpu_partial=0" helper_cpu "$H/f-live" sleep
N=$((N + 1))
if grep -qE '^cpu_s=[0-9]' "$OUT"; then echo "ok $N - helper_cpu: one helper, alive: cpu_s is a number"; else
  echo "not ok $N - helper_cpu: one helper, alive: cpu_s is a number"; sed 's/^/#   /' "$OUT"; FAILED=1; fi
check "helper_cpu: a pid with another name (pid reuse): no CPU" 0 "cpu_s=" helper_cpu "$H/f-live"
line "helper_cpu: a pid with another name: empty cpu_s" "cpu_s="
line "helper_cpu: a pid with another name: partial" "cpu_partial=1"
facts "$H/f-helper" "$HELPER_PID" 1 0
check "helper_cpu: the default name ccache-storage-slicecache (longer than 15 characters)" 0 "cpu_partial=0" \
  helper_cpu "$H/f-helper"
N=$((N + 1))
if grep -qE '^cpu_s=[0-9]' "$OUT"; then echo "ok $N - helper_cpu: the default name: cpu_s is a number"; else
  echo "not ok $N - helper_cpu: the default name: cpu_s is a number"; sed 's/^/#   /' "$OUT"; FAILED=1; fi
facts "$H/f-two" "$SLEEP_PID" 2 0
check "helper_cpu: two starts: partial" 0 "cpu_partial=1" helper_cpu "$H/f-two" sleep
line "helper_cpu: two starts: empty cpu_s" "cpu_s="
facts "$H/f-exited" "$SLEEP_PID" 1 1
check "helper_cpu: the helper logged its exit: partial" 0 "cpu_partial=1" helper_cpu "$H/f-exited" sleep
facts "$H/f-dead" "$DEAD_PID" 1 0
check "helper_cpu: the helper is gone: partial" 0 "cpu_partial=1" helper_cpu "$H/f-dead" sh
facts "$H/f-none" "" 0 0
check "helper_cpu: no helper: not partial" 0 "cpu_partial=0" helper_cpu "$H/f-none"
line "helper_cpu: no helper: empty cpu_s" "cpu_s="
row "$V/hpart.jsonl" 1 ab slicecache 50 100 true ', "helper": {"cpu_s": null, "cpu_partial": true}'
row "$V/hpart.jsonl" 1 ab reference 50 100
check "pair_verdict cold-ccache names a partial helper CPU" 0 "the helper CPU is partial (not in G cpu)" \
  pair_verdict "$V/hpart.jsonl" cold-ccache
has "pair_verdict cold-ccache partial helper CPU: the wall decides" "verdict: the gap was noise"

# --- the stop rule branches that decide whether a pair runs (WR-06) ---
row "$V/cc-nogap.jsonl" 1 ab slicecache 130 90
row "$V/cc-nogap.jsonl" 1 ab reference 100 100
check "pair_verdict cold-ccache wall -10%: no gap" 0 "verdict: no gap" pair_verdict "$V/cc-nogap.jsonl" cold-ccache
has "pair_verdict cold-ccache no gap: next stop" "next: stop"
row "$V/cc-rep.jsonl" 1 ab slicecache 100 112
row "$V/cc-rep.jsonl" 1 ab reference 100 100
check "pair_verdict cold-ccache wall +12%: the gap repeats" 0 "verdict: the gap repeats" pair_verdict "$V/cc-rep.jsonl" cold-ccache
has "pair_verdict cold-ccache repeats: next stop" "next: stop"
row "$V/ab-mixed.jsonl" 1 ab slicecache 112 101
row "$V/ab-mixed.jsonl" 1 ab reference 100 100
check "pair_verdict cold-abseil cpu +12% and wall +1%: cannot tell" 0 "verdict: cannot tell" \
  pair_verdict "$V/ab-mixed.jsonl" cold-abseil
has "pair_verdict cold-abseil cpu and wall in different classes: next pair 2 ba" "next: pair 2 ORDER=ba"
cp "$V/p11.jsonl" "$V/three-inc.jsonl"
row "$V/three-inc.jsonl" 2 ba reference 100 100
row "$V/three-inc.jsonl" 3 ab slicecache 101 102
row "$V/three-inc.jsonl" 3 ab reference 100 100
check "pair_verdict 3 pairs, pair 2 incomplete: not usable" 0 "pair 2 ORDER=ba: G cpu n/a, G wall n/a; not usable: incomplete" \
  pair_verdict "$V/three-inc.jsonl" cold-abseil
has "pair_verdict 3 pairs, pair 2 incomplete: mean of the 2 usable" "combined (2 usable, mean)"
has "pair_verdict 3 pairs, pair 2 incomplete: mean G wall" "G wall +4.1% (noise)"
has "pair_verdict 3 pairs, pair 2 incomplete: verdict" "verdict: the gap was noise"
has "pair_verdict 3 pairs, pair 2 incomplete: next stop" "next: stop"
# pair_copy with the pair fields when only the reference arm (B) wrote a row: pair 2, ORDER=ba,
# the reference arm first, the slicecache arm fails with no row.
stub ba
mkdir -p "$SD"
cp "$V/p11.jsonl" "$SD/sqlite-ccache-15.jsonl"
check "pair_run pair 2 ba: the slicecache arm fails with no row" 1 "the second arm (ccache-cold) stopped (exit 1) and wrote no row" \
  env STUB_LOG="$SG" STUB_FAIL=ccache-cold STUB_NOROW=ccache-cold PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" "$BASH" "$SP" cold-ccache
check "pair_copy: only B: its row with the pair fields and 'pair incomplete'" 0 \
  "ccache-ref-cold 2 ba reference cold-ccache False ['pair incomplete'] None" \
  field "$SD/sqlite-ccache-15.jsonl" 3 '"%s %s %s %s %s %s %s %s" % (r["step"], r["pair_n"], r["pair_order"], r["pair_arm"], r["pair_mode"], r["valid"], r["invalid_reasons"], r["pair_load_diff"])'
check "pair_copy: only B: one new row" 0 "3" grep -c . "$SD/sqlite-ccache-15.jsonl"

# --- pair_verdict: the printed G and its band agree at the band edges (IN-01) ---
for e in "109.96:+9.96% (cannot tell)" "105.04:+5.04% (cannot tell)" "94.96:-5.04% (no gap)" \
  "109.996:+9.996% (cannot tell)" "106.2:+6.2% (cannot tell)"; do
  s=${e%%:*}
  f="$V/round-$s.jsonl"
  row "$f" 1 ab slicecache "$s" "$s"
  row "$f" 1 ab reference 100 100
  check "pair_verdict prints G $s against 100 in its band" 0 "G wall ${e#*:}" pair_verdict "$f" cold-abseil
done

# --- pair_verdict: 4 usable pairs (rows edited by hand) use and name the first 3 (IN-02) ---
: >"$V/four.jsonl"
for e in 1:ab:105 2:ba:107 3:ab:109 4:ba:108; do
  pn=${e%%:*}
  po=${e#*:}
  po=${po%%:*}
  row "$V/four.jsonl" "$pn" "$po" slicecache 100 "${e##*:}"
  row "$V/four.jsonl" "$pn" "$po" reference 100 100
done
check "pair_verdict 4 usable pairs: the label names 3" 0 "combined (3 usable, median)" pair_verdict "$V/four.jsonl" cold-abseil
has "pair_verdict 4 usable pairs: the median of the first 3" "G wall +7.0% (cannot tell)"

# --- pair_verdict: rows of another pair mode, and one arm two times (IN-03) ---
row "$V/modes.jsonl" 1 ab slicecache 100 100 true ', "pair_mode": "cold-ccache"'
row "$V/modes.jsonl" 1 ab reference 100 100 true ', "pair_mode": "cold-ccache"'
check "pair_verdict skips the rows of another pair mode" 0 "next: pair 1 ORDER=ab" pair_verdict "$V/modes.jsonl" cold-abseil
check "pair_verdict keeps the rows of its pair mode" 0 "next: stop" pair_verdict "$V/modes.jsonl" cold-ccache
cp "$V/noise.jsonl" "$V/dup.jsonl"
row "$V/dup.jsonl" 1 ab reference 100 100 false
check "pair_verdict refuses a pair with one arm two times" 1 "has the arm reference two times" \
  pair_verdict "$V/dup.jsonl" cold-abseil

# --- fault_scrub: no path in the fault texts of the helper (IN-04) ---
printf '%s\n' "pid=7" "starts=1" "fault: cannot connect to /w/work/daemon.sock" \
  "fault: open /Users/someone/x failed" "fault: open /hp/someone/y failed" \
  "fault: no socket /var/folders/xy/T/crsh.sock, retry" "fault: read a/b and (/private/tmp/z)" >"$H/raw-facts"
check "fault_scrub: WORK becomes \$WORK" 0 "fault: cannot connect to \$WORK/daemon.sock" \
  fault_scrub "$H/raw-facts" /w/work /Users/someone /hp/someone
line "fault_scrub: HOME becomes ~" "fault: open ~/x failed"
line "fault_scrub: the physical HOME becomes ~" "fault: open ~/y failed"
line "fault_scrub: another path becomes <path>" "fault: no socket <path>, retry"
line "fault_scrub: a relative name stays, a path in parentheses goes" "fault: read a/b and (<path>)"
line "fault_scrub: other lines pass unchanged" "pid=7"
line "fault_scrub: other lines pass unchanged (starts)" "starts=1"

# --- need_stock_sccache: one check for the abseil modes and pair-smoke (IN-05) ---
printf '#!/bin/sh\necho "sccache 0.20.0"\n' >"$T/old-sccache"
chmod +x "$T/old-sccache"
check "profile.sh pair-smoke without SCCACHE_REF_BIN" 1 "pair-smoke needs SCCACHE_REF_BIN (stock sccache 0.21.0)" \
  env -u SCCACHE_REF_BIN PROFILE_ROOT="$PR/root8" PROFILE_DOCS="$PR/docs8" "$BASH" "$HERE/profile.sh" pair-smoke
check "profile.sh pair-smoke with sccache 0.20.0" 1 "SCCACHE_REF_BIN prints 'sccache 0.20.0', not 'sccache 0.21.0'" \
  env SCCACHE_REF_BIN="$T/old-sccache" PROFILE_ROOT="$PR/root8" PROFILE_DOCS="$PR/docs8" "$BASH" "$HERE/profile.sh" pair-smoke
check "profile.sh cold-abseil dry run with sccache 0.20.0" 1 "not 'sccache 0.21.0'" \
  env PROFILE_DRY_RUN=1 SCCACHE_REF_BIN="$T/old-sccache" ABSEIL_COMMIT=c0 PROFILE_ROOT="$PR/root9" \
  PROFILE_DOCS="$PR/docs9" "$BASH" "$HERE/profile.sh" cold-abseil
check "profile.sh cold-abseil dry run without ABSEIL_COMMIT" 1 "needs ABSEIL_COMMIT" \
  env -u ABSEIL_COMMIT PROFILE_DRY_RUN=1 SCCACHE_REF_BIN="$T/stock-sccache" PROFILE_ROOT="$PR/root9" \
  PROFILE_DOCS="$PR/docs9" "$BASH" "$HERE/profile.sh" cold-abseil

# --- edit_file: the source file of the largest workspace member (plan 15-09) ---
# a has one lib.rs that is larger than the lib.rs of b; b has a second .rs file, so b has more
# bytes of .rs in its src folder. The JSON is the shape of `cargo metadata --no-deps`.
EW="$T/edit-ws"
mkdir -p "$EW/a/src" "$EW/b/src/sub"
printf '[workspace]\nmembers = ["a", "b"]\nresolver = "2"\n' >"$EW/Cargo.toml"
printf '[package]\nname = "edit-a"\nversion = "0.1.0"\nedition = "2021"\n' >"$EW/a/Cargo.toml"
printf '[package]\nname = "edit-b"\nversion = "0.1.0"\nedition = "2021"\n' >"$EW/b/Cargo.toml"
awk 'BEGIN { for (i = 0; i < 20; i++) print "pub fn a" i "() {}" }' >"$EW/a/src/lib.rs"
printf 'mod sub;\n' >"$EW/b/src/lib.rs"
awk 'BEGIN { for (i = 0; i < 40; i++) print "pub fn b" i "() {}" }' >"$EW/b/src/sub/mod.rs"
cat >"$T/edit-meta.json" <<EOF
{"packages": [
 {"name": "edit-b", "id": "edit-b 0.1.0", "targets": [{"kind": ["lib"], "name": "edit_b", "src_path": "$EW/b/src/lib.rs"}]},
 {"name": "edit-a", "id": "edit-a 0.1.0", "targets": [{"kind": ["lib"], "name": "edit_a", "src_path": "$EW/a/src/lib.rs"}]}],
 "workspace_members": ["edit-a 0.1.0", "edit-b 0.1.0"]}
EOF
check "edit_file_from_metadata: the member with the most bytes of .rs" 0 "b/src/lib.rs" \
  "$BASH" -c '. "$1"; edit_file_from_metadata "$2" <"$3"' sh "$HERE/lib.sh" "$EW" "$T/edit-meta.json"
line "edit_file_from_metadata: the path relative to the workspace" "b/src/lib.rs"
check "edit_file_from_metadata: no JSON" 1 "edit_file" \
  "$BASH" -c '. "$1"; echo nothing | edit_file_from_metadata "$2"' sh "$HERE/lib.sh" "$EW"
if command -v cargo >/dev/null 2>&1; then
  check "edit_file: cargo metadata of the fixture workspace (no build)" 0 "b/src/lib.rs" edit_file "$EW"
else
  N=$((N + 1))
  echo "ok $N - edit_file: cargo metadata of the fixture workspace # skip: no cargo"
fi

# --- profile.sh pair-smoke runs the edit steps after its rust pair (plan 15-09) ---
# A short root, because pair-smoke refuses a run folder that is too long for the socket paths, and
# a stub cargo, because smoke_workspace makes a lock file (the stub arms build nothing).
PSR="$(mktemp -d /tmp/sc-ps.XXXXXX)" || exit 1
trap 'kill "$SLEEP_PID" "$HELPER_PID" 2>/dev/null; rm -rf "${T:?}" "${PSR:?}"' EXIT
mkdir -p "$T/fakebin"
printf '#!/bin/sh\n: >Cargo.lock\n' >"$T/fakebin/cargo"
chmod +x "$T/fakebin/cargo"
stub ps
check "pair-smoke stub: ends with the edit rows" 0 "edit rows" \
  env PATH="$T/fakebin:$PATH" STUB_LOG="$SG" SCCACHE_REF_BIN="$T/stock-sccache" PROFILE_ROOT="$PSR" \
  PROFILE_DOCS="$SD" "$BASH" "$SP" pair-smoke
check "pair-smoke stub: the edit steps after the rust pair" 0 "nocache cold edit nocache-edit" paste -sd ' ' "$SG/arm-calls"
PSRUN="$(ls -d "$(cd "$PSR" && pwd -P)"/pair-smoke/run-* 2>/dev/null | sed -n 1p)"
tail -n 2 "$SG/arm-work" >"$OUT"
line "pair-smoke stub: edit in the rust folder of the run" "edit $PSRUN/rust"
line "pair-smoke stub: nocache-edit in the rust folder of the run" "nocache-edit $PSRUN/rust"
hasnt "pair-smoke stub: nothing in PROFILE_DOCS" "$SD"

# --- plan 16-01: the knobs DIRECT, VERIFY and STORE_LIMIT of cmake-front.sh ---
# The real arm script with stub programs and only the step toolchain, which builds nothing and calls
# no gate. SLICECACHE_BIN is /usr/bin/false, so no server of an earlier run seems to be alive.
KW="$T/knob"
mkdir -p "$KW"
CFENV="env -u DIRECT -u VERIFY -u STORE_LIMIT PROJECT=tiny SCCACHE_BIN=/usr/bin/true SLICECACHE_BIN=/usr/bin/false MEASURE_BIN=/usr/bin/true"
check "cmake-front.sh toolchain with DIRECT=true VERIFY=true" 0 "== done" \
  $CFENV WORK="$KW/a" DIRECT=true VERIFY=true "$BASH" "$HERE/cmake-front.sh" toolchain
cp "$KW/a/config.toml" "$OUT"
line "DIRECT=true: config.toml has direct_mode = true" "direct_mode = true"
line "VERIFY=true: config.toml has verify_direct = true" "verify_direct = true"
check "cmake-front.sh toolchain with DIRECT=false" 0 "== done" \
  $CFENV WORK="$KW/b" DIRECT=false "$BASH" "$HERE/cmake-front.sh" toolchain
cp "$KW/b/config.toml" "$OUT"
line "DIRECT=false: config.toml has direct_mode = false" "direct_mode = false"
check "DIRECT=false and no VERIFY: no verify line" 1 - grep verify_direct "$KW/b/config.toml"
check "cmake-front.sh toolchain with no knobs" 0 "== done" \
  $CFENV WORK="$KW/c" "$BASH" "$HERE/cmake-front.sh" toolchain
check "no knobs: config.toml is empty" 1 - test -s "$KW/c/config.toml"
check "cmake-front.sh toolchain with STORE_LIMIT=default" 0 "== done" \
  $CFENV WORK="$KW/c2" STORE_LIMIT=default "$BASH" "$HERE/cmake-front.sh" toolchain
check "cmake-front.sh refuses DIRECT=yes" 1 "DIRECT" $CFENV WORK="$KW/d" DIRECT=yes "$BASH" "$HERE/cmake-front.sh" toolchain
hasnt "cmake-front.sh DIRECT=yes: no WORK" "$KW/d"
check "cmake-front.sh refuses VERIFY=false" 1 "VERIFY" $CFENV WORK="$KW/e" DIRECT=true VERIFY=false "$BASH" "$HERE/cmake-front.sh" toolchain
hasnt "cmake-front.sh VERIFY=false: no WORK" "$KW/e"
check "cmake-front.sh refuses VERIFY=true with no DIRECT" 1 "VERIFY=true needs DIRECT=true" \
  $CFENV WORK="$KW/f" VERIFY=true "$BASH" "$HERE/cmake-front.sh" toolchain
hasnt "cmake-front.sh VERIFY=true with no DIRECT: no WORK" "$KW/f"
check "cmake-front.sh refuses STORE_LIMIT=10G" 1 "STORE_LIMIT" $CFENV WORK="$KW/g" STORE_LIMIT=10G "$BASH" "$HERE/cmake-front.sh" toolchain
hasnt "cmake-front.sh STORE_LIMIT=10G: no WORK" "$KW/g"

# --- plan 16-01: the row fields direct_setting, verify_direct and store_limit ---
# The Python part of `row` of each arm script, run on fake input files (no build, no server).
RC="$T/rowchk"
mkdir -p "$RC/t"
printf 'real 1.0\nuser 1.0\nsys 1.0\n' >"$RC/t/time"
cp "$RC/t/time" "$RC/t/server-time"
echo '1.0 1.0 1.0' >"$RC/t/load"
echo '{"disk_bytes": 1}' >"$RC/t/slicecache.json"
rowpy() { awk '/^row\(\) \{/ { f = 1 } f && /<<.PY.$/ { p = 1; next } p && /^PY$/ { exit } p' "$1"; }
rowpy "$HERE/cmake-front.sh" >"$RC/c.py"
rowpy "$HERE/rust-matrix.sh" >"$RC/r.py"
cfrow() { # KIND DIRECT_SETTING VERIFY_DIRECT STORE_LIMIT: one row of cmake-front.sh to RC/c.jsonl
  python3 -I "$RC/c.py" "$RC/c.jsonl" "$RC/t" "$RC/w" variant= project=tiny platform=x compiler=c cmake=c \
    step=cold label=c1 commit= n=1 slicecache_sha=s slicecache_version=v time_utc=t jobs=4 nice=15 public=1 \
    home=/nonexist machine= toolchain=tc toolchain_peer= build_sys=cmake extra_roots= load_mean=1.0 \
    load_reasons= cache_du_kib=1 cache_tool=x build_tool=ninja "kind=$1" "direct_setting=$2" \
    "verify_direct=$3" "store_limit=$4" >/dev/null
}
rmrow() { # ARM DIRECT_SETTING STORE_LIMIT: one row of rust-matrix.sh to RC/r.jsonl
  python3 -I "$RC/r.py" "$RC/r.jsonl" "$RC/t" load_mean=1.0 load_reasons= step=cold machine=mac platform=x \
    toolchain=tc toolchain_peer= slicefs_tag=v slicefs_commit=c slicecache_sha=s program=p time_utc=t jobs=4 \
    nice=15 "arm=$1" "direct_setting=$2" verify_direct=false "store_limit=$3" >/dev/null
}
knobs3='"%s %s %s" % (r.get("direct_setting", "-"), r.get("verify_direct", "-"), r.get("store_limit", "-"))'
check "row of cmake-front.sh, slicecache, empty knobs" 0 - cfrow cache default false 214748364800
check "row of cmake-front.sh, slicecache, empty knobs: the three fields" 0 "default False 214748364800" field "$RC/c.jsonl" 1 "$knobs3"
check "row of cmake-front.sh, slicecache, verify row" 0 - cfrow cache true true default
check "row of cmake-front.sh, slicecache, verify row: the three fields" 0 "true True default" field "$RC/c.jsonl" 2 "$knobs3"
check "row of cmake-front.sh, stock sccache" 0 - cfrow sccache default false default
check "row of cmake-front.sh, stock sccache: no knob field" 0 "- - -" field "$RC/c.jsonl" 3 "$knobs3"
check "row of cmake-front.sh, no cache" 0 - cfrow nocache default false default
check "row of cmake-front.sh, no cache: no knob field" 0 "- - -" field "$RC/c.jsonl" 4 "$knobs3"
check "row of rust-matrix.sh, slicecache" 0 - rmrow slicecache true default
check "row of rust-matrix.sh, slicecache: the three fields" 0 "true False default" field "$RC/r.jsonl" 1 "$knobs3"
check "row of rust-matrix.sh, stock sccache out of the box" 0 - rmrow "plain sccache (default)" default default
check "row of rust-matrix.sh, stock sccache: no knob field" 0 "- - -" field "$RC/r.jsonl" 2 "$knobs3"

# --- plan 16-01: profile.sh c-verify in the stub tree ---
# PENV: no knob of the caller reaches a stub case; the rows of the matrix go to a temp folder.
PENV="env -u DIRECT -u VERIFY -u STORE_LIMIT -u REF_DEFAULT -u WARM_RUNS -u C2R_TESTS -u NO_TESTS -u PLAIN_SCCACHE -u PROJECT -u BIN_COMMIT"
stub cv
check "c-verify stub sqlite: the three steps" 0 "steps: cold verify-warm verify-folder" \
  $PENV STUB_LOG="$SG" PROJECT=sqlite BIN_COMMIT=b16 PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" PROFILE_MATRIX_DOCS="$SD/m" "$BASH" "$SP" c-verify
check "c-verify stub sqlite: the arm steps in order" 0 "cold warm folder" paste -sd ' ' "$SG/arm-calls"
line "c-verify stub sqlite: only these steps" "cold warm folder"
cp "$SG/arm-env" "$OUT"
line "c-verify stub sqlite: the env of cold" "cold DIRECT=true VERIFY=unset STORE_LIMIT=default REF_DEFAULT=unset WARM_RUNS=1 PROFILE=0 PROJECT=sqlite C2R_TESTS=unset NO_TESTS=unset PLAIN_SCCACHE="
line "c-verify stub sqlite: the env of the verify warm" "warm DIRECT=true VERIFY=true STORE_LIMIT=default REF_DEFAULT=unset WARM_RUNS=1 PROFILE=1 PROJECT=sqlite C2R_TESTS=unset NO_TESTS=unset PLAIN_SCCACHE="
line "c-verify stub sqlite: the env of the verify folder" "folder DIRECT=true VERIFY=true STORE_LIMIT=default REF_DEFAULT=unset WARM_RUNS=1 PROFILE=0 PROJECT=sqlite C2R_TESTS=unset NO_TESTS=unset PLAIN_SCCACHE="
check "c-verify stub sqlite: one matrix row" 0 "1" grep -c . "$SD/m/c-sqlite-16.jsonl"
check "c-verify stub sqlite: the matrix row is the cold row, with bin_commit" 0 "cold b16" \
  field "$SD/m/c-sqlite-16.jsonl" 1 '"%s %s" % (r["driver_step"], r["bin_commit"])'
check "c-verify stub sqlite: two verify rows" 0 "2" grep -c . "$SD/verify-16.jsonl"
check "c-verify stub sqlite: verify row 1" 0 "verify-warm b16" field "$SD/verify-16.jsonl" 1 '"%s %s" % (r["driver_step"], r["bin_commit"])'
check "c-verify stub sqlite: verify row 2" 0 "verify-folder b16" field "$SD/verify-16.jsonl" 2 '"%s %s" % (r["driver_step"], r["bin_commit"])'
check "c-verify stub sqlite: a second call runs nothing" 0 "step verify-folder: done" \
  $PENV STUB_LOG="$SG" PROJECT=sqlite PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" PROFILE_MATRIX_DOCS="$SD/m" "$BASH" "$SP" c-verify
check "c-verify stub sqlite: a second call: no arm call" 0 "3" grep -c . "$SG/arm-calls"
check "c-verify stub sqlite: a second call: no new row" 0 "2" grep -c . "$SD/verify-16.jsonl"
check "c-verify dry run: the step list" 0 "dry run: step cold: cmake-front.sh cold (5 min); rows to" \
  $PENV PROFILE_DRY_RUN=1 STUB_LOG="$SG" PROJECT=sqlite PROFILE_ROOT="$SR-dry" PROFILE_DOCS="$SD-dry" PROFILE_MATRIX_DOCS="$SD-dry/m" "$BASH" "$SP" c-verify
has "c-verify dry run: the verify folder step" "dry run: step verify-folder: cmake-front.sh folder (5 min); rows to"
hasnt "c-verify dry run: no work folder" "$SR-dry"
hasnt "c-verify dry run: no rows" "$SD-dry"

stub cvg
check "c-verify stub: the gate refuses the second step" 1 "measure_gate refused step verify-warm" \
  $PENV STUB_LOG="$SG" STUB_GATE_MAX=10 PROJECT=abseil ABSEIL_COMMIT=c0 EXPECT_ABSEIL_COLD=5 EXPECT_ABSEIL_WARM=20 \
  EXPECT_ABSEIL_FOLDER=5 PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" PROFILE_MATRIX_DOCS="$SD/m" "$BASH" "$SP" c-verify
check "c-verify gate refusal: the cold row is copied" 0 "cold" field "$SD/m/cpp-abseil-16.jsonl" 1 'r["driver_step"]'
hasnt "c-verify gate refusal: no marker of verify-warm" "$SR/c-abseil/step-verify-warm.started"
check "c-verify gate refusal: a new call with a higher gate" 0 "steps: verify-warm verify-folder" \
  $PENV STUB_LOG="$SG" STUB_GATE_MAX=100 PROJECT=abseil ABSEIL_COMMIT=c0 EXPECT_ABSEIL_COLD=5 EXPECT_ABSEIL_WARM=20 \
  EXPECT_ABSEIL_FOLDER=5 PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" PROFILE_MATRIX_DOCS="$SD/m" "$BASH" "$SP" c-verify
check "c-verify gate refusal: the new call runs only warm and folder" 0 "cold warm folder" paste -sd ' ' "$SG/arm-calls"
check "c-verify abseil needs ABSEIL_COMMIT" 1 "ABSEIL_COMMIT" \
  $PENV -u ABSEIL_COMMIT PROFILE_DRY_RUN=1 STUB_LOG="$SG" PROJECT=abseil PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" PROFILE_MATRIX_DOCS="$SD/m" "$BASH" "$SP" c-verify

stub cvf
check "c-verify stub: verify-warm fails" 1 "step verify-warm failed" \
  $PENV STUB_LOG="$SG" STUB_FAIL=warm STUB_NOROW=warm PROJECT=sqlite PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" PROFILE_MATRIX_DOCS="$SD/m" "$BASH" "$SP" c-verify
check "c-verify stub: after a failed step, a new call refuses" 1 "step verify-warm ran already and did not finish" \
  $PENV STUB_LOG="$SG" PROJECT=sqlite PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" PROFILE_MATRIX_DOCS="$SD/m" "$BASH" "$SP" c-verify
check "c-verify stub: after a failed step: no arm call" 0 "cold warm" paste -sd ' ' "$SG/arm-calls"
line "c-verify stub: after a failed step: only the two calls of the first run" "cold warm"

stub cvi
check "c-verify stub: a cold row that is not valid stops the mode" 1 "step cold wrote a row that is not valid" \
  $PENV STUB_LOG="$SG" STUB_INVALID=cold PROJECT=sqlite PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" PROFILE_MATRIX_DOCS="$SD/m" "$BASH" "$SP" c-verify
check "c-verify stub: the row that is not valid is copied" 0 "cold False" field "$SD/m/c-sqlite-16.jsonl" 1 '"%s %s" % (r["driver_step"], r["valid"])'
check "c-verify stub: after a row that is not valid, warm did not run" 0 "cold" paste -sd ' ' "$SG/arm-calls"
line "c-verify stub: after a row that is not valid: only cold" "cold"

stub cvp
check "c-verify refuses PROJECT=tiny" 1 "PROJECT" \
  $PENV STUB_LOG="$SG" STUB_GATE_MAX=0 PROJECT=tiny PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" PROFILE_MATRIX_DOCS="$SD/m" "$BASH" "$SP" c-verify
check "c-verify refuses no PROJECT" 1 "PROJECT" \
  $PENV STUB_LOG="$SG" STUB_GATE_MAX=0 PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" PROFILE_MATRIX_DOCS="$SD/m" "$BASH" "$SP" c-verify
check "c-verify refuses clang2rust with C2R_TESTS=ON" 1 "C2R_TESTS=OFF" \
  $PENV STUB_LOG="$SG" STUB_GATE_MAX=0 PROJECT=clang2rust C2R_TESTS=ON PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" PROFILE_MATRIX_DOCS="$SD/m" "$BASH" "$SP" c-verify
hasnt "c-verify bad PROJECT or C2R_TESTS: no work folder" "$SR"
hasnt "c-verify bad PROJECT or C2R_TESTS: no gate call" "$SG/gate-calls"

# clang2rust: the rows reach the docs only after privacy_scan (the real one of lib.sh).
stub cvc
mkdir -p "$SR/c-clang2rust/private"
printf '%s\n' 0123456789abcdef0123456789abcdef01234567 0123456 >"$SR/c-clang2rust/private/shas.txt"
check "c-verify clang2rust: a row with a SHA of the clone is refused" 1 "the clang2rust rows of step cold hold private text" \
  $PENV STUB_LOG="$SG" STUB_EXTRA=', "note": "at 0123456789abcdef0123456789abcdef01234567"' PROJECT=clang2rust \
  PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" PROFILE_MATRIX_DOCS="$SD/m" "$BASH" "$SP" c-verify
hasnt "c-verify clang2rust refused: nothing copied" "$SD/m/cpp-clang2rust-16.jsonl"
check "c-verify clang2rust refused: the build marker exists" 0 - test -e "$SR/c-clang2rust/step-cold.built"
check "c-verify clang2rust: C2R_TESTS=OFF reaches the arm" 0 "C2R_TESTS=OFF" cat "$SG/arm-env"
perl -pi -e 's/at 0123456789abcdef0123456789abcdef01234567/at x/' "$SR/c-clang2rust/private/step-cold.jsonl"
check "c-verify clang2rust: a new call copies the kept rows with no gate and no build" 1 "measure_gate refused step verify-warm" \
  $PENV STUB_LOG="$SG" STUB_GATE_MAX=0 PROJECT=clang2rust PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" PROFILE_MATRIX_DOCS="$SD/m" "$BASH" "$SP" c-verify
check "c-verify clang2rust: the copied row" 0 "cold" field "$SD/m/cpp-clang2rust-16.jsonl" 1 'r["driver_step"]'
check "c-verify clang2rust: the copy ran no arm" 0 "cold" paste -sd ' ' "$SG/arm-calls"
line "c-verify clang2rust: only the cold build of the first call" "cold"
check "c-verify clang2rust: the next call runs the verify steps" 0 "steps: verify-warm verify-folder" \
  $PENV STUB_LOG="$SG" PROJECT=clang2rust PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" PROFILE_MATRIX_DOCS="$SD/m" "$BASH" "$SP" c-verify
check "c-verify clang2rust: C2R_TESTS=OFF for each step" 0 "3" grep -c 'C2R_TESTS=OFF' "$SG/arm-env"
check "c-verify clang2rust: two verify rows" 0 "2" grep -c . "$SD/verify-16.jsonl"

# --- plan 16-01: the knobs of rust-matrix.sh (toolchain step, stub rustc and cargo) ---
mkdir -p "$T/rbin"
printf '#!/bin/sh\necho "rustc 1.100.1 (stub)"\n' >"$T/rbin/rustc"
printf '#!/bin/sh\necho "cargo 1.100.1 (stub)"\n' >"$T/rbin/cargo"
chmod +x "$T/rbin/rustc" "$T/rbin/cargo"
rmenv() { env -u DIRECT -u VERIFY -u STORE_LIMIT PATH="$T/rbin:$PATH" SCCACHE_BIN=/usr/bin/true SLICECACHE_BIN=/usr/bin/false "$@"; }
check "rust-matrix.sh toolchain with DIRECT=true VERIFY=true" 0 "rustc 1.100.1 (stub)" \
  rmenv WORK="$KW/ra" DIRECT=true VERIFY=true "$BASH" "$HERE/rust-matrix.sh" toolchain
cp "$KW/ra/config.toml" "$OUT"
line "rust-matrix.sh DIRECT=true: config.toml has direct_mode = true" "direct_mode = true"
line "rust-matrix.sh VERIFY=true: config.toml has verify_direct = true" "verify_direct = true"
check "rust-matrix.sh toolchain with no knobs" 0 "rustc 1.100.1 (stub)" \
  rmenv WORK="$KW/rb" "$BASH" "$HERE/rust-matrix.sh" toolchain
check "rust-matrix.sh no knobs: config.toml is empty" 1 - test -s "$KW/rb/config.toml"
check "rust-matrix.sh refuses DIRECT=yes" 1 "DIRECT" rmenv WORK="$KW/rc" DIRECT=yes "$BASH" "$HERE/rust-matrix.sh" toolchain
hasnt "rust-matrix.sh DIRECT=yes: no WORK" "$KW/rc"
check "rust-matrix.sh refuses STORE_LIMIT=x" 1 "STORE_LIMIT" rmenv WORK="$KW/rd" STORE_LIMIT=x "$BASH" "$HERE/rust-matrix.sh" toolchain
hasnt "rust-matrix.sh STORE_LIMIT=x: no WORK" "$KW/rd"
check "rust-matrix.sh refuses VERIFY=true with no DIRECT" 1 "VERIFY=true needs DIRECT=true" \
  rmenv WORK="$KW/re" VERIFY=true "$BASH" "$HERE/rust-matrix.sh" toolchain
hasnt "rust-matrix.sh VERIFY=true with no DIRECT: no WORK" "$KW/re"
check "rust-matrix.sh: default-warm runs step_warm sccache-default" 0 "sccache-default" \
  grep -F 'default-cold | default-warm | default-folder) "step_${s#default-}" sccache-default ;;' "$HERE/rust-matrix.sh"

# --- plan 16-01: profile.sh c-rows in the stub tree ---
# A stub ccache 4.14.3 first on PATH, in its own folder; crows_root ROOT PROJECT makes the three
# markers of c-verify.
mkdir -p "$T/ccbin" "$T/ccbad"
printf '#!/bin/sh\necho "ccache version 4.14.3"\necho "Features: stub"\n' >"$T/ccbin/ccache"
printf '#!/bin/sh\necho "ccache version 4.13.0"\n' >"$T/ccbad/ccache"
chmod +x "$T/ccbin/ccache" "$T/ccbad/ccache"
crows_root() {
  mkdir -p "$1/c-$2"
  : >"$1/c-$2/step-cold.copied"
  : >"$1/c-$2/step-verify-warm.copied"
  : >"$1/c-$2/step-verify-folder.copied"
}
# fill FILE JSON: a fill row (driver_step cold) with the slicecache object JSON.
fill() { mkdir -p "$(dirname "$1")"; printf '{"driver_step": "cold", "slicecache": %s}\n' "$2" >>"$1"; }
crenv() { $PENV PATH="$T/ccbin:$PATH" SCCACHE_REF_BIN="$T/stock-sccache" "$@"; }
stub cr
crows_root "$SR" sqlite
fill "$SD/m/c-sqlite-16.jsonl" '{"direct_puts": 1}'
check "c-rows stub sqlite: the five steps" 0 "steps: warm sccache-ref-cold ccache-ref-cold sccache-ref-warm ccache-ref-warm" \
  crenv STUB_LOG="$SG" PROJECT=sqlite PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" PROFILE_MATRIX_DOCS="$SD/m" "$BASH" "$SP" c-rows
check "c-rows stub sqlite: the arm steps in order" 0 "warm sccache-ref-cold ccache-ref-cold sccache-ref-warm ccache-ref-warm" \
  paste -sd ' ' "$SG/arm-calls"
check "c-rows stub sqlite: REF_DEFAULT=1, WARM_RUNS=1, STORE_LIMIT=default and PROFILE=0 for each step" 0 "5" \
  grep -c 'STORE_LIMIT=default REF_DEFAULT=1 WARM_RUNS=1 PROFILE=0 PROJECT=sqlite' "$SG/arm-env"
check "c-rows stub sqlite: DIRECT and VERIFY empty for each step" 1 "0" grep -cE 'DIRECT=(true|false)|VERIFY=true' "$SG/arm-env"
check "c-rows stub sqlite: the fill row and 5 new rows" 0 "6" grep -c . "$SD/m/c-sqlite-16.jsonl"
check "c-rows stub sqlite: the driver steps of the new rows" 0 "cold warm sccache-ref-cold ccache-ref-cold sccache-ref-warm ccache-ref-warm" \
  python3 -I -c 'import json, sys; print(*[json.loads(l)["driver_step"] for l in open(sys.argv[1])])' "$SD/m/c-sqlite-16.jsonl"

stub cra
crows_root "$SR" abseil
check "c-rows stub abseil: the three stock steps" 0 "steps: sccache-ref-cold ccache-ref-cold ccache-ref-warm" \
  crenv STUB_LOG="$SG" PROJECT=abseil ABSEIL_COMMIT=c0 PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" PROFILE_MATRIX_DOCS="$SD/m" "$BASH" "$SP" c-rows
check "c-rows stub abseil: no slicecache warm" 0 "sccache-ref-cold ccache-ref-cold ccache-ref-warm" paste -sd ' ' "$SG/arm-calls"
line "c-rows stub abseil: only the stock steps" "sccache-ref-cold ccache-ref-cold ccache-ref-warm"

stub crh
crows_root "$SR" sqlite
fill "$SD/m/c-sqlite-16.jsonl" '{"direct_puts": 100}'
check "c-rows stub: 89 direct hits for 100 direct entries stops the mode" 1 "the warm build got 89 direct hits for 100 direct entries of the fill (below 90%)" \
  crenv STUB_LOG="$SG" STUB_SLICECACHE='{"direct_hits": 89}' PROJECT=sqlite PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" PROFILE_MATRIX_DOCS="$SD/m" "$BASH" "$SP" c-rows
check "c-rows stub, 89 hits: the warm row is copied" 0 "warm" field "$SD/m/c-sqlite-16.jsonl" 2 'r["driver_step"]'
check "c-rows stub, 89 hits: no stock step ran" 0 "warm" paste -sd ' ' "$SG/arm-calls"
line "c-rows stub, 89 hits: only warm" "warm"
stub crn
crows_root "$SR" sqlite
fill "$SD/m/c-sqlite-16.jsonl" '{"direct_puts": 100}'
check "c-rows stub: 90 direct hits and 12 misses with no entry go on" 0 "steps: warm sccache-ref-cold" \
  crenv STUB_LOG="$SG" STUB_SLICECACHE='{"direct_hits": 90, "direct_misses_no_entry": 12}' PROJECT=sqlite PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" PROFILE_MATRIX_DOCS="$SD/m" "$BASH" "$SP" c-rows
stub crc
crows_root "$SR" sqlite
fill "$SD/m/c-sqlite-16.jsonl" '{"direct_puts": 100}'
check "c-rows stub: a changed miss stops the mode" 1 "changed or fault misses" \
  crenv STUB_LOG="$SG" STUB_SLICECACHE='{"direct_hits": 100, "direct_misses_changed": 1}' PROJECT=sqlite PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" PROFILE_MATRIX_DOCS="$SD/m" "$BASH" "$SP" c-rows
check "c-rows stub, a changed miss: no stock step ran" 0 "warm" paste -sd ' ' "$SG/arm-calls"
stub crz
crows_root "$SR" sqlite
fill "$SD/m/c-sqlite-16.jsonl" '{"direct_puts": 0}'
check "c-rows stub: a fill with 0 direct entries stops before warm" 1 "the fill wrote no direct entry" \
  crenv STUB_LOG="$SG" PROJECT=sqlite PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" PROFILE_MATRIX_DOCS="$SD/m" "$BASH" "$SP" c-rows
hasnt "c-rows stub, 0 direct entries: no arm call" "$SG/arm-calls"
stub crm
crows_root "$SR" sqlite
fill "$SD/m/c-sqlite-16.jsonl" '{}'
check "c-rows stub: a fill with no direct_puts stops before warm" 1 "the fill wrote no direct entry" \
  crenv STUB_LOG="$SG" PROJECT=sqlite PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" PROFILE_MATRIX_DOCS="$SD/m" "$BASH" "$SP" c-rows
hasnt "c-rows stub, no direct_puts: no arm call" "$SG/arm-calls"

stub crx
check "c-rows with no c-verify markers refuses" 1 "c-rows runs after c-verify of sqlite" \
  crenv STUB_LOG="$SG" PROJECT=sqlite PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" PROFILE_MATRIX_DOCS="$SD/m" "$BASH" "$SP" c-rows
hasnt "c-rows with no c-verify markers: no gate call" "$SG/gate-calls"
crows_root "$SR" sqlite
check "c-rows with sccache 0.20.0 refuses" 1 "not 'sccache 0.21.0'" \
  crenv STUB_LOG="$SG" SCCACHE_REF_BIN="$T/old-sccache" PROJECT=sqlite PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" PROFILE_MATRIX_DOCS="$SD/m" "$BASH" "$SP" c-rows
check "c-rows with ccache 4.13.0 refuses" 1 "ccache version 4.13.0" \
  $PENV PATH="$T/ccbad:$PATH" SCCACHE_REF_BIN="$T/stock-sccache" STUB_LOG="$SG" PROJECT=sqlite PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" PROFILE_MATRIX_DOCS="$SD/m" "$BASH" "$SP" c-rows
hasnt "c-rows refusals: no gate call" "$SG/gate-calls"
fill "$SD/m/c-sqlite-16.jsonl" '{"direct_puts": 1}'
check "c-rows dry run: the step list" 0 "dry run: step warm: cmake-front.sh warm (5 min); rows to $SD/m/c-sqlite-16.jsonl" \
  crenv PROFILE_DRY_RUN=1 STUB_LOG="$SG" PROJECT=sqlite PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" PROFILE_MATRIX_DOCS="$SD/m" "$BASH" "$SP" c-rows
has "c-rows dry run: the last step" "dry run: step ccache-ref-warm: cmake-front.sh ccache-ref-warm (5 min)"
check "c-rows dry run: no new row" 0 "1" grep -c . "$SD/m/c-sqlite-16.jsonl"
hasnt "c-rows dry run: no marker" "$SR/c-sqlite/step-warm.started"
hasnt "c-rows dry run: no gate call" "$SG/gate-calls"

# --- plan 16-01: profile.sh rust-rows in the stub tree ---
stub rr
check "rust-rows stub: the four steps" 0 "steps: cold default-cold warm default-warm" \
  $PENV STUB_LOG="$SG" SCCACHE_REF_BIN="$T/stock-sccache" PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" PROFILE_MATRIX_DOCS="$SD/m" "$BASH" "$SP" rust-rows
check "rust-rows stub: the arm steps in order" 0 "cold default-cold warm default-warm" paste -sd ' ' "$SG/arm-calls"
SRP="$(cd "$SR" && pwd -P)"
cp "$SG/arm-work" "$OUT"
line "rust-rows stub: cold in the rust work folder" "cold $SRP/rust-rows/rust"
line "rust-rows stub: default-warm in the rust work folder" "default-warm $SRP/rust-rows/rust"
cp "$SG/arm-env" "$OUT"
line "rust-rows stub: the env of cold" "cold DIRECT= VERIFY=unset STORE_LIMIT=default REF_DEFAULT=unset WARM_RUNS=unset PROFILE=0 PROJECT=unset C2R_TESTS=unset NO_TESTS=1 PLAIN_SCCACHE=set"
line "rust-rows stub: the env of default-warm" "default-warm DIRECT=unset VERIFY=unset STORE_LIMIT=default REF_DEFAULT=unset WARM_RUNS=unset PROFILE=0 PROJECT=unset C2R_TESTS=unset NO_TESTS=1 PLAIN_SCCACHE=set"
check "rust-rows stub: the rows in rust-slicefs-16.jsonl" 0 "cold default-cold warm default-warm" \
  python3 -I -c 'import json, sys; print(*[json.loads(l)["driver_step"] for l in open(sys.argv[1])])' "$SD/m/rust-slicefs-16.jsonl"
check "rust-rows dry run: the step list" 0 "dry run: step default-warm: rust-matrix.sh default-warm (10 min); rows to $SD-dry/m/rust-slicefs-16.jsonl" \
  $PENV PROFILE_DRY_RUN=1 STUB_LOG="$SG" SCCACHE_REF_BIN="$T/stock-sccache" PROFILE_ROOT="$SR-dry" PROFILE_DOCS="$SD-dry" PROFILE_MATRIX_DOCS="$SD-dry/m" "$BASH" "$SP" rust-rows
has "rust-rows dry run: the default-cold minutes" "dry run: step default-cold: rust-matrix.sh default-cold (30 min)"
hasnt "rust-rows dry run: no work folder" "$SR-dry"
hasnt "rust-rows dry run: no rows" "$SD-dry"
check "rust-rows without SCCACHE_REF_BIN refuses" 1 "rust-rows needs SCCACHE_REF_BIN" \
  $PENV -u SCCACHE_REF_BIN STUB_LOG="$SG" PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" PROFILE_MATRIX_DOCS="$SD/m" "$BASH" "$SP" rust-rows

# --- plan 16-03: profile.sh warm-abseil (the DIR-08 pairs) in the stub tree ---
# wa_root ROOT MDOCS ARM: in ROOT/c-abseil the three markers of c-verify, the marker of the c-rows
# step sccache-ref-cold and the file sccache-ref-cold.done; in MDOCS/cpp-abseil-16.jsonl the fill
# row (5 direct entries) and the stock fill row with the arm ARM.
wa_root() {
  crows_root "$1" abseil
  : >"$1/c-abseil/step-sccache-ref-cold.copied"
  : >"$1/c-abseil/sccache-ref-cold.done"
  mkdir -p "$2"
  printf '{"driver_step": "cold", "project": "abseil", "slicecache": {"direct_puts": 5}}\n' >"$2/cpp-abseil-16.jsonl"
  printf '{"driver_step": "sccache-ref-cold", "project": "abseil", "arm": "%s"}\n' "$3" >>"$2/cpp-abseil-16.jsonl"
}
waenv() { $PENV SCCACHE_REF_BIN="$T/stock-sccache" ABSEIL_COMMIT=c0 "$@"; }
WA_SC='{"direct_hits": 5, "direct_misses_no_entry": 0, "direct_misses_changed": 0, "direct_misses_fault": 0}'
stub wa0
check "warm-abseil dry run with no c-verify markers refuses" 1 "step-cold.copied" \
  waenv PROFILE_DRY_RUN=1 STUB_LOG="$SG" PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" PROFILE_MATRIX_DOCS="$SD/m" "$BASH" "$SP" warm-abseil
hasnt "warm-abseil dry run refused: no work folder" "$SR"
check "warm-abseil without SCCACHE_REF_BIN refuses" 1 "warm-abseil needs SCCACHE_REF_BIN" \
  $PENV -u SCCACHE_REF_BIN ABSEIL_COMMIT=c0 PROFILE_DRY_RUN=1 STUB_LOG="$SG" PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" PROFILE_MATRIX_DOCS="$SD/m" "$BASH" "$SP" warm-abseil
check "warm-abseil without ABSEIL_COMMIT refuses" 1 "warm-abseil needs ABSEIL_COMMIT" \
  $PENV -u ABSEIL_COMMIT SCCACHE_REF_BIN="$T/stock-sccache" PROFILE_DRY_RUN=1 STUB_LOG="$SG" PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" PROFILE_MATRIX_DOCS="$SD/m" "$BASH" "$SP" warm-abseil
stub wa1
wa_root "$SR" "$SD/m" "plain sccache (default)"
check "warm-abseil dry run: pair 1 ab" 0 "pair 1 ORDER=ab" \
  waenv PROFILE_DRY_RUN=1 STUB_LOG="$SG" PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" PROFILE_MATRIX_DOCS="$SD/m" "$BASH" "$SP" warm-abseil
has "warm-abseil dry run: run order" "warm then sccache-ref-warm"
has "warm-abseil dry run: rows file" "abseil-warm-16.jsonl"
hasnt "warm-abseil dry run: no pair marker" "$SR/c-abseil/pair1.started"
hasnt "warm-abseil dry run: no gate call" "$SG/gate-calls"
hasnt "warm-abseil dry run: no rows" "$SD/abseil-warm-16.jsonl"
rm -f "${SR:?}/c-abseil/sccache-ref-cold.done"
check "warm-abseil without sccache-ref-cold.done refuses" 1 "sccache-ref-cold.done" \
  waenv PROFILE_DRY_RUN=1 STUB_LOG="$SG" PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" PROFILE_MATRIX_DOCS="$SD/m" "$BASH" "$SP" warm-abseil
: >"$SR/c-abseil/sccache-ref-cold.done"
rm -f "${SR:?}/c-abseil/step-sccache-ref-cold.copied"
check "warm-abseil without the c-rows step sccache-ref-cold refuses" 1 "step-sccache-ref-cold.copied" \
  waenv PROFILE_DRY_RUN=1 STUB_LOG="$SG" PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" PROFILE_MATRIX_DOCS="$SD/m" "$BASH" "$SP" warm-abseil
stub wa2
wa_root "$SR" "$SD/m" "sccache"
check "warm-abseil with a stock fill row of arm sccache refuses" 1 "plain sccache (default)" \
  waenv PROFILE_DRY_RUN=1 STUB_LOG="$SG" PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" PROFILE_MATRIX_DOCS="$SD/m" "$BASH" "$SP" warm-abseil
stub wa3
wa_root "$SR" "$SD/m" "plain sccache (default)"
printf '{"driver_step": "cold", "project": "abseil", "slicecache": {"direct_puts": 0}}\n' >>"$SD/m/cpp-abseil-16.jsonl"
check "warm-abseil with a fill of 0 direct entries refuses" 1 "direct_puts" \
  waenv PROFILE_DRY_RUN=1 STUB_LOG="$SG" PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" PROFILE_MATRIX_DOCS="$SD/m" "$BASH" "$SP" warm-abseil
stub wa4
wa_root "$SR" "$SD/m" "plain sccache (default)"
check "warm-abseil stub: pair 1 gives DIR-08 met" 0 "verdict: DIR-08 met" \
  waenv STUB_LOG="$SG" STUB_SLICECACHE="$WA_SC" PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" PROFILE_MATRIX_DOCS="$SD/m" "$BASH" "$SP" warm-abseil
check "warm-abseil stub: the arm steps (ab)" 0 "warm sccache-ref-warm" paste -sd ' ' "$SG/arm-calls"
line "warm-abseil stub: only the two arms" "warm sccache-ref-warm"
check "warm-abseil stub: the env of both arms" 0 "2" \
  grep -c 'DIRECT=unset VERIFY=unset STORE_LIMIT=default REF_DEFAULT=1 WARM_RUNS=1 PROFILE=0 PROJECT=abseil ' "$SG/arm-env"
SRP="$(cd "$SR" && pwd -P)"
cp "$SG/arm-work" "$OUT"
line "warm-abseil stub: the slicecache arm in the abseil work folder" "warm $SRP/c-abseil"
line "warm-abseil stub: the stock arm in the abseil work folder" "sccache-ref-warm $SRP/c-abseil"
check "warm-abseil stub: the pair gate, then one gate per arm" 0 "20 10 10" paste -sd ' ' "$SG/gate-calls"
check "warm-abseil stub: two pair rows" 0 "2" grep -c . "$SD/abseil-warm-16.jsonl"
check "warm-abseil stub: the slicecache row first" 0 "1 slicecache ab warm-abseil" \
  field "$SD/abseil-warm-16.jsonl" 1 '"%s %s %s %s" % (r["pair_n"], r["pair_arm"], r["pair_order"], r["pair_mode"])'
check "warm-abseil stub: the stock row second" 0 "1 reference ab warm-abseil" \
  field "$SD/abseil-warm-16.jsonl" 2 '"%s %s %s %s" % (r["pair_n"], r["pair_arm"], r["pair_order"], r["pair_mode"])'
check "warm-abseil stub: the verdict file" 0 "verdict: DIR-08 met" cat "$SR/c-abseil/verdict-pair1.txt"
check "warm-abseil stub: no row in the matrix file" 0 "2" grep -c . "$SD/m/cpp-abseil-16.jsonl"
check "warm-abseil stub: a second call refuses" 1 "the stop rule says stop" \
  waenv STUB_LOG="$SG" STUB_SLICECACHE="$WA_SC" PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" PROFILE_MATRIX_DOCS="$SD/m" "$BASH" "$SP" warm-abseil
check "warm-abseil stub: a second call runs no arm" 0 "2" grep -c . "$SG/arm-calls"
stub wa5
wa_root "$SR" "$SD/m" "plain sccache (default)"
check "warm-abseil stub: 4 direct hits of 5 entries is not usable" 0 "next: pair 2 ORDER=ba" \
  waenv STUB_LOG="$SG" STUB_SLICECACHE='{"direct_hits": 4}' PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" PROFILE_MATRIX_DOCS="$SD/m" "$BASH" "$SP" warm-abseil
has "warm-abseil stub, 4 hits: the reason" "not usable: direct hits below 90% of the fill entries (4 of 5)"
check "warm-abseil stub, pair 2: ba" 0 "verdict: DIR-08 met" \
  waenv STUB_LOG="$SG" STUB_SLICECACHE="$WA_SC" PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" PROFILE_MATRIX_DOCS="$SD/m" "$BASH" "$SP" warm-abseil
check "warm-abseil stub, pair 2: the stock arm first" 0 "warm sccache-ref-warm sccache-ref-warm warm" paste -sd ' ' "$SG/arm-calls"

# --- plan 16-03: the verify verdict at the end of c-verify, and the mode smoke-16 ---
stub cvv
check "c-verify stub: ends with the verify verdict" 0 "verify: pass" \
  $PENV STUB_LOG="$SG" STUB_SLICECACHE='{"direct_puts": 4, "verify_checks": 4}' PROJECT=sqlite PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" PROFILE_MATRIX_DOCS="$SD/m" "$BASH" "$SP" c-verify
has "c-verify stub: the coverage line" "coverage: 4 of 4 direct entries checked (100.0%)"
check "c-verify stub: the verdict file ends with the verdict" 0 "verify: pass" tail -n 1 "$SR/c-sqlite/verify-verdict.txt"
check "c-verify stub: the verdict file has the fill line" 0 "fill: direct_puts 4" cat "$SR/c-sqlite/verify-verdict.txt"
stub cvm
check "c-verify stub: a mismatch does not fail the mode" 0 "verify: mismatch" \
  $PENV STUB_LOG="$SG" STUB_SLICECACHE='{"direct_puts": 4, "verify_checks": 4, "verify_mismatches": 1}' PROJECT=sqlite PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" PROFILE_MATRIX_DOCS="$SD/m" "$BASH" "$SP" c-verify
has "c-verify stub, a mismatch: the default switch waits" "the default switch waits"
check "c-verify stub, a mismatch: the verdict file" 0 "verify: mismatch" tail -n 1 "$SR/c-sqlite/verify-verdict.txt"
check "c-verify dry run: no verdict" 0 "dry run: step cold" \
  $PENV PROFILE_DRY_RUN=1 STUB_LOG="$SG" PROJECT=sqlite PROFILE_ROOT="$SR-dry" PROFILE_DOCS="$SD-dry" PROFILE_MATRIX_DOCS="$SD-dry/m" "$BASH" "$SP" c-verify
cp "$OUT" "$T/cvdry.out"
check "c-verify dry run: no verify line" 1 - grep -q "^verify:" "$T/cvdry.out"
hasnt "c-verify dry run: no work folder (with the verdict)" "$SR-dry"

stub s16d
check "smoke-16 dry run refuses" 1 "PROFILE_DRY_RUN=1 works only in the pair modes" \
  $PENV PROFILE_DRY_RUN=1 STUB_LOG="$SG" SCCACHE_REF_BIN="$T/stock-sccache" PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" PROFILE_MATRIX_DOCS="$SD/m" "$BASH" "$SP" smoke-16
hasnt "smoke-16 dry run: no work folder" "$SR"
check "smoke-16 without SCCACHE_REF_BIN refuses" 1 "smoke-16 needs SCCACHE_REF_BIN" \
  $PENV -u SCCACHE_REF_BIN STUB_LOG="$SG" PATH="$T/ccbin:$PATH" PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" PROFILE_MATRIX_DOCS="$SD/m" "$BASH" "$SP" smoke-16
check "smoke-16 with ccache 4.13.0 refuses" 1 "ccache version 4.13.0" \
  $PENV PATH="$T/ccbad:$PATH" SCCACHE_REF_BIN="$T/stock-sccache" STUB_LOG="$SG" PROFILE_ROOT="$SR" PROFILE_DOCS="$SD" PROFILE_MATRIX_DOCS="$SD/m" "$BASH" "$SP" smoke-16
hasnt "smoke-16 refusals: no gate call" "$SG/gate-calls"
# A stub run of all Phase 16 paths, with a stub cargo and a stub ccache. The root has 51
# characters, as $HOME/slicecache-measure/profile-16 of plan 16-04 on this Mac: the run folder then
# has 78 characters, and the longest socket path (r/sccache-default.sock) 101.
stub s16
PSRP="$(cd "$PSR" && pwd -P)"
S16ROOT="$PSRP/$(printf '%*s' $((51 - ${#PSRP} - 1)) '' | tr ' ' x)"
check "smoke-16 stub: ends with the rows files" 0 "smoke-16 rows:" \
  $PENV PATH="$T/fakebin:$T/ccbin:$PATH" STUB_LOG="$SG" SCCACHE_REF_BIN="$T/stock-sccache" \
  STUB_SLICECACHE='{"direct_puts": 5, "direct_hits": 5, "verify_checks": 5}' PROFILE_ROOT="$S16ROOT" \
  PROFILE_DOCS="$SD" PROFILE_MATRIX_DOCS="$SD/m" "$BASH" "$SP" smoke-16
has "smoke-16 stub: the verify verdict" "verify: pass"
has "smoke-16 stub: the pair verdict" "verdict: DIR-08 met"
check "smoke-16 stub: the arm steps in order" 0 \
  "cold warm folder warm sccache-ref-cold ccache-ref-cold sccache-ref-warm ccache-ref-warm warm sccache-ref-warm cold default-cold warm default-warm" \
  paste -sd ' ' "$SG/arm-calls"
line "smoke-16 stub: no other step" \
  "cold warm folder warm sccache-ref-cold ccache-ref-cold sccache-ref-warm ccache-ref-warm warm sccache-ref-warm cold default-cold warm default-warm"
S16RUN="$(ls -d "$S16ROOT"/smoke-16/run-* 2>/dev/null | sed -n 1p)"
check "smoke-16 stub: the root has 51 characters" 0 "51" printf '%s\n' "${#S16ROOT}"
check "smoke-16 stub: at most EXPECT_SMOKE minutes per step (10 for the pair gate)" 0 "10" sh -c 'sort -n "$1" | tail -n 1' _ "$SG/gate-calls"
check "smoke-16 stub: the verify verdict file" 0 "verify: pass" tail -n 1 "$S16RUN/c/verify-verdict.txt"
check "smoke-16 stub: the pair rows" 0 "2" grep -c . "$S16RUN/c/pair.jsonl"
check "smoke-16 stub: the matrix rows (fill and 5 c-rows steps)" 0 "6" grep -c . "$S16RUN/c/matrix.jsonl"
check "smoke-16 stub: the verify rows" 0 "2" grep -c . "$S16RUN/c/verify.jsonl"
check "smoke-16 stub: the rust rows" 0 "4" grep -c . "$S16RUN/r/matrix.jsonl"
sed -n 9,10p "$SG/arm-env" >"$T/s16-pair-env"
check "smoke-16 stub: the pair arms with DIRECT=true, REF_DEFAULT=1, WARM_RUNS=1, STORE_LIMIT=default, PROFILE=0" 0 "2" \
  grep -c 'DIRECT=true VERIFY=unset STORE_LIMIT=default REF_DEFAULT=1 WARM_RUNS=1 PROFILE=0 PROJECT=tiny ' "$T/s16-pair-env"
sed -n 11,14p "$SG/arm-env" >"$T/s16-rust-env"
check "smoke-16 stub: the rust steps with NO_TESTS=1 and the stock sccache" 0 "4" grep -c 'PROFILE=0 .*NO_TESTS=1 PLAIN_SCCACHE=set' "$T/s16-rust-env"
cp "$SG/arm-work" "$OUT"
line "smoke-16 stub: the c steps in the c folder of the run" "cold $S16RUN/c"
line "smoke-16 stub: the rust steps in the rust folder of the run" "default-warm $S16RUN/r"
hasnt "smoke-16 stub: nothing in the docs folders" "$SD"

# --- the rm rule of the project (WR-03 of the Phase 15 review) ---
# Each rm argument that starts with a variable uses the ${VAR:?} form (or ${VAR:+...}), so an
# empty variable cannot make the path start at /.
check "rm with a variable uses the \${VAR:?} form in scripts/measure" 0 - perl -ne '
  if (/\brm\s+-\w+\s(.*)/) {
    $r = $1; $r =~ s/\$\{\w+:\?\}//g; $r =~ s/\$\{\w+:\+[^}]*\}//g; $r =~ s/\\\$//g;
    print "$ARGV:$.: $_" if $r =~ /(^|[\s"])\$\{?\w/;
  }
  close ARGV if eof' "$HERE"/*.sh

exit "$FAILED"
