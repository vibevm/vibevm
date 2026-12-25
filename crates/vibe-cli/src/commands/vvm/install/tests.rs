use super::*;
use crate::commands::vvm::builder::BuildOutput;
use crate::commands::vvm::env::{self, EnvPersister, Persisted};
use crate::commands::vvm::model::Kind;
use specmark::verifies;

#[cfg(unix)]
#[test]
fn mutation_lock_releases_even_when_a_child_inherits_the_open_description() {
    let temp = tempfile::tempdir().unwrap();
    let store = VersionStore::new(temp.path());
    let lock = InstallLock::acquire(&store).unwrap();
    let inherited = lock._file.try_clone().unwrap();
    drop(lock);
    let next = InstallLock::acquire(&store).unwrap();
    drop(next);
    drop(inherited);
}

/// A builder that writes a chosen byte string into the managed target dir
/// (where `out.binary` resolves) instead of compiling.
struct FakeBuilder {
    content: Vec<u8>,
}

impl Builder for FakeBuilder {
    fn build(
        &self,
        _root: &std::path::Path,
        target_dir: &std::path::Path,
        profile: Profile,
    ) -> Result<BuildOutput> {
        let dir = target_dir.join(profile.target_subdir());
        fs::create_dir_all(&dir).unwrap();
        let binary = dir.join(BINARY_NAME);
        let index_binary = dir.join(INDEX_BINARY_NAME);
        let jsonslug_binary = dir.join(JSONSLUG_BINARY_NAME);
        let vibemux_binary = dir.join(VIBEMUX_BINARY_NAME);
        let vwt_binary = dir.join(VWT_BINARY_NAME);
        let app_proxy_binary = dir.join(APP_PROXY_BINARY_NAME);
        fs::write(&binary, &self.content).unwrap();
        fs::write(&index_binary, &self.content).unwrap();
        fs::write(&jsonslug_binary, &self.content).unwrap();
        fs::write(&vibemux_binary, &self.content).unwrap();
        fs::write(&vwt_binary, &self.content).unwrap();
        fs::write(&app_proxy_binary, &self.content).unwrap();
        #[cfg(unix)]
        for path in [
            &binary,
            &index_binary,
            &app_proxy_binary,
            &vwt_binary,
            &jsonslug_binary,
            &vibemux_binary,
        ] {
            use std::os::unix::fs::PermissionsExt;
            let mut permissions = fs::metadata(path).unwrap().permissions();
            permissions.set_mode(0o755);
            fs::set_permissions(path, permissions).unwrap();
        }
        Ok(BuildOutput {
            binary,
            index_binary,
            app_proxy_binary,
            vwt_binary,
            jsonslug_binary: Some(jsonslug_binary),
            vibemux_binary: Some(vibemux_binary),
            toolchain: "rustc 0.0.0-fake".into(),
        })
    }
}

fn quiet() -> output::Context {
    output::Context::from_flags(true, false, None, true, crate::cli::AgentModeArg::Auto)
}

fn req<'a>(resolved: &'a ResolvedVersion, force: bool, now: &'a str) -> InstallRequest<'a> {
    InstallRequest {
        resolved,
        profile: Profile::Debug,
        force,
        now,
        origin: Origin::Managed,
        source_path: None,
        build_environment: &[],
    }
}

struct FakePersister;

impl EnvPersister for FakePersister {
    fn set_install_root(&self, _root: &std::path::Path) -> Result<Persisted> {
        Ok(Persisted::Unchanged)
    }

    fn set_vibevm_home(&self, _home: &std::path::Path) -> Result<Persisted> {
        Ok(Persisted::Changed)
    }

    fn ensure_on_path(&self, _dir: &std::path::Path) -> Result<Persisted> {
        Ok(Persisted::Changed)
    }

    fn activation_hint(&self) -> String {
        "test".into()
    }
}

fn perform_install_and_activate(
    ctx: &output::Context,
    store: &VersionStore,
    source_root: &std::path::Path,
    req: &InstallRequest<'_>,
    builder: &dyn Builder,
) -> Result<InstallOutcome> {
    let outcome = perform_install(ctx, store, source_root, req, builder, &Progress::default())?;
    env::activate_instance(store, &outcome.home, &FakePersister)?;
    Ok(outcome)
}

