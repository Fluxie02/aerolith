//! State of the open panel: keys and pointer in, actions out.

use crate::launcher;
use crate::launches::Launches;
use crate::rows::{self, Act, Row, RowKind, SliderKind};
use crate::theme::Sizes;
use crate::{Key, Model, Outcome, PanelView, Surface, Ui, metrics};
use aerolith_types::*;
use std::sync::Arc;

/// Hit ids: `tag << 24 | row << 8 | cell`.
pub(crate) mod id {
    pub const ROW: u32 = 1;
    pub const TRACK: u32 = 2;
    pub const WORKSPACE: u32 = 3;
    pub const WINDOW: u32 = 4;
    pub const CLOSE: u32 = 5;
    pub const CLOSE_WINDOW: u32 = 6;

    pub fn make(tag: u32, row: usize, cell: usize) -> u32 {
        tag << 24 | (row.min(0xffff) as u32) << 8 | cell.min(0xff) as u32
    }
    pub fn parts(id: u32) -> (u32, usize, usize) {
        (id >> 24, (id >> 8 & 0xffff) as usize, (id & 0xff) as usize)
    }
}

/// Readings kept for the graphs of the system monitor.
pub(crate) const HISTORY: usize = 60;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Sample {
    /// Shares from 0 to 1.
    pub cpu: f32,
    pub memory: Option<f32>,
    pub gpu: Option<f32>,
    /// Bytes per second.
    pub net_down: u64,
}

pub(crate) struct State {
    pub launches: Launches,
    pub panel: Option<PanelView>,
    /// Oldest first.
    pub history: Arc<Vec<Sample>>,
    /// The reading the newest sample came from.
    pub sampled: Option<Arc<Telemetry>>,
}

/// All workspaces the overview and the bar know about.
pub(crate) fn workspace_ids(model: &Model) -> Vec<WorkspaceId> {
    let n = model.config.general.workspaces.clamp(1, 32);
    let mut ids: Vec<WorkspaceId> = (1..=n)
        .chain(model.workspaces.iter().map(|w| w.id))
        .chain(model.windows.iter().filter_map(|w| w.workspace))
        .collect();
    ids.sort_unstable();
    ids.dedup();
    ids.truncate(40);
    ids
}

fn windows_on(model: &Model, ws: WorkspaceId) -> Vec<&WindowInfo> {
    model
        .windows
        .iter()
        .filter(|w| w.workspace == Some(ws))
        .collect()
}

impl Ui {
    pub(crate) fn output_size(&self) -> (i32, i32) {
        let out = self
            .model
            .outputs
            .iter()
            .find(|o| o.focused)
            .or_else(|| self.model.outputs.first());
        out.map_or((1920, 1080), |o| (o.rect.w.max(1), o.rect.h.max(1)))
    }

    pub(crate) fn sizes(&self) -> Sizes {
        Sizes::new(&self.model.config)
    }

    pub(crate) fn panel_placement(&self, output: (i32, i32)) -> Option<Rect> {
        let view = self.state.panel.as_ref()?;
        Some(metrics::panel_rect(
            view.panel,
            output,
            self.bar_height(),
            self.model.config.bar.edge == aerolith_config::BarEdge::Top,
            &self.sizes(),
            &view.rows,
        ))
    }

    /// Height of the scrolling list of the open panel.
    fn viewport(&self) -> f32 {
        let Some(view) = &self.state.panel else {
            return 1.0;
        };
        let Some(r) = self.panel_placement(self.output_size()) else {
            return 1.0;
        };
        metrics::list_area(view.panel, r.w as f32, r.h as f32, &self.sizes()).3
    }

    fn build_rows(&self, view: &PanelView) -> Vec<Row> {
        let model = &self.model;
        match view.panel {
            Panel::Launcher => {
                rows::launcher_rows(&launcher::search(model, &self.state.launches, &view.query))
            }
            Panel::Overview => Vec::new(),
            Panel::System => rows::process_rows(model, view.by_memory),
            Panel::Controls => rows::controls_rows(model),
            Panel::Notifications => rows::notification_rows(model),
            Panel::Session => rows::session_rows(),
            Panel::Settings => rows::settings_rows(model),
            Panel::Help => rows::help_rows(model),
        }
    }

