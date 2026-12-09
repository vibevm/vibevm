//! Agy launch carriers and the delivery policy shared by all launch surfaces.

use std::io::{Error, ErrorKind, Result};
use std::path::{Component, Path, PathBuf};

use serde_json::{Value, json};
use vibe_core::manifest::{AgyCarrierMode, HarnessDelivery, Manifest};
use vibe_core::user_config::SystemPromptUserConfig;

use super::{CarrierVerdict, HarnessKind, sha256_hex};

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-076#SYS-AGY");

pub const AGY_VERIFIED_VERSION: &str = "1.5.27";
const AGY_HOOK_CHUNK_MAX_BYTES: usize = 24_000;
pub const AGY_BOOT_AGENT_NAME: &str = "vibe-boot";
pub const AGY_BOOT_AGENT_TOOLS: &[&str] = &[
    "read_file",
    "edit_file",
    "write_file",
    "run_command",
    "manage_task",
    "search_web",
    "ask_question",
    "update_steps",
    "invoke_subagent",
    "define_subagent",
    "manage_subagents",
    "send_message",
    "schedule",
    "run_workflow",
];

pub fn agy_carrier_verdict(reported: &str) -> CarrierVerdict {
    let line = reported.lines().next().unwrap_or_default().trim();
    let version = line.strip_prefix("agy ").unwrap_or(line).trim();
    if version == AGY_VERIFIED_VERSION {
        CarrierVerdict::Verified
    } else if version.starts_with(|c: char| c.is_ascii_digit())
        && !version.contains(char::is_whitespace)
    {
        CarrierVerdict::Unverified {
            installed: version.to_owned(),
        }
    } else {
        CarrierVerdict::Unknown {
            reason: "agy did not report a version on the first line".into(),
        }
    }
}

pub fn conflicting_flags(mode: AgyCarrierMode) -> &'static [&'static str] {
    match mode {
        AgyCarrierMode::Hook => &[],
        AgyCarrierMode::Agent => &["--agent"],
    }
}

