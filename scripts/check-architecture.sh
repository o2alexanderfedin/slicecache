#!/usr/bin/env bash
# Rules of the architecture that the compiler does not check. CI runs this script.
set -euo pipefail
cd "$(dirname "$0")/.."

fail() {
    printf 'architecture rule broken: %s\n%s\n' "$1" "$2" >&2
    exit 1
}

# 1. The core knows only traits: no store, index, HTTP or network crate.
tree=$(cargo tree -p slicecache-core -e normal --locked --prefix none)
forbidden='^(chunk-store|object-core|storage|storage-engine|redb|axum|hyper|libp2p|sccache) '
if found=$(grep -E "$forbidden" <<<"$tree"); then
    fail "slicecache-core must not depend on these crates" "$found"
fi

# 2. The ccache protocol crate is for other projects too: no store, index, network, HTTP,
#    sccache or core crate.
tree=$(cargo tree -p slicecache-crsh -e normal --locked --prefix none)
forbidden='^(chunk-store|object-core|storage|storage-engine|redb|axum|hyper|libp2p|sccache|slicecache-core) '
if found=$(grep -E "$forbidden" <<<"$tree"); then
    fail "slicecache-crsh must not depend on these crates" "$found"
fi

# 3. No global state: the composition root injects each part.
dirs=()
for crate in slicecache-api slicecache-core slicecache-crsh slicecache-store-slicefs slicecache-index-redb slicecache-net-libp2p slicecache-sccache slicecache; do
    dirs+=("crates/$crate/src")
done
global='^[[:space:]]*((pub(\([^)]*\))?[[:space:]]+)?static[[:space:]]|(std::)?thread_local!)'
if found=$(grep -rnE "$global" "${dirs[@]}"); then
    fail "no static or thread_local item" "$found"
elif [ $? -gt 1 ]; then
    fail "the search for static items failed" "${dirs[*]}"
fi

echo "architecture rules hold"
