#!/usr/bin/env bash
# Measure a real CMake project through the linked sccache of slicecache (phase 8, CMEAS-01).
#   WORK=/path/to/work PROJECT=tiny|abseil|clang2rust|sqlite cmake-front.sh STEP...
# PROJECT=sqlite is not CMake: SQLite's configure (--disable-amalgamation) and make, target
# sqlite3d (the library as separate files plus the shell). make gets CC="<launcher> cc"; N is the
# number of compiler calls through the launcher in the build log.
# Steps, in this order when given together:
#   count     configure once (no cache) and count N, the C/C++ entries of compile_commands.json
#             (not for PROJECT=sqlite: there N comes from the log of a build)
#   cold      empty store, configure, build at commit c1
#   warm      clean target, build again in the same folder (WARM_RUNS times)
#   folder    a git worktree at c1 inside the first folder, configure, build, path gate
#   series    for each later commit c2..cN: checkout, clean target, build
#   nocache   a build with the launcher /usr/bin/env, no cache, in its own folder
#   serve     (two machines) start a detached server on the store of cold, for a peer; unserve stops it
#   peer      (two machines) PEER_RUNS times: delete the store, start the server, wait for a peer,
#             build in the first folder at c1 (each entry comes from the peer); then a row
#   local     (two machines) after peer: clean target, build again from the store that peer filled
#   toolchain print the compiler, cmake and package versions of this machine as one JSON line
#   ccache-ref  stock ccache as a reference: cold, warm (WARM_RUNS times) and folder, with its own
#             build folders, CCACHE_DIR and CCACHE_CONFIGPATH in WORK (rows with "arm": "ccache");
#             also as the single steps ccache-ref-cold, ccache-ref-warm and ccache-ref-folder
#   ccache-cold, ccache-warm, ccache-folder  (phase 9) ccache as the launcher, with slicecache as
#             its remote storage through the lines that `slicecache setup --ccache` writes (setup
#             runs with HOME in WORK). Rows have "kind": "ccache-helper", ccache's remote counters
#             and a "helper" object (plan 15-03): pid_found, cpu_s (ps cputime of the last helper
#             that started, read before the helpers stop), and the starts, exits, faults and at
#             most 5 fault_texts of the helper log since the build started (WORK as $WORK, HOME
#             as ~). In profile mode its profile has the record check (--stats), as the
#             slicecache arm has, and the log lines of the build are in RAW/helper.log
#   ccache-peer (two machines) PEER_RUNS times as peer, with the ccache arm: delete the store and
#             the ccache folder, start the server, wait for a peer, build in the first folder at c1
#   sccache-ref stock sccache (SCCACHE_REF_BIN) with a local disk cache: cold, warm (WARM_RUNS
#             times) and folder, with its own build folders, SCCACHE_DIR, empty SCCACHE_CONF and
#             SCCACHE_SERVER_UDS in WORK, SCCACHE_BASEDIRS = the root of the folder that is built
#             (rows with "arm": "sccache"); also as the single steps sccache-ref-cold, -warm and
#             -folder. These steps must be the only steps of a run (their variables stay set)
#   REF_DEFAULT=1  the ccache-ref and sccache-ref steps use the tool out of the box: an empty
#             config file, no base_dir, no SCCACHE_BASEDIRS, no map flag, no cache size, and the
#             arm names "plain ccache (default)" and "plain sccache (default)" in the rows. The
#             cache folder, the config file and the server socket stay in WORK
#   ident     a build with no cache in two folders (c1 and a git worktree), with the map flag of
#             the arms; the objects of the two folders must be equal (WORK/ident.json)
#   hits-fill (plan 11-05) as cold up to the configure (fresh store and build folder, c1), then
#             K = SAMPLE_K outputs of the default build (sorted, every m-th, m = floor(N / K)) go
#             to hits.txt (PUBLIC=0: private/hits.txt), and they are built with what they wait
#             for: row n = the cache compiles that ninja lists for them (more than K). In profile
#             mode EXPECT_MIN is the time of K compiles; the gate gets it scaled to n
#   hits-warm needs hits.txt and the store of hits-fill (or, with HITS_FROM_COLD=1, the store and
#             build folder of cold: the list is made then, SAMPLE_K=0 means all outputs); deletes
#             the K objects and builds them again with a fresh server; valid needs K hits, 0 misses
# Profile mode (plan 11-05, docs/measurements/profile.md), PROFILE=1, needs EXPECT_MIN (the
# expected minutes of each build, for measure_gate). Each build keeps its raw inputs in its own
# folder RAW = WORK/raw/<step>-<UTC time> (PUBLIC=0: WORK/private/raw/...), never cleared: the
# server log (SCCACHE_LOG=PROFILE_LOG, default warn,sccache::compiler=debug,sccache::server=debug),
# the stage records (SLICECACHE_TIMINGS, slicecache arm), the client times (the launcher is
# client-time.sh before the sccache of the arm), copies of the time, stats and load files, the
# own CPU of the server (ps cputime), the sample (SAMPLE_SECS > 0: `sample` of the server,
# SAMPLE_AT seconds after the build starts) and profile-cmd.txt, the exact profile-build command.
# Its JSON goes into the row as "profile" (null with "profile: tool failed" when the tool fails;
# "raw" names RAW so it can run again).
# The gate (all modes): measure_gate EXPECT_MIN --no-wait (EXPECT_MIN default 60) runs just
# before each timed build; a refusal writes WORK/gate-refused.txt and stops the script. After
# the build, measure_overrun checks the clock again (WORK/gate-overrun.txt, no further build). MEASURE (or
# MEASURE_BIN) names slicecache-measure.
# Load rule (lib.sh load_rule): each row has load_before, load (after) and load_mean (their mean);
# the reasons of `load_rule JOBS NICE load_mean` make it not valid. The pair check of two arms is
# done by the driver (profile.sh), not here.
# Each folder step also compares the objects of its second folder with those of its first folder.
# The map flag: -ffile-prefix-map=<root>=. is in the flags of the no-cache, ccache, sccache-ref
# and ccache+slicecache builds (not with REF_DEFAULT=1); the slicecache arm adds the same map
# itself (docs/cpp.md).
# Each build appends one JSON row to $WORK/runs.jsonl. CPU time is the build command plus the
# sccache server, which runs the compiles; the server is started fresh for each build. All work, store, server and logs are in
# WORK. The variables of the owner (sccache, ccache, slicecache, CMake launchers) are removed, and
# each configure names its launcher. The default sccache port 4226 is never started, checked or
# stopped. bash 3.2 and BSD tools (macOS), and GNU tools (Linux).
# Load: each build runs with JOBS jobs (default 4; ninja, cargo and ctest) and the whole script,
# with the server and the compilers, runs at nice NICE (default 15). Each row records both and
# the load average before and after the build.
# Two machines (cmake-peer.sh): PEER_KEY_FILE names a file of mode 0600 with the group key;
# the script writes it into the config file in WORK (mode 0600), never on a command line or in a
# row. PEER_PORT is the peer port, PEER_ADDRS a comma list of host:port, MACHINE a label of the
# machine in each row, TOOLCHAIN_PEER the toolchain line of the other machine (a row with
# another toolchain is invalid). HOST_LOAD=orb also records the load of the Mac (OrbStack `mac`).
# GTEST_DIR (abseil) puts googletest at a fixed path, outside the source tree.
# EXTRA_ROOTS becomes SLICECACHE_EXTRA_ROOTS of the builds (docs/cpp.md, a dependency outside the
# project), for example the GTEST_DIR folder; each row records the number of its entries.
# Knobs of plan 16-01 (D8), checked before any folder is made; another value stops the script:
#   DIRECT       empty (the default of the binary), true or false: true and false write the line
#                `direct_mode = <value>` into the config file of the sandbox (WORK/config.toml).
#   VERIFY       empty or true: true writes `verify_direct = true`. It needs DIRECT=true, because
#                verify mode does nothing without direct mode.
#   STORE_LIMIT  empty or default: empty exports SLICECACHE_MAX_STORE_BYTES (200 GiB, or the value
#                of the caller); default leaves it unset, so the store limit of the binary holds.
# Each slicecache row records direct_setting ("default", "true" or "false"), verify_direct (true
# or false) and store_limit (bytes, or "default"); a ccache+slicecache row records store_limit
# only. A row with verify_direct true is a verify row: it is never a speed row of the matrix.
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

PROJECT=${PROJECT:-tiny}
case "$PROJECT" in
  tiny | abseil | clang2rust | sqlite) ;;
  *) die "unknown PROJECT '$PROJECT' (tiny, abseil, clang2rust, sqlite)" ;;
esac
[ $# -gt 0 ] || die "usage: WORK=... PROJECT=$PROJECT $0 count cold warm folder series nocache"

# ---------------------------------------------------------------- knobs (plan 16-01, D8)
DIRECT=${DIRECT:-}
VERIFY=${VERIFY:-}
STORE_LIMIT=${STORE_LIMIT:-}
case "$DIRECT" in "" | true | false) ;; *) die "DIRECT must be empty, true or false, not '$DIRECT'" ;; esac
case "$VERIFY" in "" | true) ;; *) die "VERIFY must be empty or true, not '$VERIFY'" ;; esac
[ "$VERIFY" != true ] || [ "$DIRECT" = true ] ||
  die "VERIFY=true needs DIRECT=true (verify mode does nothing without direct mode)"
case "$STORE_LIMIT" in "" | default) ;; *) die "STORE_LIMIT must be empty or default, not '$STORE_LIMIT'" ;; esac

# ---------------------------------------------------------------- guards (D-06, D-03, D-12)
WORK=${WORK:-$HOME/slicecache-measure/cmake/$PROJECT}
WORK_GIVEN=$WORK # the logical spelling, for the path gate
case "$WORK_GIVEN" in /*) ;; *) WORK_GIVEN=$(pwd)/$WORK_GIVEN ;; esac
WORK=$(phys_any "$WORK")
home=$(phys "$HOME")
[ -n "$WORK" ] && [ "$WORK" != "/" ] || die "WORK must not be /"
[ "$WORK" != "$home" ] || die "WORK must not be HOME"
path_within "$WORK" "$repo" && die "WORK $WORK lies in the repo $repo"
main_repo=$(cd "$repo" && git rev-parse --path-format=absolute --git-common-dir 2>/dev/null || true)
if [ -n "$main_repo" ]; then
  main_repo=$(phys_any "$(dirname "$main_repo")")
  path_within "$WORK" "$main_repo" && die "WORK $WORK lies in the repo $main_repo"
fi
for owner in "$HOME/projects/clang2rust" "$HOME/Library/Caches" "$HOME/.local/share/slicecache" \
  "$HOME/.cache" "$HOME/.ccache" "$HOME/.cargo"; do
  o=$(phys_any "$owner")
  path_within "$WORK" "$o" && die "WORK $WORK lies in $o, which belongs to the owner"
  path_within "$o" "$WORK" && die "WORK $WORK holds $o, which belongs to the owner"
done
mkdir -p "$WORK"
chmod 700 "$WORK" # the socket of slicecache needs a private folder

# Remove PATH only when it is a strict descendant of WORK. Absent is fine.
safe_rm() {
  local t
  [ -n "${1:-}" ] || die "safe_rm: empty path"
  [ -e "$1" ] || [ -L "$1" ] || return 0
  t=$(phys_any "$1")
  case "$t" in
    "$WORK"/*) ;;
    *) die "refusing to delete $t: not inside WORK $WORK" ;;
  esac
  rm -rf -- "${t:?}"
}

free_gib() { df -Pk "$WORK" | awk 'NR==2 {printf "%d\n", $4 / 1048576}'; }
case "$PROJECT" in
  tiny) MIN_FREE_GIB=${MIN_FREE_GIB:-2} ;;
  sqlite) MIN_FREE_GIB=${MIN_FREE_GIB:-5} ;;
  abseil) MIN_FREE_GIB=${MIN_FREE_GIB:-20} ;;
  clang2rust) MIN_FREE_GIB=${MIN_FREE_GIB:-80} ;;
esac
need_space() {
  local f
  f=$(free_gib)
  [ "$f" -ge "$MIN_FREE_GIB" ] || die "only $f GiB free on the volume of $WORK (need $MIN_FREE_GIB GiB)"
}

# ---------------------------------------------------------------- binaries
SCCACHE=${SCCACHE_BIN:-$repo/target/release/sccache}
# SLICECACHE_BIN is for these scripts only, not a setting of slicecache.
SLICECACHE=${SLICECACHE_BIN:-$repo/target/release/slicecache}
MEASURE=${MEASURE_BIN:-${MEASURE:-$repo/target/release/slicecache-measure}}
SCCACHE_REF=${SCCACHE_REF_BIN:-} # stock sccache of the sccache-ref arm; read before SCCACHE_* go
REF_DEFAULT=${REF_DEFAULT:-0}    # 1: the reference arms out of the box (see the header)
for b in "$SCCACHE" "$SLICECACHE" "$MEASURE"; do
  [ -x "$b" ] || die "missing program $b (build with: RUSTC_WRAPPER= cargo build --release -p slicecache -p slicecache-measure)"
done
[ -x /usr/bin/time ] || die "/usr/bin/time is missing (Linux: apt install time)"
SLICECACHE_SHA=$(git -C "$repo" rev-parse HEAD)
SLICECACHE_VERSION=$("$SLICECACHE" --version 2>/dev/null || echo unknown)

# ---------------------------------------------------------------- isolation (D-08 to D-11)
CCACHE_GIVEN=${CCACHE_BIN:-} # the ccache of the ccache arm; read before the CCACHE_* names go
max_store=${SLICECACHE_MAX_STORE_BYTES:-214748364800} # 200 GiB; the default 10 GiB evicts
EXTRA_ROOTS=${EXTRA_ROOTS:-} # given here, not as SLICECACHE_EXTRA_ROOTS of the owner
for v in $(env | sed -n 's/^\(SCCACHE_[A-Za-z0-9_]*\)=.*/\1/p; s/^\(CCACHE_[A-Za-z0-9_]*\)=.*/\1/p; s/^\(SLICECACHE_[A-Za-z0-9_]*\)=.*/\1/p'); do
  unset "$v"
