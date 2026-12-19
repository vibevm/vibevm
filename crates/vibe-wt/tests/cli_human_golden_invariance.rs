//! Linux PTYs and a fixed canonical repository path pin both streams at 01ef769bc.
#![deny(unsafe_code)]
#![cfg(all(target_os = "linux", feature = "tui"))]

#[test]
fn legacy_streams_and_exit_codes() {
    let result = std::process::Command::new("python3")
        .args([
            "-I",
            concat!(env!("CARGO_MANIFEST_DIR"), "/tests/human/gate.py"),
            env!("CARGO_BIN_EXE_vwt"),
        ])
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
}
