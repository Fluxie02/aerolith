//! Keys and clicks to actions, hit areas, damage, and hostile input, through
//! the public interface.

#[path = "../examples/common/mod.rs"]
mod common;

use aerolith_shell::{Job, Key, Model, Painted, Painter, Surface, Target, Ui};
use aerolith_types::*;
use std::sync::Arc;

const SURFACES: [Surface; 6] = [
    Surface::Ground,
    Surface::Bar,
    Surface::Panel,
    Surface::Notices,
    Surface::Osd,
    Surface::Lock,
];
const PANELS: [Panel; 8] = [
    Panel::Launcher,
    Panel::Overview,
    Panel::System,
    Panel::Controls,
    Panel::Notifications,
    Panel::Session,
    Panel::Settings,
    Panel::Help,
];

fn demo(size: (i32, i32)) -> Model {
    let dir = std::env::temp_dir().join("aerolith-shell-test");
    common::model(&dir, "limb", size, 1.0)
}

fn ui() -> Ui {
    Ui::new(demo((1920, 1080)), None)
}

fn text(ui: &mut Ui, s: &str) -> Vec<Action> {
    ui.key(Key::Text(s.into())).actions
}

fn enter(ui: &mut Ui) -> Vec<Action> {
    ui.key(Key::Enter).actions
}

fn paint(painter: &mut Painter, ui: &Ui, surface: Surface, scale: f64) -> Option<Painted> {
    let o = ui.model.outputs.first()?.rect;
    let r = ui.placement(surface, (o.w, o.h))?;
    Some(painter.paint(&Job {
        surface,
        output: "DP-1".into(),
        size: (r.w, r.h),
        scale,
        oled: false,
        model: ui.model.clone(),
        panel: ui.view(),
    }))
}

#[test]
fn launcher_runs_the_first_result_and_closes() {
    let mut ui = ui();
    ui.open(Panel::Launcher);
    assert!(text(&mut ui, "firef").is_empty());
    assert_eq!(
        enter(&mut ui),
        [Action::LaunchApp("org.mozilla.firefox".into())]
    );
    assert_eq!(ui.panel(), None);

    ui.open(Panel::Launcher);
    text(&mut ui, "> foot -e htop");
    assert_eq!(enter(&mut ui), [Action::Spawn("foot -e htop".into())]);

    ui.open(Panel::Launcher);
    text(&mut ui, "6*7");
    assert!(enter(&mut ui).is_empty());
    assert_eq!(ui.panel(), Some(Panel::Launcher), "a sum fills the input");

    // Escape clears first, then closes.
    ui.key(Key::Escape);
    assert_eq!(ui.panel(), Some(Panel::Launcher));
    ui.key(Key::Escape);
    assert_eq!(ui.panel(), None);
}

#[test]
fn power_off_needs_a_second_enter() {
    let mut ui = ui();
    ui.open(Panel::Session);
    ui.key(Key::End);
    assert!(enter(&mut ui).is_empty());
    assert_eq!(enter(&mut ui), [Action::PowerOff]);

    ui.open(Panel::Session);
    ui.key(Key::End);
    enter(&mut ui);
    ui.key(Key::Up);
    assert!(enter(&mut ui).is_empty(), "moving forgets the confirmation");
    ui.key(Key::Escape);
    assert_eq!(
        ui.panel(),
        Some(Panel::Session),
        "escape cancels the question"
    );
    ui.key(Key::Escape);
    assert_eq!(ui.panel(), None);

    ui.open(Panel::Session);
    assert_eq!(enter(&mut ui), [Action::Lock]);
}

