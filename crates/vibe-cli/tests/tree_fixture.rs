//! Full-engine reference oracle for `vibe tree` (PROP-036; scaffold-d/h).
//!
//! `classify_origin` (src/commands/tree/build/tests.rs) is the pure decision
//! table in isolation. This is the whole analyzer wired end-to-end: a
//! synthetic, self-contained project — root manifest, lockfile, `STATIC.md`,
//! `INDEX.md` — run through `vibe tree --json`, with **every** classification
//! lane asserted on the emitted model.
//!
//! Unlike `tree_json.rs` (which validates the *real repo's* output against the
//! schema, and so drifts with the repo), this fixture is hermetic: it depends
//! on nothing but the six files it writes, so its expected classification is
//! fixed forever. That makes it the Class-D safety net for the engine — a
//! silent change to how the lockfile + boot artifacts fold into `LoadType` /
//! `LoadOrigin` breaks a named lane here (AINATIVE-ANALYSIS-RAID Phase 1, D5).
//!
//! The six lanes (PROP-036 §2.3–§2.4), one package each:
//!   crit     — `STATIC.md` marker + root `link = "static"`   → static / declared
//!   dyn      — `INDEX.md` entry, root plain (no link)        → dynamic / default
//!   umbrella — `STATIC.md` + root `link = "static-transitive"` → static / declared (declarer)
//!   member   — `STATIC.md`, pulled into umbrella's closure   → static / static-transitive (transitive)
//!   gated    — `INDEX.md` entry carrying `when = "os:…"`     → dynamic / when-forced
//!   orphan   — in neither boot lane                          → none / none

mod common;

use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;
use tempfile::TempDir;

/// Root manifest: declares the three lanes a root edge can express (plain
/// dynamic, static, static-transitive). `member` and `orphan` are deliberately
/// absent — they reach the tree transitively / as leftovers, not by declaration.
const MANIFEST: &str = r#"[project]
name = "tree-fixture"
version = "0.1.0"

[requires.packages]
"flow:org.vibevm/crit" = { version = "^1.0", link = "static" }
"flow:org.vibevm/dyn" = "^1.0"
"flow:org.vibevm/umbrella" = { version = "^1.0", link = "static-transitive" }
"#;

/// Effective static lane. The separator is space + U+2014 em-dash + space
/// (`artifacts::MARKER_SEP`); each marker's origin is the package `group/name`.
/// The slot paths are built on the live layout, so the R4 flip carries
/// the fixture whole.
fn static_md() -> String {
    format!(
        "\
<!-- vibe:static org.vibevm/crit \u{2014} {crit} -->

# crit boot body

<!-- vibe:static org.vibevm/umbrella \u{2014} {umbrella} -->

# umbrella boot body

<!-- vibe:static org.vibevm/member \u{2014} {member} -->

# member boot body
",
        crit = common::slot_rel("org.vibevm.crit", "1.0.0", "boot.md"),
        umbrella = common::slot_rel("org.vibevm.umbrella", "1.0.0", "boot.md"),
        member = common::slot_rel("org.vibevm.member", "1.0.0", "boot.md"),
    )
}

/// Effective dynamic lane. `dyn` is plain; `gated` carries a `when` gate, which
/// classification must let win over the (absent) declaration → `when-forced`.
fn index_md() -> String {
    format!(
        r#"schema = 1
static = "{static}"

[[entry]]
path = "{dyn}"
kind = "dynamic"

[[entry]]
path = "{gated}"
kind = "dynamic"
when = "os:linux"
"#,
        static = common::static_md_rel(),
        dyn = common::slot_rel("org.vibevm.dyn", "1.0.0", "boot.md"),
        gated = common::slot_rel("org.vibevm.gated", "1.0.0", "boot.md"),
    )
}

