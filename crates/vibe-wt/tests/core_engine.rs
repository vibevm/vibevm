use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
#[cfg(unix)]
use std::time::Duration;

use vibe_reflink::{CapabilityCache, LinkMode};
use vibe_wt::config::{
    ApprovalsStore, CliConfigOverrides, DEFAULT_TEMPLATE_HIDDEN_BARE, DEFAULT_TEMPLATE_STANDARD,
    HydrateRule, ResolvedConfig, TemplateVars, expand_worktree_path, sanitize_branch_name,
};
use vibe_wt::env::WtEnv;
use vibe_wt::error::WtError;
use vibe_wt::git::audit::{AuditEntry, CommandAuditLog};
use vibe_wt::git::integration::{
    IntegrationReason, check_branch_integration, resolve_effective_target,
};
use vibe_wt::git::{
    DefaultBranchSource, RepoContext, canonicalize_with_parents, parse_worktree_porcelain_z,
    strip_verbatim_prefix, validate_branch_name, worktree_add_args,
};
use vibe_wt::hydrate::{discover_worktreeinclude_entries, hydrate_worktree};
use vibe_wt::shell::{
    ShellKind, SymlinkMapping, preserve_subdir, shell_init, withdraw_missing_cd_target,
    write_cd_directive,
};
use vibe_wt::slots::{DEFAULT_PORT_STRIDE, RegisteredRepo, RepoRegistry, SlotAllocator};

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(dir)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_COMMON_DIR")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_OBJECT_DIRECTORY")
        .args(args)
        .output()
        .expect("spawn git");
    assert!(
        out.status.success(),
        "git {:?} failed in {}: {}",
        args,
        dir.display(),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

fn init_repo(dir: &Path, branch: &str) {
    git(dir, &["init", "-q", "-b", branch]);
    git(dir, &["config", "user.email", "test@example.com"]);
    git(dir, &["config", "user.name", "Test User"]);
}

fn commit_file(dir: &Path, rel: &str, content: &str, msg: &str) {
    let path = dir.join(rel);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent");
    }
    fs::write(&path, content).expect("write file");
    git(dir, &["add", "--", rel]);
    git(dir, &["commit", "-q", "-m", msg]);
}

#[test]
fn hidden_bare_repo_discovery_and_auto_layout() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let container = tmp.path().join("myproject");
    let bare = container.join(".bare");
    fs::create_dir_all(&bare).expect("mkdir .bare");
    git(&bare, &["init", "--bare", "-q", "-b", "main"]);

    // Seed an initial commit with `.vwt.toml` via a temporary worktree
    let seed = tmp.path().join("seed");
    fs::create_dir_all(&seed).expect("mkdir seed");
    init_repo(&seed, "main");
    commit_file(
        &seed,
        ".vwt.toml",
        "port_stride = 250\n\n[[hydrate]]\npath = \"target\"\nmode = \"copy\"\n",
        "seed config",
    );
    git(&seed, &["remote", "add", "origin", &bare.to_string_lossy()]);
    git(&seed, &["push", "-q", "origin", "main"]);

    // Discover directly inside `.bare`
    let bare_ctx = RepoContext::discover(&bare).expect("discover .bare");
    assert!(bare_ctx.is_bare);
    assert!(bare_ctx.is_hidden_bare);
    assert_eq!(bare_ctx.repo_name, "myproject");
    assert_eq!(bare_ctx.repo_root, canonicalize_with_parents(&container));

    // Bare-repo config fallback reads `main:.vwt.toml` via `git show`
    let cfg = ResolvedConfig::load(
        &bare_ctx,
        None,
        &WtEnv::empty(),
        &CliConfigOverrides::default(),
    )
    .expect("load bare config");
    assert_eq!(cfg.worktree_path_template, DEFAULT_TEMPLATE_HIDDEN_BARE);
    assert_eq!(cfg.port_stride, 250);
    assert_eq!(cfg.hydrate.len(), 1);
    assert_eq!(cfg.hydrate[0].path, "target");
    assert_eq!(cfg.hydrate[0].mode, LinkMode::Copy);

    // Linked worktree of `.bare` still detects `is_bare == true` via `core.bare`!
    let wt_path = container.join("feat-one");
    git(
        &bare,
        &[
            "-c",
            "branch.autoSetupMerge=simple",
            "worktree",
            "add",
            "-b",
            "feat-one",
            "--end-of-options",
            &wt_path.to_string_lossy(),
            "main",
        ],
    );
    let wt_ctx = RepoContext::discover(&wt_path).expect("discover linked wt");
    assert!(wt_ctx.is_bare);
    assert!(wt_ctx.is_hidden_bare);
    assert_eq!(wt_ctx.git_common_dir, bare_ctx.git_common_dir);

    let worktrees = wt_ctx.list_worktrees().expect("list worktrees");
    assert_eq!(worktrees.len(), 1);
    assert_eq!(worktrees[0].branch.as_deref(), Some("feat-one"));
    assert!(!worktrees[0].is_bare);
}

