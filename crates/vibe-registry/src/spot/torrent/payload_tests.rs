use super::*;
use crate::spot::wire::{SpotKey, VBSP_SUITE_PLAIN};

fn encrypted() -> SpotProtection {
    SpotProtection::Encrypted(SpotKey::from_bytes([7; 32]))
}

#[test]
fn encrypted_roundtrip_is_opaque_and_nonce_is_fresh() {
    let stage = tempfile::tempdir().unwrap();
    let archive = b"vibe.toml private-package-name secret package file contents";
    let key = encrypted();
    let prepared = prepare_torrent_payload(
        archive,
        &key,
        "repo",
        "publication",
        stage.path(),
        false,
        "private-group",
        "private-name",
        "private-version",
    )
    .unwrap();
    assert_eq!(prepared.filename, "publication.vbsp");
    for secret in [
        b"vibe.toml".as_slice(),
        b"private-package-name",
        b"secret package file contents",
    ] {
        assert!(
            !prepared
                .bytes
                .windows(secret.len())
                .any(|window| window == secret)
        );
    }
    assert_eq!(prepared.bytes, std::fs::read(&prepared.path).unwrap());
    assert_eq!(prepared.payload_doc_sha256, digest(&prepared.bytes));
    assert_eq!(
        open_torrent_payload(&prepared.bytes, &key, "repo", Some("publication")).unwrap(),
        archive
    );
    let second = prepare_torrent_payload(
        archive,
        &key,
        "repo",
        "publication",
        stage.path(),
        false,
        "g",
        "n",
        "v",
    )
    .unwrap();
    assert_ne!(prepared.bytes, second.bytes);
    let wrong = SpotProtection::Encrypted(SpotKey::from_bytes([8; 32]));
    assert!(matches!(
        open_torrent_payload(&prepared.bytes, &wrong, "repo", None),
        Err(SpotWireError::AuthenticationFailed)
    ));
    assert!(open_torrent_payload(&prepared.bytes, &key, "other-repo", None).is_err());
    assert!(
        open_torrent_payload(&prepared.bytes, &key, "repo", Some("other-publication")).is_err()
    );
    let mut tampered = prepared.bytes;
    *tampered.last_mut().unwrap() ^= 1;
    assert!(matches!(
        open_torrent_payload(&tampered, &key, "repo", None),
        Err(SpotWireError::AuthenticationFailed)
    ));
}

#[test]
fn plain_and_raw_preserve_exact_archive_bytes() {
    let stage = tempfile::tempdir().unwrap();
    for (key, zip, expected) in [
        (SpotProtection::Plain, false, "name-1.0.tar.gz"),
        (SpotProtection::Raw, false, "name-1.0.tar.gz"),
        (SpotProtection::Raw, true, "name-1.0.zip"),
    ] {
        let prepared = prepare_torrent_payload(
            b"exact archive",
            &key,
            "repo",
            "publication",
            stage.path(),
            zip,
            "group",
            "name",
            "1.0",
        )
        .unwrap();
        assert_eq!(prepared.filename, expected);
        assert_eq!(prepared.bytes, b"exact archive");
        assert_eq!(
            open_torrent_payload(&prepared.bytes, &key, "repo", None).unwrap(),
            b"exact archive"
        );
        assert!(open_torrent_payload(&prepared.bytes, &encrypted(), "repo", None).is_err());
    }
}

#[test]
fn encrypted_enrollment_rejects_plain_suite_wrong_kind_and_multipart() {
    let mut header = VbspHeader {
        version: VBSP_VERSION_1,
        suite: VBSP_SUITE_PLAIN,
        kind: SpotDocumentKind::Package,
        flags: 0,
        part_index: 0,
        part_count: 1,
        repo_id: "repo".into(),
        pub_id: "pub".into(),
    };
    let blob = seal_vbsp_chunk(&header, &SpotProtection::Plain, [0; 12], b"archive").unwrap();
    assert!(matches!(
        open_torrent_payload(&blob, &encrypted(), "repo", None),
        Err(SpotWireError::UnsupportedSuite(_))
    ));
    header.suite = VBSP_SUITE_CHACHA20_POLY1305;
    header.kind = SpotDocumentKind::Meta;
    let blob = seal_vbsp_chunk(&header, &encrypted(), [1; 12], b"archive").unwrap();
    assert!(open_torrent_payload(&blob, &encrypted(), "repo", None).is_err());
    header.kind = SpotDocumentKind::Package;
    header.part_count = 2;
    let blob = seal_vbsp_chunk(&header, &encrypted(), [2; 12], b"archive").unwrap();
    assert!(open_torrent_payload(&blob, &encrypted(), "repo", None).is_err());
}

#[test]
fn refuses_path_traversal_before_staging() {
    let stage = tempfile::tempdir().unwrap();
    assert!(
        prepare_torrent_payload(
            b"archive",
            &SpotProtection::Plain,
            "repo",
            "pub",
            stage.path(),
            false,
            "g",
            "../escape",
            "v"
        )
        .is_err()
    );
    assert!(
        prepare_torrent_payload(
            b"archive",
            &encrypted(),
            "repo",
            "../pub",
            stage.path(),
            false,
            "g",
            "n",
            "v"
        )
        .is_err()
    );
}

#[cfg(unix)]
#[test]
fn refuses_symlink_staging_root_and_payload() {
    let stage = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let alias = stage.path().join("alias");
    std::os::unix::fs::symlink(outside.path(), &alias).unwrap();
    assert!(
        prepare_torrent_payload(
            b"archive",
            &encrypted(),
            "repo",
            "pub",
            &alias,
            false,
            "g",
            "n",
            "v"
        )
        .is_err()
    );
    let victim = outside.path().join("victim");
    std::fs::write(&victim, b"untouched").unwrap();
    std::os::unix::fs::symlink(&victim, stage.path().join("n-v.tar.gz")).unwrap();
    assert!(
        prepare_torrent_payload(
            b"archive",
            &SpotProtection::Plain,
            "repo",
            "pub",
            stage.path(),
            false,
            "g",
            "n",
            "v"
        )
        .is_err()
    );
    assert_eq!(std::fs::read(victim).unwrap(), b"untouched");
}