    pub(crate) fn open_panel(&mut self, panel: Panel) {
        let mut view = PanelView::new(panel);
        view.rows = Arc::new(self.build_rows(&view));
        view.sel = first_selectable(&view.rows);
        view.sub = default_cell(&view.rows, view.sel);
        if panel == Panel::Overview {
            let focused = self
                .model
                .workspaces
                .iter()
                .find(|w| w.focused)
                .map(|w| w.id)
                .unwrap_or(1);
            view.ws = focused;
            view.win = self
                .model
                .windows
                .iter()
                .find(|w| w.focused && w.workspace == Some(focused))
                .map(|w| w.id);
        }
        view.history = self.state.history.clone();
        self.state.panel = Some(view);
        self.snapshot();
    }

    /// Remember what the open panel was built from.
    fn snapshot(&mut self) {
        if let Some(v) = &mut self.state.panel {
            v.seen = Some(Box::new(self.model.clone()));
        }
    }

    /// Adds a new reading to the history.
    pub(crate) fn record(&mut self) {
        let Some(t) = &self.model.telemetry else {
            return;
        };
        if self
            .state
            .sampled
            .as_ref()
            .is_some_and(|s| Arc::ptr_eq(s, t))
        {
            return;
        }
        let history = Arc::make_mut(&mut self.state.history);
        if history.len() >= HISTORY {
            history.remove(0);
        }
        history.push(Sample {
            cpu: t.cpu / 100.0,
            memory: (t.mem_total_kib > 0).then(|| t.mem_used_kib as f32 / t.mem_total_kib as f32),
            gpu: t.gpu_percent.map(|v| v / 100.0),
            net_down: t.net_down,
        });
        self.state.sampled = Some(t.clone());
    }

    pub(crate) fn refresh(&mut self) -> bool {
        self.record();
        self.order_apps();
        let Some(mut view) = self.state.panel.take() else {
            return false;
        };
        let rows = self.build_rows(&view);
        let mut changed = *view.rows != rows;
        if let Some(seen) = &view.seen {
            let m = &self.model;
            changed |= seen.config != m.config
                || (view.panel == Panel::Overview
                    && (seen.windows != m.windows || seen.workspaces != m.workspaces))
                || (view.panel == Panel::System && seen.telemetry != m.telemetry)
                || (view.panel == Panel::Controls && seen.media != m.media);
        }
        if changed {
            // Follow the selected row when rows are inserted above it.
            let old = view.rows.get(view.sel).map(|r| r.title.clone());
            view.rows = Arc::new(rows);
            if let Some(old) = old
                && view.panel != Panel::Launcher
                && view.panel != Panel::System
                && view.rows.get(view.sel).is_none_or(|r| r.title != old)
                && let Some(i) = view.rows.iter().position(|r| r.title == old)
            {
                view.sel = i;
            }
            clamp_selection(&mut view);
            view.confirm = None;
        }
        if view.panel == Panel::Overview {
            let ids = workspace_ids(&self.model);
            if !ids.contains(&view.ws) {
                view.ws = ids.first().copied().unwrap_or(1);
            }
            if let Some(w) = view.win
                && !windows_on(&self.model, view.ws).iter().any(|x| x.id == w)
            {
                view.win = None;
            }
        }
        view.history = self.state.history.clone();
        self.state.panel = Some(view);
        self.snapshot();
        changed
    }

    /// Most used apps first, so that the desktop's app row can show them.
    pub(crate) fn order_apps(&mut self) {
        let l = &self.state.launches;
        let key = |a: &App| (std::cmp::Reverse(l.count(&a.id)), a.name.to_lowercase());
        if self.model.apps.windows(2).all(|p| key(&p[0]) <= key(&p[1])) {
            return;
        }
        let mut apps = (*self.model.apps).clone();
        apps.sort_by_cached_key(key);
        self.model.apps = Arc::new(apps);
    }

    fn finish(&mut self, actions: Vec<Action>) -> Outcome {
        self.state.panel = None;
        Outcome {
            actions,
            repaint: true,
        }
    }

