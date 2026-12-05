use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use vibe_lifecycle::process::is_valid_run_id;
use vibe_test_support::UserScratch;

const VIBE: &str = env!("CARGO_BIN_EXE_vibe");

fn command(program: impl AsRef<std::ffi::OsStr>, user: &UserScratch, project: &Path) -> Command {
    let mut cmd = Command::new(program);
    cmd.current_dir(project)
        .env("VIBE_SETTINGS", &user.settings)
        .env("VIBE_OFFLINE", "1")
        .env("VIBE_NO_DEFAULT_REGISTRY", "1")
        .env_remove("VIBE_UNATTENDED")
        .env_remove("VIBEVM_INSTALL_ROOT")
        .env("NO_COLOR", "1");
    cmd
}

#[test]
fn stale_home_advisory_respects_output_mode() {
    const ADVISORY: &str = "$VIBEVM_HOME is stale:";
    let scratch = tempfile::tempdir().unwrap();
    let root = scratch.path();
    let user = UserScratch::new();
    let instance = root.join("opt/vibevm/versions/branch/main/3");
    let bin = instance.join("bin");
    fs::create_dir_all(&bin).unwrap();
    let exe = bin.join(format!("vibe{}", std::env::consts::EXE_SUFFIX));
    fs::copy(VIBE, &exe).unwrap();
    let run = |home: &Path, args: &[&str]| {
        command(&exe, &user, root)
            .env("VIBEVM_HOME", home)
            .env("PATH", &bin) // Keep doctor from invoking host toolchain shims.
            .env("HOME", root)
            .env("USERPROFILE", root)
            .args(args)
            .output()
            .unwrap()
    };
    let expected: Vec<_> = vibe_dialect::recipes()
        .iter()
        .map(ToString::to_string)
        .collect();
    for (mode, home, warns) in [
        ("--plain", root, true),
        ("--plain", instance.as_path(), false),
        ("--quiet", root, false),
        ("--json", root, false),
    ] {
        let out = run(home, &[mode, "dialect", "list"]);
        assert!(out.status.success(), "{mode}: {out:?}");
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(stderr.contains(ADVISORY), warns, "{mode}: {stderr}");
        let editions: Vec<String> = if mode == "--json" {
            serde_json::from_slice(&out.stdout).unwrap()
        } else {
            String::from_utf8(out.stdout)
                .unwrap()
                .lines()
                .map(str::to_owned)
                .collect()
        };
        assert_eq!(editions, expected, "{mode}");
    }

    // Missing tools can change doctor's exit code, not these diagnostics.
    let doctor = run(root, &["--plain", "self", "doctor"]);
    assert!(
        String::from_utf8_lossy(&doctor.stderr).contains(ADVISORY),
        "{doctor:?}"
    );
    assert!(
        String::from_utf8_lossy(&doctor.stdout).contains("shim dir"),
        "{doctor:?}"
    );
}

#[test]
fn init_teaches_index_order_without_replacing_authored_core() {
    let scratch = tempfile::tempdir().unwrap();
    let user = UserScratch::new();
    let init = |target: &Path| {
        let out = command(VIBE, &user, scratch.path())
            .args([
                "init",
                "--type",
                "project",
                "--name",
                "sample-library",
                "--no-registry",
                "--unattended",
                "--path",
            ])
            .arg(target)
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
    };
    let core = Path::new("vibevm/vibespecs/boot/00-core.md");
    let fresh = scratch.path().join("fresh");
    init(&fresh);
    let text = fs::read_to_string(fresh.join(core)).unwrap();
    assert!(text.contains("sample-library") && !text.contains("{project_name}"));
    let (before_index, after_index) = text.split_once("INDEX.md").expect("missing boot index");
    assert!(before_index.contains("STATIC.md") && before_index.contains("if present"));
    assert!(after_index.contains("in the order listed"));
    assert!(after_index.contains("only if its condition holds"));
    for obsolete in ["WAL.xml", "PROP/FEAT", "filename order"] {
        assert!(
            !text.contains(obsolete),
            "obsolete boot instruction: {obsolete}"
        );
    }

    let existing = scratch.path().join("existing");
    let authored = existing.join(core);
    let original = b"# Local boot notes\r\n\r\nKeep this final line exactly.  ";
    fs::create_dir_all(authored.parent().unwrap()).unwrap();
    fs::write(&authored, original).unwrap();
    for _ in 0..2 {
        init(&existing);
        assert_eq!(fs::read(&authored).unwrap(), original);
    }
}

