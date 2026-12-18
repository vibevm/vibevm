//! Public Linux fixture for structured installation (PROP-065
//! `#acceptance`, minus agent delivery): a four-step owned option
//! (`sources` → `agent` under a feature → `recipe` → `copy`) plus a
//! `finish` step; `plan` and `describe`; an unmet `command:` need refused
//! before download; a failing middle step kept for `--resume`;
//! `--from-step`; features by flag and by default; an external result whose
//! recorded shell uninstalls run in reverse; a required agent step refused.

#![cfg(target_os = "linux")]

mod common;

use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::Output;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use common::UserScratch;
use serde_json::Value;
use sha2::{Digest, Sha256};

const KEY: &str = "org.example/stepped@1.0.0";
const WORK: &str = "cache/app-work/org.example.stepped@1.0.0";

/// Serve `body` on a loopback port; count the requests.
fn serve(body: Vec<u8>) -> (String, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let hits = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&hits);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut request = Vec::new();
            let mut buffer = [0u8; 1024];
            while !request.windows(4).any(|window| window == b"\r\n\r\n") {
                match stream.read(&mut buffer) {
                    Ok(0) | Err(_) => break,
                    Ok(read) => request.extend_from_slice(&buffer[..read]),
                }
            }
            counter.fetch_add(1, Ordering::SeqCst);
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes());
            let _ = stream.write_all(&body);
        }
    });
    (format!("http://{address}/dist/tool-src.tar.gz"), hits)
}

fn tar_gz(name: &str, body: &str) -> Vec<u8> {
    let encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    let mut tar = tar::Builder::new(encoder);
    let mut header = tar::Header::new_gnu();
    header.set_size(body.len() as u64);
    header.set_mode(0o644);
    header.set_cksum();
    tar.append_data(&mut header, name, body.as_bytes()).unwrap();
    tar.into_inner().unwrap().finish().unwrap()
}

fn sha(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

fn header(name: &str) -> String {
    format!(
        "[package]\nname = \"{name}\"\ngroup = \"org.example\"\nkind = \"app\"\nversion = \"1.0.0\"\n\n\
         [application]\nid = \"{name}\"\n\n[[installer_options]]\nid = \"main\"\nname = \"Main\"\n\
         platform = \"linux\"\nplatform_name = \"Linux\"\narch = \"{}\"\n",
        std::env::consts::ARCH
    )
}

struct Fixture {
    root: tempfile::TempDir,
    registry: PathBuf,
    log: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let registry = root.path().join("registry");
        let log = root.path().join("steps.log");
        Self {
            root,
            registry,
            log,
        }
    }

    fn package(&self, name: &str, body: &str) -> PathBuf {
        let package = self.registry.join(format!("org.example/{name}/v1.0.0"));
        fs::create_dir_all(&package).unwrap();
        fs::write(package.join("vibe.toml"), format!("{}{body}", header(name))).unwrap();
        package
    }

    fn vibe(&self, user: &UserScratch, args: &[&str]) -> Output {
        let mut command = user.vibe();
        command.current_dir(self.root.path()).args(args);
        // An agent posture of the caller would deliver the agent step
        // (PROP-064); these proofs run without one.
        for variable in [
            "HTTP_PROXY",
            "http_proxy",
            "ALL_PROXY",
            "all_proxy",
            "VIBE_AGENT_COMMAND",
            "VIBE_AGENT_ARGS",
            "VIBE_INVOKED_BY",
            // The step panel's own fallbacks (PROP-065 `#display`): these
            // proofs name the mode they mean.
            "VIBE_APP_LOG",
            "VIBE_APP_LOG_TAIL",
        ] {
            command.env_remove(variable);
        }
        command.output().unwrap()
    }

    fn app(&self, user: &UserScratch, verb: &[&str], package: &str, extra: &[&str]) -> Output {
        let registry = self.registry.to_str().unwrap();
        let mut args = verb.to_vec();
        args.extend_from_slice(&[package, "--registry", registry]);
        args.extend_from_slice(extra);
        self.vibe(user, &args)
    }

    fn log(&self) -> String {
        fs::read_to_string(&self.log).unwrap_or_default()
    }
}