/// Build the lockfile text. The schema version is injected from `vibe-core` so
/// this fixture survives a lockfile-schema bump (the reader rejects any other
/// version). `umbrella → member` is the one static-transitive edge; `orphan` is
/// a resolved package that lands in no boot lane (the `none` case).
fn lockfile() -> String {
    let v = vibe_core::manifest::CURRENT_SCHEMA_VERSION;
    format!(
        r#"[meta]
generated_by = "tree-fixture"
generated_at = "2026-01-01T00:00:00Z"
schema_version = {v}
root_dependencies = [
    "flow:org.vibevm/crit@^1.0",
    "flow:org.vibevm/dyn@^1.0",
    "flow:org.vibevm/umbrella@^1.0",
]

[[package]]
kind = "flow"
name = "crit"
group = "org.vibevm"
version = "1.0.0"
source_url = "file:///fixture/crit"
content_hash = "sha256:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"

[[package]]
kind = "flow"
name = "dyn"
group = "org.vibevm"
version = "1.0.0"
source_url = "file:///fixture/dyn"
content_hash = "sha256:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"

[[package]]
kind = "flow"
name = "umbrella"
group = "org.vibevm"
version = "1.0.0"
source_url = "file:///fixture/umbrella"
content_hash = "sha256:cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc"
dependencies = [
    "flow:org.vibevm/member@=1.0.0",
]

[[package]]
kind = "flow"
name = "member"
group = "org.vibevm"
version = "1.0.0"
source_url = "file:///fixture/member"
content_hash = "sha256:dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd"

[[package]]
kind = "flow"
name = "gated"
group = "org.vibevm"
version = "1.0.0"
source_url = "file:///fixture/gated"
content_hash = "sha256:eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee"

[[package]]
kind = "flow"
name = "orphan"
group = "org.vibevm"
version = "1.0.0"
bridge = true
authors = ["Bridge Maintainer"]
describes = "pkg:github/github/spec-kit@v1.0.6"
source_url = "file:///fixture/orphan"
content_hash = "sha256:ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff"

[[package.embedded_source]]
name = "upstream"
source_url = "https://github.com/github/spec-kit.git"
source_ref = "refs/tags/v1.0.6"
resolved_commit = "96c9bd657bfd5de0d651a6165084932b7304ac99"
tree_oid = "0123456789abcdef0123456789abcdef01234567"
content_hash = "sha256-tree/1:aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
upstream_authors = ["GitHub, Inc."]
upstream_license = "MIT"
license_path = "LICENSE"
license_url = "https://github.com/github/spec-kit/blob/96c9bd657bfd5de0d651a6165084932b7304ac99/LICENSE"
license_file_sha256 = "sha256:bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"
"#
    )
}

/// Materialise the graph and its selected legacy package owners under `root`.
fn write_fixture(root: &Path) {
    std::fs::create_dir_all(root.join(common::boot_dir())).expect("mk the boot lane");
    std::fs::write(root.join("vibe.toml"), MANIFEST).expect("write vibe.toml");
    std::fs::write(root.join("vibe.lock"), lockfile()).expect("write vibe.lock");
    std::fs::write(root.join(common::static_md_rel()), static_md()).expect("write STATIC.md");
    std::fs::write(root.join(common::index_rel()), index_md()).expect("write INDEX.md");
    // Authored source admission requires the manifest of a selected package,
    // even for this legacy model oracle. Keep the six-lane graph unchanged.
    let lock = vibe_core::manifest::Lockfile::parse_str(&lockfile()).unwrap();
    for package in lock.packages {
        let slot = vibe_workspace::vibedeps::slot_abs_path(
            root,
            &package.group,
            &package.name,
            &package.version,
        );
        std::fs::create_dir_all(&slot).unwrap();
        std::fs::write(
            slot.join("vibe.toml"),
            format!(
                "[package]\nkind='{}'\ngroup='{}'\nname='{}'\nversion='{}'\n",
                package.kind.as_str(),
                package.group,
                package.name,
                package.version
            ),
        )
        .unwrap();
        std::fs::write(slot.join("boot.md"), "# Legacy boot\n").unwrap();
    }
}

