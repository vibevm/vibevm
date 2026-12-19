#![deny(unsafe_code)]

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");
use super::{
    model::{Model, Row},
    preview,
};
use crate::{
    WtEnv, WtResult,
    cache::{self, Cache, Family, HookIndex, Snapshot},
    config::{CliConfigOverrides, ResolvedConfig},
    git::RepoContext,
    slots::SlotState,
};
use std::{
    collections::{HashMap, HashSet},
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
};

fn inventory(cwd: &Path, env: &WtEnv) -> WtResult<Vec<Row>> {
    let repo = RepoContext::discover(cwd)?;
    let trees = repo.list_worktrees()?;
    // The usual default-branch cascade can contact origin. This view is local-only.
    let base = repo
        .git_checked(cwd, &["symbolic-ref", "refs/remotes/origin/HEAD"])
        .ok()
        .or_else(|| {
            trees
                .first()
                .and_then(|w| w.branch.as_ref())
                .map(|b| format!("refs/heads/{b}"))
        })
        .unwrap_or_default();
    // Bare config fallback may query a remote default branch. Never do that in
    // a picker; show unavailable presentation metadata instead.
    let cfg = if repo.is_bare {
        None
    } else {
        Some(ResolvedConfig::load(
            &repo,
            repo.worktree_root.as_deref(),
            env,
            &CliConfigOverrides::default(),
        )?)
    };
    // The allocator publishes by atomic rename. Read its snapshot without
    // creating state.lock or waiting behind a writer just to draw a row.
    let slots: HashMap<_, _> =
        cache::bounded(&repo.git_common_dir.join("vwt/state.toml"), 4 * 1024 * 1024)
            .and_then(|b| String::from_utf8(b).ok())
            .and_then(|s| toml::from_str::<SlotState>(&s).ok())
            .filter(|s| s.version == 1)
            .into_iter()
            .flat_map(|s| s.allocations)
            .map(|r| (r.path, r.slot))
            .collect();
    let hooks = HookIndex::load(&repo.git_common_dir);
    Ok(trees
        .into_iter()
        .map(|w| {
            let slot: Option<u32> = slots.get(&w.path).copied().or_else(|| {
                (!repo.is_bare && crate::ops_remove::gates::is_main_worktree(&repo, &w.path))
                    .then_some(0)
            });
            let mut r = Row {
                common: repo.git_common_dir.clone(),
                base: base.clone(),
                branch: w.branch.unwrap_or_else(|| "(detached)".into()),
                slot: slot.map_or_else(|| "unknown".into(), |s| s.to_string()),
                port: match (slot, cfg.as_ref()) {
                    (Some(0), None) => "0".into(),
                    (Some(s), Some(c)) => s.saturating_mul(u32::from(c.port_stride)).to_string(),
                    _ => "unknown".into(),
                },
                link: cfg
                    .as_ref()
                    .map_or("unknown", |c| c.default_link_mode.as_str())
                    .into(),
                hook: hooks.badge(&w.path).unwrap_or("unknown").into(),
                path: w.path,
                dirty: "pending".into(),
                integration: "unknown".into(),
                ci: "unknown".into(),
                disk: "unknown".into(),
                ..Default::default()
            };
            r.index();
            r
        })
        .collect())
}
fn enrich(mut r: Row, stop: &AtomicBool) -> Row {
    let now = cache::now();
    let cache = Cache::new(&r.common);
    if let Some((s, age)) = Snapshot::load(&r.common, &r.path, now)
        && s.branch.as_deref() == Some(&r.branch)
        && let Some(ci) = s.ci
    {
        r.ci = format!("{ci} ({age}s ago)");
    }
    let key = [r.path.as_os_str().as_encoded_bytes(), b"walk-v1"];
    if let Some((v, age, _)) = cache.get::<serde_json::Value>(Family::DiskUsage, &key, now)
        && let Some(b) = v["logical_bytes"].as_u64()
    {
        r.disk = format!(
            "{b} logical bytes{} ({age}s ago)",
            if v["partial"].as_bool() == Some(false) {
                ""
            } else {
                " (partial)"
            }
        );
    }
    r.dirty = match preview::git(
        &r.path,
        &[
            "status",
            "--porcelain=v1",
            "-z",
            "--untracked-files=normal",
            "--ignore-submodules=all",
        ],
        stop,
    ) {
        Some((v, _)) if v.is_empty() => "clean",
        Some(_) => "dirty",
        None => "unknown",
    }
    .into();
    if !r.base.is_empty()
        && let Some((v, false)) = preview::git(
            &r.path,
            &["rev-list", "--count", &format!("{}..HEAD", r.base), "--"],
            stop,
        )
        && let Ok(n) = String::from_utf8_lossy(&v).trim().parse::<usize>()
    {
        r.integration = integration(n);
    }
    r.index();
    r
}
pub(super) fn integration(n: usize) -> String {
    match n {
        0 => "ancestor of base".into(),
        1 => "1 commit outside base".into(),
        _ => format!("{n} commits outside base"),
    }
}
enum Job {
    Row(usize, Row),
    Preview(usize, usize, Row, Arc<AtomicBool>),
}
enum Event {
    Inventory(WtResult<Vec<Row>>),
    Row(usize, Box<Row>),
    Preview(usize, usize, String, Arc<AtomicBool>),
}
pub(super) struct Collector {
    send: Vec<mpsc::SyncSender<Job>>,
    rx: mpsc::Receiver<(usize, Event)>,
    idle: Vec<usize>,
    claimed: HashSet<usize>,
    next: usize,
    stop: Arc<AtomicBool>,
    preview_stop: Arc<AtomicBool>,
    last: Option<(usize, usize)>,
    requested: bool,
}
impl Collector {
    pub(super) fn start(cwd: &Path, env: &WtEnv) -> Self {
        let n = thread::available_parallelism().map_or(2, |n| n.get().clamp(2, 8));
        let (tx, rx) = mpsc::sync_channel(n);
        let stop = Arc::new(AtomicBool::new(false));
        let mut send = Vec::new();
        for id in 0..n {
            let (jobs, inbox) = mpsc::sync_channel(1);
            send.push(jobs);
            let tx = tx.clone();
            let stop = stop.clone();
            let boot = (id == 0).then(|| (cwd.to_owned(), env.clone()));
            thread::spawn(move || {
                if let Some((cwd, env)) = boot
                    && tx
                        .send((id, Event::Inventory(inventory(&cwd, &env))))
                        .is_err()
                {
                    return;
                }
                while let Ok(job) = inbox.recv() {
                    if stop.load(Ordering::Relaxed) {
                        break;
                    }
                    let e = match job {
                        Job::Row(i, r) => Event::Row(i, Box::new(enrich(r, &stop))),
                        Job::Preview(i, t, r, c) => {
                            Event::Preview(i, t, preview::selected(&r, t, &c), c)
                        }
                    };
                    if tx.send((id, e)).is_err() {
                        break;
                    }
                }
            });
        }
        Self {
            send,
            rx,
            idle: (1..n).collect(),
            claimed: HashSet::new(),
            next: 0,
            stop,
            preview_stop: Arc::new(AtomicBool::new(false)),
            last: None,
            requested: false,
        }
    }
    pub(super) fn poll(
        &mut self,
        m: &mut Model,
        locks: &dyn Fn(&Path) -> super::LocksPreviewSummary,
    ) -> WtResult<bool> {
        let mut rank = false;
        let mut changed = false;
        while let Ok((id, e)) = self.rx.try_recv() {
            self.idle.push(id);
            changed = true;
            match e {
                Event::Inventory(rows) => {
                    m.rows = rows?;
                    m.message = format!("{} worktrees", m.rows.len());
                    rank = true;
                }
                Event::Row(i, r) => {
                    m.rows[i] = *r;
                    rank |= !m.query.is_empty();
                }
                Event::Preview(i, t, text, generation) => {
                    if Arc::ptr_eq(&generation, &self.preview_stop)
                        && m.current() == Some(i)
                        && m.tab == t
                    {
                        m.preview = text;
                    }
                }
            }
        }
        if rank {
            m.rank();
        }
        let selected = m.current().map(|i| (i, m.tab));
        if self.last != selected {
            self.preview_stop.store(true, Ordering::Relaxed);
            self.preview_stop = Arc::new(AtomicBool::new(false));
            self.last = selected;
            self.requested = false;
            changed = true;
            m.preview = "Loading…".into();
            if let Some((i, 3)) = selected {
                m.preview = preview::lock_text(locks(&m.rows[i].path));
            }
        }
        while let Some(&id) = self.idle.last() {
            let job = if let Some((i, t @ (1 | 2))) = selected
                && !self.requested
            {
                self.requested = true;
                Job::Preview(i, t, m.rows[i].clone(), self.preview_stop.clone())
            } else {
                let visible = m
                    .visible()
                    .iter()
                    .copied()
                    .find(|i| !self.claimed.contains(i));
                let i = if let Some(i) = visible {
                    i
                } else {
                    while self.next < m.rows.len() && self.claimed.contains(&self.next) {
                        self.next += 1;
                    }
                    if self.next >= m.rows.len() {
                        break;
                    }
                    self.next
                };
                self.claimed.insert(i);
                Job::Row(i, m.rows[i].clone())
            };
            self.idle.pop();
            let _ = self.send[id].send(job);
        }
        Ok(changed)
    }
}
impl Drop for Collector {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.preview_stop.store(true, Ordering::Relaxed);
    }
}

