//! All credentials here are synthetic; no test constructs a system credential entry.
use std::{fs, sync::Arc};
use tempfile::tempdir;
use vibe_registry::spot::{accounts::*, transport::*};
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
fn server() -> MockTelegramServer {
    let t = MockTelegramServer::new();
    t.add_user("u", "+501", "User", "111", None).unwrap();
    t
}
#[test]
fn protected_session_reopen_and_fail_closed() {
    let home = tempdir().unwrap();
    let k = Arc::new(MemoryOsKeyring::default());
    let open = || AccountManager::from_settings_dir(home.path()).with_keyring(k.clone());
    let m = open();
    let p = m.login_interactive(None, &mut Prompt, &server()).unwrap();
    let path = m.layout().session_path(&p.account_id).unwrap();
    let blob = fs::read_to_string(&path).unwrap();
    assert!(blob.starts_with("vibe-tg-sealed-v1:"));
    for f in walkdir::WalkDir::new(home.path())
        .into_iter()
        .flatten()
        .filter(|e| e.file_type().is_file())
    {
        assert!(!fs::read_to_string(f.path()).unwrap().contains(&p.session.0));
    }
    assert_eq!(
        open().resolve_account_for_op(None).unwrap().session,
        p.session
    );
    let mut tampered = blob.clone().into_bytes();
    let idx = "vibe-tg-sealed-v1:".len();
    tampered[idx] = if tampered[idx] == b'A' { b'B' } else { b'A' };
    fs::write(&path, tampered).unwrap();
    assert!(open().resolve_account_for_op(None).is_err());
    fs::write(&path, serde_json::to_vec(&p.session).unwrap()).unwrap();
    assert!(
        open()
            .with_allow_file_fallback(true)
            .resolve_account_for_op(None)
            .is_err()
    );
    fs::write(path, blob).unwrap();
    k.delete_secret(&format!("account-key:{}", p.account_id))
        .unwrap();
    assert!(open().resolve_account_for_op(None).is_err());
}
#[test]
fn unavailable_is_opt_in_and_legacy_is_readable() {
    let home = tempdir().unwrap();
    let key = Arc::new(UnavailableOsKeyring);
    let open = || AccountManager::from_settings_dir(home.path()).with_keyring(key.clone());
    let m = open();
    let e = m
        .login_interactive(None, &mut Prompt, &server())
        .unwrap_err();
    assert!(e.to_string().contains("--allow-file-session"));
    assert!(
        walkdir::WalkDir::new(home.path())
            .into_iter()
            .flatten()
            .all(|e| !e.file_type().is_file())
    );
    let p = open()
        .with_allow_file_fallback(true)
        .login_interactive(None, &mut Prompt, &server())
        .unwrap();
    assert_eq!(
        open().list_accounts().unwrap()[0].protection,
        AccountProtection::FileOnly
    );
    let path = m.layout().accounts_file();
    let mut manifest: toml::Value = toml::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    let row = manifest["accounts"].as_array_mut().unwrap()[0]
        .as_table_mut()
        .unwrap();
    row.remove("protection");
    row.remove("write_pin_enabled");
    fs::write(path, toml::to_string(&manifest).unwrap()).unwrap();
    assert_eq!(
        open().resolve_account_for_op(None).unwrap().session,
        p.session
    );
}
#[test]
fn pin_cache_and_cleanup_with_and_without_revoke() {
    for revoke in [false, true] {
        let home = tempdir().unwrap();
        let k = Arc::new(MemoryOsKeyring::default());
        let open = || AccountManager::from_settings_dir(home.path()).with_keyring(k.clone());
        let m = open();
        let t = server();
        let p = m.login_interactive(None, &mut Prompt, &t).unwrap();
        let id = &p.account_id;
        let pin = "4242-private-fixture";
        m.set_write_pin("default", pin).unwrap();
        assert!(m.verify_write_pin(id, pin).unwrap());
        assert!(!m.verify_write_pin(id, "wrong").unwrap());
        let verifier = k.get_secret(&format!("write-pin:{id}")).unwrap().unwrap();
        assert!(verifier.starts_with("v1:") && !verifier.contains(pin));
        assert!(
            !fs::read_to_string(m.layout().accounts_file())
                .unwrap()
                .contains(pin)
        );
        m.clear_write_pin(id).unwrap();
        assert!(!m.list_accounts().unwrap()[0].write_pin_enabled);
        m.set_write_pin(id, pin).unwrap();
        let mut c = PersistentPeerCache {
            home_dc: Some(2),
            updates_state: Some(Default::default()),
            dc_options: grammers_session::SessionData::default()
                .dc_options
                .into_iter()
                .collect(),
            ..Default::default()
        };
        let entry = CachedDialogEntry {
            channel_id: 123,
            access_hash: Some(456),
            peer_id: PeerId("tg_ch_123_456".into()),
            kind: PeerKind::Supergroup,
            title: "private-title".into(),
            username: Some("mygroup".into()),
            updated_unix: 7,
        };
        c.dialogs.insert(123, entry.clone());
        c.usernames.insert("mygroup".into(), entry);
        let peer = grammers_session::types::PeerInfo::Channel {
            id: 123,
            auth: Some(grammers_session::types::PeerAuth::from_hash(456)),
            kind: None,
        };
        c.peer_infos.push((peer.id(), peer));
        m.save(id, &c).unwrap();
        let path = m.layout().peer_cache_path(id).unwrap();
        let stored = fs::read_to_string(&path).unwrap();
        assert!(stored.starts_with("vibe-tg-sealed-v1:") && !stored.contains("private-title"));
        m.clear_all_history_cache().unwrap();
        assert!(path.exists());
        let restored = open().load(id).unwrap();
        assert_eq!(restored.dialogs[&123].access_hash, Some(456));
        assert_eq!(restored.usernames["mygroup"].title, "private-title");
        assert_eq!(restored.peer_infos, c.peer_infos);
        assert_eq!(restored.dc_options, c.dc_options);
        assert_eq!(restored.updates_state, c.updates_state);
        fs::write(&path, b"{}").unwrap();
        assert!(open().load(id).is_err());
        if revoke {
            m.logout_revoke(id, None, &[], false, &t).unwrap();
        } else {
            m.forget_local(id, None, &[]).unwrap();
        }
        assert!(!path.exists() && !m.layout().session_path(id).unwrap().exists());
        assert!(
            k.get_secret(&format!("account-key:{id}"))
                .unwrap()
                .is_none()
        );
        assert!(k.get_secret(&format!("write-pin:{id}")).unwrap().is_none());
    }
}
