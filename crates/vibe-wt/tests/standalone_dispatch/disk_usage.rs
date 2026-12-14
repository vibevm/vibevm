#[cfg(unix)]
use super::*;

#[cfg(unix)]
fn sharing_fixture(reflink: bool) {
    let r = Repo::new();
    let second = r.dir.path().join("linked");
    git(
        &r.root,
        &["worktree", "add", "-qb", "topic", second.to_str().unwrap()],
    );
    let source = r.root.join("payload");
    let copy = second.join("payload");
    fs::write(&source, vec![0x5a; 4 * 1024 * 1024]).unwrap();
    if reflink {
        if !Command::new("cp")
            .arg("--reflink=always")
            .arg(&source)
            .arg(&copy)
            .status()
            .unwrap()
            .success()
        {
            eprintln!("fixture filesystem does not support cloning");
            return;
        }
    } else {
        fs::hard_link(&source, &copy).unwrap();
    }
    let report = r.json(&["df"]);
    assert_eq!(report["entries"][0]["branch"], "main");
    assert_eq!(report["total_apparent_bytes"], 8 * 1024 * 1024);
    assert!(report["entries"][1]["cow_saved_bytes"].as_u64().unwrap() >= 4 * 1024 * 1024);
    let table = String::from_utf8(ok(r.out(&["df"])).stdout).unwrap();
    assert!(
        table.contains("APPARENT")
            && table.contains("SLEEPABLE")
            && table.contains("SAVED")
            && table
                .lines()
                .any(|l| l.starts_with("TOTAL") && l.contains("8.0 MiB") && l.contains("4.0 MiB"))
    );
}
#[cfg(unix)]
#[test]
fn df_charges_cross_worktree_hardlinks_only_once() {
    sharing_fixture(false);
}
#[cfg(target_os = "linux")]
#[test]
fn df_charges_cloned_extents_only_once_when_supported() {
    sharing_fixture(true);
}
