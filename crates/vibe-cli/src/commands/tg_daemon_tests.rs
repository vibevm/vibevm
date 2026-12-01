//! Confirmation bridge scopes never leak between embedded invocations.
use super::*;

#[test]
fn all_ssh_indicators_are_detected_without_os_gating() {
    assert!(!remote_ssh_with(|_| false));
    for indicator in ["SSH_CONNECTION", "SSH_TTY", "SSH_CLIENT"] {
        assert!(remote_ssh_with(|name| name == indicator));
    }
    assert!(!remote_ssh_with(|name| name == "DISPLAY"));
}

struct Answer(Option<Option<String>>);
impl TtyConfirmHandler for Answer {
    fn confirm_challenge(
        &self,
        _: &WriteOpSummary,
        _: bool,
    ) -> Result<Option<Option<String>>, TelegramError> {
        Ok(self.0.clone())
    }
}
fn summary() -> WriteOpSummary {
    WriteOpSummary {
        kind: WriteOpKind::SendDocument,
        account_id: None,
        account_alias: Some("work".into()),
        peer_label: "Channel".into(),
        detail: "document".into(),
        detail_ru: None,
    }
}
#[test]
fn nested_handler_scope_restores_approve_deny_and_pin() {
    assert!(!has_confirm_handler());
    let outer = with_confirm_handler(Arc::new(Answer(Some(None))));
    assert!(has_confirm_handler());
    assert_eq!(
        confirm_handler()
            .confirm_challenge(&summary(), false)
            .unwrap(),
        Some(None)
    );
    {
        let _inner = with_confirm_handler(Arc::new(Answer(None)));
        assert_eq!(
            confirm_handler()
                .confirm_challenge(&summary(), false)
                .unwrap(),
            None
        );
    }
    {
        let _pin = with_confirm_handler(Arc::new(Answer(Some(Some("test-pin".into())))));
        assert_eq!(
            confirm_handler()
                .confirm_challenge(&summary(), true)
                .unwrap(),
            Some(Some("test-pin".into()))
        );
    }
    assert_eq!(
        confirm_handler()
            .confirm_challenge(&summary(), false)
            .unwrap(),
        Some(None)
    );
    drop(outer);
    assert!(!has_confirm_handler());
}
#[test]
fn custom_handler_is_thread_local_and_makes_json_dispatch_attended() {
    let ctx = output::Context::from_flags(false, true, None, false, crate::cli::AgentModeArg::Auto);
    assert!(!attended(&ctx));
    let _guard = with_confirm_handler(Arc::new(Answer(None)));
    assert!(attended(&ctx));
    assert!(!std::thread::spawn(has_confirm_handler).join().unwrap());
}
#[test]
fn unwind_restores_previous_handler_and_options() {
    let result = std::panic::catch_unwind(|| {
        let _handler = with_confirm_handler(Arc::new(Answer(None)));
        let _options = options(true, true);
        panic!("scope test");
    });
    assert!(result.is_err());
    assert!(!has_confirm_handler());
    assert_eq!(OPTIONS.get(), (false, false));
}
#[test]
fn stopped_status_is_a_captured_json_document_without_starting_daemon() {
    let root = tempfile::tempdir().unwrap();
    let sink = Arc::new(std::sync::Mutex::new(Vec::new()));
    let ctx = output::Context::from_flags(false, true, None, false, crate::cli::AgentModeArg::Auto)
        .with_json_sink(sink.clone());
    ctx.emit_json(&status(root.path()).unwrap()).unwrap();
    assert_eq!(
        sink.lock().unwrap().as_slice(),
        &[serde_json::json!({"running": false})]
    );
}