#[test]
fn primary_non_bare_worktree_defaults_to_virtual_slot_zero() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let git = |args: &[&str]| {
        assert!(
            std::process::Command::new("git")
                .current_dir(root)
                .args(args)
                .status()
                .unwrap()
                .success()
        )
    };
    git(&["init", "-q", "-b", "main", "primary"]);
    git(&[
        "-C",
        "primary",
        "-c",
        "user.name=Test",
        "-c",
        "user.email=test@example.invalid",
        "commit",
        "-qm",
        "initial",
        "--allow-empty",
    ]);
    git(&[
        "-C",
        "primary",
        "worktree",
        "add",
        "-q",
        "-b",
        "linked",
        "../linked",
    ]);
    git(&["clone", "-q", "--bare", "primary", ".bare"]);
    git(&["-C", ".bare", "worktree", "add", "-q", "../first", "main"]);
    for (repo, path, expected) in [
        ("primary", "primary", "0"),
        ("primary", "linked", "unknown"),
        (".bare", "first", "unknown"),
    ] {
        let rows = inventory(&root.join(repo), &WtEnv::empty()).unwrap();
        let row = rows.iter().find(|r| r.path.ends_with(path)).unwrap();
        assert_eq!(row.slot, expected);
        assert_eq!(row.port, expected);
    }
}