/// Run `vibe tree --json --path <root>` and parse stdout.
fn run_tree_json(root: &Path) -> Value {
    let mut cmd = vibe_test_support::vibe();
    cmd.arg("tree").arg("--json").arg("--path").arg(root);
    let assert = cmd.assert().success();
    let stdout = String::from_utf8(assert.get_output().stdout.clone()).expect("utf-8 stdout");
    serde_json::from_str(&stdout).expect("stdout is JSON")
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-089#TREE-SCHEMA-STAYS-V1")]
fn schema_version_selects_tree_wire() {
    use sha2::{Digest, Sha256};
    let scratch = vibe_test_support::UserScratch::new();
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    write_fixture(root);
    std::fs::write(
        root.join("vibe.toml"),
        MANIFEST.replace("[project]", "[project]\ngroup = 'org.acme'"),
    )
    .unwrap();
    let document = r##"<spec xmlns="https://vibevm.org/spec/1">
<title id="root">D</title>
<Old title="Old"><status stage="impl" state="void" ref="#New"/></Old>
<New title="New"/>
</spec>"##;
    std::fs::write(root.join(common::specs_root()).join("D.xml"), document).unwrap();

    let report = |flags: &[&str], schema: &str| {
        let output = scratch
            .vibe()
            .current_dir(root)
            .args(["tree", "--json"])
            .args(flags)
            .assert()
            .success();
        let mut doc: Value = serde_json::from_slice(&output.get_output().stdout).unwrap();
        assert_eq!(doc["ok"], true);
        assert_eq!(doc["command"], "tree");
        for key in ["ok", "command", "invoked_by", "unattended"] {
            doc.as_object_mut().unwrap().remove(key);
        }
        let schema = serde_json::from_str(schema).unwrap();
        jsonschema::validator_for(&schema)
            .unwrap()
            .validate(&doc)
            .unwrap();
        doc
    };
    let v1_schema = include_str!("../resources/package-tree.schema.v1.json");
    let mut default = report(&[], v1_schema);
    let mut v1 = report(&["--schema-version", "1"], v1_schema);
    // Each run stamps its own wall-clock time.
    for doc in [&mut default, &mut v1] {
        assert!(
            doc.as_object_mut()
                .unwrap()
                .remove("generated_at")
                .unwrap()
                .is_string()
        );
    }
    assert_eq!(default, v1);
    let v2 = report(
        &["--schema-version", "2"],
        include_str!("../resources/package-tree.schema.v2.json"),
    );
    assert_eq!(
        v2["boot"]["renamed_anchors"],
        serde_json::json!([{
            "old_uri": "spec://org.acme/tree-fixture/D#Old",
            "heir_uri": "spec://org.acme/tree-fixture/D#New",
            "document": "spec://org.acme/tree-fixture/D"
        }])
    );
    let static_lane = std::fs::read_to_string(root.join(common::static_md_rel())).unwrap();
    let bodies: Vec<_> = static_lane
        .split("<!-- vibe:static")
        .skip(1)
        .map(|segment| segment.split_once("-->\n").unwrap().1)
        .collect();
    let rows = v2["boot"]["static_md"]["contributions"].as_array().unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!(rows.len(), bodies.len());
    for (row, body) in rows.iter().zip(bodies) {
        let digest = format!("{:x}", Sha256::digest(body.as_bytes()));
        assert_eq!(row["content_sha256"], digest);
        assert_eq!(row["hash12"], digest[..12]);
    }
    scratch
        .vibe()
        .current_dir(root)
        .args(["tree", "--json", "--schema-version", "3"])
        .assert()
        .failure()
        .stderr(predicates::str::contains("invalid value '3'"));

    let outside = TempDir::new().unwrap();
    // A valid remembered project must not rescue an incompatible invocation.
    let last_project = toml::Value::String(root.to_str().unwrap().to_owned());
    std::fs::write(
        scratch.settings.join("settings.toml"),
        format!("[vibe.tree]\nlast-project = {last_project}\n"),
    )
    .unwrap();
    let settings = || {
        walkdir::WalkDir::new(&scratch.settings)
            .into_iter()
            .map(|entry| {
                let entry = entry.unwrap();
                let data = entry
                    .file_type()
                    .is_file()
                    .then(|| std::fs::read(entry.path()).unwrap());
                (entry.into_path(), data)
            })
            .collect::<BTreeMap<_, _>>()
    };
    let before = settings();
    for flags in [&[][..], &["--layers", "--json"]] {
        let failure = scratch
            .vibe()
            .current_dir(outside.path())
            .arg("tree")
            .args(flags)
            .args(["--schema-version", "2"])
            .assert()
            .failure();
        let output = failure.get_output();
        let diagnostic = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            diagnostic
                .contains("--schema-version 2 requires --json and cannot be used with --layers"),
            "{diagnostic}"
        );
        assert!(!diagnostic.contains("vibe init"));
        assert_eq!(before, settings());
    }
}

/// Index the `packages` array by `id` for lane-by-lane assertions.
fn by_id(tree: &Value) -> BTreeMap<String, Value> {
    tree["packages"]
        .as_array()
        .expect("packages is an array")
        .iter()
        .map(|p| (p["id"].as_str().expect("id string").to_string(), p.clone()))
        .collect()
}

