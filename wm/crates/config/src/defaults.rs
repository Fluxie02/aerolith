//! Default values. These are product decisions; the example file documents them.

use crate::*;

impl Default for General {
    fn default() -> Self {
        General {
            layout: LayoutName::Dwindle,
            inner_gap: 8,
            outer_gap: 8,
            smart_gaps: true,
            border: 2,
            focus_follows_mouse: true,
            workspaces: 5,
            terminal: "foot".into(),
            confirm_exit: true,
            xwayland: true,
            screenshot_dir: crate::read::expand_home("~/Pictures/Screenshots"),
        }
    }
}

impl Default for Input {
    fn default() -> Self {
        Input {
            kb_layout: String::new(),
            kb_variant: String::new(),
            kb_options: String::new(),
            kb_model: String::new(),
            repeat_rate: 30,
            repeat_delay: 400,
            numlock: true,
            pointer_speed: 0.0,
            accel_profile: None,
            natural_scroll: false,
            scroll_factor: 1.0,
            touchpad_tap: true,
            touchpad_natural_scroll: true,
            touchpad_disable_while_typing: true,
            cursor_theme: "default".into(),
            cursor_size: 24,
        }
    }
}

impl Default for Output {
    fn default() -> Self {
        Output {
            enabled: true,
            mode: None,
            scale: None,
            position: None,
            rotate: 0,
            flipped: false,
            vrr: Vrr::Fullscreen,
            oled: false,
            bar: true,
            workspaces: Vec::new(),
        }
    }
}

impl Default for Theme {
    fn default() -> Self {
        Theme {
            scheme: "limb".into(),
            motion: Motion::Full,
            density: Density::Standard,
            text_size: 100,
            font_sans: "Inter".into(),
            font_mono: "JetBrains Mono".into(),
            palette: BTreeMap::new(),
        }
    }
}

impl Default for Bar {
    fn default() -> Self {
        Bar {
            enabled: true,
            edge: BarEdge::Top,
            window_title: true,
            media: true,
            audio: true,
            network: true,
            bluetooth: true,
            battery: true,
            telemetry: false,
            clock_24h: true,
            seconds: false,
        }
    }
}

impl Default for Desktop {
    fn default() -> Self {
        Desktop {
            enabled: true,
            wallpaper: None,
            apps: Vec::new(),
        }
    }
}

impl Default for Gaming {
    fn default() -> Self {
        Gaming {
            direct_scanout: true,
            quiet_fullscreen: true,
        }
    }
}

impl Default for Idle {
    fn default() -> Self {
        Idle {
            lock_after: 600,
            displays_off_after: 660,
            suspend_after: 0,
            lock_before_sleep: true,
        }
    }
}

impl Default for Notifications {
    fn default() -> Self {
        Notifications {
            enabled: true,
            timeout_ms: 6000,
        }
    }
}
