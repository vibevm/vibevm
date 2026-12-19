#![deny(unsafe_code)]
use super::*;
use crate::commands::{tg_i18n::UiLang, tree::tui::theme::Theme};
use ratatui_core::{buffer::Buffer, layout::Rect};
fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}
fn snapshot() -> CacheSnapshot {
    CacheSnapshot {
        fingerprint: "review-1".into(),
        accounts: vec!["source".into(), "rescue".into()],
        existing_aliases: vec!["old".into()],
        repos: vec![CacheRepo {
            id: "repo-id".into(),
            label: "old".into(),
            account: "source".into(),
            total_bytes: 150,
            meta_bytes: 20,
            packages: vec![
                CachePackage {
                    group: "g".into(),
                    name: "ready".into(),
                    version: "1".into(),
                    content_sha256: "abc".into(),
                    archive_present: true,
                    archive_bytes: 100,
                    cover_present: true,
                    cover_bytes: 10,
                },
                CachePackage {
                    group: "g".into(),
                    name: "missing".into(),
                    version: "2".into(),
                    content_sha256: "def".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
    }
}
fn frame(ui: &CacheUi, lang: UiLang) -> String {
    let area = Rect::new(0, 0, 180, 32);
    let mut buffer = Buffer::empty(area);
    ui.draw(area, &mut buffer, &Theme::default(), lang);
    (0..area.height)
        .flat_map(|y| (0..area.width).map(move |x| (x, y)))
        .map(|p| buffer[p].symbol())
        .collect()
}
#[test]
fn bilingual_inspector_and_restore_form() {
    let mut ui = CacheUi::new(snapshot());
    for (lang, title, status) in [
        (UiLang::En, "Local Cache", "Missing"),
        (UiLang::Ru, "Локальный кэш", "Отсутствует"),
    ] {
        let text = frame(&ui, lang);
        assert!(text.contains(title));
        assert!(text.contains(status));
        assert!(text.contains("g/ready"));
    }
    ui.handle(key(KeyCode::Char('R')));
    assert!(frame(&ui, UiLang::En).contains("Restore / Migrate Repository"));
    assert!(frame(&ui, UiLang::Ru).contains("Восстановление / перенос"));
    assert_eq!(ui.handle(key(KeyCode::Esc)), CacheOutcome::None);
    assert_eq!(ui.handle(key(KeyCode::Esc)), CacheOutcome::Close);
}
#[test]
fn individual_selection_exact_plan_and_safe_default() {
    let mut ui = CacheUi::new(snapshot());
    ui.handle(key(KeyCode::Tab));
    ui.handle(key(KeyCode::Char(' ')));
    ui.handle(key(KeyCode::Char('d')));
    assert!(frame(&ui, UiLang::En).contains("DANGER ZONE"));
    assert_eq!(ui.handle(key(KeyCode::Enter)), CacheOutcome::None);
    assert!(ui.review.is_none());
    ui.handle(key(KeyCode::Char('d')));
    ui.handle(key(KeyCode::Right));
    let mut repeated = key(KeyCode::Enter);
    repeated.kind = KeyEventKind::Repeat;
    assert_eq!(ui.handle(repeated), CacheOutcome::None);
    assert_eq!(ui.handle(key(KeyCode::Char(' '))), CacheOutcome::None);
    let CacheOutcome::Prune(plan) = ui.handle(key(KeyCode::Enter)) else {
        panic!("expected exact prune plan")
    };
    assert_eq!(plan.bytes, 110);
    assert_eq!(plan.fingerprint, "review-1");
    assert_eq!(
        plan.targets,
        vec![PruneTarget::Package {
            repo_id: "repo-id".into(),
            group: "g".into(),
            name: "ready".into(),
            version: "1".into(),
            content_sha256: "abc".into()
        }]
    );
}
#[test]
fn refresh_invalidates_review_and_selection() {
    let mut ui = CacheUi::new(snapshot());
    ui.handle(key(KeyCode::Char('a')));
    ui.handle(key(KeyCode::Char('d')));
    let mut updated = snapshot();
    updated.fingerprint = "review-2".into();
    ui.replace_snapshot(updated);
    assert!(ui.review.is_none());
    assert!(ui.plan().0.targets.is_empty());
    assert_eq!(ui.handle(key(KeyCode::Enter)), CacheOutcome::None);
}
#[test]
fn repo_selection_deduplicates_packages_and_package_toggle_narrows() {
    let mut ui = CacheUi::new(snapshot());
    ui.handle(key(KeyCode::Tab));
    ui.handle(key(KeyCode::Char('a')));
    ui.handle(key(KeyCode::Tab));
    ui.handle(key(KeyCode::Char('a')));
    assert_eq!(ui.plan().0.targets.len(), 1);
    assert_eq!(ui.plan().0.bytes, 150);
    ui.handle(key(KeyCode::Tab));
    ui.handle(key(KeyCode::Char(' ')));
    assert!(ui.repos.is_empty());
    assert_eq!(ui.plan().0.targets.len(), 1);
    ui.handle(key(KeyCode::Char('u')));
    assert!(ui.plan().0.targets.is_empty());
}
#[test]
fn restore_any_account_including_same_requires_explicit_ok_and_partial_consent() {
    for target in [0, 1] {
        let mut ui = CacheUi::new(snapshot());
        ui.handle(key(KeyCode::Char('R')));
        let wizard = ui.wizard.as_mut().unwrap();
        wizard.alias = "backup".into();
        wizard.title = "Backup".into();
        wizard.account = target;
        wizard.focus = 1;
        assert_eq!(ui.handle(key(KeyCode::Enter)), CacheOutcome::None);
        ui.wizard.as_mut().unwrap().focus = 9;
        assert_eq!(ui.handle(key(KeyCode::Enter)), CacheOutcome::None);
        let w = ui.wizard.as_mut().unwrap();
        w.partial = true;
        let CacheOutcome::Restore(request) = ui.handle(key(KeyCode::Enter)) else {
            panic!("expected restore")
        };
        assert_eq!(request.target_account, snapshot().accounts[target]);
        assert_eq!(request.new_alias, "backup");
        assert!(request.allow_partial);
    }
}
#[test]
fn aliases_empty_accounts_and_public_handle_validate() {
    let mut snap = snapshot();
    let mut w = restore::Wizard::new(0);
    w.alias = "old".into();
    w.title = "Title".into();
    w.partial = true;
    w.focus = 9;
    assert_eq!(w.handle(key(KeyCode::Enter), &snap), CacheOutcome::None);
    w.alias = "new".into();
    w.kind = ChatKind::PublicChannel;
    assert_eq!(w.handle(key(KeyCode::Enter), &snap), CacheOutcome::None);
    w.handle = "@public_repo".into();
    assert!(matches!(
        w.handle(key(KeyCode::Enter), &snap),
        CacheOutcome::Restore(_)
    ));
    snap.accounts.clear();
    assert_eq!(w.handle(key(KeyCode::Enter), &snap), CacheOutcome::None);
}
#[test]
fn empty_and_small_render_and_repeat_never_mutate() {
    let mut ui = CacheUi::new(CacheSnapshot::default());
    let mut repeat = key(KeyCode::Char('R'));
    repeat.kind = KeyEventKind::Repeat;
    ui.handle(repeat);
    assert!(ui.wizard.is_none());
    for width in 0..15 {
        for height in 0..8 {
            let area = Rect::new(0, 0, width, height);
            ui.draw(
                area,
                &mut Buffer::empty(area),
                &Theme::default(),
                UiLang::Ru,
            );
        }
    }
}

#[test]
fn mouse_selection_and_modal_focus_cannot_submit_mutations() {
    let mut ui = CacheUi::new(snapshot());
    assert!(ui.mouse_select(11, 1));
    assert_eq!(ui.package, 1);
    assert!(!ui.mouse_select(11, 9));
    assert!(!ui.mouse_select(12, 0));
    ui.handle(key(KeyCode::Char(' ')));
    ui.handle(key(KeyCode::Char('d')));
    assert!(ui.review.is_some());
    assert!(!ui.mouse_select(10, 0));
    assert!(ui.mouse_select(17, 1));
    assert!(ui.review.as_ref().unwrap().danger.confirmed_selected);
    assert!(ui.review.is_some());
    ui.handle(key(KeyCode::Esc));
    ui.handle(key(KeyCode::Char('R')));
    assert!(ui.mouse_select(16, 9));
    assert_eq!(ui.wizard.as_ref().unwrap().focus, 9);
    assert!(!ui.mouse_select(11, 0));
    assert!(ui.wizard.is_some());
}

#[test]
fn cache_t0_controls_bind_only_visible_actions_to_the_live_prompt() {
    use crate::commands::tree::tui::{
        theme::{PaletteName, Tier},
        ui::hit_map::{HitMap, HitTarget},
    };
    let mut ui = CacheUi::new(snapshot());
    let area = Rect::new(0, 0, 120, 28);
    let mut buf = Buffer::empty(area);
    let mut hits = HitMap::default();
    let theme = Theme::new(PaletteName::MisanthropicDark, Tier::T0);
    ui.handle(key(KeyCode::Char(' ')));
    ui.handle(key(KeyCode::Char('d')));
    ui.draw_with_hits(area, &mut buf, &theme, UiLang::En, &mut hits);
    let prompt = ui.review.as_ref().unwrap().danger.prompt_id();
    assert!(buf.content().iter().all(|c| c.symbol().is_ascii()));
    let [cancel, delete] = [false, true].map(|approve| {
        area.positions()
            .find(|p| hits.hit(p.x, p.y) == Some(HitTarget::Danger { prompt, approve }))
            .unwrap()
    });
    assert!(cancel.x < delete.x);
    assert_eq!(hits.hit(delete.x - 1, delete.y), Some(HitTarget::Block));
    ui.handle(key(KeyCode::Esc));
    ui.handle(key(KeyCode::Char('R')));
    hits.clear();
    ui.draw_with_hits(area, &mut buf, &theme, UiLang::Ru, &mut hits);
    let text = buf.content().iter().map(|c| c.symbol()).collect::<String>();
    assert!(text.contains("Есть пропуски"));
    assert!(!text.contains("Enter:"));
    assert!(
        area.positions()
            .all(|p| hits.hit(p.x, p.y) != Some(HitTarget::Row { pane: 16, index: 9 }))
    );
}
