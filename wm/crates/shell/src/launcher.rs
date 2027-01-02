//! What the launcher shows for a query.

use crate::Model;
use crate::actions::{keywords, launcher_actions};
use crate::calc::calculate;
use crate::fuzzy::match_fields;
use crate::launches::Launches;
use aerolith_config::describe_action;
use aerolith_types::{Action, App, Panel, WindowInfo};
use std::path::PathBuf;

pub const MAX_RESULTS: usize = 30;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    App,
    Window,
    Action,
    Calc,
    Command,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::App => "App",
            Kind::Window => "Window",
            Kind::Action => "Action",
            Kind::Calc => "Result",
            Kind::Command => "Command",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub kind: Kind,
    pub title: String,
    pub sub: String,
    pub icon: Option<PathBuf>,
    /// `None` for a calculator result, which only fills the input.
    pub action: Option<Action>,
}

/// The app a window belongs to.
pub fn app_for<'a>(apps: &'a [App], app_id: &str) -> Option<&'a App> {
    if app_id.is_empty() {
        return None;
    }
    let is = |s: &str| s.eq_ignore_ascii_case(app_id);
    apps.iter()
        .find(|a| is(&a.id) || a.wm_class.as_deref().is_some_and(is))
        .or_else(|| {
            apps.iter()
                .find(|a| a.id.rsplit('.').next().is_some_and(is))
        })
}

/// A match that may become a result. Only the best ones are built.
enum Candidate<'a> {
    Window(&'a WindowInfo, Option<&'a App>),
    App(&'a App),
    Action(Action, String),
}

/// The name of a window's app, or what the window calls it.
fn app_name<'a>(window: &'a WindowInfo, app: Option<&'a App>) -> &'a str {
    app.map_or(&window.app_id, |a| &a.name)
}

impl Candidate<'_> {
    fn found(self) -> Found {
        match self {
            Candidate::Window(w, app) => {
                let name = app_name(w, app);
                let place = w.workspace.map_or("parked in the hatch".to_string(), |n| {
                    format!("workspace {n}")
                });
                Found {
                    kind: Kind::Window,
                    title: if w.title.is_empty() {
                        name.to_string()
                    } else {
                        w.title.clone()
                    },
                    sub: format!("{name}, {place}"),
                    icon: app.and_then(|a| a.icon.clone()),
                    action: Some(Action::FocusWindow(w.id)),
                }
            }
            Candidate::App(app) => Found {
                kind: Kind::App,
                title: app.name.clone(),
                sub: app.description.clone(),
                icon: app.icon.clone(),
                action: Some(Action::LaunchApp(app.id.clone())),
            },
            Candidate::Action(action, title) => Found {
                kind: Kind::Action,
                title,
                sub: String::new(),
                icon: None,
                action: Some(match action {
                    // These ask twice, which the session panel does.
                    Action::Quit | Action::Reboot | Action::PowerOff => {
                        Action::Panel(Panel::Session)
                    }
                    a => a,
                }),
            },
        }
    }
}

