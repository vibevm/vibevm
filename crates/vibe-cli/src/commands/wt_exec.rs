//! Read-only worktree selection and per-process instruction delivery. Unlike `wt switch`,
//! probing a target must not even create an audit log under its shared Git directory.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

use crate::{cli::wt::ExecArgs, output::Context};
use anyhow::{Context as _, Result, bail, ensure};
use serde::Serialize;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::Command,
    str::FromStr,
};
use vibe_core::manifest::{Lockfile, Manifest};
use vibe_workspace::{
    system_prompt::{
        CarrierDocument, HarnessKind, Launch, OPENCODE_MEASURED_VERSION, Provenance,
        QWEN_IDENTITY_ENV,
    },
    user_project::stealth::resolve_stealth_override_for_path,
    vibedeps,
};
use vibe_wt::{INHERITED_GIT_PATH_VARS, parse_worktree_porcelain_z, run_git};

const SETUP: &str = "run `vibe init` or `vibe user override init --stealth` (spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT)";
const BOOT: &str = "vibevm/vibespecs/boot";

#[derive(Debug, Clone, Copy)]
pub enum ExecAgent {
    Native(HarnessKind),
    Gemini,
}

impl FromStr for ExecAgent {
    type Err = String;
    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        let name = raw.to_ascii_lowercase();
        match name.as_str() {
            "gemini" => Ok(Self::Gemini),
            "claude-code" => Ok(Self::Native(HarnessKind::Claude)),
            "qwen-code" => Ok(Self::Native(HarnessKind::Qwen)),
            name => HarnessKind::parse(name).map(Self::Native).ok_or_else(|| format!("unknown agent `{raw}`; choose claude, codex, qwen, opencode, pi, hermes, or gemini")),
        }
    }
}

fn target_dir(cwd: &Path, selector: Option<&str>) -> Result<PathBuf> {
    if let Some(selector) = selector {
        let list = run_git(cwd, &["worktree", "list", "--porcelain", "-z"], &[], None)?;
        let path = cwd
            .join(selector)
            .canonicalize()
            .ok()
            .map(|p| vibe_wt::strip_verbatim_prefix(&p));
        ensure!(
            list.success,
            "cannot list worktrees: {}",
            String::from_utf8_lossy(&list.stderr)
        );
        let mut matches = parse_worktree_porcelain_z(&list.stdout)
            .into_iter()
            .filter(|w| {
                !w.is_bare
                    && !w.is_prunable
                    && (w.branch.as_deref() == Some(selector) || path.as_ref() == Some(&w.path))
            });
        let selected = matches.next().with_context(|| {
            format!("no registered worktree `{selector}`; run `git worktree list`")
        })?;
        ensure!(
            matches.next().is_none(),
            "ambiguous worktree `{selector}`; pass its absolute path"
        );
        return Ok(selected.path.canonicalize()?);
    }
    let top = run_git(cwd, &["rev-parse", "--show-toplevel"], &[], None)?;
    ensure!(
        top.success,
        "select a Git worktree or use --worktree <branch|path>; {SETUP}"
    );
    let line = std::str::from_utf8(&top.stdout)?
        .strip_suffix('\n')
        .context("invalid Git worktree path")?;
    #[cfg(windows)]
    let line = line.strip_suffix('\r').unwrap_or(line);
    Ok(Path::new(line).canonicalize()?)
}

fn source(target: &Path) -> Result<(PathBuf, &'static str)> {
    if target.join(Manifest::FILENAME).try_exists()? {
        return Ok((target.to_owned(), "in-repo"));
    }
    let settings = vibe_core::settings::settings_dir().with_context(|| SETUP)?;
    let root = resolve_stealth_override_for_path(&settings, target)
        .with_context(|| format!("cannot resolve stealth binding; {SETUP}"))?
        .with_context(|| format!("no enabled stealth binding; {SETUP}"))?;
    Ok((root, "stealth-override"))
}

fn carrier_file(root: &Path) -> Result<PathBuf> {
    let root = root.canonicalize()?;
    for name in [
        "SYSTEM.md",
        "AGENT-LANE.md",
        "STATIC.xml",
        "STATIC.md",
        "INDEX.md",
    ] {
        let path = root.join(BOOT).join(name);
        match fs::symlink_metadata(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            other => {
                other?;
            }
        }
        let real = path.canonicalize()?;
        ensure!(
            real.starts_with(&root) && real.is_file(),
            "invalid boot carrier {}; restore a regular file inside the project",
            path.display()
        );
        return Ok(real);
    }
    bail!(
        "no boot instructions under {}; build the boot lane or {SETUP}",
        root.join(BOOT).display()
    )
}

