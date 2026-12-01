use super::*;

fn cache_path(settings: &Path) -> PathBuf {
    let path = settings.join("tui/packs/publish-defaults.json");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    path
}

fn package(root: &Path, name: &str, description: &str) {
    std::fs::create_dir_all(root).unwrap();
    std::fs::write(root.join("vibe.toml"), format!(
        "[package]\ngroup='org.example'\nname='{name}'\nversion='1.2.3'\nkind='feat'\ndescription='{description}'\n"
    )).unwrap();
}
fn row(name: &str, version: &str, caption: &str) -> PackageRow {
    PackageRow {
        group: "org.example".into(),
        name: name.into(),
        version: version.into(),
        kind: "feat".into(),
        description: caption.into(),
        post_msg_id: None,
        content_sha256: None,
        repo: "spot".into(),
    }
}

#[test]
fn detects_manifest_caption_and_local_cover() {
    let t = tempfile::tempdir().unwrap();
    package(t.path(), "demo", "Manifest caption");
    std::fs::write(t.path().join("icon.png"), b"png").unwrap();
    let d = PublishDefaults::open_at(None, t.path(), "spot", None, &[]);
    assert_eq!(d.detected.unwrap().coordinate(), "org.example/demo@1.2.3");
    assert_eq!(d.text_buffer, "Manifest caption");
    assert_eq!(d.image, t.path().join("icon.png").to_string_lossy());
}

#[test]
fn readme_uses_first_prose_paragraph_not_title_or_code() {
    let t = tempfile::tempdir().unwrap();
    package(t.path(), "demo", "");
    std::fs::write(
        t.path().join("README.md"),
        "# Title\n\n```sh\nignore\n```\n\nFirst line\nвторая строка\n\nSecond paragraph",
    )
    .unwrap();
    let d = PublishDefaults::open_at(None, t.path(), "spot", None, &[]);
    assert_eq!(d.text_buffer, "First line вторая строка");
}

#[test]
fn selected_caption_and_any_matching_version_enable_replace() {
    let t = tempfile::tempdir().unwrap();
    package(t.path(), "demo", "Manifest");
    let old = row("demo", "1.0.0", "Highlighted caption");
    let exact = row("demo", "1.2.3", "Exact version caption");
    let d = PublishDefaults::open_at(None, t.path(), "spot", Some(&old), &[exact]);
    assert_eq!(d.text_buffer, "Highlighted caption");
    assert!(d.replace);
    assert!(d.replace_hint.unwrap().contains("1.2.3"));
}

#[test]
fn exact_version_caption_precedes_other_versions_without_selection() {
    let t = tempfile::tempdir().unwrap();
    package(t.path(), "demo", "Manifest");
    let d = PublishDefaults::open_at(
        None,
        t.path(),
        "spot",
        None,
        &[row("demo", "1.0.0", "Old"), row("demo", "1.2.3", "Current")],
    );
    assert_eq!(d.text_buffer, "Current");
    assert!(d.replace);
}

#[test]
fn foreign_rows_and_preferences_never_cross_package_or_repo() {
    let t = tempfile::tempdir().unwrap();
    let cache = cache_path(t.path());
    package(t.path(), "one", "One");
    let mut d = PublishDefaults::open_at(Some(&cache), t.path(), "spot", None, &[]);
    d.filename = "one.zip".into();
    d.zip = true;
    d.remember_success("spot");
    package(t.path(), "two", "Two");
    let selected = row("one", "1.2.3", "Wrong caption");
    d.redetect(
        t.path(),
        ".",
        "spot",
        Some(&selected),
        std::slice::from_ref(&selected),
    );
    assert_eq!(d.text_buffer, "Two");
    assert!(d.filename.is_empty());
    assert!(!d.zip);
    assert!(!d.replace);
    let other = PublishDefaults::open_at(
        Some(&cache),
        t.path(),
        "other",
        Some(&selected),
        std::slice::from_ref(&selected),
    );
    assert_eq!(other.text_buffer, "Two");
    assert!(!other.replace);
}

