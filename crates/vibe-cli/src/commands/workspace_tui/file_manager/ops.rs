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
#[allow(dead_code)]
pub(crate) enum FsOp {
    ExtractArchive(super::viewer::viewer_archive::ArchiveBrowser, PathBuf),
    MkdirNested(PathBuf, OsString),
    CreateFile(PathBuf),
    Chmod(PathBuf, links::ChmodModal),
    Link(PathBuf, links::LinkModal),
    Copy(Vec<PathBuf>, PathBuf),
    Move(Vec<PathBuf>, PathBuf),
    Rename(PathBuf, OsString),
    Mkdir(PathBuf, OsString),
    Delete(Vec<PathBuf>),
}
impl FsOp {
    pub fn run(self, roots: &[PathBuf]) -> Result<String> {
        match self {
            Self::ExtractArchive(browser, dest_dir) => {
                guard::parents(&dest_dir)?;
                browser.extract_selected(&dest_dir)
            }
            Self::MkdirNested(base, rel) => {
                mkdir_nested(base, &rel)?;
                Ok("Directory created".into())
            }
            Self::CreateFile(path) => {
                create_new_file(&path)?;
                Ok("File created".into())
            }
            Self::Chmod(path, modal) => {
                modal.apply(&path, roots)?;
                Ok("Permissions updated".into())
            }
            Self::Link(path, modal) => {
                modal.apply(&path, roots)?;
                Ok("Link created".into())
            }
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
                    let dst = dir.join(p.file_name().context("missing filename")?);
                    match native::publish(&p, &dst) {
                        Ok(()) => (),
                        Err(e) if native::is_cross_device_error(&e) => {
                            TransferPlan(TransferKind::Move, vec![p], vec![dst])
                                .run_strict(roots, true)?
                        }
                        Err(e) => return Err(e),
                    }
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
                    let cancel = AtomicBool::new(false);
                    copy(&p, &payload, &cache, &mut stats, (&cancel, false))?;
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
pub(crate) fn run_shell_command(cwd: &Path, cmd: &str) -> Result<Vec<u8>> {
    use std::{
        io::Read,
        process::{Command, Stdio},
    };
    guard::parents(cwd)?;
    let meta = cwd.symlink_metadata()?;
    ensure!(
        meta.is_dir() && !is_symlink_or_junction(&meta),
        "Not a plain directory"
    );
    #[cfg(windows)]
    let (shell, flag) = ("cmd", "/C");
    #[cfg(not(windows))]
    let (shell, flag) = ("sh", "-c");
    let (reader, writer) = std::io::pipe()?;
    let mut child = Command::new(shell)
        .args([flag, cmd])
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(writer.try_clone()?)
        .stderr(writer)
        .spawn()?;
    let mut out = Vec::new();
    let read = reader.take(64 * 1024).read_to_end(&mut out);
    child.wait()?;
    read?;
    Ok(out)
}
fn copy(
    src: &Path,
    dst: &Path,
    cache: &CapabilityCache,
    stats: &mut CopyStats,
    (cancel, verify): (&AtomicBool, bool),
) -> Result<()> {
    let mut stack = vec![(src.to_owned(), dst.to_owned())];
    while let Some((s, d)) = stack.pop() {
        ensure!(!cancel.load(Ordering::Relaxed), "Cancelled");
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
            if verify {
                let valid = if is_symlink_or_junction(&m) {
                    s.read_link()? == d.read_link()?
                } else {
                    m.len() == d.symlink_metadata()?.len() && hash(&s)? == hash(&d)?
                };
                ensure!(valid, "Move verification failed");
            }
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "ops_tests.rs"]
mod ops_tests;
use std::sync::atomic::{AtomicBool, Ordering};
#[allow(dead_code)]
#[path = "ops_dialogs.rs"]
pub(crate) mod dialogs;
#[allow(dead_code)]
#[path = "ops_chmod_links.rs"]
pub(crate) mod links;
fn hash(p: &Path) -> Result<Vec<u8>> {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    std::io::copy(&mut fs::File::open(p)?, &mut h)?;
    Ok(h.finalize().to_vec())
}
#[allow(dead_code)]
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum ConflictChoice {
    Overwrite,
    Skip,
    OverwriteAll,
    SkipAll,
    Abort,
}
#[allow(dead_code)]
#[derive(PartialEq)]
pub(crate) enum TransferKind {
    Copy,
    Move,
}
pub(crate) struct TransferPlan(pub TransferKind, pub Vec<PathBuf>, pub Vec<PathBuf>);
#[allow(dead_code)]
impl TransferPlan {
    pub(super) fn run_strict(self, roots: &[PathBuf], fallback: bool) -> Result<()> {
        self.run(
            roots,
            &AtomicBool::new(false),
            |_| ConflictChoice::Abort,
            |_, _| {},
            fallback,
        )
    }
    pub fn run(
        self,
        roots: &[PathBuf],
        cancel: &AtomicBool,
        mut ask: impl FnMut(&Path) -> ConflictChoice,
        mut progress: impl FnMut(usize, usize),
        force_cross_device_fallback: bool,
    ) -> Result<()> {
        use ConflictChoice::*;
        let Self(kind, src, dst) = self;
        let total = src.len();
        ensure!(total == dst.len(), "Missing targets");
        guard::check_batch_containment(&src, &dst)?;
        let moving = kind == TransferKind::Move;
        let mut policy = None;
        let cache = CapabilityCache::new();
        for (i, (s, d)) in src.into_iter().zip(dst).enumerate() {
            progress(i, total);
            ensure!(!cancel.load(Ordering::Relaxed), "Cancelled");
            guard::parents(&s)?;
            if moving {
                guard::check(&s, roots)?;
            }
            let occupied = guard::exists(&d)?;
            if occupied {
                let choice = policy.unwrap_or_else(|| ask(&d));
                if matches!(choice, SkipAll | OverwriteAll) {
                    policy = Some(choice);
                }
                match choice {
                    Skip | SkipAll => continue,
                    Abort => anyhow::bail!("Aborted"),
                    _ => (),
                }
            }
            guard::parents(&d)?;
            let m = s.symlink_metadata()?;
            let dir = m.is_dir() && !is_symlink_or_junction(&m);
            let publish = |p: &Path| {
                ensure!(!cancel.load(Ordering::Relaxed), "Cancelled");
                if occupied {
                    guard::check_leaf_overwrite(&d, dir, roots)?;
                    native::replace_leaf(p, &d)
                } else {
                    native::publish(p, &d)
                }
            };
            if moving && !force_cross_device_fallback {
                match publish(&s) {
                    Ok(()) => continue,
                    Err(e) if native::is_cross_device_error(&e) => (),
                    Err(e) => return Err(e),
                }
            }
            let tmp = tempfile::Builder::new()
                .prefix(".vibe-move-")
                .tempdir_in(d.parent().context("No parent")?)?;
            let payload = tmp.path().join("payload");
            let mut stats = CopyStats::default();
            copy(&s, &payload, &cache, &mut stats, (cancel, moving))?;
            publish(&payload)?;
            if moving {
                FsOp::Delete(vec![s]).run(roots)?;
            }
        }
        progress(total, total);
        Ok(())
    }
}
#[allow(dead_code)]
pub(crate) fn mkdir_nested(mut base: PathBuf, rel: &std::ffi::OsStr) -> Result<()> {
    let path = guard::relative_subpath(rel)?;
    let target = base.join(&path);
    for c in &path {
        let next = base.join(c);
        guard::parents(&next)?;
        if !guard::exists(&next)? || next == target {
            FsOp::Mkdir(base, c.into()).run(&[])?;
        }
        ensure!(
            next.symlink_metadata()?.file_type().is_dir(),
            "Not a directory"
        );
        base = next;
    }
    Ok(())
}
#[allow(dead_code)]
pub(crate) fn create_new_file(p: &Path) -> Result<()> {
    guard::parents(p)?;
    guard::relative_subpath(p.file_name().context("No name")?)?;
    fs::File::create_new(p)?;
    Ok(())
}
#[allow(dead_code)]
pub(crate) fn spawn_dir_size(
    root: PathBuf,
    cancel: std::sync::Arc<AtomicBool>,
) -> std::thread::JoinHandle<Result<u64>> {
    std::thread::spawn(move || {
        let mut bytes = 0u64;
        let mut stack = vec![root];
        let mut left = 100000;
        while let Some(p) = stack.pop() {
            ensure!(!cancel.load(Ordering::Relaxed), "Cancelled");
            let m = p.symlink_metadata()?;
            if is_symlink_or_junction(&m) {
                continue;
            }
            if m.is_dir() {
                for e in fs::read_dir(p)? {
                    left -= 1;
                    ensure!(left >= 0, "Entry limit");
                    stack.push(e?.path());
                }
            } else {
                bytes = bytes.saturating_add(m.len());
            }
        }
        Ok(bytes)
    })
}
