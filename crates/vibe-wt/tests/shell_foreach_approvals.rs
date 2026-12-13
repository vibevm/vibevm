//! CLI boundaries for shell wrappers, child output and approval display.
use std::process::{Command, Output};
use tempfile::TempDir;

fn repo() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    assert!(
        Command::new("git")
            .args(["init", "-qb", "main"])
            .current_dir(dir.path())
            .status()
            .unwrap()
            .success()
    );
    dir
}

fn vwt(dir: &TempDir) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_vwt"));
    cmd.current_dir(dir.path())
        .env("HOME", dir.path())
        .env("XDG_CONFIG_HOME", dir.path())
        .env_remove("ORCA_TERMINAL_HANDLE")
        .env_remove("VWT_CONFIG_PATH")
        .env_remove("VWT_DIRECTIVE_CD_FILE");
    cmd
}

fn run(cmd: &mut Command) -> Output {
    let out = cmd.output().unwrap();
    assert!(out.status.success(), "{out:?}");
    out
}

#[test]
fn shell_init_separates_wrapper_name_from_binary_across_all_shells() {
    let dir = repo();
    for (shell, header, registration) in [
        ("bash", "wt() {", "complete -F _wt_complete wt"),
        ("zsh", "wt() {", "compdef _wt_complete wt"),
        (
            "fish",
            "function wt",
            "complete -c wt -f -a '(__wt_complete)'",
        ),
        (
            "pwsh",
            "function wt {",
            "Register-ArgumentCompleter -Native -CommandName wt ",
        ),
    ] {
        for bin in ["vwt", "vwt-custom"] {
            let mut cmd = vwt(&dir);
            cmd.args(["shell-init", shell, "--cmd", "wt"]);
            if bin != "vwt" {
                cmd.args(["--bin", bin]);
            }
            let script = String::from_utf8(run(&mut cmd).stdout).unwrap();
            assert!(script.starts_with(header));
            assert!(script.contains(registration));
            if shell == "pwsh" {
                for prefix in ["Get-Command -Name", "Get-Command"] {
                    assert!(script.contains(&format!("{prefix} '{bin}' -CommandType Application")));
                }
            } else {
                let args = if shell == "fish" { "$argv" } else { "\"$@\"" };
                assert_eq!(script.matches(&format!("command {bin} {args}")).count(), 2);
                assert!(script.contains(&format!("command {bin} internal complete")));
            }
        }
    }
    let mut cmd = vwt(&dir);
    cmd.args(["shell-init", "bash", "--cmd", "VWT_BIN"]);
    let script = String::from_utf8(run(&mut cmd).stdout).unwrap();
    assert!(script.starts_with("VWT_BIN() {"));
    assert!(script.contains("complete -F _VWT_BIN_complete VWT_BIN"));
    assert!(
        !cmd.args(["--bin", "bad;rm"])
            .output()
            .unwrap()
            .status
            .success()
    );
}

#[test]
fn for_each_json_keeps_stdout_pure_and_scrubs_stale_vwt_env() {
    let dir = repo();
    let script = r#"printf "OUT:%s:%s:%s\n" "${VWT_SLOT:-none}" "${VWT_PORT_OFFSET:-none}" "${VWT_HOOK_PHASE:-none}""#;
    let out = run(vwt(&dir)
        .env("VWT_SLOT", "88")
        .env("VWT_PORT_OFFSET", "8800")
        .env("VWT_TARGET_BRANCH", "stale")
        .env("VWT_HOOK_PHASE", "post-switch")
        .args(["--json", "for-each", "--", "sh", "-c", script]));
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(json["results"].as_array().unwrap().len(), 1);
    assert!(String::from_utf8_lossy(&out.stderr).contains("OUT:none:none:none"));
}

#[test]
fn approvals_list_prints_escaped_commands_and_respects_quiet() {
    let dir = repo();
    run(vwt(&dir).args(["approvals", "add"]).arg("echo hi\x1b[31m"));
    let out = run(vwt(&dir).args(["approvals", "list"]));
    assert!(String::from_utf8_lossy(&out.stdout).contains("  echo hi\\u{1b}[31m"));
    assert!(!out.stdout.contains(&0x1b));
    assert!(
        run(vwt(&dir).args(["-q", "approvals", "list"]))
            .stdout
            .is_empty()
    );
}
