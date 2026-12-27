#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A07-catalog-and-launch#launch"
);
use super::{
    flags,
    options::*,
    preflight::{Check, Verdict},
    probe::token,
};
use crate::{
    Tier1Agent::{self as Agent, *},
    hooks::{installer::launch_hook_overlay, server::Endpoint},
    launch_seam::*,
};
use serde::Serialize;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};
#[derive(Default, Debug, Clone, PartialEq, Eq, Serialize)]
pub enum Source {
    NewBranch {
        base: String,
    },
    ExistingBranch(String),
    PrMr(String),
    FromTask(String),
    #[default]
    CurrentWorktree,
}
impl Source {
    pub fn parse(from: Option<&str>, branch: Option<&str>) -> Self {
        match from {
            Some("current") | None if branch.is_none() => Self::CurrentWorktree,
            Some(s) if s.starts_with("branch:") => Self::ExistingBranch(s[7..].into()),
            Some(s)
                if s.starts_with("pr:")
                    || s.contains("/pull/")
                    || s.contains("/merge_requests/") =>
            {
                Self::PrMr(s.into())
            }
            Some(s) if s.starts_with("task:") || s.starts_with("https://") => {
                Self::FromTask(s.into())
            }
            _ => Self::NewBranch {
                base: from.filter(|s| *s != "current").unwrap_or("HEAD").into(),
            },
        }
    }
    pub fn argument(&self) -> String {
        match self {
            Self::NewBranch { base } => base.clone(),
            Self::ExistingBranch(s) => format!("branch:{s}"),
            Self::PrMr(s) | Self::FromTask(s) => s.clone(),
            Self::CurrentWorktree => "current".into(),
        }
    }
}
#[derive(Clone, Debug, Default)]
pub struct Resume {
    pub session_key: String,
    pub session_id: String,
    pub transcript_path: Option<String>,
    pub cwd: Option<String>,
    pub effort: Option<String>,
    pub resume_in_launch_cwd: bool,
    pub owner_verified: bool,
    pub recorded_args: Vec<String>,
    pub forked_session: Option<String>,
}
fn locator(s: &str) -> bool {
    !s.trim().is_empty() && !s.starts_with('-') && !s.chars().any(char::is_control)
}
pub(crate) fn resume(
    a: Agent,
    r: &Resume,
    fork: bool,
    args: &mut Vec<String>,
) -> Result<(), &'static str> {
    if !r.owner_verified
        || !locator(&r.session_id)
        || r.session_key
            != if a == Agy {
                "conversation_id"
            } else {
                "session_id"
            }
    {
        return Err("invalid session locator");
    }
    for path in r.cwd.iter().chain(&r.transcript_path) {
        if !Path::new(path).is_absolute() || !locator(path) {
            return Err("incompatible session path");
        }
    }
    if fork && matches!(a, Qwen | Hermes | Agy) {
        return Err("fork unsupported");
    }
    let id = &r.session_id;
    let file = r.transcript_path.as_deref();
    match a {
        Claude => {
            args.extend(["--resume".into(), id.clone()]);
            if fork {
                args.push("--fork-session".into())
            }
        }
        Codex => {
            if r.resume_in_launch_cwd {
                let pos = args.len().saturating_sub(2);
                args.splice(pos..pos, ["-c".into(), "tui.resume_cwd=current".into()]);
            }
            args.extend([if fork { "fork" } else { "resume" }.into(), id.clone()])
        }
        OpenCode => args.extend([
            "--session".into(),
            if fork {
                r.forked_session
                    .clone()
                    .filter(|s| locator(s) && s != id)
                    .ok_or("structured fork required")?
            } else {
                id.clone()
            },
        ]),
        Pi => args.extend([
            if fork { "--fork" } else { "--session" }.into(),
            file.ok_or("missing transcript")?.into(),
        ]),
        Hermes | Qwen | Agy => {
            if a == Hermes
                && let Some(p) = file.map(Path::new)
                && p.ends_with("state.db")
                && let Some(dir) = p.parent()
                && dir.parent().is_some_and(|x| x.ends_with("profiles"))
                && let Some(name) = dir
                    .file_name()
                    .and_then(|s| s.to_str())
                    .filter(|s| locator(s))
            {
                args.extend(["-p".into(), name.into()])
            }
            args.extend([
                if a == Agy {
                    "--conversation"
                } else {
                    "--resume"
                }
                .into(),
                id.clone(),
            ])
        }
    }
    Ok(())
}
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shell {
    #[default]
    Posix,
    PowerShell,
    Cmd,
}
pub fn quote(s: &str, shell: Shell) -> String {
    match shell {
        Shell::Posix => format!(
            "'{}'",
            s.split('\'')
                .map(|s| s.replace('\\', "'\"\\\\\"'"))
                .collect::<Vec<_>>()
                .join("'\"'\"'")
        ),
        Shell::PowerShell if s.contains(['\n', '\t', '\r']) => format!(
            "\"{}\"",
            s.replace('`', "``")
                .replace('$', "`$")
                .replace('"', "\"\"")
                .replace('\n', "`n")
                .replace('\r', "`r")
                .replace('\t', "`t")
        ),
        Shell::PowerShell => {
            let mut out = String::from("'");
            for c in s.chars() {
                if "'‘’‚‛".contains(c) {
                    out.push(c)
                }
                out.push(c)
            }
            out.push('\'');
            out
        }
        Shell::Cmd => {
            let mut out = String::from("\"");
            let mut slashes = 0;
            for c in s.chars() {
                if c == '\\' {
                    slashes += 1;
                    continue;
                }
                out.push_str(&"\\".repeat(if matches!(c, '"' | '%') {
                    slashes * 2
                } else {
                    slashes
                }));
                slashes = 0;
                match c {
                    '"' => out.push_str("\\\""),
                    '%' => out.push_str("\"^%\""),
                    _ => out.push(c),
                }
            }
            out.push_str(&"\\".repeat(slashes * 2));
            out.push('"');
            out
        }
    }
}
#[derive(Default, Clone, Debug)]
pub struct Request {
    pub source: Source,
    pub branch: Option<String>,
    pub preferences: Preferences,
    pub prompt: Option<String>,
    pub user_args: Vec<String>,
    pub resume: Option<Resume>,
    pub fork: bool,
    pub is_root: bool,
    pub shell: Shell,
    pub explicit_env: BTreeMap<String, String>,
    pub policy: TeamPolicySeam,
    pub stdin: bool,
}
pub struct LaunchPlan {
    pub agent: Agent,
    pub source: Source,
    pub spec: LaunchSpec,
    pub notices: Vec<&'static str>,
    pub fork_parent_session_id: Option<String>,
    command: String,
}
pub fn render_cli_command(plan: &LaunchPlan) -> String {
    plan.command.clone()
}
fn preview(a: Agent, r: &Request) -> Result<String, &'static str> {
    let mut line = "vibe agents new".to_string();
    let p = &r.preferences;
    for (key, value) in [
        ("agent", Some(a.slug())),
        ("from", Some(r.source.argument().as_str())),
        ("branch", r.branch.as_deref()),
        ("model", p.model.as_deref()),
        ("effort", p.effort.as_deref()),
        ("speed", p.speed.as_deref()),
        ("permission-mode", Some(p.permission_mode.name())),
        ("prompt", r.prompt.as_deref()),
    ] {
        if let Some(value) = value {
            let value = quote(value, r.shell);
            if r.shell != Shell::Posix && value.chars().any(char::is_control) {
                return Err("prompt cannot be represented in this shell");
            }
            line.push_str(&format!(" --{key} {value}"))
        }
    }
    Ok(line)
}
pub fn environment(
    a: Agent,
    inherited: BTreeMap<String, String>,
    explicit: &BTreeMap<String, String>,
) -> BTreeMap<String, String> {
    let mut env: BTreeMap<_, _> = inherited
        .into_iter()
        .filter(|(k, _)| {
            let key = k.to_ascii_uppercase();
            if key
                .strip_prefix("CODEX_")
                .is_some_and(|r| r.starts_with("THREAD") || r.starts_with("SESSION"))
            {
                return false;
            }
            ![
                "CLAUDECODE",
                "CLAUDE_CODE_",
                "VIBE_AGENT",
                "VIBE_LAUNCH",
                "VIBE_HOOK",
                "VIBE_AZURE_DEVOPS_",
                "VIBE_GITEA_TOKEN",
                "VIBE_BITBUCKET_",
                "OPENCODE_SESSION",
                "HERMES_SESSION",
                "QWEN_SESSION",
                "PI_SESSION",
            ]
            .iter()
            .any(|s| key.starts_with(s))
        })
        .collect();
    if let Some(value) = env.get_mut("__COMPAT_LAYER") {
        *value = value
            .split_whitespace()
            .filter(|v| !v.to_lowercase().starts_with("detectors"))
            .collect::<Vec<_>>()
            .join(" ");
        if value.is_empty() {
            env.remove("__COMPAT_LAYER");
        }
    }
    env.extend(explicit.clone());
    if let Some((k, v)) = match a {
        Claude => Some(("DISABLE_AUTOUPDATER", "1")),
        OpenCode => Some(("OPENCODE_DISABLE_AUTOUPDATE", "true")),
        Agy => Some(("AGY_CLI_DISABLE_AUTO_UPDATE", "true")),
        Pi => Some(("PI_SKIP_VERSION_CHECK", "1")),
        _ => None,
    } {
        env.entry(k.into()).or_insert_with(|| v.into());
    }
    env
}
pub mod platform;

