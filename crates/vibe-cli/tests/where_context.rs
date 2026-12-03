//! End-to-end reverse-context queries against one local project.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-089#WHERE-COMMAND");

use anyhow::Result;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};
use vibe_test_support::UserScratch;

fn files(root: &Path) -> Result<BTreeMap<PathBuf, Vec<u8>>> {
    let mut files = BTreeMap::new();
    for entry in walkdir::WalkDir::new(root) {
        let entry = entry?;
        if entry.file_type().is_file() {
            files.insert(
                entry.path().strip_prefix(root)?.into(),
                fs::read(entry.path())?,
            );
        }
    }
    Ok(files)
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-089#WHERE-COMMAND")]
fn cli_where_count_and_position() -> Result<()> {
    let user = UserScratch::new();
    let project = tempfile::tempdir()?;
    let root = project.path().canonicalize()?;
    let marker = "<!-- vibe:static host — rules.md -->\n";
    let uri = "spec://org.acme/auth/D#A";
    fs::create_dir_all(root.join("vibevm/vibespecs/boot"))?;
    fs::create_dir_all(root.join("crates/x/src"))?;
    fs::write(
        root.join("vibe.toml"),
        "[project]\ngroup='org.acme'\nname='auth'\nversion='1.2.3'\n",
    )?;
    fs::write(root.join("rules.md"), "needle needle\n")?;
    fs::write(
        root.join("vibevm/vibespecs/boot/STATIC.md"),
        format!("{marker}needle needle\n"),
    )?;
    fs::write(
        root.join("vibevm/vibespecs/D.md"),
        "## First {#A}\n`req r1`\n",
    )?;
    fs::write(
        root.join("specmap.toml"),
        "namespace='org.acme/auth'\nscan_roots=['crates/*']\nspec_roots=['vibevm/vibespecs']\n",
    )?;
    fs::write(
        root.join("crates/x/src/lib.rs"),
        format!("#[spec(implements = \"{uri}\")]\nfn answer() -> u8 {{\n    42\n}}\n"),
    )?;

    vibe_workspace::specmap_authority::publish(
        &vibe_workspace::Workspace::load(&root)?,
        &root,
        &BTreeMap::from([(".".into(), Vec::new())]),
    )?;
    let before = files(&root)?;
    let run = |cwd: &Path, args: &[&str]| -> Result<std::process::Output> {
        let out = user
            .vibe()
            .current_dir(cwd)
            .arg("where")
            .args(args)
            .output()?;
        assert_eq!(files(&root)?, before, "project changed after {args:?}");
        Ok(out)
    };
    let report = |args: &[&str]| -> Result<Value> {
        let out = run(&root, args)?;
        assert!(out.status.success(), "{out:?}");
        Ok(serde_json::from_slice(&out.stdout)?)
    };
    let editable = vibe_core::machine_json_path(&root.join("rules.md"));
    let hit = json!({
        "spec_uri": null, "package": "org.acme/auth", "version": "1.2.3", "layer": "project",
        "editable_source_path": editable, "lane_offset": marker.len(), "snippet": "needle needle"
    });
    let phrase = report(&["needle", "--limit", "1", "--json"])?;
    assert_eq!(
        phrase,
        json!({"protocol":"vibe-where-report/1", "state":"ambiguous", "hits":[hit], "total_matching":2, "truncated":true})
    );
    let lane = report(&["vibevm/vibespecs/boot/STATIC.md:2", "--json"])?;
    assert_eq!(lane["state"], "unique");
    assert_eq!(lane["hits"], json!([hit]));
    let code = report(&["crates/x/src/lib.rs:3", "--json"])?;
    assert_eq!(code["state"], "unique");
    assert_eq!(code["hits"][0]["spec_uri"], uri);
    assert_eq!(code["hits"][0]["snippet"], "    42");
    let missing = report(&["missing:1", "--json"])?;
    assert_eq!(
        missing,
        json!({"protocol":"vibe-where-report/1", "state":"not-found", "hits":[], "total_matching":0, "truncated":false})
    );

    let text = run(
        &user.settings,
        &["needle", "--limit", "1", "--path", root.to_str().unwrap()],
    )?;
    assert!(text.status.success(), "{text:?}");
    assert_eq!(
        String::from_utf8(text.stdout)?,
        format!("ambiguous: 2 match(es)\n{editable}  ?  needle needle\n")
    );
    for limit in ["0", "257"] {
        let out = run(&root, &["needle", "--limit", limit])?;
        assert_eq!(out.status.code(), Some(2), "{out:?}");
    }
    Ok(())
}
