# AEROLITH settings

The file is `~/.config/aerolith/aerolith.toml` (or
`$XDG_CONFIG_HOME/aerolith/aerolith.toml`). Every key is optional, and no file
at all means all defaults. AEROLITH does not create the file. To start from the
commented example:

```sh
mkdir -p ~/.config/aerolith
cp /usr/share/doc/aerolith/aerolith.example.toml ~/.config/aerolith/aerolith.toml
```

(`/usr/local/share/...` after `install.sh`; in the repository it is
`wm/crates/config/aerolith.example.toml`.)

The file is read again when you save it, and with Super+Shift+R. A wrong value
is reported with its line number and replaced by its default. A file that is not
valid TOML gives all defaults. To check a file without applying it:

```sh
aerolith-wm --check-config
aerolith-wm --config other.toml --check-config
```

## Top level

| Key | Default | Meaning |
|---|---|---|
| `autostart` | `[]` | Command lines run once when the session starts. Changes need a new session. |

```toml
autostart = ["nm-applet"]
```

## [general]

| Key | Default | Meaning |
|---|---|---|
| `layout` | `"dwindle"` | How new windows are tiled: `"dwindle"` or `"master"`. |
| `inner-gap` | `8` | Space between windows in pixels, 0 to 500. |
| `outer-gap` | `8` | Space between windows and the screen edge, 0 to 500. |
| `smart-gaps` | `true` | No gaps when a workspace shows one window. |
| `border` | `2` | Line around windows in pixels, 0 to 100. |
| `focus-follows-mouse` | `true` | The window under the pointer gets the keyboard. |
| `workspaces` | `5` | Workspaces that always exist, 1 to 100. |
| `terminal` | `"foot"` | Terminal for Super+Return and for applications that need one. |
| `confirm-exit` | `true` | The quit, reboot and power-off key bindings open the session panel first. |
| `xwayland` | `true` | Run X11 programs through xwayland-satellite. Changes need a new session. |
| `screenshot-dir` | `"~/Pictures/Screenshots"` | Where screenshots are saved. |

```toml
[general]
layout = "master"
inner-gap = 6
outer-gap = 6
smart-gaps = false
border = 1
focus-follows-mouse = false
workspaces = 8
terminal = "kitty"
confirm-exit = false
xwayland = true
screenshot-dir = "~/shots"
```

## [input]

Device settings apply on real hardware, not in a nested window.

| Key | Default | Meaning |
|---|---|---|
| `kb-layout` | `""` | XKB layout, such as `"de,us"`. Empty: `XKB_DEFAULT_LAYOUT`, otherwise `us`. |
| `kb-variant` | `""` | XKB variant. |
| `kb-options` | `""` | XKB options, such as `"caps:escape"`. |
| `kb-model` | `""` | XKB keyboard model. |
| `repeat-rate` | `30` | Repeats per second of a held key, 0 to 200. |
| `repeat-delay` | `400` | Milliseconds before repeating starts, 0 to 10000. |
| `numlock` | `true` | Num Lock on at start. |
| `pointer-speed` | `0.0` | -1.0 (slow) to 1.0 (fast). |
| `accel-profile` | `""` | `"flat"`, `"adaptive"`, or empty for the device's default. |
| `natural-scroll` | `false` | Reverse scrolling for mice. |
| `scroll-factor` | `1.0` | Multiplies scroll distance, 0.01 to 20. |
| `touchpad-tap` | `true` | Tap to click. |
| `touchpad-natural-scroll` | `true` | Reverse scrolling for touchpads. |
| `touchpad-disable-while-typing` | `true` | Ignore the touchpad while typing. |
| `cursor-theme` | `"default"` | Cursor theme name. |
| `cursor-size` | `24` | Cursor size in pixels, 8 to 256. |

```toml
[input]
kb-layout = "de,us"
kb-variant = "nodeadkeys,"
kb-options = "grp:alt_shift_toggle"
kb-model = "pc105"
repeat-rate = 40
repeat-delay = 250
numlock = false
pointer-speed = -0.2
accel-profile = "flat"
natural-scroll = true
scroll-factor = 1.5
touchpad-tap = false
touchpad-natural-scroll = false
touchpad-disable-while-typing = false
cursor-theme = "Adwaita"
cursor-size = 32
```

## [output."NAME"]

One table per screen. `NAME` is the connector (`DP-1`) or a part of the
description (maker, model, serial). `aerolith-wm msg outputs` lists both.