    fn act(&mut self, act: Act, row: usize) -> Outcome {
        match act {
            Act::None => Outcome::default(),
            Act::Do(actions) => Outcome {
                actions,
                repaint: true,
            },
            Act::Close(actions) => self.finish(actions),
            Act::Confirm(action) => {
                let Some(view) = &mut self.state.panel else {
                    return Outcome::default();
                };
                if view.confirm == Some(row) {
                    self.finish(vec![action])
                } else {
                    view.confirm = Some(row);
                    repaint()
                }
            }
            Act::Fill(text) => {
                if let Some(view) = &mut self.state.panel {
                    view.query = text;
                }
                self.requery()
            }
        }
    }

    fn requery(&mut self) -> Outcome {
        let Some(mut view) = self.state.panel.take() else {
            return Outcome::default();
        };
        view.rows = Arc::new(self.build_rows(&view));
        view.sel = first_selectable(&view.rows);
        view.first = 0;
        self.state.panel = Some(view);
        repaint()
    }

    /// Enter, or a click, on a row.
    fn activate(&mut self, row: usize, cell: usize) -> Outcome {
        let Some(view) = &mut self.state.panel else {
            return Outcome::default();
        };
        let Some(r) = view.rows.get(row) else {
            return Outcome::default();
        };
        if view.panel == Panel::System {
            if row == 0 {
                view.by_memory = cell == 1;
                view.sub = cell.min(1);
                let rows = self.build_rows_current();
                if let Some(view) = &mut self.state.panel {
                    view.rows = Arc::new(rows);
                }
                return repaint();
            }
            return Outcome::default();
        }
        let act = match &r.kind {
            RowKind::Cells(cells) => cells.get(cell).map(|c| c.act.clone()).unwrap_or_default(),
            RowKind::Header | RowKind::Note => Act::None,
            _ => r.act.clone(),
        };
        self.act(act, row)
    }

    fn build_rows_current(&self) -> Vec<Row> {
        self.state
            .panel
            .as_ref()
            .map(|v| self.build_rows(v))
            .unwrap_or_default()
    }

    fn scroll_into_view(&mut self) {
        let height = self.viewport();
        let s = self.sizes();
        let Some(view) = &mut self.state.panel else {
            return;
        };
        let launcher = view.panel == Panel::Launcher;
        let sel = view.sel;
        // Keep a heading together with the first row under it.
        let mut top = sel;
        while top > 0 && view.rows.get(top - 1).is_some_and(|r| !r.selectable()) {
            top -= 1;
        }
        if top < view.first {
            view.first = top;
        }
        while view.first < sel
            && metrics::visible_end(&view.rows, view.first, height, &s, launcher) <= sel
        {
            view.first += 1;
        }
    }

    /// Move the selection by `n` selectable rows, stopping at the ends.
    fn step(&mut self, n: i32, wrap: bool) -> Outcome {
        let Some(view) = &mut self.state.panel else {
            return Outcome::default();
        };
        let picks: Vec<usize> = (0..view.rows.len())
            .filter(|&i| view.rows[i].selectable())
            .collect();
        let Some(&first) = picks.first() else {
            // Nothing to select: scroll instead.
            let first = view.first as i64 + n.signum() as i64;
            view.first = first.clamp(0, view.rows.len().saturating_sub(1) as i64) as usize;
            return repaint();
        };
        let at = picks.iter().position(|&i| i == view.sel);
        let len = picks.len() as i64;
        let next = match at {
            Some(a) => {
                let t = a as i64 + n as i64;
                if wrap {
                    t.rem_euclid(len)
                } else {
                    t.clamp(0, len - 1)
                }
            }
            None => 0,
        };
        view.sel = picks.get(next as usize).copied().unwrap_or(first);
        view.sub = default_cell(&view.rows, view.sel);
        view.confirm = None;
        self.scroll_into_view();
        repaint()
    }

