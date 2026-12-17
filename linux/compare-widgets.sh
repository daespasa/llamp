#!/bin/bash
# Arguments are the usr/lib/llamp directories of two extracted compact packages.
set -euo pipefail
previous=$(realpath "$1")
current=$(realpath "$2")
cd "$(dirname "$0")"
HOME=$(mktemp -d)
export HOME
trap 'rm -rf "$HOME"' EXIT
export XDG_CONFIG_HOME=$HOME/.config XDG_DATA_HOME=$HOME/.local/share XDG_CACHE_HOME=$HOME/.cache
unset CODEX_HOME DBUS_SESSION_BUS_ADDRESS
export NO_AT_BRIDGE=1 TERMY_XVFB_TEST=1 LLAMP_RENDERER=compact MALLOC_ARENA_MAX=2 MALLOC_TRIM_THRESHOLD_=131072
for label in previous current current previous previous current; do
    echo "$label"
    xvfb-run -a timeout 40 /usr/bin/python3 -EB bench_widgets.py "${!label}"
done
