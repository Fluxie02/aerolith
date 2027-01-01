//! Icon lookup following the icon theme specification, for PNG and SVG.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// Rank of an icon file; lower is better.
type Score = u32;

struct ThemeDir {
    path: String,
    score: Score,
}

/// One index per theme in the fallback chain, built on first use.
struct Theme {
    name: String,
    dirs: Vec<ThemeDir>,
    index: Option<HashMap<String, (Score, PathBuf)>>,
}

pub(crate) struct Icons {
    bases: Vec<PathBuf>,
    pixmaps: Vec<PathBuf>,
    themes: Vec<Theme>,
    /// Names that will be asked for. A theme has tens of thousands of icons.
    wanted: HashSet<String>,
}

/// Prefer 48-64 px, then scalable, then larger, then smaller.
fn score(size: u32, scale: u32, scalable: bool) -> Score {
    let base = if scalable {
        1
    } else if (48..=64).contains(&size) {
        0
    } else if size > 64 {
        10 + (size - 64).min(4096)
    } else {
        5000 + (48 - size)
    };
    if scale > 1 { base + 10_000 } else { base }
}

/// Directories and parents listed in an `index.theme`.
fn parse_index(text: &str) -> (Vec<ThemeDir>, Vec<String>) {
    let mut groups: HashMap<&str, HashMap<&str, &str>> = HashMap::new();
    let mut group = "";
    for line in text.lines().map(str::trim) {
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            group = name;
        } else if let Some((k, v)) = line.split_once('=') {
            groups.entry(group).or_default().insert(k.trim(), v.trim());
        }
    }
    let main = groups.get("Icon Theme");
    let list = |key: &str| -> Vec<&str> {
        main.and_then(|m| m.get(key))
            .map(|v| {
                v.split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .collect()
            })
            .unwrap_or_default()
    };
    let dirs = list("Directories")
        .into_iter()
        .chain(list("ScaledDirectories"))
        .filter(|d| !d.contains(".."))
        .filter_map(|d| {
            let g = groups.get(d)?;
            let number = |k: &str| g.get(k).and_then(|v| v.parse::<u32>().ok());
            Some(ThemeDir {
                path: d.to_string(),
                score: score(
                    number("Size")?,
                    number("Scale").unwrap_or(1),
                    g.get("Type") == Some(&"Scalable"),
                ),
            })
        })
        .collect();
    let parents = list("Inherits").into_iter().map(str::to_string).collect();
    (dirs, parents)
}

fn is_image(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|e| e.to_str()),
        Some("png" | "svg")
    )
}

/// Some entries give a file name instead of an icon name.
fn stem(icon: &str) -> &str {
    icon.strip_suffix(".png")
        .or_else(|| icon.strip_suffix(".svg"))
        .unwrap_or(icon)
}

