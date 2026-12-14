#![deny(unsafe_code)]
use std::{fs, process::Command};
#[cfg(unix)]
mod unix {
    use super::*;
    use serde_json::{Value, json};
    use std::{
        io::{BufRead, BufReader, Write},
        os::unix::fs::{MetadataExt, PermissionsExt, symlink},
        path::Path,
        process::Stdio,
    };
    use vibe_wt::{RepoContext, ResolvedConfig, WtEnv, WtError, lease::*, ops_inspect::*};
    fn put(path: impl AsRef<Path>, bytes: impl AsRef<[u8]>) {
        let p = path.as_ref();
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, bytes).unwrap()
    }
    fn git(root: &Path, args: &[&str]) {
        let out = Command::new("git")
            .current_dir(root)
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{args:?} {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    fn init(root: &Path) {
        fs::create_dir_all(root).unwrap();
        git(root, &["init", "-qb", "main"]);
        git(
            root,
            &[
                "-c",
                "user.email=test@example.org",
                "-c",
                "user.name=test",
                "commit",
                "-qm",
                "base",
                "--allow-empty",
            ],
        );
    }
    fn link(root: &Path, wt: &Path) {
        git(root, &["worktree", "add", "-q", wt.to_str().unwrap()]);
    }
    fn config(wt: &Path, target: &Path) {
        put(
            wt.join(".cargo/config.toml"),
            format!(
                "[build]\ntarget-dir = {:?}\nrustc-wrapper='sCCache'\n",
                target
            ),
        )
    }
    fn sentinels(d: &Path) {
        for name in ["rustc", "cargo", "sccache", "mbx"] {
            let p = d.join(name);
            put(&p, "#!/bin/sh\n: > \"$HOME/sentinel_invoked\"\nexit 99\n");
            fs::set_permissions(p, fs::Permissions::from_mode(0o755)).unwrap();
        }
    }
    fn invoke(d: &Path, root: &Path, args: &[&str], vars: &[(&str, &Path)]) -> String {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_vwt"));
        for name in [
            "CARGO_TARGET_DIR",
            "CARGO_BUILD_TARGET_DIR",
            "MBX_ROOT",
            "MBX_TARGET_DIR",
            "RUSTUP_TOOLCHAIN",
            "VWT_CONFIG_PATH",
        ] {
            cmd.env_remove(name);
        }
        let out = cmd
            .current_dir(root)
            .env("HOME", d)
            .env("TMPDIR", d)
            .env("RUSTUP_HOME", d.join("rustup"))
            .env("VIBE_SETTINGS", d.join("settings"))
            .env("XDG_CONFIG_HOME", d)
            .env("PATH", format!("{}:/usr/bin:/bin", d.display()))
            .envs(vars.iter().copied())
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    }
    fn report(d: &Path, root: &Path, args: &[&str]) -> Value {
        serde_json::from_str(&invoke(d, root, args, &[])).unwrap()
    }
    const INFO: &str = r#"{"outputs":{"4614504638168534921":{"stdout":"rustc 1.98.0 (aaaa11111 2026-01-01)\nbinary: rustc\n"}}}"#;
    #[test]
    fn build_owner_precedence_passive_rustc_drift_and_sentinel_binaries_never_invoked() {
        let tmp = tempfile::tempdir().unwrap();
        let d = tmp.path();
        sentinels(d);
        let root = d.join("repo");
        init(&root);
        let ext = d.join("shared");
        let target = root.join("target");
        fs::create_dir(&target).unwrap();
        put(ext.join(".rustc_info.json"), INFO);
        config(&root, &ext);
        let mut env = WtEnv::empty();
        env.rustup_home = Some(d.join("rustup"));
        let owner = detect_build_owner_readonly(&root, &env);
        assert_eq!(owner.kind, BuildOwnerKind::CargoTargetDir);
        assert_eq!(owner.wrapper.as_deref(), Some("sccache"));
        env.cargo_target_dir = Some(d.join("mbx"));
        assert_eq!(
            detect_build_owner_readonly(&root, &env).kind,
            BuildOwnerKind::Mbx
        );
        fs::remove_file(root.join(".cargo/config.toml")).unwrap();
        env.cargo_target_dir = Some(ext.clone());
        assert_eq!(
            detect_build_owner_readonly(&root, &env).kind,
            BuildOwnerKind::CargoTargetDir
        );
        env.cargo_target_dir = None;
        fs::remove_dir(&target).unwrap();
        symlink(&ext, &target).unwrap();
        assert_eq!(
            detect_build_owner_readonly(&root, &env).kind,
            BuildOwnerKind::ExternalSymlink
        );
        let child = d.join("rustup/toolchains/stable-test");
        let manifest = child.join("lib/rustlib/multirust-channel-manifest.toml");
        let version = child.join("share/doc/rust/VERSION");
        put(root.join("rust-toolchain"), "stable");
        let drift = || detect_rustc_drift_readonly(&root, &ext, &env);
        let expected = "built with rustc 1.98.0, active toolchain is rustc 1.100.1; run `vwt sleep` to clear stale build cache";
        put(
            &manifest,
            "[pkg.rustc]\nversion = \"1.98.0 (bbbb22222 2026-02-02)\"\n",
        );
        assert_eq!(drift(), None);
        put(
            &manifest,
            "[pkg.rustc]\nversion = \"1.100.1 (cccc33333 2026-06-01)\"\n",
        );
        assert_eq!(drift().as_deref(), Some(expected));
        fs::remove_file(&manifest).unwrap();
        put(&version, "1.98.0\n");
        assert_eq!(drift(), None);
        put(&version, "1.100.1\n");
        assert_eq!(drift().as_deref(), Some(expected));
        assert_eq!(
            report(d, &root, &["--json", "df"])["entries"][0]["rustc_drift"],
            expected
        );
        report(d, &root, &["--json", "doctor"]);
        fs::rename(child.join("lib"), child.join("old")).unwrap();
        fs::create_dir(d.join("outside")).unwrap();
        symlink(d.join("outside"), child.join("lib")).unwrap();
        assert_eq!(drift(), None);
        fs::remove_file(child.join("lib")).unwrap();
        put(root.join("rust-toolchain"), "../../etc");
        assert_eq!(drift(), None);
        assert!(!d.join("sentinel_invoked").exists());
    }
    fn snapshot(roots: &[&Path]) -> Vec<String> {
        use sha2::{Digest, Sha256};
        let mut rows = Vec::new();
        for root in roots {
            for e in walkdir::WalkDir::new(root) {
                let e = e.unwrap();
                let p = e.path();
                let m = fs::symlink_metadata(p).unwrap();
                let hash = if m.is_file() {
                    format!("{:x}", Sha256::digest(fs::read(p).unwrap()))
                } else if m.is_symlink() {
                    format!("{:?}", fs::read_link(p).unwrap())
                } else {
                    String::new()
                };
                rows.push(format!(
                    "{:?}",
                    (
                        p,
                        m.file_type(),
                        m.len(),
                        hash,
                        m.ino(),
                        m.mtime(),
                        m.mtime_nsec(),
                        m.ctime(),
                        m.ctime_nsec()
                    )
                ));
            }
        }
        rows.sort();
        rows
    }
    #[cfg(target_os = "linux")]
    fn monitor(roots: &[&Path]) -> std::process::Child {
        let mut child = Command::new("python3")
            .args([
                "-I",
                "-c",
                r#"
import ctypes, os, sys
lib=ctypes.CDLL('libc.so.6')
fd=lib.inotify_init1(os.O_NONBLOCK)
assert fd>=0
for root in sys.argv[1:]:
 for path,_,_ in os.walk(root):
  assert lib.inotify_add_watch(fd,os.fsencode(path),0x2|0x8|0x40|0x80|0x100|0x200|0x400|0x4000)>=0
print('READY',flush=True)
assert sys.stdin.readline()=='done\n'
events=[]
while True:
 try: events.append(os.read(fd,65536))
 except BlockingIOError: break
assert not events, events
"#,
            ])
            .args(roots)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut ready = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut ready)
            .unwrap();
        assert_eq!(ready, "READY\n");
        child
    }
    fn verify_readonly(d: &Path, a: &Path, wt: &Path) {
        let roots = [a, wt];
        let before = snapshot(&roots);
        #[cfg(target_os = "linux")]
        let mut child = monitor(&roots);
        let inspect = || {
            for verb in ["df", "doctor"] {
                report(d, a, &["--json", verb]);
            }
        };
        inspect();
        #[cfg(target_os = "linux")]
        {
            child.stdin.take().unwrap().write_all(b"done\n").unwrap();
            assert!(child.wait().unwrap().success());
        }
        assert_eq!(before, snapshot(&roots));
        assert!(!d.join("sentinel_invoked").exists());
        if Command::new("id").arg("-u").output().unwrap().stdout != b"0\n" {
            let chmod = |mode| {
                assert!(
                    Command::new("chmod")
                        .args(["-R", mode])
                        .args(roots)
                        .status()
                        .unwrap()
                        .success()
                )
            };
            chmod("a-w");
            let result = std::panic::catch_unwind(inspect);
            chmod("u+w");
            result.unwrap();
        }
    }
    #[test]
    fn honest_df_unique_bytes_exact_awake_vs_sleeping_cache_bytes_and_linux_inotify_zero_repo_write_proof()
     {
        let tmp = tempfile::tempdir().unwrap();
        let d = tmp.path();
        sentinels(d);
        let [a, b, w, w2, w3, external] =
            ["repo_a", "repo_b", "wt1", "wt2", "wt3", "external"].map(|s| d.join(s));
        init(&a);
        init(&b);
        link(&a, &w);
        link(&b, &w2);
        link(&b, &w3);
        put(a.join(".git/info/exclude"), "/target/\n");
        put(a.join("unique"), [1; 16384]);
        put(w.join("unique"), [2; 16384]);
        let t = w.join("target");
        put(
            t.join("CACHEDIR.TAG"),
            b"Signature: 8a477f597d28d172789f06886806bc55",
        );
        put(t.join("cache.bin"), [3; 20480]);
        put(t.join(".rustc_info.json"), INFO);
        put(t.join("hl_a.bin"), [4; 8192]);
        fs::hard_link(t.join("hl_a.bin"), t.join("hl_b.bin")).unwrap();
        git(&w, &["check-ignore", "-q", "target/cache.bin"]);
        put(external.join("build"), [6; 2048]);
        symlink(&external, w2.join("target")).unwrap();
        config(&w3, &external);
        let registry = [&a, &b]
            .map(|p| {
                format!(
                    "[[repos]]\nrepo_root={p:?}\ngit_common_dir={:?}\nrepo_name={:?}\nname={:?}\n",
                    p.join(".git"),
                    p.file_name().unwrap(),
                    p.file_name().unwrap()
                )
            })
            .join("");
        put(d.join("vwt/repos.toml"), format!("version=1\n{registry}"));
        let before = report(d, &a, &["--json", "df"]);
        put(a.join("shared"), [5; 65536]);
        fs::hard_link(a.join("shared"), w.join("shared")).unwrap();
        let all = || report(d, &a, &["--json", "df", "--all"]);
        let after = all();
        let rows: Vec<_> = after["entries"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|v| v["repo_name"] == "repo_a")
            .collect();
        assert_eq!(rows.len(), 2);
        for i in 0..2 {
            assert_eq!(
                rows[i]["unique_bytes"],
                before["entries"][i]["unique_bytes"]
            );
            assert!(rows[i]["unique_bytes"].as_u64().unwrap() >= 16384);
        }
        let p = rows[0]["physical_bytes"].as_u64().unwrap();
        assert!(p > before["entries"][0]["physical_bytes"].as_u64().unwrap());
        assert!(p - rows[0]["unique_bytes"].as_u64().unwrap() >= 65536);
        assert_eq!(rows[1]["sleeping"], false);
        assert_eq!(
            rows[1]["sleep_reclaimable_bytes"],
            43 + 20480 + 8192 + INFO.len()
        );
        let ext = after["external_targets"].as_array().unwrap();
        assert_eq!(ext.len(), 1, "{after}");
        assert_eq!(ext[0]["shared_by_multiple"], true);
        assert_eq!(ext[0]["owner_kind"], "external-symlink");
        put(
            a.join(".git/vwt/sleep.json"),
            json!({"schema":1,"entries":[{"worktree_path":w}]}).to_string(),
        );
        let sleeping = all();
        let row = sleeping["entries"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["branch"] == "wt1")
            .unwrap();
        assert_eq!(row["sleeping"], true);
        assert_eq!(row["sleep_reclaimable_bytes"], 0);
        verify_readonly(d, &a, &w);
    }
    #[test]
    fn doctor_leak_detector_reports_all_eight_classes_per_source_remedies_and_untrusted_path_negatives()
     {
        let tmp = tempfile::tempdir().unwrap();
        let workspace = tmp.path().join("ws leak");
        let d = workspace.as_path();
        let [root, w2, w3, ext, gone, held] =
            ["repo", "wt2", "wt3", "external", "gone", "held"].map(|s| d.join(s));
        init(&root);
        link(&root, &w2);
        link(&root, &w3);
        fs::create_dir(&ext).unwrap();
        symlink(&ext, w2.join("target")).unwrap();
        config(&w3, &ext);
        let repo = RepoContext::discover(&root).unwrap();
        let common = &repo.git_common_dir;
        let base = common.join("vwt");
        put(
            common.join("worktrees/ghost/gitdir"),
            gone.join(".git").as_os_str().as_encoded_bytes(),
        );
        put(
            base.join("hooks/runs/run-0123456789abcdef/status.json"),
            json!({"schema":1,"state":"running","worktree":gone,"run_id":"run-0123456789abcdef"})
                .to_string(),
        );
        fs::create_dir(&gone).unwrap();
        fs::create_dir(&held).unwrap();
        let guard = acquire_agent_lease(common, &gone, None, "stale").unwrap();
        let p = fs::read_dir(base.join("leases"))
            .unwrap()
            .map(|e| e.unwrap().path())
            .find(|p| p.extension().is_some_and(|x| x == "json"))
            .unwrap();
        let saved = fs::read(&p).unwrap();
        drop(guard);
        put(p, saved);
        let _live = acquire_agent_lease(common, &held, None, "busy").unwrap();
        fs::remove_dir(&gone).unwrap();
        fs::remove_dir(&held).unwrap();
        assert!(matches!(
            inspect_worktree_lease_readonly(common, &gone).unwrap(),
            Some((_, false))
        ));
        assert!(matches!(
            inspect_worktree_lease_readonly(common, &held).unwrap(),
            Some((_, true))
        ));
        let outside = d.join("outside");
        fs::create_dir_all(outside.join("inner")).unwrap();
        symlink(&outside, root.join("linked_parent")).unwrap();
        for path in [
            root.join("broken_hyd"),
            root.join("personal_broken"),
            d.join("outside_broken"),
            outside.join("inner/broken"),
        ] {
            symlink(&gone, path).unwrap();
        }
        put(
            root.join(".vwt.local.toml"),
            [
                "broken_hyd",
                "../outside_broken",
                "/abs/broken",
                "linked_parent/inner/broken",
            ]
            .map(|p| format!("[[hydrate]]\npath={p:?}\n"))
            .join(""),
        );
        put(
            base.join("state.toml"),
            format!(
                "version=1\n[[allocations]]\nslot=7\npath={gone:?}\nbranch='gone'\nis_primary=false\n"
            ),
        );
        for name in [
            "refs/vwt/backup/promote/20200101T000000.000000000Z-123-1",
            "refs/vwt/backup/old/20200101T000000Z",
        ] {
            git(&root, &["update-ref", name, "HEAD"]);
        }
        let refs = vibe_wt::ops_journal::backup_refs::list_all_backup_refs(&repo).unwrap();
        assert!(
            refs.iter()
                .any(|r| r.created_at_epoch_secs == Some(1577836800))
        );
        assert!(refs.iter().any(|r| r.created_at_epoch_secs.is_none()));
        let resource = base.join("resources/unreleased.json");
        put(
            &resource,
            json!({"schema":1,"entries":[{"id":"res-1-db","name":"db","slot":1}]}).to_string(),
        );
        let cfg =
            ResolvedConfig::load(&repo, Some(&root), &WtEnv::empty(), &Default::default()).unwrap();
        let detect = || detect_leaks_readonly(&repo, &WtEnv::empty(), &cfg, 3600);
        assert_eq!(detect().unwrap().len(), 8);
        let cat = format!("cat -- '{}'", w3.join(".cargo/config.toml").display());
        let init = format!("vwt -C '{}' init --force", root.display());
        let doc = report(d, &root, &["--json", "doctor"]);
        let text = invoke(d, &root, &["doctor"], &[]);
        let findings = doc["leaks"].as_array().unwrap();
        assert_eq!(findings.len(), 8, "{text}");
        for (class, remedy) in [
            ("orphaned-git-admin", "git worktree prune"),
            (
                "orphaned-background-hook",
                "vwt hooks cancel run-0123456789abcdef",
            ),
            ("dead-agent-lease", "vwt prune"),
            ("dangling-hydration-symlink", &init),
            ("shared-build-target", &cat),
            ("orphaned-slot", "vwt prune"),
            ("expired-backup-ref", "vwt prune"),
            ("unreleased-resource", "vwt resources down res-1-db"),
        ] {
            let row = findings.iter().find(|r| r["class"] == class).unwrap();
            assert_eq!(row["remedy"], remedy);
            assert!(text.contains(class) && text.contains(remedy), "{text}");
            match class {
                "expired-backup-ref" => assert_eq!(row["detail"], "1 expired backup refs"),
                "dead-agent-lease" => assert_eq!(row["subject"], json!(gone)),
                "dangling-hydration-symlink" => {
                    assert_eq!(row["subject"], json!(root.join("broken_hyd")))
                }
                _ => (),
            }
        }
        let route = |vars: &[(&str, &Path)]| {
            let v: Value =
                serde_json::from_str(&invoke(d, &root, &["--json", "doctor"], vars)).unwrap();
            v["leaks"]
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["class"] == "shared-build-target")
                .unwrap()["remedy"]
                .clone()
        };
        assert_eq!(
            route(&[("MBX_ROOT", &ext)]),
            "unset MBX_ROOT MBX_TARGET_DIR"
        );
        assert_eq!(
            route(&[("CARGO_TARGET_DIR", &ext)]),
            "unset CARGO_TARGET_DIR CARGO_BUILD_TARGET_DIR"
        );
        fs::remove_file(w2.join("target")).unwrap();
        config(&w2, &ext);
        assert_eq!(
            route(&[]),
            format!("cat -- '{}'", w2.join(".cargo/config.toml").display())
        );
        for w in [&w2, &w3] {
            fs::remove_file(w.join(".cargo/config.toml")).unwrap();
            symlink(&ext, w.join("target")).unwrap();
        }
        assert_eq!(
            route(&[]),
            format!("readlink -- '{}'", w2.join("target").display())
        );
        for bad in ["{", r#"{"schema":2,"entries":[]}"#] {
            put(&resource, bad);
            assert!(matches!(detect(), Err(WtError::ConfigParse { .. })));
            put(base.join("sleep.json"), bad);
            assert!(matches!(
                run_df(&root, &WtEnv::empty(), false),
                Err(WtError::ConfigParse { .. })
            ));
        }
    }
}

#[test]
fn step0_red_df_and_doctor_surface_unique_sleep_build_owner_and_leaks() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = tmp.path().join("repo");
    fs::create_dir_all(repo.join("target")).unwrap();
    assert!(
        Command::new("git")
            .current_dir(&repo)
            .args(["init", "-qb", "main"])
            .status()
            .unwrap()
            .success()
    );
    fs::write(
        repo.join("target/CACHEDIR.TAG"),
        "Signature: 8a477f597d28d172789f06886806bc55\n",
    )
    .unwrap();
    fs::write(repo.join(".gitignore"), "target/\n").unwrap();
    let vwt = env!("CARGO_BIN_EXE_vwt");
    let doc = Command::new(vwt)
        .current_dir(&repo)
        .args(["--json", "doctor"])
        .output()
        .unwrap();
    assert!(doc.status.success());
    let doc_json: serde_json::Value = serde_json::from_slice(&doc.stdout).unwrap();
    assert!(
        !repo.join(".git/vwt").exists()
            && doc_json.get("build_owner").is_some()
            && doc_json.get("leaks").is_some(),
        "unexpected doctor output: {doc_json}"
    );
}