done
unset GATE_TEST # the test hooks of measure_gate (lib.sh) are for test-lib.sh only
unset CMAKE_C_COMPILER_LAUNCHER CMAKE_CXX_COMPILER_LAUNCHER CARGO_TARGET_DIR CC CXX
unset CMAKE_BUILD_PARALLEL_LEVEL CTEST_PARALLEL_LEVEL
export CARGO_BUILD_JOBS=$JOBS # Corrosion's cargo does not follow the -j of ninja
mkdir -p "$WORK/plain" "$WORK/tmp" "$WORK/private"
chmod 700 "$WORK/private"
: >"$WORK/config.toml" # no group key: nothing listens on the network
export SLICECACHE_STORE=$WORK/store SLICECACHE_SOCKET=$WORK/daemon.sock
export SLICECACHE_CONFIG=$WORK/config.toml SLICECACHE_MDNS=false
if [ -z "$STORE_LIMIT" ]; then
  export SLICECACHE_MAX_STORE_BYTES=$max_store
  STORE_LIMIT_ROW=$max_store
else
  unset SLICECACHE_MAX_STORE_BYTES # the store limit of the binary
  STORE_LIMIT_ROW=default
fi
[ -z "$EXTRA_ROOTS" ] || export SLICECACHE_EXTRA_ROOTS=$EXTRA_ROOTS
export SCCACHE_CONF=$WORK/none.toml SCCACHE_DIR=$WORK/plain SCCACHE_IDLE_TIMEOUT=0
export RUSTC_WRAPPER= CARGO_INCREMENTAL=0
if [ -n "${PEER_KEY_FILE:-}" ]; then
  # The group key goes from the key file into the config file; both have mode 0600.
  [ -f "$PEER_KEY_FILE" ] || die "PEER_KEY_FILE $PEER_KEY_FILE is missing"
  case "$(stat -c %a "$PEER_KEY_FILE" 2>/dev/null || stat -f %Lp "$PEER_KEY_FILE")" in
    600 | 400) ;;
    *) die "PEER_KEY_FILE must have mode 0600" ;;
  esac
  (
    umask 077
    {
      printf 'group_key = "%s"\n' "$(tr -dc '0-9a-f' <"$PEER_KEY_FILE")"
      printf 'peer_port = %s\n' "${PEER_PORT:-47613}"
      printf 'mdns = true\n'
      printf 'peers = [%s]\n' "$(printf '%s' "${PEER_ADDRS:-}" | awk -F, '{for (i = 1; i <= NF; i++) if ($i != "") printf "%s\"%s\"", (n++ ? ", " : ""), $i}')"
    } >"$WORK/config.toml"
  )
  chmod 600 "$WORK/config.toml"
  export SLICECACHE_MDNS=true
fi
# The knobs, after the peer block (which writes the file again); fixed text only.
case "$DIRECT" in
  true) echo 'direct_mode = true' >>"$WORK/config.toml" ;;
  false) echo 'direct_mode = false' >>"$WORK/config.toml" ;;
esac
[ "$VERIFY" != true ] || echo 'verify_direct = true' >>"$WORK/config.toml"
[ ! -e "$SCCACHE_CONF" ] || die "$SCCACHE_CONF must not exist"
[ ${#SLICECACHE_SOCKET} -lt 100 ] || die "WORK is too long for a socket path: $SLICECACHE_SOCKET"
ROWS=$WORK/runs.jsonl
T=$WORK/tmp

# ---------------------------------------------------------------- profile mode (plan 11-05)
# Read after the scrub above: SCCACHE_LOG and SLICECACHE_TIMINGS are set per build, in WORK.
PROFILE=${PROFILE:-0}
PROFILE_LOG=${PROFILE_LOG:-warn,sccache::compiler=debug,sccache::server=debug}
SAMPLE_AT=${SAMPLE_AT:-120}
SAMPLE_SECS=${SAMPLE_SECS:-0}
SAMPLE_K=${SAMPLE_K:-64}
EXPECT_MIN=${EXPECT_MIN:-}
case "$PROFILE" in 0 | 1) ;; *) die "PROFILE must be 0 or 1" ;; esac
if [ "$PROFILE" = 1 ]; then
  case "$EXPECT_MIN" in "" | *[!0-9]*) die "PROFILE=1 needs EXPECT_MIN (the expected minutes of a build)" ;; esac
  for v in "$SAMPLE_AT" "$SAMPLE_SECS" "$SAMPLE_K"; do
    case "$v" in "" | *[!0-9]*) die "SAMPLE_AT, SAMPLE_SECS and SAMPLE_K must be whole numbers" ;; esac
  done
fi
RAW=           # the raw folder of the current build (profile mode)
RAW_LOG=       # its server log
SERVER_REAL=   # the pid of the server itself (the child of the /usr/bin/time pid)
CUR_STEP=step  # the step that runs, for the name of RAW
ROW_N=         # n of the next row when it is not count_n (hits-fill, hits-warm)
# raw_new: a fresh raw folder for the next build; never cleared by this script.
raw_new() {
  local base name
  if [ "$PUBLIC" = 1 ]; then base=$WORK/raw; else base=$WORK/private/raw; fi
  name=$CUR_STEP-$(date -u +%Y%m%dT%H%M%SZ)
  [ ! -e "$base/$name" ] || name=$name-$$-$RANDOM
  RAW=$base/$name
  mkdir -p "$RAW/client-times"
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
      echo "script: cmake-front.sh, project $PROJECT, step $CUR_STEP (not run)"
    } >"$WORK/gate-refused.txt"
    die "measure_gate refused the build of step $CUR_STEP (see $WORK/gate-refused.txt); no retry"
  fi
}
# profile_own: the own CPU time of the server, just before it stops.
profile_own() {
  [ "$PROFILE" = 1 ] && [ -n "$RAW" ] || return 0
  if [ -n "$SERVER_REAL" ]; then
    ps -o cputime= -p "$SERVER_REAL" 2>/dev/null | tr -d ' ' >"$RAW/server-own.txt" || true
  fi
}
# profile_run KIND: after the server stopped. Copies the inputs into RAW, writes profile-cmd.txt,
# runs profile-build into $T/profile.json and RAW/profile.json. A tool failure leaves no
# $T/profile.json; the row then says so.
profile_run() {
  local kind=$1 own="" rc=0
  rm -f "${T:?}/profile.json"
  [ "$PROFILE" = 1 ] && [ -n "$RAW" ] || return 0
  [ ! -e "$T/time" ] || cp "$T/time" "$RAW/build-time"
  [ ! -e "$T/server-time" ] || cp "$T/server-time" "$RAW/server-time"
  cp "$T"/sccache.json "$T"/slicecache.json "$T"/load-before "$T"/load "$RAW"/ 2>/dev/null || true
  [ ! -s "$RAW/server-own.txt" ] || own=$(cat "$RAW/server-own.txt")
  # A build with no sccache server of its own (nocache, the ccache arms) has no log, no server
  # time and, with no client-time.sh launcher, no client times: these inputs are left out, and
  # the profile has the CPU split of the files that are there.
  set -- "$MEASURE" profile-build
  [ ! -e "$RAW/build-time" ] || set -- "$@" --build-time "$RAW/build-time"
  [ -z "$RAW_LOG" ] || set -- "$@" --log "$RAW_LOG"
  [ ! -e "$RAW/server-time" ] || set -- "$@" --server-time "$RAW/server-time"
  [ -z "$(ls -A "$RAW/client-times" 2>/dev/null)" ] || set -- "$@" --client-times "$RAW/client-times"
  [ -z "$own" ] || set -- "$@" --server-own "$own"
  [ ! -e "$RAW/timings.jsonl" ] || set -- "$@" --timings "$RAW/timings.jsonl"
  # The arms with a slicecache server (cache, ccache-helper) get the record check.
  if profile_needs_stats "$kind"; then
    set -- "$@" --stats "$RAW/slicecache.json"
  fi
  [ ! -s "$RAW/sample.txt" ] || set -- "$@" --sample "$RAW/sample.txt"
  set -- "$@" --out "$RAW/profile.json"
  printf '%q ' "$@" | sed 's/ $//' >"$RAW/profile-cmd.txt"
  echo >>"$RAW/profile-cmd.txt"
  "$@" >"$RAW/profile.out" 2>&1 || rc=$?
  if [ "$rc" = 0 ] && [ -s "$RAW/profile.json" ]; then
    cp "$RAW/profile.json" "$T/profile.json"
  else
    echo "profile-build failed (exit $rc), see $RAW/profile.out; the row says profile: tool failed" >&2
  fi
}

# ---------------------------------------------------------------- server
store_alive() { "$SLICECACHE" stats --json >/dev/null 2>&1; }
# The server runs in the foreground of /usr/bin/time, as a child of this script, so its CPU time
# and the CPU time of the compilers it runs are measured: a build through a cache launcher runs
# its compiles in the server, not under the build command.
SERVER_PID=
server_stop() {
  local i=0
  "$SCCACHE" --stop-server >/dev/null 2>&1 || true
  if [ -n "$SERVER_PID" ]; then
    wait "$SERVER_PID" 2>/dev/null || true
    SERVER_PID=
  fi
  while store_alive; do
    i=$((i + 1))
    [ $i -le 30 ] || die "the measurement server on $SLICECACHE_SOCKET does not stop"
    sleep 1
  done
}
server_start() {
  local i=0
  server_stop
  rm -f "${T:?}/server-time"
  SERVER_REAL=
  RAW=
  RAW_LOG=
  if [ "$PROFILE" = 1 ]; then
    raw_new
    RAW_LOG=${1:-$RAW/server.log}
  fi
  # ${1}: a debug log of this one server (the second-folder split); else the usual log level.
  if [ "$PROFILE" = 1 ] && [ -z "${1:-}" ] && [ "$SREF_READY" = 0 ]; then
    # The slicecache arm: the stage records of this server in RAW.
    SCCACHE_LOG=$PROFILE_LOG SLICECACHE_TIMINGS=$RAW/timings.jsonl SCCACHE_START_SERVER=1 \
      SCCACHE_NO_DAEMON=1 /usr/bin/time -p -o "$T/server-time" "$SCCACHE" >"$RAW_LOG" 2>&1 &
  elif [ "$PROFILE" = 1 ] && [ -z "${1:-}" ]; then
    SCCACHE_LOG=$PROFILE_LOG SCCACHE_START_SERVER=1 SCCACHE_NO_DAEMON=1 \
      /usr/bin/time -p -o "$T/server-time" "$SCCACHE" >"$RAW_LOG" 2>&1 &
  elif [ -n "${1:-}" ]; then
    SCCACHE_LOG=debug SCCACHE_START_SERVER=1 SCCACHE_NO_DAEMON=1 \
      /usr/bin/time -p -o "$T/server-time" "$SCCACHE" >"$1" 2>&1 &
  else
    SCCACHE_START_SERVER=1 SCCACHE_NO_DAEMON=1 /usr/bin/time -p -o "$T/server-time" "$SCCACHE" \
      >>"$LOGS/server.out" 2>&1 &
  fi
  SERVER_PID=$!
  # --show-stats answers with empty stats ("effective_cache_mode": null) when no server runs, and
  # starts none; a command such as --zero-stats starts a daemon server of its own when the timed
  # server does not listen yet, and the timed server then exits ("unix socket is already in use").
  # So wait until a server answers, and check that it is the timed server.
  # The answer is read first and then searched: grep -q in a pipe can stop sccache before it
  # writes all, and with pipefail a good answer then counts as none.
  local out
  until out=$("$SCCACHE" --show-stats --stats-format=json 2>/dev/null) \
    && grep -qE '"effective_cache_mode": *"' <<<"$out"; do
    i=$((i + 1))
    [ $i -le 120 ] || die "the measurement server does not start (see $LOGS/server.out)"
    kill -0 "$SERVER_PID" 2>/dev/null || die "the measurement server exited at its start (see $LOGS/server.out)"
    sleep 0.5
  done
  kill -0 "$SERVER_PID" 2>/dev/null || die "another server answers, not the timed server"
  # The server itself is the child of the /usr/bin/time process (a pid filter, not a text match).
  SERVER_REAL=$(pgrep -P "$SERVER_PID" 2>/dev/null | sed -n 1p || true)
  if [ "$PROFILE" = 1 ]; then
    [ -n "$SERVER_REAL" ] || echo "warning: no server pid under $SERVER_PID; no own CPU and no sample" >&2
    printf '%s\n' "$SERVER_REAL" >"$RAW/server-pid.txt"
  fi
}
KEEP_SERVER=0 # serve: the server stays for the peer after this script ends
HELPERS_ON=0 # 1: the ccache arm ran, so ccache can have helpers to stop
helpers_stop() { # the helpers of the ccache arm; before the server, else a helper starts one
  [ "$HELPERS_ON" = 1 ] || return 0
  "$CCACHE_BIN" --stop-storage-helpers >/dev/null 2>&1 || true
}
trap 'helpers_stop; [ "$KEEP_SERVER" = 1 ] || server_stop' EXIT
# A server of an earlier run of this WORK: stop it with the same variables, or refuse.
if [ "$1" != unserve ] && store_alive; then
  echo "a measurement server of an earlier run still serves $SLICECACHE_SOCKET: stopping it"
  server_stop
fi

# Until the puts of the server stay the same for 5 s. No server or no store yet: nothing to wait for.
settle() {
  local last=-1 now
  while :; do
    now=$("$SLICECACHE" stats --json 2>/dev/null | grep -oE '"puts": *[0-9]+' | grep -oE '[0-9]+$' || true)
    [ -n "$now" ] || return 0
    [ "$now" = "$last" ] && return 0
    last=$now
    sleep 5
  done
}

# ---------------------------------------------------------------- profiles
SRC=$WORK/src
M2=$SRC/.claude/worktrees/m2
SUB=      # the folder of the top CMakeLists.txt in the source tree ("" = the root)
PUBLIC=1  # 0: rows hold no commit SHA; logs go to WORK/private
VARIANT=  # a label of the build options in each row (clang2rust: with or without tests)
BUILD_SYS=cmake # cmake (CMake and Ninja) or make (sqlite: configure and make)
WARM_RUNS=${WARM_RUNS:-}

git_c() { git -c user.name=measure -c user.email=measure@invalid -c commit.gpgsign=false "$@"; }

