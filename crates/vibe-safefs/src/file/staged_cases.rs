specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-FMT-CANONICAL");

use super::*;
use std::fs;

fn fixture() -> Result<(tempfile::TempDir, Project, Pinned)> {
    let tmp = tempfile::tempdir()?;
    let project = Project::open(&tmp.path().canonicalize()?)?;
    let parent = project.root_dir()?;
    Ok((tmp, project, parent))
}

#[test]
#[spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-FMT-CANONICAL")]
fn foundation_staged_publication_many_live() -> Result<()> {
    let (_tmp, p, dir) = fixture()?;
    let sequence = super::super::STAGE_SEQUENCE.load(std::sync::atomic::Ordering::Relaxed);
    let foreign = dir.join(&format!(".vibe-stage-{}-{sequence}", std::process::id()));
    fs::write(&foreign, b"neighbor")?;
    let mut stages = Vec::new();
    let mut names = std::collections::HashSet::new();
    for i in 0..66 {
        let name = format!("{i}.xml");
        let stage = p.prepare_in(&dir, &name, b"data", None)?;
        let path = stage.pending.as_ref().unwrap().stage_path().unwrap();
        assert!(path.exists() && names.insert(path));
        assert!(!dir.join(&name).exists());
        stages.push(stage);
    }
    for (i, mut stage) in stages.into_iter().enumerate() {
        if i % 2 == 0 {
            assert!(stage.commit_new()?.matches_current()?);
        } else {
            stage.discard()?;
        }
        assert!(stage.commit_replace().is_err());
    }
    assert!(names.iter().all(|n| !n.exists()));
    assert_eq!(fs::read(foreign)?, b"neighbor");
    Ok(())
}

#[test]
#[spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-CAS")]
fn foundation_staged_publication_foreign_names() -> Result<()> {
    let (_tmp, p, dir) = fixture()?;
    let bytes = b"same bytes";
    let mut first = p.prepare_in(&dir, "first.xml", bytes, None)?.commit_new()?;
    let mut second = p.prepare_in(&dir, "second.xml", bytes, None)?;
    fs::write(dir.join("second.xml"), bytes)?;
    assert!(matches!(
        second.commit_new(),
        Err(CommitFailure::BeforePublication(_))
    ));
    let stage = second.pending.as_ref().unwrap().stage_path().unwrap();
    fs::rename(&stage, dir.join("moved-stage"))?;
    fs::write(&stage, bytes)?;
    assert!(second.commit_replace().is_err());
    assert!(second.discard().is_err());
    drop(second);
    assert_eq!(fs::read(stage)?, bytes);
    fs::rename(first.path(), dir.join("moved-first"))?;
    fs::write(first.path(), bytes)?;
    assert!(!first.matches_current()?);
    assert!(matches!(
        first.remove_if_owned(),
        Err(OwnedTreeCleanupError::Third { .. })
    ));
    assert_eq!(fs::read(first.path())?, bytes);
    assert_eq!(fs::read(dir.join("second.xml"))?, bytes);
    Ok(())
}

#[test]
#[spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-086#CHANGE-OP-CAS")]
fn foundation_staged_publication_postlink_residue() -> Result<()> {
    let (_tmp, p, dir) = fixture()?;
    let mut prepared = p.prepare_in(&dir, "first.xml", b"same bytes", None)?;
    let error = prepared
        .publish(false, || anyhow::bail!("stage cleanup failed"))
        .unwrap_err();
    let CommitFailure::Published { mut receipt, .. } = error else {
        panic!("missing publication receipt")
    };
    drop(prepared);
    let stage = receipt.stage_path().unwrap();
    let path = receipt.path();
    assert!(receipt.matches_current()?);
    assert_eq!(fs::read(&stage)?, b"same bytes");
    assert_eq!(fs::read(&path)?, b"same bytes");
    let removal = receipt.remove_if_owned();
    #[cfg(windows)]
    {
        removal?;
        assert!(!path.exists() && !stage.exists());
    }
    #[cfg(not(windows))]
    {
        assert!(matches!(removal, Err(OwnedTreeCleanupError::Unsupported)));
        assert!(path.is_file() && stage.is_file());
    }
    Ok(())
}

#[cfg(unix)]
#[test]
#[spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-086#SPEC-FMT-CANONICAL")]
fn foundation_staged_publication_held_parent() -> Result<()> {
    let (_tmp, p, dir) = fixture()?;
    let outside = tempfile::tempdir()?;
    let parent = p.dir(&["docs"], true)?;
    fs::write(parent.join("first.xml"), b"old")?;
    let mut stage = p.prepare_in(&parent, "first.xml", b"new", Some(0o600))?;
    fs::rename(parent.path(), dir.join("moved"))?;
    std::os::unix::fs::symlink(outside.path(), parent.path())?;
    assert!(stage.commit_replace()?.matches_current()?);
    assert_eq!(fs::read(dir.join("moved/first.xml"))?, b"new");
    assert!(!outside.path().join("first.xml").exists());
    Ok(())
}
