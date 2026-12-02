//! End-to-end coverage of `vibe units` (PROP-078 ##UNITS-QUERY-SURFACES, ##UNITS-TEXT-FORM).
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-078#UNITS-QUERY-SURFACES");

use serde_json::Value;
use std::{collections::BTreeSet, fs, path::Path, process::Output};
use vibe_test_support::UserScratch;

const A: &str = "spec://org.example/demo/common/SESSION#";
fn project() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    fs::write(
        root.path().join("vibe.toml"),
        "[project]\ngroup = \"org.example\"\nname = \"demo\"\nversion = \"0.1.0\"\n",
    )
    .unwrap();
    let common = root
        .path()
        .join(vibe_core::layout::current_specs_root())
        .join("common");
    fs::create_dir_all(&common).unwrap();
    fs::write(common.join("SESSION.xml"), SESSION).unwrap();
    root
}
fn units(user: &UserScratch, root: &Path, args: &[&str]) -> Output {
    user.vibe()
        .args(["units", "--path"])
        .arg(root)
        .args(args)
        .output()
        .unwrap()
}
fn stdout(out: Output) -> String {
    assert!(out.status.success(), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}
fn json(user: &UserScratch, root: &Path, args: &[&str]) -> Value {
    serde_json::from_str(&stdout(units(
        user,
        root,
        &[&["--json"][..], args].concat(),
    )))
    .unwrap()
}
fn keys(v: &Value) -> BTreeSet<&str> {
    v.as_object().unwrap().keys().map(String::as_str).collect()
}
fn addresses(v: &Value) -> Vec<&str> {
    v["units"]
        .as_array()
        .unwrap()
        .iter()
        .map(|u| u["address"].as_str().unwrap())
        .collect()
}

#[test]
fn json_prints_exactly_one_units_report() {
    let user = UserScratch::new();
    let root = project();
    let r = json(&user, root.path(), &[]);
    assert_eq!(
        keys(&r),
        BTreeSet::from([
            "protocol",
            "observation",
            "query",
            "units",
            "diagnostics",
            "truncated"
        ])
    );
    assert_eq!(r["protocol"], "vibe-units-report/1");
    assert_eq!(
        keys(&r["observation"]),
        BTreeSet::from(["observation_id", "observed_at", "source_digest"])
    );
    assert_eq!(
        addresses(&r),
        ["Idle", "Kept", "Least"].map(|s| format!("{A}{s}"))
    );
    assert_eq!(r["units"][1]["parent"], format!("{A}Idle"));
    assert!(!root.path().join(".vibe").exists());
}
#[test]
fn text_and_quiet_forms() {
    let user = UserScratch::new();
    let root = project();
    let text = stdout(units(&user, root.path(), &[]));
    let mut lines = text.lines();
    assert_eq!(lines.next(), Some("units 1: units=3 truncated=false"));
    assert!(lines.next().unwrap().starts_with("observation_id="));
    assert_eq!(
        lines.collect::<Vec<_>>(),
        [
            format!("{A}Idle kind=req space=baseline key=Idle timeout"),
            format!("{A}Kept kind=scenario space=baseline key=Active session is kept"),
            format!("{A}Least kind=principle space=baseline")
        ]
    );
    assert_eq!(
        stdout(units(&user, root.path(), &["--quiet"])),
        "units 1: units=3 truncated=false\n"
    );
}
#[test]
fn filters_reach_the_query() {
    let user = UserScratch::new();
    let root = project();
    for (args, id) in [
        (&["--kind", "principle"][..], "Least"),
        (&["--space", "baseline", "--key", "Idle timeout"], "Idle"),
        (
            &[
                "--address-prefix",
                "spec://org.example/demo/common/SESSION#K",
            ],
            "Kept",
        ),
    ] {
        assert_eq!(
            addresses(&json(&user, root.path(), args)),
            [format!("{A}{id}")]
        );
    }
    let limited = json(&user, root.path(), &["--limit", "1"]);
    assert_eq!(addresses(&limited), [format!("{A}Idle")]);
    assert_eq!(limited["truncated"], true);
    assert!(addresses(&json(&user, root.path(), &["--space", "change"])).is_empty());
}
#[test]
fn bad_values_are_refused() {
    let user = UserScratch::new();
    let root = project();
    for args in [
        ["--kind", "requirement"],
        ["--space", "draft"],
        ["--limit", "0"],
        ["--limit", "257"],
    ] {
        assert_eq!(units(&user, root.path(), &args).status.code(), Some(2));
    }
    let out = units(
        &user,
        &root.path().join("missing"),
        &["--address-prefix", "org.example/demo"],
    );
    assert!(!out.status.success());
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("the units query refuses"),
        "{out:?}"
    );
    assert!(!root.path().join(".vibe").exists());
}

const SESSION: &str = concat!(
    "<spec xmlns=\"https://vibevm.org/spec/1\">\n",
    "  <title id=\"session\">Session</title>\n",
    "  <Idle title=\"Idle\" kind=\"req\" key=\"Idle timeout\">\n",
    "    <p>The system SHALL end an idle session.</p>\n",
    "    <Kept title=\"Kept\" kind=\"scenario\" key=\"Active session is kept\">\n",
    "      <p>WHEN a request arrives THEN the session stays open.</p>\n",
    "    </Kept>\n",
    "  </Idle>\n",
    "  <Least title=\"Least\" kind=\"principle\">\n",
    "    <p>Grant only what a task needs.</p>\n",
    "  </Least>\n",
    "</spec>\n",
);
