. /shared/env.sh; sccache --stop-server >/dev/null 2>&1; sleep 2; rm -rf ~/.cache/slicecache; sccache --start-server >/dev/null 2>&1
[ "$1" = wait ] && for i in $(seq 60); do slicecache stats --json | grep -q '"peers":1' && break; sleep 1; done; true
