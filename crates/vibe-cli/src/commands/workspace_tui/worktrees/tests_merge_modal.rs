specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);

use super::merge_modal::{MergeModalModel, MergeTargetOption};

#[test]
fn p4b3_merge_modal_exports_exist() {
    let _ = (
        std::any::type_name::<MergeModalModel>(),
        std::any::type_name::<MergeTargetOption>(),
    );
}

use super::{
    actions::*,
    tests_actions::{Fixture, git},
    *,
};
use anyhow::{Context, Result};

fn press(app: &mut WorkspaceApp, code: K) {
    let event = Event::Key(KeyEvent::new(code, KeyModifiers::NONE));
    if app.worktrees.dialog.is_some() || app.worktrees.commit_modal.is_some() {
        app.lifecycle_event(&event);
    } else {
        let _ = app.worktree_key(KeyEvent::new(code, KeyModifiers::NONE));
    }
}
fn rendered(app: &WorkspaceApp) -> String {
    let area = Rect::new(0, 0, 160, 30);
    let mut buffer = Buffer::empty(area);
    app.draw_lifecycle(area, &mut buffer);
    (0..30)
        .map(|y| {
            (0..160)
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>()
                + "\n"
        })
        .collect()
}
fn files_under(root: &std::path::Path) -> Result<std::collections::BTreeMap<PathBuf, Vec<u8>>> {
    let mut result = std::collections::BTreeMap::new();
    let mut dirs = vec![root.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                dirs.push(entry.path());
            } else if entry.file_type()?.is_file() {
                result.insert(
                    entry.path().strip_prefix(root)?.into(),
                    std::fs::read(entry.path())?,
                );
            }
        }
    }
    Ok(result)
}

#[test]
fn p4b4_merge_modal_c_opens_carry_picker_checks_file_and_carries_on_merge() -> Result<()> {
    let f = Fixture::new()?;
    let child = f.child(&f.a, "wt1", false)?;
    git(&child, &["commit", "--allow-empty", "-qm", "advance"])?;
    let exclude = f.a.join(".git/info/exclude");
    std::fs::write(
        &exclude,
        format!(
            "{}\n.env.local\nnotes/\n",
            std::fs::read_to_string(&exclude)?
        ),
    )?;
    std::fs::write(child.join(".env.local"), "private=source\n")?;
    std::fs::create_dir(child.join("notes"))?;
    std::fs::write(child.join("notes/plan.md"), "plan\n")?;
    let mut app = f.app(&child)?;
    press(&mut app, K::Char('m'));
    assert!(rendered(&app).contains("c: choose files"));
    let before = files_under(&f.a.join(".git"))?;
    press(&mut app, K::Char('c'));
    assert_eq!(files_under(&f.a.join(".git"))?, before);
    let text = rendered(&app);
    assert!(
        text.contains("Carry files outside Git") && text.contains("[ ]"),
        "{text}"
    );
    // Esc first dismisses a diff, then the picker, leaving Merge open.
    press(&mut app, K::Char('d'));
    assert!(
        app.worktrees
            .dialog
            .as_ref()
            .unwrap()
            .carry_picker
            .as_ref()
            .unwrap()
            .diff_preview
            .is_some()
    );
    press(&mut app, K::Esc);
    assert!(
        app.worktrees
            .dialog
            .as_ref()
            .unwrap()
            .carry_picker
            .is_some()
    );
    press(&mut app, K::Esc);
    assert!(
        app.worktrees
            .dialog
            .as_ref()
            .unwrap()
            .carry_picker
            .is_none()
    );
    press(&mut app, K::Char('c'));
    press(&mut app, K::Char(' '));
    press(&mut app, K::Enter);
    let d = app
        .worktrees
        .dialog
        .as_ref()
        .context("merge remains open")?;
    assert!(d.carry_picker.is_none());
    assert_eq!(
        d.merge_modal.as_ref().unwrap().carry_paths,
        vec![PathBuf::from(".env.local")]
    );
    assert!(rendered(&app).contains(&format!(
        "1 of {} files selected to carry",
        d.merge_modal.as_ref().unwrap().outside_git_count
    )));
    let job = app.worktrees.dialog.take().unwrap().job;
    job.execute(&f.env)?;
    assert_eq!(std::fs::read(f.a.join(".env.local"))?, b"private=source\n");
    assert!(!f.a.join("notes/plan.md").exists());
    Ok(())
}

