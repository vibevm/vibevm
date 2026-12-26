#![deny(unsafe_code)]
//! Application adapter: select one phase or an explicitly launched companion.
use super::*;
use crate::{WtEnv, config::ApprovalsStore, git::RepoContext};
use std::path::PathBuf;
#[derive(Debug)]
pub enum Failure {
    Recipe(WtError),
    Trust(TrustRequired),
}
impl From<WtError> for Failure {
    fn from(e: WtError) -> Self {
        Self::Recipe(e)
    }
}
#[derive(Clone, Debug)]
pub enum Selection {
    Setup,
    Init,
    Refresh,
    Archive,
    Companion(String),
}
pub struct ScriptPlan {
    root: PathBuf,
    key: String,
    snapshot: String,
    commands: ApprovedScripts,
    selection: Selection,
}
impl ScriptPlan {
    pub fn prepare(root: &Path, env: &WtEnv, selection: Selection) -> Result<Self, Failure> {
        let repo = RepoContext::discover(root)?;
        if repo.worktree_root.as_deref() != Some(root) {
            return Err(invalid("expected worktree root").into());
        }
        let key = repo
            .git_common_dir
            .to_str()
            .ok_or_else(|| invalid("non-UTF8 common directory"))?
            .to_owned();
        let pair = RecipePair::load(root)?;
        let mut prefs = preferences::Preferences::load(root)?;
        let w = import::with_preferences(root, env, &mut prefs)?
            .ok_or_else(|| invalid("no workspace recipe"))?;
        let snapshot =
            digest(&serde_json::to_vec(&(pair.snapshot, &w)).expect("serializable workspace"));
        let scripts: &[String] = match &selection {
            Selection::Setup => &w.lifecycle.setup,
            Selection::Init => &w.lifecycle.init,
            Selection::Refresh => &w.lifecycle.refresh,
            Selection::Archive => &w.lifecycle.archive,
            Selection::Companion(id) => std::slice::from_ref(
                &w.companions
                    .iter()
                    .find(|c| &c.id == id)
                    .ok_or_else(|| invalid("unknown companion"))?
                    .script,
            ),
        };
        prefs.check(matches!(selection, Selection::Setup), scripts)?;
        let store = env
            .approvals_path()
            .map(|p| ApprovalsStore::load(&p))
            .transpose()?
            .unwrap_or_default();
        let commands = ApprovedScripts::check(&store, &key, scripts.iter().map(String::as_str))
            .map_err(Failure::Trust)?;
        Ok(Self {
            root: root.to_owned(),
            key,
            snapshot,
            commands,
            selection,
        })
    }
    pub fn scripts(&self) -> &[String] {
        self.commands.scripts()
    }
    /// Execute through the host launch seam, always in the original checkout.
    pub fn dispatch(
        self,
        env: &WtEnv,
        mut launch: impl FnMut(&Path, &str) -> WtResult<()>,
    ) -> Result<(), Failure> {
        for text in self.scripts() {
            let current = Self::prepare(&self.root, env, self.selection.clone())?;
            if current.snapshot != self.snapshot || current.key != self.key {
                return Err(invalid("workspace recipe or checkout changed").into());
            }
            launch(&self.root, text)?
        }
        Ok(())
    }
}
