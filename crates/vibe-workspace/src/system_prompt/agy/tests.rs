//! Agy fixtures need no harness installation or mutable global settings.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-076#SYS-AGY",
    r = 1
);

use super::*;
use std::fs;
use tempfile::tempdir;

#[test]
fn version_and_mode_specific_conflicts() {
    for value in ["1.5.27", " agy 1.5.27 \nextra"] {
        assert_eq!(agy_carrier_verdict(value), CarrierVerdict::Verified);
    }
    assert!(matches!(
        agy_carrier_verdict("agy 1.5.28"),
        CarrierVerdict::Unverified { .. }
    ));
    for value in ["", "broken\nagy 1.5.27", "another-cli 1.5.27"] {
        assert!(matches!(
            agy_carrier_verdict(value),
            CarrierVerdict::Unknown { .. }
        ));
    }
    assert!(conflicting_flags(AgyCarrierMode::Hook).is_empty());
    assert_eq!(conflicting_flags(AgyCarrierMode::Agent), ["--agent"]);
}

#[test]
fn large_root_lane_round_trips_as_byte_bounded_utf8_steps() {
    let normal = "проект 🦀\r\n".repeat(18_000);
    let long_line = "я🦀".repeat(10_000);
    let lane = format!("{normal}{long_line}\nfinal");
    assert!(lane.len() > 350_000);
    let chunks = chunk_lane_for_hook(&normal);
    assert!(chunks.iter().all(|c| c.ends_with('\n')));
    let stdout =
        build_agy_hook_stdout(r#"{"conversationId":"r","rootConversationId":"r"}"#, &lane).unwrap();
    let output: Value = serde_json::from_str(&stdout).unwrap();
    let chunks: Vec<_> = output["injectSteps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|step| step["systemMessage"]["systemMessage"].as_str().unwrap())
        .collect();
    assert!(chunks.iter().all(|c| !c.is_empty() && c.len() <= 24_000));
    assert_eq!(chunks.concat(), lane);
    assert!(chunk_lane_for_hook("").is_empty());
}

#[test]
fn hook_excludes_unknown_and_child_conversations() {
    for event in [
        "{}",
        r#"{"conversationId":"r"}"#,
        r#"{"rootConversationId":"r"}"#,
        r#"{"conversationId":"","rootConversationId":""}"#,
        r#"{"conversationId":"child","rootConversationId":"parent"}"#,
        r#"{"conversationId":null,"rootConversationId":null}"#,
    ] {
        assert_eq!(build_agy_hook_stdout(event, "secret lane").unwrap(), "{}");
    }
    assert!(build_agy_hook_stdout("invalid JSON", "lane").is_err());
}

#[test]
fn hook_paths_are_quoted_as_arguments() {
    let exe = Path::new("/bin/a b");
    assert_eq!(
        format_hook_command(exe, Path::new("/w/a'b"), false).unwrap(),
        "'/bin/a b' prompt agy-hook --lane '/w/a'\\''b'"
    );
    assert_eq!(
        format_hook_command(
            Path::new(r"C:\Prog Files\vibe.exe"),
            Path::new(r"C:\my lane\lane.md"),
            true
        )
        .unwrap(),
        r#"cmd /d /v:off /s /c ""C:\Prog Files\vibe.exe" prompt agy-hook --lane "C:\my lane\lane.md"""#
    );
    for bad in ["a\"b", "%PATH%", "a!b", "bad\npath"] {
        assert!(format_hook_command(exe, Path::new(bad), true).is_err());
    }
}

fn plan(root: &Path, mode: AgyCarrierMode, body: &str) -> AgyCarrierPlan {
    plan_agy_carrier(
        root,
        mode,
        &root.join("bin/vibe"),
        &root.join("repo/lane"),
        Some(body),
    )
    .unwrap()
}

#[test]
fn pure_plan_keys_identify_paths_for_hooks_and_bytes_for_agents() {
    let tmp = tempdir().unwrap();
    let root = tmp.path().join("settings");
    for mode in [AgyCarrierMode::Hook, AgyCarrierMode::Agent] {
        let a = plan(&root, mode, "x");
        let b = plan(&root, mode, "y");
        let c = plan_agy_carrier(
            &root,
            mode,
            &root.join("other-vibe"),
            &root.join("other-lane"),
            Some("x"),
        )
        .unwrap();
        assert_eq!(a == b, mode == AgyCarrierMode::Hook);
        assert_eq!(a == c, mode == AgyCarrierMode::Agent);
        assert_eq!(
            a.carrier_dir.parent(),
            Some(root.join("runtime/agy").as_path())
        );
        assert_eq!(
            a.launch_flags()[..2],
            ["--add-dir", a.carrier_dir.to_str().unwrap()]
        );
        if mode == AgyCarrierMode::Agent {
            assert_eq!(a.launch_flags()[2..], ["--agent", "vibe-boot"]);
        } else {
            assert_eq!(a.launch_flags().len(), 2);
        }
    }
    for bad in [PathBuf::from("relative"), root.join("../elsewhere")] {
        assert!(plan_agy_carrier(&bad, AgyCarrierMode::Hook, &root, &root, None).is_err());
    }
    assert!(plan_agy_carrier(&root, AgyCarrierMode::Agent, &root, &root, None).is_err());
    assert!(!root.exists());
}

#[test]
fn materializes_both_layouts_and_only_removes_the_local_opposite() {
    let tmp = tempdir().unwrap();
    let root = tmp.path().join("settings");
    let lane = "# Заголовок\n\nbody\n";
    let hook = plan(&root, AgyCarrierMode::Hook, lane);
    let agent = plan(&root, AgyCarrierMode::Agent, lane);
    let hooks = ".agents/hooks.json";
    let agent_file = ".agents/agents/vibe-boot.md";
    materialize_agy_carrier(&hook, &root, lane).unwrap();
    let doc: Value =
        serde_json::from_slice(&fs::read(hook.carrier_dir.join(hooks)).unwrap()).unwrap();
    assert_eq!(
        doc,
        json!({"vibe-boot":{"enabled":true,"SessionStart":[{"type":"command","command":hook.hook_command,"timeout":15}]}})
    );
    fs::create_dir_all(agent.carrier_dir.join(".agents")).unwrap();
    fs::write(agent.carrier_dir.join(hooks), "stale").unwrap();
    materialize_agy_carrier(&agent, &root, lane).unwrap();
    let text = fs::read_to_string(agent.carrier_dir.join(agent_file)).unwrap();
    let (header, body) = text
        .strip_prefix("---\n")
        .unwrap()
        .split_once("---\n")
        .unwrap();
    assert_eq!(body, lane);
    assert!(header.starts_with("name: vibe-boot\ndescription: Vibe project boot lane carrier\nmainAgent: true\nsubagent: false\ninheritMcp: true\ntools:\n"));
    assert_eq!(
        header
            .lines()
            .filter_map(|s| s.strip_prefix("  - "))
            .collect::<Vec<_>>(),
        AGY_BOOT_AGENT_TOOLS
    );
    assert_eq!(AGY_BOOT_AGENT_TOOLS.len(), 14);
    assert!(!agent.carrier_dir.join(hooks).exists());
    fs::create_dir_all(hook.carrier_dir.join(".agents/agents")).unwrap();
    fs::write(hook.carrier_dir.join(agent_file), "stale").unwrap();
    materialize_agy_carrier(&hook, &root, lane).unwrap();
    assert!(!hook.carrier_dir.join(agent_file).exists());
    assert!(agent.carrier_dir.join(agent_file).exists());
}

#[test]
fn refuses_forged_and_escaping_carrier_paths_before_modifying_disk() {
    let tmp = tempdir().unwrap();
    let settings = tmp.path().join("settings");
    let mut p = plan(&settings, AgyCarrierMode::Agent, "lane");
    assert!(materialize_agy_carrier(&p, &settings, "different").is_err());
    let root = settings.join("runtime/agy");
    for path in [
        root.clone(),
        root.join("../other"),
        root.join("other"),
        root.join("nested/agent-1111111111111111"),
        tmp.path().join("agent-1111111111111111"),
    ] {
        p.carrier_dir = path;
        assert!(materialize_agy_carrier(&p, &settings, "lane").is_err());
    }
    assert!(!settings.exists());
}

#[cfg(unix)]
#[test]
fn rejects_symlink_at_directory_or_file_components_including_cleanup() {
    use std::os::unix::fs::symlink;
    for component in [
        "settings",
        "runtime",
        "carrier",
        ".agents",
        ".agents/agents",
        ".agents/hooks.json",
        ".agents/agents/vibe-boot.md",
    ] {
        let tmp = tempdir().unwrap();
        let root = tmp.path().join("settings");
        let p = plan(&root, AgyCarrierMode::Hook, "lane");
        let link = match component {
            "settings" => root.clone(),
            "runtime" => root.join("runtime"),
            "carrier" => p.carrier_dir.clone(),
            s => p.carrier_dir.join(s),
        };
        let outside = tmp.path().join("outside");
        fs::create_dir_all(link.parent().unwrap()).unwrap();
        if component.ends_with(".json") || component.ends_with(".md") {
            fs::write(&outside, "untouched").unwrap();
        } else {
            fs::create_dir(&outside).unwrap();
        }
        symlink(&outside, link).unwrap();
        assert!(
            materialize_agy_carrier(&p, &root, "lane").is_err(),
            "{component}"
        );
        if outside.is_file() {
            assert_eq!(fs::read_to_string(outside).unwrap(), "untouched");
        } else {
            assert_eq!(fs::read_dir(outside).unwrap().count(), 0);
        }
    }
}

#[test]
fn delivery_obeys_project_read_and_cli_then_harness_then_global_precedence() {
    use PrefixDecisionSource::*;
    for kind in HarnessKind::ALL {
        for global in [None, Some(true), Some(false)] {
            for local in [None, Some(true), Some(false)] {
                let mut cfg = String::new();
                if let Some(v) = global {
                    cfg.push_str(&format!("use_prefix = {v}\n"));
                }
                if let Some(v) = local {
                    cfg.push_str(&format!("[harness.{}]\nuse_prefix = {v}\n", kind.as_str()));
                }
                let user = toml::from_str(&cfg).unwrap();
                for cli in [None, Some(true), Some(false)] {
                    let (enabled, source) =
                        [(cli, CliFlag), (local, UserHarness), (global, UserGlobal)]
                            .into_iter()
                            .find_map(|(v, s)| v.map(|v| (v, s)))
                            .unwrap_or((true, PrefixDecisionSource::Default));
                    assert_eq!(
                        resolve_use_prefix(kind, &user, cli),
                        PrefixDecision { enabled, source }
                    );
                    assert_eq!(
                        resolve_effective_delivery(kind, HarnessDelivery::Read, &user, cli),
                        EffectiveDelivery::ReadProject
                    );
                    assert_eq!(
                        resolve_effective_delivery(kind, HarnessDelivery::Launch, &user, cli),
                        if enabled {
                            EffectiveDelivery::Launch
                        } else {
                            EffectiveDelivery::ReadUserDisabled(source)
                        }
                    );
                }
            }
        }
    }
}

#[test]
fn carrier_mode_precedence_preserves_source_even_for_explicit_hook() {
    use CarrierModeSource::*;
    let modes = [
        None,
        Some(AgyCarrierMode::Agent),
        Some(AgyCarrierMode::Hook),
    ];
    for project in modes {
        let manifest: Option<Manifest> = project.map(|m| toml::from_str(&format!("[project]\nname='demo'\nversion='1.0.0'\n[system_prompt.harness.agy]\ncarrier='{}'",m.as_str())).unwrap());
        for user in modes {
            let cfg = user
                .map(|m| format!("[harness.agy]\ncarrier='{}'", m.as_str()))
                .unwrap_or_default();
            let cfg = toml::from_str(&cfg).unwrap();
            for cli in modes {
                let expected = [
                    (cli, CliFlag),
                    (user, UserConfig),
                    (project, ProjectManifest),
                ]
                .into_iter()
                .find_map(|(v, s)| v.map(|v| (v, s)))
                .unwrap_or((AgyCarrierMode::Hook, CarrierModeSource::Default));
                assert_eq!(
                    resolve_agy_carrier_mode(manifest.as_ref(), &cfg, cli),
                    expected
                );
            }
        }
    }
}
