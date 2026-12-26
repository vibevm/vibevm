#![deny(unsafe_code)]
use super::*;
use crate::{WtEnv, repo_settings::Settings};

#[test]
fn configured_paths_materialize_without_extra_settings() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    assert!(
        std::process::Command::new("git")
            .args(["init", "-q"])
            .current_dir(&root)
            .status()
            .unwrap()
            .success()
    );
    fs::create_dir(root.join(".vibe")).unwrap();
    fs::create_dir_all(root.join(".cache/build")).unwrap();
    fs::write(root.join(".cache/build/data"), "source").unwrap();
    fs::write(root.join("note"), "source").unwrap();
    let mut env = WtEnv::empty();
    env.vibe_settings = Some(root.clone());
    let config = root.join(".vibe/settings.local.toml");
    fs::write(
        &config,
        "[agents.repo]\nworktree_shared_paths=['.cache/build','note']",
    )
    .unwrap();
    let dest = root.join("checkout");
    let settings = Settings::for_checkout(&env, &root).unwrap();
    let plan = || settings.shared_paths(&root, &dest, true).unwrap();
    let repeat = plan();
    install_shares(&root, &dest, plan()).unwrap();
    let data = dest.join(".cache/build/data");
    assert_eq!(fs::read_to_string(&data).unwrap(), "source");
    fs::write(&data, "changed").unwrap();
    let isolated = vibe_reflink::probe_reflink_support(&root).unwrap();
    assert_eq!(
        fs::read_to_string(root.join(".cache/build/data")).unwrap() == "source",
        isolated
    );
    assert_eq!(fs::read_to_string(dest.join("note")).unwrap(), "source");
    fs::write(dest.join("note"), "changed").unwrap();
    assert_eq!(fs::read_to_string(root.join("note")).unwrap(), "source");
    assert!(install_shares(&root, &dest, repeat).is_err());
    assert_eq!(fs::read_to_string(data).unwrap(), "changed");
    fs::write(
        config,
        "[agents.repo]\nworktree_shared_paths=['../outside']",
    )
    .unwrap();
    assert!(
        Settings::for_checkout(&env, &root)
            .unwrap()
            .shared_paths(&root, &dest, true)
            .is_err()
    );
}

// macOS can clone a whole directory without consulting the per-file cache.
#[cfg(not(target_os = "macos"))]
#[test]
fn unsupported_cow_links_directory_without_merging_or_escaping() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let source = root.join("cache");
    let target = root.join("shared");
    fs::create_dir(&source).unwrap();
    fs::write(source.join("entry"), "data").unwrap();
    let cache = vibe_reflink::CapabilityCache::new();
    let volume = vibe_reflink::volume_id(&source).unwrap();
    cache.record(volume, volume, false);
    clone_shared_dir(&source, &target, &cache).unwrap();
    #[cfg(unix)]
    assert!(target.is_symlink());
    assert_eq!(target.canonicalize().unwrap(), source);
    assert_eq!(root.read_dir().unwrap().count(), 2);
    let outside = tempfile::tempdir().unwrap();
    let redirected = root.join("redirected");
    vibe_reflink::create_dir_junction(&redirected, outside.path()).unwrap();
    assert!(clone_shared_dir(&source, &redirected.join("other"), &cache).is_err());
    assert_eq!(outside.path().read_dir().unwrap().count(), 0);
}
