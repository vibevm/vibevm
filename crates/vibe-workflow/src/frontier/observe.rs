//! Local test runs and their revision-bound, non-deserializable witnesses.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER");
use super::{Blocked, Observation, failed, missing};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
    sync::atomic::{AtomicU64, Ordering},
};
use vibe_requirements::{
    change::replay::GitTree,
    coverage::{
        EvidenceRecord, observed_rows, parse_evidence,
        provider::{MapObservation, MapState, TraceCoverageProvider},
    },
};
use vibe_safefs::Project;
use vibe_trace::providers::HostTraceCoverage;
use vibe_workspace::vibedeps::sha256_bytes;

/// The test named by the recipe, not a command supplied by evidence.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TestSelection<'a> {
    pub address: &'a str,
    pub crate_name: &'a str,
    pub symbol: &'a str,
}

/// Constructed only after a successful exact libtest run. Never imported from JSON.
#[derive(Debug)]
pub struct RunWitness {
    root: PathBuf,
    address: String,
    file: String,
    digest: String,
    row: EvidenceRecord,
    executed: u32,
}
impl RunWitness {
    pub fn record(&self) -> &EvidenceRecord {
        &self.row
    }
    pub fn executed(&self) -> u32 {
        self.executed
    }
    pub fn test_file(&self) -> &str {
        &self.file
    }
    pub fn content_digest(&self) -> &str {
        &self.digest
    }
}

fn output(command: &mut Command) -> Result<Output, Blocked> {
    let out = command.output().map_err(missing)?;
    if !out.status.success() {
        return Err(failed(format!(
            "{}: {}",
            out.status,
            String::from_utf8_lossy(&out.stderr)
        )));
    }
    Ok(out)
}
fn git(dir: &Path) -> Command {
    let mut cmd = Command::new("git");
    cmd.current_dir(dir)
        .env("GIT_NO_REPLACE_OBJECTS", "1")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_ALLOW_PROTOCOL", "file");
    cmd
}

struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Result<Self, Blocked> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        loop {
            let path = std::env::temp_dir().join(format!(
                "vibe-test-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match builder.create(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(missing(e)),
            }
        }
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Material {
    map: MapObservation,
    file: String,
    digest: String,
}
impl Observation {
    fn material(&self, subject: &str, test: TestSelection<'_>) -> Result<Material, Blocked> {
        let root = &self.selected.selected_root;
        let oid = self
            .review()
            .target_oid
            .as_deref()
            .ok_or_else(|| missing("target revision"))?;
        if subject != oid {
            return Err(failed("subject revision"));
        }
        let map = HostTraceCoverage.snapshot(root).map_err(missing)?;
        if map.head.as_deref() != Some(subject) || map.state != MapState::Clean {
            return Err(failed("stale test map"));
        }
        let mut matches = map
            .items
            .iter()
            .enumerate()
            .filter(|(_, i)| i.crate_name == test.crate_name && i.symbol == test.symbol);
        let (index, item) = matches.next().ok_or_else(|| missing("mapped test"))?;
        if matches.next().is_some() {
            return Err(failed("ambiguous mapped test"));
        }
        if !map.addresses.contains(test.address)
            || !map.edges.iter().any(|e| {
                e.item == Some(index) && e.address == test.address && e.edge.verb == "verifies"
            })
        {
            return Err(missing("selected verifies edge"));
        }
        let file = item.file.clone();
        // HostTraceCoverage only attests a clean map at the Git worktree root.
        let tree = GitTree::freeze(root, oid).map_err(missing)?;
        let bytes = tree
            .bytes(&file)
            .map_err(missing)?
            .ok_or_else(|| missing("revision test blob"))?;
        let live = Project::open(root)
            .map_err(missing)?
            .read_source_bytes(&file)
            .map_err(missing)?;
        if live.as_deref() != Some(&bytes) {
            return Err(failed("changed test file"));
        }
        Ok(Material {
            map,
            file,
            digest: sha256_bytes(&bytes),
        })
    }

    /// Run a conventional integration test or library-root test in a disposable local clone.
    /// A runner or layout that cannot identify the mapped source cannot issue a witness.
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER"
    )]
    pub fn run_test(&self, subject: &str, test: TestSelection<'_>) -> Result<RunWitness, Blocked> {
        let material = self.material(subject, test)?;
        let tmp = Scratch::new()?;
        let checkout = tmp.0.join("source");
        output(
            git(&tmp.0)
                .args(["clone", "--quiet", "--no-hardlinks", "--no-checkout", "--"])
                .arg(&self.selected.selected_root)
                .arg(&checkout),
        )?;
        output(git(&checkout).args(["checkout", "--quiet", "--detach", subject]))?;
        let node = checkout;
        let bytes = Project::open(&node)
            .map_err(missing)?
            .read_source_bytes(&material.file)
            .map_err(missing)?
            .ok_or_else(|| missing("checkout test file"))?;
        if sha256_bytes(&bytes) != material.digest {
            return Err(failed("checkout test file"));
        }
        let file = node.join(&material.file);
        run_exact(&tmp, &file, test)?;
        Ok(RunWitness {
            root: self.selected.selected_root.clone(),
            address: test.address.into(),
            file: material.file,
            digest: material.digest,
            executed: 1,
            row: EvidenceRecord {
                commit: subject.into(),
                crate_name: test.crate_name.into(),
                symbol: test.symbol.into(),
                outcome: "pass".into(),
                run_id: tmp
                    .0
                    .file_name()
                    .and_then(|n| n.to_str())
                    .ok_or_else(|| missing("local run id"))?
                    .into(),
            },
        })
    }

    /// Rebuild the map and compare live and committed bytes immediately before consumption.
    /// Optional transport rows can corroborate a locally held run, never replace one.
    #[specmark::spec(
        implements = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER"
    )]
    pub fn verify_test(
        &self,
        subject: &str,
        test: TestSelection<'_>,
        witness: Option<&RunWitness>,
        submitted: Option<&[u8]>,
    ) -> Result<(), Blocked> {
        let m = self.material(subject, test)?;
        let w = witness.ok_or_else(|| missing("local test run"))?;
        if w.executed != 1
            || w.root != self.selected.selected_root
            || w.address != test.address
            || w.file != m.file
            || w.digest != m.digest
            || w.row.commit != subject
            || w.row.crate_name != test.crate_name
            || w.row.symbol != test.symbol
        {
            return Err(failed("test run identity"));
        }
        if let Some(bytes) = submitted
            && !parse_evidence(bytes).map_err(failed)?.contains(&w.row)
        {
            return Err(failed("submitted run identity"));
        }
        let rows = observed_rows(
            &[test.address.to_owned()].into(),
            &m.map,
            Some(subject),
            false,
            std::slice::from_ref(&w.row),
        );
        if !rows.iter().any(|r| r.observations.contains(&w.row)) {
            return Err(failed("test run not observed"));
        }
        Ok(())
    }
}

