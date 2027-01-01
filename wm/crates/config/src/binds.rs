//! Key names and the default key bindings.

use crate::{Bind, Mods, Trigger};
use aerolith_types::{Action, Direction, Panel};
use xkbcommon::xkb;

const BTN_LEFT: u32 = 0x110;
const BTN_RIGHT: u32 = 0x111;
const BTN_MIDDLE: u32 = 0x112;
/// The thumb buttons of ordinary mice report as `BTN_SIDE` and `BTN_EXTRA`.
const BTN_BACK: u32 = 0x113;
const BTN_FORWARD: u32 = 0x114;

/// Friendly names, checked before xkb (where `Next` would mean Page Down).
const FRIENDLY: [(&str, &str); 18] = [
    ("volumeup", "XF86AudioRaiseVolume"),
    ("volumedown", "XF86AudioLowerVolume"),
    ("mute", "XF86AudioMute"),
    ("micmute", "XF86AudioMicMute"),
    ("brightnessup", "XF86MonBrightnessUp"),
    ("brightnessdown", "XF86MonBrightnessDown"),
    ("play", "XF86AudioPlay"),
    ("playpause", "XF86AudioPlay"),
    ("next", "XF86AudioNext"),
    ("previous", "XF86AudioPrev"),
    ("enter", "Return"),
    ("esc", "Escape"),
    ("pageup", "Page_Up"),
    ("pagedown", "Page_Down"),
    ("printscreen", "Print"),
    (",", "comma"),
    (".", "period"),
    ("`", "grave"),
];

fn modifier(name: &str, mods: &mut Mods) -> bool {
    let flag = match name.to_ascii_lowercase().as_str() {
        "super" | "mod4" | "logo" | "win" => &mut mods.logo,
        "ctrl" | "control" => &mut mods.ctrl,
        "alt" | "mod1" => &mut mods.alt,
        "shift" => &mut mods.shift,
        _ => return false,
    };
    *flag = true;
    true
}

fn trigger(name: &str) -> Option<Trigger> {
    let lower = name.to_ascii_lowercase();
    Some(match lower.as_str() {
        "mouseleft" => Trigger::Button(BTN_LEFT),
        "mouseright" => Trigger::Button(BTN_RIGHT),
        "mousemiddle" => Trigger::Button(BTN_MIDDLE),
        "mouseback" => Trigger::Button(BTN_BACK),
        "mouseforward" => Trigger::Button(BTN_FORWARD),
        "wheelup" => Trigger::WheelUp,
        "wheeldown" => Trigger::WheelDown,
        _ => {
            let name = FRIENDLY.iter().find(|f| f.0 == lower).map_or(name, |f| f.1);
            // xkbcommon takes a C string.
            if name.contains('\0') {
                return None;
            }
            let sym = xkb::keysym_from_name(name, xkb::KEYSYM_CASE_INSENSITIVE).raw();
            if sym == 0 {
                return None;
            }
            Trigger::Key(sym)
        }
    })
}

/// `Super+Shift+S` to its modifiers and trigger.
pub(crate) fn parse_keys(text: &str) -> Result<(Mods, Trigger), String> {
    let mut parts: Vec<&str> = text.split('+').map(str::trim).collect();
    let mut mods = Mods::default();
    let Some(last) = parts.pop().filter(|p| !p.is_empty()) else {
        return Err(format!("`{text}` names no key"));
    };
    for part in parts {
        if !modifier(part, &mut mods) {
            return Err(format!(
                "`{part}` in `{text}` is not a modifier (Super, Ctrl, Alt, Shift)"
            ));
        }
    }
    if modifier(last, &mut mods) {
        return Ok((mods, Trigger::ModsOnly));
    }
    match trigger(last) {
        Some(t) => Ok((mods, t)),
        None => Err(format!("`{last}` in `{text}` is not a key name")),
    }
}