#[test]
fn git_plumbing_helpers_audit_and_default_branch_cascade() {
    assert_eq!(
        strip_verbatim_prefix(Path::new(r"\\?\C:\deep\path")),
        Path::new(r"C:\deep\path")
    );
    assert_eq!(
        strip_verbatim_prefix(Path::new(r"\\?\UNC\server\share\dir")),
        Path::new(r"\\server\share\dir")
    );
    assert!(validate_branch_name("-flag").is_err());
    assert!(validate_branch_name("a..b").is_err());
    assert!(validate_branch_name("feat/ok").is_ok());

    let args =
        worktree_add_args(Path::new("/ws/wt"), "feat/x", Some("origin/main"), true).expect("args");
    assert!(
        args.windows(2)
            .any(|w| w == ["-c", "branch.autoSetupMerge=simple"])
    );
    assert!(args.contains(&"--end-of-options".to_owned()));

    let parsed = parse_worktree_porcelain_z(
        b"worktree /bare\0bare\0\0worktree /wt1\0HEAD 1234\0branch refs/heads/dev\0locked busy\0\0",
    );
    assert_eq!(parsed.len(), 2);
    assert!(parsed[0].is_bare);
    assert_eq!(parsed[1].branch.as_deref(), Some("dev"));
    assert!(parsed[1].is_locked);
    assert_eq!(parsed[1].lock_reason.as_deref(), Some("busy"));

    // Default branch cascade: Tier 3 ls-remote caches vwt.default-branch
    let tmp = tempfile::tempdir().expect("tempdir");
    let remote = tmp.path().join("remote.git");
    let local = tmp.path().join("local");
    fs::create_dir_all(&remote).expect("mkdir remote");
    fs::create_dir_all(&local).expect("mkdir local");
    git(&remote, &["init", "--bare", "-q", "-b", "trunk"]);
    init_repo(&local, "trunk");
    commit_file(&local, "a.txt", "hello", "init");
    git(
        &local,
        &["remote", "add", "origin", &remote.to_string_lossy()],
    );
    git(&local, &["push", "-q", "origin", "trunk"]);

    let ctx = RepoContext::discover(&local).expect("discover local");
    let res = ctx.default_branch().expect("default branch ls-remote");
    assert_eq!(res.branch, "trunk");
    assert_eq!(res.source, DefaultBranchSource::LsRemote);

    // Second call hits Tier 1 CachedConfig
    let cached = ctx.default_branch().expect("default branch cached");
    assert_eq!(cached.branch, "trunk");
    assert_eq!(cached.source, DefaultBranchSource::CachedConfig);

    // Audit log exists and rotates cleanly at small byte limit
    assert!(ctx.audit.path().exists());
    let small_log = CommandAuditLog::with_path_and_limit(tmp.path().join("small.jsonl"), 32);
    small_log
        .record(&AuditEntry::new("/a", &["status"], Some(0), 1, false))
        .expect("record 1");
    small_log
        .record(&AuditEntry::new("/a", &["diff"], Some(0), 2, false))
        .expect("record 2");
    assert!(small_log.rotated_path().exists());
}

