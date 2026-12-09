//! Paths handed to harness executables.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-UNIFIED-AGENT");
use std::path::PathBuf;
// Keep canonical spellings for containment checks. Only local drive paths need
// conversion for child processes; leave UNC and device namespaces intact.
pub(crate) fn agent_path(path: PathBuf) -> PathBuf {
    #[cfg(windows)]
    if let Some(std::path::Component::Prefix(prefix)) = path.components().next()
        && matches!(prefix.kind(), std::path::Prefix::VerbatimDisk(_))
    {
        return vibe_wt::strip_verbatim_prefix(&path);
    }
    path
}
