use super::*;

fn package(id: &str) -> ManagedPackage {
    ManagedPackage {
        id: id.into(),
        path: format!("/workspace/{id}"),
        staged: false,
    }
}

fn area(id: &str, members: &[&str]) -> ContribArea {
    ContribArea {
        id: id.into(),
        name: id.into(),
        package_ids: members.iter().map(|s| (*s).into()).collect(),
        unstaged_package_ids: Vec::new(),
    }
}

fn fixture() -> (tempfile::TempDir, TuiStoreLayout) {
    let dir = tempfile::tempdir().unwrap();
    let layout = TuiStoreLayout::from_settings_dir(dir.path());
    (dir, layout)
}

#[test]
fn default_builtins_and_load_are_read_only() {
    let (dir, layout) = fixture();
    let store = ContribStore::load(&layout);
    assert_eq!(store, ContribStore::default());
    assert!(!dir.path().join("tui").exists());
    assert_eq!(store.areas[0].name, "Everything");
    assert_eq!(store.areas[1].name, "Default");
    assert_eq!(store.default_area_id, EVERYTHING_AREA_ID);
}

#[test]
fn membership_and_staging_roundtrip() {
    let (_dir, layout) = fixture();
    let mut store = ContribStore::default();
    store.areas.push(area("release", &[]));
    assert!(store.manage(package("one"), Some(DEFAULT_AREA_ID)));
    assert!(store.manage(package("two"), Some("release")));
    assert!(store.set_staged("two", true));
    assert!(!store.set_staged("missing", true));
    store.default_area_id = "release".into();
    store.area_publish_defaults.push(AreaPublishDefaults {
        area_id: "release".into(),
        settings: PublishSettings {
            target_alias: "registry".into(),
            zip: true,
            ..Default::default()
        },
    });
    store.package_publish_defaults.push(PackagePublishDefaults {
        package_id: "two".into(),
        settings: PublishSettings {
            target_alias: "local".into(),
            replace: true,
            delete_old: true,
            ..Default::default()
        },
    });
    store.save(&layout).unwrap();
    let loaded = ContribStore::load(&layout);
    assert_eq!(loaded, store);
    assert_eq!(loaded.areas[0].package_ids, ["one", "two"]);
    assert_eq!(loaded.areas[1].package_ids, ["one"]);
    assert_eq!(loaded.areas[2].package_ids, ["two"]);
    assert!(loaded.managed_packages[1].staged);
    assert!(layout.contrib_file().is_file());
}

