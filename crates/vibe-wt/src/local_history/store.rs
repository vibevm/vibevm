#![deny(unsafe_code)]
use super::*;
use blobs::{Batch, digest};

const SELECT: &str = "SELECT id,created,updated,wt,path,old_path,op,reason,label,e.hash,deleted,added,removed,coalesce(size,0),coalesce(binary,0),secret_renamed FROM entries e LEFT JOIN blobs b ON b.hash=e.hash";
fn entry(r: &rusqlite::Row<'_>) -> rusqlite::Result<HistoryEntry> {
    let sha256: Option<String> = r.get(9)?;
    Ok(HistoryEntry {
        id: r.get(0)?,
        created_at_ms: number(r, 1)?,
        updated_at_ms: number(r, 2)?,
        worktree_key: r.get(3)?,
        rel_path: r.get::<_, String>(4)?.into(),
        old_rel_path: r.get::<_, Option<String>>(5)?.map(Into::into),
        op_id: r.get(6)?,
        reason: serde_json::from_str(&r.get::<_, String>(7)?)
            .map_err(|_| rusqlite::Error::InvalidQuery)?,
        label: r.get(8)?,
        is_marker_only: sha256.is_none(),
        sha256,
        is_deleted: r.get(10)?,
        lines_added: number(r, 11)?,
        lines_removed: number(r, 12)?,
        byte_len: number(r, 13)?,
        is_binary: r.get(14)?,
    })
}
fn encode(reason: HistoryReason) -> WtResult<String> {
    serde_json::to_string(&reason).map_err(invalid)
}
fn latest(db: &Connection, key: &str, path: &str) -> WtResult<Option<HistoryEntry>> {
    db.query_row(
        &format!("{SELECT} WHERE wt=? AND path=? AND e.hash IS NOT NULL ORDER BY id DESC LIMIT 1"),
        [key, path],
        entry,
    )
    .optional()
    .wt()
}
pub(super) fn path_text(path: &Path) -> WtResult<String> {
    if !crate::secret_filter::is_safe_relative_path(path) {
        return Err(invalid("expected safe relative path"));
    }
    let mut key = String::with_capacity(path.as_os_str().len());
    for component in path.components() {
        let std::path::Component::Normal(part) = component else {
            return Err(invalid("expected normal component"));
        };
        let part = part.to_str().ok_or_else(|| invalid("invalid path"))?;
        // A nested drive prefix would redirect a component-wise join on Windows.
        if !crate::secret_filter::is_safe_relative_path(Path::new(part)) {
            return Err(invalid("invalid path component"));
        }
        if !key.is_empty() {
            key.push('/');
        }
        key.push_str(part);
    }
    Ok(key)
}
impl LocalHistoryStore {
    pub fn record_bytes(&self, req: RecordRequest<'_>) -> WtResult<CaptureOutcome> {
        if is_secret_path(req.rel_path) {
            return Ok(CaptureOutcome::ExcludedSecret);
        }
        if !self.prefs.enabled {
            return Ok(CaptureOutcome::Disabled);
        }
        if !req.is_delete && is_binary_head(req.bytes) {
            return Ok(CaptureOutcome::ExcludedBinary);
        }
        if req.bytes.len() as u64
            > if req.is_delete {
                self.prefs.max_delete_binary_bytes
            } else {
                self.prefs.max_save_bytes
            }
        {
            return Ok(CaptureOutcome::ExcludedTooLarge);
        }
        let (_guard, mut db) = self.db()?;
        let tx = db.transaction().wt()?;
        let mut batch = Batch::default();
        let result = self.insert(&tx, &mut batch, req)?;
        batch.finish(&self.blobs())?;
        tx.commit().wt()?;
        Ok(result)
    }
    pub(super) fn insert(
        &self,
        db: &Connection,
        batch: &mut Batch,
        req: RecordRequest<'_>,
    ) -> WtResult<CaptureOutcome> {
        let path = path_text(req.rel_path)?;
        let hash = digest(req.bytes);
        // A stale index row must never authorize deletion of the only good copy.
        if db
            .query_row("SELECT 1 FROM blobs WHERE hash=?", [&hash], |_| Ok(()))
            .optional()
            .wt()?
            .is_some()
        {
            self.read(db, &hash)?;
        } else {
            batch.write(db, &self.blobs(), &hash, req.bytes)?;
        }
        let time = now();
        let mut stats = (0, 0);
        if let Some(prev) = latest(db, req.worktree_key, &path)? {
            let old = prev
                .sha256
                .as_deref()
                .ok_or_else(|| invalid("missing revision"))?;
            if old == hash
                && !prev.is_deleted
                && !req.is_delete
                && req.label.is_none()
                && prev.label.is_none()
                && req.reason == prev.reason
                && req.op_id == prev.op_id.as_deref()
                && matches!(
                    req.reason,
                    HistoryReason::Save
                        | HistoryReason::BeforeSave
                        | HistoryReason::Open
                        | HistoryReason::BeforeOpen
                        | HistoryReason::ExternalChange
                )
            {
                db.execute(
                    "UPDATE entries SET updated=? WHERE id=?",
                    params![time, prev.id],
                )
                .wt()?;
                return Ok(CaptureOutcome::Coalesced(prev.id));
            }
            if old != hash && !prev.is_binary && !is_binary_head(req.bytes) {
                stats = diff::stats(&self.read(db, old)?, req.bytes)
            }
        }

        db.execute("INSERT INTO entries(created,updated,wt,path,op,reason,label,hash,deleted,added,removed) VALUES(?1,?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",params![time,req.worktree_key,path,req.op_id,encode(req.reason)?,req.label,hash,req.is_delete,stats.0 as i64,stats.1 as i64]).wt()?;
        Ok(CaptureOutcome::Saved(db.last_insert_rowid()))
    }
    pub fn record_marker(
        &self,
        key: &str,
        op_id: Option<&str>,
        reason: HistoryReason,
        label: Option<&str>,
    ) -> WtResult<i64> {
        let (_guard, db) = self.db()?;
        db.execute("INSERT INTO entries(created,updated,wt,path,op,reason,label) VALUES(?1,?1,?2,'',?3,?4,?5)",params![now(),key,op_id,encode(reason)?,label]).wt()?;
        Ok(db.last_insert_rowid())
    }
    pub fn add_label(
        &self,
        key: &str,
        name: &str,
        rel: Option<&Path>,
        op: Option<&str>,
    ) -> WtResult<i64> {
        let Some(path) = rel else {
            return self.record_marker(key, op, HistoryReason::Label, Some(name));
        };
        let (_guard, db) = self.db()?;
        let path = path_text(path)?;
        let prev = latest(&db, key, &path)?.ok_or_else(|| invalid("no revision to label"))?;
        db.execute("INSERT INTO entries(created,updated,wt,path,op,reason,label,hash,deleted) VALUES(?1,?1,?2,?3,?4,?5,?6,?7,?8)",params![now(),key,path,op,encode(HistoryReason::Label)?,name,prev.sha256,prev.is_deleted]).wt()?;
        Ok(db.last_insert_rowid())
    }
    pub fn remove_label(&self, name: &str) -> WtResult<usize> {
        let (_guard, db) = self.db()?;
        db.execute("UPDATE entries SET label=NULL WHERE label=?", [name])
            .wt()
    }
    pub fn record_rename(
        &self,
        key: &str,
        old: &Path,
        new: &Path,
        op: &str,
    ) -> WtResult<RenameOutcome> {
        self.record_move(key, old, key, new, op)
    }
    pub fn record_move(
        &self,
        key: &str,
        old: &Path,
        new_key: &str,
        new: &Path,
        op: &str,
    ) -> WtResult<RenameOutcome> {
        let old = path_text(old)?;
        let (_guard, mut db) = self.db()?;
        let tx = db.transaction().wt()?;
        let Some(prev) = latest(&tx, key, &old)? else {
            return Ok(RenameOutcome::NoHistory);
        };
        if is_secret_path(new) {
            let n = tx
                .execute(
                    "UPDATE entries SET secret_renamed=1 WHERE wt=? AND path=?",
                    [key, &old],
                )
                .wt()?;
            tx.commit().wt()?;
            return Ok(RenameOutcome::SecretRenamed(n));
        }
        let new = path_text(new)?;
        let n = tx
            .execute(
                "UPDATE entries SET wt=?,path=? WHERE wt=? AND path=?",
                [new_key, &new, key, &old],
            )
            .wt()?;
        tx.execute("INSERT INTO entries(created,updated,wt,path,old_path,op,reason,hash) VALUES(?1,?1,?2,?3,?4,?5,?6,?7)",params![now(),new_key,new,old,op,encode(HistoryReason::Rename)?,prev.sha256]).wt()?;
        tx.commit().wt()?;
        Ok(RenameOutcome::Renamed(n))
    }
    pub fn rebind_worktree_lineage(&self, old: &str, new: &str) -> WtResult<usize> {
        let (_guard, db) = self.db()?;
        db.execute("UPDATE entries SET wt=? WHERE wt=?", [new, old])
            .wt()
    }
    // A single statement is atomic and needs no temporary worktree identity.
    pub(super) fn swap_worktree_lineage(&self, a: &str, b: &str) -> WtResult<usize> {
        let (_guard, db) = self.db()?;
        db.execute(
            "UPDATE entries SET wt=CASE wt WHEN ?1 THEN ?2 ELSE ?1 END WHERE wt IN (?1,?2)",
            [a, b],
        )
        .wt()
    }
    pub fn list_file(&self, key: &str, rel: &Path) -> WtResult<FileHistoryView> {
        let (_guard, db) = self.db()?;
        Self::view(&db, key, rel)
    }
    fn view(db: &Connection, key: &str, rel: &Path) -> WtResult<FileHistoryView> {
        let mut stmt = db
            .prepare(&format!("{SELECT} WHERE wt=? AND path=? ORDER BY id DESC"))
            .wt()?;
        let mut rows = stmt.query([key, &path_text(rel)?]).wt()?;
        let mut entries = vec![];
        let mut secret_warning = None;
        while let Some(row) = rows.next().wt()? {
            if row.get::<_, bool>(15).wt()? {
                secret_warning = Some(
                    "Renamed to a secret path; purge_path removes prior non-secret history.".into(),
                )
            }
            entries.push(entry(row).wt()?)
        }
        Ok(FileHistoryView {
            entries,
            secret_warning,
        })
    }
    /// Bare numbers prefer 1-based positions. Use id:N to resolve collisions.
    pub fn show_revision(
        &self,
        key: &str,
        rel: &Path,
        spec: impl ToString,
    ) -> WtResult<(HistoryEntry, Vec<u8>)> {
        let (_guard, db) = self.db()?;
        let view = Self::view(&db, key, rel)?;
        let s = spec.to_string();
        let id = s.strip_prefix("id:");
        let n = id.unwrap_or(&s).parse::<usize>().map_err(invalid)?;
        let item = n
            .checked_sub(1)
            .filter(|_| id.is_none())
            .and_then(|i| view.entries.get(i))
            .or_else(|| view.entries.iter().find(|e| e.id as usize == n))
            .ok_or_else(|| invalid("no such revision"))?;
        let raw = self.read(
            &db,
            item.sha256
                .as_deref()
                .ok_or_else(|| invalid("marker has no contents"))?,
        )?;
        Ok((item.clone(), raw))
    }
    pub fn list_deleted(&self, key: &str, prefix: Option<&Path>) -> WtResult<Vec<DeletedEntry>> {
        let (_guard, db) = self.db()?;
        let mut stmt = db
            .prepare(&format!(
                "{SELECT} WHERE wt=? AND deleted=1 ORDER BY id DESC"
            ))
            .wt()?;
        let mut out = vec![];
        for row in stmt.query_map([key], entry).wt()? {
            let e = row.wt()?;
            // Path compares whole components, including either Windows separator.
            if prefix.is_none_or(|p| e.rel_path.starts_with(p)) {
                out.push(e)
            }
        }
        Ok(out)
    }
    pub fn timeline(&self, scope: WorktreeScope) -> WtResult<Vec<HistoryEntry>> {
        let (_guard, db) = self.db()?;
        let key = match scope {
            WorktreeScope::All => None,
            WorktreeScope::One(k) => Some(k),
        };
        db.prepare(&format!(
            "{SELECT} WHERE ?1 IS NULL OR wt=?1 ORDER BY id DESC"
        ))
        .wt()?
        .query_map([key], entry)
        .wt()?
        .collect::<rusqlite::Result<_>>()
        .wt()
    }
}

