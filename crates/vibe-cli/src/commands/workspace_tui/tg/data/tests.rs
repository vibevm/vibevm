use super::*;
use std::{fs, path::Path};
use vibe_registry::spot::{
    peers::{CachedHead, SpotHeadPointer},
    transport::{PeerId, PeerInfo, PeerKind},
    wire::SpotMetaSnapshot,
};

fn accounts(root: &Path) {
    fs::create_dir_all(root.join("tg/private/sessions")).unwrap();
    fs::write(
        root.join("tg/private/accounts.toml"),
        r#"
schema = 1
default_account_id = "acct"
[[accounts]]
account_id = "acct"
alias = "work"
user_id = "123456789"
display_name = "Work"
write_pin_enabled = true
protection = "file_only"
"#,
    )
    .unwrap();
    // Presence is metadata only; this deliberately is not a valid session.
    fs::write(
        root.join("tg/private/sessions/acct.session"),
        "SESSION_SENTINEL",
    )
    .unwrap();
}

fn registry(root: &Path, mode: &str) {
    use vibe_core::{
        GlobalRegistryConfig,
        manifest::RegistrySection,
        spot::{SpotCarrier, SpotEndpointDecl, SpotRegistryConfig, SpotTransportKind},
    };
    let reg = RegistrySection::new_spot(
        "packages",
        SpotRegistryConfig {
            carrier: (mode == "raw").then_some(SpotCarrier::Raw),
            registry: SpotEndpointDecl {
                r#type: Some(SpotTransportKind::Telegram),
                url: Some("https://t.me/+PRIVATE_SENTINEL".into()),
            },
            data: None,
            repo_id: Some("repo".into()),
            account: None,
            depth: None,
            key_ref: (mode == "encrypted").then(|| "key".into()),
        },
    );
    GlobalRegistryConfig {
        registries: vec![reg],
        ..Default::default()
    }
    .write_to(&root.join("registry.toml"))
    .unwrap();
}
fn head(root: &Path, peer: &str, mode: &str) -> std::path::PathBuf {
    let dir = root.join("tg/cache/acct").join(peer);
    fs::create_dir_all(&dir).unwrap();
    let peer = PeerInfo {
        id: PeerId(peer.into()),
        kind: PeerKind::PublicChannel,
        title: "Packages".into(),
        about: String::new(),
        username: None,
        about_limit: 255,
    };
    let sha = "a".repeat(64);
    let cached = CachedHead {
        pointer: SpotHeadPointer::for_peer(&peer, "publication", &sha, 1, Some(1)),
        peer,
        snapshot: SpotMetaSnapshot::empty("repo"),
        doc_sha256: sha,
        part_msg_ids: vec![1],
    };
    let file = match mode {
        "raw" => "raw-head.json",
        "encrypted" => "head.json",
        _ => "plain-head.json",
    };
    let path = dir.join(file);
    fs::write(&path, serde_json::to_vec(&cached).unwrap()).unwrap();
    path
}

#[test]
fn empty_mount_creates_nothing_and_search_skips_daemon() {
    let temp = tempfile::tempdir().unwrap();
    assert!(load_at(temp.path(), true).unwrap().accounts.is_empty());
    assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 0);
    fs::create_dir_all(temp.path().join("tg/private")).unwrap();
    fs::write(temp.path().join("tg/private/daemon.json"), "broken").unwrap();
    assert!(!load_at(temp.path(), false).unwrap().daemon.running);
    assert!(!temp.path().join("tg/private/accounts.lock").exists());
}

#[test]
fn local_profiles_pin_presence_cache_and_head_stats() {
    for mode in ["plain", "raw", "encrypted"] {
        let temp = tempfile::tempdir().unwrap();
        accounts(temp.path());
        registry(temp.path(), mode);
        let path = head(temp.path(), "123", mode);
        let snapshot = load_at(temp.path(), true).unwrap();
        let account = &snapshot.accounts[0];
        assert_eq!(account.account_id, "acct");
        assert!(account.write_pin_enabled && account.session_present && account.is_default);
        assert_eq!(account.cache_bytes, fs::metadata(path).unwrap().len());
        assert_eq!(snapshot.cache_bytes, account.cache_bytes);
        let repo = &account.repos[0];
        assert!(repo.via_default);
        assert_eq!(repo.cached_package_count, Some(0));
        assert_eq!(repo.cached_generation, Some(0));
        assert_eq!(repo.channel_label, "Packages");
        assert!(repo.public_source.is_none());
        assert!(!format!("{snapshot:?}").contains("SENTINEL"));
        assert!(!temp.path().join("tg/private/accounts.lock").exists());
    }
}

