#!/usr/bin/env bash
# Measure a real CMake project through the linked sccache of slicecache (phase 8, CMEAS-01).
#   WORK=/path/to/work PROJECT=tiny|abseil|clang2rust cmake-front.sh STEP...
# Steps, in this order when given together:
#   count     configure once (no cache) and count N, the C/C++ entries of compile_commands.json
#   cold      empty store, configure, build at commit c1
#   warm      clean target, build again in the same folder (WARM_RUNS times)
#   folder    a git worktree at c1 inside the first folder, configure, build, path gate
#   series    for each later commit c2..cN: checkout, clean target, build
#   nocache   a build with the launcher /usr/bin/env, no cache, in its own folder
#   ccache-ref  stock ccache as a reference (plan 08-02)
# Each build appends one JSON row to $WORK/runs.jsonl. CPU time is the build command plus the
# sccache server, which runs the compiles; the server is started fresh for each build. All work, store, server and logs are in
# WORK. The variables of the owner (sccache, ccache, slicecache, CMake launchers) are removed, and
# each configure names its launcher. The default sccache port 4226 is never started, checked or
# stopped. bash 3.2 and BSD tools (macOS), and GNU tools (Linux).
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd -P)
repo=$(cd "$here/../.." && pwd -P)
# shellcheck source=lib.sh
. "$here/lib.sh"

PROJECT=${PROJECT:-tiny}
case "$PROJECT" in
  tiny | abseil | clang2rust) ;;
  *) die "unknown PROJECT '$PROJECT' (tiny, abseil, clang2rust)" ;;
