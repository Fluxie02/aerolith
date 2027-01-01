# Agent instructions (Codex and others)

Read `CLAUDE.md` first: product, goals, repository map, commands and rules
apply to every agent. In short: `wm/` is the product (Rust, Smithay), the
Quickshell shell is frozen, performance comes first.

- **Astra** decides new visual direction: tokens, layout, type, colour, motion.
  Drawing code is `wm/crates/shell`; render it to images with
  `cargo run -p aerolith-shell --example render -- <dir>` from `wm/`.
  Everything is drawn on the CPU into a buffer and only when its data changed:
  no ambient animation, no per-frame work, no effect that needs a shader.
- **Sol / Terra** take bounded coding tasks with named files.
- Work in your own worktree and branch, touch only the files you were given,
  run `cargo test` for the crate you changed, and report the command and result.
- Do not read `.ai_sync_hub.json` (750 KB of history). Use
  `python tools/agent-sync/agent_sync.py status --json` if you were told to lock files.
