//! Release witnesses for the installed loaderless entry. The current CLI installs the
//! package; it does not stand in for either historical workflow executable.
use serde_json::Value;
use std::{
    collections::BTreeMap,
    fs,
    io::{Write, stderr},
    path::{Path, PathBuf},
    process::{Command, Output},
};
use vibe_workflow::state::{session_id, sha256};

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-094#VIBESDD-1015-SURFACE");
const STOCK: &str = "04a7a88ee48c460d3547cbfea075ed0f06b4e653";
const WAVE1: &str = "b6fa3ce32f01d49ab80a51b7ab9dbacde3b453fb";
const TRACKS: [&str; 5] = ["bridge", "upgrade", "deslop", "import", "adopt"];
const SLOT: &str = "vibevm/vibedeps/org.vibevm.world.vibesdd/1.0.15";
const SEALED_HASH: &str = "sha256:aef450c0c7ccd0c1daa6a4c099bcf644849c469b9b41b81dbd2324eb1e545330";
const DRIVER: &str = "bootstrap/workflow-driver.sh";
const GUIDE: &str = "bootstrap/workflow-driver.md";
const DISPATCH: &str = "bash vibevm/vibedeps/org.vibevm.world.vibesdd/1.0.15/bootstrap/workflow-driver.sh bridge bridge-first";

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}
fn ok(cmd: &mut Command) -> String {
    let o = cmd.output().unwrap();
    assert!(
        o.status.success(),
        "{cmd:?}: {}",
        String::from_utf8_lossy(&o.stderr)
    );
    String::from_utf8(o.stdout).unwrap()
}
fn build(oid: &str, dest: &Path) -> PathBuf {
    assert!(oid.len() == 40 && oid.bytes().all(|c| c.is_ascii_hexdigit()));
    let git = || {
        let mut c = Command::new("git");
        c.current_dir(repo());
        c
    };
    assert_eq!(
        ok(git().args(["rev-parse", &format!("{oid}^{{commit}}")])).trim(),
        oid
    );
    let tmp = tempfile::tempdir().unwrap();
    let archive = tmp.path().join("source.tar");
    ok(git()
        .args(["archive", "--format=tar", "-o"])
        .arg(&archive)
        .arg(oid));
    let src = tmp.path().join("source");
    fs::create_dir(&src).unwrap();
    ok(Command::new("tar")
        .arg("-xf")
        .arg(archive)
        .arg("-C")
        .arg(&src));
    let target = tmp.path().join("target");
    ok(Command::new(env!("CARGO"))
        .current_dir(src)
        .env("CARGO_TARGET_DIR", &target)
        .env("CARGO_INCREMENTAL", "0")
        .env("CARGO_PROFILE_DEV_DEBUG", "0")
        .args(["build", "--locked", "-p", "vibe-cli", "--bin", "vibe"]));
    let bin = dest.join(format!("vibe-{oid}{}", std::env::consts::EXE_SUFFIX));
    fs::copy(
        target.join(format!("debug/vibe{}", std::env::consts::EXE_SUFFIX)),
        &bin,
    )
    .unwrap();
    let version = ok(Command::new(&bin).arg("--version"));
    if oid == STOCK {
        assert_eq!(
            version.split_whitespace().nth(1),
            Some("1.0.14"),
            "{version}"
        );
    }
    writeln!(
        stderr().lock(),
        "workflow executable source={oid} sha256={} version={}",
        sha256(&fs::read(&bin).unwrap()),
        version.trim()
    )
    .unwrap();
    bin
}