impl Icons {
    /// `wanted` are the icons that `find` will be asked for.
    pub(crate) fn new<'a>(
        data: &[PathBuf],
        home: Option<&Path>,
        theme: Option<&str>,
        wanted: impl Iterator<Item = &'a str>,
    ) -> Icons {
        let bases: Vec<PathBuf> = home
            .map(|h| h.join(".icons"))
            .into_iter()
            .chain(data.iter().map(|d| d.join("icons")))
            .collect();
        let pixmaps = data.iter().map(|d| d.join("pixmaps")).collect();
        let mut themes: Vec<Theme> = Vec::new();
        let mut seen = HashSet::new();
        // Depth first through Inherits, with hicolor always last.
        let mut queue: Vec<String> = theme.into_iter().map(str::to_string).collect();
        let mut hicolor_done = false;
        loop {
            let name = match queue.pop() {
                Some(n) if n != "hicolor" => n,
                Some(_) => continue,
                None if !hicolor_done => {
                    hicolor_done = true;
                    "hicolor".to_string()
                }
                None => break,
            };
            if name.contains('/') || !seen.insert(name.clone()) {
                continue;
            }
            let text = bases
                .iter()
                .find_map(|b| std::fs::read_to_string(b.join(&name).join("index.theme")).ok());
            let Some(text) = text else { continue };
            let (dirs, parents) = parse_index(&text);
            queue.extend(parents.into_iter().rev());
            themes.push(Theme {
                name,
                dirs,
                index: None,
            });
        }
        Icons {
            bases,
            pixmaps,
            themes,
            wanted: wanted.map(|icon| stem(icon).to_string()).collect(),
        }
    }

    fn index(
        bases: &[PathBuf],
        theme: &Theme,
        wanted: &HashSet<String>,
    ) -> HashMap<String, (Score, PathBuf)> {
        let mut index: HashMap<String, (Score, PathBuf)> = HashMap::new();
        for base in bases {
            let root = base.join(&theme.name);
            for dir in &theme.dirs {
                let Ok(entries) = std::fs::read_dir(root.join(&dir.path)) else {
                    continue;
                };
                for entry in entries.flatten() {
                    let file = entry.file_name();
                    let Some(stem) = Path::new(&file).file_stem().and_then(|s| s.to_str()) else {
                        continue;
                    };
                    if !wanted.contains(stem) {
                        continue;
                    }
                    let path = entry.path();
                    if !is_image(&path) {
                        continue;
                    }
                    match index.get_mut(stem) {
                        Some(best) if best.0 <= dir.score => {}
                        Some(best) => *best = (dir.score, path),
                        None => {
                            index.insert(stem.to_string(), (dir.score, path));
                        }
                    }
                }
            }
        }
        index
    }

    /// `icon` is the desktop entry value: an absolute path or a theme name.
    pub(crate) fn find(&mut self, icon: &str) -> Option<PathBuf> {
        if icon.is_empty() {
            return None;
        }
        if icon.starts_with('/') {
            let path = PathBuf::from(icon);
            return (is_image(&path) && path.is_file()).then_some(path);
        }
        if icon.contains('/') {
            return None;
        }
        let name = stem(icon);
        for theme in &mut self.themes {
            let index = theme
                .index
                .take()
                .unwrap_or_else(|| Icons::index(&self.bases, theme, &self.wanted));
            let found = index
                .get(name)
                .map(|(_, p)| p.clone())
                .filter(|p| p.is_file());
            theme.index = Some(index);
            if found.is_some() {
                return found;
            }
        }
        // Unthemed icons directly in a base or pixmaps directory.
        self.bases
            .iter()
            .chain(&self.pixmaps)
            .flat_map(|dir| ["svg", "png"].map(|ext| dir.join(format!("{name}.{ext}"))))
            .find(|p| p.is_file())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{TempDir, write};

    #[test]
    fn theme_chain_sizes_and_fallbacks() {
        let tmp = TempDir::new("icons");
        let data = tmp.path().to_path_buf();
        let icons = data.join("icons");
        let section = |d: &str, size: u32| format!("[{d}]\nSize={size}\n");
        write(
            &icons.join("mine/index.theme"),
            &format!(
                "[Icon Theme]\nInherits=base\nDirectories=16,48,128\n{}{}{}",
                section("16", 16),
                section("48", 48),
                section("128", 128)
            ),
        );
        for theme in ["base", "hicolor"] {
            write(
                &icons.join(theme).join("index.theme"),
                &format!(
                    "[Icon Theme]\nDirectories=48,svg\n{}[svg]\nSize=48\nType=Scalable\n",
                    section("48", 48)
                ),
            );
        }
        for file in [
            "mine/16/a.png",
            "mine/48/a.png",
            "mine/128/a.png",
            "base/48/b.png",
            "hicolor/svg/c.svg",
            "hicolor/48/b.png",
            "mine/16/d.xpm",
        ] {
            write(&icons.join(file), "x");
        }
        write(&data.join("pixmaps/e.png"), "x");
        let mut lookup = Icons::new(
            std::slice::from_ref(&data),
            None,
            Some("mine"),
            ["a", "b.png", "c", "d", "e"].into_iter(),
        );
        let rel = |p: Option<PathBuf>| {
            p.map(|p| p.strip_prefix(&data).map(Path::to_path_buf).unwrap_or(p))
        };
        assert_eq!(rel(lookup.find("a")), Some("icons/mine/48/a.png".into()));
        assert_eq!(
            rel(lookup.find("b.png")),
            Some("icons/base/48/b.png".into())
        );
        assert_eq!(
            rel(lookup.find("c")),
            Some("icons/hicolor/svg/c.svg".into())
        );
        assert_eq!(rel(lookup.find("e")), Some("pixmaps/e.png".into()));
        assert_eq!(lookup.find("d"), None);
        assert_eq!(lookup.find("../e"), None);
    }
}
