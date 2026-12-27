#![deny(unsafe_code)]
//! Archive extraction: plain entries, refusals and symbolic links.

use super::*;
use std::fs::OpenOptions;
use std::io::Write;
use zip::write::SimpleFileOptions;

fn empty(dir: &tempfile::TempDir, name: &str) -> PathBuf {
    let path = dir.path().join(name);
    fs::create_dir_all(&path).unwrap();
    path
}
fn zip_with(entries: &[(&str, &[u8])]) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("payload.zip");
    let mut zip = zip::ZipWriter::new(File::create(&path).unwrap());
    for (name, bytes) in entries {
        if name.ends_with('/') && bytes.is_empty() {
            zip.add_directory(*name, SimpleFileOptions::default())
                .unwrap();
            continue;
        }
        zip.start_file(*name, SimpleFileOptions::default().unix_permissions(0o755))
            .unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap();
    (dir, path)
}

#[test]
fn zip_payload_root_is_selected() {
    let (dir, archive) = zip_with(&[("app/bin/tool", b"tool"), ("app/README", b"r")]);
    assert!(
        extract(
            &archive,
            ArchiveFormat::Zip,
            None,
            &dir.path().join("missing")
        )
        .is_err()
    );
    let destination = empty(&dir, "out");
    extract(
        &archive,
        ArchiveFormat::Zip,
        Some(Path::new("app")),
        &destination,
    )
    .unwrap();
    assert_eq!(fs::read(destination.join("bin/tool")).unwrap(), b"tool");
    assert!(!dir.path().join("out.unpack").exists());
}

#[test]
fn unsafe_entries_are_refused() {
    for entries in [
        vec![("../escape", b"x".as_slice())],
        vec![("a/CON", b"x".as_slice())],
        vec![
            ("Bin/tool", b"x".as_slice()),
            ("bin/other", b"y".as_slice()),
        ],
        vec![("c:/x", b"x".as_slice())],
    ] {
        let (dir, archive) = zip_with(&entries);
        let destination = empty(&dir, "out");
        assert!(
            extract(&archive, ArchiveFormat::Zip, None, &destination).is_err(),
            "{entries:?}"
        );
        assert!(destination.read_dir().unwrap().next().is_none());
    }
}

#[test]
fn tar_gz_links_are_refused_and_files_extract() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("payload.tar.gz");
    let encoder =
        flate2::write::GzEncoder::new(File::create(&path).unwrap(), flate2::Compression::fast());
    let mut tar = tar::Builder::new(encoder);
    let mut header = tar::Header::new_gnu();
    header.set_size(4);
    header.set_mode(0o755);
    header.set_cksum();
    tar.append_data(&mut header, "bin/tool", b"tool".as_slice())
        .unwrap();
    tar.into_inner().unwrap().finish().unwrap();
    let destination = empty(&dir, "out");
    extract(&path, ArchiveFormat::TarGz, None, &destination).unwrap();
    assert_eq!(fs::read(destination.join("bin/tool")).unwrap(), b"tool");

    let linked = dir.path().join("link.tar.gz");
    let encoder =
        flate2::write::GzEncoder::new(File::create(&linked).unwrap(), flate2::Compression::fast());
    let mut tar = tar::Builder::new(encoder);
    let mut header = tar::Header::new_gnu();
    header.set_entry_type(tar::EntryType::Symlink);
    header.set_size(0);
    header.set_cksum();
    tar.append_link(&mut header, "bin/evil", "/etc/passwd")
        .unwrap();
    tar.into_inner().unwrap().finish().unwrap();
    assert!(extract(&linked, ArchiveFormat::TarGz, None, &empty(&dir, "out2")).is_err());

    // A PAX global header, as GitHub's tarballs carry, is metadata and
    // never refused as a special entry.
    let pax = dir.path().join("pax.tar.gz");
    let encoder =
        flate2::write::GzEncoder::new(File::create(&pax).unwrap(), flate2::Compression::fast());
    let mut tar = tar::Builder::new(encoder);
    let mut header = tar::Header::new_ustar();
    header.set_entry_type(tar::EntryType::XGlobalHeader);
    header.set_size(20);
    header.set_cksum();
    tar.append_data(
        &mut header,
        "pax_global_header",
        b"52 comment=abcdef12\n".as_slice(),
    )
    .unwrap();
    let mut header = tar::Header::new_gnu();
    header.set_size(4);
    header.set_mode(0o644);
    header.set_cksum();
    tar.append_data(&mut header, "repo-1.0/README", b"read".as_slice())
        .unwrap();
    tar.into_inner().unwrap().finish().unwrap();
    let out3 = empty(&dir, "out3");
    extract(&pax, ArchiveFormat::TarGz, None, &out3).unwrap();
    assert_eq!(fs::read(out3.join("repo-1.0/README")).unwrap(), b"read");
}

