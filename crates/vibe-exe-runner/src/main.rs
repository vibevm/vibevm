//! Minimal `std`-only native launcher stub for vibevm.

mod config;
mod exec;
mod sha256;

use std::ffi::{OsStr, OsString};
use std::io::Write;

use config::{SlotState, load_embedded_slot};

fn stub_version() -> &'static str {
    option_env!("CARGO_PKG_VERSION").unwrap_or("0.0.0")
}

fn handle_unpatched(args: &[OsString], stdout: &mut dyn Write, stderr: &mut dyn Write) -> i32 {
    if args.first().map(OsString::as_os_str) == Some(OsStr::new("--version")) {
        let _ = writeln!(stdout, "vibe-exe-runner {}", stub_version());
        return 0;
    }
    let _ = writeln!(
        stderr,
        "vibe-exe-runner: unpatched template stub (pass --version or patch config slot)"
    );
    2
}

fn main() {
    let passthrough: Vec<OsString> = std::env::args_os().skip(1).collect();

    match load_embedded_slot() {
        Ok(SlotState::Unpatched) => {
            let mut stdout = std::io::stdout().lock();
            let mut stderr = std::io::stderr().lock();
            let code = handle_unpatched(&passthrough, &mut stdout, &mut stderr);
            std::process::exit(code);
        }
        Ok(SlotState::Configured(cfg)) => {
            let exe_path = match std::env::current_exe() {
                Ok(path) => path,
                Err(err) => {
                    eprintln!("vibe-exe-runner: failed to resolve current executable: {err}");
                    std::process::exit(126);
                }
            };
            let exe_dir = match exe_path.parent() {
                Some(dir) => dir,
                None => {
                    eprintln!(
                        "vibe-exe-runner: current executable '{}' has no parent directory",
                        exe_path.display()
                    );
                    std::process::exit(126);
                }
            };
            let resolved = cfg.resolve(exe_dir);
            exec::execute(&resolved, &passthrough);
        }
        Err(err) => {
            eprintln!("vibe-exe-runner: {err}");
            std::process::exit(126);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unpatched_version_flag_prints_version() {
        assert_eq!(load_embedded_slot(), Ok(SlotState::Unpatched));

        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let code = handle_unpatched(&[OsString::from("--version")], &mut stdout, &mut stderr);
        assert_eq!(code, 0);
        assert_eq!(
            String::from_utf8(stdout).unwrap(),
            format!("vibe-exe-runner {}\n", stub_version())
        );
        assert!(stderr.is_empty());

        let mut stdout2 = Vec::new();
        let mut stderr2 = Vec::new();
        let code2 = handle_unpatched(&[], &mut stdout2, &mut stderr2);
        assert_eq!(code2, 2);
        assert!(stdout2.is_empty());
        assert!(
            String::from_utf8(stderr2)
                .unwrap()
                .contains("unpatched template stub")
        );
    }
}
