specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-WORKTREES");
use super::{actions::*, *};
use anyhow::{Context, ensure};
use std::{
    path::Path,
    process::Command,
    time::{Duration, Instant},
};
use vibe_wt::{RepoContext, WtEnv};
pub(super) fn git(path: &Path, args: &[&str]) -> Result<String> {
    let o = Command::new("git").current_dir(path).args(args).output()?;
    ensure!(
        o.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    Ok(String::from_utf8(o.stdout)?.trim().into())
}
pub(super) struct Fixture {
    _dir: tempfile::TempDir,
    pub(super) a: PathBuf,
    pub(super) b: PathBuf,
    pub(super) env: WtEnv,
}
impl Fixture {
    pub(super) fn new() -> Result<Self> {
        let dir = tempfile::tempdir()?;
        let a = dir.path().join("a");
        let b = dir.path().join("b");
        std::fs::create_dir(&a)?;
        git(&a, &["init", "-q", "-b", "main"])?;
        git(&a, &["config", "user.name", "Tester"])?;
        git(&a, &["config", "user.email", "tester@example.invalid"])?;
        std::fs::write(a.join("file"), b"initial")?;
        git(&a, &["add", "file"])?;
        git(&a, &["commit", "-qm", "initial"])?;
        git(
            &a,
            &[
                "worktree",
                "add",
                "-qb",
                "topic",
                b.to_str().context("path")?,
            ],
        )?;
        let mut env = WtEnv::empty();
        env.home = Some(dir.path().into());
        env.offline = true;
        Ok(Self {
            _dir: dir,
            a,
            b,
            env,
        })
    }
    pub(super) fn app(&self, selected: &Path) -> Result<WorkspaceApp> {
        let mut a = WorkspaceApp::new(Screen::Worktrees, None, self.a.clone(), None, true);
        select(&mut a, selected)?;
        Ok(a)
    }
    pub(super) fn child(&self, parent: &Path, branch: &str, dirty: bool) -> Result<PathBuf> {
        let a = self.app(parent)?;
        let mut j = a.lifecycle_request(WorktreeCommand::Create)?;
        j.operation = Operation::Create {
            branch: branch.into(),
            child: true,
            no_stash: !dirty,
        };
        j.execute(&self.env)?;
        RepoContext::discover(parent)?
            .list_worktrees()?
            .into_iter()
            .find(|r| r.branch.as_deref() == Some(branch))
            .map(|r| r.path)
            .context("missing child")
    }
}
pub(super) fn select(app: &mut WorkspaceApp, p: &Path) -> Result<()> {
    let c = RepoContext::discover(p)?.git_common_dir.canonicalize()?;
    ensure!(app.refresh_worktrees(Some((c, p.into()))));
    let start = Instant::now();
    loop {
        app.probe_tick();
        if app.worktrees.focus.is_none() {
            break;
        }
        ensure!(start.elapsed() < Duration::from_secs(8), "probe timeout");
        std::thread::sleep(Duration::from_millis(5));
    }
    ensure!(
        app.worktrees.selected.as_ref().is_some_and(|k| k.path == p),
        "highlight mismatch"
    );
    Ok(())
}
fn key(c: K) -> Event {
    Event::Key(KeyEvent::new(c, KeyModifiers::NONE))
}
#[test]
fn wtw3_views_bind_b_refuse_same_branch_path_aba_and_ignore_row_order() -> Result<()> {
    let f = Fixture::new()?;
    let c = f.a.with_file_name("c");
    git(
        &f.a,
        &[
            "worktree",
            "add",
            "-qb",
            "other",
            c.to_str().context("path")?,
        ],
    )?;
    git(&f.b, &["commit", "--allow-empty", "-qm", "unmerged"])?;
    let mut a = f.app(&f.b)?;
    let mut captured = vec![];
    for (view, ch) in [(View::List, 'd'), (View::Bricks, 'в'), (View::Treemap, 'd')] {
        a.worktree_prefs.default_view = view;
        let r = Rect::new(0, 0, 120, 40);
        a.draw_worktrees(r, &mut Buffer::empty(r));
        assert_eq!(a.worktrees.layout.view, view);
        let _ = shell::handle(&key(K::Char(ch)), &mut a)?;
        let job = a.worktrees.dialog.take().context("no dialog")?.job;
        assert_eq!(job.target.canonical_path, f.b);
        let Operation::Remove(mode) = job.operation else {
            anyhow::bail!("not remove")
        };
        let o = executor::remove_options(mode);
        assert!(!o.force && !o.force_delete && !o.yes && !o.reparent && !o.recursive && !o.is_tty);
        captured.push(job);
    }
    let refs = git(&f.a, &["show-ref"])?;
    git(&f.a, &["worktree", "remove", f.b.to_str().context("path")?])?;
    git(
        &f.a,
        &["worktree", "add", f.b.to_str().context("path")?, "topic"],
    )?;
    a.worktrees.model.nodes.reverse();
    assert!(a.lifecycle_request(WorktreeCommand::Remove).is_err());
    for j in captured {
        assert!(j.execute(&f.env).is_err());
    }
    assert_eq!(git(&f.a, &["show-ref"])?, refs);
    for p in [&f.a, &f.b, &c] {
        assert_eq!(std::fs::read(p.join("file"))?, b"initial");
    }
    Ok(())
}
#[test]
fn wtw3_remove_preserves_dirty_locked_primary_and_default() -> Result<()> {
    for scenario in ["dirty", "locked", "primary", "default"] {
        let f = Fixture::new()?;
        let p = if scenario == "primary" { &f.a } else { &f.b };
        match scenario {
            "dirty" => std::fs::write(f.b.join("file"), b"dirty")?,
            "locked" => {
                git(&f.a, &["worktree", "lock", f.b.to_str().context("path")?])?;
            }
            "default" => {
                git(&f.a, &["switch", "-qc", "alternate"])?;
                git(&f.b, &["switch", "-q", "main"])?;
            }
            _ => {}
        }
        let app = f.app(p)?;
        let job = app.lifecycle_request(WorktreeCommand::Remove)?;
        let refs = git(&f.a, &["show-ref"])?;
        let bytes = std::fs::read(p.join("file"))?;
        assert!(job.execute(&f.env).is_err(), "{scenario}");
        assert_eq!(git(&f.a, &["show-ref"])?, refs);
        assert_eq!(std::fs::read(p.join("file"))?, bytes);
        if scenario == "dirty" {
            git(&f.b, &["restore", "file"])?;
        }
        if scenario == "locked" {
            git(&f.a, &["worktree", "unlock", f.b.to_str().context("path")?])?;
        }
    }
    Ok(())
}
#[test]
fn wtw3_modes_guard_recursive_descendant_and_reparent_or_remove() -> Result<()> {
    for mode in [Removal::Reparent, Removal::Recursive] {
        let f = Fixture::new()?;
        let child = f.child(&f.b, "child", false)?;
        let mut app = f.app(&f.b)?;
        let mut j = app.lifecycle_request(WorktreeCommand::Remove)?;
        assert!(j.execute(&f.env).is_err());
        assert!(child.exists() && f.b.exists());
        app.open_lifecycle(WorktreeCommand::Remove);
        let _ = shell::handle(&key(K::Enter), &mut app)?;
        assert!(app.worktrees.dialog.is_none() && !app.jobs_open());
        app.open_lifecycle(WorktreeCommand::Remove);
        let _ = shell::handle(
            &key(K::Char(if mode == Removal::Reparent { 'r' } else { 's' })),
            &mut app,
        )?;
        j = app
            .worktrees
            .dialog
            .take()
            .context("danger modal missing")?
            .job;
        assert!(j.check_cwd(&f.b).is_err());
        assert_eq!(j.check_cwd(&child).is_err(), mode == Removal::Recursive);
        j.execute(&f.env)?;
        assert!(!f.b.exists());
        assert_eq!(child.exists(), mode == Removal::Reparent);
        if child.exists() {
            let a = f.app(&child)?;
            let next = a.lifecycle_request(WorktreeCommand::Remove)?;
            assert_ne!(next.target.expected_parent, j.target.family_id);
        }
    }
    Ok(())
}
#[test]
fn wtw3_recover_hidden_files_embedded_and_active_root_only_after_removal() -> Result<()> {
    let f = Fixture::new()?;
    let mut a = f.app(&f.b)?;
    let j = a.lifecycle_request(WorktreeCommand::Remove)?;
    a.root = f.b.clone();
    a.files.retarget_dual(f.a.clone(), f.b.clone());
    a.embedded_files.retarget_left(f.b.clone());
    a.guard_worktree(&j)?;
    a.recover_worktree(&j)?;
    assert_eq!(a.root, f.b);
    j.execute(&f.env)?;
    a.recover_worktree(&j)?;
    assert_eq!(a.root, f.a);
    assert_eq!(a.files.root(1), f.a);
    assert_eq!(a.embedded_files.root(0), f.a);
    Ok(())
}
#[test]
fn wtw3_dirty_child_preserves_parent_index_and_bytes_parent_default_merge() -> Result<()> {
    let f = Fixture::new()?;
    std::fs::write(f.b.join("file"), b"staged")?;
    git(&f.b, &["add", "file"])?;
    std::fs::write(f.b.join("file"), b"unstaged")?;
    let index = git(&f.b, &["ls-files", "--stage"])?;
    let c = f.child(&f.b, "child", true)?;
    assert_eq!(std::fs::read(c.join("file"))?, b"unstaged");
    assert_eq!(std::fs::read(f.b.join("file"))?, b"unstaged");
    assert_eq!(git(&f.b, &["ls-files", "--stage"])?, index);
    git(
        &f.b,
        &["restore", "--source=HEAD", "--staged", "--worktree", "file"],
    )?;
    git(&c, &["commit", "-qam", "advance"])?;
    let mut a = f.app(&c)?;
    let j = a.lifecycle_request(WorktreeCommand::Merge)?;
    let before = git(&f.b, &["rev-parse", "HEAD"])?;
    assert!(
        matches!(&j.operation,Operation::Merge{target,keep:true,carry_paths} if target=="topic" && carry_paths.is_empty())
    );
    assert_eq!(
        j.target.expected_target_oid.as_deref(),
        Some(before.as_str())
    );
    j.execute(&f.env)?;
    assert_eq!(
        git(&f.b, &["rev-parse", "HEAD"])?,
        git(&c, &["rev-parse", "HEAD"])?
    );
    assert!(git(&f.b, &["status", "--porcelain"])?.is_empty());
    assert_eq!(git(&f.a, &["rev-parse", "HEAD"])?, before);
    select(&mut a, &c)?;
    Ok(())
}
#[test]
fn wtw3_partial_child_host_failure_leaves_one_checkout_and_pending_record() -> Result<()> {
    let f = Fixture::new()?;
    std::fs::write(f.b.join("vibe.toml"), b"[invalid")?;
    git(&f.b, &["add", "vibe.toml"])?;
    git(&f.b, &["commit", "-qm", "invalid manifest"])?;
    let error = f
        .child(&f.b, "partial", false)
        .expect_err("hydration should fail")
        .to_string();
    assert!(error.contains("Partial child"), "{error}");
    let r = RepoContext::discover(&f.a)?;
    assert_eq!(r.list_worktrees()?.len(), 3);
    let d = vibe_wt::family::FamilyStore::new(&r.git_common_dir).read()?;
    assert_eq!(d.pending.len(), 1);
    assert!(
        d.pending
            .values()
            .all(|p| p.phase == vibe_wt::family::PendingPhase::Partial)
    );
    Ok(())
}

#[test]
fn wtw3_interlock_in_both_directions_for_each_files_widget() -> Result<()> {
    for embedded in [false, true] {
        let f = Fixture::new()?;
        let mut app = f.app(&f.b)?;
        let j = app.lifecycle_request(WorktreeCommand::Remove)?;
        app.wtw3_request_mkdir(embedded, f.a.clone());
        assert!(app.guard_worktree(&j).is_err());
        let _ = app.submit(PendingAction::Worktree(Box::new(j)));
        assert!(!app.worktree_job_running());
        assert!(f.b.exists());
        let mut a = f.app(&f.b)?;
        let mut j = a.lifecycle_request(WorktreeCommand::Create)?;
        j.operation = Operation::Create {
            branch: String::new(),
            child: true,
            no_stash: false,
        };
        let _ = a.submit(PendingAction::Worktree(Box::new(j)));
        assert!(a.worktree_job_running());
        a.wtw3_request_mkdir(embedded, f.b.clone());
        let w = if embedded {
            &a.embedded_files
        } else {
            &a.files
        };
        assert!(!w.is_busy() && w.status.contains("refused"));
        assert!(!f.b.join("probe-dir").exists());
        let generation = a.worktrees.generation;
        let start = Instant::now();
        while a.worktree_job_running() {
            a.poll_jobs();
            ensure!(start.elapsed() < Duration::from_secs(8));
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(a.worktrees.generation > generation);
    }
    Ok(())
}

// Only the spawned test process changes cwd. The parallel test harness never chdirs.
#[test]
fn wtw3_real_process_cwd_blocks_victim_and_recursive_descendant() -> Result<()> {
    const NAME: &str = "commands::workspace_tui::worktrees::tests_actions::wtw3_real_process_cwd_blocks_victim_and_recursive_descendant";
    if let Some(path) = std::env::var_os("WTW3_VICTIM_UNDER_TEST") {
        let victim = PathBuf::from(path);
        let mut app = WorkspaceApp::new(Screen::Worktrees, None, victim.clone(), None, true);
        select(&mut app, &victim)?;
        let mut j = app.lifecycle_request(WorktreeCommand::Remove)?;
        let err = if std::env::current_dir()? == victim {
            app.guard_worktree(&j).expect_err("cwd inside target")
        } else {
            app.guard_worktree(&j)?;
            j.operation = Operation::Remove(Removal::Recursive);
            app.guard_worktree(&j).expect_err("cwd inside descendant")
        };
        assert!(err.to_string().contains("relaunch outside"));
        return Ok(());
    }
    let f = Fixture::new()?;
    let child = f.child(&f.b, "descendant", false)?;
    for cwd in [&f.b, &child] {
        let out = Command::new(std::env::current_exe()?)
            .args(["--exact", NAME])
            .env("WTW3_VICTIM_UNDER_TEST", &f.b)
            .current_dir(cwd)
            .output()?;
        ensure!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stdout)
        );
    }
    Ok(())
}
