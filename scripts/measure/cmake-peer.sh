#!/usr/bin/env bash
# Drive cmake-front.sh in the OrbStack machines slicecache-a and slicecache-b (phase 8, CMEAS-02,
# CMEAS-03). Runs on the Mac.
#   cmake-peer.sh provision          apt packages, the recorded SHA, release programs on both
#   cmake-peer.sh gate               cargo test -p slicecache --test cpp on A (GCC); red stops all
#   cmake-peer.sh single PROJECT STEP...   cmake-front.sh on A; rows to DRIVER_WORK/linux-PROJECT
#   cmake-peer.sh peer PROJECT       A fills and serves; B 3x from the peer, no cache, local store
#                                    (PEER_RESUME=rest: only the steps after the peer runs, when
#                                    a run stopped there; the rows so far are kept; PEER_LOCAL=0:
#                                    no build of B from its local store after the peer runs;
#                                    PEER_NOCACHE=0: no build of B with no cache; abseil:
#                                    GTEST_DIR_B puts googletest of B at another path than on A,
#                                    PEER_EXTRA_ROOTS=1 gives each machine its googletest folder
#                                    as EXTRA_ROOTS)
#   cmake-peer.sh peer-ccache PROJECT  (phase 9) the same with the ccache arm: A fills with
#                                    ccache-cold and serves; B 3x ccache-peer from the peer. The
#                                    pinned ccache 4.14.4 is downloaded into ~/cmeas/ccache of
#                                    each machine and checked by its SHA-256 before it is unpacked
#   cmake-peer.sh rust-peer          rust-matrix.sh: A builds SliceFS cold and serves; B builds one
#                                    time from the peer in another folder, then with no cache
#   cmake-peer.sh cleanup            stop the servers and helpers, delete ~/cmeas on both machines
# Only the machines slicecache-a and slicecache-b are accepted (D-02). Every build runs with
# JOBS jobs (default 4) at nice 15 in the machine. The machines share the processor and disk of
# the Mac, so the rows also record the load of the Mac (HOST_LOAD=orb).
# The group key of a peer run is made here, goes to each machine through stdin into a file of
# mode 0600, and is deleted at the end of the run, also when the run fails. It is never on a
# command line or in a row.
# These variables of cmake-front.sh go into the machines when they are set: MIN_FREE_GIB,
# ABSEIL_COMMIT, SLICECACHE_MAX_STORE_BYTES, REF_DEFAULT, SQLITE_TAG, WARM_RUNS, C2R_TESTS, and
# SCCACHE_REF_BIN (the path of a stock sccache in the machine, not on the Mac).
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
[ $# -gt 0 ] || die "usage: $0 provision | gate | single PROJECT STEP... | peer PROJECT | peer-ccache PROJECT | cleanup"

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
    "${SLICECACHE_MAX_STORE_BYTES:+SLICECACHE_MAX_STORE_BYTES=$SLICECACHE_MAX_STORE_BYTES}" \
    "${REF_DEFAULT:+REF_DEFAULT=$REF_DEFAULT}" \
    "${SQLITE_TAG:+SQLITE_TAG=$SQLITE_TAG}" \
    "${WARM_RUNS:+WARM_RUNS=$WARM_RUNS}" \
    "${C2R_TESTS:+C2R_TESTS=$C2R_TESTS}" \
    "${SCCACHE_REF_BIN:+SCCACHE_REF_BIN=$SCCACHE_REF_BIN}"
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
    "PROJECT=$p WORK=$w bash scripts/measure/${FRONT:-cmake-front.sh} $*"
}

# The group key of a peer run: written on both machines, removed with the config files of the two
# work folders (they hold the key) at the end of the run, and by the EXIT trap when the run fails.
KEY_WA="" KEY_WB=""
key_put() { # key wa wb: the key into ~/cmeas/peer.key of both machines; the trap removes it
  local m
  KEY_WA=$2 KEY_WB=$3
  trap key_drop EXIT
  for m in "$A" "$B"; do
    printf '%s\n' "$1" | on "$m" "umask 077; mkdir -p ~/cmeas; cat >~/cmeas/peer.key; chmod 600 ~/cmeas/peer.key"
  done
}
key_drop() { # remove the key files on both machines (no error stops it)
  local m
  for m in "$A" "$B"; do
    on "$m" "rm -f ~/cmeas/peer.key ${KEY_WA:+$KEY_WA/config.toml} ${KEY_WB:+$KEY_WB/config.toml}" || true
  done
  trap - EXIT
  KEY_WA="" KEY_WB=""
}

