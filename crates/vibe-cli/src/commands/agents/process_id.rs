#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-106-vibevm-agentic#surfaces");
use vibe_agents::{Tier1Agent, hooks::Identity};

#[cfg(not(target_os = "linux"))]
pub fn probe(_: Tier1Agent) -> Option<Identity> {
    None
}

#[cfg(target_os = "linux")]
pub fn probe(provider: Tier1Agent) -> Option<Identity> {
    use std::{fs, io::Read, path::Path};
    fn stat(pid: u32) -> Option<(u32, u64)> {
        let data = fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        let mut fields = data.rsplit_once(')')?.1.split_whitespace();
        // Tail starts at field 3; ppid = 4, starttime = 22.
        Some((fields.nth(1)?.parse().ok()?, fields.nth(17)?.parse().ok()?))
    }
    let (mut pid, mut start) = stat(std::process::id())?;
    for _ in 0..5 {
        let (parent, created) = stat(pid)?;
        if pid <= 1 || created > start {
            return None;
        }
        let mut cmd = Vec::new();
        fs::File::open(format!("/proc/{pid}/cmdline"))
            .ok()?
            .take(4096)
            .read_to_end(&mut cmd)
            .ok()?;
        if stat(pid)? != (parent, created) {
            return None;
        }
        let mut args = cmd.split(|b| *b == 0);
        let image = Path::new(std::str::from_utf8(args.next()?).ok()?)
            .file_name()?
            .to_str()?;
        if !matches!(image, "sh" | "bash" | "zsh" | "dash" | "fish" | "env") {
            let name = if matches!(image, "node" | "bun" | "python3" | "python") {
                Path::new(std::str::from_utf8(args.next()?).ok()?)
                    .file_stem()?
                    .to_str()?
            } else {
                image
            };
            return (Tier1Agent::from_app(name) == Some(provider)).then(|| Identity {
                pid,
                platform: "linux".into(),
                start_time: created.to_string(),
            });
        }
        (pid, start) = (parent, created);
    }
    None
}
