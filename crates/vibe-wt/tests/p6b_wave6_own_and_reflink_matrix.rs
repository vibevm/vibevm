specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);

#[path = "p6b_random_tree_fuzzer.rs"]
mod common;
use common::*;
use std::{fs, path::Path};
use vibe_reflink::LinkMode::{Auto, Copy};
use vibe_wt::{ops_subtree::*, *};

#[test]
fn p6b1_graph_families_own_and_clean_dirty_catch_up() {
    for (g, graph) in ["A-flat", "B", "C", "D"].into_iter().enumerate() {
        for operation in ["copy own", "move own", "catch-up clean", "catch-up dirty"] {
            step(700 + g as u64, 0, operation, || {
                let f = fixture(graph);
                #[cfg(unix)]
                f.links(false);
                if operation == "catch-up dirty" {
                    dirty(&f.b);
                }
                let before = snapshot(&f);
                oracle(&f, &before, &[]);
                let names = vec!["B".into(), "C".into()];
                let expected = own_reference(&f, &names, "main");
                let copy = operation == "copy own";
                let mut undo_expected = before.clone();
                if copy {
                    let mut opts = f.copy();
                    opts.strategy = SubtreeStrategy::Own;
                    run_subtree_copy(&f.main, &env(&f), &opts).unwrap();
                } else {
                    let mut base = f.mov();
                    base.strategy = if operation == "move own" {
                        SubtreeStrategy::Own
                    } else {
                        SubtreeStrategy::AsIs
                    };
                    let r = run_subtree_move_with_catch_up(
                        &f.main,
                        &env(&f),
                        &SubtreeCatchUpOptions {
                            base,
                            catch_up: operation.starts_with("catch-up"),
                        },
                    )
                    .unwrap();
                    let SubtreeReplayOutcome::Completed(report) = r else {
                        panic!("move did not complete: {r:?}");
                    };
                    for branch in report.moved_branches {
                        for relative in branch.materialized_symlinks {
                            let root = branch.worktree_path.as_ref().unwrap();
                            let path = root.join(&relative);
                            let actual = files(root).remove(&relative).unwrap();
                            let old = undo_expected
                                .checkouts
                                .get_mut(root)
                                .unwrap()
                                .files
                                .get_mut(&relative)
                                .unwrap();
                            assert!(old.link.is_some(), "reported path was not a symlink");
                            assert!(fs::symlink_metadata(&path).unwrap().is_file());
                            assert_eq!(actual.bytes, old.bytes);
                            assert!(actual.link.is_none());
                            // Only reported materializations remain owned files on undo.
                            *old = actual;
                        }
                    }
                }
                oracle(
                    &f,
                    &before,
                    &if copy {
                        vec![]
                    } else {
                        vec![f.b.clone(), f.c.clone()]
                    },
                );
                verify_own(&f, &expected, if copy { "-copy" } else { "" }, "main");
                if operation == "catch-up dirty" {
                    dirty_equal(&before, &f.b);
                }
                roundtrip(&f, &undo_expected);
            });
        }
    }
}

#[cfg(unix)]
fn link(target: &Path, path: &Path) {
    std::os::unix::fs::symlink(target, path).unwrap();
}
#[cfg(windows)]
fn link(target: &Path, path: &Path) {
    std::os::windows::fs::symlink_file(target, path).unwrap();
}