case "$PROJECT" in
  tiny)
    CC=cc CXX=c++
    WARM_RUNS=${WARM_RUNS:-2}
    src_prepare() {
      [ -d "$SRC/.git" ] && [ -s "$WORK/commits.txt" ] && return 0
      safe_rm "$SRC"
      mkdir -p "$SRC"
      cat >"$SRC/CMakeLists.txt" <<'EOF'
cmake_minimum_required(VERSION 3.16)
project(tiny C CXX)
add_library(tinylib STATIC a.c file.c)
add_library(scratch STATIC scratch.cpp)
# A path in the build folder in a -D string: the preprocessed text holds it, so the compile
# stays per folder (the Phase 6 rule), like the test compiles of clang2rust.
target_compile_definitions(scratch PRIVATE "SCRATCH_DIR=\"${CMAKE_BINARY_DIR}/scratch\"")
add_executable(tiny main.cpp)
target_link_libraries(tiny tinylib scratch)
EOF
      printf 'int tiny_a(void) { return 1; }\n' >"$SRC/a.c"
      printf '#include <string.h>\nint tiny_file(void) { return (int)strlen(__FILE__) > 0; }\n' >"$SRC/file.c"
      printf '#include <string>\nint tiny_scratch() { return std::string(SCRATCH_DIR).empty() ? 0 : 1; }\n' >"$SRC/scratch.cpp"
      cat >"$SRC/main.cpp" <<'EOF'
#include <cstdio>
extern "C" int tiny_a(void);
extern "C" int tiny_file(void);
int tiny_scratch();
int main() {
  int v = tiny_a() + tiny_file() + tiny_scratch();
  std::printf("tiny %d\n", v);
  return v == 3 ? 0 : 1;
}
EOF
      printf 'build/\n.claude/\n' >"$SRC/.gitignore"
      git -C "$SRC" init -q
      git -C "$SRC" add -A
      git_c -C "$SRC" commit -qm c1
      local i
      for i in 2 3 4; do
        printf 'int tiny_a%s(void) { return %s; }\n' "$i" "$i" >>"$SRC/a.c"
        git_c -C "$SRC" commit -qam "c$i"
      done
      git -C "$SRC" log --reverse --format=%H >"$WORK/commits.txt"
    }
    configure_extra() { :; }
    smoke() { # builddir name -> JSON
      if "$1/tiny" >/dev/null 2>&1; then echo '{"ok":true,"failed":[],"total":1}'; else echo '{"ok":false,"failed":["tiny"],"total":1}'; fi
    }
    ;;
  abseil)
    CC=cc CXX=c++
    WARM_RUNS=${WARM_RUNS:-3}
    GTEST_TAG=${GTEST_TAG:-v1.18.0} # abseil CI uses 1.18.0; 1.15.2 fails on absl::optional_ref tests
    # The headers of googletest are outside the root of abseil, so their path is in the key of each
    # test compile. Two machines need the same GTEST_DIR (the abseil folders can differ), or
    # EXTRA_ROOTS set to the GTEST_DIR of each machine.
    GTEST=${GTEST_DIR:-$WORK/googletest}
    src_prepare() {
      [ -d "$SRC/.git" ] && [ -s "$WORK/commits.txt" ] && [ -d "$GTEST/.git" ] && return 0
      [ -d "$SRC/.git" ] || git clone -q https://github.com/abseil/abseil-cpp.git "$SRC"
      [ -d "$GTEST/.git" ] || git -c advice.detachedHead=false clone -q --depth 1 --branch "$GTEST_TAG" https://github.com/google/googletest.git "$GTEST"
      local pin
      pin=${ABSEIL_COMMIT:-$(git -C "$SRC" log --first-parent -n 1 --format=%H origin/master -- absl/)}
      pin=$(git -C "$SRC" rev-parse --verify "$pin^{commit}")
      echo "$pin" >"$WORK/pin.txt"
      # The 4 newest first-parent commits up to the pin that change absl/, oldest first (D-19).
      git -C "$SRC" log --first-parent --reverse -n 4 --format=%H "$pin" -- absl/ >"$WORK/commits.txt"
      [ "$(wc -l <"$WORK/commits.txt" | tr -d ' ')" = 4 ] || die "abseil: the series needs 4 commits"
    }
    configure_extra() {
      echo -DCMAKE_CXX_STANDARD=17 -DBUILD_TESTING=ON -DABSL_BUILD_TESTING=ON \
        -DABSL_USE_GOOGLETEST_HEAD=OFF "-DABSL_LOCAL_GOOGLETEST_DIR=$GTEST"
    }
    smoke() { # builddir name -> JSON: ctest with JOBS jobs; the log stays in LOGS
      local log=$LOGS/ctest-$2.log
      (cd "$1" && ctest -j"$JOBS" --timeout 300 >"$log" 2>&1) || true
      python3 -I -c '
import json, re, sys
text = open(sys.argv[1], errors="replace").read()
# CTest 4 prints "100% tests passed out of N" when none failed.
m = re.search(r"\d+% tests passed(?:, (\d+) tests? failed)? out of (\d+)", text)
failed = sorted(set(re.findall(r"^\s*\d+ - (\S+) \(", text, re.M)))
total = int(m.group(2)) if m else 0
nfail = int(m.group(1) or 0) if m else -1
print(json.dumps({"ok": nfail == 0, "failed": failed, "total": total}))
' "$log"
    }
    ;;
  sqlite)
    # SQLite with configure and make: --disable-amalgamation compiles the library as separate
    # files (102 compiles), and the target sqlite3d links the shell with them (one more call of
    # CC, a link, which no cache keeps). The host tools (lemon, jimsh, ...) use the build compiler
    # of configure, not CC, so no arm caches them.
    CC=cc CXX=c++
    BUILD_SYS=make
    WARM_RUNS=${WARM_RUNS:-1}
    SQLITE_TAG=${SQLITE_TAG:-version-3.51.1}
    src_prepare() {
      [ -d "$SRC/.git" ] && [ -s "$WORK/commits.txt" ] && return 0
      safe_rm "$SRC"
      git -c advice.detachedHead=false clone -q --depth 1 --branch "$SQLITE_TAG" https://github.com/sqlite/sqlite.git "$SRC"
      git -C "$SRC" rev-parse HEAD >"$WORK/commits.txt"
    }
    configure_extra() { :; }
    smoke() { # builddir name -> JSON: the shell runs a fixed SQL script; each check prints 1
      local log=$LOGS/smoke-$2.log db=$T/smoke.db
      rm -f "${db:?}"
      "$1/sqlite3d" "$db" <"$here/sqlite-smoke.sql" >"$log" 2>&1 || true
      rm -f "${db:?}"
      python3 -I -c '
import json, re, sys
want = re.findall(r"SELECT .(check\d+).,", open(sys.argv[2]).read())
got = dict(re.findall(r"^(check\d+)\|(.*)$", open(sys.argv[1], errors="replace").read(), re.M))
failed = [c for c in want if got.get(c) != "1"]
print(json.dumps({"ok": not failed, "failed": failed, "total": len(want)}))
' "$log" "$here/sqlite-smoke.sql"
    }
    ;;
  clang2rust)
    # The private project of the owner (D-03, D-21, D-27). Nothing is built, configured or
    # written in the owner's tree: the profile clones it (no hard links) into WORK. Rows hold
    # aggregates only; SHAs and logs stay in WORK/private.
    PUBLIC=0
    SUB=cpp
    WARM_RUNS=${WARM_RUNS:-2}
    VARIANT="tests ${C2R_TESTS:-ON}"
    OWNER_C2R=$HOME/projects/clang2rust
    LLVM=${LLVM:-$HOME/.local/opt/llvm-22.1.4}
    CC=$LLVM/bin/clang CXX=$LLVM/bin/clang++
    [ -x "$CXX" ] || die "missing $CXX (LLVM 22.1.4)"
    src_prepare() {
      local o s
      o=$(phys_any "$OWNER_C2R")
      s=$(phys_any "$SRC")
      if path_within "$s" "$o" || path_within "$o" "$s"; then die "the clone $s must not be in $o"; fi
      [ -d "$SRC/.git" ] && [ -s "$WORK/commits.txt" ] && return 0
      git -C "$OWNER_C2R" --no-optional-locks rev-parse -q --verify develop >/dev/null \
        || die "the owner's repo has no branch develop"
      safe_rm "$SRC"
      git clone -q --no-hardlinks "$OWNER_C2R" "$SRC"
      git -C "$SRC" remote set-url --push origin no-push # the clone never pushes
      git -C "$SRC" checkout -qf --detach origin/develop
      # The 4 newest first-parent commits of develop that change cpp/src, oldest first (D-19).
      git -C "$SRC" log --first-parent --reverse -n 4 --format=%H origin/develop -- cpp/src >"$WORK/commits.txt"
      [ "$(wc -l <"$WORK/commits.txt" | tr -d ' ')" = 4 ] || die "clang2rust: the series needs 4 commits"
      # Every SHA that the rows must not hold, full and as a 7-digit prefix; no blank line.
      {
        cat "$WORK/commits.txt"
        git -C "$SRC" rev-parse origin/develop
      } | sort -u | awk 'NF { print; print substr($0, 1, 7) }' >"$WORK/private/shas.txt"
      cp "$WORK/commits.txt" "$WORK/private/commits.txt"
    }
    configure_extra() {
      echo "-DCMAKE_C_COMPILER=$CC" "-DCMAKE_CXX_COMPILER=$CXX" \
        "-DClang_DIR=$LLVM/lib/cmake/clang" "-DLLVM_DIR=$LLVM/lib/cmake/llvm" \
        "-DCPP2RUST_BUILD_TESTS=${C2R_TESTS:-ON}"
    }
    smoke() { # builddir name -> JSON: the main program of the build runs --help with exit 0
      local p
      p=$(find "$1" -type f -name cpp2rust -perm -u+x 2>/dev/null | head -1)
      if [ -n "$p" ] && "$p" --help >"$LOGS/smoke-$2.log" 2>&1; then
        echo '{"ok":true,"failed":[],"total":1}'
      else
        echo '{"ok":false,"failed":["main program --help"],"total":1}'
      fi
    }
    ;;
esac
B1=$SRC${SUB:+/$SUB}/build
B2=$M2${SUB:+/$SUB}/build
if [ "$PUBLIC" = 1 ]; then LOGS=$WORK/logs; else LOGS=$WORK/private/logs; fi
mkdir -p "$LOGS"
export CC CXX
commit_of() { sed -n "${1}p" "$WORK/commits.txt"; } # index 1..4
n_commits() { wc -l <"$WORK/commits.txt" | tr -d ' '; }

# configure ROOT BUILDDIR LAUNCHER [ARG...]: ROOT is the root of the source tree (SUB is added)
# make: the ARGs go into CFLAGS, and the launcher into BUILDDIR/.launcher for the build.
configure() {
  local extra root=$1 b=$2 launcher=$3 sep=";"
  shift 3
  if [ "$PROFILE" = 1 ] && [ "$launcher" = "$SCCACHE" ]; then
    # Both arms: client-time.sh records the CPU of each client call. The configure may run the
    # launcher too: its times go to a throwaway folder; build() sets a fresh one per build.
    [ "$BUILD_SYS" != make ] || sep=" "
    launcher=$here/client-time.sh$sep$launcher
    export CLIENT_TIMES_DIR=$T/configure-client-times
    mkdir -p "$CLIENT_TIMES_DIR"
  fi
  if [ "$BUILD_SYS" = make ]; then
    mkdir -p "$b"
    printf '%s\n' "$launcher" >"$b/.launcher"
    (cd "$b" && CFLAGS="-O2 -g${*:+ $*}" "$root/configure" --disable-amalgamation --disable-tcl \
      --disable-readline) >"$LOGS/configure.log" 2>&1 || { tail -30 "$LOGS/configure.log"; die "configure of $b failed"; }
    return 0
  fi
  extra=$(configure_extra)
  # shellcheck disable=SC2086 # configure_extra prints words without spaces in them
  cmake -S "$root${SUB:+/$SUB}" -B "$b" -G Ninja -DCMAKE_BUILD_TYPE=Debug \
    -DCMAKE_EXPORT_COMPILE_COMMANDS=ON \
    "-DCMAKE_C_COMPILER_LAUNCHER=$launcher" "-DCMAKE_CXX_COMPILER_LAUNCHER=$launcher" $extra "$@" \
    >"$LOGS/configure.log" 2>&1 || { tail -30 "$LOGS/configure.log"; die "configure of $b failed"; }
}

count_n() { # builddir -> N
  if [ "$BUILD_SYS" = make ]; then
    cat "$1/.compiles"
    return 0
  fi
  # Only entries that the default build compiles: compile_commands.json also lists targets with
  # EXCLUDE_FROM_ALL, which `ninja` does not build (in clang2rust with the tests, 1 of 1,142).
  ninja -C "$1" -t commands >"$T/default-commands" 2>/dev/null || : >"$T/default-commands"
  python3 -I -c '
import json, os, re, sys
c = json.load(open(sys.argv[1]))
build = os.path.dirname(os.path.abspath(sys.argv[1]))
ext = {".c", ".cc", ".cpp", ".cxx", ".c++", ".C", ".m", ".mm"}
def rel(o):
    o = os.path.normpath(os.path.join(e.get("directory", build), o))
    return os.path.relpath(o, build)
outs = set()
for line in open(sys.argv[2]):
    m = re.search(r" -o (\S+)", line)
    if m:
        outs.add(os.path.normpath(m.group(1)))
n = 0
for e in c:
    if os.path.splitext(e["file"])[1] not in ext:
        continue
    o = e.get("output")
    if o is None:
        m = re.search(r" -o (\S+)", e.get("command") or " ".join(e.get("arguments", [])))
        o = m.group(1) if m else None
    # With no ninja command list (or no output name), count the entry as before.
    if not outs or o is None or rel(o) in outs:
        n += 1
print(n)
' "$1/compile_commands.json" "$T/default-commands"
}

