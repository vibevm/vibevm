#![deny(unsafe_code)]
use super::*;
use crate::{
    family::transfer::git,
    git::{RepoContext, validate_branch_name},
};
use std::{fs, io::Write, path::PathBuf};
#[derive(Debug, Clone)]
pub struct Member {
    pub source: PathBuf,
    pub relative: PathBuf,
    pub base: Option<String>,
    pub folder: bool,
}
#[derive(Debug, Serialize, Deserialize)]
pub struct Checkout {
    pub source: PathBuf,
    pub path: PathBuf,
    pub marker: String,
}
#[derive(Debug, Serialize, Deserialize)]
pub struct TaskFolder {
    pub branch: String,
    pub members: Vec<Checkout>,
    pub extra_roots: Vec<PathBuf>,
}
fn parallel<T: Sync, R: Send>(
    items: &[T],
    f: impl Fn(&T) -> WtResult<R> + Sync,
) -> Vec<WtResult<R>> {
    items
        .chunks(4)
        .flat_map(|group| {
            std::thread::scope(|s| {
                let jobs = group.iter().map(|m| s.spawn(|| f(m))).collect::<Vec<_>>();
                jobs.into_iter()
                    .map(|j| {
                        j.join()
                            .unwrap_or_else(|_| Err(invalid("member operation failed")))
                    })
                    .collect::<Vec<_>>()
            })
        })
        .collect()
}
fn path_str(p: &Path) -> WtResult<&str> {
    p.to_str().ok_or_else(|| invalid("expected UTF-8 path"))
}
fn preflight(m: &Member) -> WtResult<Option<(String, preferences::WorktreeDefaults)>> {
    storage::guard(&m.source)?;
    if !m.source.is_dir()
        || !m.source.is_absolute()
        || !crate::secret_filter::is_safe_relative_path(&m.relative)
    {
        return Err(invalid("unsafe task member"));
    }
    if m.folder {
        return Ok(None);
    }
    let repo = RepoContext::discover(&m.source)?;
    if repo.worktree_root.as_deref() != Some(&m.source) {
        return Err(invalid("expected Git root"));
    }
    let prefs = preferences::Preferences::load(&m.source)?;
    let configured = m.base.as_deref().or_else(|| prefs.base());
    let base = configured.unwrap_or("HEAD");
    let resolve = |b: &str| {
        repo.git_checked(
            &m.source,
            &[
                "rev-parse",
                "--verify",
                "--end-of-options",
                &format!("{b}^{{commit}}"),
            ],
        )
    };
    let oid = match resolve(base) {
        Ok(s) => s,
        Err(_) if configured.is_none() => {
            let any = repo.git_checked(
                &m.source,
                &["rev-list", "-1", "--branches", "--remotes", "--tags"],
            )?;
            if any.is_empty() {
                return Err(invalid("empty repository"));
            }
            resolve(&any)?
        }
        Err(e) => return Err(e),
    };
    crate::config::ResolvedConfig::load_for_planned_destination(
        &repo,
        &oid,
        None,
        &crate::WtEnv::from_process(),
        &Default::default(),
    )?;
    Ok(Some((oid, prefs.defaults()?)))
}
fn stamp(p: &Path) -> WtResult<String> {
    let m = fs::symlink_metadata(p).map_err(|e| WtError::io(p, e))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        Ok(format!(
            "{}:{}:{}:{}:{}:{}",
            m.dev(),
            m.ino(),
            m.len(),
            m.mtime_nsec(),
            m.ctime(),
            m.ctime_nsec()
        ))
    }
    #[cfg(not(unix))]
    {
        Ok(format!("{}:{:?}:{:?}", m.len(), m.created(), m.modified()))
    }
}
fn link(source: &Path, target: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    return std::os::unix::fs::symlink(source, target);
    #[cfg(windows)]
    return std::os::windows::fs::symlink_dir(source, target);
    #[cfg(not(any(unix, windows)))]
    Err(std::io::ErrorKind::Unsupported.into())
}
pub fn materialize_project(
    root: &Path,
    branch: &str,
    env: &crate::WtEnv,
    state: &Path,
) -> WtResult<TaskFolder> {
    let members = crate::repo_settings::project_members(env, state)?;
    materialize(root, branch, &members)
}
pub fn materialize(root: &Path, branch: &str, members: &[Member]) -> WtResult<TaskFolder> {
    validate_branch_name(branch)?;
    storage::guard(root)?;
    if !root.is_absolute() || members.is_empty() || branch.starts_with('-') {
        return Err(invalid("invalid task folder"));
    }
    let plans = parallel(members, preflight);
    let failed = members
        .iter()
        .zip(&plans)
        .filter(|(_, r)| r.is_err())
        .map(|(m, _)| m.source.display().to_string())
        .collect::<Vec<_>>();
    if !failed.is_empty() {
        return Err(invalid(format!(
            "{}: check base, fetch history, make an initial commit or exclude these repositories",
            failed.join(", ")
        )));
    }
    let mut paths = Vec::<PathBuf>::new();
    for m in members {
        let mut p = root.join(&m.relative);
        for n in 1..=9999 {
            if !paths.iter().any(|q| q.starts_with(&p) || p.starts_with(q)) {
                break;
            }
            if n == 9999 {
                return Err(invalid("too many overlapping task paths"));
            }
            p = root.join(format!(
                "{}-{n}",
                m.relative.file_name().unwrap_or_default().to_string_lossy()
            ))
        }
        path_str(&p)?;
        paths.push(p)
    }
    fs::create_dir(root).map_err(|e| WtError::io(root, e))?;
    let mut task = TaskFolder {
        branch: branch.into(),
        members: vec![],
        extra_roots: vec![],
    };
    let mut links = vec![];
    let mut directories = vec![];
    let result = (|| -> WtResult<()> {
        for ((m, plan), p) in members.iter().zip(plans).zip(paths) {
            let mut parent = root.to_owned();
            for part in p.strip_prefix(root).unwrap().parent().unwrap().components() {
                parent.push(part);
                if !parent.exists() {
                    fs::create_dir(&parent).map_err(|e| WtError::io(&parent, e))?;
                    directories.push(parent.clone())
                }
                storage::guard(&parent)?
            }
            if let Some((oid, defaults)) = plan? {
                git(
                    &m.source,
                    None,
                    &[
                        "-c",
                        "core.hooksPath=/dev/null",
                        "worktree",
                        "add",
                        "-b",
                        branch,
                        "--",
                        path_str(&p)?,
                        &oid,
                    ],
                )?;
                task.members.push(Checkout {
                    source: m.source.clone(),
                    path: p.clone(),
                    marker: String::new(),
                });
                task.members.last_mut().unwrap().marker = stamp(&p.join(".git"))?;
                RecipePair::load(&p)?;
                apply_defaults(&m.source, &p, defaults, false)?;
            } else if link(&m.source, &p).is_ok() {
                links.push(p)
            } else {
                task.extra_roots.push(m.source.clone())
            }
        }
        let manifest = root.join(".task-folder.json");
        let mut file = fs::File::create_new(&manifest).map_err(|e| WtError::io(&manifest, e))?;
        let data = serde_json::to_vec(&task).map_err(|_| invalid("task manifest"))?;
        if let Err(e) = file.write_all(&data).and_then(|_| file.sync_all()) {
            drop(file);
            let _ = fs::remove_file(&manifest);
            return Err(WtError::io(&manifest, e));
        }
        Ok(())
    })();
    if let Err(e) = result {
        for p in links.iter().rev() {
            #[cfg(windows)]
            let _ = fs::remove_dir(p);
            #[cfg(not(windows))]
            let _ = fs::remove_file(p);
        }
        for m in task.members.iter().rev() {
            if stamp(&m.path.join(".git")).is_ok_and(|s| s == m.marker)
                && git(
                    &m.source,
                    None,
                    &["worktree", "remove", "--", path_str(&m.path)?],
                )
                .is_ok()
            {
                let _ = git(&m.source, None, &["branch", "-d", "--", branch]);
            }
        }
        for p in directories.iter().rev() {
            let _ = fs::remove_dir(p);
        }
        let _ = fs::remove_dir(root);
        return Err(e);
    }
    Ok(task)
}
#[derive(Debug)]
pub struct Status {
    pub root: PathBuf,
    pub oid: Option<String>,
    pub changes: Vec<(PathBuf, Option<PathBuf>)>,
    pub token: String,
}
pub fn aggregate(roots: &[PathBuf]) -> Vec<WtResult<Status>> {
    parallel(roots, |root| {
        if root
            .to_string_lossy()
            .replace('\\', "/")
            .to_lowercase()
            .starts_with("//wsl")
        {
            return Err(invalid("offline host"));
        }
        let bytes = git(
            root,
            None,
            &["status", "--porcelain=v2", "--branch", "-uall", "-z"],
        )?;
        parse_status(root, &bytes)
    })
}
pub fn parse_status(root: &Path, bytes: &[u8]) -> WtResult<Status> {
    if !bytes.ends_with(&[0]) {
        return Err(invalid("truncated Git status"));
    }
    let mut rows = std::str::from_utf8(bytes)
        .map_err(|_| invalid("non-UTF8 Git status"))?
        .split_terminator('\0');
    let mut changes = vec![];
    let mut oid = None;
    let mut hash = Sha256::new();
    hash.update(root.as_os_str().as_encoded_bytes());
    hash.update([0]);
    hash.update(bytes);
    while let Some(row) = rows.next() {
        if let Some(id) = row.strip_prefix("# branch.oid ")
            && matches!(id.len(), 40 | 64)
            && id.bytes().all(|b| b.is_ascii_hexdigit())
        {
            oid = Some(id.to_owned())
        }
        if row.starts_with("# ") {
            continue;
        }
        let n = match row.get(..2) {
            Some("1 ") => 9,
            Some("2 ") => 10,
            Some("u ") => 11,
            Some("? " | "! ") => 2,
            _ => return Err(invalid("invalid Git status")),
        };
        let path = row
            .splitn(n, ' ')
            .nth(n - 1)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| invalid("missing path"))?;
        let prev = if n == 10 {
            Some(PathBuf::from(
                rows.next()
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| invalid("missing rename source"))?,
            ))
        } else {
            None
        };
        if !crate::secret_filter::is_safe_relative_path(Path::new(path)) {
            return Err(invalid("unsafe status path"));
        }
        let full = root.join(path);
        if let Ok(s) = stamp(&full) {
            hash.update(s.as_bytes())
        }
        if full.join(".git").exists() && storage::guard(&full).is_ok() {
            hash.update(git(&full, None, &["rev-parse", "HEAD"])?)
        }
        changes.push((PathBuf::from(path), prev))
    }
    Ok(Status {
        root: root.into(),
        oid,
        changes,
        token: format!("{:x}", hash.finalize()),
    })
}

