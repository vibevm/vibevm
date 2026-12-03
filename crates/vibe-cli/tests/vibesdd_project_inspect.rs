specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-SKILL-INSPECT");

#[path = "vibesdd_package/projection.rs"]
mod projection;
#[path = "vibesdd_package/support.rs"]
mod support;

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};
use vibe_test_support::UserScratch;

const ID: &str = "inspect-receipts";
const URI: &str = "spec://org.fixture/demo/principles#FIRST";
const FILE: &str = "crates/receipts/src/lib.rs";
const AXES: [&str; 5] = [
    "change review",
    "coverage of expected addresses",
    "process status with gates",
    "reverse context for touched files",
    "project health",
];

#[derive(Debug, PartialEq, Eq)]
enum Entry {
    Directory,
    Link(PathBuf),
    File(Vec<u8>),
}

fn snapshot(root: &Path) -> BTreeMap<PathBuf, Entry> {
    walkdir::WalkDir::new(root)
        .into_iter()
        .map(|entry| {
            let entry = entry.unwrap();
            let path = entry.path();
            let ty = entry.file_type();
            let data = if ty.is_symlink() {
                Entry::Link(fs::read_link(path).unwrap())
            } else if ty.is_dir() {
                Entry::Directory
            } else {
                assert!(ty.is_file(), "{path:?}");
                Entry::File(fs::read(path).unwrap())
            };
            (path.strip_prefix(root).unwrap().to_owned(), data)
        })
        .collect()
}

