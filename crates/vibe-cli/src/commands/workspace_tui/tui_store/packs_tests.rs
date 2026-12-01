use super::*;

fn package(n: usize) -> PackageRef {
    PackageRef {
        repo: "demo".into(),
        scope: "global".into(),
        registry_identity: "a".repeat(64),
        group: "org.demo".into(),
        name: format!("pack-{n}"),
        version: "1.0.0".into(),
    }
}

#[test]
fn recent_is_bounded_deduplicated_and_identity_scoped() {
    let mut state = PacksState::default();
    for i in 0..100 {
        state.viewed(package(i));
    }
    assert_eq!(state.recent().len(), MAX_ENTRIES);
    state.viewed(package(99));
    assert_eq!(state.recent().len(), MAX_ENTRIES);
    let mut other = package(99);
    other.scope = "user".into();
    state.viewed(other.clone());
    assert_eq!(state.recent()[0], other);
    assert_eq!(state.recent()[1], package(99));
    let mut unsafe_ref = package(1);
    unsafe_ref.repo = "https://user:secret@example.com".into();
    state.viewed(unsafe_ref);
    assert_eq!(state.recent()[0], other);
}

#[test]
fn sanitize_runs_on_untrusted_loaded_data_and_drafts_are_bounded() {
    let root = tempfile::tempdir().unwrap();
    let mut state = PacksState::default();
    for i in 0..100 {
        state.remember_draft(
            package(i),
            FileDraft {
                cover: Some(root.path().join("cover.png")),
                caption: None,
            },
        );
    }
    assert_eq!(state.drafts.len(), MAX_ENTRIES);
    state.drafts[0].files.cover = Some(PathBuf::from("../private"));
    state.recent = vec![package(0), package(0)];
    let mut invalid = package(1);
    invalid.registry_identity = "raw token".into();
    state.recent.push(invalid);
    state.sanitize();
    assert_eq!(state.recent(), &[package(0)]);
    assert_eq!(state.drafts.len(), MAX_ENTRIES - 1);
    state.schema = 999;
    state.sanitize();
    assert!(state.recent().is_empty() && state.drafts.is_empty());
}

#[test]
fn schema_has_no_caption_or_description_payload_and_clear_is_exact() {
    let root = tempfile::tempdir().unwrap();
    let mut state = PacksState::default();
    let files = FileDraft {
        cover: None,
        caption: Some(root.path().join("caption.md")),
    };
    state.remember_draft(package(0), files.clone());
    state.remember_draft(package(1), files.clone());
    let encoded = toml::to_string(&state).unwrap();
    let mut loaded: PacksState = toml::from_str(&encoded).unwrap();
    loaded.sanitize();
    assert_eq!(loaded.draft(&package(0)), Some(files));
    loaded.clear_draft(&package(0));
    assert!(loaded.draft(&package(0)).is_none());
    assert!(loaded.draft(&package(1)).is_some());
    assert!(toml::from_str::<FileDraft>("description = 'private'").is_err());
    assert!(toml::from_str::<FileDraft>("text_buffer = 'private'").is_err());
    assert!(toml::from_str::<PacksState>("schema = 1\ncaption = 'private'").is_err());
}
