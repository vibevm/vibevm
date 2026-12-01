//! The `slot_integrity = verify` spot-check (PROP-011 §2.3/§5.2) driven
//! through the real plan → apply pipeline: under `verify` a present slot
//! whose `content_hash` matches the resolution's is accepted WITHOUT the
//! materialisation pass (the spot-check replaces the work), and a diverged slot is
//! re-materialised with a warn line naming the package and both hashes.
//! `trust-presence` keeps skipping by presence alone.
//!
//! Sentinels under `target/` exercise the ownership boundary: they are absent
//! from `.vibe-slot.toml`, so both a verified skip and a diff materialisation
//! preserve them. Outcome accounting distinguishes those paths; the sentinels
//! cannot flip the recorded-payload verdict being measured.
//!
//! Integration-grain because the crate sets `[lib] test = false` (Windows
//! UAC installer detection, PROP-007 §9.5): the binary name carries no
//! `install` substring.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use tempfile::TempDir;
use vibe_core::manifest::{Manifest, SpecFormat};
use vibe_core::progress::{Progress, ProgressEvent, ProgressEventKind, ProgressObserver};
use vibe_core::user_config::SlotIntegrity;
use vibe_core::{ContentHash, Group, PackageRef};
use vibe_install::{InstallRequest, InstallSource, NullObserver, Plan, PlanEvent, PlanObserver};
use vibe_registry::{CachedPackage, RegistryError, ResolvedPackage, compute_content_hash};
use vibe_resolver::{FeatureRequest, ResolvedGraph, ResolvedNode, SolveError};
use vibe_workspace::install::{ResolvedDep, SlotCheck, SlotVerifier};

mod fetched {
    pub struct Fetched {
        pub cached: vibe_registry::CachedPackage,
    }
}

#[path = "../src/slot_verify.rs"]
mod production_slot_verify;
#[path = "support/slot_apply.rs"]
mod slot_apply;

#[path = "support/retained.rs"]
mod retained;

/// The temp directory registry under the fixture root, beside the project.
const REGISTRY: &str = "registry";

/// An [`InstallSource`] serving two immutable fixture packages from temp
/// trees with REAL `vibe-registry` content hashes — the fixture dir is
/// both `cache_dir` and the materialisation source, exactly the shape a
/// store-backed fetch hands the pipeline. `~/.vibe` is never touched:
/// `resolve_and_fetch` ignores the store root it is handed.
struct FixtureSource {
    fixtures: PathBuf,
    graph: ResolvedGraph,
    solves: AtomicUsize,
}

#[derive(Default)]
struct ProgressLog(Mutex<Vec<ProgressEventKind>>);

impl ProgressObserver for ProgressLog {
    fn observe(&self, event: ProgressEvent) {
        self.0.lock().unwrap().push(event.kind);
    }
}

struct ObservedPlan(Progress);

impl PlanObserver for ObservedPlan {
    fn on(&self, _event: PlanEvent) {}

    fn progress(&self) -> Progress {
        self.0.clone()
    }
}

impl FixtureSource {
    fn registry(&self) -> PathBuf {
        self.fixtures.join(REGISTRY)
    }

    fn package_dir(&self, name: &str) -> PathBuf {
        self.registry().join("org.vibevm").join(name).join("v1.0.0")
    }
}

impl InstallSource for FixtureSource {
    fn source_solve_limits(&self) -> Result<vibe_resolver::SourceSolveLimits, SolveError> {
        retained::limits()
    }

    fn solve_metadata(
        &self,
        request: &vibe_resolver::SourceSolveRequest<'_>,
    ) -> Result<vibe_resolver::SourceResolvedGraph, SolveError> {
        self.solves.fetch_add(1, Ordering::SeqCst);
        // This fixture source never held lock authority: its legacy `solve`
        // ignored `vibe.lock` and served the immutable fixture graph. A plain
        // explicit directory registry has no held owner able to replay the
        // fixture's synthetic lock rows, so the reinstall solve keeps that
        // historical non-authoritative shape instead of refusing every row.
        retained::solve(
            &self.registry(),
            &vibe_resolver::SourceSolveRequest {
                selected_roots: request.selected_roots,
                roots: request.roots,
                held_roots: request.held_roots,
                authoritative_locked: &[],
                activated: request.activated,
                limits: request.limits,
                configuration: request.configuration,
                blocked: request.blocked,
                recommends: request.recommends,
            },
        )
    }

