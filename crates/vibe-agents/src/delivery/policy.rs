#![deny(unsafe_code)]
use std::{collections::BTreeMap, fs, path::Path};

/// Keys: `default`, provider, absolute project path, or `path::provider`.
/// Resolve each field independently, including aliases of the worktree root.
pub fn resolve(values: &BTreeMap<String, u64>, root: &Path, provider: &str) -> Option<u64> {
    let fallback = values
        .get(provider)
        .or_else(|| values.get("default"))
        .copied();
    let Ok(root) = root.canonicalize() else {
        return fallback;
    };
    let mut project = None;
    for (key, value) in values {
        let (path, specific) = match key.rsplit_once("::") {
            Some((path, name)) if name == provider => (path, true),
            Some(_) => continue,
            None => (key.as_str(), false),
        };
        let path = Path::new(path);
        if path.is_absolute() && path.canonicalize().is_ok_and(|p| p == root) {
            if specific {
                return Some(*value);
            }
            project = Some(*value);
        }
    }
    project.or(fallback)
}

/// The host supplies the user/provider projection. A worktree layer's scalar
/// or default is project-wide; its provider key is project + provider.
pub(super) fn project(
    root: &Path,
    provider: &str,
    mut settle: u64,
    mut threshold: u64,
) -> (u64, usize) {
    let mut delays = BTreeMap::new();
    let mut sizes = BTreeMap::new();
    for name in ["settings.toml", "settings.local.toml"] {
        let path = root.join(".vibe").join(name);
        if !path
            .symlink_metadata()
            .is_ok_and(|m| m.is_file() && m.len() <= 1024 * 1024)
        {
            continue;
        }
        let Ok(raw) = fs::read_to_string(path) else {
            continue;
        };
        let Ok(doc) = toml::from_str::<toml::Value>(&raw) else {
            continue;
        };
        let Some(layer) = doc.get("agents").and_then(|a| a.get("delivery")) else {
            continue;
        };
        for (field, map) in [
            ("settle_ms", &mut delays),
            ("large_text_threshold_bytes", &mut sizes),
        ] {
            let Some(value) = layer.get(field) else {
                continue;
            };
            let positive = |v: &toml::Value| v.as_integer().filter(|n| *n > 0).map(|n| n as u64);
            if let Some(n) = positive(value) {
                map.insert("default".into(), n);
            }
            if let Some(table) = value.as_table() {
                for (k, v) in table {
                    if let Some(n) = positive(v) {
                        map.insert(k.clone(), n);
                    }
                }
            }
        }
    }
    settle = resolve(&delays, root, provider).unwrap_or(settle);
    threshold = resolve(&sizes, root, provider).unwrap_or(threshold);
    (
        settle.clamp(1, 10000),
        threshold.clamp(1, 16777216) as usize,
    )
}

#[test]
fn canonical_specificity() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("sub")).unwrap();
    let alias = root.join("sub/..");
    let mut values = BTreeMap::from([
        ("default".into(), 1),
        ("tool".into(), 2),
        (alias.display().to_string(), 3),
        (format!("{}::tool", alias.display()), 4),
    ]);
    assert_eq!(resolve(&values, root, "tool"), Some(4));
    assert_eq!(resolve(&values, root, "other"), Some(3));
    assert_eq!(resolve(&values, &root.join("sub"), "tool"), Some(2));
    values.remove("tool");
    assert_eq!(resolve(&values, &root.join("sub"), "tool"), Some(1));
}