/// The bindings that exist before the user's file is read.
pub(crate) fn defaults(terminal: &str) -> Vec<Bind> {
    use Action as A;
    use Direction::{Down, Left, Right, Up};
    let mut out = Vec::with_capacity(128);
    let mut add = |label: String, action: A, repeat: bool, locked: bool| {
        // The labels are constants; a test checks that every one parses.
        if let Ok((mods, trigger)) = parse_keys(&label) {
            out.push(Bind {
                mods,
                trigger,
                action,
                repeat,
                locked,
                label,
            });
        }
    };
    let simple = [
        ("Super+Return", A::Spawn(terminal.to_string())),
        ("Super+Q", A::CloseWindow),
        ("Super+Space", A::Panel(Panel::Launcher)),
        ("Super", A::Panel(Panel::Launcher)),
        ("Super+Tab", A::Panel(Panel::Overview)),
        ("Super+F", A::ToggleFullscreen),
        ("Super+M", A::ToggleMaximize),
        ("Super+V", A::ToggleFloating),
        ("Super+T", A::ToggleSplit),
        ("Super+Y", A::CycleLayout),
    ];
    for (keys, action) in simple {
        add(keys.into(), action, false, false);
    }
    for (arrow, vim, dir) in [
        ("Left", "H", Left),
        ("Down", "J", Down),
        ("Up", "K", Up),
        ("Right", "L", Right),
    ] {
        for key in [arrow, vim] {
            add(format!("Super+{key}"), A::Focus(dir), false, false);
            add(format!("Super+Shift+{key}"), A::Move(dir), false, false);
        }
    }
    for (arrow, action) in [
        ("Left", A::ResizeWidth(-5)),
        ("Right", A::ResizeWidth(5)),
        ("Up", A::ResizeHeight(-5)),
        ("Down", A::ResizeHeight(5)),
    ] {
        add(format!("Super+Ctrl+{arrow}"), action, true, false);
    }
    for n in 1..=10u32 {
        let key = n % 10;
        add(format!("Super+{key}"), A::Workspace(n), false, false);
        add(
            format!("Super+Shift+{key}"),
            A::MoveToWorkspace(n),
            false,
            false,
        );
        add(
            format!("Super+Ctrl+{key}"),
            A::TakeToWorkspace(n),
            false,
            false,
        );
    }
    let more = [
        ("Super+PageUp", A::WorkspacePrevious),
        ("Super+PageDown", A::WorkspaceNext),
        ("Super+WheelUp", A::WorkspacePrevious),
        ("Super+WheelDown", A::WorkspaceNext),
        ("Super+grave", A::WorkspaceLast),
        ("Alt+Tab", A::FocusLast),
        ("Super+comma", A::FocusOutput(Left)),
        ("Super+period", A::FocusOutput(Right)),
        ("Super+Shift+comma", A::MoveToOutput(Left)),
        ("Super+Shift+period", A::MoveToOutput(Right)),
        ("Super+S", A::ToggleHatch),
        ("Super+Shift+S", A::ParkWindow),
        ("Super+N", A::Panel(Panel::Notifications)),
        ("Super+A", A::Panel(Panel::Controls)),
        ("Super+I", A::Panel(Panel::Settings)),
        ("Super+Escape", A::Panel(Panel::Session)),
        ("Ctrl+Shift+Escape", A::Panel(Panel::System)),
        ("Super+F1", A::Panel(Panel::Help)),
        ("Super+Shift+X", A::Lock),
        ("Print", A::Screenshot),
        ("Shift+Print", A::ScreenshotRegion),
        ("Alt+Print", A::ScreenshotWindow),
        ("Super+Shift+R", A::ReloadConfig),
        ("Super+Shift+E", A::Quit),
    ];
    for (keys, action) in more {
        add(keys.into(), action, false, false);
    }
    for (keys, action, repeat) in [
        ("VolumeUp", A::Volume(5), true),
        ("VolumeDown", A::Volume(-5), true),
        ("Mute", A::ToggleMute, false),
        ("MicMute", A::ToggleMicMute, false),
        ("BrightnessUp", A::Brightness(5), true),
        ("BrightnessDown", A::Brightness(-5), true),
        ("Play", A::MediaPlayPause, false),
        ("Next", A::MediaNext, false),
        ("Previous", A::MediaPrevious, false),
    ] {
        add(keys.into(), action, repeat, true);
    }
    for n in 1..=12 {
        add(format!("Ctrl+Alt+F{n}"), A::SwitchVt(n), false, true);
    }
    out
}
