//! Fresh corporate supplier slots: manifest admission, not native execution.
use vibe_app::{InstallChoice, select_option};
use vibe_core::manifest::Manifest;

#[test]
fn fresh_delivery_slots_select_exact_x64_platform_and_refuse_cross_target_option() {
    let subjects = [
        (
            "pi",
            "org.vibevm.pi",
            include_str!("../../../vibevm/vibepacks/org.vibevm.pi/pi/v1.6.1/vibe.toml"),
            "1.6.1",
            "pi",
            vec![
                ("linux", "x86_64", "linux-x64-standalone"),
                ("macos", "x86_64", "macos-x64-standalone"),
                ("windows", "x86_64", "windows-x64-standalone"),
                ("macos", "aarch64", "macos-arm64-standalone"),
            ],
        ),
        (
            "codex",
            "org.vibevm.codex",
            include_str!("../../../vibevm/vibepacks/org.vibevm.codex/codex/v0.172.0/vibe.toml"),
            "0.172.0",
            "codex",
            vec![
                ("linux", "x86_64", "linux-x64-musl"),
                ("macos", "x86_64", "macos-x64-standalone"),
                ("windows", "x86_64", "windows-x64-standalone"),
                ("macos", "aarch64", "macos-arm64-standalone"),
            ],
        ),
        (
            "opencode",
            "org.vibevm.opencode",
            include_str!("../../../vibevm/vibepacks/org.vibevm.opencode/opencode/v2.4.2/vibe.toml"),
            "2.4.2",
            "opencode",
            vec![
                ("linux", "x86_64", "linux-x64"),
                ("linux", "aarch64", "linux-arm64"),
                ("linux-musl", "x86_64", "linux-musl-x64"),
                ("linux-musl", "aarch64", "linux-musl-arm64"),
                ("linux-baseline", "x86_64", "linux-x64-baseline"),
                ("linux-musl-baseline", "x86_64", "linux-musl-x64-baseline"),
                ("macos", "x86_64", "macos-x64"),
                ("macos", "aarch64", "macos-arm64"),
                ("macos-baseline", "x86_64", "macos-x64-baseline"),
                ("windows", "x86_64", "windows-x64"),
                ("windows", "aarch64", "windows-arm64"),
                ("windows-baseline", "x86_64", "windows-x64-baseline"),
            ],
        ),
        (
            "claude-code",
            "org.vibevm.claude",
            include_str!(
                "../../../vibevm/vibepacks/org.vibevm.claude/claude-code/v2.1.332/vibe.toml"
            ),
            "2.1.332",
            "claude",
            vec![
                ("linux", "x86_64", "linux-x64-native"),
                ("macos", "x86_64", "macos-x64-native"),
                ("windows", "x86_64", "windows-x64-native"),
                ("macos", "aarch64", "macos-arm64-native"),
            ],
        ),
        (
            "qwen-code",
            "org.vibevm.qwen",
            include_str!("../../../vibevm/vibepacks/org.vibevm.qwen/qwen-code/v0.28.8/vibe.toml"),
            "0.28.8",
            "qwen",
            vec![
                ("linux", "x86_64", "linux-x64"),
                ("linux", "aarch64", "linux-arm64"),
                ("macos", "x86_64", "macos-x64"),
                ("macos", "aarch64", "macos-arm64"),
                ("windows", "x86_64", "windows-x64"),
            ],
        ),
    ];
    for (name, group, text, version, command, targets) in subjects {
        let manifest = Manifest::parse_str(text).unwrap();
        let package = manifest.package.as_ref().unwrap();
        assert_eq!(package.name, name);
        assert_eq!(package.group.as_str(), group);
        assert_eq!(package.version.to_string(), version);
        assert_eq!(manifest.installer_options.len(), targets.len());
        let actual_ids: Vec<&str> = manifest
            .installer_options
            .iter()
            .map(|option| option.id.as_str())
            .collect();
        let expected_ids: Vec<&str> = targets.iter().map(|(_, _, id)| *id).collect();
        assert_eq!(actual_ids, expected_ids);
        for (platform, arch, id) in targets {
            let choice = InstallChoice {
                platform: Some(platform.into()),
                arch: Some(arch.into()),
                installer: None,
            };
            let selected = select_option(&manifest.installer_options, &choice, None).unwrap();
            assert_eq!(selected.id, id);
            assert_eq!(selected.launchers.len(), 1);
            assert_eq!(selected.public_commands.len(), 1);
            assert_eq!(selected.public_commands[0].name, command);
            assert_eq!(
                selected.public_commands[0].launcher,
                selected.launchers[0].id
            );
            assert_eq!(
                select_option(
                    &manifest.installer_options,
                    &InstallChoice {
                        installer: Some(id.into()),
                        ..choice.clone()
                    },
                    None,
                )
                .unwrap()
                .id,
                id
            );
            let other = if platform == "linux" {
                "windows"
            } else {
                "linux"
            };
            assert!(
                select_option(
                    &manifest.installer_options,
                    &InstallChoice {
                        platform: Some(other.into()),
                        installer: Some(id.into()),
                        ..choice.clone()
                    },
                    None,
                )
                .is_err()
            );
            assert!(
                select_option(
                    &manifest.installer_options,
                    &InstallChoice {
                        arch: Some("riscv64".into()),
                        ..choice
                    },
                    None,
                )
                .is_err()
            );
        }
    }
}
