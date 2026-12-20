#![deny(unsafe_code)]
use std::{fs, process::Command, time::Instant};
use vibe_wt::{RepoContext, git_client::*};

fn measure(label: &str, mut run: impl FnMut()) {
    run();
    let mut samples = Vec::new();
    for _ in 0..20 {
        let start = Instant::now();
        run();
        samples.push(start.elapsed());
    }
    samples.sort_unstable();
    eprintln!(
        "{label}: 10000 lines, 100 changes, n=20 p95={:?}",
        samples[18]
    );
}

#[test]
#[ignore = "release-only background Git latency"]
fn w5_git_changelists_release_latency_gate() {
    let temp = tempfile::tempdir().unwrap();
    let p = temp.path();
    let git = |args: &[&str]| {
        assert!(
            Command::new("git")
                .current_dir(p)
                .args(args)
                .status()
                .unwrap()
                .success()
        )
    };
    git(&["init", "-q", "-b", "main"]);
    let text = |edit: bool| {
        (1..=10000)
            .map(|i| {
                format!(
                    "line {i}{}\n",
                    if edit && i % 100 == 0 { " edited" } else { "" }
                )
            })
            .collect::<String>()
    };
    fs::write(p.join("a.rs"), text(false)).unwrap();
    git(&["add", "a.rs"]);
    git(&[
        "-c",
        "user.name=Test",
        "-c",
        "user.email=test@example.org",
        "commit",
        "-qm",
        "base",
    ]);
    fs::write(p.join("a.rs"), text(true)).unwrap();
    let repo = RepoContext::discover(p).unwrap();
    let (old, new, hunks) = inspect_raw_hunks(&repo, p, Some("HEAD"), None, "a.rs").unwrap();
    assert_eq!(hunks.len(), 100);
    let picks = (0..100)
        .map(|hunk_index| HunkSelection {
            hunk_index,
            lines: None,
        })
        .collect::<Vec<_>>();
    measure("patch_synth", || {
        assert_eq!(
            synthesize_partial_bytes(&old, &new, &hunks, &picks).unwrap(),
            new
        )
    });
    measure("file_changes", || {
        assert_eq!(file_changes(p, "wt0", "a.rs").unwrap().hunks.len(), 100)
    });
    let store = ChangelistStore::new(&repo.git_common_dir);
    measure("reconcile", || {
        assert_eq!(
            reanchor_place(p, &store, "wt0")
                .unwrap()
                .place
                .anchors
                .len(),
            100
        )
    });
}
