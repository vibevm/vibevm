//! Integration tests for `SPOT14-CATALOG` / S11 (`PROP-078#SPOT-WINDOW`).

use std::collections::BTreeSet;
use std::sync::atomic::AtomicBool;

use tempfile::TempDir;
use vibe_registry::spot::accounts::{AccountManager, LoginPrompt, SpotAccountError};
use vibe_registry::spot::catalog::{
    HistoryDepth, HistoryScanStatus, SpotCatalogError, scan_history_window,
};
use vibe_registry::spot::transport::{
    FaultKind, FaultRule, MockTelegramServer, PeerId, PeerKind, TelegramTransport,
};
use vibe_registry::spot::wire::render_default_cover;

struct FixedLogin(&'static str, &'static str);
impl LoginPrompt for FixedLogin {
    fn prompt_phone(&mut self) -> Result<Option<String>, SpotAccountError> {
        Ok(Some(self.0.into()))
    }
    fn prompt_code(&mut self) -> Result<Option<String>, SpotAccountError> {
        Ok(Some(self.1.into()))
    }
    fn prompt_2fa_password(&mut self) -> Result<Option<String>, SpotAccountError> {
        Ok(None)
    }
}

#[test]
fn spot_history_cursor() {
    let settings = TempDir::new().unwrap();
    let mgr = AccountManager::from_settings_dir(settings.path()).with_keyring(std::sync::Arc::new(
        vibe_registry::spot::accounts::FileMockOsKeyring::new(
            settings.path().join("test-keyring.json"),
        ),
    ));
    let server = MockTelegramServer::new();
    server
        .add_user("u_scan", "+401", "Scanner", "111", None)
        .unwrap();
    let acct = mgr
        .login_interactive(None, &mut FixedLogin("+401", "111"), &server)
        .unwrap();

    let peer_id = PeerId("peer_hist_25".into());
    server
        .seed_peer(
            peer_id.clone(),
            PeerKind::Supergroup,
            "History Window Group",
            "",
            None,
            "u_scan",
            true,
        )
        .unwrap();

    // Seed 25 mixed messages (chatter, PNG docs, META-like captions).
    let sample_png = render_default_cover(&["DOC"]).unwrap();
    for idx in 1..=25u32 {
        if idx % 3 == 0 {
            server
                .send_document(
                    &acct.session,
                    &peer_id,
                    &format!("part-{idx}.png"),
                    "image/png",
                    &sample_png,
                    "spot:package",
                )
                .unwrap();
        } else {
            server
                .send_text(&acct.session, &peer_id, &format!("chatter #{idx}"))
                .unwrap();
        }
    }

    // 1. Default depth (None = 20) scans strictly 20 raw messages, ZERO download_document calls.
    let w20 = scan_history_window(
        &acct,
        &peer_id,
        None,
        7,
        false,
        None,
        Some(mgr.layout()),
        false,
        &server,
    )
    .unwrap();
    assert_eq!(w20.effective_depth, HistoryDepth::Limit(20));
    assert_eq!(w20.scanned_message_count, 20);
    assert_eq!(w20.status, HistoryScanStatus::Complete);

    // 2. Depth = 1 returns strictly 1 newest message even though 20 were already cached!
    let w1 = scan_history_window(
        &acct,
        &peer_id,
        Some(1),
        5,
        true,
        None,
        Some(mgr.layout()),
        false,
        &server,
    )
    .unwrap();
    assert_eq!(w1.effective_depth, HistoryDepth::Limit(1));
    assert_eq!(w1.scanned_message_count, 1);
    assert_eq!(w1.status, HistoryScanStatus::Complete);

    // 3. Full history scan (depth = 0) interrupted mid-way by FLOOD_WAIT after page 1.
    // Clear cursor so we start fresh from message #25.
    mgr.clear_history_cache_for_peer(None, &peer_id).unwrap();
    // Let page 1 (5 messages) succeed, then inject FLOOD_WAIT on the 2nd get_history_page!
    let partial_cancel = AtomicBool::new(false);
    let page1_first = scan_history_window(
        &acct,
        &peer_id,
        Some(5),
        5,
        false,
        Some(&partial_cancel),
        Some(mgr.layout()),
        false,
        &server,
    )
    .unwrap();
    assert_eq!(page1_first.scanned_message_count, 5);
    let pinned_hw = page1_first.pinned_high_water_msg_id.unwrap();

    // Inject FLOOD_WAIT on next get_history_page when resuming depth=0.
    server
        .push_fault(FaultRule {
            op: "get_history_page".into(),
            user_id: Some("u_scan".into()),
            kind: FaultKind::FloodWait(3),
        })
        .unwrap();
    let interrupted = scan_history_window(
        &acct,
        &peer_id,
        Some(0),
        5,
        true,
        None,
        Some(mgr.layout()),
        false,
        &server,
    )
    .unwrap();
    assert!(matches!(
        interrupted.status,
        HistoryScanStatus::Partial { .. }
    ));
    assert!(interrupted.can_resume);
    assert_eq!(interrupted.scanned_message_count, 5);

    // Offline read of an incomplete cached snapshot MUST report Partial (never Complete!)
    // and make ZERO transport calls.
    let calls_before_off = server.recorded_calls().unwrap().len();
    let offline_partial = scan_history_window(
        &acct,
        &peer_id,
        Some(0),
        5,
        true,
        None,
        Some(mgr.layout()),
        true,
        &server,
    )
    .unwrap();
    assert!(matches!(
        offline_partial.status,
        HistoryScanStatus::Partial { .. }
    ));
    assert_eq!(server.recorded_calls().unwrap().len(), calls_before_off);

    // Three brand-new messages arrive while paused!
    for n in 26..=28u32 {
        server
            .send_text(&acct.session, &peer_id, &format!("new incoming #{n}"))
            .unwrap();
    }

    // Resuming depth=0 completes cleanly at the pinned snapshot (exact 25 unique messages,
    // zero duplicates, ignoring the 3 newer incoming messages!).
    let resumed = scan_history_window(
        &acct,
        &peer_id,
        Some(0),
        5,
        true,
        None,
        Some(mgr.layout()),
        false,
        &server,
    )
    .unwrap();
    assert_eq!(resumed.status, HistoryScanStatus::Complete);
    assert_eq!(resumed.pinned_high_water_msg_id, Some(pinned_hw));
    assert_eq!(resumed.scanned_message_count, 25);
    let unique_ids: BTreeSet<u64> = resumed.messages.iter().map(|m| m.local_msg_id).collect();
    assert_eq!(unique_ids.len(), 25);
    assert!(resumed.messages.iter().all(|m| m.local_msg_id <= pinned_hw));

    // Even with a full 25-message cache on disk, offline depth=1 still caps at 1!
    let offline_w1 = scan_history_window(
        &acct,
        &peer_id,
        Some(1),
        5,
        true,
        None,
        Some(mgr.layout()),
        true,
        &server,
    )
    .unwrap();
    assert_eq!(offline_w1.scanned_message_count, 1);
    assert_eq!(offline_w1.status, HistoryScanStatus::Complete);

    // Explicit restart (resume = false) now sees all 28 messages!
    let restarted = scan_history_window(
        &acct,
        &peer_id,
        Some(0),
        10,
        false,
        None,
        Some(mgr.layout()),
        false,
        &server,
    )
    .unwrap();
    assert_eq!(restarted.status, HistoryScanStatus::Complete);
    assert_eq!(restarted.scanned_message_count, 28);

    // Pre-cancelled scan reports Partial immediately.
    let cancelled_flag = AtomicBool::new(true);
    mgr.clear_history_cache_for_peer(None, &peer_id).unwrap();
    let cancelled = scan_history_window(
        &acct,
        &peer_id,
        Some(0),
        5,
        false,
        Some(&cancelled_flag),
        Some(mgr.layout()),
        false,
        &server,
    )
    .unwrap();
    assert!(matches!(
        cancelled.status,
        HistoryScanStatus::Partial { .. }
    ));

    // Cold offline cache returns OfflineCacheMiss with zero transport calls.
    mgr.clear_history_cache_for_peer(None, &peer_id).unwrap();
    let calls_before_miss = server.recorded_calls().unwrap().len();
    assert!(matches!(
        scan_history_window(
            &acct,
            &peer_id,
            Some(20),
            5,
            true,
            None,
            Some(mgr.layout()),
            true,
            &server,
        ),
        Err(SpotCatalogError::OfflineCacheMiss)
    ));
    assert_eq!(server.recorded_calls().unwrap().len(), calls_before_miss);

    // Confirm ZERO document payloads were ever downloaded during history enumeration!
    let dl_calls = server
        .recorded_calls()
        .unwrap()
        .into_iter()
        .filter(|c| c.op == "download_document")
        .count();
    assert_eq!(
        dl_calls, 0,
        "history scanning must never download PNG payloads"
    );
}
