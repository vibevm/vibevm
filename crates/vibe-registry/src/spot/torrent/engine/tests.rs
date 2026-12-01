use super::*;

#[test]
fn bad_metainfo_rejected_before_destination_is_created() {
    let root = tempfile::tempdir().unwrap();
    let destination = root.path().join("absent");
    let result = TorrentEngine::download_once(
        &TorrentSettings::default(),
        Some(b"not a torrent"),
        "",
        &[],
        &destination,
        Duration::from_secs(1),
        Some(&TorrentSessionOverrides::loopback_only()),
    );
    assert!(matches!(result, Err(SpotTorrentError::InvalidMetainfo(_))));
    assert!(!destination.exists());
}
#[test]
fn loopback_override_rejects_external_default_trackers_without_network() {
    let root = tempfile::tempdir().unwrap();
    let settings = TorrentSettings {
        default_trackers: vec!["https://example.invalid/announce".into()],
        ..Default::default()
    };
    assert!(
        TorrentEngine::new(
            &settings,
            root.path(),
            Some(&TorrentSessionOverrides::loopback_only())
        )
        .is_err()
    );
}
#[test]
fn session_lifecycle_is_safe_in_current_thread_runtime() {
    let root = tempfile::tempdir().unwrap();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        let engine = TorrentEngine::new(
            &TorrentSettings::default(),
            root.path(),
            Some(&TorrentSessionOverrides::loopback_only()),
        )
        .unwrap();
        let address = engine.listen_addr().unwrap();
        assert!(address.ip().is_loopback());
        assert_ne!(address.port(), 0);
        assert_eq!(engine.session.announce_port(), Some(address.port()));
        assert!(engine.live_stats().is_empty());
        engine.stop().unwrap();
        drop(engine);
    });
}
#[test]
fn rate_limit_rejects_zero_and_overflow() {
    assert!(rate_limit(Some(0)).is_err());
    assert!(rate_limit(Some(u64::MAX)).is_err());
    assert_eq!(rate_limit(Some(12)).unwrap().unwrap().get(), 12 * 1024);
    assert!(rate_limit(None).unwrap().is_none());
}