# build BUILDDIR NAME [TARGET...]: timed build step; writes $T/time and the log. TARGETs (ninja
# only) build just those outputs (hits-fill, hits-warm).
build() {
  local log=$LOGS/$2.log bdir=$1 sampler="" t0 hm0
  shift 2
  if [ "$PROFILE" = 1 ]; then
    [ -n "$RAW" ] || raw_new
    export CLIENT_TIMES_DIR=$RAW/client-times
    mkdir -p "$CLIENT_TIMES_DIR"
  fi
  gate_now # every timed build, in all modes
  set -- "$bdir" "$log" "$@"
  uptime | sed 's/.*load average[s]*: //' >"$T/load-before"
  host_load >"$T/host-load-before"
  t0=$(date +%s)
  printf '%s\n' "$t0" >"$T/build-t0" # row(): the helper log lines of this build
  hm0=$(date +%H:%M)
  if [ "$PROFILE" = 1 ] && [ "$SAMPLE_SECS" -gt 0 ] && [ -n "$SERVER_REAL" ]; then
    (
      sleep "$SAMPLE_AT"
      [ ! -e "$RAW/build.done" ] || exit 0 # the build ended first: no sample
      exec sample "$SERVER_REAL" "$SAMPLE_SECS" 1 -file "$RAW/sample.txt"
    ) >"$RAW/sample.out" 2>&1 &
    sampler=$!
  fi
  build_timed "$@"
  gate_after_build "$hm0" "$t0" "$WORK/gate-overrun.txt" "cmake-front.sh, project $PROJECT, step $CUR_STEP" || GATE_OVERRUN=1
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
}

