//! End-to-end integration tests for `vibe spec compose`.

mod common;

use std::fs;
use std::path::PathBuf;

use common::UserScratch;
use serde_json::Value;

fn write_file(dir: &tempfile::TempDir, name: &str, content: &str) -> PathBuf {
    let path = dir.path().join(name);
    fs::write(&path, content).expect("write fixture");
    path
}

#[test]
fn plan_only_json_reports_section_span_and_never_writes_output() {
    let scratch = UserScratch::new();
    let dir = tempfile::tempdir().unwrap();
    let base = write_file(
        &dir,
        "base.md",
        "---\ntitle: Demo\n---\n\n# Guide\n\n## Overview\nOld text.\n\n## Details\nKeep.\n",
    );
    let layer = write_file(&dir, "layer.md", "## Overview\nNew text.\n");
    let output = dir.path().join("out/composed.md");

    let res = scratch
        .vibe()
        .args(["--json", "spec", "compose", "--base"])
        .arg(&base)
        .arg("--layer")
        .arg(&layer)
        .args([
            "--strategy",
            "replace-section",
            "--selector",
            "overview",
            "--output",
        ])
        .arg(&output)
        .arg("--plan-only")
        .output()
        .unwrap();

    assert!(
        res.status.success(),
        "expected success; stdout={} stderr={}",
        String::from_utf8_lossy(&res.stdout),
        String::from_utf8_lossy(&res.stderr)
    );
    assert!(!output.exists(), "--plan-only must not create --output");
    assert!(
        !output.parent().unwrap().exists(),
        "--plan-only must not create output parent dirs"
    );

    let json: Value = serde_json::from_slice(&res.stdout).unwrap();
    assert_eq!(json["protocol"], "vibe-spec-compose/1");
    assert_eq!(json["mode"], "plan-only");
    assert_eq!(json["state"], "ok");
    assert_eq!(json["written"], false);
    assert_eq!(json["plan"]["line_ending"], "lf");
    assert_eq!(json["plan"]["preserved_frontmatter"], true);
    assert_eq!(json["plan"]["effective_start_index"], 0);
    let sec = &json["plan"]["layers"][0]["section_match"];
    assert_eq!(sec["heading"], "Overview");
    assert_eq!(sec["level"], 2);
    assert_eq!(sec["line_start"], 7);
    assert_eq!(sec["line_end"], 9);
}

#[test]
fn replace_section_writes_output_atomically_and_ignores_fenced_and_commented_headings() {
    let scratch = UserScratch::new();
    let dir = tempfile::tempdir().unwrap();
    let base_text = concat!(
        "---\n",
        "owner: team\n",
        "---\n\n",
        "# Spec\n\n",
        "```markdown\n",
        "## Target\n",
        "Fenced fake.\n",
        "```\n\n",
        "~~~md\n",
        "## Target\n",
        "Tilde fake.\n",
        "~~~\n\n",
        "<!--\n",
        "## Target\n",
        "-->\n\n",
        "## Target\n\n",
        "Real old.\n\n",
        "### Nested\n\n",
        "Old child.\n\n",
        "## Keep\n\n",
        "Untouched.\n",
    );
    let base = write_file(&dir, "base.md", base_text);
    let layer = write_file(&dir, "patch.md", "## Target\n\nReal new.\n");
    let output = dir.path().join("composed.md");

    let res = scratch
        .vibe()
        .args(["spec", "compose", "--base"])
        .arg(&base)
        .arg("--layer")
        .arg(&layer)
        .args([
            "--strategy",
            "replace-section",
            "--selector",
            "Target",
            "--output",
        ])
        .arg(&output)
        .output()
        .unwrap();

    assert!(
        res.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&res.stderr)
    );
    let written = fs::read_to_string(&output).unwrap();
    assert!(written.starts_with("---\nowner: team\n---\n\n# Spec\n"));
    assert!(written.contains("```markdown\n## Target\nFenced fake.\n```"));
    assert!(written.contains("~~~md\n## Target\nTilde fake.\n~~~"));
    assert!(written.contains("<!--\n## Target\n-->"));
    assert!(written.contains("## Target\n\nReal new.\n\n## Keep\n\nUntouched.\n"));
    assert!(!written.contains("Real old."));
    assert!(!written.contains("Old child."));
}