provision() {
  local m
  for m in "$A" "$B"; do
    echo "== provision $m"
    on "$m" "sudo DEBIAN_FRONTEND=noninteractive apt-get install -y -q cmake ninja-build make g++ python3 git time libfuse-dev pkg-config >/dev/null"
    on "$m" "cd $CHECKOUT && git fetch -q origin $BRANCH && git checkout -q --detach $SHA && git rev-parse --short HEAD"
  done
  echo "== build on $A"
  on "$A" "cd $CHECKOUT && git submodule update --init -q && RUSTC_WRAPPER= CARGO_INCREMENTAL=0 nice -n 15" \
    "cargo build -q --release --locked -j $JOBS -p slicecache -p slicecache-measure" \
    "&& mkdir -p ~/bin && cp target/release/slicecache target/release/sccache target/release/slicecache-measure" \
    "target/release/ccache-storage-slicecache ~/bin/"
  mkdir -p "$STAGE"
  on "$A" "cp ~/bin/slicecache ~/bin/sccache ~/bin/slicecache-measure ~/bin/ccache-storage-slicecache '$STAGE'/"
  on "$B" "mkdir -p ~/bin && cp '$STAGE'/slicecache '$STAGE'/sccache '$STAGE'/slicecache-measure" \
    "'$STAGE'/ccache-storage-slicecache ~/bin/"
  rm -f "${STAGE:?}"/slicecache "${STAGE:?}"/sccache "${STAGE:?}"/slicecache-measure \
    "${STAGE:?}"/ccache-storage-slicecache
  rmdir "$STAGE" 2>/dev/null || true
  for m in "$A" "$B"; do
    on "$m" "sha256sum ~/bin/sccache ~/bin/slicecache ~/bin/ccache-storage-slicecache | cut -c1-16"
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
  local gta="" gtb=""
  if [ "$p" = abseil ]; then
    gta="\$HOME/cmeas/googletest" gtb=${GTEST_DIR_B:-\$HOME/cmeas/googletest}
  fi
  local xa="" xb=""
  if [ "${PEER_EXTRA_ROOTS:-0}" = 1 ]; then
    [ -n "$gta" ] || die "PEER_EXTRA_ROOTS=1 is for abseil (its googletest folder)"
    xa="EXTRA_ROOTS=$gta" xb="EXTRA_ROOTS=$gtb"
  fi
  local resume=${PEER_RESUME:-}
  mkdir -p "$out"
  : >"$out/runs.jsonl"
  key=$(openssl rand -hex 32)
  key_put "$key" "$wa" "$wb"
  ipa=$(on "$A" "hostname -I | awk '{print \$1}'")
  ipb=$(on "$B" "hostname -I | awk '{print \$1}'")
  # A fresh rows file and store on both, so an earlier attempt leaves no row.
  if [ "$resume" != rest ]; then
    on "$A" "rm -rf ${wa:?}/runs.jsonl ${wa:?}/store"
    on "$B" "rm -rf ${wb:?}/runs.jsonl ${wb:?}/store"
  fi
  ta=$(front "$A" "$p" "$wa" -- toolchain | sed -n '/^==/!p' | tail -1)
  tb=$(front "$B" "$p" "$wb" -- toolchain | sed -n '/^==/!p' | tail -1)
  echo "toolchain A: $ta"
  echo "toolchain B: $tb"
  [ "$ta" = "$tb" ] || echo "cmake-peer: the toolchains differ; the rows will be invalid" >&2
  local pa="PEER_KEY_FILE=\$HOME/cmeas/peer.key PEER_PORT=$PEER_PORT PEER_ADDRS=$ipb:$PEER_PORT ${gta:+GTEST_DIR=$gta} $xa MACHINE=A"
  local pb="PEER_KEY_FILE=\$HOME/cmeas/peer.key PEER_PORT=$PEER_PORT PEER_ADDRS=$ipa:$PEER_PORT ${gtb:+GTEST_DIR=$gtb} $xb MACHINE=B"
  if [ "$resume" != rest ]; then
    echo "== $A: fill, then serve"
    front "$A" "$p" "$wa" $pa "TOOLCHAIN_PEER='$tb'" -- cold serve
    echo "== $B: from the peer, ${PEER_RUNS:-3} runs"
    front "$B" "$p" "$wb" $pb "TOOLCHAIN_PEER='$ta'" "PEER_RUNS=${PEER_RUNS:-3}" -- peer \
      || { front "$A" "$p" "$wa" $pa -- unserve || true; die "the peer runs failed"; }
  fi
  echo "== $A: stop serving"
  front "$A" "$p" "$wa" $pa -- unserve
  local rest=""
  [ "${PEER_NOCACHE:-1}" != 1 ] || rest=nocache
  [ "${PEER_LOCAL:-1}" != 1 ] || rest="$rest local"
  if [ -n "$rest" ]; then
    echo "== $B:$rest"
    front "$B" "$p" "$wb" $pb "TOOLCHAIN_PEER='$ta'" -- $rest
  fi
  on "$A" "cat $wa/runs.jsonl" >>"$out/runs.jsonl"
  on "$B" "cat $wb/runs.jsonl" >>"$out/runs.jsonl"
  key_drop
  ! grep -q "$key" "$out/runs.jsonl" || die "the group key is in the rows"
  key=
  echo "rows: $out/runs.jsonl ($(wc -l <"$out/runs.jsonl" | tr -d ' '))"
}

