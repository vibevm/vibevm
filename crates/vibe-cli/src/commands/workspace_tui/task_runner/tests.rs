use super::*;
use crate::commands::tg_i18n::UiLang;
use ratatui_crossterm::crossterm::event::{KeyCode, KeyModifiers};
use std::time::Duration;
use vibe_registry::spot::{
    daemon::{TtyConfirmHandler, WriteOpKind, WriteOpSummary},
    progress::Phase,
};

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}
fn summary() -> WriteOpSummary {
    WriteOpSummary {
        kind: WriteOpKind::SendDocument,
        account_id: None,
        account_alias: Some("work".into()),
        peer_label: "Channel".into(),
        detail: "Send document".into(),
        detail_ru: None,
    }
}
fn challenge(
    pin: bool,
) -> (
    GatePrompt,
    std::thread::JoinHandle<Option<Option<String>>>,
    Arc<AtomicBool>,
) {
    let (tx, rx) = mpsc::sync_channel(1);
    let alive = Arc::new(AtomicBool::new(true));
    let bridge = GateBridge::new(tx, alive.clone());
    let worker = std::thread::spawn(move || bridge.confirm_challenge(&summary(), pin).unwrap());
    (
        rx.recv_timeout(Duration::from_secs(2)).unwrap(),
        worker,
        alive,
    )
}
#[test]
fn default_enter_and_escape_both_deny() {
    for code in [KeyCode::Enter, KeyCode::Esc] {
        let (mut prompt, worker, _) = challenge(false);
        assert!(!prompt.approve);
        assert!(prompt.key(key(code)));
        assert!(worker.join().unwrap().is_none());
    }
}
#[test]
fn explicit_approval_without_pin() {
    let (mut prompt, worker, _) = challenge(false);
    assert!(!prompt.key(key(KeyCode::Tab)));
    assert!(prompt.key(key(KeyCode::Enter)));
    assert_eq!(worker.join().unwrap(), Some(None));
}
#[test]
fn required_pin_is_masked_and_empty_pin_cannot_approve() {
    let (mut prompt, worker, _) = challenge(true);
    prompt.key(key(KeyCode::Tab));
    assert!(!prompt.key(key(KeyCode::Enter)));
    for c in "1234".chars() {
        prompt.key(key(KeyCode::Char(c)));
    }
    assert_eq!(prompt.masked_pin(), "••••");
    prompt.key(key(KeyCode::Backspace));
    assert_eq!(prompt.masked_pin(), "•••");
    assert!(prompt.key(key(KeyCode::Enter)));
    assert_eq!(worker.join().unwrap(), Some(Some("123".into())));
}
#[test]
fn typing_approval_words_is_not_consent() {
    let (mut prompt, worker, _) = challenge(false);
    for c in "yes".chars() {
        prompt.key(key(KeyCode::Char(c)));
    }
    assert!(!prompt.approve);
    assert!(prompt.key(key(KeyCode::Enter)));
    assert!(worker.join().unwrap().is_none());
}
#[test]
fn pin_is_not_returned_when_denied() {
    let (mut prompt, worker, _) = challenge(true);
    prompt.key(key(KeyCode::Char('7')));
    assert!(prompt.key(key(KeyCode::Esc)));
    assert!(worker.join().unwrap().is_none());
}
#[test]
fn every_disconnect_denies() {
    let (prompt, worker, _) = challenge(false);
    drop(prompt);
    assert!(worker.join().unwrap().is_none());
    let (prompt, worker, alive) = challenge(true);
    alive.store(false, Ordering::Release);
    assert!(worker.join().unwrap().is_none());
    drop(prompt);
    let (tx, rx) = mpsc::sync_channel(1);
    drop(rx);
    let bridge = GateBridge::new(tx, Arc::new(AtomicBool::new(true)));
    assert!(
        bridge
            .confirm_challenge(&summary(), false)
            .unwrap()
            .is_none()
    );
}
#[test]
fn progress_is_coalesced_and_flood_wait_counts_down() {
    let state = Arc::new(Mutex::new(TaskProgress::default()));
    let observer = progress::Observer(state.clone(), UiLang::En);
    for done in 0..10_000 {
        observer.spot(Phase::TransferProgress {
            upload: true,
            filename: "package.zip".into(),
            done,
            total: 10_000,
        });
    }
    assert_eq!(state.lock().unwrap().transfer, Some((9999, Some(10_000))));
    observer.spot(Phase::FloodWait { seconds: 30 });
    assert!(
        state
            .lock()
            .unwrap()
            .flood_seconds()
            .is_some_and(|s| s <= 30 && s > 0)
    );
    observer.spot(Phase::Daemon);
    assert!(state.lock().unwrap().flood_seconds().is_none());
}
#[test]
fn core_transfer_observer_updates_without_a_terminal() {
    let state = Arc::new(Mutex::new(TaskProgress::default()));
    let progress =
        vibe_core::progress::Progress::new(Arc::new(progress::Observer(state.clone(), UiLang::En)));
    let task = progress.task("Download package");
    task.set_progress(12, Some(20), "bytes");
    assert_eq!(state.lock().unwrap().transfer, Some((12, Some(20))));
    task.finish();
    assert!(state.lock().unwrap().transfer.is_none());
}
fn collect(runner: &mut TaskRunner) -> TaskResult {
    for _ in 0..200 {
        if let Some(result) = runner.poll() {
            return result;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("background task did not finish");
}
#[test]
fn background_sequence_collects_every_payload_and_keeps_partial_results_on_error() {
    let mut runner = TaskRunner::spawn("test".into(), UiLang::En, |ctx| {
        ctx.emit_json(&serde_json::json!({"step":1}))?;
        ctx.emit_json(&serde_json::json!({"step":2}))?;
        anyhow::bail!("stopped")
    });
    let result = collect(&mut runner);
    assert_eq!(result.payloads.len(), 2);
    assert_eq!(result.payloads[0]["step"], 1);
    assert_eq!(result.payloads[1]["step"], 2);
    assert!(result.error.is_some());
    assert!(runner.poll().is_none());
}
#[test]
fn context_observer_and_spot_scope_are_both_active_in_worker() {
    let mut runner = TaskRunner::spawn("test".into(), UiLang::En, |ctx| {
        assert!(ctx.progress().has_observer());
        vibe_registry::spot::progress::emit(Phase::TransferProgress {
            upload: false,
            filename: "file.zip".into(),
            done: 5,
            total: 10,
        });
        ctx.emit_json(&serde_json::json!({"ok":true}))
    });
    let result = collect(&mut runner);
    assert!(result.error.is_none());
    assert_eq!(runner.progress.transfer, Some((5, Some(10))));
}

#[test]
fn mouse_gate_requires_current_identity_and_pin_and_replies_only_once() {
    let (mut prompt, worker, _) = challenge(true);
    let id = prompt.id;
    assert!(!prompt.mouse_action(id.wrapping_add(1), true));
    assert!(!prompt.mouse_action(id, true));
    prompt.key(key(KeyCode::Char('4')));
    assert!(prompt.mouse_action(id, true));
    assert!(!prompt.mouse_action(id, true));
    assert_eq!(worker.join().unwrap(), Some(Some("4".into())));
    let (mut next, worker, _) = challenge(false);
    assert!(!next.mouse_action(id, true));
    assert!(next.mouse_action(next.id, false));
    assert_eq!(worker.join().unwrap(), None);
}

#[test]
fn gate_hits_are_exact_visible_labels_and_backdrop_blocks() {
    use crate::commands::tree::tui::{
        theme::Theme,
        ui::hit_map::{HitMap, HitTarget},
    };
    use ratatui_core::{buffer::Buffer, layout::Rect};
    let mut runner = TaskRunner::spawn("render".into(), UiLang::En, |_| Ok(()));
    let (prompt, worker, _) = challenge(false);
    let id = prompt.id;
    runner.gate = Some(prompt);
    for lang in [UiLang::En, UiLang::Ru] {
        let area = Rect::new(0, 0, 90, 24);
        let mut buf = Buffer::empty(area);
        let mut hits = HitMap::default();
        super::super::task_render::render_with_hits(
            area,
            &mut buf,
            &runner,
            &Theme::default(),
            lang,
            &mut hits,
        );
        assert_eq!(hits.hit(0, 0), Some(HitTarget::Block));
        let label = lang.tr("Yes, approve", "Да, разрешить");
        let mut found = false;
        for y in 0..area.height {
            for x in 0..area.width {
                if hits.hit(x, y)
                    == Some(HitTarget::WriteGate {
                        prompt: id,
                        approve: true,
                    })
                {
                    found = true;
                    assert!(label.contains(buf[(x, y)].symbol()));
                }
            }
        }
        assert!(found);
    }
    let area = Rect::new(0, 0, 6, 4);
    let mut buf = Buffer::empty(area);
    let mut hits = HitMap::default();
    super::super::task_render::render_with_hits(
        area,
        &mut buf,
        &runner,
        &Theme::default(),
        UiLang::En,
        &mut hits,
    );
    assert!(
        (0..area.height).all(|y| (0..area.width).all(|x| hits.hit(x, y) == Some(HitTarget::Block)))
    );
    drop(runner);
    assert!(worker.join().unwrap().is_none());
}
