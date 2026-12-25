#![deny(unsafe_code)]
use std::time::{Duration, Instant};
#[cfg(unix)]
use vibe_mux::daemon::unix::Pty;
#[cfg(windows)]
use vibe_mux::daemon::windows::Pty;

#[cfg(unix)]
#[test]
fn idle_reader_wakes_for_output_and_shutdown() {
    use vibe_mux::daemon::Session;
    let (tx, rx) = std::sync::mpsc::channel();
    let worker = std::thread::spawn(move || {
        let mut cmd = std::process::Command::new("/bin/sh");
        cmd.args(["-c", "read line; echo ready-$line; read more"]);
        let mut pty = Pty::spawn(cmd, 80, 24, 100).unwrap();
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(pty.write(b"now\n").unwrap(), 4);
        let start = Instant::now();
        while !pty
            .terminal
            .lock()
            .unwrap()
            .grid()
            .clean_copy()
            .contains("ready-now")
        {
            assert!(start.elapsed() < Duration::from_secs(2));
            std::thread::sleep(Duration::from_millis(5));
        }
        drop(pty);
        tx.send(()).unwrap();
    });
    rx.recv_timeout(Duration::from_secs(4)).unwrap();
    worker.join().unwrap();
}

#[cfg(any(target_os = "linux", target_os = "macos", windows))]
#[test]
fn live_foreground_has_executable_name() {
    #[cfg(unix)]
    let pty = Pty::spawn(std::process::Command::new("/bin/cat"), 80, 24, 100).unwrap();
    #[cfg(windows)]
    let pty = {
        let path = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap())
            .join("System32/cmd.exe");
        Pty::spawn(&path, "cmd.exe /d /q", 80, 24, 100).unwrap()
    };
    let start = Instant::now();
    loop {
        if let Ok(Some(name)) = pty.foreground() {
            assert!(!name.trim().is_empty() && !name.starts_with("PID "));
            #[cfg(unix)]
            assert_eq!(name, "cat");
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(2));
        std::thread::sleep(Duration::from_millis(10));
    }
}