| Key | Default | Meaning |
|---|---|---|
| `enabled` | `true` | `false` turns the screen off. |
| `mode` | best mode | `"3840x2160"` or `"3840x2160@144"`. |
| `scale` | from pixel density | 0.5 to 8.0. |
| `position` | right of the previous screen | `"x,y"`. |
| `rotate` | `0` | 0, 90, 180 or 270. |
| `flipped` | `false` | Mirror the picture. |
| `vrr` | `"fullscreen"` | Variable refresh: `"off"`, `"fullscreen"` (only while a window is fullscreen) or `"on"`. |
| `oled` | `false` | Black background and darker panels. |
| `bar` | `true` | Show the bar on this screen. |
| `workspaces` | `[]` | Workspace numbers that belong to this screen. |

```toml
[output."DP-1"]
enabled = true
mode = "3840x2160@144"
scale = 1.5
position = "0,0"
rotate = 0
flipped = false
vrr = "fullscreen"
oled = true
bar = true
workspaces = [1, 2, 3]
```

## [theme]

| Key | Default | Meaning |
|---|---|---|
| `scheme` | `"limb"` | `limb`, `bathyal`, `corona`, `cinder`, `ferrite`, `iris`, `argent`, `lichen`, `helios`, `umbra`, `vellum`, `glacial`. An unknown name gives `limb`. |
| `motion` | `"full"` | `"full"`: windows move and fade in. `"reduced"`: fade in only. `"off"`: neither. |
| `density` | `"standard"` | `"compact"`, `"standard"` or `"comfortable"`. |
| `text-size` | `100` | 100, 112, 125 or 150 percent. |
| `font-sans` | `"Inter"` | Font for text. |
| `font-mono` | `"JetBrains Mono"` | Font for numbers and code. |

```toml
[theme]
scheme = "iris"
motion = "reduced"
density = "compact"
text-size = 125
font-sans = "Inter"
font-mono = "JetBrains Mono"
```

### [theme.palette]

Replaces single colours of the scheme, as `"#rrggbb"`. Empty by default. Roles:
`background`, `surface`, `surface2`, `grid`, `text`, `dim`, `signal`, `link`,
`caution`, `critical`. Any other name is reported like an unknown setting.
`nominal` is accepted too, but nothing on screen uses it at the moment.

```toml
[theme.palette]
signal = "#ff8800"
background = "#000000"
```

## [bar]

| Key | Default | Meaning |
|---|---|---|
| `enabled` | `true` | Show the bar. |
| `edge` | `"top"` | `"top"` or `"bottom"`. |
| `window-title` | `true` | Title of the focused window. |
| `media` | `true` | Now playing. |
| `audio` | `true` | Volume. |
| `network` | `true` | Network. |
| `bluetooth` | `true` | Bluetooth. |
| `battery` | `true` | Battery. |
| `telemetry` | `false` | CPU and memory. Off because it needs a timer. |
| `clock-24h` | `true` | 24-hour clock. |
| `seconds` | `false` | Seconds in the clock. Wakes up every second. |

```toml
[bar]
enabled = true
edge = "bottom"
window-title = false
media = false
audio = true
network = true
bluetooth = false
battery = false
telemetry = true
clock-24h = false
seconds = true
```

## [desktop]

| Key | Default | Meaning |
|---|---|---|
| `enabled` | `true` | Draw the AEROLITH desktop behind windows. |
| `wallpaper` | `""` | PNG or JPEG shown instead of the plain background. |
| `apps` | `[]` | Pinned application ids. Empty: the list is chosen for you. |

```toml
[desktop]
enabled = true
wallpaper = "~/Pictures/earth.png"
apps = ["org.mozilla.firefox", "foot"]
```

## [gaming]

| Key | Default | Meaning |
|---|---|---|
| `direct-scanout` | `true` | Show a fullscreen window's buffer directly, without compositing, where the hardware allows. |
| `quiet-fullscreen` | `true` | No notification popups while a window is fullscreen. Critical ones still show. |

```toml
[gaming]
direct-scanout = false
quiet-fullscreen = false
```

## [idle]

Seconds without input, 0 to 604800. 0 turns a step off. Applications can hold
these off (video players do).

| Key | Default | Meaning |
|---|---|---|
| `lock-after` | `600` | Lock the screen. |
| `displays-off-after` | `660` | Turn the displays off. |
| `suspend-after` | `0` | Suspend. |
| `lock-before-sleep` | `true` | Lock before the computer sleeps. |

```toml
[idle]
lock-after = 300
displays-off-after = 330
suspend-after = 3600
lock-before-sleep = true
```

## [notifications]

| Key | Default | Meaning |
|---|---|---|
| `enabled` | `true` | Run the built-in notification server. Changes need a new session. |
| `timeout-ms` | `6000` | How long a popup stays, 0 to 3600000. At present this only affects AEROLITH's own messages (at least 8 seconds), not those of applications. |

```toml
[notifications]
enabled = false
timeout-ms = 10000
```