    fn acquire_candidate_for_install(
        &self,
        candidate: &vibe_registry::source_candidates::RetainedSourceCandidate,
        store_root: &Path,
        expected_hash: Option<&str>,
        slot: &Path,
        progress: &vibe_core::progress::Progress,
    ) -> Result<vibe_registry::PackageAcquisition, RegistryError> {
        self.acquire_for_install(
            &retained::exact(candidate),
            store_root,
            expected_hash,
            slot,
            progress,
        )
    }

    fn resolve_and_fetch(
        &self,
        pkgref: &PackageRef,
        _store_root: &Path,
        _expected_hash: Option<&str>,
    ) -> Result<CachedPackage, RegistryError> {
        let dir = self.package_dir(pkgref.name.as_str());
        let manifest = Manifest::read(dir.join(Manifest::FILENAME)).map_err(|e| {
            RegistryError::MalformedMeta {
                path: dir.join(Manifest::FILENAME),
                reason: e.to_string(),
            }
        })?;
        let version = manifest
            .package
            .as_ref()
            .expect("fixture [package]")
            .version
            .clone();
        let group = pkgref
            .group
            .clone()
            .unwrap_or_else(|| Group::parse("org.vibevm").unwrap());
        let content_hash = compute_content_hash(&dir)?;
        Ok(CachedPackage {
            locked_selection: None,
            route_publication: vibe_core::RoutePublication::Local,
            recorded_source_kind: None,
            store_reused: None,
            acquisition: None,
            resolved: ResolvedPackage {
                group,
                name: pkgref.name.to_string(),
                version,
                source_dir: dir.clone(),
            },
            cache_dir: dir,
            manifest,
            content_hash,
            source_uri: format!("https://example.test/{}.git", pkgref.name),
            fetched_from: None,
            registry_name: Some("test".to_string()),
            source_ref: Some("v1.0.0".to_string()),
            resolved_commit: None,
            overridden: false,
            is_git_source: false,
            is_path_source: false,
            is_embedded: false,
            is_local: false,
            via_redirect: None,
            template: None,
            via_channel: None,
        })
    }

    fn solve(&self, _roots: &[PackageRef]) -> Result<ResolvedGraph, SolveError> {
        self.solves.fetch_add(1, Ordering::SeqCst);
        Ok(self.graph.clone())
    }

    fn manifest_of(&self, pkg: &PackageRef) -> Result<Manifest, SolveError> {
        let path = self.package_dir(pkg.name.as_str()).join(Manifest::FILENAME);
        Manifest::read(path)
            .map_err(|error| vibe_resolver::DepProviderError::Other(error.to_string()).into())
    }

    fn solve_masked(
        &self,
        _roots: &[PackageRef],
        _blocked: &BTreeSet<(String, String)>,
    ) -> Result<ResolvedGraph, SolveError> {
        Ok(self.graph.clone())
    }

    fn materialise_in_place(
        &self,
        _pkgref: &PackageRef,
        _slot: &Path,
    ) -> Result<vibe_registry::InPlaceMaterialised, RegistryError> {
        panic!("no in-place packages in this fixture");
    }
}

fn write(root: &Path, rel: &str, body: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
}

/// One fixture package: a manifest plus a spec file with distinct bytes.
fn fixture_pkg(fixtures: &Path, name: &str, body: &str) {
    let requires = if name == "pkg-a" {
        "\n[requires.packages]\n\"org.vibevm/pkg-b\" = \"^1\"\n"
    } else {
        ""
    };
    write(
        fixtures,
        &format!("{REGISTRY}/org.vibevm/{name}/v1.0.0/vibe.toml"),
        &format!(
            "[package]\ngroup = \"org.vibevm\"\nname = \"{name}\"\nkind = \"flow\"\nversion = \"1.0.0\"\n{requires}"
        ),
    );
    write(
        fixtures,
        &format!(
            "{REGISTRY}/org.vibevm/{name}/v1.0.0/{}/flows/{name}/SPEC.md",
            vibe_core::machine_json_path(&vibe_core::layout::current_specs_root())
        ),
        body,
    );
}

