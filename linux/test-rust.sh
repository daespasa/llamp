#!/usr/bin/env bash
# Exercise the exact packaged binaries, with private X servers and synthetic profiles.
set -euo pipefail
deb=$(realpath "${1:?Usage: test-rust.sh candidate.deb [scenario ...]}")
shift
cd "$(dirname "$0")"/../experiments/rust-terminal
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
dpkg-deb -x "$deb" "$tmp"
export HOME="$tmp/home" NO_AT_BRIDGE=1
mkdir -p "$HOME" target/parity/screens
unset CODEX_HOME DBUS_SESSION_BUS_ADDRESS
export XDG_CACHE_HOME="$HOME/.cache" XDG_CONFIG_HOME="$HOME/.config" XDG_DATA_HOME="$HOME/.local/share"
bin="$tmp/usr/bin/llamp"
version=$("$bin" --version)
version=${version#Llamp }
test "$(dpkg-deb -f "$deb" Version)" = "${version/-/\~}"
test "$(cat "$tmp/usr/lib/llamp/VERSION")" = "$version"
test -s "$tmp/usr/share/icons/hicolor/scalable/apps/llamp.svg"
desktop-file-validate "$tmp/usr/share/applications/es.termy.Desktop.desktop"
for entry in llamp llamp-img termy-img; do
    test "$(realpath "$tmp/usr/bin/$entry")" = "$tmp/usr/lib/llamp/llamp"
done
for component in llamp llamp-glyphs llamp-media llamp-browser; do
    file="$tmp/usr/lib/llamp/$component"
    test -x "$file"
    if [[ ${LLAMP_TEST_INSTALLED:-0} == 1 ]]; then
        cmp -- "$file" "/usr/lib/llamp/$component"
    fi
    if ldd "$file" | grep 'not found'; then exit 1; fi
done
if ldd "$bin" | grep -Ei 'lib(gtk|webkit|python|vte|gdk|cairo|pango)'; then
    echo "Unexpected dependency in the desktop" >&2; exit 1
fi
for component in 'Inter' 'JetBrains Mono' 'Lucide' 'LobeHub' 'alacritty_terminal' 'webkit2gtk'; do
    grep -Fq "$component" "$tmp/usr/share/doc/llamp/copyright"
done
if [[ ${LLAMP_TEST_INSTALLED:-0} == 1 ]]; then
    bin=/usr/bin/llamp
    test "$(realpath "$bin")" = /usr/lib/llamp/llamp
fi
echo "Package $version OK"
if (( $# == 0 )); then
    xvfb-run -a -s '-screen 0 1700x1100x24' timeout 150 /usr/bin/python3 -u smoke_desktop.py "$bin"
fi
xvfb-run -a -s '-screen 0 1700x1100x24' timeout 900 /usr/bin/python3 -u parity_test.py "$bin" "$@"