#[test]
fn overview_keys() {
    let mut ui = ui();
    ui.open(Panel::Overview);
    ui.key(Key::Right);
    assert_eq!(enter(&mut ui), [Action::Workspace(2)]);

    ui.open(Panel::Overview);
    assert_eq!(text(&mut ui, "4"), [Action::Workspace(4)]);

    ui.open(Panel::Overview);
    ui.key(Key::Right);
    assert_eq!(
        ui.key(Key::Delete).actions,
        [Action::CloseWindowById(2)],
        "the first window of the chosen workspace"
    );
    ui.key(Key::Tab);
    ui.key(Key::Tab);
    assert_eq!(ui.key(Key::Delete).actions, [Action::CloseWindowById(3)]);
    text(&mut ui, "m");
    assert_eq!(
        text(&mut ui, "5"),
        [Action::SendWindow {
            id: 2,
            workspace: 5
        }]
    );
    assert_eq!(ui.panel(), Some(Panel::Overview));
}

#[test]
fn settings_and_controls_send_actions() {
    let mut ui = ui();
    ui.open(Panel::Settings);
    // The first row is the schemes, starting at the current one.
    ui.key(Key::Right);
    assert_eq!(enter(&mut ui), [Action::SetScheme("bathyal".into())]);
    ui.key(Key::Down);
    ui.key(Key::Down);
    ui.key(Key::Down);
    assert_eq!(
        enter(&mut ui),
        [Action::SetConfig {
            key: "theme.motion".into(),
            value: "full".into()
        }]
    );

    ui.open(Panel::Controls);
    assert_eq!(ui.key(Key::Right).actions, [Action::Volume(5)]);
    assert_eq!(text(&mut ui, "m"), [Action::ToggleMute]);

    ui.open(Panel::Notifications);
    assert_eq!(enter(&mut ui), [Action::ToggleDoNotDisturb]);
    ui.key(Key::Down);
    ui.key(Key::Down);
    assert_eq!(
        ui.key(Key::Delete).actions,
        [Action::DismissNotification(1)]
    );
}

#[test]
fn selection_survives_model_changes() {
    let mut ui = ui();
    ui.open(Panel::Controls);
    ui.key(Key::End);
    assert!(!ui.model_changed());
    ui.model.media = None;
    ui.model.audio = None;
    ui.model.bluetooth = None;
    ui.model.network = None;
    assert!(ui.model_changed());
    ui.key(Key::Enter);
    ui.key(Key::Down);
}

#[test]
fn every_click_in_every_panel_is_handled() {
    let mut painter = Painter::new();
    for panel in PANELS {
        let mut ui = ui();
        ui.open(panel);
        let painted = paint(&mut painter, &ui, Surface::Panel, 1.0).expect("panel");
        let ids: Vec<u32> = painted
            .hits
            .iter()
            .filter_map(|h| match h.target {
                Target::Ui(id) => Some(id),
                _ => None,
            })
            .collect();
        assert!(!ids.is_empty(), "{panel:?}");
        for id in ids {
            ui.open(panel);
            ui.hover(Some(id));
            ui.scroll(1.0);
            ui.click(id, 0.5, 0.5);
        }
    }
}

/// Hits lie on their surface, `Ui` ids are unique, and two hits only overlap
/// when one is meant to be under the other.
fn check_hits(painted: &Painted, size: (i32, i32), what: &str) {
    let mut ids = std::collections::HashSet::new();
    for (i, h) in painted.hits.iter().enumerate() {
        let r = h.rect;
        assert!(
            r.x >= -1 && r.y >= -1 && r.right() <= size.0 + 1 && r.bottom() <= size.1 + 1,
            "{what}: {h:?} outside {size:?}"
        );
        if let Target::Ui(id) = h.target {
            assert!(ids.insert(id), "{what}: id {id:#x} twice");
        }
        for later in &painted.hits[i + 1..] {
            if !r.intersects(&later.rect) {
                continue;
            }
            let l = later.rect;
            let inside =
                l.x >= r.x && l.y >= r.y && l.right() <= r.right() && l.bottom() <= r.bottom();
            let under = matches!(h.target, Target::Block | Target::Scroll(..));
            // Windows of a miniature may overlap, as floating windows do.
            let windows = matches!((&h.target, &later.target),
                (Target::Ui(a), Target::Ui(b)) if a >> 24 >= 4 && b >> 24 >= 4);
            assert!(
                inside || under || windows,
                "{what}: {h:?} overlaps {later:?}"
            );
        }
    }
}

