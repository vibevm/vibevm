#![deny(unsafe_code)]
use crate::harness::{Snapshot, snapshot};
use serde_json::json;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

pub const HOMES: [&str; 7] = [
    ".claude",
    ".codex",
    ".hermes",
    ".config/opencode",
    ".qwen",
    ".pi",
    ".agy",
];
pub type Holders = BTreeMap<PathBuf, BTreeSet<(u32, String)>>;

/// Inaccessible or vanished descriptors grant no exemptions.
pub fn holders(home: &Path) -> io::Result<Holders> {
    let mut open = Holders::new();
    for entry in fs::read_dir("/proc")?.flatten() {
        let Ok(pid) = entry.file_name().to_string_lossy().parse::<u32>() else {
            continue;
        };
        let Ok(comm) = fs::read_to_string(entry.path().join("comm")) else {
            continue;
        };
        let Ok(fds) = fs::read_dir(entry.path().join("fd")) else {
            continue;
        };
        for fd in fds.flatten() {
            let Ok(path) = fs::read_link(fd.path()) else {
                continue;
            };
            let Ok(rel) = path.strip_prefix(home) else {
                continue;
            };
            if HOMES.iter().any(|root| rel.starts_with(root)) && path.is_file() {
                open.entry(rel.to_owned())
                    .or_default()
                    .insert((pid, comm.trim().into()));
            }
        }
    }
    Ok(open)
}
#[derive(Default, Debug)]
pub struct Changes {
    pub external: BTreeSet<PathBuf>,
    pub unexpected: BTreeSet<PathBuf>,
}
pub fn classify(
    open: &Holders,
    control: &Snapshot,
    before: &Snapshot,
    after: &Snapshot,
) -> Changes {
    let mut diff = Changes::default();
    for p in before.keys().chain(after.keys()) {
        if before.get(p) == after.get(p) {
            continue;
        }
        if open.contains_key(p)
            && control.contains_key(p)
            && before.contains_key(p)
            && after.contains_key(p)
            && control.get(p) != before.get(p)
        {
            diff.external.insert(p.clone());
        } else {
            diff.unexpected.insert(p.clone());
        }
    }
    diff
}
/// Two fixed windows. Start the suite only after ready; overruns invalidate the check.
pub fn monitor(home: &Path, interval: Duration) -> io::Result<()> {
    use std::io::Write;
    let open = holders(home)?;
    println!("{}", json!({"open":open}));
    std::io::stdout().flush()?;
    let control = snapshot(home)?;
    std::thread::sleep(interval);
    let before = snapshot(home)?;
    let start = Instant::now();
    println!("{}", json!({"ready":true,"entries":before.len()}));
    std::io::stdout().flush()?;
    let mut line = String::new();
    std::io::stdin().read_line(&mut line)?;
    let elapsed = start.elapsed();
    std::thread::sleep(interval.saturating_sub(elapsed));
    let after = snapshot(home)?;
    let changes = classify(&open, &control, &before, &after);
    let valid = line.trim() == "done" && elapsed <= interval && changes.unexpected.is_empty();
    println!(
        "{}",
        json!({"external":changes.external,"unexpected":changes.unexpected,"entries":after.len(),"interval_s":interval.as_secs(),"suite_ms":elapsed.as_millis(),"passed":valid})
    );
    if !valid {
        return Err(io::Error::other("coexistence failed"));
    }
    Ok(())
}
