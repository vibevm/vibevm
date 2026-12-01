use super::*;
use crate::commands::tg_i18n::UiLang;

fn row(name: &str, version: &str, repo: &str) -> PackageRow {
    PackageRow {
        group: "org.test".into(),
        name: name.into(),
        version: version.into(),
        kind: "module".into(),
        description: String::new(),
        content_sha256: Some("a".repeat(64)),
        post_msg_id: None,
        repo: repo.into(),
    }
}
fn entry(alias: &str, kind: RepoKind, rows: Vec<PackageRow>) -> IndexedRepo {
    let manifest = vibe_core::manifest::Manifest::parse_str(&format!(
        "[project]\nname='fixture'\nversion='1.0.0'\n[[registry]]\nname = '{alias}'\nurl = 'https://example.test/{alias}'\n"
    ))
    .unwrap();
    IndexedRepo {
        repo: RepoEntry {
            name: alias.into(),
            kind,
            enabled: true,
            channel_or_source: String::new(),
            account: Some("default".into()),
            account_id: Some("account-1".into()),
            depth: None,
            repo_id: Some(alias.into()),
            peer_id: Some(format!("peer-{alias}")),
            source_scope: "global".into(),
            registry: manifest.registries.into_iter().next(),
            root: PathBuf::new(),
        },
        rows,
    }
}
fn mode() -> CherryPick {
    CherryPick {
        entries: vec![
            entry(
                "source",
                RepoKind::SpotPlain,
                vec![
                    row("same", "1.0.0", "source"),
                    row("update", "1.10.0", "source"),
                    row("new", "1.0.0", "source"),
                ],
            ),
            entry(
                "target",
                RepoKind::SpotEncrypted,
                vec![
                    row("same", "1.0.0", "target"),
                    row("update", "1.9.0", "target"),
                ],
            ),
        ],
        panes: [
            TransferPane::default(),
            TransferPane {
                repo: 1,
                ..Default::default()
            },
        ],
        active: 0,
        review: None,
        notice: String::new(),
    }
}
fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}
#[test]
fn badges_numeric_versions_missing_filter_and_rapid_marking() {
    let mut m = mode();
    let other = &m.entries[1].rows;
    assert!(matches!(diff(&m.entries[0].rows[0], other), Diff::Same));
    assert!(matches!(diff(&m.entries[0].rows[1], other), Diff::Update));
    assert!(matches!(diff(&m.entries[0].rows[2], other), Diff::New));
    assert!(matches!(diff(&other[1], &m.entries[0].rows), Diff::Older));
    let _ = m.key(key(KeyCode::Char('n')), false);
    assert_eq!(m.visible(0).len(), 2);
    let _ = m.key(key(KeyCode::Char(' ')), false);
    assert_eq!(m.panes[0].cursor, 1);
    assert!(m.panes[0].marked.contains("org.test/update@1.10.0"));
    let _ = m.key(key(KeyCode::Char('a')), false);
    assert_eq!(m.panes[0].marked.len(), 2);
    let _ = m.key(key(KeyCode::Char('u')), false);
    assert!(m.panes[0].marked.is_empty());
}
#[test]
fn only_explicit_copy_now_dispatches_exact_selection() {
    let mut m = mode();
    m.panes[0].cursor = 2;
    assert!(m.key(key(KeyCode::F(5)), false).is_none());
    assert!(!m.review.as_ref().unwrap().copy_focused);
    assert!(m.key(key(KeyCode::Enter), false).is_none());
    assert!(m.review.is_none());
    let _ = m.key(key(KeyCode::F(5)), false);
    let _ = m.key(key(KeyCode::Tab), false);
    let plan = m.key(key(KeyCode::Enter), false).unwrap();
    assert_eq!(
        plan.args(),
        vec![
            "registry",
            "spot",
            "copy",
            "source",
            "target",
            "org.test/new@1.0.0",
            "--json"
        ]
    );
    assert_eq!(plan.packages[0].content_sha256, Some("a".repeat(64)));
    assert!(!plan.packages[0].target_exists);
}
#[test]
fn repeats_release_and_changed_source_or_target_cannot_approve() {
    let mut m = mode();
    m.panes[0].cursor = 2;
    let _ = m.key(key(KeyCode::F(5)), false);
    let _ = m.key(key(KeyCode::Tab), false);
    let mut repeat = key(KeyCode::Enter);
    repeat.kind = KeyEventKind::Repeat;
    assert!(m.key(repeat, false).is_none());
    repeat.kind = KeyEventKind::Release;
    assert!(m.key(repeat, false).is_none());
    m.entries[1].rows.push(row("new", "1.0.0", "target"));
    assert!(m.key(key(KeyCode::Enter), false).is_none());
    m.entries[1].rows.pop();
    let _ = m.key(key(KeyCode::F(5)), false);
    let _ = m.key(key(KeyCode::Tab), false);
    m.entries[0].rows[2].content_sha256 = Some("b".repeat(64));
    assert!(m.key(key(KeyCode::Enter), false).is_none());
}
#[test]
fn reverse_requires_writable_spot_and_same_endpoint_is_rejected() {
    let mut m = mode();
    let _ = m.key(key(KeyCode::Tab), false);
    assert_eq!(m.plan(false).unwrap().target.alias, "source");
    m.entries[0].repo.kind = RepoKind::Local;
    assert!(m.plan(false).is_none());
    m.active = 0;
    assert!(m.plan(false).is_some());
    m.entries[0].repo = m.entries[1].repo.clone();
    assert!(m.plan(false).is_none());
}
#[test]
fn conflict_options_pin_original_target_digest() {
    let mut m = mode();
    let _ = m.key(key(KeyCode::F(5)), false);
    let _ = m.key(key(KeyCode::Char('r')), false);
    let _ = m.key(key(KeyCode::Char('d')), false);
    let _ = m.key(key(KeyCode::Tab), false);
    let plan = m.key(key(KeyCode::Enter), false).unwrap();
    assert!(plan.replace && plan.delete_old);
    assert!(plan.packages[0].target_exists);
    assert_eq!(plan.packages[0].target_content_sha256, Some("a".repeat(64)));
}
#[test]
fn f5_captures_navigation_and_escape_returns_to_repositories() {
    let m = mode();
    let mut s = ReposState::synthetic(
        m.entries.iter().map(|e| e.repo.clone()).collect(),
        m.entries
            .iter()
            .map(|e| (e.repo.name.clone(), e.rows.clone()))
            .collect(),
    );
    s.handle(key(KeyCode::F(5)), UiLang::En);
    assert!(s.captures_keys());
    assert_eq!(s.cherry_pick.as_ref().unwrap().panes[1].repo, 1);
    s.handle(key(KeyCode::Esc), UiLang::En);
    assert!(s.cherry_pick.is_none());
}
#[test]
fn scope_account_and_target_digest_drift_expire_review() {
    for change in 0..3 {
        let mut m = mode();
        let _ = m.key(key(KeyCode::F(5)), false);
        let _ = m.key(key(KeyCode::Char('r')), false);
        let _ = m.key(key(KeyCode::Tab), false);
        match change {
            0 => m.entries[0].repo.source_scope = "project".into(),
            1 => m.entries[1].repo.account_id = Some("other-account".into()),
            _ => m.entries[1].rows[0].content_sha256 = Some("b".repeat(64)),
        }
        assert!(m.key(key(KeyCode::Enter), false).is_none());
    }
}
#[test]
fn search_repo_cycle_menu_entry_and_unbound_digest() {
    let mut m = mode();
    let _ = m.key(key(KeyCode::Char('/')), false);
    for c in "new".chars() {
        let _ = m.key(key(KeyCode::Char(c)), false);
    }
    assert_eq!(m.visible(0).len(), 1);
    let _ = m.key(key(KeyCode::Enter), false);
    let _ = m.key(key(KeyCode::Char(']')), false);
    assert_eq!(m.panes[0].repo, 1);
    assert!(m.panes[0].marked.is_empty());
    m.panes[0].repo = 0;
    m.entries[0].rows[0].content_sha256 = None;
    assert!(m.plan(false).is_none());
    let mut s = ReposState::synthetic(vec![], vec![]);
    s.menu_selection = Some(super::super::actions::ActionKind::ALL.len());
    s.handle(key(KeyCode::Enter), UiLang::En);
    assert!(s.cherry_pick.is_some());
}
#[test]
fn snapshot_review_draw_is_read_only_and_hides_credentials() {
    let mut m = mode();
    m.entries[0].repo.name = "token=private".into();
    m.panes[0].cursor = 2;
    let _ = m.key(key(KeyCode::F(5)), false);
    let before = m.review.as_ref().unwrap().plan.clone();
    let area = ratatui_core::layout::Rect::new(0, 0, 100, 30);
    let mut buf = ratatui_core::buffer::Buffer::empty(area);
    super::super::cherry_pick_render::draw(
        &m,
        area,
        &mut buf,
        &crate::commands::tree::tui::theme::Theme::default(),
        UiLang::En,
    );
    assert_eq!(m.review.as_ref().unwrap().plan, before);
    let text: String = buf.content.iter().map(|cell| cell.symbol()).collect();
    assert!(!text.contains("private"));
    assert!(text.contains("Copy Now"));
}

#[test]
fn mouse_review_focus_never_executes_copy_or_bypasses_modal() {
    let mut m = mode();
    assert!(m.mouse_select(12, 2));
    assert_eq!(m.panes[0].cursor, 2);
    assert!(!m.mouse_select(13, 9));
    assert!(m.mouse_focus(12));
    assert!(m.key(key(KeyCode::Enter), true).is_none());
    assert!(m.review.is_some());
    assert!(!m.mouse_select(12, 0));
    assert!(m.mouse_select(15, 1));
    assert!(m.review.as_ref().unwrap().copy_focused);
    assert!(m.review.is_some());
    assert!(m.mouse_select(15, 0));
    assert!(!m.review.as_ref().unwrap().copy_focused);
    assert!(!m.mouse_select(15, 2));
}
