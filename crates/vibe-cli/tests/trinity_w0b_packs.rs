//! End-to-end checks against packages installed from the checkout's offline registry.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};
use vibe_test_support::UserScratch;

fn with_installed_packages(requirements: &str, check: impl FnOnce(&Path)) {
    let scratch = UserScratch::new();
    let project = tempfile::tempdir().unwrap();
    fs::write(
        project.path().join("vibe.toml"),
        format!("[project]\ngroup = \"org.example\"\nname = \"consumer\"\nversion = \"1.0.0\"\n[requires.packages]\n{requirements}\n"),
    )
    .unwrap();
    let registry = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../vibevm/vibepacks")
        .canonicalize()
        .unwrap();
    let result = scratch
        .vibe()
        .current_dir(project.path())
        .args(["--offline", "install", "--assume-yes", "--registry"])
        .arg(registry)
        .output()
        .unwrap();
    assert!(result.status.success(), "{result:?}");
    check(project.path());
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

    with_installed_packages(
        r#""flow:org.vibevm.world/multi-user-planning" = "=1.0.14""#,
        |root| {
            let skills = root.join("vibevm/vibedeps/org.vibevm.world.multi-user-planning/1.0.14/vibevm/vibespecs/skills");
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
        },
    );
}

const SLOT: &str = "vibevm/vibedeps/org.vibevm.world.working-rules/1.0.15";

fn with_working_rules(check: impl Fn(&Path, bool)) {
    for planning in [false, true] {
        let mut requirements = String::from(r#""flow:org.vibevm.world/working-rules" = "=1.0.15""#);
        if planning {
            requirements.push_str("\n\"flow:org.vibevm.world/multi-user-planning\" = \"=1.0.13\"");
        }
        with_installed_packages(&requirements, |root| check(root, planning));
    }
}

#[test]
fn w0b_role_routes_follow_the_installed_slot() {
    with_working_rules(|root, planning| {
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
        let mut expected = vec![boot.join("13-flow-working-rules.xml")];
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
        let adapter = format!("{rules}with-multi-user-planning.md");
        assert!(!main.contains("with-multi-user-planning.md"));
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
    let index: toml::Table =
        toml::from_str(&text(&root.join("vibevm/vibespecs/boot/INDEX.md"))).unwrap();
    let boot = index["entry"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["path"].as_str().unwrap())
        .find(|p| p.starts_with(SLOT) && p.ends_with("13-flow-working-rules.xml"))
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
            "with-multi-user-planning.md#the-list-is-the-plan",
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
    with_working_rules(|root, planning| {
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
