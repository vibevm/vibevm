//! Raw document bytes and canonical package identity are independent checks.
use vibe_registry::spot::wire::*;
#[test]
fn deterministic_archives_and_verified_stage() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("vibe.toml"),"[package]\ngroup='org.demo'\nname='fixture'\nversion='1.0.0'\nkind='flow'\nlicense='UPL-1.0'\ndescription='example'\n").unwrap();
    std::fs::write(dir.path().join("run"), "fixture").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(
            dir.path().join("run"),
            std::fs::Permissions::from_mode(0o755),
        )
        .unwrap();
    }
    let (z, content) = pack_package_dir_zip(dir.path()).unwrap();
    assert_eq!(z, pack_package_dir_zip(dir.path()).unwrap().0);
    let (t, ct) = pack_package_dir(dir.path()).unwrap();
    assert_eq!(ct, content);
    for bytes in [&t, &z] {
        let d = raw::digest(bytes);
        let stage =
            extract_and_verify_raw_archive(bytes, &d, &content, "org.demo", "fixture", "1.0.0")
                .unwrap();
        assert_eq!(stage.content_sha256(), content);
        assert!(
            extract_and_verify_raw_archive(
                bytes,
                &"0".repeat(64),
                &content,
                "org.demo",
                "fixture",
                "1.0.0"
            )
            .is_err()
        );
        assert!(
            extract_and_verify_raw_archive(bytes, &d, &content, "org.demo", "fixture", "2.0.0")
                .is_err()
        );
    }
}
#[test]
fn raw_index_and_settings_reject_mismatch() {
    let s = SpotMetaSnapshot::empty("spotrepo_fixture");
    let (b, d) = encode_raw_meta(&s).unwrap();
    assert!(b.starts_with(b"{\n"));
    assert_eq!(decode_raw_meta(&b, Some(&s.repo_id)).unwrap(), (s, d));
    assert!(decode_raw_meta(&b, Some("other")).is_err());
    let cfg = "name='fixture'\ntype='spot'\ncarrier='raw'\nkey_ref='forbidden'\n[registry]\nurl='https://t.me/example'\n";
    assert!(toml::from_str::<vibe_core::manifest::RegistrySection>(cfg).is_err());
}
