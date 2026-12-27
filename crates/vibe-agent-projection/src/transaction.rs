#![deny(unsafe_code)]
//! Content-bound skill transactions. State is an owner-private directory outside discovery roots.
use crate::skills::{State, name_ok, preview, validate_paths};
use anyhow::{Result, bail, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
    time::SystemTime,
};
use vibe_safefs::Project;
pub type Files = BTreeMap<String, Vec<u8>>;
fn hash(v: &impl Serialize) -> Result<String> {
    Ok(format!("{:x}", Sha256::digest(serde_json::to_vec(v)?)))
}
fn snapshot(dir: &Path) -> Result<Files> {
    let mut todo = vec![dir.to_owned()];
    let mut files = Files::new();
    let mut total = 0u64;
    let mut count = 0;
    while let Some(d) = todo.pop() {
        for item in fs::read_dir(d)? {
            let e = item?;
            let path = e.path();
            let ty = e.file_type()?;
            count += 1;
            ensure!(count <= 8192);
            if ty.is_dir() {
                todo.push(path)
            } else {
                ensure!(ty.is_file(), "unsupported placement");
                total = total.saturating_add(e.metadata()?.len());
                ensure!(total <= 512 * 1024 * 1024);
                files.insert(
                    path.strip_prefix(dir)?
                        .to_str()
                        .ok_or_else(|| anyhow::anyhow!("bad path"))?
                        .replace(std::path::MAIN_SEPARATOR, "/"),
                    fs::read(path)?,
                );
            }
        }
    }
    Ok(files)
}
#[derive(Serialize)]
pub struct Install {
    pub state: State,
    pub plan_hash: String,
    pub digest: String,
}
pub fn plan(root: &Path, name: &str, files: &Files, receipt: Option<&str>) -> Result<Install> {
    ensure!(name_ok(name) && files.contains_key("SKILL.md"));
    validate_paths(&files.keys().cloned().collect::<Vec<_>>())?;
    let root = root.canonicalize()?;
    let dst = root.join(name);
    let collision = fs::read_dir(&root)?
        .collect::<io::Result<Vec<_>>>()?
        .iter()
        .any(|e| {
            e.file_name() != name && e.file_name().to_string_lossy().eq_ignore_ascii_case(name)
        });
    let mut link = false;
    let current = match dst.symlink_metadata() {
        Ok(m) if m.is_dir() => Some(hash(&snapshot(&dst)?)?),
        Ok(_) => {
            link = true;
            None
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e.into()),
    };
    let digest = hash(files)?;
    let state = preview(current.as_deref(), receipt, &digest, link, collision);
    let plan_hash = hash(&(dst, state, &digest, current, receipt))?;
    Ok(Install {
        state,
        plan_hash,
        digest,
    })
}
/// OS lock lifetime is tied to the handle; process death releases it without PID guessing.
fn lock(state: &Path) -> Result<impl Drop> {
    let root = Project::open(state)?.root_dir()?;
    root.verify_user_owned_parent()?;
    Ok(root.private_lock("skills.lock")?)
}
fn rename(from: &Path, to: &Path) -> Result<()> {
    ensure!(
        matches!(to.symlink_metadata(),Err(e)if e.kind()==io::ErrorKind::NotFound),
        "destination occupied"
    );
    fs::rename(from, to).map_err(|e| {
        if e.kind() == io::ErrorKind::ResourceBusy || matches!(e.raw_os_error(), Some(32 | 33)) {
            anyhow::anyhow!("retryable: placement busy")
        } else {
            e.into()
        }
    })
}
// The kernel releases the exclusive state lock when its owner dies. Only a
// matching private intent permits the next lock holder to reclaim a candidate.
#[derive(Serialize, Deserialize)]
struct Installing {
    destination: PathBuf,
    plan: String,
    digest: String,
}
fn recover_install(state: &Path, dst: &Path, slot: &str) -> Result<()> {
    let root = Project::open(state)?.root_dir()?;
    let Some(bytes) = root.read_private_metadata(slot, 65536)? else {
        return Ok(());
    };
    let intent: Installing = serde_json::from_slice(&bytes)?;
    ensure!(
        intent.destination == dst
            && intent.plan.len() == 64
            && intent.plan.bytes().all(|b| b.is_ascii_hexdigit()),
        "installation owner changed"
    );
    let stage = dst.with_file_name(format!(".stage-{}", intent.plan));
    let old = dst.with_file_name(format!(".backup-{}", intent.plan));
    let exists = |path: &Path| -> Result<bool> {
        match path.symlink_metadata() {
            Ok(m) => {
                ensure!(m.is_dir(), "unsafe installation path");
                Ok(true)
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
            Err(e) => Err(e.into()),
        }
    };
    if exists(&old)? {
        if !exists(dst)? {
            rename(&old, dst)?
        } else {
            ensure!(
                !exists(&stage)? && hash(&snapshot(dst)?)? == intent.digest,
                "interrupted installation changed"
            );
            fs::remove_dir_all(&old)?;
        }
    }
    if exists(&stage)? {
        fs::remove_dir_all(stage)?;
    }
    fs::remove_file(state.join(slot))?;
    Ok(())
}
pub fn install(
    state: &Path,
    root: &Path,
    name: &str,
    files: &Files,
    receipt: Option<&str>,
    consent: &str,
    discard_local: bool,
) -> Result<String> {
    let _guard = lock(state)?;
    let root = root.canonicalize()?;
    ensure!(name_ok(name));
    let dst = root.join(name);
    let slot = format!("install-{}.json", hash(&dst)?);
    recover_install(state, &dst, &slot)?;
    let p = plan(&root, name, files, receipt)?;
    ensure!(p.plan_hash == consent, "exact plan required");
    match p.state {
        State::NameCollision | State::ExternalLink => bail!("protected placement"),
        State::Modified | State::Unowned => {
            ensure!(discard_local, "replace-and-discard-local required")
        }
        State::Unchanged => return Ok(p.digest),
        _ => {}
    }
    let stage = root.join(format!(".stage-{}", p.plan_hash));
    let old = root.join(format!(".backup-{}", p.plan_hash));
    for candidate in [&stage, &old] {
        ensure!(
            matches!(candidate.symlink_metadata(),Err(e) if e.kind()==io::ErrorKind::NotFound),
            "foreign installation path"
        );
    }
    let project = Project::open(state)?;
    let intent = Installing {
        destination: dst.clone(),
        plan: p.plan_hash.clone(),
        digest: p.digest.clone(),
    };
    project.publish_new_in_with_mode(
        &project.root_dir()?,
        &slot,
        &serde_json::to_vec(&intent)?,
        Some(0o600),
    )?;
    if let Err(e) = fs::create_dir(&stage) {
        fs::remove_file(state.join(&slot))?;
        return Err(e.into());
    }
    let write = (|| -> Result<()> {
        for (rel, bytes) in files {
            let path = stage.join(rel);
            fs::create_dir_all(path.parent().unwrap())?;
            use io::Write;
            fs::File::create_new(path)?.write_all(bytes)?;
        }
        ensure!(plan(&root, name, files, receipt)?.plan_hash == consent);
        if p.state != State::Missing {
            rename(&dst, &old)?;
        }
        if let Err(e) = rename(&stage, &dst) {
            if p.state != State::Missing {
                rename(&old, &dst)?
            }
            return Err(e);
        }
        Ok(())
    })();
    if let Err(e) = write {
        let _ = fs::remove_dir_all(stage);
        return Err(e);
    }
    if p.state != State::Missing {
        fs::remove_dir_all(old)?;
    }
    fs::remove_file(state.join(slot))?;
    Ok(p.digest)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Block {
    Bundled,
    PluginOwned,
    Unowned,
    Missing,
    Stale,
}
pub struct Target {
    pub canonical: PathBuf,
    pub aliases: Vec<PathBuf>,
    pub receipt: String,
    pub modified: Option<SystemTime>,
    pub protected: Option<Block>,
}
#[derive(Serialize)]
pub struct Delete {
    pub placements: Vec<PathBuf>,
    pub plan_hash: String,
}
pub fn deletion(
    roots: &[PathBuf],
    targets: &[Target],
) -> Result<std::result::Result<Delete, Block>> {
    ensure!((1..=512).contains(&targets.len()));
    let roots = roots
        .iter()
        .map(fs::canonicalize)
        .collect::<io::Result<BTreeSet<_>>>()?;
    let mut placements = BTreeSet::new();
    let mut digests = BTreeMap::new();
    for t in targets {
        if let Some(b) = t.protected {
            return Ok(Err(b));
        }
        let Ok(dir) = t.canonical.canonicalize() else {
            return Ok(Err(Block::Missing));
        };
        if !roots.iter().any(|r| dir.starts_with(r) && dir != *r)
            || t.canonical.symlink_metadata()?.is_symlink()
        {
            return Ok(Err(Block::Unowned));
        }
        let file = dir.join("SKILL.md");
        let Ok(meta) = file.symlink_metadata() else {
            return Ok(Err(Block::Missing));
        };
        if !meta.is_file() {
            return Ok(Err(Block::Unowned));
        }
        if Some(meta.modified()?) != t.modified {
            return Ok(Err(Block::Stale));
        }
        let digest = hash(&snapshot(&dir)?)?;
        if digest != t.receipt {
            return Ok(Err(Block::Unowned));
        }
        digests.insert(dir.clone(), (digest, t.modified));
        placements.insert(dir.clone());
        for a in &t.aliases {
            let parent = a
                .parent()
                .ok_or_else(|| anyhow::anyhow!("alias parent"))?
                .canonicalize()?;
            let dest = a.canonicalize()?;
            if !a.symlink_metadata()?.is_symlink()
                || !roots.iter().any(|r| parent.starts_with(r))
                || !(dest == dir || dest == file)
            {
                return Ok(Err(Block::Unowned));
            }
            placements.insert(parent.join(a.file_name().unwrap()));
        }
    }
    let placements: Vec<_> = placements.into_iter().collect();
    for (a, b) in placements.iter().zip(placements.iter().skip(1)) {
        ensure!(!b.starts_with(a), "overlapping placements")
    }
    Ok(Ok(Delete {
        plan_hash: hash(&(&placements, digests))?,
        placements,
    }))
}
#[derive(Serialize, Deserialize)]
struct Journal {
    paths: Vec<PathBuf>,
    committed: bool,
}
fn staged(path: &Path, key: &str, i: usize) -> PathBuf {
    path.with_file_name(format!(".delete-{key}-{i}"))
}
fn finish(j: &Journal, key: &str) -> Result<()> {
    for (i, path) in j.paths.iter().enumerate().rev() {
        let backup = staged(path, key, i);
        let m = match backup.symlink_metadata() {
            Ok(m) => m,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e.into()),
        };
        if !j.committed {
            rename(&backup, path)?
        } else if m.is_dir() {
            fs::remove_dir_all(backup)?
        } else {
            fs::remove_file(backup)?
        }
    }
    Ok(())
}
fn recover(state: &Path, paths: &[PathBuf], key: &str) -> Result<()> {
    let f = state.join(format!("{key}.json"));
    match f.symlink_metadata() {
        Ok(m) => ensure!(m.is_file() && m.len() <= 16 * 1024 * 1024, "unsafe journal"),
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.into()),
    }
    let bytes = match fs::read(&f) {
        Ok(b) => b,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e.into()),
    };
    let Ok(j) = serde_json::from_slice::<Journal>(&bytes) else {
        return rename(&f, &f.with_extension(format!("bad-{}", hash(&bytes)?)));
    };
    ensure!(j.paths == paths, "different journal owner");
    finish(&j, key)?;
    fs::remove_file(f)?;
    Ok(())
}
/// Recover a whole interrupted batch before discovery, including absent staged targets.
/// Never follow an untrusted journal outside the supplied discovery roots.
pub fn recover_batches(state: &Path, roots: &[PathBuf]) -> Result<()> {
    let _guard = lock(state)?;
    let roots = roots
        .iter()
        .map(fs::canonicalize)
        .collect::<io::Result<Vec<_>>>()?;
    for item in fs::read_dir(state)? {
        let item = item?;
        let file = item.path();
        let Some(key) = file
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|n| n.strip_suffix(".json"))
            .filter(|k| k.len() == 64 && k.bytes().all(|b| b.is_ascii_hexdigit()))
        else {
            continue;
        };
        ensure!(
            item.file_type()?.is_file() && item.metadata()?.len() <= 16 * 1024 * 1024,
            "unsafe journal"
        );
        let bytes = fs::read(&file)?;
        let Ok(j) = serde_json::from_slice::<Journal>(&bytes) else {
            rename(
                &file,
                &file.with_extension(format!("bad-{}", hash(&bytes)?)),
            )?;
            continue;
        };
        ensure!(!j.paths.is_empty());
        for path in &j.paths {
            let parent = path.parent().ok_or_else(|| anyhow::anyhow!("bad path"))?;
            ensure!(
                path.file_name().is_some()
                    && parent.canonicalize()? == parent
                    && roots.iter().any(|r| parent.starts_with(r)),
                "unauthorized placement"
            );
        }
        let d = Delete {
            placements: j.paths,
            plan_hash: String::new(),
        };
        ensure!(d.key()? == key, "journal owner mismatch");
        recover(state, &d.placements, key)?;
    }
    Ok(())
}
impl Delete {
    fn key(&self) -> Result<String> {
        hash(
            &self
                .placements
                .iter()
                .map(|p| p.to_string_lossy().to_lowercase())
                .collect::<Vec<_>>(),
        )
    }
    pub fn recover(&self, state: &Path) -> Result<()> {
        let _guard = lock(state)?;
        recover(state, &self.placements, &self.key()?)
    }
    pub fn apply(
        &self,
        state: &Path,
        roots: &[PathBuf],
        targets: &[Target],
        consent: &str,
    ) -> Result<()> {
        let _guard = lock(state)?;
        ensure!(consent == self.plan_hash);
        let key = self.key()?;
        recover(state, &self.placements, &key)?;
        let fresh = deletion(roots, targets)?.map_err(|b| anyhow::anyhow!("blocked: {b:?}"))?;
        ensure!(
            fresh.plan_hash == consent && fresh.placements == self.placements,
            "plan changed"
        );
        let p = Project::open(state)?;
        let root = p.root_dir()?;
        let name = format!("{key}.json");
        let mut j = Journal {
            paths: fresh.placements,
            committed: false,
        };
        for (i, path) in j.paths.iter().enumerate() {
            ensure!(
                matches!(staged(path,&key,i).symlink_metadata(),Err(e)if e.kind()==io::ErrorKind::NotFound)
            );
        }
        p.publish_new_in_with_mode(&root, &name, &serde_json::to_vec(&j)?, Some(0o600))?;
        for (i, path) in j.paths.iter().enumerate() {
            if let Err(e) = rename(path, &staged(path, &key, i)) {
                finish(&j, &key)?;
                fs::remove_file(state.join(&name))?;
                return Err(e);
            }
        }
        j.committed = true;
        p.write_atomic_in_with_mode(&root, &name, &serde_json::to_vec(&j)?, Some(0o600))?;
        finish(&j, &key)?;
        fs::remove_file(state.join(name))?;
        Ok(())
    }
}
#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    #[test]
    fn exact_install_delete() {
        let root = tempfile::tempdir().unwrap();
        let state = tempfile::tempdir().unwrap();
        fs::set_permissions(state.path(), fs::Permissions::from_mode(0o700)).unwrap();
        let files = Files::from([("SKILL.md".into(), b"hi".to_vec())]);
        let p = plan(root.path(), "example", &files, None).unwrap();
        let digest = install(
            state.path(),
            root.path(),
            "example",
            &files,
            None,
            &p.plan_hash,
            false,
        )
        .unwrap();
        let dir = root.path().join("example");
        let slot = format!("install-{}.json", hash(&dir).unwrap());
        let intent = Installing {
            destination: dir.clone(),
            plan: p.plan_hash.clone(),
            digest: p.digest.clone(),
        };
        let project = Project::open(state.path()).unwrap();
        project
            .publish_new_in_with_mode(
                &project.root_dir().unwrap(),
                &slot,
                &serde_json::to_vec(&intent).unwrap(),
                Some(0o600),
            )
            .unwrap();
        rename(
            &dir,
            &dir.with_file_name(format!(".backup-{}", p.plan_hash)),
        )
        .unwrap();
        recover_install(state.path(), &dir, &slot).unwrap();
        let file = dir.join("SKILL.md");
        let alias = root.path().join("alias");
        std::os::unix::fs::symlink(&file, &alias).unwrap();
        let t = [Target {
            canonical: dir.clone(),
            aliases: vec![alias.clone()],
            modified: Some(file.metadata().unwrap().modified().unwrap()),
            receipt: digest,
            protected: None,
        }];
        let roots = [root.path().to_owned()];
        let d = deletion(&roots, &t).unwrap().unwrap();
        assert!(d.apply(state.path(), &roots, &t, "yes").is_err());
        let key = d.key().unwrap();
        let journal = state.path().join(format!("{key}.json"));
        fs::write(
            &journal,
            serde_json::to_vec(&Journal {
                paths: d.placements.clone(),
                committed: false,
            })
            .unwrap(),
        )
        .unwrap();
        for (i, p) in d.placements.iter().enumerate() {
            rename(p, &staged(p, &key, i)).unwrap()
        }
        recover_batches(state.path(), &roots).unwrap();
        assert!(dir.is_dir() && alias.is_symlink() && !journal.exists());
        d.apply(state.path(), &roots, &t, &d.plan_hash).unwrap();
        assert!(!dir.exists() && !alias.is_symlink());
    }
}
