//! End-to-end tests for the publish surfaces: `vibe registry publish` against
//! a GitVerse-shaped registry (stub envelope), the direct `--repo-url` git
//! push, and the M1.17 `vibe workspace publish` walk (PROP-007 §2.7–§2.9).

mod common;

use std::fs;

use common::{git_available, init_project, vibe, write_member_pkg, write_workspace_root};
use specmark::verifies;

// ---------------------------------------------------------------------------
// `vibe registry publish` against GitVerse — stub, not API call
// ---------------------------------------------------------------------------
//
// GitVerse's public REST API does not expose org-scoped repository creation
// today, so `vibe registry publish` cannot run end to end against a GitVerse
// `[[registry]]`. The CLI short-circuits at the host-detection step with a
// clear "not implemented" envelope. This test pins that contract: targeting
// A GitVerse registry goes through the same create-repo + push-tag flow as
// GitHub (the GitVerse API documents `POST /orgs/{org}/repos`). Without a
// token the publish therefore stops at token loading, naming the host,
// before any HTTP call; it no longer answers with a stub envelope.

#[test]
fn publish_against_gitverse_registry_needs_a_gitverse_token() {
    let project = tempfile::tempdir().unwrap();
    init_project(project.path());

    // Add the gitverse registry (defaults no longer land in the project).
    vibe()
        .arg("registry")
        .arg("add")
        .arg("vibespecs-gitverse")
        .arg("https://gitverse.ru/vibespecs")
        .arg("--naming")
        .arg("name")
        .arg("--path")
        .arg(project.path())
        .assert()
        .success();

    // Synthesize a minimal package directory the publisher can read.
    let pkg_dir = tempfile::tempdir().unwrap();
    fs::write(
        pkg_dir.path().join("vibe.toml"),
        r#"[package]
group = "org.vibevm"
name = "tiny"
kind = "flow"
version = "0.0.1"
"#,
    )
    .unwrap();

    let home = tempfile::tempdir().unwrap();
    let out = vibe()
        .env("HOME", home.path())
        .env("VIBE_SETTINGS", home.path().join(".vibe"))
        .env_remove("VIBEVM_PUBLISH_TOKEN")
        .env_remove("VIBEVM_PUBLISH_TOKEN_GITVERSE")
        .env_remove("VIBEVM_PUBLISH_TOKEN_GITHUB")
        .arg("--json")
        .arg("registry")
        .arg("publish")
        .arg(pkg_dir.path())
        .arg("--registry")
        .arg("vibespecs-gitverse")
        .arg("--path")
        .arg(project.path())
        .output()
        .unwrap();
    assert!(
        !out.status.success(),
        "a GitVerse publish without a token must fail; stdout: {}",
        String::from_utf8_lossy(&out.stdout)
    );
    let all = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        !all.contains("\"stub\""),
        "the GitVerse publish path is no longer a stub; got: {all}"
    );
    assert!(
        all.contains("token") && all.contains("gitverse"),
        "the refusal names the missing GitVerse token; got: {all}"
    );
}

// ---------------------------------------------------------------------------
// `vibe registry publish --repo-url` — direct git push, no API in play
// ---------------------------------------------------------------------------
//
// The no-API path takes a single git URL and pushes the package contents
// + tag to it using whatever credentials the local `git` is wired to use.
// We exercise this end to end against a temporary `--bare` repo on the
// local filesystem: a `file:///` URL is enough to drive the same code
// path that an SSH or HTTPS URL would on a real host, without any
// network or token machinery in scope. The token-loading code is
// asserted-not-invoked by setting an obviously-bogus value for
// `VIBEVM_PUBLISH_TOKEN`/`VIBEVM_PUBLISH_TOKEN_GITHUB`: if the direct
// path were silently falling back into the registry path, the publish
// would fail with an auth error against api.github.com.

