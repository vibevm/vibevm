mod common;

use common::library::{LibraryProject, WAL_PIN};
use common::wire::conforms;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use vibe_wire::generated::{
    cache_add_report::CacheAddReport, cache_list_report::CacheListReport, check_report::CheckReport,
};

fn report<T: DeserializeOwned + Serialize>(stdout: &str) -> Value {
    let doc = serde_json::from_str(stdout).unwrap_or_else(|e| panic!("{e}: {stdout}"));
    conforms::<T>(&doc);
    doc
}

#[test]
fn library_check_and_cache_verbs_conform() {
    let project = LibraryProject::new();
    let path = project.path();
    let added = report::<CacheAddReport>(&project.run(&["cache", "add", WAL_PIN, "--path", path]));
    assert_eq!(added["inserted"], json!(["org.vibevm.world/wal@1.0.12"]));
    let listed = report::<CacheListReport>(&project.run(&["cache", "list", "--offline"]));
    assert_eq!(listed["count"], 1);

    project.install_wal();
    let clean = report::<CheckReport>(&project.run(&["check", "--path", path]));
    assert_eq!(clean["ok"], true);

    std::fs::remove_dir_all(project.project.join("vibevm/vibedeps/org.vibevm.world.wal")).unwrap();
    let output = project.output(&["check", "--path", path]);
    assert!(matches!(output.status.code(), Some(code) if code != 0));
    let broken = report::<CheckReport>(std::str::from_utf8(&output.stdout).unwrap());
    assert!(broken["summary"]["error"].as_u64().unwrap() >= 1);
    assert!(
        broken["findings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f.get("path").is_some())
    );
}
