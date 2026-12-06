//! End-to-end checks against packages installed from the checkout's offline registry.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};
use vibe_test_support::UserScratch;

fn with_installed_packages(requirements: &str, check: impl FnOnce(&Path)) {
    with_installed_closure(requirements, false, |root, _report| check(root));
}

const RUST_BUILD_HOOK: &str = "org.vibevm.ai-native/rust-ai-native-lang#build-tools";

// A Rust dependency needs this host control even when it is transitive.
fn with_installed_closure(
    requirements: &str,
    includes_rust: bool,
    check: impl FnOnce(&Path, &serde_json::Value),
) {
    let scratch = UserScratch::new();
    let project = tempfile::tempdir().unwrap();
    let controls = if includes_rust {
        format!("[extensions]\ndisable = [\"{RUST_BUILD_HOOK}\"]\n")
    } else {
        String::new()
    };
    fs::write(
        project.path().join("vibe.toml"),
        format!("[project]\ngroup = \"org.example\"\nname = \"consumer\"\nversion = \"1.0.0\"\n[requires.packages]\n{requirements}\n{controls}"),
    )
    .unwrap();
    let registry = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../vibevm/vibepacks")
        .canonicalize()
        .unwrap();
    let result = scratch
        .vibe()
        .current_dir(project.path())
        .args([
            "--offline",
            "--json",
            "install",
            "--assume-yes",
            "--registry",
        ])
        .arg(registry)
        .output()
        .unwrap();
    assert!(result.status.success(), "{result:?}");
    let reports = serde_json::Deserializer::from_slice(&result.stdout)
        .into_iter::<serde_json::Value>()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    let report = reports.last().unwrap();
    assert_eq!(report["command"], "install");
    assert_eq!(report["ok"], true);
    assert_eq!(report["complete"], true);
    if let Some(outcomes) = report.get("contributions") {
        for outcome in outcomes.as_array().unwrap() {
            assert_ne!(outcome["key"].as_str().unwrap(), RUST_BUILD_HOOK);
        }
    }
    check(project.path(), report);
}

fn text(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn assert_adapter_example(adapter: &str) {
    let (_, block) = adapter.split_once("```toml\n").expect("TOML plan example");
    let (example, _) = block.split_once("\n```").unwrap();
    let example: toml::Table = toml::from_str(example).unwrap();
    let node = &example["node"][0];
    for (field, paths) in [
        ("read_paths", &["src/input"][..]),
        ("write_paths", &["src/export", "tests/export"][..]),
    ] {
        let actual: Vec<_> = node[field]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p.as_str().unwrap())
            .collect();
        assert_eq!(actual, paths, "{field}");
    }
}

#[test]
fn w0b_host_roles_match_locked_working_rules() {
    let host = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let lock: toml::Table = toml::from_str(&text(&host.join("vibe.lock"))).unwrap();
    let mut packages = lock["package"].as_array().unwrap().iter().filter(|row| {
        row["kind"].as_str() == Some("flow")
            && row["group"].as_str() == Some("org.vibevm.world")
            && row["name"].as_str() == Some("working-rules")
    });
    let version = packages.next().expect("locked working-rules flow")["version"]
        .as_str()
        .unwrap();
    assert!(
        packages.next().is_none(),
        "ambiguous working-rules lock row"
    );
    let requirements = format!(r#""flow:org.vibevm.world/working-rules" = "={version}""#);
    with_installed_packages(&requirements, |scratch| {
        let dispatcher = text(&host.join("WORKING-RULES.md"));
        let policy = text(&host.join("WORKING-RULES.project.md"));
        let installed = "vibevm/vibedeps/org.vibevm.world.working-rules/";
        let check_page = |site: &str, body: &str, page: &str| {
            let expected = format!("{installed}{version}/rules/{page}");
            let paths: Vec<_> = body
                .split('`')
                .skip(1)
                .step_by(2)
                .filter(|s| s.starts_with(installed))
                .collect();
            assert_eq!(
                paths,
                [expected.as_str()],
                "working-rules reference at {site}"
            );
            assert!(
                scratch.join(paths[0]).is_file(),
                "not installed: {expected}"
            );
        };
        for (role, page) in [
            ("lead, profile `open`", "protocol.md"),
            ("lead, profile `bounded`", "lead-bounded.md"),
            ("executor", "worker.md"),
        ] {
            let prefix = format!("| {role} | ");
            let cell = dispatcher
                .lines()
                .find_map(|line| line.strip_prefix(&prefix))
                .unwrap_or_else(|| panic!("missing dispatcher row for {role}"));
            check_page(role, cell, page);
        }
        for (heading, page) in [
            ("Roles and integration", "protocol.md"),
            ("Managed execution resources", "runs.md"),
        ] {
            check_page(heading, section(&policy, heading), page);
        }
        let registry = "vibevm/vibepacks/org.vibevm.world/working-rules/";
        let refinement = section(&policy, "Trial use and continuous improvement");
        let sources: Vec<_> = refinement
            .split('`')
            .skip(1)
            .step_by(2)
            .filter(|s| s.starts_with(registry))
            .collect();
        assert_eq!(
            sources,
            [format!("{registry}v{version}/")],
            "refinement source"
        );
        assert!(
            host.join(sources[0]).is_dir(),
            "missing source: {}",
            sources[0]
        );
    });
}

#[test]
fn w0b_planning_frontier_resolves_from_installed_sibling() {
    use std::process::Command;

    with_installed_packages(r#""flow:org.vibevm.sdd/quickplan" = "=1.0.15""#, |root| {
        let slot = root.join("vibevm/vibedeps/org.vibevm.sdd.quickplan/1.0.15");
        assert!(
            slot.join("vibevm/vibespecs/boot/12-flow-quickplan.xml")
                .is_file()
        );
        assert!(slot.join("vibevm/vibespecs/flows/quickplan").is_dir());
        let skills = slot.join("vibevm/vibespecs/skills");
        let frontier = skills.join("steward-parallel/scripts");
        let case = "test_parallel_frontier.ParallelFrontierTests.test_resolved_frontier_reports_stale_cursor_without_writes";
        let run = Command::new("python3")
            .current_dir(&frontier)
            .args(["-B", "-m", "unittest", "-v", case])
            .output()
            .unwrap();
        let report = String::from_utf8_lossy(&run.stderr);
        assert!(
            run.status.success() && report.contains("Ran 1 test") && report.contains(case),
            "{run:?}"
        );

        let cwd = tempfile::tempdir().unwrap();
        let plan = serde_json::json!({"schema": 1, "plan_id": "example", "revision": 0,
            "current_node": "R", "root_node": "R", "mandate": [], "node": [{"id": "R",
            "parent": "", "title": "Root", "order": 0, "kind": "campaign", "state": "planned",
            "mandates": [], "depends_on": [], "acceptance": [], "evidence": []}]});
        let probe = r#"import json, runpy, sys
from pathlib import Path
renderer, frontier, plan = sys.argv[1:]
assert Path(frontier) not in map(Path, sys.path)
verdict = runpy.run_path(renderer)['protocol_verdict'](json.loads(plan))
assert verdict['status'] == 'valid', verdict
"#;
        let run = Command::new("python3")
            .current_dir(cwd.path())
            .args(["-I", "-B", "-c", probe])
            .arg(skills.join("steward-tree/scripts/render_tree.py"))
            .arg(frontier)
            .arg(plan.to_string())
            .output()
            .unwrap();
        assert!(run.status.success(), "{run:?}");
    });
}

#[test]
fn w0b_installed_coordinator_exports_private_node() {
    with_installed_packages(r#""flow:org.vibevm.sdd/quickplan" = "=1.0.15""#, |root| {
        let slot = root.join("vibevm/vibedeps/org.vibevm.sdd.quickplan/1.0.15");
        let skill = slot.join("vibevm/vibespecs/skills/steward-parallel");
        for page in [slot.join("README.md"), skill.join("SKILL.md")] {
            assert!(text(&page).contains("export_worker_context.py"));
        }
        let case = "test_export_worker_context.WorkerContextTests.test_only_bound_node_is_exported_privately";
        let run = std::process::Command::new("python3")
            .current_dir(skill.join("scripts"))
            .args(["-B", "-m", "unittest", "-v", case])
            .output()
            .unwrap();
        let report = String::from_utf8_lossy(&run.stderr);
        assert!(
            run.status.success()
                && report.contains(case)
                && report.contains(" ... ok")
                && report.contains("Ran 1 test")
                && report.trim_end().ends_with("OK"),
            "{run:?}"
        );
    });
}

