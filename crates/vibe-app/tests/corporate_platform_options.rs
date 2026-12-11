//! Canonical supplier option selection, not foreign-native execution proof.
use vibe_app::{InstallChoice, select_option};
use vibe_core::manifest::{InstallerMethod, Manifest, StepKind};

#[test]
fn pi_exact_supplier_platform_selection_preserves_linux_and_refuses_mismatch() {
    let manifest = Manifest::parse_str(include_str!(
        "../../../vibevm/vibepacks/org.vibevm.pi/pi/v1.6.1/vibe.toml"
    ))
    .unwrap();
    assert_eq!(manifest.installer_options.len(), 4);
    for (platform, arch, id, asset, digest) in [
        (
            "macos",
            "aarch64",
            "macos-arm64-standalone",
            "pi-darwin-arm64.tar.gz",
            "d8fd8e24c2a5054ae383d83b26f6eb6f950edf613917e434a52394f44cd4d933",
        ),
        (
            "macos",
            "x86_64",
            "macos-x64-standalone",
            "pi-darwin-x64.tar.gz",
            "5c2df5744c7828cc8b78c5665a3a785cc073130005c711d35017c6a5c419169a",
        ),
        (
            "linux",
            "x86_64",
            "linux-x64-standalone",
            "pi-linux-x64.tar.gz",
            "3c7f00715eb512e165c0da8cad314d73c83b54d5bf7748be4adc618fc8357b68",
        ),
    ] {
        let selected = select_option(
            &manifest.installer_options,
            &InstallChoice {
                platform: Some(platform.into()),
                arch: Some(arch.into()),
                installer: None,
            },
            None,
        )
        .unwrap();
        assert_eq!(selected.id, id);
        let Some(InstallerMethod::TarGz {
            source,
            sha256,
            payload_root,
        }) = selected.installation
        else {
            panic!("expected exact supplier tar.gz owner");
        };
        assert_eq!(
            source,
            format!("https://github.com/earendil-works/pi/releases/download/v1.6.1/{asset}")
        );
        assert_eq!(sha256, digest);
        assert_eq!(payload_root.as_deref(), Some(std::path::Path::new("pi")));
        assert_eq!(selected.launchers.len(), 1);
        assert_eq!(selected.launchers[0].executable, "$app_root/pi");
        assert_eq!(selected.public_commands.len(), 1);
        assert_eq!(selected.public_commands[0].name, "pi");
        assert_eq!(selected.public_commands[0].launcher, "main");
    }
    for (platform, arch, installer) in [
        ("windows", "aarch64", None),
        ("linux", "aarch64", None),
        ("macos", "riscv64", None),
        ("macos", "aarch64", Some("linux-x64-standalone")),
        ("linux", "x86_64", Some("macos-arm64-standalone")),
        ("macos", "aarch64", Some("macos-x64-standalone")),
    ] {
        assert!(
            select_option(
                &manifest.installer_options,
                &InstallChoice {
                    platform: Some(platform.into()),
                    arch: Some(arch.into()),
                    installer: installer.map(str::to_owned),
                },
                None,
            )
            .is_err()
        );
    }
}