#[cfg(unix)]
#[test]
fn ls_remote_timeout_never_caches_fallback() {
    use std::os::unix::fs::PermissionsExt;

    let tmp = tempfile::tempdir().expect("tempdir");
    let remote = tmp.path().join("remote.git");
    let local = tmp.path().join("local");
    fs::create_dir_all(&remote).expect("mkdir remote");
    fs::create_dir_all(&local).expect("mkdir local");
    git(&remote, &["init", "--bare", "-q", "-b", "main"]);
    init_repo(&local, "main");
    commit_file(&local, "a.txt", "hi", "init");
    git(
        &local,
        &["remote", "add", "origin", &remote.to_string_lossy()],
    );

    // Configure a slow uploadpack script so ls-remote deterministically times out.
    let slow_script = tmp.path().join("slow-upload-pack.sh");
    fs::write(&slow_script, "#!/bin/sh\nsleep 5\n").expect("write script");
    let mut perms = fs::metadata(&slow_script).expect("meta").permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&slow_script, perms).expect("chmod");
    git(
        &local,
        &[
            "config",
            "remote.origin.uploadpack",
            &slow_script.to_string_lossy(),
        ],
    );

    let ctx = RepoContext::discover(&local).expect("discover");
    let res = ctx
        .default_branch_with_timeout(Duration::from_millis(200))
        .expect("fallback on timeout");
    assert_eq!(res.branch, "main");
    assert_eq!(res.source, DefaultBranchSource::TimeoutFallback);

    // Must NOT persist `vwt.default-branch` after timeout!
    let cached_check = ctx
        .git(&local, &["config", "--get", "vwt.default-branch"])
        .expect("check config");
    assert!(!cached_check.success);
}

