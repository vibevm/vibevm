#[test]
fn w0b_direct_language_binding_selects_verified_sidecar() {
    let predecessor = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../vibevm/vibepacks")
        .join(GO_PROVIDER)
        .join("v1.0.13");
    let predecessor_before = project_snapshot(&predecessor);
    for version in ["1.0.15", "1.0.13"] {
        with_installed_packages(&format!(r#""lang:{GO_PROVIDER}" = "={version}""#), |root| {
            let root = root.canonicalize().unwrap();
            let slot = root
                .join("vibevm/vibedeps/org.vibevm.ai-native.go-ai-native-lang")
                .join(version);
            let config = root.join("verify-bindings.toml");
            fs::write(&config, format!("schema = 1\n{GO_ROW}")).unwrap();
            let before = project_snapshot(&root);
            let inv = inventory(&root);
            let (result, probes) = discover(&root, &config, GO_PROVIDER, &inv);
            assert_eq!(probes, [slot.join(SIDECAR)]);
            assert_eq!(
                inv.commands,
                [
                    vec!["list", "--kind", "stack", "--json"],
                    vec!["list", "--kind", "lang", "--json"],
                    vec!["extensions", "--json"]
                ]
            );
            assert!(
                project_snapshot(&root) == before,
                "inventory or discovery wrote to consumer"
            );
            if version == "1.0.13" {
                assert_eq!(result, Discovery::NotConfigured);
                return;
            }
            assert!(
                text(&slot.join("README.md"))
                    .contains("[Verify descriptor](verify-capability.toml)")
            );
            assert_eq!(
                result,
                Discovery::Selected(Capability {
                    schema: 1,
                    provider: GO_PROVIDER.into(),
                    version: "1.0.15".into(),
                    marker_syntax: "//spec:".into(),
                    verify: Verify {
                        command: [
                            "go",
                            "test",
                            "-mod=readonly",
                            "-count=1",
                            "-json",
                            "./cmd/demo"
                        ]
                        .map(str::to_owned)
                        .to_vec(),
                        working_dir: ".".into(),
                        read_only: true,
                        evidence_kind: "nonzero-test-run".into()
                    }
                })
            );
            check_binding_rejections(&root, &config, &inv);
            check_release_rejections(&root, &slot, &inv);
        });
    }
    assert!(
        predecessor_before == project_snapshot(&predecessor),
        "the source predecessor changed"
    );
}

