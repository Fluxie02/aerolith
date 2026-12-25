//! Random operations, with the invariants checked after every step.

use std::collections::HashSet;

use aerolith_layout::*;
use aerolith_types::{Direction, Rect, WindowId};

struct Lcg(u64);

impl Lcg {
    fn next(&mut self, n: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % n
    }
    fn int(&mut self, lo: i32, hi: i32) -> i32 {
        lo + self.next((hi - lo) as u64) as i32
    }
    fn coin(&mut self) -> bool {
        self.next(2) == 0
    }
}

const NAMES: [&str; 3] = ["A", "B", "C"];
const OUTPUTS: [Rect; 3] = [
    Rect::new(0, 0, 1920, 1080),
    Rect::new(1920, 0, 2560, 1440),
    Rect::new(0, 1440, 1280, 720),
];
const DIRS: [Direction; 4] = [
    Direction::Left,
    Direction::Right,
    Direction::Up,
    Direction::Down,
];
const MAX_WINDOWS: usize = 14;

fn check(l: &Layout, live: &HashSet<WindowId>, outputs: &[usize], step: usize, op: u64) {
    let at = format!("step {step}, op {op}");
    let workspaces = l.workspaces();
    let parked = l.parked();
    let mut seen = HashSet::new();
    for id in workspaces.iter().flat_map(|w| &w.windows).chain(&parked) {
        assert!(seen.insert(*id), "{at}: window {id} is in two places");
    }
    assert_eq!(&seen, live, "{at}: windows lost or left behind");
    for id in live {
        assert!(l.contains(*id), "{at}");
        assert_eq!(l.workspace_of(*id).is_none(), parked.contains(id), "{at}");
    }

    let arranged = l.arrange();
    assert_eq!(arranged.len(), outputs.len(), "{at}");
    let shown_ws: HashSet<_> = arranged.iter().map(|a| a.workspace).collect();
    assert_eq!(shown_ws.len(), arranged.len(), "{at}: shown twice");
    if outputs.is_empty() {
        assert_eq!(l.focused(), None, "{at}");
        return;
    }

    let front = l.focused_output().expect("a focused output");
    let here = arranged
        .iter()
        .find(|a| a.output == front)
        .expect("present");
    let has_windows = workspaces
        .iter()
        .any(|w| w.id == here.workspace && !w.windows.is_empty());
    match l.focused() {
        Some(f) => {
            assert!(live.contains(&f), "{at}: dead window focused");
            assert!(
                here.windows.iter().any(|p| p.id == f && p.focused),
                "{at}: focused window {f} is not visible"
            );
        }
        None => assert!(!has_windows, "{at}: nothing focused"),
    }

    for a in &arranged {
        let index = NAMES.iter().position(|n| *n == a.output).unwrap();
        let usable = usable_of(index);
        let tiles: Vec<&Placed> = a
            .windows
            .iter()
            .filter(|p| !p.floating && p.fullscreen.is_none())
            .collect();
        for (i, p) in tiles.iter().enumerate() {
            let r = p.rect;
            assert!(r.w >= 1 && r.h >= 1, "{at}: empty tile");
            assert!(
                r.x >= usable.x
                    && r.y >= usable.y
                    && r.right() <= usable.right()
                    && r.bottom() <= usable.bottom(),
                "{at}: tile {r:?} outside {usable:?}"
            );
            for q in &tiles[i + 1..] {
                // A 1x1 tile cannot be divided any further.
                let tiny = |r: Rect| r.w == 1 && r.h == 1;
                assert!(
                    p.hatch != q.hatch || tiny(r) || tiny(q.rect) || !r.intersects(&q.rect),
                    "{at}: {r:?} overlaps {:?}",
                    q.rect
                );
            }
        }
        for p in a
            .windows
            .iter()
            .filter(|p| p.floating && p.fullscreen.is_none())
        {
            let r = p.rect;
            assert!(
                r.right() > usable.x
                    && r.x < usable.right()
                    && r.y >= usable.y
                    && r.y < usable.bottom(),
                "{at}: floating {r:?} out of reach on {usable:?}"
            );
        }
    }
}

fn usable_of(i: usize) -> Rect {
    let a = OUTPUTS[i];
    Rect::new(a.x, a.y + 30, a.w, a.h - 30)
}

