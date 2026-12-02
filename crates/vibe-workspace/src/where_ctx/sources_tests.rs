//! Reverse-context source fixtures.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-089#WHERE-EDITABLE-SOURCE");
use super::origin;
use std::{
    fs,
    path::{Path, PathBuf},
};
use vibe_core::{layout, machine_json_path};

fn write(root: &Path, rel: &str, body: &str) -> PathBuf {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, body).unwrap();
    path
}
fn wire(path: &Path) -> Option<String> {
    Some(machine_json_path(&path.canonicalize().unwrap()))
}
const PROJECT: &str = "[project]\ngroup='org.acme'\nname='app'\nversion='1.0.0'\n";
const PACKAGE: &str = "[package]\ngroup='org.acme'\nname='rules'\nversion='1.2.0'\nkind='flow'\n";

#[test]
fn where_never_returns_materialization() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let slot = write(
        &root,
        "vibevm/vibedeps/org.acme.rules/1.2.0/vibevm/vibespecs/boot/rules.md",
        "rule",
    );
    let pkg = root.join("vibevm/vibepacks/org.acme/rules/v1.2.0");
    let src = write(&pkg, "vibevm/vibespecs/boot/rules.md", "rule");
    write(&pkg, "vibe.toml", PACKAGE);
    let lock = "[meta]\ngenerated_by='test'\ngenerated_at='test'\nschema_version=7\n[[package]]\ngroup='org.acme'\nname='rules'\nversion='1.2.0'\nkind='flow'\nsource_url='member'\nsource_kind='path'\ncontent_hash='sha256:abc'\n";
    write(&root, "vibe.lock", lock);
    let hit = || origin(&root, "project", None, &slot);
    let found = hit();
    assert_eq!(found.package.as_deref(), Some("org.acme/rules"));
    assert_eq!(found.version.as_deref(), Some("1.2.0"));
    assert_eq!(found.layer.as_deref(), Some("dependency"));
    assert_eq!(found.editable_source_path, wire(&src));
    fs::write(&src, "unrelated author file").unwrap();
    assert!(hit().editable_source_path.is_none());
    fs::remove_file(&src).unwrap();
    assert_eq!(
        hit(),
        super::Origin {
            editable_source_path: None,
            ..found
        }
    );
    write(&pkg, "vibevm/vibespecs/boot/rules.md", "rule");
    write(&pkg, "vibe.toml", &PACKAGE.replace("rules", "other"));
    assert!(hit().editable_source_path.is_none());
    let member = root.join("member");
    fs::rename(pkg, &member).unwrap();
    write(&member, "vibe.toml", PACKAGE);
    assert_eq!(
        hit().editable_source_path,
        wire(&member.join("vibevm/vibespecs/boot/rules.md"))
    );
}

#[test]
fn where_never_returns_materialization_from_layer_roots() {
    let temp = tempfile::tempdir().unwrap();
    let settings = temp.path().canonicalize().unwrap();
    let personal = vibe_core::user_project::admit_root(Some(settings.clone())).unwrap();
    for (layer, root) in [
        ("project", settings.join("project")),
        ("personal", personal),
        (
            "override",
            settings.join("project-overrides/0123456789abcdef0123456789abcdef"),
        ),
    ] {
        write(&root, "vibe.toml", PROJECT);
        let rel = Path::new("inputs/notes.md");
        let src = write(&root, "inputs/notes.md", layer);
        let found = origin(&root, layer, None, rel);
        assert_eq!(found.layer.as_deref(), Some(layer));
        assert_eq!(found.editable_source_path, wire(&src));
        for path in [
            layout::current_boot_static_md(),
            layout::current_boot_index(),
            ".vibe/cache/copy.md".into(),
            "vibevm/vibefacts/copy.md".into(),
        ] {
            write(&root, path.to_str().unwrap(), "copy");
            assert!(
                origin(&root, layer, None, &path)
                    .editable_source_path
                    .is_none()
            );
        }
        #[cfg(unix)]
        {
            let outside = write(&settings, "outside.md", "outside");
            std::os::unix::fs::symlink(outside, root.join("escape")).unwrap();
            assert!(
                origin(&root, layer, None, Path::new("escape"))
                    .editable_source_path
                    .is_none()
            );
        }
    }
}

#[test]
fn where_never_returns_materialization_for_lowered_document() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    write(
        root,
        "vibe.toml",
        &format!(
            "{PROJECT}\n[[project.sources]]\ndirectory='specs-in'\nmedia='text/markdown'\ninterpretation='dialect'\nrole='spec'\nloading='scan'\ndialect='openspec'\nedition='2.2'\nmount='mirror'\n"
        ),
    );
    let src = write(root, "specs-in/specs/session/spec.md", "author");
    let out = write(root, "vibevm/vibespecs/mirror/session.xml", "output");
    let hit = || origin(root, "project", None, &out).editable_source_path;
    assert_eq!(hit(), None);
    let record = format!(
        "schema=1\nrecipe='openspec/2.2#1'\nconverter_recipe='{}'\nsource_directory='specs-in'\n[[document]]\npath='session'\nspace='baseline'\nsource='specs/session/spec.md'\nsource_sha256='sha256:{}'\noutput_sha256='sha256:{}'\n",
        crate::vibedeps::CONVERTER_RECIPE,
        crate::vibedeps::sha256_file(&src).unwrap(),
        crate::vibedeps::sha256_file(&out).unwrap()
    );
    write(root, "vibevm/vibespecs/mirror/LOWERED.toml", &record);
    assert_eq!(hit(), wire(&src));
    fs::write(&src, "changed").unwrap();
    assert_eq!(hit(), None);
}
