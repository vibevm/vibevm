#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use std::sync::mpsc::{self, Sender, TryRecvError};

struct LoadedBranches {
    inventory: vibe_wt::BranchTreeInventory,
    places: Vec<BranchPlaceItem>,
    tags: Vec<BranchTagItem>,
}

pub(super) struct BranchRefreshResult {
    generation: u64,
    repo_hint: PathBuf,
    payload: Result<LoadedBranches, String>,
}

fn load_branch_snapshot(repo_hint: &Path) -> Result<LoadedBranches, String> {
    let inventory = vibe_wt::inspect_branch_tree_inventory(repo_hint, &vibe_wt::WtEnv::empty())
        .map_err(|e| e.to_string())?;
    let doc = vibe_wt::family::overlay_live_inventory(&vibe_wt::family::FamilyStore::new(
        &inventory.common_dir,
    ))
    .map_err(|e| e.to_string())?;
    let places = doc
        .places
        .values()
        .map(|p| BranchPlaceItem {
            id: p.id.clone(),
            label: p.label.clone(),
            branch: p.attachment.attached_branch().map(str::to_owned),
            path: PathBuf::from(&p.path),
            is_primary: p.git_id == "primary",
        })
        .collect();
    Ok(LoadedBranches {
        inventory,
        places,
        tags: load_tags(repo_hint).unwrap_or_default(),
    })
}

fn spawn_refresh(generation: u64, repo_hint: PathBuf, tx: Sender<BranchRefreshResult>) {
    std::thread::spawn(move || {
        let payload = load_branch_snapshot(&repo_hint);
        let _ = tx.send(BranchRefreshResult {
            generation,
            repo_hint,
            payload,
        });
    });
}

impl BranchesState {
    fn clear_pending(&mut self) {
        self.pending_rx = None;
        self.pending_repo_hint = None;
        self.loading = false;
    }

    fn begin_refresh(&mut self, repo_hint: &Path) -> Sender<BranchRefreshResult> {
        let (tx, rx) = mpsc::channel();
        self.refresh_generation = self.refresh_generation.wrapping_add(1);
        self.pending_repo_hint = Some(repo_hint.to_path_buf());
        self.pending_rx = Some(rx);
        self.loading = true;
        tx
    }

    pub(crate) fn start_refresh(&mut self, repo_hint: &Path) {
        let tx = self.begin_refresh(repo_hint);
        spawn_refresh(self.refresh_generation, repo_hint.to_path_buf(), tx);
    }

    pub(crate) fn is_loading(&self) -> bool {
        self.loading
    }

    pub(crate) fn poll(&mut self) -> bool {
        if self.comparison.poll() {
            return true;
        }
        let Some(rx) = &self.pending_rx else {
            return false;
        };
        let res = match rx.try_recv() {
            Ok(res) => res,
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => {
                self.clear_pending();
                return true;
            }
        };
        if res.generation != self.refresh_generation
            || Some(&res.repo_hint) != self.pending_repo_hint.as_ref()
        {
            return false;
        }
        self.clear_pending();
        self.apply_loaded_inventory(res.repo_hint, res.payload);
        true
    }

    pub(crate) fn refresh_from_repo(&mut self, repo_hint: &Path) -> bool {
        // Even a failed synchronous read supersedes any outstanding tab load.
        self.refresh_generation = self.refresh_generation.wrapping_add(1);
        self.clear_pending();
        self.apply_loaded_inventory(repo_hint.to_path_buf(), load_branch_snapshot(repo_hint))
    }

    fn apply_loaded_inventory(
        &mut self,
        repo_hint: PathBuf,
        payload: Result<LoadedBranches, String>,
    ) -> bool {
        let loaded = match payload {
            Ok(loaded) => loaded,
            Err(error) => {
                self.last_error = Some(error);
                return false;
            }
        };
        let inv = loaded.inventory;
        if self
            .inventory
            .as_ref()
            .is_none_or(|old| old.common_dir != inv.common_dir)
        {
            self.dual = slot_engine::DualSlotState::for_branches(
                inv.common_dir.clone(),
                inv.repo_name.clone(),
            );
            self.snapshot_viewer = None;
            self.overlay = None;
            self.selected_ref = None;
            self.collapsed.clear();
        }
        self.places = loaded.places;
        self.tags = loaded.tags;
        self.inventory = Some(inv);
        self.repo_root = repo_hint;
        self.move_selection(0);
        self.last_error = None;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for args in [
            vec!["init", "-q", "-b", "main"],
            vec!["commit", "--allow-empty", "-qm", "initial"],
        ] {
            assert!(
                std::process::Command::new("git")
                    .current_dir(dir.path())
                    .args([
                        "-c",
                        "user.name=Test",
                        "-c",
                        "user.email=test@example.invalid",
                        "-c",
                        "commit.gpgsign=false"
                    ])
                    .args(args)
                    .status()
                    .unwrap()
                    .success()
            );
        }
        dir
    }

    fn delayed(
        state: &mut BranchesState,
        path: &Path,
    ) -> (Sender<BranchRefreshResult>, BranchRefreshResult) {
        let tx = state.begin_refresh(path);
        (
            tx,
            BranchRefreshResult {
                generation: state.refresh_generation,
                repo_hint: path.to_owned(),
                payload: Ok(load_branch_snapshot(path).unwrap()),
            },
        )
    }

    #[test]
    fn newer_channel_wins_over_delayed_repo_a() {
        let (a, b) = (repo(), repo());
        let mut state = BranchesState::new(a.path().to_owned());
        assert!(state.refresh_from_repo(a.path()));
        state.overlay = Some(BranchOverlay::Menu(0));
        let (old, late) = delayed(&mut state, a.path());
        let (new, current) = delayed(&mut state, b.path());
        let common = current
            .payload
            .as_ref()
            .unwrap()
            .inventory
            .common_dir
            .clone();
        assert_eq!(state.repo_root, a.path());
        assert!(!state.poll());
        assert!(new.send(current).is_ok());
        assert!(state.poll());
        assert!(old.send(late).is_err());
        assert!(!state.poll());
        assert!(!state.is_loading());
        assert!(state.overlay.is_none());
        assert_eq!(state.repo_root, b.path());
        assert_eq!(state.inventory.unwrap().common_dir, common);
    }

    #[test]
    fn sync_refresh_supersedes_delayed_repo_a_even_on_failure() {
        let (a, b) = (repo(), repo());
        let mut state = BranchesState::new(a.path().to_owned());
        let (tx, late) = delayed(&mut state, a.path());
        assert!(state.refresh_from_repo(b.path()));
        let common = state.inventory.as_ref().unwrap().common_dir.clone();
        assert!(tx.send(late).is_err());
        assert!(!state.poll());
        assert!(!state.is_loading());
        assert_eq!(state.repo_root, b.path());
        let (tx, late) = delayed(&mut state, a.path());
        let missing = tempfile::tempdir().unwrap();
        assert!(!state.refresh_from_repo(missing.path()));
        assert!(tx.send(late).is_err());
        assert!(!state.poll());
        assert!(!state.is_loading());
        assert!(state.last_error.is_some());
        assert_eq!(state.repo_root, b.path());
        assert_eq!(state.inventory.unwrap().common_dir, common);
    }
}
