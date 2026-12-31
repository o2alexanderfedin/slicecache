#!/usr/bin/env bash
# The Rust matrix: `cargo build --locked --workspace --all-targets` of SliceFS (a clone of tag
# SLICEFS_TAG) with no cache, with slicecache (our sccache as RUSTC_WRAPPER) and with stock sccache.
#   WORK=/path/to/work [PLAIN_SCCACHE=/path/to/stock/sccache] rust-matrix.sh STEP...
# Steps (each build runs one time):
#   nocache       a build with no wrapper
#   cold          slicecache: empty store, fresh target folder
#   warm          slicecache: fresh target folder, the same folder again; then the tests
#   folder        slicecache: a git worktree of the same commit at another path; then the tests
#   plain-cold, plain-warm, plain-folder   the same with stock sccache: SCCACHE_DIR, an empty
#                 SCCACHE_CONF and SCCACHE_SERVER_UDS in WORK, SCCACHE_BASEDIRS = the folder root
#   default-cold, default-warm, default-folder   stock sccache out of the box: as plain, but with
#                 no SCCACHE_BASEDIRS and the default cache size; its own SCCACHE_DIR and socket
#   serve, unserve, peer   two machines, through `cmake-peer.sh rust-peer` (as in cmake-front.sh)
#   edit          (plan 15-09) after cold, in the slicecache arm, with the source, target folder
#                 and store of cold (it removes neither): one fixed comment line is appended to the
#                 source file of the largest workspace member (lib.sh edit_file), then a rebuild
#                 and the revert of the line. The row has edit_file and compiled_units (the
#                 "Compiling" lines of the log); the step fails when the rebuild compiled as many
#                 units as the cold build, and when the store or the target folder is gone after it.
#   nocache-edit  after edit: a full no-cache base build (row nocache-base), then the same edit,
#                 rebuild, revert and check with no wrapper (row nocache-edit); then the target
#                 folder is removed. Run edit first: this base build replaces the target of cold.
#   toolchain     print the rustc and cargo versions as one line
# Each build appends one JSON row to WORK/runs.jsonl. The CPU time is the build command plus the
# cache server, which runs in the foreground of /usr/bin/time and starts fresh for each build.
# The disk bytes are `du -sk` of the store or of SCCACHE_DIR after the server stops. Each build
# runs with JOBS jobs (default 4) at nice NICE (default 15); the tests too (-j and --test-threads).
# The target folder is in the folder of each build, so the root of the folder covers it.
# Each folder step counts the rustc outputs in target/debug of the second folder that hold the path
# of the first folder (path_gate_objects), and as a control those that hold the path of the second.
# Each row has load_before, load_after (the three load averages), load (the first value after),
# load_mean (the mean of the two 1-minute values), valid and invalid_reasons: the reasons of
# lib.sh `load_rule JOBS NICE load_mean` (the pair check of two arms is in the driver,
# profile.sh) and, in profile mode, the "profile:" reasons. NO_TESTS=1: warm runs no tests (the row has "tests": null).
# Profile mode (plan 11-05), PROFILE=1 with EXPECT_MIN, the same names and files as in
# cmake-front.sh: each build keeps its raw inputs in WORK/raw/<step>-<UTC time> (never cleared):
# the server log (SCCACHE_LOG=PROFILE_LOG), the stage records (SLICECACHE_TIMINGS, slicecache
# arm), the client times (RUSTC_WRAPPER=RAW/bin/sccache, a link to client-time.sh, with
# CLIENT_TIME_PROG = the sccache of the arm), the time, stats and load files, the own CPU of the server (ps cputime just before it
# stops), the sample (SAMPLE_SECS > 0, SAMPLE_AT s after the start) and profile-cmd.txt. The
# profile-build JSON goes into the row as "profile" (null with "profile: tool failed" when the
# tool fails).
# In profile mode every arm uses the wrapper link, also nocache (plan 15-03, RUST-02): there
# CLIENT_TIME_PROG is not set, so client-time.sh runs rustc (and the C compiler of the cc crate)
# itself, and both arms of a pair pay the same wrapper cost. The no-cache row has a profile with
# the build CPU and the client CPU, which is the rustc CPU; it has no server log, server time,
# own CPU, stage records, stats or sample, and profile-build gets only the inputs that exist.
# The gate (all modes and arms): measure_gate EXPECT_MIN --no-wait (EXPECT_MIN default 60) runs
# just before each timed build; a refusal writes WORK/gate-refused.txt and stops the script.
# After the build, measure_overrun checks the clock again (WORK/gate-overrun.txt, no further
# build).
# Knobs of plan 16-01 (D8), as in cmake-front.sh, checked before any folder is made: DIRECT (empty,
# true or false) writes `direct_mode = <value>` into WORK/config.toml, VERIFY (empty or true; true
# needs DIRECT=true) writes `verify_direct = true`, STORE_LIMIT (empty or default) with default
# leaves SLICECACHE_MAX_STORE_BYTES of the slicecache arm unset (the store limit of the binary;
# empty: 200 GiB). Each row of the slicecache arm records direct_setting ("default", "true" or
# "false"), verify_direct (true or false) and store_limit (bytes, or "default").
set -euo pipefail
JOBS=${JOBS:-4}
NICE=${NICE:-15}
nice_now=$(ps -o nice= -p $$ | tr -d ' ')
if [ "${nice_now:-0}" -lt "$NICE" ]; then
  exec nice -n $((NICE - ${nice_now:-0})) bash "$0" "$@"
