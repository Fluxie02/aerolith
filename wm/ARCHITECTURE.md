# AEROLITH compositor

One process, three kinds of thread:

| Thread | Does | Never |
|---|---|---|
| main | Wayland, input, layout, rendering, IPC. A calloop loop | waits: no D-Bus, no subprocess wait, no painting, no file scan |
| painter | turns a snapshot of the shell model into tiles of pixels; a few helpers for a large picture | touches Wayland or GL |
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
the painter. The painter returns the tiles that differ from its last picture,
and the hit areas; the main thread copies them into a texture and queues a
redraw. Clicks look up the hit area's `Action`; keys,
the launcher and IPC produce the same `Action`s, handled in one place.

## Shell pictures

The painter keeps the list of drawing operations of each picture, not its
pixels. It compares lists, draws only the areas that differ (in tiles of at
most 2 MB) and forgets the pixels. The texture is the only copy. A large new
picture goes to the GPU in parts of about 3 MB, one per turn of the loop, and is
shown when it is complete, so neither a frame nor input waits for it.

## When a frame is drawn

`pacing.rs` holds a frame back until there is just enough time left before the
display takes it: what drawing took of late, plus a margin that grows when a
frame is late and is carefully reduced again. Input and client pictures that
arrive in the meantime are still in it. A frame is drawn at once after a pause,
with variable refresh, in a window, and when drawing takes most of a refresh.

With variable refresh the pointer alone causes no frames while a window draws:
it waits for the window's next one, and that one waits for nothing.

Windows out of view, or under the lock or dark displays, get a frame callback
once per second if they ask. Whatever takes windows out of view calls
`arm_hidden_frames`, because they may have asked before.

Client pictures are given to the GPU when they arrive, so that little is left
to do at that moment. `AEROLITH_PACING=off` draws at once always, to measure
the difference; `aerolith-wm msg stats` has `frames_late` and `frame_lead_us`.
On a real display the main thread has a raised priority (`priority.rs`).

The headless backend plays a display with fixed refresh moments, so all of this
runs in the tests too.

## Invariants

1. Nothing scheduled means nothing runs: no redraw without damage or a pending
   frame callback, no timer while nothing visible depends on it.
   System load is sampled only for what is in view (`Watch`).
2. The painter is asynchronous. A frame shows the last finished shell picture
   and never waits for the next one.
3. A fullscreen window's output shows only that window, overlays that are
   really present, and the cursor. Shell pictures of that output are dropped.
4. Exactly one place computes geometry (`layout`), and one applies it to
   windows (`Aerolith::apply_layout`).
5. While locked, no client surface is drawn or gets input. The lock is
   compositor state: a crashed painter or services thread cannot unlock it.
6. A panic in the painter or the services thread is caught, logged and
   reported on screen. It does not end the session.