#[test]
fn p6b1_auto_and_forced_copy_hydration_subtree_isolation_and_utf8_paths() {
    for (cell, mode) in [Auto, Copy].into_iter().enumerate() {
        step(
            800 + cell as u64,
            0,
            "hydrate copy own catch-up undo",
            || {
                let f = fixture("A-flat");
                fs::write(f.main.join(".worktreeinclude"), "ignored/\n").unwrap();
                fs::write(f.main.join("ignored/cache"), b"hydration cache\0\n").unwrap();
                link(Path::new("cache"), &f.main.join("ignored/relative"));
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    fs::set_permissions(
                        f.main.join("ignored/cache"),
                        fs::Permissions::from_mode(0o751),
                    )
                    .unwrap();
                }
                git(&f.main, &["add", ".worktreeinclude"]);
                git(&f.main, &["commit", "-m", "hydrate inputs"]);
                let before_create = snapshot(&f);
                let name = "feat/team/sub-task";
                let r = run_switch(
                    &f.main,
                    &env(&f),
                    &SwitchOptions {
                        target: name.into(),
                        create: true,
                        child: true,
                        no_stash: true,
                        link_mode: Some(mode),
                        path: Some(f._tmp.path().join("hydrated")),
                        ..Default::default()
                    },
                )
                .unwrap();
                let p = r.target_path;
                oracle(&f, &before_create, &[]);
                let original = files(&f.main.join("ignored"));
                assert_eq!(files(&p.join("ignored")), original);
                fs::write(p.join("ignored/cache"), b"isolated child\0\n").unwrap();
                assert_eq!(
                    fs::read(f.main.join("ignored/cache")).unwrap(),
                    b"hydration cache\0\n"
                );
                assert_eq!(
                    fs::read(p.join("ignored/relative")).unwrap(),
                    b"isolated child\0\n"
                );
                fs::write(p.join("owned"), b"owned base\n").unwrap();
                fs::write(p.join("данные.txt"), b"utf8 filename\0\n").unwrap();
                git(&p, &["add", "owned", "данные.txt"]);
                git(&p, &["commit", "-m", "owned child work"]);
                dirty(&p);
                let before_copy = snapshot(&f);
                cli(
                    &f.main,
                    &[
                        "copy",
                        name,
                        "--to",
                        "main",
                        "--by",
                        "branch",
                        "--worktrees",
                        "--with-uncommitted",
                    ],
                );
                oracle(&f, &before_copy, &[]);
                let d = f.doc();
                let copied_name = format!("{name}-copy");
                let copied = d
                    .places
                    .values()
                    .find(|q| q.attachment.attached_branch() == Some(&copied_name))
                    .unwrap();
                let q = Path::new(&copied.path);
                assert_eq!(fs::read(q.join("локальный.txt")).unwrap(), b"untracked\0\n");
                assert_eq!(fs::read(q.join("owned")).unwrap(), b"working\0\n");
                assert_eq!(bytes(q, &["show", ":owned"]), b"owned base\n");
                dirty_equal(&before_copy, &p);
                assert_eq!(snapshot(&f).checkouts[&p], before_copy.checkouts[&p]);
                assert_eq!(
                    fs::read(q.join("данные.txt")).unwrap(),
                    b"utf8 filename\0\n"
                );
                fs::write(q.join("owned"), b"copy mutation\n").unwrap();
                assert_eq!(fs::read(p.join("owned")).unwrap(), b"working\0\n");
                // Copy undo deliberately refuses a dirty new checkout: assert that gate,
                // then explicitly discard only these disposable copied edits before undo.
                assert!(run_undo(&f.main, &env(&f), &UndoOptions::default()).is_err());
                git(q, &["reset", "--hard"]);
                git(q, &["clean", "-fdx"]);
                roundtrip(&f, &before_copy);
                let before_own = snapshot(&f);
                let expected = own_reference(&f, &[name.into()], "main");
                cli(
                    &f.main,
                    &[
                        "copy",
                        name,
                        "--to",
                        "main",
                        "--by",
                        "branch",
                        "--strategy",
                        "own",
                    ],
                );
                oracle(&f, &before_own, &[]);
                verify_own(&f, &expected, "-copy", "main");
                roundtrip(&f, &before_own);
                for catch_up in [false, true] {
                    let before = snapshot(&f);
                    let expected = own_reference(&f, &[name.into()], "A");
                    let args = if catch_up {
                        vec!["move", name, "--to", "A", "--by", "branch", "--catch-up"]
                    } else {
                        vec![
                            "move",
                            name,
                            "--to",
                            "A",
                            "--by",
                            "branch",
                            "--strategy",
                            "own",
                        ]
                    };
                    cli(&f.main, &args);
                    oracle(&f, &before, std::slice::from_ref(&p));
                    dirty_equal(&before, &p);
                    verify_own(&f, &expected, "", "A");
                    roundtrip(&f, &before);
                }
                assert_eq!(files(&f.main.join("ignored")), original);
            },
        );
    }
}