fi
here=$(cd "$(dirname "$0")" && pwd -P)
repo=$(cd "$here/../.." && pwd -P)
# shellcheck source=lib.sh
. "$here/lib.sh"
[ $# -gt 0 ] || die "usage: WORK=... $0 nocache cold warm folder plain-cold plain-warm plain-folder default-cold default-warm default-folder edit nocache-edit"

# ---------------------------------------------------------------- guards
: "${WORK:?WORK must name the work folder}"
WORK=$(phys_any "$WORK")
[ "$WORK" != / ] && [ "$WORK" != "$(phys "$HOME")" ] || die "WORK must not be / or HOME"
path_within "$WORK" "$repo" && die "WORK $WORK lies in the repo $repo"
for owner in "$HOME/projects" "$HOME/Library/Caches" "$HOME/.local/share/slicecache" "$HOME/.cache" \
  "$HOME/.ccache" "$HOME/.cargo"; do
  o=$(phys_any "$owner")
  path_within "$WORK" "$o" && die "WORK $WORK lies in $o, which belongs to the owner"
done
# ---------------------------------------------------------------- knobs (plan 16-01, D8)
DIRECT=${DIRECT:-}
VERIFY=${VERIFY:-}
STORE_LIMIT=${STORE_LIMIT:-}
case "$DIRECT" in "" | true | false) ;; *) die "DIRECT must be empty, true or false, not '$DIRECT'" ;; esac
case "$VERIFY" in "" | true) ;; *) die "VERIFY must be empty or true, not '$VERIFY'" ;; esac
[ "$VERIFY" != true ] || [ "$DIRECT" = true ] ||
  die "VERIFY=true needs DIRECT=true (verify mode does nothing without direct mode)"
case "$STORE_LIMIT" in "" | default) ;; *) die "STORE_LIMIT must be empty or default, not '$STORE_LIMIT'" ;; esac
mkdir -p "$WORK/tmp" "$WORK/logs"
chmod 700 "$WORK"
safe_rm() { # a strict descendant of WORK, or nothing
  [ -e "$1" ] || return 0
  case "$(phys_any "$1")" in
    "$WORK"/*) rm -rf -- "${1:?}" ;;
    *) die "refusing to delete $1: not inside WORK $WORK" ;;
  esac
}

SCCACHE=${SCCACHE_BIN:-$repo/target/release/sccache}
# SLICECACHE_BIN is for these scripts only, not a setting of slicecache.
SLICECACHE=${SLICECACHE_BIN:-$repo/target/release/slicecache}
need_slicecache() { for b in "$SCCACHE" "$SLICECACHE"; do [ -x "$b" ] || die "missing program $b"; done; }
[ -x /usr/bin/time ] || die "/usr/bin/time is missing"
SLICECACHE_SHA=$(git -C "$repo" rev-parse HEAD)
SLICEFS_URL=${SLICEFS_URL:-https://github.com/o2alexanderfedin/slicefs.git}
SLICEFS_TAG=${SLICEFS_TAG:-v2.8.2}
export RUSTUP_TOOLCHAIN=${RUST_TOOLCHAIN:-1.100.1} # SliceFS has no rust-toolchain.toml; one for all

# ---------------------------------------------------------------- isolation
for v in $(env | sed -n 's/^\(SCCACHE_[A-Za-z0-9_]*\)=.*/\1/p; s/^\(CCACHE_[A-Za-z0-9_]*\)=.*/\1/p; s/^\(SLICECACHE_[A-Za-z0-9_]*\)=.*/\1/p'); do
  unset "$v"
done
unset GATE_TEST # the test hooks of measure_gate (lib.sh) are for test-lib.sh only
unset CARGO_TARGET_DIR CARGO_BUILD_JOBS RUSTFLAGS CARGO_ENCODED_RUSTFLAGS
export RUSTC_WRAPPER= CARGO_INCREMENTAL=0 TMPDIR=$WORK/tmp
# Profile mode (plan 11-05); read after the scrub: SCCACHE_LOG and SLICECACHE_TIMINGS are set per
# build, in WORK.
PROFILE=${PROFILE:-0}
PROFILE_LOG=${PROFILE_LOG:-warn,sccache::compiler=debug,sccache::server=debug}
SAMPLE_AT=${SAMPLE_AT:-120}
SAMPLE_SECS=${SAMPLE_SECS:-0}
NO_TESTS=${NO_TESTS:-0}
EXPECT_MIN=${EXPECT_MIN:-}
MEASURE=${MEASURE_BIN:-${MEASURE:-$repo/target/release/slicecache-measure}}
case "$PROFILE" in 0 | 1) ;; *) die "PROFILE must be 0 or 1" ;; esac
if [ "$PROFILE" = 1 ]; then
  case "$EXPECT_MIN" in "" | *[!0-9]*) die "PROFILE=1 needs EXPECT_MIN (the expected minutes of a build)" ;; esac
  for v in "$SAMPLE_AT" "$SAMPLE_SECS"; do
    case "$v" in "" | *[!0-9]*) die "SAMPLE_AT and SAMPLE_SECS must be whole numbers" ;; esac
  done
  [ -x "$MEASURE" ] || die "missing program $MEASURE"
fi
RAW=          # the raw folder of the current build (profile mode)
SERVER_REAL=  # the pid of the server itself (the child of the /usr/bin/time pid)
PROFILE_BUILD=0 # 1 while a timed build of profile mode runs (its server logs into RAW)
CUR_STEP=step
SRC=$WORK/src
F2=$WORK/second-folder # another length than src
T=$WORK/tmp
LOGS=$WORK/logs
ROWS=$WORK/runs.jsonl
: >"$WORK/config.toml" # no group key: nothing listens on the network
if [ -n "${PEER_KEY_FILE:-}" ]; then
  # The group key goes from the key file into the config file; both have mode 0600.
  [ -f "$PEER_KEY_FILE" ] || die "PEER_KEY_FILE $PEER_KEY_FILE is missing"
  (
    umask 077
    {
      printf 'group_key = "%s"\n' "$(tr -dc '0-9a-f' <"$PEER_KEY_FILE")"
      printf 'peer_port = %s\n' "${PEER_PORT:-47613}"
      printf 'mdns = true\n'
      printf 'peers = [%s]\n' "$(printf '%s' "${PEER_ADDRS:-}" | awk -F, '{for (i = 1; i <= NF; i++) if ($i != "") printf "%s\"%s\"", (n++ ? ", " : ""), $i}')"
    } >"$WORK/config.toml"
  )
