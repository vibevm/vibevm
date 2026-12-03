//! Local rustc/libtest witness adapter. Portable output is evidence, never authority.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-BEHAVIORAL-WITNESS-AND-FOLD");
use crate::{error::WorkflowErrorCode as Error, portable::Bundle, state::sha256};
use ring::rand::{SecureRandom, SystemRandom};
use serde::Serialize;
use specmark::spec;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use vibe_safefs::Project;

const MISSING: Error = Error::BehavioralWitnessMissing;
const CAP: usize = 4 << 20;
type Result<T> = std::result::Result<T, Error>;
fn require(ok: bool) -> Result<()> {
    ok.then_some(()).ok_or(MISSING)
}
fn local<T, E>(r: std::result::Result<T, E>) -> Result<T> {
    r.map_err(|_| MISSING)
}

/// The launcher supplies the installed toolchain root and reviewed selection, not the sidecar.
/// This adapter requires Linux user/network namespaces and Bubblewrap; otherwise it refuses.
pub struct LocalRunContext<'a> {
    pub consumer: &'a Project,
    pub store: &'a Project,
    pub rust_sysroot: &'a Path,
    pub approved: &'a WitnessSelection,
}
/// A local adapter over the material loader's pinned image manifests, not a wire document.
/// Image values are SHA-256 names of raw blobs in the held store. The intended image is
/// before predecessor cleanup; the final image is the independently applied fold + cleanup.
pub struct HeldDeslopEffect<'a> {
    pub consumer: &'a Project,
    pub store: &'a Project,
    pub candidate: &'a [u8],
    pub intended: &'a BTreeMap<String, String>,
    pub after_cleanup: &'a BTreeMap<String, String>,
}
/// Reviewed obligation, including the precise source edit that models its counterexample.
pub struct Obligation<'a> {
    pub id: &'a str,
    pub source: &'a str,
    pub original: &'a str,
    pub replacement: &'a str,
    pub predecessor: Option<&'a str>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct WitnessSelection {
    pub test: String,
    pub test_file: String,
    pub test_sha256: String,
    pub input_expression: String,
    pub expected_message: String,
}
#[derive(Debug, Serialize)]
pub struct Execution {
    pub argv: Vec<String>,
    pub exit: i32,
    pub stdout: Vec<u8>,
    pub stdout_sha256: String,
    pub stderr: Vec<u8>,
    pub stderr_sha256: String,
}
#[derive(Debug, Serialize)]
pub struct Run {
    pub image_sha256: String,
    pub build: Execution,
    pub probe: Execution,
    pub count: usize,
}
#[derive(Debug, Serialize)]
pub struct WitnessRecord {
    pub obligation: String,
    pub candidate_sha256: String,
    pub selected: WitnessSelection,
    pub test_bytes: Vec<u8>,
    pub assertion: String,
    pub perturbation_sha256: String,
    pub intended: Run,
    pub counterexample: Run,
    pub after_cleanup: Run,
}
fn load(store: &Project, manifest: &BTreeMap<String, String>) -> Result<Bundle> {
    require(!manifest.is_empty() && manifest.len() <= 256)?;
    let mut image = Bundle::new();
    let mut remaining = CAP;
    for (path, digest) in manifest {
        local(crate::decision::valid_path(path))?;
        require(
            digest.len() == 64
                && digest
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
        )?;
        let bytes = local(store.read_file_bounded(&format!("blobs/{digest}"), remaining))?
            .ok_or(MISSING)?;
        require(sha256(&bytes) == *digest)?;
        remaining -= bytes.len();
        image.insert(path.clone(), bytes);
    }
    Ok(image)
}
struct Stage(PathBuf);
impl Drop for Stage {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
impl Stage {
    fn new() -> Result<Self> {
        require(cfg!(target_os = "linux"))?;
        let mut random = [0; 16];
        local(SystemRandom::new().fill(&mut random))?;
        let temp = local(Project::open(&std::env::temp_dir()))?;
        let path = temp
            .root_path()
            .join(format!("vibe-witness-{}", sha256(&random)));
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        local(builder.create(&path))?;
        Ok(Self(path))
    }
    fn execute(&self, sysroot: &Path, argv: &[&str], build: bool) -> Result<Execution> {
        // Fixed host utilities, no shell, host home, inherited environment or shared network.
        // Only compilation gets a writable output mount. Limit runtime and capture size even on failure.
        let mut cmd = Command::new("/usr/bin/timeout");
        cmd.env_clear()
            .current_dir(&self.0)
            .stdin(Stdio::null())
            .args(["-k", "1", "45", "/usr/bin/prlimit"])
            .args(["--fsize=67108864", "--cpu=30", "--", "/usr/bin/bwrap"])
            .args(["--die-with-parent", "--new-session", "--unshare-all"])
            .args(["--unshare-user", "--disable-userns", "--cap-drop", "ALL"])
            .args(["--ro-bind", "/usr/lib", "/usr/lib"])
            .args(["--ro-bind-try", "/usr/lib64", "/usr/lib64"])
            .args(["--symlink", "usr/lib", "/lib"])
            .args(["--symlink", "usr/lib64", "/lib64"])
            .args(["--dev", "/dev", "--proc", "/proc"])
            .args(["--size", "67108864", "--tmpfs", "/tmp", "--ro-bind"])
            .arg(self.0.join("src"))
            .args(["/src", "--chdir", "/src"]);
        if build {
            cmd.args(["--ro-bind", "/usr/bin", "/usr/bin"])
                .args(["--ro-bind-try", "/usr/libexec", "/usr/libexec"])
                .arg("--ro-bind")
                .arg(sysroot)
                .arg("/toolchain")
                .args(["--setenv", "LD_LIBRARY_PATH", "/toolchain/lib"])
                .args(["--setenv", "PATH", "/usr/bin", "--bind"]);
        } else {
            cmd.args(["--setenv", "RUSTC_BOOTSTRAP", "1", "--ro-bind"]);
        }
        cmd.arg(self.0.join("out")).args(["/out", "--"]).args(argv);
        let phase = if build {
            "build"
        } else if argv.contains(&"--list") {
            "list"
        } else {
            "probe"
        };
        let capture = |suffix| self.0.join(format!("{phase}-{suffix}"));
        cmd.stdout(local(fs::File::create_new(capture("stdout")))?)
            .stderr(local(fs::File::create_new(capture("stderr")))?);
        let exit = local(cmd.status())?.code().ok_or(MISSING)?;
        let read = |key| {
            let p = capture(key);
            require(local(fs::metadata(&p))?.len() <= CAP as u64)?;
            local(fs::read(p))
        };
        let stdout = read("stdout")?;
        let stderr = read("stderr")?;
        Ok(Execution {
            argv: argv.iter().map(|a| (*a).into()).collect(),
            exit,
            stdout_sha256: sha256(&stdout),
            stderr_sha256: sha256(&stderr),
            stdout,
            stderr,
        })
    }
}
fn run(ctx: &LocalRunContext<'_>, image: &Bundle, line: usize, negative: bool) -> Result<Run> {
    let stage = Stage::new()?;
    let p = local(Project::open(&stage.0))?;
    local(p.dir(&["out"], true))?;
    let mut hashes = BTreeMap::new();
    for (path, bytes) in image {
        local(p.write_atomic(&format!("src/{path}"), bytes))?;
        hashes.insert(path, sha256(bytes));
    }
    let build = stage.execute(
        ctx.rust_sysroot,
        &[
            "/toolchain/bin/rustc",
            "--sysroot",
            "/toolchain",
            "--test",
            "lib.rs",
            "-C",
            "linker=/usr/bin/gcc",
            "-o",
            "/out/probe",
        ],
        true,
    )?;
    require(build.exit == 0)?;
    let s = ctx.approved;
    let flags = "--exact --list --format json -Z unstable-options";
    let list_args: Vec<_> = ["/out/probe", &s.test]
        .into_iter()
        .chain(flags.split_whitespace())
        .collect();
    let listed = stage.execute(ctx.rust_sysroot, &list_args, false)?;
    let rows = local(
        serde_json::Deserializer::from_slice(&listed.stdout)
            .into_iter::<serde_json::Value>()
            .collect::<std::result::Result<Vec<_>, _>>(),
    )?;
    require(
        listed.exit == 0
            && rows.len() == 3
            && rows[1]["type"] == "test"
            && rows[1]["name"] == s.test
            && rows[1]["ignore"] == false
            && rows[1]["source_path"] == s.test_file
            && rows[2]["tests"] == 1,
    )?;
    let probe = stage.execute(ctx.rust_sysroot, &["/out/probe", &s.test, "--exact"], false)?;
    let out = local(std::str::from_utf8(&probe.stdout))?;
    let (state, counts, exit) = if negative {
        ("FAILED", "FAILED. 0 passed; 1 failed", 101)
    } else {
        ("ok", "ok. 1 passed; 0 failed", 0)
    };
    let summary = format!("test result: {counts}; 0 ignored; 0 measured; ");
    require(
        probe.exit == exit
            && probe.stderr.is_empty()
            && out.lines().filter(|l| *l == "running 1 test").count() == 1
            && out
                .lines()
                .any(|l| l == format!("test {} ... {state}", s.test))
            && out.lines().any(|l| l.starts_with(&summary)),
    )?;
    if negative {
        let location = format!(" panicked at {}:{line}:", s.test_file);
        let mut lines = out.lines();
        require(
            lines.any(|l| l.starts_with(&format!("thread '{}'", s.test)) && l.contains(&location))
                && lines.next() == Some(&s.expected_message),
        )?;
    }
    Ok(Run {
        image_sha256: sha256(&local(serde_json::to_vec(&hashes))?),
        build,
        probe,
        count: 1,
    })
}
/// Execute the selected assertion in three fresh copies, including the proposed result.
/// The result has no deserialization/authority path back into this function.
#[spec(
    implements = "spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-BEHAVIORAL-WITNESS-AND-FOLD"
)]
pub fn check_witness(
    ctx: &LocalRunContext<'_>,
    effect: &HeldDeslopEffect<'_>,
    ob: &Obligation<'_>,
    s: &WitnessSelection,
) -> Result<WitnessRecord> {
    require(
        s == ctx.approved
            && !s.test.is_empty()
            && s.test
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b':'))
            && !ob.id.is_empty()
            && ob.source != s.test_file
            && !ob.original.is_empty()
            && ob.original != ob.replacement
            && !effect.candidate.is_empty()
            && effect.candidate.len() <= CAP,
    )?;
    require(
        local(effect.consumer.root_identity())? == local(ctx.consumer.root_identity())?
            && local(effect.store.root_identity())? == local(ctx.store.root_identity())?,
    )?;
    let intended = load(ctx.store, effect.intended)?;
    let final_image = load(ctx.store, effect.after_cleanup)?;
    let bytes = intended.get(&s.test_file).ok_or(MISSING)?;
    require(
        final_image.get(&s.test_file) == Some(bytes)
            && sha256(bytes) == s.test_sha256
            && ob.predecessor.is_none_or(|p| intended.contains_key(p))
            && !s.input_expression.trim().is_empty()
            && !s.expected_message.trim().is_empty()
            && !s.expected_message.contains(['"', '\\', '\n', '\r']),
    )?;
    let assertion = format!(
        "assert!({}, \"{}\")",
        s.input_expression, s.expected_message
    );
    let text = local(std::str::from_utf8(bytes))?;
    require(text.matches(&assertion).count() == 1)?;
    let offset = text.find(&assertion).ok_or(MISSING)?;
    let line = text[..offset].bytes().filter(|b| *b == b'\n').count() + 1;
    let mut perturbed = intended.clone();
    let src = perturbed.get_mut(ob.source).ok_or(MISSING)?;
    let text = local(std::str::from_utf8(src))?;
    require(text.matches(ob.original).count() == 1)?;
    *src = text.replacen(ob.original, ob.replacement, 1).into_bytes();
    let perturbation_sha256 = sha256(src);
    Ok(WitnessRecord {
        obligation: ob.id.into(),
        candidate_sha256: sha256(effect.candidate),
        selected: s.clone(),
        test_bytes: bytes.clone(),
        assertion,
        perturbation_sha256,
        intended: run(ctx, &intended, line, false)?,
        counterexample: run(ctx, &perturbed, line, true)?,
        after_cleanup: run(ctx, &final_image, line, false)?,
    })
}

