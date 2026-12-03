specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-087#THREE-WAY-BASE");

use super::*;
use crate::change::{
    documents_cases::{ADDR, ID, project},
    evaluation::evaluate,
    review::diff,
};
use std::{fs, process::Command};
use vibe_workspace::Workspace;

const DOC: &str = "common/SESSION";
const OLD: &str = r#"<A title="A" kind="req"><p>old</p></A>"#;
const NEW: &str = r#"<A title="A" kind="req"><p>new</p></A>"#;

fn wrapped(section: &str) -> String {
    format!(
        r#"<spec xmlns="https://vibevm.org/spec/1">{section}<B title="A" kind="req"><p>old</p></B></spec>"#
    )
}

fn git(repo: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .current_dir(repo)
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout)
        .unwrap()
        .trim_end()
        .to_owned()
}

fn commit(repo: &Path) -> String {
    git(repo, &["add", "."]);
    git(
        repo,
        &["-c", "commit.gpgsign=false", "commit", "-qm", "snapshot"],
    );
    git(repo, &["rev-parse", "HEAD"])
}

// Record every successful blob read (not just the ones that parse or match).
fn reads(bases: &GitBases, paths: &[String]) -> Vec<String> {
    let mut reads = vec![];
    bases.find_blob(paths, |tree, _, _| {
        reads.push(tree.oid().into());
        None::<()>
    });
    reads
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#THREE-WAY-BASE")]
fn native_git_base_matches_target_digest_and_stops_at_fifty() {
    let old = &from_xml(&wrapped(OLD)).unwrap().sections[0];
    let pin = unit_digest(old);
    let expected = section_xml(old);
    let new_pin = unit_digest(&from_xml(&wrapped(NEW)).unwrap().sections[0]);
    let delta = format!(
        "schema=1\n[[operation]]\nid='op-1'\nclass='remove'\ntarget='{ADDR}#A'\nbase='{pin}'\n"
    );
    let fixture = project(&delta, &[], &wrapped(OLD));
    let tmp = tempfile::tempdir().unwrap();
    let repo = tmp.path();
    let ws = repo.join("workspace");
    let node = ws.join("member");
    fs::create_dir(&ws).unwrap();
    fs::rename(fixture.path(), &node).unwrap();
    fs::write(
        ws.join("vibe.toml"),
        "[project]\nname='workspace'\nversion='1.0.0'\n[workspace]\nmembers=['member']\n",
    )
    .unwrap();
    let specs = node.join(vibe_core::layout::current_specs_root());
    let change = specs.join("changes").join(ID).join("change.toml");
    let manifest = fs::read_to_string(&change)
        .unwrap()
        .replace("selected_node = \".\"", "selected_node = \"member\"");
    fs::write(change, manifest).unwrap();
    let path = specs.join("common/SESSION.xml");
    fs::remove_file(&path).unwrap();
    let non_git = GitBases::capture(repo, None);
    git(repo, &["init", "-q"]);
    git(repo, &["config", "user.name", "Fixture"]);
    git(repo, &["config", "user.email", "test@example.invalid"]);
    let missing = commit(repo);
    fs::write(&path, wrapped(OLD)).unwrap();
    let oldest = commit(repo);
    let selected = Workspace::discover_selected(&node).unwrap();
    assert_eq!(selected.selected.as_str(), "member");
    let input = evaluate(
        &selected,
        &format!("native:{ID}"),
        Some(&missing),
        "2026-12-03",
    )
    .unwrap();
    let bases = GitBases::capture(&input.repository_root, input.target_oid.as_deref());
    assert!(input.baseline.get(DOC).is_none());
    let resolved = bases.native(&input, DOC, "A", &pin);
    let fields = diff(
        None,
        None,
        Some(&pin),
        resolved.as_deref(),
        input.evaluation.plan.operations[0].outcome,
    );
    assert_eq!(fields.diff_mode, "absent");
    assert_eq!(fields.pinned_base_status, Some("resolved-git"));
    assert_eq!(fields.pinned_base_text.as_deref(), Some(expected.as_str()));
    assert_eq!(non_git.native(&input, DOC, "A", &pin), None);
    assert_eq!(bases.native(&input, "common/UNKNOWN", "A", &pin), None);
    assert_eq!(bases.native(&input, DOC, "B", &pin), None);
    assert_eq!(bases.native(&input, DOC, "A", &new_pin), None);
    assert_eq!(bases.native(&input, DOC, "A", "absent"), None);
    let paths = &input.native_candidates[DOC];
    assert!(reads(&bases, &["missing/file.xml".into()]).is_empty());

    fs::write(&path, wrapped(NEW)).unwrap();
    let first_new = commit(repo);
    let at_new = GitBases::capture(repo, None);
    assert_eq!(
        at_new.native(&input, DOC, "A", &pin),
        Some(expected.clone())
    );
    assert_eq!(reads(&at_new, paths), [first_new.clone(), oldest.clone()]);
    assert_eq!(bases.native(&input, DOC, "A", &new_pin), None);

    // Fifty additional path touches, alternating just two blobs. Neither OID
    // nor blob deduplication may refill the window with an older commit.
    let mut changes = vec![first_new];
    for i in 0..50 {
        let xml = if i % 2 == 0 {
            wrapped(&NEW.replace("new", "later"))
        } else {
            wrapped(NEW)
        };
        fs::write(&path, xml).unwrap();
        changes.push(commit(repo));
    }
    let head = changes.last().unwrap().clone();
    let bounded = GitBases::capture(repo, None);
    assert_eq!(
        bounded.revisions(paths).collect::<Vec<_>>(),
        changes[1..].iter().rev().cloned().collect::<Vec<_>>()
    );
    assert_eq!(reads(&bounded, paths), [head.clone(), changes[49].clone()]);
    assert_eq!(bounded.native(&input, DOC, "A", &pin), None);
    let with_merge = GitBases::capture(repo, Some(&oldest));
    assert_eq!(
        reads(&with_merge, paths),
        [head, oldest, changes[49].clone()]
    );
    assert_eq!(with_merge.native(&input, DOC, "A", &pin), Some(expected));

    // A second eligible form at HEAD must not be preferred even if it matches.
    let md = "# History\n\n## Alpha {#A}\n\nMarkdown only.\n";
    let md_section = &from_markdown(md).unwrap().sections[0];
    let md_pin = unit_digest(md_section);
    fs::write(path.with_extension("md"), md).unwrap();
    commit(repo);
    assert_eq!(
        GitBases::capture(repo, None).native(&input, DOC, "A", &md_pin),
        None
    );
    fs::remove_file(path).unwrap();
    commit(repo);
    assert_eq!(
        GitBases::capture(repo, None).native(&input, DOC, "A", &md_pin),
        Some(section_xml(md_section))
    );
}
