//! The release workflow smokes the bootstrap of every build target with the
//! repository smoke scripts, after the native build and before the bundle is
//! retained for upload.

use std::fs;
use std::path::{Path, PathBuf};

const POSIX_SMOKE: &str = "      - name: Smoke the POSIX bootstrap
        if: ${{ runner.os != 'Windows' }}
        shell: bash
        run: sh distribution/release/smoke-bootstrap.sh \"$GITHUB_WORKSPACE/dist/vibe-bootstrap-${{ matrix.target }}\" \"$GITHUB_WORKSPACE/vibevm/vibepacks\"
";

const WINDOWS_SMOKE: &str = "      - name: Smoke the Windows bootstrap
        if: ${{ runner.os == 'Windows' }}
        shell: pwsh
        run: ./distribution/release/smoke-bootstrap.ps1 \"$env:GITHUB_WORKSPACE/dist/vibe-bootstrap-${{ matrix.target }}.exe\" \"$env:GITHUB_WORKSPACE/vibevm/vibepacks\"
";

fn repository_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

#[test]
fn every_build_target_smokes_its_bootstrap_before_retention() {
    let root = repository_root();
    let workflow =
        fs::read_to_string(root.join(".github/workflows/release-distributions.yml")).unwrap();
    let build = workflow
        .find("      - name: Build the POSIX bundle\n")
        .expect("POSIX build step");
    let posix = workflow.find(POSIX_SMOKE).expect("POSIX smoke step");
    let windows = workflow.find(WINDOWS_SMOKE).expect("Windows smoke step");
    let retain = workflow
        .find("      - name: Retain the native bundle as a workflow artifact\n")
        .expect("retention step");
    assert!(
        build < posix && posix < windows && windows < retain,
        "smoke steps must run after the build and before retention"
    );
    assert!(
        !workflow.contains("matrix.target == 'x86_64-apple-darwin'"),
        "a step is still limited to Intel macOS"
    );
    for script in ["smoke-bootstrap.sh", "smoke-bootstrap.ps1"] {
        let path = root.join("distribution/release").join(script);
        assert!(path.is_file(), "missing {}", path.display());
    }
}
