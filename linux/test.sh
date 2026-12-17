#!/bin/bash
set -eu
cd "$(dirname "$0")"
HOME=$(mktemp -d)
export HOME
trap 'rm -rf "$HOME"' EXIT
export XDG_CONFIG_HOME=$HOME/.config XDG_DATA_HOME=$HOME/.local/share XDG_CACHE_HOME=$HOME/.cache
unset CODEX_HOME DBUS_SESSION_BUS_ADDRESS
export NO_AT_BRIDGE=1 TERMY_XVFB_TEST=1 WEBKIT_DISABLE_COMPOSITING_MODE=1 LIBGL_ALWAYS_SOFTWARE=1
mkdir -p "$HOME/.local/bin"
export PATH="$HOME/.local/bin:$PATH"
run_suite() {
  echo "$1"
  SHOTS=$HOME xvfb-run -a -s '-screen 0 1700x1100x24' timeout 120 /usr/bin/python3 "$1.py"
}
if [[ -z "${1:-}" || $1 == smoke_unified ]]; then run_suite smoke_unified; fi
for name in codex-work codex-personal; do ln -s /bin/false "$HOME/.local/bin/$name"; done
if [[ -z "${1:-}" ]]; then /usr/bin/python3 -m unittest; fi
for suite in smoke_files smoke smoke_commands smoke_preferences; do
  if [[ -z "${1:-}" || $1 == "$suite" ]]; then run_suite "$suite"; fi
done
if [[ -z "${1:-}" && "${LLAMP_RENDERER:-vte}" == compact ]]; then run_suite smoke_compact; fi
