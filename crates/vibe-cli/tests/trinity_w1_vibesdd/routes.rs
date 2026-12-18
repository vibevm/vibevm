use super::*;
use serde_json::{Value, json};
use std::{process::Command, time::SystemTime};

const DRIVER: &str = "vibe-workflow-driver";
const BASE: &str = "vibevm/vibespecs/common/queue.xml";
const ROOT: &str = "spec://org.example/consumer/common/queue#QUEUE";
const LEAF: &str = "spec://org.example/consumer/common/queue#LIMIT";

// Read one published row, not a second implementation of intent recognition. The
// expected destination and action are independent of the bytes we then exercise.
struct Guide {
    skills: PathBuf,
    text: String,
}
impl Guide {
    fn open(c: &Consumer) -> Self {
        c.project_skills();
        let skills = c.root().join(".claude/skills");
        let text = fs::read_to_string(skills.join(DRIVER).join("SKILL.md")).unwrap();
        Self { skills, text }
    }
    fn route(&self, label: &str, destination: &str, first: &str) -> (PathBuf, &str) {
        let mut rows = self.text.lines().filter_map(|line| {
            let cols: Vec<_> = line
                .strip_prefix('|')?
                .strip_suffix('|')?
                .split('|')
                .map(str::trim)
                .collect();
            (cols.len() == 3 && cols[0] == label).then(|| (cols[1], cols[2].trim_matches('`')))
        });
        let (dest, action) = rows.next().expect(label);
        assert!(rows.next().is_none(), "ambiguous row: {label}");
        let path = if let Some((_, link)) = dest.split_once("](") {
            self.skills
                .join(DRIVER)
                .join(link.strip_suffix(')').unwrap())
        } else {
            self.skills.join(dest.trim_matches('`')).join("SKILL.md")
        };
        assert_eq!(
            path.strip_prefix(&self.skills).unwrap(),
            Path::new(destination)
        );
        assert_eq!(action, first, "{label}");
        assert!(path.is_file(), "broken destination: {path:?}");
        (path, action)
    }
    fn skill(&self, label: &str, name: &str, first: &str) -> &str {
        self.route(label, &format!("{name}/SKILL.md"), first).1
    }
    fn track(&self, label: &str, track: &str, first: &str) -> (PathBuf, &str) {
        self.route(label, &format!("{DRIVER}/references/{track}.md"), first)
    }
}

fn file(c: &Consumer, path: &str, body: &str) {
    let path = c.root().join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, body).unwrap();
}
fn snapshot(c: &Consumer) -> [BTreeMap<PathBuf, Vec<u8>>; 2] {
    [
        project_files(c.root()),
        project_files(c.user.settings.parent().unwrap()),
    ]
}
fn review(c: &Consumer, cmd: &str, id: &str) -> Value {
    run_example(c, &cmd.replace("REF", "HEAD"), id)
}
fn paragraph<'a>(guide: &'a Guide, label: &str) -> &'a str {
    guide
        .text
        .lines()
        .find(|line| line.starts_with(label))
        .expect(label)
}
fn inline<'a>(line: &'a str, expected: &str) -> &'a str {
    let mut matching = line
        .split('`')
        .skip(1)
        .step_by(2)
        .filter(|s| *s == expected);
    let cmd = matching.next().expect(expected);
    assert!(matching.next().is_none());
    cmd
}