#[test]
fn foreign_invalid_ambiguous_and_oversized_heads_are_unknown() {
    let temp = tempfile::tempdir().unwrap();
    accounts(temp.path());
    registry(temp.path(), "plain");
    let path = head(temp.path(), "123", "plain");
    let original = fs::read(&path).unwrap();
    for edit in ["foreign", "peer", "schema", "pointer"] {
        let mut h: CachedHead = serde_json::from_slice(&original).unwrap();
        match edit {
            "foreign" => h.snapshot.repo_id = "other".into(),
            "peer" => h.peer.id.0 = "456".into(),
            "schema" => h.snapshot.schema = 9,
            _ => h.pointer.doc_sha256_prefix = "b".repeat(16),
        }
        fs::write(&path, serde_json::to_vec(&h).unwrap()).unwrap();
        assert!(
            load_at(temp.path(), false).unwrap().accounts[0].repos[0]
                .cached_generation
                .is_none()
        );
    }
    fs::write(&path, &original).unwrap();
    head(temp.path(), "456", "plain");
    assert!(
        load_at(temp.path(), false).unwrap().accounts[0].repos[0]
            .cached_generation
            .is_none()
    );
    fs::remove_dir_all(temp.path().join("tg/cache/acct/456")).unwrap();
    fs::File::create(path)
        .unwrap()
        .set_len(16 * 1024 * 1024 + 1)
        .unwrap();
    assert!(
        load_at(temp.path(), false).unwrap().accounts[0].repos[0]
            .cached_generation
            .is_none()
    );
}

#[test]
fn daemon_metadata_requires_held_lock_and_never_exposes_token() {
    let temp = tempfile::tempdir().unwrap();
    fs::create_dir_all(temp.path().join("tg/private")).unwrap();
    let lock = fs::File::create(temp.path().join("tg/private/daemon.lock")).unwrap();
    fs::write(temp.path().join("tg/private/daemon.json"), serde_json::to_vec(&serde_json::json!({
        "schema": 1, "pid": std::process::id(), "settings_dir": temp.path().canonicalize().unwrap(),
        "confirm_mode": "deny_all", "token": "TOKEN_SENTINEL"
    })).unwrap()).unwrap();
    assert!(!load_at(temp.path(), true).unwrap().daemon.running);
    lock.lock().unwrap();
    let snapshot = load_at(temp.path(), true).unwrap();
    assert!(snapshot.daemon.running);
    assert_eq!(snapshot.daemon.mode.as_deref(), Some("deny_all"));
    assert_eq!(snapshot.daemon.active_sessions, None);
    assert!(!format!("{snapshot:?}").contains("TOKEN_SENTINEL"));
    assert!(!load_at(temp.path(), false).unwrap().daemon.running);
}

#[test]
fn bounded_config_and_cache_scan_fail_without_partial_totals() {
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("registry.toml");
    fs::File::create(&path)
        .unwrap()
        .set_len(local::MAX_CONFIG + 1)
        .unwrap();
    assert!(load_at(temp.path(), false).is_err());
    fs::remove_file(path).unwrap();
    let dir = temp.path().join("tg/cache");
    fs::create_dir_all(&dir).unwrap();
    for n in 0..8193 {
        fs::write(dir.join(n.to_string()), []).unwrap();
    }
    assert!(load_at(temp.path(), false).is_err());
}

#[cfg(unix)]
#[test]
fn symlinked_metadata_and_cache_are_not_followed() {
    use std::os::unix::fs::symlink;
    let temp = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    fs::write(outside.path().join("config"), "secret").unwrap();
    symlink(
        outside.path().join("config"),
        temp.path().join("registry.toml"),
    )
    .unwrap();
    assert!(load_at(temp.path(), false).is_err());
    fs::remove_file(temp.path().join("registry.toml")).unwrap();
    fs::create_dir_all(temp.path().join("tg/cache")).unwrap();
    symlink(outside.path(), temp.path().join("tg/cache/other")).unwrap();
    assert_eq!(load_at(temp.path(), false).unwrap().cache_bytes, 0);
}
