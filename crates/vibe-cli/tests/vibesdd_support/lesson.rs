specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-092#FIRST-HOUR-GATE");

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use vibe_specdoc::doc::Block;
use vibe_test_support::UserScratch;

const PAGE: &str = "start/vibesdd-first-hour.xml";
const IDS: [&str; 9] = [
    "init", "domain", "local", "add", "review", "preview", "apply", "close", "coverage",
];

fn matched_count(report: &str) -> Option<usize> {
    let mut summaries = report
        .lines()
        .filter_map(|line| line.strip_prefix("examples: "));
    let mut counts = BTreeMap::new();
    for field in summaries.next()?.split(',') {
        let (number, label) = field.trim().split_once(' ')?;
        if counts
            .insert(label, number.parse::<usize>().ok()?)
            .is_some()
        {
            return None;
        }
    }
    let matched = counts.remove("matched")?;
    let zero = [
        "differ",
        "failed",
        "skipped",
        "captured",
        "re-blessed",
        "unreadable page(s)",
    ];
    (summaries.next().is_none()
        && matched >= 8
        && counts.len() == zero.len()
        && zero.iter().all(|label| counts.get(label) == Some(&0)))
    .then_some(matched)
}

pub(super) fn check_first_hour() {
    let user = UserScratch::new();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap();
    let docs = root.join("vibevm/vibepacks/org.vibevm.core/vibevm-docs/v1.0.13");
    let page = docs.join("vibevm/vibespecs").join(PAGE);
    let before = std::fs::read(&page).unwrap();
    let temp = tempfile::tempdir().unwrap();
    let version = user
        .vibe()
        .current_dir(root)
        .arg("--version")
        .assert()
        .success();
    assert_eq!(
        std::str::from_utf8(&version.get_output().stdout)
            .unwrap()
            .trim_end(),
        format!("vibe {}", env!("CARGO_PKG_VERSION"))
    );
    user.vibe()
        .current_dir(root)
        .args(["check", "--path"])
        .arg(&docs)
        .assert()
        .success();
    let checked = user
        .vibe()
        .env("TERM", "xterm-256color")
        .current_dir(root)
        .args([
            "doc",
            "check",
            "--examples",
            "--only",
            &format!("{PAGE}#"),
            "--path",
        ])
        .arg(&docs)
        .arg("--sandbox")
        .arg(temp.path().join("examples"))
        .assert()
        .success();
    let report = std::str::from_utf8(&checked.get_output().stdout).unwrap();
    assert_eq!(
        std::fs::read(page).unwrap(),
        before,
        "check changed the page"
    );

    for (matched, skipped) in [(0, 0), (9, 1)] {
        assert_eq!(
            matched_count(&format!(
                "examples: {matched} matched, 0 captured, 0 re-blessed, 0 differ, 0 failed, {skipped} skipped, 0 unreadable page(s)"
            )),
            None
        );
    }
    let matched =
        matched_count(report).unwrap_or_else(|| panic!("invalid example summary:\n{report}"));
    let mut ids = BTreeSet::new();
    for mut fields in report.lines().map(str::split_whitespace) {
        if fields.next() != Some("ok") {
            continue;
        }
        let (path, id) = fields.next().unwrap().split_once('#').unwrap();
        assert_eq!(path, PAGE);
        assert!(ids.insert(id), "duplicate example {id}");
        assert_eq!(fields.next().unwrap(), format!("[hour-{id}]"));
        assert_eq!(fields.next(), None);
    }
    assert_eq!(ids.len(), matched, "{report}");
    assert_eq!(ids, BTreeSet::from(IDS));

    let fixture = temp.path().join("examples/f/hour-domain");
    let root = fixture.join("work/myproj");
    let read =
        |file| toml::from_str::<toml::Value>(&std::fs::read_to_string(file).unwrap()).unwrap();
    let lock = read(root.join("vibe.lock"));
    let versions: Vec<_> = lock["package"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| {
            p["group"].as_str() == Some("org.vibevm.world") && p["name"].as_str() == Some("vibesdd")
        })
        .map(|p| p["version"].as_str().unwrap())
        .collect();
    assert_eq!(versions, ["1.0.14"]);
    let installed = read(root.join("vibevm/vibedeps/org.vibevm.world.vibesdd/1.0.14/vibe.toml"));
    assert_eq!(installed["package"]["version"].as_str(), Some("1.0.14"));
    let skills: Vec<_> = installed["skill"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        skills,
        [
            "vibesdd-change",
            "vibesdd-build",
            "vibesdd-review-fold",
            "vibesdd-inspect",
            "vibesdd-adopt"
        ]
    );
    let releases: Vec<_> = std::fs::read_dir(fixture.join("registry/org.vibevm.world/vibesdd"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(releases, ["v1.0.14"]);

    let doc = vibe_specdoc::from_xml_with(
        std::str::from_utf8(&before).unwrap(),
        vibe_specdoc::Vocabulary::Doc,
    )
    .unwrap();
    let add = doc
        .sections
        .iter()
        .flat_map(|section| &section.blocks)
        .find_map(|node| match &node.block {
            Block::Example { id, expect, .. } if id == "add" => Some(expect),
            _ => None,
        })
        .expect("documented add report");
    let add: serde_json::Value = serde_json::from_str(add).unwrap();
    assert_eq!(add["operation"]["id"], "op-receipt");
    assert_eq!(add["operation"]["base"], "absent");
}