fi
# The knobs, after the peer block (which writes the file again); fixed text only.
case "$DIRECT" in
  true) echo 'direct_mode = true' >>"$WORK/config.toml" ;;
  false) echo 'direct_mode = false' >>"$WORK/config.toml" ;;
esac
[ "$VERIFY" != true ] || echo 'verify_direct = true' >>"$WORK/config.toml"
if [ -z "$STORE_LIMIT" ]; then STORE_LIMIT_ROW=214748364800; else STORE_LIMIT_ROW=default; fi

ARM=none
ARM_LABEL=none # the arm in the rows
PROG=
arm_env() { # none | slicecache | sccache | sccache-default: the variables of one arm, and no others
  ARM=$1
  ARM_LABEL=$1
  unset SCCACHE_DIR SCCACHE_CONF SCCACHE_SERVER_UDS SCCACHE_BASEDIRS SCCACHE_CACHE_SIZE SCCACHE_IDLE_TIMEOUT
  case "$1" in
    none) PROG= ;;
    slicecache)
      need_slicecache
      PROG=$SCCACHE
      export SLICECACHE_STORE=$WORK/store SLICECACHE_SOCKET=$WORK/daemon.sock
      export SLICECACHE_CONFIG=$WORK/config.toml
      if [ -z "$STORE_LIMIT" ]; then
        export SLICECACHE_MAX_STORE_BYTES=214748364800
      else
        unset SLICECACHE_MAX_STORE_BYTES # the store limit of the binary
      fi
      if [ -n "${PEER_KEY_FILE:-}" ]; then export SLICECACHE_MDNS=true; else export SLICECACHE_MDNS=false; fi
      # Our sccache sets SCCACHE_BASEDIRS for each compile; it never reads these two.
      export SCCACHE_CONF=$WORK/none.toml SCCACHE_DIR=$WORK/fork-unused SCCACHE_IDLE_TIMEOUT=0
      ;;
    sccache)
      PROG=${PLAIN_SCCACHE:?PLAIN_SCCACHE must name the stock sccache}
      : >"$WORK/sccache-empty.toml"
      export SCCACHE_DIR=$WORK/sccache-dir SCCACHE_CONF=$WORK/sccache-empty.toml
      export SCCACHE_SERVER_UDS=$WORK/sccache.sock SCCACHE_CACHE_SIZE=200G SCCACHE_IDLE_TIMEOUT=0
      ;;
    sccache-default) # the same server code; no SCCACHE_BASEDIRS (see build) and no cache size
      ARM=sccache
      ARM_LABEL="plain sccache (default)"
      PROG=${PLAIN_SCCACHE:?PLAIN_SCCACHE must name the stock sccache}
      : >"$WORK/sccache-empty.toml"
      export SCCACHE_DIR=$WORK/sccache-default-dir SCCACHE_CONF=$WORK/sccache-empty.toml
      export SCCACHE_SERVER_UDS=$WORK/sccache-default.sock SCCACHE_IDLE_TIMEOUT=0
      ;;
  esac
  [ ${#WORK} -lt 90 ] || die "WORK is too long for a socket path"
}
cache_dir() { case "$ARM" in slicecache) echo "$WORK/store" ;; sccache) echo "$SCCACHE_DIR" ;; *) echo "" ;; esac; }