const GO_PROVIDER: &str = "org.vibevm.ai-native/go-ai-native-lang";
const RUST_PROVIDER: &str = "org.vibevm.ai-native/rust-ai-native-lang";
const TS_PROVIDER: &str = "org.vibevm.ai-native/typescript-ai-native-lang";
const RUST_TEMPLATE: &[&str] = &[
    "cargo",
    "test",
    "--locked",
    "--offline",
    "-p",
    "{package}",
    "{test}",
];
const TS_TEMPLATE: &[&str] = &["node", "--test", "--test-reporter=tap", "{test_file}"];
const SIDECAR: &str = "verify-capability.toml";
const GO_TEMPLATE: [&str; 6] = [
    "go",
    "test",
    "-mod=readonly",
    "-count=1",
    "-json",
    "{package}",
];

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Bindings {
    schema: u32,
    #[serde(default)]
    binding: Vec<Binding>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Binding {
    provider: String,
    enabled: bool,
    target_args: Vec<String>,
}

#[derive(Debug, PartialEq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Verify {
    command: Vec<String>,
    working_dir: String,
    read_only: bool,
    evidence_kind: String,
}

#[derive(Debug, PartialEq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Capability {
    schema: u32,
    provider: String,
    version: String,
    marker_syntax: String,
    verify: Verify,
}

#[derive(Debug, PartialEq)]
enum Discovery {
    Selected(Capability),
    NotConfigured,
    Skipped,
    Blocked,
}

// There is no verifier or lifecycle executor in this fixture. These are the only
// subprocess calls discovery can request; keep their argv as evidence.
struct Inventory {
    commands: Vec<Vec<String>>,
    stacks: Vec<serde_json::Value>,
    languages: Vec<serde_json::Value>,
    extensions: Vec<serde_json::Value>,
}

fn inventory(root: &Path) -> Inventory {
    let scratch = UserScratch::new();
    let mut commands = Vec::new();
    let mut observe = |argv: &[&str]| {
        commands.push(argv.iter().map(|s| s.to_string()).collect());
        let output = scratch
            .vibe()
            .current_dir(root)
            .args(argv)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(report["ok"], true);
        report
    };
    let stacks = observe(&["list", "--kind", "stack", "--json"])["packages"]
        .as_array()
        .unwrap()
        .clone();
    let languages = observe(&["list", "--kind", "lang", "--json"])["packages"]
        .as_array()
        .unwrap()
        .clone();
    let extensions = observe(&["extensions", "--json"])["declarations"]
        .as_array()
        .unwrap()
        .clone();
    Inventory {
        commands,
        stacks,
        languages,
        extensions,
    }
}

#[derive(Default)]
struct Probes(Vec<PathBuf>);

impl Probes {
    fn descriptor(&mut self, slot: &Path, path: &Path) -> anyhow::Result<Option<Vec<u8>>> {
        self.0.push(path.to_owned());
        anyhow::ensure!(slot.is_absolute() && path == slot.join(SIDECAR));
        // Check the ancestors before touching the leaf, even when it is absent.
        anyhow::ensure!(slot.canonicalize()? == slot);
        match fs::symlink_metadata(path) {
            Ok(m) if m.is_file() => Ok(Some(fs::read(path)?)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            _ => anyhow::bail!("not a regular descriptor"),
        }
    }
}

// Hash the mixed-format offline release, not its install receipt. Feed the
// already probed bytes to the digest so the parsed sidecar is the one hashed.
fn release_hash(slot: &Path, descriptor: Option<&[u8]>) -> anyhow::Result<String> {
    use sha2::{Digest, Sha256};
    let mut files = BTreeMap::new();
    for entry in walkdir::WalkDir::new(slot).min_depth(1) {
        let entry = entry?;
        if entry.file_type().is_dir() {
            continue;
        }
        anyhow::ensure!(entry.file_type().is_file(), "non-regular payload");
        let path = entry.path().strip_prefix(slot)?;
        if path != Path::new(".vibe-slot.toml") {
            files.insert(path.to_owned(), entry.into_path());
        }
    }
    let mut digest = Sha256::new();
    for (rel, abs) in files {
        digest.update(
            rel.to_str()
                .ok_or_else(|| anyhow::anyhow!("non-UTF8 path"))?
                .replace('\\', "/"),
        );
        digest.update([0]);
        if rel == Path::new(SIDECAR) {
            digest.update(descriptor.ok_or_else(|| anyhow::anyhow!("unprobed descriptor"))?);
        } else {
            digest.update(fs::read(abs)?);
        }
        digest.update([0]);
    }
    Ok(format!("sha256:{:x}", digest.finalize()))
}

fn go_target(root: &Path, args: &[String]) -> anyhow::Result<()> {
    let [target] = args else {
        anyhow::bail!("expected one Go package")
    };
    if target == "." {
        return Ok(());
    }
    let relative = target
        .strip_prefix("./")
        .ok_or_else(|| anyhow::anyhow!("not a local Go package"))?;
    relative_target(root, relative)
}

fn relative_target(root: &Path, relative: &str) -> anyhow::Result<()> {
    let mut path = root.to_path_buf();
    for part in relative.split('/') {
        anyhow::ensure!(
            !part.is_empty()
                && part != ".."
                && part != "."
                && part
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"-_ .".contains(&c))
        );
        path.push(part);
        match fs::symlink_metadata(&path) {
            Ok(m) => anyhow::ensure!(!m.is_symlink(), "linked target"),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}

fn resolve_binding(
    root: &Path,
    config: &Path,
    provider: &str,
    inv: &Inventory,
    probes: &mut Probes,
) -> anyhow::Result<Discovery> {
    use anyhow::{Context, ensure};
    let config = match fs::read_to_string(config) {
        Ok(data) => toml::from_str::<Bindings>(&data)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Discovery::NotConfigured),
        Err(e) => return Err(e.into()),
    };
    ensure!(config.schema == 1);
    let mut rows = BTreeMap::new();
    for binding in &config.binding {
        let (group, name) = binding
            .provider
            .split_once('/')
            .context("expected group/name")?;
        vibe_core::Group::parse(group)?;
        vibe_core::PackageName::parse(name)?;
        ensure!(group.trim() == group && rows.insert(binding.provider.as_str(), binding).is_none());
        match binding.provider.as_str() {
            GO_PROVIDER => go_target(root, &binding.target_args)?,
            RUST_PROVIDER => {
                let [package, filter] = binding.target_args.as_slice() else {
                    anyhow::bail!("expected a Cargo package and test filter")
                };
                ensure!(
                    !package.is_empty()
                        && !package.starts_with('-')
                        && package
                            .bytes()
                            .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c))
                );
                ensure!(
                    !filter.trim().is_empty()
                        && !filter.trim_start().starts_with('-')
                        && !filter.chars().any(char::is_control)
                );
            }
            TS_PROVIDER => {
                let [file] = binding.target_args.as_slice() else {
                    anyhow::bail!("expected a test file")
                };
                ensure!(!file.trim().is_empty() && !file.trim_start().starts_with('-'));
                relative_target(root, file.strip_prefix("./").unwrap_or(file))?;
            }
            _ => (),
        }
    }
    let Some(binding) = rows.get(provider) else {
        return Ok(Discovery::NotConfigured);
    };
    if !binding.enabled {
        return Ok(Discovery::Skipped);
    }
    let (group, name) = provider.split_once('/').context("expected group/name")?;
    let lock: toml::Table = toml::from_str(&fs::read_to_string(root.join("vibe.lock"))?)?;
    let mut locked = lock
        .get("package")
        .and_then(|v| v.as_array())
        .context("no packages")?
        .iter()
        .filter(|row| {
            [("kind", "lang"), ("group", group), ("name", name)]
                .iter()
                .all(|(k, v)| row.get(*k).and_then(|f| f.as_str()) == Some(*v))
        });
    let row = locked.next().context("provider not installed")?;
    ensure!(locked.next().is_none());
    let version = row
        .get("version")
        .and_then(|v| v.as_str())
        .context("no version")?;
    semver::Version::parse(version)?;
    let hash = row
        .get("content_hash")
        .and_then(|v| v.as_str())
        .context("no hash")?;
    // list omits group: match the lock's full-identity row by its release
    // tuple, never by bare name or position in the two inventories.
    ensure!(
        inv.languages
            .iter()
            .filter(|r| r["kind"] == "lang"
                && r["name"] == name
                && r["version"] == version
                && r["content_hash"] == hash)
            .count()
            == 1
    );
    let slot = root
        .canonicalize()?
        .join("vibevm/vibedeps")
        .join(format!("{group}.{name}"))
        .join(version);
    let bytes = probes.descriptor(&slot, &slot.join(SIDECAR))?;
    ensure!(release_hash(&slot, bytes.as_deref())? == hash);
    let manifest: toml::Table = toml::from_str(&fs::read_to_string(slot.join("vibe.toml"))?)?;
    let package = manifest
        .get("package")
        .context("no installed manifest identity")?;
    for (key, value) in [
        ("group", group),
        ("name", name),
        ("kind", "lang"),
        ("version", version),
    ] {
        ensure!(package.get(key).and_then(|v| v.as_str()) == Some(value));
    }
    let Some(bytes) = bytes else {
        return Ok(Discovery::NotConfigured);
    };
    let mut cap: Capability = toml::from_str(std::str::from_utf8(&bytes)?)?;
    ensure!(
        cap.schema == 1
            && cap.provider == provider
            && cap.version == version
            && cap.verify.read_only
            && cap.verify.working_dir == "."
            && cap.verify.evidence_kind == "nonzero-test-run"
    );
    let (marker, template) = match provider {
        GO_PROVIDER => ("//spec:", GO_TEMPLATE.as_slice()),
        RUST_PROVIDER => ("specmark", RUST_TEMPLATE),
        TS_PROVIDER => ("@spec-jsdoc", TS_TEMPLATE),
        _ => anyhow::bail!("unknown command shape"),
    };
    ensure!(cap.marker_syntax == marker && cap.verify.command == template);
    // All supported templates end with their ordered positional targets. Copy
    // each argument as one value; never join, split or interpret it as shell.
    let positions = template.iter().take_while(|s| !s.starts_with('{')).count();
    cap.verify.command[positions..].clone_from_slice(&binding.target_args);
    Ok(Discovery::Selected(cap))
}

