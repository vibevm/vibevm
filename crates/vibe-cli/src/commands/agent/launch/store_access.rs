//! Grant only external stores reachable through trusted dependency links at the target.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-AGENT");
use super::super::paths::agent_path;
use anyhow::{Context, Result};
use std::path::{Path, PathBuf};
use vibe_workspace::{system_prompt::HarnessKind, vibedeps::external_store_access_roots};

pub(super) const KEY: &str = "VIBE_VIBEDEPS_STORE_ROOT";
pub(super) struct StoreAccess {
    pub roots: Vec<PathBuf>,
    pub value: Option<String>,
    pub flags: Vec<String>,
    pub note: Option<String>,
}
impl StoreAccess {
    pub fn resolve(target: &Path, kind: HarnessKind, disabled: bool) -> Result<Self> {
        let project = vibe_safefs::Project::open(target)?;
        let roots: Vec<_> = external_store_access_roots(&project)?
            .into_iter()
            .map(agent_path)
            .collect();
        let mut flags = Vec::new();
        let mut note = None;
        let value = if !disabled && !roots.is_empty() {
            let paths = std::env::join_paths(&roots)?
                .into_string()
                .ok()
                .context("store paths must be UTF-8")?;
            let flag = match kind {
                HarnessKind::Claude | HarnessKind::Codex | HarnessKind::Agy => Some("--add-dir"),
                HarnessKind::Qwen => Some("--include-directories"),
                HarnessKind::Hermes => {
                    note = Some(format!("Linked dependency store: {paths}."));
                    None
                }
                _ => None,
            };
            if let Some(flag) = flag {
                for root in &roots {
                    flags.extend([
                        flag.into(),
                        root.to_str().context("store paths must be UTF-8")?.into(),
                    ]);
                }
            }
            Some(paths)
        } else {
            None
        };
        Ok(Self {
            roots,
            value,
            flags,
            note,
        })
    }
}
