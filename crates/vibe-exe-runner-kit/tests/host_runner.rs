#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::Command;

use vibe_exe_runner_kit::{
    BinaryFormat, LauncherScope, ResolvedIcon, RunnerSpec, build_runner_binary, embedded_host_stub,
    inspect_binary, parse_managed_script, render_posix_script, render_windows_cmd,
    write_executable_atomic,
};

fn expected_host_format() -> BinaryFormat {
    if cfg!(target_os = "windows") {
        BinaryFormat::Pe
    } else if cfg!(target_os = "macos") {
        BinaryFormat::MachO
    } else {
        BinaryFormat::Elf
    }
}

fn runner_filename(base: &str) -> String {
    if cfg!(target_os = "windows") {
        format!("{base}.exe")
    } else {
        base.to_owned()
    }
}

fn write_probe_target(dir: &Path, name: &str) -> std::path::PathBuf {
    if cfg!(target_os = "windows") {
        let p = dir.join(format!("{name}.cmd"));
        let body = "@echo off\r\n\
            echo VIBE_TEST_SET=%VIBE_TEST_SET%\r\n\
            echo VIBE_TEST_UNSET=%VIBE_TEST_UNSET%\r\n\
            echo CWD=%CD%\r\n\
            echo ARGS=%*\r\n\
            exit /b 42\r\n";
        fs::write(&p, body).expect("write windows probe script");
        p
    } else {
        let p = dir.join(name);
        let body = "#!/bin/sh\n\
            printf 'VIBE_TEST_SET=%s\\n' \"${VIBE_TEST_SET:-}\"\n\
            printf 'VIBE_TEST_UNSET=%s\\n' \"${VIBE_TEST_UNSET:-<unset>}\"\n\
            printf 'PATH_FIRST=%s\\n' \"${PATH%%:*}\"\n\
            printf 'CWD=%s\\n' \"$(pwd)\"\n\
            printf 'ARGS='; for a in \"$@\"; do printf '[%s]' \"$a\"; done; printf '\\n'\n\
            exit 42\n";
        write_executable_atomic(&p, body.as_bytes()).expect("write unix probe script");
        p
    }
}

#[test]
fn live_host_runner_executes_env_args_passthrough_and_exit_code() {
    let dir = tempfile::tempdir().expect("tempdir");
    let work_dir = dir.path().join("workdir");
    let extra_bin = dir.path().join("extra-bin");
    fs::create_dir_all(&work_dir).expect("create workdir");
    fs::create_dir_all(&extra_bin).expect("create extra-bin");

    let target = write_probe_target(dir.path(), "probe-target");

    let mut env_set = BTreeMap::new();
    env_set.insert("VIBE_TEST_SET".to_owned(), "$exe_dir/payload".to_owned());

    let spec = RunnerSpec {
        target: target.to_string_lossy().into_owned(),
        args: vec!["--fixed".to_owned(), "alpha beta".to_owned()],
        env_set,
        env_unset: vec!["VIBE_TEST_UNSET".to_owned()],
        path_prepend: vec![extra_bin.to_string_lossy().into_owned()],
        working_directory: Some(work_dir.to_string_lossy().into_owned()),
        target_relative: false,
        cwd_relative: false,
        gui: false,
        icon_hint: Some("demo.png".to_owned()),
        launcher_key: Some("demo-live".to_owned()),
        vibe_home: Some(dir.path().to_string_lossy().into_owned()),
        scope: LauncherScope::User,
    };

    let stub = embedded_host_stub().expect("decompress host stub");
    let binary = build_runner_binary(
        &stub,
        &spec,
        &ResolvedIcon::KeepStubDefault,
        "org.vibevm.test.live",
    )
    .expect("build host runner binary");

    let inspected = inspect_binary(&binary).expect("inspect built host runner");
    assert_eq!(inspected.format, expected_host_format());
    assert_eq!(inspected.spec, spec);
    if cfg!(target_os = "macos") {
        assert!(inspected.has_macho_adhoc_signature);
    }

    let runner_path = dir.path().join(runner_filename("live-runner"));
    let written_sha =
        write_executable_atomic(&runner_path, &binary).expect("write executable atomic");
    assert_eq!(written_sha, inspected.file_sha256);

    let output = Command::new(&runner_path)
        .env("VIBE_TEST_UNSET", "must-be-cleared")
        .arg("--caller")
        .arg("two words")
        .output()
        .expect("execute live runner");

    assert_eq!(output.status.code(), Some(42));
    let stdout = String::from_utf8_lossy(&output.stdout);
    let expected_exe_dir = dir
        .path()
        .canonicalize()
        .unwrap_or_else(|_| dir.path().to_path_buf());
    let expected_set = format!("VIBE_TEST_SET={}/payload", expected_exe_dir.display());
    assert!(
        stdout.contains(&expected_set)
            || stdout.contains(&format!("VIBE_TEST_SET={}/payload", dir.path().display())),
        "unexpected stdout:\n{stdout}"
    );
    assert!(
        stdout.contains("VIBE_TEST_UNSET=<unset>") || stdout.contains("VIBE_TEST_UNSET=\r\n"),
        "expected env_unset to clear variable:\n{stdout}"
    );
    if !cfg!(target_os = "windows") {
        assert!(
            stdout.contains(&format!("PATH_FIRST={}", extra_bin.display())),
            "expected path_prepend first in PATH:\n{stdout}"
        );
        assert!(
            stdout.contains("ARGS=[--fixed][alpha beta][--caller][two words]"),
            "expected exact arg passthrough:\n{stdout}"
        );
    }
    let canon_work = work_dir.canonicalize().unwrap_or_else(|_| work_dir.clone());
    assert!(
        stdout.contains(&format!("CWD={}", canon_work.display()))
            || stdout.contains(&format!("CWD={}", work_dir.display())),
        "expected working_directory applied:\n{stdout}"
    );
}