// Ask Cargo for the actual test executable, and check its source file. Package and
// target names alone do not rule out a redirected [[test]] or [lib] path.
fn run_exact(tmp: &Scratch, file: &Path, test: TestSelection<'_>) -> Result<(), Blocked> {
    let dir = file.parent().ok_or_else(|| missing("test directory"))?;
    let package = dir.parent().ok_or_else(|| missing("crate directory"))?;
    let stem = file
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or_else(|| missing("test name"))?;
    let mut cargo = Command::new("cargo");
    cargo
        .current_dir(package)
        .args([
            "test",
            "--offline",
            "--no-run",
            "--message-format=json",
            "--target-dir",
        ])
        .arg(tmp.0.join("target"))
        .arg("--manifest-path")
        .arg(package.join("Cargo.toml"))
        .args(["-p", test.crate_name]);
    let krate = test.crate_name.replace('-', "_");
    let prefix = if dir.ends_with("tests") {
        cargo.args(["--test", stem]);
        format!("{krate}::tests::{stem}::")
    } else if file.ends_with("src/lib.rs") {
        cargo.arg("--lib");
        format!("{krate}::")
    } else {
        return Err(missing("supported test target"));
    };
    let name = test
        .symbol
        .strip_prefix(&prefix)
        .filter(|s| {
            !s.is_empty()
                && s.split("::").all(|part| {
                    !part.is_empty() && part.chars().all(|c| c == '_' || c.is_alphanumeric())
                })
        })
        .ok_or_else(|| failed("mapped test name"))?;
    let out = output(&mut cargo)?;
    let mut bins = out
        .stdout
        .split(|b| *b == b'\n')
        .filter_map(|line| serde_json::from_slice::<serde_json::Value>(line).ok())
        .filter(|row| {
            row["reason"] == "compiler-artifact"
                && row["profile"]["test"] == true
                && row["target"]["src_path"].as_str().map(Path::new) == Some(file)
        })
        .filter_map(|row| row["executable"].as_str().map(PathBuf::from));
    let bin = bins.next().ok_or_else(|| missing("compiled test target"))?;
    if bins.next().is_some() {
        return Err(failed("ambiguous test target"));
    }
    let result = output(Command::new(bin).current_dir(package).args([
        "--exact",
        name,
        "--format=pretty",
        "--color=never",
    ]))?;
    let stdout = std::str::from_utf8(&result.stdout).map_err(failed)?;
    if stdout
        .lines()
        .filter(|line| *line == format!("test {name} ... ok"))
        .count()
        != 1
        || !stdout
            .lines()
            .any(|line| line.starts_with("test result: ok. 1 passed; 0 failed; 0 ignored;"))
    {
        return Err(failed("no exact passing test"));
    }
    Ok(())
}
