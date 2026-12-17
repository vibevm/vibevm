use vibe_wt::WtError;
use vibe_wt::git_client::{
    RemoteErrorKind, RemoteFailureInfo, classify_remote_error, redact_remote_diagnostics,
};

#[test]
fn step0_api_surface_witness() {
    let _cls: fn(&str, &str, &WtError) -> RemoteFailureInfo = classify_remote_error;
    let _red: fn(&str) -> String = redact_remote_diagnostics;
    let _kinds = (
        RemoteErrorKind::Offline,
        RemoteErrorKind::UnreachableOrTimeout,
        RemoteErrorKind::AuthNonInteractive,
        RemoteErrorKind::RepoNotFound,
        RemoteErrorKind::PushRejectedNonFf,
        RemoteErrorKind::StaleLease,
        RemoteErrorKind::Cancelled,
        RemoteErrorKind::Other,
    );
}

specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use std::{path::Path, process::Command};

const URL: &str = "https://user:s3cr3t@127.0.0.1:1/repo.git?tok=secret#frag";
fn sanitized(text: &str) {
    for secret in ["s3cr3t", "tok=secret", "tok=999", "#frag", "\x1b", "\x07"] {
        assert!(!text.contains(secret), "{text}");
    }
}

#[test]
fn classify_remote_error_covers_all_required_causes_and_redacts_secrets() {
    use RemoteErrorKind::*;
    let classify = |err| {
        let info = classify_remote_error("Push", URL, &err);
        sanitized(&format!("{info:?}"));
        sanitized(&info.raw_git_output);
        info
    };
    for (message, kind) in [
        ("Could not resolve host", UnreachableOrTimeout),
        ("Connection refused", UnreachableOrTimeout),
        (
            "Permission denied (publickey).\nCould not read from remote repository",
            AuthNonInteractive,
        ),
        ("BatchMode: terminal prompts disabled", AuthNonInteractive),
        ("repository not found", RepoNotFound),
        ("[rejected] (fetch first)", PushRejectedNonFf),
        ("[rejected] (stale info)", StaleLease),
        ("cannot lock ref: is at abc but expected def", StaleLease),
        ("unexpected failure", Other),
    ] {
        let info = classify(WtError::Git {
            args: format!("push --force-with-lease {URL}"),
            stderr: format!(
                "{message}\nhttps://u:s3cr3t@host/repo?tok=999#frag\n\x07user:s3cr3t@host:path\x1b"
            ),
            code: Some(128),
        });
        assert_eq!(info.kind, kind, "{info:?}");
        assert!(info.raw_git_output.contains("\nhttps://host/repo\n"));
        if kind == AuthNonInteractive {
            assert!(info.summary_en.contains("without password prompts"));
            assert!(info.fix_en.contains("ssh-agent") && info.fix_en.contains("credential helper"));
        }
        if kind == PushRejectedNonFf {
            assert!(
                info.summary_en.contains("Pull first, then push")
                    && info.summary_en.contains("non-fast-forward")
            );
        }
    }
    let merge = |reason: &str| {
        classify(WtError::MergePrecondition {
            reason: reason.into(),
        })
    };
    let rejected = merge("non-fast-forward push refused");
    assert_eq!(rejected.kind, PushRejectedNonFf);
    assert!(rejected.summary_en.contains("Pull first, then push"));
    let uncertain = merge(&format!(
        "[rejected] publickey {URL}; result uncertain; retained refs/vwt/backup/main"
    ));
    assert_eq!(uncertain.kind, Other);
    assert!(
        uncertain.summary_en.contains("result uncertain")
            && uncertain.summary_en.contains("Fetch and reconcile")
    );
    assert!(
        uncertain
            .raw_git_output
            .contains("retained refs/vwt/backup/main")
    );
    assert_eq!(
        classify(WtError::GitTimeout {
            args: URL.into(),
            timeout_secs: 2
        })
        .kind,
        UnreachableOrTimeout
    );
    for (gate, kind) in [("offline", Offline), ("remote-cancelled", Cancelled)] {
        assert_eq!(
            classify(WtError::SafetyGate {
                gate: gate.into(),
                path: Default::default(),
                reason: URL.into()
            })
            .kind,
            kind
        );
    }
}

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}
fn repo() -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    let p = root.path();
    git(p, &["init", "-qb", "main"]);
    git(p, &["config", "user.name", "Tester"]);
    git(p, &["config", "user.email", "test@example.invalid"]);
    git(p, &["config", "commit.gpgsign", "false"]);
    for label in ["first", "second", "third"] {
        git(p, &["commit", "--allow-empty", "-qm", label]);
    }
    root
}
fn fail(dir: &Path, args: &[&str]) -> String {
    let mut command = Command::new(env!("CARGO_BIN_EXE_vwt"));
    command
        .current_dir(dir)
        .args(args)
        .env("NO_PROXY", "127.0.0.1");
    #[cfg(unix)]
    if dir.join("mock").exists() {
        command
            .env("GIT_SSH_VARIANT", "ssh")
            .env("GIT_SSH_COMMAND", dir.join("mock"));
    }
    let out = command.output().unwrap();
    assert!(!out.status.success(), "{args:?}");
    sanitized(&String::from_utf8(out.stdout).unwrap());
    let err = String::from_utf8(out.stderr).unwrap();
    sanitized(&err);
    assert!(!err.contains("resolve the reported condition"), "{err}");
    err
}
#[test]
fn cli_sibling_worktree_and_offline_refusals_are_human_without_internal_codes() {
    let root = repo();
    let p = root.path();
    git(p, &["worktree", "add", "--force", "linked", "main"]);
    let linked = p.join("linked");
    for args in [&["reset", "HEAD^"][..], &["reword", "HEAD", "-m", "edited"]] {
        let text = fail(&linked, args);
        assert!(
            text.contains(&format!("Cannot {} main: it is also open in wt0", args[0])),
            "{text}"
        );
        assert!(text.contains("Run the command there, or switch wt0 to another branch first."));
        assert!(!text.contains("`sibling-worktree`") && !text.contains("cannot merge"));
    }
    for verb in ["fetch", "pull", "push"] {
        let text = fail(p, &["--offline", verb]);
        assert!(
            text.contains(&format!("Cannot {verb}: vwt is running with --offline")),
            "{text}"
        );
        assert!(text.contains("without --offline") && !text.contains("`offline`"));
    }
}
fn json_error(text: &str) -> String {
    let value: serde_json::Value = serde_json::from_str(text).unwrap();
    assert_eq!(value["ok"], false);
    value["error"].as_str().unwrap().into()
}
#[test]
fn cli_ssh_auth_failure_rejected_push_and_json_secret_redaction() {
    let root = repo();
    let p = root.path();
    git(p, &["remote", "add", "origin", URL]);
    let human = fail(p, &["fetch"]);
    assert!(human.contains("unreachable"), "{human}");
    let json = json_error(&fail(p, &["--json", "fetch"]));
    assert_eq!(
        json.lines().next(),
        Some("`git fetch --no-recurse-submodules --prune -- origin` failed (exit 128)")
    );
    #[cfg(unix)]
    {
        use std::{fs, os::unix::fs::PermissionsExt};
        git(
            p,
            &["remote", "set-url", "origin", "git@example.invalid:repo"],
        );
        let mock = p.join("mock");
        fs::write(
            &mock,
            format!(
                "#!/bin/sh\nprintf '%s\\n' 'Permission denied (publickey). {URL}' >&2\nexit 1\n"
            ),
        )
        .unwrap();
        fs::set_permissions(&mock, fs::Permissions::from_mode(0o700)).unwrap();
        let auth = fail(p, &["fetch"]);
        assert!(
            auth.contains("without password prompts")
                && auth.contains("ssh-agent")
                && auth.contains("credential helper"),
            "{auth}"
        );
        let human = fail(p, &["push"]);
        assert!(
            human.contains("Push result uncertain")
                && human.contains("Run vwt fetch and inspect remote state before retrying."),
            "{human}"
        );
        let json = json_error(&fail(p, &["--json", "push"]));
        assert_eq!(json.lines().next(), Some("cannot merge"));
        for text in [json, human] {
            assert!(
                text.contains("result uncertain")
                    && text.contains("retained refs/vwt/backup/")
                    && text.contains("https://127.0.0.1:1/repo.git"),
                "{text}"
            );
        }
    }
    git(p, &["remote", "set-url", "origin", "."]);
    git(p, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    git(p, &["reset", "--soft", "HEAD^"]);
    let refusal = fail(p, &["push"]);
    assert!(
        refusal.contains("non-fast-forward") && refusal.contains("Pull first, then push"),
        "{refusal}"
    );
}
