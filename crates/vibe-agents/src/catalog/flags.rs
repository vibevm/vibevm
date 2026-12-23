#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A07-catalog-and-launch#launch"
);
use super::options::{
    PermissionMode::{self, *},
    Preferences,
};
use crate::Tier1Agent::{self as Agent, *};
fn native(a: Agent, m: PermissionMode) -> &'static [&'static str] {
    match (a, m) {
        (Claude, Ask) => &["--permission-mode", "default"],
        (Claude, AcceptEdits) => &["--permission-mode", "acceptEdits"],
        (Claude, Auto) => &["--permission-mode", "auto"],
        (Claude | Agy, FullAccess) => &["--dangerously-skip-permissions"],
        (Codex, Ask) => &[
            "-a",
            "on-request",
            "-s",
            "read-only",
            "-c",
            "approvals_reviewer=user",
        ],
        (Codex, Auto) => &["--approve-for-me"],
        (Codex, FullAccess) => &["--dangerously-bypass-approvals-and-sandbox"],
        (Agy, Auto) => &["--mode", "auto"],
        (Qwen, FullAccess) => &["--approval-mode", "yolo"],
        (Hermes, FullAccess) => &["--yolo"],
        _ => &[],
    }
}
#[derive(Default)]
pub(super) struct Parsed {
    pub args: Vec<String>,
    pub removed: bool,
    pub tail: Vec<String>,
    pub effort: bool,
    pub speed: bool,
    pub model: bool,
    pub updates: bool,
}
pub(super) fn merge(
    agent: Agent,
    mode: PermissionMode,
    user: &[String],
    restricted: bool,
    root: bool,
    resume: bool,
    recorded: bool,
) -> Result<Parsed, &'static str> {
    let mut out = Parsed::default();
    let mut i = 0;
    let mut carrier = false;
    let mut sandbox = false;
    let mut variadic = false;
    while i < user.len() {
        let arg = &user[i];
        if arg == "--" {
            out.tail = user[i..].to_vec();
            break;
        }
        let (mut k, mut inline) = arg
            .split_once('=')
            .map_or((arg.as_str(), None), |(a, b)| (a, Some(b)));
        if agent == Codex
            && arg.len() > 2
            && ["-c", "-s", "-a", "-m"].iter().any(|p| arg.starts_with(p))
        {
            k = &arg[..2];
            inline = Some(arg[2..].trim_start_matches('='))
        }
        let takes = matches!(
            k,
            "--permission-mode"
                | "--approval-mode"
                | "--mode"
                | "-mode"
                | "--model"
                | "-m"
                | "--effort"
                | "--plugin-dir"
                | "--settings"
                | "--system-prompt"
                | "--append-system-prompt"
                | "--resume"
                | "-r"
                | "--session"
                | "--conversation"
                | "--variant"
                | "--config"
                | "--sandbox"
                | "--ask-for-approval"
        ) || agent == Codex && matches!(k, "-s" | "-a" | "-c");
        let n = if takes && inline.is_none() { 2 } else { 1 };
        let value = inline
            .or_else(|| {
                if n == 2 {
                    user.get(i + 1).map(String::as_str)
                } else {
                    None
                }
            })
            .unwrap_or("");
        if i + n > user.len() {
            return Err("missing option value");
        }
        let config = agent == Codex && matches!(k, "-c" | "--config");
        let key = if config {
            value
                .split('=')
                .next()
                .unwrap_or("")
                .trim()
                .split('.')
                .next()
                .unwrap_or("")
                .trim_matches(['\'', '"'])
        } else {
            ""
        };
        let is_sandbox = matches!(k, "-s" | "--sandbox") || key == "sandbox_mode";
        let direct = matches!(
            k,
            "--dangerously-skip-permissions"
                | "-dangerously-skip-permissions"
                | "--allow-dangerously-skip-permissions"
                | "--dangerously-bypass-approvals-and-sandbox"
                | "--yolo"
                | "-y"
        );
        let bypass = direct
            || is_sandbox && value.contains("danger-full-access")
            || matches!(k, "--permission-mode" | "--approval-mode")
                && matches!(value, "bypassPermissions" | "yolo");
        let permission = bypass
            || is_sandbox
            || matches!(
                key,
                "approval_policy" | "approvals_reviewer" | "sandbox_workspace_write"
            )
            || matches!(
                k,
                "--mode"
                    | "-mode"
                    | "--permission-mode"
                    | "--approval-mode"
                    | "-a"
                    | "--ask-for-approval"
                    | "--approve-for-me"
                    | "--full-auto"
            );
        let stale = resume
            && agent == Claude
            && matches!(
                k,
                "--resume" | "-r" | "--continue" | "-c" | "--fork-session"
            );
        let unsafe_gap = variadic && user.get(i + n).is_some_and(|s| !s.starts_with('-'));
        if restricted && bypass && unsafe_gap {
            return Err("ambiguous permission override");
        }
        if bypass && (restricted || root && !unsafe_gap) {
            out.removed = true
        } else if !stale && !(recorded && permission) {
            sandbox |= is_sandbox;
            carrier |= permission
                || (!takes
                    && k.starts_with('-')
                    && !matches!(
                        k,
                        "--verbose" | "--allowedTools" | "--disallowedTools" | "--add-dir"
                    ));
            out.model |= matches!(k, "-m" | "--model") || key == "model";
            out.effort |= matches!(k, "--effort" | "--variant") || key == "model_reasoning_effort";
            out.speed |= key == "service_tier";
            out.updates |= key == "check_for_update_on_startup";
            out.args.extend_from_slice(&user[i..i + n]);
        }
        if k.starts_with('-') {
            variadic = matches!(k, "--allowedTools" | "--disallowedTools" | "--add-dir")
        }
        i += n;
    }
    let inject = if restricted && agent == Codex && resume && !sandbox {
        if carrier {
            &["-s", "read-only"][..]
        } else {
            native(agent, Ask)
        }
    } else if carrier {
        &[]
    } else {
        native(agent, mode)
    };
    if variadic && !inject.is_empty() {
        let mut prefix: Vec<_> = inject.iter().map(|s| s.to_string()).collect();
        prefix.append(&mut out.args);
        out.args = prefix
    } else {
        out.args.extend(inject.iter().map(|s| s.to_string()))
    }
    Ok(out)
}
pub(super) fn apply(a: Agent, p: &Preferences, parsed: &mut Parsed) {
    let args = &mut parsed.args;
    if !parsed.model
        && let Some(m) = &p.model
    {
        args.extend([if a == Codex { "-m" } else { "--model" }.into(), m.clone()])
    }
    if !parsed.effort
        && let Some(e) = &p.effort
    {
        match a {
            Codex => args.extend(["-c".into(), format!("model_reasoning_effort=\"{e}\"")]),
            _ => args.extend([
                match a {
                    OpenCode => "--variant",
                    Pi => "--thinking",
                    _ => "--effort",
                }
                .into(),
                e.clone(),
            ]),
        }
    }
    if !parsed.speed
        && let Some(s) = &p.speed
    {
        match a {
            Codex => args.extend(["-c".into(), format!("service_tier=\"{s}\"")]),
            Claude if s == "fast" => args.push("--fast".into()),
            _ => (),
        }
    }
    if a == Codex && !parsed.updates {
        args.extend(["-c".into(), "check_for_update_on_startup=false".into()])
    }
}