#[test]
#[verifies(
    "spec://org.vibevm.core/vibevm/modules/vibe-workspace/PROP-007#published-repos",
    r = 1
)]
fn publish_direct_repo_url_pushes_to_local_bare_repo() {
    if !git_available() {
        eprintln!("skipping: git not on PATH");
        return;
    }

    let project = tempfile::tempdir().unwrap();
    init_project(project.path());

    // Synthesize a minimal package directory.
    let pkg_dir = tempfile::tempdir().unwrap();
    fs::write(
        pkg_dir.path().join("vibe.toml"),
        r#"[package]
group = "org.vibevm"
name = "tiny"
kind = "flow"
version = "0.0.1"
"#,
    )
    .unwrap();
    fs::create_dir_all(pkg_dir.path().join(vibe_core::layout::current_specs_root())).unwrap();
    fs::write(
        pkg_dir.path().join(common::spec_rel("PROTOCOL.md")),
        "hello\n",
    )
    .unwrap();

    // Build a bare origin we can push to. `file:///<abs>` is a real
    // git URL — the same pipeline that would handle SSH/HTTPS handles
    // file:// equivalently, so this exercises the direct-push code
    // without leaking credentials, network, or hostnames into the
    // test environment.
    let bare_dir = tempfile::tempdir().unwrap();
    let bare = bare_dir.path().join("origin.git");
    let init_status = std::process::Command::new("git")
        .args(["init", "--bare", bare.to_str().unwrap()])
        .env("LC_ALL", "C")
        .status()
        .unwrap();
    assert!(init_status.success(), "git init --bare must succeed");

    let abs_bare = bare.to_string_lossy().replace('\\', "/");
    let repo_url = format!("file:///{}", abs_bare.trim_start_matches('/'));

    let out = vibe()
        // Set bogus tokens to assert the direct path does NOT call
        // load_token_for_host. If it did, the github path would barf
        // on a 401 or 403 against api.github.com.
        .env("VIBEVM_PUBLISH_TOKEN", "should-not-be-read-on-direct-path")
        .env(
            "VIBEVM_PUBLISH_TOKEN_GITHUB",
            "should-not-be-read-on-direct-path",
        )
        .arg("--json")
        .arg("registry")
        .arg("publish")
        .arg(pkg_dir.path())
        .arg("--repo-url")
        .arg(&repo_url)
        .arg("--path")
        .arg(project.path())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "direct publish should succeed; stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let payload: serde_json::Value = serde_json::from_slice(&out.stdout).expect("valid JSON");
    assert_eq!(payload["ok"], true);
    assert_eq!(payload["command"], "registry:publish");
    assert_eq!(payload["mode"], "direct-git");
    assert_eq!(payload["repo_url"], repo_url);
    assert_eq!(payload["tag"], "v0.0.1");
    assert_eq!(payload["dry_run"], false);

    // The bare repo must now carry the tag and the main branch.
    let tags = std::process::Command::new("git")
        .args(["-C", bare.to_str().unwrap(), "tag", "--list"])
        .env("LC_ALL", "C")
        .output()
        .unwrap();
    let tag_list = String::from_utf8_lossy(&tags.stdout);
    assert!(
        tag_list.contains("v0.0.1"),
        "expected v0.0.1 in tags after direct push, got: {tag_list}"
    );

    let branches = std::process::Command::new("git")
        .args(["-C", bare.to_str().unwrap(), "branch", "--list"])
        .env("LC_ALL", "C")
        .output()
        .unwrap();
    assert!(
        String::from_utf8_lossy(&branches.stdout).contains("main"),
        "expected main branch in bare origin after direct push"
    );
}

#[test]
fn publish_direct_repo_url_dry_run_skips_actual_push() {
    let project = tempfile::tempdir().unwrap();
    init_project(project.path());

    let pkg_dir = tempfile::tempdir().unwrap();
    fs::write(
        pkg_dir.path().join("vibe.toml"),
        r#"[package]
group = "org.vibevm"
name = "tiny"
kind = "flow"
version = "0.0.1"
"#,
    )
    .unwrap();

    let bare = project.path().join("origin.git");
    common::org_host::git(project.path(), &["init", "--bare", "origin.git"]);
    let url = format!(
        "file:///{}",
        bare.to_string_lossy()
            .replace('\\', "/")
            .trim_start_matches('/')
    );
    let out = vibe()
        .arg("--json")
        .arg("registry")
        .arg("publish")
        .arg(pkg_dir.path())
        .arg("--repo-url")
        .arg(&url)
        .arg("--dry-run")
        .arg("--path")
        .arg(project.path())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "dry-run direct publish should succeed; stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let payload: serde_json::Value = serde_json::from_slice(&out.stdout).expect("valid JSON");
    assert_eq!(payload["ok"], true);
    assert_eq!(payload["mode"], "direct-git");
    assert_eq!(payload["dry_run"], true);
    assert_eq!(payload["repo_url"], url);
    assert!(common::org_host::git(&bare, &["for-each-ref"]).is_empty());
}

