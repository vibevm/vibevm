specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-089#WHERE-POSITION-MODE");
use super::{layers::Selection, *};
use std::{fs, path::Path};
struct Code;
impl CodePositionProvider for Code {
    fn hits(&self, _: &Path, path: &Path, line: u64) -> anyhow::Result<Vec<WhereHit>> {
        Ok(
            if path.ends_with(vibe_core::layout::current_boot_static_md()) && line == 4 {
                vec![WhereHit::code_edge(
                    "spec://org.demo/code/D#Z".into(),
                    &Origin::default(),
                    "code",
                )]
            } else {
                vec![]
            },
        )
    }
}
const DOC: &str = "vibevm/vibespecs/common/D.md";
fn project(root: &Path, name: &str, tail: &str, text: &str) -> anyhow::Result<()> {
    fs::create_dir_all(root.join("vibevm/vibespecs/common"))?;
    fs::write(
        root.join("vibe.toml"),
        format!(
            "[project]\ngroup='org.acme'\nname='{name}'\nversion='1.0.0'\n[layers]\nschema=1\n{tail}"
        ),
    )?;
    fs::write(root.join(DOC), text)?;
    crate::specmap_authority::publish(
        &crate::Workspace::load(root)?,
        root,
        &[(".".into(), Vec::new())].into(),
    )?;
    Ok(())
}
#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-089#WHERE-POSITION-MODE")]
fn where_position_layers_and_spans() -> anyhow::Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path().canonicalize()?.join("project");
    let settings = root.with_file_name("settings");
    let personal = settings.join("user-project");
    let target = "[[layers.targets]]\nid='pref'\nsource='spec://org.acme/auth/common/D#pref'\npolicy='overridable'\n";
    project(
        &root,
        "auth",
        target,
        "# Preference {#pref}\nneedle old\n# Other {#other}\nneedle other:phrase\n",
    )?;
    let relation = |id: &str, kind: &str| {
        format!(
            "[[layers.relations]]\nid='{id}'\nkind='{kind}'\ntarget='pref'\ntarget_layer='project'\nsource='spec://org.acme/user/common/D#{id}'\n"
        )
    };
    let rows = relation("first", "replace") + &relation("second", "supplement");
    project(
        &personal,
        "user",
        &rows,
        "# First {#first}\nneedle replace\n# Second {#second}\nneedle supplement\n# Sibling {#sibling}\nneedle sibling\n",
    )?;
    let lane = vibe_core::layout::current_boot_static_md();
    let text = "<!-- vibe:static host — rules.md -->\r\nouter\r\n<!-- embed: spec://org.acme/auth/D#R -->\r\nrule\r\n<!-- /embed: spec://org.acme/auth/D#R -->\r\n";
    fs::create_dir_all(root.join(&lane).parent().unwrap())?;
    fs::write(root.join(&lane), text)?;
    fs::write(root.join("STATIC.md"), text)?;
    fs::write(root.join("rules.md"), "outer")?;
    fs::write(root.join("vibevm/vibespecs/D.md"), "# Rule {#R}\nrule\n")?;
    let at = |line| format!("{}:{line}", lane.display());
    let report = inspect(&root, &at(4), 1, &Code)?;
    assert_eq!((report.state, report.total_matching), ("ambiguous", 2));
    let h = &report.hits[0];
    assert_eq!(h.spec_uri.as_deref(), Some("spec://org.acme/auth/D#R"));
    assert_eq!(
        h.lane_offset,
        Some(text.find("\r\nrule\r\n").unwrap() as u64 + 2)
    );
    assert!(h.editable_source_path.as_ref().unwrap().ends_with("/D.md"));
    assert_eq!(inspect(&root, &at(2), 1, &Code)?.hits[0].snippet, "outer");
    for query in [
        at(0),
        at(1),
        "STATIC.md:4".into(),
        "missing:44".into(),
        format!("{}:18446744073709551616", lane.display()),
    ] {
        assert_eq!(inspect(&root, &query, 1, &Code)?.state, "not-found")
    }
    assert_eq!(inspect(&root, "other:phrase", 1, &Code)?.state, "unique");
    let hits = || Selection::discover(&root, Some(settings.clone()))?.hits("needle", &Code);
    let control = |enabled| {
        format!(
            "schema=2\nbindings=[]\n[[user_controls]]\nuser_enabled={enabled}\n[user_controls.identity]\nkind='directory'\nnode='.'\nroot={}\n",
            toml::Value::String(root.to_str().unwrap().into())
        )
    };
    let file = settings.join("override-bindings.toml");
    fs::write(&file, control(true))?;
    let active = hits()?;
    assert_eq!(active.len(), 3, "{active:?}");
    for (id, line) in [("first", "needle replace"), ("second", "needle supplement")] {
        let uri = format!("spec://org.acme/user/common/D#{id}");
        let h = active
            .iter()
            .find(|h| h.spec_uri.as_ref() == Some(&uri))
            .unwrap();
        assert_eq!(h.snippet, line);
        assert_eq!(
            h.editable_source_path,
            Some(vibe_core::machine_json_path(&personal.join(DOC)))
        );
    }
    fs::create_dir_all(personal.join(&lane).parent().unwrap())?;
    fs::write(
        personal.join(&lane),
        format!(
            "<!-- vibe:static host — {DOC} -->\n{}",
            fs::read_to_string(personal.join(DOC))?
        ),
    )?;
    let selected = Selection::discover(&root, Some(settings.clone()))?;
    let lookup = |n| selected.hits(&format!("{}:{n}", personal.join(&lane).display()), &Code);
    assert_eq!(
        lookup(3)?[0].spec_uri.as_deref(),
        Some("spec://org.acme/user/common/D#first")
    );
    assert!(lookup(7)?.is_empty());
    let base = || -> anyhow::Result<()> {
        let mut rows = hits()?.into_iter().map(|h| h.snippet).collect::<Vec<_>>();
        rows.sort();
        assert_eq!(rows, ["needle old", "needle other:phrase"]);
        Ok(())
    };
    fs::write(&file, control(false))?;
    base()?;
    fs::write(&file, control(true))?;
    let manifest = personal.join("vibe.toml");
    let good = fs::read_to_string(&manifest)?;
    fs::write(&manifest, good + &relation("absent", "supplement"))?;
    base()?;
    #[cfg(unix)]
    {
        fs::remove_file(&file)?;
        std::os::unix::fs::symlink(root.join("rules.md"), &file)?;
        base()?;
        let external = root.with_file_name("external");
        let slot = "vibevm/vibedeps/org.acme.rules/1.2.0";
        fs::create_dir_all(&external)?;
        fs::create_dir_all(root.join(slot))?;
        fs::write(
            external.join("vibe.toml"),
            "[package]\ngroup='org.acme'\nname='rules'\nversion='1.2.0'\nkind='flow'\n",
        )?;
        fs::write(external.join("x.md"), "external needle")?;
        fs::write(root.join(slot).join("x.md"), "external needle")?;
        fs::write(
            root.join("vibe.lock"),
            format!(
                "[meta]\ngenerated_by='test'\ngenerated_at='test'\nschema_version=7\n[[package]]\ngroup='org.acme'\nname='rules'\nversion='1.2.0'\nkind='flow'\nsource_url='file://{}'\ncontent_hash='sha256:abc'\n",
                external.display()
            ),
        )?;
        fs::write(
            root.join(lane),
            format!("<!-- vibe:static org.acme/rules — {slot}/x.md -->\nexternal needle\n"),
        )?;
        let report = inspect(&root, "external needle", 1, &Code)?;
        assert_eq!(report.hits[0].package.as_deref(), Some("org.acme/rules"));
        assert_eq!(report.hits[0].editable_source_path, None);
    }
    Ok(())
}
