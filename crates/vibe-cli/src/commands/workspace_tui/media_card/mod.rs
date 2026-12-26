#![deny(unsafe_code)]
use std::{ffi::OsStr, process::Command};

fn local_with(mut present: impl FnMut(&str) -> bool) -> bool {
    !["SSH_CONNECTION", "SSH_TTY", "SSH_CLIENT"]
        .into_iter()
        .any(&mut present)
}

pub(super) fn local() -> bool {
    local_with(|key| std::env::var_os(key).is_some_and(|s| !s.is_empty()))
}

pub(super) fn refusal(ru: bool) -> &'static str {
    if ru {
        "Запуск приложений через SSH недоступен."
    } else {
        "Opening external apps is unavailable over SSH."
    }
}

pub(super) fn open_default(target: &OsStr) -> std::io::Result<()> {
    if !local() {
        return Err(std::io::ErrorKind::PermissionDenied.into());
    }
    let opener = if cfg!(windows) {
        "explorer.exe"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    let mut child = Command::new(opener).arg(target).spawn()?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[test]
fn ssh_gate_checks_each_marker_without_spawning() {
    assert!(local_with(|_| false));
    for key in ["SSH_CLIENT", "SSH_TTY", "SSH_CONNECTION"] {
        assert!(!local_with(|name| name == key));
    }
    assert_ne!(refusal(true), refusal(false));
}
