#!/bin/bash
# Run a command on a private Xwayland display with Vulkan presentation.
set -eu
if [[ ${1:-} != --nested ]]; then
    runtime=$(mktemp -d)
    trap 'rm -rf "$runtime"' EXIT
    unset DISPLAY WAYLAND_DISPLAY
    export XDG_RUNTIME_DIR="$runtime" WLR_BACKENDS=headless WLR_RENDERER=gles2
    export WLR_RENDER_DRM_DEVICE="${WLR_RENDER_DRM_DEVICE:-/dev/dri/renderD128}"
    cage -- "$0" --nested "$@"
    exit
fi
shift
runtime=$XDG_RUNTIME_DIR
export XAUTHORITY="$runtime/auth"
cleanup() {
  if [[ -n ${xp:-} ]]; then kill "$xp" 2>/dev/null || true; wait "$xp" || true; fi
}
trap cleanup EXIT
export DISPLAY=:$((1000+RANDOM))
[[ ! -e /tmp/.X11-unix/X${DISPLAY#:} ]]
touch "$XAUTHORITY"
xauth add "$DISPLAY" . "$(mcookie)"
Xwayland "$DISPLAY" -geometry 1700x1100 -auth "$XAUTHORITY" -nolisten tcp -noreset >"$runtime/xwayland.log" 2>&1 &
xp=$!
for i in {1..100}; do xdpyinfo >/dev/null 2>&1 && break; sleep .05; done
if ! xdpyinfo |grep -w DRI3 >/dev/null; then head -10 "$runtime/xwayland.log"; exit 1; fi
kill -0 "$xp"
export LLAMP_LAB_XWAYLAND="$xp"
"$@"