#[test]
fn codex_and_qwen_exact_macos_options_preserve_linux_and_refuse_cross_target_ids() {
    for (text, name, linux_id, arm_id, intel_id, rows) in [
        (
            include_str!("../../../vibevm/vibepacks/org.vibevm.codex/codex/v0.172.0/vibe.toml"),
            "codex",
            "linux-x64-musl",
            "macos-arm64-standalone",
            "macos-x64-standalone",
            [
                (
                    "aarch64",
                    "https://github.com/openai/codex/releases/download/rust-v0.172.0/codex-aarch64-apple-darwin.tar.gz",
                    "bd121f8abd6b28b3fc476da04a348e25a83e89eda19d39107f68f8e966053092",
                    None,
                    "$app_root/codex-aarch64-apple-darwin",
                ),
                (
                    "x86_64",
                    "https://github.com/openai/codex/releases/download/rust-v0.172.0/codex-x86_64-apple-darwin.tar.gz",
                    "10a0972a1535206305e7b0ce2b096ddb4253542b4ac1599265b2d0c0898d278a",
                    None,
                    "$app_root/codex-x86_64-apple-darwin",
                ),
            ],
        ),
        (
            include_str!("../../../vibevm/vibepacks/org.vibevm.qwen/qwen-code/v0.28.7/vibe.toml"),
            "qwen",
            "linux-x64",
            "macos-arm64",
            "macos-x64",
            [
                (
                    "aarch64",
                    "https://github.com/QwenLM/qwen-code/releases/download/v0.28.7/qwen-code-darwin-arm64.tar.gz",
                    "d19e498d15694c92a415b8c110f033c613821724aa8dfab38323ebb351f72ea8",
                    Some(std::path::Path::new("qwen-code")),
                    "bin/qwen",
                ),
                (
                    "x86_64",
                    "https://github.com/QwenLM/qwen-code/releases/download/v0.28.7/qwen-code-darwin-x64.tar.gz",
                    "51bf778e8d0e9a72df31e2aa3b12d0db039aea8ec0add9b6859c450c112bf8ad",
                    Some(std::path::Path::new("qwen-code")),
                    "bin/qwen",
                ),
            ],
        ),
    ] {
        let manifest = Manifest::parse_str(text).unwrap();
        let expected_ids = if name == "codex" {
            vec![linux_id, intel_id, "windows-x64-standalone", arm_id]
        } else {
            vec![linux_id, "linux-arm64", intel_id, arm_id, "windows-x64"]
        };
        let actual_ids: Vec<&str> = manifest
            .installer_options
            .iter()
            .map(|option| option.id.as_str())
            .collect();
        assert_eq!(actual_ids, expected_ids);
        for (arch, source, digest, root, executable) in rows {
            let choice = InstallChoice {
                platform: Some("macos".into()),
                arch: Some(arch.into()),
                installer: None,
            };
            let selected = select_option(&manifest.installer_options, &choice, None).unwrap();
            assert_eq!(
                selected.id,
                if arch == "aarch64" { arm_id } else { intel_id }
            );
            let (actual, sha256, payload_root) = if name == "codex" {
                assert!(selected.steps.is_empty());
                let Some(InstallerMethod::TarGz {
                    source,
                    sha256,
                    payload_root,
                }) = &selected.installation
                else {
                    panic!("expected exact supplier tar.gz owner");
                };
                (source, sha256, payload_root)
            } else {
                assert!(selected.installation.is_none());
                assert_eq!(selected.steps.len(), 1);
                let StepKind::Archive {
                    source,
                    sha256,
                    payload_root,
                    ..
                } = &selected.steps[0].kind
                else {
                    panic!("expected exact supplier archive step");
                };
                (source, sha256, payload_root)
            };
            assert_eq!(actual, source);
            assert_eq!(sha256, digest);
            assert_eq!(payload_root.as_deref(), root);
            assert_eq!(selected.launchers.len(), 1);
            assert_eq!(selected.launchers[0].executable, executable);
            assert!(selected.launchers[0].args.is_empty());
            assert_eq!(selected.public_commands.len(), 1);
            assert_eq!(selected.public_commands[0].name, name);
            assert_eq!(
                selected.public_commands[0].launcher,
                selected.launchers[0].id
            );
            for rejected in [
                InstallChoice {
                    installer: Some(linux_id.into()),
                    ..choice.clone()
                },
                InstallChoice {
                    installer: Some(if arch == "aarch64" { intel_id } else { arm_id }.into()),
                    ..choice.clone()
                },
                InstallChoice {
                    platform: Some("linux".into()),
                    arch: Some("x86_64".into()),
                    installer: Some(selected.id.clone()),
                },
                InstallChoice {
                    arch: Some("riscv64".into()),
                    ..choice
                },
            ] {
                assert!(select_option(&manifest.installer_options, &rejected, None).is_err());
            }
        }
        assert_eq!(
            select_option(
                &manifest.installer_options,
                &InstallChoice {
                    platform: Some("linux".into()),
                    arch: Some("x86_64".into()),
                    installer: None
                },
                None,
            )
            .unwrap()
            .id,
            linux_id
        );
        assert!(
            select_option(
                &manifest.installer_options,
                &InstallChoice {
                    platform: Some("windows".into()),
                    arch: Some("aarch64".into()),
                    installer: None
                },
                None,
            )
            .is_err()
        );
    }
}

