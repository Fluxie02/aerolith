//! Desktop entries, rescanned when the directories change.

use crate::icons::Icons;
use crate::sys::{self, Inbox, Inotify, Input};
use crate::{Changed, Sink};
use aerolith_types::{App, ServiceEvent};
use std::collections::{HashMap, HashSet};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

const QUIET: Duration = Duration::from_millis(500);
/// Never postpone a rescan for longer than this.
const AT_MOST: Duration = Duration::from_secs(5);
const MAX_ENTRY_BYTES: u64 = 256 * 1024;

/// Everything from the environment that a scan depends on.
#[derive(Clone, Debug)]
pub(crate) struct Env {
    /// XDG data directories, highest precedence first.
    pub(crate) data: Vec<PathBuf>,
    pub(crate) home: Option<PathBuf>,
    pub(crate) path: Vec<PathBuf>,
    /// Locale such as `de_DE.UTF-8@euro`.
    pub(crate) locale: String,
    pub(crate) desktops: Vec<String>,
}

impl Env {
    fn from_process() -> Env {
        let var = |n: &str| std::env::var(n).ok().filter(|v| !v.is_empty());
        let home = var("HOME").map(PathBuf::from);
        let data_home = var("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| home.as_ref().map(|h| h.join(".local/share")));
        let dirs = var("XDG_DATA_DIRS").unwrap_or_else(|| "/usr/local/share:/usr/share".into());
        Env {
            data: data_home
                .into_iter()
                .chain(std::env::split_paths(&dirs).filter(|p| p.is_absolute()))
                .collect(),
            path: std::env::split_paths(&var("PATH").unwrap_or_default()).collect(),
            locale: var("LC_ALL")
                .or_else(|| var("LC_MESSAGES"))
                .or_else(|| var("LANG"))
                .unwrap_or_default(),
            desktops: var("XDG_CURRENT_DESKTOP")
                .unwrap_or_else(|| "AEROLITH".into())
                .split(':')
                .map(str::to_string)
                .collect(),
            home,
        }
    }
}

/// Keys tried for a localised value, best first.
fn locale_keys(locale: &str) -> Vec<String> {
    let (rest, modifier) = match locale.split_once('@') {
        Some((r, m)) => (r, Some(m)),
        None => (locale, None),
    };
    let rest = rest.split('.').next().unwrap_or_default();
    let (lang, country) = match rest.split_once('_') {
        Some((l, c)) => (l, Some(c)),
        None => (rest, None),
    };
    let mut keys = Vec::new();
    if lang.is_empty() || lang == "C" || lang == "POSIX" {
        return keys;
    }
    if let (Some(c), Some(m)) = (country, modifier) {
        keys.push(format!("{lang}_{c}@{m}"));
    }
    if let Some(c) = country {
        keys.push(format!("{lang}_{c}"));
    }
    if let Some(m) = modifier {
        keys.push(format!("{lang}@{m}"));
    }
    keys.push(lang.to_string());
    keys
}

/// Undo the escapes of desktop entry string values.
fn unescape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('s') => out.push(' '),
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('\\') => out.push('\\'),
            Some(';') => out.push_str("\\;"),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

fn list(value: &str) -> Vec<String> {
    value
        .replace("\\;", "\u{1}")
        .split(';')
        .filter(|s| !s.is_empty())
        .map(|s| s.replace('\u{1}', ";"))
        .collect()
}

/// Remove field codes (`%f`, `%U`, ...) from an Exec value.
pub(crate) fn strip_field_codes(exec: &str, name: &str, file: &Path) -> String {
    let mut out = String::with_capacity(exec.len());
    let mut chars = exec.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        let replacement = match chars.next() {
            Some('%') => {
                out.push('%');
                continue;
            }
            Some('c') => Some(name.to_string()),
            Some('k') => Some(file.to_string_lossy().into_owned()),
            _ => None,
        };
        if let Some(text) = replacement {
            // Quoted so that spaces stay within one argument.
            let quoted = out.ends_with('"');
            let text = text.replace(['"', '`', '$', '\\'], "");
            if quoted {
                out.push_str(&text);
            } else {
                out.push('"');
                out.push_str(&text);
                out.push('"');
            }
        } else if (out.is_empty() || out.ends_with(' ')) && chars.peek() == Some(&' ') {
            // The code was a whole argument: drop the doubled space.
            chars.next();
        }
    }
    out.trim().to_string()
}

fn executable(try_exec: &str, path: &[PathBuf]) -> bool {
    let ok = |p: &Path| {
        p.metadata()
            .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
    };
    let program = Path::new(try_exec);
    if program.is_absolute() {
        ok(program)
    } else {
        path.iter().any(|dir| ok(&dir.join(program)))
    }
}