/// The resolved graph: root `pkg-a` depending on transitive `pkg-b`.
fn two_package_graph() -> ResolvedGraph {
    let group = Group::parse("org.vibevm").unwrap();
    ResolvedGraph {
        packages: vec![
            ResolvedNode {
                group: group.clone(),
                name: "pkg-a".to_string(),
                version: semver::Version::parse("1.0.0").unwrap(),
                dependencies: vec![PackageRef::parse("org.vibevm/pkg-b").unwrap()],
                is_root: true,
            },
            ResolvedNode {
                group,
                name: "pkg-b".to_string(),
                version: semver::Version::parse("1.0.0").unwrap(),
                dependencies: vec![],
                is_root: false,
            },
        ],
    }
}

fn request() -> InstallRequest {
    InstallRequest {
        // An explicit root always runs the full pipeline (PROP-011 §2.2's
        // freshness skip serves the bare install-from-manifest shape), so
        // every run here reaches the materialise pass and its spot-check.
        roots: vec![PackageRef::parse("org.vibevm/pkg-a").unwrap()],
        features: FeatureRequest::default(),
        language: None,
        exact: false,
        generated_by: "vibe test".to_string(),
        offline: false,
        no_recommends: false,
    }
}

fn run_install(
    source: &FixtureSource,
    project: &Path,
    integrity: SlotIntegrity,
) -> vibe_install::ApplyReport {
    let plan =
        vibe_install::plan(source, project, request(), &NullObserver).expect("plan succeeds");
    let planned = match plan {
        Plan::Ready(p) => p,
        Plan::Fresh => panic!("explicit-root install must produce a real resolution, not Fresh"),
    };
    slot_apply::apply_unwrapped(source, project, *planned, integrity).expect("apply succeeds")
}

fn run_install_format(
    source: &FixtureSource,
    project: &Path,
    integrity: SlotIntegrity,
    spec_format: SpecFormat,
) -> vibe_install::ApplyReport {
    let plan =
        vibe_install::plan_with_spec_format(source, project, request(), spec_format, &NullObserver)
            .expect("plan succeeds");
    let planned = match plan {
        Plan::Ready(p) => p,
        Plan::Fresh => panic!("explicit-root install must produce a real resolution, not Fresh"),
    };
    slot_apply::apply_with_spec_format(source, project, *planned, integrity, spec_format)
        .map_err(slot_apply::inner_failure)
        .expect("apply succeeds")
}

/// Two immutable fixture packages beside a fresh, uninstalled project.
fn fresh_project(pkg_b_spec: &str) -> (FixtureSource, TempDir, PathBuf) {
    let outer = TempDir::new().unwrap();
    fixture_pkg(outer.path(), "pkg-a", "# package A content\n");
    fixture_pkg(outer.path(), "pkg-b", pkg_b_spec);
    write(
        outer.path(),
        "project/vibe.toml",
        "[project]\nname = \"demo\"\nversion = \"0.0.1\"\n",
    );
    // The fixtures live beside (not under) the project dir, so the source
    // is immutable — an outside-`file://` shape that keeps the fast path.
    let source = FixtureSource {
        fixtures: outer.path().to_path_buf(),
        graph: two_package_graph(),
        solves: AtomicUsize::new(0),
    };
    let project = outer.path().join("project");
    (source, outer, project)
}

fn installed_project(integrity: SlotIntegrity) -> (FixtureSource, TempDir, PathBuf) {
    let (source, outer, project) = fresh_project("# package B content\n");
    let first = run_install(&source, &project, integrity);
    assert_eq!(
        first.outcome.materialised.len(),
        2,
        "the first install materialises both slots"
    );
    (source, outer, project)
}

const SLOT_A: &str = "vibevm/vibedeps/org.vibevm.pkg-a/1.0.0";
const SLOT_B: &str = "vibevm/vibedeps/org.vibevm.pkg-b/1.0.0";
const DUPLICATE_FACT: &str = "# H {#h}\n\n@fact:DUP one\n\n@fact:DUP two\n";

