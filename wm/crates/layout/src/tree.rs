//! The binary split tree of one workspace.

use aerolith_types::{Rect, WindowId};

pub(crate) const MIN_RATIO: f64 = 0.1;
pub(crate) const MAX_RATIO: f64 = 0.9;

#[derive(Debug, Clone)]
pub(crate) enum Node {
    Leaf(WindowId),
    Split(Box<Split>),
}

#[derive(Debug, Clone)]
pub(crate) struct Split {
    /// Children side by side (else one above the other).
    pub horizontal: bool,
    /// Share of the first (left or top) child.
    pub ratio: f64,
    pub a: Node,
    pub b: Node,
}

/// Cuts `area` in two with `gap` between, covering it exactly. A side that
/// cannot be cut is cut the other way instead, so tiles stay apart.
pub(crate) fn split_rect(area: Rect, horizontal: bool, ratio: f64, gap: i32) -> (Rect, Rect) {
    let extent = |h: bool| if h { area.w } else { area.h };
    let horizontal = if extent(horizontal) < 2 && extent(!horizontal) >= 2 {
        !horizontal
    } else {
        horizontal
    };
    let total = extent(horizontal);
    if total < 2 {
        return (area, area);
    }
    let gap = gap.clamp(0, total - 2);
    let avail = total - gap;
    let first = ((f64::from(avail) * ratio).round() as i32).clamp(1, avail - 1);
    let second = avail - first;
    if horizontal {
        (
            Rect::new(area.x, area.y, first, area.h),
            Rect::new(area.x + first + gap, area.y, second, area.h),
        )
    } else {
        (
            Rect::new(area.x, area.y, area.w, first),
            Rect::new(area.x, area.y + first + gap, area.w, second),
        )
    }
}

impl Node {
    /// Calls `f` for every window, in layout order.
    pub fn leaves(&self, f: &mut impl FnMut(WindowId)) {
        match self {
            Node::Leaf(id) => f(*id),
            Node::Split(s) => {
                s.a.leaves(f);
                s.b.leaves(f);
            }
        }
    }

    pub fn first(&self) -> WindowId {
        match self {
            Node::Leaf(id) => *id,
            Node::Split(s) => s.a.first(),
        }
    }

    pub fn last(&self) -> WindowId {
        match self {
            Node::Leaf(id) => *id,
            Node::Split(s) => s.b.last(),
        }
    }

    pub fn contains(&self, id: WindowId) -> bool {
        match self {
            Node::Leaf(l) => *l == id,
            Node::Split(s) => s.a.contains(id) || s.b.contains(id),
        }
    }

    /// Calls `f` with every window and the part of `area` it gets.
    pub fn rects(&self, area: Rect, gap: i32, f: &mut impl FnMut(WindowId, Rect)) {
        match self {
            Node::Leaf(id) => f(*id, area),
            Node::Split(s) => {
                let (a, b) = split_rect(area, s.horizontal, s.ratio, gap);
                s.a.rects(a, gap, f);
                s.b.rects(b, gap, f);
            }
        }
    }

    /// Splits the leaf `target`; `new` goes right or below.
    pub fn split_leaf(&mut self, target: WindowId, new: WindowId, horizontal: bool) -> bool {
        match self {
            Node::Leaf(id) if *id == target => {
                *self = Node::Split(Box::new(Split {
                    horizontal,
                    ratio: 0.5,
                    a: Node::Leaf(target),
                    b: Node::Leaf(new),
                }));
                true
            }
            Node::Leaf(_) => false,
            Node::Split(s) => {
                s.a.split_leaf(target, new, horizontal) || s.b.split_leaf(target, new, horizontal)
            }
        }
    }

    /// The tree without `id`; its sibling takes the space.
    pub fn without(self, id: WindowId) -> Option<Node> {
        match self {
            Node::Leaf(l) => (l != id).then_some(Node::Leaf(l)),
            Node::Split(s) => {
                let Split {
                    horizontal,
                    ratio,
                    a,
                    b,
                } = *s;
                match (a.without(id), b.without(id)) {
                    (Some(a), Some(b)) => Some(Node::Split(Box::new(Split {
                        horizontal,
                        ratio,
                        a,
                        b,
                    }))),
                    (a, b) => a.or(b),
                }
            }
        }
    }

    pub fn swap(&mut self, x: WindowId, y: WindowId) {
        match self {
            Node::Leaf(l) if *l == x => *l = y,
            Node::Leaf(l) if *l == y => *l = x,
            Node::Leaf(_) => {}
            Node::Split(s) => {
                s.a.swap(x, y);
                s.b.swap(x, y);
            }
        }
    }

    /// Flips the split directly above `id`.
    pub fn toggle_split(&mut self, id: WindowId) {
        if let Node::Split(s) = self {
            if matches!(s.a, Node::Leaf(l) if l == id) || matches!(s.b, Node::Leaf(l) if l == id) {
                s.horizontal = !s.horizontal;
            } else {
                s.a.toggle_split(id);
                s.b.toggle_split(id);
            }
        }
    }

    /// Moves the boundary of the nearest split along `horizontal` above `id`
    /// by `delta` pixels. `side`: only splits with `id` in the second child
    /// (`Some(true)`) or first (`Some(false)`); `None` takes either and makes
    /// a positive `delta` grow the window.
    pub fn resize(
        &mut self,
        id: WindowId,
        area: Rect,
        gap: i32,
        horizontal: bool,
        side: Option<bool>,
        delta: i32,
    ) -> bool {
        let Node::Split(s) = self else { return false };
        let second = s.b.contains(id);
        if !second && !s.a.contains(id) {
            return false;
        }
        let (a, b) = split_rect(area, s.horizontal, s.ratio, gap);
        let child = if second {
            s.b.resize(id, b, gap, horizontal, side, delta)
        } else {
            s.a.resize(id, a, gap, horizontal, side, delta)
        };
        if child {
            return true;
        }
        if s.horizontal != horizontal || side.is_some_and(|w| w != second) {
            return false;
        }
        let extent = if horizontal { area.w } else { area.h }.max(1);
        let sign = if side.is_none() && second { -1.0 } else { 1.0 };
        let change = sign * f64::from(delta) / f64::from(extent);
        s.ratio = (s.ratio + change).clamp(MIN_RATIO, MAX_RATIO);
        true
    }
}
