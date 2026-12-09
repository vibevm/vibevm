use super::{Agent, AgentUserDirectories, ConfigFormat, Scope};
use std::collections::BTreeSet;
use vibe_core::agent_ids::AGENTS;

#[test]
fn agy_projection_vocabulary() {
    assert_eq!(Agent::Agy.id(), vibe_core::agent_ids::AgentId::Agy);
    assert_eq!(Agent::parse_filter("agy").unwrap(), [Agent::Agy]);
    assert!(Agent::parse_filter("all").unwrap().contains(&Agent::Agy));
    assert_eq!(Agent::Agy.config_format(), ConfigFormat::Json);
    assert_eq!(Agent::Agy.mcp_section_key(), "mcpServers");
    assert!(!Agent::Agy.supports_project_scope());
    assert!(Agent::Agy.supports_skill());
    assert!(
        Agent::parse_filter("gemini")
            .unwrap_err()
            .to_string()
            .contains("`agy`")
    );
}

#[test]
fn agy_mcp_and_skill_paths() -> anyhow::Result<()> {
    let tmp = tempfile::tempdir()?;
    let home = tmp.path().join("home");
    let project = tmp.path().join("project");
    let mut dirs = AgentUserDirectories {
        home: Some(home.clone()),
        ..Default::default()
    };
    let agent = Agent::Agy;
    assert_eq!(
        agent.config_path_with_dirs(Scope::User, None, &dirs)?,
        Some(home.join(".gemini/config/mcp_config.json"))
    );
    assert_eq!(
        agent.config_path_with_dirs(Scope::Project, Some(&project), &dirs)?,
        None
    );
    for (scope, root) in [
        (Scope::Project, project.join(".agents/skills")),
        (Scope::User, home.join(".gemini/config/skills")),
    ] {
        assert_eq!(
            agent.skills_root_with_dirs(scope, Some(&project), &dirs)?,
            Some(root.clone())
        );
        assert_eq!(
            agent.skill_path_with_dirs(scope, Some(&project), &dirs)?,
            Some(root.join("vibevm/SKILL.md"))
        );
    }
    let native = tmp.path().join("native");
    dirs.native.insert(agent, native.clone());
    assert_eq!(
        agent.config_path_with_dirs(Scope::User, None, &dirs)?,
        Some(native.join("mcp_config.json"))
    );
    for invalid in ["relative".into(), native.join("../elsewhere")] {
        dirs.native.insert(agent, invalid);
        assert!(
            agent
                .config_path_with_dirs(Scope::User, None, &dirs)
                .is_err()
        );
    }
    Ok(())
}

#[test]
fn agy_presence_markers_distinguish_legacy_home() -> anyhow::Result<()> {
    let tmp = tempfile::tempdir()?;
    let dirs = AgentUserDirectories {
        home: Some(tmp.path().to_owned()),
        ..Default::default()
    };
    std::fs::create_dir(tmp.path().join(".gemini"))?;
    assert!(!Agent::Agy.host_present_with_dirs(&dirs));
    for marker in [".gemini/antigravity-cli", ".gemini/config"] {
        let path = tmp.path().join(marker);
        std::fs::create_dir(&path)?;
        assert!(
            Agent::Agy.host_present_with_dirs(&dirs),
            "missing marker {marker}"
        );
        std::fs::remove_dir(path)?;
    }
    Ok(())
}

#[test]
fn agent_keys_come_from_vocabulary() {
    for agent in Agent::ALL {
        assert_eq!(Some(agent.as_str()), agent.id().row().projection);
        assert_eq!(Agent::from_id(agent.id()), Some(*agent));
        assert_eq!(Agent::parse_filter(agent.as_str()).unwrap(), vec![*agent]);
    }

    let projection_ids: BTreeSet<_> = Agent::ALL.iter().map(|agent| agent.id()).collect();
    let vocabulary_ids: BTreeSet<_> = AGENTS
        .iter()
        .filter(|row| row.projection.is_some())
        .map(|row| row.id)
        .collect();
    assert_eq!(projection_ids, vocabulary_ids);

    for (key, agent) in [
        ("qwen", Agent::QwenCode),
        ("qwen-code", Agent::QwenCode),
        ("claude-code", Agent::ClaudeCode),
        ("claude-code-desktop", Agent::ClaudeCodeDesktop),
        ("hermes", Agent::Hermes),
    ] {
        assert_eq!(Agent::parse_filter(key).unwrap(), vec![agent]);
    }

    assert_eq!(Agent::parse_filter("all").unwrap(), Agent::ALL.to_vec());
    assert!(Agent::parse_filter("gemini").is_err());
}
