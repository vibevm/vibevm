#![deny(unsafe_code)]
use super::*;

pub(super) fn shell_path(name: &str) -> Option<String> {
    let path = Path::new(name);
    if name.trim().is_empty()
        || name.chars().any(char::is_control)
        || (!path.is_absolute() && path.file_name()? != path.as_os_str())
    {
        return None;
    }
    let file = if cfg!(windows) && !name.to_ascii_lowercase().ends_with(".exe") {
        format!("{name}.exe")
    } else {
        name.to_owned()
    };
    let executable = |p: &Path| {
        let Ok(m) = p.metadata() else { return false };
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if m.permissions().mode() & 0o111 == 0 {
                return false;
            }
        }
        m.is_file()
    };
    if path.is_absolute() {
        return executable(Path::new(&file)).then_some(file);
    }
    std::env::split_paths(&std::env::var_os("PATH")?)
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join(&file))
        .find(|p| executable(p))?
        .into_os_string()
        .into_string()
        .ok()
}
#[test]
fn shell_paths_require_executables() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("custom");
    std::fs::write(&file, "text").unwrap();
    for bad in [
        "",
        "bad\0name",
        "../sh",
        "./sh",
        dir.path().to_str().unwrap(),
        file.to_str().unwrap(),
    ] {
        assert_eq!(shell_path(bad), None);
    }
    assert!(shell_path(std::env::current_exe().unwrap().to_str().unwrap()).is_some());
    #[cfg(unix)]
    assert!(shell_path("env").is_some());
}
