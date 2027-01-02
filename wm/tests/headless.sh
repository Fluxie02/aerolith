#!/usr/bin/env bash
# Real clients against the real compositor, without a display or a GPU.
#   wm/tests/headless.sh [path/to/aerolith-wm] [directory for pictures]
# Needs foot, weston-simple clients, wl-clipboard, wtype, swaylock and jq.
set -u
cd "$(dirname "$0")/.." || exit 1
bin=${1:-target/debug/aerolith-wm}
[ -x "$bin" ] || { echo "$bin is missing: cargo build -p aerolith-wm" >&2; exit 2; }
bin=$(realpath "$bin")

tmp=$(mktemp -d)
pictures=${2:-$tmp/pictures}
mkdir -p "$pictures" "$tmp/run" "$tmp/config/aerolith" "$tmp/state" "$tmp/shots"
chmod 700 "$tmp/run"
unset DISPLAY WAYLAND_DISPLAY AEROLITH_SOCKET
export XDG_RUNTIME_DIR=$tmp/run XDG_CONFIG_HOME=$tmp/config XDG_STATE_HOME=$tmp/state
export DBUS_SESSION_BUS_ADDRESS=unix:path=$tmp/run/no-bus LIBGL_ALWAYS_SOFTWARE=1
config=$tmp/config/aerolith/test.toml
log=$tmp/log
failed=0
pids=()

finish() {
    kill "${pids[@]}" 2>/dev/null
    sleep 0.3
    kill -9 "${pids[@]}" 2>/dev/null
    if [ $failed -ne 0 ]; then
        echo "--- compositor log"
        tail -n 60 "$log"
    fi
    rm -rf "$tmp"
}
trap finish EXIT

