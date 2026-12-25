use super::*;
const BOTH: Companions = Companions {
    jsonslug: true,
    vibemux: true,
};

fn artifact(name: &str, path: &str) -> String {
    serde_json::json!({
        "reason": "compiler-artifact",
        "target": {"name": name, "kind": ["bin"]},
        "executable": path,
    })
    .to_string()
}

#[test]
fn cargo_json_selects_exact_cross_target_artifacts_not_native_guesses() {
    let messages = [
        artifact("vibemux", "cross/custom/vibemux"),
        artifact("jsonslug", "cross/custom/jsonslug"),
        artifact("unrelated", "target/debug/stale.exe"),
        artifact("vibe", "target/aarch64-unknown-linux-musl/release/vibe"),
        artifact(
            "vibe-index",
            "target/aarch64-unknown-linux-musl/release/vibe-index",
        ),
        artifact("vwt", "target/aarch64-unknown-linux-musl/release/vwt"),
        artifact(
            "vibe-app-proxy",
            "target/aarch64-unknown-linux-musl/release/vibe-app-proxy",
        ),
    ]
    .join("\n");
    let mut diagnostics = Vec::new();
    let (vibe, index, proxy, vwt, jsonslug, vibemux) =
        select_artifacts(messages.as_bytes(), &mut diagnostics, BOTH).unwrap();
    assert_eq!(vibemux, Some(PathBuf::from("cross/custom/vibemux")));
    assert_eq!(jsonslug, Some(PathBuf::from("cross/custom/jsonslug")));
    assert_eq!(
        vibe,
        PathBuf::from("target/aarch64-unknown-linux-musl/release/vibe")
    );
    assert_eq!(
        index,
        PathBuf::from("target/aarch64-unknown-linux-musl/release/vibe-index")
    );
    assert_eq!(
        vwt,
        PathBuf::from("target/aarch64-unknown-linux-musl/release/vwt")
    );
    assert_eq!(
        proxy,
        PathBuf::from("target/aarch64-unknown-linux-musl/release/vibe-app-proxy")
    );
}

#[test]
fn cargo_json_rejects_missing_and_duplicate_essential_artifacts() {
    let only_vibe = artifact("vibe", "cross/vibe");
    assert!(
        select_artifacts(only_vibe.as_bytes(), &mut Vec::new(), BOTH)
            .unwrap_err()
            .to_string()
            .contains("vibe-index")
    );
    let duplicate = [
        artifact("vibe", "cross/vibe-a"),
        artifact("vibe", "cross/vibe-b"),
        artifact("vibe-index", "cross/vibe-index"),
        artifact("vibe-app-proxy", "cross/vibe-app-proxy"),
        artifact("vwt", "cross/vwt"),
    ]
    .join("\n");
    assert!(
        select_artifacts(duplicate.as_bytes(), &mut Vec::new(), BOTH)
            .unwrap_err()
            .to_string()
            .contains("2 executable artifacts")
    );
}

#[test]
fn cargo_json_preserves_rendered_compiler_diagnostics() {
    let messages = [
        serde_json::json!({
            "reason": "compiler-message",
            "message": {"rendered": "warning: visible diagnostic\n"},
        })
        .to_string(),
        artifact("vibe", "cross/vibe"),
        artifact("vibe-index", "cross/vibe-index"),
        artifact("vibe-app-proxy", "cross/vibe-app-proxy"),
        artifact("vwt", "cross/vwt"),
    ]
    .join("\n");
    let mut diagnostics = Vec::new();
    assert!(
        select_artifacts(messages.as_bytes(), &mut diagnostics, Companions::default())
            .unwrap()
            .4
            .is_none()
    );
    assert_eq!(diagnostics, b"warning: visible diagnostic\n");
    let error = select_artifacts(messages.as_bytes(), &mut Vec::new(), BOTH).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("no executable artifact for `jsonslug`")
    );
}

#[test]
fn cargo_build_is_locked_for_every_profile() {
    for profile in [Profile::Debug, Profile::Release] {
        let args = cargo_build_args(profile, false, BOTH);
        assert!(args.contains(&"--locked"));
        assert!(args.contains(&"--message-format=json-render-diagnostics"));
    }
}

/// The offline posture has to reach cargo, or a source rebuild that
/// issued no request of vibevm's own would still fetch a crate. Online
/// stays exactly what it was: the flag is added, never assumed.
#[test]
fn an_offline_build_passes_the_posture_to_cargo() {
    for profile in [Profile::Debug, Profile::Release] {
        assert!(cargo_build_args(profile, true, BOTH).contains(&"--offline"));
        assert!(!cargo_build_args(profile, false, BOTH).contains(&"--offline"));
    }
}

#[test]
fn failure_tail_keeps_cargo_error_but_redacts_external_secrets() {
    let tail = Mutex::new(VecDeque::new());
    let task = Progress::default().task("cargo");
    emit_child_line(
        &task,
        &tail,
        "error[E0425]: fetch https://alice:hunter2@example.test/pkg?token=secret \
         authorization: Bearer also-secret",
    );
    let rendered = diagnostic_tail(&tail);
    assert!(rendered.contains("error[E0425]"), "{rendered}");
    for secret in ["alice", "hunter2", "token=secret", "also-secret"] {
        assert!(!rendered.contains(secret), "leaked {secret}: {rendered}");
    }
    assert!(rendered.contains("[redacted]"), "{rendered}");
}