#[test]
fn publish_direct_repo_url_redacts_credentials_from_text_and_json() {
    let project = tempfile::tempdir().unwrap();
    init_project(project.path());

    let pkg_dir = tempfile::tempdir().unwrap();
    fs::write(
        pkg_dir.path().join("vibe.toml"),
        r#"[package]
group = "org.vibevm"
name = "tiny"
kind = "flow"
version = "0.0.1"
"#,
    )
    .unwrap();

    let secret = "publish-secret-must-not-escape";
    let bare = project.path().join("origin.git");
    common::org_host::git(project.path(), &["init", "--bare", "origin.git"]);
    let credentialed_url = format!("https://publisher:{secret}@invalid.example/never/created.git");
    for json in [false, true] {
        let mut command = vibe();
        // Rewrite only this URL to a scratch bare repo; forbid network transports.
        command
            .env("GIT_ALLOW_PROTOCOL", "file")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", project.path().join("no-gitconfig"))
            .env("GIT_CONFIG_COUNT", "1")
            .env(
                "GIT_CONFIG_KEY_0",
                format!("url.{}.insteadOf", bare.display()),
            )
            .env("GIT_CONFIG_VALUE_0", &credentialed_url);
        if json {
            command.arg("--json");
        }
        let out = command
            .arg("registry")
            .arg("publish")
            .arg(pkg_dir.path())
            .arg("--repo-url")
            .arg(&credentialed_url)
            .arg("--dry-run")
            .arg("--path")
            .arg(project.path())
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "credentialed dry-run should succeed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            !stdout.contains(secret),
            "secret leaked to stdout: {stdout}"
        );
        assert!(
            !stderr.contains(secret),
            "secret leaked to stderr: {stderr}"
        );
        assert!(
            stdout.contains("https://***@invalid.example/never/created.git"),
            "redacted URL missing from output: {stdout}"
        );
        assert!(common::org_host::git(&bare, &["for-each-ref"]).is_empty());
        if json {
            let payload: serde_json::Value =
                serde_json::from_slice(&out.stdout).expect("valid JSON");
            assert_eq!(
                payload["repo_url"],
                "https://***@invalid.example/never/created.git"
            );
        }
    }
}

#[test]
fn publish_repo_url_and_registry_are_mutually_exclusive() {
    let project = tempfile::tempdir().unwrap();
    init_project(project.path());

    let pkg_dir = tempfile::tempdir().unwrap();
    fs::write(
        pkg_dir.path().join("vibe.toml"),
        r#"[package]
group = "org.vibevm"
name = "tiny"
kind = "flow"
version = "0.0.1"
"#,
    )
    .unwrap();

    // clap surfaces `conflicts_with` violations as a usage error
    // (exit code 2). Pin that — passing both `--registry` and
    // `--repo-url` should never proceed past arg parsing.
    vibe()
        .arg("registry")
        .arg("publish")
        .arg(pkg_dir.path())
        .arg("--registry")
        .arg("vibespecs")
        .arg("--repo-url")
        .arg("ssh://git@example.org/foo.git")
        .arg("--path")
        .arg(project.path())
        .assert()
        .failure();
}

// ===================================================================
// M1.17 — vibe workspace publish (PROP-007 §2.7–§2.9)
// ===================================================================
//
// These exercise the full CLI walk of `vibe workspace publish` through
// its `--dry-run` path. Dry-run is the hermetic path: it does all the
// discovery / selection / topological ordering / staging and reports
// the plan, but creates no repository and pushes nothing — so no
// network and no publish token are involved. The real network walk
// (repo creation + push + tag against GitHub) is covered by the manual
// recipe `manual-tests/M1.17-workspace-publish-smoke.md`. The
// selection / ordering / staging logic itself is unit-tested in
// `vibe-workspace` and `vibe-cli`'s `commands::workspace` bin tests.