#[test]
fn tree_json_counts_crlf_contribution_bytes_exactly() {
    let dir = TempDir::new().expect("tempdir");
    let root = dir.path();
    write_fixture(root);
    let crlf = static_md().replace('\n', "\r\n");
    let text = crlf
        .strip_suffix("\r\n")
        .expect("fixture ends with a newline");
    std::fs::write(root.join(common::static_md_rel()), text).expect("write CRLF lane");

    let tree = run_tree_json(root);
    let bytes: Vec<_> = tree["boot"]["static_md"]["contributions"]
        .as_array()
        .expect("contributions array")
        .iter()
        .map(|c| c["bytes"].as_u64().expect("byte count"))
        .collect();
    assert_eq!(bytes, [22, 26, 20]);
    let marker_bytes: usize = text
        .lines()
        .filter(|line| line.starts_with("<!-- vibe:static"))
        .map(|line| line.len() + 2)
        .sum();
    assert_eq!(
        bytes.iter().sum::<u64>(),
        (text.len() - marker_bytes) as u64
    );
}

#[test]
fn build_tree_classifies_every_lane_on_a_hermetic_fixture() {
    let dir = TempDir::new().expect("tempdir");
    write_fixture(dir.path());
    let tree = run_tree_json(dir.path());
    let pkgs = by_id(&tree);

    // Lane 1 — declared static: a `STATIC.md` marker and a root `link = "static"`.
    let crit = &pkgs["org.vibevm/crit"];
    assert_eq!(crit["load"]["type"], "static", "crit is in the static lane");
    assert_eq!(
        crit["load"]["origin"], "declared",
        "crit's static-ness is declared"
    );
    assert_eq!(crit["load"]["transitive"], false);
    assert_eq!(crit["load"]["in_static_md"], true);
    assert_eq!(crit["load"]["in_index_md"], false);

    // Lane 2 — plain dynamic: an `INDEX.md` entry, no root link → default origin.
    let dynamic = &pkgs["org.vibevm/dyn"];
    assert_eq!(dynamic["load"]["type"], "dynamic");
    assert_eq!(
        dynamic["load"]["origin"], "default",
        "an undeclared dynamic is default"
    );
    assert_eq!(dynamic["load"]["in_index_md"], true);

    // Lane 3 — static-transitive declarer: its static-ness is its own (declared),
    // never attributed to the closure it opens.
    let umbrella = &pkgs["org.vibevm/umbrella"];
    assert_eq!(umbrella["load"]["type"], "static");
    assert_eq!(
        umbrella["load"]["origin"], "declared",
        "the declarer owns its static-ness"
    );
    assert_eq!(umbrella["load"]["transitive"], false);

    // Lane 4 — transitive member: pulled into umbrella's closure, not suggested on
    // its own — the only `transitive = true` row.
    let member = &pkgs["org.vibevm/member"];
    assert_eq!(member["load"]["type"], "static");
    assert_eq!(member["load"]["origin"], "static-transitive");
    assert_eq!(
        member["load"]["transitive"], true,
        "the member is transitively static"
    );

    // Lane 5 — when-forced dynamic: the `when` gate wins over the (absent) declaration.
    let gated = &pkgs["org.vibevm/gated"];
    assert_eq!(gated["load"]["type"], "dynamic");
    assert_eq!(
        gated["load"]["origin"], "when-forced",
        "a when-gated entry is when-forced"
    );

    // Lane 6 — neither lane: a resolved package with no boot presence to attribute.
    let orphan = &pkgs["org.vibevm/orphan"];
    assert_eq!(orphan["load"]["type"], "none");
    assert_eq!(orphan["load"]["origin"], "none");
    assert_eq!(orphan["load"]["in_static_md"], false);
    assert_eq!(orphan["load"]["in_index_md"], false);
    assert_eq!(orphan["bridge"], true);
    assert_eq!(orphan["authors"], serde_json::json!(["Bridge Maintainer"]));
    assert_eq!(
        orphan["upstream"]["describes"],
        "pkg:github/github/spec-kit@v1.0.6"
    );
    assert_eq!(
        orphan["source"]["url"], "file:///fixture/orphan",
        "package delivery source stays distinct from upstream provenance"
    );
    assert_eq!(
        orphan["upstream"]["sources"][0]["url"],
        "https://github.com/github/spec-kit.git"
    );
    assert_eq!(
        orphan["upstream"]["sources"][0]["upstream_authors"],
        serde_json::json!(["GitHub, Inc."])
    );
    assert!(
        pkgs["org.vibevm/crit"].get("bridge").is_none(),
        "ordinary package JSON stays unchanged"
    );
}
