#![deny(unsafe_code)]
use super::*;

#[test]
fn unsafe_files_are_selected_without_opening() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    for (name, data) in [
        ("binary.sh", "#!bash\0"),
        ("program.bin", "\x7fELF"),
        ("bundle.zip", "data"),
    ] {
        let path = root.join(name);
        std::fs::write(&path, data).unwrap();
        for ru in [false, true] {
            let mut p = fixture();
            let st = &mut p.stage;
            st.requests.clear();
            st.ru = ru;
            let mut h = st.hits(false)[0].clone();
            let s = st.sessions.get_mut(&h.target.0).unwrap();
            s.root = root.clone();
            s.cwd = root.clone();
            h.raw = name.into();
            st.link = Some(h.clone());
            st.link_popup = true;
            st.open_hit(h, false);
            assert!(
                matches!(st.requests.pop_front(),Some(Request::Reveal(actual)) if actual == path)
            );
            assert!(st.requests.is_empty() && st.link.is_none() && !st.link_popup);
            assert_eq!(
                st.status,
                if ru {
                    "Файл недоступен для открытия"
                } else {
                    "Cannot open this file"
                }
            );
        }
    }
}

#[cfg(unix)]
#[test]
fn reveal_never_enters_an_escaping_directory() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("work");
    std::fs::create_dir(&root).unwrap();
    std::os::unix::fs::symlink(tmp.path(), root.join("out")).unwrap();
    for name in ["../bad.zip", "out/bad.zip"] {
        assert!(links::reveal_path(&root, &root.join(name)).is_none());
    }
}
