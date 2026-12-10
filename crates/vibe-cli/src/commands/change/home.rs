//! The selected node and world a writing change verb acts on.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-SCAFFOLD");

use std::path::{Path, PathBuf};
use vibe_core::manifest::{Manifest, change::ChangeContext};
use vibe_spec::SelfCoordinate;

pub(super) struct ChangeHome {
    pub selected_root: PathBuf,
    pub world_root: PathBuf,
    pub consumer: SelfCoordinate,
    pub context: ChangeContext,
}

pub(super) fn change_home(
    path: &Path,
    pair: &crate::cli::TargetPairArgs,
) -> anyhow::Result<ChangeHome> {
    let selected = super::selected(path, pair)?;
    let text = std::fs::read_to_string(selected.selected_root.join("vibe.toml"))?;
    let manifest = Manifest::parse_str(&text)?;
    let node = manifest.consumer_node().ok_or_else(|| anyhow::anyhow!("violates REQ spec://org.vibevm.core/vibevm/common/PROP-071#CHANGE-SCAFFOLD: the selected vibe.toml declares no project or package; fix surface: vibe.toml"))?;
    let consumer = SelfCoordinate::new(node.group.map(|g| g.to_string()), node.name);
    let context = ChangeContext::for_node(&manifest, selected.selected.as_str(), None)?;
    Ok(ChangeHome {
        selected_root: selected.selected_root,
        world_root: selected.workspace.root,
        consumer,
        context,
    })
}