fn isolated(exe: impl AsRef<std::ffi::OsStr>, cwd: &Path, home: &Path) -> Command {
    let mut c = Command::new(exe);
    c.current_dir(cwd)
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("VIBE_SETTINGS", home.join("settings"))
        .env("VIBE_REGISTRY_CACHE", home.join("registries"))
        .env("VIBEVM_SEARCH_CACHE_DIR", home.join("search"))
        .env("VIBE_NO_DEFAULT_REGISTRY", "1")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", home.join("no-global-config"));
    c
}
struct Consumer {
    _temp: tempfile::TempDir,
    root: PathBuf,
    home: PathBuf,
}
impl Consumer {
    fn new(xml: bool, fixture: Option<&Path>) -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        fs::create_dir(&home).unwrap();
        let root = tmp.path().join("demo");
        let reg = repo().join("vibevm/vibepacks");
        let cli = env!("CARGO_BIN_EXE_vibe");
        if let Some(source) = fixture {
            // Wave 3 supplies committed, enrolled consumers with the prerequisites
            // for each specific recipe. Never run the helper in the originals.
            ok(isolated("git", tmp.path(), &home)
                .args(["clone", "--local", "--no-hardlinks"])
                .arg(source)
                .arg(&root));
        } else {
            ok(isolated(cli, tmp.path(), &home)
                .args([
                    "--offline",
                    "init",
                    "demo",
                    "--group",
                    "org.fixture",
                    "--from-flow",
                    "org.vibevm.world/vibesdd@=1.0.15",
                    "--registry",
                ])
                .arg(&reg));
            // Historical engines reject unknown project fields. Keep the enrolled
            // consumer in the Wave 1 dialect for both README formats.
            let manifest = root.join("vibe.toml");
            let mut m: toml::Table = fs::read_to_string(&manifest).unwrap().parse().unwrap();
            let project = m["project"].as_table_mut().unwrap();
            for field in ["process_mode", "epoch", "format", "license"] {
                project.remove(field);
            }
            if xml {
                project.insert("spec_format".into(), "xml".into());
            }
            fs::write(manifest, toml::to_string(&m).unwrap()).unwrap();
        }
        ok(isolated(cli, &root, &home)
            .args(["--offline", "install", "--assume-yes", "--registry"])
            .arg(&reg));
        let slot = root.join(SLOT);
        let readme = fs::read_to_string(if slot.join("README.xml").exists() {
            slot.join("README.xml")
        } else {
            slot.join("README.md")
        })
        .unwrap();
        assert!(readme.contains(&format!("]({GUIDE})")));
        assert!(
            fs::read_to_string(slot.join(GUIDE))
                .unwrap()
                .lines()
                .any(|l| l == DISPATCH)
        );
        assert_eq!(
            fs::read(slot.join(DRIVER)).unwrap(),
            fs::read(reg.join("org.vibevm.world/vibesdd/v1.0.15").join(DRIVER)).unwrap()
        );
        if fixture.is_none() {
            let git = || isolated("git", &root, &home);
            ok(git().args(["init", "-q"]));
            ok(git().args(["add", "--", "vibe.toml", "vibe.lock", "vibevm/vibespecs"]));
            ok(git().args([
                "-c",
                "commit.gpgsign=false",
                "-c",
                "user.name=Fixture",
                "-c",
                "user.email=test@example.invalid",
                "commit",
                "-qm",
                "consumer",
            ]));
        }
        let lock: toml::Table = fs::read_to_string(root.join("vibe.lock"))
            .unwrap()
            .parse()
            .unwrap();
        let enrollment = lock["package"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| {
                p["name"].as_str() == Some("vibesdd")
                    && p["group"].as_str() == Some("org.vibevm.world")
            })
            .unwrap();
        assert_eq!(enrollment["version"].as_str(), Some("1.0.15"));
        assert_eq!(enrollment["content_hash"].as_str(), Some(SEALED_HASH));
        Self {
            _temp: tmp,
            root,
            home,
        }
    }
    fn dispatch(&self, bin: &Path, track: &str, key: &str) -> Output {
        isolated("bash", &self.root, &self.home)
            .arg(self.root.join(SLOT).join(DRIVER))
            .args([track, key])
            .env("VIBE_BIN", bin)
            .output()
            .unwrap()
    }
    fn tree(&self) -> BTreeMap<PathBuf, Option<Vec<u8>>> {
        let mut files = BTreeMap::new();
        for name in [
            ".vibe/workflows",
            ".vibe/workflow-local",
            "vibevm/workflows",
        ] {
            let dir = self.root.join(name);
            if dir.exists() {
                for e in walkdir::WalkDir::new(dir) {
                    let e = e.unwrap();
                    let file = e.file_type().is_file().then(|| fs::read(e.path()).unwrap());
                    files.insert(e.path().to_owned(), file);
                }
            }
        }
        files
    }
    fn committed(&self, track: &str, key: &str, out: &Output) {
        assert!(out.status.success(), "{out:?}");
        let id = session_id(key).unwrap();
        let store = self.root.join(".vibe/workflows");
        assert_eq!(fs::read_dir(&store).unwrap().count(), 1);
        let dir = store.join(&id);
        let commit: Value =
            serde_json::from_slice(&fs::read(dir.join("commit.json")).unwrap()).unwrap();
        assert_eq!(commit["generation"], 1);
        let wf: toml::Table = fs::read_to_string(dir.join("generations/1/workflow.toml"))
            .unwrap()
            .parse()
            .unwrap();
        assert_eq!(wf["track"].as_str(), Some(track));
        assert_eq!(wf["session_id"].as_str(), Some(id.as_str()));
        let response = &commit["last_response"];
        let prompt = response["decision_sheet"]
            .as_str()
            .or_else(|| response["prompt"]["body"].as_str())
            .unwrap();
        assert!(!prompt.is_empty() && String::from_utf8_lossy(&out.stdout).contains(prompt));
    }
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-094#VIBESDD-1015-SURFACE")]
fn capability_checked_bootstrap() {
    let tmp = tempfile::tempdir().unwrap();
    for oid in [STOCK, WAVE1] {
        let bin = build(oid, tmp.path());
        for (i, track) in TRACKS.into_iter().enumerate() {
            // Both native README formats actually dispatch bridge.
            for xml in [false, true] {
                if track != "bridge" && xml != i.is_multiple_of(2) {
                    continue;
                }
                let c = Consumer::new(xml, None);
                assert!(c.tree().is_empty());
                let key = format!("{track}-first");
                let out = c.dispatch(&bin, track, &key);
                if oid == WAVE1 && track == "bridge" {
                    c.committed(track, &key, &out);
                } else {
                    assert!(!out.status.success(), "{out:?}");
                    let err = String::from_utf8(out.stderr).unwrap();
                    if oid == STOCK {
                        assert!(
                            err.contains("Unsupported workflow verb: start; use a capable binary."),
                            "{err}"
                        );
                    } else {
                        assert!(
                            err.contains("WF-UNSUPPORTED-TRACK")
                                && err.contains(&format!("workflow start --track {track}")),
                            "{err}"
                        );
                    }
                    assert!(c.tree().is_empty(), "{track} allocated workflow state");
                }
            }
        }
    }
}