mod teardown;
pub use teardown::link_loose;

fn apply_defaults(
    root: &Path,
    dest: &Path,
    defaults: preferences::WorktreeDefaults,
    cow: bool,
) -> WtResult<()> {
    let cache = vibe_reflink::CapabilityCache::new();
    for (paths, shared) in [
        (defaults.shared_directories, true),
        (defaults.untracked_includes, false),
    ] {
        for relative in paths {
            let source = root.join(&relative);
            let target = dest.join(&relative);
            storage::guard(&source)?;
            storage::guard(&target)?;
            if !source.try_exists().map_err(|e| WtError::io(&source, e))? {
                continue;
            }
            if !git(
                root,
                None,
                &["--literal-pathspecs", "ls-files", "--", &relative],
            )?
            .is_empty()
            {
                return Err(invalid("expected untracked worktree path"));
            }
            let parent = target.parent().ok_or_else(|| invalid("missing parent"))?;
            fs::create_dir_all(parent).map_err(|e| WtError::io(parent, e))?;
            if cow {
                use vibe_reflink::{LinkMode, LinkOptions, link_file, link_tree};
                // Never merge into a checkout directory or replace existing files.
                if target.try_exists().map_err(|e| WtError::io(&target, e))? {
                    return Err(invalid("shared target already exists"));
                }
                let options = LinkOptions::with_link_mode(LinkMode::Auto);
                if shared && source.is_dir() {
                    link_tree(&source, &target, options, &cache)?;
                } else if !shared && source.is_file() {
                    link_file(&source, &target, options, &cache)?;
                } else {
                    return Err(invalid("wrong worktree path type"));
                }
            } else if shared && source.is_dir() {
                link(&source, &target).map_err(|e| WtError::io(&target, e))?;
            } else if !shared && source.is_file() {
                let mut input = fs::File::open(&source).map_err(|e| WtError::io(&source, e))?;
                let mut options = fs::OpenOptions::new();
                options.create_new(true).write(true);
                #[cfg(unix)]
                {
                    use std::os::unix::fs::OpenOptionsExt;
                    options.mode(0o600);
                }
                let mut output = options.open(&target).map_err(|e| WtError::io(&target, e))?;
                std::io::copy(&mut input, &mut output).map_err(|e| WtError::io(&target, e))?;
            } else {
                return Err(invalid("wrong worktree path type"));
            }
        }
    }
    Ok(())
}

