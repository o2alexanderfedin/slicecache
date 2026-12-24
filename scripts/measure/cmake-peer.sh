#!/usr/bin/env bash
# Drive cmake-front.sh in the OrbStack machines slicecache-a and slicecache-b (phase 8, CMEAS-02,
# CMEAS-03). Runs on the Mac.
#   cmake-peer.sh provision          apt packages, the recorded SHA, release programs on both
#   cmake-peer.sh gate               cargo test -p slicecache --test cpp on A (GCC); red stops all
#   cmake-peer.sh single PROJECT STEP...   cmake-front.sh on A; rows to DRIVER_WORK/linux-PROJECT
#   cmake-peer.sh peer PROJECT       A fills and serves; B 3x from the peer, no cache, local store
#                                    (PEER_RESUME=rest: only the steps after the peer runs, when
#                                    a run stopped there; the rows so far are kept)
#   cmake-peer.sh cleanup            stop the servers, delete ~/cmeas on both machines
# Only the machines slicecache-a and slicecache-b are accepted (D-02). Every build runs with
# JOBS jobs (default 4) at nice 15 in the machine. The machines share the processor and disk of
# the Mac, so the rows also record the load of the Mac (HOST_LOAD=orb).
# The group key of a peer run is made here, goes to each machine through stdin into a file of
# mode 0600, and is deleted at the end of the run. It is never on a command line or in a row.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd -P)
repo=$(cd "$here/../.." && pwd -P)
die() {
  echo "cmake-peer: $*" >&2
  exit 1
}

# ---------------------------------------------------------------- machines (D-02)
MACHINES=${MACHINES:-slicecache-a,slicecache-b}
A=${MACHINES%%,*}
B=${MACHINES#*,}
for m in "$A" "$B"; do
  case "$m" in
    slicecache-a | slicecache-b) ;;
    *) die "machine '$m' is not allowed (only slicecache-a and slicecache-b)" ;;
  esac