#[test]
fn six_tier_branch_integration_ladder_including_squash_patch_id_and_upstream() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let repo_dir = tmp.path().join("repo");
    fs::create_dir_all(&repo_dir).expect("mkdir repo");
    init_repo(&repo_dir, "main");
    commit_file(&repo_dir, "base.txt", "base\n", "base commit");
    let ctx = RepoContext::discover(&repo_dir).expect("discover");

    // Tier 1: SameCommit
    git(&repo_dir, &["branch", "t1-same"]);
    let t1 = check_branch_integration(&ctx, "t1-same", "main").expect("t1");
    assert_eq!(t1.reason, Some(IntegrationReason::SameCommit));

    // Tier 2: Ancestor
    git(&repo_dir, &["branch", "t2-ancestor"]);
    commit_file(&repo_dir, "main1.txt", "m1\n", "main advances");
    let t2 = check_branch_integration(&ctx, "t2-ancestor", "main").expect("t2");
    assert_eq!(t2.reason, Some(IntegrationReason::Ancestor));

    // Tier 3: NoAddedChanges (add then revert on branch)
    git(&repo_dir, &["checkout", "-q", "-b", "t3-noop", "main"]);
    commit_file(&repo_dir, "temp.txt", "tmp\n", "add temp");
    git(&repo_dir, &["rm", "-q", "temp.txt"]);
    git(&repo_dir, &["commit", "-q", "-m", "remove temp"]);
    let t3 = check_branch_integration(&ctx, "t3-noop", "main").expect("t3");
    assert_eq!(t3.reason, Some(IntegrationReason::NoAddedChanges));

    // Tier 4: TreesMatch (diverged commit histories producing identical tree)
    git(&repo_dir, &["checkout", "-q", "main"]);
    git(&repo_dir, &["checkout", "-q", "-b", "t4-trees"]);
    commit_file(&repo_dir, "shared.txt", "exact\n", "branch adds shared");
    git(&repo_dir, &["checkout", "-q", "main"]);
    commit_file(&repo_dir, "shared.txt", "exact\n", "main adds same shared");
    let t4 = check_branch_integration(&ctx, "t4-trees", "main").expect("t4");
    assert_eq!(t4.reason, Some(IntegrationReason::TreesMatch));

    // Tier 5: MergeAddsNothing (branch adds file A; main has same file A + extra file B)
    git(&repo_dir, &["checkout", "-q", "-b", "t5-merge", "main"]);
    commit_file(&repo_dir, "only_a.txt", "alpha\n", "branch adds A");
    git(&repo_dir, &["checkout", "-q", "main"]);
    commit_file(&repo_dir, "only_a.txt", "alpha\n", "main adds A");
    commit_file(&repo_dir, "only_b.txt", "beta\n", "main adds B");
    let objects_before = count_files(&ctx.git_common_dir.join("objects"));
    let t5 = check_branch_integration(&ctx, "t5-merge", "main").expect("t5");
    let objects_after = count_files(&ctx.git_common_dir.join("objects"));
    assert_eq!(t5.reason, Some(IntegrationReason::MergeAddsNothing));
    assert_eq!(
        objects_before, objects_after,
        "Tier 5 merge-tree must NOT write loose objects into real repo"
    );

    // Tier 6: PatchIdMatch (real 2-commit branch squash-merged onto main, then main edits same file
    // so merge-tree conflicts and only Tier 6 patch-id matches!)
    git(&repo_dir, &["checkout", "-q", "-b", "t6-squash", "main"]);
    commit_file(&repo_dir, "feature.txt", "part1\n", "feat commit 1");
    commit_file(&repo_dir, "feature.txt", "part1\npart2\n", "feat commit 2");
    git(&repo_dir, &["checkout", "-q", "main"]);
    git(&repo_dir, &["merge", "--squash", "-q", "t6-squash"]);
    git(&repo_dir, &["commit", "-q", "-m", "squash t6-squash"]);
    // Later edit on main modifies `feature.txt`, causing 3-way merge-tree to conflict -> Tier 5 false!
    commit_file(
        &repo_dir,
        "feature.txt",
        "part1\npart2\npart3\n",
        "follow-up on main",
    );
    let t6 = check_branch_integration(&ctx, "t6-squash", "main").expect("t6");
    assert_eq!(t6.reason, Some(IntegrationReason::PatchIdMatch));

    // Unintegrated branch returns None
    git(&repo_dir, &["checkout", "-q", "-b", "wip-unmerged", "main"]);
    commit_file(&repo_dir, "wip.txt", "unmerged\n", "wip work");
    let wip = check_branch_integration(&ctx, "wip-unmerged", "main").expect("wip");
    assert!(!wip.is_integrated());
    assert_eq!(wip.reason, None);

    // Upstream-aware resolution: push a merged commit to origin/main while local main lags behind
    let remote = tmp.path().join("origin.git");
    fs::create_dir_all(&remote).expect("mkdir origin");
    git(&remote, &["init", "--bare", "-q", "-b", "main"]);
    git(
        &repo_dir,
        &["remote", "add", "origin", &remote.to_string_lossy()],
    );
    git(&repo_dir, &["checkout", "-q", "main"]);
    git(&repo_dir, &["push", "-q", "-u", "origin", "main"]);
    // Advance origin/main with `wip-unmerged` via a second clone so local `main` stays behind
    let peer = tmp.path().join("peer");
    git(
        tmp.path(),
        &[
            "clone",
            "-q",
            &remote.to_string_lossy(),
            &peer.to_string_lossy(),
        ],
    );
    git(&peer, &["config", "user.email", "peer@example.com"]);
    git(&peer, &["config", "user.name", "Peer"]);
    git(
        &repo_dir,
        &[
            "push",
            "-q",
            "origin",
            "wip-unmerged:refs/heads/wip-unmerged",
        ],
    );
    git(&peer, &["fetch", "-q", "origin"]);
    git(&peer, &["merge", "-q", "--ff-only", "origin/wip-unmerged"]);
    git(&peer, &["push", "-q", "origin", "main"]);
    git(&repo_dir, &["fetch", "-q", "origin"]);

    let (eff_ref, _) = resolve_effective_target(&ctx, "main").expect("effective target");
    assert_eq!(eff_ref, "refs/remotes/origin/main");
    let upstream_check = check_branch_integration(&ctx, "wip-unmerged", "main").expect("upstream");
    assert!(upstream_check.is_integrated());
}

