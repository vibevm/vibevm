#![deny(unsafe_code)]
use super::*;
use std::fs;
#[test]
fn edit_and_reset() -> io::Result<()> {
    let d = tempfile::tempdir()?;
    let p = d.path().join("settings.toml");
    let open = || LayerFile::open(p.clone(), d.path().join("pending"));
    let mut l = open()?;
    assert!(!p.exists());
    l.set("theme", "dark".into())?;
    assert!(p.exists());
    let src = "\u{feff}[agents]\r\n# test\r\n  terminalFontSize = 12 # font\r\nunknown = 1";
    fs::write(&p, src)?;
    l.poll()?;
    let old = patch::read(&p)?;
    l.set("terminalFontSize", 15.into())?;
    assert_eq!(fs::read_to_string(&p)?, src.replace("12", "15"));
    assert!(patch::patch(&p, &old, "agents", &Table::new()).is_err());
    fs::remove_file(&p)?;
    l.poll()?;
    assert_eq!(l.values["terminalFontSize"].as_integer(), Some(15));
    assert!(open()?.values.is_empty());
    Ok(())
}
#[test]
fn malformed() -> io::Result<()> {
    let d = tempfile::tempdir()?;
    let p = d.path().join("settings.toml");
    let text = "[agents]\ntheme = 1\ntheme = 2";
    fs::write(&p, text)?;
    let mut l = LayerFile::open(p.clone(), d.path().join("pending"))?;
    l.set("theme", "dark".into())?;
    assert_eq!(l.status.line, Some(3));
    assert_eq!(fs::read_to_string(&p)?, text);
    assert!(l.set("command", "run".into()).is_err());
    assert!(l.set("shell", "/bin/sh".into()).is_err());
    Ok(())
}
#[cfg(unix)]
#[test]
fn queue_and_links() -> io::Result<()> {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let d = tempfile::tempdir()?;
    let p = d.path().join("settings.toml");
    let open = || LayerFile::open(p.clone(), d.path().join("pending"));
    fs::write(&p, "[agents]\ntheme='light'")?;
    fs::set_permissions(&p, fs::Permissions::from_mode(0o400))?;
    open()?.set("theme", "dark".into())?;
    let mut l = open()?;
    assert_eq!(l.status.pending_count, 1);
    assert_eq!(l.values["theme"].as_str(), Some("dark"));
    fs::set_permissions(&p, fs::Permissions::from_mode(0o640))?;
    l.poll()?;
    assert_eq!(l.status.pending_count, 0);
    assert!(fs::read_to_string(&p)?.contains("dark"));
    assert_eq!(p.metadata()?.permissions().mode() & 0o777, 0o640);
    fs::remove_file(&p)?;
    symlink("missing", &p)?;
    assert!(open()?.status.unsafe_path);
    Ok(())
}
