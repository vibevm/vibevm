use std::process::{Command, Stdio};
use vibe_test_support::UserScratch;

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-073#OPERATION-CLIENT-EXIT")]
fn a_json_install_finishes_when_its_reader_closes_both_pipes() {
    let user = UserScratch::new();
    let project = tempfile::tempdir().unwrap();
    user.init_project(project.path());
    let state = project.path().join(".vibe/lifecycle.toml");
    assert!(!state.exists());

    let mut child = Command::new(env!("CARGO_BIN_EXE_vibe"))
        .env("VIBE_SETTINGS", &user.settings)
        .env(vibe_test_support::REGISTRY_CACHE_ENV, &user.cache)
        .env(vibe_test_support::SEARCH_CACHE_ENV, &user.search_cache)
        .env("VIBE_NO_DEFAULT_REGISTRY", "1")
        .env_remove("VIBEVM_HOME")
        .env_remove("VIBEVM_INSTALL_ROOT")
        .env_remove("VIBE_INVOKED_BY")
        .env_remove("VIBE_PROGRESS_FORMAT")
        .args(["--json", "--progress-format", "json", "install", "--path"])
        .arg(project.path())
        .arg("--assume-yes")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stdout.take());
    drop(child.stderr.take());
    assert_eq!(child.wait().unwrap().code(), Some(0));
    assert!(state.is_file());
}
