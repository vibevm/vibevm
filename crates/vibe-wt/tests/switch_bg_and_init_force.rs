use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant},
};
fn run(c: &mut Command, args: &[&str]) -> String {
    let out = c.args(args).output().unwrap();
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}
fn setup(tmp: &Path, cfg: vibe_wt::WtConfigLayer) -> PathBuf {
    let repo = tmp.join("repo");
    fs::create_dir(&repo).unwrap();
    fs::write(repo.join(".vwt.toml"), toml::to_string(&cfg).unwrap()).unwrap();
    for args in [
        &["init", "-q", "-b", "main"][..],
        &["config", "user.name", "test"],
        &["config", "user.email", "test@example.org"],
        &["add", "."],
        &["commit", "-qm", "seed"],
    ] {
        run(Command::new("git").current_dir(&repo), args);
    }
    repo
}
fn vwt(dir: &Path, args: &[&str]) -> String {
    let tmp = dir.parent().unwrap();
    run(
        Command::new(env!("CARGO_BIN_EXE_vwt"))
            .current_dir(dir)
            .env("XDG_CONFIG_HOME", tmp.join("xdg"))
            .env("VWT_DIRECTIVE_CD_FILE", tmp.join("cd")),
        args,
    )
}
#[test]
fn switch_background_and_wait_combine_post_init_and_post_switch() {
    let post_init_cmd = if cfg!(windows) {
        "ping -n 2 127.0.0.1 >NUL && echo PHASE:%VWT_HOOK_PHASE%>>hook-order.txt && echo LOG:%VWT_HOOK_PHASE%:%VWT_SLOT%"
    } else {
        "sleep 1 && printf 'PHASE:%s\\n' \"$VWT_HOOK_PHASE\" >> hook-order.txt && printf 'LOG:%s:%s\\n' \"$VWT_HOOK_PHASE\" \"$VWT_SLOT\""
    };
    let post_switch_cmd = if cfg!(windows) {
        "echo PHASE:%VWT_HOOK_PHASE%>>hook-order.txt && echo LOG:%VWT_HOOK_PHASE%:%VWT_SLOT%"
    } else {
        "printf 'PHASE:%s\\n' \"$VWT_HOOK_PHASE\" >> hook-order.txt && printf 'LOG:%s:%s\\n' \"$VWT_HOOK_PHASE\" \"$VWT_SLOT\""
    };
    let bg_tmp = tempfile::tempdir().unwrap();
    let wait_tmp = tempfile::tempdir().unwrap();
    for (tmp, name, mode) in [
        (&bg_tmp, "feat-bg", "--background"),
        (&wait_tmp, "feat-wait", "--wait"),
    ] {
        let mut cfg = vibe_wt::WtConfigLayer::default();
        cfg.hooks.post_init.push(post_init_cmd.into());
        cfg.hooks.post_switch.push(post_switch_cmd.into());
        let repo = setup(tmp.path(), cfg);
        vwt(&repo, &["--yes", "switch", "-c", name, mode]);
        let path = PathBuf::from(fs::read_to_string(tmp.path().join("cd")).unwrap().trim());
        let ids: Vec<_> = fs::read_dir(repo.join(".git/vwt/hooks/runs"))
            .unwrap()
            .flatten()
            .filter(|e| e.path().is_dir())
            .map(|e| e.file_name().into_string().unwrap())
            .filter(|s| s.starts_with("run-"))
            .collect();
        assert_eq!(ids.len(), 1);
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let status: serde_json::Value =
                serde_json::from_str(&vwt(&repo, &["--json", "hooks", "status", &ids[0]])).unwrap();
            assert_eq!(status["phase"], "post-init+post-switch");
            if status["state"] == "succeeded" {
                break;
            }
            assert!(
                mode == "--background" && Instant::now() < deadline,
                "{status}"
            );
            std::thread::sleep(Duration::from_millis(50));
        }
        let logs = vwt(&path, &["hooks", "logs"]);
        assert!(logs.find("LOG:post-init:1").unwrap() < logs.find("LOG:post-switch:1").unwrap());
        assert_eq!(
            fs::read_to_string(path.join("hook-order.txt"))
                .unwrap()
                .lines()
                .collect::<Vec<_>>(),
            ["PHASE:post-init", "PHASE:post-switch"]
        );
    }
}
#[test]
fn cli_init_force_overwrites_while_default_init_preserves() {
    let t = tempfile::tempdir().unwrap();
    let repo = setup(
        t.path(),
        toml::from_str("[[hydrate]]\npath='local'\nmode='copy'").unwrap(),
    );
    fs::write(repo.join("local"), "original").unwrap();
    vwt(&repo, &["switch", "-c", "linked"]);
    let path = PathBuf::from(fs::read_to_string(t.path().join("cd")).unwrap().trim());
    let file = path.join("local");
    fs::write(&file, "edited").unwrap();
    vwt(&path, &["init"]);
    assert_eq!(fs::read_to_string(&file).unwrap(), "edited");
    vwt(&path, &["init", "--force"]);
    assert_eq!(fs::read_to_string(file).unwrap(), "original");
}
