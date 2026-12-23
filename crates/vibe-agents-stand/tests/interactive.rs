#![deny(unsafe_code)]
use std::{fs, path::Path};
use vibe_agents::Tier1Agent;
use vibe_agents_stand::{
    DEFAULT_DIR,
    coexistence::{Holders, classify},
    harness::snapshot,
    load,
    verify::{Limits, replay, verify},
};

#[test]
fn external_requires_both_evidence_channels() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path();
    let path = Path::new(".codex/wal");
    fs::create_dir(home.join(".codex")).unwrap();
    fs::create_dir_all(home.join(".config/opencode")).unwrap();
    let write = |v: &str| fs::write(home.join(path), v).unwrap();
    write("a");
    let control = snapshot(home).unwrap();
    write("b");
    let before = snapshot(home).unwrap();
    write("c");
    let after = snapshot(home).unwrap();
    let mut open = Holders::new();
    assert!(
        classify(&open, &control, &before, &after)
            .unexpected
            .contains(path)
    );
    open.entry(path.into())
        .or_default()
        .insert((123, "client".into()));
    assert!(
        classify(&open, &before, &before, &after)
            .unexpected
            .contains(path)
    );
    let diff = classify(&open, &control, &before, &after);
    assert!(diff.external.contains(path));
    assert!(diff.unexpected.is_empty());
    fs::remove_file(home.join(path)).unwrap();
    fs::write(home.join(".config/opencode/extra"), "x").unwrap();
    let diff = classify(&open, &control, &before, &snapshot(home).unwrap());
    for name in [path, Path::new(".config/opencode/extra")] {
        assert!(diff.unexpected.contains(name));
    }
}
#[test]
fn virtual_time_replays_actual_status_engine() {
    let limits = Limits {
        stall_threshold_ms: 50,
        run_deadline_ms: 100,
    };
    assert_eq!(limits.tick(99, 49), None);
    for (elapsed, silent, want) in [(50, 50, "WU"), (100, 0, "WF")] {
        assert_eq!(
            replay(
                Tier1Agent::Qwen,
                &["start", limits.tick(elapsed, silent).unwrap()]
            ),
            want
        );
    }
}
#[test]
fn cli_report_decides_stop() {
    let all = load(DEFAULT_DIR).unwrap();
    for (name, reason) in [
        ("refusal", "refusal"),
        ("max-tokens", "output-limit"),
        ("bad-tool-args", "error"),
    ] {
        let s = &all[name];
        assert!(verify(s, &["start", "stop"], "WI", true).0);
        let (ok, outcome) = verify(s, &["start", "failure"], "WF", true);
        assert!(ok && outcome.starts_with(reason));
        assert!(!verify(s, &["start"], "W", true).0);
        assert!(!verify(s, &["start", "stop"], "WF", true).0);
    }
    let exit = &all["exit"];
    assert!(verify(exit, &["start", "stop", "exit"], "WIE", false).0);
    assert!(!verify(exit, &["start", "exit"], "WE", false).0);
    assert!(verify(exit, &["start", "exit"], "WE", true).0);
    let interrupt = &all["interrupt"];
    assert!(!verify(interrupt, &["start", "cancel"], "WU", true).0);
    assert!(verify(interrupt, &["start", "cancel", "interrupt"], "WUF", true).0);
}
