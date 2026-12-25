use super::*;

#[test]
fn opaque_nested_clone_and_worktree_allow_parent_build_reuse() {
    for linked_worktree in [false, true] {
        let source = tempfile::tempdir().unwrap();
        let resolved = ResolvedVersion {
            id: VersionId::new(Kind::Branch, "main"),
            commit: git_fixture(source.path()),
        };
        let outside = tempfile::tempdir().unwrap();
        git_fixture(outside.path());
        let nested = source.path().join("cache/agent-plugins-spec");
        fs::create_dir_all(nested.parent().unwrap()).unwrap();
        let mut command = Command::new("git");
        if linked_worktree {
            command
                .current_dir(outside.path())
                .args(["worktree", "add", "--detach"])
                .arg(&nested);
        } else {
            command
                .args(["clone", "--quiet"])
                .arg(outside.path())
                .arg(&nested);
        }
        let output = command.output().unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(
            git(
                source.path(),
                &["ls-files", "--others", "--exclude-standard", "-z"]
            )
            .unwrap(),
            b"cache/agent-plugins-spec/\0"
        );

        let holder = tempfile::tempdir().unwrap();
        let store = VersionStore::new(holder.path());
        let builder = CountingBuilder::new();
        let req = request(&resolved);
        let first = install(&store, source.path(), &req, &builder);
        assert!(!first.reused);
        assert!(
            placer::read_manifest(&first.home)
                .unwrap()
                .source_inputs_sha256
                .is_some()
        );
        let state = fs::read(store.state_path()).unwrap();
        let manifest = fs::read(first.home.join(".vvm-manifest.toml")).unwrap();
        for edit in [false, true] {
            if edit {
                fs::write(nested.join("input.rs"), "external tracked edit").unwrap();
                fs::write(nested.join("new.rs"), "external untracked input").unwrap();
            }
            let repeated = install(&store, source.path(), &req, &builder);
            assert!(repeated.reused);
            assert_eq!(repeated.home, first.home);
            assert_eq!(builder.calls.get(), 1);
            assert_eq!(store.instances_of(&resolved.id).unwrap().len(), 1);
            assert_eq!(fs::read(store.state_path()).unwrap(), state);
            assert_eq!(
                fs::read(first.home.join(".vvm-manifest.toml")).unwrap(),
                manifest
            );
        }
        fs::write(source.path().join("input.rs"), "parent tracked edit").unwrap();
        assert!(!install(&store, source.path(), &req, &builder).reused);
        fs::write(
            source.path().join("cache/ordinary.rs"),
            "parent untracked input",
        )
        .unwrap();
        assert!(!install(&store, source.path(), &req, &builder).reused);
        assert_eq!(builder.calls.get(), 3);
    }
}
