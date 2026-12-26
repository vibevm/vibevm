#![deny(unsafe_code)]
use std::{fs, path::Path};
use tempfile::tempdir;
use vibe_reflink::{CopyStats, LinkMode};
use vibe_wt::{
    WtEnv,
    config::ApprovalsStore,
    hydrate::{HydrateEntryReport, HydrateReport},
    ops_switch::HydrationStats,
    recipe::{catalog::*, import::*, task::*, *},
};
#[test]
fn raw_intersection_before_projection() {
    let e = RecipePair::parse(
        Some("hooks={foo=[],bar=1}\n[[other]]\na=2"),
        Some("[hooks]\nfoo=[]\n[other]\na=1"),
    )
    .unwrap_err()
    .to_string();
    assert!(
        e.contains("RECIPE_KEY_COLLISION: hooks, hooks.foo, other, other.a"),
        "{e}"
    );
    assert!(RecipePair::parse(Some("[lifecycle]"), None).is_err());
    assert!(
        RecipePair::parse(
            Some("\"lifecycle.setup\"=1"),
            Some("workspace_version=1\n[lifecycle]\nsetup=[\"x\"]")
        )
        .is_ok()
    );
}
#[test]
fn strict_workspace() {
    for extra in [
        "[sparse_presets]",
        "[hooks]",
        "[lifecycle]\nsetup=[\" \"]",
        "[[default_tabs]]\ntitle=\"a\"\nkind=\"companion\"",
        "allow_all=true",
    ] {
        assert!(RecipePair::parse(None, Some(&format!("workspace_version=1\n{extra}"))).is_err())
    }
}
#[test]
fn exact_migration_and_tamper() {
    let d = tempdir().unwrap();
    let key = d.path().to_str().unwrap();
    let legacy = d.path().join("approvals.toml");
    let file = d.path().join("settings.toml");
    fs::write(&file, "# keep this\n[agents.repo]\nother=42 # unchanged\n").unwrap();
    fs::write(&legacy, format!("[projects]\n{key:?}=[\"abc\"]")).unwrap();
    let s = ApprovalsStore::update(&file, |s| s.approve(key, "x\r\n")).unwrap();
    assert!(s.is_approved(key, "abc"));
    assert!(!s.is_approved(key, "abc "));
    let t = ApprovedScripts::check(&s, key, ["x\n"]).err().unwrap();
    assert_eq!(t.exit, 9);
    assert_eq!(t.script_hash, digest(b"x\n"));
    let raw = fs::read_to_string(&file).unwrap();
    assert!(raw.contains(&digest(b"abc")));
    assert!(!legacy.exists());
    assert!(raw.contains("[agents.repo.hook_trust_approvals]"));
    assert!(raw.contains("# keep this\n[agents.repo]\nother=42 # unchanged"));
    assert!(
        ApprovalsStore::load(&file)
            .unwrap()
            .is_approved(key, "x\r\n")
    );
    let bad = raw.replace(&digest(b"abc"), &digest(b"xyz"));
    fs::write(&file, &bad).unwrap();
    assert!(s.save(&file).is_err());
    assert_eq!(fs::read_to_string(file).unwrap(), bad)
}
#[test]
fn concurrent_grants() {
    let d = tempdir().unwrap();
    let key = d.path().to_str().unwrap();
    let file = &d.path().join("settings.toml");
    std::thread::scope(|s| {
        for i in 0..8 {
            s.spawn(move || {
                ApprovalsStore::update(file, |s| s.approve(key, &i.to_string())).unwrap()
            });
        }
    });
    assert_eq!(ApprovalsStore::load(file).unwrap().projects[key].len(), 8)
}
fn git(root: &Path, args: &[&str]) {
    let out = vibe_wt::git::run_git(root, args, &[], None).unwrap();
    assert!(out.success, "{:?}", out.stderr)
}
#[test]
fn import_is_private_and_plan_is_bound() {
    let d = tempdir().unwrap();
    let root = d.path().join("repo");
    fs::create_dir(&root).unwrap();
    git(&root, &["init"]);
    let source = d.path().join("setup.toml");
    let raw = "setup=\"abc \"\n[commands]\ncheck=\"test -d .\"";
    fs::write(&source, raw).unwrap();
    let w = read_setup(&source).unwrap();
    let mut env = WtEnv::empty();
    env.xdg_config_home = Some(d.path().join("cfg"));
    let p = WritePlan::user_local(&root, &env, w.clone()).unwrap();
    let h = p.plan_hash();
    p.apply(&h).unwrap();
    assert_eq!(effective(&root, &env).unwrap(), Some(w.clone()));
    assert!(!root.join(WORKSPACE).exists());
    assert!(!env.approvals_path().unwrap().exists());
    let p = WritePlan::repository(&root, w.clone()).unwrap();
    let h = p.plan_hash();
    fs::write(root.join(".vwt.toml"), "# drift").unwrap();
    assert!(p.apply(&h).is_err());
    let p = WritePlan::repository(&root, w).unwrap();
    let h = p.plan_hash();
    p.apply(&h).unwrap();
    assert!(root.join(WORKSPACE).is_file());
    assert_eq!(fs::read_to_string(source).unwrap(), raw)
}
#[test]
fn scan_and_guard_folder_instances() {
    let d = tempdir().unwrap();
    let root = d.path();
    for p in ["a/b", "z", "vendor/t", "skip1"] {
        fs::create_dir_all(root.join(p).join(".git")).unwrap()
    }
    fs::write(root.join(".gitignore"), "skip[0-9]/").unwrap();
    let s = scan(root, Limits::default(), |_| true).unwrap();
    assert_eq!(s.nested, [root.join("z"), root.join("a/b")]);
    let mut c = Catalog::default();
    for host in ["local", "ssh"] {
        c.folder(root, host, "1").unwrap();
    }
    assert!(c.folders(root, "local").is_err());
    assert_eq!(color("#ABC"), "#aabbcc")
}
#[test]
fn mixed_fallback() {
    let mut r = HydrateReport::default();
    for mode in [LinkMode::Copy, LinkMode::Auto, LinkMode::Auto] {
        r.entries.push(HydrateEntryReport {
            rel_path: "x".into(),
            mode,
            stats: CopyStats {
                copied_files: 2,
                reflinked_files: 1,
                ..Default::default()
            },
        })
    }
    let p = Path::new(".");
    let s = HydrationStats::from_report(&r, p, p);
    assert_eq!(s.reflinked_files, 2);
    assert_eq!(s.cow_fallback.unwrap().copied_files, 4);
    r.entries.truncate(1);
    assert!(HydrationStats::from_report(&r, p, p).cow_fallback.is_none())
}
#[test]
fn rename_status() {
    let s = parse_status(
        Path::new("."),
        b"# branch.oid (initial)\x002 R. N... 1 1 1 a b R100 new name\x00old\x00? another\x00",
    )
    .unwrap();
    assert!(s.oid.is_none());
    assert_eq!(s.changes.len(), 2);
    assert_eq!(s.changes[0].1.as_deref(), Some(Path::new("old")));
    assert!(parse_status(Path::new("."), b"? truncated").is_err())
}
#[test]
fn aligned_checkouts() {
    let d = tempdir().unwrap();
    let mut members = vec![];
    for n in ["a", "b"] {
        let source = d.path().join(n);
        fs::create_dir(&source).unwrap();
        git(&source, &["init"]);
        members.push(Member {
            source,
            relative: n.into(),
            base: None,
            folder: false,
        })
    }
    let root = d.path().join("task");
    assert!(materialize(&root, "topic", &members).is_err());
    assert!(!root.exists());
    for m in &members {
        git(
            &m.source,
            &[
                "-c",
                "user.name=Tester",
                "-c",
                "user.email=test@example.com",
                "commit",
                "--allow-empty",
                "-m",
                "test",
            ],
        )
    }
    let task = materialize(&root, "topic", &members).unwrap();
    assert_eq!(task.members.len(), 2);
    assert!(
        aggregate(&task.members.into_iter().map(|m| m.path).collect::<Vec<_>>())
            .iter()
            .all(Result::is_ok)
    )
}

