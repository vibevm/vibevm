//! Exercise the real standalone entrypoint with an isolated executable directory.
use std::{
    ffi::{OsStr, OsString},
    fs,
    path::{Path, PathBuf},
    process::Command,
};

fn binary(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!("{name}{}", std::env::consts::EXE_SUFFIX))
}

fn vwt(dir: &Path) -> PathBuf {
    let dest = binary(dir, "vwt");
    fs::copy(env!("CARGO_BIN_EXE_vwt"), &dest).unwrap();
    dest
}

fn hermetic(bin: &Path, cwd: &Path) -> Command {
    let mut cmd = Command::new(bin);
    cmd.current_dir(cwd)
        .env_remove("VIBE_VWT_DELEGATED")
        .env("PATH", "");
    cmd
}

#[test]
fn uwt_vwt_agent_forwards_raw_argv_and_global_flags_after_wt() {
    let dir = tempfile::tempdir().unwrap();
    let bin = vwt(dir.path());
    // Use a native executable on both Windows and Unix; no shell quoting or PATH lookup.
    let src = dir.path().join("witness.rs");
    fs::write(&src, r#"fn main() {
        assert_eq!(std::env::var_os("VIBE_VWT_DELEGATED").unwrap(), "1");
        use std::io::Write;
        let mut out = std::io::stdout().lock();
        for arg in std::env::args_os().skip(1) { out.write_all(arg.as_encoded_bytes()).unwrap(); out.write_all(&[0]).unwrap(); }
        drop(out); std::process::exit(37);
    }"#).unwrap();
    assert!(
        Command::new("rustc")
            .arg(&src)
            .arg("-o")
            .arg(binary(dir.path(), "vibe"))
            .status()
            .unwrap()
            .success()
    );
    let mut tail: Vec<OsString> = ["claude", "+wt", "+merge/force", "--", "--json", "two words"]
        .map(Into::into)
        .to_vec();
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        tail.push(OsString::from_vec(vec![0xff]));
    }
    let output = hermetic(&bin, dir.path())
        .arg("-C")
        .arg(dir.path())
        .arg("agent")
        .args(&tail)
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(37),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let expected = [
        OsStr::new("wt"),
        OsStr::new("-C"),
        dir.path().as_os_str(),
        OsStr::new("agent"),
    ]
    .into_iter()
    .chain(tail.iter().map(OsString::as_os_str))
    .flat_map(|x| x.as_encoded_bytes().iter().copied().chain([0]))
    .collect::<Vec<_>>();
    assert_eq!(output.stdout, expected);
}

#[test]
fn uwt_vwt_agent_refuses_delegation_loop_and_missing_sibling() {
    let dir = tempfile::tempdir().unwrap();
    let bin = vwt(dir.path());
    let run = |cmd: &mut Command, reason: &str| {
        let out = cmd.arg("agent").output().unwrap();
        assert!(!out.status.success());
        assert!(String::from_utf8_lossy(&out.stderr).contains(reason));
    };
    run(
        hermetic(&bin, dir.path()).env("VIBE_VWT_DELEGATED", "1"),
        "recursive",
    );
    run(&mut hermetic(&bin, dir.path()), "no distinct executable");
    fs::hard_link(&bin, binary(dir.path(), "vibe")).unwrap();
    run(&mut hermetic(&bin, dir.path()), "no distinct executable");
}

#[test]
fn uwt_vwt_agent_ignores_relative_cwd_vibe_on_path() {
    let install = tempfile::tempdir().unwrap();
    let cwd = tempfile::tempdir().unwrap();
    let bin = vwt(install.path());
    fs::copy(&bin, binary(cwd.path(), "vibe")).unwrap();
    let out = hermetic(&bin, cwd.path())
        .env("PATH", std::env::join_paths(["", "."]).unwrap())
        .arg("agent")
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("no distinct executable"));
}

#[test]
fn uwt_vwt_agent_help_rewrites_usage_with_sibling_and_prints_standalone_help_without_sibling() {
    let dir = tempfile::tempdir().unwrap();
    let bin = vwt(dir.path());
    let out = hermetic(&bin, dir.path())
        .args(["agent", "--help"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(String::from_utf8_lossy(&out.stdout).contains("Usage: vwt agent"));

    let out = hermetic(&bin, dir.path())
        .env("VIBE_VWT_DELEGATED", "1")
        .args(["agent", "--help"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("recursive"));

    let out = hermetic(&bin, dir.path())
        .args(["agent", "claude", "--", "--help"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("no distinct executable"));

    let sibling = binary(dir.path(), "vibe");
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        let lookup_error = |cmd: &mut Command| {
            let out = cmd.args(["agent", "--help"]).output().unwrap();
            assert!(!out.status.success());
            assert!(!String::from_utf8_lossy(&out.stdout).contains("Usage: vwt agent"));
        };
        symlink("vibe", &sibling).unwrap();
        lookup_error(&mut hermetic(&bin, dir.path()));
        fs::remove_file(&sibling).unwrap();

        let loop_dir = dir.path().join("loop_path");
        symlink(&loop_dir, &loop_dir).unwrap();
        lookup_error(hermetic(&bin, dir.path()).env("PATH", &loop_dir));
        let out = hermetic(&bin, dir.path())
            .env("PATH", dir.path().join("missing_path"))
            .args(["agent", "--help"])
            .output()
            .unwrap();
        assert!(out.status.success());
        assert!(String::from_utf8_lossy(&out.stdout).contains("Usage: vwt agent"));
    }

    let src = dir.path().join("help_witness.rs");
    fs::write(&src, r#"fn main() {
        assert_eq!(std::env::var_os("VIBE_VWT_DELEGATED").as_deref(), Some(std::ffi::OsStr::new("1")));
        let args = std::env::args().skip(1).collect::<Vec<_>>();
        if args == ["wt", "-v", "agent", "--help"] {
            println!("Usage: vibe wt agent [OPTIONS] [NAME]\nRun `vibe wt agent --help` for details.");
        } else {
            assert_eq!(args, ["wt", "agent", "bad", "-h"]);
            eprintln!("error: vibe wt agent unknown flag; try `vibe wt agent --help`");
            std::process::exit(2);
        }
    }"#).unwrap();
    assert!(
        Command::new("rustc")
            .arg(&src)
            .arg("-o")
            .arg(&sibling)
            .status()
            .unwrap()
            .success()
    );
    let out = hermetic(&bin, dir.path())
        .args(["-v", "agent", "--help"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("Usage: vwt agent [OPTIONS] [NAME]"));
    assert!(stdout.contains("Run `vwt agent --help`"));
    assert!(!stdout.contains("vibe wt agent"));

    let out = hermetic(&bin, dir.path())
        .args(["agent", "bad", "-h"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("vwt agent unknown flag; try `vwt agent --help`"));
    assert!(!stderr.contains("vibe wt agent"));
}
