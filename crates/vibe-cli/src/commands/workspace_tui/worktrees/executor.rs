#![deny(unsafe_code)]
//! Invoke only the guarded library operations, once, on the immutable reviewed checkout.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-WORKTREES");
use super::{actions::*, *};
use anyhow::{Context, ensure};
use std::path::Path;
use vibe_wt::{MergeOptions, RemoveOptions, SwitchOptions, WtEnv};

pub(super) fn remove_options(mode: Removal) -> RemoveOptions {
    RemoveOptions {
        reparent: mode == Removal::Reparent,
        recursive: mode == Removal::Recursive,
        foreground: true,
        no_cd: true,
        force: false,
        force_delete: false,
        yes: false,
        is_tty: false,
        ..Default::default()
    }
}
impl WorktreeJobRequest {
    pub(in crate::commands::workspace_tui) fn execute(&self, env: &WtEnv) -> Result<String> {
        self.execute_inner(env)
            .map_err(crate::commands::wt::sanitize_wt_anyhow)
    }
    fn execute_inner(&self, env: &WtEnv) -> Result<String> {
        let _permit = matches!(self.operation, Operation::Remove(_) | Operation::PurgeNow)
            .then(|| {
                vibe_wt::ops_sleep::lifecycle::local(
                    &self.target.canonical_path,
                    vibe_wt::ops_sleep::lifecycle::Operation::Delete,
                )
            })
            .transpose()?;
        let repo = self.verify()?;
        let cwd = &self.target.canonical_path;
        self.check_cwd(&Path::new(".").canonicalize()?)?;
        let removal = |mode| -> Result<_> {
            let mut options = remove_options(mode);
            let root = if self.survivor.is_some() {
                &self.verified_survivor()?.0.canonical_path
            } else {
                cwd
            };
            let path = cwd
                .to_str()
                .ok_or_else(|| anyhow::anyhow!("Invalid checkout path"))?;
            ensure!(path.trim() == path, "Checkout path cannot round-trip");
            options.target = Some(format!("path:{path}"));
            Ok((root, options))
        };
        Ok(match &self.operation {
            Operation::Sleep => {
                let r = vibe_wt::ops_sleep::run_sleep(
                    cwd,
                    env,
                    &vibe_wt::ops_sleep::SleepOptions {
                        target: None,
                        dry_run: false,
                    },
                )?;
                format!("Sleep: {} bytes reclaimed", r.reclaimed_bytes)
            }
            Operation::Wake => {
                vibe_wt::ops_sleep::run_wake(cwd, env, None)?;
                format!("Wake: {}", cwd.display())
            }
            Operation::Create {
                branch,
                child,
                no_stash,
            } => {
                ensure!(
                    vibe_wt::is_valid_literal_branch_name(branch),
                    "Invalid literal branch name"
                );
                let report = vibe_wt::run_switch(
                    cwd,
                    env,
                    &SwitchOptions {
                        target: branch.clone(),
                        create: true,
                        require_new_branch: true,
                        child: *child,
                        no_stash: *no_stash,
                        defer_family_publish: *child,
                        no_cd: true,
                        is_tty: false,
                        ..Default::default()
                    },
                )?;
                if *child {
                    crate::commands::wt::hydrate_and_finalize_child(&repo, &report)?;
                }
                format!("Created {branch} at {}", report.target_path.display())
            }
            Operation::Merge {
                target,
                keep,
                carry_paths,
            } => {
                ensure!(
                    !self.target.is_detached
                        && self.target.expected_target_oid.as_deref()
                            == Some(vibe_wt::branch_oid(&repo, target)?.as_str()),
                    "Merge target changed"
                );
                let r = vibe_wt::run_merge(
                    cwd,
                    env,
                    &MergeOptions {
                        expected_target_oid: self.target.expected_target_oid.clone(),
                        // Bind the reviewed branch as well as its OID: two refs may share a tip.
                        target: Some(target.clone()),
                        keep: *keep,
                        carry_paths: carry_paths.clone(),
                        foreground: true,
                        is_tty: false,
                        ..Default::default()
                    },
                )?;
                format!(
                    "Merged {} -> {} at {}; {}",
                    r.source_branch,
                    r.target_branch,
                    r.new_target_oid,
                    r.preserved_reason
                        .as_deref()
                        .unwrap_or(if r.worktree_removed {
                            "source removed"
                        } else {
                            "source kept"
                        })
                )
            }
            Operation::MergeBatch(items) => {
                ensure!(
                    items.len() == self.batch_targets.len(),
                    "Batch membership changed"
                );
                for item in items {
                    let t = self
                        .batch_targets
                        .iter()
                        .find(|t| Some(&t.canonical_path) == item.worktree_path.as_ref())
                        .context("Unreviewed batch checkout")?;
                    let target = item.target.as_deref().context("Unreviewed batch target")?;
                    ensure!(
                        item.branch.is_none()
                            && t.expected_target_oid.as_deref()
                                == Some(vibe_wt::branch_oid(&repo, target)?.as_str()),
                        "Batch target changed; review again"
                    );
                }
                let survivor = self.survivor.as_ref().context("No batch survivor")?;
                survivor.verify_checkout(&repo.list_worktrees()?, false)?;
                ensure!(
                    !self
                        .batch_targets
                        .iter()
                        .any(|t| survivor.canonical_path.starts_with(&t.canonical_path)),
                    "Batch survivor is a victim"
                );
                let report =
                    vibe_wt::ops_merge::run_merge_batch(&survivor.canonical_path, env, items)?;
                super::merge_modal::batch_summary(&report)
            }
            Operation::PurgeNow => {
                let (root, options) = removal(Removal::Leaf)?;
                let r = vibe_wt::ops_remove::run_remove_observed_with_purge(
                    root, env, &options, None, true, None,
                )?;
                format!("Permanently removed {}", r.worktree_path.display())
            }
            Operation::Remove(mode) => {
                ensure!(
                    *mode != Removal::Leaf || self.descendants.is_empty(),
                    "Non-leaf removal requires an explicit subtree choice"
                );
                let (root, options) = removal(*mode)?;
                let r = vibe_wt::run_remove(root, env, &options)?;
                format!(
                    "Removed {}; branch deleted: {}",
                    r.worktree_path.display(),
                    r.branch_deleted
                )
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn execute_formats_worktree_errors() -> Result<()> {
        use std::{
            process::Command,
            time::{Duration, Instant},
        };
        let tmp = tempfile::tempdir()?;
        let root = tmp.path().canonicalize()?;
        for args in [
            vec!["init", "-qb", "main"],
            vec![
                "-c",
                "user.name=T",
                "-c",
                "user.email=t@example.invalid",
                "commit",
                "--allow-empty",
                "-qm",
                "base",
            ],
        ] {
            ensure!(
                Command::new("git")
                    .current_dir(&root)
                    .args(args)
                    .status()?
                    .success()
            );
        }
        let mut app = WorkspaceApp::new(Screen::Worktrees, None, root.clone(), None, true);
        ensure!(app.refresh_worktrees(Some((root.join(".git"), root))));
        let start = Instant::now();
        while app.worktrees.focus.is_some() {
            app.probe_tick();
            ensure!(start.elapsed() < Duration::from_secs(8));
            std::thread::sleep(Duration::from_millis(5));
        }
        let job = app.lifecycle_request(WorktreeCommand::Remove)?;
        let msg = job.execute(&WtEnv::empty()).unwrap_err().to_string();
        assert!(
            msg.contains("Why:") && msg.contains("Fix:") && !msg.contains("spec://"),
            "{msg}"
        );
        Ok(())
    }
}