/// The entry and its raw `Icon` value, if it should be shown.
pub(crate) fn parse_entry(text: &str, id: &str, file: &Path, env: &Env) -> Option<(App, String)> {
    let mut keys: HashMap<&str, &str> = HashMap::new();
    let mut in_group = false;
    for line in text.lines() {
        let line = line.trim_end();
        if line.starts_with('[') {
            in_group = line == "[Desktop Entry]";
        } else if in_group
            && !line.starts_with('#')
            && let Some((key, value)) = line.split_once('=')
        {
            keys.entry(key.trim_end()).or_insert(value.trim_start());
        }
    }
    let get = |key: &str| keys.get(key).copied();
    let flag = |key: &str| get(key) == Some("true");
    let locales = locale_keys(&env.locale);
    let localised = |key: &str| {
        locales
            .iter()
            .find_map(|l| get(&format!("{key}[{l}]")))
            .or_else(|| get(key))
            .map(unescape)
    };
    let in_desktops =
        |key: &str| get(key).map(|v| list(v).iter().any(|d| env.desktops.contains(d)));
    if get("Type") != Some("Application")
        || flag("NoDisplay")
        || flag("Hidden")
        || in_desktops("OnlyShowIn") == Some(false)
        || in_desktops("NotShowIn") == Some(true)
        || get("TryExec").is_some_and(|t| !executable(&unescape(t), &env.path))
    {
        return None;
    }
    let name = localised("Name").filter(|n| !n.is_empty())?;
    let exec = strip_field_codes(&unescape(get("Exec")?), &name, file);
    if exec.is_empty() {
        return None;
    }
    let app = App {
        id: id.to_string(),
        description: localised("GenericName")
            .or_else(|| localised("Comment"))
            .unwrap_or_default(),
        keywords: localised("Keywords").map(|k| list(&k)).unwrap_or_default(),
        exec,
        terminal: flag("Terminal"),
        wm_class: get("StartupWMClass").map(unescape).filter(|c| c != id),
        icon: None,
        name,
    };
    Some((app, get("Icon").map(unescape).unwrap_or_default()))
}

/// Desktop files below `dir` with their ids (subdirectories joined by `-`).
/// `dirs` collects the directories visited.
fn walk(
    dir: &Path,
    prefix: &str,
    depth: u8,
    out: &mut Vec<(String, PathBuf)>,
    dirs: &mut Vec<PathBuf>,
) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    dirs.push(dir.to_path_buf());
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if path.is_dir() {
            // Bounded: symlinks could form a cycle.
            if depth < 4 {
                walk(&path, &format!("{prefix}{name}-"), depth + 1, out, dirs);
            }
        } else if let Some(stem) = name.strip_suffix(".desktop") {
            out.push((format!("{prefix}{stem}"), path));
        }
    }
}

