use super::*;
use crate::commands::workspace_tui::repos::{
    actions::ActionKind, data::RepoKind, message_source::MessageMode,
};

fn card(root: &Path) -> PackageCard {
    let repo = RepoEntry {
        name: "demo".into(),
        kind: RepoKind::SpotRaw,
        enabled: true,
        channel_or_source: "Public channel".into(),
        account: Some("default".into()),
        account_id: None,
        depth: None,
        repo_id: None,
        peer_id: None,
        source_scope: "global".into(),
        registry: Some(vibe_core::manifest::RegistrySection::new(
            "demo",
            "file:///demo",
        )),
        root: root.into(),
    };
    let row = PackageRow {
        group: "org.demo".into(),
        name: "demo".into(),
        version: "1.0.0".into(),
        kind: "flow".into(),
        description: "# Demo\n\n**Caption**".into(),
        post_msg_id: None,
        content_sha256: Some("a".repeat(64)),
        repo: "demo".into(),
    };
    PackageCard::new(
        repo,
        row,
        ActionTarget {
            repo: "demo".into(),
            ..Default::default()
        },
        root.into(),
    )
}
fn key(card: &mut PackageCard, code: KeyCode) -> CardEvent {
    card.handle(KeyEvent::new(code, KeyModifiers::NONE), UiLang::En)
}
fn save(card: &mut PackageCard) -> CardEvent {
    card.focus = card.save_focus();
    key(card, KeyCode::Enter)
}
fn kinds(actions: &[PendingAction]) -> Vec<ActionKind> {
    actions.iter().map(|action| action.parts().0).collect()
}
fn manifest(root: &Path, version: &str) {
    std::fs::write(
        root.join("vibe.toml"),
        format!(
            "[package]\ngroup = 'org.demo'\nname = 'demo'\nversion = '{version}'\nkind = 'flow'\n"
        ),
    )
    .unwrap();
}

#[test]
fn exact_minimal_batches_and_exclusive_message_flags() {
    let root = tempfile::tempdir().unwrap();
    let mut c = card(root.path());
    assert!(c.build_batch(UiLang::En).unwrap().is_empty());
    c.message.text_buffer = "Новая подпись".into();
    let actions = c.build_batch(UiLang::En).unwrap();
    assert_eq!(kinds(&actions), [ActionKind::EditCaption]);
    assert_eq!(actions[0].parts().1.values["message"], "Новая подпись");
    assert!(!actions[0].parts().1.values.contains_key("message_file"));
    c.description = "Catalog summary".into();
    assert_eq!(
        kinds(&c.build_batch(UiLang::En).unwrap()),
        [ActionKind::EditCaption, ActionKind::UpdateMeta]
    );
    c.message.text_buffer = c.package.description.clone();
    assert_eq!(
        kinds(&c.build_batch(UiLang::En).unwrap()),
        [ActionKind::UpdateMeta]
    );
    assert_eq!(
        c.target().coordinate.as_deref(),
        Some("org.demo/demo@1.0.0")
    );
}

#[test]
fn replacement_validates_coordinate_and_preserves_independent_meta() {
    let root = tempfile::tempdir().unwrap();
    let mut c = card(root.path());
    c.replace = true;
    c.zip = true;
    c.delete_old = true;
    c.new_meta = true;
    manifest(root.path(), "9.0.0");
    assert!(c.build_batch(UiLang::En).is_err());
    assert!(c.replace && c.zip && c.delete_old);
    manifest(root.path(), "1.0.0");
    let actions = c.build_batch(UiLang::En).unwrap();
    assert_eq!(kinds(&actions), [ActionKind::Publish]);
    for flag in ["replace", "zip", "delete_old", "new_meta"] {
        assert_eq!(actions[0].parts().1.values[flag], "true");
    }
    c.message.text_buffer = "Archive caption".into();
    c.description = "Separate META description".into();
    let actions = c.build_batch(UiLang::En).unwrap();
    assert_eq!(
        kinds(&actions),
        [ActionKind::Publish, ActionKind::UpdateMeta]
    );
    assert_eq!(
        actions[1].parts().1.values["description"],
        "Separate META description"
    );
    assert!(!actions[0].parts().1.values.contains_key("description"));
}