#[test]
fn brownfield_init_appends_only_missing_boot_lock_coverage() {
    let user = UserScratch::new();
    let local = b"/.vibe/settings.local.toml\r\n";
    let inner = b"# custom rules\r\nprivate/";
    for (rules, suffix) in [
        ("build/", "\n**/.vibe-boot-*\n"),
        ("# **/.vibe-boot-*\n", "**/.vibe-boot-*\n"),
        ("**/.vibe-boot-*\r\n", ""),
        (".vibe-boot-*", ""),
        ("**/.vibe-boot-*\n!.vibe-boot-*\n", "**/.vibe-boot-*\n"),
        ("!**/.vibe-boot-*\n.vibe-boot-*\n!notes\n", ""),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let root_file = dir.path().join(".gitignore");
        let inner_file = dir.path().join(".vibe/.gitignore");
        fs::create_dir(dir.path().join(".vibe")).unwrap();
        fs::write(&inner_file, inner).unwrap();
        let original = [local.as_slice(), rules.as_bytes()].concat();
        fs::write(&root_file, &original).unwrap();
        let expected = [original.as_slice(), suffix.as_bytes()].concat();
        for _ in 0..2 {
            user.init_project(dir.path());
            assert_eq!(fs::read(&root_file).unwrap(), expected, "rules: {rules:?}");
            assert_eq!(fs::read(&inner_file).unwrap(), inner);
        }
    }
}

const DESCRIPTION: &str = "An example package";
const METADATA: [&str; 4] = ["--license", "UPL-1.0", "--description", DESCRIPTION];

fn assert_package_fields(path: &Path) {
    let manifest = vibe_core::manifest::Manifest::read(path.join("vibe.toml")).unwrap();
    let package = manifest.require_package().unwrap();
    assert_eq!(package.group.as_str(), "org.example");
    assert_eq!(package.name, "demo");
    assert_eq!(package.description.as_deref(), Some(DESCRIPTION));
    assert_eq!(package.license.as_deref(), Some("UPL-1.0"));
}

