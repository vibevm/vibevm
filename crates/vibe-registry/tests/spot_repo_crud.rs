//! Integration tests for `SPOT14-TUI` / S17 (`PROP-088#UI-REPO`, `#UI-CREATE`, `#TG-DEFAULT`).

use tempfile::TempDir;
use vibe_core::GlobalRegistryConfig;
use vibe_core::manifest::{RegistrySection, RegistryType};
use vibe_core::spot::SpotTransportKind;
use vibe_registry::spot::accounts::{AccountManager, LoginPrompt, SpotAccountError};
use vibe_registry::spot::manager::{
    DestructiveChatConfirmation, SpotManagerError, SpotRepoFormAction, SpotRepoLocalPatch,
    SpotRepoManagerState, add_existing_spot_by_link_and_key, create_and_enroll_spot_repo,
    import_spot_repo,
};
use vibe_registry::spot::peers::{JoinConsentPrompt, parse_head_pointer, resolve_head};
use vibe_registry::spot::publish::CreateRepoRequest;
use vibe_registry::spot::transport::{
    MockTelegramServer, PeerId, PeerKind, PeerRights, TelegramError, TelegramTransport,
};
use vibe_registry::spot::wire::SpotKey;

struct FixedLogin(&'static str, &'static str);
impl LoginPrompt for FixedLogin {
    fn prompt_phone(&mut self) -> Result<Option<String>, SpotAccountError> {
        Ok(Some(self.0.into()))
    }
    fn prompt_code(&mut self) -> Result<Option<String>, SpotAccountError> {
        Ok(Some(self.1.into()))
    }
    fn prompt_2fa_password(&mut self) -> Result<Option<String>, SpotAccountError> {
        Ok(None)
    }
}

struct CancelLogin;
impl LoginPrompt for CancelLogin {
    fn prompt_phone(&mut self) -> Result<Option<String>, SpotAccountError> {
        Ok(None)
    }
    fn prompt_code(&mut self) -> Result<Option<String>, SpotAccountError> {
        Ok(None)
    }
    fn prompt_2fa_password(&mut self) -> Result<Option<String>, SpotAccountError> {
        Ok(None)
    }
}

struct AlwaysJoin;
impl JoinConsentPrompt for AlwaysJoin {
    fn confirm_join(
        &mut self,
        _title: &str,
        _kind: PeerKind,
    ) -> Result<bool, vibe_registry::spot::peers::SpotPeerError> {
        Ok(true)
    }
}