#[test]
fn preferences_roundtrip_with_highest_precedence_but_same_version_is_safe() {
    let t = tempfile::tempdir().unwrap();
    let cache = cache_path(t.path());
    package(t.path(), "demo", "Manifest");
    let mut d = PublishDefaults::open_at(Some(&cache), t.path(), "spot", None, &[]);
    d.message_source = "file".into();
    d.message_file = "caption.md".into();
    d.filename = "archive.zip".into();
    d.zip = true;
    d.new_meta = true;
    d.text_buffer = "Never persist caption".into();
    d.remember_success("spot");
    let d = PublishDefaults::open_at(
        Some(&cache),
        t.path(),
        "spot",
        None,
        &[row("demo", "1.2.3", "Existing")],
    );
    assert_eq!(d.text_buffer, "Existing");
    assert_eq!(d.message_source, "file");
    assert_eq!(
        d.message_file,
        t.path().join("caption.md").to_string_lossy()
    );
    assert_eq!(d.filename, "archive.zip");
    assert!(d.zip && d.replace && d.new_meta);
    assert!(
        !std::fs::read_to_string(cache)
            .unwrap()
            .contains("Never persist caption")
    );
}

#[test]
fn directory_edit_clears_stale_state_and_does_not_restore_last_directory() {
    let t = tempfile::tempdir().unwrap();
    let cache = cache_path(t.path());
    package(t.path(), "demo", "Description");
    let mut d = PublishDefaults::open_at(Some(&cache), t.path(), "spot", None, &[]);
    d.zip = true;
    d.remember_success("spot");
    d.redetect(
        t.path(),
        "missing",
        "spot",
        Some(&row("demo", "1.2.3", "Old")),
        &[],
    );
    assert!(d.detected.is_none());
    assert!(d.text_buffer.is_empty());
    assert!(d.image.is_empty());
    assert!(!d.zip && !d.replace);
    assert_eq!(d.package_dir, "missing");
}

#[test]
fn last_directory_is_per_repo_and_not_a_license_to_reuse_other_preferences() {
    let t = tempfile::tempdir().unwrap();
    let root = t.path().join("root");
    std::fs::create_dir_all(&root).unwrap();
    let pkg = t.path().join("pkg");
    package(&pkg, "demo", "Caption");
    let cache = cache_path(t.path());
    let d = PublishDefaults::open_at(Some(&cache), &pkg, "spot", None, &[]);
    d.remember_success("spot");
    let d = PublishDefaults::open_at(Some(&cache), &root, "spot", None, &[]);
    assert_eq!(d.package_dir, pkg.to_string_lossy());
    assert_eq!(d.text_buffer, "Caption");
    let d = PublishDefaults::open_at(Some(&cache), &root, "other", None, &[]);
    assert_eq!(d.package_dir, ".");
    assert!(d.detected.is_none());
}

#[test]
fn persistence_is_allowlisted_bounded_and_rejects_secret_values() {
    let t = tempfile::tempdir().unwrap();
    let cache = cache_path(t.path());
    package(t.path(), "demo", "token=DO_NOT_STORE");
    let mut d = PublishDefaults::open_at(Some(&cache), t.path(), "spot", None, &[]);
    for value in [
        "https://t.me/+PRIVATE",
        "password=private",
        "api_token",
        "joinchat/PRIVATE",
        "bearer abc",
        "private\ncontrol",
    ] {
        d.filename = value.into();
        d.image = value.into();
        d.message_file = value.into();
        d.remember_success("spot");
        let text = std::fs::read_to_string(&cache).unwrap();
        assert!(!text.contains(value));
        assert!(!text.contains("DO_NOT_STORE"));
    }
    for i in 0..70 {
        d.identity = Some(("org.example".into(), format!("pkg{i}")));
        d.remember_success("spot");
    }
    let value: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&cache).unwrap()).unwrap();
    assert_eq!(value["entries"].as_array().unwrap().len(), 64);
    assert_eq!(
        std::fs::read_dir(cache.parent().unwrap()).unwrap().count(),
        1
    );
}

#[test]
fn malformed_oversized_and_unknown_secret_cache_are_ignored() {
    let t = tempfile::tempdir().unwrap();
    let cache = cache_path(t.path());
    package(t.path(), "demo", "Manifest");
    for text in [
        "not json".into(),
        "x".repeat(512 * 1024 + 1),
        "{\"entries\":[],\"token\":\"private\"}".into(),
    ] {
        std::fs::write(&cache, text).unwrap();
        let d = PublishDefaults::open_at(Some(&cache), t.path(), "spot", None, &[]);
        assert_eq!(d.text_buffer, "Manifest");
        assert!(!d.replace);
    }
}

#[test]
fn oversized_manifest_and_nonfiles_are_not_read() {
    let t = tempfile::tempdir().unwrap();
    std::fs::write(t.path().join("vibe.toml"), "x".repeat(256 * 1024 + 1)).unwrap();
    let d = PublishDefaults::open_at(None, t.path(), "spot", None, &[]);
    assert!(d.detected.is_none());
    std::fs::remove_file(t.path().join("vibe.toml")).unwrap();
    std::fs::create_dir(t.path().join("vibe.toml")).unwrap();
    assert!(read_text(&t.path().join("vibe.toml"), 1024).is_none());
}