// Give the selector a controlling terminal. Supply every other field so only
// the project/package decision needs a key, and bound a missing-prompt failure.
#[cfg(unix)]
fn choose_init_role(
    user: &UserScratch,
    cwd: &Path,
    target: &Path,
    package: bool,
) -> std::process::Output {
    let driver = r#"
import errno, os, pty, select, signal, sys, time
keys = sys.argv[1].encode()
pid, fd = pty.fork()
if pid == 0:
    os.execv(sys.argv[2], sys.argv[2:])
transcript = bytearray()
deadline = time.monotonic() + 45
try:
    while True:
        if not select.select([fd], [], [], max(0, deadline - time.monotonic()))[0]:
            raise TimeoutError('role selection timed out')
        try:
            data = os.read(fd, 8192)
        except OSError as exc:
            if exc.errno != errno.EIO:
                raise
            break
        if not data:
            break
        sys.stdout.buffer.write(data)
        transcript.extend(data)
        if keys and b'Root declaration' in transcript and b'package' in transcript.split(b'Root declaration')[-1]:
            os.write(fd, keys)
            keys = b''
finally:
    os.close(fd)
    if time.monotonic() >= deadline:
        os.kill(pid, signal.SIGKILL)
    _, status = os.waitpid(pid, 0)
if keys:
    sys.exit('role question never appeared')
sys.exit(os.waitstatus_to_exitcode(status))
"#;
    command("python3", user, cwd)
        .env("TERM", "xterm")
        .env_remove("CI")
        .args([
            "-IB",
            "-c",
            driver,
            if package { "j " } else { " " },
            VIBE,
            "init",
        ])
        .arg(target)
        .args([
            "--group",
            "org.example",
            "--name",
            "demo",
            "--version",
            "0.1.0",
            "--kind",
            "tool",
            "--author",
            "Interactive",
            "--format",
            "normal",
        ])
        .args(METADATA)
        .output()
        .unwrap()
}

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-024#INIT-ROOT-ROLE")]
fn project_metadata_refusal_preserves_nested_package_fields() {
    let user = UserScratch::new();
    let scratch = tempfile::tempdir().unwrap();
    let cwd = scratch.path();
    let run = |target: &Path, args: &[&str], metadata: &[&str]| {
        command(VIBE, &user, cwd)
            .args(["init", "--unattended", "--author", "Writer"])
            .args(args)
            .args(metadata)
            .arg("--path")
            .arg(target)
            .output()
            .unwrap()
    };
    let success = |out: std::process::Output| assert!(out.status.success(), "{out:?}");
    let refusal = |target: &Path, flags: &[&str], invoke: &dyn Fn() -> std::process::Output| {
        let snapshot = || {
            (
                target.exists().then(|| inventory(target)),
                inventory(&user.settings),
            )
        };
        let before = snapshot();
        let out = invoke();
        assert!(!out.status.success(), "{out:?}");
        let diagnostic = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        for flag in flags.iter().step_by(2).copied().chain(["--type package"]) {
            assert!(diagnostic.contains(flag), "missing {flag}: {diagnostic}");
        }
        assert_eq!(snapshot(), before);
    };

    let project = cwd.join("project");
    for flags in [&METADATA[..2], &METADATA[2..], &METADATA[..]] {
        refusal(&project, flags, &|| {
            run(&project, &["--type", "project"], flags)
        });
    }
    refusal(&project, &METADATA, &|| run(&project, &[], &METADATA));
    success(run(&project, &["--type", "project"], &[]));
    refusal(&project, &METADATA, &|| run(&project, &[], &METADATA));
    let detect = cwd.join("detect");
    fs::create_dir(&detect).unwrap();
    refusal(&detect, &METADATA, &|| {
        run(&detect, &["--detect-stack", "--plan-only"], &METADATA)
    });

    let root = cwd.join("root");
    success(run(
        &root,
        &[
            "--type",
            "package",
            "--group",
            "org.example",
            "--name",
            "demo",
        ],
        &METADATA,
    ));
    assert_package_fields(&root);
    success(run(&root, &[], &METADATA));
    assert_package_fields(&root);
    let container = cwd.join("container");
    success(run(&container, &["package", "org.example/demo"], &METADATA));
    let manifest: toml::Table = fs::read_to_string(container.join("vibe.toml"))
        .unwrap()
        .parse()
        .unwrap();
    let project = manifest["project"].as_table().unwrap();
    assert!(!project.contains_key("license") && !project.contains_key("description"));
    assert_package_fields(
        &container
            .join(vibe_core::layout::current_packages_root())
            .join("org.example/demo/v0.1.0"),
    );

    #[cfg(unix)]
    {
        let target = cwd.join("interactive");
        refusal(&target, &METADATA, &|| {
            choose_init_role(&user, cwd, &target, false)
        });
        success(choose_init_role(&user, cwd, &target, true));
        assert_package_fields(&target);
    }
}

type Inventory = BTreeMap<PathBuf, Option<Vec<u8>>>;

fn inventory(project: &Path) -> Inventory {
    let mut entries = BTreeMap::new();
    let mut dirs = vec![project.to_owned()];
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            let key = path.strip_prefix(project).unwrap().to_owned();
            let kind = entry.file_type().unwrap(); // Do not follow symlinks.
            let bytes = if kind.is_dir() {
                dirs.push(path);
                None
            } else {
                assert!(kind.is_file(), "unexpected file type: {path:?}");
                Some(fs::read(path).unwrap())
            };
            entries.insert(key, bytes);
        }
    }
    entries
}