    fn vertical(&mut self, down: bool) -> Outcome {
        // Inside a grid of cells, move within it first.
        if let Some(view) = &mut self.state.panel
            && let Some(row) = view.rows.get(view.sel)
            && let RowKind::Cells(cells) = &row.kind
        {
            let cols = row.columns();
            let next = if down {
                view.sub + cols
            } else {
                view.sub.wrapping_sub(cols)
            };
            if next < cells.len() {
                view.sub = next;
                return repaint();
            }
        }
        self.step(if down { 1 } else { -1 }, false)
    }

    fn horizontal(&mut self, right: bool) -> Outcome {
        let Some(view) = &mut self.state.panel else {
            return Outcome::default();
        };
        let Some(row) = view.rows.get(view.sel) else {
            return Outcome::default();
        };
        match &row.kind {
            RowKind::Cells(cells) => {
                let n = cells.len();
                view.sub = if right {
                    (view.sub + 1).min(n.saturating_sub(1))
                } else {
                    view.sub.saturating_sub(1)
                };
                if view.panel == Panel::System {
                    let (row, sub) = (view.sel, view.sub);
                    return self.activate(row, sub);
                }
                repaint()
            }
            RowKind::Slider { kind, .. } => {
                let step = if right { 5 } else { -5 };
                Outcome {
                    actions: vec![match kind {
                        SliderKind::Volume => Action::Volume(step),
                        SliderKind::Brightness => Action::Brightness(step),
                    }],
                    repaint: true,
                }
            }
            _ => Outcome::default(),
        }
    }

    pub(crate) fn handle_key(&mut self, key: Key) -> Outcome {
        let Some(view) = &self.state.panel else {
            return Outcome::default();
        };
        match view.panel {
            Panel::Overview => return self.overview_key(key),
            Panel::Launcher => {
                if let Some(o) = self.launcher_key(&key) {
                    return o;
                }
            }
            _ => {}
        }
        match key {
            Key::Escape => {
                if let Some(view) = &mut self.state.panel
                    && view.confirm.take().is_some()
                {
                    return repaint();
                }
                self.finish(Vec::new())
            }
            Key::Up => self.vertical(false),
            Key::Down => self.vertical(true),
            Key::Tab => self.step(1, true),
            Key::BackTab => self.step(-1, true),
            Key::PageUp => self.step(-8, false),
            Key::PageDown => self.step(8, false),
            Key::Home => self.step(-10_000, false),
            Key::End => self.step(10_000, false),
            Key::Left => self.horizontal(false),
            Key::Right => self.horizontal(true),
            Key::Enter => {
                let (row, sub) = self.state.panel.as_ref().map_or((0, 0), |v| (v.sel, v.sub));
                self.activate(row, sub)
            }
            Key::Delete => {
                let act = self
                    .state
                    .panel
                    .as_ref()
                    .and_then(|v| v.rows.get(v.sel))
                    .map(|r| r.delete.clone())
                    .unwrap_or_default();
                let row = self.state.panel.as_ref().map_or(0, |v| v.sel);
                self.act(act, row)
            }
            Key::Text(t) => self.shortcut(&t),
            _ => Outcome::default(),
        }
    }

    fn shortcut(&mut self, text: &str) -> Outcome {
        let Some(view) = &self.state.panel else {
            return Outcome::default();
        };
        match (view.panel, text) {
            (Panel::Controls, "m" | "M") => Outcome {
                actions: vec![Action::ToggleMute],
                repaint: true,
            },
            (Panel::System, "c" | "C") => self.activate(0, 0),
            (Panel::System, "m" | "M") => self.activate(0, 1),
            (Panel::Notifications, "d" | "D") => Outcome {
                actions: vec![Action::ToggleDoNotDisturb],
                repaint: true,
            },
            (_, " ") => {
                let (row, sub) = (view.sel, view.sub);
                self.activate(row, sub)
            }
            _ => Outcome::default(),
        }
    }