fn prepare(root: &Path, user: &UserScratch) -> [String; 2] {
    let run = |args: &[&str]| {
        user.vibe().current_dir(root).args(args).assert().success();
    };
    run(&["change", "new", "--id", ID, "--title", "Inspect receipts"]);
    let change = root.join("vibevm/vibespecs/changes").join(ID);
    fs::write(change.join("intent.md"), "Amend the receipt count.\n").unwrap();
    fs::write(change.join("acceptance.md"), "Return two receipts.\n").unwrap();
    let op = ["change", "op", "retext", "--change", ID, "--target", URI];
    let body = [
        "--body",
        "Return two receipts.",
        "--pin",
        "--op-id",
        "op-count",
    ];
    run(&[op.as_slice(), body.as_slice()].concat());
    fs::write(root.join("specmap.toml"), "namespace='org.fixture/demo'\nscan_roots=['crates/receipts']\nspec_roots=[]\nroot_spec_docs=['vibevm/vibespecs/principles.xml']\n").unwrap();
    run(&[
        "--offline",
        "install",
        "--assume-yes",
        "--registry",
        support::registry().to_str().unwrap(),
    ]);
    let path = root.join(FILE);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let source = format!(
        "#[spec(implements = \"{URI}\")]\nfn receipts() -> u8 {{\n    1\n}}\n\n// one receipt\n"
    );
    fs::write(&path, &source).unwrap();
    let git = |args: &[&str]| {
        let out = assert_cmd::Command::new("git")
            .current_dir(root)
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "{args:?}: {out:?}");
        String::from_utf8(out.stdout).unwrap()
    };
    git(&["init", "-q"]);
    git(&["add", "-f", FILE]);
    fs::write(
        path,
        source
            .replace("    1", "    2")
            .replace("one receipt", "two receipts"),
    )
    .unwrap();
    let diff = git(&["diff", "--unified=0", "--", FILE]);
    diff.lines()
        .filter(|l| l.starts_with("@@ "))
        .map(|hunk| {
            let range = hunk.split_whitespace().nth(2).unwrap();
            let line: usize = range.strip_prefix('+').unwrap().parse().unwrap();
            format!("{FILE}:{line}")
        })
        .collect::<Vec<_>>()
        .try_into()
        .unwrap()
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-091#VIBESDD-SKILL-INSPECT")]
fn vibesdd_project_inspect_contract() {
    let (_tmp, user, root) = support::exercise_package();
    let positions = prepare(&root, &user);
    let (skill, recipe) = projection::project_skill(&root, &user, "vibesdd-inspect", "report.md");
    assert!(skill.contains(&format!("Report five axes in order: {}.", AXES.join("; "))));
    assert!(skill.contains("Name every unavailable axis and its diagnostic."));
    let [_intro, block, notes]: [&str; 3] =
        recipe.split("```").collect::<Vec<_>>().try_into().unwrap();
    assert!(
        notes.contains("name the axis and its diagnostic and continue collecting the other axes")
    );
    let commands: Vec<Vec<_>> = block
        .trim()
        .lines()
        .map(|l| l.split_whitespace().collect())
        .collect();
    let expected = [
        "vibe change review ID",
        "vibe coverage --change ID",
        "vibe process status --change ID --with-gates",
        "vibe where FILE:LINE",
        "vibe tree --json --schema-version 2",
        "vibe check",
    ]
    .map(|line| line.split_whitespace().collect::<Vec<_>>());
    assert_eq!(commands, expected);
    let state = || (snapshot(&root), snapshot(&user.settings));
    let before = state();
    for (pass, position) in positions.iter().enumerate() {
        let mut outputs = commands.iter().map(|argv| {
            let args = argv[1..].iter().map(|&s| match s {
                "ID" => ID,
                "FILE:LINE" => position,
                _ => s,
            });
            let out = user.vibe().current_dir(&root).args(args).output().unwrap();
            assert!(state() == before, "filesystem changed after {argv:?}");
            assert_eq!(out.status.code(), Some(0), "{argv:?}: {out:?}");
            String::from_utf8(out.stdout).unwrap()
        });
        let [review, coverage, process, reverse, tree, check] =
            std::array::from_fn(|_| outputs.next().unwrap());
        let operation = format!("op-count retext {URI} outcome=apply ");
        assert!(
            review.lines().any(|l| l.starts_with(&operation)),
            "{review}"
        );
        assert_eq!(
            coverage.lines().next(),
            Some("coverage: denominator=change rows=1")
        );
        let row = format!("{URI} state=");
        assert!(coverage.lines().any(|l| l.starts_with(&row)));
        for gate in [
            "no-open-questions not-applicable",
            "non-empty-artifact satisfied",
            "pins-fresh satisfied",
        ] {
            assert!(process.lines().any(|l| l == gate), "{process}");
        }
        let mut lines = reverse.lines();
        let diagnostic = lines.next().unwrap();
        let context = if pass == 0 {
            assert_eq!(diagnostic, "unique: 1 match(es)");
            let hit = lines.next().unwrap();
            assert!(hit.ends_with(&format!("{URI}      2")), "{hit}");
            Ok(reverse.as_str())
        } else {
            assert_eq!(diagnostic, "not-found: 0 match(es)");
            Err(diagnostic)
        };
        assert!(lines.next().is_none());
        let model: serde_json::Value = serde_json::from_str(&tree).unwrap();
        assert_eq!(model["schema_version"], 2);
        assert_eq!(model["project"]["name"], "demo");
        let summary = check.trim_end().lines().last().unwrap();
        assert!(
            summary.contains("0 errors · ") || summary.contains("every check passed"),
            "{check}"
        );
        let health = format!("{tree}\n{check}");
        let report = [
            ("change review", Ok(review.as_str())),
            ("coverage of expected addresses", Ok(coverage.as_str())),
            ("process status with gates", Ok(process.as_str())),
            ("reverse context for touched files", context),
            ("project health", Ok(health.as_str())),
        ];
        assert_eq!(report.map(|(axis, _)| axis), AXES);
        let unavailable = report
            .into_iter()
            .filter_map(|(axis, o)| o.err().map(|d| (axis, d)))
            .collect::<Vec<_>>();
        assert_eq!(
            unavailable,
            if pass == 0 {
                vec![]
            } else {
                vec![(AXES[3], "not-found: 0 match(es)")]
            }
        );
    }
}
