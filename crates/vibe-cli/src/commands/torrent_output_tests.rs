use super::*;

#[test]
fn public_trackers_are_preserved_and_private_endpoints_never_echo() {
    for tracker in [
        "http://127.0.0.1:7070/announce",
        "https://tracker.example/announce",
        "udp://tracker.example:6969/announce",
    ] {
        validate_tracker(tracker).unwrap();
        assert_eq!(safe_tracker(tracker), tracker);
    }
    for tracker in [
        "https://user:secret@tracker.example/announce",
        "https://tracker.example/announce?passkey=secret",
        "https://tracker.example/secret/announce",
        "https://tracker.example/announce#secret",
        "https://tracker.example/%61nnounce",
        "file:///secret",
        "secret",
    ] {
        assert!(
            !validate_tracker(tracker)
                .unwrap_err()
                .to_string()
                .contains(tracker)
        );
        assert_eq!(safe_tracker(tracker), "[redacted tracker]");
    }
}

#[test]
fn shared_magnets_keep_only_hash_and_public_trackers() {
    let hash = "0123456789abcdef0123456789abcdef01234567";
    let magnet = format!(
        "magnet:?xt=urn:btih:{hash}&dn=secret&tr=https%3A%2F%2Ftracker.example%2Fannounce&tr=https%3A%2F%2Ftracker.example%2Fsecret%2Fannounce&token=secret"
    );
    let safe = safe_magnet(&magnet);
    assert!(safe.starts_with(&format!("magnet:?xt=urn:btih:{hash}")));
    assert!(safe.contains("tracker.example"));
    assert!(!safe.contains("secret"));
    assert_eq!(safe_magnet("magnet:?xt=secret"), "[redacted magnet]");
}
