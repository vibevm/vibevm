specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL");
use super::{super::tui_store::TuiStoreLayout, *};
#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Hotlist {
    paths: Vec<PathBuf>,
}
pub(super) fn load(
    store: Option<TuiStoreLayout>,
    add: Option<PathBuf>,
) -> anyhow::Result<Vec<PathBuf>> {
    let store = store.ok_or_else(|| anyhow::anyhow!("Settings unavailable"))?;
    let path = store.files_file();
    let mut list: Hotlist = store.read_toml(&path);
    if let Some(dir) = add
        && !list.paths.contains(&dir)
    {
        list.paths.push(dir);
        store.write_toml(&path, &list)?;
    }
    Ok(list.paths)
}
#[test]
fn mc_hotlist_roundtrip() -> anyhow::Result<()> {
    let temp = tempfile::tempdir()?;
    let store = Some(TuiStoreLayout::from_settings_dir(temp.path()));
    load(store.clone(), Some(temp.path().into()))?;
    assert_eq!(load(store, None)?, [temp.path()]);
    Ok(())
}
