use super::*;
use crate::commands::{tg_i18n::UiLang, tree::tui::theme::Theme};
use ratatui_core::{buffer::Buffer, layout::Rect};
use vibe_core::{
    manifest::RegistrySection,
    spot::{SpotEndpointDecl, SpotRegistryConfig},
};

fn repo(kind: RepoKind, tracker: &str) -> RepoEntry {
    let mut repo = super::super::profile_nav_fixture(false).repos.remove(0);
    repo.kind = kind;
    repo.registry = Some(RegistrySection::new_spot(
        "demo",
        SpotRegistryConfig {
            carrier: None,
            registry: SpotEndpointDecl {
                r#type: Some(SpotTransportKind::Telegram),
                url: Some("https://t.me/+private-invite".into()),
            },
            data: Some(SpotEndpointDecl {
                r#type: Some(SpotTransportKind::Torrent),
                url: Some(tracker.into()),
            }),
            depth: None,
            account: None,
            repo_id: None,
            key_ref: None,
        },
    ));
    repo
}

#[test]
fn torrent_badges_preserve_each_repository_mode_and_telegram_default() {
    for (kind, badge) in [
        (RepoKind::SpotRaw, "spot:raw"),
        (RepoKind::SpotPlain, "spot:plain"),
        (RepoKind::SpotEncrypted, "spot:enc"),
    ] {
        let mut repo = repo(kind, "https://example.test/announce");
        assert_eq!(repo.badges(), format!("{badge} tg+bt"));
        repo.registry.as_mut().unwrap().spot.as_mut().unwrap().data = None;
        assert_eq!(repo.badges(), format!("{badge} tg+tg"));
    }
    let repo = super::super::profile_nav_fixture(false).repos.remove(0);
    assert_eq!(repo.badges(), "local");
}

#[test]
fn torrent_repository_list_and_card_show_badges_and_only_safe_tracker() {
    for lang in [UiLang::En, UiLang::Ru] {
        for (tracker, shown) in [
            (
                "https://example.test/announce",
                "https://example.test/announce",
            ),
            (
                "https://user:private-password@example.test/announce?token=private-value",
                "[redacted tracker]",
            ),
            (
                "https://example.test/private-passkey/announce",
                "[redacted tracker]",
            ),
        ] {
            let repo = repo(RepoKind::SpotEncrypted, tracker);
            let mut state = super::super::profile_nav_fixture(false);
            state.repos[0] = repo.clone();
            let area = Rect::new(0, 0, 140, 32);
            let mut buf = Buffer::empty(area);
            super::super::render::draw(&mut state, area, &mut buf, &Theme::default(), lang);
            let text: String = buf.content.iter().map(|c| c.symbol()).collect();
            assert!(text.contains("tg+bt"));
            assert!(!text.contains("private-"));
            let card = super::super::repo_card::RepoCard::new(
                repo,
                super::super::actions::ActionTarget::default(),
                None,
            );
            let mut buf = Buffer::empty(area);
            super::super::repo_card_render::draw(&card, area, &mut buf, &Theme::default(), lang);
            let text: String = buf.content.iter().map(|c| c.symbol()).collect();
            assert!(text.contains("spot:enc tg+bt"));
            assert!(text.contains(shown));
            assert!(!text.contains("private-"));
        }
    }
}
