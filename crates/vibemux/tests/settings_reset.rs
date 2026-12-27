#![deny(unsafe_code)]
use ratatui_core::{buffer::Buffer, layout::Rect};
use vibe_tui_kit::{UiLang, UiTier, collision::Terminal, widgets::RibbonMode};
use vibemux::{
    input::{KeyCode as K, KeyEvent, LeaderKey},
    shell::workflows::settings::{
        Appearance, DockMode, Preview, Setting, Settings, SettingsIntent,
    },
};
fn fixture() -> Settings {
    Settings::new(
        Preview {
            ribbon: RibbonMode::Expanded,
            dock: DockMode::Hide,
            leader: LeaderKey::F12,
            reduce_motion: true,
            tier: UiTier::T3,
            mouse: false,
            slim: false,
            broadcast: true,
            theme: Appearance::Light,
        },
        Terminal::default(),
    )
}
#[test]
fn delete_opens_cancel_focused() {
    let mut s = fixture();
    assert!(s.reset_key(KeyEvent::from(K::Delete)).is_none());
    assert_eq!(s.confirm_reset, Some(Setting::Leader));
    assert!(!s.confirm_yes);
    assert_eq!(s.draft.leader, LeaderKey::F12);
}
#[test]
fn enter_and_escape_cancel_without_reset() {
    for k in [K::Enter, K::Esc] {
        let mut s = fixture();
        let original = s.draft;
        s.reset_key(KeyEvent::from(K::Delete));
        s.reset_key(KeyEvent::from(k));
        assert!(s.confirm_reset.is_none());
        assert_eq!(s.draft, original);
    }
}
#[test]
fn tab_enter_resets_only_named_setting() {
    let mut s = fixture();
    let original = s.draft;
    for k in [K::Delete, K::Tab] {
        s.reset_key(KeyEvent::from(k));
    }
    assert!(s.confirm_yes);
    assert!(matches!(
        s.reset_key(KeyEvent::from(K::Enter)),
        Some(SettingsIntent::Preview(Setting::Leader, _))
    ));
    assert!(s.confirm_reset.is_none());
    assert_eq!(
        s.draft,
        Preview {
            leader: LeaderKey::CtrlB,
            ..original
        }
    );
}
#[test]
fn selected_leader_only() {
    let mut s = fixture();
    assert!(s.receipt(LeaderKey::F12.key()));
    s.activate(Setting::Leader);
    assert!(!s.receipt(LeaderKey::F12.key()));
    assert!(s.receipt(LeaderKey::CtrlB.key()));
}
#[test]
fn reset_confirmation_renders_language_and_ascii() {
    for l in [UiLang::Ru, UiLang::En] {
        for tier in [UiTier::T0, UiTier::T3] {
            for (w, h) in [(120, 36), (64, 24)] {
                let mut s = fixture();
                s.draft.tier = tier;
                s.reset_key(KeyEvent::from(K::Delete));
                let mut b = Buffer::empty(Rect::new(0, 0, w, h));
                s.page(l, "", &[], b.area, &mut b);
                let text: String = b.content.iter().map(|c| c.symbol()).collect();
                for needle in [
                    l.tr("Reset setting?", "Сбросить настройку?"),
                    "F12 -> Ctrl+B",
                    l.tr("Cancel", "Отмена"),
                ] {
                    assert!(text.contains(needle), "{text}");
                }
            }
        }
    }
}
