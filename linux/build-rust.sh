#!/usr/bin/env bash
# Build the native Debian payload. This never installs to /usr or to $HOME.
set -euo pipefail
cd "$(dirname "$0")"
engine=$(realpath ../experiments/rust-terminal)
cache=$(realpath -m "${LLAMP_BUILD_DIR:-$engine/target/distribution}")
out=$PWD/target/native
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$HOME=/build --remap-path-prefix=$(realpath ..)=/src/llamp"
mkdir -p "$out" "$cache"
action=${1:-build}
case $action in
    build|check) ;;
    *) echo "Use build-rust.sh [build|check]" >&2; exit 2 ;;
esac
component() {
    local manifest=$1 target=$2 bin=$3 filename=$4
    shift 4
    local profile=release
    if [[ $bin == llamp-lab ]]; then
        profile=distribution
    fi
    local options=(--manifest-path "$manifest" --profile "$profile" --locked --target-dir "$cache/$target" --bin "$bin" "$@")
    cargo build "${options[@]}"
    install -m755 "$cache/$target/$profile/$bin" "$out/$filename.new"
    mv "$out/$filename.new" "$out/$filename"
    if [[ $action == check ]]; then
        cargo fmt --manifest-path "$manifest" --check
        cargo test "${options[@]}"
        cargo clippy "${options[@]}" -- -D warnings
    fi
}
# Keep the optional codecs out of the main binary's feature set.
component "$engine/Cargo.toml" core llamp-lab llamp --no-default-features --features packaged
component "$engine/Cargo.toml" core llamp-media llamp-media --no-default-features --features media
component "$engine/fonts/Cargo.toml" fonts llamp-glyphs llamp-glyphs
(
    if [[ -n ${LLAMP_WEBKIT_SYSROOT:-} ]]; then
        export PKG_CONFIG_SYSROOT_DIR="$LLAMP_WEBKIT_SYSROOT"
        syslib="$LLAMP_WEBKIT_SYSROOT/usr/lib/$(gcc -dumpmachine)"
        export PKG_CONFIG_PATH="$syslib/pkgconfig:$LLAMP_WEBKIT_SYSROOT/usr/share/pkgconfig:${PKG_CONFIG_PATH:-}"
        export LIBRARY_PATH="$syslib:${LIBRARY_PATH:-}"
    fi
    component "$engine/browser/Cargo.toml" browser llamp-browser llamp-browser
)
"$out/llamp" --version