done
[ "$A" != "$B" ] && [ "$MACHINES" = "$A,$B" ] || die "MACHINES must be two different names"
[ $# -gt 0 ] || die "usage: $0 provision | gate | single PROJECT STEP... | peer PROJECT | cleanup"

JOBS=${JOBS:-4}
DRIVER_WORK=${DRIVER_WORK:-$HOME/slicecache-measure/cmake}
SHA=${SHA:-$(git -C "$repo" rev-parse HEAD)}
BRANCH=${BRANCH:-$(git -C "$repo" rev-parse --abbrev-ref HEAD)}
STAGE=${STAGE:-$DRIVER_WORK/stage} # programs on their way from A to B (the machines see the Mac)
CHECKOUT='~/work/slicecache'        # in each machine; origin is the Mac repo (D-31)
PEER_PORT=${PEER_PORT:-47613}
on() { # machine command: bash in the machine, with cargo and ~/bin on PATH
  local m=$1
  shift
  orb -m "$m" bash -c "export PATH=\$HOME/bin:\$HOME/.cargo/bin:\$PATH; set -euo pipefail; $*"
}
front_env() { # the variables of cmake-front.sh in a machine
  echo "SCCACHE_BIN=\$HOME/bin/sccache SLICECACHE_BIN=\$HOME/bin/slicecache" \
    "MEASURE_BIN=\$HOME/bin/slicecache-measure JOBS=$JOBS NICE=15 HOST_LOAD=orb" \
    "${MIN_FREE_GIB:+MIN_FREE_GIB=$MIN_FREE_GIB}" \
    "${ABSEIL_COMMIT:+ABSEIL_COMMIT=$ABSEIL_COMMIT}" \
    "${SLICECACHE_MAX_STORE_BYTES:+SLICECACHE_MAX_STORE_BYTES=$SLICECACHE_MAX_STORE_BYTES}"
}
front() { # machine project work [VAR=value...] -- step...
  local m=$1 p=$2 w=$3
  shift 3
  local vars=""
  while [ $# -gt 0 ] && [ "$1" != -- ]; do
    vars="$vars $1"
    shift
  done
  shift
  on "$m" "cd $CHECKOUT && [ \"\$(git rev-parse HEAD)\" = $SHA ] && env $(front_env) $vars" \
    "PROJECT=$p WORK=$w bash scripts/measure/cmake-front.sh $*"
}

provision() {
  local m
  for m in "$A" "$B"; do
    echo "== provision $m"
    on "$m" "sudo DEBIAN_FRONTEND=noninteractive apt-get install -y -q cmake ninja-build g++ python3 git time >/dev/null"
    on "$m" "cd $CHECKOUT && git fetch -q origin $BRANCH && git checkout -q --detach $SHA && git rev-parse --short HEAD"
  done
  echo "== build on $A"
  on "$A" "cd $CHECKOUT && git submodule update --init -q && RUSTC_WRAPPER= CARGO_INCREMENTAL=0 nice -n 15" \
    "cargo build -q --release --locked -j $JOBS -p slicecache -p slicecache-measure" \
    "&& mkdir -p ~/bin && cp target/release/slicecache target/release/sccache target/release/slicecache-measure ~/bin/"
  mkdir -p "$STAGE"
  on "$A" "cp ~/bin/slicecache ~/bin/sccache ~/bin/slicecache-measure '$STAGE'/"
  on "$B" "mkdir -p ~/bin && cp '$STAGE'/slicecache '$STAGE'/sccache '$STAGE'/slicecache-measure ~/bin/"
  rm -f "${STAGE:?}"/slicecache "${STAGE:?}"/sccache "${STAGE:?}"/slicecache-measure
  rmdir "$STAGE" 2>/dev/null || true
  for m in "$A" "$B"; do
    on "$m" "sha256sum ~/bin/sccache ~/bin/slicecache | cut -c1-16"
  done
}

gate() { # D-25: the C/C++ tests with GCC as cc; a red test stops the Linux measurement
  echo "== gate on $A"
  on "$A" "cd $CHECKOUT && [ \"\$(git rev-parse HEAD)\" = $SHA ] && cc --version | head -1 &&" \
    "RUSTC_WRAPPER= CARGO_INCREMENTAL=0 SLICECACHE_TEST_REQUIRE_TOOLS=ninja nice -n 15" \
    "cargo test -q --locked -j $JOBS -p slicecache --test cpp -- --test-threads=$JOBS" \
    || die "the gate failed on $A: this is a bug, not a number (D-25)"
}

single() { # project step...
  local p=$1
  shift
  local out=$DRIVER_WORK/linux-$p
  mkdir -p "$out"
  front "$A" "$p" "\$HOME/cmeas/$p-linux" MACHINE=A -- "$@"
  on "$A" "cat ~/cmeas/$p-linux/runs.jsonl" >"$out/runs.jsonl"
  echo "rows: $out/runs.jsonl ($(wc -l <"$out/runs.jsonl" | tr -d ' '))"
}

peer() { # project (D-26)
  local p=$1
  local out=$DRIVER_WORK/peer-$p key ipa ipb ta tb
  local wa="\$HOME/cmeas/$p-peer-a" wb="\$HOME/cmeas/$p-peer-machine-b" # another length
  local gt=""
  [ "$p" != abseil ] || gt="GTEST_DIR=\$HOME/cmeas/googletest"
  local resume=${PEER_RESUME:-}
  mkdir -p "$out"
  : >"$out/runs.jsonl"
  key=$(openssl rand -hex 32)
  for m in "$A" "$B"; do
    printf '%s\n' "$key" | on "$m" "umask 077; mkdir -p ~/cmeas; cat >~/cmeas/peer.key; chmod 600 ~/cmeas/peer.key"
  done
  ipa=$(on "$A" "hostname -I | awk '{print \$1}'")
  ipb=$(on "$B" "hostname -I | awk '{print \$1}'")
  # A fresh rows file and store on both, so an earlier attempt leaves no row.
  if [ "$resume" != rest ]; then
    on "$A" "rm -rf $wa/runs.jsonl $wa/store"
    on "$B" "rm -rf $wb/runs.jsonl $wb/store"
  fi
  ta=$(front "$A" "$p" "$wa" -- toolchain | sed -n '/^==/!p' | tail -1)
  tb=$(front "$B" "$p" "$wb" -- toolchain | sed -n '/^==/!p' | tail -1)
  echo "toolchain A: $ta"
  echo "toolchain B: $tb"
  [ "$ta" = "$tb" ] || echo "cmake-peer: the toolchains differ; the rows will be invalid" >&2
  local pa="PEER_KEY_FILE=\$HOME/cmeas/peer.key PEER_PORT=$PEER_PORT PEER_ADDRS=$ipb:$PEER_PORT $gt MACHINE=A"
  local pb="PEER_KEY_FILE=\$HOME/cmeas/peer.key PEER_PORT=$PEER_PORT PEER_ADDRS=$ipa:$PEER_PORT $gt MACHINE=B"
  if [ "$resume" != rest ]; then
    echo "== $A: fill, then serve"
    front "$A" "$p" "$wa" $pa "TOOLCHAIN_PEER='$tb'" -- cold serve
    echo "== $B: from the peer, ${PEER_RUNS:-3} runs"
    front "$B" "$p" "$wb" $pb "TOOLCHAIN_PEER='$ta'" "PEER_RUNS=${PEER_RUNS:-3}" -- peer \
      || { front "$A" "$p" "$wa" $pa -- unserve || true; die "the peer runs failed"; }
  fi
  echo "== $A: stop serving"
  front "$A" "$p" "$wa" $pa -- unserve
  echo "== $B: no cache, then the full local store"
  front "$B" "$p" "$wb" $pb "TOOLCHAIN_PEER='$ta'" -- nocache local
  on "$A" "cat $wa/runs.jsonl" >>"$out/runs.jsonl"
  on "$B" "cat $wb/runs.jsonl" >>"$out/runs.jsonl"
  for m in "$A" "$B"; do
    on "$m" "rm -f ~/cmeas/peer.key $wa/config.toml $wb/config.toml"
  done
  ! grep -q "$key" "$out/runs.jsonl" || die "the group key is in the rows"
  key=
  echo "rows: $out/runs.jsonl ($(wc -l <"$out/runs.jsonl" | tr -d ' '))"
}

cleanup() { # stop the servers of the measurement, delete the work folders, check no process is left
  local m
  for m in "$A" "$B"; do
    on "$m" "for w in ~/cmeas/*/; do [ -d \"\$w/store\" ] || continue;" \
      "SLICECACHE_STORE=\${w}store SLICECACHE_SOCKET=\${w}daemon.sock SLICECACHE_CONFIG=\${w}config.toml" \
      "SCCACHE_CONF=\${w}none.toml SCCACHE_DIR=\${w}plain ~/bin/sccache --stop-server >/dev/null 2>&1 || true; done;" \
      "rm -rf -- \"\${HOME:?}/cmeas\"; if pgrep -u \"\$(id -u)\" -x sccache; then echo 'a server is left'; exit 1; fi; echo '$m clean'"
  done
}

case "$1" in
  provision) provision ;;
  gate) gate ;;
  single)
    [ $# -ge 3 ] || die "usage: $0 single PROJECT STEP..."
    shift
    single "$@"
    ;;
  peer)
    [ $# -eq 2 ] || die "usage: $0 peer PROJECT"
    peer "$2"
    ;;
  cleanup) cleanup ;;
  *) die "unknown command '$1'" ;;
esac
