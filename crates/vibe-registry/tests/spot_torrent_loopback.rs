//! Real peer-wire Spot transfers, with no discovery outside one loopback tracker.
#[path = "spot_torrent_loopback/tracker.rs"]
mod tracker;

use std::collections::BTreeSet;
use std::fs;
use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::{Engine as _, engine::general_purpose::STANDARD};
use sha2::{Digest, Sha256};
use tempfile::TempDir;
use vibe_core::spot::{SpotEndpointDecl, SpotTransportKind};
use vibe_registry::spot::accounts::{AccountManager, LoginPrompt, SpotAccountError};
use vibe_registry::spot::catalog::{SpotCatalogClient, materialize_verified_package};
use vibe_registry::spot::manager::create_unencrypted_spot_repo;
use vibe_registry::spot::publish::{
    CreateRepoRequest, PublishPackageRequest, TorrentPublishTarget, create_spot_repo,
    publish_package,
};
use vibe_registry::spot::torrent::config::{TorrentSettings, TorrentStore};
use vibe_registry::spot::torrent::engine::{TorrentEngine, TorrentSessionOverrides};
use vibe_registry::spot::torrent::metainfo::inspect_torrent_bytes;
use vibe_registry::spot::torrent::payload::open_torrent_payload;
use vibe_registry::spot::transport::{
    FileMockTelegramTransport, PeerKind, PeerRights, TelegramTransport,
};
use vibe_registry::spot::wire::{
    SpotDocumentKind, SpotEntryKind, SpotKey, SpotProtection, SpotRedirectPayload, SpotWireError,
    decode_document_parts, extract_verified_package, pack_package_dir,
};

const GROUP: &str = "org.loopback";
const NAME: &str = "peer-wire-fixture";
const VERSION: &str = "1.2.3";
const PAYLOAD_LEN: usize = 128 * 1024;

