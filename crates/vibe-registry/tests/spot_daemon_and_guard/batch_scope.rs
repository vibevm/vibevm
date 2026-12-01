use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

struct CountApproval(Arc<AtomicUsize>);
impl TtyConfirmHandler for CountApproval {
    fn confirm_challenge(
        &self,
        _: &WriteOpSummary,
        _: bool,
    ) -> Result<Option<Option<String>>, TelegramError> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Ok(Some(None))
    }
}
#[test]
fn batch_scope_is_task_local_and_nested_meta_cannot_release_it() {
    let mut f = ServerFixture::start(ConfirmMode::Tty, Arc::new(TtyChallengeGate));
    let approvals = Arc::new(AtomicUsize::new(0));
    let client = DaemonTelegramTransport::connect(f.home.path())
        .unwrap()
        .with_handler(Arc::new(CountApproval(approvals.clone())));
    let (s, p) = (&f.account.session, &f.peer);
    assert!(client.request_write_scope(s, p, 17, 60).is_err());
    assert!(client.request_write_scope(s, p, 1, 61).is_err());
    assert_eq!(approvals.load(Ordering::SeqCst), 0);
    let child = client.request_write_scope(s, p, 2, 60).unwrap().unwrap();
    assert_eq!(approvals.load(Ordering::SeqCst), 1);
    child.acquire_meta_scope(s, p).unwrap();
    child.release_meta_scope();
    let id = child
        .send_document(s, p, "pkg.bin", "application/octet-stream", b"p", "")
        .unwrap()
        .local_msg_id;
    assert!(child.delete_messages(s, p, &[id]).is_err());
    assert!(child.edit_peer_title(s, p, "unrelated").is_err());
    assert!(child.request_write_scope(s, p, 1, 60).is_err());
    child.edit_peer_about(s, p, "pointer").unwrap();
    assert!(
        child
            .send_document(s, p, "overflow", "text/plain", b"", "")
            .is_err()
    );
    assert_eq!(approvals.load(Ordering::SeqCst), 1);
    drop(child);
    client.edit_peer_about(s, p, "next task").unwrap();
    assert_eq!(approvals.load(Ordering::SeqCst), 2);
    f.stop();
}
#[test]
fn batch_scope_denial_and_read_only_backend_never_fall_back() {
    let mut f = ServerFixture::start(ConfirmMode::DenyAll, Arc::new(DenyAllWriteGate));
    f.mock.clear_calls().unwrap();
    assert!(
        f.client
            .request_write_scope(&f.account.session, &f.peer, 1, 60)
            .is_err()
    );
    let read_only = DaemonTelegramTransport::direct_read_only(f.mock.clone());
    assert!(
        read_only
            .request_write_scope(&f.account.session, &f.peer, 1, 60)
            .is_err()
    );
    assert!(f.mock.recorded_calls().unwrap().is_empty());
    f.stop();
}
