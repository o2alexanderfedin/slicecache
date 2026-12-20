set -e; . /shared/env.sh; cd ~/work/slicecache; RUSTC_WRAPPER= cargo build --release --locked -p slicecache 2>&1 | tail -1
cp target/release/slicecache target/release/sccache /shared/
