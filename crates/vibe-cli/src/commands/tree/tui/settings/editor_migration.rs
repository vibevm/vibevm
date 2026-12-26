#![deny(unsafe_code)]
use super::{page_prefs::PAGE_SOFT_WRAP, ui_prefs::*};
use anyhow::{Context, Result, ensure};
use std::{fs, io::Write, path::Path};
use toml::{Table, Value};
use vibe_settings::{loader::load_layer, persist::patch};

const KEYS: [(&str, &str); 4] = [
    ("diff.view-mode", DIFF_VIEW_MODE),
    ("diff.whitespace", DIFF_WHITESPACE),
    ("editor.minimap-visible", EDITOR_MINIMAP_VISIBLE),
    ("editor.page.soft-wrap", PAGE_SOFT_WRAP),
];
fn take(table: &mut Table, key: &str) -> Option<Value> {
    if let Some((parent, rest)) = key.split_once('.') {
        let child = table.get_mut(parent)?.as_table_mut()?;
        let value = take(child, rest)?;
        if child.is_empty() {
            table.remove(parent);
        }
        Some(value)
    } else {
        table.remove(key)
    }
}
fn convert(key: &str, v: Value) -> Result<Value> {
    Ok(match (key, v.as_str()) {
        (DIFF_VIEW_MODE, Some("side-by-side" | "split" | "auto")) => "side-by-side".into(),
        (DIFF_VIEW_MODE, Some("inline" | "unified")) => "inline".into(),
        (DIFF_WHITESPACE, Some("none")) => true.into(),
        (DIFF_WHITESPACE, Some("all" | "blank-lines" | "trailing")) => false.into(),
        _ if key != DIFF_VIEW_MODE && v.is_bool() => v,
        _ => anyhow::bail!("invalid legacy editor preference for {key}"),
    })
}
fn editor(root: &mut Table) -> Result<&mut Table> {
    let mut t = root;
    for key in ["agents", "editor"] {
        t = t
            .entry(key)
            .or_insert_with(|| Value::Table(Table::new()))
            .as_table_mut()
            .context("invalid editor table")?;
    }
    Ok(t)
}
fn transform(root: &mut Table) -> Result<bool> {
    let mut changed = false;
    for (old, key) in KEYS {
        let Some(value) = root
            .get_mut("vibe")
            .and_then(Value::as_table_mut)
            .and_then(|v| take(v, old))
        else {
            continue;
        };
        let dest = editor(root)?;
        let name = key.strip_prefix("agents.editor.").unwrap();
        if !dest.contains_key(name) {
            dest.insert(name.into(), convert(key, value)?);
        }
        changed = true;
    }
    Ok(changed)
}
// Generic write_layer preserves the entire agents namespace unchanged. Install both
// sides of a rename together under the same lock as the host settings writer.
fn rewrite(path: &Path, change: impl FnOnce(&mut Table) -> Result<bool>) -> Result<()> {
    patch::check(path)?;
    let parent = path.parent().context("missing settings directory")?;
    fs::create_dir_all(parent)?;
    let lock = path.with_added_extension("lock");
    patch::check(&lock)?;
    let guard = fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(lock)?;
    guard.try_lock()?;
    let base = patch::read(path)?;
    let mut root = load_layer(path)?;
    if change(&mut root)? {
        ensure!(
            !path.metadata().is_ok_and(|m| m.permissions().readonly()),
            "read-only settings"
        );
        let mut file = tempfile::NamedTempFile::new_in(parent)?;
        file.write_all(toml::to_string(&root)?.as_bytes())?;
        file.as_file().sync_all()?;
        ensure!(
            patch::read(path)? == base,
            "settings changed during migration"
        );
        file.persist(path)?;
    }
    Ok(())
}
pub(in crate::commands) fn migrate(path: &Path) -> Result<()> {
    if transform(&mut load_layer(path)?)? {
        rewrite(path, transform)?;
    }
    Ok(())
}
// The live register spells this side-by-side; older typed schemas accept only split.
pub(in crate::commands) fn needs_compat(path: &Path, key: &str, value: &Value) -> Result<bool> {
    let row = vibe_settings::schema::register::descriptor(DIFF_VIEW_MODE)
        .context("missing diff view schema")?;
    if row.rule.valid(&Value::from("side-by-side")) {
        return Ok(false);
    }
    if key == DIFF_VIEW_MODE {
        return Ok(value.as_str() == Some("side-by-side"));
    }
    Ok(load_layer(path)?
        .get("agents")
        .and_then(|a| a.get("editor"))
        .and_then(|e| e.get("diff_default_view"))
        .and_then(Value::as_str)
        == Some("side-by-side"))
}
pub(in crate::commands) fn write_compat(path: &Path, key: &str, value: Value) -> Result<()> {
    ensure!(
        matches!(
            (key, value.as_str()),
            (DIFF_VIEW_MODE, Some("side-by-side"))
        ) || (matches!(
            key,
            DIFF_WHITESPACE | EDITOR_MINIMAP_VISIBLE | PAGE_SOFT_WRAP
        ) && value.is_bool()),
        "invalid editor setting"
    );
    rewrite(path, |root| {
        editor(root)?.insert(key.strip_prefix("agents.editor.").unwrap().into(), value);
        Ok(true)
    })
}
#[cfg(test)]
mod tests {
    use super::super::TreeSettings;
    use super::*;
    #[test]
    fn editor_legacy_migration_preserves_existing_keys() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        fs::write(&path,"vibe.diff.view-mode='side-by-side'\nvibe.diff.whitespace='none'\nvibe.editor.minimap-visible=true\nvibe.editor.page.soft-wrap=false\nvibe.editor.page.padding-left=7\nagents.editor.minimap=false").unwrap();
        let store =
            TreeSettings::with_paths(path.clone(), dir.path().join("p"), dir.path().join("l"));
        let prefs = store.load();
        assert!(!read_editor_prefs(&prefs).page.soft_wrap);
        let mut root = load_layer(&path).unwrap();
        let e = editor(&mut root).unwrap();
        assert_eq!(e["diff_default_view"].as_str(), Some("side-by-side"));
        assert_eq!(e["diff_show_whitespace"].as_bool(), Some(true));
        assert_eq!(e["minimap"].as_bool(), Some(false));
        assert_eq!(e["word_wrap"].as_bool(), Some(false));
        assert_eq!(
            root["vibe"]["editor"]["page"]["padding-left"].as_integer(),
            Some(7)
        );
        for (old, _) in KEYS {
            assert!(take(root.get_mut("vibe").unwrap().as_table_mut().unwrap(), old).is_none());
        }
        let before = fs::metadata(&path).unwrap().modified().unwrap();
        store.load();
        assert_eq!(before, fs::metadata(path).unwrap().modified().unwrap());
    }
    #[test]
    // effect-witness: SET-EDITOR-DIFF-DEFAULT-VIEW
    // effect-witness: SET-EDITOR-DIFF-SHOW-WHITESPACE
    fn diff_host_layout_and_whitespace() {
        use crate::commands::tree::tui::ui::diff::{DiffDocument, DiffLayout, DiffLimitState};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.toml");
        let store =
            TreeSettings::with_paths(path.clone(), dir.path().join("p"), dir.path().join("l"));
        for (view, on) in [("inline", false), ("side-by-side", true), ("split", true)] {
            fs::write(&path,format!("agents.editor.diff_default_view={view:?}\nagents.editor.diff_show_whitespace={on}")).unwrap();
            let prefs = read_diff_prefs(&store.load());
            assert_eq!(DiffLayout::for_width(160, prefs.view_mode).split(), on);
            let DiffLimitState::Ready(doc) =
                DiffDocument::compare("line  ", "line", prefs.whitespace, false)
            else {
                panic!()
            };
            assert_eq!(!doc.changes.is_empty(), on);
        }
    }
}