ok() { echo "ok    $1"; }
bad() {
    echo "FAIL  $1${2:+: $2}"
    failed=1
}
# A stuck compositor must fail the test, not hang it.
msg() { timeout 5 "$bin" msg "$@" || { local rc=$?; [ $rc -eq 124 ] && { echo "FAIL  the compositor does not answer: $*"; exit 1; }; return $rc; }; }
# Waits until a jq test on a query holds: `until_true windows 'length == 2'`.
until_true() {
    local i
    for i in $(seq 40); do
        if msg "$1" 2>/dev/null | jq -e "$2" >/dev/null 2>&1; then return 0; fi
        sleep 0.05
    done
    return 1
}
check() { # name, query, jq test
    if until_true "$2" "$3"; then ok "$1"; else bad "$1" "$(msg "$2" 2>&1 | jq -c . 2>/dev/null | cut -c1-600)"; fi
}
raw() { msg --raw "$1"; }
key() { # evdev codes: held modifiers first, the key last
    local c
    for c in "$@"; do raw "{\"request\":\"input\",\"input\":{\"key\":{\"code\":$c,\"pressed\":true}}}"; done
    for ((c = $#; c > 0; c--)); do raw "{\"request\":\"input\",\"input\":{\"key\":{\"code\":${!c},\"pressed\":false}}}"; done
}
motion() { raw "{\"request\":\"input\",\"input\":{\"motion\":{\"x\":$1,\"y\":$2}}}"; }
button() { raw "{\"request\":\"input\",\"input\":{\"button\":{\"code\":$1,\"pressed\":$2}}}"; }
click() { motion "$1" "$2"; button 272 true; button 272 false; }
picture() { msg capture "$pictures/$1.png" ${2:+"$2"} || bad "picture $1"; }
start() { "$@" >/dev/null 2>&1 & pids+=($!); }
super=125 shift=42 enter=28 q=16 f=33 h=35 l=38 s=31 d=32 esc=1 two=3 one=2 v=47

cat >"$config" <<CONFIG
[general]
terminal = "foot"
xwayland = false
screenshot-dir = "$tmp/shots"
[idle]
lock-after = 0
displays-off-after = 0
suspend-after = 0
CONFIG
"$bin" --config "$config" --check-config >/dev/null && ok "config" || bad "config" "$("$bin" --config "$config" --check-config)"

"$bin" --headless 1920x1080@60,1280x720@60 --config "$config" >"$log" 2>&1 &
wm=$!
pids+=("$wm")
for _ in $(seq 100); do
    socket=$(find "$tmp/run" -name 'aerolith-wm.*.sock' 2>/dev/null | head -1)
    [ -n "$socket" ] && break
    sleep 0.05
done
[ -n "${socket:-}" ] || { bad "start"; exit 1; }
export AEROLITH_SOCKET=$socket
WAYLAND_DISPLAY=$(basename "$socket" .sock)
export WAYLAND_DISPLAY=${WAYLAND_DISPLAY#aerolith-wm.}
check "two outputs side by side" outputs 'length == 2 and .[1].rect.x == .[0].rect.w'
check "a new desktop is empty" windows 'length == 0'
sleep 0.5
picture desktop

# --- windows and keys
key $super $enter
check "Super+Enter opens a terminal with the focus" windows 'length == 1 and .[0].app_id == "foot" and .[0].focused'
start foot --title second sleep 1000
check "a second window splits the space" windows 'length == 2 and (.[0].rect.w == .[1].rect.w) and (.[0].rect.x != .[1].rect.x)'
check "the new one has the focus" windows '[.[] | select(.focused)][0].title == "second"'
picture two-windows
key $super $h
check "Super+H focuses the left one" windows '[.[] | select(.focused)][0].title != "second"'
key $super $f
check "Super+F is fullscreen" windows '[.[] | select(.fullscreen)][0].rect | [.x, .y, .w, .h] == [0, 0, 1920, 1080]'
picture fullscreen
check "fullscreen gives shell memory back" stats '.shell_buffer_bytes < 6000000'
key $super $f
key $super $two
check "Super+2 shows workspace 2" workspaces '[.[] | select(.focused)][0].id == 2'
key $super $one
key $super $shift $two
check "Super+Shift+2 moves a window" windows '[.[].workspace] | sort == [1, 2]'
key $super $v
check "Super+V floats" windows '[.[] | select(.floating)] | length == 1'
key $super $shift $s
check "Super+Shift+S parks a window" windows '[.[] | select(.workspace == null)] | length == 1'
key $super $s
sleep 0.4
picture hatch
key $super $s
key $super $q
key $super $two
key $super $q
check "Super+Q closes" windows 'length <= 1'

# --- pointer
start foot --title left sleep 1000
start foot --title right sleep 1000
check "windows for the mouse" windows 'length >= 2'
sleep 0.4
# Workspace 2 is on the second screen, so ask where the windows are.
middle() { msg windows | jq -r "[.[] | select(.title == \"$1\")][0].rect | \"\(.x + (.w / 2 | floor)) \(.y + (.h / 2 | floor))\""; }
read -r x y <<<"$(middle left)"
click "$x" "$y"
check "a click focuses the left window" windows '[.[] | select(.focused)][0].title == "left"'
read -r rx ry <<<"$(middle right)"
click "$rx" "$ry"
check "a click focuses the right window" windows '[.[] | select(.focused)][0].title == "right"'
before=$(msg windows | jq -c '[.[].rect.w]')
key_down() { raw "{\"request\":\"input\",\"input\":{\"key\":{\"code\":$1,\"pressed\":$2}}}"; }
motion "$x" "$y"
key_down $super true
button 273 true
for step in 20 40 60 100; do motion $((x + step)) "$y"; sleep 0.03; done
button 273 false
key_down $super false
sleep 0.2
after=$(msg windows | jq -c '[.[].rect.w]')
[ "$before" != "$after" ] && ok "Super+right drag resizes" || bad "Super+right drag resizes" "$before $after"

# --- typing into a real client
rm -f "$tmp/typed"
start foot --title typing sh -c "read -r line; printf %s \"\$line\" > '$tmp/typed'; sleep 1000"
check "a window to type in" windows '[.[] | select(.focused)][0].title == "typing"'
sleep 0.5
key $d; key $shift $d; key $enter
sleep 0.5
[ "$(cat "$tmp/typed" 2>/dev/null)" = "dD" ] && ok "keys arrive" || bad "keys arrive" "$(cat "$tmp/typed" 2>/dev/null)"

# --- clipboard
printf hello | wl-copy
[ "$(timeout 3 wl-paste -n)" = hello ] && ok "clipboard" || bad "clipboard"

# --- panels
for panel in launcher overview system controls notifications settings session help; do
    if msg panel "$panel" 2>"$tmp/err"; then
        sleep 0.35
        picture "panel-$panel"
        key $esc
        key $esc
    else
        bad "panel $panel" "$(cat "$tmp/err")"
    fi
done
kill -0 $wm 2>/dev/null && ok "panels open and close" || bad "panels open and close"

# --- screenshots
size=$(msg outputs | jq -r '[.[] | select(.focused)][0].rect | "\(.w) x \(.h)"')
msg screenshot
for _ in $(seq 60); do ls "$tmp/shots"/*.png >/dev/null 2>&1 && break; sleep 0.05; done
file "$tmp/shots"/*.png 2>/dev/null | grep -q "$size" && ok "screenshot" || bad "screenshot" "$(ls "$tmp/shots")"

# --- config
printf 'this is not a config [[[\n' >"$config"
sleep 0.4
kill -0 $wm 2>/dev/null && ok "a broken config does not end the session" || bad "a broken config does not end the session"
picture broken-config
printf '[general]\nouter-gap = 40\nxwayland = false\n' >"$config"
check "a saved config is used at once" windows '[.[] | select(.title == "left" or .title == "right") | .rect.x - 1920] | min == 40'

# --- frames
start weston-simple-shm
check "frames are drawn just before the display takes them" stats '.frame_lead_us > 0'
kill "${pids[-1]}"

# A window that waits for its next frame while its workspace or the whole
# session is covered still gets one each second.
WAYLAND_DEBUG=1 weston-simple-shm >/dev/null 2>"$tmp/frames" & pids+=($!)
sleep 0.5
frames() { grep -c 'wl_callback.*done' "$tmp/frames"; }
slow_frames() { # name: between 1 and 5 frames in 2.2 seconds
    sleep 0.3
    local before after
    before=$(frames)
    sleep 2.2
    after=$(($(frames) - before))
    if [ "$after" -ge 1 ] && [ "$after" -le 5 ]; then ok "$1"; else bad "$1" "$after frames"; fi
}
back=$(msg workspaces | jq '[.[] | select(.focused)][0].id')
msg workspace 9
slow_frames "a hidden window still gets a frame now and then"
msg workspace "$back"
animated=${pids[-1]}

# --- hostile clients
start foot --title "$(printf 'x%.0s' $(seq 5000))" sleep 1000
sleep 0.4
kill -0 $wm 2>/dev/null && ok "a very long title" || bad "a very long title"

# --- the lock
msg lock
sleep 0.5
picture locked
slow_frames "a window under the lock still gets a frame now and then"
kill "$animated"
count=$(msg windows | jq length)
key $super $enter
key $super $q
sleep 0.4
[ "$(msg windows | jq length)" = "$count" ] && ok "the lock ignores shortcuts" || bad "the lock ignores shortcuts"
key $d; key $d; key $enter
sleep 0.5
picture wrong-password
key $super $enter
sleep 0.4
[ "$(msg windows | jq length)" = "$count" ] && ok "a wrong password does not unlock" || bad "a wrong password does not unlock"

# --- a lock program that crashes, in a session of its own: this one stays locked
mkdir -m 700 "$tmp/run2"
(
    export XDG_RUNTIME_DIR=$tmp/run2
    unset WAYLAND_DISPLAY AEROLITH_SOCKET
    export NO_COLOR=1 # `logged` reads the log
    exec "$bin" --headless 1280x720@60 --config "$config"
) >"$tmp/log2" 2>&1 &
pids+=($!)
in_second() { XDG_RUNTIME_DIR=$tmp/run2 WAYLAND_DISPLAY=$second AEROLITH_SOCKET=$socket2 "$@"; }
logged() { for _ in $(seq 60); do grep -q "$1" "$tmp/log2" && return 0; sleep 0.05; done; return 1; }
logged ready
socket2=$(find "$tmp/run2" -name 'aerolith-wm.*.sock' | head -1)
second=$(basename "$socket2" .sock)
second=${second#aerolith-wm.}
# With exec, so that the process killed below is swaylock and not a shell.
(
    export XDG_RUNTIME_DIR=$tmp/run2 WAYLAND_DISPLAY=$second
    exec swaylock --color ff0000 --no-unlock-indicator
) >"$tmp/swaylock" 2>&1 &
locker=$!
pids+=("$locker")
logged "locking kind=Client" && ok "a lock program locks" || bad "a lock program locks" "$(cat "$tmp/swaylock")"
sleep 0.5
in_second "$bin" msg capture "$pictures/lock-program.png" || bad "picture lock-program"
kill -9 "$locker"
logged "locking kind=Builtin" && ok "the built-in lock takes over after a crash" || bad "the built-in lock takes over after a crash" "$(tail -n 5 "$tmp/log2")"
sleep 0.5
in_second "$bin" msg capture "$pictures/lock-after-crash.png" || bad "picture lock-after-crash"
before=$(in_second "$bin" msg windows | jq length)
in_second "$bin" msg spawn foot
sleep 0.4
[ "$(in_second "$bin" msg windows | jq length)" = "$before" ] && ok "a crashed lock program does not unlock" || bad "a crashed lock program does not unlock"

# --- the end
kill -TERM $wm
for _ in $(seq 60); do kill -0 $wm 2>/dev/null || break; sleep 0.05; done
if kill -0 $wm 2>/dev/null; then bad "stops when asked"; else ok "stops when asked"; fi
# Mesa tries a graphics card first and complains; the software renderer follows.
grep -hE "panicked|ERROR" "$log" "$tmp/log2" | grep -v "\[EGL\]" && bad "errors in the log"
[ $failed -eq 0 ] && echo "all passed"
exit $failed
