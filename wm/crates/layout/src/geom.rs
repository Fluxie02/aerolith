//! Rectangle arithmetic: floating placement and direction search.

use aerolith_types::{Direction, Rect};

/// How much of a floating window's top stays on screen.
pub(crate) const REACH: i32 = 64;

/// Keeps a floating rectangle grabbable inside `usable`.
pub(crate) fn reachable(r: Rect, usable: Rect) -> Rect {
    let w = r.w.clamp(1, 1 << 20);
    let h = r.h.clamp(1, 1 << 20);
    let kx = REACH.min(w).min(usable.w).max(1);
    let ky = REACH.min(h).min(usable.h).max(1);
    let x = r.x.clamp(usable.x - w + kx, usable.right() - kx);
    let y = r.y.clamp(usable.y, usable.bottom() - ky);
    Rect::new(x, y, w, h)
}

/// A rectangle of `size` centred on `over`, no larger than `usable`.
pub(crate) fn centred(size: (i32, i32), over: Rect, usable: Rect) -> Rect {
    let w = size.0.clamp(1, usable.w.max(1));
    let h = size.1.clamp(1, usable.h.max(1));
    let (cx, cy) = over.center();
    let x = (cx - w / 2).clamp(usable.x, (usable.right() - w).max(usable.x));
    let y = (cy - h / 2).clamp(usable.y, (usable.bottom() - h).max(usable.y));
    Rect::new(x, y, w, h)
}

/// Carries a rectangle placed inside `from` over to `to`, keeping its relative
/// centre.
pub(crate) fn transfer(r: Rect, from: Rect, to: Rect) -> Rect {
    if from == to {
        return reachable(r, to);
    }
    let w = r.w.min(to.w.max(1));
    let h = r.h.min(to.h.max(1));
    let scale = |c: i32, o: i32, len: i32, to_o: i32, to_len: i32| {
        to_o + (i64::from(c - o) * i64::from(to_len) / i64::from(len.max(1))) as i32
    };
    let (cx, cy) = r.center();
    let cx = scale(cx, from.x, from.w, to.x, to.w);
    let cy = scale(cy, from.y, from.h, to.y, to.h);
    reachable(Rect::new(cx - w / 2, cy - h / 2, w, h), to)
}

/// How good `to` is as a neighbour of `from` in `dir`; smaller is better.
/// `None` when it does not lie that way. The first part is set when the two do
/// not overlap sideways, the second is the distance.
pub(crate) fn score(from: Rect, to: Rect, dir: Direction) -> Option<(bool, i32)> {
    let (fx, fy) = from.center();
    let (tx, ty) = to.center();
    let horizontal = matches!(dir, Direction::Left | Direction::Right);
    let (ahead, gap) = match dir {
        Direction::Left => (tx < fx, from.x - to.right()),
        Direction::Right => (tx > fx, to.x - from.right()),
        Direction::Up => (ty < fy, from.y - to.bottom()),
        Direction::Down => (ty > fy, to.y - from.bottom()),
    };
    let overlap = if horizontal {
        from.y < to.bottom() && to.y < from.bottom()
    } else {
        from.x < to.right() && to.x < from.right()
    };
    ahead.then_some((!overlap, gap.max(0)))
}
