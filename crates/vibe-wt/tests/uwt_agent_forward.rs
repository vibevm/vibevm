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
