//! QR and phone enrollments publish only a verified, approved session.
use std::{
    collections::VecDeque,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};
use vibe_registry::spot::{
    accounts::{AccountManager, LoginPrompt, QrLoginPrompt, SpotAccountError, SpotLoginHook},
    social::{
        SocialLinkKind as Kind, convert_to_social_telegram_link as convert,
        format_social_telegram_url,
    },
    transport::{MockTelegramServer, QrLoginChallengeId, QrLoginToken, TelegramTransport},
};
#[derive(Default)]
struct Prompt {
    shown: Vec<bool>,
    cancel: bool,
    passwords: VecDeque<String>,
}
impl QrLoginPrompt for Prompt {
    fn show_qr_code(&mut self, uri: &str, _: i64, new: bool) -> Result<(), SpotAccountError> {
        assert!(uri.starts_with("tg://login?token="));
        self.shown.push(new);
        Ok(())
    }
    fn wait_poll_or_cancelled(&mut self) -> Result<bool, SpotAccountError> {
        Ok(!self.cancel)
    }
    fn prompt_2fa_password(&mut self) -> Result<Option<String>, SpotAccountError> {
        Ok(self.passwords.pop_front())
    }
}
impl LoginPrompt for Prompt {
    fn prompt_phone(&mut self) -> Result<Option<String>, SpotAccountError> {
        Ok(Some("+501".into()))
    }
    fn prompt_code(&mut self) -> Result<Option<String>, SpotAccountError> {
        Ok(Some("111".into()))
    }
    fn prompt_2fa_password(&mut self) -> Result<Option<String>, SpotAccountError> {
        Ok(self.passwords.pop_front())
    }
}
fn server(pw: Option<&str>) -> MockTelegramServer {
    let s = MockTelegramServer::new();
    s.add_user("u", "+501", "User", "111", pw.map(str::to_owned))
        .unwrap();
    s.with_state(|s| s.configure_qr_login_script("u", 2, true))
        .unwrap();
    s
}
#[test]
fn qr_refresh_and_password_retry() {
    for pw in [None, Some("fixture-password")] {
        let s = server(pw);
        let home = tempfile::tempdir().unwrap();
        let m = AccountManager::from_settings_dir(home.path()).with_keyring(std::sync::Arc::new(
            vibe_registry::spot::accounts::FileMockOsKeyring::new(
                home.path().join("test-keyring.json"),
            ),
        ));
        let mut prompt = Prompt {
            passwords: ["wrong".to_string(), "fixture-password".to_string()].into(),
            ..Default::default()
        };
        let p = m.login_qr_interactive(None, &mut prompt, &s).unwrap();
        assert_eq!(p.alias, "default");
        assert_eq!(p.user_id, "u");
        assert_eq!(prompt.shown, [false, true]);
        assert_eq!(m.list_accounts().unwrap().len(), 1);
        if pw.is_some() {
            assert!(prompt.passwords.is_empty());
        }
    }
}
#[test]
fn qr_cancel_and_password_exhaustion_leave_no_profile() {
    for cancel in [true, false] {
        let s = server(Some("nope"));
        let home = tempfile::tempdir().unwrap();
        let m = AccountManager::from_settings_dir(home.path()).with_keyring(std::sync::Arc::new(
            vibe_registry::spot::accounts::FileMockOsKeyring::new(
                home.path().join("test-keyring.json"),
            ),
        ));
        let mut p = Prompt {
            cancel,
            passwords: ["1".into(), "2".into(), "3".into()].into(),
            ..Default::default()
        };
        assert!(m.login_qr_interactive(None, &mut p, &s).is_err());
        assert!(m.list_accounts().unwrap().is_empty());
        assert!(
            s.recorded_calls()
                .unwrap()
                .iter()
                .any(|c| c.op == "cancel_qr_login")
        );
    }
}
#[test]
fn phone_late_cloud_password() {
    let s = server(Some("pw"));
    s.with_state(|s| s.late_phone_2fa = true).unwrap();
    let home = tempfile::tempdir().unwrap();
    let m = AccountManager::from_settings_dir(home.path()).with_keyring(std::sync::Arc::new(
        vibe_registry::spot::accounts::FileMockOsKeyring::new(
            home.path().join("test-keyring.json"),
        ),
    ));
    let mut p = Prompt {
        passwords: ["pw".into()].into(),
        ..Default::default()
    };
    assert_eq!(m.login_interactive(None, &mut p, &s).unwrap().user_id, "u");
    assert!(p.passwords.is_empty());
}
#[test]
fn tokens_never_format_bearer_material() {
    let id = QrLoginChallengeId("secret-canary".into());
    let tok = QrLoginToken {
        token_b64url: id.0.clone(),
        expires_unix: 123,
    };
    assert!(!format!("{id:?}{id}{tok:?}{tok}").contains("secret-canary"));
}
#[test]
fn link_conversion_is_local_and_unambiguous() {
    for (url, kind, token) in [
        ("@Team", Kind::PublicChat, "spot-telegram-team"),
        (
            "tg://resolve?domain=Team",
            Kind::PublicChat,
            "spot-telegram-team",
        ),
        (
            "telegram.me/Team/7/42?single#here",
            Kind::Message,
            "spot-telegram-team-7-42",
        ),
        ("t.me/c/42", Kind::PrivateChannel, "spot-telegram-c-42"),
        (
            "https://t.me/c/42/2/3",
            Kind::Message,
            "spot-telegram-c-42-2-3",
        ),
        (
            "tg://join?invite=a-b",
            Kind::PrivateInvite,
            "spot-telegram-i-a-b",
        ),
        (
            "t.me/joinchat/a-b",
            Kind::PrivateInvite,
            "spot-telegram-i-a-b",
        ),
        (
            "https://t.me/+a-b",
            Kind::PrivateInvite,
            "spot-telegram-i-a-b",
        ),
    ] {
        for input in [url, token] {
            let c = convert(input).unwrap();
            assert_eq!(c.kind, kind);
            assert_eq!(c.social_link, token);
            assert_eq!(c.private_invite, kind == Kind::PrivateInvite);
        }
    }
    assert!(format_social_telegram_url("https://t.me/+a-b").is_none());
    for invalid in [
        "https://example.com/team",
        "t.me/share",
        "t.me/team-7",
        "tg://join?invite=",
        "t.me/not valid",
    ] {
        assert!(convert(invalid).is_none());
    }
}
struct Hook(AtomicUsize);
impl SpotLoginHook for Hook {
    fn ensure_logged_in(
        &self,
        dir: &std::path::Path,
        alias: Option<&str>,
        t: &dyn TelegramTransport,
    ) -> Result<(), SpotAccountError> {
        self.0.fetch_add(1, Ordering::Relaxed);
        AccountManager::from_settings_dir(dir)
            .with_keyring(std::sync::Arc::new(
                vibe_registry::spot::accounts::FileMockOsKeyring::new(
                    dir.join("test-keyring.json"),
                ),
            ))
            .login_qr_interactive(alias, &mut Prompt::default(), t)
            .map(|_| ())
    }
}
#[test]
fn resolver_prompts_only_on_online_spot_demand() {
    use vibe_registry::spot::{
        manager::create_plain_spot_repo,
        publish::{CreateRepoRequest, PublishPackageRequest, publish_package},
        transport::PeerKind,
        wire::SpotProtection,
    };
    let server = Arc::new(server(None));
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let scratch = tempfile::tempdir().unwrap();
    let author = AccountManager::from_settings_dir(a.path()).with_keyring(std::sync::Arc::new(
        vibe_registry::spot::accounts::FileMockOsKeyring::new(a.path().join("test-keyring.json")),
    ));
    let acct = author
        .login_qr_interactive(None, &mut Prompt::default(), server.as_ref())
        .unwrap();
    let repo = create_plain_spot_repo(
        &author,
        &a.path().join("registry.toml"),
        &CreateRepoRequest {
            data_endpoint: None,
            alias: "spot".into(),
            kind: PeerKind::PublicChannel,
            title: "repo".into(),
            initial_about: String::new(),
            repo_id: None,
            op_id: None,
            export_access_to: None,
        },
        None,
        false,
        &mut Prompt::default(),
        false,
        server.as_ref(),
    )
    .unwrap();
    let local = scratch.path().join("local");
    let pkg = local.join("org.demo/test/v1.0.0");
    std::fs::create_dir_all(&pkg).unwrap();
    std::fs::write(
        pkg.join("vibe.toml"),
        "[package]\ngroup='org.demo'\nname='test'\nversion='1.0.0'\nkind='flow'\n",
    )
    .unwrap();
    publish_package(
        &acct,
        author.layout(),
        SpotProtection::Plain,
        &PublishPackageRequest {
            torrent: None,
            filename: None,
            new_meta: false,
            zip: false,
            repo_id: repo.repo_id,
            peer_id: repo.peer.id,
            package_dir: pkg,
            custom_cover_png: None,
            description: None,
            max_chunk_plaintext: 1000,
            op_id: None,
            replace: false,
            delete_old: false,
            presentation_only_update: false,
        },
        false,
        server.as_ref(),
    )
    .unwrap();
    let hook = Arc::new(Hook(AtomicUsize::new(0)));
    let make = |rows: &[vibe_core::manifest::RegistrySection]| {
        vibe_registry::MultiRegistryResolver::from_manifest(
            rows,
            &[],
            &[],
            scratch.path().join("cache"),
            Arc::new(vibe_registry::ShellGit::new()),
            3600,
        )
        .unwrap()
        .with_spot_settings_dir(b.path().into())
        .with_spot_transport(server.clone())
        .with_spot_login_hook(hook.clone())
    };
    let coord = vibe_core::PackageRef::parse("org.demo/test").unwrap();
    let row = repo.registry_entry;
    let local = toml::from_str(&format!("name='local'\nurl='file://{}'", local.display())).unwrap();
    make(&[local, row.clone()]).resolve(&coord).unwrap();
    assert!(
        make(std::slice::from_ref(&row))
            .with_offline(true)
            .resolve(&coord)
            .is_err()
    );
    assert_eq!(hook.0.load(Ordering::Relaxed), 0);
    make(&[row]).resolve(&coord).unwrap();
    assert_eq!(hook.0.load(Ordering::Relaxed), 1);
}
