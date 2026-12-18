use std::{fs, path::Path, process::Command};

/// Package the real CLI, but keep debug symbols out of oversized releases.
/// Only the fixture copy may change; its final bytes feed every digest.
pub(super) fn stage_cli(destination: &Path) {
    let source = env!("CARGO_BIN_EXE_vibe");
    if fs::metadata(source).unwrap().len() > 400 * 1024 * 1024 {
        let output = Command::new("strip")
            .arg("-o")
            .arg(destination)
            .arg(source)
            .output()
            .expect("strip is required for oversized debug CLI fixtures");
        assert!(output.status.success(), "{output:?}");
    } else {
        fs::copy(source, destination).unwrap();
    }
}
