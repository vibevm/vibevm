#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A04-hooks#transport");
use super::*;
use std::{
    fs::{File, TryLockError},
    io::{Read, Seek, SeekFrom},
    thread,
    time::{Duration, Instant, SystemTime},
};
const MAX: u64 = 8 * 1024 * 1024;
const LOCK_BOUND: Duration = Duration::from_millis(3000);

fn lock_bounded(file: &File, path: &Path) -> io::Result<()> {
    let start = Instant::now();
    let jitter = u64::from(std::process::id() & 3);
    let mut wait_ms = 2u64;
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(()),
            Err(TryLockError::WouldBlock) => {
                let elapsed = start.elapsed();
                if elapsed >= LOCK_BOUND {
                    let err = io::Error::from(TryLockError::WouldBlock);
                    eprintln!(
                        "vibe-agents: hook spool lock timed out: {} ({err})",
                        path.display()
                    );
                    return Err(err);
                }
                let step =
                    Duration::from_millis((wait_ms + jitter).min(10)).min(LOCK_BOUND - elapsed);
                thread::sleep(step);
                wait_ms = (wait_ms * 2).min(8);
            }
            Err(TryLockError::Error(err)) => return Err(err),
        }
    }
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
#[derive(Serialize, Deserialize)]
struct Record {
    at: u64,
    generation: String,
    event: Envelope,
}
fn generation(event: &Envelope) -> String {
    format!("{:x}", Sha256::digest(&event.launch_token))
}
fn rewrite(file: &mut File, tail: &[u8]) -> io::Result<()> {
    file.seek(SeekFrom::Start(0))?;
    file.write_all(tail)?;
    file.set_len(tail.len() as u64)?;
    file.sync_all()
}
// All writers recover an interrupted in-place shift before appending.
fn locked(path: &Path) -> io::Result<File> {
    regular(path)?;
    let mut opts = File::options();
    opts.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts.open(path)?;
    lock_bounded(&file, path)?;
    let pending = path.with_extension("pending");
    regular(&pending)?;
    if pending.try_exists()? {
        if pending.metadata()?.len() > MAX {
            return Err(invalid());
        }
        rewrite(&mut file, &fs::read(&pending)?)?;
        fs::remove_file(pending)?;
    }
    if file.metadata()?.len() > MAX {
        return Err(invalid());
    }
    Ok(file)
}
pub fn append(dir: &Path, event: Envelope) -> io::Result<()> {
    if !event.valid() {
        return Err(invalid());
    }
    private_dir(dir)?;
    let path = dir.join(format!("{:x}.jsonl", Sha256::digest(&event.pane_key)));
    let mut line = serde_json::to_vec(&Record {
        at: now(),
        generation: generation(&event),
        event,
    })?;
    line.push(b'\n');
    let mut f = locked(&path)?;
    let len = f.seek(SeekFrom::End(0))?;
    if len + line.len() as u64 > MAX || line.len() > LIMIT + 512 {
        return Err(invalid());
    }
    if len > 0 {
        f.seek(SeekFrom::End(-1))?;
        let mut last = [0];
        f.read_exact(&mut last)?;
        if last[0] != b'\n' {
            return Err(invalid());
        }
    }
    f.write_all(&line)?;
    f.sync_data()
}
/// A false admission is a stale record; an error keeps the whole prefix for retry.
pub fn drain(
    dir: &Path,
    mut accept: impl FnMut(Envelope) -> io::Result<bool>,
) -> io::Result<usize> {
    if !dir.try_exists()? {
        return Ok(0);
    }
    let lock_path = dir.join("drain.lock");
    regular(&lock_path)?;
    let guard = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&lock_path)?;
    lock_bounded(&guard, &lock_path)?;
    let mut paths = Vec::new();
    for item in fs::read_dir(dir)? {
        let item = item?;
        let p = item.path();
        if p.extension().is_some_and(|s| s == "jsonl") && item.file_type()?.is_file() {
            let m = item.metadata()?;
            if m.len() > 0 || p.with_extension("pending").exists() {
                paths.push((m.modified()?, p))
            }
        }
    }
    paths.sort();
    let mut count = 0;
    for (_, path) in paths.into_iter().take(1024) {
        let mut data = Vec::new();
        locked(&path)?.take(MAX + 1).read_to_end(&mut data)?;
        let Some(end) = data.iter().rposition(|b| *b == b'\n') else {
            continue;
        };
        for line in data[..end].split(|b| *b == b'\n') {
            if line.len() > LIMIT + 512 {
                continue;
            }
            let Ok(mut r) = serde_json::from_slice::<Record>(line) else {
                continue;
            };
            if now().saturating_sub(r.at) > 604800
                || !r.event.valid()
                || generation(&r.event) != r.generation
            {
                continue;
            }
            r.event.is_replay = true;
            if accept(r.event)? {
                count += 1
            }
        }
        let mut file = locked(&path)?;
        let mut current = vec![];
        file.read_to_end(&mut current)?;
        if !current.starts_with(&data) {
            return Err(invalid());
        }
        let pending = path.with_extension("pending");
        let tail = &current[end + 1..];
        atomic(&pending, tail)?;
        rewrite(&mut file, tail)?;
        fs::remove_file(pending)?;
    }
    Ok(count)
}
