specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-057#PIPE-EXAMPLE-RUNNER");

use std::fs;
use vibe_test_support::UserScratch;

#[test]
fn inherited_vibevm_home_and_vibe_log_do_not_reach_a_documented_example() {
    let work = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let pkg = work.path().join("pkg");
    let bare = pkg.join("examples/bare");
    fs::create_dir_all(bare.join("tree/work")).unwrap();
    fs::write(bare.join("example.toml"), "schema = 1\n").unwrap();
    fs::write(bare.join("tree/work/.keep"), "").unwrap();

    let pages = pkg.join("vibevm/vibespecs/start");
    fs::create_dir_all(&pages).unwrap();
    let page = pages.join("p.xml");
    fs::write(
        &page,
        r#"<spec xmlns="https://vibevm.org/spec/1">
  <title id="root">P</title>
  <example id="vars" fixture="bare"><run>vibe vars</run><expect></expect></example>
</spec>
"#,
    )
    .unwrap();

    let user = UserScratch::new();
    let output = user
        .vibe()
        .current_dir(work.path())
        .env("VIBEVM_HOME", outside.path().join("leaked-home"))
        .env("VIBE_LOG", "debug")
        .args(["doc", "check", "--examples", "--accept", "--path"])
        .arg(&pkg)
        .arg("--sandbox")
        .arg(outside.path().join("sand"))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let captured = fs::read_to_string(page).unwrap();
    assert!(captured.contains("VIBEVM_HOME=(none)"));
    assert!(captured.contains("VIBE_LOG=warn"));
    assert!(!captured.contains("leaked-home"));
    assert!(!captured.contains("VIBE_LOG=debug"));
}
