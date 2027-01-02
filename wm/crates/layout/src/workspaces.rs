//! Switching workspaces, moving windows between them, and the hatch.

use aerolith_types::{Direction, WindowId, WorkspaceId};

use crate::Workspace;
use crate::state::{Layout, Loc, move_to_end};

impl Layout {
    /// Makes `id` the focused workspace, without the housekeeping.
    pub(crate) fn switch_to(&mut self, id: WorkspaceId) {
        if id == 0 {
            return;
        }
        self.current = id;
        if self.outputs.is_empty() {
            self.ws_mut(id);
            return;
        }
        if let Some(name) = self.output_showing(id).map(|o| o.name.clone()) {
            self.focused_output = Some(name);
            return;
        }
        let owner = self
            .workspaces
            .get(&id)
            .filter(|w| !w.space.history.is_empty())
            .and_then(|w| w.output.clone())
            .filter(|n| self.output(n).is_some());
        let target = self
            .pinned_to(id)
            .map(str::to_string)
            .or(owner)
            .or_else(|| self.focused_output.clone());
        let Some(target) = target else { return };
        if let Some(o) = self.output_mut(&target) {
            o.active = id;
        }
        self.ws_mut(id).output = Some(target.clone());
        self.focused_output = Some(target);
    }

    pub fn show_workspace(&mut self, id: WorkspaceId) {
        if id == 0 {
            return;
        }
        self.switch_to(id);
        // Looking at a workspace puts the hatch away.
        if self.hatch_on == self.focused_output {
            self.hatch_on = None;
        }
        self.sync();
    }

    /// Next or previous existing workspace on the focused output; past the
    /// last one a new empty one, unless the current one is empty.
    pub fn show_workspace_step(&mut self, forward: bool) {
        let current = self.current_ws();
        let here = self.focused_output.clone();
        let mut ids = self.workspace_ids();
        ids.retain(|id| {
            here.as_deref()
                .is_none_or(|h| self.output_for(*id) == Some(h))
        });
        let next = if forward {
            ids.iter().copied().find(|i| *i > current)
        } else {
            ids.iter().rev().copied().find(|i| *i < current)
        };
        let empty = self
            .workspaces
            .get(&current)
            .is_none_or(|w| w.space.history.is_empty());
        let next = next.or_else(|| {
            if !forward {
                ids.last().copied()
            } else if empty {
                ids.first().copied()
            } else {
                // The lowest number above that nothing else uses.
                (current.saturating_add(1)..=u32::MAX)
                    .find(|i| !self.workspaces.contains_key(i) && self.pinned_to(*i).is_none())
            }
        });
        if let Some(id) = next
            && id != current
        {
            self.show_workspace(id);
        }
    }

    pub fn show_last_workspace(&mut self) {
        if let Some(id) = self.last_ws {
            self.show_workspace(id);
        }
    }

    /// Moves a window to another space without the housekeeping.
    pub(crate) fn transfer_to(&mut self, id: WindowId, to: Loc, follow: bool) {
        let Some(w) = self.windows.get(&id) else {
            return;
        };
        let (from, full, floating) = (w.loc, w.fullscreen, w.floating);
        if from != to {
            self.detach(id, from);
            if full.is_some() {
                self.end_fullscreen(to, id);
            }
            let hidden = full.is_none() && !floating && self.fullscreen_in(to).is_some();
            self.attach(id, to);
            if !hidden {
                // Newest there, so it is focused when that space is next seen.
                move_to_end(&mut self.space_mut(to).history, id);
            }
            self.close_emptied_hatch(from);
        }
        if follow {
            if !floating {
                self.end_fullscreen(to, id);
            }
            self.reveal(id);
            self.touch(id);
        }
    }

    pub fn move_to_workspace(&mut self, id: WindowId, workspace: WorkspaceId, follow: bool) {
        if workspace == 0 || !self.windows.contains_key(&id) {
            return;
        }
        self.transfer_to(id, Loc::Ws(workspace), follow);
        self.sync();
    }

    pub fn move_to_output(&mut self, id: WindowId, dir: Direction) {
        let Some(Loc::Ws(ws)) = self.windows.get(&id).map(|w| w.loc) else {
            return;
        };
        let target = self
            .output_of(ws)
            .and_then(|f| self.output_from(f, dir))
            .and_then(|n| self.output(&n).map(|o| o.active));
        let Some(target) = target else { return };
        let follow = self.focused() == Some(id);
        self.transfer_to(id, Loc::Ws(target), follow);
        self.sync();
    }

    /// The hatch opens over the focused output, with its windows tiled in a
    /// centred area of 80 % of the usable area. Opening focuses its last used
    /// window, closing returns focus.
    pub fn toggle_hatch(&mut self) {
        if self.focused_output.is_none() {
            return;
        }
        self.hatch_on = if self.hatch_on == self.focused_output {
            None
        } else {
            self.focused_output.clone()
        };
        self.sync();
    }

    pub fn hatch_open(&self) -> bool {
        self.hatch_on.is_some()
    }

    pub fn parked(&self) -> Vec<WindowId> {
        self.hatch.ordered()
    }

    /// Into the hatch, or out of it onto the focused workspace.
    pub fn toggle_parked(&mut self, id: WindowId) {
        let Some(loc) = self.windows.get(&id).map(|w| w.loc) else {
            return;
        };
        if loc == Loc::Hatch {
            let ws = self.current_ws();
            self.transfer_to(id, Loc::Ws(ws), true);
        } else {
            if let Some(w) = self.windows.get_mut(&id) {
                w.fullscreen = None;
            }
            self.transfer_to(id, Loc::Hatch, false);
        }
        self.sync();
    }

    /// The workspaces that exist, ascending.
    fn workspace_ids(&self) -> Vec<WorkspaceId> {
        let mut ids: Vec<WorkspaceId> = self
            .workspaces
            .iter()
            .filter(|(id, w)| !w.space.history.is_empty() || self.output_showing(**id).is_some())
            .map(|(id, _)| *id)
            .chain(1..=self.options.persistent)
            .collect();
        ids.sort_unstable();
        ids.dedup();
        ids
    }

    pub fn workspaces(&self) -> Vec<Workspace> {
        let current = self.front_output().map(|o| o.active);
        self.workspace_ids()
            .into_iter()
            .map(|id| Workspace {
                id,
                output: self.output_for(id).unwrap_or_default().to_string(),
                windows: self
                    .workspaces
                    .get(&id)
                    .map_or_else(Vec::new, |w| w.space.ordered()),
                visible: self.output_showing(id).is_some(),
                focused: current == Some(id),
            })
            .collect()
    }
}