# ---------------------------------------------------------------- server
SERVER_PID=
server_alive() {
  case "$ARM" in
    slicecache) "$SLICECACHE" stats --json >/dev/null 2>&1 ;;
    sccache) [ -S "$SCCACHE_SERVER_UDS" ] ;;
    *) return 1 ;;
  esac
}
server_stop() {
  [ -n "$PROG" ] || return 0
  "$PROG" --stop-server >/dev/null 2>&1 || true
  if [ -n "$SERVER_PID" ]; then wait "$SERVER_PID" 2>/dev/null || true; fi
  SERVER_PID=
  local i=0
  while [ "$ARM" = slicecache ] && server_alive; do
    i=$((i + 1))
    [ $i -le 30 ] || die "the server on $SLICECACHE_SOCKET does not stop"
    sleep 1
  done
  [ "$ARM" != sccache ] || rm -f "${SCCACHE_SERVER_UDS:?}"
}
server_start() { # time-file: a fresh server in the foreground of /usr/bin/time
  local i=0
  server_stop
  [ "$ARM" != sccache ] || rm -f "${SCCACHE_SERVER_UDS:?}"
  SERVER_REAL=
  if [ "$PROFILE_BUILD" = 1 ] && [ "$ARM" = slicecache ]; then
    SCCACHE_LOG=$PROFILE_LOG SLICECACHE_TIMINGS=$RAW/timings.jsonl SCCACHE_START_SERVER=1 \
      SCCACHE_NO_DAEMON=1 /usr/bin/time -p -o "$1" "$PROG" >"$RAW/server.log" 2>&1 &
  elif [ "$PROFILE_BUILD" = 1 ]; then
    SCCACHE_LOG=$PROFILE_LOG SCCACHE_START_SERVER=1 SCCACHE_NO_DAEMON=1 \
      /usr/bin/time -p -o "$1" "$PROG" >"$RAW/server.log" 2>&1 &
  else
    SCCACHE_START_SERVER=1 SCCACHE_NO_DAEMON=1 /usr/bin/time -p -o "$1" "$PROG" >>"$LOGS/server-$ARM.out" 2>&1 &
  fi
  SERVER_PID=$!
  until server_alive; do
    i=$((i + 1))
    [ $i -le 120 ] || die "the $ARM server does not start (see $LOGS/server-$ARM.out or RAW/server.log)"
    sleep 0.5
  done
  # The server itself is the child of the /usr/bin/time process (a pid filter, not a text match).
  SERVER_REAL=$(pgrep -P "$SERVER_PID" 2>/dev/null | sed -n 1p || true)
  if [ "$PROFILE_BUILD" = 1 ]; then
    [ -n "$SERVER_REAL" ] || echo "warning: no server pid under $SERVER_PID; no own CPU and no sample" >&2
    printf '%s\n' "$SERVER_REAL" >"$RAW/server-pid.txt"
  fi
}
KEEP_SERVER=0
EDIT_FILE= # the source file (relative to SRC) that the edit loop changed and did not revert yet
EDIT_COPY=$WORK/tmp/edit-file.orig # its bytes before the edit, outside SRC
# edit_save FILE: keep a copy of SRC/FILE before the edit loop changes it.
edit_save() {
  cp "$SRC/$1" "$EDIT_COPY" || die "could not copy $SRC/$1 before the edit"
  EDIT_FILE=$1
}
# The revert writes back only the bytes of the copy, so other changes in the tree stay (a
# `git checkout` would remove each uncommitted change in the file). The file gets a new mtime
# on purpose: the target folder holds the outputs of the edit, so the next build there must
# compile that crate again; with the old mtime cargo would take those outputs as fresh.
edit_revert() {
  [ -n "$EDIT_FILE" ] || return 0
  if cp "$EDIT_COPY" "$SRC/$EDIT_FILE"; then
    rm -f "${EDIT_COPY:?}"
  else
    echo "warning: could not revert $SRC/$EDIT_FILE (its copy: $EDIT_COPY)" >&2
  fi
  EDIT_FILE=
}
# Also on a failure: first the revert of an edit, then the server stop.
trap 'edit_revert; [ "$KEEP_SERVER" = 1 ] || server_stop' EXIT
settle() { # slicecache: until the puts stay the same for 5 s
  local last=-1 now
  while :; do
    now=$("$SLICECACHE" stats --json 2>/dev/null | grep -oE '"puts": *[0-9]+' | grep -oE '[0-9]+$' || true)
    [ -n "$now" ] && [ "$now" != "$last" ] || return 0
    last=$now
    sleep 5
  done
}
wait_peer() {
  local i=0
  until [ "$(peer_field peers)" -ge 1 ]; do
    i=$((i + 1))
    [ $i -le 120 ] || die "no peer after 120 s"
    sleep 1
  done
}
peer_field() { "$SLICECACHE" stats --json 2>/dev/null | grep -oE "\"$1\": *[0-9]+" | grep -oE '[0-9]+$' || echo 0; }

# ---------------------------------------------------------------- source
src_prepare() {
  if [ ! -d "$SRC/.git" ]; then
    git clone -q "$SLICEFS_URL" "$SRC"
  fi
  git -C "$SRC" -c advice.detachedHead=false checkout -qf "$SLICEFS_TAG"
  (cd "$SRC" && CARGO_TARGET_DIR=$SRC/target cargo fetch --locked -q)
}
host_load() {
  if [ "${HOST_LOAD:-}" = orb ] && command -v mac >/dev/null 2>&1; then
    mac uptime 2>/dev/null | sed 's/.*load average[s]*: //' || true
  fi
}
toolchain_text() { { rustc -V; cargo -V; uname -sm; } | tr '\n' ';'; }

