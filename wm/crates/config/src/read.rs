//! Reading the file. Every value is checked on its own, so one mistake costs
//! only that value.

use crate::*;
use std::ops::{Range, RangeInclusive};
use toml_edit::{Document, Item, TableLike, Value};

pub(crate) struct Parsed {
    pub config: Config,
    pub problems: Vec<Problem>,
    /// Some value had the wrong TOML type (used by `set` to pick a message).
    pub wrong_type: bool,
}

/// `~` and `~/...` become paths under `$HOME`.
pub(crate) fn expand_home(path: &str) -> PathBuf {
    let rest = match path.strip_prefix('~') {
        Some("") => Some(""),
        Some(r) => r.strip_prefix('/'),
        None => None,
    };
    match (rest, std::env::var_os("HOME").filter(|h| !h.is_empty())) {
        (Some(""), Some(home)) => PathBuf::from(home),
        (Some(rest), Some(home)) => PathBuf::from(home).join(rest),
        _ => PathBuf::from(path),
    }
}

/// The known name that `word` is probably a typo of.
pub(crate) fn closest<'a>(word: &str, known: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    let squash = |s: &str| s.to_lowercase().replace(['-', '_'], "");
    let w: Vec<char> = squash(word).chars().collect();
    if w.len() > 64 {
        return None;
    }
    known
        .into_iter()
        .map(|k| (distance(&w, &squash(k).chars().collect::<Vec<_>>()), k))
        .filter(|(d, k)| *d <= 2 && *d * 3 <= k.len())
        .min_by_key(|(d, _)| *d)
        .map(|(_, k)| k)
}

fn distance(a: &[char], b: &[char]) -> usize {
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let next = (diagonal + usize::from(ca != cb))
                .min(row[j] + 1)
                .min(row[j + 1] + 1);
            diagonal = row[j + 1];
            row[j + 1] = next;
        }
    }
    row[b.len()]
}

/// One `key = value` with where it is.
struct Field<'a> {
    key: &'a str,
    /// `general.inner-gap`, for messages.
    name: String,
    span: Option<Range<usize>>,
    item: &'a Item,
}

struct Reader<'t> {
    text: &'t str,
    problems: Vec<Problem>,
    wrong_type: bool,
}

const SECTIONS: [&str; 14] = [
    "general",
    "input",
    "output",
    "theme",
    "bar",
    "desktop",
    "gaming",
    "idle",
    "notifications",
    "binds",
    "rule",
    "autostart",
    "env",
    "workspace-names",
];

const GENERAL: [&str; 11] = [
    "layout",
    "inner-gap",
    "outer-gap",
    "smart-gaps",
    "border",
    "focus-follows-mouse",
    "workspaces",
    "terminal",
    "confirm-exit",
    "xwayland",
    "screenshot-dir",
];
const INPUT: [&str; 16] = [
    "kb-layout",
    "kb-variant",
    "kb-options",
    "kb-model",
    "repeat-rate",
    "repeat-delay",
    "numlock",
    "pointer-speed",
    "accel-profile",
    "natural-scroll",
    "scroll-factor",
    "touchpad-tap",
    "touchpad-natural-scroll",
    "touchpad-disable-while-typing",
    "cursor-theme",
    "cursor-size",
];
const OUTPUT: [&str; 10] = [
    "enabled",
    "mode",
    "scale",
    "position",
    "rotate",
    "flipped",
    "vrr",
    "oled",
    "bar",
    "workspaces",
];
const THEME: [&str; 7] = [
    "scheme",
    "motion",
    "density",
    "text-size",
    "font-sans",
    "font-mono",
    "palette",
];
/// The colour roles the shell's theme knows, other spellings last.
const PALETTE: [&str; 16] = [
    "background",
    "surface",
    "surface2",
    "grid",
    "text",
    "dim",
    "signal",
    "link",
    "caution",
    "critical",
    "nominal",
    "obsidian",
    "textdim",
    "text_dim",
    "text-dim",
    "applink",
];
const BAR: [&str; 11] = [
    "enabled",
    "edge",
    "window-title",
    "media",
    "audio",
    "network",
    "bluetooth",
    "battery",
    "telemetry",
    "clock-24h",
    "seconds",
];
const DESKTOP: [&str; 3] = ["enabled", "wallpaper", "apps"];
const GAMING: [&str; 2] = ["direct-scanout", "quiet-fullscreen"];
const IDLE: [&str; 4] = [
    "lock-after",
    "displays-off-after",
    "suspend-after",
    "lock-before-sleep",
];
const NOTIFICATIONS: [&str; 2] = ["enabled", "timeout-ms"];
const RULE: [&str; 8] = [
    "app-id",
    "title",
    "workspace",
    "floating",
    "size",
    "fullscreen",
    "parked",
    "no-focus",
];
const BIND: [&str; 3] = ["do", "repeat", "locked"];