/// The lock selects the installed package, never whichever historical slot happens to sort last.
/// No binary (including `opencode --version`) may run when planning a dry run.
fn replacement(root: &Path, lane: &Path, args: &[String]) -> Result<Option<CarrierDocument>> {
    let lock = root.join(Lockfile::FILENAME);
    if !lock.try_exists()? {
        return Ok(None);
    }
    let lock = Lockfile::parse_str(&fs::read_to_string(lock)?)?;
    let Some(pkg) = lock
        .packages
        .iter()
        .find(|p| p.group.as_str() == "org.vibevm.opencode" && p.name.as_str() == "opencode")
    else {
        return Ok(None);
    };
    let slot = vibedeps::slot_abs_path(root, &pkg.group, pkg.name.as_str(), &pkg.version);
    let dir = Provenance::set_dir(&slot, OPENCODE_MEASURED_VERSION);
    if !dir.try_exists()? {
        return Ok(None);
    }
    let dir = dir.canonicalize()?;
    let explain = |e: vibe_workspace::system_prompt::BaseError| {
        anyhow::anyhow!("OpenCode base: {e}; reinstall its locked package")
    };
    let provenance = Provenance::read(&dir).map_err(explain)?;
    ensure!(
        provenance.harness == "opencode" && provenance.harness_version == OPENCODE_MEASURED_VERSION,
        "OpenCode provenance mismatch; reinstall the locked base package"
    );
    for base in &provenance.base {
        ensure!(
            dir.join(&base.file).canonicalize()?.starts_with(&dir),
            "OpenCode base escaped the versioned package; reinstall the locked base package"
        );
    }
    let mut model = None;
    let mut args = args.iter().map(String::as_str);
    while let Some(arg) = args.next() {
        if arg == "--" {
            break;
        }
        if matches!(arg, "-m" | "--model") {
            model = args.next();
        } else if let Some(value) = arg.strip_prefix("--model=") {
            model = Some(value);
        }
    }
    let model = model
        .filter(|v| !v.is_empty() && !v.starts_with('-'))
        .context(
            "OpenCode replacement requires the launch model; pass `-- --model <provider/model>`",
        )?;
    let model = model.split_once('/').map_or(model, |(_, id)| id);
    let base = provenance
        .compose(
            &dir,
            &Launch {
                model_id: model,
                model_name: model,
                tools: &provenance.gate_tools(),
            },
        )
        .map_err(explain)?;
    let doc = provenance.carrier_document(&base, lane).map_err(explain)?;
    // Package data supplies the prompt, not arbitrary executable arguments or environment keys.
    ensure!(
        doc.env == "OPENCODE_CONFIG_CONTENT" && doc.flags == ["--standalone"],
        "unexpected OpenCode launch switches; reinstall the measured carrier"
    );
    Ok(Some(doc))
}

#[derive(Serialize)]
struct Plan {
    agent: &'static str,
    program: &'static str,
    argv: Vec<String>,
    env_overrides: BTreeMap<String, String>,
    carrier_path: PathBuf,
    source_kind: &'static str,
    delivery_mode: &'static str,
    target_dir: PathBuf,
    store_access_roots: Vec<PathBuf>,
    store_access_enabled: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    note: Option<String>,
}

// Keep canonical spellings for containment checks. Only local drive paths need
// conversion for child processes; leave UNC and device namespaces intact.
fn agent_path(path: PathBuf) -> PathBuf {
    #[cfg(windows)]
    if let Some(std::path::Component::Prefix(prefix)) = path.components().next()
        && matches!(prefix.kind(), std::path::Prefix::VerbatimDisk(_))
    {
        return vibe_wt::strip_verbatim_prefix(&path);
    }
    path
}