#[test]
fn w1_route_authority_boundary_local() {
    let c = Consumer::install();
    let guide = Guide::open(&c);
    let doc = r#"<spec xmlns="https://vibevm.org/spec/1"><QUEUE title="Queue" kind="req"><p>Public queue.</p><LIMIT title="Limit" kind="req"><p>Accept two entries.</p></LIMIT></QUEUE></spec>"#;
    file(
        &c,
        BASE,
        &vibe_specdoc::to_xml(&vibe_specdoc::from_xml(doc).unwrap()),
    );
    file(&c, "src/queue.sh", "admit() { test \"$1\" -lt 3; }\n");
    file(
        &c,
        "tests/queue-limit.sh",
        "set -eu\n. src/queue.sh\nadmit 2\n! admit 3\n",
    );
    fixture_git(&c, &["init", "-q"]);
    fixture_git(&c, &["add", "--", "vibe.toml", BASE, "src", "tests"]);
    fixture_git(&c, &["commit", "-qm", "Queue baseline"]);
    let revision = fixture_git(&c, &["rev-parse", "HEAD"]);
    let contexts = c.user.settings.join("steward/contexts");
    let unrelated = contexts.join("unrelated/plan.toml");
    fs::create_dir_all(unrelated.parent().unwrap()).unwrap();
    fs::write(&unrelated, "private = true\n").unwrap();
    // Snapshot reads themselves open every file. Arm the canary AFTER each
    // snapshot and inspect its access time before the next snapshot reads it.
    let arm = || {
        fs::File::open(&unrelated)
            .unwrap()
            .set_times(std::fs::FileTimes::new().set_accessed(SystemTime::UNIX_EPOCH))
            .unwrap()
    };
    let untouched = || {
        assert_eq!(
            fs::metadata(&unrelated).unwrap().accessed().unwrap(),
            SystemTime::UNIX_EPOCH
        )
    };
    let before = snapshot(&c);
    arm();
    let list = guide.skill(
        "Status without an ID",
        "vibesdd-inspect",
        "vibe change list",
    );
    assert_eq!(run_example(&c, list, "")["changes"], json!([]));
    let diagnose = guide.skill("Unknown usage", "vibesdd-inspect", "vibe workflow diagnose");
    let diagnosis = run_example(&c, diagnose, "");
    for (label, track) in [
        ("Preview an import", "import"),
        ("Preview adoption", "adopt"),
    ] {
        let (card, action) = guide.track(label, track, diagnose);
        assert_eq!(run_example(&c, action, ""), diagnosis);
        assert!(
            fs::read_to_string(card)
                .unwrap()
                .contains("Do not allocate a session")
        );
    }
    untouched();
    assert_eq!(snapshot(&c), before);

    let start = guide.skill(
        "Start an agreed local change",
        "vibesdd-change",
        "vibe change new --title TITLE",
    );
    let mut ids = Vec::new();
    for (title, target, old, new) in [
        (
            "Describe public queue",
            ROOT,
            "Public queue.",
            "Shared queue.",
        ),
        ("Increase queue limit", LEAF, "two entries", "three entries"),
    ] {
        let created = run_example(&c, &start.replace("TITLE", &format!("'{title}'")), "");
        let id = created["change_id"].as_str().unwrap();
        run_example(
            &c,
            &format!("vibe change op replace --change ID --target {target} --from-current --pin"),
            id,
        );
        let dir = c.root().join("vibevm/vibespecs/changes").join(id);
        let row = &table(dir.join("delta.toml"))["operation"][0];
        let payload = dir.join(row["payload"].as_str().unwrap());
        let body = fs::read_to_string(&payload).unwrap();
        assert!(body.contains(old));
        fs::write(payload, body.replace(old, new)).unwrap();
        fs::write(dir.join("intent.md"), title).unwrap();
        fs::write(
            dir.join("acceptance.md"),
            if target == LEAF {
                "Permit three entries; witness: tests/queue-limit.sh"
            } else {
                "Keep the nested limit."
            },
        )
        .unwrap();
        ids.push(id.to_owned());
    }
    let parent = &ids[0];
    let child = &ids[1];
    let context_id = "00000000-0000-4000-8000-000000000123";
    let matched = contexts.join(context_id);
    let selector = fixture_git(&c, &["symbolic-ref", "HEAD"]);
    fs::create_dir_all(&matched).unwrap();
    fs::write(
        matched.join("binding.toml"),
        toml::to_string(
            &serde_json::json!({"schema":1,"context_id":context_id,"repository_root":c.root(),"worktree_root":c.root(),"git_common_dir":c.root().join(".git"),"revision_selector":selector,"project_name":"consumer"}),
        )
        .unwrap(),
    )
    .unwrap();
    fs::write(
        matched.join("plan.toml"),
        format!("goal='queue limit'\nchange='{child}'\n"),
    )
    .unwrap();
    let before = snapshot(&c);
    arm();
    let candidates = run_example(&c, list, "");
    let rows = candidates["changes"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    for (title, id) in [
        ("Describe public queue", parent),
        ("Increase queue limit", child),
    ] {
        assert!(rows.iter().any(|r| r["title"] == title && r["id"] == **id));
    }
    let update = guide.skill(
        "Update a retained change",
        "vibesdd-change",
        "vibe change show ID",
    );
    assert_eq!(run_example(&c, update, parent)["id"], **parent);
    let exact = guide.skill(
        "Status for an exact change ID",
        "vibesdd-inspect",
        "vibe change show ID",
    );
    assert_eq!(
        run_example(&c, exact, child)["title"],
        "Increase queue limit"
    );
    let build = guide.skill(
        "Build a selected change",
        "vibesdd-build",
        "vibe change check ID",
    );
    assert_eq!(
        run_example(&c, build, child)["changes"][0]["operations"][0]["freshness"],
        "fresh"
    );
    let replay = guide.skill(
        "Review a selected change",
        "vibesdd-review-fold",
        "vibe change review ID --against REF",
    );
    assert_eq!(review(&c, replay, child)["target_oid"], revision);
    let installed = table(c.root().join("vibe.lock"));
    assert!(
        installed["package"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["name"].as_str() == Some("quickplan"))
    );
    guide.skill(
        "Status for an explicitly matched Track L campaign",
        "vibesdd-adopt",
        "Read the matched plan",
    );
    let binding = table(matched.join("binding.toml"));
    assert_eq!(binding["worktree_root"].as_str(), c.root().to_str());
    assert_eq!(
        binding["revision_selector"].as_str(),
        Some(selector.as_str())
    );
    assert_eq!(fixture_git(&c, &["rev-parse", &selector]), revision);
    let plan = table(matched.join("plan.toml"));
    assert_eq!(plan["goal"].as_str(), Some("queue limit"));
    assert_eq!(
        run_example(&c, exact, plan["change"].as_str().unwrap())["id"],
        **child
    );

    let compare = guide.skill(
        "Compare open changes",
        "vibesdd-review-fold",
        "vibe change list",
    );
    assert_eq!(run_example(&c, compare, ""), candidates);
    let both = inline(
        paragraph(&guide, "**Compare."),
        "vibe change review ID --against REF --with-coverage",
    );
    for (id, addr) in [(parent, ROOT), (child, LEAF)] {
        let report = review(&c, both, id);
        assert_eq!(report["change"], **id);
        assert_eq!(report["target_oid"], revision);
        assert_eq!(report["operations"][0]["target"], addr);
        assert_eq!(report["operations"][0]["outcome"], "apply");
        assert!(
            report["coverage"]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| r["address"] == addr && r["coverage_state"] == "target-missing-from-map"),
            "{}",
            report["coverage"]
        );
    }
    let onboard = guide.skill(
        "Onboard with one agreed change",
        "vibesdd-change",
        "vibe change show ID",
    );
    let shown = run_example(&c, onboard, child);
    let dir = c.root().join("vibevm/vibespecs/changes").join(child);
    let get_doc = |role: &str| {
        let doc = shown["documents"]
            .as_array()
            .unwrap()
            .iter()
            .find(|d| d["role"] == role)
            .unwrap();
        fs::read_to_string(dir.join(doc["path"].as_str().unwrap())).unwrap()
    };
    assert_eq!(get_doc("intent"), "Increase queue limit");
    let acceptance = get_doc("acceptance");
    let witness = acceptance
        .strip_prefix("Permit three entries; witness: ")
        .unwrap();
    assert_eq!(witness, "tests/queue-limit.sh");
    assert!(
        Command::new("bash")
            .current_dir(c.root())
            .arg(witness)
            .status()
            .unwrap()
            .success()
    );
    let tour = paragraph(&guide, "**Onboard.");
    let preview = run_example(&c, inline(tour, "vibe change apply ID --plan-only"), child);
    assert_eq!(preview["operations"][0]["outcome"], "apply");
    let diff = review(&c, inline(tour, replay), child);
    assert!(
        diff["operations"][0]["unified_diff"]
            .as_str()
            .unwrap()
            .contains("three entries")
    );
    untouched();
    assert_eq!(snapshot(&c), before);
    // Separate authority: apply just the descendant, then advance the target ref.
    run_example(&c, "vibe change apply ID", child);
    fixture_git(&c, &["add", "--", BASE]);
    fixture_git(&c, &["commit", "-qm", "Accept the new limit"]);
    let after = snapshot(&c);
    let remaining = review(&c, both, parent);
    assert_ne!(remaining["target_oid"], revision);
    assert_eq!(remaining["operations"][0]["outcome"], "refused");
    assert_eq!(remaining["operations"][0]["code"], "stale-base");
    assert_eq!(snapshot(&c), after);
}

