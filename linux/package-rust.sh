#!/usr/bin/env bash
# Package the binaries from build-rust.sh without a Python runtime or a VTE dependency.
set -euo pipefail
umask 022
cd "$(dirname "$0")"
source_dir=${LLAMP_BIN_DIR:-target/native}
version=$("$source_dir/llamp" --version)
version=${version#Llamp }
if [[ ! $version =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[[:alnum:].]+)?$ ]]; then
    echo "Unexpected version '$version'" >&2; exit 1
fi
if [[ -n ${LLAMP_VERSION:-} && $version != "$LLAMP_VERSION" ]]; then
    echo "Rebuild the desktop with LLAMP_VERSION=$LLAMP_VERSION" >&2; exit 1
fi
arch=$(dpkg --print-architecture)
root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT
base=$root/usr/lib/llamp
doc=$root/usr/share/doc/llamp
out=target/release/bundle/deb
mkdir -p "$base" "$root/DEBIAN" "$root/usr/bin" "$doc" "$out"
for name in llamp llamp-media llamp-glyphs llamp-browser; do
    install -m755 "$source_dir/$name" "$base/$name"
done
for name in llamp llamp-img termy-img; do
    ln -s ../lib/llamp/llamp "$root/usr/bin/$name"
done
install -Dm644 ../public/llamp.svg "$root/usr/share/icons/hicolor/scalable/apps/llamp.svg"
install -Dm644 packaging/es.termy.Desktop.desktop "$root/usr/share/applications/es.termy.Desktop.desktop"
install -Dm644 packaging/llamp-browser "$root/usr/share/llamp/llamp-browser.apparmor"
install -m755 packaging/{postinst,prerm} "$root/DEBIAN"
install -m644 ../public/assets/fonts/*OFL.txt "$doc/"
install -m644 ../public/assets/icons/LICENSE "$doc/LICENSE-lucide"
install -m644 ../public/assets/icons/LICENSE-lobehub "$doc/"
install -m644 ../docs/GUIDE{,.es}.md "$doc/"
python3 packaging/notices.py >"$doc/copyright"
printf '%s\n' "$version" > "$base/VERSION"
cat > "$root/DEBIAN/control" <<CONTROL
Package: llamp
Version: ${version/-/\~}
Architecture: $arch
Section: utils
Priority: optional
Installed-Size: $(du -sk "$root/usr" | cut -f1)
Maintainer: Llamp <daespasa@users.noreply.github.com>
Homepage: https://github.com/daespasa/llamp
Depends: libc6 (>= 2.39), libgcc-s1, libzstd1, fontconfig, libsqlite3-0, libpangocairo-1.0-0, libcairo2, libpango-1.0-0, libgtk-3-0t64 | libgtk-3-0, libwebkit2gtk-4.1-0 (>= 2.40), poppler-utils, bash, git, openssh-client, xdg-utils, libnotify-bin
Recommends: fonts-noto-color-emoji
Suggests: fonts-noto-cjk
Conflicts: termy
Replaces: termy
Description: Desktop terminal for projects, AI agents and SSH sessions
 Native Rust desktop with a shared command palette, a file viewer,
 compressed terminal scrollback and an on-demand WebKitGTK browser.
CONTROL
chmod 755 "$root"
dpkg-deb --root-owner-group --build "$root" "$out/llamp_${version}_${arch}.deb"