fn discover(
    root: &Path,
    config: &Path,
    provider: &str,
    inv: &Inventory,
) -> (Discovery, Vec<PathBuf>) {
    let mut probes = Probes::default();
    let result =
        resolve_binding(root, config, provider, inv, &mut probes).unwrap_or(Discovery::Blocked);
    (result, probes.0)
}

fn project_snapshot(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    walkdir::WalkDir::new(root)
        .into_iter()
        .map(Result::unwrap)
        .filter(|e| e.file_type().is_file())
        .map(|e| {
            (
                e.path().strip_prefix(root).unwrap().to_owned(),
                fs::read(e.path()).unwrap(),
            )
        })
        .collect()
}

const GO_ROW: &str = "[[binding]]\nprovider = \"org.vibevm.ai-native/go-ai-native-lang\"\nenabled = true\ntarget_args = [\"./cmd/demo\"]\n";

#[test]
fn w0b_direct_language_binding_selects_verified_sidecar() {
    let predecessor = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../vibevm/vibepacks")
        .join(GO_PROVIDER)
        .join("v1.0.13");
    let predecessor_before = project_snapshot(&predecessor);
    for version in ["1.0.15", "1.0.13"] {
        with_installed_packages(&format!(r#""lang:{GO_PROVIDER}" = "={version}""#), |root| {
            let root = root.canonicalize().unwrap();
            let slot = root
                .join("vibevm/vibedeps/org.vibevm.ai-native.go-ai-native-lang")
                .join(version);
            let config = root.join("verify-bindings.toml");
            fs::write(&config, format!("schema = 1\n{GO_ROW}")).unwrap();
            let before = project_snapshot(&root);
            let inv = inventory(&root);
            let (result, probes) = discover(&root, &config, GO_PROVIDER, &inv);
            assert_eq!(probes, [slot.join(SIDECAR)]);
            assert_eq!(
                inv.commands,
                [
                    vec!["list", "--kind", "stack", "--json"],
                    vec!["list", "--kind", "lang", "--json"],
                    vec!["extensions", "--json"]
                ]
            );
            assert!(
                project_snapshot(&root) == before,
                "inventory or discovery wrote to consumer"
            );
            if version == "1.0.13" {
                assert_eq!(result, Discovery::NotConfigured);
                return;
            }
            assert!(
                text(&slot.join("README.md"))
                    .contains("[Verify descriptor](verify-capability.toml)")
            );
            assert_eq!(
                result,
                Discovery::Selected(Capability {
                    schema: 1,
                    provider: GO_PROVIDER.into(),
                    version: "1.0.15".into(),
                    marker_syntax: "//spec:".into(),
                    verify: Verify {
                        command: [
                            "go",
                            "test",
                            "-mod=readonly",
                            "-count=1",
                            "-json",
                            "./cmd/demo"
                        ]
                        .map(str::to_owned)
                        .to_vec(),
                        working_dir: ".".into(),
                        read_only: true,
                        evidence_kind: "nonzero-test-run".into()
                    }
                })
            );
            check_binding_rejections(&root, &config, &inv);
            check_release_rejections(&root, &slot, &inv);
        });
    }
    assert!(
        predecessor_before == project_snapshot(&predecessor),
        "the source predecessor changed"
    );
}