#[test]
fn strict_conversion_off_reports_the_row_and_installs() {
    let (source, _outer, project) = fresh_project(DUPLICATE_FACT);
    let report = run_install_format(&source, &project, SlotIntegrity::Verify, SpecFormat::Xml);
    let [row] = report.outcome.conversion_fallbacks.as_slice() else {
        panic!(
            "expected one fallback, got {:?}",
            report.outcome.conversion_fallbacks
        );
    };
    assert_eq!(row.package, "org.vibevm/pkg-b");
    assert_eq!(row.version, "1.0.0");
    assert_eq!(
        row.file,
        format!(
            "{}/flows/pkg-b/SPEC.md",
            vibe_core::machine_json_path(&vibe_core::layout::current_specs_root())
        )
    );
    assert_eq!(row.kept_format, SpecFormat::Markdown);
    assert!(project.join("vibe.lock").is_file());
}

#[test]
fn strict_conversion_refuses_before_the_lock_and_rolls_back() {
    let (source, _outer, project) = fresh_project(DUPLICATE_FACT);
    let manifest = project.join("vibe.toml");
    let before = fs::read(&manifest).unwrap();
    let Plan::Ready(mut planned) = vibe_install::plan_with_spec_format(
        &source,
        &project,
        request(),
        SpecFormat::Xml,
        &NullObserver,
    )
    .unwrap() else {
        panic!("expected a plan for a fresh project");
    };
    planned.refuse_conversion_fallbacks();
    let error = slot_apply::apply_with_spec_format(
        &source,
        &project,
        *planned,
        SlotIntegrity::Verify,
        SpecFormat::Xml,
    )
    .map_err(slot_apply::inner_failure)
    .unwrap_err();
    let vibe_install::Error::Workspace(vibe_workspace::WorkspaceError::SpecMaterialization {
        reason,
        ..
    }) = error
    else {
        panic!("unexpected apply error: {error}");
    };
    assert!(reason.contains("SPEC.md kept as Markdown"), "{reason}");
    assert!(reason.contains("--strict-conversion"), "{reason}");
    assert!(!project.join("vibe.lock").exists());
    assert!(!project.join(SLOT_A).exists());
    assert!(!project.join(SLOT_B).exists());
    assert_eq!(fs::read(manifest).unwrap(), before);
}

