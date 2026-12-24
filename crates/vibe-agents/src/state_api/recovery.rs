#![deny(unsafe_code)]
use super::{digest, now, private, store::*, sync_dir};
use rusqlite::{Connection, OpenFlags};
use serde::Serialize;
use std::{
    collections::BTreeMap,
    fs::{self, File},
    path::{Path, PathBuf},
};
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Backup {
    pub path: PathBuf,
    pub timestamp: u64,
    pub bytes: u64,
    pub hash: String,
}
#[derive(Debug, PartialEq, Serialize)]
pub struct RecoveryPlan {
    pub profile_id: String,
    pub database_file: PathBuf,
    pub backups: Vec<Backup>,
    pub damaged: Vec<String>,
    pub repairable_sections: BTreeMap<String, Option<u64>>,
    pub revision: u64,
    pub command: String,
    live_hash: String,
}
#[derive(Debug)]
pub struct RecoveryOutcome {
    pub snapshot: Snapshot,
    pub quarantine: Option<PathBuf>,
}
pub enum Action {
    Repair,
    Rollback(u64),
    ReadOnly,
}
fn copy(src: &Path, dst: &Path) -> Result<()> {
    let mut f = create(dst)?;
    f.set_len(0)?;
    std::io::copy(&mut File::open(src)?, &mut f)?;
    f.sync_all()?;
    Ok(())
}
fn valid(path: &Path, id: &str) -> Result<Snapshot> {
    for suffix in ["db-wal", "db-shm", "db-journal"] {
        if regular(&path.with_extension(suffix))? {
            return Err(Error::Denied("backup sidecar"));
        }
    }
    let (s, v) = inspect(path, id)?;
    let c = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    if v != 3
        || s.revision == 0
        || !s.damaged.is_empty()
        || c.query_row("pragma journal_mode", [], |r| r.get::<_, String>(0))? != "delete"
    {
        return Err(Error::Denied("invalid backup"));
    }
    Ok(s)
}
fn retained(dir: &Path, id: &str) -> Result<Vec<Backup>> {
    let mut all = vec![];
    for e in fs::read_dir(dir)? {
        let path = e?.path();
        let Some(timestamp) = path.file_name().and_then(|n| {
            n.to_str()?
                .strip_prefix("backup-")?
                .strip_suffix(".db")?
                .parse()
                .ok()
        }) else {
            continue;
        };
        if valid(&path, id).is_ok() {
            all.push(Backup {
                timestamp,
                bytes: path.metadata()?.len(),
                hash: digest(fs::read(&path)?),
                path,
            })
        }
    }
    all.sort_by_key(|b| std::cmp::Reverse(b.timestamp));
    Ok(all)
}
impl Profile {
    fn backup(&self, path: &Path) -> Result<()> {
        let stage = tempfile::NamedTempFile::new_in(&self.dir)?;
        self.db.execute(
            "VACUUM INTO ?",
            [stage.path().to_str().ok_or(Error::Denied("invalid path"))?],
        )?;
        Connection::open(stage.path())?.execute_batch("PRAGMA journal_mode=DELETE;")?;
        valid(stage.path(), &self.id)?;
        stage.as_file().sync_all()?;
        stage.persist_noclobber(path).map_err(|e| e.error)?;
        sync_dir(&self.dir)?;
        Ok(())
    }
    pub fn pre_migration(&self) -> Result<()> {
        let p = self.dir.join("agents-state.db.pre-migration.db");
        if !regular(&p)? {
            self.backup(&p)?
        }
        valid(&p, &self.id)?;
        Ok(())
    }
    pub fn rotate(&self, time: u64) -> Result<u64> {
        let all = retained(&self.dir, &self.id)?;
        if let Some(b) = all.first() {
            let due = b.timestamp.saturating_add(3600000);
            if time < due {
                return Ok(due);
            }
        }
        self.backup(&self.dir.join(format!("backup-{time}.db")))?;
        for old in all.iter().skip(4) {
            fs::remove_file(&old.path)?
        }
        Ok(time.saturating_add(3600000))
    }
}
impl RecoveryPlan {
    pub(super) fn scan(dir: &Path, id: &str) -> Result<Self> {
        let path = dir.join("agents-state.db");
        let backups = retained(dir, id)?;
        let mut selected = BTreeMap::new();
        let mut revision = 0;
        let mut damaged = vec![];
        if let Ok((s, 3)) = inspect(&path, id) {
            revision = s.revision;
            damaged = s.damaged;
            if revision > 0
                && !s.sections.contains_key("pendingProjectTransfer")
                && !damaged.iter().any(|k| k == "pendingProjectTransfer")
            {
                for k in &damaged {
                    let mut source = None;
                    for b in &backups {
                        if valid(&b.path, id)?.sections.contains_key(k) {
                            source = Some(b.timestamp);
                            break;
                        }
                    }
                    selected.insert(k.clone(), source);
                }
            }
        }
        let flag = if !selected.is_empty() {
            "--repair".into()
        } else if let Some(b) = backups.first() {
            format!("--backup {}", b.hash)
        } else {
            "--read-only".into()
        };
        let live_hash = if regular(&path)? {
            digest(fs::read(&path)?)
        } else {
            String::new()
        };
        Ok(Self {
            profile_id: id.into(),
            database_file: path,
            backups,
            damaged,
            revision,
            repairable_sections: selected,
            command: format!(
                "vibe agents recover {flag}{}",
                if id == "local" {
                    String::new()
                } else {
                    format!(" --profile-id {id}")
                }
            ),
            live_hash,
        })
    }
    pub fn confirmed(&self, action: Action) -> Result<RecoveryOutcome> {
        let id = &self.profile_id;
        let dir = self
            .database_file
            .parent()
            .ok_or(Error::Denied("invalid path"))?;
        let (_guard, _) = lease(dir, id)?;
        if &Self::scan(dir, id)? != self {
            return Err(Error::Denied("recovery plan changed"));
        }
        let backup = |t| {
            self.backups
                .iter()
                .find(|b| b.timestamp == t)
                .ok_or(Error::Denied("unknown backup"))
        };
        let mut changes = Changes::new();
        let stage = match action {
            Action::ReadOnly => {
                return Ok(RecoveryOutcome {
                    snapshot: Profile::read_only(dir, id)?,
                    quarantine: None,
                });
            }
            Action::Rollback(t) => {
                let b = backup(t)?;
                valid(&b.path, id)?;
                let tmp = tempfile::NamedTempFile::new_in(dir)?;
                copy(&b.path, tmp.path())?;
                if digest(fs::read(tmp.path())?) != b.hash {
                    return Err(Error::Denied("backup changed"));
                }
                Some(tmp)
            }
            Action::Repair => {
                if self.repairable_sections.is_empty() {
                    return Err(Error::Denied("not confined"));
                }
                for (k, t) in &self.repairable_sections {
                    changes.insert(
                        k.clone(),
                        match t {
                            None => None,
                            Some(t) => Some(
                                valid(&backup(*t)?.path, id)?
                                    .sections
                                    .remove(k)
                                    .ok_or(Error::Denied("section missing"))?,
                            ),
                        },
                    );
                }
                None
            }
        };
        let time = now();
        let quarantine = tempfile::Builder::new()
            .prefix(&format!("profile-state-corrupt-{time}-"))
            .tempdir_in(dir)?
            .keep();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&quarantine, fs::Permissions::from_mode(0o700))?;
        }
        private(&quarantine)?;
        let mut files = vec![];
        for name in [
            "agents-state.db",
            "agents-state.db-wal",
            "agents-state.db-shm",
            "agents-state.db-journal",
            "agents-state.authority",
        ] {
            let src = dir.join(name);
            if regular(&src)? {
                copy(&src, &quarantine.join(name))?;
                files.push(name)
            }
        }
        let mut manifest = create(&quarantine.join("backup-index.json"))?;
        serde_json::to_writer(
            &mut manifest,
            &serde_json::json!({"schemaVersion":1,"profileId":id,"capturedAt":time,"reason":"confirmed recovery","sourceFiles":files,"backup_entries":self.backups}),
        )?;
        manifest.sync_all()?;
        sync_dir(&quarantine)?;
        sync_dir(dir)?;
        if let Some(tmp) = stage {
            create(&dir.join("agents-state.authority"))?.sync_all()?;
            sync_dir(dir)?;
            for name in files {
                if name != "agents-state.authority" {
                    fs::remove_file(dir.join(name))?;
                }
            }
            sync_dir(dir)?;
            tmp.persist_noclobber(&self.database_file)
                .map_err(|e| e.error)?;
            sync_dir(dir)?;
        } else {
            let mut db = Connection::open_with_flags(
                &self.database_file,
                OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NOFOLLOW,
            )?;
            write(&mut db, dir, self.revision, changes, true)?;
        }
        let snapshot = Profile::read_only(dir, id)?;
        if !snapshot.damaged.is_empty() {
            return Err(Error::Denied("repair failed"));
        }
        Ok(RecoveryOutcome {
            snapshot,
            quarantine: Some(quarantine),
        })
    }
}
#[test]
fn confined_repair() -> Result<()> {
    let d = tempfile::tempdir()?;
    let dir = d.path().join("profile");
    let open = || Profile::open(&dir, "u");
    let mut p = open()?;
    assert!(open().is_err());
    p.commit(0, Changes::from([("ui".into(), Some("1".into()))]))?;
    p.rotate(1)?;
    p.commit(1, Changes::from([("catalog".into(), Some("2".into()))]))?;
    assert!(matches!(
        p.commit(1, Changes::new()),
        Err(Error::Conflict { .. })
    ));
    p.db.execute("update documents set payload='0' where domain='ui'", [])?;
    drop(p);
    let Err(Error::Recovery(plan)) = open() else {
        panic!("must stop")
    };
    assert!(plan.confirmed(Action::ReadOnly)?.quarantine.is_none());
    let outcome = plan.confirmed(Action::Repair)?;
    assert!(
        outcome
            .quarantine
            .unwrap()
            .join("backup-index.json")
            .is_file()
    );
    let s = outcome.snapshot;
    assert_eq!(s.revision, 3);
    assert_eq!(s.sections["ui"], "1");
    assert_eq!(s.sections["catalog"], "2");
    assert!(plan.confirmed(Action::Repair).is_err());
    Ok(())
}
