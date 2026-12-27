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
use std::{io::Read, sync::mpsc, time::Instant};
use vibe_agents::launch_seam::{EnvPolicy, LaunchSpec, ProcessExecutor, StdioMode};
use vibe_agents::{
    Tier1Agent,
    catalog::{launch::*, options::*, preflight::Search, rename::Naming, source},
    launch_seam::{LocalProcessExecutor, PromptChannel},
};
use vibe_wt::git::{GitCommandOutput, WorktreeInfo, parse_worktree_porcelain_z};
fn git(cwd: &Path, args: &[&str]) -> Result<GitCommandOutput> {
    let mut child = LocalProcessExecutor.spawn(LaunchSpec {
        program: "git".into(),
        args: args.iter().map(|s| s.to_string()).collect(),
        env: [("GIT_TERMINAL_PROMPT".into(), "0".into())].into(),
        policy: EnvPolicy::AllowList(
            [
                "PATH",
                "HOME",
                "USERPROFILE",
                "SystemRoot",
                "APPDATA",
                "LOCALAPPDATA",
                "TEMP",
                "TMP",
                "TMPDIR",
                "XDG_CONFIG_HOME",
                "SSH_AUTH_SOCK",
                "HTTPS_PROXY",
                "HTTP_PROXY",
                "NO_PROXY",
                "https_proxy",
                "http_proxy",
                "no_proxy",
            ]
            .into_iter()
            .map(String::from)
            .collect(),
        ),
        cwd: cwd.into(),
        launch_token: vibe_mux::nonce()?,
        host_target: "local".into(),
        prompt: PromptChannel::None,
        stdio: StdioMode::Pipes,
    })?;
    drop(child.take_stdin());
    let (tx, rx) = mpsc::sync_channel(16);
    for (index, stream) in [child.take_stdout(), child.take_stderr()]
        .into_iter()
        .enumerate()
    {
        let tx = tx.clone();
        let mut stream = stream.ok_or_else(|| anyhow!("missing git output stream"))?;
        std::thread::spawn(move || {
            let mut buffer = [0; 8192];
            loop {
                match stream.read(&mut buffer) {
                    Ok(0) => break,
                    Ok(n) => {
                        if tx.send((index, Ok(buffer[..n].to_vec()))).is_err() {
                            break;
                        }
                    }
                    Err(e) => {
                        let _ = tx.send((index, Err(e)));
                        break;
                    }
                }
            }
        });
    }
    drop(tx);
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut output = [Vec::new(), Vec::new()];
    let result = (|| -> Result<_> {
        loop {
            ensure!(Instant::now() < deadline, "git timed out after 30 seconds");
            match rx.recv_timeout(Duration::from_millis(5)) {
                Ok((index, bytes)) => {
                    output[index].extend(bytes?);
                    ensure!(
                        output[index].len() <= 16 * 1024 * 1024,
                        "git output exceeds limit"
                    );
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    if let Some(exit) = child.try_wait()? {
                        break Ok(exit);
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(mpsc::RecvTimeoutError::Timeout) => (),
            }
        }
    })();
    if result.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    let exit = result?;
    let [stdout, stderr] = output;
    Ok(GitCommandOutput {
        status_code: exit.code,
        success: exit.code == Some(0),
        stdout,
        stderr,
    })
}
pub(super) struct Repo {
    worktree_root: Option<PathBuf>,
    common: PathBuf,
    repo_name: String,
}
impl Repo {
    pub(super) fn discover(cwd: &Path) -> Result<Self> {
        let common = git(cwd, &["rev-parse", "--git-common-dir"])?;
        ensure!(common.success, "not a git repository");
        let common = cwd.join(common.stdout_trimmed()).canonicalize()?;
        let top = git(cwd, &["rev-parse", "--show-toplevel"])?;
        let worktree_root = if top.success {
            Some(PathBuf::from(top.stdout_trimmed()).canonicalize()?)
        } else {
            None
        };
        let bare = git(&common, &["config", "--bool", "core.bare"])?;
        let name = common.file_name().unwrap_or_default().to_string_lossy();
        let root = if name == ".git" || (bare.stdout_trimmed() == "true" && name.starts_with('.')) {
            common.parent().unwrap_or(&common)
        } else {
            &common
        };
        let name = root.file_name().unwrap_or_default().to_string_lossy();
        let repo_name = name
            .strip_suffix(".git")
            .filter(|s| !s.is_empty())
            .unwrap_or(&name)
            .to_owned();
        Ok(Self {
            worktree_root,
            common,
            repo_name,
        })
    }
    fn git(&self, cwd: &Path, args: &[&str]) -> Result<GitCommandOutput> {
        let start = Instant::now();
        let out = git(cwd, args)?;
        use vibe_wt::git::audit::{AuditEntry, CommandAuditLog};
        CommandAuditLog::new(&self.common).record(&AuditEntry::new(
            cwd.to_string_lossy().as_ref(),
            args,
            out.status_code,
            start.elapsed().as_millis(),
            false,
        ))?;
        Ok(out)
    }
    pub(super) fn git_checked(&self, cwd: &Path, args: &[&str]) -> Result<String> {
        let out = self.git(cwd, args)?;
        ensure!(
            out.success,
            "git {} failed: {}",
            args[0],
            String::from_utf8_lossy(&out.stderr)
        );
        Ok(out.stdout_trimmed())
    }
    pub(super) fn list_worktrees(&self) -> Result<Vec<WorktreeInfo>> {
        let text = self.git(&self.common, &["worktree", "list", "--porcelain", "-z"])?;
        ensure!(text.success, "cannot list worktrees");
        Ok(parse_worktree_porcelain_z(&text.stdout)
            .into_iter()
            .filter(|w| !w.is_bare)
            .collect())
    }
    fn petname(&self, all: &[WorktreeInfo]) -> Result<String> {
        let seed = vibe_mux::nonce()?;
        for attempt in 0..100 {
            let name = vibe_wt::generate_petname(&seed, attempt);
            if all.iter().any(|w| w.branch.as_ref() == Some(&name)) {
                continue;
            }
            let out = self.git(
                &self.common,
                &[
                    "show-ref",
                    "--verify",
                    "--quiet",
                    &format!("refs/heads/{name}"),
                ],
            )?;
            match out.status_code {
                Some(1) => return Ok(name),
                Some(0) => (),
                _ => return Err(anyhow!("cannot check branch availability")),
            }
        }
        Err(anyhow!("no vacant branch in 100 attempts"))
    }
}
mod automation;
mod theme;
mod view;
#[derive(Debug, clap::Args)]
pub struct Options {
    #[command(flatten)]
    automation: automation::Automation,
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
    #[arg(long,default_value="default",value_parser=["ask","accept-edits","auto","full-access","default","own"])]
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
        let out = git(root, &args).map_err(std::io::Error::other)?;
        if !out.success && !(args[0] == "check-ignore" && out.status_code == Some(1)) {
            return Err(std::io::Error::other(format!(
                "git {}: {}",
                args[0],
                String::from_utf8_lossy(&out.stderr)
            )));
        }
        String::from_utf8(out.stdout).map_err(std::io::Error::other)
    })
    .unwrap_or_else(|err| {
        eprintln!("{err}");
        err.files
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
    let repo = Repo::discover(cwd)?;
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
        repo.petname(&all)?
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
    // Discovery canonicalizes the entire set before copying any file.
    let linked = all.into_iter().map(|w| w.path).collect::<Vec<_>>();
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
    let mut r = Request {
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
    let reuse = options.automation.apply(root, a, &mut r)?;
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
    let installed = runtime::installed(a)?;
    let save = options.hooks_consent.filter(|_| !options.dry_run);
    let mut decision = options.hooks_consent.or(runtime::hooks(a, save)?);
    if options.dry_run {
        return Ok(
            json!({"command":command,"source":launch.source,"dryRun":true,
            "notices":launch.notices,"consented":decision.unwrap_or(installed)}),
        );
    }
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
    let mut spec = launch.spec;
    let view = view::prepare(a, &cwd, &mut spec.args, decision.unwrap_or(installed))?;
    let prompt = match spec.prompt {
        PromptChannel::Argument { flag, text } => {
            flag.into_iter().chain([text]).collect::<Vec<_>>()
        }
        _ => vec![],
    };
    let mut env = spec.env;
    env.retain(|k, _| {
        matches!(
            k.as_str(),
            "DISABLE_AUTOUPDATER"
                | "OPENCODE_DISABLE_AUTOUPDATE"
                | "AGY_CLI_DISABLE_AUTO_UPDATE"
                | "PI_SKIP_VERSION_CHECK"
        )
    });
    let row = runtime::request(
        "pty.open",
        json!({"provider":a.slug(),"cwd":target,"args":spec.args,"env":env,"prompt":prompt,"consented":decision.unwrap_or(installed),"installed":installed,"client":root.map(|_|"stage")}),
    )?;
    ensure!(row["id"].is_string(), "{}", row["message"]);
    view::register(view, &row);
    automation::remember(reuse, &row);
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

#[cfg(test)]
mod tests {
    use super::*;
    fn repository() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for args in [
            vec!["init", "-q", "-b", "main"],
            vec![
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.test",
                "commit",
                "--allow-empty",
                "-qm",
                "initial",
            ],
        ] {
            let out = git(dir.path(), &args).unwrap();
            assert!(out.success, "{out:?}");
        }
        dir
    }

    #[test]
    fn new_cmd_git_launch_retains_token_and_nul_output() {
        let dir = repository();
        let out = git(
            dir.path(),
            &[
                "-c",
                "alias.identity=!printf '%s\\000' \"$VIBE_AGENT_LAUNCH_TOKEN\"",
                "identity",
            ],
        )
        .unwrap();
        assert!(out.success);
        assert_eq!(out.stdout.len(), 65);
        assert_eq!(out.stdout[64], 0);
        assert!(out.stdout[..64].iter().all(u8::is_ascii_hexdigit));
    }

    #[test]
    fn new_cmd_checkout_uses_seam_for_discovery_and_creation() {
        let dir = repository();
        let request = Request {
            source: Source::NewBranch {
                base: "main".into(),
            },
            branch: Some("resolver-test".into()),
            ..Request::default()
        };
        let path = checkout(dir.path(), &request, Tier1Agent::Claude).unwrap();
        assert!(path.exists());
        let repo = Repo::discover(dir.path()).unwrap();
        assert!(
            repo.list_worktrees()
                .unwrap()
                .iter()
                .any(|w| w.path.canonicalize().ok().as_ref() == Some(&path))
        );
        assert_eq!(
            repo.git_checked(&path, &["branch", "--show-current"])
                .unwrap(),
            "resolver-test"
        );
        repo.git_checked(dir.path(), &["worktree", "remove", path.to_str().unwrap()])
            .unwrap();
    }

    #[test]
    fn new_cmd_copy_reports_pattern_failure_but_keeps_literals() {
        let dir = repository();
        let target = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(".gitignore"), "secret\n").unwrap();
        fs::write(dir.path().join("secret"), "fixture").unwrap();
        fs::write(dir.path().join(".worktreeinclude"), "secret\n*\0bad\n").unwrap();
        copy_ignored(dir.path(), target.path(), &[]).unwrap();
        assert_eq!(
            fs::read_to_string(target.path().join("secret")).unwrap(),
            "fixture"
        );
    }
}
