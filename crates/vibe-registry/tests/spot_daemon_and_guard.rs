//! Approval rules and real loopback IPC using isolated settings and a synthetic keyring.
#[path = "spot_daemon_and_guard/batch_scope.rs"]
mod batch_scope;
#[path = "spot_daemon_and_guard/inband.rs"]
mod inband;
use std::{sync::Arc, time::Duration};
use vibe_registry::spot::{
    daemon::{
        guard::{ApprovalLedger, WriteBinding},
        protocol::WriteOpKind,
    },
    transport::PeerId,
};
fn binding() -> WriteBinding {
    WriteBinding {
        account: "fixture".into(),
        session_digest: [1; 32],
        request_digest: [2; 32],
        requires_pin: false,
    }
}
#[test]
fn approval_is_single_use_even_under_concurrency() {
    let guard = Arc::new(ApprovalLedger::default());
    let b = binding();
    let token = guard.challenge(b.clone()).unwrap();
    let barrier = std::sync::Barrier::new(8);
    std::thread::scope(|s| {
        let mut threads = Vec::new();
        for _ in 0..8 {
            threads.push(s.spawn(|| {
                barrier.wait();
                guard
                    .consume(&token, &b, None, |_, _| panic!("PIN not required"))
                    .is_ok()
            }));
        }
        let successes = threads
            .into_iter()
            .map(|t| usize::from(t.join().unwrap()))
            .sum::<usize>();
        assert_eq!(successes, 1);
    });
}
#[test]
fn mismatch_or_wrong_pin_burns_challenge() {
    let guard = ApprovalLedger::default();
    let b = WriteBinding {
        requires_pin: true,
        ..binding()
    };
    for changed in [
        WriteBinding {
            request_digest: [3; 32],
            ..b.clone()
        },
        WriteBinding {
            account: "another".into(),
            ..b.clone()
        },
        WriteBinding {
            session_digest: [4; 32],
            ..b.clone()
        },
        WriteBinding {
            requires_pin: false,
            ..b.clone()
        },
    ] {
        let id = guard.challenge(b.clone()).unwrap();
        assert!(
            guard
                .consume(&id, &changed, Some("fixture"), |_, _| true)
                .is_err()
        );
        assert!(
            guard
                .consume(&id, &b, Some("fixture"), |_, _| true)
                .is_err()
        );
    }
    for pw in [None, Some("incorrect")] {
        let id = guard.challenge(b.clone()).unwrap();
        assert!(guard.consume(&id, &b, pw, |_, p| p == "fixture").is_err());
        assert!(
            guard
                .consume(&id, &b, Some("fixture"), |_, _| true)
                .is_err()
        );
    }
    let id = guard.challenge(b.clone()).unwrap();
    guard
        .consume(&id, &b, Some("fixture"), |id, p| {
            id == "fixture" && p == "fixture"
        })
        .unwrap();
}
#[test]
fn scope_never_authorizes_destructive_or_unbound_operations() {
    use WriteOpKind::*;
    let guard = ApprovalLedger::default();
    let b = binding();
    let peer = PeerId("fixture-peer".into());
    let scope = guard
        .grant_scope(&b, Some(peer.clone()), false, 2, Duration::from_secs(60))
        .unwrap();
    for kind in [DeletePeer, DeleteMessages, RevokeSession, CreatePeer] {
        assert!(guard.use_scope(&scope, &b, Some(&peer), kind).is_err());
    }
    assert!(guard.use_scope(&scope, &b, None, SendText).is_err());
    assert!(
        guard
            .use_scope(
                &scope,
                &WriteBinding {
                    requires_pin: true,
                    ..b.clone()
                },
                Some(&peer),
                SendText
            )
            .is_err()
    );
    guard.use_scope(&scope, &b, Some(&peer), SendText).unwrap();
    guard
        .use_scope(&scope, &b, Some(&peer), EditPeerAbout)
        .unwrap();
    assert!(
        guard
            .use_scope(&scope, &b, Some(&peer), SendDocument)
            .is_err()
    );
    for (count, ttl) in [(0, 1), (17, 1), (1, 0), (1, 61)] {
        assert!(
            guard
                .grant_scope(
                    &b,
                    Some(peer.clone()),
                    false,
                    count,
                    Duration::from_secs(ttl)
                )
                .is_err()
        );
    }
}