#[test]
fn repair_builtins_deduplicate_and_prune_references() {
    let mut store = ContribStore {
        managed_packages: vec![package("one"), package("one"), package("two")],
        areas: vec![
            area("default", &["one", "one", "unknown"]),
            area("everything", &["unknown"]),
            area("release", &["two", "one", "two", "unknown"]),
            area("release", &["one"]),
        ],
        default_area_id: "unknown".into(),
        area_publish_defaults: vec![AreaPublishDefaults {
            area_id: "unknown".into(),
            ..Default::default()
        }],
        package_publish_defaults: vec![PackagePublishDefaults {
            package_id: "unknown".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    store.sanitize();
    assert_eq!(store.managed_packages.len(), 2);
    assert_eq!(store.areas.len(), 3);
    assert_eq!(store.areas[0].name, "Everything");
    assert_eq!(store.areas[0].package_ids, ["one", "two"]);
    assert_eq!(store.areas[1].name, "default");
    assert_eq!(store.areas[1].package_ids, ["one"]);
    assert_eq!(store.areas[2].package_ids, ["two", "one"]);
    assert_eq!(store.default_area_id, EVERYTHING_AREA_ID);
    assert!(store.area_publish_defaults.is_empty());
    assert!(store.package_publish_defaults.is_empty());
    let clean = store.clone();
    store.sanitize();
    assert_eq!(store, clean);
    store.default_area_id = EVERYTHING_AREA_ID.into();
    store.sanitize();
    assert_eq!(store.default_area_id, EVERYTHING_AREA_ID);
}

#[test]
fn manage_updates_preserve_membership_and_reject_bad_targets() {
    let mut store = ContribStore::default();
    store.areas.push(area("release", &[]));
    assert!(store.manage(package("one"), Some(DEFAULT_AREA_ID)));
    let mut changed = package("one");
    changed.path = "/workspace/moved".into();
    changed.staged = true;
    assert!(store.manage(changed, Some("release")));
    assert_eq!(store.managed_packages.len(), 1);
    assert_eq!(store.areas[1].package_ids, ["one"]);
    assert_eq!(store.areas[2].package_ids, ["one"]);
    assert!(!store.manage(package("two"), Some("absent")));
    assert!(store.manage(package("two"), Some(EVERYTHING_AREA_ID)));
    assert!(!store.manage(
        ManagedPackage {
            id: "two".into(),
            path: "/workspace/moved".into(),
            staged: false
        },
        None
    ));
    assert!(!store.manage(package("token"), None));
    assert_eq!(store.managed_packages.len(), 2);
}

#[test]
fn schema_and_malformed_files_fall_back_without_rewriting() {
    let (_dir, layout) = fixture();
    std::fs::create_dir_all(layout.contrib_dir()).unwrap();
    let path = layout.contrib_file();
    for input in [
        "not = [toml",
        "schema = 2",
        "schema = 0",
        "schema = -1",
        "schema = 'one'",
        "schema = 4294967296",
        "schema = 1\nmanaged_packages = 'wrong'",
        "schema = 2\ndefault_area_id = 'release'\n[[areas]]\nid = 'release'\nname = 'Release'",
    ] {
        std::fs::write(&path, input).unwrap();
        assert_eq!(
            ContribStore::load(&layout),
            ContribStore::default(),
            "{input}"
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), input);
    }
    let parsed: ContribStore = toml::from_str("default_area_id = 'release'").unwrap();
    assert_eq!(parsed.schema, 0);
}

#[test]
fn unknown_fields_are_ignored_and_never_reserialized() {
    let (_dir, layout) = fixture();
    std::fs::create_dir_all(layout.contrib_dir()).unwrap();
    let path = layout.contrib_file();
    std::fs::write(&path, "schema = 1\ntoken = 'PRIVATE'\n[[managed_packages]]\nid = 'one'\npath = '/workspace/one'\npassword = 'PRIVATE'\n").unwrap();
    let store = ContribStore::load(&layout);
    assert_eq!(store.managed_packages, [package("one")]);
    store.save(&layout).unwrap();
    let text = std::fs::read_to_string(path).unwrap();
    assert!(!text.contains("PRIVATE"));
    assert!(!text.contains("password"));
    assert!(!text.contains("token"));
}

#[test]
fn sanitize_every_untrusted_field_before_write_and_after_load() {
    let (_dir, layout) = fixture();
    for hostile in [
        "secret",
        "token",
        "password",
        "https://bad",
        "t.me/joinchat/x",
        "api_key",
        "bearer",
        "phone",
        "+123456789",
        "123456789",
        "123-456-7890",
        "bad\nname",
        "bad@name",
        "bad?key=x",
        "bad#fragment",
        "session",
        &"a".repeat(2049),
    ] {
        let mut store = ContribStore {
            managed_packages: vec![
                package("one"),
                package(hostile),
                ManagedPackage {
                    id: "two".into(),
                    path: format!("/workspace/{hostile}"),
                    staged: true,
                },
            ],
            ..Default::default()
        };
        store.areas.push(area(hostile, &["one"]));
        store.areas.push(ContribArea {
            id: "label".into(),
            name: hostile.into(),
            package_ids: vec![],
            unstaged_package_ids: Vec::new(),
        });
        store.default_area_id = hostile.into();
        store.area_publish_defaults = vec![
            AreaPublishDefaults {
                area_id: "default".into(),
                settings: PublishSettings {
                    target_alias: hostile.into(),
                    delete_old: true,
                    ..Default::default()
                },
            },
            AreaPublishDefaults {
                area_id: hostile.into(),
                ..Default::default()
            },
        ];
        store.package_publish_defaults = vec![
            PackagePublishDefaults {
                package_id: "one".into(),
                settings: PublishSettings {
                    target_alias: hostile.into(),
                    delete_old: true,
                    ..Default::default()
                },
            },
            PackagePublishDefaults {
                package_id: hostile.into(),
                ..Default::default()
            },
        ];
        // Bypass the save boundary to exercise sanitization of hostile persisted input.
        let raw = toml::to_string(&store).unwrap();
        std::fs::create_dir_all(layout.contrib_dir()).unwrap();
        std::fs::write(layout.contrib_file(), raw).unwrap();
        let loaded = ContribStore::load(&layout);
        assert_eq!(loaded.managed_packages, [package("one")], "{hostile}");
        assert_eq!(loaded.areas.len(), 2, "{hostile}");
        assert_eq!(loaded.default_area_id, EVERYTHING_AREA_ID);
        assert_eq!(loaded.area_publish_defaults.len(), 1);
        assert_eq!(loaded.package_publish_defaults.len(), 1);
        assert!(
            loaded.area_publish_defaults[0]
                .settings
                .target_alias
                .is_empty()
        );
        assert!(!loaded.package_publish_defaults[0].settings.delete_old);
        store.save(&layout).unwrap();
        assert_eq!(ContribStore::load(&layout), loaded);
    }
}

#[test]
fn bounded_collections_and_duplicate_defaults() {
    let mut store = ContribStore {
        managed_packages: (0..MAX_PACKAGES + 10)
            .map(|i| package(&format!("p-{i}")))
            .collect(),
        areas: (0..MAX_AREAS + 10)
            .map(|i| area(&format!("area-{i}"), &["p-0", "absent"]))
            .collect(),
        area_publish_defaults: (0..MAX_AREAS + 10)
            .flat_map(|i| {
                let entry = AreaPublishDefaults {
                    area_id: format!("area-{i}"),
                    ..Default::default()
                };
                [entry.clone(), entry]
            })
            .collect(),
        package_publish_defaults: (0..MAX_PACKAGES + 10)
            .flat_map(|i| {
                let entry = PackagePublishDefaults {
                    package_id: format!("p-{i}"),
                    ..Default::default()
                };
                [entry.clone(), entry]
            })
            .collect(),
        ..Default::default()
    };
    store.sanitize();
    assert_eq!(store.managed_packages.len(), MAX_PACKAGES);
    assert_eq!(store.areas.len(), MAX_AREAS);
    assert_eq!(store.area_publish_defaults.len(), MAX_AREAS - 1);
    assert_eq!(store.package_publish_defaults.len(), MAX_PACKAGES);
    assert_eq!(store.areas[0].package_ids.len(), MAX_PACKAGES);
    assert!(!store.manage(package("extra"), None));
    let stable = store.clone();
    store.sanitize();
    assert_eq!(stable, store);
}