#[test]
fn workspace_publish_dry_run_reports_plan() {
    let project = tempfile::tempdir().unwrap();
    write_workspace_root(
        project.path(),
        &[
            common::pack_rel("a").as_str(),
            common::pack_rel("b").as_str(),
        ],
    );
    write_member_pkg(project.path(), &common::pack_rel("a"), "a", "flow", "");
    write_member_pkg(project.path(), &common::pack_rel("b"), "b", "feat", "");

    let out = vibe()
        .args(["workspace", "publish", "--dry-run", "--path"])
        .arg(project.path())
        .output()
        .expect("spawn vibe workspace publish");
    assert!(
        out.status.success(),
        "dry-run publish should succeed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8_lossy(&out.stdout);
    // Both members appear in the would-publish output.
    assert!(
        stdout.contains("org.vibevm/a"),
        "stdout missing org.vibevm/a:\n{stdout}"
    );
    assert!(
        stdout.contains("org.vibevm/b"),
        "stdout missing org.vibevm/b:\n{stdout}"
    );
    assert!(
        stdout.contains("dry-run"),
        "dry-run summary missing:\n{stdout}"
    );
}

#[test]
#[verifies(
    "spec://org.vibevm.core/vibevm/modules/vibe-workspace/PROP-007#selective-publish",
    r = 1
)]
fn workspace_publish_dry_run_json_envelope() {
    let project = tempfile::tempdir().unwrap();
    write_workspace_root(
        project.path(),
        &[
            common::pack_rel("a").as_str(),
            common::pack_rel("b").as_str(),
        ],
    );
    write_member_pkg(project.path(), &common::pack_rel("a"), "a", "flow", "");
    // b is publish = false — must land in `skipped`, not `published`.
    write_member_pkg(project.path(), &common::pack_rel("b"), "b", "feat", "false");

    let out = vibe()
        .args(["workspace", "publish", "--dry-run", "--json", "--path"])
        .arg(project.path())
        .output()
        .expect("spawn vibe workspace publish --json");
    assert!(out.status.success());
    let payload: serde_json::Value =
        serde_json::from_slice(&out.stdout).expect("valid JSON envelope");
    assert_eq!(payload["ok"], true);
    assert_eq!(payload["command"], "workspace:publish");
    assert_eq!(payload["dry_run"], true);
    let published = payload["published"].as_array().expect("published array");
    assert_eq!(published.len(), 1, "only org.vibevm/a publishes");
    assert_eq!(published[0]["pkgref"], "org.vibevm/a");
    assert_eq!(published[0]["rel_path"], common::pack_rel("a"));
    assert_eq!(published[0]["tag"], "v0.1.0");
    let skipped = payload["skipped"].as_array().expect("skipped array");
    assert_eq!(skipped.len(), 1, "org.vibevm/b is skipped");
    assert_eq!(skipped[0]["rel_path"], common::pack_rel("b"));
    assert!(
        skipped[0]["reason"]
            .as_str()
            .unwrap()
            .contains("publish = false")
    );
    // No failure — remaining is empty.
    assert!(payload["remaining"].as_array().unwrap().is_empty());
}

#[test]
#[verifies(
    "spec://org.vibevm.core/vibevm/modules/vibe-workspace/PROP-007#selective-publish",
    r = 1
)]
fn workspace_publish_dry_run_topological_order() {
    // b depends on a via a path-dep — a must publish first.
    let project = tempfile::tempdir().unwrap();
    write_workspace_root(
        project.path(),
        &[
            common::pack_rel("a").as_str(),
            common::pack_rel("b").as_str(),
        ],
    );
    write_member_pkg(project.path(), &common::pack_rel("a"), "a", "flow", "");
    // b's manifest carries a path-dep on ../a.
    fs::create_dir_all(project.path().join(common::pack_rel("b"))).unwrap();
    fs::write(
        project.path().join(common::pack_rel("b/vibe.toml")),
        "[package]\ngroup = \"org.vibevm\"\nname = \"b\"\nkind = \"feat\"\nversion = \"0.1.0\"\n\n\
         [requires.packages]\n\"org.vibevm/a\" = { path = \"../a\", version = \"^0.1\" }\n",
    )
    .unwrap();

    let out = vibe()
        .args(["workspace", "publish", "--dry-run", "--json", "--path"])
        .arg(project.path())
        .output()
        .expect("spawn vibe workspace publish");
    assert!(out.status.success());
    let payload: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let published = payload["published"].as_array().unwrap();
    assert_eq!(published.len(), 2);
    // Dependency-first: a before b.
    assert_eq!(published[0]["pkgref"], "org.vibevm/a");
    assert_eq!(published[1]["pkgref"], "org.vibevm/b");
}