fn assert_no_product_change(project: &Path, before: &Inventory) {
    let mut after = inventory(project);
    let mut new_runs = 0;
    after.retain(|path, bytes| {
        if before.contains_key(path) {
            return true;
        }
        if path == Path::new(".vibe") || path == Path::new(".vibe/lifecycle") {
            return bytes.is_some(); // Subtract only real directories.
        }
        if path == Path::new(".vibe/lifecycle.lock") {
            return bytes.as_deref() != Some(&[]);
        }
        if path.parent() == Some(Path::new(".vibe/lifecycle"))
            && path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(is_valid_run_id)
            && bytes.is_none()
        {
            new_runs += 1;
            return false; // Any entries *inside* the run stay in the comparison.
        }
        true
    });
    assert!(new_runs <= 1, "created {new_runs} run directories");
    assert_eq!(&after, before);
}

fn assert_refusal(diagnostic: &str, force: bool) {
    let rerun = if force {
        "vibe reinstall --force --assume-yes"
    } else {
        "vibe reinstall --assume-yes"
    };
    for expected in ["confirmation_required", rerun, "--yes", "--unattended"] {
        assert!(
            diagnostic.contains(expected),
            "missing {expected}: {diagnostic}"
        );
    }
}

#[cfg(unix)]
fn refuse_with_terminal_output(project: &Path, user: &UserScratch) {
    // wait(), unlike communicate(), leaves the writer open. Keep the slave
    // open in the parent until exit, then drain the short diagnostic to EOF.
    let script = r#"
import errno, os, pty, subprocess, sys
master, slave = pty.openpty()
with subprocess.Popen([sys.argv[1], 'reinstall'], stdin=subprocess.PIPE,
                      stdout=slave, stderr=slave, start_new_session=True) as child:
    try:
        status = child.wait(timeout=10)
    except subprocess.TimeoutExpired:
        child.kill()
        child.wait()
        raise
os.close(slave)
while True:
    try:
        chunk = os.read(master, 8192)
    except OSError as err:
        if err.errno == errno.EIO:
            break
        raise
    if not chunk:
        break
    sys.stdout.buffer.write(chunk)
os.close(master)
if status <= 0:
    sys.exit(f'expected a refusal, got status {status}')
"#;
    let before = inventory(project);
    let out = command("python3", user, project)
        .env("TERM", "xterm")
        .args(["-I", "-c", script, VIBE])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    assert_refusal(&String::from_utf8_lossy(&out.stdout), false);
    assert_no_product_change(project, &before);
}

#[test]
fn reinstall_requires_terminal_stdin_for_prompt() {
    let user = UserScratch::new();
    let project = tempfile::tempdir().unwrap();
    let root = project.path();
    let init = command(VIBE, &user, root)
        .args([
            "init",
            "--type",
            "project",
            "--name",
            "consumer",
            "--no-registry",
            "--unattended",
        ])
        .output()
        .unwrap();
    assert!(init.status.success(), "{init:?}");

    #[cfg(unix)]
    refuse_with_terminal_output(root, &user);

    for force in [false, true] {
        let before = inventory(root);
        let mut cmd = command(VIBE, &user, root);
        cmd.arg("reinstall").stdin(Stdio::piped());
        if force {
            cmd.arg("--force");
        }
        let out = cmd.output().unwrap();
        assert!(!out.status.success(), "{out:?}");
        let diagnostic = format!(
            "{}\n{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert_refusal(&diagnostic, force);
        assert_no_product_change(root, &before);
    }
    for bypass in ["--yes", "--assume-yes", "--unattended", "--json"] {
        let out = command(VIBE, &user, root)
            .args(["reinstall", bypass])
            .stdin(Stdio::piped())
            .output()
            .unwrap();
        assert!(out.status.success(), "{bypass}: {out:?}");
    }
}