build_timed() { # builddir log [target...]
  local bdir=$1 log=$2
  shift 2
  if [ "$BUILD_SYS" = make ]; then
    [ $# -eq 0 ] || die "build targets are for ninja builds only"
    local cc
    cc="$(cat "$bdir/.launcher") $CC"
    /usr/bin/time -p -o "$T/time" make -C "$bdir" -j "$JOBS" CC="$cc" sqlite3d >"$log" 2>&1 || { tail -40 "$log"; die "build $log failed"; }
    # N: the calls of CC (the launcher) in the log of this build
    awk -v p="$cc " 'index($0, p) == 1 { n++ } END { print n + 0 }' "$log" >"$bdir/.compiles"
    # No call through the launcher: the build measured nothing (a row would hold 0 == 0 as valid).
    [ "$(cat "$bdir/.compiles")" -gt 0 ] || die "build $log: no compiler call through the launcher '$cc' in $log"
  else
    # keepdepfile: ninja removes each dependency file after it reads it, but the cache entry
    # holds it, so the baseline must see it.
    /usr/bin/time -p -o "$T/time" cmake --build "$bdir" -j "$JOBS" -- -d keepdepfile "$@" >"$log" 2>&1 || { tail -40 "$log"; die "build $log failed"; }
  fi
}

# The load of the host of an OrbStack machine (its processor is shared), or nothing.
host_load() {
  if [ "${HOST_LOAD:-}" = orb ] && command -v mac >/dev/null 2>&1; then
    mac uptime 2>/dev/null | sed 's/.*load average[s]*: //' || true
  fi
}

toolchain_text() { # one line: the compiler, cmake and (Linux) the versions of their packages
  {
    "$CXX" --version 2>/dev/null | sed -n 1p
    cmake --version | sed -n 1p
    if command -v dpkg-query >/dev/null 2>&1; then
      dpkg-query -W -f '${Package}=${Version}\n' gcc-13 g++-13 cpp-13 libstdc++-13-dev cmake ninja-build 2>/dev/null || true
    fi
  } | tr '\n' ';'
}

compiler_id() { # GCC names itself only as "c++ (Ubuntu ...)" in its first line
  # The answer is read first and then searched: head or grep -q in a pipe can stop the compiler
  # before it writes all, and with pipefail the script then ends.
  local out v
  out=$("$CXX" --version 2>/dev/null)
  v=${out%%$'\n'*}
  if grep -q 'Free Software Foundation' <<<"$out"; then echo "GCC: $v"; else echo "$v"; fi
}

# The source and toolchain of ident.json: the first commit and the compiler. A row gets ident.json
# only when its key is the same (a new clone or compiler makes the old result stale). The key is in
# its own file, so no SHA reaches a row.
ident_key() { printf '%s|%s\n' "$(commit_of 1)" "$(compiler_id)"; }

# helper_row_facts: the facts of the ccache helper for the row of this build, into
# $T/helper-facts (lib.sh helper_facts, then helper_cpu): its log lines since the build started,
# and the CPU of the helper (ps cputime) when exactly one helper started and it still lives
# (else cpu_s is empty and cpu_partial=1). In profile mode the log lines of this build go to
# RAW/helper.log. The row gets counts and fault texts, no pid and no path.
helper_row_facts() {
  local hlog since
  hlog=$(find "${XDG_STATE_HOME:-$WORK/state}" "$WORK/ccache-home" -name ccache-storage-slicecache.log \
    2>/dev/null | sed -n 1p || true)
  since=$(cat "$T/build-t0" 2>/dev/null || echo 0)
  helper_facts "$hlog" "$since" >"$T/helper-facts.raw"
  # The fault texts reach public rows too: no path of WORK, HOME or elsewhere (lib.sh fault_scrub).
  fault_scrub "$T/helper-facts.raw" "$WORK" "$HOME" "$home" >"$T/helper-facts"
  helper_cpu "$T/helper-facts" >>"$T/helper-facts"
  if [ "$PROFILE" = 1 ] && [ -n "$RAW" ] && [ -n "$hlog" ]; then
    cat "$hlog.1" "$hlog" 2>/dev/null | awk -v s="$since" '$1 ~ /^[0-9]+$/ && $1 + 0 >= s + 0' \
      >"$RAW/helper.log" || true
  fi
}

# row STEP LABEL BUILDDIR KIND [key=value ...]: append one JSON row. KIND is cache (slicecache),
# ccache (the reference arm) or nocache.
row() {
  local step=$1 label=$2 bdir=$3 kind=$4
  shift 4
  local n sha=""
  if [ -n "$ROW_N" ]; then n=$ROW_N; else n=$(count_n "$bdir"); fi
  if [ "$PUBLIC" = 1 ]; then
    if [ "$bdir" = "$B2" ]; then sha=$(git -C "$M2" rev-parse HEAD); else sha=$(git -C "$SRC" rev-parse HEAD); fi
  fi
  rm -f "${T:?}/helper-facts" "${T:?}/helper-facts.raw"
  if [ "$kind" = ccache-helper ]; then
    "$CCACHE_BIN" --print-stats >"$T/ccache-stats.txt"
    du -sk "$CCACHE_DIR" | awk '{print $1}' >"$T/ccache-kib.txt"
    helper_row_facts # before helpers_stop: the helper still lives, so its CPU can be read
    helpers_stop
  fi
  if [ "$kind" = cache ] || [ "$kind" = ccache-helper ]; then
    settle
    "$SCCACHE" --show-stats --stats-format=json >"$T/sccache.json"
    "$SLICECACHE" stats --json >"$T/slicecache.json"
    grep -oE '"disk_bytes": *[0-9]+' "$T/slicecache.json" | grep -oE '[0-9]+$' >"$WORK/last-disk.txt" || true
    profile_own
    server_stop # writes $T/server-time
  elif [ "$kind" = sccache ]; then
    "$SCCACHE" --show-stats --stats-format=json >"$T/sccache.json"
    echo '{}' >"$T/slicecache.json"
    profile_own
    server_stop
  else
    rm -f "${T:?}/server-time"
    echo '{}' >"$T/sccache.json"
    echo '{}' >"$T/slicecache.json"
  fi
  if [ "$kind" = ccache ]; then
    ccache --print-stats >"$T/ccache-stats.txt"
    du -sk "$CCACHE_DIR" | awk '{print $1}' >"$T/ccache-kib.txt"
  elif [ "$kind" != ccache-helper ]; then
    rm -f "${T:?}/ccache-stats.txt" "${T:?}/ccache-kib.txt"
  fi
  # The cache on disk, measured the same way for each arm: du of its folders, after its server
  # stopped. The tool and the build tool, with their versions (sed, not head: with pipefail, head
  # can stop a program that writes its version in more than one write, such as GNU make 4.3).
  local du_dirs="" tool="" btool
  case "$kind" in
    cache) du_dirs=$WORK/store tool="$("$SCCACHE" --version 2>/dev/null | sed -n 1p) (slicecache fork)" ;;
    sccache) du_dirs=$SCCACHE_DIR tool="$("$SCCACHE" --version 2>/dev/null | sed -n 1p) (stock)" ;;
    ccache) du_dirs=$CCACHE_DIR tool=$(ccache --version | sed -n 1p) ;;
    ccache-helper)
      du_dirs=$WORK/store # the cache; the ccache folder (remote only) is in ccache_dir_bytes
      tool="$("$CCACHE_BIN" --version | sed -n 1p) + $("$SCCACHE" --version 2>/dev/null | sed -n 1p) (slicecache fork)"
      ;;
  esac
  local du_kib=""
  [ -z "$du_dirs" ] || du_kib=$(du -sk "$du_dirs" 2>/dev/null | awk '{s += $1} END {print s + 0}')
  if [ "$BUILD_SYS" = make ]; then btool=$(make --version | sed -n 1p); else btool="ninja $(ninja --version)"; fi
  set -- "$@" "cache_du_kib=$du_kib" "cache_tool=$tool" "build_tool=$btool"
  if [ -s "$WORK/ident.json" ] && [ "$(cat "$WORK/ident.key" 2>/dev/null)" = "$(ident_key)" ]; then
    set -- "$@" "ident=$(cat "$WORK/ident.json")"
  fi
  # Profile mode: profile-build on the raw inputs of this build (after the server stopped).
  local load_mean load_reasons
  rm -f "${T:?}/profile.json"
  if [ "$PROFILE" = 1 ] && [ -n "$RAW" ]; then
    profile_run "$kind"
    set -- "$@" "profile_raw=${RAW#"$WORK"/}"
  fi
  # The load rule (lib.sh): the mean of the 1-minute load before and after the build.
  load_mean=$(cat "$T/load-before" "$T/load" 2>/dev/null | tr ',' ' ' |
    awk 'NF { v[++n] = $1 } END { if (n == 2) printf "%.2f\n", (v[1] + v[2]) / 2 }')
  load_reasons=$(load_rule "$JOBS" "$(ps -o nice= -p $$ | tr -d ' ')" "${load_mean:-none}" | paste -sd '|' - || true)
  set -- "$@" "load_mean=$load_mean" "load_reasons=$load_reasons"
  # The raw inputs of the row stay in WORK/private, also when the row is refused.
  local raw
  raw=$WORK/private/raw/$(date -u +%Y%m%dT%H%M%S)-$kind-$step-$label-$RANDOM
  mkdir -p "$raw"
  cp "$T"/*.json "$T"/*.txt "$T"/time "$T"/load* "$raw"/ 2>/dev/null || true
  [ ! -e "$T/server-time" ] || cp "$T/server-time" "$raw"/
  python3 -I - "$ROWS" "$T" "$WORK" "variant=$VARIANT" \
    "project=$PROJECT" "platform=$(uname -s) $(uname -m)" "compiler=$(compiler_id)" \
    "cmake=$(cmake --version | sed -n 1p)" "step=$step" "label=$label" "commit=$sha" "n=$n" \
    "kind=$kind" "slicecache_sha=$SLICECACHE_SHA" "slicecache_version=$SLICECACHE_VERSION" \
    "time_utc=$(now_iso)" "jobs=$JOBS" "nice=$(ps -o nice= -p $$ | tr -d ' ')" "public=$PUBLIC" \
    "home=$HOME" "machine=${MACHINE:-}" "toolchain=$(toolchain_text)" \
    "toolchain_peer=${TOOLCHAIN_PEER:-}" "build_sys=$BUILD_SYS" "extra_roots=$EXTRA_ROOTS" \
    "direct_setting=${DIRECT:-default}" "verify_direct=${VERIFY:-false}" "store_limit=$STORE_LIMIT_ROW" "$@" <<'PY'
import json, os, sys
rows, tmp, work = sys.argv[1:4]
kv = dict(a.split("=", 1) for a in sys.argv[4:])
def load(name):
    p = os.path.join(tmp, name)
    return json.load(open(p)) if os.path.exists(p) and os.path.getsize(p) else {}
t = {}
for line in open(os.path.join(tmp, "time")):
    parts = line.split()
    if len(parts) == 2:
        t[parts[0]] = float(parts[1])
load_avg = open(os.path.join(tmp, "load")).read().replace(",", " ").split()
r = {k: kv[k] for k in ("project", "platform", "compiler", "cmake", "step", "label", "kind",
                        "slicecache_sha", "slicecache_version", "time_utc")}
r["commit"] = kv["commit"] or None
if kv.get("variant"):
    r["variant"] = kv["variant"]
r["arm"] = kv.get("arm") or {"cache": "slicecache", "ccache": "ccache", "sccache": "sccache",
            "ccache-helper": "ccache+slicecache"}.get(kv["kind"], "none")
r["cache_du_bytes"] = int(kv["cache_du_kib"]) * 1024 if kv.get("cache_du_kib") else None
r["cache_tool"] = kv.get("cache_tool") or None
r["build_tool"] = kv.get("build_tool")
if "ident" in kv:
    r["ident_nocache"] = json.loads(kv["ident"])
r["rep"] = int(kv.get("rep", "1"))
r["jobs"] = int(kv["jobs"])
r["nice"] = int(kv["nice"]) if kv["nice"].lstrip("-").isdigit() else None
r["n"] = int(kv["n"])
r["wall"] = t.get("real")
r["cpu_build"] = round(t.get("user", 0) + t.get("sys", 0), 2)
st_ = {}
sp = os.path.join(tmp, "server-time")
if os.path.exists(sp):
    for line in open(sp):
        parts = line.split()
        if len(parts) == 2 and parts[0] in ("real", "user", "sys"):
            st_[parts[0]] = float(parts[1])
r["cpu_server"] = round(st_.get("user", 0) + st_.get("sys", 0), 2)
r["cpu"] = round(r["cpu_build"] + r["cpu_server"], 2)
r["load"] = float(load_avg[0]) if load_avg else None
reasons = []
lb = os.path.join(tmp, "load-before")
lb = open(lb).read().replace(",", " ").split() if os.path.exists(lb) else []
r["load_before"] = float(lb[0]) if lb else None
for key, name in (("host_load", "host-load"), ("host_load_before", "host-load-before")):
    p = os.path.join(tmp, name)
    v = open(p).read().replace(",", " ").split() if os.path.exists(p) else []
    if v:
        r[key] = float(v[0])
if kv.get("machine"):
    r["machine"] = kv["machine"]
if kv.get("extra_roots"):
    r["extra_roots"] = len([e for e in kv["extra_roots"].split(":") if e])
r["toolchain"] = kv["toolchain"]
# The knobs of plan 16-01: rows of the slicecache server only.
if kv["kind"] == "cache":
    r["direct_setting"] = kv.get("direct_setting") or "default"
    r["verify_direct"] = kv.get("verify_direct") == "true"
if kv["kind"] in ("cache", "ccache-helper"):
    sl = kv.get("store_limit", "")
    r["store_limit"] = int(sl) if sl.isdigit() else sl
if kv.get("toolchain_peer"):
    r["toolchain_peer"] = kv["toolchain_peer"]
    r["toolchain_equal"] = kv["toolchain_peer"] == kv["toolchain"]
    if not r["toolchain_equal"]:
        reasons.append("the toolchains of the two machines differ")
def ccache_counters():
    # ccache --print-stats: one "key<TAB>value" line per counter.
    cs = {}
    p = os.path.join(tmp, "ccache-stats.txt")
    for line in open(p):
        parts = line.split("\t")
        if len(parts) == 2 and parts[1].strip().lstrip("-").isdigit():
            cs[parts[0].strip()] = int(parts[1])
    r["ccache_stats"] = {k: v for k, v in cs.items()
                         if v and not k.endswith("_timestamp") and not k.startswith("stats_")}
    r["hits"] = cs.get("direct_cache_hit", 0) + cs.get("preprocessed_cache_hit", 0)
    r["direct_hits"] = cs.get("direct_cache_hit", 0)
    r["misses"] = cs.get("cache_miss", 0)
    # The counters of ccache 4.14 for a call that it did not cache (the others are hits,
    # misses and storage counts; all non-zero counters are in ccache_stats).
    uncacheable = {"autoconf_test", "bad_compiler_arguments", "bad_input_file", "bad_output_file",
                   "called_for_link", "called_for_preprocessing", "compile_failed",
                   "compiler_check_failed", "compiler_produced_empty_output",
                   "compiler_produced_no_output", "compiler_produced_stdout",
                   "could_not_find_compiler", "could_not_use_modules",
                   "could_not_use_precompiled_header", "disabled", "error_hashing_extra_file",
                   "internal_error", "modified_input_file", "multiple_source_files",
                   "no_input_file", "output_to_stdout", "preprocessor_error",
                   "unsupported_code_directive", "unsupported_compiler_option",
                   "unsupported_environment_variable", "unsupported_source_encoding",
                   "unsupported_source_language"}
    r["not_cached"] = {k: v for k, v in cs.items() if v and k in uncacheable}
    r["ccache_size_bytes"] = cs.get("cache_size_kibibyte", 0) * 1024
    r["cacheable"] = r["n"] - sum(r["not_cached"].values())
    r["full_hits"] = r["hits"] == r["cacheable"]
    if r["hits"] + r["misses"] != r["cacheable"]:
        reasons.append("hits + misses != N - not_cached")
    kib = open(os.path.join(tmp, "ccache-kib.txt")).read().split()
    r["ccache_dir_bytes"] = int(kib[0]) * 1024 if kib else None
    r["ccache_conf"] = json.loads(kv["ccache_conf"]) if "ccache_conf" in kv else None
    return cs


if kv["kind"] == "cache":
    sc = load("sccache.json")
    st = sc.get("stats", {})
    r["hits"] = st.get("cache_hits", {}).get("counts", {}).get("C/C++", 0)
    r["misses"] = st.get("cache_misses", {}).get("counts", {}).get("C/C++", 0)
    r["not_cached"] = dict(st.get("not_cached", {}))
    if kv.get("build_sys") == "make" and st.get("requests_not_compile"):  # sqlite: the link
        r["not_cached"]["not a compile"] = st["requests_not_compile"]
    r["errors"] = {k: st.get(k) for k in ("cache_timeouts", "cache_read_errors",
                                           "cache_write_errors", "compile_fails")}
    r["errors"]["cache_errors"] = sum(st.get("cache_errors", {}).get("counts", {}).values())
    loc = sc.get("cache_location", "")
    want = "slicecache: " + os.path.join(work, "store")
    r["location_ok"] = loc == want
    if not r["location_ok"]:
        reasons.append("server does not use the WORK store")
    r["cache_location"] = loc.replace(work, "$WORK")
    s = load("slicecache.json")
    r["slicecache"] = s
    if s.get("evicted", 0) or s.get("refused", 0):
        reasons.append("evicted or refused above 0")
    if not s:
        reasons.append("no slicecache stats")
    if not os.path.exists(sp):
        reasons.append("no CPU time of the server")
    b = load("baseline.json")
    r["baseline"] = b or None
    nc = sum(r["not_cached"].values())
    r["cacheable"] = r["n"] - nc
    r["full_hits"] = r["hits"] == r["cacheable"]
    if r["hits"] + r["misses"] != r["cacheable"]:
        reasons.append("hits + misses != N - not_cached")
    if "disk_before" in kv and s:
        r["disk_added"] = s.get("disk_bytes", 0) - int(kv["disk_before"])
    if kv.get("machine"):  # two machines: the peer fields of this server, since its start
        for k in ("bytes_received", "bytes_served_peers", "bytes_served_local", "bytes_sent",
                  "bad_chunks", "peers"):
            r[k] = s.get(k, 0)
        if r["bad_chunks"]:
            reasons.append("bad_chunks above 0")
        if r["step"] == "peer" and not r["peers"]:
            reasons.append("no peer")
elif kv["kind"] == "sccache":
    # stock sccache with a local disk cache: its counters, as for the cache arm
    sc = load("sccache.json")
    st = sc.get("stats", {})
    r["hits"] = st.get("cache_hits", {}).get("counts", {}).get("C/C++", 0)
    r["misses"] = st.get("cache_misses", {}).get("counts", {}).get("C/C++", 0)
    r["not_cached"] = dict(st.get("not_cached", {}))
    if kv.get("build_sys") == "make" and st.get("requests_not_compile"):  # sqlite: the link
        r["not_cached"]["not a compile"] = st["requests_not_compile"]
    r["errors"] = {k: st.get(k) for k in ("cache_timeouts", "cache_read_errors",
                                           "cache_write_errors", "compile_fails")}
    loc = sc.get("cache_location", "")
    r["location_ok"] = os.path.join(work, "sccache-ref") in loc
    if not r["location_ok"]:
        reasons.append("server does not use the WORK cache folder")
    r["cache_location"] = loc.replace(work, "$WORK")
    if not os.path.exists(sp):
        reasons.append("no CPU time of the server")
    r["cacheable"] = r["n"] - sum(r["not_cached"].values())
    r["full_hits"] = r["hits"] == r["cacheable"]
    if r["hits"] + r["misses"] != r["cacheable"]:
        reasons.append("hits + misses != N - not_cached")
elif kv["kind"] == "ccache":
    ccache_counters()
elif kv["kind"] == "ccache-helper":
    # ccache with slicecache as its remote storage (phase 9): ccache's counters, and the
    # slicecache server and store, as for the cache arm.
    cs = ccache_counters()
    for k in ("remote_storage_read_hit", "remote_storage_read_miss", "remote_storage_write",
              "remote_storage_error", "remote_storage_timeout", "direct_cache_hit",
              "preprocessed_cache_hit", "cache_miss", "local_storage_write",
              "local_storage_read_hit"):
        r[k] = cs.get(k, 0)
    for k in ("remote_storage_error", "remote_storage_timeout", "local_storage_write"):
        if r[k]:
            reasons.append(k + " above 0")
    loc = load("sccache.json").get("cache_location", "")
    r["location_ok"] = loc == "slicecache: " + os.path.join(work, "store")
    if not r["location_ok"]:
        reasons.append("server does not use the WORK store")
    r["cache_location"] = loc.replace(work, "$WORK")
    if kv.get("helper_store") != os.path.join(work, "store"):
        reasons.append("the ccache helper URL does not name the WORK store")
    s = load("slicecache.json")
    r["slicecache"] = s
    if not s:
        reasons.append("no slicecache stats")
    if s.get("evicted", 0) or s.get("refused", 0):
        reasons.append("evicted or refused above 0")
    if not os.path.exists(sp):
        reasons.append("no CPU time of the server")
    if kv.get("machine"):  # two machines: the peer fields of this server, since its start
        for k in ("bytes_received", "bytes_served_peers", "bytes_served_local", "bytes_sent",
                  "bad_chunks", "peers"):
            r[k] = s.get(k, 0)
        if r["bad_chunks"]:
            reasons.append("bad_chunks above 0")
        if r["step"] == "ccache-peer" and not r["peers"]:
            reasons.append("no peer")
    # The helper of this build (plan 15-03): counts, CPU and fault texts; no pid, no path. The
    # faults are numbers for the report, not a valid rule.
    h = {"pid_found": False, "cpu_s": None, "cpu_partial": False, "starts": 0, "exits": 0,
         "faults": 0, "fault_texts": []}
    hp = os.path.join(tmp, "helper-facts")
    if os.path.exists(hp):
        for hl in open(hp).read().splitlines():
            if hl.startswith("fault: "):
                h["fault_texts"].append(hl[len("fault: "):].replace(work, "$WORK")
                                        .replace(kv["home"], "~"))
                continue
            key, _, val = hl.partition("=")
            if key == "pid":
                h["pid_found"] = val != ""
            elif key == "cpu_s":
                h["cpu_s"] = float(val) if val else None
            elif key == "cpu_partial":
                h["cpu_partial"] = val == "1"
            elif key in ("starts", "exits", "faults"):
                h[key] = int(val)
    r["helper"] = h
else:
    r["hits"] = r["misses"] = None
for k in ("path_gate_objects", "gate_excused_objects", "own_path_objects"):
    if k in kv:
        r[k] = int(kv[k])
if "folder_objects" in kv:  # the objects of the second folder against those of the first
    a, b = kv["folder_objects"].split()
    r["folder_objects"] = {"objects": int(a), "differ": int(b)}
if "folder_split" in kv:
    r["folder_split"] = json.loads(kv["folder_split"])
    # The split counts log lines; it is reported only when it adds up to the misses of the row.
    r["folder_split"]["matches_row"] = r["folder_split"]["misses"] == r.get("misses")
for k in ("gate_path_objects", "gate_ninja_compiles"):
    if k in kv:
        r[k] = int(kv[k])
        if r[k]:
            reasons.append(k + " above 0")
sm = load("smoke.json")
if sm:
    r["smoke"] = sm
    if not sm.get("total"):
        reasons.append("smoke result not read")
# The load rule of lib.sh (jobs, nice, a load value); the pair check is in the driver.
r["load_mean"] = float(kv["load_mean"]) if kv.get("load_mean") else None
reasons.extend(x for x in kv.get("load_reasons", "").split("|") if x)
if "sample_k" in kv:  # hits-fill, hits-warm: the size of the sampled set
    r["sample_k"] = int(kv["sample_k"])
if "expect_hits" in kv:  # hits-warm: each of the K outputs is a hit
    k = int(kv["expect_hits"])
    if r.get("hits") != k or r.get("misses") != 0:
        reasons.append("hits-warm needs %d hits and 0 misses" % k)
if "profile_raw" in kv:  # profile mode (plan 11-05)
    r["raw"] = kv["profile_raw"]
    pf = load("profile.json")
    if pf:
        r["profile"] = pf
        reasons.extend("profile: " + x for x in pf.get("invalid_reasons", []))
    else:
        r["profile"] = None
        reasons.append("profile: tool failed")
r["valid"] = not reasons
r["invalid_reasons"] = reasons
line = json.dumps(r, sort_keys=True)
if kv["public"] != "1":
    # Aggregates only (D-27): no path of WORK or HOME may reach a row of a private project.
    line = line.replace(work, "$WORK").replace(kv["home"], "~")
    if "/Users/" in line or "/home/" in line:
        sys.exit("refusing a row with a path in it: " + line)
with open(rows, "a") as f:
    f.write(line + "\n")
print("row", r["step"], r["label"], "rep", r["rep"], "n", r["n"], "hits", r["hits"],
      "misses", r["misses"], "wall", r["wall"], "cpu", r["cpu"], "valid", r["valid"], reasons)
PY
  rm -f "${T:?}/baseline.json" "${T:?}/smoke.json" "${T:?}/profile.json" "${T:?}/helper-facts" \
    "${T:?}/helper-facts.raw"
  RAW=
  RAW_LOG=
  ROW_N=
}

baseline() { # builddir: cumulative per-file zstd baseline of the cache arm
  "$MEASURE" baseline --state "$WORK/baseline-cache.json" "$1" >"$T/baseline.json"
}

# ---------------------------------------------------------------- steps
step_count() {
  [ "$BUILD_SYS" != make ] || die "count is not available for PROJECT=$PROJECT (N comes from the build log)"
  need_space
  src_prepare
  git -C "$SRC" checkout -qf "$(commit_of 1)"
  local b=$WORK/count-build
  safe_rm "$b"
  configure "$SRC" "$b" /usr/bin/env
  local n
  n=$(count_n "$b")
  echo "$n" >"$WORK/n.txt"
  echo "count: N = $n C/C++ entries"
  safe_rm "$b"
}

step_cold() {
  need_space
  src_prepare
  server_stop
  [ ! -d "$M2" ] || { git -C "$SRC" worktree remove --force "$M2" 2>/dev/null || safe_rm "$M2"; }
  git -C "$SRC" worktree prune
  safe_rm "$WORK/store"
  safe_rm "$B1"
  rm -f "${WORK:?}/baseline-cache.json"
  git -C "$SRC" checkout -qf "$(commit_of 1)"
  configure "$SRC" "$B1" "$SCCACHE"
  server_start # after the configure: its compiles count in neither stats nor time
  "$SCCACHE" --zero-stats >/dev/null 2>&1
  build "$B1" cold
  baseline "$B1"
  row cold c1 "$B1" cache
}

step_warm() {
  [ -d "$B1" ] || die "warm needs the build folder of cold"
  [ "$(git -C "$SRC" rev-parse HEAD)" = "$(commit_of 1)" ] || die "warm runs at c1, after cold"
  local i=1
  while [ $i -le "$WARM_RUNS" ]; do
    need_space
    clean_build "$B1"
    server_start
    "$SCCACHE" --zero-stats >/dev/null 2>&1
    build "$B1" "warm$i"
    baseline "$B1"
    if [ $i -eq "$WARM_RUNS" ]; then smoke "$B1" "warm$i" >"$T/smoke.json"; fi
    row warm c1 "$B1" cache "rep=$i"
    i=$((i + 1))
  done
}

# The outputs (relative to BUILDDIR) of the compile entries that the default build compiles, the
# same filter as count_n, sorted.
default_outputs() { # builddir
  [ "$BUILD_SYS" != make ] || die "hits-fill and hits-warm need a ninja build"
  ninja -C "$1" -t commands >"$T/default-commands" 2>/dev/null || : >"$T/default-commands"
  python3 -I -c '
import json, os, re, sys
c = json.load(open(sys.argv[1]))
build = os.path.dirname(os.path.abspath(sys.argv[1]))
ext = {".c", ".cc", ".cpp", ".cxx", ".c++", ".C", ".m", ".mm"}
outs = set()
for line in open(sys.argv[2]):
    m = re.search(r" -o (\S+)", line)
    if m:
        outs.add(os.path.normpath(m.group(1)))
res = set()
for e in c:
    if os.path.splitext(e["file"])[1] not in ext:
        continue
    o = e.get("output")
    if o is None:
        m = re.search(r" -o (\S+)", e.get("command") or " ".join(e.get("arguments", [])))
        o = m.group(1) if m else None
    if o is None:
        continue
    o = os.path.relpath(os.path.normpath(os.path.join(e.get("directory", build), o)), build)
    if not outs or o in outs:
        res.add(o)
for o in sorted(res):
    print(o)
' "$1/compile_commands.json" "$T/default-commands"
}

# hits_pick BUILDDIR K FILE: K outputs of the default build, every m-th (m = floor(N / K)) of the
# sorted list; K = 0 or K >= N takes all. Prints K.
hits_pick() {
  local all=$T/all-outputs n m k=$2
  default_outputs "$1" >"$all"
  n=$(wc -l <"$all" | tr -d ' ')
  [ "$n" -gt 0 ] || die "no compile outputs in $1"
  if [ "$k" -eq 0 ] || [ "$k" -ge "$n" ]; then k=$n; fi
  m=$((n / k))
  awk -v m="$m" -v k="$k" '(NR - 1) % m == 0 && c < k { print; c++ }' "$all" >"$3"
  rm -f "${all:?}"
  hits_check "$3"
  wc -l <"$3" | tr -d ' '
}
# hits_check FILE: each entry of a hits list is a path in the build folder: not absolute, no
# "..", no glob character and no space; else the script stops. The entries go to rm and,
# unquoted, to the ninja line.
hits_check() {
  local o
  while IFS= read -r o; do
    case "$o" in
      /* | *..* | *'*'* | *'?'* | *'['* | *' '*) die "hits list $1: an entry is absolute, has '..', a glob character or a space" ;;
    esac
  done <"$1"
}
hits_file() { if [ "$PUBLIC" = 1 ]; then echo "$WORK/hits.txt"; else echo "$WORK/private/hits.txt"; fi; }

# hits-fill: as cold up to the configure, then the K sampled outputs are built (with the
# compiles that they wait for).
step_hits_fill() {
  local k list fill_n
  list=$(hits_file)
  need_space
  src_prepare
  server_stop
  [ ! -d "$M2" ] || { git -C "$SRC" worktree remove --force "$M2" 2>/dev/null || safe_rm "$M2"; }
  git -C "$SRC" worktree prune
  safe_rm "$WORK/store"
  safe_rm "$B1"
  rm -f "${WORK:?}/baseline-cache.json" "${list:?}" "${WORK:?}/hits-fill.done"
  git -C "$SRC" checkout -qf "$(commit_of 1)"
  configure "$SRC" "$B1" "$SCCACHE"
  k=$(hits_pick "$B1" "$SAMPLE_K" "$list")
  # Ninja also builds what the K outputs wait for (the order-only dependencies of their
  # targets), so the fill runs more compiles than K: count the calls of the cache client in the
  # commands of the targets. They are n of the row, and the gate gets minutes for them.
  # shellcheck disable=SC2046
  fill_n=$(ninja -C "$B1" -t commands $(cat "$list") | grep -cF -- "$SCCACHE " || true)
  [ "${fill_n:-0}" -ge "$k" ] || die "hits-fill: ninja lists $fill_n cache compiles for $k outputs"
  if [ "$PROFILE" = 1 ]; then
    EXPECT_MIN=$(scale_minutes "$EXPECT_MIN" "$k" "$fill_n") || die "hits-fill: cannot scale EXPECT_MIN"
  fi
  echo "hits-fill: $k sampled outputs, $fill_n compiles with their dependencies${EXPECT_MIN:+, expected $EXPECT_MIN min}"
  server_start
  "$SCCACHE" --zero-stats >/dev/null 2>&1
  # shellcheck disable=SC2046 # one output per line, no spaces in the outputs of CMake
  build "$B1" hits-fill $(cat "$list")
  ROW_N=$fill_n
  row hits-fill c1 "$B1" cache "sample_k=$k"
  touch "$WORK/hits-fill.done"
}

# hits-warm: the K outputs again, from the store of hits-fill (or of cold with HITS_FROM_COLD=1).
step_hits_warm() {
  local k list o
  list=$(hits_file)
  [ -d "$B1" ] && [ -d "$WORK/store" ] || die "hits-warm needs the build folder and the store of hits-fill"
  [ "$(git -C "$SRC" rev-parse HEAD)" = "$(commit_of 1)" ] || die "hits-warm runs at c1"
  if [ "${HITS_FROM_COLD:-0}" = 1 ]; then
    k=$(hits_pick "$B1" "$SAMPLE_K" "$list")
  else
    [ -e "$WORK/hits-fill.done" ] && [ -s "$list" ] || die "hits-warm needs the list of hits-fill"
    k=$(wc -l <"$list" | tr -d ' ')
  fi
  need_space
  hits_check "$list"
  while IFS= read -r o; do
    [ -n "$o" ] || continue
    rm -f -- "${B1:?}/$o"
  done <"$list"
  server_start
  "$SCCACHE" --zero-stats >/dev/null 2>&1
  # shellcheck disable=SC2046
  build "$B1" hits-warm $(cat "$list")
  ROW_N=$k
  row hits-warm c1 "$B1" cache "sample_k=$k" "expect_hits=$k"
}

# Objects of DIR that hold a spelling of ROOT, except where the match goes on with SUFFIX.
# Prints "BAD EXCUSED". A match is excused when the compile lines of DIR (DB) give that path
# themselves (for example a -D value with a path of the first checkout): a build with no cache
# writes it into the object too, so it is not a fault of the cache.
path_gate() { # dir suffix db root...
  python3 -I - "$@" <<'PY'
import json, os, re, sys
top, suffix, db = sys.argv[1], sys.argv[2].encode(), sys.argv[3]
roots = sorted({r.encode() for r in sys.argv[4:]}, key=len, reverse=True)
flags = set()
for e in (json.load(open(db)) if os.path.exists(db) else []):  # make: no compile database
    cmd = (e.get("command") or " ".join(e.get("arguments", []))).encode()
    for root in roots:
        for m in re.finditer(re.escape(root) + rb"[^\s\"'\\]*", cmd):
            if not m.group(0)[len(root):].startswith(suffix):
                flags.add(m.group(0))
end = re.compile(rb"[\x00\s\"'\\]")
bad = excused = 0
for d, _, files in os.walk(top):
    for name in files:
        if not name.endswith(".o"):
            continue
        p = os.path.join(d, name)
        data = open(p, "rb").read()
        hit = ex = False
        for root in roots:
            i = data.find(root)
            while i >= 0:
                if not data.startswith(suffix, i + len(root)):
                    m = end.search(data, i)
                    text = data[i:m.start() if m else len(data)]
                    if any(text.startswith(f) for f in flags):
                        ex = True
                    else:
                        hit = True
                        break
                i = data.find(root, i + 1)
            if hit:
                break
        if hit:
            bad += 1
            print("path of the first folder in", p, file=sys.stderr)
        elif ex:
            excused += 1
print(bad, excused)
PY
}

# The misses of the second folder, split by the reason (from the debug log of its server):
# compiles that the path-text rule keeps per folder (a basedir is left in the preprocessed text),
# and of them those whose compile line has a -D value with a path of the folder, against other
# misses. Counts only.
folder_split() { # log db folder-root -> JSON
  python3 -I - "$@" <<'PY'
import json, os, re, sys
log, db, root = sys.argv[1:4]
text = open(log, errors="replace").read()
from collections import Counter
# The log names an output by its file name only, and two targets can have the same file name,
# so count log lines per name.
miss = Counter(re.findall(r"\[([^\]\n]+)\]: Cache miss", text))
kept = Counter(re.findall(r"\[([^\]\n]+)\]: a basedir is left in the preprocessed text", text))
freed = Counter(re.findall(r"\[([^\]\n]+)\]: no path define reaches the text", text))
define = re.compile(r"-D[A-Za-z_][A-Za-z0-9_]*=[^ ]*" + re.escape(root))
with_define = set()
n_define = 0
for e in (json.load(open(db)) if os.path.exists(db) else []):  # make: no compile database
    cmd = e.get("command") or " ".join(e.get("arguments", []))
    if define.search(cmd):
        n_define += 1
        # The log names an output by its file name only, so match by file name.
        with_define.add(os.path.basename(e.get("output") or ""))
km = miss & kept  # per name: the smaller count
print(json.dumps({
    "misses": sum(miss.values()),
    "kept_per_folder": sum(km.values()),
    "kept_with_path_define": sum(v for o, v in km.items() if os.path.basename(o) in with_define),
    "other_misses": sum(miss.values()) - sum(km.values()),
    "compiles_with_path_define": n_define,
    "freed_by_rule_k": sum(freed.values()),
}, sort_keys=True))
PY
}

# Objects of DIR that hold the absolute path of the second folder (their own folder): a path
# that is not the same on another machine or in another worktree.
own_paths() { # dir
  local g
  g=$(path_gate "$1" /__none__ /nonexistent "$M2" "$WORK_GIVEN/src/.claude/worktrees/m2" 2>/dev/null)
  echo "${g% *}"
}

ninja_compiles() { # compiles that a second build would run (0 after a good build)
  if [ "$BUILD_SYS" = make ]; then
    (cd "$1" && make -n CC="$(cat .launcher) $CC" sqlite3d) | grep -cE ' -c ' || true
  else
    (cd "$1" && ninja -n) | grep -cE 'Building (C|CXX) object' || true
  fi
}
clean_build() { # builddir: delete the outputs, keep the configure
  if [ "$BUILD_SYS" = make ]; then
    make -C "$1" clean >/dev/null
  else
    cmake --build "$1" --target clean -j "$JOBS" >/dev/null
  fi
}
# Objects of DIR1 against the same paths in DIR2: prints "OBJECTS DIFFER" (a missing one differs).
objs_cmp() {
  python3 -I - "$1" "$2" <<'PY'
import os, sys
a, b = sys.argv[1:3]
n = d = 0
for top, _, files in os.walk(a):
    for name in files:
        if not name.endswith(".o"):
            continue
        p = os.path.join(top, name)
        q = os.path.join(b, os.path.relpath(p, a))
        n += 1
        if not os.path.exists(q) or open(p, "rb").read() != open(q, "rb").read():
            d += 1
            print("differs:", os.path.relpath(p, a), file=sys.stderr)
print(n, d)
PY
}

step_folder() {
  need_space
  [ -d "$B1" ] || die "folder needs the build folder of cold"
  [ ! -d "$M2" ] || { git -C "$SRC" worktree remove --force "$M2" 2>/dev/null || safe_rm "$M2"; }
  git -C "$SRC" worktree prune
  git -C "$SRC" worktree add -q --detach "$M2" "$(commit_of 1)"
  configure "$M2" "$B2" "$SCCACHE"
  server_start "$LOGS/folder-server.log" # debug log for this one build: the miss split
  "$SCCACHE" --zero-stats >/dev/null 2>&1
  build "$B2" folder
  baseline "$B2"
  local g compiles split
  g=$(path_gate "$B2" /.claude/worktrees/m2 "$B2/compile_commands.json" "$SRC" "$WORK_GIVEN/src" 2>"$LOGS/folder-gate.log")
  compiles=$(ninja_compiles "$B2")
  split=$(folder_split "$LOGS/folder-server.log" "$B2/compile_commands.json" "$M2")
  smoke "$B2" folder >"$T/smoke.json"
  row folder c1 "$B2" cache "gate_path_objects=${g% *}" "gate_excused_objects=${g#* }" \
    "gate_ninja_compiles=$compiles" "folder_split=$split" \
    "folder_objects=$(objs_cmp "$B1" "$B2" 2>"$LOGS/folder-objects.log")"
  git -C "$SRC" worktree remove --force "$M2"
  git -C "$SRC" worktree prune
}

step_series() {
  [ -d "$B1" ] || die "series needs the build folder of cold"
  local k=2 total
  total=$(n_commits)
  while [ $k -le "$total" ]; do
    need_space
    local before
    git -C "$SRC" checkout -qf "$(commit_of $k)"
    # Configure again before the server starts and the stats are zeroed: else CMake runs its
    # configure inside the timed build, and its compiler checks count as compiles.
    configure "$SRC" "$B1" "$SCCACHE"
    clean_build "$B1"
    before=$(cat "$WORK/last-disk.txt" 2>/dev/null || echo 0)
    server_start
    "$SCCACHE" --zero-stats >/dev/null 2>&1
    build "$B1" "series-c$k"
    baseline "$B1"
    row series "c$k" "$B1" cache "disk_before=$before"
    k=$((k + 1))
  done
}

step_nocache() {
  need_space
  src_prepare
  local b=$WORK/nocache-build
  safe_rm "$b"
  git -C "$SRC" checkout -qf "$(commit_of 1)"
  # shellcheck disable=SC2046 # the map flag of the arms; it holds no spaces
  configure "$SRC" "$b" /usr/bin/env $(ccache_flags "$SRC")
  build "$b" nocache
  smoke "$b" nocache >"$T/smoke.json"
  row nocache c1 "$b" nocache
  safe_rm "$b"
}

# A build with no cache in the first folder and in a git worktree, with the map flag of the arms:
# a hit in a second folder is right only when the compiler gives the same object there.
step_ident() {
  need_space
  src_prepare
  local r1=$SRC r2=$M2 i1 i2 res
  i1=$SRC${SUB:+/$SUB}/build-ident
  i2=$M2${SUB:+/$SUB}/build-ident
  [ ! -d "$M2" ] || { git -C "$SRC" worktree remove --force "$M2" 2>/dev/null || safe_rm "$M2"; }
  git -C "$SRC" worktree prune
  git -C "$SRC" checkout -qf "$(commit_of 1)"
  git -C "$SRC" worktree add -q --detach "$M2" "$(commit_of 1)"
  safe_rm "$i1"
  # shellcheck disable=SC2046
  configure "$r1" "$i1" /usr/bin/env $(ccache_flags "$r1")
  build "$i1" ident-1
  # shellcheck disable=SC2046
  configure "$r2" "$i2" /usr/bin/env $(ccache_flags "$r2")
  build "$i2" ident-2
  res=$(objs_cmp "$i1" "$i2" 2>"$LOGS/ident-objects.log")
  ident_key >"$WORK/ident.key"
  printf '{"objects": %s, "differ": %s}\n' "${res% *}" "${res#* }" >"$WORK/ident.json"
  echo "ident: $(cat "$WORK/ident.json")"
  git -C "$SRC" worktree remove --force "$M2"
  git -C "$SRC" worktree prune
  safe_rm "$i1"
  [ "${res#* }" = 0 ] || echo "ident: WARNING: objects of the two folders differ with no cache (see $LOGS/ident-objects.log)"
}

# ---------------------------------------------------------------- two machines (D-26)
peer_fields() { "$SLICECACHE" stats --json 2>/dev/null | grep -oE "\"$1\": *[0-9]+" | grep -oE '[0-9]+$' || echo 0; }

step_serve() { # after cold: the store of this machine serves the peer, detached from this script
  [ -n "${PEER_KEY_FILE:-}" ] || die "serve needs PEER_KEY_FILE"
  [ -d "$WORK/store" ] || die "serve needs the store of cold"
  server_stop
  local detach=
  ! command -v setsid >/dev/null 2>&1 || detach=setsid
  SCCACHE_START_SERVER=1 SCCACHE_NO_DAEMON=1 $detach nohup "$SCCACHE" >>"$LOGS/serve.out" 2>&1 </dev/null &
  echo $! >"$WORK/serve.pid"
  local i=0
  until "$SLICECACHE" stats --json >/dev/null 2>&1; do
    i=$((i + 1))
    [ $i -le 60 ] || die "the serving server does not start (see $LOGS/serve.out)"
    sleep 0.5
  done
  KEEP_SERVER=1
  echo "serve: pid $(cat "$WORK/serve.pid"), entries $(peer_fields entries)"
}

step_unserve() {
  echo "unserve: bytes_sent $(peer_fields bytes_sent), peers $(peer_fields peers)"
  server_stop
  if [ -s "$WORK/serve.pid" ]; then
    local pid
    pid=$(cat "$WORK/serve.pid")
    local i=0
    while kill -0 "$pid" 2>/dev/null; do # it exits a moment after its socket closes
      i=$((i + 1))
      [ $i -le 30 ] || die "the serving server $pid still runs"
      sleep 1
    done
    rm -f "${WORK:?}/serve.pid"
  fi
  echo "unserve: stopped"
}

wait_peer() {
  local i=0
  until [ "$(peer_fields peers)" -ge 1 ]; do
    i=$((i + 1))
    [ $i -le 120 ] || die "no peer after 120 s"
    sleep 1
  done
}

step_peer() {
  [ -n "${PEER_KEY_FILE:-}" ] || die "peer needs PEER_KEY_FILE"
  need_space
  src_prepare
  local rep=1 runs=${PEER_RUNS:-3}
  while [ $rep -le "$runs" ]; do
    need_space
    server_stop
    safe_rm "$B1"
    git -C "$SRC" checkout -qf "$(commit_of 1)"
    # The compiler checks of the configure go through the launcher and can start a server:
    # stop it and delete the store after the configure, so each entry of the build comes from the peer.
    configure "$SRC" "$B1" "$SCCACHE"
    server_stop
    safe_rm "$WORK/store"
    server_start
    wait_peer
    "$SCCACHE" --zero-stats >/dev/null 2>&1
    build "$B1" "peer$rep"
    if [ $rep -eq "$runs" ]; then smoke "$B1" "peer$rep" >"$T/smoke.json"; fi
    row peer c1 "$B1" cache "rep=$rep"
    rep=$((rep + 1))
  done
}

step_local() { # the store that the last peer run filled, with no peer needed
  [ -d "$B1" ] && [ -d "$WORK/store" ] || die "local needs the build folder and the store of peer"
  need_space
  clean_build "$B1"
  server_start
  "$SCCACHE" --zero-stats >/dev/null 2>&1
  build "$B1" local
  row local c1 "$B1" cache
}

# ---------------------------------------------------------------- ccache reference (D-22)
# Stock ccache with its own CCACHE_DIR and config file in WORK; the owner's ccache folder and
# config are never used. The config follows docs/cpp.md: base_dir = the root of the clone, the
# sloppiness of the owner's config, max_size 100G, hash_dir at its default (true), and
# -ffile-prefix-map=<root>=. in the C and C++ flags of each folder (with the map, ccache hashes
# the mapped folder of the compile, so the worktree gets hits; hash_dir = false without the map
# would give the worktree objects with the paths of the first folder).
CB1=$SRC${SUB:+/$SUB}/build-ccache
CB2=$M2${SUB:+/$SUB}/build-ccache
CCACHE_BIN=
CCACHE_ARM=ccache
[ "$REF_DEFAULT" = 1 ] && CCACHE_ARM="plain ccache (default)"
ccache_setup() {
  CCACHE_BIN=$(command -v ccache) || die "ccache is not on PATH"
  # The variables of the ccache arm (phase 9) must not reach the reference arm.
  unset CCACHE_REMOTE_STORAGE CCACHE_REMOTE_ONLY CCACHE_NOCOMPRESS CCACHE_BASEDIR XDG_STATE_HOME
  local sloppy
  sloppy=$("$CCACHE_BIN" -k sloppiness 2>/dev/null || true) # the owner's value, read only
  export CCACHE_DIR=$WORK/ccache CCACHE_CONFIGPATH=$WORK/ccache.conf
  if [ "$REF_DEFAULT" = 1 ]; then
    : >"$CCACHE_CONFIGPATH" # out of the box: each setting at its default
  else
    {
      echo "base_dir = $SRC"
      echo "max_size = 100G"
      [ -z "$sloppy" ] || echo "sloppiness = $sloppy"
    } >"$CCACHE_CONFIGPATH"
  fi
  CCACHE_CONF_JSON=$("$CCACHE_BIN" -p | python3 -I -c '
import json, re, sys
src = sys.argv[1]
keep = ("base_dir", "hash_dir", "compression", "compression_level", "direct_mode", "depend_mode",
        "sloppiness", "max_size", "file_clone", "hard_link", "inode_cache", "remote_storage")
out = {}
for line in sys.stdin:
    m = re.match(r"\(([^)]*)\) (\w+) = (.*)$", line.rstrip("\n"))
    if m and m.group(2) in keep:
        out[m.group(2)] = m.group(3).replace(src, "<clone>")
print(json.dumps(out, sort_keys=True))
' "$SRC")
  # The settings are read first and then searched: grep -q in a pipe can stop ccache before it
  # writes all, and with pipefail good settings then count as wrong.
  local conf
  conf=$("$CCACHE_BIN" -p)
  if [ "$REF_DEFAULT" = 1 ]; then
    # Only cache_dir (WORK) may come from somewhere other than the defaults.
    grep -qxF "(environment) cache_dir = $CCACHE_DIR" <<<"$conf" \
      || die "ccache does not use the cache folder in WORK"
    ! grep -v '^(default) ' <<<"$conf" | grep -vxF "(environment) cache_dir = $CCACHE_DIR" \
      || die "ccache has a setting that is not its default (see above)"
  else
    grep -q "^($CCACHE_CONFIGPATH) base_dir = $SRC\$" <<<"$conf" \
      || die "ccache does not read the config file in WORK"
  fi
}
ccache_flags() { # root: the map flag as CMake arguments (make: the flag, for CFLAGS)
  if [ "$REF_DEFAULT" = 1 ]; then
    return 0 # out of the box: no map flag
  elif [ "$BUILD_SYS" = make ]; then
    echo "-ffile-prefix-map=$1=."
  else
    echo "-DCMAKE_C_FLAGS=-ffile-prefix-map=$1=." "-DCMAKE_CXX_FLAGS=-ffile-prefix-map=$1=."
  fi
}

ccache_cold() {
  need_space
  src_prepare
  ccache_setup
  [ ! -d "$M2" ] || { git -C "$SRC" worktree remove --force "$M2" 2>/dev/null || safe_rm "$M2"; }
  git -C "$SRC" worktree prune
  git -C "$SRC" checkout -qf "$(commit_of 1)"
  rm -f "${WORK:?}/ccache-cold.done"
  safe_rm "$CCACHE_DIR"
  safe_rm "$CB1"
  # shellcheck disable=SC2046 # the flags hold no spaces
  configure "$SRC" "$CB1" "$CCACHE_BIN" $(ccache_flags "$SRC")
  "$CCACHE_BIN" -z >/dev/null
  build "$CB1" ccache-cold
  row cold c1 "$CB1" ccache "ccache_conf=$CCACHE_CONF_JSON" "arm=$CCACHE_ARM"
  touch "$WORK/ccache-cold.done"
}

ccache_warm() {
  [ -e "$WORK/ccache-cold.done" ] && [ -d "$CB1" ] || die "ccache-warm needs the build of ccache-cold"
  ccache_setup
  git -C "$SRC" checkout -qf "$(commit_of 1)"
  local i=1
  while [ $i -le "$WARM_RUNS" ]; do
    need_space
    clean_build "$CB1"
    "$CCACHE_BIN" -z >/dev/null
    build "$CB1" "ccache-warm$i"
    if [ $i -eq "$WARM_RUNS" ]; then smoke "$CB1" "ccache-warm$i" >"$T/smoke.json"; fi
    row warm c1 "$CB1" ccache "rep=$i" "ccache_conf=$CCACHE_CONF_JSON" "arm=$CCACHE_ARM"
    i=$((i + 1))
  done
}

ccache_folder() { # a worktree inside the first folder, as for slicecache
  [ -e "$WORK/ccache-cold.done" ] || die "ccache-folder needs the cache of ccache-cold"
  need_space
  ccache_setup
  local g compiles
  [ ! -d "$M2" ] || { git -C "$SRC" worktree remove --force "$M2" 2>/dev/null || safe_rm "$M2"; }
  git -C "$SRC" worktree prune
  git -C "$SRC" worktree add -q --detach "$M2" "$(commit_of 1)"
  # shellcheck disable=SC2046
  configure "$M2" "$CB2" "$CCACHE_BIN" $(ccache_flags "$M2")
  "$CCACHE_BIN" -z >/dev/null
  build "$CB2" ccache-folder
  g=$(path_gate "$CB2" /.claude/worktrees/m2 "$CB2/compile_commands.json" "$SRC" "$WORK_GIVEN/src" 2>"$LOGS/ccache-folder-gate.log")
  compiles=$(ninja_compiles "$CB2")
  smoke "$CB2" ccache-folder >"$T/smoke.json"
  # The path gate of ccache is recorded, not a validity check: it measures ccache.
  row folder c1 "$CB2" ccache "path_gate_objects=${g% *}" "gate_excused_objects=${g#* }" \
    "gate_ninja_compiles=$compiles" "ccache_conf=$CCACHE_CONF_JSON" "arm=$CCACHE_ARM" \
    "own_path_objects=$(own_paths "$CB2")" \
    "folder_objects=$(objs_cmp "$CB1" "$CB2" 2>"$LOGS/ccache-folder-objects.log")"
  git -C "$SRC" worktree remove --force "$M2"
  git -C "$SRC" worktree prune
}

# ---------------------------------------------------------------- ccache arm (phase 9, CCH-05)
# ccache is the launcher and slicecache is its remote storage, through the lines that
# `slicecache setup --ccache` writes. Setup runs with HOME, CARGO_HOME and TMPDIR in WORK, so it
# writes only below WORK/ccache-home; the script then sources the env file that setup wrote.
# docs/cpp.md: base_dir = the root of the folder that is built, and -ffile-prefix-map=<root>=.
# in the C and C++ flags; hash_dir stays at its default (true). The script starts the server
# before each build, so the helper finds it and never starts one.
HB1=$SRC${SUB:+/$SUB}/build-ccache-helper
HB2=$M2${SUB:+/$SUB}/build-ccache-helper
HELPER_READY=0
HELPER_CCACHE_BIN=
# helper_setup: the setup (slicecache setup --ccache) runs one time per call of this script; the
# variables of the arm are set again before each helper step, because a reference step in the
# same call (ccache_setup) unsets them and sets CCACHE_BIN and CCACHE_DIR to its own.
helper_setup() {
  local helper ver chome=$WORK/ccache-home envsh
  envsh=$chome/.local/share/slicecache/env.sh
  if [ "$HELPER_READY" = 0 ]; then
    helper=$(dirname "$SLICECACHE")/ccache-storage-slicecache
    [ -x "$helper" ] || die "missing program $helper (it must be next to $SLICECACHE)"
    HELPER_CCACHE_BIN=${CCACHE_GIVEN:-$(command -v ccache)} || die "ccache is not on PATH (or set CCACHE_BIN)"
    # Read first, then cut: head in a pipe can stop ccache before it writes all (pipefail).
    ver=$("$HELPER_CCACHE_BIN" --version 2>/dev/null) || ver=
    ver=$(sed -n '1s/^ccache version \([0-9][0-9]*\.[0-9][0-9]*\).*/\1/p' <<<"$ver")
    [ -n "$ver" ] || die "cannot read the version of $HELPER_CCACHE_BIN"
    [ "${ver%%.*}" -gt 4 ] || { [ "${ver%%.*}" -eq 4 ] && [ "${ver#*.}" -ge 13 ]; } \
      || die "$HELPER_CCACHE_BIN is ccache $ver; the arm needs 4.13 or later"
    # A server that the helper starts reads only the config file and the store of the URL (C9-03):
    # give it the settings of the server of this script (with STORE_LIMIT=default, no store limit:
    # the limit of the binary holds, as for the server of this script).
    {
      printf 'socket = "%s"\n' "$SLICECACHE_SOCKET"
      [ -n "$STORE_LIMIT" ] || printf 'max_store_bytes = %s\n' "$max_store"
      grep -q '^mdns' "$WORK/config.toml" || printf 'mdns = false\n'
    } >>"$WORK/config.toml"
    mkdir -p "$chome" "$WORK/state"
    env -i HOME="$chome" PATH="$PATH" SHELL=/bin/sh CARGO_HOME="$chome/.cargo" TMPDIR="$T" \
      SLICECACHE_CONFIG="$WORK/config.toml" SLICECACHE_STORE="$WORK/store" \
      "$SLICECACHE" setup --ccache >"$LOGS/setup-ccache.log" 2>&1 \
      || { cat "$LOGS/setup-ccache.log"; die "slicecache setup --ccache failed"; }
    [ -f "$envsh" ] || die "setup wrote no $envsh"
    grep -q "@store=$WORK/store'" "$envsh" || die "$envsh does not name the store $WORK/store"
    HELPER_READY=1
  fi
  CCACHE_BIN=$HELPER_CCACHE_BIN
  # shellcheck disable=SC1090 # the file that setup wrote: the three ccache lines (C9-14)
  . "$envsh"
  [ -n "${CCACHE_REMOTE_STORAGE:-}" ] && [ "${CCACHE_REMOTE_ONLY:-}" = 1 ] && [ "${CCACHE_NOCOMPRESS:-}" = 1 ] \
    || die "the env file of setup did not set the ccache variables"
  HELPER_STORE=$(printf '%s' "$CCACHE_REMOTE_STORAGE" | sed -n 's/.*@store=\([^ ]*\).*/\1/p')
  export CCACHE_DIR=$WORK/ccache-dir CCACHE_CONFIGPATH=$WORK/ccache-helper.conf
  export XDG_STATE_HOME=$WORK/state # the log of the helper; it has the HOME of the build
  : >"$CCACHE_CONFIGPATH"
  HELPERS_ON=1
}

