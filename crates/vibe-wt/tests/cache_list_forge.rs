#![deny(unsafe_code)]
use serde_json::{Value, json};
use std::{
    fs,
    path::Path,
    process::Command,
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};
use vibe_wt::{
    cache::{Cache, Family, HookIndex, Snapshot},
    cli::{ListArgs, ListSort, StatuslineFormat},
    display::DisplayPolicy,
    env::{SecretToken, WtEnv},
    forge::*,
    list::{progressive_list, statusline},
};
const SHA: &str = "0123456789abcdef0123456789abcdef01234567";
fn payload() -> Value {
    json!({"number":7,"head":{"sha":SHA,"ref":"topic/fix","repo":{"clone_url":"https://forge.test/fork/repo.git"}}})
}
struct Http {
    responses: Mutex<std::collections::VecDeque<Reply>>,
    calls: Mutex<Vec<(String, String, bool)>>,
}
impl Http {
    fn new(r: Vec<Reply>) -> Self {
        Self {
            responses: Mutex::new(r.into()),
            calls: Default::default(),
        }
    }
}
impl HttpTransport for Http {
    fn get(&self, u: &url::Url, a: &str, b: Option<&SecretToken>) -> Result<Reply, ForgeError> {
        self.calls
            .lock()
            .unwrap()
            .push((u.to_string(), a.into(), b.is_some()));
        Ok(self
            .responses
            .lock()
            .unwrap()
            .pop_front()
            .expect("unexpected HTTP"))
    }
}
fn reply(v: Value) -> Reply {
    Reply {
        status: 200,
        location: None,
        body: serde_json::to_vec(&v).unwrap(),
    }
}
struct Cli(&'static str, Value);
impl CliTransport for Cli {
    fn run(&self, p: &str, _: &[String]) -> Result<Vec<u8>, ForgeError> {
        assert_eq!(p, self.0);
        Ok(self.1.to_string().into_bytes())
    }
}
#[test]
fn providers_are_host_and_repo_bound() {
    for (kind, repo, suffix, prog, body) in [
        (Forge::GitHub, "a/b", "pull", "gh", payload()),
        (
            Forge::GitLab,
            "a/b/c",
            "-/merge_requests",
            "glab",
            json!({"sha":SHA,"source_branch":"topic"}),
        ),
        (Forge::Gitea, "a/b", "pulls", "tea", payload()),
        (
            Forge::Azure,
            "org/proj/_git/repo",
            "pullrequest",
            "az",
            json!({"repository":{"webUrl":"https://forge.test/org/proj/_git/repo"},"lastMergeSourceCommit":{"commitId":SHA},"sourceRefName":"refs/heads/topic"}),
        ),
        (Forge::GitVerse, "a/b", "pulls", "", payload()),
    ] {
        let web = format!("https://forge.test/{repo}");
        let p = Project::new(kind, &web, "https://api.test").unwrap();
        assert_eq!(p.parse(&format!("{web}/{suffix}/7")), Some(7));
        assert_eq!(p.parse("pr:7"), Some(7));
        assert!(
            p.parse(&format!("https://else.test/{repo}/{suffix}/7"))
                .is_none()
        );
        assert!(p.parse("pr:0").is_none());
        let http = Http::new(vec![reply(body.clone())]);
        let cli = Cli(prog, body);
        assert!(matches!(
            p.resolve(7, true, Some(&cli), Some(&http)),
            Err(ForgeError::Offline)
        ));
        let r = p.resolve(7, false, Some(&cli), Some(&http)).unwrap();
        assert!(r.matches_oid(SHA));
        assert!(!r.matches_oid("deadbeef"));
        let plan = r.fetch_plan("origin").unwrap();
        assert!(plan[0].1.ends_with(":refs/remotes/origin/pr/7"));
        if kind == Forge::GitVerse {
            assert_eq!(plan[1].1, "refs/heads/topic/fix:refs/remotes/origin/pr/7");
            assert_eq!(p.parse("mr:7"), Some(7));
            assert!(p.parse(&format!("{web}/pull/7")).is_none());
            assert_eq!(
                http.calls.lock().unwrap()[0].0,
                "https://api.test/repos/a/b/pulls/7"
            );
        } else {
            assert!(http.calls.lock().unwrap().is_empty());
        }
    }
}
#[test]
fn gitverse_actions_and_status_codes() {
    let p = Project::new(
        Forge::GitVerse,
        "https://forge.test/a/b",
        "https://api.test/prefix",
    )
    .unwrap();
    let h = Http::new(vec![
        reply(json!([{"number":4}])),
        reply(
            json!({"workflow_runs":[{"head_sha":"other","conclusion":"success"},{"head_sha":SHA,"conclusion":"failure"}]}),
        ),
    ]);
    assert_eq!(p.open_reviews(false, &h), Ok(vec![4]));
    assert_eq!(
        p.workflow_status(false, &h, "build", SHA),
        Ok(Some("failure"))
    );
    let calls = h.calls.lock().unwrap();
    assert_eq!(calls[0].0, "https://api.test/prefix/repos/a/b/pulls");
    assert!(calls[0].1.ends_with("version=1"));
    assert_eq!(
        calls[1].0,
        "https://api.test/prefix/repos/a/b/actions/workflows/build/runs"
    );
    assert!(calls[1].1.ends_with("version=latest"));
    for (s, e) in [
        (401, ForgeError::Unauthorized),
        (403, ForgeError::Forbidden),
        (429, ForgeError::RateLimited),
    ] {
        let h = Http::new(vec![Reply {
            status: s,
            location: None,
            body: b"sensitive-server-error".to_vec(),
        }]);
        assert_eq!(p.resolve(7, false, None, Some(&h)).unwrap_err(), e);
    }
}
#[test]
fn redirect_canary() {
    if std::env::var_os("VWT_TEST_CANARY_CHILD").is_none() {
        let o = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "redirect_canary", "--nocapture"])
            .env("VWT_TEST_CANARY_CHILD", "1")
            .env("GITVERSE_TOKEN", "CANARY_PRIVATE_19")
            .output()
            .unwrap();
        assert!(o.status.success());
        assert!(!String::from_utf8_lossy(&o.stdout).contains("CANARY_PRIVATE_19"));
        assert!(!String::from_utf8_lossy(&o.stderr).contains("CANARY_PRIVATE_19"));
        return;
    }
    let p = Project::new(
        Forge::GitVerse,
        "https://forge.test/a/b",
        "https://api.test",
    )
    .unwrap();
    let h = Http::new(vec![
        Reply {
            status: 302,
            location: Some("https://other.test/moved".into()),
            body: vec![],
        },
        reply(payload()),
    ]);
    let r = p.resolve(7, false, None, Some(&h)).unwrap();
    let calls = h.calls.lock().unwrap();
    assert!(calls[0].2 && !calls[1].2);
    assert!(
        !serde_json::to_string(&r)
            .unwrap()
            .contains("CANARY_PRIVATE_19")
    );
    assert!(!format!("{calls:?}").contains("CANARY_PRIVATE_19"));
    let mut v = payload();
    v["head"]["ref"] = "CANARY_PRIVATE_19".into();
    let h = Http::new(vec![reply(v)]);
    assert_eq!(
        p.resolve(7, false, None, Some(&h)).unwrap_err(),
        ForgeError::Invalid
    );
    assert!(
        Project::new(
            Forge::GitVerse,
            "https://a:b@forge.test/a/b",
            "https://api.test"
        )
        .is_err()
    );
}
#[test]
fn hook_index_wire_fixture() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("vwt/hooks");
    fs::create_dir_all(&p).unwrap();
    for (version, state, expected) in [
        (1, "running", Some("running")),
        (1, "unknown!", None),
        (3, "running", None),
    ] {
        fs::write(
            p.join("index.json"),
            json!({"version":version,"worktrees":{"wt":{"state":state}}}).to_string(),
        )
        .unwrap();
        assert_eq!(HookIndex::load(d.path()).badge(Path::new("wt")), expected);
    }
}
#[test]
fn churn_caps_and_collision_misses() {
    let d = tempfile::tempdir().unwrap();
    let c = Cache::new(d.path());
    for i in 0..2500 {
        let key = format!("worktree-{i}");
        let s = Snapshot {
            branch: Some(key.clone()),
            ..Default::default()
        };
        assert!(s.save(d.path(), Path::new(&key), 123));
        assert!(c.put(Family::DiskUsage, &[key.as_bytes()], 123, &i));
    }
    let root = d.path().join("vwt/cache/v1");
    assert!(fs::read_dir(root.join("statusline")).unwrap().count() <= 256);
    let count = walkdir::WalkDir::new(&root)
        .into_iter()
        .map(Result::unwrap)
        .filter(|e| e.file_type().is_file())
        .count();
    assert!(count <= 2048 + 256);
    let mut hits = 0;
    for i in 0..2500 {
        let k = format!("worktree-{i}");
        if let Some((s, 1)) = Snapshot::load(d.path(), Path::new(&k), 124) {
            assert_eq!(s.branch.as_deref(), Some(k.as_str()));
            hits += 1;
        }
    }
    assert!((1..=256).contains(&hits));
    assert!(c.put(
        Family::CiStatus,
        &[b"private-scope", SHA.as_bytes()],
        100,
        &true
    ));
    assert_eq!(
        c.get::<bool>(Family::CiStatus, &[b"private-scope", SHA.as_bytes()], 200),
        Some((true, 100, true))
    );
    assert!(
        c.get::<bool>(Family::CiStatus, &[b"private-scope", SHA.as_bytes()], 701)
            .is_none()
    );
}
#[test]
fn statusline_never_invokes_git() {
    if let Some(tree) = std::env::var_os("VWT_STATUSLINE_FIXTURE") {
        let tree = Path::new(&tree);
        assert_eq!(statusline(tree, StatuslineFormat::Plain), "unknown");
        let s = Snapshot {
            branch: Some("tag#\x1b[2J\n".into()),
            dirty: Some(true),
            ..Default::default()
        };
        assert!(
            s.save(
                &vibe_wt::git::canonicalize_with_parents(&tree.join(".git")),
                &vibe_wt::git::canonicalize_with_parents(tree),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_secs()
            )
        );
        let line = statusline(tree, StatuslineFormat::Tmux);
        assert!(line.contains("tag##"));
        assert!(!line.chars().any(char::is_control));
        return;
    }
    let d = tempfile::tempdir().unwrap();
    fs::create_dir(d.path().join(".git")).unwrap();
    let bin = d.path().join("bin");
    fs::create_dir(&bin).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let git = bin.join("git");
        fs::write(
            &git,
            "#!/bin/sh\nprintf invoked >> \"$VWT_STATUSLINE_FIXTURE/spawned\"\nexit 1\n",
        )
        .unwrap();
        fs::set_permissions(git, fs::Permissions::from_mode(0o755)).unwrap();
    }
    let o = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "statusline_never_invokes_git"])
        .env("PATH", bin)
        .env("VWT_STATUSLINE_FIXTURE", d.path())
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stdout));
    assert!(!d.path().join("spawned").exists());
}
#[test]
fn large_inventory_filters_before_limit() {
    let d = tempfile::tempdir().unwrap();
    let settings = d.path().join("settings");
    fs::create_dir(&settings).unwrap();
    fs::write(
        settings.join("settings.toml"),
        "[agents.general.external_worktrees]\nexternal = \"show\"\n",
    )
    .unwrap();
    let mut env = WtEnv::empty();
    env.vibe_settings = Some(settings);
    let root = d.path().join("main");
    fs::create_dir(&root).unwrap();
    let git = |args: &[&str]| {
        assert!(
            Command::new("git")
                .current_dir(&root)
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
        "user.email=test@invalid",
        "commit",
        "-q",
        "--allow-empty",
        "-m",
        "test",
    ]);
    let head = fs::read_to_string(root.join(".git/refs/heads/main")).unwrap();
    let admin = root.join(".git/worktrees");
    for i in 0..1500 {
        let slot = admin.join(i.to_string());
        fs::create_dir_all(&slot).unwrap();
        fs::write(slot.join("HEAD"), &head).unwrap();
        fs::write(slot.join("commondir"), "../..\n").unwrap();
        fs::write(
            slot.join("gitdir"),
            d.path().join(format!("missing-{i}/.git")).to_str().unwrap(),
        )
        .unwrap();
    }
    fs::write(root.join("dirty"), "x").unwrap();
    let mut args = ListArgs {
        limit: None,
        sort: Some(ListSort::Dirty),
        stale: Some("24h".into()),
        only_dirty: false,
        only_merged: false,
        disk: false,
        ci: false,
        all: false,
    };
    let expected = vibe_wt::RepoContext::discover(&root)
        .unwrap()
        .list_worktrees()
        .unwrap()
        .len();
    assert!(
        expected >= 1450,
        "expected ~1501 worktrees from git, got {expected}"
    );
    let report = progressive_list(&root, &env, &args, DisplayPolicy::Json, None).unwrap();
    let rows = report["worktrees"].as_array().unwrap();
    assert_eq!(rows.len(), expected);
    assert_eq!(rows[0]["dirty"], true);
    assert!(rows[1].get("dirty").is_none());
    args.limit = Some(1);
    args.only_dirty = true;
    let report = progressive_list(&root, &env, &args, DisplayPolicy::Json, None).unwrap();
    assert_eq!(report["unknown_filter_rows"], expected - 1);
    assert_eq!(report["worktrees"].as_array().unwrap().len(), 1);
}