# build DIR NAME: the timed build in DIR with its target folder DIR/target; then the stats of the
# server, the server stopped (its time in $T/server-time) and the disk bytes of the cache.
# KEEP_TARGET=1: the target folder stays (it must exist), for the rebuild of the edit loop.
build() {
  local dir=$1 log=$LOGS/$2.log wrapper=$PROG sampler="" t0 hm0
  rm -f "${T:?}"/time "${T:?}"/server-time "${T:?}"/stats.json "${T:?}"/slicecache.json "${T:?}"/tests.json "${T:?}"/cache-kib
  rm -f "${T:?}"/profile.json "${T:?}"/raw.txt
  export CARGO_TARGET_DIR=$dir/target
  if [ "${KEEP_TARGET:-0}" = 1 ]; then
    [ -d "$CARGO_TARGET_DIR" ] || die "KEEP_TARGET=1 needs the target folder $CARGO_TARGET_DIR"
  else
    safe_rm "$CARGO_TARGET_DIR"
  fi
  if [ "$ARM_LABEL" = sccache ]; then export SCCACHE_BASEDIRS=$dir; fi
  RAW=
  PROFILE_BUILD=0
  SERVER_REAL= # set by server_start; a build with no server has none (no own CPU, no sample)
  unset CLIENT_TIME_PROG
  if [ "$PROFILE" = 1 ]; then
    RAW=$WORK/raw/$CUR_STEP-$(date -u +%Y%m%dT%H%M%SZ)
    [ ! -e "$RAW" ] || RAW=$RAW-$$-$RANDOM
    mkdir -p "$RAW/client-times"
    # The server parts (server log, stage records, own CPU, sample) exist only with a server.
    PROFILE_BUILD=1
    # Every arm, also no cache: client-time.sh records the CPU of each client call, so both arms
    # of a pair pay the same wrapper cost. The wrapper is a link named sccache: the cc crate
    # sends C compiles through RUSTC_WRAPPER only when the file stem of the wrapper is sccache,
    # so the profiled build is the same build as the matrix. With no PROG, client-time.sh runs
    # `rustc ...` (or the C compiler) itself.
    mkdir -p "$RAW/bin"
    ln -s "$here/client-time.sh" "$RAW/bin/sccache"
    wrapper=$RAW/bin/sccache
    export CLIENT_TIMES_DIR=$RAW/client-times
    [ -z "$PROG" ] || export CLIENT_TIME_PROG=$PROG
  fi
  [ -z "$PROG" ] || server_start "$T/server-time"
  [ "${PEER_WAIT:-0}" != 1 ] || wait_peer # before the timed build: each entry from the peer
  gate_now # every timed build, in all modes and arms
  uptime | sed 's/.*load average[s]*: //' >"$T/load-before"
  host_load >"$T/host-load-before"
  t0=$(date +%s)
  hm0=$(date +%H:%M)
  if [ "$PROFILE_BUILD" = 1 ] && [ "$SAMPLE_SECS" -gt 0 ] && [ -n "$SERVER_REAL" ]; then
    (
      sleep "$SAMPLE_AT"
      [ ! -e "$RAW/build.done" ] || exit 0 # the build ended first: no sample
      exec sample "$SERVER_REAL" "$SAMPLE_SECS" 1 -file "$RAW/sample.txt"
    ) >"$RAW/sample.out" 2>&1 &
    sampler=$!
  fi
  (cd "$dir" && RUSTC_WRAPPER=$wrapper /usr/bin/time -p -o "$T/time" \
    cargo build --locked --workspace --all-targets -j "$JOBS" >"$log" 2>&1) || { tail -40 "$log"; die "build $2 failed"; }
  gate_after_build "$hm0" "$t0" "$WORK/gate-overrun.txt" "rust-matrix.sh, step $CUR_STEP" || GATE_OVERRUN=1
  if [ -n "$sampler" ]; then
    # The build ended before SAMPLE_AT: end the wait of the sampler (its sleep, a child of the
    # sampler pid); the sampler then sees build.done and exits. Else wait for the sample.
    : >"$RAW/build.done"
    [ $(($(date +%s) - t0)) -ge "$SAMPLE_AT" ] || pkill -P "$sampler" 2>/dev/null || true
    wait "$sampler" 2>/dev/null || true
    [ -s "$RAW/sample.txt" ] || echo "no sample: the build ended before SAMPLE_AT=$SAMPLE_AT s" >"$RAW/sample.none"
  fi
  uptime | sed 's/.*load average[s]*: //' >"$T/load"
  host_load >"$T/host-load"
  if [ -n "$PROG" ]; then
    [ "$ARM" != slicecache ] || settle
    "$PROG" --show-stats --stats-format=json >"$T/stats.json"
    [ "$ARM" != slicecache ] || "$SLICECACHE" stats --json >"$T/slicecache.json"
    if [ "$PROFILE_BUILD" = 1 ] && [ -n "$SERVER_REAL" ]; then
      ps -o cputime= -p "$SERVER_REAL" 2>/dev/null | tr -d ' ' >"$RAW/server-own.txt" || true
    fi
    server_stop
    du -sk "$(cache_dir)" | awk '{print $1}' >"$T/cache-kib"
  fi
  PROFILE_BUILD=0
  unset CLIENT_TIME_PROG CLIENT_TIMES_DIR
  [ -z "$RAW" ] || profile_run
}

# gate_now: measure_gate just before a timed build; a refusal stops the script. After a build
# that ran into the quiet hours (gate_after_build wrote WORK/gate-overrun.txt), it refuses too.
GATE_OVERRUN=0
gate_now() {
  local out rc=0
  [ "$GATE_OVERRUN" != 1 ] || die "an earlier build ran into the quiet hours (see $WORK/gate-overrun.txt); no further build"
  out=$(measure_gate "${EXPECT_MIN:-60}" --no-wait) || rc=$?
  [ -z "$out" ] || printf '%s\n' "$out"
  if [ "$rc" != 0 ]; then
    {
      printf '%s\n' "$out"
      echo "time_utc: $(now_iso)"
      echo "script: rust-matrix.sh, step $CUR_STEP (not run)"
    } >"$WORK/gate-refused.txt"
    die "measure_gate refused the build of step $CUR_STEP (see $WORK/gate-refused.txt); no retry"
  fi
}

# profile_run: after the server stopped. Copies the inputs into RAW, writes profile-cmd.txt and
# runs profile-build into $T/profile.json. A tool failure leaves no $T/profile.json.
profile_run() {
  local own="" rc=0
  [ ! -e "$T/time" ] || cp "$T/time" "$RAW/build-time"
  [ ! -e "$T/server-time" ] || cp "$T/server-time" "$RAW/server-time"
  cp "$T"/stats.json "$T"/slicecache.json "$T"/load-before "$T"/load "$RAW"/ 2>/dev/null || true
  [ ! -s "$RAW/server-own.txt" ] || own=$(cat "$RAW/server-own.txt")
  # A build with no server (the no-cache arm) has no log, no server time, no own CPU and no
  # stage records: these inputs are left out, as in cmake-front.sh.
  set -- "$MEASURE" profile-build
  [ ! -e "$RAW/build-time" ] || set -- "$@" --build-time "$RAW/build-time"
  [ ! -e "$RAW/server.log" ] || set -- "$@" --log "$RAW/server.log"
  [ ! -e "$RAW/server-time" ] || set -- "$@" --server-time "$RAW/server-time"
  [ -z "$(ls -A "$RAW/client-times" 2>/dev/null)" ] || set -- "$@" --client-times "$RAW/client-times"
  [ -z "$own" ] || set -- "$@" --server-own "$own"
  [ ! -e "$RAW/timings.jsonl" ] || set -- "$@" --timings "$RAW/timings.jsonl"
  [ "$ARM" != slicecache ] || set -- "$@" --stats "$RAW/slicecache.json"
  [ ! -s "$RAW/sample.txt" ] || set -- "$@" --sample "$RAW/sample.txt"
  set -- "$@" --out "$RAW/profile.json"
  printf '%q ' "$@" | sed 's/ $//' >"$RAW/profile-cmd.txt"
  echo >>"$RAW/profile-cmd.txt"
  "$@" >"$RAW/profile.out" 2>&1 || rc=$?
  echo "${RAW#"$WORK"/}" >"$T/raw.txt"
  if [ "$rc" = 0 ] && [ -s "$RAW/profile.json" ]; then
    cp "$RAW/profile.json" "$T/profile.json"
  else
    echo "profile-build failed (exit $rc), see $RAW/profile.out; the row says profile: tool failed" >&2
  fi
}