#[test]
#[verifies(
    "spec://org.vibevm.core/vibevm/modules/vibe-workspace/PROP-007#selective-publish",
    r = 1
)]
fn workspace_publish_member_filter_narrows() {
    let project = tempfile::tempdir().unwrap();
    write_workspace_root(
        project.path(),
        &[
            common::pack_rel("a").as_str(),
            common::pack_rel("b").as_str(),
        ],
    );
    write_member_pkg(project.path(), &common::pack_rel("a"), "a", "flow", "");
    write_member_pkg(project.path(), &common::pack_rel("b"), "b", "feat", "");

    let out = vibe()
        .args([
            "workspace",
            "publish",
            "--dry-run",
            "--json",
            "--member",
            &common::pack_rel("b"),
            "--path",
        ])
        .arg(project.path())
        .output()
        .expect("spawn vibe workspace publish --member");
    assert!(out.status.success());
    let payload: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let published = payload["published"].as_array().unwrap();
    assert_eq!(published.len(), 1, "only the named member publishes");
    assert_eq!(published[0]["pkgref"], "org.vibevm/b");
}

#[test]
fn workspace_publish_member_filter_rejects_unknown_node() {
    let project = tempfile::tempdir().unwrap();
    write_workspace_root(project.path(), &[common::pack_rel("a").as_str()]);
    write_member_pkg(project.path(), &common::pack_rel("a"), "a", "flow", "");

    let out = vibe()
        .args([
            "workspace",
            "publish",
            "--dry-run",
            "--member",
            &common::pack_rel("ghost"),
            "--path",
        ])
        .arg(project.path())
        .output()
        .expect("spawn vibe workspace publish --member ghost");
    assert!(
        !out.status.success(),
        "an unknown --member must fail loudly"
    );
}

#[test]
fn workspace_publish_detects_dependency_cycle() {
    // a depends on b, b depends on a — a hard error, no publish.
    let project = tempfile::tempdir().unwrap();
    write_workspace_root(
        project.path(),
        &[
            common::pack_rel("a").as_str(),
            common::pack_rel("b").as_str(),
        ],
    );
    fs::create_dir_all(project.path().join(common::pack_rel("a"))).unwrap();
    fs::write(
        project.path().join(common::pack_rel("a/vibe.toml")),
        "[package]\ngroup = \"org.vibevm\"\nname = \"a\"\nkind = \"flow\"\nversion = \"0.1.0\"\n\n\
         [requires.packages]\n\"org.vibevm/b\" = { path = \"../b\", version = \"^0.1\" }\n",
    )
    .unwrap();
    fs::create_dir_all(project.path().join(common::pack_rel("b"))).unwrap();
    fs::write(
        project.path().join(common::pack_rel("b/vibe.toml")),
        "[package]\ngroup = \"org.vibevm\"\nname = \"b\"\nkind = \"feat\"\nversion = \"0.1.0\"\n\n\
         [requires.packages]\n\"org.vibevm/a\" = { path = \"../a\", version = \"^0.1\" }\n",
    )
    .unwrap();

    let out = vibe()
        .args(["workspace", "publish", "--dry-run", "--path"])
        .arg(project.path())
        .output()
        .expect("spawn vibe workspace publish");
    assert!(
        !out.status.success(),
        "a dependency cycle must be a hard error"
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.to_lowercase().contains("cycle"),
        "error should mention the cycle:\n{stderr}"
    );
}

#[test]
fn workspace_publish_errors_without_registry() {
    // A workspace root with no `[[registry]]` cannot publish anywhere.
    let project = tempfile::tempdir().unwrap();
    fs::write(
        project.path().join("vibe.toml"),
        format!(
            "[project]\nname = \"mono\"\nversion = \"0.0.1\"\n\n\
             [workspace]\nmembers = [\"{}\"]\n",
            common::pack_rel("a")
        ),
    )
    .unwrap();
    write_member_pkg(project.path(), &common::pack_rel("a"), "a", "flow", "");

    let out = vibe()
        .args(["workspace", "publish", "--dry-run", "--path"])
        .arg(project.path())
        .output()
        .expect("spawn vibe workspace publish");
    assert!(!out.status.success(), "no `[[registry]]` must be an error");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("registry"),
        "error should mention the missing registry:\n{stderr}"
    );
}