fn count_files(dir: &Path) -> usize {
    walkdir::WalkDir::new(dir)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file())
        .count()
}

#[test]
fn config_precedence_templates_and_approvals_wildcard_refusal() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let repo_dir = tmp.path().join("demo");
    fs::create_dir_all(&repo_dir).expect("mkdir repo");
    init_repo(&repo_dir, "main");
    let ctx = RepoContext::discover(&repo_dir).expect("discover");

    let user_cfg = tmp.path().join("user-config.toml");
    fs::write(
        &user_cfg,
        "port_stride = 50\ndefault_link_mode = \"copy\"\nworktree_path_template = \"../u-{branch}\"\n",
    )
    .expect("write user cfg");
    fs::write(
        repo_dir.join(".vwt.toml"),
        "port_stride = 150\nworktree_path_template = \"../p-{branch_sanitized}\"\n[[hydrate]]\npath = \"node_modules\"\nmode = \"symlink\"\n",
    )
    .expect("write project cfg");
    fs::write(repo_dir.join(".vwt.local.toml"), "port_stride = 300\n").expect("write local cfg");

    let mut env = WtEnv::empty();
    env.config_path = Some(user_cfg);

    let cli = CliConfigOverrides {
        default_link_mode: Some(LinkMode::Hardlink),
        ..CliConfigOverrides::default()
    };
    let resolved = ResolvedConfig::load(&ctx, Some(&repo_dir), &env, &cli).expect("load");
    assert_eq!(resolved.default_link_mode, LinkMode::Hardlink); // CLI beats user
    assert_eq!(resolved.port_stride, 300); // .vwt.local.toml beats .vwt.toml
    assert_eq!(
        resolved.worktree_path_template,
        "../p-{branch_sanitized}" // .vwt.toml beats user
    );
    assert_eq!(resolved.hydrate.len(), 1);
    assert_eq!(resolved.hydrate[0].mode, LinkMode::Symlink);

    // Collision-safe branch sanitization & Windows device-name safety
    assert_eq!(sanitize_branch_name("main"), "main");
    assert_ne!(
        sanitize_branch_name("feat/a-b"),
        sanitize_branch_name("feat-a/b")
    );
    for reserved in ["CON", "PRN", "AUX", "NUL", "COM1", "LPT9", "aux.txt"] {
        let s = sanitize_branch_name(reserved);
        assert!(
            s.starts_with("b-"),
            "reserved `{reserved}` sanitized to `{s}`"
        );
    }
    let vars = TemplateVars {
        repo: "demo",
        repo_path: "/ws/demo",
        branch: "main",
        slot: Some(4),
    };
    assert_eq!(
        expand_worktree_path(DEFAULT_TEMPLATE_STANDARD, &vars),
        "../demo.main"
    );
    assert_eq!(expand_worktree_path("../{repo}-{slot}", &vars), "../demo-4");

    // Approvals store MUST refuse wildcard keys on both approve() and save()
    let approvals_path = tmp.path().join("approvals.toml");
    let mut store = ApprovalsStore::default();
    for bad in ["*", "org/*", "*/repo", ""] {
        let err = store.approve(bad, "cargo check").unwrap_err();
        assert!(matches!(err, WtError::ApprovalWildcardRejected { .. }));
    }
    store
        .approve("/ws/demo/.git", "cargo check")
        .expect("exact approve");
    store.save(&approvals_path).expect("save exact");
    let loaded = ApprovalsStore::load(&approvals_path).expect("load approvals");
    assert!(loaded.is_approved("/ws/demo/.git", "cargo check"));
    assert!(!loaded.is_approved("*", "cargo check"));

    let mut tampered = loaded;
    tampered
        .projects
        .insert("org/*".to_owned(), vec!["echo pwn".to_owned()]);
    assert!(matches!(
        tampered.save(&approvals_path),
        Err(WtError::ApprovalWildcardRejected { .. })
    ));
}