# ---------------------------------------------------------------- ccache arm (phase 9, CCH-05)
CCACHE_URL=https://github.com/ccache/ccache/releases/download/v4.14.4/ccache-4.14.4-linux-x86_64-musl-static.tar.xz
CCACHE_SHA256=fd8e69ccb112308b60e4d2af96dab4f862f92118d115a10510bd6bfd8f52285b
CCACHE_DIR_VM='$HOME/cmeas/ccache' # in each machine; never installed into the system

ccache_get() { # machine: the pinned ccache in ~/cmeas/ccache, checked before it is unpacked
  on "$1" "d=$CCACHE_DIR_VM; mkdir -p \$d && cd \$d && if [ ! -x \$d/ccache ]; then" \
    "curl -fsSL -o ccache.tar.xz '$CCACHE_URL' &&" \
    "echo '$CCACHE_SHA256  ccache.tar.xz' | sha256sum -c --quiet - &&" \
    "tar -xJf ccache.tar.xz --strip-components=1 && rm -f ccache.tar.xz; fi && \$d/ccache --version | head -1"
}

peer_ccache() { # project: A fills with the ccache arm and serves; B 3x from the peer
  local p=$1
  local out=$DRIVER_WORK/peer-ccache-$p key ipa ipb ta tb
  local wa="\$HOME/cmeas/$p-cc-peer-a" wb="\$HOME/cmeas/$p-cc-peer-machine-b" # another length
  local gt=""
  [ "$p" != abseil ] || gt="GTEST_DIR=\$HOME/cmeas/googletest"
  mkdir -p "$out"
  : >"$out/runs.jsonl"
  local m
  for m in "$A" "$B"; do
    on "$m" "[ -x ~/bin/ccache-storage-slicecache ]" || die "no helper in ~/bin of $m: run provision"
    ccache_get "$m" || die "the ccache of $m is missing or its SHA-256 differs"
  done
  key=$(openssl rand -hex 32)
  key_put "$key" "$wa" "$wb"
  ipa=$(on "$A" "hostname -I | awk '{print \$1}'")
  ipb=$(on "$B" "hostname -I | awk '{print \$1}'")
  on "$A" "rm -rf ${wa:?}/runs.jsonl ${wa:?}/store"
  on "$B" "rm -rf ${wb:?}/runs.jsonl ${wb:?}/store"
  local cc="PATH=$CCACHE_DIR_VM:\$PATH"
  ta=$(front "$A" "$p" "$wa" "$cc" -- toolchain | sed -n '/^==/!p' | tail -1)
  tb=$(front "$B" "$p" "$wb" "$cc" -- toolchain | sed -n '/^==/!p' | tail -1)
  echo "toolchain A: $ta"
  echo "toolchain B: $tb"
  [ "$ta" = "$tb" ] || echo "cmake-peer: the toolchains differ; the rows will be invalid" >&2
  local pa="$cc PEER_KEY_FILE=\$HOME/cmeas/peer.key PEER_PORT=$PEER_PORT PEER_ADDRS=$ipb:$PEER_PORT $gt MACHINE=A"
  local pb="$cc PEER_KEY_FILE=\$HOME/cmeas/peer.key PEER_PORT=$PEER_PORT PEER_ADDRS=$ipa:$PEER_PORT $gt MACHINE=B"
  echo "== $A: fill with the ccache arm, then serve"
  front "$A" "$p" "$wa" $pa "TOOLCHAIN_PEER='$tb'" -- ccache-cold serve
  echo "== $B: the ccache arm from the peer, ${PEER_RUNS:-3} runs"
  front "$B" "$p" "$wb" $pb "TOOLCHAIN_PEER='$ta'" "PEER_RUNS=${PEER_RUNS:-3}" -- ccache-peer \
    || { front "$A" "$p" "$wa" $pa -- unserve || true; die "the ccache peer runs failed"; }
  echo "== $A: stop serving"
  front "$A" "$p" "$wa" $pa -- unserve
  on "$A" "cat $wa/runs.jsonl" >>"$out/runs.jsonl"
  on "$B" "cat $wb/runs.jsonl" >>"$out/runs.jsonl"
  key_drop
  ! grep -q "$key" "$out/runs.jsonl" || die "the group key is in the rows"
  key=
  echo "rows: $out/runs.jsonl ($(wc -l <"$out/runs.jsonl" | tr -d ' '))"
}