#[test]
fn p4b4_worktrees_shift_c_opens_commit_selected_and_commits_only_checked_file() -> Result<()> {
    let f = Fixture::new()?;
    std::fs::write(f.a.join("a.txt"), "initial\n")?;
    git(&f.a, &["add", "a.txt"])?;
    git(&f.a, &["commit", "-qm", "add a"])?;
    std::fs::write(f.a.join("a.txt"), "modified\n")?;
    std::fs::write(f.a.join("b.txt"), "new\n")?;
    let mut app = f.app(&f.a)?;
    let before = files_under(&f.a.join(".git"))?;
    let _ = app.worktree_key(KeyEvent::new(K::Char('C'), KeyModifiers::SHIFT));
    assert_eq!(files_under(&f.a.join(".git"))?, before);
    assert!(rendered(&app).contains("Commit selected changes"));
    press(&mut app, K::Down);
    press(&mut app, K::Char(' '));
    assert_eq!(
        app.worktrees
            .commit_modal
            .as_ref()
            .unwrap()
            .selected_summary()
            .0,
        1
    );
    press(&mut app, K::Enter);
    for c in "feat: partial".chars() {
        press(&mut app, K::Char(c));
    }
    press(&mut app, K::Enter);
    assert!(app.worktrees.commit_modal.is_none());
    assert_eq!(git(&f.a, &["log", "-1", "--format=%s"])?, "feat: partial");
    assert_eq!(
        git(
            &f.a,
            &["diff-tree", "--no-commit-id", "--name-only", "-r", "HEAD"]
        )?,
        "b.txt"
    );
    assert_eq!(git(&f.a, &["diff", "--name-only"])?, "a.txt");
    assert!(git(&f.a, &["diff", "--cached", "--name-only"])?.is_empty());
    let _ = app.worktree_key(KeyEvent::new(K::Char('k'), KeyModifiers::CONTROL));
    assert!(app.worktrees.commit_modal.is_some());
    press(&mut app, K::Esc);
    assert!(app.worktrees.commit_modal.is_none());
    Ok(())
}

#[test]
fn p4b3_worktrees_merge_modal_shows_b2_diverged_targets_outside_git_and_executes_chosen_target()
-> Result<()> {
    let f = Fixture::new()?;
    let child = f.child(&f.b, "child", false)?;
    git(&child, &["commit", "--allow-empty", "-qm", "advance"])?;
    vibe_wt::run_branch_create(&f.b, &f.env, "physical", Some("topic"), None, false)?;
    vibe_wt::run_switch_in_place(
        &f.b,
        &f.env,
        &vibe_wt::InPlaceSwitchOptions {
            target: "physical".into(),
            in_place: None,
            create: false,
            base: None,
            execute: vec![],
            no_cd: true,
            yes: false,
            is_tty: false,
        },
    )?;
    let exclude = f.a.join(".git/info/exclude");
    std::fs::write(
        &exclude,
        format!("{}\n.env.local\n", std::fs::read_to_string(&exclude)?),
    )?;
    std::fs::write(child.join(".env.local"), "private=source\n")?;
    let mut app = f.app(&child)?;
    app.lifecycle_request(WorktreeCommand::Merge)?;
    let before = git(&f.a, &["show-ref"])?;
    let metadata_before = files_under(&f.a.join(".git"))?;
    press(&mut app, K::Char('m'));
    let modal = app
        .worktrees
        .dialog
        .as_ref()
        .context("missing merge dialog")?
        .merge_modal
        .as_ref()
        .context("missing rich model")?;
    assert_eq!(modal.selected_target(), "physical");
    assert_eq!(modal.target_options.len(), 2);
    assert!(modal.outside_git_count >= 1);
    assert!(modal.outside_git_preview.iter().any(|p| p == ".env.local"));
    let outside_count = modal.outside_git_count;
    let text = rendered(&app);
    assert!(
        text.lines()
            .any(|l| l.contains("(*) physical — parent of this worktree")),
        "{text}"
    );
    assert!(
        text.contains("Outside Git:") && text.contains(&format!("{outside_count} files differ")),
        "{text}"
    );
    for label in [
        "From:",
        "Into:",
        "After merge:",
        "[ Merge ]",
        "The worktree and the branch have different parents",
        "( ) topic — parent of the branch",
        "go to trash",
    ] {
        assert!(text.contains(label), "{text}");
    }
    for label in [
        "From:        ",
        "Into:        ",
        "Outside Git: ",
        "After merge: ",
        "[ Merge ]   [ Cancel ]",
    ] {
        assert!(text.contains(label), "{text}");
    }
    let place_id = super::merge_modal::inspect_readonly(|| {
        let repo = vibe_wt::RepoContext::discover(&f.b)?;
        let doc = vibe_wt::family::overlay_live_inventory(&vibe_wt::family::FamilyStore::new(
            &repo.git_common_dir,
        ))?;
        Ok(doc
            .places
            .values()
            .find(|p| PathBuf::from(&p.path) == f.b)
            .context("target place")?
            .id
            .clone())
    })?;
    assert!(
        text.contains(&format!(
            "physical is open in {}; its files will be updated",
            place_id
        )),
        "{text}"
    );
    assert_eq!(git(&f.a, &["show-ref"])?, before);
    let metadata_after = files_under(&f.a.join(".git"))?;
    let changed: std::collections::BTreeSet<_> = metadata_before
        .keys()
        .chain(metadata_after.keys())
        .filter(|p| metadata_before.get(*p) != metadata_after.get(*p))
        .collect();
    assert!(changed.is_empty(), "Modal inspection wrote {changed:?}");
    {
        let modal = app
            .worktrees
            .dialog
            .as_mut()
            .unwrap()
            .merge_modal
            .as_mut()
            .unwrap();
        modal.toggle_keep();
        modal.outside_git_count = 1;
    }
    assert!(rendered(&app).contains("1 file differs; none selected to carry"));
    assert!(rendered(&app).contains("stay in the source worktree"));
    {
        let modal = app
            .worktrees
            .dialog
            .as_mut()
            .unwrap()
            .merge_modal
            .as_mut()
            .unwrap();
        modal.keep_worktree = false;
        modal.keep_reason = Some("living child".into());
        modal.outside_git_count = 1;
        modal.carry_paths = vec![PathBuf::from(".env.local")];
    }
    assert!(
        rendered(&app)
            .contains("1 of 1 file selected to carry; the rest stay in the source worktree")
    );
    app.worktrees
        .dialog
        .as_mut()
        .unwrap()
        .merge_modal
        .as_mut()
        .unwrap()
        .carry_paths
        .clear();
    press(&mut app, K::Right);
    let mut job = app.worktrees.dialog.take().context("dialog")?.job;
    assert!(matches!(&job.operation, Operation::Merge { target, .. } if target == "topic"));
    // Keep the source so its OID and outside-Git bytes remain directly inspectable.
    if let Operation::Merge { keep, .. } = &mut job.operation {
        *keep = true;
    }
    let result = job.execute(&f.env)?;
    assert!(result.contains("child -> topic"), "{result}");
    assert_eq!(
        git(&f.a, &["rev-parse", "topic"])?,
        git(&child, &["rev-parse", "HEAD"])?
    );
    assert_ne!(
        git(&f.a, &["rev-parse", "physical"])?,
        git(&f.a, &["rev-parse", "topic"])?
    );
    assert_eq!(
        std::fs::read(child.join(".env.local"))?,
        b"private=source\n"
    );
    Ok(())
}

