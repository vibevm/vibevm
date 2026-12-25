//! The root help is an index of the actual command grammar.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-089#HELP-HEADING-GROUPS");

use std::collections::BTreeSet;
use std::{fs, path::Path};
use vibe_test_support::UserScratch;

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-089#HELP-HEADING-GROUPS")]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-089#HELP-NAMES-NEVER-BREAK")]
fn six_questions_and_groups() {
    let user = UserScratch::new();
    let project = tempfile::tempdir().unwrap();
    let run = |args: &[&str]| {
        user.vibe()
            .args(args)
            .current_dir(project.path())
            .env("LC_ALL", "C")
            .env("NO_COLOR", "1")
            .env("COLUMNS", "100")
            .output()
            .unwrap()
    };
    let success = |args: &[&str]| {
        let output = run(args);
        assert!(
            output.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout)
            .unwrap()
            .replace("\r\n", "\n")
    };
    let help = success(&["--help"]);
    let (_, after_usage) = help
        .split_once("Usage: vibe [OPTIONS] <COMMAND>\n\n")
        .unwrap();
    let (index, _) = after_usage.split_once("\n\nOptions:\n").unwrap();
    let mut sections = index.split("\n\n");
    let mut snapshot = sections.next().unwrap().to_owned();
    let mut names = BTreeSet::new();
    for section in sections {
        let mut rows = section.lines().peekable();
        snapshot.push_str("\n\n");
        if rows.peek().unwrap().ends_with(':') {
            snapshot.push_str(rows.next().unwrap());
            snapshot.push('\n');
        }
        let displayed: Vec<_> = rows
            .filter_map(|row| {
                let item = row.strip_prefix("  ").unwrap();
                if item.starts_with(' ') {
                    return None;
                } // wrapped description
                let name = item.split_whitespace().next().unwrap();
                assert!(names.insert(name), "repeated {name}");
                Some(name)
            })
            .collect();
        snapshot.push_str(&displayed.join(" "));
    }
    assert_eq!(
        snapshot,
        "Where did this text come from?  vibe where <phrase>
What would this change do?  vibe change review <id>
Which requirements have test evidence?  vibe coverage --change <id>
What is ready to work on?  vibe process status --change <id>
What units are in force?  vibe units --space baseline
What supplies the boot lane?  vibe tree --json --schema-version 2

Everyday SDD & Inspection:
check facts requirements units coverage change why process tree explain query select where

Project & Spec Authoring:
kit init validate generate build test run app create verify doc dialect workflow derive refactor flow contrib spec

Packages & Registry:
list pkg extensions install package deploy undeploy deployments outdated search uninstall update reinstall registry repo torrent publish cache

Agents & MCP:
ai tg agent agents mcp aiui skill agentic prompt

Workspaces & Boot:
hook remap storage show prefs files workspace wt user

Advanced / Plumbing:
secrets lang shell clean scrape term frame command friends self transfers operations dl artifacts tool tools bin specmap trace vars progress capabilities version

help"
    );
    assert!(names.remove("help"));
    assert!(!names.contains("review") && !names.contains("diff"));
    assert_eq!(
        names,
        source_commands().iter().map(String::as_str).collect()
    );

    let review = success(&["change", "review", "--help"]);
    assert!(review.contains("Usage: vibe change review "));
    assert_eq!(review, success(&["change", "diff", "--help"]));
    for (name, alias) in [
        ("contrib", "contribute"),
        ("torrent", "bt"),
        ("operations", "ops"),
    ] {
        assert!(
            help.lines()
                .any(|row| row.split_whitespace().next() == Some(name)
                    && row.contains(&format!("[aliases: {alias}]")))
        );
        assert_eq!(success(&[name, "--help"]), success(&[alias, "--help"]));
    }
    for name in ["self", "command"] {
        assert!(success(&[name, "--help"]).contains(&format!("Usage: vibe {name}")));
    }

    let change = project.path().join("openspec/changes/fixture-id");
    fs::create_dir_all(&change).unwrap();
    fs::write(change.join("proposal.md"), "# Proposal\n").unwrap();
    fs::write(
        project.path().join("vibe.toml"),
        r#"[project]
group = "org.example"
name = "demo"
version = "1.0.0"
[[project.sources]]
directory = "openspec"
media = "text/markdown"
interpretation = "dialect"
role = "spec"
loading = "scan"
dialect = "openspec"
edition = "2.2"
mount = "openspec"
"#,
    )
    .unwrap();
    let status = success(&["process", "status", "--change", "fixture-id"]);
    assert!(
        status.contains("process-status: change=fixture-id "),
        "{status}"
    );
    assert!(status.contains("proposal state=done"), "{status}");
    let bad = run(&["process", "status", "fixture-id"]);
    assert_eq!(bad.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&bad.stderr).contains("unexpected argument 'fixture-id'"));
}

fn source_commands() -> BTreeSet<String> {
    // A clean checkout need not be an installed Vibe project. Scan the actual
    // grammar files in a standalone source tree, without writing a specmap.
    let root = tempfile::tempdir().unwrap();
    let cli = root.path().join("crates/vibe-cli");
    fs::create_dir_all(cli.join("src/cli")).unwrap();
    for path in ["src/cli.rs", "src/cli/command.rs"] {
        fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR")).join(path),
            cli.join(path),
        )
        .unwrap();
    }
    let cfg = specmap_core::config::Config {
        scan_roots: vec!["crates/vibe-cli".into()],
        spec_roots: vec![],
        ..Default::default()
    };
    let map = vibe_trace::docscan::host_map(root.path(), &cfg);
    let names: BTreeSet<_> = map
        .codeItems
        .iter()
        .filter(|item| item.itemKind == "command" && item.crateName == "vibe-cli")
        .filter_map(|item| item.symbol.strip_prefix("vibe "))
        .filter(|name| !name.contains(' '))
        .map(str::to_owned)
        .collect();
    for name in ["where", "self", "command"] {
        assert!(names.contains(name), "missing source node vibe {name}");
    }
    names
}
