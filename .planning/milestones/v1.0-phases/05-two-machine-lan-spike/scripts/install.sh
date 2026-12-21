. /shared/env.sh; sccache --stop-server >/dev/null 2>&1; sleep 2; set -e
cp /shared/slicecache /shared/sccache ~/bin/; cd ~/work/slicecache; cargo fetch --locked 2>&1 | tail -1; rm -rf ~/.cache/slicecache
