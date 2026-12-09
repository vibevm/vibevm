//! Worktree accent lookup for callers that already have canonical, verified roots.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-WORKTREES");
use std::path::{Component, Path};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct ColorToken {
    pub slot: u64,
    pub step: u8,
}

/// Inputs come from inventory, not from prefix comparisons on display strings.
/// No filesystem probes or LRU mutations on the render path.
pub(crate) fn resolve_worktree_identity<'a>(
    canonical_path: &Path,
    verified_roots: impl IntoIterator<Item = (&'a Path, ColorToken)>,
) -> Option<(&'a Path, ColorToken)> {
    if canonical_path
        .components()
        .any(|c| c == Component::ParentDir)
    {
        return None;
    }
    verified_roots
        .into_iter()
        .filter(|(root, _)| canonical_path.starts_with(root))
        .max_by_key(|(root, _)| root.components().count())
}

#[test]
fn wtw1_identity_selects_deepest_component_ancestor_not_string_prefix() {
    let app = Path::new("/app");
    let nested = app.join("nested");
    let roots = [
        (nested.as_path(), ColorToken { slot: 2, step: 1 }),
        (app, ColorToken { slot: 0, step: 0 }),
    ];
    assert_eq!(resolve_worktree_identity(app, roots), Some(roots[1]));
    assert_eq!(
        resolve_worktree_identity(&nested.join("file"), roots),
        Some(roots[0])
    );
    assert_eq!(
        resolve_worktree_identity(Path::new("/app2/file"), roots),
        None
    );
    assert_eq!(resolve_worktree_identity(&app.join("../app2"), roots), None);
}