use vibe_registry::spot::{
    accounts::*,
    daemon::{
        ConfirmMode, DaemonServer, DaemonTelegramTransport, DenyAllWriteGate, TtyChallengeGate,
        TtyConfirmHandler, WriteConfirmGate, WriteOpSummary,
    },
    transport::*,
};
struct Prompt;
impl LoginPrompt for Prompt {
    fn prompt_phone(&mut self) -> Result<Option<String>, SpotAccountError> {
        Ok(Some("+501".into()))
    }
    fn prompt_code(&mut self) -> Result<Option<String>, SpotAccountError> {
        Ok(Some("111".into()))
    }
    fn prompt_2fa_password(&mut self) -> Result<Option<String>, SpotAccountError> {
        Ok(None)
    }
}
struct ServerFixture {
    home: tempfile::TempDir,
    worker: Option<std::thread::JoinHandle<Result<(), TelegramError>>>,
    mock: Arc<MockTelegramServer>,
    account: PinnedAccount,
    peer: PeerId,
    client: DaemonTelegramTransport,
}
impl ServerFixture {
    fn start(mode: ConfirmMode, gate: Arc<dyn WriteConfirmGate>) -> Self {
        let home = tempfile::tempdir().unwrap();
        let mock = Arc::new(MockTelegramServer::new());
        mock.add_user("u", "+501", "User", "111", None).unwrap();
        let account = AccountManager::for_transport(home.path(), mock.as_ref())
            .login_interactive(None, &mut Prompt, mock.as_ref())
            .unwrap();
        let peer = PeerId("ch:42".into());
        mock.seed_peer(
            peer.clone(),
            PeerKind::PublicChannel,
            "Fixture",
            "",
            Some("fixture".into()),
            "u",
            true,
        )
        .unwrap();
        let server = DaemonServer::bind(home.path(), mock.clone(), mode, gate).unwrap();
        let client = DaemonTelegramTransport::connect(home.path()).unwrap();
        let worker = Some(std::thread::spawn(move || server.serve()));
        Self {
            home,
            worker,
            mock,
            account,
            peer,
            client,
        }
    }
    fn stop(&mut self) {
        self.client.shutdown_daemon().unwrap();
        self.worker.take().unwrap().join().unwrap().unwrap();
        assert!(!self.home.path().join("tg/private/daemon.json").exists());
    }
}
impl Drop for ServerFixture {
    fn drop(&mut self) {
        if let Some(t) = self.worker.take()
            && self.client.shutdown_daemon().is_ok()
        {
            let _ = t.join();
        }
    }
}
#[test]
fn thumbnail_is_bounded_read_only_and_persisted_by_file_mock() {
    let mut f = ServerFixture::start(ConfirmMode::DenyAll, Arc::new(DenyAllWriteGate));
    let s = &f.account.session;
    let p = &f.peer;
    let msg = f
        .mock
        .send_document_with_thumb(
            s,
            p,
            "raw",
            "application/octet-stream",
            b"archive",
            "",
            &[],
            Some(b"thumbnail"),
        )
        .unwrap();
    let id = msg.local_msg_id;
    assert_eq!(
        f.client.download_message_thumbnail(s, p, id, 9).unwrap(),
        Some(b"thumbnail".to_vec())
    );
    assert!(f.client.download_message_thumbnail(s, p, id, 8).is_err());
    let file = FileMockTelegramTransport::new(f.home.path().join("mock.json"));
    let snapshot = f.mock.with_state(|s| s.clone()).unwrap();
    file.init_state(&snapshot).unwrap();
    assert_eq!(
        file.download_message_thumbnail(s, p, id, 9).unwrap(),
        Some(b"thumbnail".to_vec())
    );
    assert!(file.download_message_thumbnail(s, p, id, 8).is_err());
    f.stop();
}
#[test]
fn loopback_reads_and_denied_writes() {
    let mut f = ServerFixture::start(ConfirmMode::DenyAll, Arc::new(DenyAllWriteGate));
    let c = &f.client;
    let s = &f.account.session;
    let p = &f.peer;
    let d = f
        .mock
        .send_document(s, p, "fixture", "text/plain", b"bytes", "")
        .unwrap();
    c.check_session(s).unwrap();
    c.resolve_public_peer(s, "fixture").unwrap();
    c.resolve_channel_by_id(s, 42).unwrap();
    c.get_peer_info(s, p).unwrap();
    c.get_history_page(s, p, None, 2).unwrap();
    assert_eq!(
        c.download_document(s, p, &d.doc_id.unwrap()).unwrap(),
        b"bytes"
    );
    assert_eq!(c.status().unwrap().reads_served, 6);
    f.mock.clear_calls().unwrap();
    macro_rules! denied {
        ($e:expr) => {
            assert!(matches!($e, Err(TelegramError::WriteConfirmationDenied(_))))
        };
    }
    denied!(c.send_text(s, p, "fixture"));
    denied!(c.send_document(s, p, "fixture", "text/plain", b"bytes", ""));
    denied!(c.create_peer(s, PeerKind::PublicChannel, "fixture", ""));
    denied!(c.edit_peer_about(s, p, "new"));
    denied!(c.edit_peer_title(s, p, "new"));
    denied!(c.set_channel_username(s, p, "new"));
    denied!(c.delete_peer(s, p));
    denied!(c.delete_messages(s, p, &[1]));
    denied!(c.check_or_join_invite(s, "fixture", true));
    denied!(c.revoke_session(s));
    assert!(f.mock.recorded_calls().unwrap().is_empty());
    assert_eq!(c.status().unwrap().writes_denied, 10);
    f.stop();
}
#[test]
fn media_writes_require_approval_and_share_one_peer_scope() {
    use vibe_registry::spot::wire::{make_telegram_thumbnail_jpeg, render_default_cover};
    let mut f = ServerFixture::start(ConfirmMode::Tty, Arc::new(TtyChallengeGate));
    let (s, p) = (&f.account.session, &f.peer);
    let thumb = make_telegram_thumbnail_jpeg(&render_default_cover(&["test"]).unwrap()).unwrap();
    let send = |c: &DaemonTelegramTransport| {
        c.send_document_with_thumb(
            s,
            p,
            "old.bin",
            "application/octet-stream",
            b"before",
            "before",
            &[],
            Some(&thumb),
        )
    };
    let edit = |c: &DaemonTelegramTransport, id| {
        c.edit_message_document(
            s,
            p,
            id,
            "new.bin",
            "application/octet-stream",
            b"after",
            "after",
        )
    };
    assert!(matches!(
        send(&f.client),
        Err(TelegramError::WriteConfirmationDenied(_))
    ));
    let client = DaemonTelegramTransport::connect(f.home.path())
        .unwrap()
        .with_handler(Arc::new(Answer(None)));
    client.acquire_meta_scope(s, p).unwrap();
    let id = send(&client).unwrap().local_msg_id;
    assert!(matches!(
        edit(&f.client, id),
        Err(TelegramError::WriteConfirmationDenied(_))
    ));
    let len = f.mock.with_state(|state| serde_json::to_value(state).unwrap()["peers"][&p.0]["messages"][0]["thumbnail_bytes_len"].as_u64()).unwrap();
    assert_eq!(len, Some(thumb.len() as u64));
    let msg = edit(&client, id).unwrap();
    assert_eq!(msg.local_msg_id, id);
    assert_eq!(msg.text, "after");
    let doc = msg.document.unwrap();
    assert_eq!(doc.filename, "new.bin");
    assert_eq!(
        client.download_document(s, p, &doc.doc_id).unwrap(),
        b"after"
    );
    client.edit_peer_about(s, p, "updated pointer").unwrap();
    assert!(matches!(
        edit(&client, id),
        Err(TelegramError::WriteConfirmationDenied(_))
    ));
    client.release_meta_scope();
    assert_eq!(
        client
            .get_history_page(s, p, None, 10)
            .unwrap()
            .messages
            .len(),
        1
    );
    f.stop();
}
struct Answer(Option<&'static str>);
impl TtyConfirmHandler for Answer {
    fn confirm_challenge(
        &self,
        _: &WriteOpSummary,
        _: bool,
    ) -> Result<Option<Option<String>>, TelegramError> {
        Ok(Some(self.0.map(str::to_owned)))
    }
}
#[test]
fn loopback_pin_and_scopes() {
    let mut f = ServerFixture::start(ConfirmMode::Tty, Arc::new(TtyChallengeGate));
    let path = f.home.path();
    let s = &f.account.session;
    let p = &f.peer;
    let manager = AccountManager::for_transport(path, f.mock.as_ref());
    manager
        .set_write_pin(&f.account.account_id, "1234")
        .unwrap();
    assert!(f.client.send_text(s, p, "no handler").is_err());
    let client = |pin| {
        DaemonTelegramTransport::connect(path)
            .unwrap()
            .with_handler(Arc::new(Answer(pin)))
    };
    assert!(client(Some("1111")).send_text(s, p, "wrong PIN").is_err());
    let c = client(Some("1234"));
    c.begin_write_scope(s, Some(p.clone()), 2, 60, false)
        .unwrap();
    c.send_text(s, p, "first").unwrap();
    c.edit_peer_about(s, p, "second").unwrap();
    assert!(c.send_text(s, p, "third").is_err());
    assert!(c.bind_account_session(s, "unrelated").is_err());
    f.stop();
}

#[test]
fn unauthenticated_socket_is_closed_before_request_dispatch() {
    use std::{
        io::{BufRead, BufReader, Write},
        net::TcpStream,
    };
    let mut f = ServerFixture::start(ConfirmMode::DenyAll, Arc::new(DenyAllWriteGate));
    for invalid in ["null", "[0,0,0]"] {
        let mut socket = TcpStream::connect((
            std::net::Ipv4Addr::LOCALHOST,
            f.client.status().unwrap().port,
        ))
        .unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        writeln!(socket, "\"{}\"", "0".repeat(64)).unwrap();
        let mut reader = BufReader::new(socket.try_clone().unwrap());
        let mut line = String::new();
        assert!(reader.read_line(&mut line).unwrap() > 0);
        writeln!(socket, "{invalid}").unwrap();
        line.clear();
        assert_eq!(reader.read_line(&mut line).unwrap(), 0);
    }
    assert_eq!(f.client.status().unwrap().reads_served, 0);
    f.stop();
}

#[test]
fn formatted_write_and_streamed_progress_over_loopback() {
    use vibe_registry::spot::{
        markdown::markdown_to_telegram,
        progress::{self, Phase},
    };
    let mut f = ServerFixture::start(ConfirmMode::Tty, Arc::new(TtyChallengeGate));
    let data = markdown_to_telegram("🚀 **текст**");
    let send = |c: &DaemonTelegramTransport| {
        c.send_document_formatted(
            &f.account.session,
            &f.peer,
            "file",
            "text/plain",
            b"fixture",
            &data.text,
            &data.entities,
        )
    };
    assert!(matches!(
        send(&f.client),
        Err(TelegramError::WriteConfirmationDenied(_))
    ));
    let c = DaemonTelegramTransport::connect(f.home.path())
        .unwrap()
        .with_handler(Arc::new(Answer(None)));
    let m = send(&c).unwrap();
    let events = Arc::new(std::sync::Mutex::new(Vec::new()));
    let copy = events.clone();
    let _scope = progress::scope(Arc::new(move |phase| copy.lock().unwrap().push(phase)));
    let msg = c
        .get_message_by_id(&f.account.session, &f.peer, m.local_msg_id)
        .unwrap()
        .unwrap();
    assert_eq!(msg.text, data.text);
    assert_eq!(msg.entities, data.entities);
    assert_eq!(
        *events.lock().unwrap(),
        vec![Phase::RpcGetMessage(m.local_msg_id)]
    );
    let updated = markdown_to_telegram("**Updated** release");
    c.edit_message_caption(
        &f.account.session,
        &f.peer,
        m.local_msg_id,
        &updated.text,
        &updated.entities,
    )
    .unwrap();
    let after = c
        .get_message_by_id(&f.account.session, &f.peer, m.local_msg_id)
        .unwrap()
        .unwrap();
    assert_eq!(after.document, msg.document);
    assert_eq!(after.local_msg_id, msg.local_msg_id);
    assert_eq!(after.text, updated.text);
    assert_eq!(after.entities, updated.entities);
    f.stop();
}

#[test]
fn confirmation_summaries_describe_documents_not_contents() {
    #[derive(Default)]
    struct Capture(std::sync::Mutex<Vec<WriteOpSummary>>);
    impl TtyConfirmHandler for Capture {
        fn confirm_challenge(
            &self,
            s: &WriteOpSummary,
            _: bool,
        ) -> Result<Option<Option<String>>, TelegramError> {
            self.0.lock().unwrap().push(s.clone());
            Ok(None)
        }
    }
    let mut f = ServerFixture::start(ConfirmMode::Tty, Arc::new(TtyChallengeGate));
    let accounts = AccountManager::for_transport(f.home.path(), f.mock.as_ref());
    let mut cache = PersistentPeerCache::default();
    cache.dialogs.insert(
        42,
        CachedDialogEntry {
            channel_id: 42,
            access_hash: None,
            peer_id: f.peer.clone(),
            kind: PeerKind::PublicChannel,
            title: "Release archive".into(),
            username: Some("release_archive".into()),
            updated_unix: 0,
        },
    );
    PeerCacheStorage::save(&accounts, &f.account.account_id, &cache).unwrap();
    let capture = Arc::new(Capture::default());
    let c = DaemonTelegramTransport::connect(f.home.path())
        .unwrap()
        .with_handler(capture.clone());
    let (s, p) = (&f.account.session, &f.peer);
    let private = "not-for-display-fixture";
    assert!(
        c.send_document_formatted(
            s,
            p,
            "/fixture/private/SpotDemo-1.0.0.tar.gz",
            "application/gzip",
            &vec![0; 14 * 1024],
            private,
            &[]
        )
        .is_err()
    );
    assert!(
        c.edit_message_document(
            s,
            p,
            42,
            "vibe-spot-meta.json",
            "application/json",
            b"{}",
            private
        )
        .is_err()
    );
    assert!(
        c.create_peer(s, PeerKind::PrivateChannel, "Release channel", private)
            .is_err()
    );
    assert!(c.check_or_join_invite(s, private, true).is_err());
    assert!(c.edit_message_caption(s, p, 42, private, &[]).is_err());
    let events = capture.0.lock().unwrap();
    assert_eq!(events[4].peer_label, "Release archive (@release_archive)");
    assert_eq!(events[4].detail, "Update message #42 caption");
    assert_eq!(events[4].kind, WriteOpKind::EditMessageCaption);
    assert_eq!(events.len(), 5);
    assert_eq!(events[0].peer_label, "Release archive (@release_archive)");
    let summaries = serde_json::to_string(&*events).unwrap();
    assert!(!summaries.contains(private));
    assert!(!summaries.contains("/fixture/"));
    assert!(
        events[0].detail.contains("SpotDemo-1.0.0.tar.gz") && events[0].detail.contains("14336 B")
    );
    assert!(events[1].detail.contains("vibe-spot-meta.json") && events[1].detail.contains("#42"));
    assert!(events[2].detail.contains("Release channel"));
    assert_eq!(events[3].peer_label, "private chat");
    f.stop();
}
