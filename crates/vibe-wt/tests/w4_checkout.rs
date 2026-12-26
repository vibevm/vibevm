#![deny(unsafe_code)]
use std::{
    cell::{Cell, RefCell},
    fs,
    path::Path,
};
use vibe_wt::{
    WtError, WtResult, ops_archive::*, ops_sleep::lifecycle::Workspace, sparse, standby,
};
#[derive(Default)]
struct Store {
    record: RefCell<Option<Record>>,
    pending: Cell<bool>,
    setup: Cell<bool>,
    created: Cell<bool>,
}
impl Host for Store {
    type Fence = ();
    fn tracked_here(&self, _: &Workspace) -> bool {
        true
    }
    fn record(&self, _: &Workspace) -> Result<Option<Record>, Error> {
        Ok(self.record.borrow().clone())
    }
    fn mark(&self, _: &Workspace, r: Option<&Record>, _: Option<u64>) -> Result<(), Error> {
        self.record.replace(r.cloned());
        Ok(())
    }
    fn archive_hooks(&self, _: &Record) -> Result<(), Error> {
        Ok(())
    }
    fn remove_preserving_branch(&self, r: &Record) -> Result<(), Error> {
        assert_eq!(archive(self, r), Err(Error::InProgress));
        Err(Error::Replacement)
    }
    fn pending_removal(&self, _: &Record) -> bool {
        self.pending.get()
    }
    fn create_fence(&self, _: &Workspace) -> Result<(), Error> {
        Ok(())
    }
    fn checkout_original(&self, _: &Record) -> Result<(), Error> {
        Ok(())
    }
    fn setup(&self, _: &Record) -> Result<(), Error> {
        self.setup.set(true);
        Ok(())
    }
    fn invalidate_and_notify_created(&self, _: &Record) {
        self.created.set(true);
    }
}
#[test]
fn archive_rollback_and_restore_fence() {
    let store = Store::default();
    let r = Record {
        workspace: Workspace {
            host: "h".into(),
            id: "w".into(),
        },
        branch: "feature".into(),
        path: "/work".into(),
        head: "abcdef".into(),
        archived_ms: 1,
    };
    assert_eq!(archive(&store, &r), Err(Error::Replacement));
    assert!(store.record.borrow().is_none());
    store.record.replace(Some(r.clone()));
    store.pending.set(true);
    assert_eq!(
        restore(&store, &r.workspace, 2, true),
        Err(Error::PendingRemoval)
    );
    store.pending.set(false);
    assert_eq!(restore(&store, &r.workspace, 3, true), Ok(r));
    assert!(store.setup.get() && store.created.get());
    assert!(store.record.borrow().is_none());
}
#[derive(Default)]
struct Creation {
    set: Cell<u32>,
    init: Cell<u32>,
    rollback: Cell<Option<bool>>,
}
impl sparse::Creation for Creation {
    fn add_no_checkout(&self) -> WtResult<()> {
        Ok(())
    }
    fn git(&self, args: &[&str]) -> WtResult<()> {
        match args[1] {
            "init" => self.init.set(self.init.get() + 1),
            "set" => {
                self.set.set(self.set.get() + 1);
                if self.set.get() == 1 {
                    return Err(WtError::Git {
                        args: args.join(" "),
                        stderr: "index.lock: File exists".into(),
                        code: Some(1),
                    });
                }
            }
            _ => unreachable!(),
        }
        Ok(())
    }
    fn invalidate(&self) {}
    fn checkout_and_publish(&self) -> WtResult<()> {
        Err(WtError::InvalidInput {
            field: "test".into(),
            reason: "failed".into(),
        })
    }
    fn rollback(&self, new_branch: bool) -> WtResult<()> {
        self.rollback.set(Some(new_branch));
        Ok(())
    }
}
#[test]
fn retry_only_set_and_preserve_existing_branch() {
    let c = Creation::default();
    assert!(sparse::create(&c, Path::new("tree"), false, &["a".into()]).is_err());
    assert_eq!(c.init.get(), 1);
    assert_eq!(c.set.get(), 2);
    assert_eq!(c.rollback.get(), Some(false));
}
#[test]
fn orphan_identity_fences_replacements() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let stage = root.join(".vwt-preparations");
    fs::create_dir(&stage).unwrap();
    let uuid = "12345678-1234-4234-8234-123456789012";
    let tree = stage.join(format!("100-{uuid}"));
    fs::create_dir(&tree).unwrap();
    let owner = standby::Owner {
        machine: "machine".into(),
        session: "session".into(),
        pid: 100,
        uuid: uuid.into(),
        identity: standby::identity(&tree).unwrap(),
    };
    owner.publish(root, root).unwrap();
    assert!(
        !owner
            .reclaim(root, "other", |_| true, |_| Ok(false))
            .unwrap()
    );
    assert!(
        !owner
            .reclaim(root, "machine", |_| true, |_| Ok(true))
            .unwrap()
    );
    let old = root.join("old");
    fs::rename(&tree, &old).unwrap();
    fs::create_dir(&tree).unwrap();
    assert!(
        !owner
            .reclaim(root, "machine", |_| true, |_| Ok(false))
            .unwrap()
    );
    fs::remove_dir(&tree).unwrap();
    fs::rename(old, &tree).unwrap();
    assert!(
        owner
            .reclaim(root, "machine", |_| true, |_| Ok(false))
            .unwrap()
    );
    assert!(!tree.exists());
}