impl Plan {
    fn build(target_dir: PathBuf, cmd: ExecArgs) -> Result<Self> {
        let (root, source_kind) = source(&target_dir)?;
        let carrier_path = agent_path(carrier_file(&root)?);
        let path = carrier_path
            .to_str()
            .context("boot carrier path must be UTF-8")?;
        let mut argv = Vec::new();
        let mut env_overrides = BTreeMap::new();
        let mut note = None;
        let program = match cmd.agent {
            ExecAgent::Gemini => "gemini",
            ExecAgent::Native(k) => k.as_str(),
        };
        let delivery_mode = match cmd.agent {
            ExecAgent::Native(HarnessKind::Claude | HarnessKind::Pi) => {
                argv.push(
                    if program == "claude" {
                        "--append-system-prompt-file"
                    } else {
                        "--append-system-prompt"
                    }
                    .into(),
                );
                argv.push(path.into());
                "append-file"
            }
            ExecAgent::Native(HarnessKind::Codex) => {
                argv.extend([
                    "-c".into(),
                    format!("model_instructions_file={}", serde_json::to_string(path)?),
                ]);
                "model-instructions-file"
            }
            ExecAgent::Native(HarnessKind::Qwen) => {
                env_overrides.insert(QWEN_IDENTITY_ENV.into(), path.into());
                "identity-file"
            }
            ExecAgent::Native(HarnessKind::OpenCode) => {
                if let Some(doc) = replacement(&root, &carrier_path, &cmd.args)? {
                    argv = doc.flags;
                    env_overrides.insert(doc.env, doc.value);
                    "primary-agent-replacement"
                } else {
                    argv.push("--standalone".into());
                    env_overrides.insert(
                        "OPENCODE_CONFIG_CONTENT".into(),
                        serde_json::json!({"instructions":[path]}).to_string(),
                    );
                    note = Some("No measured OpenCode base installed: these instructions also reach subagents.".into());
                    "stealth-instructions-fallback"
                }
            }
            ExecAgent::Native(HarnessKind::Hermes) => {
                env_overrides.insert("VIBE_BOOT_CARRIER_PATH".into(), path.into());
                note = Some(format!(
                    "Hermes does not load this file automatically. Ask it to read {path} (VIBE_BOOT_CARRIER_PATH)."
                ));
                "manual-read-fallback"
            }
            ExecAgent::Gemini => {
                env_overrides.insert("GEMINI_SYSTEM_MD".into(), path.into());
                "system-file"
            }
        };
        let project = vibe_safefs::Project::open(&target_dir)?;
        let store_access_roots: Vec<_> = vibedeps::external_store_access_roots(&project)?
            .into_iter()
            .map(agent_path)
            .collect();
        let store_access_enabled = !cmd.no_store_access && !store_access_roots.is_empty();
        if store_access_enabled {
            let paths = std::env::join_paths(&store_access_roots)?
                .into_string()
                .map_err(|_| anyhow::anyhow!("store paths must be UTF-8"))?;
            let flag = match cmd.agent {
                ExecAgent::Native(HarnessKind::Claude | HarnessKind::Codex) => Some("--add-dir"),
                ExecAgent::Native(HarnessKind::Qwen) | ExecAgent::Gemini => {
                    Some("--include-directories")
                }
                ExecAgent::Native(HarnessKind::Hermes) => {
                    note.get_or_insert_with(String::new)
                        .push_str(&format!(" Linked dependency store: {paths}."));
                    None
                }
                ExecAgent::Native(HarnessKind::Pi | HarnessKind::OpenCode) => None,
            };
            if let Some(flag) = flag {
                for root in &store_access_roots {
                    argv.extend([
                        flag.to_owned(),
                        root.to_str()
                            .context("store paths must be UTF-8")?
                            .to_owned(),
                    ]);
                }
            }
            env_overrides.insert("VIBE_VIBEDEPS_STORE_ROOT".into(), paths);
        }
        argv.extend(cmd.args);
        Ok(Self {
            agent: program,
            program,
            argv,
            env_overrides,
            carrier_path,
            source_kind,
            delivery_mode,
            target_dir: agent_path(target_dir),
            store_access_roots,
            store_access_enabled,
            note,
        })
    }
}

pub(crate) fn run(ctx: &Context, cwd: &Path, args: ExecArgs) -> Result<()> {
    let dry_run = args.dry_run;
    let plan = Plan::build(target_dir(cwd, args.worktree.as_deref())?, args)?;
    if let Some(note) = &plan.note {
        eprintln!("{note}");
    }
    if dry_run {
        if ctx.is_json() {
            return ctx.emit_json(&plan);
        }
        println!("{}", serde_json::to_string_pretty(&plan)?);
        return Ok(());
    }
    let program = super::agent::program::resolve(plan.program)?;
    let mut command = Command::new(program);
    for key in INHERITED_GIT_PATH_VARS {
        command.env_remove(key);
    }
    command
        .current_dir(&plan.target_dir)
        .envs(&plan.env_overrides)
        .args(&plan.argv);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        Err(command.exec()).with_context(|| format!("cannot start `{}`; check PATH", plan.program))
    }
    #[cfg(not(unix))]
    {
        let status = command
            .status()
            .with_context(|| format!("cannot start `{}`; check PATH", plan.program))?;
        std::process::exit(status.code().unwrap_or(1));
    }
}