#[test]
fn s5_migrates_once_to_explicit_host_and_preserves_scoped_grants() {
    use vibe_wt::ops_inspect::{ApprovalsAction, run_approvals};
    let d = tempdir().unwrap();
    let mut env = WtEnv::empty();
    env.xdg_config_home = Some(d.path().join("xdg"));
    env.vibe_settings = Some(d.path().join("host"));
    let legacy = env.vwt_config_dir().unwrap().join("approvals.toml");
    let settings = d.path().join("host/settings.toml");
    for file in [&legacy, &settings] {
        fs::create_dir_all(file.parent().unwrap()).unwrap();
    }
    let key = d.path().to_str().unwrap();
    fs::write(&legacy, format!("[projects]\n{key:?}=['echo pinned']")).unwrap();
    let list = || run_approvals(d.path(), &env, &ApprovalsAction::List { all: true });
    fs::write(&settings, "[broken").unwrap();
    assert!(list().is_err());
    assert!(legacy.exists());
    fs::write(&settings,"# keep\n[agents.repo.hook_trust_approvals.sample.setup]\nabc=123\n[other]\nkey='untouched' # comment\n").unwrap();
    assert_eq!(list().unwrap().projects[key], ["echo pinned"]);
    assert!(!legacy.exists());
    let raw = fs::read_to_string(&settings).unwrap();
    assert!(raw.contains("key='untouched' # comment"));
    let doc: toml::Table = toml::from_str(&raw).unwrap();
    let grants = &doc["agents"]["repo"]["hook_trust_approvals"];
    assert_eq!(grants["sample"]["setup"]["abc"].as_integer(), Some(123));
    assert!(raw.contains(&digest(b"echo pinned")));
    list().unwrap();
    assert_eq!(fs::read_to_string(&settings).unwrap(), raw);
}