fn put<T>(slot: &mut T, value: Option<T>) {
    if let Some(v) = value {
        *slot = v;
    }
}

/// `3840x2160` or `3840x2160@143.999`.
fn mode(s: &str) -> Option<(u16, u16, Option<u32>)> {
    let (size, rate) = match s.split_once('@') {
        Some((size, rate)) => (size, Some(rate)),
        None => (s, None),
    };
    let (w, h) = size.split_once('x')?;
    let w: u16 = w.trim().parse().ok().filter(|&n| n > 0)?;
    let h: u16 = h.trim().parse().ok().filter(|&n| n > 0)?;
    let mhz = match rate {
        Some(r) => {
            let hz: f64 = r.trim().trim_end_matches("Hz").trim().parse().ok()?;
            if !(1.0..=2000.0).contains(&hz) {
                return None;
            }
            Some((hz * 1000.0).round() as u32)
        }
        None => None,
    };
    Some((w, h, mhz))
}

fn position(s: &str) -> Option<(i32, i32)> {
    let (x, y) = s.split_once(',')?;
    Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
}

fn size(s: &str) -> Option<(i32, i32)> {
    let (w, h) = s.split_once('x')?;
    let side = |n: &str| n.trim().parse().ok().filter(|n| (1..=65535).contains(n));
    Some((side(w)?, side(h)?))
}

fn color(s: &str) -> Option<String> {
    let hex = s.strip_prefix('#')?;
    (hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit())).then(|| s.to_string())
}

