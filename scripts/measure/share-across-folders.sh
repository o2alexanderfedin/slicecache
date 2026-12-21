#!/usr/bin/env bash
# Build two clones of a project, one after the other, through slicecache in a store of its own,
# and count how many compiles of the second clone come from the cache (phase 03.3). All work is
# in WORK; the repository REPO is only cloned. Our sccache finds its server by SLICECACHE_STORE,
# so the live store and server of the user are never used.
#   WORK=/path/to/share-measure [REPO=~/projects/slicefs] [COMMIT=e510f3ae] share-across-folders.sh
set -euo pipefail
: "${WORK:?}"
REPO=${REPO:-$HOME/projects/slicefs}
COMMIT=${COMMIT:-e510f3ae}
here=$(cd "$(dirname "$0")/../.." && pwd)
sccache=$here/target/release/sccache
slicecache=$here/target/release/slicecache
mkdir -p "$WORK/plain"; chmod 700 "$WORK"
# Folder names of different length, so no path in an output can match by chance.
for c in ca cbbbbb; do
    [ -d "$WORK/$c" ] || git clone -q "$REPO" "$WORK/$c"
    git -C "$WORK/$c" checkout -qf "$COMMIT"
done

# Each clone keeps its own target folder. The server must not join a group or peers of the user.
unset CARGO_TARGET_DIR SLICECACHE_GROUP_KEY SLICECACHE_PEERS SLICECACHE_PEER_PORT
unset SCCACHE_SERVER_PORT SCCACHE_SERVER_UDS SCCACHE_LOG SCCACHE_ERROR_LOG SCCACHE_BASEDIRS
: >"$WORK/config.toml" # no group key, so nothing listens on the network
# RUSTC_WRAPPER wins over the rustc-wrapper in ~/.cargo/config.toml.
export RUSTC_WRAPPER=$sccache CARGO_INCREMENTAL=0
export SLICECACHE_STORE=$WORK/store SLICECACHE_SOCKET=$WORK/daemon.sock
export SLICECACHE_CONFIG=$WORK/config.toml SLICECACHE_MDNS=false
export SCCACHE_CONF=$WORK/none.toml SCCACHE_DIR=$WORK/plain SCCACHE_IDLE_TIMEOUT=0

server() { # log: a new server with a debug log, and stats from zero
    "$sccache" --stop-server >/dev/null 2>&1 || true
    rm -f "$WORK/$1"
    SCCACHE_LOG=debug SCCACHE_ERROR_LOG=$WORK/$1 "$sccache" --start-server >/dev/null
    "$sccache" --zero-stats >/dev/null
}
build() { # clone
    local log=$WORK/$1.build
    cd "$WORK/$1"; rm -rf target
    /usr/bin/time -p cargo build --locked --workspace --all-targets >"$log" 2>&1 || { tail -30 "$log"; exit 1; }
    awk -v l="$1" -v load="$(uptime | sed 's/.*averages*: //')" \
        '/^real/{r=$2}/^user/{u=$2}/^sys/{s=$2}END{printf "%-8s real %7.1f  cpu %7.1f  load %s\n",l,r,u+s,load}' "$log"
    "$sccache" --show-stats | grep -E '^(Cache hits  |Cache misses  |Non-cacheable calls|Cache errors|Cache write err)'
}
settle() { # until the puts of the server stay the same for 5 s
    local last=-1 now
    while :; do
        now=$("$slicecache" stats --json | grep -oE '"puts": *[0-9]+' | grep -oE '[0-9]+$')
        [ "$now" = "$last" ] && break
        last=$now; sleep 5
    done
    echo "puts $now"
}
refused() { # log: crates whose outputs held a folder that the key leaves out, so not stored
    local n
    n=$(grep -c 'An output holds a folder that the key leaves out' "$WORK/$1" || true)
    echo "guard refusals in $1: $n"
    grep -oE '\[[^]]+\]: An output holds a folder' "$WORK/$1" | sed 's/: An output.*//' | sort | uniq -c || true
}

cd "$WORK/ca"; cargo fetch --locked -q
server a.log
build ca
settle
refused a.log

server b.log
build cbbbbb
refused b.log
echo "misses by crate, and whether a .d file of the crate has an env-dep with the folder:"
{ grep -oE '\[[^]]+\]: Cache miss' "$WORK/b.log" || true; } | sed 's/^\[//; s/\]: Cache miss//' | sort | uniq -c |
    while read -r count name; do
        envdep=no
        while IFS= read -r d; do
            if [ -n "$(grep '^# env-dep:' "$d" | grep -F "$WORK/cbbbbb" || true)" ]; then envdep=yes; fi
        done < <(find "$WORK/cbbbbb/target" -name "$name-*.d" -o -name "$name.d")
        printf '%3d %-40s env-dep with folder: %s\n' "$count" "$name" "$envdep"
    done
echo "files in the second target folder that hold $WORK/ca/: $(grep -rlF --binary-files=text "$WORK/ca/" "$WORK/cbbbbb/target" | wc -l | tr -d ' ')"
"$sccache" --stop-server >/dev/null 2>&1 || true
echo finished