#[test]
fn monotonic_slot_allocation_reclaim_env_file_and_repo_registry() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let common = tmp.path().join(".git");
    let wt0 = tmp.path().join("wt-main");
    let wt1 = tmp.path().join("wt-a");
    let wt2 = tmp.path().join("wt-b");
    let wt3 = tmp.path().join("wt-c");
    for d in [&common, &wt0, &wt1, &wt2, &wt3] {
        fs::create_dir_all(d).expect("mkdir");
    }

    let alloc = SlotAllocator::new(&common, "My Demo", DEFAULT_PORT_STRIDE);
    let live = vec![wt0.clone(), wt1.clone(), wt2.clone(), wt3.clone()];
    let r0 = alloc.allocate(&wt0, "main", true, &live).expect("slot 0");
    let r1 = alloc
        .allocate(&wt1, "feat/a", false, &live)
        .expect("slot 1");
    let r2 = alloc
        .allocate(&wt2, "feat/b", false, &live)
        .expect("slot 2");
    assert_eq!(r0.slot, 0);
    assert_eq!(r1.slot, 1);
    assert_eq!(r2.slot, 2);

    // Idempotent reallocation preserves slot
    let r1_again = alloc
        .allocate(&wt1, "feat/a-renamed", false, &live)
        .expect("idempotent");
    assert_eq!(r1_again.slot, 1);

    // Release slot 1 -> next linked worktree reclaims lowest free integer 1!
    assert_eq!(alloc.release(&wt1).expect("release 1"), Some(1));
    let r3 = alloc
        .allocate(&wt3, "feat/c", false, &live)
        .expect("slot 1 reused");
    assert_eq!(r3.slot, 1);

    // `.env.vwt` generation
    let env_vars = alloc.env_vars_for(&r2, "main");
    assert_eq!(env_vars.vwt_slot, 2);
    assert_eq!(env_vars.vwt_port_offset, 200);
    assert_eq!(env_vars.compose_project_name, "my-demo-wt-2");
    let env_file = alloc
        .write_env_file(&wt2, &env_vars)
        .expect("write .env.vwt");
    let content = fs::read_to_string(env_file).expect("read .env.vwt");
    assert!(content.contains("VWT_SLOT=2\n"));
    assert!(content.contains("VWT_PORT_OFFSET=200\n"));
    assert!(content.contains("COMPOSE_PROJECT_NAME=my-demo-wt-2\n"));
    assert!(content.contains("VWT_BASE_BRANCH=main\n"));

    // Vanished directory reclaim
    fs::remove_dir_all(&wt2).expect("remove wt2");
    let reclaimed = alloc
        .reclaim_vanished(&[wt0.clone(), wt3.clone()])
        .expect("reclaim");
    assert_eq!(reclaimed, vec![2]);

    // Multi-repo registry round-trip
    let reg_path = tmp.path().join("repos.toml");
    let mut reg = RepoRegistry::default();
    reg.register(RegisteredRepo {
        name: "demo".into(),
        git_common_dir: common.clone(),
        repo_root: tmp.path().to_path_buf(),
    });
    reg.save(&reg_path).expect("save registry");
    let loaded = RepoRegistry::load(&reg_path).expect("load registry");
    assert_eq!(loaded.repos.len(), 1);
    assert_eq!(loaded.repos[0].name, "demo");
}