/// Shared store lock pins the checkpoint and referenced packs. An immutable
/// connection never creates SQLite sidecars; refuse uncheckpointed history
/// rather than silently ignoring a WAL left behind after a crash.
pub struct HistoryReader {
    store: LocalHistoryStore,
    db: Connection,
    _guard: File,
}
impl HistoryReader {
    pub fn open(root: &Path) -> WtResult<Self> {
        use rusqlite::OpenFlags as Flags;
        for dir in [root.to_owned(), root.join("blobs")] {
            if !fs::symlink_metadata(&dir)
                .map_err(|e| WtError::io(&dir, e))?
                .is_dir()
            {
                return Err(invalid("expected history directory"));
            }
        }
        let lock = root.join("store.lock");
        let guard = schema::regular(&lock, OpenOptions::new().read(true))?;
        guard.lock_shared().map_err(|e| WtError::io(&lock, e))?;
        let wal = root.join("index.db-wal");
        match fs::symlink_metadata(&wal) {
            Ok(m) if m.is_file() && m.len() == 0 => (),
            Err(e) if e.kind() == io::ErrorKind::NotFound => (),
            _ => return Err(invalid("history needs checkpoint")),
        }
        let path = root.join("index.db");
        schema::regular(&path, OpenOptions::new().read(true))?;
        let mut uri = url::Url::from_file_path(&path)
            .map_err(|_| invalid("expected absolute history path"))?;
        uri.set_query(Some("immutable=1"));
        let db = Connection::open_with_flags(
            uri.as_str(),
            Flags::SQLITE_OPEN_READ_ONLY | Flags::SQLITE_OPEN_URI | Flags::SQLITE_OPEN_NOFOLLOW,
        )
        .wt()?;
        db.execute_batch(
            "PRAGMA trusted_schema=OFF; PRAGMA temp_store=MEMORY; PRAGMA query_only=ON;",
        )
        .wt()?;
        Ok(Self {
            db,
            _guard: guard,
            store: LocalHistoryStore {
                root: root.to_owned(),
                prefs: HistoryPrefs::default(),
                warnings: vec![],
            },
        })
    }
    pub fn list_file(&self, key: &str, rel: &Path) -> WtResult<FileHistoryView> {
        LocalHistoryStore::view(&self.db, key, rel)
    }
    pub fn show_revision(
        &self,
        key: &str,
        rel: &Path,
        id: i64,
        limit: u64,
    ) -> WtResult<(HistoryEntry, Vec<u8>)> {
        let item = self
            .list_file(key, rel)?
            .entries
            .into_iter()
            .find(|e| e.id == id)
            .ok_or_else(|| invalid("no such revision"))?;
        if item.byte_len > limit {
            return Err(invalid("history revision exceeds size limit"));
        }
        let raw = self.store.read(
            &self.db,
            item.sha256
                .as_deref()
                .ok_or_else(|| invalid("marker has no contents"))?,
        )?;
        Ok((item, raw))
    }
}