/// Imported records are hints only: even a self-consistent record never skips local runs.
pub fn recheck_record(
    ctx: &LocalRunContext<'_>,
    effect: &HeldDeslopEffect<'_>,
    ob: &Obligation<'_>,
    s: &WitnessSelection,
    _portable_record: &[u8],
) -> Result<WitnessRecord> {
    check_witness(ctx, effect, ob, s)
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    const GOOD: &str = "pub fn expired(now:i32,deadline:i32)->bool { now >= deadline }";
    const VERIFIER: &str = "use crate::expired;\n#[test] fn boundary(){\n    assert!(expired(7,7), \"deadline equality\");\n}\n";
    const BEFORE: &str = "mod clock; use clock::expired; include!(\"checks.rs\"); mod predecessor;";
    const AFTER: &str = "mod clock; use clock::expired; include!(\"checks.rs\");";
    fn files(store: &Project, rows: &[(&str, &str)]) -> BTreeMap<String, String> {
        rows.iter()
            .map(|(name, text)| {
                let digest = sha256(text.as_bytes());
                store
                    .write_atomic(&format!("blobs/{digest}"), text.as_bytes())
                    .unwrap();
                (name.to_string(), digest)
            })
            .collect()
    }
    #[test]
    #[spec(
        verifies = "spec://org.vibevm.core/vibevm/common/PROP-095#SLOP-BEHAVIORAL-WITNESS-AND-FOLD"
    )]
    fn isolated_witness_rejects_build_failure_and_mock_only_green() {
        let tmp = Stage::new().unwrap();
        let consumer = Project::open(&tmp.0).unwrap();
        let home = Stage::new().unwrap();
        let store = Project::open(&home.0).unwrap();
        let installed = Command::new("rustc")
            .args(["--print", "sysroot"])
            .output()
            .unwrap();
        assert!(installed.status.success());
        let sysroot = PathBuf::from(std::str::from_utf8(&installed.stdout).unwrap().trim());
        let test = VERIFIER.strip_prefix("use crate::expired;\n").unwrap();
        let original = [
            ("lib.rs", BEFORE),
            ("clock.rs", GOOD),
            ("checks.rs", test),
            ("predecessor.rs", "#[test] fn old(){ assert!(true); }"),
        ];
        for (p, b) in original {
            consumer.write_atomic(p, b.as_bytes()).unwrap();
        }
        let mut ob = Obligation {
            id: "deadline",
            source: "clock.rs",
            original: "now >= deadline",
            replacement: "now > deadline",
            predecessor: Some("predecessor.rs"),
        };
        let inspect = |ob: &Obligation<'_>,
                       verifier: &str,
                       expression: &str,
                       final_clock: &str,
                       final_root: &str,
                       portable: &[u8]| {
            let mut rows = original;
            rows[2] = ("checks.rs", verifier);
            let intended = files(&store, &rows);
            rows[0].1 = final_root;
            rows[1].1 = final_clock;
            let after_cleanup = files(&store, &rows[..3]);
            let candidate = serde_json::to_vec(&(&intended, &after_cleanup)).unwrap();
            let selected = WitnessSelection {
                test: "boundary".into(),
                test_file: "checks.rs".into(),
                test_sha256: sha256(verifier.as_bytes()),
                input_expression: expression.into(),
                expected_message: "deadline equality".into(),
            };
            let ctx = LocalRunContext {
                consumer: &consumer,
                store: &store,
                rust_sysroot: &sysroot,
                approved: &selected,
            };
            let effect = HeldDeslopEffect {
                consumer: &consumer,
                store: &store,
                candidate: &candidate,
                intended: &intended,
                after_cleanup: &after_cleanup,
            };
            recheck_record(&ctx, &effect, ob, &selected, portable)
        };
        let expr = "expired(7,7)";
        let good = inspect(&ob, test, expr, GOOD, AFTER, &[]).unwrap();
        assert_eq!(
            (
                good.intended.probe.exit,
                good.counterexample.probe.exit,
                good.after_cleanup.probe.exit
            ),
            (0, 101, 0)
        );
        assert_ne!(good.intended.image_sha256, good.after_cleanup.image_sha256);
        let refuses = |r: Result<WitnessRecord>| assert_eq!(r.unwrap_err(), MISSING);
        let broken = GOOD.replace(">=", ">");
        refuses(inspect(&ob, test, expr, &broken, AFTER, &[]));
        let mut forged = serde_json::to_value(&good).unwrap();
        let intended = files(&store, &original);
        let altered = files(
            &store,
            &[
                ("lib.rs", AFTER),
                ("checks.rs", test),
                ("clock.rs", &broken),
            ],
        );
        forged["candidate_sha256"] =
            sha256(&serde_json::to_vec(&(&intended, &altered)).unwrap()).into();
        forged["after_cleanup"]["image_sha256"] =
            sha256(&serde_json::to_vec(&altered).unwrap()).into();
        refuses(inspect(
            &ob,
            test,
            expr,
            &broken,
            AFTER,
            &serde_json::to_vec(&forged).unwrap(),
        ));
        refuses(inspect(
            &ob,
            &test.replace(expr, "true"),
            "true",
            GOOD,
            AFTER,
            &[],
        ));
        refuses(inspect(
            &ob,
            &test.replace("#[test]", "#[test] #[ignore]"),
            expr,
            GOOD,
            AFTER,
            &[],
        ));
        refuses(inspect(&ob, test, expr, GOOD, "mod clock;", &[]));
        let impostor = "mod clock; #[test] fn boundary(){}";
        refuses(inspect(&ob, test, expr, GOOD, impostor, &[]));
        ob.replacement = "not_valid_rust!";
        refuses(inspect(&ob, test, expr, GOOD, AFTER, &[]));
        ob.replacement = "panic!(\"deadline equality\")";
        refuses(inspect(&ob, test, expr, GOOD, AFTER, &[]));
        for (p, b) in original {
            assert_eq!(
                consumer.read_file_bounded(p, CAP).unwrap().as_deref(),
                Some(b.as_bytes())
            );
        }
    }
}
