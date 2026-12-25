use std::{fs, io, path::Path};

use serde::{Deserialize, Serialize};

use super::{MAX_BYTES, TuiStoreLayout, safe_alias, safe_path};

#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct State {
    schema: u32,
    label: String,
}

fn fixture() -> (tempfile::TempDir, TuiStoreLayout) {
    let temporary = tempfile::tempdir().unwrap();
    // macOS's system temporary prefix can itself be a symlink.
    let root = temporary.path().canonicalize().unwrap().join("settings");
    (temporary, TuiStoreLayout::from_settings_dir(root))
}

#[test]
fn exact_layout_and_reads_never_create_anything() {
    let (temporary, store) = fixture();
    let settings = temporary.path().canonicalize().unwrap().join("settings");
    assert_eq!(store.root(), settings.join("tui"));
    for (directory, file, name) in [
        (store.tree_dir(), store.tree_file(), "tree"),
        (store.tg_dir(), store.tg_file(), "tg"),
        (store.packs_dir(), store.packs_file(), "packs"),
        (store.repos_dir(), store.repos_file(), "repos"),
        (store.contrib_dir(), store.contrib_file(), "contrib"),
    ] {
        assert_eq!(directory, settings.join("tui").join(name));
        assert_eq!(file, directory.join("state.toml"));
        assert_eq!(store.read_toml::<State>(&file), State::default());
        assert_eq!(
            store.read_bytes(&file).unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
    }
    assert_eq!(store.shell_file(), settings.join("tui/shell.toml"));
    assert_eq!(
        store.publish_defaults_file(),
        settings.join("tui/packs/publish-defaults.json")
    );
    assert_eq!(
        store.legacy_publish_defaults_file(),
        settings.join("cache/tui-publish-defaults.json")
    );
    assert!(!settings.exists());
}

#[test]
fn atomic_round_trip_replaces_and_leaves_no_temporary_files() {
    let (_temporary, store) = fixture();
    let path = store.tree_file();
    let state = State {
        schema: 1,
        label: "workspace".into(),
    };
    store.write_toml(&path, &state).unwrap();
    assert_eq!(store.read_toml::<State>(&path), state);
    store
        .write_bytes(&path, b"schema = 1\nlabel = 'replacement'\nfuture = true\n")
        .unwrap();
    assert_eq!(
        store.read_toml::<State>(&path),
        State {
            schema: 1,
            label: "replacement".into()
        }
    );
    let entries: Vec<_> = fs::read_dir(store.tree_dir()).unwrap().collect();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].as_ref().unwrap().file_name(), "state.toml");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
}

#[test]
fn corrupt_and_non_utf8_toml_default_without_repairing_disk() {
    let (_temporary, store) = fixture();
    for bytes in [b"not = [toml".as_slice(), b"\xff\xfe".as_slice()] {
        store.write_bytes(&store.shell_file(), bytes).unwrap();
        assert_eq!(
            store.read_toml::<State>(&store.shell_file()),
            State::default()
        );
        assert_eq!(fs::read(store.shell_file()).unwrap(), bytes);
    }
}

#[test]
fn bounded_files_and_regular_file_requirement() {
    let (_temporary, store) = fixture();
    let path = store.shell_file();
    store.write_bytes(&path, &vec![b'x'; MAX_BYTES]).unwrap();
    assert_eq!(store.read_bytes(&path).unwrap().len(), MAX_BYTES);
    assert!(
        store
            .write_bytes(&path, &vec![b'y'; MAX_BYTES + 1])
            .is_err()
    );
    assert_eq!(fs::metadata(&path).unwrap().len(), MAX_BYTES as u64);
    fs::write(&path, vec![b'x'; MAX_BYTES + 1]).unwrap();
    assert!(store.read_bytes(&path).is_err());
    assert_eq!(store.read_toml::<State>(&path), State::default());
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    assert!(store.read_bytes(&path).is_err());
    assert!(store.write_bytes(&path, b"no").is_err());
}

#[test]
fn legacy_is_read_only_and_cli_secrets_are_outside_store() {
    let (_temporary, store) = fixture();
    let legacy = store.legacy_publish_defaults_file();
    fs::create_dir_all(legacy.parent().unwrap()).unwrap();
    fs::write(&legacy, b"{}").unwrap();
    assert_eq!(store.read_bytes(&legacy).unwrap(), b"{}");
    assert!(!store.root().exists());
    assert!(store.write_bytes(&legacy, b"changed").is_err());
    let secret = store.settings_dir.join("tg/session");
    fs::create_dir_all(secret.parent().unwrap()).unwrap();
    fs::write(&secret, b"untouched").unwrap();
    assert!(store.read_bytes(&secret).is_err());
    assert!(store.write_bytes(&secret, b"changed").is_err());
    store.write_bytes(&store.tg_file(), b"schema = 1").unwrap();
    assert_eq!(fs::read(secret).unwrap(), b"untouched");
    assert_eq!(fs::read(legacy).unwrap(), b"{}");
}