struct Login(&'static str);
impl LoginPrompt for Login {
    fn prompt_phone(&mut self) -> Result<Option<String>, SpotAccountError> {
        Ok(Some(self.0.into()))
    }
    fn prompt_code(&mut self) -> Result<Option<String>, SpotAccountError> {
        Ok(Some("111".into()))
    }
    fn prompt_2fa_password(&mut self) -> Result<Option<String>, SpotAccountError> {
        Ok(None)
    }
}

#[derive(Clone, Copy)]
enum Mode {
    Encrypted,
    Plain,
    Raw,
}

#[test]
fn encrypted_spot_transfers_over_real_loopback_peers() {
    exercise(Mode::Encrypted);
}

#[test]
fn plain_spot_transfers_over_real_loopback_peers() {
    exercise(Mode::Plain);
}

#[test]
fn raw_spot_transfers_over_real_loopback_peers() {
    exercise(Mode::Raw);
}

fn fixture() -> (TempDir, Vec<u8>) {
    let package = tempfile::tempdir().unwrap();
    fs::write(
        package.path().join("vibe.toml"),
        format!(
            "[package]\ngroup='{GROUP}'\nname='{NAME}'\nversion='{VERSION}'\nkind='flow'\nlicense='UPL-1.0'\ndescription='loopback transfer fixture'\n"
        ),
    )
    .unwrap();
    // Deterministic high-entropy input: a repeated byte compresses away and cannot
    // establish that Telegram carries only compact metadata, not the archive.
    let mut random = 0x4d59_5df4_d0f3_3173u64;
    let bytes = (0..PAYLOAD_LEN)
        .map(|_| {
            random ^= random << 13;
            random ^= random >> 7;
            random ^= random << 17;
            random as u8
        })
        .collect::<Vec<_>>();
    fs::write(package.path().join("payload.bin"), &bytes).unwrap();
    (package, bytes)
}

fn settings(tracker_url: &str) -> TorrentSettings {
    TorrentSettings {
        dht_enabled: false,
        utp_enabled: false,
        upnp_enabled: false,
        listen_port: None,
        default_trackers: vec![tracker_url.into()],
        keep_seeding_after_download: false,
        download_timeout_secs: 45,
        ..TorrentSettings::default()
    }
}

fn exercise(mode: Mode) {
    let tracker = tracker::Tracker::start();
    let author_dir = tempfile::tempdir().unwrap();
    let reader_dir = tempfile::tempdir().unwrap();
    let telegram_dir = tempfile::tempdir().unwrap();
    let destination = tempfile::tempdir().unwrap();
    let telegram = Arc::new(FileMockTelegramTransport::new(
        telegram_dir.path().join("telegram.json"),
    ));
    telegram
        .with_state(|state| {
            state.add_user("author", "+1001", "Author", "111", None);
            state.add_user("reader", "+1002", "Reader", "111", None);
        })
        .unwrap();
    let author = AccountManager::for_transport(author_dir.path(), telegram.as_ref());
    let reader = AccountManager::for_transport(reader_dir.path(), telegram.as_ref());
    let author_login = author
        .login_interactive(None, &mut Login("+1001"), telegram.as_ref())
        .unwrap();
    reader
        .login_interactive(None, &mut Login("+1002"), telegram.as_ref())
        .unwrap();
    let endpoint = SpotEndpointDecl {
        r#type: Some(SpotTransportKind::Torrent),
        url: Some(tracker.url.clone()),
    };
    let request = CreateRepoRequest {
        alias: "loopback".into(),
        kind: PeerKind::PublicChannel,
        title: "Loopback fixture".into(),
        initial_about: String::new(),
        repo_id: None,
        op_id: None,
        export_access_to: None,
        data_endpoint: Some(endpoint.clone()),
    };
    let created = match mode {
        Mode::Encrypted => {
            create_spot_repo(&author, &author_login, &request, false, telegram.as_ref()).unwrap()
        }
        Mode::Plain | Mode::Raw => create_unencrypted_spot_repo(
            &author,
            &author_dir.path().join("registry.toml"),
            &request,
            None,
            false,
            &mut Login("+1001"),
            false,
            telegram.as_ref(),
            matches!(mode, Mode::Raw),
        )
        .unwrap(),
    };
    assert_eq!(
        created.registry_entry.spot.as_ref().unwrap().data,
        Some(endpoint)
    );
    telegram
        .with_state(|state| {
            state.add_member_with_rights(&created.peer.id, "reader", PeerRights::reader_only());
        })
        .unwrap();
    let mut reader_registry = created.registry_entry.clone();
    let protection = match mode {
        Mode::Encrypted => {
            let record = author.load_repo_key(&created.key_ref).unwrap();
            let key = SpotKey::from_base64(&record.key_b64.0).unwrap();
            let imported = reader
                .store_repo_key(&created.repo_id, record.key_b64, record.invite)
                .unwrap();
            reader_registry.spot.as_mut().unwrap().key_ref = Some(imported.key_ref);
            SpotProtection::Encrypted(key)
        }
        Mode::Plain => SpotProtection::Plain,
        Mode::Raw => SpotProtection::Raw,
    };
    let author_store = TorrentStore::open(author_dir.path()).unwrap();
    let reader_store = TorrentStore::open(reader_dir.path()).unwrap();
    let configured = settings(&tracker.url);
    author_store.save_settings(&configured).unwrap();
    reader_store.save_settings(&configured).unwrap();
    let (package, original_payload) = fixture();
    let (archive, content_sha256) = pack_package_dir(package.path()).unwrap();
    assert!(
        archive.len() > PAYLOAD_LEN,
        "fixture must not compress away"
    );
    let published = publish_package(
        &author_login,
        author.layout(),
        &protection,
        &PublishPackageRequest {
            replace: false,
            delete_old: false,
            filename: None,
            new_meta: false,
            zip: false,
            repo_id: created.repo_id.clone(),
            peer_id: created.peer.id.clone(),
            package_dir: package.path().into(),
            custom_cover_png: None,
            description: None,
            max_chunk_plaintext: 1024 * 1024,
            op_id: None,
            presentation_only_update: false,
            torrent: Some(TorrentPublishTarget {
                settings_dir: author_dir.path().into(),
                trackers: vec![tracker.url.clone()],
                repo_name: Some("loopback".into()),
            }),
        },
        false,
        telegram.as_ref(),
    )
    .unwrap();
    assert_eq!(published.content_sha256, content_sha256);
    let entries = author_store.list_entries().unwrap();
    assert_eq!(entries.len(), 1);
    let entry = &entries[0];
    let metainfo = fs::read(&entry.torrent_file_path).unwrap();
    let payload = fs::read(entry.payload_dir.join(&entry.payload_filename)).unwrap();
    assert_eq!(
        entry.payload_sha256,
        format!("{:x}", Sha256::digest(&payload))
    );
    assert_eq!(
        entry.content_sha256.as_deref(),
        Some(content_sha256.as_str())
    );
    assert_eq!(
        entry.package_coord.as_deref(),
        Some(format!("{GROUP}/{NAME}@{VERSION}").as_str())
    );
    let inspected = inspect_torrent_bytes(&metainfo).unwrap();
    assert_eq!(inspected.info_hash_hex, entry.info_hash);
    assert_eq!(inspected.total_bytes, payload.len() as u64);
    assert_eq!(entry.encrypted, matches!(mode, Mode::Encrypted));
    if matches!(mode, Mode::Encrypted) {
        assert_eq!(entry.payload_filename, format!("{}.vbsp", published.pub_id));
        assert!(!inspected.name.contains(NAME));
    } else {
        assert_eq!(entry.payload_filename, format!("{NAME}-{VERSION}.tar.gz"));
    }
    assert!(!inspected.trackers.is_empty());
    assert!(inspected.trackers.iter().all(|url| url == &tracker.url));
    assert_eq!(
        open_torrent_payload(
            &payload,
            &protection,
            &created.repo_id,
            Some(&published.pub_id)
        )
        .unwrap(),
        archive
    );
    check_payload_security(
        mode,
        &metainfo,
        &payload,
        &archive,
        &original_payload,
        &protection,
        &created.repo_id,
        &published.pub_id,
    );

    let history = telegram
        .get_history_page(&author_login.session, &created.peer.id, None, 100)
        .unwrap();
    let mut attachments = Vec::new();
    for id in &published.part_msg_ids {
        let message = history
            .messages
            .iter()
            .find(|msg| msg.local_msg_id == *id)
            .unwrap();
        let document = message.document.as_ref().unwrap();
        assert!(
            document.size_bytes < PAYLOAD_LEN,
            "Telegram must not carry package bytes"
        );
        attachments.push(
            telegram
                .download_document(&author_login.session, &created.peer.id, &document.doc_id)
                .unwrap(),
        );
    }
    assert!(!attachments.is_empty());
    assert!(attachments.iter().map(Vec::len).sum::<usize>() < PAYLOAD_LEN);
    if matches!(mode, Mode::Raw) {
        assert_eq!(attachments, vec![metainfo.clone()]);
    } else {
        let refs = attachments.iter().map(Vec::as_slice).collect::<Vec<_>>();
        let redirect = decode_document_parts(
            &refs,
            &protection,
            Some(&created.repo_id),
            Some(&published.pub_id),
            Some(SpotDocumentKind::Redirect),
        )
        .unwrap();
        assert_eq!(redirect.doc_sha256, published.doc_sha256);
        let redirect: SpotRedirectPayload = serde_json::from_slice(&redirect.plaintext).unwrap();
        assert_eq!(redirect.target_type, SpotTransportKind::Torrent);
        assert_eq!(redirect.expected_doc_sha256, entry.payload_sha256);
        assert_eq!(
            STANDARD.decode(redirect.torrent_b64.unwrap()).unwrap(),
            metainfo
        );
    }
    assert!(reader_store.list_entries().unwrap().is_empty());
    assert!(
        walkdir::WalkDir::new(reader_dir.path().join("torrent/seeds"))
            .into_iter()
            .filter_map(Result::ok)
            .all(|entry| !entry.file_type().is_file()),
        "reader must not start with payload files"
    );
    let seed_output = author_dir.path().join("seed-session");
    fs::create_dir(&seed_output).unwrap();
    let overrides = TorrentSessionOverrides::loopback_only();
    let seeder = TorrentEngine::new(&configured, &seed_output, Some(&overrides)).unwrap();
    assert!(seeder.listen_addr().unwrap().ip().is_loopback());
    seeder.start_seeding(&author_store, entry).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while tracker.announces().is_empty() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(
        !tracker.announces().is_empty(),
        "author must announce before reader starts"
    );
    let client = SpotCatalogClient::open(
        &reader_registry,
        reader_dir.path(),
        telegram.clone(),
        false,
        Some(created.peer.id.clone()),
    )
    .unwrap()
    .with_torrent_session_overrides(TorrentSessionOverrides::loopback_only());
    let fetched = client
        .fetch_package_default(GROUP, NAME, VERSION, None)
        .unwrap();
    assert!(
        !fetched.from_cache,
        "reader must transfer from an independent session"
    );
    assert_eq!(fetched.archive_bytes, archive);
    assert_eq!(fetched.content_sha256, content_sha256);
    assert_eq!(fetched.entry.kind, SpotEntryKind::Redirect);
    assert_eq!(
        (
            &*fetched.entry.group,
            &*fetched.entry.name,
            &*fetched.entry.version
        ),
        (GROUP, NAME, VERSION)
    );
    assert_eq!(
        (
            &*fetched.lock_record.group,
            &*fetched.lock_record.name,
            &*fetched.lock_record.version
        ),
        (GROUP, NAME, VERSION)
    );
    assert_eq!(
        materialize_verified_package(&fetched, destination.path())
            .unwrap()
            .content_sha256,
        content_sha256
    );
    assert_eq!(
        fs::read(destination.path().join("payload.bin")).unwrap(),
        original_payload
    );
    let announcements = tracker.announces();
    let peers = announcements
        .iter()
        .map(|a| a.peer_id.clone())
        .collect::<BTreeSet<_>>();
    let ports = announcements
        .iter()
        .map(|a| a.port)
        .collect::<BTreeSet<_>>();
    assert_eq!(
        peers.len(),
        2,
        "two independent librqbit peer identities required"
    );
    assert_eq!(
        ports.len(),
        2,
        "author and reader must not share a listener"
    );
    assert!(
        announcements
            .iter()
            .all(|a| a.info_hash == announcements[0].info_hash)
    );
    let deadline = Instant::now() + Duration::from_secs(5);
    while !seeder
        .live_stats()
        .iter()
        .any(|stats| stats.uploaded_bytes > 0)
        && Instant::now() < deadline
    {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(
        seeder
            .live_stats()
            .iter()
            .any(|stats| stats.uploaded_bytes > 0),
        "real peer-wire upload required"
    );
    seeder.stop().unwrap();
    drop(client);
    let telegram_before = telegram.with_state(|s| s.recorded_calls().len()).unwrap();
    let tracker_before = tracker.calls();
    let offline = SpotCatalogClient::open(
        &reader_registry,
        reader_dir.path(),
        telegram.clone(),
        true,
        Some(created.peer.id),
    )
    .unwrap()
    .with_torrent_session_overrides(TorrentSessionOverrides::loopback_only());
    let replay = offline
        .fetch_package_default(GROUP, NAME, VERSION, Some(&fetched.lock_record))
        .unwrap();
    assert!(replay.from_cache);
    assert_eq!(replay.archive_bytes, archive);
    assert_eq!(replay.content_sha256, content_sha256);
    assert!(
        offline
            .fetch_package_default(GROUP, NAME, "9.9.9", None)
            .is_err()
    );
    assert_eq!(
        telegram.with_state(|s| s.recorded_calls().len()).unwrap(),
        telegram_before
    );
    assert_eq!(
        tracker.calls(),
        tracker_before,
        "offline replay must not announce"
    );
}

#[allow(clippy::too_many_arguments)]
fn check_payload_security(
    mode: Mode,
    metainfo: &[u8],
    payload: &[u8],
    archive: &[u8],
    original: &[u8],
    protection: &SpotProtection,
    repo_id: &str,
    pub_id: &str,
) {
    if matches!(mode, Mode::Encrypted) {
        assert!(payload.starts_with(b"VBSP"));
        for forbidden in [
            b"vibe.toml".as_slice(),
            NAME.as_bytes(),
            GROUP.as_bytes(),
            &original[..64],
            &archive[..64],
        ] {
            assert!(!metainfo.windows(forbidden.len()).any(|w| w == forbidden));
            assert!(!payload.windows(forbidden.len()).any(|w| w == forbidden));
        }
        let wrong_key = SpotProtection::Encrypted(SpotKey::from_bytes([0x99; 32]));
        assert!(matches!(
            open_torrent_payload(payload, &wrong_key, repo_id, Some(pub_id)),
            Err(SpotWireError::AuthenticationFailed)
        ));
        assert!(open_torrent_payload(payload, protection, "wrong-repo", Some(pub_id)).is_err());
        assert!(open_torrent_payload(payload, protection, repo_id, Some("wrong-pub")).is_err());
        assert!(
            open_torrent_payload(archive, protection, repo_id, Some(pub_id)).is_err(),
            "encrypted enrollment must not downgrade"
        );
        let mut tampered = payload.to_vec();
        *tampered.last_mut().unwrap() ^= 1;
        assert!(matches!(
            open_torrent_payload(&tampered, protection, repo_id, Some(pub_id)),
            Err(SpotWireError::AuthenticationFailed)
        ));
    } else {
        assert_eq!(
            payload, archive,
            "plain/raw swarm file must be the exact archive"
        );
    }
    assert!(
        extract_verified_package(archive, Some(GROUP), Some(NAME), Some("9.9.9"), None).is_err()
    );
    assert!(
        extract_verified_package(
            archive,
            Some(GROUP),
            Some(NAME),
            Some(VERSION),
            Some(&"0".repeat(64))
        )
        .is_err()
    );
}
