#![deny(unsafe_code)]
use super::{
    tests::{fixture, key},
    tests_w3b::harness,
};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyModifiers};
use std::time::{Duration, Instant};

#[test]
#[ignore = "release-only Commit keypress latency"]
fn w5_git_changelists_release_latency_gate() {
    let dir = fixture();
    for staging in [false, true] {
        if staging {
            vibe_wt::config::clear_git_settings(&dir.path().join(".git")).unwrap();
        }
        let (mut state, jobs) = harness(dir.path());
        assert_eq!(state.staging(), staging);
        let mut samples = Vec::new();
        for i in 0..500 {
            let code = if i % 2 == 0 {
                KeyCode::Down
            } else {
                KeyCode::Up
            };
            let before = state.cursor;
            let start = Instant::now();
            key(&mut state, code, KeyModifiers::NONE);
            samples.push(start.elapsed());
            assert_ne!(before, state.cursor);
            // Measure dispatch only, not background Git work.
            jobs.try_iter().for_each(drop);
        }
        samples.sort_unstable();
        let p95 = samples[475 - 1];
        eprintln!("Commit staging={staging} n=500 p95={p95:?}");
        assert!(p95 <= Duration::from_millis(8));
    }
}