## [env]

Variables for programs started by AEROLITH. Empty by default. Programs that are
already running keep their old values.

```toml
[env]
MOZ_ENABLE_WAYLAND = "1"
```

## [workspace-names]

A name shown instead of a number. Empty by default.

```toml
[workspace-names]
1 = "web"
2 = "code"
```

## [[rule]]

Window rules. Each needs an `app-id` or a `title`. `*` matches any text, and
case does not matter. All matching rules apply; later ones win.
`aerolith-wm msg windows` shows ids and titles.

| Key | Default | Meaning |
|---|---|---|
| `app-id` | any | Application id to match. |
| `title` | any | Window title to match. |
| `workspace` | current | Open on this workspace, 1 to 1000. |
| `floating` | chosen by the window | Float or tile. |
| `size` | chosen by the window | `"1200x800"`, for floating windows. |
| `fullscreen` | chosen by the window | Open fullscreen or not. |
| `parked` | `false` | Open hidden in the hatch. |
| `no-focus` | `false` | Do not give it the keyboard. |

```toml
[[rule]]
app-id = "steam_app_*"
workspace = 5
fullscreen = true

[[rule]]
app-id = "org.pulseaudio.pavucontrol"
title = "*"
floating = true
size = "900x600"
parked = false
no-focus = true
```

## [binds]

`"keys" = "action"`. Modifiers are `Super`, `Ctrl`, `Alt`, `Shift`. The key is
an XKB key name, a digit, `MouseLeft`, `MouseRight`, `MouseMiddle`,
`MouseBack`, `MouseForward`, `WheelUp`, `WheelDown`, `VolumeUp`, `VolumeDown`,
`Mute`, `MicMute`, `BrightnessUp`, `BrightnessDown`, `Play`, `Next`,
`Previous` or `Print`. `"Super"` alone means pressing and releasing it.

Your entries are added to the defaults and replace the default for the same
keys. `"none"` removes a default. The long form
`{ do = "...", repeat = true, locked = true }` repeats while held, or works on
the lock screen. On the lock screen only sound, brightness, media, suspend,
reboot, power off, displays off, VT switching and lock are carried out.

```toml
[binds]
"Super+B" = "spawn firefox"
"Super+C" = "none"
"Super+Equal" = { do = "volume +5", repeat = true, locked = true }
"Super+MouseMiddle" = "close-window"
```

### Actions

The same words work in `aerolith-wm msg`.

| Action | What it does |
|---|---|
| `spawn COMMAND` | Run a command line with `sh -c`. |
| `launch-app ID` | Start an application by desktop entry id. |
| `close-window` (or `close`), `close-window-by-id N`, `focus-window N` | Close or focus a window. |
| `focus left\|right\|up\|down`, `focus-next`, `focus-previous`, `focus-last` | Move the focus. |
| `move left\|right\|up\|down` | Move the window. |
| `resize-width +5`, `resize-height -5` | Resize, in percent of the screen. |
| `toggle-floating`, `toggle-fullscreen`, `toggle-maximize`, `toggle-split`, `cycle-layout` | Change how windows are arranged. |
| `workspace N`, `workspace-next`, `workspace-previous`, `workspace-last` | Show a workspace. |
| `move-to-workspace N`, `take-to-workspace N` | Send the window there, and stay or follow. |
| `focus-output DIR`, `move-to-output DIR` | Other screens. |
| `toggle-hatch`, `park-window` | The hatch holds windows you put away. |
| `panel launcher\|overview\|system\|controls\|notifications\|session\|settings\|help`, `close-panel` | Open or close a panel. |
| `dismiss-notifications`, `activate-notification N`, `dismiss-notification N`, `invoke-notification N KEY`, `toggle-do-not-disturb` | Notifications. |
| `volume +5`, `set-volume N`, `toggle-mute`, `toggle-mic-mute`, `set-audio-output N` | Sound. |
| `brightness -5`, `set-brightness N` | Built-in display backlight. |
| `media-play-pause`, `media-next`, `media-previous` | Media players. |
| `toggle-wifi`, `toggle-bluetooth`, `connect-wifi NAME`, `toggle-bluetooth-device ADDRESS` | Network and Bluetooth. |
| `screenshot`, `screenshot-window`, `screenshot-region` | Screenshots. |
| `lock`, `suspend`, `reboot`, `power-off`, `quit`, `displays-off` | Session. |
| `set-scheme NAME`, `set-config KEY VALUE` | Change a setting and save it, for example `set-config theme.motion off`. |
| `reload-config` | Read the file again. |
| `switch-vt N` | Switch virtual terminal. |
| `none` | Nothing. |

The default bindings are listed, commented out, at the end of the example file,
and on screen with Super+F1.