pub fn plan(
    check: &Check,
    cwd: PathBuf,
    r: &Request,
    consented: Option<&Endpoint>,
) -> Result<LaunchPlan, &'static str> {
    let placement = crate::accounts::placement::Placement::for_workspace(&cwd);
    let settings = super::settings::for_workspace(&cwd);
    let r = &r.with_settings(check.agent, &settings)?;
    let hooks = super::settings::hooks(&settings, check.agent);
    let consented = if hooks { consented } else { None };
    let mut launch = plan_with_catalog(check, &Catalog::new(check, r.policy), cwd, r, consented)?;
    let spec = &mut launch.spec;
    if check.agent == Codex {
        // Only a managed selection may provision history, never an inherited CODEX_HOME.
        let mut selected = BTreeMap::new();
        crate::accounts::codex_home::configured(&settings, &mut selected)?;
        if let Some(home) = selected.get("CODEX_HOME") {
            placement.seed_history(home)?;
        }
        spec.env.extend(selected);
    }
    super::settings::isolate(check.agent, &settings, &mut spec.env);
    if super::settings::update_policy(
        check.agent,
        &settings,
        std::path::Path::new(&spec.program),
        &mut spec.args,
        &mut spec.env,
    ) {
        launch
            .notices
            .push("Check for CLI updates between sessions");
    }
    if check.agent == Codex
        && settings["codex_terminal_server_isolation"] == false
        && settings["codex_shared_server_warning"] != false
    {
        launch
            .notices
            .push("Shared Codex server: status reporting may be inaccurate");
    }
    platform::prepare(&placement, check.agent, spec)?;
    Ok(launch)
}
pub fn plan_with_catalog(
    check: &Check,
    catalog: &Catalog,
    cwd: PathBuf,
    r: &Request,
    consented: Option<&Endpoint>,
) -> Result<LaunchPlan, &'static str> {
    if !check.launchable() || catalog.agent != check.agent {
        return Err("blocked by preflight");
    }
    if r.prompt
        .as_ref()
        .is_some_and(|s| s.trim().is_empty() || s.contains('\0'))
    {
        return Err("--prompt requires non-whitespace text");
    }
    if r.fork && r.resume.is_none() {
        return Err("fork requires session");
    }
    let a = check.agent;
    let mut prefs = catalog.validate(&r.preferences, r.source != Source::CurrentWorktree)?;
    let mut notices = vec![];
    if check.status == Verdict::Unknown {
        notices.push("unknown CLI version")
    }
    let mut env = environment(
        a,
        std::env::vars_os()
            .filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))
            .collect(),
        &r.explicit_env,
    );
    let root = r.is_root
        && a == Claude
        && !env.contains_key("IS_SANDBOX")
        && !env.contains_key("CLAUDE_CODE_BUBBLEWRAP")
        && std::env::var_os("CLAUDE_CODE_BUBBLEWRAP").is_none();
    let restricted = r.policy.full_access_restricted;
    if restricted {
        env.retain(|k, _| {
            !["YOLO", "BYPASS", "SKIP_PERMISSIONS", "FULL_ACCESS"]
                .iter()
                .any(|s| k.to_ascii_uppercase().contains(s))
        });
        if r.preferences.permission_mode == PermissionMode::FullAccess {
            notices.push(crate::runtime::lifecycle::access_label(true, restricted));
            prefs.permission_mode = PermissionMode::Ask
        }
    }
    if root && prefs.permission_mode == PermissionMode::FullAccess {
        prefs.permission_mode = PermissionMode::Ask;
        notices.push("root: asking permission")
    }
    let mut user = vec![];
    if let Some(session) = &r.resume {
        if a == Codex && !r.fork && !restricted {
            let parsed = flags::merge(
                a,
                PermissionMode::Default,
                &session.recorded_args,
                false,
                false,
                true,
                true,
            )?;
            user.extend(parsed.args);
            user.extend(parsed.tail)
        } else {
            user.extend(session.recorded_args.clone())
        }
    }
    user.extend(r.user_args.clone());
    let mut parsed = flags::merge(
        a,
        prefs.permission_mode,
        &user,
        restricted,
        root,
        r.resume.is_some(),
        false,
    )?;
    if parsed.removed {
        notices.push("permission override removed")
    }
    if a == Claude
        && prefs.effort.is_none()
        && let Some(e) = r.resume.as_ref().and_then(|s| s.effort.clone())
    {
        if !locator(&e) {
            return Err("invalid effort");
        }
        prefs.effort = Some(e)
    }
    flags::apply(a, &prefs, &mut parsed);
    let mut args = parsed.args;
    let launch_token = token();
    if let Some(ep) = consented {
        let overlay = launch_hook_overlay(a, ep, &launch_token);
        args.extend(overlay.args);
        env.extend(overlay.env)
    }
    if let Some(session) = &r.resume {
        resume(a, session, r.fork, &mut args)?
    }
    let terminated = !parsed.tail.is_empty();
    args.extend(parsed.tail);
    let prompt = match &r.prompt {
        None => PromptChannel::None,
        Some(text) if r.stdin && matches!(a, Claude | Codex) => {
            PromptChannel::Stdin(text.as_bytes().to_vec())
        }
        Some(text) => {
            let flag = match a {
                Claude | Codex => {
                    if !terminated {
                        args.push("--".into())
                    }
                    None
                }
                Qwen => Some("--prompt-interactive"),
                OpenCode => Some("--prompt"),
                Hermes => {
                    args.push("chat".into());
                    Some("--query")
                }
                Pi if !terminated && text.trim_start().starts_with('-') => {
                    args.push("--".into());
                    None
                }
                Pi | Agy => None,
            };
            PromptChannel::Argument {
                flag: flag.map(String::from),
                text: if a == Agy {
                    format!("-i={text}")
                } else {
                    text.clone()
                },
            }
        }
    };
    let spec = LaunchSpec {
        program: check
            .executable
            .as_ref()
            .unwrap()
            .to_str()
            .ok_or("invalid executable path")?
            .into(),
        args,
        cwd,
        env,
        policy: EnvPolicy::Clear,
        host_target: "local".into(),
        launch_token,
        prompt,
        stdio: if r.stdin {
            StdioMode::Pipes
        } else {
            StdioMode::Inherit
        },
    };
    Ok(LaunchPlan {
        agent: a,
        source: r.source.clone(),
        spec,
        notices,
        fork_parent_session_id: r
            .resume
            .as_ref()
            .filter(|_| r.fork)
            .map(|s| s.session_id.clone()),
        command: preview(a, r)?,
    })
}
#[derive(Clone, Debug)]
pub struct Action {
    pub id: String,
    pub agent: Agent,
    pub request: Request,
    pub binding: Option<&'static str>,
}
pub fn actions(
    default: Agent,
    enabled: &[Agent],
    profiles: Vec<(String, Agent, Request)>,
) -> Vec<Action> {
    let s = super::settings::global();
    let default = enabled
        .iter()
        .copied()
        .find(|a| s["default_agent"] == a.slug())
        .unwrap_or(default);
    let mut rows = vec![Action {
        id: "vibe.stage.add_member".into(),
        agent: default,
        request: Request::default(),
        binding: cfg!(target_os = "macos").then_some("Mod+Alt+T"),
    }];
    for &agent in enabled {
        rows.push(Action {
            id: format!("vibe.stage.add_member.{}", agent.slug()),
            agent,
            request: Request::default(),
            binding: None,
        })
    }
    for (id, agent, request) in profiles {
        if enabled.contains(&agent) {
            rows.push(Action {
                id: format!("tab.profile.{id}"),
                agent,
                request,
                binding: None,
            })
        }
    }
    rows
}
