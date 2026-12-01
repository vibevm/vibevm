use super::*;
use crate::commands::workspace_tui::repos::{data::RepoKind, profile_nav_fixture};
fn card() -> RepoCard {
    let state = profile_nav_fixture(false);
    let mut repo = state.repos[0].clone();
    repo.kind = RepoKind::SpotPlain;
    repo.source_scope = "user".into();
    RepoCard::new(
        repo,
        ActionTarget {
            repo: "one".into(),
            is_spot: true,
            enabled: true,
            scope: "user".into(),
            registry_identity: Some("pinned".into()),
            ..Default::default()
        },
        Some(2),
    )
}
fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}
#[test]
fn no_op_and_exact_changed_fields() {
    let mut c = card();
    assert!(c.batch().unwrap().is_empty());
    c.fields.title = "Updated".into();
    c.fields.enabled = false;
    let batch = c.batch().unwrap();
    assert_eq!(batch.len(), 2);
    let (_, values) = batch[0].parts();
    assert_eq!(values.values.len(), 1);
    assert_eq!(values.values["title"], "Updated");
    assert_eq!(values.target.registry_identity.as_deref(), Some("pinned"));
    assert!(matches!(batch[1], PendingAction::Toggle(_)));
}
#[test]
fn save_requires_explicit_review_and_confirm_never_enter() {
    let mut c = card();
    c.handle(key(KeyCode::Char('e')));
    c.handle(key(KeyCode::Char('A')));
    assert!(matches!(
        c.handle(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL)),
        Event::Keep
    ));
    assert!(c.mode == Mode::Confirm);
    assert!(matches!(c.handle(key(KeyCode::Enter)), Event::Keep));
    assert!(matches!(c.handle(key(KeyCode::Char('y'))), Event::Save(_)));
    assert!(c.mode == Mode::Saving);
}
#[test]
fn dirty_close_and_backdrop_cannot_discard() {
    let mut c = card();
    c.mode = Mode::Edit;
    c.fields.about = "Changed".into();
    assert!(!c.dismissible());
    assert!(matches!(c.handle(key(KeyCode::Esc)), Event::Keep));
    assert!(c.mode == Mode::Discard);
    c.handle(key(KeyCode::Char('n')));
    assert!(c.dirty());
    assert!(c.mode == Mode::Edit);
    c.handle(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::CONTROL));
    assert!(matches!(c.handle(key(KeyCode::Char('y'))), Event::Close));
}
#[test]
fn explicit_about_clear_is_preserved_and_invalid_depth_rejected() {
    let mut c = card();
    c.original.about = "Old description".into();
    let batch = c.batch().unwrap();
    assert_eq!(batch[0].parts().1.values["about"], "");
    c.fields.depth = "-1".into();
    assert!(c.batch().is_none());
}
#[test]
fn failed_batch_cannot_retry_and_late_cache_cannot_overwrite_edits() {
    let mut c = card();
    c.mode = Mode::Edit;
    c.fields.title = "User title".into();
    let snapshot = super::super::repo_card_data::Snapshot {
        accounts: vec!["default".into(), "second".into()],
        title: Some("Cached title".into()),
        about: Some("Cached description".into()),
        generation: Some(7),
        packages: Some(3),
        bytes: Some(1024),
    };
    snapshot.apply(&mut c);
    assert_eq!(c.fields.title, "User title");
    assert_eq!(c.fields.about, "Cached description");
    c.failed = true;
    assert!(matches!(
        c.handle(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL)),
        Event::Keep
    ));
    assert!(c.mode == Mode::Edit);
}
#[test]
fn narrow_buttons_and_render_stay_inside_modal() {
    use crate::commands::{tg_i18n::UiLang, tree::tui::theme::Theme};
    use ratatui_core::{buffer::Buffer, layout::Rect};
    for (w, h) in [(80, 24), (160, 40), (20, 6), (0, 0)] {
        let area = Rect::new(0, 0, w, h);
        let mut buffer = Buffer::empty(area);
        let c = card();
        super::super::repo_card_render::draw(&c, area, &mut buffer, &Theme::default(), UiLang::En);
        for (rect, _, _) in super::super::repo_card_render::buttons(&c, area, UiLang::En) {
            assert!(rect.right() <= area.right());
            assert!(rect.bottom() <= area.bottom());
        }
    }
}