#[test]
fn windows_pi_codex_options_use_actual_pe_layout() {
    for (text, name, kind, source, digest, executable) in [
        (
            include_str!("../../../vibevm/vibepacks/org.vibevm.pi/pi/v1.6.1/vibe.toml"),
            "pi",
            "zip",
            "https://github.com/earendil-works/pi/releases/download/v1.6.1/pi-windows-x64.zip",
            "dbb007c8c50782de1642382fed777c60252aab080f36eef7823324c574c1f3e4",
            "$app_root/pi.exe",
        ),
        (
            include_str!("../../../vibevm/vibepacks/org.vibevm.codex/codex/v0.172.0/vibe.toml"),
            "codex",
            "tar_gz",
            "https://github.com/openai/codex/releases/download/rust-v0.172.0/codex-x86_64-pc-windows-msvc.exe.tar.gz",
            "95400b6b3f43f32ebdef9f02b444cc3fe7a9a16d10ce7db1dd8df7a7f5d584a4",
            "$app_root/codex-x86_64-pc-windows-msvc.exe",
        ),
    ] {
        let manifest = Manifest::parse_str(text).unwrap();
        assert_eq!(manifest.installer_options.len(), 4);
        let choice = InstallChoice {
            platform: Some("windows".into()),
            arch: Some("x86_64".into()),
            installer: None,
        };
        let selected = select_option(&manifest.installer_options, &choice, None).unwrap();
        assert_eq!(selected.id, "windows-x64-standalone");
        let method = selected.installation.unwrap();
        assert_eq!(method.kind(), kind);
        let (actual_source, actual_digest, actual_root) = match method {
            InstallerMethod::Zip {
                source,
                sha256,
                payload_root,
            }
            | InstallerMethod::TarGz {
                source,
                sha256,
                payload_root,
            } => (source, sha256, payload_root),
            _ => panic!("expected verified archive, never execute an installer"),
        };
        assert_eq!(actual_source, source);
        assert_eq!(actual_digest, digest);
        assert_eq!(actual_root, None);
        assert_eq!(selected.launchers.len(), 1);
        assert_eq!(selected.launchers[0].executable, executable);
        assert!(selected.launchers[0].args.is_empty());
        assert_eq!(selected.public_commands.len(), 1);
        assert_eq!(selected.public_commands[0].name, name);
        assert_eq!(selected.public_commands[0].launcher, "main");
        for invalid in [
            InstallChoice {
                arch: Some("aarch64".into()),
                ..choice.clone()
            },
            InstallChoice {
                installer: Some("macos-arm64-standalone".into()),
                ..choice
            },
        ] {
            assert!(select_option(&manifest.installer_options, &invalid, None).is_err());
        }
    }
}

// Historical owned-bootstrap contract, deliberately outside the live catalog.
// This is not evidence for the published 0.28.7 Windows shell launcher.
#[test]
fn historical_qwen_windows_uses_existing_archive_copy_and_owned_bootstrap_not_shell() {
    let manifest =
        Manifest::parse_str(include_str!("fixtures/historical-qwen-0.28.0/vibe.toml")).unwrap();
    let selected = select_option(
        &manifest.installer_options,
        &InstallChoice {
            platform: Some("windows".into()),
            arch: Some("x86_64".into()),
            installer: None,
        },
        None,
    )
    .unwrap();
    assert_eq!(selected.id, "windows-x64-standalone");
    assert!(selected.installation.is_none());
    assert!(selected.result.as_ref().unwrap().is_owned());
    assert_eq!(selected.steps.len(), 2);
    assert!(
        matches!(&selected.steps[0].kind, StepKind::Archive { sha256, payload_root: Some(root), size: Some(74339211), .. } if sha256 == "9a758331884870e1d6073cc24f5a2545543127df0b6fb91db6a2e8a97bfd25ed" && root == std::path::Path::new("qwen-code"))
    );
    assert!(
        matches!(&selected.steps[1].kind, StepKind::Copy { from, to } if from == std::path::Path::new("qwen-standalone-bootstrap.cjs") && to == "vibe-qwen-standalone.cjs")
    );
    assert_eq!(selected.launchers[0].executable, "$app_root/node/node.exe");
    assert_eq!(
        selected.launchers[0].args,
        ["$app_root/vibe-qwen-standalone.cjs"]
    );
    assert_eq!(selected.public_commands[0].name, "qwen");
}

