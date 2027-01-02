use super::*;
use aerolith_types::{Direction, Panel};

/// Turns every commented-out setting of the example into a real one.
fn uncommented() -> String {
    Config::example()
        .lines()
        .map(|l| match l.strip_prefix('#') {
            Some(rest) if !rest.is_empty() && !rest.starts_with(' ') => rest,
            _ => l,
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("aerolith-config-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("aerolith.toml")
}

#[test]
fn example_uncommented_is_the_defaults() {
    let (config, problems) = Config::parse(&uncommented());
    assert_eq!(problems, []);
    assert_eq!(config, Config::default());
    assert_eq!(
        Config::parse(Config::example()),
        (Config::default(), vec![])
    );
    assert_eq!(Config::parse(""), (Config::default(), vec![]));
}

#[test]
fn example_lists_every_default_bind() {
    let doc: toml_edit::DocumentMut = uncommented().parse().unwrap();
    let listed: Vec<(Mods, Trigger)> = doc["binds"]
        .as_table()
        .unwrap()
        .iter()
        .map(|(k, _)| binds::parse_keys(k).unwrap())
        .collect();
    let defaults = Config::default().binds;
    for b in &defaults {
        assert!(listed.contains(&(b.mods, b.trigger.clone())), "{}", b.label);
    }
    assert_eq!(listed.len(), defaults.len());
}

#[test]
fn default_binds_do_not_collide() {
    let binds = Config::default().binds;
    // Every label parsed (a failed one would be silently missing).
    assert_eq!(binds.len(), 10 + 16 + 4 + 30 + 24 + 9 + 12);
    for (i, a) in binds.iter().enumerate() {
        for b in &binds[i + 1..] {
            assert!(
                (a.mods, &a.trigger) != (b.mods, &b.trigger),
                "{} / {}",
                a.label,
                b.label
            );
        }
    }
}

#[test]
fn values_are_read() {
    let (c, problems) = Config::parse(
        r##"
autostart = ["a"]
[general]
terminal = "kitty"
layout = "master"
[input]
accel-profile = "flat"
[output."DP-1"]
mode = "3840x2160@143.999"
position = "2560,0"
rotate = 90
workspaces = [1, 2]
[theme.palette]
signal = "#ff8800"
[workspace-names]
2 = "web"
[env]
A = "b"
[desktop]
wallpaper = "~/w.png"
[[rule]]
app-id = "Fire*"
floating = true
size = "1200x800"
[[rule]]
title = "*video*"
floating = false
no-focus = true
"##,
    );
    assert_eq!(problems, []);
    assert_eq!(c.general.layout, LayoutName::Master);
    assert_eq!(c.input.accel_profile, Some(AccelProfile::Flat));
    let o = &c.outputs["DP-1"];
    assert_eq!(o.mode, Some((3840, 2160, Some(143_999))));
    assert_eq!((o.position, o.rotate), (Some((2560, 0)), 90));
    assert_eq!(o.workspaces, [1, 2]);
    assert_eq!(c.theme.palette["signal"], "#ff8800");
    assert_eq!(c.workspace_names[&2], "web");
    assert_eq!(c.env["A"], "b");
    assert_eq!(c.autostart, ["a"]);
    assert!(!c.desktop.wallpaper.as_ref().unwrap().starts_with("~"));
    // The default terminal binding follows the setting.
    let spawn = Action::Spawn("kitty".into());
    assert!(c.binds.iter().any(|b| b.action == spawn));

    let both = c.rule_for("firefox", "A VIDEO page");
    assert_eq!(both.floating, Some(false));
    assert_eq!(both.size, Some((1200, 800)));
    assert!(both.no_focus);
    assert_eq!(c.rule_for("foot", "shell"), Rule::default());
}

#[test]
fn binds_replace_remove_and_report() {
    let (c, problems) = Config::parse(
        r#"
[binds]
"Super+Q" = "none"
"mod4+F" = "quit"
"Super+Z" = { do = "volume +5", repeat = true, locked = true }
"super+z" = "lock"
"Win+MouseBack" = "focus-next"
"Super+nosuchkey" = "lock"
"Hyper+A" = "lock"
"Super+B" = "fly away"
"Super+C" = 3
"Super+D" = { repeat = true }
"#,
    );
    let lines: Vec<_> = problems.iter().map(|p| p.line.unwrap()).collect();
    assert_eq!(lines, [6, 8, 9, 10, 11, 12], "{problems:?}");
    let find = |keys: &str| {
        let (mods, trigger) = binds::parse_keys(keys).unwrap();
        c.binds
            .iter()
            .find(|b| b.mods == mods && b.trigger == trigger)
    };
    assert_eq!(find("Super+Q"), None);
    assert_eq!(find("Super+F").unwrap().action, Action::Quit);
    assert_eq!(find("Super+Z").unwrap().action, Action::Lock);
    assert_eq!(
        find("Super+MouseBack").unwrap().trigger,
        Trigger::Button(0x113)
    );
}

#[test]
fn key_names() {
    let key = |s| binds::parse_keys(s).unwrap().1;
    assert_eq!(key("Super+s"), key("SUPER+S"));
    assert_eq!(key("VolumeUp"), key("XF86AudioRaiseVolume"));
    assert_ne!(key("Next"), key("PageDown"));
    assert_eq!(key("Super"), Trigger::ModsOnly);
    for bad in ["", "+", "Super+", "Super++A", "A+Super", "Super+\0"] {
        assert!(binds::parse_keys(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn one_bad_value_keeps_the_neighbours() {
    let (c, problems) = Config::parse(
        r#"
[general]
inner-gap = "wide"
outer-gap = 3
border = -1
smart-gap = false
[input]
pointer-speed = 9.0
repeat-rate = 50
[output.X]
mode = "big"
rotate = 45
scale = 2
[theme]
text-size = 110
[bar]
edge = 1
seconds = true
[[rule]]
appid = "x"
[[rule]]
app-id = 4
[[rule]]
app-id = "y"
size = "huge"
[genral]
terminal = 1
"#,
    );
    assert_eq!(c.general.outer_gap, 3);
    assert_eq!((c.general.inner_gap, c.general.border), (8, 2));
    assert_eq!(c.input.repeat_rate, 50);
    assert_eq!(c.outputs["X"].scale, Some(2.0));
    assert!(c.bar.seconds);
    assert_eq!(c.rules.len(), 1);
    assert!(problems.iter().all(|p| p.line.is_some()), "{problems:?}");
    let said = |part: &str| problems.iter().any(|p| p.message.contains(part));
    assert!(said("did you mean `smart-gaps`"));
    assert!(said("did you mean `general`"));
    assert!(said("did you mean `app-id`"));
}

#[test]
fn unknown_palette_names_are_reported() {
    let text =
        "[theme.palette]\nsigal = \"#ff8800\"\nText-Dim = \"#ff8800\"\nobsidian = \"#000000\"\n";
    let (c, problems) = Config::parse(text);
    assert_eq!(
        problems,
        [Problem {
            line: Some(2),
            message: "unknown setting `theme.palette.sigal`, did you mean `signal`?".into(),
        }]
    );
    let kept: Vec<_> = c.theme.palette.keys().collect();
    assert_eq!(kept, ["Text-Dim", "obsidian"]);
    let path = scratch("palette");
    assert!(Config::set(&path, "theme.palette.sigal", "#ff8800").is_err());
}

#[test]
fn malformed_files_never_panic() {
    let samples = [
        "[",
        "a =",
        "= 1",
        "[general]\n[general]",
        "general = 3",
        "rule = 3",
        "rule = [1]",
        "output = []",
        "[output]\nDP = 1",
        "[[general]]\n",
        "binds = [\"a\"]",
        "autostart = [1, \"ok\"]",
        "[theme]\npalette = \"red\"",
        "[theme.palette]\nsignal = \"#gg0000\"",
        "[workspace-names]\nzero = \"a\"\n0 = \"b\"",
        "[env]\n\"a=b\" = \"c\"",
        "[idle]\nlock-after = 99999999999999",
        "[input]\nscroll-factor = nan",
        "[output.a]\nmode = \"1x1@inf\"",
        "[binds]\n\"\\u0000\" = \"lock\"",
        "[general]\n\"ü\" = 1",
    ];
    for text in samples {
        let (_, problems) = Config::parse(text);
        assert!(!problems.is_empty(), "{text:?}");
    }
    let deep = format!("a = {}{}", "[".repeat(100_000), "]".repeat(100_000));
    assert_eq!(Config::parse(&deep).1.len(), 1);
    // Every truncation of the example.
    let full = uncommented();
    for (i, _) in full.char_indices().step_by(37) {
        Config::parse(&full[..i]);
    }
}

#[test]
fn load_from_disk() {
    let path = scratch("load");
    let _ = std::fs::remove_file(&path);
    assert_eq!(Config::load(&path), (Config::default(), vec![]));
    std::fs::write(&path, [0xff, 0xfe]).unwrap();
    assert_eq!(Config::load(&path).1.len(), 1);
    assert_eq!(Config::load(path.parent().unwrap()).1.len(), 1);
    std::fs::write(&path, "[general]\nterminal = \"x\"").unwrap();
    assert_eq!(Config::load(&path).0.general.terminal, "x");
}

#[test]
fn set_keeps_comments_and_refuses_bad_values() {
    let path = scratch("set");
    let before = "# mine\n[theme] # colours\nmotion = \"full\" # calm\n\n[binds]\n\"Super+Z\" = { do = \"lock\", locked = true }\n# end\n";
    std::fs::write(&path, before).unwrap();
    for (key, value) in [
        ("theme.motion", "off"),
        ("theme.text-size", "125"),
        ("binds.Super+Z", "quit"),
        ("output.\"DP-1\".scale", "1.5"),
        ("general.smart-gaps", "off"),
        ("desktop.apps", "a, b"),
        ("general.terminal", "123"),
    ] {
        Config::set(&path, key, value).unwrap();
    }
    let text = std::fs::read_to_string(&path).unwrap();
    for kept in [
        "# mine",
        "[theme] # colours",
        "motion = \"off\" # calm",
        "# end",
        "locked = true",
    ] {
        assert!(text.contains(kept), "{kept} in {text}");
    }
    let (c, problems) = Config::parse(&text);
    assert_eq!(problems, [], "{text}");
    assert_eq!(c.theme.motion, Motion::Off);
    assert_eq!(c.theme.text_size, 125);
    assert_eq!(c.outputs["DP-1"].scale, Some(1.5));
    assert!(!c.general.smart_gaps);
    assert_eq!(c.desktop.apps, ["a", "b"]);
    assert_eq!(c.general.terminal, "123");

    for (key, value) in [
        ("theme.motion", "fast"),
        ("theme.text-size", "110"),
        ("general.inner-gap", "-1"),
        ("general.nope", "1"),
        ("nope", "1"),
        ("theme", "x"),
        ("rule.app-id", "x"),
        ("", "x"),
        ("binds.Super+Z", "dance"),
    ] {
        assert!(Config::set(&path, key, value).is_err(), "{key}={value}");
    }
    assert_eq!(std::fs::read_to_string(&path).unwrap(), text);

    std::fs::write(&path, "[broken").unwrap();
    assert!(Config::set(&path, "theme.motion", "off").is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "[broken");
}

#[test]
fn set_creates_the_file_and_follows_symlinks() {
    let path = scratch("create");
    let _ = std::fs::remove_file(&path);
    let link = path.with_file_name("link.toml");
    let _ = std::fs::remove_file(&link);
    Config::set(&path, "theme.scheme", "dusk").unwrap();
    std::os::unix::fs::symlink(&path, &link).unwrap();
    Config::set(&link, "bar.edge", "bottom").unwrap();
    assert!(std::fs::symlink_metadata(&link).unwrap().is_symlink());
    let (c, problems) = Config::load(&path);
    assert_eq!(problems, []);
    assert_eq!(c.theme.scheme, "dusk");
    assert_eq!(c.bar.edge, BarEdge::Bottom);
}

#[test]
fn every_action_round_trips() {
    use Action as A;
    let mut all = vec![
        A::CloseWindow,
        A::CloseWindowById(7),
        A::FocusWindow(u64::MAX),
        A::SendWindow {
            id: 7,
            workspace: 3,
        },
        A::FocusNext,
        A::FocusPrevious,
        A::FocusLast,
        A::ResizeWidth(-10),
        A::ResizeHeight(10),
        A::ToggleFloating,
        A::ToggleFullscreen,
        A::ToggleMaximize,
        A::ToggleSplit,
        A::CycleLayout,
        A::Workspace(3),
        A::WorkspaceNext,
        A::WorkspacePrevious,
        A::WorkspaceLast,
        A::MoveToWorkspace(3),
        A::TakeToWorkspace(3),
        A::ToggleHatch,
        A::ParkWindow,
        A::ClosePanel,
        A::DismissNotifications,
        A::ActivateNotification(1),
        A::DismissNotification(2),
        A::ToggleDoNotDisturb,
        A::Volume(5),
        A::Volume(0),
        A::SetVolume(40),
        A::ToggleMute,
        A::ToggleMicMute,
        A::SetAudioOutput(52),
        A::Brightness(-5),
        A::SetBrightness(60),
        A::MediaPlayPause,
        A::MediaNext,
        A::MediaPrevious,
        A::ToggleWifi,
        A::ToggleBluetooth,
        A::Screenshot,
        A::ScreenshotWindow,
        A::ScreenshotRegion,
        A::Lock,
        A::Suspend,
        A::Reboot,
        A::PowerOff,
        A::Quit,
        A::DisplaysOff,
        A::ReloadConfig,
        A::SwitchVt(2),
        A::None,
    ];
    for d in [
        Direction::Left,
        Direction::Right,
        Direction::Up,
        Direction::Down,
    ] {
        all.extend([
            A::Focus(d),
            A::Move(d),
            A::FocusOutput(d),
            A::MoveToOutput(d),
        ]);
    }
    all.extend(
        [
            Panel::Launcher,
            Panel::Overview,
            Panel::System,
            Panel::Controls,
            Panel::Notifications,
            Panel::Session,
            Panel::Settings,
            Panel::Help,
        ]
        .map(A::Panel),
    );
    for s in [
        "foot -e htop",
        "",
        " padded ",
        "\"quoted\"",
        "\"a b\" c \"d\"",
        "a \\ b",
        "Ünï 🌍",
    ] {
        let s = s.to_string();
        all.extend([
            A::Spawn(s.clone()),
            A::LaunchApp(s.clone()),
            A::ConnectWifi(s.clone()),
            A::ToggleBluetoothDevice(s.clone()),
            A::SetScheme(s.clone()),
            A::InvokeNotification {
                id: 4,
                key: s.clone(),
            },
            A::SetConfig {
                key: "theme.motion".into(),
                value: s.clone(),
            },
            A::SetConfig {
                key: "output.\"A B\".scale".into(),
                value: s,
            },
        ]);
    }
    for a in all {
        let text = format_action(&a);
        assert_eq!(parse_action(&text), Ok(a.clone()), "{text:?}");
        assert!(!describe_action(&a).is_empty());
    }
}

#[test]
fn action_errors_say_what_was_expected() {
    for bad in [
        "",
        "focus",
        "focus north",
        "workspace 0",
        "volume loud",
        "lock now",
        "set-config x",
    ] {
        assert!(parse_action(bad).is_err(), "{bad:?}");
    }
    let error = |text| parse_action(text).unwrap_err();
    assert!(error("focus north").contains("focus left"));
    assert!(error("toggle-fulscreen").contains("toggle-fullscreen"));
    assert_eq!(
        parse_action("spawn \"/opt/My App/run\""),
        Ok(Action::Spawn("\"/opt/My App/run\"".into()))
    );
}
