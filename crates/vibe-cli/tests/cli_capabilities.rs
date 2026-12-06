//! Capabilities describe this binary, independently of any project or settings home.
use std::{fs, path::PathBuf, process::Command};
use vibe_doc::surface::SurfaceEnv;
use vibe_wire::generated::{capabilities_report::CapabilitiesReport, format_id::FormatId};

const BINARY: &str = env!("CARGO_BIN_EXE_vibe");

fn capabilities() -> (CapabilitiesReport, serde_json::Value) {
    let tmp = tempfile::tempdir().unwrap();
    let home = tmp.path().join("home");
    fs::create_dir(&home).unwrap();
    let output = Command::new(BINARY)
        .args(["capabilities", "--json"])
        .current_dir(tmp.path())
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env_remove("VIBE_INVOKED_BY")
        .env_remove("VIBE_UNATTENDED")
        .env_remove("VIBEVM_HOME")
        .env_remove("VIBE_SETTINGS")
        .env_remove("VIBE_PROGRESS_FORMAT")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(fs::read_dir(home).unwrap().count(), 0);
    (
        serde_json::from_slice(&output.stdout).unwrap(),
        serde_json::from_slice(&output.stdout).unwrap(),
    )
}

#[test]
fn capabilities_json_reads_as_its_generated_type() {
    let (report, value) = capabilities();
    assert_eq!(report.protocol, "vibe-capabilities/1");
    assert!(report.ok);
    assert_eq!(report.version, env!("CARGO_PKG_VERSION"));
    assert_eq!(report.platform.os, std::env::consts::OS);
    assert_eq!(report.platform.arch, std::env::consts::ARCH);
    assert_eq!(report.formats.len(), FormatId::ALL.len());
    assert!(
        report
            .formats
            .iter()
            .any(|f| f.id == "cli-capabilities" && f.epoch == 1)
    );
    assert!(report.features.iter().any(|f| f == "mcp-tool-annotations"));
    assert_eq!(serde_json::to_value(report).unwrap(), value);
}

#[test]
fn capabilities_commands_equal_the_doc_surface_walk() {
    let actual: Vec<_> = capabilities()
        .0
        .commands
        .into_iter()
        .map(|c| {
            (
                c.path,
                c.flags
                    .into_iter()
                    .map(|f| (f.name, f.value))
                    .collect::<Vec<_>>(),
            )
        })
        .collect();
    let env = SurfaceEnv {
        binary: PathBuf::from(BINARY),
        repo_root: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."),
        timeout_secs: 60,
    };
    let expected: Vec<_> = vibe_doc::surface::commands::tree(&env)
        .unwrap()
        .into_iter()
        .map(|c| {
            (
                c.path,
                c.flags
                    .into_iter()
                    .map(|f| (f.name, f.value))
                    .collect::<Vec<_>>(),
            )
        })
        .collect();
    for i in 0..actual.len().max(expected.len()) {
        assert_eq!(
            actual.get(i),
            expected.get(i),
            "first differing path (capabilities vs doc surface), row {i}"
        );
    }
}