fn launcher(c: &Consumer, guide: &Guide, bin: &Path) -> Command {
    guide.track(
        "Start the bridge track",
        "bridge",
        "Run the checked launcher",
    );
    let mut recipes = guide.text.lines().filter_map(|s| s.strip_prefix("bash "));
    let recipe = recipes.next().unwrap();
    assert!(recipes.next().is_none());
    let args: Vec<_> = recipe.split_whitespace().collect();
    assert_eq!(
        args,
        [
            format!("{SLOT}/bootstrap/workflow-driver.sh"),
            "bridge".into(),
            "bridge-first".into()
        ]
    );
    let mut cmd = Command::new("bash");
    cmd.current_dir(c.root())
        .args(args)
        .env("VIBE_BIN", bin)
        .env("HOME", c.user.settings.parent().unwrap())
        .env("USERPROFILE", c.user.settings.parent().unwrap())
        .env("VIBE_SETTINGS", &c.user.settings)
        .env("VIBE_REGISTRY_CACHE", &c.user.cache)
        .env("VIBEVM_SEARCH_CACHE_DIR", &c.user.search_cache)
        .env("VIBE_OFFLINE", "1")
        .env("PYTHONDONTWRITEBYTECODE", "1");
    cmd
}

#[test]
fn w1_route_authority_boundary_tracks() {
    let c = Consumer::install();
    let guide = Guide::open(&c);
    file(&c, ".gitignore", ".vibe/\n");
    file(
        &c,
        "vibevm/workflow.toml",
        "schema=1\ncontrol_level='strict'\n",
    );
    fixture_git(&c, &["init", "-q"]);
    fixture_git(
        &c,
        &[
            "add",
            "-f",
            "vibe.toml",
            "vibe.lock",
            "vibevm/workflow.toml",
            ".gitignore",
        ],
    );
    fixture_git(&c, &["commit", "-qm", "Strict consumer"]);
    let output = launcher(&c, &guide, Path::new(env!("CARGO_BIN_EXE_vibe")))
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let text = std::str::from_utf8(&output.stdout).unwrap();
    let diagnosis = run_example(&c, "vibe workflow diagnose", "");
    let binding = diagnosis["project_binding"].as_str().unwrap();
    assert_eq!(binding.len(), 64);
    assert!(!text.contains(binding));
    let domains = diagnosis["domains"].as_array().unwrap();
    assert!(text.contains(&format!("Domains: {}", domains.len())));
    assert!(text.contains("Next: vibe workflow list"));
    assert!(text.contains(&format!(
        "{}: coverage ",
        domains[0]["domain"].as_str().unwrap()
    )));
    let (_, issued) = text.split_once("Session: `").unwrap();
    let (id, _) = issued.split_once('`').unwrap();
    assert_eq!(
        id,
        vibe_workflow::state::session_id("bridge-first").unwrap()
    );
    let status = guide
        .skill(
            "Resume a named workflow session",
            DRIVER,
            "vibe workflow status --session SESSION",
        )
        .replace("SESSION", id);
    let before = snapshot(&c);
    let view = run_example(&c, &status, "");
    let next = inline(
        paragraph(&guide, "Read the returned"),
        "vibe workflow next --session SESSION",
    )
    .replace("SESSION", id);
    assert_eq!(run_example(&c, &next, ""), view);
    assert_eq!(view["generation"], 1);
    assert_eq!(view["session_id"], id);
    let prompt = view["prompt"]["body"].as_str().unwrap();
    assert!(!prompt.is_empty() && text.contains(prompt));
    assert_eq!(
        fs::read_dir(c.root().join(".vibe/workflows"))
            .unwrap()
            .count(),
        1
    );
    assert_eq!(snapshot(&c), before);

    // Request a strictly gated relocation to reach a real owner pause, without
    // staging an enrollment, creating an approval or changing the baseline.
    let pause = run_example(
        &c,
        &format!(
            "vibe workflow move --session {id} --step inspect --issued-generation 1 --to shared"
        ),
        "",
    );
    assert_eq!(pause["outcome"], "awaiting-owner");
    let scratch = tempfile::tempdir().unwrap();
    let evidence = scratch.path().join("evidence.json");
    fs::write(&evidence, b"{\"approved\":true}").unwrap();
    let before = snapshot(&c);
    let saved = run_example(&c, &status, "");
    assert_eq!(saved["digests"], json!([pause["effect_manifest_sha256"]]));
    let reply = c
        .command()
        .args([
            "--json",
            "workflow",
            "next",
            "--session",
            id,
            "--ack",
            saved["step_id"].as_str().unwrap(),
            "--issued-generation",
            &saved["generation"].to_string(),
            "--evidence",
        ])
        .arg(evidence)
        .assert()
        .failure();
    let refusal: Value = serde_json::from_slice(&reply.get_output().stdout).unwrap();
    assert_eq!(refusal["code"], "WF-APPROVAL-REQUIRED");
    assert_eq!(run_example(&c, &next, ""), saved);
    assert_eq!(snapshot(&c), before);
}

