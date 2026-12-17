#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")"
if [[ "${LLAMP_RENDERER:-vte}" == rust ]]; then
    exec bash package-rust.sh
fi
version=$(node -p "require('../package.json').version")
version=${LLAMP_VERSION:-$version}
arch=$(dpkg --print-architecture)
root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT
base=$root/usr/lib/llamp
out=target/release/bundle/deb
mkdir -p "$base/target/release" "$root/DEBIAN" "$root/usr/bin" "$root/usr/share/applications" "$out"
install -m644 {assistant_ui,bridge,connections,devices,engine,file_panel,integrations,panels,preferences,presentation,project_ui,session,terminal,vte_terminal,termy,widgets,workspace}.py shell.rc style.css ../public/llamp.svg "$base/"
cp -r ../public/assets "$base/"
install -m755 termy-img termy-native "$base/"
install -m755 target/release/{termy-core,termy-quota,llamp-discovery,termy-native} "$base/target/release/"
printf '%s\n' "$version" >"$base/VERSION"
cat >"$root/usr/bin/llamp" <<'LAUNCH'
#!/bin/sh
exec /usr/bin/python3 -EB /usr/lib/llamp/termy.py "$@"
LAUNCH
extra_deps=
if [[ "${LLAMP_RENDERER:-vte}" == compact ]]; then
    extra_deps="libzstd1, "
    install -m644 compact_terminal.py "$base/"
    install -m755 target/release/llamp_screen.so "$base/target/release/"
    install -m755 llamp-compact "$base/"
    # Cache only the packaged modules. Use their installed paths in tracebacks.
    /usr/bin/python3 -m compileall -q --invalidation-mode checked-hash -s "$root" -p / "$base"
    printf '%s\n' '#!/bin/sh' 'exec /usr/lib/llamp/llamp-compact "$@"' >"$root/usr/bin/llamp"
fi
chmod 755 "$root/usr/bin/llamp"
ln -s ../lib/llamp/termy-img "$root/usr/bin/llamp-img"
ln -s llamp-img "$root/usr/bin/termy-img"
install -Dm644 ../public/llamp.svg "$root/usr/share/icons/hicolor/scalable/apps/llamp.svg"
cat >"$root/usr/share/applications/es.termy.Desktop.desktop" <<'ENTRY'
[Desktop Entry]
Type=Application
Name=Llamp
GenericName=Project Terminal
GenericName[es]=Terminal de proyectos
Exec=llamp
Icon=llamp
Terminal=false
StartupWMClass=Llamp
Categories=System;TerminalEmulator;Development;
ENTRY
cat >"$root/DEBIAN/control" <<CONTROL
Package: llamp
Version: $version
Architecture: $arch
Maintainer: Llamp <daespasa@users.noreply.github.com>
Homepage: https://github.com/daespasa/llamp
Depends: ${extra_deps}python3 (>= 3.11), python3-gi, python3-gi-cairo, python3-pil, python3-pygments, gir1.2-gtk-3.0, gir1.2-vte-2.91, gir1.2-webkit2-4.1, librsvg2-common, libgtk-4-1, libvte-2.91-gtk4-0 (>= 0.76), poppler-utils, bash, git, openssh-client
Conflicts: termy
Replaces: termy
Description: Desktop terminal for projects, AI agents and SSH sessions
CONTROL
chmod 755 "$root"
dpkg-deb --root-owner-group --build "$root" "$out/llamp_${version}_${arch}.deb"
