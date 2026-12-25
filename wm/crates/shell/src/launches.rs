//! How often each app was started. Read once, written on a thread.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{Sender, channel};

const FILE: &str = "launches";
const MAX_APPS: usize = 500;

#[derive(Default)]
pub struct Launches {
    counts: HashMap<String, u32>,
    writer: Option<Sender<String>>,
}

fn serialize(counts: &HashMap<String, u32>) -> String {
    let mut lines: Vec<_> = counts.iter().map(|(k, v)| format!("{v} {k}\n")).collect();
    lines.sort();
    lines.concat()
}

fn parse(text: &str) -> HashMap<String, u32> {
    text.lines()
        .filter_map(|l| {
            let (n, id) = l.split_once(' ')?;
            Some((id.to_string(), n.parse().ok()?))
        })
        .take(MAX_APPS)
        .collect()
}

fn write(path: &std::path::Path, data: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, data)?;
    std::fs::rename(tmp, path)
}

impl Launches {
    pub fn load(dir: Option<PathBuf>) -> Self {
        let Some(path) = dir.map(|d| d.join(FILE)) else {
            return Self::default();
        };
        let counts = match std::fs::metadata(&path) {
            Ok(m) if m.is_file() && m.len() < 1 << 20 => std::fs::read_to_string(&path)
                .map(|t| parse(&t))
                .unwrap_or_default(),
            _ => HashMap::new(),
        };
        let (tx, rx) = channel::<String>();
        let spawned = std::thread::Builder::new()
            .name("aerolith-launches".into())
            .spawn(move || {
                while let Ok(mut data) = rx.recv() {
                    // Only the newest state matters.
                    while let Ok(newer) = rx.try_recv() {
                        data = newer;
                    }
                    if let Err(e) = write(&path, &data) {
                        tracing::warn!("cannot save launch counts: {e}");
                    }
                }
            });
        Self {
            counts,
            writer: spawned.ok().map(|_| tx),
        }
    }

    pub fn count(&self, id: &str) -> u32 {
        self.counts.get(id).copied().unwrap_or(0)
    }

    pub fn add(&mut self, id: &str) {
        if id.is_empty() || id.contains('\n') || id.len() > 256 {
            return;
        }
        if self.counts.len() >= MAX_APPS && !self.counts.contains_key(id) {
            return;
        }
        let n = self.counts.entry(id.to_string()).or_insert(0);
        *n = n.saturating_add(1);
        if let Some(w) = &self.writer {
            let _ = w.send(serialize(&self.counts));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_round_trip() {
        let mut c = HashMap::new();
        c.insert("org.a b".to_string(), 3);
        assert_eq!(parse(&serialize(&c)), c);
        assert!(parse("garbage\nx y\n").is_empty());
    }
}
