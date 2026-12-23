#![deny(unsafe_code)]
//! Disposable ordered cache; only this fixed file family may be rebuilt.
use super::{digest, private, store::*};
use rusqlite::{Connection, OpenFlags, TransactionBehavior, params};
use std::{
    fs,
    path::{Path, PathBuf},
};
pub type Rows = Vec<(String, serde_json::Value)>;
pub struct Cache {
    path: PathBuf,
    version: i64,
    db: Option<Connection>,
    baseline: Option<i64>,
}
fn rows(c: &Connection) -> Result<Rows> {
    let mut q = c.prepare("select key,value from rows order by seq")?;
    let mut result = vec![];
    let mut r = q.query([])?;
    while let Some(v) = r.next()? {
        result.push((v.get(0)?, serde_json::from_str(&v.get::<_, String>(1)?)?))
    }
    Ok(result)
}
fn rebuildable(e: &Error) -> bool {
    matches!(e, Error::Denied("cache schema") | Error::Json(_))
        || matches!(e,Error::Sql(e) if e.sqlite_error().is_some_and(|x|matches!(x.extended_code&255,11|26)))
}
impl Cache {
    pub fn new(dir: &Path, version: i64) -> Result<Self> {
        private(dir)?;
        Ok(Self {
            path: dir.join("rows.db"),
            version,
            db: None,
            baseline: None,
        })
    }
    fn verify(&self, c: &Connection) -> Result<()> {
        if !c.table_exists(None, "meta")?
            || c.query_row(
                "select count(*) from meta where key='schema_version' and value=?",
                [self.version],
                |r| r.get::<_, i64>(0),
            )? != 1
        {
            return Err(Error::Denied("cache schema"));
        }
        Ok(())
    }
    pub fn load(&self) -> Result<Rows> {
        if !regular(&self.path)? {
            return Ok(vec![]);
        }
        let db = Connection::open_with_flags(
            &self.path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NOFOLLOW,
        )?;
        db.busy_timeout(std::time::Duration::from_millis(25))?;
        match self.verify(&db) {
            Err(Error::Denied("cache schema")) => Ok(vec![]),
            other => {
                other?;
                rows(&db)
            }
        }
    }
    fn connect(&mut self) -> Result<()> {
        if self.db.is_some() {
            return Ok(());
        }
        let exists = regular(&self.path)?;
        create(&self.path)?;
        let c = Connection::open(&self.path)?;
        c.busy_timeout(std::time::Duration::from_millis(25))?;
        if exists {
            self.verify(&c)?
        } else {
            c.execute_batch("PRAGMA auto_vacuum=INCREMENTAL;create table meta(key text primary key,value integer);create table rows(key text primary key,seq integer not null,value text not null);")?;
            c.execute(
                "insert into meta values('schema_version',?)",
                [self.version],
            )?;
        }
        c.execute_batch("pragma journal_mode=WAL; pragma synchronous=NORMAL; pragma journal_size_limit=8388608;")?;
        self.db = Some(c);
        Ok(())
    }
    pub fn write(&mut self, all: Rows) -> Result<()> {
        self.patch(&[], &[], || all.clone())
    }
    pub fn patch(
        &mut self,
        changes: &[(String, Option<serde_json::Value>)],
        reinsert: &[String],
        mut full: impl FnMut() -> Rows,
    ) -> Result<()> {
        for attempt in 0..2 {
            let result = self.connect().and_then(|_| {
                let db = self.db.as_mut().unwrap();
                let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
                let version = tx.query_row("pragma data_version", [], |r| r.get(0))?;
                let old = rows(&tx)?;
                let next = if changes.is_empty() || self.baseline != Some(version) {
                    full()
                } else {
                    let mut next = old.clone();
                    for (k, v) in changes {
                        if let Some(i) = next.iter().position(|(key, _)| key == k) {
                            if let Some(value) = v
                                && !reinsert.contains(k)
                            {
                                next[i].1 = value.clone();
                                continue;
                            }
                            next.remove(i);
                        }
                        if let Some(value) = v {
                            next.push((k.clone(), value.clone()));
                        }
                    }
                    next
                };
                for (k, _) in &old {
                    if !next.iter().any(|(key, _)| k == key) {
                        tx.execute("delete from rows where key=?", [k])?;
                    }
                }
                for (i, (key, value)) in next.iter().enumerate() {
                    let raw = value.to_string();
                    if old
                        .get(i)
                        .is_some_and(|(k, v)| k == key && digest(v.to_string()) == digest(&raw))
                    {
                        continue;
                    }
                    tx.execute(
                        "insert or replace into rows values(?,?,?)",
                        params![key, i as i64, raw],
                    )?;
                }
                tx.commit()?;
                self.baseline = Some(version);
                Ok(())
            });
            if let Err(e) = result {
                self.baseline = None;
                if attempt != 0 || !rebuildable(&e) {
                    return Err(e);
                }
                self.db.take();
                for ext in ["db", "db-wal", "db-shm", "db-journal"] {
                    let p = self.path.with_extension(ext);
                    if regular(&p)? {
                        fs::remove_file(p)?
                    }
                }
            } else {
                return Ok(());
            }
        }
        unreachable!()
    }
}
#[test]
fn reconcile() -> Result<()> {
    let d = tempfile::tempdir()?;
    let dir = d.path().join("cache");
    let mut a = Cache::new(&dir, 1)?;
    let mut b = Cache::new(&dir, 1)?;
    a.write(vec![("a".into(), 1.into())])?;
    b.write(vec![("b".into(), 2.into())])?;
    a.patch(&[("a".into(), Some(3.into()))], &[], || {
        vec![("b".into(), 2.into()), ("a".into(), 3.into())]
    })?;
    assert_eq!(a.load()?.len(), 2);
    Ok(())
}
