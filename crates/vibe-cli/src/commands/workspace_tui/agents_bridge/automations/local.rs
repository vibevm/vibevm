#![deny(unsafe_code)]
use super::*;
use std::path::Path;
use vibe_agents::launch_seam::{
    EnvPolicy, LaunchSpec, LocalProcessExecutor, PromptChannel, StdioMode,
};

pub(super) fn defaults(root: &Path) -> Defaults {
    let Ok(p) = crate::commands::prefs::load(root) else {
        return Defaults::load();
    };
    // Draft records are optional. Don't turn synthetic empty register objects
    // into schedules or remote targets. Merge explicit keys, not object fields.
    let mut records = toml::Table::new();
    for (t, shared) in [(&p.raw.l1, false), (&p.raw.l2, true), (&p.raw.l3, false)] {
        if let Some(table) = t
            .get("agents")
            .and_then(|a| a.get("automations"))
            .and_then(toml::Value::as_table)
        {
            for (key, value) in table {
                // A tracked rule cannot bypass personal delete confirmation.
                if key == "skip_delete_confirm" && shared {
                    continue;
                }
                records.insert(key.clone(), value.clone());
            }
        }
    }
    Defaults::resolved(
        &[("automations".into(), records.into())]
            .into_iter()
            .collect(),
    )
    .unwrap_or_default()
}

pub(super) fn directories(root: &Path) -> Vec<(PathBuf, bool)> {
    let mut dirs = vec![(root.join(".vibe/agents/automations"), false)];
    if let Some(home) = vibe_core::settings::settings_dir() {
        let user = home.join("agents/automations");
        if user != dirs[0].0 {
            dirs.push((user, true));
        }
    }
    dirs
}
pub(super) fn inside(root: &Path, path: &Path) -> bool {
    directories(root).into_iter().any(|(dir, user)| {
        if path != dir && path.parent() != Some(&dir) {
            return false;
        }
        let base = if user {
            dir.parent().and_then(Path::parent).unwrap()
        } else {
            root
        };
        base.canonicalize().is_ok_and(|base| {
            let expected = base.join(if user {
                "agents/automations"
            } else {
                ".vibe/agents/automations"
            });
            dir.canonicalize().is_ok_and(|d| d == expected) && !path.is_symlink()
        })
    })
}
fn check(root: &Path, command: &str, timeout: Option<u32>) -> Result<(), &'static str> {
    let (program, flags) = if cfg!(windows) {
        ("cmd.exe", vec!["/D", "/S", "/C"])
    } else {
        ("/bin/sh", vec!["-c"])
    };
    let spec = LaunchSpec {
        program: program.into(),
        args: flags
            .into_iter()
            .chain([command])
            .map(String::from)
            .collect(),
        env: Default::default(),
        policy: EnvPolicy::AllowList(
            ["PATH", "HOME", "USERPROFILE", "SystemRoot", "TEMP", "TMP"]
                .map(String::from)
                .into(),
        ),
        cwd: root.into(),
        launch_token: vibe_mux::nonce().map_err(|_| "precheck unavailable")?,
        host_target: "local".into(),
        prompt: PromptChannel::None,
        stdio: StdioMode::Pipes,
    };
    vibe_agents::automations::precheck(&LocalProcessExecutor, spec, timeout).map(|_| ())
}
pub(super) fn manual(row: &mut Row, l: UiLang, root: &Path) -> Result<Vec<String>, &'static str> {
    if !inside(root, &row.path)
        || std::fs::read_to_string(&row.path).ok().as_ref() != Some(&row.source)
    {
        return Err(changed(l));
    }
    let rule = Rule::parse(&row.source)?;
    rule.local_launch()?;
    let m = rule.meta();
    let provider = Tier1Agent::from_app(&m.agent).ok_or("Unknown agent")?;
    let trust = rule.trust(Caller::Owner)?;
    let base = rule.details("workspace").and_then(|t| t.get("base_branch"));
    let from = match m.workspace.as_deref() {
        Some("new" | "worktree") => match base {
            None => "HEAD",
            Some(v) => v
                .as_str()
                .filter(|s| {
                    vibe_agents::catalog::source::safe_ref(s)
                        && *s != "current"
                        && !s.contains("/pull/")
                        && !s.contains("/merge_requests/")
                })
                .ok_or("Invalid base branch")?,
        },
        _ if base.is_some() => return Err("Invalid base branch"),
        _ => "current",
    };
    let mut args = vec![
        "agents".into(),
        "new".into(),
        "--agent".into(),
        provider.slug().into(),
        "--permission-mode".into(),
        "ask".into(),
        "--from".into(),
        from.into(),
        "--prompt".into(),
        format!("{}\n{}", rule.origin(l == UiLang::Ru), rule.prompt()),
    ];
    args.extend(m.args.iter().map(|arg| format!("--extra-arg={arg}")));
    if m.reuse_session {
        args.push(format!("--reuse-session={trust}:{}", row.path.display()));
    }
    row.lane.enqueue(Caller::Owner, Cause::Manual)?;
    row.lane.dispatch(
        &rule,
        &trust,
        true,
        |cmd, timeout| check(root, cmd, timeout),
        |_, _, _, gate| {
            if !inside(root, &row.path)
                || std::fs::read_to_string(&row.path).ok().as_ref() != Some(&row.source)
            {
                return Err(changed(l));
            }
            gate.accept()
        },
    )?;
    Ok(args)
}