#[test]
#[verifies(
    "spec://org.vibevm.core/vibevm/modules/vibe-workspace/PROP-007#selective-publish",
    r = 1
)]
fn workspace_publish_all_internal_is_a_clean_noop() {
    // Every member publish = false — entirely-local workspace, a
    // first-class PROP-007 §2.7 extreme. Succeeds, publishes nothing.
    let project = tempfile::tempdir().unwrap();
    write_workspace_root(
        project.path(),
        &[
            common::pack_rel("a").as_str(),
            common::pack_rel("b").as_str(),
        ],
    );
    write_member_pkg(project.path(), &common::pack_rel("a"), "a", "flow", "false");
    write_member_pkg(project.path(), &common::pack_rel("b"), "b", "feat", "false");

    let out = vibe()
        .args(["workspace", "publish", "--dry-run", "--json", "--path"])
        .arg(project.path())
        .output()
        .expect("spawn vibe workspace publish");
    assert!(
        out.status.success(),
        "all-internal workspace must succeed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let payload: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(payload["ok"], true);
    assert!(payload["published"].as_array().unwrap().is_empty());
    assert_eq!(payload["skipped"].as_array().unwrap().len(), 2);
}

#[test]
fn workspace_publish_root_package_is_included() {
    // cargo-style: the root carries [package] + [workspace]. PROP-007
    // §2.9 — the root is itself a publishable node.
    let project = tempfile::tempdir().unwrap();
    fs::write(
        project.path().join("vibe.toml"),
        format!(
            "[package]\ngroup = \"org.vibevm\"\nname = \"umbrella\"\nkind = \"stack\"\nversion = \"0.1.0\"\n\n\
             [workspace]\nmembers = [\"{}\"]\n\n\
             [[registry]]\nname = \"vibespecs\"\nurl = \"https://github.com/vibespecs\"\n",
            common::pack_rel("a")
        ),
    )
    .unwrap();
    write_member_pkg(project.path(), &common::pack_rel("a"), "a", "flow", "");

    let out = vibe()
        .args(["workspace", "publish", "--dry-run", "--json", "--path"])
        .arg(project.path())
        .output()
        .expect("spawn vibe workspace publish");
    assert!(out.status.success());
    let payload: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let published = payload["published"].as_array().unwrap();
    assert_eq!(published.len(), 2, "root + member both publish");
    let pkgrefs: Vec<&str> = published
        .iter()
        .map(|p| p["pkgref"].as_str().unwrap())
        .collect();
    assert!(pkgrefs.contains(&"org.vibevm/umbrella"));
    assert!(pkgrefs.contains(&"org.vibevm/a"));
    // The root node stages with rel_path ".".
    let root_entry = published
        .iter()
        .find(|p| p["pkgref"] == "org.vibevm/umbrella")
        .unwrap();
    assert_eq!(root_entry["rel_path"], ".");
}

#[test]
fn workspace_publish_standalone_package_publishes_just_itself() {
    // A standalone node — `[package]`, no `[workspace]`. `discover`
    // degenerates to "just this node"; publishing it is the root only.
    let project = tempfile::tempdir().unwrap();
    fs::write(
        project.path().join("vibe.toml"),
        "[package]\ngroup = \"org.vibevm\"\nname = \"solo\"\nkind = \"flow\"\nversion = \"0.2.0\"\n\n\
         [[registry]]\nname = \"vibespecs\"\nurl = \"https://github.com/vibespecs\"\n",
    )
    .unwrap();

    let out = vibe()
        .args(["workspace", "publish", "--dry-run", "--json", "--path"])
        .arg(project.path())
        .output()
        .expect("spawn vibe workspace publish");
    assert!(out.status.success());
    let payload: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let published = payload["published"].as_array().unwrap();
    assert_eq!(published.len(), 1);
    assert_eq!(published[0]["pkgref"], "org.vibevm/solo");
    assert_eq!(published[0]["tag"], "v0.2.0");
    assert_eq!(published[0]["rel_path"], ".");
}
