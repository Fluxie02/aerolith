# AEROLITH compositor

One process, three kinds of thread:

| Thread | Does | Never |
|---|---|---|
| main | Wayland, input, layout, rendering, IPC. A calloop loop | waits: no D-Bus, no subprocess wait, no painting, no file scan |
| painter | turns a snapshot of the shell model into pixel buffers | touches Wayland or GL |
| services | audio, D-Bus, sysfs, desktop entries. May block | calls into the compositor; it only sends `ServiceEvent`s |

## Crates

| Crate | What | Depends on |
|---|---|---|
| `types` | `Action`, IPC messages, service state | - |
| `config` | `aerolith.toml`: schema, defaults, validation, saving one key | types |
| `layout` | Workspaces, tiling, floating, fullscreen, hatch, focus order. Pure | types |
| `services` | The services thread | types |
| `shell` | Model, theme, drawing on the CPU, panel state and keys. Pure apart from fonts and icons | types, config |
| `aerolith` | The compositor and the `aerolith-wm` command | all |

## Data flow

Input or a service event changes state on the main thread. State changes mark
outputs dirty and, if the shell shows that state, build a `Model` snapshot for
the painter. The painter returns buffers with their hit areas; the main thread
uploads them and queues a redraw. Clicks look up the hit area's `Action`; keys,
the launcher and IPC produce the same `Action`s, handled in one place.

## Invariants

1. Nothing scheduled means nothing runs: no redraw without damage or a pending
   frame callback, no timer while nothing visible depends on it.
2. The painter is asynchronous. A frame shows the last finished shell buffer
   and never waits for the next one.
3. A fullscreen window's output shows only that window, overlays that are
   really present, and the cursor. Shell buffers of that output are dropped.
4. Exactly one place computes geometry (`layout`), and one applies it to
   windows (`Aerolith::apply_layout`).
5. While locked, no client surface is drawn or gets input. The lock is
   compositor state: a crashed painter or services thread cannot unlock it.
6. A panic in the painter or the services thread is caught, logged and
   reported on screen. It does not end the session.