pub(crate) fn install_shares(
    primary: &Path,
    dest: &Path,
    shares: Vec<crate::repo_settings::Share>,
) -> WtResult<()> {
    let mut plans = [
        preferences::WorktreeDefaults::default(),
        preferences::WorktreeDefaults::default(),
    ];
    for share in shares {
        let defaults = &mut plans[usize::from(share.reflink)];
        let relative = share
            .source
            .strip_prefix(primary)
            .map_err(|_| invalid("invalid share"))?;
        if !crate::secret_filter::is_safe_relative_path(relative) {
            return Err(invalid("unsafe shared path"));
        }
        let paths = if share.source.is_dir() {
            &mut defaults.shared_directories
        } else {
            &mut defaults.untracked_includes
        };
        paths.push(path_str(relative)?.to_owned());
    }
    let [ordinary, cloned] = plans;
    apply_defaults(primary, dest, ordinary, false)?;
    apply_defaults(primary, dest, cloned, true)
}

#[cfg(all(test, unix))]
#[test]
fn recipe_shared_paths_honor_checkout_cow() {
    use crate::{WtEnv, repo_settings::Settings};
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    assert!(
        std::process::Command::new("git")
            .args(["init", "-q"])
            .current_dir(root)
            .status()
            .unwrap()
            .success()
    );
    fs::create_dir(root.join(".vibe")).unwrap();
    fs::create_dir(root.join("cache")).unwrap();
    fs::write(root.join("cache/data"), "source").unwrap();
    fs::write(root.join("note"), "source").unwrap();
    let mut env = WtEnv::empty();
    env.vibe_settings = Some(root.into());
    fs::write(
        root.join("settings.toml"),
        "[agents.repo]\ncow=true\nworktree_shared_paths=[\"cache\",\"note\"]",
    )
    .unwrap();
    for cow in [true, false] {
        let dest = root.join(cow.to_string());
        if !cow {
            fs::write(
                root.join(".vibe/settings.local.toml"),
                "[agents.repo]\ncow=false",
            )
            .unwrap();
        }
        let settings = Settings::for_checkout(&env, root).unwrap();
        let shares = settings
            .shared_paths(root, &dest, settings.cow().unwrap())
            .unwrap();
        install_shares(root, &dest, shares).unwrap();
        assert_eq!(dest.join("cache").is_symlink(), !cow);
        assert_eq!(
            fs::read_to_string(dest.join("cache/data")).unwrap(),
            "source"
        );
        fs::write(dest.join("cache/data"), "changed").unwrap();
        assert_eq!(
            fs::read_to_string(root.join("cache/data")).unwrap() == "source",
            cow
        );
        assert_eq!(fs::read_to_string(dest.join("note")).unwrap(), "source");
        fs::write(dest.join("note"), "changed").unwrap();
        assert_eq!(fs::read_to_string(root.join("note")).unwrap(), "source");
    }
}