#[test]
fn p4b3_worktrees_batch_merge_executes_multiple_marked_skips_failure_and_recovers_second_victim()
-> Result<()> {
    let f = Fixture::new()?;
    let clean = f.a.with_file_name("clean");
    git(
        &f.a,
        &[
            "worktree",
            "add",
            "-qb",
            "clean",
            clean.to_str().context("path")?,
        ],
    )?;
    git(&clean, &["commit", "--allow-empty", "-qm", "advance"])?;
    std::fs::write(f.b.join("file"), "dirty sibling")?;
    let mut app = f.app(&f.b)?;
    let ids: Vec<_> = [&f.b, &clean]
        .into_iter()
        .map(|p| {
            app.worktrees
                .model
                .nodes
                .iter()
                .find(|n| n.key.path == *p)
                .unwrap()
                .stable_id()
        })
        .collect();
    app.worktrees.dual.marks.extend_range(ids);
    press(&mut app, K::Char('m'));
    let text = rendered(&app);
    assert!(text.contains("Batch merge: 2 marked worktrees"));
    assert!(
        text.contains("[ Merge 2 items ]") && text.contains("go to trash"),
        "{text}"
    );
    assert!(!text.contains("c: choose files"));
    app.worktrees
        .dialog
        .as_mut()
        .unwrap()
        .merge_modal
        .as_mut()
        .unwrap()
        .toggle_keep();
    let retained = rendered(&app);
    assert!(
        retained.contains("stay in the source worktree") && !retained.contains("go to trash"),
        "{retained}"
    );
    assert!(!retained.contains("c: choose files"));
    app.worktrees
        .dialog
        .as_mut()
        .unwrap()
        .merge_modal
        .as_mut()
        .unwrap()
        .toggle_keep();
    let job = app.worktrees.dialog.take().context("batch dialog")?.job;
    assert!(matches!(&job.operation, Operation::MergeBatch(i) if i.len() == 2));
    assert_eq!(job.batch_targets.len(), 2);
    assert_eq!(job.batch_targets[1].canonical_path, clean);
    assert_eq!(job.victims().len(), 2);
    assert!(job.check_cwd(&f.b).is_err());
    assert!(job.check_cwd(&clean).is_err());
    app.root = clean.clone();
    assert!(app.files.retarget_dual(f.a.clone(), clean.clone()));
    assert!(app.embedded_files.retarget_left(clean.clone()));
    app.guard_worktree(&job)?;
    app.recover_worktree(&job)?;
    assert_eq!(app.root, clean);
    let result = job.execute(&f.env)?;
    assert!(
        result.starts_with("Batch merge (") && result.contains("1 merged, 1 failed"),
        "{result}"
    );
    assert!(f.b.exists());
    assert_eq!(std::fs::read(f.b.join("file"))?, b"dirty sibling");
    assert!(!clean.exists());
    app.recover_worktree(&job)?;
    assert_eq!(app.root, f.a);
    assert_eq!(app.files.root(1), f.a);
    assert_eq!(app.embedded_files.root(0), f.a);
    Ok(())
}