#[test]
fn incompatible_zip_and_missing_images_keep_the_draft() {
    let root = tempfile::tempdir().unwrap();
    let mut c = card(root.path());
    c.repo.kind = RepoKind::SpotEncrypted;
    c.replace = true;
    c.zip = true;
    assert!(c.build_batch(UiLang::En).err().unwrap().contains("raw"));
    assert!(c.zip);
    c.zip = false;
    c.image = "missing.png".into();
    assert!(c.build_batch(UiLang::En).is_err());
    assert_eq!(c.image, "missing.png");
}

#[test]
fn safe_default_confirmation_and_dirty_exit_never_dispatch_implicitly() {
    let root = tempfile::tempdir().unwrap();
    let mut c = card(root.path());
    key(&mut c, KeyCode::Char('e'));
    assert!(c.editing);
    c.message.text_buffer = "Changed".into();
    assert!(matches!(save(&mut c), CardEvent::Keep));
    assert!(c.dialog == Some(Dialog::Save) && !c.confirm);
    assert!(matches!(key(&mut c, KeyCode::Enter), CardEvent::Keep));
    assert!(c.dialog.is_none());
    save(&mut c);
    key(&mut c, KeyCode::Left);
    let CardEvent::Save(actions) = key(&mut c, KeyCode::Enter) else {
        panic!("expected confirmed save");
    };
    assert_eq!(kinds(&actions), [ActionKind::EditCaption]);
    assert!(c.dirty()); // Runner failure must not lose the draft.
    key(&mut c, KeyCode::Esc);
    assert!(c.dialog == Some(Dialog::Discard) && !c.confirm);
    assert!(matches!(key(&mut c, KeyCode::Enter), CardEvent::Keep));
    key(&mut c, KeyCode::Esc);
    key(&mut c, KeyCode::Right);
    assert!(matches!(key(&mut c, KeyCode::Enter), CardEvent::Keep));
    assert!(!c.editing && c.discarded());
    assert!(matches!(key(&mut c, KeyCode::Esc), CardEvent::Close));
}

#[test]
fn inactive_message_buffer_is_preserved_and_protects_exit() {
    let root = tempfile::tempdir().unwrap();
    let mut c = card(root.path());
    c.message.file_path = "draft.md".into();
    c.message.mode = MessageMode::Text;
    assert!(!c.caption_changed());
    assert!(c.dirty());
    key(&mut c, KeyCode::Esc);
    assert!(c.dialog == Some(Dialog::Discard));
    assert_eq!(c.message.file_path, "draft.md");
}

#[test]
fn non_spot_and_project_spot_are_read_only() {
    let root = tempfile::tempdir().unwrap();
    for kind in [RepoKind::Git, RepoKind::Local, RepoKind::Embedded] {
        let mut c = card(root.path());
        c.repo.kind = kind;
        c.target.is_spot = false;
        key(&mut c, KeyCode::Char('e'));
        assert!(!c.editing);
        c.message.text_buffer = "Attempt".into();
        assert!(c.build_batch(UiLang::En).is_err());
    }
    let mut c = card(root.path());
    c.repo.source_scope = "project".into();
    key(&mut c, KeyCode::Char('e'));
    assert!(!c.editing);
    assert!(matches!(key(&mut c, KeyCode::Char('d')), CardEvent::Keep));
}

#[test]
fn caption_editor_uses_telegram_utf8_context_and_accepts_back_into_draft() {
    let root = tempfile::tempdir().unwrap();
    let mut c = card(root.path());
    key(&mut c, KeyCode::Char('e'));
    key(&mut c, KeyCode::Enter);
    assert!(c.message.editor_active());
    key(&mut c, KeyCode::Char('Ж'));
    c.handle(
        KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL),
        UiLang::En,
    );
    // Ctrl+S is consumed by the editor, not card confirmation.
    assert!(!c.message.editor_active());
    assert!(c.message.text_buffer.contains('Ж'));
    assert!(c.dialog.is_none());
}