rust_peer() { # rust-matrix.sh on both machines: A fills and serves, B gets the entries from A
  local out=$DRIVER_WORK/peer-rust key ipa ipb ta tb
  local wa="\$HOME/cmeas/rust-a" wb="\$HOME/cmeas/rust-machine-b" # another length
  export FRONT=rust-matrix.sh
  mkdir -p "$out"
  : >"$out/runs.jsonl"
  key=$(openssl rand -hex 32)
  key_put "$key" "$wa" "$wb"
  ipa=$(on "$A" "hostname -I | awk '{print \$1}'")
  ipb=$(on "$B" "hostname -I | awk '{print \$1}'")
  on "$A" "rm -rf ${wa:?}/runs.jsonl ${wa:?}/store"
  on "$B" "rm -rf ${wb:?}/runs.jsonl ${wb:?}/store"
  ta=$(front "$A" rust "$wa" -- toolchain | sed -n '/^==/!p' | tail -1)
  tb=$(front "$B" rust "$wb" -- toolchain | sed -n '/^==/!p' | tail -1)
  echo "toolchain A: $ta"
  echo "toolchain B: $tb"
  [ "$ta" = "$tb" ] || echo "cmake-peer: the toolchains differ; the rows will be invalid" >&2
  local pa="PEER_KEY_FILE=\$HOME/cmeas/peer.key PEER_PORT=$PEER_PORT PEER_ADDRS=$ipb:$PEER_PORT MACHINE=A"
  local pb="PEER_KEY_FILE=\$HOME/cmeas/peer.key PEER_PORT=$PEER_PORT PEER_ADDRS=$ipa:$PEER_PORT MACHINE=B"
  echo "== $A: fill, then serve"
  front "$A" rust "$wa" $pa "TOOLCHAIN_PEER='$tb'" -- cold serve
  echo "== $B: from the peer, one run"
  front "$B" rust "$wb" $pb "TOOLCHAIN_PEER='$ta'" -- peer \
    || { front "$A" rust "$wa" $pa -- unserve || true; die "the peer run failed"; }
  echo "== $A: stop serving"
  front "$A" rust "$wa" $pa -- unserve
  echo "== $B: no cache"
  front "$B" rust "$wb" $pb "TOOLCHAIN_PEER='$ta'" -- nocache
  on "$A" "cat $wa/runs.jsonl" >>"$out/runs.jsonl"
  on "$B" "cat $wb/runs.jsonl" >>"$out/runs.jsonl"
  key_drop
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
      "rm -rf -- \"\${HOME:?}/cmeas\"; if pgrep -u \"\$(id -u)\" -x sccache; then echo 'a server is left'; exit 1; fi;" \
      "if pgrep -u \"\$(id -u)\" -f '[c]cache-storage-slicecache'; then echo 'a ccache helper is left'; exit 1; fi; echo '$m clean'"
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
  peer-ccache)
    [ $# -eq 2 ] || die "usage: $0 peer-ccache PROJECT"
    peer_ccache "$2"
    ;;
  rust-peer) rust_peer ;;
  cleanup) cleanup ;;
  *) die "unknown command '$1'" ;;
esac