#[test]
fn live_host_runner_relocates_with_exe_dir_relative_target() {
    let dir = tempfile::tempdir().expect("tempdir");
    let orig_root = dir.path().join("bundle-v1");
    let moved_root = dir.path().join("bundle-relocated");
    fs::create_dir_all(orig_root.join("runtime")).expect("create runtime dir");
    fs::create_dir_all(orig_root.join("work")).expect("create work dir");

    let target_name = if cfg!(target_os = "windows") {
        "runtime\\hello.cmd"
    } else {
        "runtime/hello"
    };
    let probe = orig_root
        .join("runtime")
        .join(if cfg!(target_os = "windows") {
            "hello.cmd"
        } else {
            "hello"
        });
    if cfg!(target_os = "windows") {
        fs::write(&probe, "@echo off\r\necho RELOC_OK %CD%\r\n").expect("write probe");
    } else {
        write_executable_atomic(&probe, b"#!/bin/sh\nprintf 'RELOC_OK %s\\n' \"$(pwd)\"\n")
            .expect("write probe");
    }

    let mut spec = RunnerSpec::new(target_name);
    spec.target_relative = true;
    spec.working_directory = Some("work".to_owned());
    spec.cwd_relative = true;

    let stub = embedded_host_stub().expect("host stub");
    let binary = build_runner_binary(
        &stub,
        &spec,
        &ResolvedIcon::KeepStubDefault,
        "org.vibevm.test.reloc",
    )
    .expect("build runner");

    let orig_runner = orig_root.join(runner_filename("portable-tool"));
    write_executable_atomic(&orig_runner, &binary).expect("write runner");

    // Relocate the entire bundle directory to a brand new path and execute from there.
    fs::rename(&orig_root, &moved_root).expect("relocate bundle directory");
    let moved_runner = moved_root.join(runner_filename("portable-tool"));
    let output = Command::new(&moved_runner)
        .output()
        .expect("execute relocated runner");

    assert!(
        output.status.success(),
        "relocated runner failed: stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    let expected_work = moved_root
        .join("work")
        .canonicalize()
        .unwrap_or_else(|_| moved_root.join("work"));
    assert!(
        stdout.contains("RELOC_OK")
            && (stdout.contains(&expected_work.to_string_lossy().into_owned())
                || stdout.contains(&moved_root.join("work").to_string_lossy().into_owned())),
        "unexpected relocated stdout:\n{stdout}"
    );
}

#[test]
fn managed_script_posix_and_cmd_round_trip_losslessly_and_reject_foreign() {
    let mut env_set = BTreeMap::new();
    env_set.insert(
        "APP_HOME".to_owned(),
        "$exe_dir/home with spaces".to_owned(),
    );
    env_set.insert("QUOTE_VAL".to_owned(), "a'b\"c%d".to_owned());

    let spec = RunnerSpec {
        target: "bin/my tool".to_owned(),
        args: vec!["--flag".to_owned(), "hello 'world'".to_owned()],
        env_set,
        env_unset: vec!["LEGACY_VAR".to_owned()],
        path_prepend: vec!["$exe_dir/shims".to_owned(), "/opt/tools/bin".to_owned()],
        working_directory: Some("run/dir".to_owned()),
        target_relative: true,
        cwd_relative: true,
        gui: true,
        icon_hint: Some("icons/app.png".to_owned()),
        launcher_key: Some("my-tool".to_owned()),
        vibe_home: Some("/home/tester/.vibe".to_owned()),
        scope: LauncherScope::System,
    };

    let posix = render_posix_script(&spec);
    assert!(posix.starts_with("#!/bin/sh\n# vibe-managed-launcher: 1\n# vibe-spec-b64: "));
    assert_eq!(
        parse_managed_script(&posix).expect("parse posix"),
        Some(spec.clone())
    );

    let cmd = render_windows_cmd(&spec);
    assert!(cmd.starts_with("@echo off\r\n@rem vibe-managed-launcher: 1\r\n@rem vibe-spec-b64: "));
    assert_eq!(
        parse_managed_script(&cmd).expect("parse cmd"),
        Some(spec.clone())
    );

    // Foreign / unmanaged scripts return Ok(None).
    assert_eq!(
        parse_managed_script("#!/bin/sh\necho user script\n").expect("foreign posix"),
        None
    );
    assert_eq!(
        parse_managed_script("@echo off\r\necho user batch\r\n").expect("foreign cmd"),
        None
    );

    // Corrupted managed headers return Err.
    assert!(parse_managed_script("#!/bin/sh\n# vibe-managed-launcher: 1\n").is_err());
    assert!(
        parse_managed_script(
            "#!/bin/sh\n# vibe-managed-launcher: 1\n# vibe-spec-b64: !!!not-base64!!!\n"
        )
        .is_err()
    );
    assert!(
        parse_managed_script(
            "@echo off\r\n@rem vibe-managed-launcher: 99\r\n@rem vibe-spec-b64: e30=\r\n"
        )
        .is_err()
    );
}