helper_conf() { # the ccache settings in force, as JSON; paths of WORK as $WORK
  "$CCACHE_BIN" -p | python3 -I -c '
import json, re, sys
work = sys.argv[1]
keep = ("base_dir", "hash_dir", "compression", "direct_mode", "depend_mode", "sloppiness",
        "remote_only", "remote_storage", "file_clone", "hard_link", "inode_cache")
out = {}
for line in sys.stdin:
    m = re.match(r"\(([^)]*)\) (\w+) = (.*)$", line.rstrip("\n"))
    if m and m.group(2) in keep:
        out[m.group(2)] = m.group(3).replace(work, "$WORK")
print(json.dumps(out, sort_keys=True))
' "$WORK"
}

# helper_configure ROOT BUILDDIR: the configure runs its compiler checks with ccache off, so no
# helper and no server start before the server of the script.
helper_configure() {
  (
    export CCACHE_DISABLE=1
    # shellcheck disable=SC2046 # the flags hold no spaces
    configure "$1" "$2" "$CCACHE_BIN" $(ccache_flags "$1")
  )
}

# The server of the script, then the stats socket: the owner binds the CRSH socket before it.
helper_server_start() {
  local i=0
  server_start
  until store_alive; do
    i=$((i + 1))
    [ $i -le 30 ] || die "the store of the measurement server does not answer"
    sleep 1
  done
}

