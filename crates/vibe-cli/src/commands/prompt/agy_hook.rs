//! Agy SessionStart subprocess: stdout is exclusively the hook response.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-076#SYS-AGY");
use anyhow::{Result, ensure};
use std::{
    fs,
    io::{self, Read, Write},
    path::Path,
};
use vibe_workspace::system_prompt::agy::build_agy_hook_stdout;

pub(crate) fn read_lane(path: &Path) -> Result<String> {
    const MAX: u64 = 16 * 1024 * 1024;
    ensure!(fs::metadata(path)?.is_file(), "lane must be a regular file");
    let file = fs::File::open(path)?;
    let meta = file.metadata()?;
    ensure!(
        meta.is_file() && meta.len() <= MAX,
        "expected a regular lane file of at most 16 MiB"
    );
    let mut bytes = String::new();
    file.take(MAX + 1).read_to_string(&mut bytes)?;
    ensure!(bytes.len() as u64 <= MAX, "lane exceeds 16 MiB");
    Ok(bytes)
}
pub(super) fn run(path: &Path) -> Result<()> {
    let lane = read_lane(path)?;
    let mut stdin = String::new();
    io::stdin().read_to_string(&mut stdin)?;
    io::stdout()
        .lock()
        .write_all(build_agy_hook_stdout(&stdin, &lane)?.as_bytes())?;
    Ok(())
}
