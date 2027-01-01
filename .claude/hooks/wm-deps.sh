#!/bin/sh
# Claude Code cloud sessions: install what wm/ needs, only when it is missing.
# Output goes to stderr so that it does not fill the session's context.
[ "${CLAUDE_CODE_REMOTE:-}" = "true" ] || exit 0

missing() {
    command -v pkg-config >/dev/null || return 0
    pkg-config --exists wayland-server xkbcommon libudev libinput libseat gbm egl glesv2 \
        libdrm libdisplay-info libpulse || return 0
    [ -e /usr/include/security/pam_appl.h ] || return 0
    for program in cc foot wl-copy wayland-info wtype swaylock weston-simple-shm jq Xwayland; do
        command -v "$program" >/dev/null || return 0
    done
    return 1
}

if missing; then
    sh "$CLAUDE_PROJECT_DIR/tools/wm/deps.sh" >&2 ||
        echo "tools/wm/deps.sh failed; wm/ may not build in this session."
fi
