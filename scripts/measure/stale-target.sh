#!/usr/bin/env bash
# Shows that cargo reuses results of another worktree when target/ is shared or cloned.
set -euo pipefail
unset RUSTC_WRAPPER || true
command -v cargo >/dev/null || { echo "cargo is not on PATH" >&2; exit 1; }
W=$(mktemp -d "${TMPDIR:-/tmp}/stale-target.XXXX"); cd $W
mk(){ mkdir -p $1/lib/src $1/app/src; printf '[workspace]\nmembers=["lib","app"]\nresolver="2"\n' > $1/Cargo.toml
printf '[package]\nname="lib1"\nversion="0.1.0"\nedition="2021"\n' > $1/lib/Cargo.toml; printf 'pub fn v()->&'"'"'static str{"%s"}\n' $1 > $1/lib/src/lib.rs
printf '[package]\nname="app"\nversion="0.1.0"\nedition="2021"\n[dependencies]\nlib1={path="../lib"}\n' > $1/app/Cargo.toml; printf 'fn main(){println!("{}",lib1::v())}\n' > $1/app/src/main.rs; }
mk one; mk two; sleep 2
echo "-- shared target dir"; for p in one two one; do (cd $p; CARGO_TARGET_DIR=$W/sh cargo build 2>&1 | grep -c Compiling || true; echo "worktree $p prints: $($W/sh/debug/app)"); done
echo "-- cloned target into an existing worktree"; (cd one; cargo build -q); cp -cRp one/target two/target; (cd two; cargo build 2>&1 | grep -c Compiling || true; echo "worktree two prints: $(./target/debug/app)")