#[cfg(unix)]
#[test]
fn w1_route_authority_boundary_refusals() {
    use std::os::unix::fs::PermissionsExt;
    let c = Consumer::install();
    let guide = Guide::open(&c);
    let scratch = tempfile::tempdir().unwrap();
    let exe = scratch.path().join("limited engine");
    let log = scratch.path().join("calls");
    fs::write(&exe,r#"#!/bin/sh
printf '%s\n' "$*" >> "$TRACE"
case "$*" in
  'workflow next --help') test "$LACKS" != verb ;;
  'workflow '*\ --help|'workflow diagnose') exit 0 ;;
  '--json workflow start --track bridge --creation-key bridge-first') printf '%s\n' 'WF-UNSUPPORTED-TRACK'; exit 1 ;;
  *) exit 99 ;;
esac
"#).unwrap();
    fs::set_permissions(&exe, fs::Permissions::from_mode(0o700)).unwrap();
    let before = snapshot(&c);
    let calls = [
        "workflow start --help",
        "workflow status --help",
        "workflow next --help",
        "workflow decide --help",
        "workflow diagnose --help",
        "workflow diagnose",
        "--json workflow start --track bridge --creation-key bridge-first",
    ];
    for (mode, n, diagnostic) in [
        (
            "verb",
            3,
            "Unsupported workflow verb: next; use a capable binary.",
        ),
        ("track", 7, "WF-UNSUPPORTED-TRACK"),
    ] {
        fs::write(&log, "").unwrap();
        let output = launcher(&c, &guide, &exe)
            .env("LACKS", mode)
            .env("TRACE", &log)
            .output()
            .unwrap();
        assert!(!output.status.success());
        let err = std::str::from_utf8(&output.stderr).unwrap();
        assert!(err.contains(diagnostic), "{err}");
        if mode == "track" {
            assert!(err.contains("required capability: workflow start --track bridge"));
        }
        assert_eq!(
            fs::read_to_string(&log)
                .unwrap()
                .lines()
                .collect::<Vec<_>>(),
            calls[..n]
        );
        assert_eq!(snapshot(&c), before);
    }
}

