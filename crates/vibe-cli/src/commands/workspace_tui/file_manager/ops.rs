//! All operations run off the UI thread; publication is never an implicit merge.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL");
use super::{native, ops_guard as guard};
use anyhow::{Context, Result, ensure};
use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
};
use vibe_reflink::{
    CapabilityCache, CopyStats, LinkMode, LinkOptions, is_symlink_or_junction, link_file,
};
pub(crate) enum FsOp {
    Copy(Vec<PathBuf>, PathBuf),
    Move(Vec<PathBuf>, PathBuf),
    Rename(PathBuf, OsString),
    Mkdir(PathBuf, OsString),
    Delete(Vec<PathBuf>),
}
impl FsOp {
    pub fn run(self, roots: &[PathBuf]) -> Result<String> {
        match self {
            Self::Mkdir(parent, n) => {
                guard::name(&n)?;
                vibe_safefs::Project::open(&parent)?
                    .root_dir()?
                    .create_child_exclusive(n.to_str().context("unsupported directory name")?)?;
                Ok("Directory created".into())
            }
            Self::Rename(p, n) => {
                guard::name(&n)?;
                let dst = p.with_file_name(n);
                guard::check(&p, roots)?;
                native::publish(&p, &dst)?;
                Ok("Renamed".into())
            }
            Self::Move(paths, dir) => {
                guard::check_batch(&paths, Some(&dir))?;
                for p in &paths {
                    guard::check(p, roots)?
                }
                for p in paths {
                    guard::check(&p, roots)?;
                    native::publish(&p, &dir.join(p.file_name().context("missing filename")?))?
                }
                Ok("Moved".into())
            }
            Self::Copy(paths, dir) => {
                guard::check_batch(&paths, Some(&dir))?;
                let mut stats = CopyStats::default();
                let cache = CapabilityCache::new();
                for p in paths {
                    let target = dir.join(p.file_name().context("missing filename")?);
                    let stage = tempfile::Builder::new()
                        .prefix(".vibe-copy-")
                        .tempdir_in(&dir)?;
                    let payload = stage.path().join("payload");
                    copy(&p, &payload, &cache, &mut stats)?;
                    native::publish(&payload, &target)?;
                }
                Ok(if stats.reflinked_files > 0 {
                    format!("Copied · CoW ✓ ({} cloned)", stats.reflinked_files)
                } else {
                    "Copied".into()
                })
            }
            Self::Delete(paths) => {
                guard::check_batch(&paths, None)?;
                for p in &paths {
                    guard::check(p, roots)?
                }
                for p in paths {
                    guard::check(&p, roots)?;
                    let meta = fs::symlink_metadata(&p)?;
                    if is_symlink_or_junction(&meta) {
                        #[cfg(windows)]
                        {
                            use std::os::windows::fs::MetadataExt;
                            if meta.file_attributes() & 16 != 0 {
                                fs::remove_dir(&p)?;
                                continue;
                            }
                        }
                        fs::remove_file(p)?
                    } else if meta.is_dir() {
                        fs::remove_dir_all(p)?
                    } else {
                        fs::remove_file(p)?
                    }
                }
                Ok("Deleted".into())
            }
        }
    }
}
fn copy(src: &Path, dst: &Path, cache: &CapabilityCache, stats: &mut CopyStats) -> Result<()> {
    let mut stack = vec![(src.to_owned(), dst.to_owned())];
    while let Some((s, d)) = stack.pop() {
        let m = fs::symlink_metadata(&s)?;
        if !is_symlink_or_junction(&m) && m.is_dir() {
            fs::create_dir(&d)?;
            for entry in fs::read_dir(s)? {
                let e = entry?;
                stack.push((e.path(), d.join(e.file_name())))
            }
        } else {
            ensure!(
                m.is_file() || is_symlink_or_junction(&m),
                "Cannot copy special file {}",
                s.display()
            );
            stats.merge(link_file(
                &s,
                &d,
                LinkOptions::with_link_mode(LinkMode::Auto)
                    .with_force_overwrite(false)
                    .with_tolerate_vanished(false),
                cache,
            )?);
        }
    }
    Ok(())
}
