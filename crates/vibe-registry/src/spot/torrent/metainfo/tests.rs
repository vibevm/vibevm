use super::*;

// Small explicit bencode fixtures exercise untrusted metadata without a swarm.
fn torrent(info: &[u8]) -> Vec<u8> {
    let mut bytes = b"d4:info".to_vec();
    bytes.extend_from_slice(info);
    bytes.push(b'e');
    bytes
}
fn single(name: &str, length: u64, piece_length: u32) -> Vec<u8> {
    let mut info = format!(
        "d6:lengthi{length}e4:name{}:{name}12:piece lengthi{piece_length}e6:pieces20:",
        name.len()
    )
    .into_bytes();
    info.extend_from_slice(&[0; 20]);
    info.push(b'e');
    torrent(&info)
}
#[test]
fn rejects_unsafe_names_and_sizes() {
    for name in [
        "../escape",
        "a/b",
        "a\\b",
        "C:escape",
        ".",
        "..",
        "NUL",
        "com1.txt",
        "trailing.",
        "\u{0}",
    ] {
        assert!(
            inspect_torrent_bytes(&single(name, 1, 16384)).is_err(),
            "{name:?}"
        );
    }
    assert!(inspect_torrent_bytes(&single(&"a".repeat(241), 1, 16384)).is_err());
    assert!(inspect_torrent_bytes(&single("payload", MAX_PAYLOAD_BYTES + 1, 16384)).is_err());
    assert!(inspect_torrent_bytes(&single("payload", 0, 16384)).is_err());
    assert!(inspect_torrent_bytes(&single("payload", 1, 0)).is_err());
    assert!(inspect_torrent_bytes(&single("payload", 32769, 16384)).is_err());
    assert!(inspect_torrent_bytes(&vec![0; MAX_TORRENT_BYTES + 1]).is_err());
}
#[test]
fn rejects_multi_file_even_when_total_small() {
    let info = b"d5:filesld6:lengthi1e4:pathl7:payloadeee4:name6:bundle12:piece lengthi16384e6:pieces20:00000000000000000000e";
    assert!(inspect_torrent_bytes(&torrent(info)).is_err());
}
#[test]
fn ordinary_single_file_summary_is_canonical() {
    let bytes = single("payload.vbsp", 1, 16384);
    let meta = inspect_torrent_bytes(&bytes).unwrap();
    assert_eq!(meta.total_bytes, 1);
    assert_eq!(meta.filename, "payload.vbsp");
    assert_eq!(meta.name, meta.filename);
    assert_eq!(meta.info_hash_hex.len(), 40);
    assert_eq!(
        meta.magnet_uri,
        format!("magnet:?xt=urn:btih:{}", meta.info_hash_hex)
    );
}
#[test]
fn create_then_inspect_single_file() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("opaque.vbsp");
    std::fs::write(&file, vec![7; 128 * 1024]).unwrap();
    let trackers = vec!["http://127.0.0.1:12345/announce".to_owned()];
    let created = create_single_file_torrent(&file, &trackers, None).unwrap();
    let parsed = inspect_torrent_bytes(&created.torrent_bytes).unwrap();
    assert_eq!(parsed.info_hash_hex, created.info_hash_hex);
    assert_eq!(parsed.magnet_uri, created.magnet_uri);
    assert_eq!(parsed.total_bytes, 128 * 1024);
    assert_eq!(parsed.trackers, trackers);
    assert_eq!(parsed.filename, "opaque.vbsp");
    assert!(create_single_file_torrent(dir.path(), &[], None).is_err());
}
#[test]
fn loopback_policy_rejects_dns_and_external_trackers() {
    for tracker in [
        "https://example.invalid/announce",
        "http://localhost:9000/announce",
        "udp://10.0.0.1:9000/announce",
        "file:///tmp/announce",
    ] {
        assert!(validate_trackers(&[tracker.into()], true).is_err());
    }
    assert!(
        validate_trackers(
            &[
                "http://127.0.0.1:9000/announce".into(),
                "udp://[::1]:9001/announce".into()
            ],
            true
        )
        .is_ok()
    );
}
#[test]
fn creation_at_exact_piece_boundary_remains_valid() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("boundary.vbsp");
    std::fs::write(&file, vec![1; 256 * 1024]).unwrap();
    let created = create_single_file_torrent(&file, &[], None).unwrap();
    assert_eq!(
        inspect_torrent_bytes(&created.torrent_bytes)
            .unwrap()
            .total_bytes,
        256 * 1024
    );
}
#[test]
fn sync_creation_works_inside_current_thread_runtime() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("payload.vbsp");
    std::fs::write(&file, b"bounded payload").unwrap();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        assert!(create_single_file_torrent(&file, &[], None).is_ok());
    });
}
