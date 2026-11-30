//! Canonical locator migration and explicit, verified maintenance of existing chats.
use std::sync::Arc;
use vibe_registry::spot::{
    self,
    accounts::{AccountManager, LoginPrompt, SpotAccountError},
    catalog::SpotCatalogClient,
    manager::{init_spot_in_existing_chat, recover_head_pointer},
    peers::{JoinConsentPrompt, SpotPeerError},
    transport::{MockTelegramServer, PeerId, PeerKind, TelegramTransport},
};
struct Prompt;
impl LoginPrompt for Prompt {
    fn prompt_phone(&mut self) -> Result<Option<String>, SpotAccountError> {
        Ok(Some("+501".into()))
    }
    fn prompt_code(&mut self) -> Result<Option<String>, SpotAccountError> {
        Ok(Some("111".into()))
    }
    fn prompt_2fa_password(&mut self) -> Result<Option<String>, SpotAccountError> {
        Ok(None)
    }
}
impl JoinConsentPrompt for Prompt {
    fn confirm_join(&mut self, _: &str, _: PeerKind) -> Result<bool, SpotPeerError> {
        Ok(true)
    }
}
#[test]
fn short_locators_and_deep_links() {
    for locator in ["spot://telegram/repo", "spot-ref://telegram/repo"] {
        assert!(spot::is_spot_locator(locator));
        assert_eq!(spot::strip_spot_telegram_locator(locator), Some("repo"));
        assert_eq!(
            spot::infer_transport_kind(locator),
            Some(vibe_core::spot::SpotTransportKind::Telegram)
        );
    }
    assert_eq!(spot::spot_telegram_locator("repo"), "spot://telegram/repo");
    for (url, token) in [
        ("  https://t.me/team/  ", "spot-telegram-team"),
        ("https://t.me/team/42/", "spot-telegram-team-42"),
        ("tg://resolve?domain=team&post=42", "spot-telegram-team-42"),
        (
            "tg://resolve?post=42&thread=7&domain=team",
            "spot-telegram-team-7-42",
        ),
    ] {
        assert_eq!(
            spot::social::convert_to_social_telegram_link(url)
                .unwrap()
                .social_link,
            token
        );
    }
    for url in [
        "tg://resolve?domain=team&thread=1",
        "tg://resolve?domain=team&post=zero",
        "tg://resolve?domain=team&post=1&post=2",
        "tg://resolve?domain=share&post=1",
    ] {
        assert!(spot::social::convert_to_social_telegram_link(url).is_none());
    }
}
#[test]
fn init_verify_recover_preserves_chat() {
    let home = tempfile::tempdir().unwrap();
    let server = Arc::new(MockTelegramServer::new());
    server.add_user("u", "+501", "Demo", "111", None).unwrap();
    let m = AccountManager::from_settings_dir(home.path()).with_keyring(std::sync::Arc::new(
        vibe_registry::spot::accounts::FileMockOsKeyring::new(
            home.path().join("test-keyring.json"),
        ),
    ));
    let account = m
        .login_interactive(None, &mut Prompt, server.as_ref())
        .unwrap();
    let config = home.path().join("registry.toml");
    for (name, plain) in [("encrypted", false), ("plain", true)] {
        let id = PeerId(format!("peer_{name}"));
        server
            .seed_peer(
                id.clone(),
                PeerKind::PrivateChannel,
                "Chat",
                "Biography",
                None,
                "u",
                true,
            )
            .unwrap();
        server
            .set_channel_username(&account.session, &id, name)
            .unwrap();
        let link = format!("https://t.me/{name}");
        let entry = init_spot_in_existing_chat(
            &m,
            &account,
            &config,
            name,
            &link,
            plain,
            None,
            None,
            &mut Prompt,
            server.as_ref(),
        )
        .unwrap();
        let c = SpotCatalogClient::open(&entry, home.path(), server.clone(), false, None).unwrap();
        let head = c.resolve_head(None).unwrap();
        assert_eq!(head.snapshot.generation, 0);
        assert!(head.peer.about.starts_with("Biography"));
        assert!(
            init_spot_in_existing_chat(
                &m,
                &account,
                &config,
                "dup",
                &link,
                plain,
                None,
                None,
                &mut Prompt,
                server.as_ref()
            )
            .is_err()
        );
        server
            .edit_peer_about(&account.session, &id, "Biography\n[vibe-spot:v1 broken]")
            .unwrap();
        assert_eq!(recover_head_pointer(&c, server.as_ref()).unwrap(), 0);
        assert_eq!(
            server.get_peer_info(&account.session, &id).unwrap().about,
            head.peer.about
        );
    }
}