#[test]
fn worktreeinclude_three_pass_overlap_and_per_rule_hydration() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let src = tmp.path().join("src");
    let dst = tmp.path().join("dst");
    fs::create_dir_all(&src).expect("mkdir src");
    fs::create_dir_all(&dst).expect("mkdir dst");
    init_repo(&src, "main");

    commit_file(
        &src,
        ".gitignore",
        ".env\nnode_modules/\nvendor/\n.cache/\ntarget/\n.worktrees/\nnested-wt/\n",
        "add gitignore",
    );
    commit_file(
        &src,
        ".worktreeinclude",
        ".env\n.cache/types/\ntarget/\n.worktrees/\n",
        "add worktreeinclude",
    );
    commit_file(&src, "tracked-sub/keep.txt", "keep\n", "add tracked dir");

    // Ignored files & dirs
    fs::write(src.join(".env"), "ROOT=1\n").expect("write .env");
    fs::write(src.join("tracked-sub/.env"), "SUB=1\n").expect("write sub .env");
    // Multi-file ignored dir with `.env` inside:
    fs::create_dir_all(src.join("node_modules/pkg")).expect("mkdir nm");
    fs::write(src.join("node_modules/pkg/.env"), "LEAK=1\n").expect("write nm .env");
    fs::write(
        src.join("node_modules/pkg/index.js"),
        "module.exports = {};\n",
    )
    .expect("write js");
    // Single-file `.env`-only ignored dir (causes `git ls-files --directory` collapse):
    fs::create_dir_all(src.join("vendor/pkg")).expect("mkdir vendor");
    fs::write(src.join("vendor/pkg/.env"), "LEAK2=1\n").expect("write vendor .env");
    fs::create_dir_all(src.join(".cache/types")).expect("mkdir .cache/types");
    fs::write(src.join(".cache/types/api.d.ts"), "export {};\n").expect("write types");
    fs::write(src.join(".cache/other.bin"), "junk").expect("write other");
    fs::create_dir_all(src.join("target")).expect("mkdir target");
    fs::write(src.join("target/bin.out"), "binary").expect("write bin");
    fs::create_dir_all(src.join(".worktrees/sub")).expect("mkdir .worktrees");
    fs::write(src.join(".worktrees/sub/.env"), "WT=1\n").expect("write .worktrees");
    let nested_wt = src.join("nested-wt");
    fs::create_dir_all(&nested_wt).expect("mkdir nested-wt");
    fs::write(nested_wt.join(".env"), "NESTED=1\n").expect("write nested .env");

    let repo = RepoContext::discover(&src).expect("discover");
    let discovered =
        discover_worktreeinclude_entries(&repo, &src, std::slice::from_ref(&nested_wt))
            .expect("discover");

    assert!(discovered.contains(&PathBuf::from(".env")));
    assert!(discovered.contains(&PathBuf::from("tracked-sub/.env")));
    assert!(discovered.contains(&PathBuf::from(".cache/types")));
    assert!(discovered.contains(&PathBuf::from("target")));
    assert!(
        !discovered.iter().any(|p| p.starts_with("node_modules")),
        "bare `.env` must NOT leak out of `node_modules/`: {discovered:?}"
    );
    assert!(
        !discovered.iter().any(|p| p.starts_with("vendor")),
        "bare `.env` must NOT collapse/leak out of `vendor/`: {discovered:?}"
    );
    assert!(
        !discovered
            .iter()
            .any(|p| p == Path::new(".cache/other.bin")),
        "non-targeted `.cache/other.bin` must NOT be hydrated: {discovered:?}"
    );
    assert!(
        !discovered.iter().any(|p| p.starts_with(".worktrees")),
        "built-in `.worktrees` exclude must never be hydrated: {discovered:?}"
    );
    assert!(
        !discovered.iter().any(|p| p.starts_with("nested-wt")),
        "nested worktree must never be hydrated: {discovered:?}"
    );

    // Hydrate with per-rule LinkMode overrides (`target` -> Symlink, `.env` -> Copy)
    let mut cfg = ResolvedConfig::defaults_for(false);
    cfg.hydrate = vec![
        HydrateRule {
            path: "target".into(),
            mode: LinkMode::Symlink,
        },
        HydrateRule {
            path: ".env".into(),
            mode: LinkMode::Copy,
        },
    ];
    let cache = CapabilityCache::new();
    let report = hydrate_worktree(&repo, &src, &dst, &cfg, &[nested_wt], &cache).expect("hydrate");

    assert_eq!(
        fs::read_to_string(dst.join(".env")).expect("dst .env"),
        "ROOT=1\n"
    );
    assert_eq!(
        fs::read_to_string(dst.join("tracked-sub/.env")).expect("dst sub .env"),
        "SUB=1\n"
    );
    assert_eq!(
        fs::read_to_string(dst.join(".cache/types/api.d.ts")).expect("dst types"),
        "export {};\n"
    );
    assert!(
        fs::symlink_metadata(dst.join("target"))
            .expect("target meta")
            .file_type()
            .is_symlink()
    );
    assert!(!dst.join("node_modules/pkg/.env").exists());
    assert!(!dst.join(".cache/other.bin").exists());
    assert!(!dst.join(".worktrees").exists());
    assert!(
        report
            .entries
            .iter()
            .any(|e| e.rel_path == Path::new("target") && e.mode == LinkMode::Symlink)
    );
    assert!(
        report
            .entries
            .iter()
            .any(|e| e.rel_path == Path::new(".env") && e.mode == LinkMode::Copy)
    );
}