/// All visible applications sorted by name, and the directories read.
pub(crate) fn scan(env: &Env, theme: Option<&str>) -> (Vec<App>, Vec<PathBuf>) {
    let mut found = Vec::new();
    let mut seen = HashSet::new();
    let mut dirs = Vec::new();
    for data in &env.data {
        let mut files = Vec::new();
        walk(&data.join("applications"), "", 0, &mut files, &mut dirs);
        for (id, path) in files {
            // The first directory wins, even when its entry hides the app.
            if !seen.insert(id.clone()) {
                continue;
            }
            if !path
                .metadata()
                .is_ok_and(|m| m.is_file() && m.len() <= MAX_ENTRY_BYTES)
            {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            found.extend(parse_entry(&text, &id, &path, env));
        }
    }
    let wanted = found.iter().map(|(_, icon)| icon.as_str());
    let mut icons = Icons::new(&env.data, env.home.as_deref(), theme, wanted);
    let mut apps: Vec<App> = found
        .into_iter()
        .map(|(mut app, icon)| {
            app.icon = icons.find(&icon);
            app
        })
        .collect();
    apps.sort_by_cached_key(|a| (a.name.to_lowercase(), a.id.clone()));
    (apps, dirs)
}

/// Inotify watches for one scan.
struct Watches {
    inotify: Inotify,
    /// Watches on a parent that only matter when `applications` appears.
    parents: HashSet<i32>,
}

impl Watches {
    /// Set up before scanning so that no change is missed.
    fn new(env: &Env) -> Option<Watches> {
        let inotify = Inotify::new().ok()?;
        let mask = libc::IN_CREATE
            | libc::IN_DELETE
            | libc::IN_MOVED_FROM
            | libc::IN_MOVED_TO
            | libc::IN_CLOSE_WRITE
            | libc::IN_ATTRIB
            | libc::IN_DELETE_SELF;
        let mut parents = HashSet::new();
        for data in &env.data {
            let apps = data.join("applications");
            let mut dirs = Vec::new();
            walk(&apps, "", 0, &mut Vec::new(), &mut dirs);
            if dirs.is_empty() {
                // Not there yet: notice when it is created.
                if let Some(wd) = inotify.watch(data, libc::IN_CREATE | libc::IN_MOVED_TO) {
                    parents.insert(wd);
                }
            }
            for dir in dirs {
                inotify.watch(&dir, mask);
            }
        }
        Some(Watches { inotify, parents })
    }

    /// Whether any pending event calls for a rescan.
    fn changed(&self) -> bool {
        self.inotify
            .read()
            .iter()
            .any(|e| !self.parents.contains(&e.watch) || e.name == b"applications")
    }
}

pub(crate) fn run(theme: Option<String>, inbox: Inbox, sink: Sink) {
    let env = Env::from_process();
    let mut state = Changed::new();
    loop {
        let watches = Watches::new(&env);
        let apps = scan(&env, theme.as_deref()).0;
        state.send(&sink, Arc::new(apps), ServiceEvent::Apps);
        let fd = watches.as_ref().map_or(-1, |w| w.inotify.fd());
        let mut first: Option<Instant> = None;
        let mut last = Instant::now();
        loop {
            let wait = first.map(|first| {
                (last + QUIET)
                    .min(first + AT_MOST)
                    .saturating_duration_since(Instant::now())
            });
            if wait == Some(Duration::ZERO) {
                break;
            }
            let ready = sys::poll(&[inbox.fd(), fd], wait);
            if ready[1] && watches.as_ref().is_some_and(Watches::changed) {
                last = Instant::now();
                first.get_or_insert(last);
            }
            inbox.clear();
            while let Ok(input) = inbox.rx.try_recv() {
                if matches!(input, Input::Stop) {
                    return;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{TempDir, write};

    fn env(data: Vec<PathBuf>) -> Env {
        Env {
            data,
            home: None,
            path: vec!["/bin".into(), "/usr/bin".into()],
            locale: "de_DE.UTF-8".into(),
            desktops: vec!["AEROLITH".into()],
        }
    }

    #[test]
    fn field_codes_are_removed() {
        let file = Path::new("/a b.desktop");
        let strip = |e| strip_field_codes(e, "My App", file);
        assert_eq!(strip("app %U --x %f"), "app --x");
        assert_eq!(strip("app %i 100%% %c"), "app 100% \"My App\"");
        assert_eq!(strip("app \"%k\""), "app \"/a b.desktop\"");
    }

    #[test]
    fn scan_applies_visibility_locale_and_precedence() {
        let tmp = TempDir::new("apps");
        let (high, low) = (tmp.path().join("high"), tmp.path().join("low"));
        let entry = |dir: &Path, file: &str, extra: &str| {
            write(
                &dir.join("applications").join(file),
                &format!(
                    "[Desktop Entry]\nType=Application\nName=N {file}\nExec=true %u\n{extra}\n[Desktop Action x]\nName=Wrong\n"
                ),
            );
        };
        entry(
            &high,
            "shown.desktop",
            "Name[de]=Gezeigt\nKeywords=a;b;\nStartupWMClass=Cls\nTryExec=sh",
        );
        entry(&high, "sub/inner.desktop", "OnlyShowIn=GNOME;AEROLITH;");
        entry(&high, "masked.desktop", "Hidden=true");
        entry(&low, "masked.desktop", "");
        entry(&low, "shown.desktop", "");
        entry(&low, "nodisplay.desktop", "NoDisplay=true");
        entry(&low, "gnome.desktop", "OnlyShowIn=GNOME;");
        entry(&low, "not.desktop", "NotShowIn=AEROLITH;");
        entry(&low, "missing.desktop", "TryExec=/no/such/program");
        let (apps, _) = scan(&env(vec![high, low]), None);
        let ids: Vec<_> = apps.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, ["shown", "sub-inner"]);
        assert_eq!(apps[0].name, "Gezeigt");
        assert_eq!(apps[0].exec, "true");
        assert_eq!(apps[0].keywords, ["a", "b"]);
        assert_eq!(apps[0].wm_class.as_deref(), Some("Cls"));
    }

    #[test]
    fn a_new_applications_directory_is_noticed() {
        let tmp = TempDir::new("watch");
        let env = env(vec![tmp.path().to_path_buf()]);
        let watches = Watches::new(&env).expect("inotify");
        write(&tmp.path().join("unrelated"), "");
        assert!(!watches.changed());
        std::fs::create_dir(tmp.path().join("applications")).expect("mkdir");
        assert!(watches.changed());
    }
}
