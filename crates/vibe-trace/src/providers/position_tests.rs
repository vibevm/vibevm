//! Source-position oracles against the host scanner.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-089#WHERE-POSITION-MODE");

use super::HostCodePositions;
use std::{fs, path::Path};
use vibe_workspace::where_ctx::CodePositionProvider;

const SOURCE: &str = r#"#[spec(implements = "spec://org.acme/auth/D#A")]
#[spec(verifies = "spec://org.acme/auth/D#B")]
fn bounded() {
    let x = 1;
}

#[spec(implements = "spec://org.acme/elsewhere/D#C")]
fn bounded() {}
"#;

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-089#WHERE-POSITION-MODE")]
fn where_position_collects_target_edges() -> anyhow::Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().canonicalize()?;
    let rel = Path::new("crates/x/src/lib.rs");
    let path = root.join(rel);
    fs::create_dir_all(root.join("crates/x/src"))?;
    fs::write(&path, SOURCE)?;
    let hits = |path: &Path, line| HostCodePositions.hits(&root, path, line);
    assert!(hits(rel, 4)?.is_empty(), "no config");
    fs::write(
        root.join("vibe.toml"),
        "[project]\ngroup='org.acme'\nname='auth'\nversion='1.2.3'\n",
    )?;
    let specs = vibe_core::layout::current_specs_root();
    fs::create_dir_all(root.join(&specs))?;
    fs::write(
        root.join(&specs).join("D.md"),
        "## First {#A}\n`req r1`\n\n## Second {#B}\n`req r1`\n",
    )?;
    fs::write(
        root.join("specmap.toml"),
        format!(
            "namespace='org.acme/auth'\nscan_roots=['crates/*']\nspec_roots=['{}']\n",
            vibe_core::machine_json_path(&specs)
        ),
    )?;

    let workspace = vibe_workspace::Workspace::load(&root)?;
    vibe_workspace::specmap_authority::publish(
        &workspace,
        &root,
        &std::collections::BTreeMap::from([(".".into(), Vec::new())]),
    )?;
    let editable = vibe_core::machine_json_path(&path);
    for (query, line, snippet) in [
        (rel, 4, "    let x = 1;"),
        (path.as_path(), 1, SOURCE.lines().next().unwrap()),
        (rel, 5, "}"),
    ] {
        let mut rows = hits(query, line)?;
        rows.sort();
        assert_eq!(
            rows.iter()
                .map(|h| h.spec_uri.as_deref())
                .collect::<Vec<_>>(),
            [
                Some("spec://org.acme/auth/D#A"),
                Some("spec://org.acme/auth/D#B")
            ]
        );
        for hit in rows {
            assert_eq!(hit.package.as_deref(), Some("org.acme/auth"));
            assert_eq!(hit.version.as_deref(), Some("1.2.3"));
            assert_eq!(hit.layer.as_deref(), Some("project"));
            assert_eq!(hit.editable_source_path.as_deref(), Some(editable.as_str()));
            assert_eq!(hit.lane_offset, None);
            assert_eq!(hit.snippet, snippet);
        }
    }
    let second = hits(rel, 8)?;
    assert_eq!(second.len(), 1);
    assert_eq!(
        second[0].spec_uri.as_deref(),
        Some("spec://org.acme/elsewhere/D#C")
    );
    assert_eq!(second[0].version, None);
    for line in [0, 6, 9, u64::MAX] {
        assert!(hits(rel, line)?.is_empty());
    }
    let outside = tempfile::tempdir()?;
    let foreign = outside.path().join("lib.rs");
    fs::write(&foreign, SOURCE)?;
    assert!(hits(&foreign, 4)?.is_empty());
    assert!(hits(Path::new("../lib.rs"), 4)?.is_empty());
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(outside.path(), root.join("escape"))?;
        assert!(hits(Path::new("escape/lib.rs"), 4)?.is_empty());
    }
    assert_eq!(fs::read_to_string(path)?, SOURCE);
    assert!(!root.join("specmap.json").exists());
    Ok(())
}
