use aerolith_layout::*;
use aerolith_types::{Direction, Rect, WindowId};

const AREA: Rect = Rect::new(0, 0, 1920, 1080);
const USABLE: Rect = Rect::new(0, 30, 1920, 1050);
const SECOND: Rect = Rect::new(1920, 0, 1280, 720);

fn options() -> Options {
    Options {
        kind: LayoutKind::Dwindle,
        inner_gap: 7,
        outer_gap: 11,
        smart_gaps: false,
        persistent: 0,
        pinned: Vec::new(),
    }
}

fn one() -> Layout {
    let mut l = Layout::new(options());
    l.add_output("A", AREA, USABLE);
    l
}

fn two() -> Layout {
    let mut l = one();
    l.add_output("B", SECOND, SECOND);
    l
}

fn add(l: &mut Layout, id: WindowId) {
    l.insert(id, Insert::default());
}

fn floating() -> Insert {
    Insert {
        floating: true,
        size: Some((400, 300)),
        ..Insert::default()
    }
}

fn shown(l: &Layout, output: usize) -> Vec<WindowId> {
    l.arrange()[output].windows.iter().map(|p| p.id).collect()
}

fn rect(l: &Layout, id: WindowId) -> Rect {
    l.rect_of(id).unwrap()
}

#[test]
fn dwindle_covers_the_usable_area_and_keeps_split_direction() {
    let mut l = one();
    add(&mut l, 1);
    add(&mut l, 2);
    add(&mut l, 3);
    let (a, b, c) = (rect(&l, 1), rect(&l, 2), rect(&l, 3));
    let inner = USABLE.inset(11);
    assert_eq!((a.x, a.y, a.h), (inner.x, inner.y, inner.h));
    assert_eq!(b.x, a.right() + 7);
    assert_eq!(b.right(), inner.right());
    assert_eq!(c.y, b.bottom() + 7);
    assert_eq!(c.bottom(), inner.bottom());
    l.toggle_split();
    let (b, c) = (rect(&l, 2), rect(&l, 3));
    assert_eq!(c.x, b.right() + 7);
    l.remove(3);
    assert_eq!(rect(&l, 2).bottom(), inner.bottom());
    assert_eq!(l.focused(), Some(2));
}

#[test]
fn smart_gaps_single_window_and_maximized() {
    let mut l = Layout::new(Options {
        smart_gaps: true,
        ..options()
    });
    l.add_output("A", AREA, USABLE);
    add(&mut l, 1);
    assert_eq!(rect(&l, 1), USABLE);
    assert!(!l.arrange()[0].windows[0].border);
    add(&mut l, 2);
    assert!(l.arrange()[0].windows[0].border);
    l.set_fullscreen(2, Some(FullscreenKind::Maximized));
    assert_eq!(rect(&l, 2), USABLE);
    assert_eq!(l.arrange()[0].fullscreen, None);
}

#[test]
fn fullscreen_hides_new_tiles_and_shows_dialogs() {
    let mut l = one();
    add(&mut l, 1);
    add(&mut l, 2);
    l.set_fullscreen(2, Some(FullscreenKind::Full));
    add(&mut l, 3);
    assert_eq!(l.focused(), Some(2));
    assert_eq!(shown(&l, 0), [2]);
    l.insert(
        4,
        Insert {
            parent: Some(2),
            ..floating()
        },
    );
    assert_eq!(shown(&l, 0), [2, 4]);
    assert_eq!(l.focused(), Some(4));
    l.remove(4);
    assert_eq!(l.focused(), Some(2));
    l.focus(1);
    assert_eq!(l.fullscreen(2), None);
    assert_eq!(shown(&l, 0).len(), 3);
}

#[test]
fn floating_stacks_and_fullscreen_restores_its_rect() {
    let mut l = one();
    add(&mut l, 1);
    l.insert(2, floating());
    l.insert(3, floating());
    assert_eq!(shown(&l, 0), [1, 2, 3]);
    l.focus(2);
    assert_eq!(shown(&l, 0), [1, 3, 2]);
    let before = rect(&l, 2);
    l.set_fullscreen(2, Some(FullscreenKind::Full));
    assert_eq!(rect(&l, 2), AREA);
    assert_eq!(shown(&l, 0), [2]);
    l.set_fullscreen(2, None);
    assert_eq!(rect(&l, 2), before);
}

