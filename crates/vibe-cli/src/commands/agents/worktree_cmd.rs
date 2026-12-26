#![deny(unsafe_code)]
use super::{new_cmd::Repo, surface::*, *};
use serde_json::{Value, json};
use std::{fs, path::Path};
pub const SPECS: &[Spec] = &[
    ("list", "repo", ""),
    ("current", "", ""),
    ("show", "!worktree", "worktree"),
    (
        "create",
        "!name repo branch from parent-worktree ?no-parent setup ?run-hooks approved-hash member retry-request",
        "name",
    ),
    ("rm", "!worktree apply member", "worktree"),
    ("ps", "worktree", ""),
];
pub const PROJECT: &[Spec] = &[
    ("list", "", ""),
    ("register", "!path name", "path"),
    ("add", "!path name", "path"),
    ("setup-existing-folder", "!path name", "path"),
];
pub const WORKSPACE: &[Spec] = &[("cleanup", "?dry-run apply", "")];
pub fn catalog(f: impl FnOnce(&mut Value) -> Result<Value>) -> Result<Value> {
    let dir = state_dir()?;
    fs::create_dir_all(&dir)?;
    let lock = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("catalog.lock"))?;
    lock.lock()?;
    let file = dir.join("catalog.json");
    let mut data = if file.try_exists()? {
        serde_json::from_slice(&fs::read(&file)?)?
    } else {
        json!({})
    };
    ensure!(data.is_object(), "invalid catalog");
    let old = data.clone();
    let result = f(&mut data)?;
    if old != data {
        let mut tmp = tempfile::NamedTempFile::new_in(&dir)?;
        serde_json::to_writer(&mut tmp, &data)?;
        tmp.as_file().sync_all()?;
        tmp.persist(file)?;
    }
    Ok(result)
}
fn projects() -> Result<Vec<Value>> {
    let rows = catalog(|v| Ok(v["projects"].clone()))?;
    Ok(rows
        .as_object()
        .map(|o| o.values().cloned().collect())
        .unwrap_or_default())
}
fn row(path: &Path, name: &str, kind: &str) -> Value {
    use sha2::{Digest, Sha256};
    json!({"id":format!("{:x}",Sha256::digest(path.as_os_str().as_encoded_bytes())),"name":name,"path":path,"kind":kind})
}
fn rows(root: &Path) -> Result<Vec<Value>> {
    let mut all = projects()?;
    if let Ok(repo) = Repo::discover(root) {
        for tree in repo.list_worktrees()? {
            let path = tree.path;
            all.retain(|v| !local(v) || v["path"] != json!(path) || v["kind"] == "folder");
            let mut entry = row(&path, tree.branch.as_deref().unwrap_or("detached"), "git");
            entry["branch"] = json!(tree.branch);
            all.push(entry)
        }
    }
    Ok(all)
}
pub fn remote_absolute(path: &str) -> bool {
    path.starts_with("/")
        || path.starts_with(r"\\")
        || matches!(path.as_bytes(), [drive, 58, 47 | 92, ..] if drive.is_ascii_alphabetic())
}
pub fn local_scope() -> Value {
    json!({"host_omitted":true,"local_only":true})
}
fn local(v: &Value) -> bool {
    v.get("host").is_none_or(|h| h == "local")
}
fn matches_selector(v: &Value, selector: &str) -> bool {
    let fields = ["path", "branch", "name", "id"];
    if let Some((field, value)) = selector.split_once(':')
        && fields.contains(&field)
    {
        return v[field] == value;
    }
    fields.iter().any(|key| v[*key] == selector)
}
fn select(mut list: Vec<Value>, selector: &str, cwd: &Path, explicit: bool) -> Result<Value> {
    if explicit {
        list.retain(local);
    }
    let enclosing = matches!(selector, "current" | "active");
    if enclosing {
        list.retain(|v| {
            v["path"]
                .as_str()
                .is_some_and(|s| Path::new(s).is_absolute() && cwd.starts_with(s))
        });
    } else {
        list.retain(|v| matches_selector(v, selector));
    }
    if let Some(first) = list.first()
        && list.iter().any(|v| {
            v.get("host").and_then(Value::as_str).unwrap_or("local")
                != first.get("host").and_then(Value::as_str).unwrap_or("local")
        })
    {
        anyhow::bail!(
            "ambiguous cross-host workspace; candidate IDs: {:?}",
            list.iter().map(|v| &v["id"]).collect::<Vec<_>>()
        );
    }
    ensure!(list.iter().all(local), "workspace host unavailable");
    if enclosing {
        if list.is_empty() {
            return Ok(row(cwd, "current", "folder"));
        }
        let depth = |v: &Value| Path::new(v["path"].as_str().unwrap()).components().count();
        let deepest = list.iter().map(depth).max().unwrap();
        list.retain(|v| depth(v) == deepest);
    }
    ensure!(list.len() == 1, "missing or ambiguous workspace: {list:?}");
    Ok(list.pop().unwrap())
}
fn selected(selector: &str, explicit: bool) -> Result<Value> {
    let cwd = std::env::current_dir()?.canonicalize()?;
    select(rows(&cwd)?, selector, &cwd, explicit)
}
pub fn resolve(selector: &str) -> Result<PathBuf> {
    Ok(text(&selected(selector, false)?, "path")?.into())
}
#[test]
fn host_scope_and_ambiguity() {
    let cwd = std::env::current_dir().unwrap();
    let rows = vec![
        json!({"id":"here","path":cwd}),
        json!({"id":"there","path":cwd,"host":"ssh"}),
    ];
    let error = select(rows.clone(), "current", &cwd, false)
        .unwrap_err()
        .to_string();
    assert!(error.contains("here") && error.contains("there"));
    assert_eq!(select(rows, "active", &cwd, true).unwrap()["id"], "here");
    assert_eq!(
        local_scope(),
        json!({"host_omitted":true,"local_only":true})
    );
}
fn create(root: &Path, p: &Value) -> Result<Value> {
    let name = text(p, "name")?;
    ensure!(
        name.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
            && !name.starts_with(['-', '.']),
        "invalid workspace name"
    );
    ensure!(
        p["no_parent"] != true || p["parent_worktree"].is_null(),
        "conflicting parent flags"
    );
    ensure!(
        matches!(p["setup"].as_str(), None | Some("run" | "skip"))
            && !(p["run_hooks"] == true && p["setup"] == "skip"),
        "invalid setup"
    );
    let branch = p["branch"].as_str().unwrap_or(name);
    let base = p["from"].as_str().unwrap_or("HEAD");
    ensure!(
        !branch.starts_with('-') && !base.starts_with('-'),
        "invalid ref"
    );
    let request = p["retry_request"]
        .as_str()
        .map(String::from)
        .unwrap_or_else(request_id);
    let mut fingerprint = p.clone();
    fingerprint.as_object_mut().unwrap().remove("retry_request");
    if p.get("retry_request").is_some() {
        return catalog(|v| {
            let old = &v["creates"][&request];
            ensure!(
                old["params"] == fingerprint && old["root"] == json!(root),
                "unknown or conflicting request"
            );
            Ok(old["result"].clone())
        });
    }
    let script = if p["setup"] == "run" || p["run_hooks"] == true {
        Some(doctor_cmd::setup(
            root,
            p["approved_hash"].as_str(),
            &format!("vibe agents worktree create --name {name} --setup run"),
        )?)
    } else {
        None
    };
    let repo = Repo::discover(root)?;
    let target = root.parent().context("missing parent")?.join(name);
    let path = target.to_str().context("invalid path")?;
    let parent = if p["no_parent"] == true {
        None
    } else {
        Some(resolve(p["parent_worktree"].as_str().unwrap_or("current"))?)
    };
    repo.git_checked(root, &["worktree", "add", "-b", branch, path, base])?;
    if let Some(script) = script {
        doctor_cmd::execute(&target, &script)?
    }
    let result = json!({"path":path,"branch":branch,"request":request,"parent":parent,"check":"vibe agents worktree ps --host local --json"});
    catalog(|v| {
        v["creates"][request] = json!({"root":root,"params":fingerprint,"result":result});
        Ok(result)
    })
}
pub fn run(group: &str, cmd: &str, p: Value) -> Result<Value> {
    if matches!(group, "project" | "repo") {
        if cmd == "list" {
            return Ok(json!(projects()?));
        }
        let path = Path::new(text(&p, "path")?).canonicalize()?;
        ensure!(path.is_dir(), "not a directory");
        let name = p["name"]
            .as_str()
            .or_else(|| path.file_name()?.to_str())
            .context("missing project name")?;
        let kind = if Repo::discover(&path).is_ok() {
            "git"
        } else {
            "folder"
        };
        ensure!(group != "repo" || kind == "git", "not a repository");
        let item = row(&path, name, kind);
        return catalog(|data| {
            data["projects"][text(&item, "id")?] = item.clone();
            Ok(item)
        });
    }
    if cmd == "cleanup" {
        use sha2::{Digest, Sha256};
        ensure!(
            p["dry_run"] != true || p["apply"].is_null(),
            "conflicting cleanup flags"
        );
        return catalog(|data| {
            let stale: Vec<_> = data["projects"]
                .as_object()
                .into_iter()
                .flatten()
                .filter_map(|(id, v)| {
                    local(v).then_some(())?;
                    matches!(Path::new(v["path"].as_str()?).try_exists(), Ok(false))
                        .then_some(id.clone())
                })
                .collect();
            let hash = format!("{:x}", Sha256::digest(serde_json::to_vec(&stale)?));
            let apply = p.get("apply").is_some();
            if apply {
                ensure!(p["apply"] == hash, "cleanup plan changed");
                for id in &stale {
                    data["projects"].as_object_mut().unwrap().remove(id);
                }
            }
            Ok(json!({"dry_run":!apply,"plan_hash":hash,"unregister":stale}))
        });
    }
    let explicit = p["host_explicit"] == true;
    if matches!(cmd, "show" | "current") {
        return selected(p["worktree"].as_str().unwrap_or("current"), explicit);
    }
    let member = p["member"].as_str().or(p["repo"].as_str());
    let root = if cmd == "list" && member.is_none() {
        std::env::current_dir()?
    } else {
        PathBuf::from(text(
            &selected(member.unwrap_or("current"), explicit)?,
            "path",
        )?)
    };
    match cmd {
        "create" => create(&root, &p),
        "list" => Ok(json!(
            rows(&root)?.into_iter().filter(local).collect::<Vec<_>>()
        )),
        "ps" => terminal_cmd::list(&p, false),
        "rm" => {
            let id = text(&p, "worktree")?;
            ensure!(
                !matches!(id, "active" | "current"),
                "explicit worktree required"
            );
            let path = PathBuf::from(text(&selected(id, explicit)?, "path")?);
            ensure!(
                !std::env::current_dir()?.starts_with(&path),
                "cannot remove own workspace"
            );
            let repo = Repo::discover(&root)?;
            let snapshot = || -> Result<Value> {
                let head = repo.git_checked(&path, &["rev-parse", "HEAD"])?;
                let gitdir = repo.git_checked(&path, &["rev-parse", "--absolute-git-dir"])?;
                Ok(
                    json!({"action":"worktree rm","root":root,"worktree":path,"head":head,"gitdir":gitdir}),
                )
            };
            let plan = snapshot()?;
            confirm_plan(&p, &plan)?;
            ensure!(plan == snapshot()?, "worktree changed");
            if runtime::root()?.try_exists()? {
                ensure!(
                    runtime::health(None)?["running"] == true,
                    "daemon liveness unverifiable"
                );
                let sessions = rpc("pty.roster", json!({}))?;
                ensure!(
                    !sessions
                        .as_array()
                        .context("invalid roster")?
                        .iter()
                        .any(|r| r["cwd"]
                            .as_str()
                            .is_none_or(|s| Path::new(s).starts_with(&path))),
                    "live sessions in workspace"
                )
            }
            repo.git_checked(
                &root,
                &[
                    "worktree",
                    "remove",
                    "--",
                    path.to_str().context("invalid path")?,
                ],
            )?;
            Ok(json!({"removed":path}))
        }
        _ => anyhow::bail!("unknown workspace action"),
    }
}