#[test]
fn opencode_and_claude_native_options_bind_actual_four_archive_layouts() {
    for (text, platform, arch, id, source, digest, root, executable, command) in [
        (
            include_str!("../../../vibevm/vibepacks/org.vibevm.opencode/opencode/v2.4.2/vibe.toml"),
            "macos",
            "aarch64",
            "macos-arm64",
            "https://github.com/anomalyco/opencode/releases/download/v2.4.2/opencode-darwin-arm64.zip",
            "d5a8c9fb4b121ebd531d9369d7ba6ce8af91c9d4d51d6685dbb4e0c7224fa5f3",
            None,
            "opencode",
            "opencode",
        ),
        (
            include_str!("../../../vibevm/vibepacks/org.vibevm.opencode/opencode/v2.4.2/vibe.toml"),
            "windows",
            "x86_64",
            "windows-x64",
            "https://github.com/anomalyco/opencode/releases/download/v2.4.2/opencode-windows-x64.zip",
            "a8ab3034ca5b3ec8476e9ee73b1dc334b6d8e93edaaf224b3d2a5205e2cbfb99",
            None,
            "opencode.exe",
            "opencode",
        ),
        (
            include_str!(
                "../../../vibevm/vibepacks/org.vibevm.claude/claude-code/v2.1.332/vibe.toml"
            ),
            "macos",
            "aarch64",
            "macos-arm64-native",
            "https://registry.npmjs.org/@anthropic-ai/claude-code-darwin-arm64/-/claude-code-darwin-arm64-2.1.332.tgz",
            "5595da3b4ae283732a85a8588c5f8c6bc50ad39d0dd3de678c4d6307dd9a079d",
            Some(std::path::Path::new("package")),
            "$app_root/claude",
            "claude",
        ),
        (
            include_str!(
                "../../../vibevm/vibepacks/org.vibevm.claude/claude-code/v2.1.332/vibe.toml"
            ),
            "windows",
            "x86_64",
            "windows-x64-native",
            "https://registry.npmjs.org/@anthropic-ai/claude-code-win32-x64/-/claude-code-win32-x64-2.1.332.tgz",
            "69362d15b1d9817a1b346b65be57e901ce581a1119a2cf1cf9ca448b62ed1f66",
            Some(std::path::Path::new("package")),
            "$app_root/claude.exe",
            "claude",
        ),
    ] {
        let manifest = Manifest::parse_str(text).unwrap();
        assert_eq!(
            manifest.installer_options.len(),
            if command == "opencode" { 12 } else { 4 }
        );
        let choice = InstallChoice {
            platform: Some(platform.into()),
            arch: Some(arch.into()),
            installer: None,
        };
        let selected = select_option(&manifest.installer_options, &choice, None).unwrap();
        assert_eq!(selected.id, id);
        let (actual_source, sha256, payload_root) = if command == "opencode" {
            assert!(selected.installation.is_none());
            assert_eq!(selected.steps.len(), 1);
            let StepKind::Archive {
                source,
                sha256,
                payload_root,
                ..
            } = &selected.steps[0].kind
            else {
                panic!("expected exact supplier archive step");
            };
            (source, sha256, payload_root)
        } else {
            assert!(selected.steps.is_empty());
            let Some(InstallerMethod::TarGz {
                source,
                sha256,
                payload_root,
            }) = &selected.installation
            else {
                panic!("expected exact supplier tar.gz owner");
            };
            (source, sha256, payload_root)
        };
        assert_eq!(actual_source, source);
        assert_eq!(sha256, digest);
        assert_eq!(payload_root.as_deref(), root);
        assert_eq!(selected.launchers.len(), 1);
        assert_eq!(selected.launchers[0].executable, executable);
        assert!(selected.launchers[0].args.is_empty());
        assert_eq!(selected.public_commands.len(), 1);
        assert_eq!(selected.public_commands[0].name, command);
        assert_eq!(
            selected.public_commands[0].launcher,
            selected.launchers[0].id
        );
        for rejected in [
            InstallChoice {
                arch: Some("riscv64".into()),
                ..choice.clone()
            },
            InstallChoice {
                installer: Some(
                    if command == "opencode" {
                        "linux-x64"
                    } else {
                        "linux-x64-native"
                    }
                    .into(),
                ),
                ..choice
            },
        ] {
            assert!(select_option(&manifest.installer_options, &rejected, None).is_err());
        }
    }
}