# tests DIR NAME: cargo test of the workspace with the env of the build; its own server (not timed
# in the row). TESTS is the fixed set for all arms: the full suite of SliceFS takes far more than
# 10 minutes at 4 threads, so the default is the tests of five crates (about 5 minutes).
TESTS_DEFAULT="-p chunk-store -p metadata -p object-core -p pools -p prolly --tests"
tests() {
  local dir=$1 log=$LOGS/$2-tests.log rc=0 start end
  [ -z "$PROG" ] || server_start "$T/test-server-time"
  start=$(date +%s)
  # shellcheck disable=SC2086 # TESTS holds cargo arguments
  (cd "$dir" && RUSTC_WRAPPER=$PROG perl -e 'alarm shift; exec @ARGV' "${TEST_TIMEOUT:-1800}" \
    cargo test --locked ${TESTS:-$TESTS_DEFAULT} --no-fail-fast -j "$JOBS" -- --test-threads="$JOBS" >"$log" 2>&1) || rc=$?
  end=$(date +%s)
  server_stop
  python3 -I - "$log" "$rc" $((end - start)) "${TESTS:-$TESTS_DEFAULT}" >"$T/tests.json" <<'PY'
import json, re, sys
text = open(sys.argv[1], errors="replace").read()
n = {"passed": 0, "failed": 0, "ignored": 0}
for m in re.finditer(r"test result: \w+\. (\d+) passed; (\d+) failed; (\d+) ignored", text):
    n["passed"] += int(m.group(1)); n["failed"] += int(m.group(2)); n["ignored"] += int(m.group(3))
n["exit"] = int(sys.argv[2])
n["seconds"] = int(sys.argv[3])
n["set"] = sys.argv[4]
n["compiled"] = len(re.findall(r"^\s*Compiling ", text, re.M))
n["failed_tests"] = sorted(set(re.findall(r"^    (\S+)$", text.split("failures:")[-1], re.M)))[:50] if n["failed"] else []
print(json.dumps(n))
PY
  echo "tests $2: $(cat "$T/tests.json")"
}

# row STEP [key=value ...]: one JSON row from the files in T
row() {
  local step=$1 load_mean load_reasons
  shift
  load_mean=$(cat "$T/load-before" "$T/load" 2>/dev/null | tr ',' ' ' |
    awk 'NF { v[++n] = $1 } END { if (n == 2) printf "%.2f\n", (v[1] + v[2]) / 2 }')
  load_reasons=$(load_rule "$JOBS" "$(ps -o nice= -p $$ | tr -d ' ')" "${load_mean:-none}" | paste -sd '|' - || true)
  python3 -I - "$ROWS" "$T" "load_mean=$load_mean" "load_reasons=$load_reasons" "step=$step" "arm=$ARM_LABEL" "machine=${MACHINE:-mac}" \
    "platform=$(uname -s) $(uname -m)" "toolchain=$(toolchain_text)" "toolchain_peer=${TOOLCHAIN_PEER:-}" \
    "slicefs_tag=$SLICEFS_TAG" "slicefs_commit=$(git -C "$SRC" rev-parse HEAD)" \
    "slicecache_sha=$SLICECACHE_SHA" "program=$([ -z "$PROG" ] || "$PROG" --version)" \
    "time_utc=$(now_iso)" "jobs=$JOBS" "nice=$(ps -o nice= -p $$ | tr -d ' ')" \
    "direct_setting=${DIRECT:-default}" "verify_direct=${VERIFY:-false}" "store_limit=$STORE_LIMIT_ROW" "$@" <<'PY'
import json, os, sys
rows, tmp = sys.argv[1:3]
kv = dict(a.split("=", 1) for a in sys.argv[3:])
def text(name):
    p = os.path.join(tmp, name)
    return open(p).read().strip() if os.path.exists(p) else ""
def times(name):
    t = {}
    for line in text(name).splitlines():
        parts = line.split()
        if len(parts) == 2:
            t[parts[0]] = float(parts[1])
    return t
def jload(name):
    s = text(name)
    return json.loads(s) if s else None
r = {k: kv[k] for k in ("step", "arm", "machine", "platform", "toolchain", "slicefs_tag",
                        "slicefs_commit", "slicecache_sha", "program", "time_utc")}
r["jobs"] = int(kv["jobs"])
r["nice"] = int(kv["nice"]) if kv["nice"].lstrip("-").isdigit() else None
# The knobs of plan 16-01: rows of the slicecache arm only.
if kv["arm"] == "slicecache":
    r["direct_setting"] = kv.get("direct_setting") or "default"
    r["verify_direct"] = kv.get("verify_direct") == "true"
    sl = kv.get("store_limit", "")
    r["store_limit"] = int(sl) if sl.isdigit() else sl
b, s = times("time"), times("server-time")
r["wall"] = b.get("real")
r["cpu_build"] = round(b.get("user", 0) + b.get("sys", 0), 2)
r["cpu_server"] = round(s.get("user", 0) + s.get("sys", 0), 2)
r["cpu"] = round(r["cpu_build"] + r["cpu_server"], 2)
for key, name in (("load_before", "load-before"), ("load_after", "load"),
                  ("host_load_before", "host-load-before"), ("host_load_after", "host-load")):
    v = text(name)
    if v:
        r[key] = v.replace(",", " ").split()[:3]
# load: the 1-minute load after the build, as a number (the name of cmake-front.sh rows)
r["load"] = float(r["load_after"][0]) if r.get("load_after") else None
st = jload("stats.json")
if st:
    st = st.get("info", st)["stats"]
    count = lambda k: sum((st.get(k) or {}).get("counts", {}).values())
    r["hits"] = count("cache_hits")
    r["misses"] = count("cache_misses")
    r["not_cacheable"] = st.get("requests_not_cacheable", 0)
    r["compile_requests"] = st.get("compile_requests", 0)
    r["non_compile"] = st.get("requests_not_compile", 0)
    r["cache_errors"] = count("cache_errors")
    r["cache_write_errors"] = st.get("cache_write_errors", 0)
kib = text("cache-kib")
r["cache_bytes"] = int(kib) * 1024 if kib else None
sc = jload("slicecache.json")
if sc:
    r["slicecache"] = {k: sc.get(k) for k in ("entries", "entry_bytes", "disk_bytes", "bytes_received",
                                              "bytes_sent", "bytes_served_peers", "bad_chunks", "peers",
                                              "puts", "evicted", "refused", "errors")}
tests = jload("tests.json")
if tests:
    r["tests"] = tests
if kv.get("x_no_tests") == "1":
    r["tests"] = None
if kv.get("toolchain_peer"):
    r["toolchain_equal"] = kv["toolchain_peer"] == kv["toolchain"]
# The edit loop (plan 15-09): the edited file and the count of "Compiling" lines of the build.
if "edit_file" in kv:
    r["edit_file"] = kv["edit_file"]
if "compiled_units" in kv:
    r["compiled_units"] = int(kv["compiled_units"]) if kv["compiled_units"].isdigit() else None
for k, v in kv.items():
    if k.startswith("x_") and k != "x_no_tests":
        r[k[2:]] = int(v) if v.isdigit() else v
# The load rule of lib.sh (jobs, nice, a load value); the pair check is in the driver.
reasons = [x for x in kv.get("load_reasons", "").split("|") if x]
r["load_mean"] = float(kv["load_mean"]) if kv.get("load_mean") else None
raw = text("raw.txt")
if raw:  # profile mode (plan 11-05)
    r["raw"] = raw
    pf = jload("profile.json")
    if pf:
        r["profile"] = pf
        reasons.extend("profile: " + x for x in pf.get("invalid_reasons", []))
    else:
        r["profile"] = None
        reasons.append("profile: tool failed")
r["valid"] = not reasons
r["invalid_reasons"] = reasons
with open(rows, "a") as f:
    f.write(json.dumps(r, sort_keys=True) + "\n")
print("row", r["arm"], r["step"], "hits", r.get("hits"), "misses", r.get("misses"), "wall", r["wall"],
      "cpu", r["cpu"], "bytes", r["cache_bytes"], "tests", (tests or {}).get("passed"),
      "valid", r["valid"], reasons)
PY
}