#[test]
#[verifies("spec://org.vibevm.core/vibevm/common/PROP-019#instances", r = 2)]
fn install_makes_instance_skips_unchanged_and_forces_rebuild() {
    let tmp = tempfile::tempdir().unwrap();
    let store = VersionStore::new(tmp.path());
    let src = tempfile::tempdir().unwrap();
    let resolved = ResolvedVersion {
        id: VersionId::new(Kind::Branch, "main"),
        commit: "deadbeefcafe".into(),
    };

    perform_install_and_activate(
        &quiet(),
        &store,
        src.path(),
        &req(&resolved, false, "t1"),
        &FakeBuilder {
            content: b"v1".to_vec(),
        },
    )
    .unwrap();
    let inst1 = store.instance_dir(&resolved.id, 1);
    assert!(inst1.join("bin").join(BINARY_NAME).is_file());
    assert!(inst1.join("bin").join(INDEX_BINARY_NAME).is_file());
    assert!(inst1.join("bin").join(VWT_BINARY_NAME).is_file());
    assert!(inst1.join("bin").join(JSONSLUG_BINARY_NAME).is_file());
    assert!(inst1.join("bin").join(VIBEMUX_BINARY_NAME).is_file());
    assert!(inst1.join("bin").join(APP_PROXY_BINARY_NAME).is_file());
    assert_eq!(store.read_current().unwrap().unwrap(), inst1);
    assert_eq!(store.instances_of(&resolved.id).unwrap().len(), 1);

    // Identical bytes → no new instance (dedup-skip).
    perform_install_and_activate(
        &quiet(),
        &store,
        src.path(),
        &req(&resolved, false, "t2"),
        &FakeBuilder {
            content: b"v1".to_vec(),
        },
    )
    .unwrap();
    assert_eq!(store.instances_of(&resolved.id).unwrap().len(), 1);

    // A modified immutable instance is never reactivated as a dedup hit.
    fs::write(inst1.join("bin").join(BINARY_NAME), b"tampered").unwrap();
    perform_install_and_activate(
        &quiet(),
        &store,
        src.path(),
        &req(&resolved, false, "t3"),
        &FakeBuilder {
            content: b"v1".to_vec(),
        },
    )
    .unwrap();
    assert_eq!(store.instances_of(&resolved.id).unwrap().len(), 2);
    assert_eq!(fs::read(store.binary_path(&resolved.id, 2)).unwrap(), b"v1");
    assert_eq!(
        fs::read(inst1.join("bin").join(BINARY_NAME)).unwrap(),
        b"tampered"
    );

    // A mutable remote label at a new commit is a distinct local instance
    // even when its payload bytes happen to be identical.
    let moved = ResolvedVersion {
        id: resolved.id.clone(),
        commit: "feedbeefcafe".into(),
    };
    perform_install_and_activate(
        &quiet(),
        &store,
        src.path(),
        &req(&moved, false, "t4"),
        &FakeBuilder {
            content: b"v1".to_vec(),
        },
    )
    .unwrap();
    assert_eq!(store.instances_of(&resolved.id).unwrap().len(), 3);

    // Changed bytes → a new instance, current advances.
    perform_install_and_activate(
        &quiet(),
        &store,
        src.path(),
        &req(&resolved, false, "t5"),
        &FakeBuilder {
            content: b"v2".to_vec(),
        },
    )
    .unwrap();
    assert_eq!(store.instances_of(&resolved.id).unwrap().len(), 4);
    assert_eq!(
        store.read_current().unwrap().unwrap(),
        store.instance_dir(&resolved.id, 4)
    );

    // --force on identical bytes → still a new instance.
    perform_install_and_activate(
        &quiet(),
        &store,
        src.path(),
        &req(&resolved, true, "t6"),
        &FakeBuilder {
            content: b"v2".to_vec(),
        },
    )
    .unwrap();
    assert_eq!(store.instances_of(&resolved.id).unwrap().len(), 5);
}

#[test]
fn mutation_lock_refuses_parallel_writer_and_recovers_after_release() {
    let tmp = tempfile::tempdir().unwrap();
    let store = VersionStore::new(tmp.path());
    let first = InstallLock::acquire(&store).unwrap();
    assert!(InstallLock::acquire(&store).is_err());
    drop(first);
    InstallLock::acquire(&store).unwrap();
}

#[test]
fn linked_build_cache_is_rejected_before_builder_runs() {
    use std::cell::Cell;

    struct NeverBuilder(Cell<bool>);
    impl Builder for NeverBuilder {
        fn build(
            &self,
            _root: &std::path::Path,
            _target: &std::path::Path,
            _profile: Profile,
        ) -> Result<BuildOutput> {
            self.0.set(true);
            anyhow::bail!("builder should not run")
        }
    }

    let temp = tempfile::tempdir().unwrap();
    let store = VersionStore::new(temp.path().join("opt"));
    fs::create_dir_all(store.data_dir()).unwrap();
    let outside = temp.path().join("outside");
    fs::create_dir_all(&outside).unwrap();
    fs::create_dir_all(store.build_dir().join("debug")).unwrap();
    make_dir_redirect(&outside, &store.build_dir().join("debug/deps"));
    let resolved = ResolvedVersion {
        id: VersionId::new(Kind::Branch, "main"),
        commit: "c".repeat(40),
    };
    let builder = NeverBuilder(Cell::new(false));
    assert!(
        perform_install(
            &quiet(),
            &store,
            temp.path(),
            &req(&resolved, false, "now"),
            &builder,
            &Progress::default(),
        )
        .is_err()
    );
    assert!(!builder.0.get());
    assert!(fs::read_dir(outside).unwrap().next().is_none());
}

#[cfg(unix)]
fn make_dir_redirect(target: &std::path::Path, link: &std::path::Path) {
    std::os::unix::fs::symlink(target, link).unwrap();
}

#[cfg(windows)]
fn make_dir_redirect(target: &std::path::Path, link: &std::path::Path) {
    use std::os::windows::process::CommandExt;
    let command = format!("mklink /J \"{}\" \"{}\"", link.display(), target.display());
    let status = std::process::Command::new("cmd")
        .args(["/d", "/c"])
        .raw_arg(command)
        .stdout(std::process::Stdio::null())
        .status()
        .unwrap();
    assert!(status.success(), "creating test junction failed");
}
