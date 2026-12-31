#!/usr/bin/env bash
# Compare cargo builds: no cache, slicecache in sccache, and (when PLAIN_SCCACHE names a program)
# another sccache with its disk cache. Our program finds its server by SLICECACHE_STORE, and only
# the other one uses SCCACHE_SERVER_UDS. All work is in WORK; the repository REPO is only cloned.
#   REPO=~/projects/slicefs WORK=~/slicecache-measure/front sccache-front.sh COMMIT...
set -euo pipefail
: "${REPO:?}" "${WORK:?}"
here=$(cd "$(dirname "$0")/../.." && pwd)
mkdir -p "$WORK/plain"; chmod 700 "$WORK"
[ -d "$WORK/src" ] || git clone -q "$REPO" "$WORK/src"
cd "$WORK/src"
export SLICECACHE_STORE=$WORK/store SCCACHE_DIR=$WORK/plain SCCACHE_CONF=$WORK/none.toml SCCACHE_IDLE_TIMEOUT=0
export SCCACHE_CACHE_SIZE=100G CARGO_TARGET_DIR=$WORK/target
commits=("$@")

build() { # label wrapper incremental
    local log=$WORK/log
    RUSTC_WRAPPER=$2 CARGO_INCREMENTAL=$3 /usr/bin/time -p cargo build --locked --workspace --all-targets >"$log" 2>&1 || { tail -20 "$log"; exit 1; }
    awk -v l="$1" -v load="$(uptime | sed 's/.*averages*: //')" '/^real/{r=$2}/^user/{u=$2}/^sys/{s=$2}END{printf "%-34s real %7.1f  cpu %7.1f  load %s\n",l,r,u+s,load}' "$log"
}
clean() { rm -rf "${CARGO_TARGET_DIR:?}"; }
edit() { # file: a new private function, so the crate really changes
    printf '\n#[allow(dead_code)]\nfn measure_%s() -> u32 { %s }\n' "$RANDOM$RANDOM" "$RANDOM" >>"$1"
}
compare() { # name program socket
    local p=$2
    export SCCACHE_SERVER_UDS=$3
    for c in "${commits[@]}"; do
        git checkout -qf "$c"; clean; "$p" --zero-stats >/dev/null
        build "$1 new commit ${c:0:8}" "$p" 0
        "$p" --show-stats | grep -E '^(Cache hits  |Cache misses  |Cache write err|Cache errors)' | tr -s ' ' | paste -sd';' -
    done
    for i in 1 2 3; do clean; build "$1 full cache $i" "$p" 0; done
    sleep 3
}
for c in "${commits[0]}"; do git checkout -qf "$c"; cargo fetch --locked -q; clean; build "no cache, incremental off" "" 0; done
compare slicecache "$here/target/release/sccache" "$WORK/a.sock"
"$here/target/release/slicecache" stats
du -sh "$WORK/store"
if [ -n "${PLAIN_SCCACHE:-}" ]; then
    compare sccache "$PLAIN_SCCACHE" "$WORK/b.sock"; du -sh "$WORK/plain"
fi
# One edit, then a build: incremental with no cache, against slicecache.
export SCCACHE_SERVER_UDS=$WORK/a.sock
for mode in incremental slicecache; do
    [ $mode = incremental ] && w="" i=1 || { w=$here/target/release/sccache; i=0; }
    git checkout -qf "${commits[0]}"; clean; build "$mode: all" "$w" $i
    for f in ${EDIT:-}; do for n in 1 2 3; do edit "$f"; build "$mode: edit $f $n" "$w" $i; done; done
done
"$here/target/release/sccache" --stop-server >/dev/null 2>&1 || true
if [ -n "${PLAIN_SCCACHE:-}" ]; then SCCACHE_SERVER_UDS=$WORK/b.sock "$PLAIN_SCCACHE" --stop-server >/dev/null 2>&1 || true; fi
git checkout -qf "${commits[0]}"; clean; echo finished