helper_build() { # root builddir name: the timed build with base_dir = root
  export CCACHE_BASEDIR=$1
  "$CCACHE_BIN" --zero-stats >/dev/null
  build "$2" "$3"
}

helper_cold() {
  need_space
  src_prepare
  helper_setup
  server_stop
  [ ! -d "$M2" ] || { git -C "$SRC" worktree remove --force "$M2" 2>/dev/null || safe_rm "$M2"; }
  git -C "$SRC" worktree prune
  git -C "$SRC" checkout -qf "$(commit_of 1)"
  rm -f "${WORK:?}/ccache-helper-cold.done"
  safe_rm "$WORK/store"
  safe_rm "$CCACHE_DIR"
  safe_rm "$HB1"
  helper_configure "$SRC" "$HB1"
  helper_server_start
  helper_build "$SRC" "$HB1" ccache-helper-cold
  row ccache-cold c1 "$HB1" ccache-helper "ccache_conf=$(helper_conf)" "helper_store=$HELPER_STORE"
  touch "$WORK/ccache-helper-cold.done"
}

helper_warm() {
  [ -e "$WORK/ccache-helper-cold.done" ] && [ -d "$HB1" ] || die "ccache-warm needs the build of ccache-cold"
  helper_setup
  git -C "$SRC" checkout -qf "$(commit_of 1)"
  local i=1
  while [ $i -le "$WARM_RUNS" ]; do
    need_space
    clean_build "$HB1"
    helper_server_start
    helper_build "$SRC" "$HB1" "ccache-helper-warm$i"
    if [ $i -eq "$WARM_RUNS" ]; then smoke "$HB1" "ccache-helper-warm$i" >"$T/smoke.json"; fi
    row ccache-warm c1 "$HB1" ccache-helper "rep=$i" "ccache_conf=$(helper_conf)" "helper_store=$HELPER_STORE"
    i=$((i + 1))
  done
}