pub fn search(model: &Model, launches: &Launches, query: &str) -> Vec<Found> {
    if let Some(cmd) = query.strip_prefix('>') {
        let cmd = cmd.trim();
        return vec![Found {
            kind: Kind::Command,
            title: if cmd.is_empty() {
                "Type a command to run".into()
            } else {
                cmd.to_string()
            },
            sub: "Run in a shell".into(),
            icon: None,
            action: (!cmd.is_empty()).then(|| Action::Spawn(cmd.to_string())),
        }];
    }
    let q = query.trim();
    let mut scored: Vec<(f32, Candidate)> = Vec::new();

    for w in model.windows.iter() {
        let app = app_for(&model.apps, &w.app_id);
        let score = if q.is_empty() {
            // Below the used apps, in their own order.
            Some(if w.focused { 0.0 } else { 1.0 })
        } else {
            let name = app_name(w, app);
            match_fields(q, &[(&w.title, 1.0), (name, 0.9), (&w.app_id, 0.5)]).map(|s| s + 6.0)
        };
        if let Some(s) = score {
            scored.push((s, Candidate::Window(w, app)));
        }
    }

    for app in model.apps.iter() {
        let used = launches.count(&app.id);
        let score = if q.is_empty() {
            // The most used first, then everything by name.
            Some(if used > 0 {
                100.0 + used.min(1000) as f32
            } else {
                -100.0
            })
        } else {
            let keywords = app.keywords.join(" ");
            match_fields(
                q,
                &[
                    (&app.name, 1.0),
                    (&app.id, 0.6),
                    (&keywords, 0.6),
                    (&app.description, 0.4),
                ],
            )
            .map(|s| s + used.min(20) as f32 * 3.0 + 4.0)
        };
        if let Some(s) = score {
            scored.push((s, Candidate::App(app)));
        }
    }

    // Actions are only found by typing.
    if !q.is_empty() {
        let workspaces = model
            .workspaces
            .iter()
            .map(|w| w.id)
            .max()
            .unwrap_or(0)
            .max(model.config.general.workspaces);
        for action in launcher_actions(workspaces) {
            let name = describe_action(&action);
            if let Some(s) = match_fields(q, &[(&name, 0.9), (&keywords(&action), 0.9)]) {
                scored.push((s, Candidate::Action(action, name)));
            }
        }
    }

    // Stable: equal scores keep the order they were collected in.
    scored.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut out: Vec<Found> = Vec::with_capacity(MAX_RESULTS);
    if let Some(value) = calculate(q) {
        out.push(Found {
            kind: Kind::Calc,
            title: value,
            sub: format!("{q} ="),
            icon: None,
            action: None,
        });
    }
    let room = MAX_RESULTS - out.len();
    out.extend(scored.into_iter().take(room).map(|(_, c)| c.found()));
    if out.is_empty() && !q.is_empty() {
        out.push(Found {
            kind: Kind::Command,
            title: q.to_string(),
            sub: "Nothing found. Enter runs it in a shell".into(),
            icon: None,
            action: Some(Action::Spawn(q.to_string())),
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn app(id: &str, name: &str) -> App {
        App {
            id: id.into(),
            name: name.into(),
            ..App::default()
        }
    }

    fn model() -> Model {
        Model {
            apps: Arc::new(vec![
                app("org.mozilla.firefox", "Firefox"),
                app("files", "Files"),
                app("foot", "Foot"),
            ]),
            windows: Arc::new(vec![WindowInfo {
                id: 7,
                title: "fish in foot".into(),
                app_id: "foot".into(),
                workspace: Some(2),
                rect: Default::default(),
                focused: true,
                floating: false,
                fullscreen: false,
                pid: None,
            }]),
            ..Model::default()
        }
    }

    #[test]
    fn name_matches_come_first_and_use_boosts() {
        let m = model();
        let mut launches = Launches::default();
        let first = |l: &Launches, q: &str| {
            let found = search(&m, l, q);
            let app = found.iter().find(|f| f.kind == Kind::App);
            app.map(|f| f.title.clone()).unwrap_or_default()
        };
        assert_eq!(first(&launches, "fire"), "Firefox");
        assert_eq!(first(&launches, "fi"), "Files");
        for _ in 0..5 {
            launches.add("org.mozilla.firefox");
        }
        assert_eq!(first(&launches, "fi"), "Firefox");
    }

    #[test]
    fn windows_actions_commands_and_sums() {
        let m = model();
        let l = Launches::default();
        assert!(
            search(&m, &l, "fish")
                .iter()
                .any(|f| f.action == Some(Action::FocusWindow(7)))
        );
        assert_eq!(search(&m, &l, "lock")[0].action, Some(Action::Lock));
        assert_eq!(
            search(&m, &l, "> htop -d 5")[0].action,
            Some(Action::Spawn("htop -d 5".into()))
        );
        assert_eq!(search(&m, &l, "6*7")[0].title, "42");
        assert!(search(&m, &l, "").iter().any(|f| f.kind == Kind::App));
        assert_eq!(search(&m, &l, "qqqqqq")[0].kind, Kind::Command);
    }
}
