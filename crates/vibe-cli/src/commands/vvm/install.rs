//! The install pipeline orchestration (PROP-019 §2.7): lock, build, place
//! the distribution into a new instance by diff-copy (skipping when nothing
//! changed), record provenance, and flip `current`.
//!
//! The terminal apps (vibeterm, vibeframe) and the GUI launchers
//! (vibe-launcher) used to be packaged into the instance alongside the
//! `vibe` binary; they have moved to a separate products repo
//! (`vibevm-term`) and now publish themselves to `PATH` through their own
//! version-manager. The install pipeline here handles the essential `vibe`
//! `vibe-index`, `vibe-app-proxy`, `vwt`, and (where provided) `jsonslug` and `vibemux` binaries — terminal apps resolve separately through
//! `$VIBEVM_<APP>` → the active instance's packaged `<app>/` (back-compat)
//! → `PATH` lookup, with an in-place fallback for `vibe tree`.

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-019#build");

use std::fs;
use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use specmark::spec;
use vibe_core::progress::Progress;

use super::builder::{Builder, ResolvedVersion};
use super::model::{InstallRecord, Origin, Profile, VersionId};
use super::placer::{self, Manifest};
use super::store::{
    APP_PROXY_BINARY_NAME, BINARY_NAME, INDEX_BINARY_NAME, JSONSLUG_BINARY_NAME,
    VIBEMUX_BINARY_NAME, VWT_BINARY_NAME, VersionStore,
};
use crate::output;

mod freshness;
use freshness::SourceSnapshot;

/// A best-effort store lock so source installs and local imports do not race.
pub(crate) struct InstallLock {
    _file: fs::File,
}

impl Drop for InstallLock {
    fn drop(&mut self) {
        // Unix forks may briefly inherit the locked open-file description.
        // Closing our descriptor alone would leave that lock held in a child.
        let _ = self._file.unlock();
    }
}

impl InstallLock {
    /// Existing-store validation only: never create lock/state or recover activation.
    pub(crate) fn acquire_validation(store: &VersionStore) -> Result<InstallLock> {
        let path = store.data_dir().join(".install.lock");
        store.guard_mutation_path(&path)?;
        let (file, _) = super::store::open_regular_no_follow(&path)?;
        file.try_lock()
            .map_err(|_| anyhow::anyhow!("upgrade validation lock unavailable or busy"))?;
        let lock = InstallLock { _file: file };
        store.require_no_pending_activation()?;
        Ok(lock)
    }

    #[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-019#build")]
    pub(crate) fn acquire(store: &VersionStore) -> Result<InstallLock> {
        let dir = store.data_dir();
        store.guard_mutation_path(&dir)?;
        fs::create_dir_all(&dir).with_context(|| format!("creating `{}`", dir.display()))?;
        let path = dir.join(".install.lock");
        store.guard_mutation_path(&path)?;
        let file = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)
            .with_context(|| format!("opening mutation lock `{}`", path.display()))?;
        match file.try_lock() {
            Ok(()) => {
                let lock = InstallLock { _file: file };
                store.recover_activation_locked()?;
                Ok(lock)
            }
            Err(fs::TryLockError::WouldBlock) => bail!(
                "another mutating `vibe self` command is in progress \
                 (the OS lock releases automatically when that process exits)"
            ),
            Err(fs::TryLockError::Error(e)) => {
                Err(e).with_context(|| format!("locking `{}`", path.display()))
            }
        }
    }
}

/// Parameters for [`perform_install`].
pub(crate) struct InstallRequest<'a> {
    pub resolved: &'a ResolvedVersion,
    pub profile: Profile,
    pub force: bool,
    /// RFC3339 timestamp, stamped at the composition layer.
    pub now: &'a str,
    pub origin: Origin,
    pub source_path: Option<String>,
    pub build_environment: &'a [(String, Option<std::ffi::OsString>)],
}

pub(crate) struct InstallOutcome {
    pub record: InstallRecord,
    pub home: PathBuf,
    pub reused: bool,
}

