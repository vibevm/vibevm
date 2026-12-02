//! Exact checkout releases are opaque inputs to the fixture, including in its descendants.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-092#FIRST-HOUR-FIXTURES");

use super::{DocError, Path, PathBuf, REGISTRY_DIR, Result, copy_tree};
use std::{collections::BTreeMap, fs, io::ErrorKind};
use vibe_safefs::ensure_no_follow_walk;
use walkdir::WalkDir;

pub(super) fn destination(selection: &str) -> Option<PathBuf> {
    let (group, rest) = selection.split_once('/')?;
    let (name, version) = rest.split_once('@')?;
    let label = |s: &str| {
        s.starts_with(|c: char| c.is_ascii_lowercase())
            && s.ends_with(|c: char| c.is_ascii_alphanumeric())
            && s.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    };
    let decimal = |s: &str| {
        s == "0" || (!s.is_empty() && !s.starts_with('0') && s.bytes().all(|b| b.is_ascii_digit()))
    };
    (group.split('.').all(label)
        && label(name)
        && version.split('.').count() == 3
        && version.split('.').all(decimal))
    .then(|| {
        Path::new(REGISTRY_DIR)
            .join(group)
            .join(name)
            .join(format!("v{version}"))
    })
}

fn invalid(fixture: &str, selection: &str) -> DocError {
    DocError::Fixture {
        fixture: fixture.to_owned(),
        message: format!("invalid or unavailable registry package: {selection}"),
    }
}

// A missing suffix is fine, but a dangling link is an occupied address.
fn vacant(path: &Path) -> bool {
    let Ok(path) = std::path::absolute(path) else {
        return false;
    };
    path.ancestors()
        .last()
        .is_some_and(|anchor| ensure_no_follow_walk(anchor, &path, true).is_ok())
        && fs::symlink_metadata(path).is_err_and(|e| e.kind() == ErrorKind::NotFound)
}

pub(super) fn check_overlay(
    fixture: &str,
    overlay: &Path,
    protected: &BTreeMap<PathBuf, String>,
) -> Result<()> {
    for (rel, selection) in protected {
        if !vacant(&overlay.join(rel)) {
            return Err(invalid(fixture, selection));
        }
    }
    Ok(())
}

#[specmark::spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-092#FIRST-HOUR-FIXTURES")]
pub(super) fn stage(
    fixture: &str,
    selections: &[String],
    repo: Option<&Path>,
    root: &Path,
) -> Result<()> {
    let mut copies = BTreeMap::new();
    for selection in selections {
        let err = || invalid(fixture, selection);
        let rel = destination(selection).ok_or_else(err)?;
        let repo = repo.ok_or_else(err)?;
        let source = repo
            .join("vibevm/vibepacks")
            .join(rel.strip_prefix(REGISTRY_DIR).map_err(|_| err())?);
        let target = root.join(rel);
        let anchor = source.ancestors().last().ok_or_else(err)?;
        ensure_no_follow_walk(anchor, &source, false).map_err(|_| err())?;
        if !source.is_dir() || !vacant(&target) || copies.contains_key(&target) {
            return Err(err());
        }
        for entry in WalkDir::new(&source) {
            let entry = entry.map_err(|_| err())?;
            ensure_no_follow_walk(&source, entry.path(), false).map_err(|_| err())?;
            if !(entry.file_type().is_dir() || entry.file_type().is_file()) {
                return Err(err());
            }
        }
        copies.insert(target, source);
    }
    for (target, source) in copies {
        copy_tree(&source, &target)?;
    }
    Ok(())
}

#[cfg(test)]
#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-092#FIRST-HOUR-FIXTURES")]
fn named_registry_packages_are_private_pinned_inputs()
-> std::result::Result<(), Box<dyn std::error::Error>> {
    use super::{RunnerEnv, build_fixture, clone_for_example, display_path, substitute};
    let digest = |path: &Path| {
        vibe_registry::compute_copy_content_hash_with(vibe_registry::RecipeId::Tree1, path).unwrap()
    };
    let temp = tempfile::tempdir()?;
    let checkout = tempfile::tempdir()?;
    let repo = checkout.path().canonicalize()?;
    let pkg = temp.path().canonicalize()?;
    let env = RunnerEnv {
        binary: "unused".into(),
        cargo: "unused".into(),
        sandbox_root: pkg.join("sand"),
        repo_root: Some(repo.clone()),
        user_home: None,
        settings_home: None,
        timeout_secs: 1,
    };
    let examples = pkg.join("examples");
    let recipe = |name: &str, text: &str| -> std::io::Result<()> {
        let dir = examples.join(name);
        fs::create_dir_all(&dir)?;
        let recipe = format!("schema = 1\n[fixture]\n{text}\n");
        fs::write(dir.join("example.toml"), recipe)
    };
    let pin = "org.demo/guide@1.0.14";
    recipe("parent", r#"registry_packages = ["org.demo/guide@1.0.14"]"#)?;
    recipe("child", r#"from = "parent""#)?;
    let rel = Path::new("registry/org.demo/guide/v1.0.14");
    let src = repo.join("vibevm/vibepacks/org.demo/guide/v1.0.14");
    fs::create_dir_all(&src)?;
    fs::write(src.join("note"), b"${REGISTRY} ${SANDBOX}\n")?;
    let parent_path = display_path(&env.sandbox_root.join("f/parent"));
    fs::write(src.join("trap"), parent_path)?;
    let original = digest(&src);
    let overlay = examples.join("child/tree");
    fs::create_dir_all(overlay.join("work"))?;
    fs::write(overlay.join("work/note"), "${REGISTRY}")?;
    let mut built = BTreeMap::new();
    let parent = build_fixture(&pkg, &env, "parent", &mut built)?;
    let child = build_fixture(&pkg, &env, "child", &mut built)?;
    let a = clone_for_example(&child, pkg.join("a"))?;
    let b = clone_for_example(&child, pkg.join("b"))?;
    for m in [&child, &a, &b] {
        assert_eq!(
            fs::read_to_string(m.cwd.join("note"))?,
            substitute("${REGISTRY}", &m.root)
        );
    }
    assert_eq!(digest(&a.root.join(rel)), original);
    fs::write(a.root.join(rel).join("note"), "changed")?;
    assert_eq!(digest(&src), original);
    for m in [&parent, &child, &b] {
        assert_eq!(digest(&m.root.join(rel)), original);
    }
    fs::create_dir_all(overlay.join(rel))?;
    fs::write(overlay.join(rel).join("note"), "replacement")?;
    built.remove("child");
    assert!(build_fixture(&pkg, &env, "child", &mut built).is_err());
    let out = pkg.join("out");
    fs::create_dir(&out)?;
    stage("empty", &[], None, &out)?;
    for bad in ["org.demo/guide@1.0.13", "org.demo/../guide@1.0.14", pin] {
        assert!(stage("bad", &[pin.into(), bad.into()], Some(&repo), &out).is_err());
        assert!(!out.join(REGISTRY_DIR).exists());
    }
    fs::create_dir_all(out.join(rel))?;
    assert!(stage("exists", &[pin.into()], Some(&repo), &out).is_err());
    assert!(!out.join(rel).join("note").exists());
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&src, src.with_file_name("v1.0.15"))?;
        assert!(stage("link", &["org.demo/guide@1.0.15".into()], Some(&repo), &out).is_err());
        assert!(!out.join(rel).with_file_name("v1.0.15").exists());
    }
    Ok(())
}