/// One tar.gz entry: a file with contents, or a symbolic link.
enum Entry<'a> {
    File(&'a str, &'a [u8]),
    Link(&'a str, &'a str),
}

fn tar_with(dir: &Path, entries: &[Entry<'_>]) -> PathBuf {
    let path = dir.join(format!("payload-{}.tar.gz", entries.len()));
    let encoder =
        flate2::write::GzEncoder::new(File::create(&path).unwrap(), flate2::Compression::fast());
    let mut tar = tar::Builder::new(encoder);
    for entry in entries {
        let mut header = tar::Header::new_gnu();
        match entry {
            Entry::File(name, bytes) => {
                header.set_size(bytes.len() as u64);
                header.set_mode(0o755);
                header.set_cksum();
                tar.append_data(&mut header, name, *bytes).unwrap();
            }
            Entry::Link(name, target) => {
                header.set_entry_type(tar::EntryType::Symlink);
                header.set_size(0);
                header.set_cksum();
                tar.append_link(&mut header, name, target).unwrap();
            }
        }
    }
    tar.into_inner().unwrap().finish().unwrap();
    path
}

/// The Node.js shape: `bin/npm -> ../lib/node_modules/npm/bin/npm-cli.js`.
fn node_like(dir: &Path) -> PathBuf {
    tar_with(
        dir,
        &[
            Entry::File("node-v1/bin/node", b"node"),
            Entry::File("node-v1/lib/node_modules/npm/bin/npm-cli.js", b"npm"),
            Entry::Link("node-v1/bin/npm", "../lib/node_modules/npm/bin/npm-cli.js"),
            Entry::Link("node-v1/bin/npm-again", "./npm"),
            Entry::Link("node-v1/share", "lib/node_modules"),
            // Links outside the selected root must also be refused.
            Entry::Link("elsewhere", "/etc/passwd"),
        ],
    )
}

#[test]
fn both_modes_refuse_links_even_outside_selected_payload() {
    for mode in [LinkMode::Symlink, LinkMode::Copy] {
        let dir = tempfile::tempdir().unwrap();
        let archive = node_like(dir.path());
        let out = empty(&dir, "out");
        assert!(
            extract_with(
                &archive,
                ArchiveFormat::TarGz,
                Some(Path::new("node-v1")),
                &out,
                mode
            )
            .is_err()
        );
        assert!(out.read_dir().unwrap().next().is_none());
        let archive = tar_with(
            dir.path(),
            &[Entry::File("p/f", b"f"), Entry::Link("outside", "p/f")],
        );
        assert!(
            extract_with(
                &archive,
                ArchiveFormat::TarGz,
                Some(Path::new("p")),
                &out,
                mode
            )
            .is_err()
        );
    }
}

#[test]
#[specmark::spec(verifies = "spec://org.vibevm.core/vibevm/common/PROP-059#installer-separation")]
fn links_that_could_leave_or_write_through_the_payload_are_refused() {
    let cases: &[(&str, &[Entry<'_>])] = &[
        (
            "internal",
            &[Entry::File("p/f", b"f"), Entry::Link("p/a", "f")],
        ),
        (
            "absolute",
            &[Entry::File("p/f", b"f"), Entry::Link("p/a", "/etc/passwd")],
        ),
        (
            "escape",
            &[Entry::File("p/f", b"f"), Entry::Link("p/a", "../../f")],
        ),
        (
            "dangling",
            &[Entry::File("p/f", b"f"), Entry::Link("p/a", "missing")],
        ),
        ("chain", &[Entry::Link("p/a", "b"), Entry::Link("p/b", "a")]),
        (
            "parent",
            &[Entry::Link("p/a", "sub"), Entry::File("p/a/f", b"f")],
        ),
    ];
    for mode in [LinkMode::Symlink, LinkMode::Copy] {
        for (label, entries) in cases {
            let dir = tempfile::tempdir().unwrap();
            let archive = tar_with(dir.path(), entries);
            let out = empty(&dir, "out");
            let error = extract_with(
                &archive,
                ArchiveFormat::TarGz,
                Some(Path::new("p")),
                &out,
                mode,
            )
            .expect_err(label);
            assert!(
                matches!(error, InstallerError::Archive { .. })
                    && error.to_string().contains("link `p/"),
                "{label}: {error}"
            );
            assert!(out.read_dir().unwrap().next().is_none(), "{label}");
            assert!(!dir.path().join("out.unpack").exists(), "{label}");
        }
    }
}

#[test]
#[cfg(unix)]
fn zip_symlinks_are_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("links.zip");
    let mut zip = zip::ZipWriter::new(File::create(&path).unwrap());
    zip.start_file("app/lib/tool.js", SimpleFileOptions::default())
        .unwrap();
    zip.write_all(b"tool").unwrap();
    zip.add_symlink(
        "app/bin/tool",
        "../lib/tool.js",
        SimpleFileOptions::default(),
    )
    .unwrap();
    zip.add_symlink(
        "app/bin/evil",
        "../../../etc/passwd",
        SimpleFileOptions::default(),
    )
    .unwrap();
    zip.finish().unwrap();
    let out = empty(&dir, "out");
    let error = extract_with(
        &path,
        ArchiveFormat::Zip,
        Some(Path::new("app")),
        &out,
        LinkMode::Symlink,
    )
    .unwrap_err();
    assert!(error.to_string().contains("app/bin/tool"), "{error}");

    let path = dir.path().join("good.zip");
    let mut zip = zip::ZipWriter::new(File::create(&path).unwrap());
    zip.start_file("app/lib/tool.js", SimpleFileOptions::default())
        .unwrap();
    zip.write_all(b"tool").unwrap();
    zip.add_symlink(
        "app/bin/tool",
        "../lib/tool.js",
        SimpleFileOptions::default(),
    )
    .unwrap();
    zip.finish().unwrap();
    for mode in [LinkMode::Symlink, LinkMode::Copy] {
        assert!(
            extract_with(
                &path,
                ArchiveFormat::Zip,
                Some(Path::new("app")),
                &out,
                mode
            )
            .is_err()
        );
        assert!(out.read_dir().unwrap().next().is_none());
    }
}

#[test]
fn zip_exact_budgets_and_one_over() {
    let (dir, archive) = zip_with(&[("a", b"1234"), ("b", b"5678")]);
    let exact = Limits {
        input: fs::metadata(&archive).unwrap().len(),
        expanded: 8,
        member: 4,
        entries: 2,
    };
    for limits in [
        Limits {
            input: exact.input - 1,
            ..exact
        },
        Limits {
            expanded: 7,
            ..exact
        },
        Limits { member: 3, ..exact },
        Limits {
            entries: 1,
            ..exact
        },
    ] {
        assert!(
            extract_bounded(
                &archive,
                ArchiveFormat::Zip,
                None,
                &empty(&dir, "out"),
                limits
            )
            .is_err()
        );
        assert!(empty(&dir, "out").read_dir().unwrap().next().is_none());
    }
    extract_bounded(
        &archive,
        ArchiveFormat::Zip,
        None,
        &empty(&dir, "out"),
        exact,
    )
    .unwrap();
}

#[test]
fn tar_exact_budgets_and_trailing_gzip_member() {
    let dir = tempfile::tempdir().unwrap();
    let archive = tar_with(
        dir.path(),
        &[Entry::File("a", b"1234"), Entry::File("b", b"5678")],
    );
    let bytes = fs::read(&archive).unwrap();
    let expanded = io::copy(
        &mut flate2::read::MultiGzDecoder::new(bytes.as_slice()),
        &mut io::sink(),
    )
    .unwrap();
    let exact = Limits {
        input: bytes.len() as u64,
        expanded,
        member: 4,
        entries: 2,
    };
    for limits in [
        Limits {
            input: exact.input - 1,
            ..exact
        },
        Limits {
            expanded: expanded - 1,
            ..exact
        },
        Limits { member: 3, ..exact },
        Limits {
            entries: 1,
            ..exact
        },
    ] {
        assert!(
            extract_bounded(
                &archive,
                ArchiveFormat::TarGz,
                None,
                &empty(&dir, "out"),
                limits
            )
            .is_err()
        );
        assert!(empty(&dir, "out").read_dir().unwrap().next().is_none());
    }
    extract_bounded(
        &archive,
        ArchiveFormat::TarGz,
        None,
        &empty(&dir, "out"),
        exact,
    )
    .unwrap();
    let file = OpenOptions::new().append(true).open(&archive).unwrap();
    let mut gzip = flate2::write::GzEncoder::new(file, flate2::Compression::fast());
    gzip.write_all(b"x").unwrap();
    gzip.finish().unwrap();
    assert!(
        extract_bounded(
            &archive,
            ArchiveFormat::TarGz,
            None,
            &empty(&dir, "out2"),
            Limits {
                input: u64::MAX - 1,
                ..exact
            }
        )
        .is_err()
    );
}

#[test]
fn raw_paths_and_identity_conflicts_are_refused() {
    for name in [
        "/a",
        "../a",
        "a//b",
        "a/./b",
        "a/",
        "C:a",
        "C:/a",
        "\\server/a",
        "a\\b",
        "a/NUL",
        "",
    ] {
        assert!(portable_path(name).is_err(), "{name:?}");
    }
    for names in [
        ["a", "a/b"],
        ["a/b", "a"],
        ["É/a", "E\u{301}/b"],
        ["A/a", "a/b"],
    ] {
        let (dir, archive) = zip_with(&[(names[0], b"a"), (names[1], b"b")]);
        assert!(extract(&archive, ArchiveFormat::Zip, None, &empty(&dir, "out")).is_err());
    }
}

#[test]
#[cfg(unix)]
fn refuses_destination_links_and_leaves_foreign_stage_untouched() {
    let (dir, archive) = zip_with(&[("a", b"a")]);
    let foreign = dir.path().join("out.unpack");
    fs::create_dir(&foreign).unwrap();
    fs::write(foreign.join("sentinel"), b"keep").unwrap();
    std::os::unix::fs::symlink(&foreign, dir.path().join("alias")).unwrap();
    for out in [dir.path().join("alias"), dir.path().join("alias/out")] {
        assert!(extract(&archive, ArchiveFormat::Zip, None, &out).is_err());
    }
    extract(&archive, ArchiveFormat::Zip, None, &empty(&dir, "out")).unwrap();
    assert_eq!(fs::read(foreign.join("sentinel")).unwrap(), b"keep");
}

#[test]
fn directories_count_toward_zip_entry_budget_and_cannot_hold_bytes() {
    let (dir, archive) = zip_with(&[("dir/", b""), ("dir/f", b"f")]);
    let limits = Limits {
        entries: 1,
        ..Limits::default()
    };
    assert!(
        extract_bounded(
            &archive,
            ArchiveFormat::Zip,
            None,
            &empty(&dir, "out"),
            limits
        )
        .is_err()
    );
    extract_bounded(
        &archive,
        ArchiveFormat::Zip,
        None,
        &empty(&dir, "out"),
        Limits {
            entries: 2,
            ..limits
        },
    )
    .unwrap();
    let (dir, archive) = zip_with(&[("dir/", b"bad"), ("f", b"f")]);
    assert!(extract(&archive, ArchiveFormat::Zip, None, &empty(&dir, "out")).is_err());
}

#[test]
fn zip_special_types_and_invalid_utf8_are_refused() {
    for mode in [0o020644_u32, 0o040644, 0o120777] {
        let (dir, archive) = zip_with(&[("f", b"f")]);
        let mut bytes = fs::read(&archive).unwrap();
        let offset = bytes.windows(4).position(|w| w == b"PK\x01\x02").unwrap();
        bytes[offset + 38..offset + 42].copy_from_slice(&(mode << 16).to_le_bytes());
        fs::write(&archive, bytes).unwrap();
        assert!(extract(&archive, ArchiveFormat::Zip, None, &empty(&dir, "out")).is_err());
    }
    let (dir, archive) = zip_with(&[("f", b"f")]);
    let mut bytes = fs::read(&archive).unwrap();
    let offset = bytes.windows(4).position(|w| w == b"PK\x01\x02").unwrap();
    bytes[30] = 0xff;
    bytes[offset + 46] = 0xff;
    fs::write(&archive, bytes).unwrap();
    assert!(extract(&archive, ArchiveFormat::Zip, None, &empty(&dir, "out")).is_err());
}

#[test]
fn tar_hardlinks_and_special_entries_are_refused_in_both_modes() {
    for kind in [
        tar::EntryType::Link,
        tar::EntryType::Fifo,
        tar::EntryType::Char,
    ] {
        let dir = tempfile::tempdir().unwrap();
        let archive = dir.path().join("payload.tgz");
        let encoder = flate2::write::GzEncoder::new(
            File::create(&archive).unwrap(),
            flate2::Compression::fast(),
        );
        let mut tar = tar::Builder::new(encoder);
        let mut header = tar::Header::new_gnu();
        header.set_entry_type(kind);
        header.set_size(0);
        header.set_cksum();
        tar.append_data(&mut header, "bad", io::empty()).unwrap();
        tar.into_inner().unwrap().finish().unwrap();
        for mode in [LinkMode::Symlink, LinkMode::Copy] {
            assert!(
                extract_with(
                    &archive,
                    ArchiveFormat::TarGz,
                    None,
                    &empty(&dir, "out"),
                    mode
                )
                .is_err()
            );
        }
    }
}

#[test]
fn invalid_roots_and_short_or_long_streams_never_publish() {
    let (dir, archive) = zip_with(&[("app/tool", &[0; 65536])]);
    let out = empty(&dir, "out");
    for path in ["../app", "app/.", "/app", "app//tool", "app/tool"] {
        let root = Some(Path::new(path));
        assert!(extract(&archive, ArchiveFormat::Zip, root, &out).is_err());
        assert!(out.read_dir().unwrap().next().is_none());
    }
    let tree = vibe_safefs::Project::open(dir.path()).unwrap();
    for declared in [1, 3] {
        let mut input = &b"ab"[..];
        assert!(write_file(&mut input, &tree, Path::new("bad"), declared, None, 3).is_err());
        assert!(!dir.path().join("bad").exists());
    }
    extract(&archive, ArchiveFormat::Zip, None, &out).unwrap();
    let tool = out.join("app/tool");
    assert_eq!(fs::read(&tool).unwrap(), vec![0; 65536]);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_ne!(fs::metadata(tool).unwrap().permissions().mode() & 0o111, 0);
    }
}