#[test]
fn focus_history_per_workspace_and_global() {
    let mut l = one();
    add(&mut l, 1);
    add(&mut l, 2);
    add(&mut l, 3);
    l.focus(1);
    l.focus(3);
    l.remove(3);
    assert_eq!(l.focused(), Some(1));
    l.show_workspace(4);
    add(&mut l, 9);
    l.focus_last();
    assert_eq!(l.focused(), Some(1));
    l.focus_last();
    assert_eq!(l.focused(), Some(9));
    l.show_last_workspace();
    assert_eq!(l.focused(), Some(1));
}

#[test]
fn direction_move_and_resize() {
    let mut l = two();
    add(&mut l, 1);
    add(&mut l, 2);
    l.focus_direction(Direction::Left);
    assert_eq!(l.focused(), Some(1));
    let left = rect(&l, 1);
    l.move_direction(Direction::Right);
    assert_eq!(rect(&l, 2), left);
    let before = rect(&l, 1).w;
    l.resize_focused(-10, 0);
    let shrunk = rect(&l, 1).w;
    assert!((before - shrunk - 192).abs() <= 1);
    // Dragging its left edge to the right shrinks it further.
    l.resize_by(1, 100, 0, true, false);
    assert!((shrunk - rect(&l, 1).w - 100).abs() <= 1);
    // At the right edge it crosses to the next monitor and keeps the focus.
    l.move_direction(Direction::Right);
    assert_eq!(l.focused(), Some(1));
    assert_eq!(l.focused_output(), Some("B"));
    l.focus_direction(Direction::Left);
    assert_eq!(l.focused(), Some(2));
}

#[test]
fn master_layout_and_cycle() {
    let mut l = one();
    for id in 1..=4 {
        add(&mut l, id);
    }
    l.cycle_layout();
    let inner = USABLE.inset(11);
    assert_eq!(rect(&l, 1).h, inner.h);
    assert_eq!(rect(&l, 2).x, rect(&l, 4).x);
    assert_eq!(rect(&l, 4).bottom(), inner.bottom());
    assert_eq!(rect(&l, 2).y, inner.y);
}

#[test]
fn workspaces_stay_on_their_output_and_return_after_replug() {
    let mut l = two();
    add(&mut l, 1);
    l.focus_output("B");
    add(&mut l, 2);
    assert_eq!(l.workspace_of(2), Some(2));
    l.show_workspace(1);
    assert_eq!(l.focused_output(), Some("A"));
    assert_eq!(l.arrange()[1].workspace, 2);
    l.remove_output("B");
    assert_eq!(l.focused(), Some(1));
    l.show_workspace(2);
    assert_eq!(l.focused(), Some(2));
    l.add_output("B", SECOND, SECOND);
    assert_eq!(l.arrange()[1].workspace, 2);
    assert_ne!(l.arrange()[0].workspace, 2);
}

#[test]
fn all_monitors_off_and_back() {
    let mut l = two();
    add(&mut l, 1);
    l.remove_output("A");
    l.remove_output("B");
    assert_eq!(l.focused(), None);
    assert!(l.arrange().is_empty());
    add(&mut l, 2);
    l.add_output("A", AREA, USABLE);
    assert!(shown(&l, 0).contains(&1));
    assert!(l.focused().is_some());
}

#[test]
fn pinned_workspace_goes_to_its_output() {
    let mut l = Layout::new(Options {
        pinned: vec![(5, "B".into())],
        ..options()
    });
    l.add_output("A", AREA, USABLE);
    l.add_output("B", SECOND, SECOND);
    assert_eq!(l.arrange()[1].workspace, 5);
}

