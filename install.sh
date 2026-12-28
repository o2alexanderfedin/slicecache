#!/bin/sh
# Installs slicecache for the present user and switches it on for all cargo projects and CMake builds (C/C++):
#   curl -fsSL https://github.com/o2alexanderfedin/slicecache/releases/latest/download/install.sh | sh
# Options go to `slicecache setup`, for example: ... | sh -s -- --share, or ... | sh -s -- --ccache
set -eu

fail() {
    echo "install.sh: $1" >&2
    exit 1
}

# A function, so that a download that stops in the middle runs nothing.
main() {
    # Another place of the files, for tests only: no setting of slicecache, so its --help does
    # not show it.
    from=${SLICECACHE_DOWNLOAD:-https://github.com/o2alexanderfedin/slicecache/releases/latest/download}
    case "$(uname -s)" in
    Darwin) system=apple-darwin ;;
    Linux) system=unknown-linux-gnu ;;
    *) fail "there are only programs for macOS and Linux" ;;
    esac
    case "$(uname -m)" in
    arm64 | aarch64) cpu=aarch64 ;;
    x86_64) cpu=x86_64 ;;
    *) fail "there are no programs for the processor $(uname -m)" ;;
    esac
    name=slicecache-$cpu-$system

    folder=$(mktemp -d)
    trap 'rm -rf "$folder"' EXIT
    echo "Download $name"
    curl -fsSL "$from/$name.tar.gz" -o "$folder/$name.tar.gz"
    curl -fsSL "$from/SHA256SUMS" -o "$folder/SHA256SUMS"
    wanted=$(awk -v file="$name.tar.gz" '$2 == file { print $1 }' "$folder/SHA256SUMS")
    if command -v sha256sum >/dev/null; then
        sum=$(sha256sum "$folder/$name.tar.gz")
    else
        sum=$(shasum -a 256 "$folder/$name.tar.gz")
    fi
    [ -n "$wanted" ] && [ "${sum%% *}" = "$wanted" ] || fail "the download has a wrong checksum"
    tar -xzf "$folder/$name.tar.gz" -C "$folder"

    # The input of this script can be the script itself, so a question goes to the terminal.
    if [ -t 1 ] && (: </dev/tty) 2>/dev/null; then
        "$folder/$name/slicecache" setup "$@" </dev/tty
    else
        "$folder/$name/slicecache" setup "$@"
    fi
}

main "$@"