fn hostile(size: (i32, i32)) -> Model {
    let nasty = "\u{202e}עברית\n\t\0👩‍👩‍👧‍👦 ".repeat(200) + &"W".repeat(5000);
    let mut m = demo(size);
    let mut windows = (*m.windows).clone();
    for w in &mut windows {
        w.title = nasty.clone();
        w.app_id = nasty.clone();
        w.rect = Rect::new(i32::MIN / 4, -50_000, i32::MAX / 4, 3);
    }
    let one = windows[0].clone();
    windows.extend((100..160).map(|id| WindowInfo { id, ..one.clone() }));
    m.windows = Arc::new(windows);
    let mut apps = (*m.apps).clone();
    for a in &mut apps {
        a.name = nasty.clone();
        a.description = nasty.clone();
        a.icon = Some("/does/not/exist.png".into());
    }
    m.apps = Arc::new(apps);
    let mut ws = (*m.workspaces).clone();
    ws[0].name = nasty.clone();
    m.workspaces = Arc::new(ws);
    m.notices = (0..30)
        .map(|i| Notification {
            id: i,
            app: nasty.clone(),
            summary: nasty.clone(),
            body: nasty.clone(),
            actions: (0..20).map(|_| (nasty.clone(), nasty.clone())).collect(),
            ..Notification::default()
        })
        .collect();
    m.history = Arc::new(m.notices.clone());
    m.config_errors = Arc::new(vec![nasty.clone(); 100]);
    m.media = Some(Media {
        title: nasty.clone(),
        artist: nasty.clone(),
        ..Media::default()
    });
    m.battery = Some(Battery {
        percent: u32::MAX,
        charging: false,
        minutes_left: None,
    });
    m.audio = Some(Audio {
        volume: u32::MAX,
        ..Audio::default()
    });
    m.telemetry = Some(Arc::new(Telemetry {
        cores: vec![f32::NAN; 4096],
        cpu: f32::INFINITY,
        ..Telemetry::default()
    }));
    m.lock.typed = usize::MAX;
    m.lock.user = nasty.clone();
    m.lock.message = Some(nasty.clone());
    m.osd = Some(aerolith_shell::Osd::Message(nasty));
    m.hatch_open = true;
    m
}

#[test]
fn hit_areas_and_hostile_input_at_every_size() {
    let mut painter = Painter::new();
    let sizes = [
        (3840, 2160),
        (1920, 1080),
        (1366, 768),
        (1024, 600),
        (1080, 1920),
        (480, 320),
        (40, 30),
        (1, 1),
        (12000, 200),
    ];
    for size in sizes {
        for (nasty, big) in [(false, false), (false, true), (true, false)] {
            let mut model = if nasty { hostile(size) } else { demo(size) };
            if big {
                let mut c = (*model.config).clone();
                c.theme.text_size = 150;
                c.theme.density = aerolith_config::Density::Comfortable;
                c.general.workspaces = 10;
                model.config = Arc::new(c);
            }
            let mut ui = Ui::new(model, None);
            for panel in PANELS {
                ui.open(panel);
                for surface in SURFACES {
                    if surface != Surface::Panel && panel != Panel::Launcher {
                        continue;
                    }
                    // Huge sizes at a fractional scale would only be slow.
                    let scale = if size.0 < 2000 { 1.5 } else { 1.0 };
                    let Some(r) = ui.placement(surface, size) else {
                        continue;
                    };
                    let p = paint(&mut painter, &ui, surface, scale).expect("placed");
                    if p.whole {
                        common::Picture::default().apply(&p);
                    }
                    check_hits(
                        &p,
                        (r.w, r.h),
                        &format!("{surface:?} {panel:?} {size:?} nasty={nasty} big={big}"),
                    );
                }
                for key in [
                    Key::Down,
                    Key::End,
                    Key::Text("é👩".into()),
                    Key::Backspace,
                    Key::DeleteWord,
                    Key::PageUp,
                    Key::Tab,
                    Key::Right,
                ] {
                    ui.key(key);
                }
            }
        }
    }
}