    /// `None`: handled like any other list.
    fn launcher_key(&mut self, key: &Key) -> Option<Outcome> {
        let view = self.state.panel.as_mut()?;
        let changed = match key {
            Key::Text(t) => {
                let before = view.query.len();
                let room = 200usize.saturating_sub(view.query.chars().count());
                view.query
                    .extend(t.chars().filter(|c| !c.is_control()).take(room));
                view.query.len() != before
            }
            Key::Backspace => view.query.pop().is_some(),
            Key::DeleteWord => {
                let before = view.query.len();
                let t = view.query.trim_end();
                let cut = t.rfind(char::is_whitespace).map_or(0, |i| i + 1);
                view.query.truncate(cut);
                view.query.len() != before
            }
            Key::Ctrl('u') => {
                let had = !view.query.is_empty();
                view.query.clear();
                had
            }
            Key::Escape => {
                if view.query.is_empty() {
                    return None;
                }
                view.query.clear();
                true
            }
            Key::Ctrl('n' | 'j') => return Some(self.step(1, false)),
            Key::Ctrl('p' | 'k') => return Some(self.step(-1, false)),
            _ => return None,
        };
        Some(if changed {
            self.requery()
        } else {
            Outcome::default()
        })
    }

    fn overview_key(&mut self, key: Key) -> Outcome {
        let ids = workspace_ids(&self.model);
        let output = self.output_size();
        let size = self.panel_placement(output);
        let s = self.sizes();
        let Some(view) = &mut self.state.panel else {
            return Outcome::default();
        };
        let columns = size.map_or(1, |r| {
            metrics::overview_columns(
                ids.len(),
                r.w as f32 - 32.0,
                r.h as f32 - metrics::header(&s) - metrics::footer(&s),
                output.0 as f32 / output.1 as f32,
            )
        });
        let at = ids.iter().position(|&i| i == view.ws).unwrap_or(0);
        let move_by = |view: &mut PanelView, to: usize| {
            if let Some(&ws) = ids.get(to)
                && ws != view.ws
            {
                view.ws = ws;
                view.win = None;
                return repaint();
            }
            Outcome::default()
        };
        // The window that Delete and M act on.
        let target = view
            .win
            .or_else(|| windows_on(&self.model, view.ws).first().map(|w| w.id));
        match key {
            Key::Escape => {
                if view.moving {
                    view.moving = false;
                    repaint()
                } else {
                    self.finish(Vec::new())
                }
            }
            Key::Left => move_by(view, at.saturating_sub(1)),
            Key::Right => move_by(view, at + 1),
            Key::Up => move_by(view, at.checked_sub(columns).unwrap_or(at)),
            Key::Down => move_by(view, at + columns),
            Key::Home => move_by(view, 0),
            Key::End => move_by(view, ids.len().saturating_sub(1)),
            Key::Tab | Key::BackTab => {
                let wins: Vec<WindowId> = windows_on(&self.model, view.ws)
                    .iter()
                    .map(|w| w.id)
                    .collect();
                if wins.is_empty() {
                    return Outcome::default();
                }
                let n = wins.len();
                let i = view.win.and_then(|w| wins.iter().position(|&x| x == w));
                let next = match (i, key == Key::Tab) {
                    (Some(i), true) => (i + 1) % n,
                    (Some(i), false) => (i + n - 1) % n,
                    (None, true) => 0,
                    (None, false) => n - 1,
                };
                view.win = wins.get(next).copied();
                repaint()
            }
            Key::Enter => {
                let action = match view.win {
                    Some(w) => Action::FocusWindow(w),
                    None => Action::Workspace(view.ws),
                };
                self.finish(vec![action])
            }
            Key::Delete => match target {
                Some(w) => {
                    view.win = None;
                    Outcome {
                        actions: vec![Action::CloseWindowById(w)],
                        repaint: true,
                    }
                }
                None => Outcome::default(),
            },
            Key::Text(t) => match t.as_str() {
                "m" | "M" if target.is_some() => {
                    view.moving = true;
                    view.win = target;
                    repaint()
                }
                t => {
                    let Some(d) = t.chars().next().and_then(|c| c.to_digit(10)) else {
                        return Outcome::default();
                    };
                    let n = if d == 0 { 10 } else { d };
                    if !ids.contains(&n) {
                        return Outcome::default();
                    }
                    if view.moving {
                        view.moving = false;
                        match view.win {
                            Some(w) => {
                                view.ws = n;
                                Outcome {
                                    actions: vec![Action::SendWindow {
                                        id: w,
                                        workspace: n,
                                    }],
                                    repaint: true,
                                }
                            }
                            None => repaint(),
                        }
                    } else {
                        self.finish(vec![Action::Workspace(n)])
                    }
                }
            },
            _ => Outcome::default(),
        }
    }

