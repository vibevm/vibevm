#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A07-catalog-and-launch#launch"
);
use anyhow::{Result, anyhow, ensure};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};
use vibe_agents::{
    Tier1Agent,
    catalog::{launch::*, options::*, preflight::Search, rename::Naming, source},
    launch_seam::{LocalProcessExecutor, PromptChannel},
};
use vibe_wt::git::{RepoContext, run_git_with_timeout};
#[derive(Debug, clap::Args)]
pub struct Options {
    #[arg(long)]
    pub agent: String,
    /// current, branch:NAME, base ref, pr:NUMBER, or task:ID.
    #[arg(long)]
    pub from: Option<String>,
    #[arg(long)]
    pub branch: Option<String>,
    #[arg(long)]
    pub model: Option<String>,
    #[arg(long)]
    pub effort: Option<String>,
    #[arg(long)]
    pub speed: Option<String>,
    #[arg(long,default_value="default",value_parser=["ask","accept-edits","auto","full-access","default"])]
    pub permission_mode: String,
    #[arg(long, allow_hyphen_values = true)]
    pub prompt: Option<String>,
    #[arg(long)]
    pub dry_run: bool,
    /// Allow inline status hooks for this provider (or pass =false to decline).
    #[arg(long,num_args=0..=1,default_missing_value="true")]
    pub hooks_consent: Option<bool>,
}
fn copy_ignored(root: &Path, target: &Path, linked: &[PathBuf]) -> Result<()> {
    let files = source::includes(root, linked, |args| {
        let args = args.iter().map(String::as_str).collect::<Vec<_>>();
        let out = run_git_with_timeout(root, &args, Duration::from_secs(30), &[], None)
            .map_err(std::io::Error::other)?;
        if !out.success {
            return Err(std::io::Error::other("cannot list ignored entries"));
        }
        String::from_utf8(out.stdout).map_err(std::io::Error::other)
    });
    let root = root.canonicalize()?;
    let target = target.canonicalize()?;
    for file in files {
        let input = root.join(&file);
        let output = target.join(&file);
        if output.exists() || input.canonicalize()? != input {
            continue;
        }
        let mut dir = target.clone();
        for part in Path::new(&file).parent().unwrap().components() {
            dir.push(part);
            if !dir.exists() {
                fs::create_dir(&dir)?
            }
            ensure!(dir.canonicalize()? == dir, "linked destination directory")
        }
        let mut src = fs::File::open(input)?;
        let mut dst = fs::File::create_new(output)?;
        dst.set_permissions(src.metadata()?.permissions())?;
        std::io::copy(&mut src, &mut dst)?;
    }
    Ok(())
}
fn checkout(cwd: &Path, r: &Request, agent: Tier1Agent) -> Result<PathBuf> {
    if r.source == Source::CurrentWorktree {
        return Ok(cwd.into());
    }
    let repo = RepoContext::discover(cwd)?;
    let all = repo.list_worktrees()?;
    let existing = matches!(r.source, Source::ExistingBranch(_)) && r.branch.is_none();
    let base = match &r.source {
        Source::ExistingBranch(name) => {
            ensure!(source::safe_ref(name), "invalid branch");
            if existing && let Some(w) = all.iter().find(|w| w.branch.as_deref() == Some(name)) {
                return Ok(w.path.clone());
            }
            name.clone()
        }
        Source::NewBranch { base } => base.clone(),
        Source::FromTask(_) => "HEAD".into(),
        Source::PrMr(item) => {
            let mr = item.contains("/merge_requests/");
            let id = item
                .trim_start_matches("pr:")
                .trim_end_matches('/')
                .rsplit('/')
                .next()
                .unwrap_or("")
                .parse::<u64>()?;
            let kind = if mr { "merge-requests" } else { "pull" };
            let reference = format!("refs/{kind}/{id}/head");
            repo.git_checked(cwd, &["fetch", "origin", &reference])?;
            repo.git_checked(cwd, &["rev-parse", "--verify", "FETCH_HEAD"])?
                .trim()
                .to_owned()
        }
        Source::CurrentWorktree => unreachable!(),
    };
    let base = source::base(&base, |args| {
        let out = repo.git(cwd, args).map_err(|e| e.to_string())?;
        match out.status_code {
            Some(0) => Ok(Some(String::from_utf8_lossy(&out.stdout).into_owned())),
            Some(1) => Ok(None),
            _ => Err(format!("git {} failed", args[0])),
        }
    })
    .map_err(anyhow::Error::msg)?;
    let reuse = existing
        && !base.starts_with("refs/remotes/")
        && repo
            .git(
                cwd,
                &[
                    "show-ref",
                    "--verify",
                    "--quiet",
                    &format!("refs/heads/{base}"),
                ],
            )?
            .success;
    let auto = !reuse && r.branch.is_none();
    let branch = if reuse {
        base.clone()
    } else if let Some(b) = &r.branch {
        b.clone()
    } else {
        vibe_wt::petname::allocate_unique_petname(&repo, &all, 100)?
    };
    ensure!(source::safe_ref(&branch), "invalid branch");
    let root = repo.worktree_root.as_deref().unwrap_or(cwd);
    let parent = root.parent().ok_or_else(|| anyhow!("no worktree parent"))?;
    let dir = parent.join(format!("{}-{}", repo.repo_name, branch.replace('/', "-")));
    ensure!(!dir.exists(), "worktree destination exists");
    let dest = dir
        .to_str()
        .ok_or_else(|| anyhow!("invalid checkout path"))?;
    if reuse {
        repo.git_checked(cwd, &["worktree", "add", "--", dest, &branch])?;
    } else {
        repo.git_checked(cwd, &["worktree", "add", "-b", &branch, "--", dest, &base])?;
    }
    if auto {
        let mut naming = Naming::allocated(Some(branch.clone()), branch);
        let state = super::state_dir()?.join("naming");
        fs::create_dir_all(&state)?;
        let id = repo.git_checked(&dir, &["rev-parse", "--absolute-git-dir"])?;
        use sha2::{Digest, Sha256};
        let path = state.join(
            Sha256::digest(id.trim())
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
                + ".json",
        );
        if let Source::FromTask(task) = &r.source {
            naming.title = task.clone()
        }
        naming.save(&path)?;
    }
    let linked = all.iter().map(|w| w.path.clone()).collect::<Vec<_>>();
    if let Err(err) = copy_ignored(root, &dir, &linked) {
        eprintln!("{0}: skipped workspace includes: {err}", agent.slug())
    }
    Ok(dir)
}
pub fn run(options: Options, json_mode: bool) -> Result<Value> {
    start(options, json_mode, None)
}
pub(super) fn start(options: Options, json_mode: bool, root: Option<&Path>) -> Result<Value> {
    use super::runtime;
    use std::io::IsTerminal;
    let a = Tier1Agent::ALL
        .into_iter()
        .find(|a| a.slug() == options.agent)
        .ok_or_else(|| anyhow!("unknown agent"))?;
    let cwd = root
        .map(Path::to_path_buf)
        .unwrap_or(std::env::current_dir()?);
    let source = Source::parse(options.from.as_deref(), options.branch.as_deref());
    let r = Request {
        source,
        branch: options.branch,
        preferences: Preferences {
            model: options.model,
            effort: options.effort,
            speed: options.speed,
            permission_mode: serde_json::from_value(json!(options.permission_mode))?,
        },
        prompt: options.prompt,
        shell: if cfg!(windows) {
            Shell::PowerShell
        } else {
            Shell::Posix
        },
        is_root: is_root(),
        ..Request::default()
    };
    ensure!(
        r.branch.as_deref().is_none_or(source::safe_ref),
        "invalid branch"
    );
    let search = Search::local();
    let exec = LocalProcessExecutor;
    let check = search.check(&exec, &cwd, a);
    ensure!(
        check.launchable(),
        "{}: {:?} (version {:?}, minimum {:?})",
        a.slug(),
        check.status,
        check.version,
        check.minimum_version
    );
    let launch = plan(&check, cwd.clone(), &r, None).map_err(anyhow::Error::msg)?;
    for message in &launch.notices {
        eprintln!("{message}")
    }
    if r.source != Source::CurrentWorktree {
        ensure!(search.git(&exec).is_some(), "missing git");
    }
    if let Source::PrMr(item) = &r.source {
        let forge = search.hosted(
            &exec,
            item.contains("/merge_requests/"),
            &Default::default(),
            0,
        );
        ensure!(forge.authenticated, "forge authentication required")
    }
    let command = render_cli_command(&launch);
    if options.dry_run {
        return Ok(
            json!({"command":command,"source":launch.source,"dryRun":true,"notices":launch.notices}),
        );
    }
    let installed = runtime::installed(a)?;
    let mut decision = runtime::hooks(a, options.hooks_consent)?;
    if !installed
        && decision.is_none()
        && root.is_none()
        && !json_mode
        && std::io::stdin().is_terminal()
    {
        eprintln!("Allow inline status hooks for {}? [y/N]", a.slug());
        let mut answer = String::new();
        if std::io::stdin().read_line(&mut answer)? > 0 {
            decision = runtime::hooks(
                a,
                Some(matches!(
                    answer.trim().to_lowercase().as_str(),
                    "y" | "yes" | "да" | "д"
                )),
            )?;
        }
    }
    runtime::ensure_running()?;
    let target = checkout(&cwd, &r, a)?;
    let spec = launch.spec;
    let mut prompt = vec![];
    if let PromptChannel::Argument { flag, text } = spec.prompt {
        prompt.extend(flag);
        prompt.push(text);
    }
    let env: std::collections::BTreeMap<_, _> = spec
        .env
        .into_iter()
        .filter(|(k, _)| {
            matches!(
                k.as_str(),
                "DISABLE_AUTOUPDATER"
                    | "OPENCODE_DISABLE_AUTOUPDATE"
                    | "AGY_CLI_DISABLE_AUTO_UPDATE"
                    | "PI_SKIP_VERSION_CHECK"
            )
        })
        .collect();
    let row = runtime::request(
        "pty.open",
        json!({"provider":a.slug(),"cwd":target,"args":spec.args,"env":env,"prompt":prompt,"consented":decision==Some(true) || installed,"installed":installed,"client":root.map(|_|"stage")}),
    )?;
    ensure!(row["id"].is_string(), "{}", row["message"]);
    Ok(row)
}
#[cfg(unix)]
fn is_root() -> bool {
    use std::os::unix::fs::MetadataExt;
    tempfile::tempdir()
        .and_then(|d| d.path().metadata())
        .map_or(true, |m| m.uid() == 0)
}
#[cfg(not(unix))]
fn is_root() -> bool {
    false
}