/// A picture redrawn in parts must equal one drawn in one go.
#[test]
fn damage_gives_the_same_picture_as_a_full_paint() {
    let mut kept = Painter::new();
    for surface in [
        Surface::Bar,
        Surface::Ground,
        Surface::Panel,
        Surface::Notices,
    ] {
        let mut ui = ui();
        ui.open(Panel::Controls);
        let first = paint(&mut kept, &ui, surface, 1.5).expect("surface");
        assert!(first.whole);
        let mut picture = common::Picture::default();
        picture.apply(&first);
        let same = paint(&mut kept, &ui, surface, 1.5).expect("surface");
        assert!(!same.whole && same.tiles.is_empty(), "{surface:?}");
        let before = picture.clone();

        ui.model.time.minute = 59;
        ui.model.audio.as_mut().expect("audio").volume = 77;
        ui.model.notices[0].summary = "Something else".into();
        let mut windows = (*ui.model.windows).clone();
        windows[0].title = "A new title".into();
        ui.model.windows = Arc::new(windows);
        ui.model_changed();

        let partial = paint(&mut kept, &ui, surface, 1.5).expect("surface");
        assert!(!partial.whole && !partial.tiles.is_empty(), "{surface:?}");
        picture.apply(&partial);
        let full = paint(&mut Painter::new(), &ui, surface, 1.5).expect("surface");
        let mut fresh = common::Picture::default();
        fresh.apply(&full);
        let differing = picture
            .pixels
            .iter()
            .zip(&fresh.pixels)
            .filter(|(a, b)| a.abs_diff(**b) > 8)
            .count();
        assert_eq!(differing, 0, "{surface:?}");
        // Nothing but what changed was sent.
        let sent: i64 = partial
            .tiles
            .iter()
            .map(|t| t.rect.w as i64 * t.rect.h as i64)
            .sum();
        assert!(sent < partial.width as i64 * partial.height as i64);
        assert!(before.pixels != picture.pixels, "{surface:?}");
    }
}

#[test]
fn an_unreadable_wallpaper_looks_like_none() {
    let picture = |wallpaper: Option<&str>| {
        let mut ui = ui();
        let mut config = (*ui.model.config).clone();
        config.desktop.wallpaper = wallpaper.map(Into::into);
        ui.model.config = Arc::new(config);
        let painted = paint(&mut Painter::new(), &ui, Surface::Ground, 1.0).expect("desktop");
        let mut picture = common::Picture::default();
        picture.apply(&painted);
        picture.pixels
    };
    assert!(picture(None) == picture(Some("/does/not/exist.png")));
}

#[test]
fn the_wheel_switches_workspaces_only_over_the_workspaces() {
    let mut ui = ui();
    ui.model.workspaces = Arc::new(
        (1..=60)
            .map(|id| WorkspaceInfo {
                id,
                name: id.to_string(),
                output: "DP-1".into(),
                windows: 0,
                visible: id == 1,
                focused: id == 1,
                urgent: false,
            })
            .collect(),
    );
    let bar = paint(&mut Painter::new(), &ui, Surface::Bar, 1.0).expect("bar");
    let right = |wanted: fn(&Target) -> bool| {
        let hits = bar.hits.iter().filter(|h| wanted(&h.target));
        hits.map(|h| h.rect.right()).max().expect("a target")
    };
    let wheel = right(|t| matches!(t, Target::Scroll(Action::WorkspacePrevious, _)));
    let boxes = right(|t| matches!(t, Target::Action(Action::Workspace(_))));
    assert!((boxes..=boxes + 3).contains(&wheel), "{boxes} {wheel}");
}