#[cfg(unix)]
#[test]
fn symlink_manifest_is_not_followed() {
    let t = tempfile::tempdir().unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    package(elsewhere.path(), "demo", "Private");
    std::os::unix::fs::symlink(
        elsewhere.path().join("vibe.toml"),
        t.path().join("vibe.toml"),
    )
    .unwrap();
    assert!(
        PublishDefaults::open_at(None, t.path(), "spot", None, &[])
            .detected
            .is_none()
    );
}

#[test]
fn selected_row_without_manifest_prefills_caption_but_never_other_package_recents() {
    let t = tempfile::tempdir().unwrap();
    let cache = cache_path(t.path());
    let pkg = t.path().join("pkg");
    package(&pkg, "one", "First");
    let mut defaults = PublishDefaults::open_at(Some(&cache), &pkg, "spot", None, &[]);
    defaults.zip = true;
    defaults.remember_success("spot");
    let selected = row("two", "4.0.0", "Selected caption");
    let defaults = PublishDefaults::open_at(Some(&cache), t.path(), "spot", Some(&selected), &[]);
    assert_eq!(defaults.package_dir, ".");
    assert_eq!(defaults.text_buffer, "Selected caption");
    assert!(!defaults.zip);
    assert!(!defaults.replace);
    assert!(defaults.detected.is_none());
}

#[test]
fn legacy_defaults_migrate_only_on_save_to_real_store_location() {
    let t = tempfile::tempdir().unwrap();
    let settings = t.path().join("settings");
    let pkg = t.path().join("pkg");
    package(&pkg, "demo", "Caption must not persist");
    let primary = cache_path(&settings);
    let mut defaults = PublishDefaults::open_at(Some(&primary), &pkg, "spot", None, &[]);
    defaults.zip = true;
    defaults.filename = "saved.zip".into();
    defaults.remember_success("spot");
    let bytes = std::fs::read(&primary).unwrap();
    let legacy = settings.join("cache/tui-publish-defaults.json");
    std::fs::create_dir_all(legacy.parent().unwrap()).unwrap();
    // Historical caches have no schema marker.
    let mut value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    value.as_object_mut().unwrap().remove("schema");
    std::fs::write(&legacy, serde_json::to_vec(&value).unwrap()).unwrap();
    std::fs::remove_dir_all(settings.join("tui")).unwrap();
    let defaults = PublishDefaults::open_in(Some(&settings), &pkg, "spot", None, &[]);
    assert!(defaults.zip);
    assert_eq!(defaults.filename, "saved.zip");
    assert!(
        !settings.join("tui").exists(),
        "read must not migrate on disk"
    );
    defaults.remember_success("spot");
    assert!(primary.is_file());
    let persisted = std::fs::read_to_string(&primary).unwrap();
    assert!(persisted.contains("\"schema\":1"));
    assert!(!persisted.contains("Caption must not persist"));
    assert_eq!(
        std::fs::read(&legacy).unwrap(),
        serde_json::to_vec(&value).unwrap()
    );
    // A corrupt or future primary must never resurrect stale legacy defaults.
    for corrupt in ["not json", "{\"schema\":2,\"entries\":[]}"] {
        std::fs::write(&primary, corrupt).unwrap();
        let defaults = PublishDefaults::open_in(Some(&settings), &pkg, "spot", None, &[]);
        assert!(!defaults.zip);
        assert!(defaults.filename.is_empty());
    }
}

#[cfg(unix)]
#[test]
fn unsafe_primary_never_falls_back_to_legacy_or_follows_symlinks() {
    let t = tempfile::tempdir().unwrap();
    let pkg = t.path().join("pkg");
    let settings = t.path().join("settings");
    package(&pkg, "demo", "Manifest");
    let primary = cache_path(&settings);
    let outside = t.path().join("outside.json");
    std::fs::write(&outside, b"untouched").unwrap();
    std::os::unix::fs::symlink(&outside, &primary).unwrap();
    let d = PublishDefaults::open_in(Some(&settings), &pkg, "spot", None, &[]);
    d.remember_success("spot");
    assert_eq!(std::fs::read(&outside).unwrap(), b"untouched");
    assert!(
        std::fs::symlink_metadata(&primary)
            .unwrap()
            .file_type()
            .is_symlink()
    );
}