#[test]
fn spot_repo_crud() {
    let dir_a = TempDir::new().unwrap();
    let dir_b = TempDir::new().unwrap();
    let export_dir = TempDir::new().unwrap();
    let reg_a = dir_a.path().join("registry.toml");
    let reg_b = dir_b.path().join("registry.toml");

    // Seed an unrelated legacy Git registry in reg_a so we prove ordering & unrelated
    // entries are ALWAYS preserved across create/edit/forget!
    let legacy = RegistrySection {
        name: "legacy-git".into(),
        r#type: Some(RegistryType::Git),
        url: "https://example.invalid/org".into(),
        r#ref: "main".into(),
        naming: Default::default(),
        auth: Default::default(),
        token_env: None,
        index_url: None,
        enabled: true,
        spot: None,
        provided_by: None,
        provider: None,
    };
    GlobalRegistryConfig {
        registries: vec![legacy],
        ..Default::default()
    }
    .write_to(&reg_a)
    .unwrap();

    let server = MockTelegramServer::new();
    server
        .add_user("u_admin", "+801", "Admin", "111", None)
        .unwrap();
    server
        .add_user("u_reader", "+802", "Reader", "222", None)
        .unwrap();
    server
        .add_user("u_no_del", "+803", "NoDelete", "333", None)
        .unwrap();

    let mgr_a = AccountManager::from_settings_dir(dir_a.path()).with_keyring(std::sync::Arc::new(
        vibe_registry::spot::accounts::FileMockOsKeyring::new(
            dir_a.path().join("test-keyring.json"),
        ),
    ));
    let mgr_b = AccountManager::from_settings_dir(dir_b.path()).with_keyring(std::sync::Arc::new(
        vibe_registry::spot::accounts::FileMockOsKeyring::new(
            dir_b.path().join("test-keyring.json"),
        ),
    ));
    let export_path = export_dir.path().join("repo.spot-access.json");

    // 1. Cancelled on-demand login during create leaves ZERO repo in registry.toml!
    assert!(matches!(
        create_and_enroll_spot_repo(
            &mgr_a,
            &reg_a,
            &CreateRepoRequest {
                data_endpoint: None,
                alias: "cancelled-spot".into(),
                kind: PeerKind::Supergroup,
                title: "Never Created".into(),
                initial_about: String::new(),
                repo_id: None,
                op_id: None,
                export_access_to: None,
            },
            None,
            true,
            &mut CancelLogin,
            false,
            &server,
        ),
        Err(SpotManagerError::Account(SpotAccountError::Cancelled))
    ));
    assert!(
        SpotRepoManagerState::load(reg_a.clone(), false)
            .unwrap()
            .repos
            .is_empty()
    );

    // 2. Interactive create triggers login-on-demand, creates chat + META + enrolls entry + exports access file!
    let created = create_and_enroll_spot_repo(
        &mgr_a,
        &reg_a,
        &CreateRepoRequest {
            data_endpoint: None,
            alias: "main-spot".into(),
            kind: PeerKind::Supergroup,
            title: "Main Spot Group".into(),
            initial_about: "Shared team discussion.".into(),
            repo_id: Some("spot-main-1".into()),
            op_id: Some("create-main".into()),
            export_access_to: Some(export_path.clone()),
        },
        None,
        true,
        &mut FixedLogin("+801", "111"),
        false,
        &server,
    )
    .unwrap();
    let admin = mgr_a.resolve_account_for_op(None).unwrap();
    let peer_id = created.peer.id.clone();
    let key_rec = mgr_a.load_repo_key(&created.key_ref).unwrap();
    let key = SpotKey::from_base64(&key_rec.key_b64.0).unwrap();

    // Post an unrelated shared chat message that MUST survive disable-pointer & local-forget!
    server
        .send_text(
            &admin.session,
            &peer_id,
            "important team discussion message",
        )
        .unwrap();

    // 3. Second profile B imports access file (with login-on-demand!) AND adds a second alias
    // via link+key; neither add path creates a chat or bumps META!
    let create_calls_before_add = server
        .recorded_calls()
        .unwrap()
        .into_iter()
        .filter(|c| c.op == "create_peer")
        .count();
    let imported = import_spot_repo(
        &mgr_b,
        &reg_b,
        "imported-spot",
        &export_path,
        None,
        true,
        &mut FixedLogin("+802", "222"),
        &mut AlwaysJoin,
        false,
        &server,
    )
    .unwrap();
    assert_eq!(imported.name, "imported-spot");
    assert!(imported.route_supported);

    let invite_url = key_rec.invite.as_ref().unwrap().0.clone();
    let added_by_link = add_existing_spot_by_link_and_key(
        &mgr_b,
        &reg_b,
        "linked-spot",
        &invite_url,
        &created.repo_id,
        key_rec.key_b64.clone(),
        None,
        Some(12),
        true,
        &mut FixedLogin("+802", "222"),
        &mut AlwaysJoin,
        false,
        &server,
    )
    .unwrap();
    assert_eq!(added_by_link.depth, Some(12));
    let create_calls_after_add = server
        .recorded_calls()
        .unwrap()
        .into_iter()
        .filter(|c| c.op == "create_peer")
        .count();
    assert_eq!(
        create_calls_before_add, create_calls_after_add,
        "add/import must NEVER create a chat"
    );

    // 4. TUI RepoManagerState exposes all 4 route pairs (only Telegram registries submittable),
    // edits ONLY the selected entry's depth/enabled while preserving legacy-git!
    let mut tui = SpotRepoManagerState::load(reg_a.clone(), false).unwrap();
    assert!(tui.can_submit_route_pair(SpotTransportKind::Telegram, SpotTransportKind::Telegram));
    assert!(tui.can_submit_route_pair(SpotTransportKind::Telegram, SpotTransportKind::Torrent));
    assert!(!tui.can_submit_route_pair(SpotTransportKind::Torrent, SpotTransportKind::Telegram));
    assert!(!tui.can_submit_route_pair(SpotTransportKind::Torrent, SpotTransportKind::Torrent));

    assert!(tui.select_by_name("main-spot"));
    tui.apply_action(
        SpotRepoFormAction::UpdateLocal(SpotRepoLocalPatch {
            enabled: Some(false),
            depth: Some(Some(35)),
            ..Default::default()
        }),
        None,
        None,
    )
    .unwrap();
    assert!(!tui.selected_repo().unwrap().enabled);
    assert_eq!(tui.selected_repo().unwrap().depth, Some(35));
    // Re-enable and verify legacy-git is untouched and still first!
    tui.apply_action(
        SpotRepoFormAction::UpdateLocal(SpotRepoLocalPatch {
            enabled: Some(true),
            ..Default::default()
        }),
        None,
        None,
    )
    .unwrap();
    let raw_cfg = GlobalRegistryConfig::load_from(&reg_a).unwrap();
    assert_eq!(raw_cfg.registries.len(), 2);
    assert_eq!(raw_cfg.registries[0].name, "legacy-git");
    assert_eq!(raw_cfg.registries[1].name, "main-spot");

    // 5. Remote title/description edit PRESERVES the live head pointer!
    tui.apply_action(
        SpotRepoFormAction::UpdateRemoteMetadata {
            peer_id: peer_id.clone(),
            new_title: Some("Renamed Spot Group".into()),
            new_user_about: Some("Updated team bio.".into()),
        },
        Some(&admin),
        Some(&server),
    )
    .unwrap();
    let after_meta = server.get_peer_info(&admin.session, &peer_id).unwrap();
    assert_eq!(after_meta.title, "Renamed Spot Group");
    assert!(after_meta.about.contains("Updated team bio."));
    assert!(parse_head_pointer(&after_meta.about, &peer_id).is_ok());
    assert!(
        resolve_head(
            &admin,
            &peer_id,
            &created.repo_id,
            &key,
            None,
            None,
            false,
            &server
        )
        .is_ok()
    );

    // 6. Forget locally on profile B makes ZERO Telegram calls and leaves the remote chat intact!
    let mut tui_b = SpotRepoManagerState::load(reg_b.clone(), false).unwrap();
    assert!(tui_b.select_by_name("linked-spot"));
    let calls_before_forget = server.recorded_calls().unwrap().len();
    tui_b
        .apply_action(SpotRepoFormAction::ForgetLocal, None, None)
        .unwrap();
    assert_eq!(
        server.recorded_calls().unwrap().len(),
        calls_before_forget,
        "local forget must never contact Telegram"
    );
    assert_eq!(tui_b.repos.len(), 1);
    assert_eq!(tui_b.repos[0].name, "imported-spot");

    // 7. Disable Spot on shared chat removes ONLY the confirmed pointer, preserving bio + posts!
    tui.apply_action(
        SpotRepoFormAction::DisableSpotPointer {
            peer_id: peer_id.clone(),
        },
        Some(&admin),
        Some(&server),
    )
    .unwrap();
    let after_disable = server.get_peer_info(&admin.session, &peer_id).unwrap();
    assert_eq!(after_disable.about, "Updated team bio.");
    assert!(parse_head_pointer(&after_disable.about, &peer_id).is_err());
    let history = server
        .get_history_page(&admin.session, &peer_id, None, 20)
        .unwrap();
    assert!(
        history
            .messages
            .iter()
            .any(|m| m.text == "important team discussion message"),
        "disabling spot must keep all chat messages"
    );

    // 8. Destructive remote chat delete: wrong confirmation refused; Telegram permission refusal
    // fails cleanly (never reported as success); confirmed admin delete succeeds!
    let bad_confirm = DestructiveChatConfirmation {
        target_peer_id: PeerId("wrong_peer".into()),
        acknowledged_consequences: true,
    };
    assert!(matches!(
        tui.apply_action(
            SpotRepoFormAction::DeleteRemoteChat {
                peer_id: peer_id.clone(),
                confirmation: bad_confirm,
            },
            Some(&admin),
            Some(&server),
        ),
        Err(SpotManagerError::ConfirmationMismatch { .. })
    ));

    let no_del_dir = TempDir::new().unwrap();
    let no_del_mgr = AccountManager::from_settings_dir(no_del_dir.path()).with_keyring(
        std::sync::Arc::new(vibe_registry::spot::accounts::FileMockOsKeyring::new(
            no_del_dir.path().join("test-keyring.json"),
        )),
    );
    let no_del = no_del_mgr
        .login_interactive(None, &mut FixedLogin("+803", "333"), &server)
        .unwrap();
    server
        .add_member_with_rights(&peer_id, "u_no_del", PeerRights::reader_only())
        .unwrap();
    let good_confirm = DestructiveChatConfirmation {
        target_peer_id: peer_id.clone(),
        acknowledged_consequences: true,
    };
    assert!(matches!(
        tui.apply_action(
            SpotRepoFormAction::DeleteRemoteChat {
                peer_id: peer_id.clone(),
                confirmation: good_confirm.clone(),
            },
            Some(&no_del),
            Some(&server),
        ),
        Err(SpotManagerError::Transport(
            TelegramError::PermissionDenied { .. }
        ))
    ));

    tui.apply_action(
        SpotRepoFormAction::DeleteRemoteChat {
            peer_id: peer_id.clone(),
            confirmation: good_confirm,
        },
        Some(&admin),
        Some(&server),
    )
    .unwrap();
    assert!(matches!(
        server.get_peer_info(&admin.session, &peer_id),
        Err(TelegramError::NotFound)
    ));
}