    pub(crate) fn handle_click(&mut self, hit: u32, x: f64) -> Outcome {
        let (tag, row, cell) = id::parts(hit);
        let Some(view) = &mut self.state.panel else {
            return Outcome::default();
        };
        match tag {
            id::ROW => {
                if view.confirm.is_some_and(|c| c != row) {
                    view.confirm = None;
                }
                if view.rows.get(row).is_some_and(|r| r.selectable()) {
                    view.sel = row;
                    view.sub = cell;
                    self.activate(row, cell)
                } else {
                    Outcome::default()
                }
            }
            id::TRACK => {
                let Some(RowKind::Slider { kind, .. }) = view.rows.get(row).map(|r| &r.kind) else {
                    return Outcome::default();
                };
                let kind = *kind;
                view.sel = row;
                let percent = (x.clamp(0.0, 1.0) * 100.0).round() as u32;
                Outcome {
                    actions: vec![match kind {
                        SliderKind::Volume => Action::SetVolume(percent),
                        SliderKind::Brightness => Action::SetBrightness(percent.max(1)),
                    }],
                    repaint: true,
                }
            }
            id::WORKSPACE => {
                let ws = row as WorkspaceId;
                if view.moving
                    && let Some(w) = view.win
                {
                    view.moving = false;
                    view.ws = ws;
                    return Outcome {
                        actions: vec![Action::SendWindow {
                            id: w,
                            workspace: ws,
                        }],
                        repaint: true,
                    };
                }
                self.finish(vec![Action::Workspace(ws)])
            }
            id::WINDOW | id::CLOSE_WINDOW => {
                let ws = row as WorkspaceId;
                let Some(w) = windows_on(&self.model, ws).get(cell).map(|w| w.id) else {
                    return Outcome::default();
                };
                if tag == id::CLOSE_WINDOW {
                    Outcome {
                        actions: vec![Action::CloseWindowById(w)],
                        repaint: true,
                    }
                } else {
                    self.finish(vec![Action::FocusWindow(w)])
                }
            }
            id::CLOSE => self.finish(Vec::new()),
            _ => Outcome::default(),
        }
    }

    pub(crate) fn handle_hover(&mut self, hit: Option<u32>) -> Outcome {
        let Some(view) = &mut self.state.panel else {
            return Outcome::default();
        };
        view.hover = hit;
        let Some(hit) = hit else {
            return Outcome::default();
        };
        let (tag, row, cell) = id::parts(hit);
        match tag {
            id::ROW | id::TRACK => {
                let Some(r) = view.rows.get(row) else {
                    return Outcome::default();
                };
                let cell = if tag == id::TRACK { 0 } else { cell };
                if !r.selectable() || (view.sel == row && view.sub == cell) {
                    return Outcome::default();
                }
                if view.sel != row {
                    view.confirm = None;
                }
                view.sel = row;
                view.sub = cell;
                repaint()
            }
            id::WORKSPACE | id::WINDOW | id::CLOSE_WINDOW => {
                let ws = row as WorkspaceId;
                let win = (tag != id::WORKSPACE)
                    .then(|| windows_on(&self.model, ws).get(cell).map(|w| w.id))
                    .flatten();
                if view.moving {
                    // The window to move stays chosen.
                    if view.ws == ws {
                        return Outcome::default();
                    }
                    view.ws = ws;
                    return repaint();
                }
                if view.ws == ws && view.win == win {
                    return Outcome::default();
                }
                view.ws = ws;
                view.win = win;
                repaint()
            }
            _ => Outcome::default(),
        }
    }