#[test]
fn file_drafts_restore_only_on_edit_after_validation_without_text_payloads() {
    use crate::commands::workspace_tui::tui_store::packs::FileDraft;
    let root = tempfile::tempdir().unwrap();
    let caption = root.path().join("caption.md");
    std::fs::write(&caption, "private caption contents").unwrap();
    let mut c = card(root.path());
    c.set_draft(FileDraft {
        cover: Some(root.path().join("missing.png")),
        caption: Some(caption.clone()),
    });
    assert!(c.image.is_empty() && c.message.file_path.is_empty());
    assert!(!c.dirty());
    key(&mut c, KeyCode::Char('e'));
    assert!(c.image.is_empty());
    assert_eq!(c.message.mode, MessageMode::File);
    assert_eq!(Path::new(&c.message.file_path), caption);
    c.message.text_buffer = "private editor text".into();
    c.description = "private META description".into();
    let encoded = toml::to_string(&c.file_draft()).unwrap();
    for private in [
        "private caption contents",
        "private editor text",
        "private META description",
    ] {
        assert!(!encoded.contains(private));
    }
    let mut invalid = card(root.path());
    invalid.set_draft(FileDraft {
        cover: None,
        caption: Some(root.path().join("missing.md")),
    });
    key(&mut invalid, KeyCode::Char('e'));
    assert_eq!(invalid.message.mode, MessageMode::Text);
    assert!(invalid.message.file_path.is_empty());
}

#[test]
fn profile_renders_markdown_badges_cover_and_edit_state_in_both_languages() {
    let root = tempfile::tempdir().unwrap();
    for lang in [UiLang::En, UiLang::Ru] {
        let mut c = card(root.path());
        let area = Rect::new(0, 0, 112, 38);
        let mut buffer = Buffer::empty(area);
        c.draw(
            area,
            &mut buffer,
            &Theme::default(),
            lang,
            &super::super::preview::View::Empty,
        );
        let text: String = buffer.content.iter().map(|cell| cell.symbol()).collect();
        assert!(
            text.contains("org.demo/demo") && text.contains("1.0.0") && text.contains("spot:raw")
        );
        assert!(text.contains("Caption") && !text.contains("**Caption**"));
        assert!(text.contains(lang.tr("Preview", "Превью")));
        key(&mut c, KeyCode::Char('e'));
        c.draw(
            area,
            &mut buffer,
            &Theme::default(),
            lang,
            &super::super::preview::View::Empty,
        );
        let text: String = buffer.content.iter().map(|cell| cell.symbol()).collect();
        assert!(text.contains(lang.tr("EDIT MODE", "РЕДАКТИРОВАНИЕ")));
        assert!(text.contains(lang.tr("[ OK", "[ ОК")));
        assert!(text.contains(lang.tr("[ Cancel ]", "[ Отмена ]")));
    }
}

#[test]
fn card_fields_buttons_review_and_nested_escape_are_explicit() {
    let root = tempfile::tempdir().unwrap();
    let mut c = card(root.path());
    key(&mut c, KeyCode::Char('e'));
    c.focus = 1;
    key(&mut c, KeyCode::Enter);
    key(&mut c, KeyCode::Home);
    key(&mut c, KeyCode::Char('Ж'));
    assert!(c.description.starts_with('Ж'));
    assert!(matches!(key(&mut c, KeyCode::Esc), CardEvent::Keep));
    assert_eq!(c.description, c.package.description);
    assert!(c.editing && c.dialog.is_none());
    c.description = "Changed META".into();
    c.focus = 1;
    for _ in 0..2 {
        assert!(matches!(key(&mut c, KeyCode::Enter), CardEvent::Keep));
    }
    assert!(c.dialog.is_none());
    c.handle(
        KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL),
        UiLang::En,
    );
    assert!(c.dialog.is_none());
    save(&mut c);
    assert!(c.dialog == Some(Dialog::Save));
    key(&mut c, KeyCode::Esc);
    assert!(c.dialog.is_none() && c.editing);
    let mut repeat = KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE);
    repeat.kind = KeyEventKind::Repeat;
    c.handle(repeat, UiLang::En);
    assert!(c.dialog.is_none());
    c.focus = c.save_focus() + 1;
    key(&mut c, KeyCode::Enter);
    assert!(c.dialog == Some(Dialog::Discard));
    key(&mut c, KeyCode::Esc);
    assert!(c.editing && c.dialog.is_none());
    save(&mut c);
    key(&mut c, KeyCode::Tab);
    assert!(matches!(key(&mut c, KeyCode::Enter), CardEvent::Save(_)));
}

#[test]
fn escape_from_clean_card_edit_returns_to_view_before_close() {
    let root = tempfile::tempdir().unwrap();
    let mut c = card(root.path());
    key(&mut c, KeyCode::Char('e'));
    assert!(matches!(key(&mut c, KeyCode::Esc), CardEvent::Keep));
    assert!(c.in_view());
    assert!(matches!(key(&mut c, KeyCode::Esc), CardEvent::Close));
}