helper_folder() { # a git worktree inside the first folder, as for the other arms
  [ -e "$WORK/ccache-helper-cold.done" ] || die "ccache-folder needs the store of ccache-cold"
  need_space
  helper_setup
  local g compiles
  [ ! -d "$M2" ] || { git -C "$SRC" worktree remove --force "$M2" 2>/dev/null || safe_rm "$M2"; }
  git -C "$SRC" worktree prune
  git -C "$SRC" worktree add -q --detach "$M2" "$(commit_of 1)"
  helper_configure "$M2" "$HB2"
  helper_server_start
  helper_build "$M2" "$HB2" ccache-helper-folder
  g=$(path_gate "$HB2" /.claude/worktrees/m2 "$HB2/compile_commands.json" "$SRC" "$WORK_GIVEN/src" 2>"$LOGS/ccache-helper-folder-gate.log")
  compiles=$(ninja_compiles "$HB2")
  smoke "$HB2" ccache-helper-folder >"$T/smoke.json"
  row ccache-folder c1 "$HB2" ccache-helper "path_gate_objects=${g% *}" "gate_excused_objects=${g#* }" \
    "gate_ninja_compiles=$compiles" "ccache_conf=$(helper_conf)" "helper_store=$HELPER_STORE" \
    "folder_objects=$(objs_cmp "$HB1" "$HB2" 2>"$LOGS/ccache-helper-folder-objects.log")"
  git -C "$SRC" worktree remove --force "$M2"
  git -C "$SRC" worktree prune
}

helper_peer() { # two machines: each entry of the build comes from the peer
  [ -n "${PEER_KEY_FILE:-}" ] || die "ccache-peer needs PEER_KEY_FILE"
  need_space
  src_prepare
  helper_setup
  local rep=1 runs=${PEER_RUNS:-3}
  while [ $rep -le "$runs" ]; do
    need_space
    helpers_stop
    server_stop
    safe_rm "$HB1"
    safe_rm "$WORK/store"
    safe_rm "$CCACHE_DIR"
    git -C "$SRC" checkout -qf "$(commit_of 1)"
    helper_configure "$SRC" "$HB1"
    helper_server_start
    wait_peer
    helper_build "$SRC" "$HB1" "ccache-helper-peer$rep"
    if [ $rep -eq "$runs" ]; then smoke "$HB1" "ccache-helper-peer$rep" >"$T/smoke.json"; fi
    row ccache-peer c1 "$HB1" ccache-helper "rep=$rep" "ccache_conf=$(helper_conf)" "helper_store=$HELPER_STORE"
    rep=$((rep + 1))
  done
}

# ---------------------------------------------------------------- stock sccache reference
# Stock sccache (SCCACHE_REF_BIN, the same version as the fork) with a local disk cache in WORK,
# an empty config file, its own server socket, and SCCACHE_BASEDIRS = the root of the folder that
# is built; the map flag -ffile-prefix-map=<root>=. is in the C and C++ flags, as for ccache.
# Stock sccache 0.21 strips the basedirs from the arguments and the preprocessed text.
SB1=$SRC${SUB:+/$SUB}/build-sccache
SB2=$M2${SUB:+/$SUB}/build-sccache
SREF_READY=0
SREF_ARM=sccache
sref_basedirs() { # root: SCCACHE_BASEDIRS = the root of the folder that is built (not out of the box)
  [ "$REF_DEFAULT" = 1 ] || export SCCACHE_BASEDIRS=$1
}
sref_setup() {
  [ "$SREF_READY" = 0 ] || return 0
  [ -n "$SCCACHE_REF" ] && [ -x "$SCCACHE_REF" ] || die "sccache-ref needs SCCACHE_REF_BIN (a stock sccache)"
  SCCACHE=$SCCACHE_REF # server_start, server_stop and row use it
  export SCCACHE_DIR=$WORK/sccache-ref SCCACHE_CONF=$WORK/sccache-ref.toml
  export SCCACHE_SERVER_UDS=$WORK/sccache-ref.sock
  if [ "$REF_DEFAULT" = 1 ]; then
    SREF_ARM="plain sccache (default)" # out of the box: no cache size, no SCCACHE_BASEDIRS
  else
    export SCCACHE_CACHE_SIZE=100G
  fi
  : >"$SCCACHE_CONF"
  SREF_READY=1
}

sref_cold() {
  need_space
  src_prepare
  sref_setup
  server_stop
  [ ! -d "$M2" ] || { git -C "$SRC" worktree remove --force "$M2" 2>/dev/null || safe_rm "$M2"; }
  git -C "$SRC" worktree prune
  git -C "$SRC" checkout -qf "$(commit_of 1)"
  rm -f "${WORK:?}/sccache-ref-cold.done"
  safe_rm "$SB1"
  sref_basedirs "$SRC"
  # shellcheck disable=SC2046
  configure "$SRC" "$SB1" "$SCCACHE" $(ccache_flags "$SRC")
  server_stop # the compiler checks of the configure can start a server
  safe_rm "$SCCACHE_DIR"
  server_start
  "$SCCACHE" --zero-stats >/dev/null 2>&1
  build "$SB1" sccache-ref-cold
  row cold c1 "$SB1" sccache "arm=$SREF_ARM"
  touch "$WORK/sccache-ref-cold.done"
}

sref_warm() {
  [ -e "$WORK/sccache-ref-cold.done" ] && [ -d "$SB1" ] || die "sccache-ref-warm needs the build of sccache-ref-cold"
  sref_setup
  git -C "$SRC" checkout -qf "$(commit_of 1)"
  sref_basedirs "$SRC"
  local i=1
  while [ $i -le "$WARM_RUNS" ]; do
    need_space
    clean_build "$SB1"
    server_start
    "$SCCACHE" --zero-stats >/dev/null 2>&1
    build "$SB1" "sccache-ref-warm$i"
    if [ $i -eq "$WARM_RUNS" ]; then smoke "$SB1" "sccache-ref-warm$i" >"$T/smoke.json"; fi
    row warm c1 "$SB1" sccache "rep=$i" "arm=$SREF_ARM"
    i=$((i + 1))
  done
}

sref_folder() { # a git worktree inside the first folder, as for the other arms
  [ -e "$WORK/sccache-ref-cold.done" ] || die "sccache-ref-folder needs the cache of sccache-ref-cold"
  need_space
  sref_setup
  local g compiles
  [ ! -d "$M2" ] || { git -C "$SRC" worktree remove --force "$M2" 2>/dev/null || safe_rm "$M2"; }
  git -C "$SRC" worktree prune
  git -C "$SRC" worktree add -q --detach "$M2" "$(commit_of 1)"
  sref_basedirs "$M2"
  # shellcheck disable=SC2046
  configure "$M2" "$SB2" "$SCCACHE" $(ccache_flags "$M2")
  server_start
  "$SCCACHE" --zero-stats >/dev/null 2>&1
  build "$SB2" sccache-ref-folder
  g=$(path_gate "$SB2" /.claude/worktrees/m2 "$SB2/compile_commands.json" "$SRC" "$WORK_GIVEN/src" 2>"$LOGS/sccache-ref-folder-gate.log")
  compiles=$(ninja_compiles "$SB2")
  smoke "$SB2" sccache-ref-folder >"$T/smoke.json"
  # As for ccache, the path gate of stock sccache is recorded, not a validity check.
  row folder c1 "$SB2" sccache "path_gate_objects=${g% *}" "gate_excused_objects=${g#* }" \
    "gate_ninja_compiles=$compiles" "arm=$SREF_ARM" "own_path_objects=$(own_paths "$SB2")" \
    "folder_objects=$(objs_cmp "$SB1" "$SB2" 2>"$LOGS/sccache-ref-folder-objects.log")"
  git -C "$SRC" worktree remove --force "$M2"
  git -C "$SRC" worktree prune
}

# The sccache-ref steps keep the variables of stock sccache in the environment: no other step
# may run after them in the same run.
n_ref=0
for s in "$@"; do
  case "$s" in sccache-ref*) n_ref=$((n_ref + 1)) ;; esac
done
[ "$n_ref" = 0 ] || [ "$n_ref" = $# ] || die "the sccache-ref steps must be the only steps of a run"

for s in "$@"; do
  echo "== $PROJECT: $s ($(now_iso))"
  CUR_STEP=$s
  case "$s" in
    count) step_count ;;
    cold) step_cold ;;
    warm) step_warm ;;
    folder) step_folder ;;
    series) step_series ;;
    nocache) step_nocache ;;
    serve) step_serve ;;
    unserve) step_unserve ;;
    peer) step_peer ;;
    local) step_local ;;
    toolchain) toolchain_text && echo ;;
    ccache-ref) ccache_cold && ccache_warm && ccache_folder ;;
    ccache-ref-cold) ccache_cold ;;
    ccache-ref-warm) ccache_warm ;;
    ccache-ref-folder) ccache_folder ;;
    ccache-cold) helper_cold ;;
    ccache-warm) helper_warm ;;
    ccache-folder) helper_folder ;;
    ccache-peer) helper_peer ;;
    ident) step_ident ;;
    hits-fill) step_hits_fill ;;
    hits-warm) step_hits_warm ;;
    sccache-ref) sref_cold && sref_warm && sref_folder ;;
    sccache-ref-cold) sref_cold ;;
    sccache-ref-warm) sref_warm ;;
    sccache-ref-folder) sref_folder ;;
    *) die "unknown step '$s'" ;;
  esac
done
echo "== done; rows in $ROWS"
