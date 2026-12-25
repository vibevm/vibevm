#![deny(unsafe_code)]
use std::{
    fs,
    io::Read,
    path::{Component, Path, PathBuf},
};
#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    Open,
    Text,
    Reveal,
}
use Action::*;
fn resolve(path: &Path, root: &Path) -> Option<PathBuf> {
    let canon_root = root.canonicalize().ok()?;
    let mut pending = path
        .strip_prefix(&canon_root)
        .or_else(|_| path.strip_prefix(root))
        .ok()?
        .to_owned();
    let root = canon_root;
    for _ in 0..=32 {
        let mut p = root.clone();
        let mut parts = pending.components();
        loop {
            match parts.next() {
                None => return p.canonicalize().ok().filter(|x| x.starts_with(&root)),
                Some(Component::Normal(c)) => p.push(c),
                Some(Component::CurDir) => continue,
                Some(Component::ParentDir) if p != root => {
                    p.pop();
                    continue;
                }
                _ => return None,
            }
            if p.symlink_metadata().ok()?.is_symlink() {
                let target = fs::read_link(&p).ok()?;
                pending = p
                    .parent()?
                    .join(target)
                    .strip_prefix(&root)
                    .ok()?
                    .join(parts.as_path());
                break;
            }
        }
    }
    None
}
fn ext(p: &Path) -> String {
    let name = p.file_name().unwrap_or_default().to_string_lossy();
    let base = name.split(':').next().unwrap().trim_end_matches([' ', '.']);
    Path::new(base)
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase()
}
fn listed(x: &str, list: &str) -> bool {
    list.split_whitespace().any(|e| x == e)
}
pub fn inspect(path: &Path, root: &Path) -> Action {
    let Some(p) = resolve(path, root) else {
        return Reveal;
    };
    let Ok(meta) = p.symlink_metadata() else {
        return Reveal;
    };
    let exts = [ext(path), ext(&p)];
    if exts.iter().any(|e|listed(e,"app pkg workflow bundle zip tar gz bz2 xz tgz zst 7z rar vsix nupkg iso dmg jar cab apk")){return Reveal}
    if meta.is_dir() {
        return Open;
    }
    if !meta.is_file() {
        return Reveal;
    }
    let mut opt = fs::OpenOptions::new();
    opt.read(true);
    #[cfg(unix)]
    {
        use nix::libc;
        use std::os::unix::fs::OpenOptionsExt;
        opt.custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW);
    }
    let mut bytes = Vec::new();
    if opt
        .open(&p)
        .and_then(|f| f.take(4096).read_to_end(&mut bytes))
        .is_err()
    {
        return Reveal;
    }
    let b = bytes.as_slice();
    if [
        b"MZ".as_slice(),
        b"\x7fELF",
        b"PK\x03\x04",
        b"Rar!",
        b"7z\xbc\xaf",
        b"\x1f\x8b",
        b"\xfe\xed\xfa\xce",
        b"\xfe\xed\xfa\xcf",
        b"\xce\xfa\xed\xfe",
        b"\xcf\xfa\xed\xfe",
        b"\xca\xfe\xba\xbe",
        b"\xbe\xba\xfe\xca",
    ]
    .iter()
    .any(|m| b.starts_with(m))
        || b.get(257..262) == Some(b"ustar")
    {
        return Reveal;
    }
    #[cfg(unix)]
    let executable = {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o111 != 0
    };
    #[cfg(not(unix))]
    let executable = false;
    let pathext = std::env::var("PATHEXT").unwrap_or_default();
    if executable||b.starts_with(b"#!")||exts.iter().any(|e|listed(e,"cmd theme themepack deskthemepack pyz msu exe bat ps1 psd1 psm1 com msi msp scr sh bash zsh fish py rb pl js jse vbs vbe wsf wsh hta reg lnk url inf cpl dll scf desktop command action gadget application pif chm appref-ms library-ms search-ms")||pathext.split(';').any(|x|!x.is_empty()&&x.trim_start_matches('.').eq_ignore_ascii_case(e))){if b.starts_with(&[255,254])||b.starts_with(&[254,255])||(!b.contains(&0)&&std::str::from_utf8(b).is_ok()){Text}else{Reveal}}else{Open}
}
#[test]
fn fixtures() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    for (name, data, want) in [
        ("a.cmd", "rem test", Text),
        ("b.theme", "[theme]", Text),
        ("x.pdf", "%PDF", Open),
        ("x.cmd", "MZ", Reveal),
        ("y.theme", "a\0", Reveal),
    ] {
        let p = root.join(name);
        fs::write(&p, data).unwrap();
        assert_eq!(inspect(&p, &root), want)
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::symlink;
        let p = root.join("loop");
        symlink("loop", &p).unwrap();
        assert_eq!(inspect(&p, &root), Reveal);
        symlink("../outside", root.join("out")).unwrap();
        assert_eq!(inspect(&root.join("out"), &root), Reveal)
    }
}

#[test]
fn noncanonical_root_keeps_resolution_confined() {
    let dir = tempfile::tempdir().unwrap();
    let repo = dir.path().join("repo");
    fs::create_dir(&repo).unwrap();
    let sibling = dir.path().join("sibling");
    fs::create_dir(&sibling).unwrap();
    let root = sibling.join("..").join("repo");
    let file = root.join("test.rs");
    fs::write(&file, "").unwrap();
    assert_eq!(resolve(&file, &root), Some(file.canonicalize().unwrap()));
    fs::write(dir.path().join("outside"), "").unwrap();
    assert_eq!(resolve(&root.join("../outside"), &root), None);
    #[cfg(unix)]
    {
        let link = root.join("link");
        std::os::unix::fs::symlink("../outside", &link).unwrap();
        assert_eq!(resolve(&link, &root), None);
    }
}