#[test]
fn observed_install_reports_fetch_apply_and_record_in_order() {
    let outer = TempDir::new().unwrap();
    fixture_pkg(outer.path(), "pkg-a", "# package A content\n");
    fixture_pkg(outer.path(), "pkg-b", "# package B content\n");
    write(
        outer.path(),
        "project/vibe.toml",
        "[project]\nname = \"demo\"\nversion = \"0.0.1\"\n",
    );
    let source = FixtureSource {
        fixtures: outer.path().to_path_buf(),
        graph: two_package_graph(),
        solves: AtomicUsize::new(0),
    };
    let log = Arc::new(ProgressLog::default());
    let observer = ObservedPlan(Progress::new(log.clone()));
    let project = outer.path().join("project");

    let planned = match vibe_install::plan(&source, &project, request(), &observer).unwrap() {
        Plan::Ready(planned) => planned,
        Plan::Fresh => panic!("explicit install must resolve"),
    };
    slot_apply::apply_unwrapped(&source, &project, *planned, SlotIntegrity::TrustPresence).unwrap();

    let events = log.0.lock().unwrap();
    let started = events
        .iter()
        .filter_map(|event| match event {
            ProgressEventKind::Started { label, .. } => Some(label.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>();
    let fetch = started
        .iter()
        .position(|label| *label == "Fetching package content")
        .expect("fetch phase");
    let apply = started
        .iter()
        .position(|label| *label == "Applying resolved packages")
        .expect("apply phase");
    let record = started
        .iter()
        .position(|label| *label == "Recording installation state")
        .expect("record phase");
    assert!(
        fetch < apply && apply < record,
        "observed order: {started:?}"
    );
    assert!(events.iter().any(|event| {
        matches!(event, ProgressEventKind::Detail { message } if message.contains("org.vibevm/pkg-a@1.0.0"))
    }));
}

#[test]
fn fresh_lock_skips_resolution_without_touching_the_source() {
    let (source, _outer, project) = installed_project(SlotIntegrity::TrustPresence);
    let solves_before = source.solves.load(Ordering::SeqCst);
    let log = Arc::new(ProgressLog::default());
    let observer = ObservedPlan(Progress::new(log.clone()));
    let mut bare = request();
    bare.roots.clear();

    let plan = vibe_install::plan(&source, &project, bare, &observer).unwrap();
    assert!(matches!(plan, Plan::Fresh));
    assert_eq!(
        source.solves.load(Ordering::SeqCst),
        solves_before,
        "the fresh-lock path must perform no remote/source resolution"
    );
    assert!(log.0.lock().unwrap().iter().any(|event| {
        matches!(event, ProgressEventKind::Skipped { reason } if reason == "vibe.lock is fresh")
    }));
}

#[test]
fn verify_accepts_untouched_slots_without_copying() {
    let (source, _outer, project) = installed_project(SlotIntegrity::Verify);

    // Sentinels outside the recorded footprint: a verified skip keeps them,
    // and they cannot flip the recorded-payload hash being measured.
    for slot in [SLOT_A, SLOT_B] {
        write(&project, &format!("{slot}/target/SENTINEL"), "untouched");
    }

    let second = run_install(&source, &project, SlotIntegrity::Verify);
    let mut skipped = second.outcome.skipped.clone();
    skipped.sort();
    assert_eq!(
        skipped,
        vec![SLOT_A, SLOT_B],
        "both intact slots are accepted"
    );
    assert!(
        second.outcome.materialised.is_empty(),
        "a hash-matching slot must NOT be rematerialised under verify"
    );
    assert!(
        second.outcome.integrity_warnings.is_empty(),
        "an intact workspace verifies without a word"
    );
    for slot in [SLOT_A, SLOT_B] {
        assert!(
            project.join(slot).join("target/SENTINEL").is_file(),
            "the slot files were not rewritten — {slot}"
        );
    }
}

#[test]
fn verify_rematerialises_a_corrupted_slot_and_warns() {
    let (source, _outer, project) = installed_project(SlotIntegrity::Verify);

    // Corrupt pkg-b's slot: different bytes inside an existing file — the
    // slot diverges from every recorded hash while still being "present
    // for the version", exactly the corruption `verify` exists to catch.
    let slot_b = project.join(SLOT_B);
    let spec_b = slot_b
        .join(vibe_core::layout::current_specs_root())
        .join("flows/pkg-b/SPEC.md");
    fs::write(&spec_b, "# TAMPERED content\n").unwrap();
    let record = vibe_workspace::vibedeps::read_slot_record(&slot_b).unwrap();
    let row = record
        .files
        .iter()
        .find(|file| slot_b.join(&file.path) == spec_b)
        .unwrap();
    let expected = row.sha256.clone();
    let actual = vibe_workspace::vibedeps::sha256_file(&spec_b).unwrap();
    assert_ne!(actual, expected, "the tamper must actually diverge");

    // pkg-a stays intact; outcome accounting proves the pass did not blindly
    // materialise everything either.
    write(&project, &format!("{SLOT_A}/target/SENTINEL"), "untouched");

    let second = run_install(&source, &project, SlotIntegrity::Verify);
    assert_eq!(
        second.outcome.materialised,
        vec![SLOT_B],
        "only the diverged slot is rematerialised"
    );
    assert_eq!(
        second.outcome.skipped,
        vec![SLOT_A],
        "the intact slot is still accepted"
    );
    assert_eq!(
        fs::read_to_string(&spec_b).unwrap(),
        "# package B content\n",
        "the corrupted slot is restored from source"
    );
    // The warn line names the package and both per-file hashes.
    assert_eq!(second.outcome.integrity_warnings.len(), 1);
    let warn = &second.outcome.integrity_warnings[0];
    assert!(
        warn.contains("org.vibevm/pkg-b@1.0.0"),
        "warn names the package: {warn}"
    );
    assert!(
        warn.contains(&expected),
        "warn carries the recorded file hash: {warn}"
    );
    assert!(
        warn.contains(&actual),
        "warn carries the slot's actual hash: {warn}"
    );
    assert!(
        project.join(SLOT_A).join("target/SENTINEL").is_file(),
        "the intact slot was not rematerialised"
    );
}

#[test]
fn verify_surfaces_a_malformed_record_without_touching_the_slot() {
    let (source, _outer, project) = installed_project(SlotIntegrity::Verify);
    let slot = project.join(SLOT_A);
    let record_path = slot.join(vibe_workspace::vibedeps::SLOT_RECORD_FILENAME);
    let mut wire = fs::read_to_string(&record_path).unwrap();
    wire.push_str("unknown = true\n");
    fs::write(&record_path, &wire).unwrap();
    let payload = slot.join(vibe_core::machine_json_path(
        &vibe_core::layout::current_specs_root().join("flows/pkg-a/SPEC.md"),
    ));
    let payload_before = fs::read(&payload).unwrap();
    write(&slot, "target/SENTINEL", "unrecorded");

    let plan =
        vibe_install::plan(&source, &project, request(), &NullObserver).expect("plan succeeds");
    let planned = match plan {
        Plan::Ready(planned) => planned,
        Plan::Fresh => panic!("explicit-root install must produce a real resolution, not Fresh"),
    };
    let error = slot_apply::apply_unwrapped(&source, &project, *planned, SlotIntegrity::Verify)
        .expect_err("a present malformed record is never treated as a legacy missing record");

    assert!(
        error.to_string().contains("slot record parse failure"),
        "{error}"
    );
    assert_eq!(fs::read_to_string(&record_path).unwrap(), wire);
    assert_eq!(fs::read(&payload).unwrap(), payload_before);
    assert_eq!(
        fs::read_to_string(slot.join("target/SENTINEL")).unwrap(),
        "unrecorded"
    );
}

#[test]
fn trust_presence_still_skips_by_presence_alone() {
    let (source, _outer, project) = installed_project(SlotIntegrity::TrustPresence);

    // A sentinel at the slot ROOT — inside the hash perimeter. It survives
    // precisely because `trust-presence` neither hashes nor copies: the
    // pre-existing §2.3 behaviour, unchanged by the verify spot-check.
    write(
        &project,
        &format!("{SLOT_A}/SENTINEL"),
        "invisible to presence-trust",
    );

    let second = run_install(&source, &project, SlotIntegrity::TrustPresence);
    assert_eq!(second.outcome.skipped, vec![SLOT_A, SLOT_B]);
    assert!(second.outcome.materialised.is_empty());
    assert!(second.outcome.integrity_warnings.is_empty());
    assert!(
        project.join(SLOT_A).join("SENTINEL").is_file(),
        "trust-presence leaves a present slot untouched"
    );
}

#[test]
fn changing_format_rematerialises_even_under_trust_presence() {
    let outer = TempDir::new().unwrap();
    fixture_pkg(outer.path(), "pkg-a", "# package A content\n");
    fixture_pkg(outer.path(), "pkg-b", "# package B content\n");
    write(
        outer.path(),
        "project/vibe.toml",
        "[project]\nname = \"demo\"\nversion = \"0.0.1\"\n",
    );
    let source = FixtureSource {
        fixtures: outer.path().to_path_buf(),
        graph: two_package_graph(),
        solves: AtomicUsize::new(0),
    };
    let project = outer.path().join("project");

    let xml = run_install_format(
        &source,
        &project,
        SlotIntegrity::TrustPresence,
        SpecFormat::Xml,
    );
    assert_eq!(xml.outcome.materialised.len(), 2);
    assert!(
        project
            .join(SLOT_A)
            .join(vibe_core::layout::current_specs_root())
            .join("flows/pkg-a/SPEC.xml")
            .is_file()
    );

    let markdown = run_install_format(
        &source,
        &project,
        SlotIntegrity::TrustPresence,
        SpecFormat::Markdown,
    );
    assert_eq!(markdown.outcome.materialised.len(), 2);
    assert!(markdown.outcome.skipped.is_empty());
    assert!(
        project
            .join(SLOT_A)
            .join(vibe_core::layout::current_specs_root())
            .join("flows/pkg-a/SPEC.md")
            .is_file()
    );
    assert!(
        !project
            .join(SLOT_A)
            .join(vibe_core::layout::current_specs_root())
            .join("flows/pkg-a/SPEC.xml")
            .exists()
    );
    let manifest = vibe_workspace::vibedeps::read_derived_manifest(&project.join(SLOT_A)).unwrap();
    assert_eq!(manifest.output_format, SpecFormat::Markdown);
}

#[test]
fn transformed_verify_accepts_intact_and_repairs_derived_hash_divergence() {
    let outer = TempDir::new().unwrap();
    fixture_pkg(outer.path(), "pkg-a", "# package A content\n");
    fixture_pkg(outer.path(), "pkg-b", "# package B content\n");
    write(
        outer.path(),
        "project/vibe.toml",
        "[project]\nname = \"demo\"\nversion = \"0.0.1\"\n",
    );
    let source = FixtureSource {
        fixtures: outer.path().to_path_buf(),
        graph: two_package_graph(),
        solves: AtomicUsize::new(0),
    };
    let project = outer.path().join("project");
    run_install_format(&source, &project, SlotIntegrity::Verify, SpecFormat::Xml);
    write(&project, &format!("{SLOT_A}/target/SENTINEL"), "untouched");

    let intact = run_install_format(&source, &project, SlotIntegrity::Verify, SpecFormat::Xml);
    assert_eq!(intact.outcome.skipped, vec![SLOT_A, SLOT_B]);
    assert!(project.join(SLOT_A).join("target/SENTINEL").is_file());

    fs::write(
        project
            .join(SLOT_B)
            .join(vibe_core::layout::current_specs_root())
            .join("flows/pkg-b/SPEC.xml"),
        "<tampered/>",
    )
    .unwrap();
    let repaired = run_install_format(&source, &project, SlotIntegrity::Verify, SpecFormat::Xml);
    assert_eq!(repaired.outcome.materialised, vec![SLOT_B]);
    assert_eq!(repaired.outcome.skipped, vec![SLOT_A]);
    assert_eq!(repaired.outcome.integrity_warnings.len(), 1);
    assert!(
        repaired.outcome.integrity_warnings[0].contains("slot record payload is invalid"),
        "{}",
        repaired.outcome.integrity_warnings[0]
    );
    assert!(project.join(SLOT_A).join("target/SENTINEL").is_file());
}

#[test]
fn transformed_verifier_accepts_a_legacy_derived_manifest_without_a_record() {
    let outer = TempDir::new().unwrap();
    fixture_pkg(outer.path(), "pkg-a", "# package A content\n");
    fixture_pkg(outer.path(), "pkg-b", "# package B content\n");
    write(
        outer.path(),
        "project/vibe.toml",
        "[project]\nname = \"demo\"\nversion = \"0.0.1\"\n",
    );
    let source = FixtureSource {
        fixtures: outer.path().to_path_buf(),
        graph: two_package_graph(),
        solves: AtomicUsize::new(0),
    };
    let project = outer.path().join("project");
    run_install_format(&source, &project, SlotIntegrity::Verify, SpecFormat::Xml);
    let slot = project.join(SLOT_A);
    let legacy = vibe_workspace::vibedeps::read_derived_manifest(&slot).unwrap();
    fs::remove_file(slot.join(vibe_workspace::vibedeps::SLOT_RECORD_FILENAME)).unwrap();
    let wire = format!(
        "schema = {}\nsource_hash = \"{}\"\noutput_format = \"{}\"\nconverter_recipe = \"{}\"\nderived_hash = \"{}\"\n",
        legacy.schema,
        legacy.source_hash,
        legacy.output_format.as_str(),
        legacy.converter_recipe,
        legacy.derived_hash
    );
    let derived_manifest = vibe_workspace::vibedeps::DERIVED_MANIFEST_FILENAME;
    write(&slot, derived_manifest, &wire);
    let verified = run_install_format(&source, &project, SlotIntegrity::Verify, SpecFormat::Xml);
    assert_eq!(verified.outcome.skipped, vec![SLOT_A, SLOT_B]);
    assert!(verified.outcome.materialised.is_empty());
    assert!(verified.outcome.integrity_warnings.is_empty());
}
#[test]
fn transformed_verifier_rejects_a_live_overlay_hash_divergence() {
    let outer = TempDir::new().unwrap();
    fixture_pkg(outer.path(), "pkg-a", "# package A content\n");
    fixture_pkg(outer.path(), "pkg-b", "# package B content\n");
    write(
        outer.path(),
        "project/vibe.toml",
        "[project]\nname = \"demo\"\nversion = \"0.0.1\"\n",
    );
    let source = FixtureSource {
        fixtures: outer.path().to_path_buf(),
        graph: two_package_graph(),
        solves: AtomicUsize::new(0),
    };
    let project = outer.path().join("project");
    run_install_format(&source, &project, SlotIntegrity::Verify, SpecFormat::Xml);
    write(
        &project,
        &format!(
            "{}/org.vibevm.pkg-b.toml",
            vibe_core::machine_json_path(&vibe_core::layout::current_vibefacts_root())
        ),
        "schema = 1\n",
    );
    let pkgref = PackageRef::parse("org.vibevm/pkg-b").unwrap();
    let cached = source
        .resolve_and_fetch(&pkgref, outer.path(), None)
        .unwrap();
    let dep = ResolvedDep {
        kind: cached.package_meta().kind,
        group: cached.resolved.group.clone(),
        name: cached.resolved.name.clone(),
        version: cached.resolved.version.clone(),
        content_dir: cached.cache_dir.clone(),
        source_hash: Some(ContentHash::from_validated(cached.content_hash.clone())),
        embedded_sources: Vec::new(),
        manifest: cached.manifest.clone(),
        requires: Vec::new(),
        admitted_by: None,
        via_override: None,
        source_mutable: false,
        in_place_changed: None,
        configuration: None,
    };
    let verifier =
        production_slot_verify::RegistrySlotVerifier::from_fetched(&[fetched::Fetched { cached }]);
    let verdict = verifier.verify_slot_for_format(&dep, &project.join(SLOT_B), SpecFormat::Xml);
    assert!(matches!(
        verdict,
        SlotCheck::DivergedDetail { ref reason } if reason.contains("overlay_hash")
    ));
}

/// The resolution's ResolvedDep rows for the two fixture packages, each
/// carrying its own fetched `source_hash` — the shape a no-op
/// `vibe update --all` holds before it decides whether to apply.
fn resolution_rows(source: &FixtureSource, outer: &Path) -> Vec<ResolvedDep> {
    ["org.vibevm/pkg-a", "org.vibevm/pkg-b"]
        .into_iter()
        .map(|spec| {
            let cached = source
                .resolve_and_fetch(&PackageRef::parse(spec).unwrap(), outer, None)
                .unwrap();
            ResolvedDep {
                kind: cached.package_meta().kind,
                group: cached.resolved.group.clone(),
                name: cached.resolved.name.clone(),
                version: cached.resolved.version.clone(),
                content_dir: cached.cache_dir.clone(),
                source_hash: Some(ContentHash::from_validated(cached.content_hash.clone())),
                embedded_sources: Vec::new(),
                manifest: cached.manifest.clone(),
                requires: Vec::new(),
                admitted_by: None,
                via_override: None,
                source_mutable: false,
                in_place_changed: None,
                configuration: None,
            }
        })
        .collect()
}

/// `resolution_slots_verified` proves an untouched resolution needs no
/// re-materialisation, and refuses that proof for a tampered payload, an
/// absent slot, a row without a hash and a mutable source.
#[test]
fn resolution_slots_verified_accepts_only_byte_identical_slots() {
    let (source, outer, project) = installed_project(SlotIntegrity::Verify);
    let rows = resolution_rows(&source, outer.path());
    assert!(
        production_slot_verify::resolution_slots_verified(&project, &rows, SpecFormat::Mixed),
        "an untouched installed resolution verifies",
    );
    assert!(
        !production_slot_verify::resolution_slots_verified(&project, &rows, SpecFormat::Xml),
        "a different effective format is not a no-op",
    );

    let mut unhashed = rows.clone();
    unhashed[0].source_hash = None;
    assert!(!production_slot_verify::resolution_slots_verified(
        &project,
        &unhashed,
        SpecFormat::Mixed
    ));
    let mut mutable = rows.clone();
    mutable[1].source_mutable = true;
    assert!(!production_slot_verify::resolution_slots_verified(
        &project,
        &mutable,
        SpecFormat::Mixed
    ));

    let spec_b = project
        .join(SLOT_B)
        .join(vibe_core::layout::current_specs_root())
        .join("flows/pkg-b/SPEC.md");
    fs::write(&spec_b, "# TAMPERED content\n").unwrap();
    assert!(
        !production_slot_verify::resolution_slots_verified(&project, &rows, SpecFormat::Mixed),
        "a tampered payload is not a no-op",
    );
    fs::remove_dir_all(project.join(SLOT_B)).unwrap();
    assert!(
        !production_slot_verify::resolution_slots_verified(&project, &rows, SpecFormat::Mixed),
        "an absent slot is not a no-op",
    );
}
