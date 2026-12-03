//! End-to-end phrase search over the three read-only surfaces.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-089#WHERE-PHRASE-MODE");

use super::{finish, phrase_hits};
use anyhow::Result;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};
use vibe_core::{layout, machine_json_path};

fn snapshot(root: &Path) -> Result<BTreeMap<PathBuf, Vec<u8>>> {
    let mut files = BTreeMap::new();
    let mut dirs = vec![root.to_owned()];
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(dir)? {
            let path = entry?.path();
            if path.is_dir() {
                dirs.push(path);
            } else {
                files.insert(path.strip_prefix(root)?.to_owned(), fs::read(path)?);
            }
        }
    }
    Ok(files)
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-089#WHERE-PHRASE-MODE")]
fn where_phrase_three_surfaces() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path().canonicalize()?;
    let boot = root.join(layout::current_boot_dir());
    let inputs = root.join("inputs");
    fs::create_dir_all(boot.join("inputs"))?;
    fs::create_dir(&inputs)?;
    fs::write(
        root.join("vibe.toml"),
        "[project]\nname='app'\ngroup='org.demo'\nversion='1.0.0'\n",
    )?;
    let marker = "<!-- vibe:static host — rules.md -->\r\n";
    let lane = root.join(layout::current_boot_static_md());
    fs::write(&lane, format!("{marker}ÉCHO écho\r\n"))?;
    fs::write(
        root.join(layout::current_boot_index()),
        "[[entry]]\npath = \"inputs/notes.md\"\nkind = \"static\"\n",
    )?;
    fs::write(inputs.join("notes.md"), "Écho")?;
    fs::write(boot.join("inputs/notes.md"), "DECOY")?;
    let specs = root.join(layout::current_specs_root());
    fs::write(
        specs.join("D.md"),
        "## Rule {#R kind=req}\nÉcho in the unit\n",
    )?;
    let before = snapshot(&root)?;
    let search = |q| phrase_hits(&root, "project", q);
    let hits = search("éCHO")?;
    assert_eq!(hits.len(), 4);
    let offsets: Vec<_> = hits
        .iter()
        .filter(|h| h.snippet == "ÉCHO écho")
        .filter_map(|h| h.lane_offset)
        .collect();
    let start = marker.len() as u64;
    assert_eq!(offsets, [start, start + "ÉCHO ".len() as u64]);
    assert!(hits.iter().any(|h| h.snippet == "Écho"
        && h.editable_source_path == Some(machine_json_path(&inputs.join("notes.md")))
        && h.lane_offset.is_none()));
    assert!(
        hits.iter()
            .any(|h| h.spec_uri.as_deref() == Some("spec://org.demo/app/D#R")
                && h.snippet == "Écho in the unit"
                && h.lane_offset.is_none())
    );
    for query in ["DECOY", "absent", "vibe:static", ""] {
        assert!(search(query)?.is_empty());
    }
    assert_eq!(before, snapshot(&root)?);
    fs::write(&lane, format!("{marker}aaa"))?;
    let before = snapshot(&root)?;
    let all = search("aa")?;
    assert_eq!(
        all.iter().map(|h| h.lane_offset).collect::<Vec<_>>(),
        [Some(start), Some(start + 1)]
    );
    let report = finish(all, 1)?;
    assert_eq!(
        (report.total_matching, report.state, report.truncated),
        (2, "ambiguous", true)
    );
    assert_eq!(report.hits[0].lane_offset, Some(start));
    assert_eq!(before, snapshot(&root)?);
    assert_eq!(super::phrase::occurrences("İxx", "x"), [2, 3]);
    Ok(())
}

#[test]
fn where_phrase_three_surfaces_native_xml_and_embeds() -> Result<()> {
    let t = tempfile::tempdir()?;
    let root = t.path().canonicalize()?;
    fs::create_dir_all(root.join(layout::current_boot_dir()))?;
    fs::write(
        root.join("vibe.toml"),
        "[project]\nname='app'\ngroup='org.demo'\nversion='1.0.0'\n",
    )?;
    let xml = root.join(layout::current_specs_root()).join("Doc.xml");
    let row = "<p><F fact=\"true\">one &amp; two</F></p><p>one &amp; two</p>";
    fs::write(
        &xml,
        format!(
            "<spec xmlns=\"https://vibevm.org/spec/1\"><S title=\"Section\">\n{row}\n</S></spec>"
        ),
    )?;
    let lane = "<!-- vibe:static host — rules.md -->\n<!-- embed: spec://org.demo/app/Doc#S -->\n<!-- embed: spec://org.demo/app/Doc#F -->\none & two\n<!-- /embed: spec://org.demo/app/Doc#F -->\n<!-- /embed: spec://org.demo/app/Doc#S -->\n";
    fs::write(root.join(layout::current_boot_static_md()), lane)?;
    let hits = phrase_hits(&root, "project", "ONE & TWO")?;
    assert_eq!(hits.len(), 3);
    for (hit, unit) in hits.iter().zip(["F", "F", "S"]) {
        assert_eq!(
            hit.spec_uri,
            Some(format!("spec://org.demo/app/Doc#{unit}"))
        );
        assert_eq!(hit.editable_source_path, Some(machine_json_path(&xml)));
        assert_eq!(
            hit.snippet,
            if hit.lane_offset.is_some() {
                "one & two"
            } else {
                row
            }
        );
    }
    Ok(())
}
