use super::{viewer_archive::*, viewer_find::*, *};
use std::io::Write;
fn key(code: K) -> KeyEvent {
    KeyEvent::new(
        code,
        ratatui_crossterm::crossterm::event::KeyModifiers::NONE,
    )
}
#[test]
fn archive_vfs_browses_zip_and_targz_and_refuses_traversal_and_symlink_dest() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let name = "docs/readme.md";
    let data = b"hello archive";
    for suffix in ["zip", "tar.gz", "bad.zip"] {
        let path = tmp.path().join(format!("test.{suffix}"));
        let file = fs::File::create(&path)?;
        if suffix.ends_with("zip") {
            let mut z = zip::ZipWriter::new(file);
            let entry = if suffix == "zip" {
                name
            } else {
                "../escape.txt"
            };
            z.start_file(entry, zip::write::SimpleFileOptions::default())?;
            z.write_all(data)?;
            z.finish()?;
        } else {
            let mut tar =
                tar::Builder::new(flate2::write::GzEncoder::new(file, Default::default()));
            let mut header = tar::Header::new_gnu();
            header.set_size(data.len() as u64);
            tar.append_data(&mut header, name, &data[..])?;
            tar.into_inner()?.finish()?;
        }
        if suffix == "bad.zip" {
            assert!(ArchiveBrowser::open(&path).is_err());
            continue;
        }
        let mut a = ArchiveBrowser::open(&path)?;
        let out = tempfile::tempdir_in(tmp.path())?;
        let dest = out.path();
        for k in [K::Down, K::Enter, K::Down] {
            a.handle_key(key(k), dest);
        }
        assert!(
            matches!(a.handle_key(key(K::F(3)), dest), ArchiveOutcome::Preview(v) if v.text=="hello archive")
        );
        a.extract_selected(dest)?;
        assert_eq!(fs::read(dest.join(name))?, data);
        assert!(a.extract_selected(dest).is_err());
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(dest, tmp.path().join("docs"))?;
            assert!(a.extract_selected(tmp.path()).is_err());
            assert!(!dest.join("readme.md").exists());
            fs::remove_file(tmp.path().join("docs"))?;
        }
    }
    Ok(())
}
#[test]
fn find_panelize_and_cancel() -> Result<()> {
    use std::time::{Duration, Instant};
    let root = tempfile::tempdir()?;
    let path = root.path().join("one.rs");
    fs::write(&path, "no\nNEEDLE")?;
    fs::write(root.path().join("skip.md"), "needle")?;
    fs::write(root.path().join("skip.rs"), "no")?;
    #[cfg(unix)]
    std::os::unix::fs::symlink(root.path(), root.path().join("loop"))?;
    let mut m = FindFileModal::new(root.path().to_owned());
    for c in ".rs\tneedle".chars() {
        m.handle_key(key(if c == '\t' { K::Tab } else { K::Char(c) }));
    }
    m.handle_key(key(K::Enter));
    let start = Instant::now();
    while m.running() {
        assert!(start.elapsed() < Duration::from_secs(5));
        m.tick();
        std::thread::yield_now();
    }
    assert!(matches!(m.handle_key(key(K::F(4))), FindOutcome::Edit(p,Some(2)) if p==path));
    assert!(matches!(m.handle_key(key(K::F(5))), FindOutcome::Panelize(v) if v==[path]));
    m.handle_key(key(K::F(7)));
    assert!(m.running());
    assert!(matches!(m.handle_key(key(K::Esc)), FindOutcome::Close));
    assert!(!m.running());
    Ok(())
}
