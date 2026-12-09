//! Literal local branch names and bounded, template-independent worktree naming.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-AGENT");

use crate::{RepoContext, WorktreeInfo, WtError, WtResult};
use sha2::{Digest, Sha256};
use std::time::{SystemTime, UNIX_EPOCH};

/// Test a literal worktree branch name, not a revspec, option, or modifier.
/// ```
/// use vibe_wt::is_valid_literal_branch_name;
/// assert!(is_valid_literal_branch_name("feat/café"));
/// assert!(!is_valid_literal_branch_name("+merge"));
/// ```
pub fn is_valid_literal_branch_name(name: &str) -> bool {
    !matches!(name, "@" | "HEAD")
        && !name.starts_with(['-', '+'])
        && !name.contains(['~', '^', ':', '?', '*', '[', '\\'])
        && !name.contains("..")
        && !name.contains("@{")
        && !name
            .chars()
            .any(|c| c.is_whitespace() || c.is_ascii_control())
        && name.split('/').all(|c| {
            !c.is_empty() && !c.starts_with('.') && !c.ends_with('.') && !c.ends_with(".lock")
        })
}

/// Derive a repeatable adjective-noun pair from the seed and retry counter.
/// ```
/// let name = vibe_wt::generate_petname("example", 0);
/// assert!(vibe_wt::is_valid_literal_branch_name(&name));
/// ```
pub fn generate_petname(seed: &str, attempt: u32) -> String {
    fn pick(list: &str, bytes: [u8; 4]) -> &str {
        let i = u32::from_be_bytes(bytes) as usize % list.lines().count().max(1);
        list.lines().nth(i).unwrap_or("swift")
    }
    let hash = Sha256::new()
        .chain_update(seed)
        .chain_update(attempt.to_be_bytes())
        .finalize();
    let adj = pick(
        include_str!("template/words/adjectives.txt"),
        [hash[0], hash[1], hash[2], hash[3]],
    );
    let noun = pick(
        include_str!("template/words/nouns.txt"),
        [hash[4], hash[5], hash[6], hash[7]],
    );
    format!("{adj}-{noun}")
}

/// Suggest a vacant local branch. The caller must still require fresh creation at checkout.
/// ```no_run
/// use vibe_wt::{allocate_unique_petname, RepoContext};
/// let repo = RepoContext::discover(std::path::Path::new("."))?;
/// let candidate = allocate_unique_petname(&repo, &repo.list_worktrees()?, 32)?;
/// # Ok::<(), vibe_wt::WtError>(())
/// ```
pub fn allocate_unique_petname(
    repo: &RepoContext,
    existing_worktrees: &[WorktreeInfo],
    max_attempts: u32,
) -> WtResult<String> {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let seed = format!("{}:{}:{now}", repo.repo_name, std::process::id());
    for i in 0..max_attempts {
        let name = generate_petname(&seed, i);
        if !existing_worktrees
            .iter()
            .any(|w| w.branch.as_ref() == Some(&name))
            && !crate::ops_switch::branch_exists(repo, &name)?
        {
            return Ok(name);
        }
    }
    Err(WtError::InvalidInput {
        field: "petname".into(),
        reason: format!("no vacant branch in {max_attempts} attempts"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uwt_petname_generates_valid_branch_without_jinja() {
        let first = generate_petname("seed", 0);
        assert_eq!(first, generate_petname("seed", 0));
        assert_ne!(first, generate_petname("seed", 1));
        assert!(first.contains('-') && is_valid_literal_branch_name(&first));
    }

    #[test]
    fn uwt_literal_branch_validator_handles_valid_and_invalid_names() {
        for name in ["feature-a", "feat/login", "name@host", "café"] {
            assert!(is_valid_literal_branch_name(name), "{name}");
        }
        for name in [
            "", "@", "-x", "+wt", "a b", "a\x7f", "a//b", "a..b", "a@{b", "/x", "x/", "a/.b",
            "a./b", "a.lock/b", "a~", "a^", "a:", "a?", "a*", "a[", "a\\",
        ] {
            assert!(!is_valid_literal_branch_name(name), "{name}");
        }
    }
}