#[test]
fn floating_stays_reachable_on_a_smaller_output() {
    let mut l = two();
    l.insert(1, floating());
    l.set_floating_rect(1, Rect::new(1700, 900, 400, 300));
    l.remove_output("A");
    let r = rect(&l, 1);
    assert!(r.x <= SECOND.right() - 64 && r.right() >= SECOND.x + 64);
    assert!(r.y >= SECOND.y && r.y <= SECOND.bottom() - 64);
    l.set_floating_rect(1, Rect::new(-9000, -9000, 400, 300));
    let r = rect(&l, 1);
    assert_eq!((r.right(), r.y), (SECOND.x + 64, SECOND.y));
}

#[test]
fn floating_dragged_across_outputs_changes_workspace() {
    let mut l = two();
    l.insert(1, floating());
    l.set_floating_rect(1, Rect::new(2100, 100, 400, 300));
    assert_eq!(l.workspace_of(1), Some(2));
    assert_eq!(l.focused_output(), Some("B"));
    assert_eq!(rect(&l, 1), Rect::new(2100, 100, 400, 300));
}

#[test]
fn hatch_parks_shows_and_returns_focus() {
    let mut l = one();
    add(&mut l, 1);
    add(&mut l, 2);
    l.toggle_parked(2);
    assert_eq!(l.workspace_of(2), None);
    assert_eq!(l.focused(), Some(1));
    assert_eq!(shown(&l, 0), [1]);
    l.toggle_hatch();
    assert_eq!(l.focused(), Some(2));
    let r = rect(&l, 2);
    assert_eq!(r.w, USABLE.w * 4 / 5);
    assert!(l.arrange()[0].windows.last().unwrap().hatch);
    l.toggle_hatch();
    assert_eq!(l.focused(), Some(1));
    l.toggle_hatch();
    l.toggle_parked(2);
    assert!(!l.hatch_open());
    assert_eq!(l.workspace_of(2), Some(1));
    assert_eq!(l.focused(), Some(2));
}

#[test]
fn move_to_workspace_with_and_without_following() {
    let mut l = one();
    add(&mut l, 1);
    add(&mut l, 2);
    l.move_to_workspace(2, 3, false);
    assert_eq!(l.focused(), Some(1));
    l.move_to_workspace(1, 3, true);
    assert_eq!(l.focused(), Some(1));
    assert_eq!(shown(&l, 0).len(), 2);
    let ids: Vec<u32> = l.workspaces().iter().map(|w| w.id).collect();
    assert_eq!(ids, [3]);
    l.show_workspace_step(true);
    assert_eq!(l.arrange()[0].workspace, 4);
    l.show_workspace_step(true);
    assert_eq!(l.arrange()[0].workspace, 3);
}

#[test]
fn drop_at_swaps_tiles() {
    let mut l = one();
    add(&mut l, 1);
    add(&mut l, 2);
    let (a, b) = (rect(&l, 1), rect(&l, 2));
    l.drop_at(2, f64::from(a.x + 5), f64::from(a.y + 5));
    assert_eq!((rect(&l, 1), rect(&l, 2)), (b, a));
}

#[test]
fn unknown_ids_are_ignored() {
    let mut l = one();
    l.focus(7);
    l.remove(7);
    l.toggle_floating(7);
    l.set_fullscreen(7, Some(FullscreenKind::Full));
    l.move_to_workspace(7, 2, true);
    l.toggle_parked(7);
    l.remove_output("nope");
    l.focus_output("nope");
    assert_eq!(l.rect_of(7), None);
    assert!(!l.contains(7));
}

#[test]
fn dragging_an_outer_edge_moves_the_inner_one() {
    let mut l = one();
    add(&mut l, 1);
    add(&mut l, 2);
    let (a, b) = (rect(&l, 1).w, rect(&l, 2).w);
    // Window 1 touches the left side of the screen, window 2 the right side.
    l.resize_by(1, 60, 0, true, false);
    assert!((rect(&l, 1).w - a - 60).abs() <= 1);
    l.resize_by(2, -60, 0, false, false);
    assert!((rect(&l, 2).w - b).abs() <= 1);
}
