#!/bin/sh
# Install a packed release with install.sh, as a user does, and use it: ccache through the
# storage helper (with no server started by hand: the helper starts it), then cargo. Then
# `setup --off`. The release workflow runs this after the Pack step.
#
# Run it in the folder with the slicecache-*.tar.gz package and install.sh; the arguments go
# to install.sh (they must include --ccache). It needs ccache 4.13 or later and the toolchain
# 1.100.1. TRY_TMP is the folder for the home, the projects and the caches
# (default: $RUNNER_TEMP). All of the user's files stay in TMP/home.
set -eu

tmp=${TRY_TMP:-$RUNNER_TEMP}
RUSTUP_HOME="$(rustup show home)" # before HOME changes
export RUSTUP_HOME RUSTUP_TOOLCHAIN=1.100.1 SLICECACHE_DOWNLOAD="file://$PWD"
export HOME="$tmp/home" CARGO_HOME="$tmp/home/.cargo"
unset ZDOTDIR XDG_CONFIG_HOME XDG_CACHE_HOME XDG_DATA_HOME XDG_STATE_HOME
mkdir "$HOME"
shasum -a 256 -- *.tar.gz >SHA256SUMS
sh -s -- "$@" <install.sh
bin="$HOME/.local/share/slicecache/bin"
env_sh="$HOME/.local/share/slicecache/env.sh"
url=$(sh -c '. "$1"; printf %s "${CCACHE_REMOTE_STORAGE-}"' sh "$env_sh")
[ -n "$url" ] || { echo "setup --ccache wrote no ccache URL" >&2; exit 1; }

stop() {
    CCACHE_REMOTE_STORAGE="$url" ccache --stop-storage-helpers || true
    "$bin/sccache" --stop-server >/dev/null 2>&1 || true
}
trap stop EXIT

# ccache, in a shell that reads the env file. The first compile starts the server, and a cold
# start can take longer than the get deadline: then it is a miss.
export CCACHE_DIR="$tmp/ccache" CCACHE_CONFIGPATH="$tmp/ccache.conf"
: >"$CCACHE_CONFIGPATH"
mkdir "$tmp/c"
cd "$tmp/c"
echo 'int a(void) { return 1; }' >a.c
compile() {
    rm -f a.o
    sh -c '. "$1"; ccache cc -c a.c -o a.o' sh "$env_sh"
    [ -f a.o ]
}
compile
tries=0
until "$bin/slicecache" stats --json >/dev/null 2>&1; do
    tries=$((tries + 1))
    [ "$tries" -le 30 ] || { echo "the helper started no server" >&2; exit 1; }
    sleep 1
done
sleep 3 # the fault memory of a slow start ends after 2 s
compile
compile
sh -c '. "$1"; ccache --print-stats' sh "$env_sh" >stats
awk -F '\t' '$1 == "remote_storage_read_hit" && $2 >= 1 { hit = 1 } END { exit !hit }' stats ||
    { cat stats; echo "ccache got no remote hit" >&2; exit 1; }

# cargo, with the same server.
cargo init --lib --name same "$tmp/same"
cd "$tmp/same"
cargo build
rm -rf target
cargo build
"$bin/slicecache" stats | tee stats
grep -Eq '^ +hits +[1-9]' stats

"$bin/slicecache" setup --off
if grep sccache "$CARGO_HOME/config.toml"; then exit 1; fi
[ ! -e "$env_sh" ] || { echo "setup --off left $env_sh" >&2; exit 1; }
[ -x "$bin/ccache-storage-slicecache" ] || { echo "setup --off removed the helper" >&2; exit 1; }
echo "the installation works"