    pub(crate) fn handle_scroll(&mut self, lines: f64) -> Outcome {
        if !lines.is_finite() || lines == 0.0 {
            return Outcome::default();
        }
        let down = lines > 0.0;
        let height = self.viewport();
        let s = self.sizes();
        let Some(view) = &mut self.state.panel else {
            return Outcome::default();
        };
        if view.panel == Panel::Overview {
            return self.overview_key(if down { Key::Right } else { Key::Left });
        }
        // Over a slider the wheel changes its value.
        if let Some(h) = view.hover
            && let (id::TRACK, row, _) = id::parts(h)
            && let Some(RowKind::Slider { kind, .. }) = view.rows.get(row).map(|r| &r.kind)
        {
            let step = if down { -5 } else { 5 };
            return Outcome {
                actions: vec![match kind {
                    SliderKind::Volume => Action::Volume(step),
                    SliderKind::Brightness => Action::Brightness(step),
                }],
                repaint: true,
            };
        }
        let steps = (lines.abs().ceil() as usize).min(20);
        let launcher = view.panel == Panel::Launcher;
        let before = view.first;
        for _ in 0..steps {
            if down {
                if metrics::visible_end(&view.rows, view.first, height, &s, launcher)
                    >= view.rows.len()
                {
                    break;
                }
                view.first += 1;
            } else {
                view.first = view.first.saturating_sub(1);
            }
        }
        Outcome {
            actions: Vec::new(),
            repaint: view.first != before,
        }
    }

    pub(crate) fn surface_rect(&self, surface: Surface, output: (i32, i32)) -> Option<Rect> {
        let (ow, oh) = output;
        if ow <= 0 || oh <= 0 {
            return None;
        }
        let s = self.sizes();
        let bar = self.bar_height().min(oh);
        let bar_top = self.model.config.bar.edge == aerolith_config::BarEdge::Top;
        match surface {
            Surface::Ground => self
                .model
                .config
                .desktop
                .enabled
                .then(|| Rect::new(0, 0, ow, oh)),
            Surface::Lock => Some(Rect::new(0, 0, ow, oh)),
            Surface::Bar => {
                (bar > 0).then(|| Rect::new(0, if bar_top { 0 } else { oh - bar }, ow, bar))
            }
            Surface::Panel => self.panel_placement(output),
            Surface::Notices => {
                if self.model.notices.is_empty() {
                    return None;
                }
                let w = metrics::notice_width(&s, ow);
                let y = if bar_top { bar } else { 0 } + 8;
                let h = (metrics::notices_height(&self.model.notices, &s) as i32)
                    .min(oh - y)
                    .max(1);
                Some(Rect::new((ow - w - 8).max(0), y, w, h))
            }
            Surface::Osd => {
                self.model.osd.as_ref()?;
                let w = ((360.0 * s.factor) as i32).min(ow - 16).max(1);
                let h = ((72.0 * s.factor) as i32).min(oh).max(1);
                let below = if bar_top { 0 } else { bar };
                Some(Rect::new(
                    (ow - w) / 2,
                    (oh - h - below - oh / 12).max(0),
                    w,
                    h,
                ))
            }
        }
    }
}

fn repaint() -> Outcome {
    Outcome {
        actions: Vec::new(),
        repaint: true,
    }
}

fn first_selectable(rows: &[Row]) -> usize {
    rows.iter().position(Row::selectable).unwrap_or(0)
}

/// The current value of a row of choices.
fn default_cell(rows: &[Row], row: usize) -> usize {
    match rows.get(row).map(|r| &r.kind) {
        Some(RowKind::Cells(c)) => c.iter().position(|c| c.selected).unwrap_or(0),
        _ => 0,
    }
}

fn clamp_selection(view: &mut PanelView) {
    let last = view.rows.len().saturating_sub(1);
    view.sel = view.sel.min(last);
    view.first = view.first.min(last);
    if !view.rows.get(view.sel).is_some_and(Row::selectable) {
        // The nearest row that can be chosen.
        view.sel = (view.sel..view.rows.len())
            .chain((0..view.sel).rev())
            .find(|&i| view.rows[i].selectable())
            .unwrap_or(0);
    }
    if let Some(RowKind::Cells(c)) = view.rows.get(view.sel).map(|r| &r.kind) {
        view.sub = view.sub.min(c.len().saturating_sub(1));
    } else {
        view.sub = 0;
    }
}