/// Keep whole lines together unless a single line exceeds a hook step's byte budget.
pub fn chunk_lane_for_hook(mut lane: &str) -> Vec<String> {
    let mut chunks = Vec::new();
    while lane.len() > AGY_HOOK_CHUNK_MAX_BYTES {
        let limit = lane.floor_char_boundary(AGY_HOOK_CHUNK_MAX_BYTES);
        let end = lane[..limit].rfind('\n').map_or(limit, |n| n + 1);
        chunks.push(lane[..end].to_owned());
        lane = &lane[end..];
    }
    if !lane.is_empty() {
        chunks.push(lane.to_owned());
    }
    chunks
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-076#SYS-WORKER-EXCLUSION")]
pub fn build_agy_hook_stdout(stdin_json: &str, lane_bytes: &str) -> Result<String> {
    let event: Value = serde_json::from_str(stdin_json)?;
    let id = event["conversationId"].as_str().filter(|id| !id.is_empty());
    if id.is_none() || id != event["rootConversationId"].as_str() {
        return Ok("{}".into());
    }
    let steps: Vec<_> = chunk_lane_for_hook(lane_bytes)
        .into_iter()
        .map(|s| json!({"systemMessage": {"systemMessage": s}}))
        .collect();
    Ok(json!({"injectSteps": steps}).to_string())
}

fn invalid(message: &'static str) -> Error {
    Error::new(ErrorKind::InvalidInput, message)
}

fn utf8(path: &Path) -> Result<&str> {
    path.to_str()
        .ok_or_else(|| invalid("Agy carrier paths must be UTF-8"))
}

/// Quote two paths, never the lane contents. Windows does not permit literal quotes in paths;
/// refuse expansion markers rather than relying on the invoking shell's environment.
pub fn format_hook_command(vibe_exe: &Path, lane_path: &Path, windows: bool) -> Result<String> {
    let exe = utf8(vibe_exe)?;
    let lane = utf8(lane_path)?;
    if [exe, lane].iter().any(|s| s.contains('\0')) {
        return Err(invalid("NUL in hook path"));
    }
    if windows {
        if [exe, lane]
            .iter()
            .any(|s| s.contains(['"', '%', '!', '\r', '\n']))
        {
            return Err(invalid(
                "unsupported quote or shell expansion in Windows hook path",
            ));
        }
        Ok(format!(
            r#"cmd /d /v:off /s /c ""{exe}" prompt agy-hook --lane "{lane}"""#
        ))
    } else {
        let quote = |s: &str| format!("'{}'", s.replace('\'', "'\\''"));
        Ok(format!(
            "{} prompt agy-hook --lane {}",
            quote(exe),
            quote(lane)
        ))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgyCarrierPlan {
    pub mode: AgyCarrierMode,
    pub carrier_dir: PathBuf,
    pub hook_command: Option<String>,
}

impl AgyCarrierPlan {
    pub fn launch_flags(&self) -> Vec<String> {
        let mut flags = vec!["--add-dir".into(), self.carrier_dir.display().to_string()];
        if self.mode == AgyCarrierMode::Agent {
            flags.extend(["--agent".into(), AGY_BOOT_AGENT_NAME.into()]);
        }
        flags
    }
}

fn carrier_root(settings: &Path) -> Result<PathBuf> {
    utf8(settings)?;
    if !settings.is_absolute() || settings.components().any(|c| c == Component::ParentDir) {
        return Err(invalid(
            "Agy settings directory must be absolute without '..'",
        ));
    }
    Ok(settings.join("runtime").join("agy"))
}

/// Pure planning: no filesystem access, including for paths not yet materialized.
pub fn plan_agy_carrier(
    settings_dir: &Path,
    mode: AgyCarrierMode,
    vibe_exe: &Path,
    lane_path: &Path,
    lane_bytes_for_agent_digest: Option<&str>,
) -> Result<AgyCarrierPlan> {
    let root = carrier_root(settings_dir)?;
    let exe = utf8(vibe_exe)?;
    let lane = utf8(lane_path)?;
    let (key, hook_command) = match mode {
        AgyCarrierMode::Hook => {
            if !vibe_exe.is_absolute() || !lane_path.is_absolute() {
                return Err(invalid("Agy hook paths must be absolute"));
            }
            (
                format!("hook\0{exe}\0{lane}"),
                Some(format_hook_command(vibe_exe, lane_path, cfg!(windows))?),
            )
        }
        AgyCarrierMode::Agent => (
            agent_key(
                lane_bytes_for_agent_digest
                    .ok_or_else(|| invalid("Agy agent mode requires lane bytes"))?,
            ),
            None,
        ),
    };
    let carrier_dir = root.join(carrier_name(mode, &key));
    Ok(AgyCarrierPlan {
        mode,
        carrier_dir,
        hook_command,
    })
}

fn agent_key(lane: &str) -> String {
    format!("agent\0{}", sha256_hex(lane.as_bytes()))
}
fn carrier_name(mode: AgyCarrierMode, key: &str) -> String {
    format!("{}-{}", mode.as_str(), &sha256_hex(key.as_bytes())[..16])
}

/// Publish only through a no-follow filesystem capability rooted above *all* path components,
/// including the settings directory. The caller supplies its trusted settings path separately.
pub fn materialize_agy_carrier(
    plan: &AgyCarrierPlan,
    settings_dir: &Path,
    lane_bytes: &str,
) -> Result<()> {
    let root = carrier_root(settings_dir)?;
    let name = utf8(
        plan.carrier_dir
            .file_name()
            .map(Path::new)
            .ok_or_else(|| invalid("missing carrier name"))?,
    )?;
    if plan.carrier_dir.parent() != Some(&root)
        || !name
            .strip_prefix(plan.mode.as_str())
            .and_then(|n| n.strip_prefix('-'))
            .is_some_and(|s| {
                s.len() == 16
                    && s.bytes()
                        .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
            })
    {
        return Err(invalid(
            "invalid Agy carrier directory outside the planned namespace",
        ));
    }
    let hook = ".agents/hooks.json";
    let agent = ".agents/agents/vibe-boot.md";
    let (target, stale, body) = match plan.mode {
        AgyCarrierMode::Hook => {
            let command = plan
                .hook_command
                .as_deref()
                .ok_or_else(|| invalid("missing Agy hook command"))?;
            (hook, agent, json!({"vibe-boot":{"enabled":true,"SessionStart":[{"type":"command","command":command,"timeout":15}]}}).to_string())
        }
        AgyCarrierMode::Agent => {
            if name != carrier_name(plan.mode, &agent_key(lane_bytes)) {
                return Err(invalid("Agy agent lane differs from planned digest"));
            }
            let mut body = format!(
                "---\nname: {AGY_BOOT_AGENT_NAME}\ndescription: Vibe project boot lane carrier\nmainAgent: true\nsubagent: false\ninheritMcp: true\ntools:\n"
            );
            for tool in AGY_BOOT_AGENT_TOOLS {
                body.push_str(&format!("  - {tool}\n"));
            }
            body.push_str("---\n");
            body.push_str(lane_bytes);
            (agent, hook, body)
        }
    };
    let anchor = root
        .ancestors()
        .last()
        .ok_or_else(|| invalid("missing filesystem root"))?;
    let project = vibe_safefs::Project::open(anchor).map_err(Error::other)?;
    let relative = plan
        .carrier_dir
        .strip_prefix(anchor)
        .map_err(Error::other)?;
    // SafeFS takes portable slash-delimited relative names, not native Windows paths.
    let relative = relative
        .iter()
        .map(|part| utf8(Path::new(part)))
        .collect::<Result<Vec<_>>>()?
        .join("/");
    project
        .remove_file(&format!("{relative}/{stale}"))
        .map_err(Error::other)?;
    project
        .write_atomic(&format!("{relative}/{target}"), body.as_bytes())
        .map(|_| ())
        .map_err(Error::other)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrefixDecisionSource {
    CliFlag,
    UserHarness,
    UserGlobal,
    Default,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PrefixDecision {
    pub enabled: bool,
    pub source: PrefixDecisionSource,
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-076#SYS-USER-USE-PREFIX")]
pub fn resolve_use_prefix(
    kind: HarnessKind,
    user_cfg: &SystemPromptUserConfig,
    cli_override: Option<bool>,
) -> PrefixDecision {
    let (enabled, source) = cli_override
        .map(|v| (v, PrefixDecisionSource::CliFlag))
        .or_else(|| {
            match kind {
                HarnessKind::Claude => user_cfg.harness.claude.as_ref()?.use_prefix,
                HarnessKind::Codex => user_cfg.harness.codex.as_ref()?.use_prefix,
                HarnessKind::OpenCode => user_cfg.harness.opencode.as_ref()?.use_prefix,
                HarnessKind::Qwen => user_cfg.harness.qwen.as_ref()?.use_prefix,
                HarnessKind::Hermes => user_cfg.harness.hermes.as_ref()?.use_prefix,
                HarnessKind::Pi => user_cfg.harness.pi.as_ref()?.use_prefix,
                HarnessKind::Agy => user_cfg.harness.agy.as_ref()?.use_prefix,
            }
            .map(|v| (v, PrefixDecisionSource::UserHarness))
        })
        .or_else(|| {
            user_cfg
                .use_prefix
                .map(|v| (v, PrefixDecisionSource::UserGlobal))
        })
        .unwrap_or((true, PrefixDecisionSource::Default));
    PrefixDecision { enabled, source }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EffectiveDelivery {
    Launch,
    ReadProject,
    ReadUserDisabled(PrefixDecisionSource),
}
#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-076#SYS-USER-USE-PREFIX")]
pub fn resolve_effective_delivery(
    kind: HarnessKind,
    project_delivery: HarnessDelivery,
    user_cfg: &SystemPromptUserConfig,
    cli_use_prefix: Option<bool>,
) -> EffectiveDelivery {
    if project_delivery == HarnessDelivery::Read {
        return EffectiveDelivery::ReadProject;
    }
    match resolve_use_prefix(kind, user_cfg, cli_use_prefix) {
        PrefixDecision {
            enabled: false,
            source,
        } => EffectiveDelivery::ReadUserDisabled(source),
        _ => EffectiveDelivery::Launch,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CarrierModeSource {
    CliFlag,
    UserConfig,
    ProjectManifest,
    Default,
}
pub fn resolve_agy_carrier_mode(
    manifest: Option<&Manifest>,
    user_cfg: &SystemPromptUserConfig,
    cli_override: Option<AgyCarrierMode>,
) -> (AgyCarrierMode, CarrierModeSource) {
    cli_override
        .map(|m| (m, CarrierModeSource::CliFlag))
        .or_else(|| {
            user_cfg
                .harness
                .agy
                .as_ref()?
                .carrier
                .map(|m| (m, CarrierModeSource::UserConfig))
        })
        .or_else(|| {
            manifest?
                .system_prompt
                .as_ref()?
                .harness
                .agy
                .as_ref()?
                .carrier
                .map(|m| (m, CarrierModeSource::ProjectManifest))
        })
        .unwrap_or((AgyCarrierMode::Hook, CarrierModeSource::Default))
}

#[cfg(test)]
mod tests;