# ---------------------------------------------------------------- steps
step_nocache() {
  arm_env none
  src_prepare
  build "$SRC" nocache
  row nocache
  safe_rm "$SRC/target"
}
step_cold() { # arm
  arm_env "$1"
  src_prepare
  server_stop
  safe_rm "$(cache_dir)"
  build "$SRC" "$1-cold"
  row cold
}
step_warm() { # arm
  arm_env "$1"
  [ -d "$(cache_dir)" ] || die "warm needs the cache of cold"
  build "$SRC" "$1-warm"
  if [ "$NO_TESTS" = 1 ]; then
    row warm "x_no_tests=1"
  else
    tests "$SRC" "$1-warm"
    row warm
  fi
  safe_rm "$SRC/target"
}
# The edit loop (plan 15-09). units_of LOG: the count of "Compiling" lines (one per package that
# cargo compiled); empty when LOG is missing.
units_of() { if [ -e "$1" ]; then grep -c '^ *Compiling ' "$1" || true; fi; }
EDIT_LINE='// slicecache edit-loop measurement'
# edit_rebuild NAME STEP BASE_LOG: the fixed line appended to the source file of the largest
# workspace member, a build NAME that keeps the target folder, the revert, the check that the
# rebuild compiled at least one unit and fewer units than the full build of BASE_LOG (a full
# rebuild would measure the wrong thing), and then the row STEP with edit_file and
# compiled_units.
edit_rebuild() {
  local name=$1 step=$2 base=$3 full units f
  full=$(units_of "$base")
  [ -n "$full" ] && [ "$full" -gt 0 ] || die "no Compiling lines in the log of the full build $base"
  f=$(edit_file "$SRC") || die "edit_file found no source file to edit in $SRC"
  [ -f "$SRC/$f" ] || die "edit_file gave $f, which is not a file in $SRC"
  edit_save "$f"
  printf '\n%s\n' "$EDIT_LINE" >>"$SRC/$f"
  KEEP_TARGET=1 build "$SRC" "$name"
  units=$(units_of "$LOGS/$name.log")
  edit_revert
  # Before the row: a rebuild of 0 units (the edited file is not in the build) or with no log is
  # no edit measurement, and neither is a full rebuild.
  [ -n "$units" ] || die "no log of the edit rebuild $LOGS/$name.log"
  [ "$units" -ge 1 ] || die "the edit rebuild compiled no unit: $f is not in the build"
  [ "$units" -lt "$full" ] ||
    die "the edit rebuild compiled every unit ($units of $full in $base): it measured a full build"
  row "$step" "edit_file=$f" "compiled_units=$units"
}
step_edit() { # after cold: the slicecache arm with the target folder and store of cold
  arm_env slicecache
  [ -d "$SRC/target" ] && [ -d "$WORK/store" ] || die "edit needs the target and store of a cold build"
  src_prepare
  edit_rebuild slicecache-edit edit "$LOGS/slicecache-cold.log"
  [ -d "$WORK/store" ] && [ -d "$SRC/target" ] || die "edit lost the store or the target"
}
step_nocache_edit() { # after edit: a full base build with no wrapper, then the same edit
  arm_env none
  src_prepare
  CUR_STEP=nocache-base
  build "$SRC" nocache-base
  row nocache-base "compiled_units=$(units_of "$LOGS/nocache-base.log")"
  CUR_STEP=nocache-edit
  edit_rebuild nocache-edit nocache-edit "$LOGS/nocache-base.log"
  safe_rm "$SRC/target"
}

