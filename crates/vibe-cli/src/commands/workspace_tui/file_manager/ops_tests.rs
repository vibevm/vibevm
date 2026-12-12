specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL");
use super::{ConflictChoice::*, TransferKind::*, *};
#[test]
fn transfer_plan_supports_guarded_conflict_decisions_and_verified_cross_fs_move() -> Result<()> {
    let t = tempfile::tempdir()?;
    let p = |s: &str| t.path().join(s);
    for n in ["a", "b", "x", "y"] {
        fs::write(p(n), n)?;
    }
    for n in ["dir", "other"] {
        fs::create_dir(p(n))?;
    }
    let mut git = std::process::Command::new("git");
    assert!(git.args(["init", "-q"]).arg(p("other")).status()?.success());
    let cancel = AtomicBool::new(false);
    let run = |kind, s: &str, d: PathBuf, force| {
        TransferPlan(kind, vec![p(s)], vec![d]).run(
            &[],
            &cancel,
            |_| OverwriteAll,
            |_, _| {},
            force,
        )
    };
    assert!(run(Move, "a", p("a"), false).is_err());
    for (s, d) in [
        ("dir", "dir/sub"),
        ("dir", "other"),
        ("dir", "x"),
        ("a", "dir"),
        ("a", "other/.git/HEAD"),
    ] {
        assert!(run(Copy, s, p(d), false).is_err());
    }
    let mut decisions = [Skip, Overwrite].into_iter();
    TransferPlan(Copy, vec![p("a"), p("b")], vec![p("x"), p("y")]).run(
        &[],
        &cancel,
        |_| decisions.next().unwrap_or(Abort),
        |_, _| {},
        false,
    )?;
    assert_eq!(fs::read(p("x"))?, b"x");
    assert_eq!(fs::read(p("y"))?, b"b");
    run(Move, "a", p("x"), true)?;
    assert!(!p("a").exists());
    assert_eq!(fs::read(p("x"))?, b"a");
    #[cfg(target_os = "linux")]
    if let Ok(other) = tempfile::tempdir_in("/dev/shm") {
        use std::os::unix::fs::MetadataExt;
        if fs::metadata(t.path())?.dev() != fs::metadata(other.path())?.dev() {
            let out = other.path().join("out");
            run(Move, "b", out.clone(), false)?;
            assert!(!p("b").exists());
            assert_eq!(fs::read(out)?, b"b");
        }
    }
    cancel.store(true, Ordering::Relaxed);
    assert!(run(Copy, "x", p("z"), false).is_err());
    Ok(())
}

#[cfg(unix)]
#[test]
fn guarded_links_and_size() -> Result<()> {
    use dialogs::SingleLinePrompt as Prompt;
    let t = tempfile::tempdir()?;
    let root = t.path().canonicalize()?;
    let f = root.join("file");
    fs::write(&f, b"123")?;
    let prompt = |s: &str| Prompt::new(s.into());
    links::ChmodModal(prompt("600")).apply(&f, &[])?;
    links::LinkModal(prompt("hard"), true).apply(&f, &[])?;
    links::LinkModal(prompt("soft"), false).apply(&f, &[])?;
    assert!(mkdir_nested(root.clone(), "soft/sub".as_ref()).is_err());
    let size = spawn_dir_size(root, Default::default());
    assert_eq!(size.join().map_err(|_| anyhow::anyhow!("panic"))??, 6);
    Ok(())
}
