//! Read-only access to the local Git objects selected for change replay.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-087#REPLAY-MECHANICS");

mod git_tree;
mod layout;
#[cfg(test)]
mod layout_tests;
pub use git_tree::{GitBlob, GitTree};
pub use layout::{FrozenBaseline, baseline};

use super::ModelError;

/// Refusal to resolve a target, map its files, or read change inputs.
#[derive(Debug, thiserror::Error)]
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-087#REPLAY-MISSING-REF")]
pub enum ReplayError {
    #[error(
        "violates REQ spec://org.vibevm.core/vibevm/common/PROP-087#REPLAY-MISSING-REF: replay-target-not-found: replay target {0} not found in this repository ; fix: name a locally available commit"
    )]
    MissingRef(String),
    #[error(
        "violates REQ spec://org.vibevm.core/vibevm/common/PROP-087#REPLAY-MECHANICS: invalid replay tree at {0} ; fix: use a commit with an unambiguous, portable regular file at the requested path"
    )]
    InvalidTree(String),
    #[error(transparent)]
    Model(#[from] ModelError),
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::Path, process::Command};

    pub(super) fn git(root: &Path, args: &[&str]) -> String {
        let output = Command::new("git")
            .current_dir(root)
            .args(args)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout)
            .unwrap()
            .trim_end()
            .to_owned()
    }

    #[test]
    #[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#REPLAY-MECHANICS")]
    #[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#REPLAY-READS-ONLY")]
    #[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#REPLAY-MISSING-REF")]
    fn replay_tree_is_frozen_at_resolution() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let prefix = "vibevm/vibespecs";
        let ledger = "vibevm/vibespecs/ledger.xml";
        git(root, &["init", "-q", "-b", "main"]);
        git(root, &["config", "user.name", "Replay Fixture"]);
        git(root, &["config", "user.email", "fixture@example.invalid"]);
        fs::create_dir_all(root.join(prefix)).unwrap();
        fs::write(root.join(ledger), b"first").unwrap();
        fs::write(root.join("vibevm/vibespecs-sibling"), b"outside").unwrap();
        git(root, &["add", "."]);
        git(
            root,
            &["-c", "commit.gpgsign=false", "commit", "-qm", "first"],
        );
        let first = git(root, &["rev-parse", "HEAD"]);
        let blob = git(root, &["rev-parse", &format!("HEAD:{ledger}")]);
        let index = || fs::read(root.join(".git/index")).unwrap();
        let first_index = index();
        let tree = GitTree::freeze(root, "main").unwrap();
        assert_eq!(first_index, index());

        fs::write(root.join(ledger), b"second").unwrap();
        git(root, &["add", "."]);
        git(
            root,
            &["-c", "commit.gpgsign=false", "commit", "-qm", "second"],
        );
        let second = git(root, &["rev-parse", "HEAD"]);
        assert_ne!(first, second);
        let second_index = index();
        assert_eq!(tree.display_ref(), "main");
        assert_eq!(tree.oid(), first);
        let entries: Vec<_> = tree.entries_under(prefix).unwrap().collect();
        let entry = tree.entry(ledger).unwrap().unwrap();
        assert_eq!(entries, [(ledger, entry)]);
        assert_eq!(
            (entry.mode(), entry.object_type(), entry.oid()),
            ("100644", "blob", blob.as_str())
        );
        assert_eq!(tree.bytes(ledger).unwrap().as_deref(), Some(&b"first"[..]));
        fs::write(root.join("absent"), b"untracked").unwrap();
        assert_eq!(tree.bytes("absent").unwrap(), None);
        for reference in ["does-not-exist", &blob] {
            let err = GitTree::freeze(root, reference).unwrap_err();
            assert!(err.to_string().contains(&format!(
                "replay-target-not-found: replay target {reference} not found in this repository"
            )));
            assert!(matches!(err, ReplayError::MissingRef(r) if r == reference));
        }
        assert_eq!(index(), second_index);
        assert_eq!(git(root, &["rev-parse", "HEAD"]), second);
        assert_eq!(fs::read(root.join(ledger)).unwrap(), b"second");
    }
}
