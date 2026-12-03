use std::{fs, path::Path, process::Command};
use vibe_safefs::Project;
use vibe_workflow::{
    error::{WorkflowErrorCode, WorkflowRefusalDetails},
    frontier::area::SourceSnapshot,
    state::session_id,
};

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER");

fn git(dir: &Path, args: &[&str]) {
    let mut cmd = Command::new("git");
    for (key, _) in std::env::vars_os() {
        if key.to_string_lossy().starts_with("GIT_") {
            cmd.env_remove(key);
        }
    }
    let out = cmd.current_dir(dir).args(args).output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-093#WF-IDEMPOTENT-FRONTIER")]
fn worktree_changes_respect_components() -> Result<(), Box<dyn std::error::Error>> {
    let repo = tempfile::tempdir()?;
    git(repo.path(), &["init", "-q"]);
    let dir = repo.path().join("consumer");
    fs::create_dir_all(dir.join("src/sub"))?;
    fs::create_dir(dir.join("src2"))?;
    let id = session_id("exercise")?;
    let store = format!("vibevm/workflows/{id}");
    let neighbor = format!("{store}-other/evidence");
    let local = format!(".vibe/workflow-local/{id}");
    fs::create_dir_all(dir.join(&store))?;
    fs::create_dir_all(dir.join(&local))?;
    fs::create_dir_all(dir.join(format!("{store}-other")))?;
    fs::write(dir.join(".gitignore"), "ignored\ntracked-ignored\n")?;
    for name in [
        "src/sub/ok",
        "src/move",
        "src2/dirty",
        "deleted",
        "single",
        "untouched",
        "tracked-ignored",
    ] {
        fs::write(dir.join(name), "original")?;
    }
    git(&dir, &["add", "."]);
    git(&dir, &["add", "-f", "tracked-ignored"]);
    let index = repo.path().join(".git/index");
    let index_before = fs::read(&index)?;
    fs::write(dir.join("src2/dirty"), "dirty at issue")?;
    fs::write(dir.join("preexisting"), [0, 0xff])?;
    let outside = tempfile::tempdir()?;
    let sentinel = outside.path().join("sentinel");
    fs::write(&sentinel, "outside")?;
    #[cfg(unix)]
    std::os::unix::fs::symlink(&sentinel, dir.join("link"))?;
    let project = Project::open(&dir)?;
    let capture = || SourceSnapshot::capture(&project, &id, Some(&store));
    let issue: SourceSnapshot = serde_json::from_slice(&serde_json::to_vec(&capture()?)?)?;
    let area = ["src".into(), "single".into()];
    fs::write(dir.join("src/sub/ok"), "allowed")?;
    fs::write(dir.join("single"), "also allowed")?;
    fs::write(dir.join("untouched"), "original")?;
    fs::write(dir.join("ignored"), "ignored untracked")?;
    fs::write(dir.join(&store).join("commit.json"), "workflow")?;
    fs::write(dir.join(&local).join("intent.json"), "intent")?;
    fs::write(dir.join(format!(".vibe/workflow-{id}.lock")), "lock")?;
    fs::write(repo.path().join("outside-consumer"), "unrelated")?;
    fs::write(&sentinel, "external edit")?;
    issue.check_write_area(&capture()?, &area)?;
    let additions = [
        ("src2/dirty".to_owned(), "dirty at ACK"),
        ("new".into(), "untracked"),
        ("single2".into(), "not the allowed file"),
        ("tracked-ignored".into(), "tracked wins over ignore"),
        (neighbor, "adjacent store"),
        (format!("{local}/notes"), "adjacent control"),
    ];
    for (path, contents) in &additions {
        fs::write(dir.join(path), contents)?;
    }
    fs::remove_file(dir.join("deleted"))?;
    fs::rename(dir.join("src/move"), dir.join("src2/moved"))?;
    fs::write(dir.join("preexisting"), [0xff, 0])?;
    let mut expected = vec![
        "deleted".to_string(),
        "preexisting".into(),
        "src2/moved".into(),
    ];
    #[cfg(unix)]
    {
        fs::remove_file(dir.join("link"))?;
        std::os::unix::fs::symlink(outside.path().join("missing"), dir.join("link"))?;
        expected.push("link".into());
    }
    expected.extend(additions.iter().map(|(p, _)| p.clone()));
    expected.sort();
    let ack = capture()?;
    let refusal = issue.check_write_area(&ack, &area).unwrap_err();
    assert_eq!(refusal.code, WorkflowErrorCode::WriteAreaViolation);
    assert!(
        matches!(refusal.details, WorkflowRefusalDetails::OutsideWriteArea { paths, .. } if paths == expected)
    );
    assert_eq!(capture()?, ack);
    assert_eq!(fs::read(index)?, index_before);
    for (path, contents) in &additions {
        assert_eq!(fs::read(dir.join(path))?, contents.as_bytes());
    }
    assert_eq!(fs::read(dir.join("src/sub/ok"))?, b"allowed");
    assert_eq!(fs::read(dir.join("single"))?, b"also allowed");
    assert_eq!(fs::read(dir.join("src2/moved"))?, b"original");
    assert_eq!(fs::read(dir.join("preexisting"))?, [0xff, 0]);
    assert!(!dir.join("src/move").try_exists()? && !dir.join("deleted").try_exists()?);
    assert_eq!(fs::read(&sentinel)?, b"external edit");
    #[cfg(unix)]
    assert_eq!(
        fs::read_link(dir.join("link"))?,
        outside.path().join("missing")
    );
    assert_eq!(
        issue
            .check_write_area(&ack, &["../".into()])
            .unwrap_err()
            .code,
        WorkflowErrorCode::UnsafePath
    );
    Ok(())
}