#[test]
fn unsafe_paths_and_ancestors_are_rejected_without_writes() {
    let (temporary, store) = fixture();
    let outside = temporary.path().join("outside");
    // Path::join normalizes dot components on Windows verbatim drives.
    let literal = |suffix: &str| {
        let mut path = store.root().into_os_string();
        path.push(suffix);
        std::path::PathBuf::from(path)
    };
    for path in [
        outside.clone(),
        store.root(),
        literal("/../escape"),
        literal(r"\..\escape"),
        literal("/./state.toml"),
        literal(r"\.\state.toml"),
        literal(r"/dir\../escape"),
        literal(r"\dir/.\state.toml"),
    ] {
        assert!(store.write_bytes(&path, b"no").is_err(), "write {path:?}");
        assert!(store.read_bytes(&path).is_err(), "read {path:?}");
    }
    for path in [
        r"\\server\share\tui\state.toml",
        r"\\?\UNC\server\share\tui\state.toml",
        r"\\.\C:\tui\state.toml",
        r"\\?\opaque\state.toml",
        "//server/share/tui/state.toml",
    ] {
        assert!(
            super::filesystem::validate_path(Path::new(path)).is_err(),
            "{path:?}"
        );
    }
    let relative = TuiStoreLayout::from_settings_dir("relative");
    assert!(relative.write_bytes(&relative.shell_file(), b"no").is_err());
    assert!(!store.root().exists());
    assert!(!outside.exists());
    fs::write(&store.settings_dir, b"not a directory").unwrap();
    assert!(store.write_bytes(&store.shell_file(), b"no").is_err());
}

#[cfg(unix)]
#[test]
fn symlink_files_and_ancestors_are_never_followed() {
    use std::os::unix::fs::symlink;
    let (temporary, store) = fixture();
    let target = temporary.path().canonicalize().unwrap().join("target");
    fs::create_dir_all(store.root()).unwrap();
    fs::write(&target, b"original").unwrap();
    symlink(&target, store.shell_file()).unwrap();
    assert!(store.read_bytes(&store.shell_file()).is_err());
    assert!(store.write_bytes(&store.shell_file(), b"changed").is_err());
    assert_eq!(fs::read(&target).unwrap(), b"original");
    let outside = temporary.path().canonicalize().unwrap().join("outside");
    fs::create_dir(&outside).unwrap();
    symlink(&outside, store.tree_dir()).unwrap();
    assert!(store.read_bytes(&store.tree_file()).is_err());
    assert!(store.write_bytes(&store.tree_file(), b"changed").is_err());
    assert_eq!(fs::read_dir(outside).unwrap().count(), 0);
    fs::remove_file(store.shell_file()).unwrap();
    fs::remove_file(store.tree_dir()).unwrap();
    fs::remove_dir(store.root()).unwrap();
    symlink(&target, store.root()).unwrap();
    assert!(store.write_bytes(&store.shell_file(), b"changed").is_err());
}

#[cfg(unix)]
#[test]
fn socket_is_rejected_as_nonregular() {
    use std::os::unix::net::UnixListener;
    let (_temporary, store) = fixture();
    fs::create_dir_all(store.root()).unwrap();
    let _socket = UnixListener::bind(store.shell_file()).unwrap();
    assert!(store.read_bytes(&store.shell_file()).is_err());
    assert!(store.write_bytes(&store.shell_file(), b"no").is_err());
}

#[test]
fn hardlinked_state_is_rejected() {
    let (temporary, store) = fixture();
    fs::create_dir_all(store.root()).unwrap();
    let target = temporary.path().join("original");
    fs::write(&target, b"untouched").unwrap();
    fs::hard_link(&target, store.shell_file()).unwrap();
    assert!(store.read_bytes(&store.shell_file()).is_err());
    assert!(store.write_bytes(&store.shell_file(), b"changed").is_err());
    assert_eq!(fs::read(target).unwrap(), b"untouched");
}

#[test]
fn filters_admit_local_identities_and_paths_only() {
    for alias in [
        "work",
        "my-repo",
        "org.example",
        "Everything",
        "Default",
        "repo_2",
    ] {
        assert!(safe_alias(alias), "{alias}");
    }
    for path in [
        "/home/user/work/project",
        "packages/demo",
        "C:\\work\\project",
        "cover.png",
    ] {
        assert!(safe_path(Path::new(path)), "{path}");
    }
    for value in [
        "",
        "..",
        "123456",
        "+1 (555) 123-4567",
        "user15551234567",
        "token-file",
        "password",
        "api-key",
        "pin",
        "otp",
        "private-repo",
        "https://example.test/hidden",
        "t.me/+hash",
        "user@example.test",
        "repo?key=value",
        "telegram.session",
        "joinchat-abc",
        "auth_key",
        "api_hash",
        "login-code",
        "0123456789abcdef0123456789abcdef",
        "a\nb",
        "secret.pem",
        ".env.local",
    ] {
        assert!(!safe_alias(value), "alias: {value}");
        assert!(!safe_path(Path::new(value)), "path: {value}");
    }
    for path in [
        "../project",
        "/home/../secret",
        "./project",
        "ssh:repo",
        "//host/share",
        "\\\\host\\share",
        "~/.ssh/id_rsa",
        "/home/user/phone-555-123-4567",
    ] {
        assert!(!safe_path(Path::new(path)), "{path}");
    }
}
