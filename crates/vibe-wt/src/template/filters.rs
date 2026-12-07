//! Pure filters. Codename uses the unmodified petname 3.0.0 medium lists
//! (Apache-2.0; license in words/LICENSE-petname), with fixed-width indexing.
use minijinja::{Environment, Error, ErrorKind, Value, value::Kwargs};
use sha2::{Digest, Sha256};
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    path::Path,
};
fn invalid(s: &str) -> Error {
    Error::new(ErrorKind::InvalidOperation, s.to_owned())
}
fn hash(s: &str) -> u64 {
    let mut h = DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}
fn short(s: &str) -> String {
    let h = hash(s);
    [1, 36, 1296]
        .into_iter()
        .map(|d| b"0123456789abcdefghijklmnopqrstuvwxyz"[((h / d) % 36) as usize] as char)
        .collect()
}
fn db(s: &str) -> String {
    if s.is_empty() {
        return String::new();
    }
    let mut b = String::new();
    if s.starts_with(|c: char| c.is_ascii_digit()) {
        b.push('_');
    }
    for c in s.chars() {
        if b.len() == 44 {
            break;
        }
        if c.is_ascii_alphanumeric() {
            b.push(c.to_ascii_lowercase())
        } else if !b.ends_with('_') {
            b.push('_');
        }
    }
    if !b.ends_with('_') {
        b.push('_');
    }
    b.push_str(&short(s));
    b
}
fn filename(s: &str) -> String {
    let mut b: String = s
        .chars()
        .map(|c| {
            if "/?<>\\:*|\"".contains(c) || c < ' ' || ('\u{80}'..='\u{9f}').contains(&c) {
                '-'
            } else {
                c
            }
        })
        .collect();
    let stem = b.split('.').next().unwrap_or("").to_ascii_lowercase();
    let device = matches!(stem.as_str(), "con" | "prn" | "aux" | "nul")
        || ((stem.starts_with("com") || stem.starts_with("lpt"))
            && stem.len() == 4
            && stem.as_bytes()[3].is_ascii_digit());
    if device || (!b.is_empty() && b.chars().all(|c| c == '.')) {
        b = "-".into();
    } else if b.ends_with(['.', ' ']) {
        b.truncate(b.trim_end_matches(['.', ' ']).len());
        b.push('-');
    }
    if b == s && !s.is_empty() {
        return b;
    }
    if b.is_empty() {
        b = "_empty".into();
    }
    if !b.ends_with('-') {
        b.push('-');
    }
    b.push_str(&short(s));
    b
}
fn codename(s: &str, n: Option<usize>) -> Result<String, Error> {
    let n = n.unwrap_or(2);
    if !(1..=8).contains(&n) {
        return Err(invalid("codename word count must be 1..8"));
    }
    let mut parts = Vec::new();
    for i in 0..n {
        let (pool, list, len) = if i + 1 == n {
            ("noun", include_str!("words/nouns.txt"), 1052)
        } else {
            ("adjective", include_str!("words/adjectives.txt"), 1198)
        };
        for salt in 0..=len {
            let mut h = Sha256::new();
            h.update(s);
            h.update([0]);
            h.update((i as u64).to_le_bytes());
            h.update((salt as u64).to_le_bytes());
            h.update(pool);
            let digest = h.finalize();
            let mut b = [0; 8];
            b.copy_from_slice(&digest[..8]);
            let word = list
                .lines()
                .nth((u64::from_le_bytes(b) % len) as usize)
                .ok_or_else(|| invalid("missing codename word"))?;
            if i + 1 == n || !parts.contains(&word) || salt == len {
                parts.push(word);
                break;
            }
        }
    }
    Ok(parts.join("-"))
}
fn relpath(s: &str, base: &str) -> Result<String, Error> {
    let mut a = Path::new(s).components().peekable();
    let mut b = Path::new(base).components().peekable();
    if Path::new(s).is_absolute() != Path::new(base).is_absolute() {
        return Err(invalid("relative and absolute paths cannot be mixed"));
    }
    while a.peek().is_some() && a.peek() == b.peek() {
        a.next();
        b.next();
    }
    let mut out = std::path::PathBuf::new();
    for c in b {
        if !matches!(c, std::path::Component::Normal(_)) {
            return Err(invalid(
                "base must be lexically normalized with the same root",
            ));
        }
        out.push("..");
    }
    for c in a {
        out.push(c);
    }
    Ok(if out.as_os_str().is_empty() {
        ".".into()
    } else {
        out.to_string_lossy().into_owned()
    })
}
fn quote(s: &str) -> Result<String, Error> {
    if s.contains('\0') {
        return Err(invalid("NUL is not a shell argument"));
    }
    if cfg!(windows) {
        if s.chars()
            .any(|c| c.is_control() || "%!\"^&|<>()".contains(c))
            || s.ends_with('\\')
        {
            return Err(invalid(
                "cannot quote this cmd.exe argument safely; pass it via environment",
            ));
        }
        Ok(format!("\"{s}\""))
    } else {
        Ok(format!("'{}'", s.replace('\'', "'\\''")))
    }
}
pub(super) fn install(env: &mut Environment<'_>) {
    env.add_filter("sanitize", |s: &str| s.replace(['/', '\\'], "-"));
    env.add_filter("sanitize_db", db);
    env.add_filter("sanitize_hash", filename);
    env.add_filter("hash", short);
    env.add_filter("hash_port", |s: &str| 10000 + hash(s) % 10000);
    env.add_filter("slug", crate::config::sanitize_branch_name);
    env.add_filter("dirname", |s: &str| {
        Path::new(s)
            .parent()
            .map(|p| p.to_string_lossy().replace(std::path::MAIN_SEPARATOR, "/"))
            .unwrap_or_default()
    });
    env.add_filter("basename", |s: &str| {
        Path::new(s)
            .file_name()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default()
    });
    env.add_filter("codename", codename);
    env.add_filter("relpath", relpath);
    env.add_filter("shell_quote", quote);
    env.add_filter(
        "tojson",
        |v: Value, indent: Option<Value>, kwargs: Kwargs| {
            if v.is_undefined() {
                return Err(Error::new(
                    ErrorKind::UndefinedError,
                    "undefined JSON value",
                ));
            }
            // Bound indentation before the native serializer allocates its buffer.
            let indentation = match indent.as_ref() {
                Some(n) => Some(n.clone()),
                None => kwargs.get::<Option<Value>>("indent")?,
            };
            if let Some(n) = indentation
                && !matches!(n.kind(), minijinja::value::ValueKind::Bool)
                && usize::try_from(n)? > 8
            {
                return Err(invalid("JSON indentation must be between 0 and 8"));
            }
            minijinja::filters::tojson(&v, indent, kwargs)
        },
    );
}