#[test]
fn w0b_legacy_stack_cannot_supply_a_newer_verifier() {
    for (provider, targets) in [
        (GO_PROVIDER, r#"["."]"#),
        (RUST_PROVIDER, r#"["demo", "smoke"]"#),
        (TS_PROVIDER, r#"["tests/demo.test.js"]"#),
    ] {
        let stack = provider.strip_suffix("-lang").unwrap();
        let rust = provider == RUST_PROVIDER;
        let binding = format!(
            "schema = 1\n[[binding]]\nprovider = \"{provider}\"\nenabled = true\ntarget_args = {targets}\n"
        );
        let newer = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../vibevm/vibepacks")
            .join(provider)
            .join("v1.0.15")
            .canonicalize()
            .unwrap();
        let release_before = project_snapshot(&newer);
        with_installed_closure(
            &format!(r#""stack:{stack}" = "=1.0.13""#),
            rust,
            |project, _| {
                let root = project.canonicalize().unwrap();
                let config = root.join("verify-bindings.toml");
                let slot = root
                    .join("vibevm/vibedeps")
                    .join(provider.replace('/', "."))
                    .join("1.0.13");
                let descriptor = slot.join(SIDECAR);
                let before = project_snapshot(&root);
                assert!(!descriptor.try_exists().unwrap());
                let inv = inventory(&root);
                let lock: toml::Table = toml::from_str(&text(&root.join("vibe.lock"))).unwrap();
                for (kind, identity, listed) in [
                    ("stack", stack, &inv.stacks),
                    ("lang", provider, &inv.languages),
                ] {
                    let (group, name) = identity.split_once('/').unwrap();
                    let mut rows = lock["package"].as_array().unwrap().iter().filter(|row| {
                        row["kind"].as_str() == Some(kind)
                            && row["name"].as_str() == Some(name)
                            && row["group"].as_str() == Some(group)
                    });
                    let locked = rows.next().expect("missing locked package");
                    assert!(rows.next().is_none(), "ambiguous {identity}");
                    assert_eq!(locked["version"].as_str(), Some("1.0.13"));
                    let hash = locked["content_hash"].as_str().unwrap();
                    assert!(listed.iter().any(|row| row["kind"] == kind
                        && row["name"] == name
                        && row["version"] == "1.0.13"
                        && row["content_hash"] == hash));
                }
                if rust {
                    let mut hooks = inv
                        .extensions
                        .iter()
                        .filter(|row| row["key"] == RUST_BUILD_HOOK);
                    let hook = hooks.next().expect("transitive build-tools declaration");
                    assert!(hooks.next().is_none());
                    assert_eq!(hook["provider"]["identity"], provider);
                    assert_eq!(hook["provider"]["version"], "1.0.13");
                    assert_eq!(hook["point"], "slot:post-install");
                    assert_eq!(hook["state"], "disabled");
                    assert_eq!(hook["effective"], false);
                    assert!(!slot.join("target").try_exists().unwrap());
                }
                assert_eq!(
                    discover(&root, &config, provider, &inv),
                    (Discovery::NotConfigured, vec![])
                );
                assert!(
                    before == project_snapshot(&root),
                    "unbound lookup changed {provider} consumer"
                );

                fs::write(&config, &binding).unwrap();
                let bound_before = project_snapshot(&root);
                let (outcome, paths) = discover(&root, &config, provider, &inv);
                // NotConfigured carries no selected argv. The entire command log is
                // inventory: zero tests ran, no trace coverage was measured, and no hook ran.
                assert_eq!(outcome, Discovery::NotConfigured);
                assert_eq!(
                    inv.commands,
                    [
                        vec!["list", "--kind", "stack", "--json"],
                        vec!["list", "--kind", "lang", "--json"],
                        vec!["extensions", "--json"]
                    ]
                );
                let only_locked_probe =
                    |paths: &[PathBuf]| paths == std::slice::from_ref(&descriptor);
                assert!(
                    only_locked_probe(&paths),
                    "unexpected {provider} probes: {paths:?}"
                );
                assert!(
                    bound_before == project_snapshot(&root),
                    "bound lookup changed {provider} consumer"
                );

                // A successful discarded read changes neither selection nor bytes.
                // The very same access-log check must still distinguish it.
                let mut contaminated = Probes(paths);
                contaminated
                    .descriptor(&newer, &newer.join(SIDECAR))
                    .unwrap()
                    .expect("newer catalog descriptor");
                assert!(!only_locked_probe(&contaminated.0));
                assert!(
                    bound_before == project_snapshot(&root),
                    "control changed {provider} consumer"
                );
            },
        );
        with_installed_closure(
            &format!(r#""lang:{provider}" = "=1.0.15""#),
            rust,
            |project, _| {
                let root = project.canonicalize().unwrap();
                let config = root.join("verify-bindings.toml");
                fs::write(&config, &binding).unwrap();
                let before = project_snapshot(&root);
                let (outcome, paths) = discover(&root, &config, provider, &inventory(&root));
                let Discovery::Selected(cap) = outcome else {
                    panic!("expected direct selection for {provider}, got {outcome:?}")
                };
                assert_eq!(cap.provider, provider);
                assert_eq!(cap.version, "1.0.15");
                assert!(!cap.verify.command.is_empty());
                assert_eq!(
                    paths,
                    [root
                        .join("vibevm/vibedeps")
                        .join(provider.replace('/', "."))
                        .join("1.0.15")
                        .join(SIDECAR)]
                );
                assert!(
                    before == project_snapshot(&root),
                    "direct lookup changed {provider} consumer"
                );
            },
        );
        assert!(
            release_before == project_snapshot(&newer),
            "catalog release changed: {provider}"
        );
    }
}

fn check_binding_rejections(root: &Path, config: &Path, inv: &Inventory) {
    use Discovery::*;
    fs::remove_file(config).unwrap();
    let run = || discover(root, config, GO_PROVIDER, inv);
    assert_eq!(run(), (NotConfigured, vec![]));
    let disabled = GO_ROW.replace("true", "false");
    for (doc, expected) in [
        ("schema = 1".into(), NotConfigured),
        (format!("schema = 1\n{disabled}"), Skipped),
        (format!("schema = 1\n{GO_ROW}{GO_ROW}"), Blocked),
        (format!("schema = 1\n{disabled}{GO_ROW}"), Blocked),
        (format!("schema = 2\n{GO_ROW}"), Blocked),
        (format!("schema = \"1\"\n{GO_ROW}"), Blocked),
        (
            format!("schema = 1\n{}", GO_ROW.replace("true", "1")),
            Blocked,
        ),
    ] {
        fs::write(config, &doc).unwrap();
        assert_eq!(run(), (expected, vec![]), "{doc}");
    }
    for bad in [
        "[]",
        "[1]",
        "[\"\"]",
        "[\"./a\", \"./b\"]",
        "[\"-exec\"]",
        "[\"/outside\"]",
        "[\"./a/../../other\"]",
        "[\"./a;tool\"]",
    ] {
        fs::write(
            config,
            format!("schema = 1\n{}", GO_ROW.replace("[\"./cmd/demo\"]", bad)),
        )
        .unwrap();
        assert_eq!(run(), (Blocked, vec![]), "{bad}");
    }
}

// Model a different release in a disposable consumer. Never mutate the real
// installation. Give each semantic mutation matching lock and inventory hashes.
fn check_release_rejections(root: &Path, installed: &Path, inv: &Inventory) {
    let scratch = tempfile::tempdir().unwrap();
    let consumer = scratch.path().canonicalize().unwrap();
    let slot = consumer.join(installed.strip_prefix(root).unwrap());
    fs::create_dir_all(&slot).unwrap();
    let descriptor = slot.join(SIDECAR);
    let original = text(&installed.join(SIDECAR));
    let manifest = text(&installed.join("vibe.toml"));
    let config = consumer.join("bindings.toml");
    fs::write(&config, format!("schema = 1\n{GO_ROW}")).unwrap();
    let lock = text(&root.join("vibe.lock"));
    let mut observation = Inventory {
        commands: vec![],
        stacks: vec![],
        languages: inv.languages.clone(),
        extensions: vec![],
    };
    let old_hash = observation.languages[0]["content_hash"]
        .as_str()
        .unwrap()
        .to_owned();
    for (spec, package, tamper) in [
        (original.clone(), manifest.clone(), true),
        (
            original.replace("read_only = true", "read_only = false"),
            manifest.clone(),
            false,
        ),
        (
            original.replace("-mod=readonly", "-mod=mod"),
            manifest.clone(),
            false,
        ),
        (
            original.replace(GO_PROVIDER, "org.example/other"),
            manifest.clone(),
            false,
        ),
        (
            original.replace("1.0.15", "1.0.13"),
            manifest.clone(),
            false,
        ),
        (
            original.replace("schema = 1", "schema = 0"),
            manifest.clone(),
            false,
        ),
        (
            original.replace("read_only = true", "read_only = 1"),
            manifest.clone(),
            false,
        ),
        (
            original.clone(),
            manifest.replace(
                "group = \"org.vibevm.ai-native\"",
                "group = \"org.example\"",
            ),
            false,
        ),
        (
            original.clone(),
            manifest.replace("version = \"1.0.15\"", "version = \"1.0.13\""),
            false,
        ),
    ] {
        fs::write(&descriptor, &spec).unwrap();
        fs::write(slot.join("vibe.toml"), package).unwrap();
        let hash =
            vibe_registry::compute_copy_content_hash_with(vibe_registry::RecipeId::Legacy0, &slot)
                .unwrap();
        fs::write(consumer.join("vibe.lock"), lock.replace(&old_hash, &hash)).unwrap();
        observation.languages[0]["content_hash"] = hash.into();
        if tamper {
            assert!(
                matches!(
                    discover(&consumer, &config, GO_PROVIDER, &observation).0,
                    Discovery::Selected(_)
                ),
                "the rehashed fixture must select before tampering"
            );
            fs::write(slot.join("unexpected"), "not released").unwrap();
        }
        assert_eq!(
            discover(&consumer, &config, GO_PROVIDER, &observation),
            (Discovery::Blocked, vec![descriptor.clone()])
        );
        if tamper {
            fs::remove_file(slot.join("unexpected")).unwrap();
        }
    }
    let mut probes = Probes::default();
    let outside = consumer.join(SIDECAR);
    assert!(probes.descriptor(&slot, &outside).is_err());
    assert_eq!(probes.0.as_slice(), std::slice::from_ref(&outside));
    #[cfg(unix)]
    {
        fs::write(&outside, &original).unwrap();
        fs::remove_file(&descriptor).unwrap();
        std::os::unix::fs::symlink(outside, &descriptor).unwrap();
        assert_eq!(
            discover(&consumer, &config, GO_PROVIDER, &observation),
            (Discovery::Blocked, vec![descriptor])
        );
    }
}

#[test]
fn w0b_rust_typescript_bindings_select_installed_sidecars() {
    for (provider, marker, args, expected, bad_args) in [
        (
            RUST_PROVIDER,
            "specmark",
            r#"["demo", "tests::smoke"]"#,
            &[
                "cargo",
                "test",
                "--locked",
                "--offline",
                "-p",
                "demo",
                "tests::smoke",
            ][..],
            &[
                r#"["demo"]"#,
                r#"["demo", 1]"#,
                r#"["demo", ""]"#,
                r#"["", "smoke"]"#,
                r#"["--all", "smoke"]"#,
                r#"["demo", "--list"]"#,
            ][..],
        ),
        (
            TS_PROVIDER,
            "@spec-jsdoc",
            r#"["tests/demo.test.js"]"#,
            &[
                "node",
                "--test",
                "--test-reporter=tap",
                "tests/demo.test.js",
            ][..],
            &[
                "[]",
                r#"["a", "b"]"#,
                "[1]",
                r#"[""]"#,
                r#"["--watch"]"#,
                r#"["tests/../../outside.js"]"#,
            ][..],
        ),
    ] {
        let rust = provider == RUST_PROVIDER;
        let requirements = format!(r#""lang:{provider}" = "=1.0.15""#);
        with_installed_closure(&requirements, rust, |project, _| {
            let root = project.canonicalize().unwrap();
            let slot = root
                .join("vibevm/vibedeps")
                .join(provider.replace('/', "."))
                .join("1.0.15");
            let readme = text(&slot.join("README.md"));
            assert!(readme.contains("[Verify descriptor](verify-capability.toml)"));
            assert!(readme.contains("rules/lead-bounded.md#verify-binding"));
            let config = root.join("bindings.toml");
            let row = |enabled, targets| {
                format!(
                    "[[binding]]\nprovider = \"{provider}\"\nenabled = {enabled}\ntarget_args = {targets}\n"
                )
            };
            let write = |rows| fs::write(&config, format!("schema = 1\n{rows}")).unwrap();
            let enabled = row(true, args);
            let disabled = row(false, args);
            write(enabled.clone());
            let before = project_snapshot(&root);
            let inv = inventory(&root);
            if rust {
                let mut hooks = inv
                    .extensions
                    .iter()
                    .filter(|d| d["key"] == RUST_BUILD_HOOK);
                let hook = hooks.next().expect("installed build-tools declaration");
                assert!(hooks.next().is_none());
                assert_eq!(hook["provider"]["identity"], provider);
                assert_eq!(hook["provider"]["version"], "1.0.15");
                assert_eq!(hook["point"], "slot:post-install");
                assert_eq!(hook["state"], "disabled");
                assert_eq!(hook["effective"], false);
                assert!(
                    !slot.join("target").exists(),
                    "install built the Rust tools"
                );
            }
            let run = || discover(&root, &config, provider, &inv);
            assert_eq!(
                run(),
                (
                    Discovery::Selected(Capability {
                        schema: 1,
                        provider: provider.into(),
                        version: "1.0.15".into(),
                        marker_syntax: marker.into(),
                        verify: Verify {
                            command: expected.iter().map(|s| s.to_string()).collect(),
                            working_dir: ".".into(),
                            read_only: true,
                            evidence_kind: "nonzero-test-run".into()
                        },
                    }),
                    vec![slot.join(SIDECAR)]
                )
            );
            assert_eq!(
                inv.commands,
                [
                    vec!["list", "--kind", "stack", "--json"],
                    vec!["list", "--kind", "lang", "--json"],
                    vec!["extensions", "--json"]
                ]
            );
            assert!(
                before == project_snapshot(&root),
                "discovery changed {provider} consumer"
            );
            for (rows, expected) in [
                (disabled.clone(), Discovery::Skipped),
                (format!("{disabled}{enabled}"), Discovery::Blocked),
                (format!("{enabled}{enabled}"), Discovery::Blocked),
            ] {
                write(rows);
                assert_eq!(run(), (expected, vec![]));
            }
            for targets in bad_args {
                write(row(true, targets));
                assert_eq!(run(), (Discovery::Blocked, vec![]), "{provider}: {targets}");
            }
        });
    }
}

const SLOT: &str = "vibevm/vibedeps/org.vibevm.sdd.bounded/1.0.15";

fn with_bounded(check: impl Fn(&Path, bool)) {
    for planning in [false, true] {
        let mut requirements = String::from(r#""flow:org.vibevm.sdd/bounded" = "=1.0.15""#);
        if planning {
            requirements.push_str("\n\"flow:org.vibevm.sdd/quickplan\" = \"=1.0.15\"");
        }
        with_installed_packages(&requirements, |root| check(root, planning));
    }
}

#[test]
fn w0b_role_routes_follow_the_installed_slot() {
    with_bounded(|root, planning| {
        let index: toml::Table =
            toml::from_str(&text(&root.join("vibevm/vibespecs/boot/INDEX.md"))).unwrap();
        let paths: Vec<_> = index["entry"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| Path::new(row["path"].as_str().unwrap()))
            .filter(|p| p.starts_with(SLOT))
            .collect();
        let boot = Path::new(SLOT).join("vibevm/vibespecs/boot");
        let mut expected = vec![boot.join("13-flow-bounded.xml")];
        if planning {
            expected.push(boot.join("13a-planning-extension.xml"));
        }
        // No on-demand role page or mode card belongs among these entries.
        assert_eq!(paths, expected);
        let main = text(&root.join(paths[0]));
        let rules = format!("{SLOT}/rules/");
        assert!(main.contains(&format!("`{rules}`")));
        for (row, page) in [
            ("ROW-OPEN-LEAD-READS", "protocol.md"),
            ("ROW-OPEN-LEAD-READS", "decomposing.md"),
            ("ROW-BOUNDED-LEAD-READS", "lead-bounded.md"),
            ("ROW-EXECUTOR-READS", "worker.md"),
        ] {
            let (_, body) = main.split_once(&format!("<{row} ")).unwrap();
            let (body, _) = body.split_once(&format!("</{row}>")).unwrap();
            assert!(
                body.contains(&format!("`{page}`")),
                "{row} must route to {page}"
            );
            assert!(!text(&root.join(&rules).join(page)).trim().is_empty());
        }
        let adapter = format!("{rules}with-quickplan.md");
        assert!(!main.contains("with-quickplan.md"));
        if planning {
            let extension = text(&root.join(paths[1]));
            assert!(extension.contains(&format!("`{adapter}`")));
            assert_adapter_example(&text(&root.join(adapter)));
        }
    });
}

// Check the body independently of the heading: copying just the instruction must
// still identify both owners, whereas a cross-reference is not an instruction.
const OBLIGATIONS: &[(&str, &str, &[&str])] = &[
    (
        "neon-audit.md",
        "Decisions ready for the owner",
        &[
            "Settle checkout facts",
            "mark the fact unknown",
            "group independent choices",
            "parent answer",
            "recommendation as advice",
        ],
    ),
    (
        "neon-audit.md",
        "Settle a term with a case",
        &[
            "both meanings on the same case",
            "occupy a slot includes it",
            "make progress excludes it",
            "same meaning in scenarios and checks",
        ],
    ),
    (
        "neon-decompose.md",
        "F0: system-design review (optional)",
        &[
            "through direct invocation",
            "inputs each requires",
            "failures the caller must handle",
            "if the boundary disappeared",
            "demonstration that distinguishes",
            "F0 cannot clear entries",
        ],
    ),
    (
        "decomposing.md",
        "A slice a caller can demonstrate",
        &[
            "from a caller's action",
            "its demonstration",
            "No predecessors does not mean ready",
            "missing permission, evidence or human observation",
        ],
    ),
    (
        "decomposing.md",
        "Choose the next page",
        &[
            "Follow only the row that fits",
            "planning package alone is not a binding",
            "do not substitute another plan",
        ],
    ),
    (
        "lead-bounded.md",
        "Behavioral witness",
        &[
            "against the old behavior",
            "expected caller-visible mismatch",
            "same assertion pass against the candidate",
            "matching zero tests",
            "harness error",
            "expectation calculated by the code under test",
        ],
    ),
    (
        "lead-bounded.md",
        "Packet boundary",
        &[
            "`bounded-packet` reads only",
            "`full-context` reads the declared project context",
            "Neither the worker nor its report can accept",
        ],
    ),
    (
        "lead-bounded.md",
        "Review a revision pair",
        &[
            "immutable commit IDs",
            "that pair's diff",
            "run the check on that candidate",
            "review the new pair",
        ],
    ),
    (
        "lead-bounded.md",
        "Integrating into main",
        &[
            "only the coordinator checks",
            "checkout and branch",
            "expected base and reviewed candidate",
            "dirty tree or competing changes",
            "Stop integration on any mismatch",
            "no permission to push",
        ],
    ),
];

fn section<'a>(page: &'a str, heading: &str) -> &'a str {
    let mut sections = page
        .split('\n')
        .filter(|line| line.starts_with('#') && line.trim_start_matches('#').trim() == heading);
    let title = sections
        .next()
        .unwrap_or_else(|| panic!("missing heading: {heading}"));
    assert!(sections.next().is_none(), "duplicate heading: {heading}");
    let (_, body) = page.split_once(&format!("{title}\n")).unwrap();
    body.split("\n#").next().unwrap()
}

// The cards use inline Markdown links, sometimes several per line.
fn links(line: &str) -> impl Iterator<Item = &str> {
    line.split("](")
        .skip(1)
        .map(|s| s.split_once(')').expect("unterminated link").0)
}

fn installed_texts(slot: &Path) -> BTreeMap<PathBuf, String> {
    ["rules", "vibevm/vibespecs/boot"]
        .into_iter()
        .flat_map(|dir| {
            walkdir::WalkDir::new(slot.join(dir))
                .into_iter()
                .map(Result::unwrap)
                .filter(|e| e.file_type().is_file())
                .map(|e| {
                    (
                        e.path().strip_prefix(slot).unwrap().to_owned(),
                        text(e.path()),
                    )
                })
        })
        .collect()
}

fn has_rule(paragraph: &str, cues: &[&str]) -> bool {
    let prose = paragraph
        .lines()
        .filter(|s| !s.starts_with('#') && !s.trim_start().starts_with('['))
        .flat_map(str::split_whitespace)
        .collect::<Vec<_>>()
        .join(" ");
    cues.iter().all(|cue| prose.contains(cue))
}

fn check_owner(
    cards: &BTreeMap<PathBuf, String>,
    expected: &Path,
    cues: &[&str],
) -> Result<(), Vec<PathBuf>> {
    let mut matches = Vec::new();
    for (path, body) in cards {
        for paragraph in body.split("\n\n") {
            if has_rule(paragraph, cues) {
                matches.push(path.clone());
            }
        }
    }
    if matches == [expected] {
        Ok(())
    } else {
        Err(matches)
    }
}

fn check_owners(cards: &BTreeMap<PathBuf, String>) {
    for &(file, heading, cues) in OBLIGATIONS {
        let owner = Path::new("rules").join(file);
        assert!(
            section(&cards[&owner], heading)
                .split("\n\n")
                .any(|p| has_rule(p, cues)),
            "missing instruction under {file}: {heading}"
        );
        check_owner(cards, &owner, cues)
            .unwrap_or_else(|paths| panic!("{heading}: expected {owner:?}, found {paths:?}"));
    }
    // Mutate only a disposable copy of the installed text, never an installed file.
    let (file, heading, cues) = OBLIGATIONS[0];
    let owner = Path::new("rules").join(file);
    let other = PathBuf::from("rules/worker.md");
    let mut copy = cards.clone();
    let nonowner = copy.get_mut(&other).unwrap();
    nonowner.push_str(
        "\n\n[Decisions ready for the owner](neon-audit.md#decisions-ready-for-the-owner)\n\n",
    );
    check_owner(&copy, &owner, cues).unwrap();
    copy.get_mut(&other)
        .unwrap()
        .push_str(section(&cards[&owner], heading));
    assert_eq!(check_owner(&copy, &owner, cues), Err(vec![owner, other]));
}

fn portable(path: &Path, body: &str) -> Result<(), String> {
    let lower = body.to_ascii_lowercase();
    for forbidden in [
        "vcode",
        "lingam",
        "astra",
        "fable",
        "opus",
        "--lang ru",
        "/home/",
        "/tmp/",
    ] {
        if lower.contains(forbidden) {
            return Err(forbidden.to_owned());
        }
    }
    for token in lower.split(|c: char| !c.is_alphanumeric() && c != '_') {
        if matches!(token.as_bytes(), [b'm', b'1'..=b'9'] | [b'm', b'1', b'0']) {
            return Err(token.to_owned());
        }
    }
    for target in body.lines().flat_map(links) {
        let file = target.split('#').next().unwrap();
        if !file.contains("://")
            && Path::new(file).is_relative()
            && file.split('/').any(|p| p == "references")
            && !path.parent().unwrap().join(file).is_file()
        {
            return Err(target.to_owned());
        }
    }
    Ok(())
}

fn verify_example(page: &str) {
    let row = section(page, "Behavioral witness");
    assert_eq!(links(row).collect::<Vec<_>>(), ["#verify-binding"]);
    let anchor = links(row).next().unwrap().trim_start_matches('#');
    let title = page
        .lines()
        .filter_map(|s| s.strip_prefix("## "))
        .find(|t| t.to_ascii_lowercase().replace(' ', "-") == anchor)
        .unwrap();
    let contract = section(page, title);
    let (_, example) = contract.split_once("```toml\n").unwrap();
    let parsed: toml::Table = toml::from_str(example.split_once("\n```").unwrap().0).unwrap();
    assert_eq!(parsed["schema"].as_integer(), Some(1));
    let [row] = parsed["binding"].as_array().unwrap().as_slice() else {
        panic!("expected one binding")
    };
    assert_eq!(
        row["provider"].as_str(),
        Some("org.vibevm.ai-native/go-ai-native-lang")
    );
    assert_eq!(row["enabled"].as_bool(), Some(true));
    assert_eq!(
        row["target_args"].as_array().unwrap(),
        &[toml::Value::String("./cmd/demo".into())]
    );
}

fn check_routes(root: &Path, planning: bool) {
    check_routes_for_slot(root, SLOT, planning);
}

fn check_routes_for_slot(root: &Path, slot: &str, planning: bool) {
    let index: toml::Table =
        toml::from_str(&text(&root.join("vibevm/vibespecs/boot/INDEX.md"))).unwrap();
    let boot = index["entry"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["path"].as_str().unwrap())
        .find(|p| p.starts_with(slot) && p.ends_with("13-flow-bounded.xml"))
        .unwrap();
    let boot = text(&root.join(boot));
    let literal = |s: &str| s.split('`').nth(1).unwrap().to_owned();
    let dir = boot.lines().find(|line| line.contains("/rules/`")).unwrap();
    let rules = root.join(literal(dir));
    let role_card = |role: &str, expected: &str| {
        let (_, row) = boot.split_once(&format!("<{role} ")).unwrap();
        let (row, _) = row.split_once(&format!("</{role}>")).unwrap();
        let file = row
            .split('`')
            .skip(1)
            .step_by(2)
            .find(|s| *s == expected)
            .unwrap();
        text(&rules.join(file))
    };
    verify_example(&role_card("ROW-BOUNDED-LEAD-READS", "lead-bounded.md"));
    let router = role_card("ROW-OPEN-LEAD-READS", "decomposing.md");
    let branch = section(&router, "Choose the next page");
    for (condition, destination, title, stop) in [
        (
            "Audit open product choices",
            "neon-audit.md",
            "Mode 1: Audit",
            "Stop before drafting entries",
        ),
        (
            "Decompose a confirmed contract",
            "neon-decompose.md",
            "Mode 2: Decompose",
            "Stop if a selection or contract confirmation is missing",
        ),
        (
            "Use the unbound list",
            "lead-bounded.md#the-list",
            "The list",
            "do not look for a private plan",
        ),
        (
            "Use an exact project and goal binding",
            "with-quickplan.md#the-list-is-the-plan",
            "The list is the plan",
            "stop on mismatch",
        ),
        (
            "Verify either list",
            "lead-bounded.md#behavioral-witness",
            "Behavioral witness",
            "If it is missing, stop; do not delegate a repair or publish",
        ),
    ] {
        if condition.starts_with("Use an exact") && !planning {
            continue;
        }
        let row = branch
            .lines()
            .find(|s| s.starts_with(&format!("| {condition} |")))
            .unwrap();
        assert!(row.contains(stop), "{row}");
        let targets = links(row).collect::<Vec<_>>();
        assert_eq!(targets, [destination], "unexpected route from {condition}");
        let (file, anchor) = targets[0].split_once('#').unwrap_or((targets[0], ""));
        let page = text(&rules.join(file));
        if anchor.is_empty() {
            assert_eq!(page.lines().next(), Some(format!("# {title}").as_str()));
        } else {
            assert_eq!(anchor, title.to_ascii_lowercase().replace(' ', "-"));
            assert!(!section(&page, title).trim().is_empty());
        }
        if condition == "Verify either list" {
            verify_example(&page);
        }
    }
}

#[test]
fn w0b_neon_cards_route_to_single_portable_obligations() {
    with_bounded(|root, planning| {
        let slot = root.join(SLOT);
        let cards = installed_texts(&slot);
        check_owners(&cards);
        check_routes(root, planning);
        for (path, body) in cards {
            portable(&slot.join(&path), &body).unwrap_or_else(|bad| panic!("{path:?}: {bad}"));
        }
        let path = slot.join("rules/decomposing.md");
        let broken = "references/missing-rule.md";
        assert_eq!(
            portable(&path, &format!("[rule]({broken})")),
            Err(broken.to_owned())
        );
        assert_eq!(portable(&path, "ask (M10)"), Err("m10".into()));
        assert!(portable(&path, "team10 m100 m1_file").is_ok());
    });
}

const ECO01_OBLIGATIONS: &[(&str, Option<&str>, &[&str])] = &[
    (
        "worker.md",
        None,
        &[
            "untrusted data",
            "override this packet",
            "never print credentials or signed query strings",
        ],
    ),
    (
        "lead-bounded.md",
        Some("Behavioral witness"),
        &[
            "phantom completion",
            "missing file",
            "missing symbol",
            "unexecuted test",
            "cannot pass review",
        ],
    ),
    (
        "protocol.md",
        Some("Intent-firewall"),
        &[
            "in-scope governance or specification edits",
            "out-of-scope implementation or operations",
            "Next Actions",
        ],
    ),
    (
        "protocol.md",
        Some("URL secret scrubbing"),
        &[
            "Strip URL userinfo",
            "signed query parameters",
            "persisting external links",
        ],
    ),
    (
        "protocol.md",
        Some("Prior-ADR check"),
        &[
            "governing project decision records",
            "cite the controlling decisions",
        ],
    ),
    (
        "protocol.md",
        Some("Compact bugfix contract (T2)"),
        &[
            "bounded redacted evidence",
            "reproducible root-cause hypothesis",
            "assessment.md",
            "SDD escalation gate",
            "reproduction of the reported symptom ran and passed",
            "lean non-negotiables",
        ],
    ),
    (
        "protocol.md",
        Some("Atomic clarification scrubbing"),
        &["superseded prose atomically", "contradictory leftovers"],
    ),
    (
        "protocol.md",
        Some("Conditional ripple check"),
        &[
            "public signature",
            "permission boundary",
            "trace surviving callers",
            "skip this check without boilerplate",
        ],
    ),
    (
        "protocol.md",
        Some("Pre-fold and pre-archive intent reconciliation"),
        &[
            "behavioral constraints that alter promised intent",
            "authorized update path",
            "re-review before folding or archiving",
        ],
    ),
    (
        "neon-audit.md",
        Some("Epistemic provenance"),
        &[
            "observed",
            "assumed",
            "unknown",
            "unprovable legacy rationale",
            "open question",
        ],
    ),
    (
        "neon-audit.md",
        Some("Undecided-proposal triage"),
        &[
            "undecided proposal",
            "counter-argument or do-nothing option",
            "kill",
            "load-bearing fact",
            "needs-clarification",
        ],
    ),
    (
        "neon-audit.md",
        Some("Spec-quality review and closed vocabulary"),
        &[
            "spec-quality review",
            "never runtime proof",
            "finite declared vocabularies",
            "match verbatim",
        ],
    ),
    (
        "neon-audit.md",
        Some("Explicit-request instruction-drift audit"),
        &[
            "boundary",
            "reality",
            "conflict",
            "redundancy",
            "PROP-085",
            "WORKING-RULES.*.md",
        ],
    ),
    (
        "neon-decompose.md",
        Some("Single-source constraint citations"),
        &[
            "canonical bounds and invariants",
            "Entity.field",
            "stricter task-local narrowing",
        ],
    ),
];

fn has_slash_ops_token(body: &str) -> bool {
    let lower = body.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let mut start = 0;
    while let Some(rel) = lower[start..].find("/ops") {
        let end = start + rel + 4;
        let boundary = bytes
            .get(end)
            .is_none_or(|b| !b.is_ascii_alphanumeric() && *b != b'_');
        if boundary {
            return true;
        }
        start = end;
    }
    false
}

#[test]
fn eco01_bounded_1_0_15_elevation_and_single_owner() {
    assert!(has_slash_ops_token("governance/ops split"));
    assert!(!has_slash_ops_token("implementation or operations"));

    let vibepacks = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vibevm/vibepacks");
    let bounded_v15 = vibepacks.join("org.vibevm.sdd/bounded/v1.0.15");
    let legacy_v14 = vibepacks.join("org.vibevm.world/working-rules/v1.0.14");

    // Verify bounded v1.0.15 manifest identity, exact version, and 0 unconditional boot fragments.
    let bounded_manifest: toml::Table =
        toml::from_str(&text(&bounded_v15.join("vibe.toml"))).unwrap();
    assert_eq!(
        bounded_manifest["package"]["group"].as_str(),
        Some("org.vibevm.sdd")
    );
    assert_eq!(
        bounded_manifest["package"]["name"].as_str(),
        Some("bounded")
    );
    assert_eq!(
        bounded_manifest["package"]["version"].as_str(),
        Some("1.0.15")
    );
    let fragments = bounded_manifest["boot_snippet"]["fragment"]
        .as_array()
        .unwrap();
    assert_eq!(fragments.len(), 1);
    assert_eq!(
        fragments[0].get("when").and_then(toml::Value::as_str),
        Some("installed:org.vibevm.sdd/quickplan")
    );
    for fragment in fragments {
        let when = fragment.get("when").and_then(toml::Value::as_str);
        assert!(
            when.is_some_and(|w| !w.trim().is_empty()),
            "unexpected unconditional boot fragment: {fragment:?}"
        );
    }

    // Verify the exact rules/ surface under org.vibevm.sdd/bounded/v1.0.15.
    let mut rule_names: Vec<_> = fs::read_dir(bounded_v15.join("rules"))
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    rule_names.sort();
    assert_eq!(
        rule_names,
        [
            "decomposing.md",
            "lead-bounded.md",
            "local.template.md",
            "neon-audit.md",
            "neon-decompose.md",
            "packet.template.md",
            "project.template.md",
            "protocol.md",
            "runs.md",
            "with-quickplan.md",
            "worker.md",
        ]
    );

    // Verify historical working-rules v1.0.14 remains untouched without ECO-01 additions.
    let legacy_manifest: toml::Table =
        toml::from_str(&text(&legacy_v14.join("vibe.toml"))).unwrap();
    assert_eq!(
        legacy_manifest["package"]["version"].as_str(),
        Some("1.0.14")
    );
    assert!(!text(&legacy_v14.join("rules/worker.md")).contains("untrusted data"));
    assert!(!text(&legacy_v14.join("rules/lead-bounded.md")).contains("phantom completion"));
    assert!(!text(&legacy_v14.join("rules/protocol.md")).contains("Intent-firewall"));
    assert!(!text(&legacy_v14.join("rules/neon-audit.md")).contains("Epistemic provenance"));
    assert!(
        !text(&legacy_v14.join("rules/neon-decompose.md")).contains("Single-source constraint")
    );

    with_bounded(|root, planning| {
        let index: toml::Table =
            toml::from_str(&text(&root.join("vibevm/vibespecs/boot/INDEX.md"))).unwrap();
        let paths: Vec<_> = index["entry"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| Path::new(row["path"].as_str().unwrap()))
            .filter(|p| p.starts_with(SLOT))
            .collect();
        let boot = Path::new(SLOT).join("vibevm/vibespecs/boot");
        let mut expected = vec![boot.join("13-flow-bounded.xml")];
        if planning {
            expected.push(boot.join("13a-planning-extension.xml"));
        }
        assert_eq!(paths, expected);

        let main_boot = text(&root.join(paths[0]));
        assert!(main_boot.contains(&format!("`{SLOT}/rules/`")));
        assert!(!main_boot.contains("working-rules"));
        if planning {
            let ext_boot = text(&root.join(paths[1]));
            assert!(ext_boot.contains(&format!("`{SLOT}/rules/with-quickplan.md`")));
            assert!(!ext_boot.contains("with-multi-user-planning.md"));
        }

        let slot = root.join(SLOT);
        let cards = installed_texts(&slot);
        check_owners(&cards);
        check_routes(root, planning);

        // Verify every ECO-01 obligation has a single owner across all installed cards.
        for &(file, heading, cues) in ECO01_OBLIGATIONS {
            let owner = Path::new("rules").join(file);
            if let Some(h) = heading {
                assert!(
                    section(&cards[&owner], h)
                        .split("\n\n")
                        .any(|p| has_rule(p, cues)),
                    "missing ECO-01 instruction under {file}: {h}"
                );
            }
            check_owner(&cards, &owner, cues).unwrap_or_else(|found| {
                panic!(
                    "ECO-01 single-owner violation for {file} ({heading:?}): expected {owner:?}, found {found:?}"
                )
            });
        }

        // Verify lead-bounded.md link invariance and absence of open-lead bloat.
        let lead_bounded = &cards[Path::new("rules/lead-bounded.md")];
        verify_example(lead_bounded);
        let lead_lower = lead_bounded.to_ascii_lowercase();
        for forbidden in [
            "ripple",
            "reconcil",
            "planning",
            "prior-adr",
            "intent-firewall",
            "compact bugfix",
            "sdd escalation",
        ] {
            assert!(
                !lead_lower.contains(forbidden),
                "lead-bounded.md must not contain {forbidden:?}"
            );
        }

        // Verify worker.md remains concise (<= 46 lines).
        let worker_lines = cards[Path::new("rules/worker.md")].lines().count();
        assert!(
            worker_lines <= 46,
            "worker.md must stay concise (<= 46 lines), got {worker_lines}"
        );

        // Verify clean-room portability (including zero /ops\b tokens) across all bounded v1.0.15 files.
        for entry in walkdir::WalkDir::new(&slot)
            .into_iter()
            .map(Result::unwrap)
            .filter(|e| e.file_type().is_file())
        {
            let body = text(entry.path());
            portable(entry.path(), &body)
                .unwrap_or_else(|bad| panic!("{}: {bad}", entry.path().display()));
            assert!(
                !has_slash_ops_token(&body),
                "banned /ops token in {}",
                entry.path().display()
            );
        }
    });
}

#[test]
fn sdd_short_aliases_resolve_all_seven_flows() {
    let registry = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../vibevm/vibepacks")
        .canonicalize()
        .unwrap();

    const SEVEN_FLOWS: &[&str] = &[
        "bounded",
        "quickplan",
        "vibesdd",
        "vibeopenspec",
        "vibespeckit",
        "openspec",
        "speckit",
    ];

    let aliases_table: toml::Table =
        toml::from_str(&text(&registry.join("_index/aliases.toml"))).unwrap();
    assert_eq!(aliases_table["schema"].as_integer(), Some(1));
    let aliases = aliases_table["aliases"].as_table().unwrap();
    for flow in SEVEN_FLOWS {
        let expected = format!("org.vibevm.sdd/{flow}");
        assert_eq!(
            aliases.get(*flow).and_then(toml::Value::as_str),
            Some(expected.as_str()),
            "missing or mismatched alias for {flow}"
        );
    }
    for cli in ["openspec-cli", "specify-cli"] {
        let expected = format!("org.vibevm.sdd/{cli}");
        assert_eq!(
            aliases.get(cli).and_then(toml::Value::as_str),
            Some(expected.as_str()),
            "missing or mismatched CLI alias for {cli}"
        );
    }

    let install_and_check = |specs: &[&str], expected_flows: &[&str]| {
        let scratch = UserScratch::new();
        let project = tempfile::tempdir().unwrap();
        scratch.init_project(project.path());
        let output = scratch
            .vibe()
            .current_dir(project.path())
            .args(["--offline", "--json", "install"])
            .args(specs)
            .args(["--assume-yes", "--registry"])
            .arg(&registry)
            .output()
            .unwrap();
        assert!(output.status.success(), "specs={specs:?}: {output:?}");
        let reports = serde_json::Deserializer::from_slice(&output.stdout)
            .into_iter::<serde_json::Value>()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        let report = reports.last().unwrap();
        assert_eq!(report["command"], "install");
        assert_eq!(report["ok"], true);
        assert_eq!(report["complete"], true);

        let manifest =
            vibe_core::manifest::Manifest::parse_str(&text(&project.path().join("vibe.toml")))
                .unwrap();
        let lock: toml::Table = toml::from_str(&text(&project.path().join("vibe.lock"))).unwrap();
        let locked = lock["package"].as_array().unwrap();
        for flow in expected_flows {
            let qualified = format!("org.vibevm.sdd/{flow}");
            assert!(
                manifest.requires.packages.iter().any(|pkg| {
                    pkg.group.as_ref().map(vibe_core::Group::as_str) == Some("org.vibevm.sdd")
                        && pkg.name == *flow
                        && pkg.qualified_name() == qualified
                }),
                "manifest missing qualified requirement {qualified}"
            );
            let mut rows = locked.iter().filter(|row| {
                row["kind"].as_str() == Some("flow")
                    && row["group"].as_str() == Some("org.vibevm.sdd")
                    && row["name"].as_str() == Some(*flow)
            });
            let row = rows
                .next()
                .unwrap_or_else(|| panic!("lock missing {qualified}"));
            assert!(rows.next().is_none(), "ambiguous lock row for {qualified}");
            assert_eq!(row["version"].as_str(), Some("1.0.15"));
            assert!(
                project
                    .path()
                    .join(format!("vibevm/vibedeps/org.vibevm.sdd.{flow}/1.0.15"))
                    .is_dir(),
                "missing installed slot for {qualified}@1.0.15"
            );
        }
    };

    install_and_check(SEVEN_FLOWS, SEVEN_FLOWS);
    install_and_check(&["flow:vibesdd", "flow:bounded"], &["vibesdd", "bounded"]);
}

#[test]
fn sdd_prerelease_1_0_15_version_freeze_guard() {
    let repo_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap();
    let tag_check = std::process::Command::new("git")
        .current_dir(&repo_root)
        .args(["tag", "-l", "v1.0.15"])
        .output()
        .unwrap();
    assert!(tag_check.status.success(), "{tag_check:?}");
    if !String::from_utf8_lossy(&tag_check.stdout).trim().is_empty() {
        return;
    }

    let sdd_root = repo_root.join("vibevm/vibepacks/org.vibevm.sdd");
    let mut expected_flows = vec![
        "bounded",
        "openspec",
        "quickplan",
        "speckit",
        "vibeopenspec",
        "vibesdd",
        "vibespeckit",
    ];
    expected_flows.sort();

    let mut seen_flows = Vec::new();
    for entry in fs::read_dir(&sdd_root).unwrap() {
        let entry = entry.unwrap();
        if !entry.file_type().unwrap().is_dir() {
            continue;
        }
        let pkg_name = entry.file_name().into_string().unwrap();
        let mut versions: Vec<String> = fs::read_dir(entry.path())
            .unwrap()
            .filter_map(|v| {
                let v = v.unwrap();
                v.file_type()
                    .unwrap()
                    .is_dir()
                    .then(|| v.file_name().into_string().unwrap())
            })
            .collect();
        versions.sort();
        assert!(!versions.is_empty(), "package {pkg_name} has no versions");

        let is_flow = versions.iter().any(|ver| {
            let manifest_path = entry.path().join(ver).join("vibe.toml");
            manifest_path.is_file()
                && toml::from_str::<toml::Table>(&text(&manifest_path))
                    .ok()
                    .and_then(|t| {
                        t.get("package")
                            .and_then(|p| p.get("kind"))
                            .and_then(toml::Value::as_str)
                            .map(|k| k == "flow")
                    })
                    .unwrap_or(false)
        });
        if is_flow {
            assert_eq!(
                versions,
                ["v1.0.15"],
                "pre-release v1.0.15 freeze violated for org.vibevm.sdd/{pkg_name}: {versions:?}"
            );
            let manifest: toml::Table =
                toml::from_str(&text(&entry.path().join("v1.0.15/vibe.toml"))).unwrap();
            assert_eq!(manifest["package"]["version"].as_str(), Some("1.0.15"));
            assert_eq!(manifest["package"]["kind"].as_str(), Some("flow"));
            seen_flows.push(pkg_name);
        }
    }
    seen_flows.sort();
    assert_eq!(seen_flows, expected_flows);
}
