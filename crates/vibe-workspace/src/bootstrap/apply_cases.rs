specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-088#FLOW-BOOTSTRAP-COMMAND");
use super::*;
use std::{cell::Cell, fs};
use vibe_safefs::{Pinned, arm_after_create_dir};
thread_local! { pub(super) static PREFIX: Cell<Option<usize>> = const { Cell::new(None) }; }
#[cfg(windows)]
thread_local! { static SWAP: Cell<bool> = const { Cell::new(false) }; }
#[cfg(windows)]
pub(super) fn before_cleanup(parent: &Pinned, name: &str) {
    if SWAP.replace(false) {
        fs::rename(parent.join(name), parent.join("moved")).unwrap();
        fs::create_dir(parent.join(name)).unwrap();
    }
}

#[test]
#[specmark::verifies("spec://org.vibevm.core/vibevm/common/PROP-088#FLOW-BOOTSTRAP-COMMAND")]
fn bootstrap_apply_rolls_back_only_owned_creations() -> Result<()> {
    for case in [
        "ok", "preseed", "partial", "identity", "peer", "reopen", "swap",
    ] {
        let tmp = tempfile::tempdir()?;
        let (selected, slot) = tests::fixture(tmp.path())?;
        let declaration = "[bootstrap]\nfiles=[{source='s',target='new/a'},{source='t',target='new/b'},{source='u',target='shared/c'}]";
        fs::write(
            slot.join("vibe.toml"),
            [tests::STARTER, declaration].concat(),
        )?;
        fs::write(slot.join("u"), b"three")?;
        let root = &selected.selected_root;
        fs::create_dir(root.join("shared"))?;
        fs::write(root.join("shared/keep"), b"old")?;
        let run = || apply(&selected, "org.demo/starter");
        let states = |r: &BootstrapReport| r.files.iter().map(|f| f.state).collect::<Vec<_>>();
        let diagnostic = || run().unwrap_err().to_string();
        match case {
            "ok" => {
                let r = run()?;
                assert_eq!((r.outcome, states(&r)), ("applied", vec!["create"; 3]));
                let r = run()?;
                assert_eq!(r.code, Some("target-exists"));
                assert_eq!(states(&r), ["exists"; 3]);
                for (path, bytes) in [("new/a", "one"), ("new/b", "two"), ("shared/c", "three")] {
                    assert_eq!(fs::read_to_string(root.join(path))?, bytes);
                }
            }
            "preseed" => {
                fs::write(root.join("shared/c"), b"peer")?;
                assert_eq!(states(&run()?), ["create", "create", "exists"]);
                assert!(!root.join("new").exists());
                assert_eq!(fs::read(root.join("shared/c"))?, b"peer");
            }
            "peer" => {
                let path = root.join("new/b");
                arm_after_create_dir(Some(Box::new(move |_, _| {
                    fs::write(&path, b"peer").unwrap();
                    None
                })));
                let err: BootstrapCollisionResidual = run().unwrap_err().downcast()?;
                assert_eq!(states(&err.report), ["create", "exists", "create"]);
                assert_eq!(err.report.code, Some("target-exists"));
                #[cfg(not(windows))]
                assert_eq!(err.residual_paths, ["new", "new/a"]);
                #[cfg(windows)]
                {
                    assert_eq!(err.residual_paths, ["new"]);
                    assert!(!root.join("new/a").exists());
                }
                assert_eq!(fs::read(root.join("new/b"))?, b"peer");
            }
            "reopen" | "swap" => {
                if case == "reopen" {
                    arm_after_create_dir(Some(Box::new(|_, _| {
                        Some(std::io::Error::other("reopen"))
                    })));
                } else {
                    #[cfg(unix)]
                    {
                        arm_after_create_dir(Some(Box::new(|dir, name| {
                            fs::rename(dir.join(name), dir.join("moved")).unwrap();
                            std::os::unix::fs::symlink("shared", dir.join(name)).unwrap();
                            None
                        })));
                    }
                    #[cfg(windows)]
                    {
                        SWAP.set(true);
                        PREFIX.set(Some(1));
                    }
                }
                assert!(diagnostic().ends_with("residual paths: new"));
                assert!(root.join("new").is_dir());
                if case == "swap" {
                    assert!(root.join("moved").is_dir());
                    assert!(!root.join("shared/a").exists());
                    #[cfg(unix)]
                    assert!(root.join("new").is_symlink());
                }
            }
            _ => {
                if case == "partial" {
                    PREFIX.set(Some(1));
                } else {
                    Pinned::bootstrap_fail_next_identity();
                }
                let error = run().unwrap_err().to_string();
                assert!(error.starts_with("bootstrap failed at new/a:"), "{error}");
                #[cfg(not(windows))]
                {
                    assert!(error.ends_with("residual paths: new, new/a"));
                    assert_eq!(
                        fs::read(root.join("new/a"))?,
                        if case == "partial" { &b"o"[..] } else { &[] }
                    );
                }
                #[cfg(windows)]
                assert!(!root.join("new").exists(), "{error}");
            }
        }
        assert_eq!(fs::read(root.join("shared/keep"))?, b"old");
    }
    Ok(())
}
