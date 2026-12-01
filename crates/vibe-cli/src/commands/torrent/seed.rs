//! Foreground seeder with an OS-held singleton lease and cooperative shutdown.
use super::{
    open_store,
    snapshot::{SeederRecord, process_identity},
    tr,
};
use crate::{cli::torrent::TorrentSeedArgs, output::Context};
use anyhow::{Result, ensure};
use serde_json::json;
use std::{
    net::{Ipv4Addr, SocketAddr},
    path::{Component, Path},
    time::{Duration, Instant},
};
use vibe_registry::spot::torrent::{
    config::TorrentStore,
    engine::{TorrentEngine, TorrentSessionOverrides},
};
use vibe_safefs::{Pinned, Project};

struct Engine(TorrentEngine);
impl Drop for Engine {
    fn drop(&mut self) {
        let _ = self.0.stop();
    }
}

struct Record<'a> {
    project: &'a Project,
    directory: &'a Pinned,
}
impl Drop for Record<'_> {
    fn drop(&mut self) {
        let _ = self.project.remove_file_in(self.directory, "seeder.json");
    }
}

struct ReadyTarget {
    project: Project,
    directory: Pinned,
    name: String,
}
impl ReadyTarget {
    fn prepare(path: &Path, settings: &Path) -> Result<Self> {
        let absolute = if path.is_absolute() {
            path.to_path_buf()
        } else {
            std::env::current_dir()?.join(path)
        };
        ensure!(
            !absolute
                .components()
                .any(|c| matches!(c, Component::ParentDir | Component::CurDir)),
            "ready file path must not contain dot components"
        );
        ensure!(
            !absolute.starts_with(settings) && !settings.starts_with(&absolute),
            "ready file must be outside the settings tree"
        );
        let parent = absolute
            .parent()
            .ok_or_else(|| anyhow::anyhow!("ready file needs a parent directory"))?;
        let name = absolute
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(|| anyhow::anyhow!("ready file needs a safe filename"))?
            .to_owned();
        vibe_safefs::ensure_safe_component(&name)?;
        let project = Project::open(parent)?;
        let directory = project.root_dir()?;
        // Preflight refusal covers existing files, directories, symlinks and devices;
        // publish_new_in repeats the no-replace condition atomically at publication.
        match std::fs::symlink_metadata(&absolute) {
            Ok(_) => anyhow::bail!("ready file already exists; choose a new path"),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
        Ok(Self {
            project,
            directory,
            name,
        })
    }
    fn publish(&self, bytes: &[u8]) -> Result<()> {
        self.project
            .publish_new_in(&self.directory, &self.name, bytes)
            .map_err(|e| anyhow::anyhow!("cannot publish ready file: {e}"))?;
        Ok(())
    }
}

pub(super) fn run(ctx: &Context, root: &Path, args: TorrentSeedArgs) -> Result<()> {
    if let Some(hash) = &args.infohash {
        vibe_registry::spot::torrent::config::validate_info_hash(hash)?;
    }
    let ready = args
        .ready_file
        .as_deref()
        .map(|p| ReadyTarget::prepare(p, root))
        .transpose()?;
    let token = ctx.progress().cancellation().clone();
    if token.is_cancelled() {
        return Ok(());
    }
    let store = open_store(root)?;
    let project = Project::open(store.root())?;
    let directory = project.root_dir()?;
    let _lease = project.try_lock("seeder.lock")?.ok_or_else(|| {
        anyhow::anyhow!(
            "{}",
            tr(
                "a torrent seeder is already running",
                "сидер торрентов уже работает"
            )
        )
    })?;
    // Never leave an old readiness record visible while this process initializes.
    project.remove_file_in(&directory, "seeder.json")?;
    let mut entries = store.list_entries()?;
    if let Some(hash) = &args.infohash {
        ensure!(
            entries.iter().any(|e| &e.info_hash == hash),
            "torrent catalog entry not found"
        );
        entries.retain(|e| &e.info_hash == hash);
    }
    entries.retain(|e| !e.paused);
    let settings = store.load_settings()?;
    let mut overrides = if args.loopback_only {
        TorrentSessionOverrides::loopback_only()
    } else {
        TorrentSessionOverrides::default()
    };
    overrides.disable_dht |= args.no_dht;
    if args.port.is_some() || args.loopback_only {
        overrides.listen_addr = Some(SocketAddr::from((
            if args.loopback_only {
                Ipv4Addr::LOCALHOST
            } else {
                Ipv4Addr::UNSPECIFIED
            },
            args.port.or(settings.listen_port).unwrap_or(0),
        )));
    }
    let engine = Engine(TorrentEngine::new(
        &settings,
        store.root(),
        Some(&overrides),
    )?);
    for entry in &entries {
        if token.is_cancelled() {
            return Ok(());
        }
        engine.0.start_seeding(&store, entry)?;
    }
    wait_live(ctx, &engine.0, &store)?;
    if token.is_cancelled() {
        return Ok(());
    }
    let pid = std::process::id();
    let listen_addr = engine.0.listen_addr().map(|addr| addr.to_string());
    let record = SeederRecord {
        pid,
        listen_addr: listen_addr.clone(),
        seeded_count: entries.len(),
        info_hashes: entries.iter().map(|e| e.info_hash.clone()).collect(),
        process_identity: process_identity(pid),
    };
    project
        .write_atomic_durable_in(&directory, "seeder.json", &serde_json::to_vec(&record)?)
        .map_err(|e| anyhow::anyhow!("cannot publish seeder status: {e}"))?;
    let _record = Record {
        project: &project,
        directory: &directory,
    };
    let report = json!({"pid": pid, "listen_addr": listen_addr, "seeded": entries.iter().map(|e| json!({
        "info_hash": e.info_hash, "name": e.name,
        "trackers": e.trackers.iter().map(|t| super::safe_tracker(t)).collect::<Vec<_>>()
    })).collect::<Vec<_>>()});
    if let Some(ready) = ready {
        ready.publish(&serde_json::to_vec(&report)?)?;
    }
    if !ctx.is_json() {
        super::tg_ui::done(
            ctx,
            tr("Torrent seeder ready", "Сидер торрентов готов"),
            &[
                ("PID", pid.to_string()),
                (
                    tr("Listen address", "Адрес прослушивания"),
                    listen_addr.unwrap_or_default(),
                ),
                (tr("Seeding", "Раздаётся"), entries.len().to_string()),
            ],
        );
    }
    while !token.is_cancelled() {
        std::thread::sleep(Duration::from_millis(100));
    }
    // Stop before removing status, and keep the lease through both operations.
    engine.0.stop()?;
    if ctx.is_json() {
        ctx.emit_json(&json!({"pid": pid, "stopped": true, "seeded_count": entries.len()}))?;
    }
    Ok(())
}

fn wait_live(ctx: &Context, engine: &TorrentEngine, store: &TorrentStore) -> Result<()> {
    let timeout = Duration::from_secs(store.load_settings()?.download_timeout_secs.max(1));
    let started = Instant::now();
    loop {
        if ctx.progress().cancellation().is_cancelled() {
            return Ok(());
        }
        let stats = engine.live_stats();
        ensure!(
            !stats.iter().any(|s| s.state == "error"),
            "torrent seed initialization failed"
        );
        if stats.iter().all(|s| s.state == "live") {
            return Ok(());
        }
        ensure!(
            started.elapsed() < timeout,
            "torrent seed initialization timed out"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ready_file_never_overwrites_or_enters_settings() {
        let temp = tempfile::tempdir().unwrap();
        let settings = temp.path().join("settings");
        std::fs::create_dir(&settings).unwrap();
        let existing = temp.path().join("owned.txt");
        std::fs::write(&existing, b"untouched").unwrap();
        assert!(ReadyTarget::prepare(&existing, &settings).is_err());
        assert!(ReadyTarget::prepare(&settings.join("catalog.json"), &settings).is_err());
        let target = ReadyTarget::prepare(&temp.path().join("ready.json"), &settings).unwrap();
        target.publish(b"ready").unwrap();
        assert!(target.publish(b"overwrite").is_err());
        assert_eq!(std::fs::read(existing).unwrap(), b"untouched");
    }
    #[cfg(unix)]
    #[test]
    fn ready_refuses_symlink_parent() {
        let temp = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(temp.path(), temp.path().join("alias")).unwrap();
        assert!(
            ReadyTarget::prepare(
                &temp.path().join("alias/ready"),
                &temp.path().join("settings")
            )
            .is_err()
        );
    }
}
