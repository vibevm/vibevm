specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL");
use super::{dialogs::SingleLinePrompt, *};
pub(crate) struct ChmodModal(pub SingleLinePrompt);
impl ChmodModal {
    pub fn apply(self, p: &Path, roots: &[PathBuf]) -> Result<()> {
        guard::parents(p)?;
        guard::check(p, roots)?;
        ensure!(
            !is_symlink_or_junction(&p.symlink_metadata()?),
            "Refusing link"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = u32::from_str_radix(&self.0.value(), 8)?;
            ensure!(mode <= 0o7777, "Invalid mode");
            Ok(fs::set_permissions(p, fs::Permissions::from_mode(mode))?)
        }
        #[cfg(not(unix))]
        anyhow::bail!("Unix only")
    }
}
pub(crate) struct LinkModal(pub SingleLinePrompt, pub bool);
impl LinkModal {
    pub fn apply(self, src: &Path, roots: &[PathBuf]) -> Result<()> {
        let dst = src.with_file_name(guard::relative_subpath(self.0.value().as_ref())?);
        guard::parents(&dst)?;
        if self.1 {
            guard::check(src, roots)?;
            return Ok(fs::hard_link(src, dst)?);
        }
        #[cfg(unix)]
        std::os::unix::fs::symlink(src, dst)?;
        #[cfg(windows)]
        if src.is_dir() {
            std::os::windows::fs::symlink_dir(src, dst)?
        } else {
            std::os::windows::fs::symlink_file(src, dst)?
        }
        Ok(())
    }
}
