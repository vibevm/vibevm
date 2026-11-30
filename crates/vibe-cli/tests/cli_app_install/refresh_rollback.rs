//! Rollback of a same-version refresh that fails in a hook.
use super::*;

#[test]
fn hooks_run_in_order_and_a_failing_post_hook_keeps_the_previous_record() {
    let fixture = Fixture::new("hooked-app");
    let user = UserScratch::new();
    let log = fixture.root.path().join("hooks.log");
    let log_text = log.display().to_string();
    write_zip(&fixture.package.join("tool.zip"), TOOL);
    let first_sha = digest(&fixture.package.join("tool.zip"));
    let hooks = |post: &str| {
        format!(
            "pre_install = \"echo PRE >> '{log_text}'; test -n \\\"$VIBE_APP_ROOT\\\"\"\npost_install = \"{post}\"\n"
        )
    };
    let good_post = format!("test -x \\\"$VIBE_APP_ROOT/bin/tool\\\" && echo POST >> '{log_text}'");
    fixture.manifest(
        "hooked-app",
        &archive_option("zip", "zip", "tool.zip", &first_sha, &hooks(&good_post)),
    );
    ok(&fixture.install(&user, "org.example/hooked-app", &[]));
    assert_eq!(fs::read_to_string(&log).unwrap(), "PRE\nPOST\n");
    let before = index(&user);

    write_zip(&fixture.package.join("tool.zip"), "#!/bin/sh\necho NEW\n");
    let second_sha = digest(&fixture.package.join("tool.zip"));
    let bad_post = format!("echo POST_FAILED >> '{log_text}'; exit 3");
    fixture.manifest(
        "hooked-app",
        &archive_option("zip", "zip", "tool.zip", &second_sha, &hooks(&bad_post)),
    );
    let error = failed(&fixture.install(&user, "org.example/hooked-app", &["--refresh"]));
    assert!(error.contains("post_install failed"), "{error}");
    assert_eq!(index(&user), before, "the previous record stays");
    let ran = ok(&fixture.vibe(&user, &["app", "run", "org.example/hooked-app", "main"]));
    assert!(
        ran.contains("TOOL_RAN"),
        "the previous payload is restored: {ran}"
    );
    assert_eq!(
        fs::read_to_string(&log).unwrap(),
        "PRE\nPOST\nPRE\nPOST_FAILED\n"
    );
}
