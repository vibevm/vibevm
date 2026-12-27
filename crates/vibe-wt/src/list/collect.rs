#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PREFIX-HYDRATION-AND-VWT");

use super::{disk, render::Screen};
use crate::{
    cache::{self, Cache, Family, HookIndex, Snapshot},
    cli::ListArgs,
    config::{CliConfigOverrides, ResolvedConfig},
    env::WtEnv,
    error::WtResult,
    git::{RepoContext, canonicalize_with_parents, integration::check_branch_integration},
    ops_inspect::{Tri, WorktreeListEntry, resolve_target_repos},
    ops_remove::gates::{dirty_files_porcelain_z, is_main_worktree},
    slots::SlotAllocator,
};
use serde::Serialize;
use std::{
    collections::BTreeMap,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
#[derive(Clone, Serialize)]
pub(super) struct Row {
    #[serde(skip_serializing_if = "Option::is_none")]
    sleep_reclaimed_bytes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sleep_reclaimable_bytes: Option<u64>,
    #[serde(flatten)]
    pub(super) base: WorktreeListEntry,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) disk: Option<disk::Usage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) ci: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    hook: Option<String>,
    #[serde(skip)]
    pub(super) recent: Option<u64>,
}
struct Job {
    repo: Arc<RepoContext>,
    row: Row,
    base_oid: Option<Arc<str>>,
}
fn inventory(cwd: &Path, env: &WtEnv, args: &ListArgs) -> WtResult<Vec<Job>> {
    let cwd = canonicalize_with_parents(cwd);
    let repos =
        crate::git::audit::without_preview_writes(|| resolve_target_repos(&cwd, env, args.all))?;
    let mut jobs = Vec::new();
    for repo in repos {
        let vwt_ready = repo.git_common_dir.join("vwt").is_dir();
        let repo = Arc::new(repo);
        if vwt_ready {
            inventory_repo(repo, &cwd, env, args, &mut jobs)?;
        } else {
            crate::git::audit::without_preview_writes(|| {
                inventory_repo(repo, &cwd, env, args, &mut jobs)
            })?;
        }
    }
    Ok(jobs)
}
fn inventory_repo(
    repo: Arc<RepoContext>,
    cwd: &Path,
    env: &WtEnv,
    args: &ListArgs,
    jobs: &mut Vec<Job>,
) -> WtResult<()> {
    let base = repo.default_branch_with_offline(env.offline)?.branch;
    let cfg = ResolvedConfig::load(
        &repo,
        repo.worktree_root.as_deref(),
        env,
        &CliConfigOverrides::default(),
    )?;
    let slots: BTreeMap<_, _> =
        SlotAllocator::new(&repo.git_common_dir, &repo.repo_name, cfg.port_stride)
            .list_unlocked()
            .unwrap_or_default()
            .into_iter()
            .map(|r| (r.path, r.slot))
            .collect();
    let hooks = HookIndex::load(&repo.git_common_dir);
    let base_oid = repo
        .git_checked(
            &repo.git_common_dir,
            &[
                "rev-parse",
                "--verify",
                "--end-of-options",
                &format!("refs/heads/{base}^{{commit}}"),
            ],
        )
        .ok()
        .map(Arc::from);
    let mut lifecycle = crate::ops_inspect::RepoLifecycleSnapshot::new(env);
    let checkout = repo.worktree_root.as_deref().unwrap_or(&repo.repo_root);
    let settings = crate::repo_settings::Settings::for_checkout(env, checkout)?;
    for wt in repo.list_worktrees()? {
        let tree = &wt.path;
        if !settings.visible_in(
            checkout,
            tree,
            is_main_worktree(&repo, tree) || cwd.starts_with(tree) || slots.contains_key(tree),
        ) {
            continue;
        }
        let (sleep, s) =
            crate::git::audit::without_preview_writes(|| lifecycle.inspect(&repo, &wt, &base))?;
        let mut row = Row {
            sleep_reclaimed_bytes: args
                .disk
                .then(|| sleep.as_ref().map_or(0, |r| r.reclaimed_bytes)),
            sleep_reclaimable_bytes: args.disk.then(|| {
                if sleep.is_some() {
                    0
                } else {
                    crate::ops_sleep::estimate_awake_sleep_reclaimable_bytes_readonly(
                        &repo,
                        tree,
                        &cfg.hydrate_cache_paths,
                    )
                    .unwrap_or_default()
                }
            }),
            base: WorktreeListEntry {
                sleeping: sleep.is_some(),
                lifetime_policy: s.policy,
                lifetime_expired: s.state == "expired",
                repo_name: repo.repo_name.clone(),
                repo_root: repo.repo_root.clone(),
                path: tree.clone(),
                branch: wt.branch,
                head: wt.head,
                base_branch: base.clone(),
                is_primary: is_main_worktree(&repo, tree),
                is_current: cwd.starts_with(tree),
                is_locked: wt.is_locked,
                is_detached: wt.is_detached,
                slot: crate::resolve_effective_port_slot(&repo, &slots, tree)
                    .map_or(Tri::Null, Tri::Known),
                dirty: Tri::Absent,
                ahead: Tri::Absent,
                behind: Tri::Absent,
                integration: Tri::Absent,
                link_mode: cfg.default_link_mode,
            },
            disk: None,
            ci: None,
            hook: hooks.badge(tree).map(str::to_owned),
            recent: None,
        };
        row.recent = std::fs::metadata(tree)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|t| t.as_secs());
        jobs.push(Job {
            repo: repo.clone(),
            base_oid: base_oid.clone(),
            row,
        });
    }
    Ok(())
}
fn probe(job: &Job) -> (WorktreeListEntry, bool) {
    let mut r = job.row.base.clone();
    r.dirty = dirty_files_porcelain_z(&job.repo, &r.path)
        .ok()
        .map_or(Tri::Absent, |v| Tri::Known(!v.is_empty()));
    let mut hit = false;
    if let (Some(branch), Some(base), Some(head)) = (
        r.branch.as_deref().filter(|b| *b != r.base_branch),
        job.base_oid.as_deref(),
        r.head.as_deref(),
    ) {
        let c = Cache::new(&job.repo.git_common_dir);
        let key = [base.as_bytes(), head.as_bytes()];
        let counts = if let Some((counts, _, _)) =
            c.get::<(usize, usize)>(Family::AheadBehind, &key, cache::now())
        {
            hit = true;
            Some(counts)
        } else {
            let counts = job
                .repo
                .git_checked(
                    &job.repo.git_common_dir,
                    &[
                        "rev-list",
                        "--left-right",
                        "--count",
                        &format!("{base}...{head}"),
                    ],
                )
                .ok()
                .and_then(|s| {
                    let mut p = s.split_whitespace();
                    Some((p.next()?.parse().ok()?, p.next()?.parse().ok()?))
                });
            if let Some(counts) = counts {
                if job.repo.git_common_dir.join("vwt").is_dir() {
                    c.put(Family::AheadBehind, &key, cache::now(), &counts);
                }
            }
            counts
        };
        if let Some((b, a)) = counts {
            r.ahead = Tri::Known(a);
            r.behind = Tri::Known(b);
        }
        r.integration = check_branch_integration(&job.repo, branch, &r.base_branch)
            .ok()
            .map_or(Tri::Absent, |v| v.reason.map_or(Tri::Null, Tri::Known));
    }
    (r, hit)
}
/// Trusted, host-bound CI adapter. Only called for opt-in CI, on at most two workers.
/// ```
/// fn installed(_: &dyn vibe_wt::list::CiSource) {}
/// ```
pub trait CiSource: Sync {
    /// Return a vetted public verdict for this exact commit, or unknown.
    /// ```
    /// fn lookup(c:&dyn vibe_wt::list::CiSource, p:&std::path::Path){let _=c.status(p,"HEAD");}
    /// ```
    fn status(&self, common: &Path, head: &str) -> Option<String>;
    /// Stable non-secret instance/project/workflow/visibility identity. Never include a credential.
    /// ```
    /// fn scope(c:&dyn vibe_wt::list::CiSource)->&str{c.partition()}
    /// ```
    fn partition(&self) -> &str;
}
enum Event {
    Start(usize, &'static str, usize),
    Git(usize, WorktreeListEntry, bool),
    Disk(usize, Option<disk::Usage>, bool),
    Ci(usize, Option<String>, bool),
}
pub(super) fn collect(
    cwd: &Path,
    env: &WtEnv,
    args: &ListArgs,
    max_age: u64,
    screen: &mut Screen,
    ci: Option<&dyn CiSource>,
) -> WtResult<(Vec<Row>, bool)> {
    let jobs = inventory(cwd, env, args)?;
    let mut rows: Vec<_> = jobs.iter().map(|j| j.row.clone()).collect();
    let mut order: Vec<_> = (0..jobs.len()).collect();
    order.sort_by_key(|i| !rows[*i].base.is_current);
    let stop = AtomicBool::new(false);
    let (tx, rx) = mpsc::sync_channel(32);
    let next = AtomicUsize::new(0);
    let remote_next = AtomicUsize::new(0);
    let total = jobs.len();
    let mut remaining = vec![1 + usize::from(args.disk) + usize::from(args.ci); total];
    let mut done = 0;
    let mut hits = 0;
    let mut active = BTreeMap::new();
    let workers = std::thread::available_parallelism()
        .map_or(1, |v| v.get())
        .min(8);
    let mut cancelled = false;
    std::thread::scope(|s| {
        for worker in 0..workers {
            let tx = tx.clone();
            let (order, next, stop, jobs) = (&order, &next, &stop, &jobs);
            s.spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    let Some(&i) = order.get(next.fetch_add(1, Ordering::Relaxed)) else {
                        break;
                    };
                    if tx.send(Event::Start(worker, "git status", i)).is_err() {
                        break;
                    }
                    let (r, h) = if jobs[i].repo.git_common_dir.join("vwt").is_dir() {
                        probe(&jobs[i])
                    } else {
                        let Ok(res) =
                            crate::git::audit::without_preview_writes(|| Ok(probe(&jobs[i])))
                        else {
                            continue;
                        };
                        res
                    };
                    if tx.send(Event::Git(i, r, h)).is_err() {
                        break;
                    }
                }
            });
        }
        if args.disk {
            let tx = tx.clone();
            let (jobs, stop, order) = (&jobs, &stop, &order);
            s.spawn(move || {
                for &i in order {
                    if stop.load(Ordering::Relaxed) {
                        break;
                    }
                    let _ = tx.send(Event::Start(workers, "disk usage", i));
                    let j = &jobs[i];
                    let key = [j.row.base.path.as_os_str().as_encoded_bytes(), b"walk-v1"];
                    let c = Cache::new(&j.repo.git_common_dir);
                    let cached = c
                        .get::<disk::Usage>(Family::DiskUsage, &key, cache::now())
                        .filter(|(_, age, _)| *age <= max_age);
                    let hit = cached.as_ref().is_some_and(|(_, _, s)| !*s);
                    let v = if hit {
                        cached.map(|(v, _, _)| v)
                    } else if let Some(v) = disk::walk(&j.row.base.path, stop) {
                        if j.repo.git_common_dir.join("vwt").is_dir() {
                            c.put(Family::DiskUsage, &key, cache::now(), &v);
                        }
                        Some(v)
                    } else {
                        cached.map(|(mut v, _, _)| {
                            v.partial = true;
                            v
                        })
                    };
                    let _ = tx.send(Event::Disk(i, v, hit));
                }
            });
        }
        if args.ci {
            for w in 0..2 {
                let tx = tx.clone();
                let (stop, jobs, order, next) = (&stop, &jobs, &order, &remote_next);
                s.spawn(move || {
                    while !stop.load(Ordering::Relaxed) {
                        let Some(&i) = order.get(next.fetch_add(1, Ordering::Relaxed)) else {
                            break;
                        };
                        let _ = tx.send(Event::Start(workers + 1 + w, "CI", i));
                        let j = &jobs[i];
                        let mut hit = false;
                        let v = ci.and_then(|src| {
                            let head = j.row.base.head.as_deref()?;
                            let key = [src.partition().as_bytes(), head.as_bytes()];
                            let c = Cache::new(&j.repo.git_common_dir);
                            let cached = c
                                .get::<String>(Family::CiStatus, &key, cache::now())
                                .filter(|(_, age, _)| *age <= max_age);
                            if let Some((v, _, false)) = &cached {
                                hit = true;
                                return Some(v.clone());
                            }
                            if let Some(v) = src.status(&j.repo.git_common_dir, head) {
                                if j.repo.git_common_dir.join("vwt").is_dir() {
                                    c.put(Family::CiStatus, &key, cache::now(), &v);
                                }
                                Some(v)
                            } else {
                                cached.map(|(v, age, _)| format!("stale ({age}s): {v}"))
                            }
                        });
                        let _ = tx.send(Event::Ci(i, v, hit));
                    }
                });
            }
        }
        drop(tx);
        loop {
            let e = rx.recv_timeout(Duration::from_millis(100));
            let completed = match e {
                Ok(Event::Start(w, name, i)) => {
                    active.insert(w, (name, i, Instant::now()));
                    None
                }
                Ok(Event::Git(i, r, h)) => {
                    rows[i].base = r;
                    Some((i, h, "git status"))
                }
                Ok(Event::Disk(i, v, h)) => {
                    rows[i].disk = v;
                    Some((i, h, "disk usage"))
                }
                Ok(Event::Ci(i, v, h)) => {
                    rows[i].ci = Some(v.unwrap_or_else(|| "unknown".into()));
                    Some((i, h, "CI"))
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(_) => None,
            };
            if let Some((i, h, name)) = completed {
                active.retain(|_, (n, j, _)| *j != i || *n != name);
                hits += usize::from(h);
                remaining[i] -= 1;
                if remaining[i] == 0 {
                    done += 1;
                }
            }
            if screen.cancelled() {
                stop.store(true, Ordering::Relaxed);
                cancelled = true;
            }
            if screen.due() {
                let labels = order
                    .iter()
                    .take(64)
                    .map(|i| {
                        let r = &rows[*i].base;
                        format!(
                            "{}  {}",
                            r.branch.as_deref().unwrap_or("(detached)"),
                            if remaining[*i] > 0 {
                                "…"
                            } else {
                                match r.dirty.as_known() {
                                    Some(true) => "dirty",
                                    Some(false) => "clean",
                                    None => "unknown",
                                }
                            }
                        )
                    })
                    .collect::<Vec<_>>();
                let stalled = active.values().min_by_key(|(_, _, t)| *t).map_or_else(
                    || "idle".into(),
                    |(n, i, t)| {
                        format!(
                            "{n} {} {:.1}s",
                            rows[*i].base.branch.as_deref().unwrap_or("(detached)"),
                            t.elapsed().as_secs_f32()
                        )
                    },
                );
                screen.redraw(&labels,format!("{done}/{total} rows · {} busy · {stalled} · cache {hits} · {} queued · disk {}",active.len(),total.saturating_sub(next.load(Ordering::Relaxed)),if args.disk{"on"}else{"off"}));
            }
        }
    });
    let mut finished = Vec::new();
    for (i, r) in rows.into_iter().enumerate() {
        if remaining[i] != 0 {
            continue;
        }
        let b = &r.base;
        if jobs[i].repo.git_common_dir.join("vwt").is_dir() {
            Snapshot {
                branch: b.branch.clone(),
                dirty: b.dirty.as_known().copied(),
                ahead: b.ahead.as_known().copied(),
                behind: b.behind.as_known().copied(),
                slot: b.slot.as_known().copied(),
                hook: r.hook.clone(),
                ci: r.ci.clone(),
            }
            .save(&jobs[i].repo.git_common_dir, &b.path, cache::now());
        }
        finished.push(r);
    }
    Ok((finished, cancelled))
}

#[test]
fn inventory_hides_external_until_opted_in() {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path().join("primary");
    std::fs::create_dir(&repo).unwrap();
    let git = |args: &[&str]| {
        assert!(
            std::process::Command::new("git")
                .current_dir(&repo)
                .args(args)
                .status()
                .unwrap()
                .success()
        )
    };
    git(&["init", "-q", "-b", "main"]);
    git(&[
        "-c",
        "user.name=Test",
        "-c",
        "user.email=test@example.org",
        "commit",
        "-qm",
        "base",
        "--allow-empty",
    ]);
    git(&["worktree", "add", "-q", "-b", "external", "../external"]);
    let mut env = WtEnv::empty();
    env.vibe_settings = Some(dir.path().into());
    env.offline = true;
    let args = ListArgs {
        all: false,
        ci: false,
        disk: false,
        only_merged: false,
        only_dirty: false,
        limit: None,
        stale: None,
        sort: None,
    };
    assert_eq!(inventory(&repo, &env, &args).unwrap().len(), 1);
    std::fs::write(
        dir.path().join("settings.toml"),
        "[agents.general.external_worktrees]\nexternal='show'",
    )
    .unwrap();
    assert_eq!(inventory(&repo, &env, &args).unwrap().len(), 2);
}