esac
[ $# -gt 0 ] || die "usage: WORK=... PROJECT=$PROJECT $0 count cold warm folder series nocache"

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
SLICECACHE=${SLICECACHE_BIN:-$repo/target/release/slicecache}
MEASURE=${MEASURE_BIN:-$repo/target/release/slicecache-measure}
for b in "$SCCACHE" "$SLICECACHE" "$MEASURE"; do
  [ -x "$b" ] || die "missing program $b (build with: RUSTC_WRAPPER= cargo build --release -p slicecache -p slicecache-measure)"
done
[ -x /usr/bin/time ] || die "/usr/bin/time is missing (Linux: apt install time)"
SLICECACHE_SHA=$(git -C "$repo" rev-parse HEAD)
SLICECACHE_VERSION=$("$SLICECACHE" --version 2>/dev/null || echo unknown)

# ---------------------------------------------------------------- isolation (D-08 to D-11)
max_store=${SLICECACHE_MAX_STORE_BYTES:-214748364800} # 200 GiB; the default 10 GiB evicts
for v in $(env | sed -n 's/^\(SCCACHE_[A-Za-z0-9_]*\)=.*/\1/p; s/^\(CCACHE_[A-Za-z0-9_]*\)=.*/\1/p; s/^\(SLICECACHE_[A-Za-z0-9_]*\)=.*/\1/p'); do
  unset "$v"
done
unset CMAKE_C_COMPILER_LAUNCHER CMAKE_CXX_COMPILER_LAUNCHER CARGO_TARGET_DIR CC CXX
mkdir -p "$WORK/plain" "$WORK/logs" "$WORK/tmp"
: >"$WORK/config.toml" # no group key: nothing listens on the network
export SLICECACHE_STORE=$WORK/store SLICECACHE_SOCKET=$WORK/daemon.sock
export SLICECACHE_CONFIG=$WORK/config.toml SLICECACHE_MDNS=false
export SLICECACHE_MAX_STORE_BYTES=$max_store
export SCCACHE_CONF=$WORK/none.toml SCCACHE_DIR=$WORK/plain SCCACHE_IDLE_TIMEOUT=0
export RUSTC_WRAPPER= CARGO_INCREMENTAL=0
[ ! -e "$SCCACHE_CONF" ] || die "$SCCACHE_CONF must not exist"
[ ${#SLICECACHE_SOCKET} -lt 100 ] || die "WORK is too long for a socket path: $SLICECACHE_SOCKET"
ROWS=$WORK/runs.jsonl
T=$WORK/tmp
cores=$(getconf _NPROCESSORS_ONLN 2>/dev/null || sysctl -n hw.ncpu)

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
  rm -f "$T/server-time"
  SCCACHE_START_SERVER=1 SCCACHE_NO_DAEMON=1 /usr/bin/time -p -o "$T/server-time" "$SCCACHE" \
    >>"$WORK/logs/server.out" 2>&1 &
  SERVER_PID=$!
  until "$SCCACHE" --show-stats >/dev/null 2>&1; do
    i=$((i + 1))
    [ $i -le 60 ] || die "the measurement server does not start (see $WORK/logs/server.out)"
    sleep 0.5
  done
}
trap 'server_stop' EXIT
# A server of an earlier run of this WORK: stop it with the same variables, or refuse.
if store_alive; then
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
B1=$SRC/build
M2=$SRC/.claude/worktrees/m2
B2=$M2/build
PUBLIC=1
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
    src_prepare() {
      [ -d "$SRC/.git" ] && [ -s "$WORK/commits.txt" ] && [ -d "$WORK/googletest/.git" ] && return 0
      [ -d "$SRC/.git" ] || git clone -q https://github.com/abseil/abseil-cpp.git "$SRC"
      [ -d "$WORK/googletest/.git" ] || git -c advice.detachedHead=false clone -q --depth 1 --branch "$GTEST_TAG" https://github.com/google/googletest.git "$WORK/googletest"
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
        -DABSL_USE_GOOGLETEST_HEAD=OFF "-DABSL_LOCAL_GOOGLETEST_DIR=$WORK/googletest"
    }
    smoke() { # builddir name -> JSON: ctest on all cores; the log stays in WORK/logs
      local log=$WORK/logs/ctest-$2.log
      (cd "$1" && ctest -j"$cores" --timeout 300 >"$log" 2>&1) || true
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
  clang2rust)
    PUBLIC=0
    die "profile clang2rust is not ready (plan 08-02)"
    ;;
esac
export CC CXX
commit_of() { sed -n "${1}p" "$WORK/commits.txt"; } # index 1..4
n_commits() { wc -l <"$WORK/commits.txt" | tr -d ' '; }

# configure SRCDIR BUILDDIR LAUNCHER
configure() {
  local extra
  extra=$(configure_extra)
  # shellcheck disable=SC2086 # configure_extra prints words without spaces in them
  cmake -S "$1" -B "$2" -G Ninja -DCMAKE_BUILD_TYPE=Debug -DCMAKE_EXPORT_COMPILE_COMMANDS=ON \
    "-DCMAKE_C_COMPILER_LAUNCHER=$3" "-DCMAKE_CXX_COMPILER_LAUNCHER=$3" $extra \
    >"$WORK/logs/configure.log" 2>&1 || { tail -30 "$WORK/logs/configure.log"; die "configure of $2 failed"; }
}

count_n() { # builddir -> N
  python3 -I -c '
import json, os, sys
c = json.load(open(sys.argv[1]))
ext = {".c", ".cc", ".cpp", ".cxx", ".c++", ".C", ".m", ".mm"}
print(sum(1 for e in c if os.path.splitext(e["file"])[1] in ext))
' "$1/compile_commands.json"
}

# build BUILDDIR NAME: timed build step; writes $T/time and the log
build() {
  local log=$WORK/logs/$2.log
  /usr/bin/time -p -o "$T/time" cmake --build "$1" >"$log" 2>&1 || { tail -40 "$log"; die "build $2 failed"; }
  uptime | sed 's/.*load average[s]*: //' >"$T/load"
}

compiler_id() { "$CXX" --version 2>/dev/null | head -1; }

# row STEP LABEL BUILDDIR KIND [key=value ...]: append one JSON row. KIND is cache or nocache.
row() {
  local step=$1 label=$2 bdir=$3 kind=$4
  shift 4
  local n sha=""
  n=$(count_n "$bdir")
  if [ "$PUBLIC" = 1 ]; then
    if [ "$bdir" = "$B2" ]; then sha=$(git -C "$M2" rev-parse HEAD); else sha=$(git -C "$SRC" rev-parse HEAD); fi
  fi
  if [ "$kind" = cache ]; then
    settle
    "$SCCACHE" --show-stats --stats-format=json >"$T/sccache.json"
    "$SLICECACHE" stats --json >"$T/slicecache.json"
    grep -oE '"disk_bytes": *[0-9]+' "$T/slicecache.json" | grep -oE '[0-9]+$' >"$WORK/last-disk.txt" || true
    server_stop # writes $T/server-time
  else
    rm -f "$T/server-time"
    echo '{}' >"$T/sccache.json"
    echo '{}' >"$T/slicecache.json"
  fi
  python3 -I - "$ROWS" "$T" "$WORK" \
    "project=$PROJECT" "platform=$(uname -s) $(uname -m)" "compiler=$(compiler_id)" \
    "cmake=$(cmake --version | head -1)" "step=$step" "label=$label" "commit=$sha" "n=$n" \
    "kind=$kind" "slicecache_sha=$SLICECACHE_SHA" "slicecache_version=$SLICECACHE_VERSION" \
    "time_utc=$(now_iso)" "$@" <<'PY'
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
r["rep"] = int(kv.get("rep", "1"))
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
if kv["kind"] == "cache":
    sc = load("sccache.json")
    st = sc.get("stats", {})
    r["hits"] = st.get("cache_hits", {}).get("counts", {}).get("C/C++", 0)
    r["misses"] = st.get("cache_misses", {}).get("counts", {}).get("C/C++", 0)
    r["not_cached"] = st.get("not_cached", {})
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
else:
    r["hits"] = r["misses"] = None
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
r["valid"] = not reasons
r["invalid_reasons"] = reasons
with open(rows, "a") as f:
    f.write(json.dumps(r, sort_keys=True) + "\n")
print("row", r["step"], r["label"], "rep", r["rep"], "n", r["n"], "hits", r["hits"],
      "misses", r["misses"], "wall", r["wall"], "cpu", r["cpu"], "valid", r["valid"], reasons)
PY
  rm -f "$T/baseline.json" "$T/smoke.json"
}

baseline() { # builddir: cumulative per-file zstd baseline of the cache arm
  "$MEASURE" baseline --state "$WORK/baseline-cache.json" "$1" >"$T/baseline.json"
}

# ---------------------------------------------------------------- steps
step_count() {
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
  rm -f "$WORK/baseline-cache.json"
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
    cmake --build "$B1" --target clean >/dev/null
    server_start
    "$SCCACHE" --zero-stats >/dev/null 2>&1
    build "$B1" "warm$i"
    baseline "$B1"
    if [ $i -eq "$WARM_RUNS" ]; then smoke "$B1" "warm$i" >"$T/smoke.json"; fi
    row warm c1 "$B1" cache "rep=$i"
    i=$((i + 1))
  done
}

# Objects of DIR that hold a spelling of ROOT, except where the match goes on with SUFFIX.
path_gate() { # dir suffix root...
  python3 -I - "$@" <<'PY'
import os, sys
top, suffix = sys.argv[1], sys.argv[2].encode()
roots = sorted({r.encode() for r in sys.argv[3:]}, key=len, reverse=True)
bad = 0
for d, _, files in os.walk(top):
    for name in files:
        if not name.endswith(".o"):
            continue
        p = os.path.join(d, name)
        data = open(p, "rb").read()
        hit = False
        for root in roots:
            i = data.find(root)
            while i >= 0:
                if not data.startswith(suffix, i + len(root)):
                    hit = True
                    break
                i = data.find(root, i + 1)
            if hit:
                break
        if hit:
            bad += 1
            print("path of the first folder in", p, file=sys.stderr)
print(bad)
PY
}

step_folder() {
  need_space
  [ -d "$B1" ] || die "folder needs the build folder of cold"
  [ ! -d "$M2" ] || { git -C "$SRC" worktree remove --force "$M2" 2>/dev/null || safe_rm "$M2"; }
  git -C "$SRC" worktree prune
  git -C "$SRC" worktree add -q --detach "$M2" "$(commit_of 1)"
  configure "$M2" "$B2" "$SCCACHE"
  server_start
  "$SCCACHE" --zero-stats >/dev/null 2>&1
  build "$B2" folder
  baseline "$B2"
  local bad compiles
  bad=$(path_gate "$B2" /.claude/worktrees/m2 "$SRC" "$WORK_GIVEN/src" 2>"$WORK/logs/folder-gate.log")
  compiles=$( (cd "$B2" && ninja -n) | grep -cE 'Building (C|CXX) object' || true)
  smoke "$B2" folder >"$T/smoke.json"
  row folder c1 "$B2" cache "gate_path_objects=$bad" "gate_ninja_compiles=$compiles"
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
    cmake --build "$B1" --target clean >/dev/null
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
  configure "$SRC" "$b" /usr/bin/env
  build "$b" nocache
  smoke "$b" nocache >"$T/smoke.json"
  row nocache c1 "$b" nocache
  safe_rm "$b"
}

for s in "$@"; do
  echo "== $PROJECT: $s ($(now_iso))"
  case "$s" in
    count) step_count ;;
    cold) step_cold ;;
    warm) step_warm ;;
    folder) step_folder ;;
    series) step_series ;;
    nocache) step_nocache ;;
    ccache-ref) die "step ccache-ref is not ready (plan 08-02)" ;;
    *) die "unknown step '$s'" ;;
  esac
done
echo "== done; rows in $ROWS"