// Check invocation order separately: a real idempotent start alone cannot tell
// whether the helper called start twice. This recorder is not a release witness.
#[cfg(unix)]
#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-094#VIBESDD-1015-SURFACE")]
fn driver_stops_at_the_first_error() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let bin = tmp.path().join("vibe with spaces");
    fs::write(
        &bin,
        r#"#!/bin/sh
printf '%s\n' "$*" >>calls
case "$*" in
  "workflow $MISSING --help") exit 2;;
  '--json workflow start --track bridge --creation-key bridge-first') printf '%s\n' "$START";;
esac
"#,
    )
    .unwrap();
    fs::set_permissions(&bin, fs::Permissions::from_mode(0o700)).unwrap();
    let help =
        ["start", "status", "next", "decide", "diagnose"].map(|v| format!("workflow {v} --help"));
    let dispatch =
        |args: &[&str], missing: &str, start: &str, expected: &[String], success: bool| {
            let log = tmp.path().join("calls");
            fs::write(&log, "").unwrap();
            let out = Command::new("bash")
                .current_dir(tmp.path())
                .arg(
                    repo()
                        .join("vibevm/vibepacks/org.vibevm.world/vibesdd/v1.0.15")
                        .join(DRIVER),
                )
                .args(args)
                .env("VIBE_BIN", &bin)
                .env("MISSING", missing)
                .env("START", start)
                .output()
                .unwrap();
            assert_eq!(out.status.success(), success, "{out:?}");
            assert!(fs::read_to_string(log).unwrap().lines().eq(expected.iter()));
            if !missing.is_empty() {
                assert_eq!(
                    String::from_utf8(out.stderr).unwrap().trim(),
                    format!("Unsupported workflow verb: {missing}; use a capable binary.")
                );
            }
        };
    let args = ["bridge", "bridge-first"];
    for invalid in [
        &[][..],
        &["bridge", ""],
        &["other", "key"],
        &["bridge", "key", "extra"],
    ] {
        dispatch(invalid, "", "", &[], false);
    }
    for (i, verb) in ["start", "status", "next", "decide", "diagnose"]
        .iter()
        .enumerate()
    {
        dispatch(&args, verb, "", &help[..=i], false);
    }
    let mut calls = help.to_vec();
    calls.extend(
        [
            "workflow diagnose",
            "--json workflow start --track bridge --creation-key bridge-first",
        ]
        .map(String::from),
    );
    for bad in [
        "not JSON",
        "{}",
        r#"{"session_id":null}"#,
        r#"{"session_id":""}"#,
    ] {
        dispatch(&args, "", bad, &calls, false);
    }
    calls.extend(
        [
            "workflow status --session issued",
            "workflow next --session issued",
        ]
        .map(String::from),
    );
    dispatch(&args, "", r#"{"session_id":"issued"}"#, &calls, true);
}

#[test]
#[ignore = "Wave 3 closeout: set VIBE_FULL_ENGINE_OID and VIBE_FULL_TRACK_FIXTURES (one committed consumer per track)"]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-094#VIBESDD-1015-SURFACE")]
fn full_engine_dispatches_all_five() {
    let oid = std::env::var("VIBE_FULL_ENGINE_OID").unwrap();
    assert!(oid != STOCK && oid != WAVE1);
    let fixtures = PathBuf::from(std::env::var_os("VIBE_FULL_TRACK_FIXTURES").unwrap());
    let tmp = tempfile::tempdir().unwrap();
    let bin = build(&oid, tmp.path());
    for track in TRACKS {
        let c = Consumer::new(false, Some(&fixtures.join(track)));
        assert!(c.tree().is_empty());
        let key = format!("{track}-first");
        c.committed(track, &key, &c.dispatch(&bin, track, &key));
    }
}
