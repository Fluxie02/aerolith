//! Monitors coming, going and being looked at.

use aerolith_types::{Direction, Rect, WorkspaceId};

use crate::geom;
use crate::state::{Layout, Output};

impl Layout {
    /// `area` is the whole output, `usable` what bars leave free. The first
    /// output gets workspace 1; later ones the lowest workspace not visible,
    /// or the ones that were on it before it was unplugged.
    pub fn add_output(&mut self, name: &str, area: Rect, usable: Rect) {
        if self.output(name).is_some() {
            self.set_output_area(name, area, usable);
            return;
        }
        let first = self.outputs.is_empty();
        let remembered = self.unplugged.remove(name);
        let active = remembered.or_else(|| first.then_some(self.current));
        // Placeholder until the workspace is chosen below.
        self.outputs.push(Output {
            name: name.to_string(),
            area: sane(area),
            usable: sane(usable),
            active: 0,
        });
        if first {
            self.focused_output = Some(name.to_string());
        }
        for ws in self.workspaces.values_mut() {
            if ws.home.as_deref() == Some(name) {
                ws.home = None;
                ws.output = Some(name.to_string());
            } else if ws.output.is_none() {
                ws.output = Some(name.to_string());
            }
        }
        // The one it showed may be on screen elsewhere by now: take it back.
        let active = active.unwrap_or_else(|| {
            self.options
                .pinned
                .iter()
                .filter(|(w, n)| n == name && *w > 0)
                .map(|(w, _)| *w)
                .min()
                .unwrap_or_else(|| self.free_workspace(name))
        });
        self.give(name, active);
        self.apply_pins();
        self.sync();
    }

    /// Shows `ws` on an output, giving whoever showed it something else.
    fn give(&mut self, name: &str, ws: WorkspaceId) {
        let other = self
            .outputs
            .iter()
            .position(|o| o.name != name && o.active == ws);
        if let Some(o) = self.outputs.iter_mut().find(|o| o.name == name) {
            o.active = ws;
        }
        self.ws_mut(ws).output = Some(name.to_string());
        if let Some(i) = other {
            let loser = self.outputs[i].name.clone();
            self.outputs[i].active = 0;
            let free = self.free_workspace(&loser);
            self.outputs[i].active = free;
            self.ws_mut(free).output = Some(loser);
        }
    }

    /// The lowest workspace not visible and not pinned elsewhere.
    fn free_workspace(&self, name: &str) -> WorkspaceId {
        let mut id = 1;
        while self.output_showing(id).is_some() || self.pinned_to(id).is_some_and(|p| p != name) {
            id += 1;
        }
        id
    }

    /// Moves pinned workspaces to their outputs.
    pub(crate) fn apply_pins(&mut self) {
        let pinned = self.options.pinned.clone();
        for (id, name) in pinned {
            if id == 0 || self.pinned_to(id) != Some(name.as_str()) {
                continue;
            }
            let shown = self.output_showing(id).map(|o| o.name.clone());
            match shown {
                Some(on) if on != name => {
                    // Swap it away from the wrong screen.
                    let free = self.free_workspace(&on);
                    if let Some(o) = self.outputs.iter_mut().find(|o| o.name == on) {
                        o.active = free;
                    }
                    self.ws_mut(free).output = Some(on);
                    self.ws_mut(id).output = Some(name);
                }
                Some(_) => {}
                None => {
                    if let Some(ws) = self.workspaces.get_mut(&id) {
                        ws.output = Some(name);
                    }
                }
            }
        }
    }

    pub fn set_output_area(&mut self, name: &str, area: Rect, usable: Rect) {
        if let Some(o) = self.outputs.iter_mut().find(|o| o.name == name) {
            o.area = sane(area);
            o.usable = sane(usable);
            self.sync();
        }
    }

    /// Its workspaces move to another output and return when it comes back.
    /// Without any output, windows are kept and nothing is visible.
    pub fn remove_output(&mut self, name: &str) {
        let Some(at) = self.outputs.iter().position(|o| o.name == name) else {
            return;
        };
        self.current = self.current_ws();
        let gone = self.outputs.remove(at);
        self.unplugged.insert(gone.name.clone(), gone.active);
        let heir = self.outputs.first().map(|o| o.name.clone());
        for ws in self.workspaces.values_mut() {
            if ws.output.as_deref() == Some(name) {
                ws.output = heir.clone();
                ws.home.get_or_insert_with(|| name.to_string());
            }
        }
        if self.hatch_on.as_deref() == Some(name) {
            self.hatch_on = None;
        }
        if self.focused_output.as_deref() == Some(name) {
            self.focused_output = heir;
        }
        self.sync();
    }

    pub fn focused_output(&self) -> Option<&str> {
        self.focused_output.as_deref()
    }

    /// Also moves window focus to that output's workspace.
    pub fn focus_output(&mut self, name: &str) {
        if self.output(name).is_some() {
            self.focused_output = Some(name.to_string());
            self.sync();
        }
    }

    pub fn output_in_direction(&self, dir: Direction) -> Option<String> {
        self.output_from(self.focused_output.as_deref()?, dir)
    }

    pub(crate) fn output_from(&self, name: &str, dir: Direction) -> Option<String> {
        let from = self.output(name)?.area;
        self.outputs
            .iter()
            .filter(|o| o.name != name)
            .filter_map(|o| Some((geom::score(from, o.area, dir)?, &o.name)))
            .min()
            .map(|(_, n)| n.clone())
    }
}

/// Bounds what a backend can report, so arithmetic cannot overflow.
fn sane(r: Rect) -> Rect {
    const LIMIT: i32 = 1 << 20;
    Rect::new(
        r.x.clamp(-LIMIT, LIMIT),
        r.y.clamp(-LIMIT, LIMIT),
        r.w.clamp(1, LIMIT),
        r.h.clamp(1, LIMIT),
    )
}
