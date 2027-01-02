# aerolith

AEROLITH is a Wayland compositor with its desktop built in, written in Rust on
[Smithay](https://github.com/Smithay/smithay), for Arch Linux and CachyOS.
Window management, bar, desktop, launcher, notifications, volume and brightness
display, and lock screen are one program, `aerolith-wm`. It needs neither
Hyprland nor Quickshell.

## Status

Early (0.2.0). It has been tested with software rendering and **not yet on real
NVIDIA hardware**. Frame pacing, direct scanout, variable refresh and
multi-monitor behaviour on real displays have not been measured. Keep another
desktop or a text console available while you try it.

## Install

Download only the compositor. This is about 2 MB; the whole repository, with
its design pictures, is 1 GB.

```sh
git clone --filter=blob:none --sparse https://github.com/Fluxie02/aerolith.git
cd aerolith
git sparse-checkout set wm tools/wm
```

On Arch or CachyOS, build and install it as a package:

```sh
cd wm/packaging
makepkg -si
```

Without a package (needs the build dependencies, see `tools/wm/deps.sh`):

```sh
wm/packaging/install.sh                 # to /usr/local; sudo only to copy
wm/packaging/uninstall.sh
```

Then log out and choose **AEROLITH** on the login screen, or run
`aerolith-session` on a virtual terminal.

Optional programs: `xwayland-satellite` (X11 programs), `foot` (the default
terminal), `xdg-desktop-portal-gtk` (file dialogs), `xdg-desktop-portal-wlr`
0.8.0 or newer with `grim` and `slurp` (screen sharing and screenshots from
applications).

## Try it in a window

From another desktop, without installing anything:

```sh
cd wm
cargo run --release -p aerolith-wm -- --nested
```

The outer desktop may take the Super key before the nested window sees it.
`aerolith-wm msg` with the nested session's `AEROLITH_SOCKET` works either way;
terminals opened inside it have it set.

## First keys

| Keys | What it does |
|---|---|
| Super (press and release), or Super+Space | Launcher |
| Super+Return | Terminal |
| Super+Q | Close the window |
| Super+arrows or H J K L | Focus; add Shift to move the window |
| Super+1 to 0 | Workspace; add Shift to send the window, Ctrl to go with it |
| Super+Tab | All workspaces |
| Super+F / M / V | Fullscreen / maximize / float |
| Super+S, Super+Shift+S | Open the hatch / park a window in it |
| Super+A, N, I | Controls, notifications, settings |
| Print, Shift+Print, Alt+Print | Screenshot of screen, region, window |
| Super+Shift+X | Lock |
| Super+Escape | Lock, suspend, log out, power |
| Super+F1 | All key bindings |

## Settings

`~/.config/aerolith/aerolith.toml`, all optional, read again when saved. Every
key is described in [wm/docs/CONFIG.md](wm/docs/CONFIG.md).

```sh
aerolith-wm --check-config
```

## Control from a script

```sh
aerolith-wm msg --help
aerolith-wm msg workspace 3          # any action from a key binding
aerolith-wm msg windows              # also: outputs, workspaces, stats, version
aerolith-wm msg capture shot.png
aerolith-wm msg subscribe            # one line per change
```

The socket is `$XDG_RUNTIME_DIR/aerolith-wm.$WAYLAND_DISPLAY.sock`: one JSON
request per line, one JSON answer per line.

## Troubleshooting

**Log.** A login session writes to the journal:

```sh
journalctl -t aerolith -b
```

For more detail set `AEROLITH_LOG=debug` in `~/.profile`.

**Black screen or frozen session.** Press Ctrl+Alt+F3 to go to a text console,
log in, and run `pkill -x aerolith-wm`. Ctrl+Alt+F1 to F12 switch consoles as
long as AEROLITH is still handling input. If it is not, log in from another
machine over SSH, if you have set that up.

**Wrong graphics card.** AEROLITH uses the first card with a monitor on it,
trying the boot card first. To choose one, add this to `~/.profile`
(`ls -l /dev/dri/by-path` shows which is which):

```sh
export AEROLITH_GPU=/dev/dri/card1
```

**"no seat".** Start it from a login screen or a virtual terminal, not from
inside another desktop or over SSH.

**The old shell starts too.** If you installed the Hyprland shell with
`--startup systemd`, its service also starts here:
`systemctl --user disable aerolith.service`.

**Screen sharing does not work.** It needs PipeWire and
`xdg-desktop-portal-wlr` 0.8.0 or newer. Ubuntu 24.04 ships an older version.

## For developers

The map of the code and its rules are in
[wm/ARCHITECTURE.md](wm/ARCHITECTURE.md).

```sh
tools/wm/deps.sh
cd wm
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
tests/headless.sh                    # real clients, no GPU needed
```

## The Hyprland version

The earlier AEROLITH, a Quickshell shell for Hyprland, is still in this
repository (`shell/`, `installer/`, `./install.sh`). It only gets fixes for
reported problems. See [docs/ALPHA.md](docs/ALPHA.md) to install it,
[docs/CONFIGURATION.md](docs/CONFIGURATION.md) for its settings and
[ARCHITECTURE.md](ARCHITECTURE.md) for its design.

## Licence

GPL-3.0, see [LICENSE](LICENSE).
