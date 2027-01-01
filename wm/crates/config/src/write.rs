//! Reading the file from disk and changing one key in it.

use std::fs;
use std::io::{ErrorKind, Write as _};
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use toml_edit::{Array, DocumentMut, Item, Table, TableLike, Value, value};

/// Far larger than any real config; stops `/dev/zero` and friends.
const MAX_BYTES: u64 = 1024 * 1024;

/// `Ok(None)` when there is no file.
pub(crate) fn read_file(path: &Path) -> Result<Option<String>, String> {
    let fail = |e: std::io::Error| format!("cannot read {}: {e}", path.display());
    let meta = match fs::metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(fail(e)),
    };
    if !meta.is_file() || meta.len() > MAX_BYTES {
        return Err(format!(
            "cannot read {}: not a file of reasonable size",
            path.display()
        ));
    }
    fs::read_to_string(path).map(Some).map_err(fail)
}

/// Splits `output."DP-1".scale` into its parts.
fn key_path(key: &str) -> Result<Vec<String>, String> {
    let bad = || format!("`{key}` is not a setting name");
    let parts: Vec<String> = match toml_edit::Key::parse(key) {
        Ok(keys) => keys.iter().map(|k| k.get().to_string()).collect(),
        // Bind names contain `+`, which TOML would want quoted.
        Err(_) => match key.split_once('.') {
            Some(("binds", keys)) => vec!["binds".to_string(), keys.to_string()],
            _ => return Err(bad()),
        },
    };
    if parts.iter().any(String::is_empty) {
        return Err(bad());
    }
    Ok(parts)
}

/// The TOML values `text` could mean, most literal first.
fn candidates(text: &str) -> Vec<Value> {
    let mut out = vec![Value::from(text)];
    let word = text.trim();
    match word.to_ascii_lowercase().as_str() {
        "true" | "on" | "yes" => out.push(Value::from(true)),
        "false" | "off" | "no" => out.push(Value::from(false)),
        _ => {}
    }
    if let Ok(n) = word.parse::<i64>() {
        out.push(Value::from(n));
    }
    if let Ok(n) = word.parse::<f64>()
        && n.is_finite()
    {
        out.push(Value::from(n));
    }
    if word.starts_with('[') {
        if let Ok(v @ Value::Array(_)) = word.parse::<Value>() {
            out.push(v);
        }
    } else {
        let items = || word.split(',').map(str::trim).filter(|s| !s.is_empty());
        out.push(Value::Array(items().collect::<Array>()));
        if let Ok(numbers) = items()
            .map(str::parse::<i64>)
            .collect::<Result<Vec<_>, _>>()
        {
            out.push(Value::Array(numbers.into_iter().collect::<Array>()));
        }
    }
    out
}

/// Puts `new` at `path`, keeping the comments around an existing value.
fn place(table: &mut dyn TableLike, path: &[String], new: Value) -> Result<(), String> {
    let Some((head, rest)) = path.split_first() else {
        return Err("empty setting name".into());
    };
    if rest.is_empty() {
        match table.get_mut(head) {
            Some(Item::Value(old)) if !old.is_inline_table() => {
                let decor = old.decor().clone();
                *old = new;
                *old.decor_mut() = decor;
            }
            // A binding written as `{ do = ..., repeat = true }` keeps its flags.
            Some(item) if item.is_table_like() && new.is_str() => {
                let inner = item.as_table_like_mut().ok_or("not a table")?;
                return place(inner, &["do".to_string()], new);
            }
            Some(item) => *item = value(new),
            None => {
                table.insert(head, value(new));
            }
        }
        return Ok(());
    }
    if table.get(head).is_none() {
        let mut child = Table::new();
        // `[output]` alone is noise above `[output."DP-1"]`.
        child.set_implicit(rest.len() > 1);
        table.insert(head, Item::Table(child));
    }
    let child = table
        .get_mut(head)
        .and_then(Item::as_table_like_mut)
        .ok_or_else(|| format!("`{head}` in the file is not a table"))?;
    place(child, rest, new)
}

/// The document with `path = new`, comments kept.
fn edit(text: &str, path: &[String], new: Value) -> Result<String, String> {
    let mut doc: DocumentMut = text
        .parse()
        .map_err(|e| format!("the file is not valid TOML, fix it first: {e}"))?;
    let added = path
        .first()
        .filter(|head| path.len() > 1 && doc.get(head).is_none());
    place(doc.as_table_mut(), path, new)?;
    // Comments at the end of the file belong before a section added after them.
    let trailing = doc.trailing().as_str().unwrap_or("").to_string();
    if let Some(head) = added
        && !trailing.is_empty()
        && let Some(table) = doc.get_mut(head).and_then(Item::as_table_mut)
        && !table.is_implicit()
    {
        table.decor_mut().set_prefix(format!("{trailing}\n"));
        doc.set_trailing("");
    }
    Ok(doc.to_string())
}

/// Checks `key = new` on its own with the same reader that loads the file.
fn validate(path: &[String], value_text: &str) -> Result<Value, String> {
    let mut type_message = None;
    let mut value_message = None;
    for candidate in candidates(value_text) {
        let parsed = crate::read::parse(&edit("", path, candidate.clone())?);
        let Some(problem) = parsed.problems.into_iter().next() else {
            return Ok(candidate);
        };
        if parsed.wrong_type {
            type_message.get_or_insert(problem.message);
        } else {
            value_message.get_or_insert(problem.message);
        }
    }
    Err(value_message
        .or(type_message)
        .unwrap_or_else(|| "invalid value".into()))
}

/// Writes next to the file and renames over it, so readers never see half.
fn write_atomically(path: &Path, text: &str) -> std::io::Result<()> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    // Keep a symlink into a dotfiles folder pointing where it points.
    let target = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let dir = match target.parent() {
        Some(d) if !d.as_os_str().is_empty() => d,
        _ => Path::new("."),
    };
    fs::create_dir_all(dir)?;
    let temp = dir.join(format!(
        ".aerolith.toml.{}.{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let result = (|| {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)?;
        file.write_all(text.as_bytes())?;
        if let Ok(meta) = fs::metadata(&target) {
            file.set_permissions(meta.permissions())?;
        }
        file.sync_all()?;
        fs::rename(&temp, &target)
    })();
    if result.is_err() {
        // Best effort: the error that matters is the one returned.
        let _ = fs::remove_file(&temp);
    }
    result
}

pub(crate) fn set(file: &Path, key: &str, value_text: &str) -> Result<(), String> {
    let path = key_path(key)?;
    let new = validate(&path, value_text)?;
    let old = read_file(file)?.unwrap_or_default();
    let text = edit(&old, &path, new)?;
    write_atomically(file, &text).map_err(|e| format!("cannot write {}: {e}", file.display()))
}