#[test]
fn w1_route_authority_boundary_classification() {
    let c = Consumer::install();
    let guide = Guide::open(&c);
    let mut targets = BTreeSet::new();
    for (label, track) in [
        ("Start the bridge track", "bridge"),
        ("Start the upgrade track", "upgrade"),
        ("Start the deslop track", "deslop"),
        ("Preview an import", "import"),
        ("Preview adoption", "adopt"),
    ] {
        let first = if matches!(track, "import" | "adopt") {
            "vibe workflow diagnose"
        } else {
            "Run the checked launcher"
        };
        let (card, _) = guide.track(label, track, first);
        let text = fs::read_to_string(&card).unwrap();
        assert!(!text.lines().any(|s| s.starts_with('|')));
        let links: Vec<_> = text
            .split("](")
            .skip(1)
            .map(|s| s.split_once(')').unwrap().0)
            .filter(|s| *s == "classification.md")
            .collect();
        assert_eq!(links.len(), 1);
        targets.insert(
            card.parent()
                .unwrap()
                .join(links[0])
                .canonicalize()
                .unwrap(),
        );
    }
    assert_eq!(targets.len(), 1);
    let common = fs::read_to_string(targets.first().unwrap()).unwrap();
    let rows: Vec<_> = common
        .lines()
        .filter(|s| s.starts_with('|'))
        .skip(2)
        .collect();
    assert_eq!(rows.len(), 5);
    for (row, terms) in rows.iter().zip([
        &["spec/done", "implementation,verification"][..],
        &["spec/done", "audience"],
        &["doc/done", "requires=\"documentation\""],
        &["specification,external", "ref"],
        &["spec/void", "no `requires`", "heir"],
    ]) {
        for term in terms {
            assert!(row.contains(term), "{term}: {row}");
        }
    }
}
