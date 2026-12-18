#![deny(unsafe_code)]
use std::{
    fs,
    sync::{Arc, Mutex, atomic::AtomicBool},
};

use tempfile::tempdir;

use super::{ConflictChoice, FsOp, TransferKind, TransferPlan, run_shell_command_with_sink};
use crate::commands::tree::tui::ui::editor::{HistoryEvent, HistoryOpKind, HistorySink};

struct SpySink(Arc<Mutex<Vec<HistoryEvent>>>);

impl HistorySink for SpySink {
    fn record(&self, event: HistoryEvent) {
        self.0.lock().expect("lock").push(event);
    }
}

#[test]
fn fs_ops_and_transfer_plan_emit_pre_external_op_only_when_approved() {
    let dir = tempdir().expect("tempdir");
    let root = dir.path().to_path_buf();
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink = SpySink(Arc::clone(&events));

    let a = root.join("alpha.txt");
    let b = root.join("beta.txt");
    let dst = root.join("target.txt");
    fs::write(&a, b"one").expect("write a");
    fs::write(&b, b"two").expect("write b");
    fs::write(&dst, b"old").expect("write dst");

    // Skipped overwrite MUST NOT record any HistoryEvent.
    TransferPlan(TransferKind::Copy, vec![a.clone()], vec![dst.clone()])
        .run_with_sink(
            &[root.clone()],
            &AtomicBool::new(false),
            |_| ConflictChoice::Skip,
            |_, _| {},
            false,
            &sink,
        )
        .expect("skip");
    assert!(events.lock().expect("lock").is_empty());

    // Approved overwrite records PreExternalOp for dst.
    TransferPlan(TransferKind::Copy, vec![a.clone()], vec![dst.clone()])
        .run_with_sink(
            &[root.clone()],
            &AtomicBool::new(false),
            |_| ConflictChoice::Overwrite,
            |_, _| {},
            false,
            &sink,
        )
        .expect("overwrite");
    assert_eq!(events.lock().expect("lock").len(), 1);
    assert!(matches!(
        &events.lock().expect("lock")[0],
        HistoryEvent::PreExternalOp { op:HistoryOpKind::Copy, path: Some(p), .. } if p == &dst
    ));

    // Rename emits a paired outcome; delete uses the synchronous capture barrier.
    FsOp::Rename(b.clone(), "beta2.txt".into())
        .run_with_sink(&[root.clone()], &sink)
        .expect("rename");
    FsOp::Delete(vec![root.join("beta2.txt")])
        .run_with_sink(&[root.clone()], &sink)
        .expect("delete");
    let _ = run_shell_command_with_sink(&root, "true", &sink).expect("shell");

    let recorded = events.lock().expect("lock");
    assert!(
        matches!(&recorded[1..], [HistoryEvent::PreExternalOp{op:HistoryOpKind::Rename,op_id:Some(id),path:Some(src),dst:Some(dst),..}, HistoryEvent::OpOutcome{op:HistoryOpKind::Rename,op_id,committed:true,..},HistoryEvent::PreExternalOp{op:HistoryOpKind::Shell,..}] if id==op_id && src==&b && dst==&root.join("beta2.txt"))
    );
}
