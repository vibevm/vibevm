use specmap_core::{
    config::Config,
    index,
    observed::{self, Kind, Operation},
};
use std::{fs, io, path::Path, sync::Barrier};
fn deny(when: bool) -> io::Result<()> {
    if when {
        Err(io::ErrorKind::PermissionDenied.into())
    } else {
        Ok(())
    }
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-DENOMINATOR")]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-087#COVERAGE-EVIDENCE")]
fn checked_engine_refuses_lost_admitted_input() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    fs::create_dir_all(root.join("crates/sample/src")).unwrap();
    fs::create_dir(root.join("specs")).unwrap();
    let cfg = Config {
        spec_roots: vec!["specs".into()],
        root_spec_docs: vec!["missing.md".into()],
        ..Config::default()
    };
    let build = || Ok(index::build(root, &cfg));
    let (empty, witness) = observed::observe(root, build).unwrap();
    assert!(empty.codeItems.is_empty() && empty.specUnits.is_empty());
    assert!(witness.directories.contains(&"specs".into()));
    let absent = ("missing.md".into(), Kind::Absent);
    assert!(witness.membership.contains(&absent));
    let file = Path::new("crates/sample/src/lib.rs");
    fs::write(
        root.join(file),
        "#[spec(implements = \"spec://project/specs/doc#unit\")]\r\npub fn measured() {}\r\n",
    )
    .unwrap();
    let (map, witness) = observed::observe(root, build).unwrap();
    let bytes = index::to_canonical_bytes;
    assert_eq!(
        bytes(&map).unwrap(),
        bytes(&index::build(root, &cfg)).unwrap()
    );
    assert_eq!(map.codeItems[0].symbol, "sample::measured");
    let blob = witness.blobs.iter().find(|b| b.path == file).unwrap();
    let sha256 = "72fbd29b7f767088c99b2a6abd2405268ff8f618dd670d09ada1fe6345820baf";
    assert_eq!(blob.sha256, sha256);
    #[cfg(unix)]
    assert_eq!(blob.mode, Some(0o100644));

    let barrier = Barrier::new(2);
    std::thread::scope(|s| {
        let bad = s.spawn(|| {
            observed::observe(root, || {
                observed::set_io_hook(|p, op| deny(op == Operation::Read && p.ends_with("lib.rs")));
                barrier.wait();
                build()
            })
        });
        let good = observed::observe(root, || {
            barrier.wait();
            build()
        });
        let err = bad.join().unwrap().err().unwrap();
        assert_eq!(err.source.kind(), io::ErrorKind::PermissionDenied);
        assert_eq!(err.path, file);
        assert!(good.is_ok());
    });
    let err = observed::observe(root, || {
        observed::set_io_hook(|p, op| deny(op == Operation::Entry && p.ends_with("specs")));
        build()
    })
    .err()
    .unwrap();
    assert_eq!(err.path, Path::new("specs"));
    assert_eq!(err.source.kind(), io::ErrorKind::PermissionDenied);
    fs::write(root.join("vibe.toml"), "").unwrap();
    assert!(observed::observe(root, build).is_err());
}
