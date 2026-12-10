//! Publish only the caller's authorized sibling, never a pathname read from SQLite.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
mod assemble;
mod publish;
mod status;
use crate::Store;
#[cfg(test)]
#[test]
fn jsl2_late_publisher_cannot_replace_newer_snapshot() {
    let mut b = tempfile::Builder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        b.permissions(std::fs::Permissions::from_mode(0o700));
    }
    let dir = b.tempdir().unwrap();
    let path = dir.path().join("private/store.db");
    let dest = path.with_file_name("view.json");
    let mut first = Store::open(&path).unwrap();
    for i in 1..=49 {
        first
            .write_json(format!("{{\"n\":{i}}}").as_bytes(), &[], None)
            .unwrap();
    }
    let late = assemble::assemble(&first, dest.clone()).unwrap();
    assert_eq!(late.revision, 49);
    let mut other = Store::open(&path).unwrap();
    other.write_json(b"{\"n\":50}", &[], Some(49)).unwrap();
    assert_eq!(
        other.project(50, "view.json", false).1,
        ProjectionStatus::Published
    );
    assert_eq!(
        publish::publish(&mut first, late, true).unwrap(),
        ProjectionStatus::Stale
    );
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(dest).unwrap()).unwrap();
    assert_eq!(v["_projection"]["revision"], 50);
    assert_eq!(
        first
            .conn
            .query_row(
                "SELECT val FROM _meta WHERE key='projection_rev'",
                [],
                |r| r.get::<_, String>(0)
            )
            .unwrap(),
        "50"
    );
}
pub use status::ProjectionStatus;
impl Store {
    /// Publish the named shadow for an already committed revision. Failures never undo the data write.
    /// ```no_run
    /// # fn example(mut db:jsonslug::Store)->Result<(),jsonslug::JsonslugError>{
    /// let rev=db.revision()?;let (revision,status)=db.project(rev,"shadow.json",false);
    /// assert_eq!(rev,revision); Ok(()) }
    /// ```
    pub fn project(
        &mut self,
        committed_revision: u64,
        filename: &str,
        force_shadow: bool,
    ) -> (u64, ProjectionStatus) {
        let dest = match assemble::destination(self, filename) {
            Ok(d) => d,
            Err(_) => return (committed_revision, ProjectionStatus::InvalidDestination),
        };
        let result = assemble::assemble(self, dest).and_then(|s| {
            if s.revision != committed_revision {
                Ok(ProjectionStatus::Stale)
            } else {
                publish::publish(self, s, force_shadow)
            }
        });
        (
            committed_revision,
            result.unwrap_or(ProjectionStatus::Failed),
        )
    }
}
