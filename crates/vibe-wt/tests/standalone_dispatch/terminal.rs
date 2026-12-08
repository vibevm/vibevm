use super::*;

// util-linux script supplies a real tty for all three streams (no forced TTY
// backdoor in the product). Disable the slave's ONLCR before comparing bytes.
#[cfg(all(target_os = "linux", feature = "tui"))]
#[test]
fn actual_tty_rich_plain_simple_and_json() {
    if Command::new("script").arg("--version").output().is_err() {
        return;
    }
    let r = Repo::new();
    let tty = |mode: &str| {
        let mut cmd = Command::new("script");
        cmd.current_dir(&r.root)
            .env("VWT_TEST_EXE", env!("CARGO_BIN_EXE_vwt"))
            .env("HOME", r.dir.path())
            .env("XDG_CONFIG_HOME", r.dir.path())
            .env("TERM", "xterm-256color")
            .env_remove("NO_COLOR")
            .env_remove("VWT_PLAIN");
        ok(cmd
            .args([
                "-qefc",
                &format!("stty -onlcr; exec \"$VWT_TEST_EXE\" {mode} list"),
                "/dev/null",
            ])
            .output()
            .unwrap())
        .stdout
    };
    let rich = tty("");
    assert!(
        rich.contains(&27),
        "missing interactive frame: {}",
        String::from_utf8_lossy(&rich)
    );
    let plain = tty("--plain");
    assert_eq!(plain, tty("--simple"));
    assert!(!plain.contains(&27) && !plain.contains(&13));
    assert!(String::from_utf8_lossy(&plain).contains("main"));
    let json: Value = serde_json::from_slice(&tty("--json")).unwrap();
    assert_eq!(json["worktrees"][0]["branch"], "main");
}
#[test]
fn attached_hook_stdout_is_not_a_second_json_document() {
    let r = Repo::new();
    fs::write(
        r.root.join(".vwt.toml"),
        "[hooks]\npost_init = ['echo hook-stdout']\n",
    )
    .unwrap();
    let o = ok(r.out(&["--json", "--yes", "init", "--foreground"]));
    assert!(
        serde_json::from_slice::<Value>(&o.stdout)
            .unwrap()
            .is_object()
    );
    assert!(String::from_utf8_lossy(&o.stderr).contains("hook-stdout"));
}