fn ok(output: &Output) -> String {
    assert!(
        output.status.success(),
        "status={} stdout={} stderr={}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn failed(output: &Output) -> String {
    assert!(
        !output.status.success(),
        "unexpected success: {}",
        String::from_utf8_lossy(&output.stdout)
    );
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn json(output: &Output) -> Value {
    serde_json::from_str(&ok(output)).unwrap()
}

fn index(user: &UserScratch) -> Value {
    serde_json::from_slice(&fs::read(user.settings.join("applications/index.json")).unwrap())
        .unwrap()
}

/// The four-step owned option plus a finish step.
fn stepped(fixture: &Fixture, url: &str, url_sha: &str) -> PathBuf {
    let log = fixture.log.display();
    let package = fixture.package(
        "stepped",
        &format!(
            r#"
[[installer_options.features]]
id = "fixes"
name = "Agent fixes"

[[installer_options.features]]
id = "docs"
name = "Documentation"
default = true

[[installer_options.steps]]
id = "fetch"
title = "Fetch the sources"
kind = "sources"
needs = ["network"]
[[installer_options.steps.sources]]
name = "upstream"
url = "{url}"
sha256 = "{url_sha}"

[[installer_options.steps]]
id = "fix"
title = "Let an agent adapt the sources"
kind = "agent"
when = {{ feature = "fixes" }}
prompt = "Adapt $sources/upstream to this host"

[[installer_options.steps]]
id = "build"
title = "Build"
kind = "recipe"
interpreter = "posix_sh"
script = "build.sh"

[[installer_options.steps]]
id = "docs"
title = "Copy the documentation"
kind = "copy"
when = {{ feature = "docs" }}
from = "docs"
to = "share/doc"

[[installer_options.steps]]
id = "announce"
title = "Announce the root"
kind = "shell"
phase = "finish"
command = "echo \"$VIBE_APP_ROOT\" > root.txt && echo FINISH >> '{log}'"

[[installer_options.launchers]]
id = "main"
name = "Tool"
executable = "$app_bin/tool"
kind = "command"
default = true
"#
        ),
    );
    fs::write(
        package.join("build.sh"),
        format!(
            "set -e\necho RECIPE >> '{log}'\ntest ! -f \"$VIBE_PACKAGE/FAIL\" || exit 4\n\
             mkdir -p \"$VIBE_OUT/bin\"\n{{ echo '#!/bin/sh'; cat \"$VIBE_SOURCES/upstream/tool.sh.in\"; }} > \"$VIBE_OUT/bin/tool\"\n\
             chmod 755 \"$VIBE_OUT/bin/tool\"\n"
        ),
    )
    .unwrap();
    fs::create_dir_all(package.join("docs")).unwrap();
    fs::write(package.join("docs/readme.txt"), "read me").unwrap();
    package
}

#[test]
fn a_step_list_plans_installs_fails_resumes_and_restarts() {
    let tarball = tar_gz("tool.sh.in", "echo \"TOOL_RAN $*\"\n");
    let url_sha = sha(&tarball);
    let (url, hits) = serve(tarball);
    let fixture = Fixture::new();
    let package = stepped(&fixture, &url, &url_sha);
    let user = UserScratch::new();
    let name = "org.example/stepped";

    // plan: run / skip without downloading or running anything.
    let plan = json(&fixture.app(&user, &["app", "plan"], name, &["--json"]));
    assert_eq!(plan["protocol"], "vibe-app-plan/1");
    assert_eq!(plan["result"], "owned");
    let actions: Vec<(&str, &str)> = plan["steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|step| {
            (
                step["id"].as_str().unwrap(),
                step["action"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        actions,
        [
            ("fetch", "run"),
            ("fix", "skip"),
            ("build", "run"),
            ("docs", "run"),
            ("announce", "run")
        ]
    );
    assert_eq!(plan["features"][1]["chosen"], true);
    let text = ok(&fixture.app(&user, &["app", "plan"], name, &["--feature", "fixes"]));
    // A row per step; a skipped one is a dim `○` row whose reason is its
    // metadata (PROP-065 `#plan`, PROP-067 `#list`).
    assert!(
        text.contains("○ 2.  fix ") && text.contains("skipped: no agent configured"),
        "{text}"
    );
    assert!(text.contains("! no agent is configured"), "{text}");
    let only = ok(&fixture.app(&user, &["install", "-g"], name, &["--plan-only"]));
    // The columns are measured over the whole list: the number, the id,
    // the kind as wide as the widest, then the title.
    for row in [
        "  1.  fetch     (sources)         Fetch the sources",
        "○ 2.  fix       (agent)           Let an agent adapt the sources",
        "  5.  announce  (shell) [finish]  Announce the root",
    ] {
        assert!(only.contains(row), "{row:?} missing from {only}");
    }
    assert_eq!(hits.load(Ordering::SeqCst), 0, "planning downloads nothing");
    assert!(!user.settings.join("applications/index.json").exists());

    // describe: features and steps as declared.
    let described = json(&fixture.app(&user, &["app", "describe"], name, &["--json"]));
    assert_eq!(described["protocol"], "vibe-app-describe/1");
    let option = &described["options"][0];
    assert_eq!(option["form"], "steps");
    assert_eq!(option["features"][0]["id"], "fixes");
    assert_eq!(option["steps"][1]["kind"], "agent");
    assert_eq!(option["steps"][1]["when"][0]["feature"], "fixes");
    let steps_text = ok(&fixture.app(&user, &["app", "steps"], name, &[]));
    assert!(steps_text.contains("kind = \"copy\""), "{steps_text}");

    // A failing middle step keeps the work directory; the index is untouched.
    fs::write(package.join("FAIL"), "").unwrap();
    let error = failed(&fixture.app(&user, &["install", "-g"], name, &[]));
    assert!(error.contains("step `build` (recipe)"), "{error}");
    assert!(
        error.contains("kept for inspection") && error.contains("--resume"),
        "{error}"
    );
    assert!(error.contains("exited with code 4"), "{error}");
    let work = user.settings.join(WORK);
    let state: Value = serde_json::from_slice(&fs::read(work.join("steps.json")).unwrap()).unwrap();
    assert_eq!(state["protocol"], "vibe-app-steps/3");
    assert_eq!(state["steps"][0]["outcome"], "done");
    assert_eq!(state["steps"][1]["outcome"], "skipped");
    assert_eq!(state["steps"][2]["outcome"], "failed");
    assert!(work.join("sources/upstream/tool.sh.in").is_file());
    assert!(!user.settings.join("applications/index.json").exists());
    assert_eq!(hits.load(Ordering::SeqCst), 1);

    // --resume continues at `build` without fetching again.
    fs::remove_file(package.join("FAIL")).unwrap();
    let report = json(&fixture.app(&user, &["install", "-g"], name, &["--resume", "--json"]));
    assert_eq!(report["installation"], KEY);
    assert_eq!(report["selectedMode"], "steps");
    assert_eq!(hits.load(Ordering::SeqCst), 1, "a resume never re-fetches");
    assert_eq!(fixture.log(), "RECIPE\nRECIPE\nFINISH\n");
    assert!(!work.exists(), "success deletes the work directory");
    let payload = user
        .settings
        .join("opt/apps/stepped/org.example.stepped@1.0.0");
    assert_eq!(
        fs::read_to_string(payload.join("root.txt")).unwrap().trim(),
        payload.display().to_string(),
        "the finish step sees VIBE_APP_ROOT and runs in the payload"
    );
    assert_eq!(
        fs::read_to_string(payload.join("share/doc/readme.txt")).unwrap(),
        "read me"
    );
    let record = &index(&user)["installations"][KEY];
    assert_eq!(record["method"], "steps");
    assert_eq!(record["features"], serde_json::json!(["docs"]));
    let outcomes: Vec<&str> = record["steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|step| step["outcome"].as_str().unwrap())
        .collect();
    assert_eq!(outcomes, ["done", "skipped", "done", "done", "done"]);
    let ran = ok(&fixture.vibe(&user, &["app", "run", name, "main"]));
    assert!(ran.contains("TOOL_RAN"), "{ran}");

    // --resume without a kept work directory is a clear error.
    let error = failed(&fixture.app(&user, &["install", "-g"], name, &["--resume"]));
    assert!(error.contains("no kept work directory"), "{error}");

    // --from-step restarts at a named step; an unknown id is refused.
    fs::write(package.join("FAIL"), "").unwrap();
    let before = fixture.log();
    common::app_registry::assert_drift_noop(&user, || {
        fixture.app(&user, &["install", "-g"], name, &["--json"])
    });
    assert_eq!(fixture.log(), before);
    failed(&fixture.app(&user, &["install", "-g"], name, &["--refresh"]));
    let error = failed(&fixture.app(
        &user,
        &["install", "-g"],
        name,
        &["--refresh", "--from-step", "nope"],
    ));
    assert!(error.contains("names no step"), "{error}");
    fs::remove_file(package.join("FAIL")).unwrap();
    let before = fixture.log();
    ok(&fixture.app(&user, &["install", "-g"], name, &["--from-step", "fetch"]));
    assert_eq!(fixture.log(), format!("{before}RECIPE\nFINISH\n"));
    assert_eq!(
        hits.load(Ordering::SeqCst),
        1,
        "the verified source stays cached"
    );

    // Features by flag: without docs the copy step is skipped.
    ok(&fixture.app(&user, &["install", "-g"], name, &["--no-feature", "docs"]));
    assert!(!payload.join("share/doc").exists());
    let record = &index(&user)["installations"][KEY];
    assert!(record.get("features").is_none(), "no feature chosen");
    assert_eq!(record["steps"][3]["outcome"], "skipped");
    ok(&fixture.vibe(&user, &["uninstall", "-g", name]));
    assert!(!payload.exists());
}

/// A one-step owned option whose recipe prints forty lines, and fails on
/// `FAIL` in its package tree.
fn noisy(fixture: &Fixture) -> PathBuf {
    let log = fixture.log.display();
    let package = fixture.package(
        "noisy",
        "[[installer_options.steps]]\nid = \"build\"\ntitle = \"Build\"\nkind = \"recipe\"\n\
         interpreter = \"posix_sh\"\nscript = \"build.sh\"\n",
    );
    fs::write(
        package.join("build.sh"),
        format!(
            "set -e\ni=1\nwhile [ $i -le 40 ]; do echo \"NOISE line $i\"; i=$((i+1)); done\n\
             echo RECIPE >> '{log}'\ntest ! -f \"$VIBE_PACKAGE/FAIL\" || exit 5\n\
             mkdir -p \"$VIBE_OUT/bin\"\necho ok > \"$VIBE_OUT/bin/tool\"\n"
        ),
    )
    .unwrap();
    package
}

/// The `● build · log <path>` line `--log quiet` prints instead of child
/// output.
fn named_log(stderr: &str) -> PathBuf {
    let line = stderr
        .lines()
        .find(|line| line.starts_with("● build · log "))
        .unwrap_or_else(|| panic!("no step log named in {stderr}"));
    PathBuf::from(line.trim_start_matches("● build · log "))
}

#[test]
fn the_log_mode_decides_what_child_output_reaches_the_terminal() {
    let fixture = Fixture::new();
    let package = noisy(&fixture);
    let user = UserScratch::new();
    let name = "org.example/noisy";

    // --log quiet: the log path instead of the output, and the log keeps it.
    let quiet = fixture.app(&user, &["install", "-g"], name, &["--log", "quiet"]);
    let stdout = ok(&quiet);
    let stderr = String::from_utf8_lossy(&quiet.stderr).into_owned();
    assert!(!stdout.contains("NOISE"), "{stdout}");
    assert!(!stderr.contains("NOISE"), "{stderr}");
    let log = named_log(&stderr);
    let kept = fs::read_to_string(&log).unwrap();
    assert!(
        kept.contains("NOISE line 1\n") && kept.contains("NOISE line 40\n"),
        "{kept}"
    );

    // A fold of zero lines is a valid request.
    ok(&fixture.app(&user, &["install", "-g"], name, &["--log-tail", "0"]));

    // The same mode from the environment, when no flag names one.
    let mut command = user.vibe();
    command
        .current_dir(fixture.root.path())
        .env("VIBE_APP_LOG", "quiet")
        .env("VIBE_APP_LOG_TAIL", "2")
        .args([
            "install",
            "-g",
            name,
            "--registry",
            fixture.registry.to_str().unwrap(),
        ]);
    let from_env = command.output().unwrap();
    let text = String::from_utf8_lossy(&from_env.stderr).into_owned();
    assert!(from_env.status.success(), "{text}");
    assert!(!text.contains("NOISE"), "{text}");
    assert!(text.contains("● build · log "), "{text}");

    // --log live keeps today's stream.
    let live = fixture.app(&user, &["install", "-g"], name, &["--log", "live"]);
    assert!(ok(&live).contains("NOISE line 40"), "live streams output");

    // A failing step shows its log tail before the error names the step.
    fs::write(package.join("FAIL"), "").unwrap();
    let before = fixture.log();
    common::app_registry::assert_drift_noop(&user, || {
        fixture.app(&user, &["install", "-g"], name, &["--json"])
    });
    assert_eq!(fixture.log(), before);
    let failure = fixture.app(
        &user,
        &["install", "-g"],
        name,
        &["--refresh", "--log", "quiet"],
    );
    let error = failed(&failure);
    let log = named_log(&error);
    assert!(
        error.contains("✗ build  Build · ") && error.contains(" · exit 5 · log "),
        "{error}"
    );
    assert!(error.contains("NOISE line 40"), "{error}");
    assert!(!error.contains("NOISE line 1\n"), "only the tail: {error}");
    assert!(error.contains("step `build` (recipe)"), "{error}");
    assert!(error.contains("--resume"), "{error}");
    // The trailer is the last block and names the run record in full.
    let run = log.ancestors().nth(3).unwrap().display().to_string();
    assert!(
        error.contains("✻ failed at build · 1 step · ") && error.contains(&run),
        "{error}"
    );

    // --json keeps its one envelope and says nothing of the tail.
    let envelope = fixture.app(&user, &["install", "-g"], name, &["--refresh", "--json"]);
    let json_error = failed(&envelope);
    assert!(!json_error.contains("✗ build"), "{json_error}");
    assert!(json_error.contains("step_failed"), "{json_error}");

    // An unnamed mode is refused by the argument parser.
    let refused = fixture.app(&user, &["install", "-g"], name, &["--log", "nope"]);
    assert_eq!(refused.status.code(), Some(2), "{}", failed(&refused));
    assert!(failed(&refused).contains("--log"), "{}", failed(&refused));
}

#[test]
fn an_unmet_command_need_is_refused_before_any_download() {
    let (url, hits) = serve(b"never served".to_vec());
    let fixture = Fixture::new();
    fixture.package(
        "needy",
        &format!(
            "[[installer_options.steps]]\nid = \"fetch\"\ntitle = \"Fetch\"\nkind = \"sources\"\n\
             [[installer_options.steps.sources]]\nname = \"up\"\nurl = \"{url}\"\nsha256 = \"{}\"\n\
             [[installer_options.steps]]\nid = \"build\"\ntitle = \"Build\"\nkind = \"recipe\"\nscript = \"b.sh\"\n\
             needs = [\"command:vibe-surely-absent-tool\"]\n",
            sha(b"never served")
        ),
    );
    let user = UserScratch::new();
    let error = failed(&fixture.app(&user, &["install", "-g"], "org.example/needy", &[]));
    assert!(error.contains("step `build`"), "{error}");
    assert!(error.contains("command:vibe-surely-absent-tool"), "{error}");
    assert_eq!(hits.load(Ordering::SeqCst), 0);
    assert!(!user.settings.join("cache/app-work").exists());
    assert!(!user.settings.join("applications/index.json").exists());
}

/// An operator's explicit pre-effect choice is not ordinary missing-command refusal.
#[test]
fn a_missing_command_can_be_deferred_without_installation_and_retried_fresh() {
    let archive = tar_gz("readme", "synthetic npm package input");
    let digest = sha(&archive);
    let (url, hits) = serve(archive);
    let fixture = Fixture::new();
    let package = fixture.package(
        "deferred",
        &format!(
            "[[installer_options.steps]]\nid='fetch'\ntitle='Fetch'\nkind='sources'\n\
             [[installer_options.steps.sources]]\nname='up'\nurl='{url}'\nsha256='{}'\n\
             [[installer_options.steps]]\nid='copy'\ntitle='Copy'\nkind='copy'\nfrom='payload'\n\
             needs=['command:vibe-fixture-npm']\n\
             [[installer_options.launchers]]\nid='main'\nname='Deferred'\nexecutable='$app_bin/deferred'\nkind='command'\ndefault=true\n\
             [[installer_options.public_commands]]\nname='deferred-fixture'\nlauncher='main'\n",
            digest
        ),
    );
    // A valid runtime binding must not cause even metadata acquisition on defer.
    let manifest = package.join("vibe.toml");
    let original = fs::read_to_string(&manifest).unwrap();
    fs::write(&manifest, original.replace(
        "[[installer_options.steps]]\nid='fetch'",
        "[installer_options.npm_runtime]\nstep='fetch'\ninput='up'\npackage='@qwen-code/qwen-code'\nversion='0.28.0'\nnode_range='>=22.0.0'\n[[installer_options.steps]]\nid='fetch'",
    )).unwrap();
    let user = UserScratch::new();
    let output = fixture.app(
        &user,
        &["install", "-g"],
        "org.example/deferred",
        &[
            "--on-missing-command=defer",
            "--json",
            "--unattended",
            "--write-version-file=.deferred-version",
        ],
    );
    assert_eq!(output.status.code(), Some(2), "{}", failed(&output));
    let (_, envelope) = common::fake_agent::refused(&output);
    assert_eq!(envelope["code"], "prerequisite_deferred", "{envelope}");
    assert_eq!(envelope["step"], "copy");
    assert_eq!(hits.load(Ordering::SeqCst), 0);
    assert!(!user.settings.join("cache/app-work").exists());
    assert!(!user.settings.join("applications/index.json").exists());
    assert!(!user.settings.join("opt/bin/deferred-fixture").exists());
    assert!(!fixture.root.path().join(".deferred-version").exists());
    // A later invocation supplies the command. No saved decision or resume job exists.
    // The exact same selected manifest can now proceed without a saved answer.
    let payload = package.join("payload/bin");
    fs::create_dir_all(&payload).unwrap();
    fs::write(payload.join("deferred"), "payload").unwrap();
    let bin = fixture.root.path().join("tools");
    fs::create_dir_all(&bin).unwrap();
    fs::write(bin.join("vibe-fixture-npm"), "#!/bin/sh\nexit 0\n").unwrap();
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(
        bin.join("vibe-fixture-npm"),
        fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    let mut command = user.vibe();
    let path = std::env::join_paths(std::iter::once(bin).chain(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    )))
    .unwrap();
    command
        .current_dir(fixture.root.path())
        .env("PATH", path)
        .args([
            "install",
            "-g",
            "org.example/deferred",
            "--registry",
            fixture.registry.to_str().unwrap(),
            "--on-missing-command=defer",
            "--json",
            "--unattended",
        ]);
    ok(&command.output().unwrap());
    assert_eq!(hits.load(Ordering::SeqCst), 1);
    assert_eq!(
        index(&user)["installations"]["org.example/deferred@1.0.0"]["option"],
        "main"
    );
}

#[test]
fn defer_does_not_relabel_noncommand_or_selection_refusals() {
    let fixture = Fixture::new();
    fixture.package("terminal", "[[installer_options.steps]]\nid='copy'\ntitle='Copy'\nkind='copy'\nfrom='vibe.toml'\nneeds=['terminal']\n");
    let user = UserScratch::new();
    for (extra, code) in [
        (
            vec!["--on-missing-command=defer", "--json", "--unattended"],
            "need_unmet",
        ),
        (
            vec![
                "--on-missing-command=defer",
                "--json",
                "--unattended",
                "--installer=unknown",
            ],
            "no_option",
        ),
    ] {
        let output = fixture.app(&user, &["install", "-g"], "org.example/terminal", &extra);
        assert_eq!(output.status.code(), Some(2), "{}", failed(&output));
        let (_, envelope) = common::fake_agent::refused(&output);
        assert_eq!(envelope["code"], code, "{envelope}");
        assert!(!user.settings.join("applications/index.json").exists());
    }
}

#[test]
fn deferred_reinstall_preserves_existing_receipt_payload_and_foreign_command() {
    let fixture = Fixture::new();
    let package = fixture.package(
        "protected",
        "[[installer_options.steps]]\nid='copy'\ntitle='Copy'\nkind='copy'\nfrom='payload'\n",
    );
    fs::create_dir_all(package.join("payload")).unwrap();
    fs::write(package.join("payload/keep"), "accepted payload").unwrap();
    let user = UserScratch::new();
    ok(&fixture.app(
        &user,
        &["install", "-g"],
        "org.example/protected",
        &["--json", "--unattended"],
    ));
    let index_path = user.settings.join("applications/index.json");
    let before = fs::read(&index_path).unwrap();
    let foreign = user.settings.join("opt/bin/foreign");
    fs::create_dir_all(foreign.parent().unwrap()).unwrap();
    fs::write(&foreign, "foreign command").unwrap();
    let manifest = package.join("vibe.toml");
    let original = fs::read_to_string(&manifest).unwrap();
    fs::write(
        &manifest,
        format!("{original}needs=['command:vibe-fixture-missing']\n"),
    )
    .unwrap();
    let mut args = vec![
        "--on-missing-command=defer",
        "--json",
        "--unattended",
        "--force",
    ];
    common::app_registry::assert_drift_noop(&user, || {
        fixture.app(&user, &["install", "-g"], "org.example/protected", &args)
    });
    args.push("--refresh");
    let output = fixture.app(&user, &["install", "-g"], "org.example/protected", &args);
    assert_eq!(output.status.code(), Some(2), "{}", failed(&output));
    let (_, envelope) = common::fake_agent::refused(&output);
    assert_eq!(envelope["code"], "prerequisite_deferred");
    assert_eq!(fs::read(index_path).unwrap(), before);
    assert_eq!(fs::read_to_string(&foreign).unwrap(), "foreign command");
    let directory = index(&user)["installations"]["org.example/protected@1.0.0"]["directory"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(
        fs::read_to_string(user.settings.join("opt").join(directory).join("keep")).unwrap(),
        "accepted payload"
    );
}

#[test]
fn defer_stays_out_of_dependency_and_plan_only_failures_and_standalone_options() {
    let fixture = Fixture::new();
    let child = fixture.package("child-need", "[[installer_options.steps]]\nid='copy'\ntitle='Copy'\nkind='copy'\nfrom='vibe.toml'\nneeds=['command:vibe-child-absent']\n");
    assert!(child.is_dir());
    fixture.package("parent-need", "requires=['org.example/child-need@1']\n[[installer_options.steps]]\nid='copy'\ntitle='Copy'\nkind='copy'\nfrom='vibe.toml'\n");
    let user = UserScratch::new();
    let output = fixture.app(
        &user,
        &["install", "-g"],
        "org.example/parent-need",
        &["--on-missing-command=defer", "--json", "--unattended"],
    );
    assert_eq!(output.status.code(), Some(2), "{}", failed(&output));
    let (_, envelope) = common::fake_agent::refused(&output);
    assert_eq!(envelope["code"], "need_unmet", "{envelope}");
    assert!(!user.settings.join("applications/index.json").exists());
    let output = fixture.app(
        &user,
        &["install", "-g"],
        "org.example/child-need",
        &[
            "--on-missing-command=defer",
            "--plan-only",
            "--json",
            "--unattended",
        ],
    );
    assert_eq!(output.status.code(), Some(2), "{}", failed(&output));
    let (_, envelope) = common::fake_agent::refused(&output);
    assert_eq!(envelope["code"], "need_unmet");
    fixture.package(
        "standalone",
        "[[installer_options.steps]]\nid='copy'\ntitle='Copy'\nkind='copy'\nfrom='vibe.toml'\nto='manifest-copy'\n",
    );
    ok(&fixture.app(
        &user,
        &["install", "-g"],
        "org.example/standalone",
        &["--on-missing-command=defer", "--json", "--unattended"],
    ));
    assert!(
        index(&user)["installations"]
            .get("org.example/standalone@1.0.0")
            .is_some()
    );
}

#[test]
fn external_steps_record_uninstalls_that_run_in_reverse() {
    let fixture = Fixture::new();
    let root = fixture.root.path().join("external-root");
    let log = fixture.log.display();
    fixture.package(
        "outside",
        &format!(
            "result = {{ external = \"{root}\" }}\n\
             [[installer_options.steps]]\nid = \"one\"\ntitle = \"One\"\nkind = \"shell\"\n\
             command = \"mkdir -p '{root}' && echo one >> '{log}'\"\nuninstall = \"echo undo-one >> '{log}'\"\n\
             [[installer_options.steps]]\nid = \"two\"\ntitle = \"Two\"\nkind = \"shell\"\n\
             command = \"echo two >> '{log}'\"\nuninstall = \"echo undo-two >> '{log}'\"\n",
            root = root.display()
        ),
    );
    let user = UserScratch::new();
    let report = json(&fixture.app(
        &user,
        &["install", "-g"],
        "org.example/outside",
        &["--json"],
    ));
    assert_eq!(report["appRoot"], root.display().to_string());
    let record = &index(&user)["installations"]["org.example/outside@1.0.0"];
    assert_eq!(record["appRoot"], root.display().to_string());
    assert_eq!(
        record["steps"][1]["uninstall"],
        format!("echo undo-two >> '{log}'")
    );
    assert_eq!(record["commands"], serde_json::json!({}));
    ok(&fixture.vibe(&user, &["uninstall", "-g", "org.example/outside"]));
    assert_eq!(fixture.log(), "one\ntwo\nundo-two\nundo-one\n");
    assert!(root.is_dir(), "an external root is never deleted");
}

#[test]
fn a_required_agent_step_is_refused_and_a_method_form_describes_its_sugar_steps() {
    let fixture = Fixture::new();
    fixture.package(
        "agentic",
        "[[installer_options.steps]]\nid = \"port\"\ntitle = \"Port\"\nkind = \"agent\"\n\
         description = \"upstream builds only after an agent ports it\"\nprompt = \"Port it\"\nrequired = true\n\
         [[installer_options.steps]]\nid = \"docs\"\ntitle = \"Docs\"\nkind = \"copy\"\nfrom = \"vibe.toml\"\nto = \"x\"\n",
    );
    let user = UserScratch::new();
    let error = failed(&fixture.app(&user, &["install", "-g"], "org.example/agentic", &[]));
    assert!(
        error.contains("required but no agent is configured"),
        "{error}"
    );
    assert!(
        error.contains("upstream builds only after an agent ports it"),
        "{error}"
    );
    assert!(!user.settings.join("applications/index.json").exists());

    fixture.package(
        "zipped",
        "pre_install = \"true\"\n[installer_options.installation]\ntype = \"zip\"\nsource = \"tool.zip\"\n\
         sha256 = \"0000000000000000000000000000000000000000000000000000000000000000\"\n",
    );
    let described = json(&fixture.app(
        &user,
        &["app", "describe"],
        "org.example/zipped",
        &["--json"],
    ));
    let option = &described["options"][0];
    assert_eq!(option["form"], "installation");
    let kinds: Vec<(&str, &str)> = option["steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|step| (step["id"].as_str().unwrap(), step["kind"].as_str().unwrap()))
        .collect();
    assert_eq!(kinds, [("pre_install", "shell"), ("archive", "archive")]);
    assert_eq!(option["steps"][0]["hook"], "pre_install");
}

#[test]
fn keep_work_keeps_the_work_directory_for_a_later_from_step_and_app_work_cleans_it() {
    let tarball = tar_gz("tool.sh.in", "echo \"TOOL_RAN $*\"\n");
    let url_sha = sha(&tarball);
    let (url, hits) = serve(tarball);
    let fixture = Fixture::new();
    stepped(&fixture, &url, &url_sha);
    let user = UserScratch::new();
    let name = "org.example/stepped";
    let work = user.settings.join(WORK);

    // Without the flag a successful install still deletes the directory.
    ok(&fixture.app(&user, &["install", "-g"], name, &[]));
    assert!(!work.exists(), "success deletes the work directory");
    assert_eq!(hits.load(Ordering::SeqCst), 1);

    // --keep-work keeps it with every step done, and says so.
    let report = json(&fixture.app(&user, &["install", "-g"], name, &["--keep-work", "--json"]));
    assert_eq!(report["work"], work.display().to_string());
    let text = ok(&fixture.app(&user, &["install", "-g"], name, &["--keep-work"]));
    assert!(
        text.contains(&format!("work directory kept {}", work.display())),
        "{text}"
    );
    let state: Value = serde_json::from_slice(&fs::read(work.join("steps.json")).unwrap()).unwrap();
    let outcomes: Vec<&str> = state["steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|step| step["outcome"].as_str().unwrap())
        .collect();
    assert_eq!(outcomes, ["done", "skipped", "done", "done", "done"]);

    // `app work --json` lists it as a directory kept after success.
    let listing = json(&fixture.vibe(&user, &["app", "work", "-g", "--json"]));
    assert_eq!(listing["protocol"], "vibe-app-work/1");
    assert_eq!(
        listing["home"],
        user.settings.join("cache/app-work").display().to_string()
    );
    let entry = &listing["entries"][0];
    assert_eq!(entry["key"], KEY);
    assert_eq!(entry["state"], "done");
    assert_eq!(entry["path"], work.display().to_string());
    assert!(entry["bytes"].as_u64().unwrap() > 0, "{entry}");
    assert!(entry["parts"]["sources"].as_u64().unwrap() > 0, "{entry}");
    assert!(
        entry.get("step").is_none(),
        "a done directory names no step"
    );

    // --from-step reruns only from `build` inside the kept tree.
    let before = fixture.log();
    ok(&fixture.app(
        &user,
        &["install", "-g"],
        name,
        &["--from-step", "build", "--keep-work"],
    ));
    assert_eq!(fixture.log(), format!("{before}RECIPE\nFINISH\n"));
    assert_eq!(
        hits.load(Ordering::SeqCst),
        1,
        "a restart inside the kept tree never re-fetches"
    );
    assert!(work.join("sources/upstream/tool.sh.in").is_file());
    assert!(work.join("steps.json").is_file(), "the directory is kept");

    // --resume has nothing to continue when every step is done.
    let error = failed(&fixture.app(&user, &["install", "-g"], name, &["--resume"]));
    assert!(error.contains("has already run"), "{error}");
    assert!(error.contains("--from-step"), "{error}");

    // A fresh run replaces the kept directory and says so first.
    let stderr = String::from_utf8_lossy(&fixture.app(&user, &["install", "-g"], name, &[]).stderr)
        .into_owned();
    assert!(
        stderr.contains(&format!("replacing kept work directory {}", work.display())),
        "{stderr}"
    );
    assert!(!work.exists(), "the fresh run deleted it again");

    // The text listing names the key; a clean removes the directory only.
    ok(&fixture.app(&user, &["install", "-g"], name, &["--keep-work"]));
    let listed = ok(&fixture.vibe(&user, &["app", "work", "-g"]));
    assert!(listed.contains(KEY), "{listed}");
    assert!(
        listed.contains(&format!("{KEY}  done; operation ")) && listed.contains("(complete)"),
        "{listed}"
    );
    let cleaned = ok(&fixture.vibe(&user, &["app", "work", "-g", name, "--clean"]));
    assert!(
        cleaned.contains(&format!("removed {}", work.display())) && cleaned.contains("freed "),
        "{cleaned}"
    );
    assert!(!work.exists());
    assert!(
        user.settings.join("cache/app-runs").is_dir(),
        "a clean keeps the run records"
    );
    assert!(
        user.settings.join("cache/app-sources").is_dir(),
        "a clean keeps the download cache"
    );
    let empty = ok(&fixture.vibe(&user, &["app", "work", "-g"]));
    assert!(
        empty.contains(&format!(
            "no kept work directories in {}",
            user.settings.join("cache/app-work").display()
        )),
        "{empty}"
    );

    // `--clean` needs a package or `--all`; an absent package is refused.
    let usage = fixture.vibe(&user, &["app", "work", "-g", "--clean"]);
    assert_eq!(usage.status.code(), Some(2), "{}", failed(&usage));
    let absent = fixture.vibe(&user, &["app", "work", "-g", "org.example/absent"]);
    assert_eq!(absent.status.code(), Some(2));
    assert!(
        failed(&absent).contains("no kept work directory"),
        "{}",
        failed(&absent)
    );
    let json_error = fixture.vibe(
        &user,
        &["app", "work", "-g", "org.example/absent", "--json"],
    );
    assert!(
        String::from_utf8_lossy(&json_error.stderr).contains("work_missing")
            || String::from_utf8_lossy(&json_error.stdout).contains("work_missing"),
        "stdout={} stderr={}",
        String::from_utf8_lossy(&json_error.stdout),
        String::from_utf8_lossy(&json_error.stderr)
    );

    // --clean --all empties the home.
    ok(&fixture.app(&user, &["install", "-g"], name, &["--keep-work"]));
    assert!(work.exists());
    ok(&fixture.vibe(&user, &["app", "work", "-g", "--clean", "--all"]));
    assert!(!work.exists());
}
