use super::*;
use std::collections::HashMap;

fn totals(db: &Connection) -> WtResult<(u64, u64)> {
    db.query_row("SELECT coalesce(sum(size),0),coalesce(sum(size*binary),0) FROM blobs WHERE EXISTS(SELECT 1 FROM entries WHERE entries.hash=blobs.hash)",[],|r|Ok((number(r,0)?,number(r,1)?))).wt()
}
impl LocalHistoryStore {
    fn binary_limit(&self) -> u64 {
        (self.prefs.max_bytes as u128 * self.prefs.binary_quota_percent as u128 / 100) as u64
    }
    pub fn status(&self) -> WtResult<HistoryStatus> {
        let (_guard, db) = self.db()?;
        let (total_bytes, binary_bytes) = totals(&db)?;
        let (entry_count, labeled_count) = db
            .query_row("SELECT count(*),count(label) FROM entries", [], |r| {
                Ok((number(r, 0)? as usize, number(r, 1)? as usize))
            })
            .wt()?;
        Ok(HistoryStatus {
            store_path: self.root.clone(),
            total_bytes,
            binary_bytes,
            entry_count,
            labeled_count,
            retention_days: self.prefs.retention_days,
            max_bytes: self.prefs.max_bytes,
            binary_quota_bytes: self.binary_limit(),
            exclusions: format!(
                "Secrets, binary saves, saves over {} bytes, deletions over {} bytes{}",
                self.prefs.max_save_bytes,
                self.prefs.max_delete_binary_bytes,
                if self.prefs.include_gitignored {
                    ""
                } else {
                    ", ignored files"
                }
            ),
            warnings: self.warnings.clone(),
        })
    }
    pub fn purge_path(&self, key: &str, path: &Path) -> WtResult<PurgeReport> {
        let (_guard, mut db) = self.db()?;
        let tx = db.transaction().wt()?;
        let removed = tx
            .execute(
                "DELETE FROM entries WHERE wt=? AND path=?",
                [key, &store::path_text(path)?],
            )
            .wt()?;
        self.remove_unreferenced_blobs(tx, removed, true)
    }
    pub fn run_gc(&self, now_ms: u64) -> WtResult<GcReport> {
        let (_guard, mut db) = self.db()?;
        let tx = db.transaction().wt()?;
        let cutoff = now_ms
            .saturating_sub(u64::from(self.prefs.retention_days) * 86_400_000)
            .min(i64::MAX as u64) as i64;
        let mut removed = tx
            .execute(
                "DELETE FROM entries WHERE label IS NULL AND updated<?",
                [cutoff],
            )
            .wt()?;
        let (mut total, mut binary) = totals(&tx)?;
        // A shared blob only stops counting when its last reference is removed.
        let mut refs: HashMap<String, u64> = tx
            .prepare("SELECT hash,count(*) FROM entries WHERE hash IS NOT NULL GROUP BY hash")
            .wt()?
            .query_map([], |r| Ok((r.get(0)?, number(r, 1)?)))
            .wt()?
            .collect::<rusqlite::Result<_>>()
            .wt()?;
        let candidates=tx.prepare("SELECT id,hash,size,binary FROM entries JOIN blobs USING(hash) WHERE label IS NULL ORDER BY binary DESC,updated,id").wt()?.query_map([],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,String>(1)?,number(r,2)?,r.get::<_,bool>(3)?))).wt()?.collect::<rusqlite::Result<Vec<_>>>().wt()?;
        for (id, hash, size, is_binary) in candidates {
            if total <= self.prefs.max_bytes && (!is_binary || binary <= self.binary_limit()) {
                break;
            }
            removed += tx.execute("DELETE FROM entries WHERE id=?", [id]).wt()?;
            let count = refs
                .get_mut(&hash)
                .ok_or_else(|| invalid("missing blob reference"))?;
            *count -= 1;
            if *count == 0 {
                total -= size;
                if is_binary {
                    binary -= size
                }
            }
        }
        self.remove_unreferenced_blobs(tx, removed, false)
    }
    fn remove_unreferenced_blobs(
        &self,
        tx: rusqlite::Transaction<'_>,
        removed_entries: usize,
        force: bool,
    ) -> WtResult<GcReport> {
        let mut report = GcReport {
            removed_entries,
            ..Default::default()
        };
        let dir = self.blobs();
        let mut unlink = vec![];
        let dead=tx.prepare("SELECT hash,pack,size FROM blobs WHERE NOT EXISTS(SELECT 1 FROM entries WHERE entries.hash=blobs.hash)").wt()?.query_map([],|r|Ok((r.get::<_,String>(0)?,r.get::<_,Option<String>>(1)?,number(r,2)?))).wt()?.collect::<rusqlite::Result<Vec<_>>>().wt()?;
        for (hash, pack, size) in dead {
            if pack.is_none() {
                unlink.push(blobs::loose(&dir, &hash)?)
            }
            report.reclaimed_bytes += size;
            report.removed_blobs += tx.execute("DELETE FROM blobs WHERE hash=?", [hash]).wt()?;
        }
        // Use physical length so a previous sweep's dead frames still count.
        // Only visit packs that predate this compaction.
        let mut replacement = blobs::Batch::default();
        let packs = fs::read_dir(&dir)
            .and_then(|it| it.collect::<io::Result<Vec<_>>>())
            .map_err(|e| WtError::io(&dir, e))?;
        for file in packs {
            let name = file.file_name();
            let Some(name) = name.to_str() else { continue };
            let Ok(path) = blobs::pack_path(&dir, name) else {
                continue;
            };
            let size = fs::symlink_metadata(&path)
                .map_err(|e| WtError::io(&path, e))?
                .len();
            let live = tx
                .query_row(
                    "SELECT coalesce(sum(span),0) FROM blobs WHERE pack=?",
                    [name],
                    |r| number(r, 0),
                )
                .wt()?;
            if live > 0 && (live == size || (!force && live * 5 >= size * 3)) {
                continue;
            }
            let hashes = tx
                .prepare("SELECT hash FROM blobs WHERE pack=? ORDER BY pos")
                .wt()?
                .query_map([name], |r| r.get::<_, String>(0))
                .wt()?
                .collect::<rusqlite::Result<Vec<_>>>()
                .wt()?;
            for hash in hashes {
                let bytes = self.read(&tx, &hash)?;
                replacement.write(&tx, &dir, &hash, &bytes)?;
            }
            unlink.push(path);
            report.compacted_packs += 1;
        }
        replacement.finish(&dir)?;
        tx.commit().wt()?;
        for p in unlink {
            if let Err(e) = fs::remove_file(&p)
                && e.kind() != io::ErrorKind::NotFound
            {
                return Err(WtError::io(&p, e));
            }
        }
        Ok(report)
    }
}