# path_gate DIR FIRST SECOND [MAX_MTIME]: of the rustc outputs in DIR/target/debug (rlib, rmeta,
# dylib, so and programs, in deps/ and, with the build-dir layout of cargo 1.100, in build/*/*/out/;
# not the .d, .o and .a files), the count that holds the path FIRST, the count that holds the path
# SECOND (a control: the scan reads the files), and the count of files. With MAX_MTIME (epoch
# seconds), only files not newer than it. Not fatal: "- - -" if the scan fails.
path_gate() {
  python3 -I - "$@" <<'PY' 2>>"$LOGS/path-gate.log" || echo "- - -"
import glob, os, sys
top = os.path.join(sys.argv[1], "target", "debug")
first, second = (os.fsencode(a.rstrip("/") + "/") for a in sys.argv[2:4])
limit = float(sys.argv[4]) if len(sys.argv) > 4 else None
dirs = [os.path.join(top, "deps")] + sorted(glob.glob(os.path.join(top, "build", "*", "*", "out")))
n_first = n_second = n = 0
for d in dirs:
    for name in sorted(os.listdir(d)) if os.path.isdir(d) else []:
        p = os.path.join(d, name)
        if not os.path.isfile(p) or os.path.islink(p):
            continue
        ext = os.path.splitext(name)[1]
        if ext not in (".rlib", ".rmeta", ".dylib", ".so") and not (ext == "" and os.access(p, os.X_OK)):
            continue
        if limit is not None and os.path.getmtime(p) > limit:
            continue
        data = open(p, "rb").read()
        n += 1
        if first in data:
            n_first += 1
            print("path of the first folder in", p, file=sys.stderr)
        n_second += second in data
if n == 0:
    sys.exit("no rustc outputs in " + top)
print(n_first, n_second, n)
PY
}
step_folder() { # arm: a git worktree of the same commit, at another path, with a fresh target
  arm_env "$1"
  [ -d "$(cache_dir)" ] || die "folder needs the cache of cold"
  [ ! -d "$F2" ] || git -C "$SRC" worktree remove --force "$F2"
  git -C "$SRC" worktree prune
  git -C "$SRC" worktree add -q --detach "$F2" "$(git -C "$SRC" rev-parse HEAD)"
  build "$F2" "$1-folder"
  local g
  g=$(path_gate "$F2" "$SRC" "$F2")
  echo "path gate $1: $g (first folder, second folder, files)"
  tests "$F2" "$1-folder"
  # shellcheck disable=SC2086 # three words
  set -- $g
  row folder "x_path_gate_objects=$1" "x_second_folder_path_objects=$2" "x_path_gate_files=$3"
  [ "${KEEP_FOLDER:-0}" != 1 ] || return 0
  git -C "$SRC" worktree remove --force "$F2"
  git -C "$SRC" worktree prune
}
step_serve() { # after cold: the store serves the peer, detached from this script
  arm_env slicecache
  [ -n "${PEER_KEY_FILE:-}" ] && [ -d "$WORK/store" ] || die "serve needs PEER_KEY_FILE and the store of cold"
  server_stop
  local detach= i=0
  ! command -v setsid >/dev/null 2>&1 || detach=setsid
  SCCACHE_START_SERVER=1 SCCACHE_NO_DAEMON=1 $detach nohup "$SCCACHE" >>"$LOGS/serve.out" 2>&1 </dev/null &
  echo $! >"$WORK/serve.pid"
  until server_alive; do
    i=$((i + 1))
    [ $i -le 60 ] || die "the serving server does not start (see $LOGS/serve.out)"
    sleep 0.5
  done
  KEEP_SERVER=1
  echo "serve: pid $(cat "$WORK/serve.pid"), entries $(peer_field entries)"
}
step_unserve() {
  arm_env slicecache
  echo "unserve: bytes_sent $(peer_field bytes_sent), peers $(peer_field peers)"
  server_stop
  if [ -s "$WORK/serve.pid" ]; then
    local pid i=0
    pid=$(cat "$WORK/serve.pid")
    while kill -0 "$pid" 2>/dev/null; do
      i=$((i + 1))
      [ $i -le 30 ] || die "the serving server $pid still runs"
      sleep 1
    done
    rm -f "${WORK:?}/serve.pid"
  fi
}
step_peer() { # an empty store; each entry comes from the peer
  arm_env slicecache
  [ -n "${PEER_KEY_FILE:-}" ] || die "peer needs PEER_KEY_FILE"
  src_prepare
  server_stop
  safe_rm "$WORK/store"
  PEER_WAIT=1 build "$SRC" peer # B: another path than the folder of A
  row peer
}

for s in "$@"; do
  echo "== $s ($(date -u +%H:%M:%S))"
  CUR_STEP=$s
  case "$s" in
    nocache) step_nocache ;;
    cold | warm | folder) "step_$s" slicecache ;;
    plain-cold | plain-warm | plain-folder) "step_${s#plain-}" sccache ;;
    default-cold | default-warm | default-folder) "step_${s#default-}" sccache-default ;;
    serve) step_serve ;;
    unserve) step_unserve ;;
    peer) step_peer ;;
    edit) step_edit ;;
    nocache-edit) step_nocache_edit ;;
    toolchain) toolchain_text && echo ;;
    *) die "unknown step '$s'" ;;
  esac
done