/// Build and publish a resolved version into a fresh instance (PROP-019
/// §2.7, §2.15). If the build is byte-identical to the latest instance and
/// `--force` is absent, no new instance is made — `current` just points at
/// it (the dedup-skip).
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-019#build")]
pub(crate) fn perform_install(
    ctx: &output::Context,
    store: &VersionStore,
    source_root: &std::path::Path,
    req: &InstallRequest,
    builder: &dyn Builder,
    progress: &Progress,
) -> Result<InstallOutcome> {
    let id = &req.resolved.id;

    let freshness = progress.task("Checking source freshness");
    let before = SourceSnapshot::capture(source_root, &req.resolved.commit, req.build_environment);
    let toolchain = builder.probe_toolchain(source_root);
    let prev = latest_instance(store, id)?;
    if before.is_none() {
        freshness.detail("source input snapshot unavailable; freshness cannot be proven");
    } else if prev
        .as_ref()
        .is_some_and(|(_, manifest, _)| manifest.source_inputs_sha256.is_none())
    {
        freshness.detail("previous instance has no source fingerprint; establishing a baseline");
    } else {
        freshness
            .detail("comparing source fingerprint, provenance, toolchain and installed payload");
    }
    if !req.force
        && let (Some(snapshot), Some(toolchain), Some((home, manifest, record))) =
            (&before, &toolchain, &prev)
        && manifest.source_inputs_sha256.as_ref() == Some(&snapshot.0)
        && same_provenance(record, req, toolchain)
        && placer::installed_files_match(store, record)
        && companions_present(manifest, builder, source_root)?
    {
        freshness.finish();
        return Ok(InstallOutcome {
            record: record.clone(),
            home: home.clone(),
            reused: true,
        });
    }
    freshness.finish();

    ctx.step(&format!(
        "building {id} ({}) from {}",
        req.profile.as_str(),
        source_root.display()
    ));
    store.guard_mutation_tree(&store.build_dir())?;
    let out = builder.build(source_root, &store.build_dir(), req.profile)?;
    let mut dist = vec![
        (out.binary, format!("bin/{BINARY_NAME}")),
        (out.vwt_binary, format!("bin/{VWT_BINARY_NAME}")),
        (out.index_binary, format!("bin/{INDEX_BINARY_NAME}")),
        (out.app_proxy_binary, format!("bin/{APP_PROXY_BINARY_NAME}")),
    ];
    if let Some(binary) = out.jsonslug_binary {
        dist.push((binary, format!("bin/{JSONSLUG_BINARY_NAME}")));
    }
    if let Some(binary) = out.vibemux_binary {
        dist.push((binary, format!("bin/{VIBEMUX_BINARY_NAME}")));
    }
    let placement = progress.task("Placing essential binaries");
    placement.set_progress(0, Some(dist.len() as u64), "files");
    let mut manifest = match placer::manifest_for(&dist) {
        Ok(manifest) => manifest,
        Err(error) => {
            placement.fail("distribution inspection failed");
            return Err(error.into());
        }
    };

    if let Some(before) = before
        && SourceSnapshot::capture(source_root, &req.resolved.commit, req.build_environment)
            .as_ref()
            == Some(&before)
        && toolchain.as_ref() == Some(&out.toolchain)
    {
        manifest.source_inputs_sha256 = Some(before.0);
    }
    if manifest.source_inputs_sha256.is_none() {
        placement.detail("source fingerprint was not sealed: inputs changed or were unprovable");
    }
    if let Some((prev_dir, prev_man, prev_rec)) = &prev
        && !req.force
        && manifest.source_inputs_sha256 == prev_man.source_inputs_sha256
        && placer::matches_on_disk(store, &manifest, prev_man, prev_dir)
        && same_provenance(prev_rec, req, &out.toolchain)
    {
        ctx.hint(&format!(
            "{id}#{} already up to date — reused",
            prev_rec.instance,
        ));
        placement.skip("installed files are unchanged");
        Ok(InstallOutcome {
            record: prev_rec.clone(),
            home: prev_dir.clone(),
            reused: true,
        })
    } else {
        let instance = store.alloc_instance()?;
        let prev_ref = prev.as_ref().map(|(dir, man, _)| (dir.as_path(), man));
        if let Err(error) = placer::place(store, id, instance, &dist, &manifest, prev_ref) {
            placement.fail("placement failed");
            return Err(error.into());
        }
        placement.set_progress(dist.len() as u64, Some(dist.len() as u64), "files");

        let record = InstallRecord {
            kind: id.kind,
            id: id.id.clone(),
            instance,
            commit: req.resolved.commit.clone(),
            toolchain: out.toolchain,
            profile: req.profile,
            installed_at: req.now.to_string(),
            origin: req.origin,
            source_path: req.source_path.clone(),
            payload_sha256: None,
            distribution_manifest_sha256: None,
        };
        if let Err(error) = store.record_install(record.clone()) {
            placement.fail("recording the installed version failed");
            return Err(error.into());
        }

        let inst_dir = store.instance_dir(id, instance);
        // The trailer names the instance once activation has run; the row
        // here is the directory the build placed.
        ctx.created(&inst_dir.display().to_string());
        placement.finish();
        Ok(InstallOutcome {
            record,
            home: inst_dir,
            reused: false,
        })
    }
}

fn same_provenance(record: &InstallRecord, req: &InstallRequest<'_>, toolchain: &str) -> bool {
    record.commit == req.resolved.commit
        && record.toolchain == toolchain
        && record.profile == req.profile
        && record.origin == req.origin
        && record.source_path == req.source_path
}

/// The newest existing instance of `id` plus its manifest, for diff-copy.
fn latest_instance(
    store: &VersionStore,
    id: &VersionId,
) -> Result<Option<(PathBuf, Manifest, InstallRecord)>> {
    let mut insts = store.instances_of(id)?;
    insts.sort_by_key(|r| r.instance);
    let Some(rec) = insts.pop() else {
        return Ok(None);
    };
    let dir = store.instance_dir(id, rec.instance);
    let manifest = placer::read_manifest(&dir).unwrap_or_default();
    Ok(Some((dir, manifest, rec)))
}

// A sealed receipt may predate support for a workspace companion.
fn companions_present(
    manifest: &Manifest,
    builder: &dyn Builder,
    root: &std::path::Path,
) -> Result<bool> {
    let has = |name: &str| manifest.content_hash_for(&format!("bin/{name}")).is_some();
    let slug = has(JSONSLUG_BINARY_NAME);
    let mux = has(VIBEMUX_BINARY_NAME);
    if slug && mux {
        return Ok(true);
    }
    let required = builder.companions(root)?;
    Ok((slug || !required.jsonslug) && (mux || !required.vibemux))
}

#[cfg(test)]
mod tests;
