//! In-band routing preserves independent host policy and daemon PIN verification.
use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};
use vibe_registry::spot::daemon::GateDecision;

#[derive(Default)]
struct HostGate(AtomicUsize);
impl WriteConfirmGate for HostGate {
    fn confirm_write(&self, _: &WriteOpSummary, _: bool) -> GateDecision {
        self.0.fetch_add(1, Ordering::SeqCst);
        GateDecision::Denied("independent host declined".into())
    }
}
struct Decline;
impl TtyConfirmHandler for Decline {
    fn confirm_challenge(
        &self,
        _: &WriteOpSummary,
        _: bool,
    ) -> Result<Option<Option<String>>, TelegramError> {
        Ok(None)
    }
}
fn client(f: &ServerFixture, answer: Option<&'static str>) -> DaemonTelegramTransport {
    DaemonTelegramTransport::connect(f.home.path())
        .unwrap()
        .with_inband_confirmation(true)
        .with_handler(Arc::new(Answer(answer)))
}
fn set_pin(f: &ServerFixture) {
    AccountManager::for_transport(f.home.path(), f.mock.as_ref())
        .set_write_pin(&f.account.account_id, "1234")
        .unwrap();
}
#[test]
fn auto_hint_without_pin_keeps_independent_host_approval() {
    let host = Arc::new(HostGate::default());
    let mut f = ServerFixture::start(ConfirmMode::Auto, host.clone());
    assert!(
        client(&f, None)
            .send_text(&f.account.session, &f.peer, "declined")
            .is_err()
    );
    assert_eq!(host.0.load(Ordering::SeqCst), 1);
    assert_eq!(f.client.status().unwrap().writes_approved, 0);
    f.stop();
}
#[test]
fn auto_hint_routes_only_daemon_pin_protected_challenges() {
    let host = Arc::new(HostGate::default());
    let mut f = ServerFixture::start(ConfirmMode::Auto, host.clone());
    set_pin(&f);
    let send = |c: &DaemonTelegramTransport| c.send_text(&f.account.session, &f.peer, "fixture");
    // Without a routing hint the independent host gate remains authoritative.
    let ordinary = DaemonTelegramTransport::connect(f.home.path())
        .unwrap()
        .with_handler(Arc::new(Answer(Some("1234"))));
    assert!(send(&ordinary).is_err());
    assert_eq!(host.0.load(Ordering::SeqCst), 1);
    assert!(send(&client(&f, None)).is_err());
    assert!(send(&client(&f, Some("wrong"))).is_err());
    let decline = DaemonTelegramTransport::connect(f.home.path())
        .unwrap()
        .with_inband_confirmation(true)
        .with_handler(Arc::new(Decline));
    assert!(send(&decline).is_err());
    let unattended = DaemonTelegramTransport::connect(f.home.path())
        .unwrap()
        .with_inband_confirmation(true);
    assert!(send(&unattended).is_err());
    assert_eq!(f.client.status().unwrap().writes_approved, 0);
    send(&client(&f, Some("1234"))).unwrap();
    assert_eq!(host.0.load(Ordering::SeqCst), 1);
    assert_eq!(f.client.status().unwrap().writes_approved, 1);
    f.stop();
}
#[test]
fn explicit_gui_and_lockdown_ignore_inband_hint_even_with_pin() {
    for mode in [ConfirmMode::Gui, ConfirmMode::DenyAll] {
        let host = Arc::new(HostGate::default());
        let mut f = ServerFixture::start(mode, host.clone());
        set_pin(&f);
        assert!(
            client(&f, Some("1234"))
                .send_text(&f.account.session, &f.peer, "declined")
                .is_err()
        );
        assert_eq!(
            host.0.load(Ordering::SeqCst),
            usize::from(mode == ConfirmMode::Gui)
        );
        assert_eq!(f.client.status().unwrap().writes_approved, 0);
        f.stop();
    }
}
#[test]
fn headless_auto_retains_daemon_selected_tty_policy_without_pin() {
    let mut f = ServerFixture::start(ConfirmMode::Auto, Arc::new(TtyChallengeGate));
    assert!(
        f.client
            .send_text(&f.account.session, &f.peer, "unattended")
            .is_err()
    );
    client(&f, None)
        .send_text(&f.account.session, &f.peer, "attended")
        .unwrap();
    assert_eq!(f.client.status().unwrap().writes_approved, 1);
    f.stop();
}