#[test]
fn shell_directives_symlink_mapping_subdir_and_all_four_shells() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let cd_file = tmp.path().join("cd.directive");
    let target = tmp.path().join("wt-target");
    fs::create_dir_all(target.join("crates/app")).expect("mkdir");

    write_cd_directive(&cd_file, &target).expect("write directive");
    assert_eq!(
        fs::read_to_string(&cd_file).expect("read"),
        target.to_string_lossy()
    );
    assert!(!withdraw_missing_cd_target(&cd_file).expect("exists stays"));

    let missing = tmp.path().join("gone");
    write_cd_directive(&cd_file, &missing).expect("write missing");
    assert!(withdraw_missing_cd_target(&cd_file).expect("withdrawn"));
    assert_eq!(fs::read_to_string(&cd_file).expect("read empty"), "");

    let mapping =
        SymlinkMapping::from_pair(Path::new("/home/u/ws/repo"), Path::new("/mnt/data/ws/repo"))
            .expect("mapping");
    assert_eq!(
        mapping.to_logical(Path::new("/mnt/data/ws/repo.feat")),
        Path::new("/home/u/ws/repo.feat")
    );

    let src_wt = tmp.path().join("wt-src");
    fs::create_dir_all(src_wt.join("crates/app")).expect("mkdir src sub");
    fs::create_dir_all(src_wt.join("only-in-src")).expect("mkdir only-in-src");
    assert!(
        preserve_subdir(&src_wt.join("crates/app"), &src_wt, &target)
            .ends_with("wt-target/crates/app")
    );
    assert!(preserve_subdir(&src_wt.join("only-in-src"), &src_wt, &target).ends_with("wt-target"));

    for kind in [ShellKind::Bash, ShellKind::Zsh, ShellKind::Fish] {
        let script = shell_init(kind, "vwt").expect("shell_init");
        assert!(
            script.contains("COMPLETE"),
            "{kind} missing COMPLETE short-circuit"
        );
        assert!(
            script.contains("VWT_DIRECTIVE_CD_FILE"),
            "{kind} missing CD file"
        );
        assert!(
            script.contains("VWT_SHELL_CWD"),
            "{kind} missing VWT_SHELL_CWD"
        );
        assert!(
            script.contains("builtin cd --"),
            "{kind} must use builtin cd --"
        );
        assert!(!script.contains("eval"), "{kind} must never use eval");
    }

    let pwsh = shell_init(ShellKind::Pwsh, "vwt").expect("pwsh");
    assert!(pwsh.contains("function vwt {"));
    assert!(!pwsh.contains("[CmdletBinding()]"));
    assert!(pwsh.contains("Set-Location -LiteralPath"));
    assert!(pwsh.contains("-not $?"));
    assert!(pwsh.contains("$global:LASTEXITCODE"));
    assert!(!pwsh.contains("return $exitCode"));
    assert!(!pwsh.contains("Invoke-Expression"));
    assert!(!pwsh.contains("iex"));

    assert!(shell_init(ShellKind::Bash, "vwt;rm").is_err());
}