impl Reader<'_> {
    fn line(&self, span: &Option<Range<usize>>) -> Option<usize> {
        let start = span.as_ref()?.start.min(self.text.len());
        let before = &self.text.as_bytes()[..start];
        Some(before.iter().filter(|&&b| b == b'\n').count() + 1)
    }

    fn report(&mut self, span: &Option<Range<usize>>, message: String) {
        let line = self.line(span);
        self.problems.push(Problem { line, message });
    }

    fn fields_of<'a>(&self, table: &'a dyn TableLike, prefix: &str) -> Vec<Field<'a>> {
        table
            .iter()
            .filter(|(_, item)| !item.is_none())
            .map(|(key, item)| {
                let span = table
                    .get_key_value(key)
                    .and_then(|(k, _)| k.span())
                    .or_else(|| item.span());
                let name = if prefix.is_empty() {
                    key.to_string()
                } else {
                    format!("{prefix}.{key}")
                };
                Field {
                    key,
                    name,
                    span,
                    item,
                }
            })
            .collect()
    }

    /// The entries of a section; reports a section that is not a table.
    fn fields<'a>(&mut self, f: &Field<'a>) -> Vec<Field<'a>> {
        match f.item.as_table_like() {
            Some(t) => self.fields_of(t, &f.name),
            None => {
                self.mismatch(f, "a table of settings");
                Vec::new()
            }
        }
    }

    fn unknown(&mut self, f: &Field, known: &[&str]) {
        let hint = closest(f.key, known.iter().copied())
            .map(|s| format!(", did you mean `{s}`?"))
            .unwrap_or_default();
        self.report(&f.span, format!("unknown setting `{}`{hint}", f.name));
    }

    fn mismatch(&mut self, f: &Field, expected: &str) {
        self.wrong_type = true;
        self.invalid(f, expected);
    }

    fn invalid(&mut self, f: &Field, expected: &str) {
        self.report(&f.span, format!("`{}` expects {expected}", f.name));
    }

    fn bool(&mut self, f: &Field) -> Option<bool> {
        let v = f.item.as_bool();
        if v.is_none() {
            self.mismatch(f, "true or false");
        }
        v
    }

    fn int<T: TryFrom<i64>>(&mut self, f: &Field, range: RangeInclusive<i64>) -> Option<T> {
        let expected = format!("a whole number from {} to {}", range.start(), range.end());
        let Some(n) = f.item.as_integer() else {
            self.mismatch(f, &expected);
            return None;
        };
        let v = range.contains(&n).then(|| T::try_from(n).ok()).flatten();
        if v.is_none() {
            self.invalid(f, &expected);
        }
        v
    }

    fn float(&mut self, f: &Field, range: RangeInclusive<f64>) -> Option<f64> {
        let expected = format!("a number from {} to {}", range.start(), range.end());
        let n = f
            .item
            .as_float()
            .or_else(|| f.item.as_integer().map(|n| n as f64));
        let Some(n) = n else {
            self.mismatch(f, &expected);
            return None;
        };
        if !range.contains(&n) {
            self.invalid(f, &expected);
            return None;
        }
        Some(n)
    }

    fn str<'a>(&mut self, f: &Field<'a>) -> Option<&'a str> {
        match f.item.as_str() {
            Some(s) if s.contains('\0') => {
                self.invalid(f, "text without NUL characters");
                None
            }
            Some(s) => Some(s),
            None => {
                self.mismatch(f, "text in quotes");
                None
            }
        }
    }

    fn string(&mut self, f: &Field) -> Option<String> {
        self.str(f).map(str::to_string)
    }

    fn non_empty(&mut self, f: &Field) -> Option<String> {
        let s = self.str(f)?;
        if s.trim().is_empty() {
            self.invalid(f, "some text, not an empty string");
            return None;
        }
        Some(s.to_string())
    }

    /// Text in a special form, such as `"2560,0"`.
    fn parsed<T>(&mut self, f: &Field, parse: fn(&str) -> Option<T>, expected: &str) -> Option<T> {
        let Some(s) = f.item.as_str() else {
            self.mismatch(f, expected);
            return None;
        };
        let v = parse(s);
        if v.is_none() {
            self.invalid(f, expected);
        }
        v
    }

    fn choice<T: Copy>(&mut self, f: &Field, choices: &[(&str, T)]) -> Option<T> {
        let names: Vec<String> = choices.iter().map(|c| format!("\"{}\"", c.0)).collect();
        let expected = format!("one of {}", names.join(", "));
        let Some(s) = f.item.as_str() else {
            self.mismatch(f, &expected);
            return None;
        };
        let v = choices
            .iter()
            .find(|c| c.0.eq_ignore_ascii_case(s))
            .map(|c| c.1);
        if v.is_none() {
            self.invalid(f, &expected);
        }
        v
    }

    /// A list; wrong elements are reported and skipped.
    fn list<T>(
        &mut self,
        f: &Field,
        expected: &str,
        one: impl Fn(&Value) -> Option<T>,
    ) -> Option<Vec<T>> {
        let Some(array) = f.item.as_array() else {
            self.mismatch(f, expected);
            return None;
        };
        let mut out = Vec::new();
        for value in array {
            match one(value) {
                Some(v) => out.push(v),
                None => {
                    let span = value.span().or_else(|| f.span.clone());
                    self.report(&span, format!("`{}` expects {expected}", f.name));
                }
            }
        }
        Some(out)
    }

    fn strings(&mut self, f: &Field) -> Option<Vec<String>> {
        self.list(f, "a list of texts in quotes", |v| {
            v.as_str().filter(|s| !s.contains('\0')).map(str::to_string)
        })
    }

    fn general(&mut self, section: &Field, g: &mut General) {
        for f in self.fields(section) {
            match f.key {
                "layout" => put(
                    &mut g.layout,
                    self.choice(
                        &f,
                        &[
                            ("dwindle", LayoutName::Dwindle),
                            ("master", LayoutName::Master),
                        ],
                    ),
                ),
                "inner-gap" => put(&mut g.inner_gap, self.int(&f, 0..=500)),
                "outer-gap" => put(&mut g.outer_gap, self.int(&f, 0..=500)),
                "smart-gaps" => put(&mut g.smart_gaps, self.bool(&f)),
                "border" => put(&mut g.border, self.int(&f, 0..=100)),
                "focus-follows-mouse" => put(&mut g.focus_follows_mouse, self.bool(&f)),
                "workspaces" => put(&mut g.workspaces, self.int(&f, 1..=100)),
                "terminal" => put(&mut g.terminal, self.non_empty(&f)),
                "confirm-exit" => put(&mut g.confirm_exit, self.bool(&f)),
                "xwayland" => put(&mut g.xwayland, self.bool(&f)),
                "screenshot-dir" => put(
                    &mut g.screenshot_dir,
                    self.non_empty(&f).map(|s| expand_home(&s)),
                ),
                _ => self.unknown(&f, &GENERAL),
            }
        }
    }

    fn input(&mut self, section: &Field, i: &mut Input) {
        for f in self.fields(section) {
            match f.key {
                "kb-layout" => put(&mut i.kb_layout, self.string(&f)),
                "kb-variant" => put(&mut i.kb_variant, self.string(&f)),
                "kb-options" => put(&mut i.kb_options, self.string(&f)),
                "kb-model" => put(&mut i.kb_model, self.string(&f)),
                "repeat-rate" => put(&mut i.repeat_rate, self.int(&f, 0..=200)),
                "repeat-delay" => put(&mut i.repeat_delay, self.int(&f, 0..=10_000)),
                "numlock" => put(&mut i.numlock, self.bool(&f)),
                "pointer-speed" => put(&mut i.pointer_speed, self.float(&f, -1.0..=1.0)),
                "accel-profile" => put(
                    &mut i.accel_profile,
                    self.choice(
                        &f,
                        &[
                            ("", None),
                            ("adaptive", Some(AccelProfile::Adaptive)),
                            ("flat", Some(AccelProfile::Flat)),
                        ],
                    ),
                ),
                "natural-scroll" => put(&mut i.natural_scroll, self.bool(&f)),
                "scroll-factor" => put(&mut i.scroll_factor, self.float(&f, 0.01..=20.0)),
                "touchpad-tap" => put(&mut i.touchpad_tap, self.bool(&f)),
                "touchpad-natural-scroll" => put(&mut i.touchpad_natural_scroll, self.bool(&f)),
                "touchpad-disable-while-typing" => {
                    put(&mut i.touchpad_disable_while_typing, self.bool(&f));
                }
                "cursor-theme" => put(&mut i.cursor_theme, self.non_empty(&f)),
                "cursor-size" => put(&mut i.cursor_size, self.int(&f, 8..=256)),
                _ => self.unknown(&f, &INPUT),
            }
        }
    }

    fn output(&mut self, section: &Field, o: &mut Output) {
        for f in self.fields(section) {
            match f.key {
                "enabled" => put(&mut o.enabled, self.bool(&f)),
                "mode" => {
                    let m = self.parsed(&f, mode, "a mode like \"3840x2160@144\"");
                    o.mode = m.or(o.mode);
                }
                "scale" => o.scale = self.float(&f, 0.5..=8.0).or(o.scale),
                "position" => {
                    let p = self.parsed(&f, position, "a position like \"2560,0\"");
                    o.position = p.or(o.position);
                }
                "rotate" => {
                    if let Some(r) = self.int::<u32>(&f, 0..=270) {
                        if r.is_multiple_of(90) {
                            o.rotate = r;
                        } else {
                            self.invalid(&f, "0, 90, 180 or 270");
                        }
                    }
                }
                "flipped" => put(&mut o.flipped, self.bool(&f)),
                "vrr" => put(
                    &mut o.vrr,
                    self.choice(
                        &f,
                        &[
                            ("off", Vrr::Off),
                            ("fullscreen", Vrr::Fullscreen),
                            ("on", Vrr::On),
                        ],
                    ),
                ),
                "oled" => put(&mut o.oled, self.bool(&f)),
                "bar" => put(&mut o.bar, self.bool(&f)),
                "workspaces" => put(
                    &mut o.workspaces,
                    self.list(&f, "a list of workspace numbers like [1, 2]", |v| {
                        v.as_integer()
                            .and_then(|n| WorkspaceId::try_from(n).ok())
                            .filter(|&n| n >= 1)
                    }),
                ),
                _ => self.unknown(&f, &OUTPUT),
            }
        }
    }

    fn theme(&mut self, section: &Field, t: &mut Theme) {
        for f in self.fields(section) {
            match f.key {
                "scheme" => put(&mut t.scheme, self.non_empty(&f)),
                "motion" => put(
                    &mut t.motion,
                    self.choice(
                        &f,
                        &[
                            ("full", Motion::Full),
                            ("reduced", Motion::Reduced),
                            ("off", Motion::Off),
                        ],
                    ),
                ),
                "density" => put(
                    &mut t.density,
                    self.choice(
                        &f,
                        &[
                            ("compact", Density::Compact),
                            ("standard", Density::Standard),
                            ("comfortable", Density::Comfortable),
                        ],
                    ),
                ),
                "text-size" => {
                    if let Some(n) = self.int::<u32>(&f, 100..=150) {
                        if [100, 112, 125, 150].contains(&n) {
                            t.text_size = n;
                        } else {
                            self.invalid(&f, "100, 112, 125 or 150");
                        }
                    }
                }
                "font-sans" => put(&mut t.font_sans, self.non_empty(&f)),
                "font-mono" => put(&mut t.font_mono, self.non_empty(&f)),
                "palette" => {
                    for role in self.fields(&f) {
                        if !PALETTE.iter().any(|p| p.eq_ignore_ascii_case(role.key)) {
                            self.unknown(&role, &PALETTE);
                        } else if let Some(v) =
                            self.parsed(&role, color, "a colour like \"#ff8800\"")
                        {
                            t.palette.insert(role.key.to_string(), v);
                        }
                    }
                }
                _ => self.unknown(&f, &THEME),
            }
        }
    }

    fn bar(&mut self, section: &Field, b: &mut Bar) {
        for f in self.fields(section) {
            let slot = match f.key {
                "enabled" => &mut b.enabled,
                "edge" => {
                    let edges = [("top", BarEdge::Top), ("bottom", BarEdge::Bottom)];
                    put(&mut b.edge, self.choice(&f, &edges));
                    continue;
                }
                "window-title" => &mut b.window_title,
                "media" => &mut b.media,
                "audio" => &mut b.audio,
                "network" => &mut b.network,
                "bluetooth" => &mut b.bluetooth,
                "battery" => &mut b.battery,
                "telemetry" => &mut b.telemetry,
                "clock-24h" => &mut b.clock_24h,
                "seconds" => &mut b.seconds,
                _ => {
                    self.unknown(&f, &BAR);
                    continue;
                }
            };
            put(slot, self.bool(&f));
        }
    }

    fn desktop(&mut self, section: &Field, d: &mut Desktop) {
        for f in self.fields(section) {
            match f.key {
                "enabled" => put(&mut d.enabled, self.bool(&f)),
                "wallpaper" => {
                    if let Some(s) = self.str(&f) {
                        d.wallpaper = (!s.is_empty()).then(|| expand_home(s));
                    }
                }
                "apps" => put(&mut d.apps, self.strings(&f)),
                _ => self.unknown(&f, &DESKTOP),
            }
        }
    }

    fn gaming(&mut self, section: &Field, g: &mut Gaming) {
        for f in self.fields(section) {
            match f.key {
                "direct-scanout" => put(&mut g.direct_scanout, self.bool(&f)),
                "quiet-fullscreen" => put(&mut g.quiet_fullscreen, self.bool(&f)),
                _ => self.unknown(&f, &GAMING),
            }
        }
    }

    fn idle(&mut self, section: &Field, i: &mut Idle) {
        const WEEK: i64 = 7 * 24 * 3600;
        for f in self.fields(section) {
            match f.key {
                "lock-after" => put(&mut i.lock_after, self.int(&f, 0..=WEEK)),
                "displays-off-after" => put(&mut i.displays_off_after, self.int(&f, 0..=WEEK)),
                "suspend-after" => put(&mut i.suspend_after, self.int(&f, 0..=WEEK)),
                "lock-before-sleep" => put(&mut i.lock_before_sleep, self.bool(&f)),
                _ => self.unknown(&f, &IDLE),
            }
        }
    }

    fn notifications(&mut self, section: &Field, n: &mut Notifications) {
        for f in self.fields(section) {
            match f.key {
                "enabled" => put(&mut n.enabled, self.bool(&f)),
                "timeout-ms" => put(&mut n.timeout_ms, self.int(&f, 0..=3_600_000)),
                _ => self.unknown(&f, &NOTIFICATIONS),
            }
        }
    }

    fn rules(&mut self, section: &Field, out: &mut Vec<Rule>) {
        let tables: Vec<(&dyn TableLike, Option<Range<usize>>)> = match section.item {
            Item::ArrayOfTables(a) => a.iter().map(|t| (t as &dyn TableLike, t.span())).collect(),
            Item::Value(Value::Array(a)) if a.iter().all(Value::is_inline_table) => a
                .iter()
                .filter_map(|v| v.as_inline_table().map(|t| (t as &dyn TableLike, v.span())))
                .collect(),
            _ => {
                self.mismatch(section, "`[[rule]]` blocks");
                return;
            }
        };
        for (table, span) in tables {
            let span = span.or_else(|| section.span.clone());
            let mut rule = Rule::default();
            // A rule with a broken matcher would catch far too much.
            let mut broken = false;
            for f in self.fields_of(table, "rule") {
                match f.key {
                    "app-id" => {
                        rule.app_id = self.non_empty(&f);
                        broken |= rule.app_id.is_none();
                    }
                    "title" => {
                        rule.title = self.string(&f);
                        broken |= rule.title.is_none();
                    }
                    "workspace" => rule.workspace = self.int(&f, 1..=1000),
                    "floating" => rule.floating = self.bool(&f),
                    "size" => rule.size = self.parsed(&f, size, "a size like \"1200x800\""),
                    "fullscreen" => rule.fullscreen = self.bool(&f),
                    "parked" => put(&mut rule.parked, self.bool(&f)),
                    "no-focus" => put(&mut rule.no_focus, self.bool(&f)),
                    other => {
                        broken |= matches!(closest(other, RULE), Some("app-id" | "title"));
                        self.unknown(&f, &RULE);
                    }
                }
            }
            if broken {
                let message = "this rule is ignored until its `app-id` or `title` is fixed";
                self.report(&span, message.into());
            } else if rule.app_id.is_none() && rule.title.is_none() {
                let message =
                    "this rule is ignored: give it an `app-id` or a `title` (\"*\" means all)";
                self.report(&span, message.into());
            } else {
                out.push(rule);
            }
        }
    }

    fn binds(&mut self, section: &Field, binds: &mut Vec<Bind>) {
        let mut seen: Vec<(Mods, Trigger, &str)> = Vec::new();
        for f in self.fields(section) {
            let (mods, trigger) = match binds::parse_keys(f.key) {
                Ok(keys) => keys,
                Err(e) => {
                    self.report(&f.span, e);
                    continue;
                }
            };
            let mut repeat = false;
            let mut locked = false;
            let text = if let Some(table) = f.item.as_table_like() {
                let mut text = None;
                let mut has_do = false;
                for inner in self.fields_of(table, &f.name) {
                    match inner.key {
                        "do" => {
                            has_do = true;
                            text = self.str(&inner);
                        }
                        "repeat" => put(&mut repeat, self.bool(&inner)),
                        "locked" => put(&mut locked, self.bool(&inner)),
                        _ => self.unknown(&inner, &BIND),
                    }
                }
                if !has_do {
                    self.report(&f.span, format!("`{}` needs `do = \"...\"`", f.name));
                }
                text
            } else {
                self.str(&f)
            };
            let Some(text) = text else { continue };
            let action = match parse_action(text) {
                Ok(a) => a,
                Err(e) => {
                    self.report(&f.span, format!("`{}`: {e}", f.name));
                    continue;
                }
            };
            if let Some((_, _, first)) = seen.iter().find(|s| s.0 == mods && s.1 == trigger) {
                let message = format!(
                    "`{}` and `{first}` are the same keys; `{}` is used",
                    f.key, f.key
                );
                self.report(&f.span, message);
            }
            seen.push((mods, trigger.clone(), f.key));
            let at = binds
                .iter()
                .position(|b| b.mods == mods && b.trigger == trigger);
            if action == Action::None {
                if let Some(at) = at {
                    binds.remove(at);
                }
                continue;
            }
            let bind = Bind {
                mods,
                trigger,
                action,
                repeat,
                locked,
                label: f.key.trim().to_string(),
            };
            match at {
                Some(at) => binds[at] = bind,
                None => binds.push(bind),
            }
        }
    }

    fn document(&mut self, root: &dyn TableLike, c: &mut Config) {
        let mut binds_section = None;
        for f in self.fields_of(root, "") {
            match f.key {
                "general" => self.general(&f, &mut c.general),
                "input" => self.input(&f, &mut c.input),
                "output" => {
                    for output in self.fields(&f) {
                        let mut o = Output::default();
                        self.output(&output, &mut o);
                        c.outputs.insert(output.key.to_string(), o);
                    }
                }
                "theme" => self.theme(&f, &mut c.theme),
                "bar" => self.bar(&f, &mut c.bar),
                "desktop" => self.desktop(&f, &mut c.desktop),
                "gaming" => self.gaming(&f, &mut c.gaming),
                "idle" => self.idle(&f, &mut c.idle),
                "notifications" => self.notifications(&f, &mut c.notifications),
                "binds" => binds_section = Some(f),
                "rule" => self.rules(&f, &mut c.rules),
                "autostart" => put(&mut c.autostart, self.strings(&f)),
                "env" => {
                    for var in self.fields(&f) {
                        if var.key.is_empty() || var.key.contains(['=', '\0']) {
                            self.invalid(&var, "a variable name without `=`");
                        } else if let Some(v) = self.string(&var) {
                            c.env.insert(var.key.to_string(), v);
                        }
                    }
                }
                "workspace-names" => {
                    for ws in self.fields(&f) {
                        match ws.key.parse::<WorkspaceId>() {
                            Ok(n) if n >= 1 => {
                                if let Some(name) = self.string(&ws) {
                                    c.workspace_names.insert(n, name);
                                }
                            }
                            _ => self.invalid(&ws, "a workspace number before the `=`"),
                        }
                    }
                }
                other => {
                    let home = [
                        ("general", &GENERAL[..]),
                        ("input", &INPUT[..]),
                        ("theme", &THEME[..]),
                    ]
                    .into_iter()
                    .find(|(_, keys)| keys.contains(&other));
                    match home {
                        Some((section, _)) => self.report(
                            &f.span,
                            format!("unknown setting `{other}`: it belongs under [{section}]"),
                        ),
                        None => self.unknown(&f, &SECTIONS),
                    }
                }
            }
        }
        // Last, so that the default terminal binding follows `general.terminal`.
        c.binds = binds::defaults(&c.general.terminal);
        if let Some(f) = binds_section {
            self.binds(&f, &mut c.binds);
        }
    }
}

pub(crate) fn parse(text: &str) -> Parsed {
    let mut reader = Reader {
        text,
        problems: Vec::new(),
        wrong_type: false,
    };
    let mut config = Config::default();
    match Document::parse(text) {
        Ok(doc) => reader.document(doc.as_table(), &mut config),
        Err(e) => {
            let message = format!(
                "not a valid TOML file, using the defaults: {}",
                e.message().trim()
            );
            reader.report(&e.span(), message);
        }
    }
    Parsed {
        config,
        problems: reader.problems,
        wrong_type: reader.wrong_type,
    }
}