#[test]
fn replace_section_fails_nonzero_on_missing_or_ambiguous_section() {
    let scratch = UserScratch::new();
    let dir = tempfile::tempdir().unwrap();
    let base = write_file(&dir, "base.md", "# Doc\n\n## Dup\nOne.\n\n## Dup\nTwo.\n");
    let layer = write_file(&dir, "layer.md", "## Dup\nNew.\n");
    let output = write_file(&dir, "existing.md", "unchanged");

    for (selector, expected_code) in [
        ("Missing", "section_not_found"),
        ("Dup", "section_ambiguous"),
    ] {
        let res = scratch
            .vibe()
            .args(["--json", "spec", "compose", "--base"])
            .arg(&base)
            .arg("--layer")
            .arg(&layer)
            .args([
                "--strategy",
                "replace-section",
                "--selector",
                selector,
                "--output",
            ])
            .arg(&output)
            .output()
            .unwrap();

        assert!(
            !res.status.success(),
            "selector `{selector}` must fail closed"
        );
        let json: Value = serde_json::from_slice(&res.stdout).unwrap();
        assert_eq!(json["state"], "refused");
        assert_eq!(json["written"], false);
        assert_eq!(json["diagnostics"][0]["code"], expected_code);
        assert_eq!(fs::read_to_string(&output).unwrap(), "unchanged");
    }

    // Missing --selector with --strategy replace-section must also fail closed.
    let no_sel = scratch
        .vibe()
        .args(["--json", "spec", "compose", "--base"])
        .arg(&base)
        .arg("--layer")
        .arg(&layer)
        .args(["--strategy", "replace-section"])
        .output()
        .unwrap();
    assert!(!no_sel.status.success());
    let json: Value = serde_json::from_slice(&no_sel.stdout).unwrap();
    assert_eq!(json["diagnostics"][0]["code"], "invalid_arguments");
}

#[test]
fn wrap_strategy_supports_default_and_custom_placeholders_and_fails_on_bad_count() {
    let scratch = UserScratch::new();
    let dir = tempfile::tempdir().unwrap();
    let base = write_file(&dir, "base.md", "# Inner\n\nBody.\n");
    let wrap_default = write_file(&dir, "wrap.md", "HEADER\n{{body}}FOOTER\n");

    let ok = scratch
        .vibe()
        .args(["spec", "compose", "--base"])
        .arg(&base)
        .arg("--layer")
        .arg(&wrap_default)
        .args(["--strategy", "wrap"])
        .output()
        .unwrap();
    assert!(ok.status.success());
    assert_eq!(
        String::from_utf8_lossy(&ok.stdout),
        "HEADER\n# Inner\n\nBody.\nFOOTER\n"
    );

    let wrap_custom = write_file(&dir, "wrap_custom.md", "TOP\n@SLOT@\nBOTTOM\n");
    let ok_custom = scratch
        .vibe()
        .args(["spec", "compose", "--base"])
        .arg(&base)
        .arg("--layer")
        .arg(&wrap_custom)
        .args(["--strategy", "wrap", "--placeholder", "@SLOT@"])
        .output()
        .unwrap();
    assert!(ok_custom.status.success());
    assert_eq!(
        String::from_utf8_lossy(&ok_custom.stdout),
        "TOP\n# Inner\n\nBody.\n\nBOTTOM\n"
    );

    let bad_dup = write_file(&dir, "dup.md", "{{body}}\n{{body}}\n");
    let fail = scratch
        .vibe()
        .args(["--json", "spec", "compose", "--base"])
        .arg(&base)
        .arg("--layer")
        .arg(&bad_dup)
        .args(["--strategy", "wrap"])
        .output()
        .unwrap();
    assert!(!fail.status.success());
    let json: Value = serde_json::from_slice(&fail.stdout).unwrap();
    assert_eq!(json["diagnostics"][0]["code"], "placeholder_ambiguous");
}

#[test]
fn repeatable_layers_plan_shows_replace_truncation_and_preserves_existing_output_on_plan_only() {
    let scratch = UserScratch::new();
    let dir = tempfile::tempdir().unwrap();
    let base = write_file(&dir, "base.md", "# Base\n");
    let first = write_file(&dir, "first.md", "# First Replace\n");
    let second = write_file(&dir, "second.md", "# Second Replace\n");
    let output = write_file(&dir, "out.md", "ORIGINAL_SENTINEL");

    let plan_res = scratch
        .vibe()
        .args(["--json", "spec", "compose", "--base"])
        .arg(&base)
        .arg("--layer")
        .arg(&first)
        .arg("--layer")
        .arg(&second)
        .args(["--strategy", "replace", "--output"])
        .arg(&output)
        .arg("--plan-only")
        .output()
        .unwrap();

    assert!(plan_res.status.success());
    assert_eq!(fs::read_to_string(&output).unwrap(), "ORIGINAL_SENTINEL");
    let json: Value = serde_json::from_slice(&plan_res.stdout).unwrap();
    assert_eq!(json["plan"]["effective_start_index"], 1);
    assert_eq!(
        json["plan"]["layers"][0]["disposition"],
        "truncated_by_replace"
    );
    assert_eq!(json["plan"]["layers"][0]["replaced_by_index"], 1);
    assert_eq!(json["plan"]["layers"][1]["disposition"], "applied");

    // Now without --plan-only, it overwrites --output atomically.
    let write_res = scratch
        .vibe()
        .args(["spec", "compose", "--base"])
        .arg(&base)
        .arg("--layer")
        .arg(&first)
        .arg("--layer")
        .arg(&second)
        .args(["--strategy", "replace", "--output"])
        .arg(&output)
        .output()
        .unwrap();
    assert!(write_res.status.success());
    assert_eq!(fs::read_to_string(&output).unwrap(), "# Second Replace\n");
}