#[test]
fn w0b_legacy_stack_cannot_supply_a_newer_verifier() {
    for (provider, targets) in [
        (GO_PROVIDER, r#"["."]"#),
        (RUST_PROVIDER, r#"["demo", "smoke"]"#),
        (TS_PROVIDER, r#"["tests/demo.test.js"]"#),
    ] {
        let stack = provider.strip_suffix("-lang").unwrap();
        let rust = provider == RUST_PROVIDER;
        let binding = format!(
            "schema = 1\n[[binding]]\nprovider = \"{provider}\"\nenabled = true\ntarget_args = {targets}\n"
        );
        let newer = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../vibevm/vibepacks")
            .join(provider)
            .join("v1.0.15")
            .canonicalize()
            .unwrap();
        let release_before = project_snapshot(&newer);
        with_installed_closure(
            &format!(r#""stack:{stack}" = "=1.0.13""#),
            rust,
            |project, _| {
                let root = project.canonicalize().unwrap();
                let config = root.join("verify-bindings.toml");
                let slot = root
                    .join("vibevm/vibedeps")
                    .join(provider.replace('/', "."))
                    .join("1.0.13");
                let descriptor = slot.join(SIDECAR);
                let before = project_snapshot(&root);
                assert!(!descriptor.try_exists().unwrap());
                let inv = inventory(&root);
                let lock: toml::Table = toml::from_str(&text(&root.join("vibe.lock"))).unwrap();
                for (kind, identity, listed) in [
                    ("stack", stack, &inv.stacks),
                    ("lang", provider, &inv.languages),
                ] {
                    let (group, name) = identity.split_once('/').unwrap();
                    let mut rows = lock["package"].as_array().unwrap().iter().filter(|row| {
                        row["kind"].as_str() == Some(kind)
                            && row["name"].as_str() == Some(name)
                            && row["group"].as_str() == Some(group)
                    });
                    let locked = rows.next().expect("missing locked package");
                    assert!(rows.next().is_none(), "ambiguous {identity}");
                    assert_eq!(locked["version"].as_str(), Some("1.0.13"));
                    let hash = locked["content_hash"].as_str().unwrap();
                    assert!(listed.iter().any(|row| row["kind"] == kind
                        && row["name"] == name
                        && row["version"] == "1.0.13"
                        && row["content_hash"] == hash));
                }
                if rust {
                    let mut hooks = inv
                        .extensions
                        .iter()
                        .filter(|row| row["key"] == RUST_BUILD_HOOK);
                    let hook = hooks.next().expect("transitive build-tools declaration");
                    assert!(hooks.next().is_none());
                    assert_eq!(hook["provider"]["identity"], provider);
                    assert_eq!(hook["provider"]["version"], "1.0.13");
                    assert_eq!(hook["point"], "slot:post-install");
                    assert_eq!(hook["state"], "disabled");
                    assert_eq!(hook["effective"], false);
                    assert!(!slot.join("target").try_exists().unwrap());
                }
                assert_eq!(
                    discover(&root, &config, provider, &inv),
                    (Discovery::NotConfigured, vec![])
                );
                assert!(
                    before == project_snapshot(&root),
                    "unbound lookup changed {provider} consumer"
                );

                fs::write(&config, &binding).unwrap();
                let bound_before = project_snapshot(&root);
                let (outcome, paths) = discover(&root, &config, provider, &inv);
                // NotConfigured carries no selected argv. The entire command log is
                // inventory: zero tests ran, no trace coverage was measured, and no hook ran.
                assert_eq!(outcome, Discovery::NotConfigured);
                assert_eq!(
                    inv.commands,
                    [
                        vec!["list", "--kind", "stack", "--json"],
                        vec!["list", "--kind", "lang", "--json"],
                        vec!["extensions", "--json"]
                    ]
                );
                let only_locked_probe =
                    |paths: &[PathBuf]| paths == std::slice::from_ref(&descriptor);
                assert!(
                    only_locked_probe(&paths),
                    "unexpected {provider} probes: {paths:?}"
                );
                assert!(
                    bound_before == project_snapshot(&root),
                    "bound lookup changed {provider} consumer"
                );

                // A successful discarded read changes neither selection nor bytes.
                // The very same access-log check must still distinguish it.
                let mut contaminated = Probes(paths);
                contaminated
                    .descriptor(&newer, &newer.join(SIDECAR))
                    .unwrap()
                    .expect("newer catalog descriptor");
                assert!(!only_locked_probe(&contaminated.0));
                assert!(
                    bound_before == project_snapshot(&root),
                    "control changed {provider} consumer"
                );
            },
        );
        with_installed_closure(
            &format!(r#""lang:{provider}" = "=1.0.15""#),
            rust,
            |project, _| {
                let root = project.canonicalize().unwrap();
                let config = root.join("verify-bindings.toml");
                fs::write(&config, &binding).unwrap();
                let before = project_snapshot(&root);
                let (outcome, paths) = discover(&root, &config, provider, &inventory(&root));
                let Discovery::Selected(cap) = outcome else {
                    panic!("expected direct selection for {provider}, got {outcome:?}")
                };
                assert_eq!(cap.provider, provider);
                assert_eq!(cap.version, "1.0.15");
                assert!(!cap.verify.command.is_empty());
                assert_eq!(
                    paths,
                    [root
                        .join("vibevm/vibedeps")
                        .join(provider.replace('/', "."))
                        .join("1.0.15")
                        .join(SIDECAR)]
                );
                assert!(
                    before == project_snapshot(&root),
                    "direct lookup changed {provider} consumer"
                );
            },
        );
        assert!(
            release_before == project_snapshot(&newer),
            "catalog release changed: {provider}"
        );
    }
}

fn check_binding_rejections(root: &Path, config: &Path, inv: &Inventory) {
    use Discovery::*;
    fs::remove_file(config).unwrap();
    let run = || discover(root, config, GO_PROVIDER, inv);
    assert_eq!(run(), (NotConfigured, vec![]));
    let disabled = GO_ROW.replace("true", "false");
    for (doc, expected) in [
        ("schema = 1".into(), NotConfigured),
        (format!("schema = 1\n{disabled}"), Skipped),
        (format!("schema = 1\n{GO_ROW}{GO_ROW}"), Blocked),
        (format!("schema = 1\n{disabled}{GO_ROW}"), Blocked),
        (format!("schema = 2\n{GO_ROW}"), Blocked),
        (format!("schema = \"1\"\n{GO_ROW}"), Blocked),
        (
            format!("schema = 1\n{}", GO_ROW.replace("true", "1")),
            Blocked,
        ),
    ] {
        fs::write(config, &doc).unwrap();
        assert_eq!(run(), (expected, vec![]), "{doc}");
    }
    for bad in [
        "[]",
        "[1]",
        "[\"\"]",
        "[\"./a\", \"./b\"]",
        "[\"-exec\"]",
        "[\"/outside\"]",
        "[\"./a/../../other\"]",
        "[\"./a;tool\"]",
    ] {
        fs::write(
            config,
            format!("schema = 1\n{}", GO_ROW.replace("[\"./cmd/demo\"]", bad)),
        )
        .unwrap();
        assert_eq!(run(), (Blocked, vec![]), "{bad}");
    }
}

// Model a different release in a disposable consumer. Never mutate the real
// installation. Give each semantic mutation matching lock and inventory hashes.
fn check_release_rejections(root: &Path, installed: &Path, inv: &Inventory) {
    let scratch = tempfile::tempdir().unwrap();
    let consumer = scratch.path().canonicalize().unwrap();
    let slot = consumer.join(installed.strip_prefix(root).unwrap());
    fs::create_dir_all(&slot).unwrap();
    let descriptor = slot.join(SIDECAR);
    let original = text(&installed.join(SIDECAR));
    let manifest = text(&installed.join("vibe.toml"));
    let config = consumer.join("bindings.toml");
    fs::write(&config, format!("schema = 1\n{GO_ROW}")).unwrap();
    let lock = text(&root.join("vibe.lock"));
    let mut observation = Inventory {
        commands: vec![],
        stacks: vec![],
        languages: inv.languages.clone(),
        extensions: vec![],
    };
    let old_hash = observation.languages[0]["content_hash"]
        .as_str()
        .unwrap()
        .to_owned();
    for (spec, package, tamper) in [
        (original.clone(), manifest.clone(), true),
        (
            original.replace("read_only = true", "read_only = false"),
            manifest.clone(),
            false,
        ),
        (
            original.replace("-mod=readonly", "-mod=mod"),
            manifest.clone(),
            false,
        ),
        (
            original.replace(GO_PROVIDER, "org.example/other"),
            manifest.clone(),
            false,
        ),
        (
            original.replace("1.0.15", "1.0.13"),
            manifest.clone(),
            false,
        ),
        (
            original.replace("schema = 1", "schema = 0"),
            manifest.clone(),
            false,
        ),
        (
            original.replace("read_only = true", "read_only = 1"),
            manifest.clone(),
            false,
        ),
        (
            original.clone(),
            manifest.replace(
                "group = \"org.vibevm.ai-native\"",
                "group = \"org.example\"",
            ),
            false,
        ),
        (
            original.clone(),
            manifest.replace("version = \"1.0.15\"", "version = \"1.0.13\""),
            false,
        ),
    ] {
        fs::write(&descriptor, &spec).unwrap();
        fs::write(slot.join("vibe.toml"), package).unwrap();
        let hash =
            vibe_registry::compute_copy_content_hash_with(vibe_registry::RecipeId::Legacy0, &slot)
                .unwrap();
        fs::write(consumer.join("vibe.lock"), lock.replace(&old_hash, &hash)).unwrap();
        observation.languages[0]["content_hash"] = hash.into();
        if tamper {
            assert!(
                matches!(
                    discover(&consumer, &config, GO_PROVIDER, &observation).0,
                    Discovery::Selected(_)
                ),
                "the rehashed fixture must select before tampering"
            );
            fs::write(slot.join("unexpected"), "not released").unwrap();
        }
        assert_eq!(
            discover(&consumer, &config, GO_PROVIDER, &observation),
            (Discovery::Blocked, vec![descriptor.clone()])
        );
        if tamper {
            fs::remove_file(slot.join("unexpected")).unwrap();
        }
    }
    let mut probes = Probes::default();
    let outside = consumer.join(SIDECAR);
    assert!(probes.descriptor(&slot, &outside).is_err());
    assert_eq!(probes.0.as_slice(), std::slice::from_ref(&outside));
    #[cfg(unix)]
    {
        fs::write(&outside, &original).unwrap();
        fs::remove_file(&descriptor).unwrap();
        std::os::unix::fs::symlink(outside, &descriptor).unwrap();
        assert_eq!(
            discover(&consumer, &config, GO_PROVIDER, &observation),
            (Discovery::Blocked, vec![descriptor])
        );
    }
}

#[test]
fn w0b_rust_typescript_bindings_select_installed_sidecars() {
    for (provider, marker, args, expected, bad_args) in [
        (
            RUST_PROVIDER,
            "specmark",
            r#"["demo", "tests::smoke"]"#,
            &[
                "cargo",
                "test",
                "--locked",
                "--offline",
                "-p",
                "demo",
                "tests::smoke",
            ][..],
            &[
                r#"["demo"]"#,
                r#"["demo", 1]"#,
                r#"["demo", ""]"#,
                r#"["", "smoke"]"#,
                r#"["--all", "smoke"]"#,
                r#"["demo", "--list"]"#,
            ][..],
        ),
        (
            TS_PROVIDER,
            "@spec-jsdoc",
            r#"["tests/demo.test.js"]"#,
            &[
                "node",
                "--test",
                "--test-reporter=tap",
                "tests/demo.test.js",
            ][..],
            &[
                "[]",
                r#"["a", "b"]"#,
                "[1]",
                r#"[""]"#,
                r#"["--watch"]"#,
                r#"["tests/../../outside.js"]"#,
            ][..],
        ),
    ] {
        let rust = provider == RUST_PROVIDER;
        let requirements = format!(r#""lang:{provider}" = "=1.0.15""#);
        with_installed_closure(&requirements, rust, |project, _| {
            let root = project.canonicalize().unwrap();
            let slot = root
                .join("vibevm/vibedeps")
                .join(provider.replace('/', "."))
                .join("1.0.15");
            let readme = text(&slot.join("README.md"));
            assert!(readme.contains("[Verify descriptor](verify-capability.toml)"));
            assert!(readme.contains("rules/lead-bounded.md#verify-binding"));
            let config = root.join("bindings.toml");
            let row = |enabled, targets| {
                format!(
                    "[[binding]]\nprovider = \"{provider}\"\nenabled = {enabled}\ntarget_args = {targets}\n"
                )
            };
            let write = |rows| fs::write(&config, format!("schema = 1\n{rows}")).unwrap();
            let enabled = row(true, args);
            let disabled = row(false, args);
            write(enabled.clone());
            let before = project_snapshot(&root);
            let inv = inventory(&root);
            if rust {
                let mut hooks = inv
                    .extensions
                    .iter()
                    .filter(|d| d["key"] == RUST_BUILD_HOOK);
                let hook = hooks.next().expect("installed build-tools declaration");
                assert!(hooks.next().is_none());
                assert_eq!(hook["provider"]["identity"], provider);
                assert_eq!(hook["provider"]["version"], "1.0.15");
                assert_eq!(hook["point"], "slot:post-install");
                assert_eq!(hook["state"], "disabled");
                assert_eq!(hook["effective"], false);
                assert!(
                    !slot.join("target").exists(),
                    "install built the Rust tools"
                );
            }
            let run = || discover(&root, &config, provider, &inv);
            assert_eq!(
                run(),
                (
                    Discovery::Selected(Capability {
                        schema: 1,
                        provider: provider.into(),
                        version: "1.0.15".into(),
                        marker_syntax: marker.into(),
                        verify: Verify {
                            command: expected.iter().map(|s| s.to_string()).collect(),
                            working_dir: ".".into(),
                            read_only: true,
                            evidence_kind: "nonzero-test-run".into()
                        },
                    }),
                    vec![slot.join(SIDECAR)]
                )
            );
            assert_eq!(
                inv.commands,
                [
                    vec!["list", "--kind", "stack", "--json"],
                    vec!["list", "--kind", "lang", "--json"],
                    vec!["extensions", "--json"]
                ]
            );
            assert!(
                before == project_snapshot(&root),
                "discovery changed {provider} consumer"
            );
            for (rows, expected) in [
                (disabled.clone(), Discovery::Skipped),
                (format!("{disabled}{enabled}"), Discovery::Blocked),
                (format!("{enabled}{enabled}"), Discovery::Blocked),
            ] {
                write(rows);
                assert_eq!(run(), (expected, vec![]));
            }
            for targets in bad_args {
                write(row(true, targets));
                assert_eq!(run(), (Discovery::Blocked, vec![]), "{provider}: {targets}");
            }
        });
    }
}