fn run(seed: u64, steps: usize) {
    let mut rng = Lcg(seed);
    let mut options = Options {
        kind: LayoutKind::Dwindle,
        inner_gap: 5,
        outer_gap: 10,
        smart_gaps: true,
        persistent: 2,
        pinned: vec![(7, "B".into())],
    };
    let mut l = Layout::new(options.clone());
    let mut live: HashSet<WindowId> = HashSet::new();
    let mut outputs: Vec<usize> = Vec::new();
    let mut next_id = 1;

    for step in 0..steps {
        // Mostly a live window, sometimes an unknown one.
        let mut ids: Vec<WindowId> = live.iter().copied().collect();
        ids.sort_unstable();
        ids.push(next_id + 100);
        let id = ids[rng.next(ids.len() as u64) as usize];
        let dir = DIRS[rng.next(4) as usize];
        let ws = rng.next(9) as u32;
        let flag = rng.coin();
        let kind = [
            None,
            Some(FullscreenKind::Full),
            Some(FullscreenKind::Maximized),
        ][rng.next(3) as usize];

        let op = rng.next(36);
        match op {
            0..=3 => {
                if live.len() < MAX_WINDOWS {
                    let insert = Insert {
                        workspace: (rng.next(4) == 0).then_some(ws),
                        floating: rng.next(3) == 0,
                        size: rng.coin().then(|| (rng.int(1, 3000), rng.int(1, 2000))),
                        parent: (rng.next(4) == 0).then_some(id),
                        fullscreen: (rng.next(6) == 0).then_some(kind).flatten(),
                        no_focus: rng.next(5) == 0,
                        parked: rng.next(8) == 0,
                    };
                    l.insert(next_id, insert);
                    live.insert(next_id);
                    next_id += 1;
                }
            }
            4 | 5 => {
                l.remove(id);
                live.remove(&id);
            }
            6 => l.focus(id),
            7 => l.focus_direction(dir),
            8 => l.focus_step(flag),
            9 => l.focus_last(),
            10 => l.move_direction(dir),
            11 => l.resize_focused(rng.int(-60, 60), rng.int(-60, 60)),
            12 => l.resize_by(id, rng.int(-900, 900), rng.int(-900, 900), flag, rng.coin()),
            13 => l.set_floating_rect(
                id,
                Rect::new(
                    rng.int(-3000, 6000),
                    rng.int(-3000, 4000),
                    rng.int(-10, 3000),
                    rng.int(-10, 2000),
                ),
            ),
            14 => l.drop_at(
                id,
                f64::from(rng.int(-100, 4600)),
                f64::from(rng.int(-100, 2300)),
            ),
            15 => l.toggle_floating(id),
            16 => l.set_fullscreen(id, kind),
            17 => l.toggle_split(),
            18 => l.cycle_layout(),
            19 | 20 => l.show_workspace(ws),
            21 => l.show_workspace_step(flag),
            22 => l.show_last_workspace(),
            23 => l.move_to_workspace(id, ws, flag),
            24 => l.move_to_output(id, dir),
            25 | 26 => l.toggle_hatch(),
            27 => l.toggle_parked(id),
            28 => l.focus_output(NAMES[rng.next(3) as usize]),
            29 | 30 => {
                let i = rng.next(3) as usize;
                if !outputs.contains(&i) {
                    outputs.push(i);
                    l.add_output(NAMES[i], OUTPUTS[i], usable_of(i));
                }
            }
            31 => {
                if rng.coin() {
                    let i = rng.next(3) as usize;
                    outputs.retain(|o| *o != i);
                    l.remove_output(NAMES[i]);
                }
            }
            32 => {
                if rng.next(10) == 0 {
                    options.smart_gaps = rng.coin();
                    options.kind = if rng.coin() {
                        LayoutKind::Master
                    } else {
                        LayoutKind::Dwindle
                    };
                    options.pinned = vec![(rng.next(9) as u32, NAMES[rng.next(3) as usize].into())];
                    l.set_options(options.clone());
                }
            }
            _ => {
                let i = rng.next(3) as usize;
                l.set_output_area(NAMES[i], OUTPUTS[i], usable_of(i));
            }
        }
        check(&l, &live, &outputs, step, op);
    }
}

#[test]
fn random_operations_keep_the_invariants() {
    for seed in 0..10 {
        run(seed, 2_000);
    }
}
