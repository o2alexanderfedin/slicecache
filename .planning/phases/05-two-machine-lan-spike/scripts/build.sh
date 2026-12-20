# label, "none" for no cache
. /shared/env.sh; [ "$2" = none ] && export RUSTC_WRAPPER=
cd ~/work/slicecache; rm -rf target/debug; sync
before=$(slicecache stats --json 2>/dev/null)
s=$(date +%s%N); cargo build --locked -p slicecache >/tmp/build.log 2>&1; code=$?; e=$(date +%s%N); sleep 2
echo "{\"label\":\"$1\",\"exit\":$code,\"ms\":$(( (e-s)/1000000 )),\"load\":\"$(cut -d' ' -f1 /proc/loadavg)\",\"before\":${before:-null},\"after\":$(slicecache stats --json 2>/dev/null || echo null)}"
