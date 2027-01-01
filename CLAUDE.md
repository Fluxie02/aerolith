# AEROLITH: instructions for Claude Code

AEROLITH is a standalone Wayland compositor and desktop for Arch/CachyOS,
written in Rust on Smithay. One process: window management, bar, desktop,
launcher, notifications, OSD and lock screen. No Quickshell, no Hyprland.

| Path | What it is |
|---|---|
| `wm/` | **The product.** Cargo workspace; map and invariants in `wm/ARCHITECTURE.md` |
| `shell/`, `installer/`, `ai-bridge/`, `tests/`, `tools/headless/` | The former Quickshell shell for Hyprland. Frozen: fix only what the owner reports. Its docs: `ARCHITECTURE.md`, `ROADMAP.md` |
| `docs/design/` | Approved visual identity. The images are the reference; do not read the folder wholesale (240 MB) |

## Goals, in order

1. **Performance.** Idle means zero wakeups. Input and frames never wait for
   shell drawing, D-Bus, disk or a subprocess. A fullscreen game gets direct
   scanout and the shell frees its buffers.
2. **A daily-usable window manager.** Predictable keys, sane defaults, X11
   apps, screen sharing, screenshots, lock, multi-monitor. If a feature does
   nothing for the user, leave it out.
3. **Its own look.** Dark instrument panel, square geometry, Spectra schemes.
   Every label and number on screen must mean something to the user.

## Who does what

The lead session (Opus 5.6) owns architecture, anything in "Failure-prone"
below, integration and the final result. Large, well-specified writing goes to
the `bulk-writer` agent (Sonnet 5.6): a new widget, a service, config keys,
parsers, tests, docs, ports, renames.

Failure-prone, so the lead writes it: `wm/crates/aerolith/src/backend/`,
rendering and frame scheduling, focus and grabs, the lock, explicit sync,
unsafe code, anything that can lose the user's session.

Delegating well:
- Fix the interface first (types in `wm/crates/types`), then hand over one
  crate or module per agent, with disjoint files. Parallel agents are fine then.
- Say what to build, the files, the interface, and the command that proves it.
  Leave out how; Sonnet 5.6 does not need step-by-step instructions.
- Verification: the writer runs its own tests. The lead reads Sonnet's diff
  once for wrong assumptions and runs the integration test. Do not add a
  separate verifier per step, and do not re-review the lead's own code.

Codex (Astra for new visual design, Sol for coding) is optional, through the
`codex-bridge` MCP server when it is connected and logged in. New visual
*direction* is Astra's or the owner's to decide; implementing the approved
identity is not, and never waits for Codex. `.ai_sync_hub.json` is 750 KB of
history from that workflow: never read it into context, and use
`tools/agent-sync/agent_sync.py status` if a Codex job is running.

## Commands

```bash
tools/wm/deps.sh                       # build dependencies (Arch or Ubuntu)
cd wm && cargo test --workspace        # unit tests
cargo clippy --workspace --all-targets -- -D warnings
wm/tests/headless.sh                   # real clients against the real compositor, no GPU needed
cargo run --release -p aerolith-wm -- --nested   # in a window on another desktop
```

## Rules

- Measure performance claims, and say on what. Software rendering here proves
  CPU cost and wakeups, not GPU frame pacing or scanout; those need the
  owner's PC (4K, scale 1.5, NVIDIA).
- No polling. A timer needs a reason in a comment and must stop when unseen.
- Nothing from a client (titles, app ids, notifications) is trusted: no markup,
  no unbounded size, no panic.
- The lock fails closed.
- A bad config never prevents login: keep the last good one or the defaults,
  and show the error on screen.
- Text the user sees is plain English and says what happens.
