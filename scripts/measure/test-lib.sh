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

exit "$FAILED"
