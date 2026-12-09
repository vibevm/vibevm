//! A preview owns only its bounded text and scroll offset, never the pane cursor.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-TUI-FILES-AND-SHELL");
use anyhow::{Result, ensure};
use std::{fs, io::Read, path::Path, sync::mpsc};

const LIMIT: usize = 64 * 1024;

pub(super) struct Viewer {
    pub text: String,
    pub scroll: u16,
}

impl Viewer {
    pub fn start(path: std::path::PathBuf) -> mpsc::Receiver<Result<Self>> {
        let (tx, rx) = mpsc::sync_channel(1);
        std::thread::spawn(move || {
            let _ = tx.send(Self::read(&path));
        });
        rx
    }

    fn read(path: &Path) -> Result<Self> {
        let meta = fs::symlink_metadata(path)?;
        ensure!(
            meta.is_file() && !vibe_reflink::is_symlink_or_junction(&meta),
            "Preview requires a regular file"
        );
        let mut options = fs::OpenOptions::new();
        options.read(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.custom_flags(libc::O_NONBLOCK | libc::O_NOFOLLOW);
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            options.custom_flags(
                windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT,
            );
        }
        let file = options.open(path)?;
        let opened = file.metadata()?;
        ensure!(
            opened.is_file() && !vibe_reflink::is_symlink_or_junction(&opened),
            "Preview requires a regular file"
        );
        let mut bytes = Vec::new();
        file.take((LIMIT + 1) as u64).read_to_end(&mut bytes)?;
        let truncated = bytes.len() > LIMIT;
        bytes.truncate(LIMIT);
        let mut text = match std::str::from_utf8(&bytes) {
            _ if bytes.contains(&0) => "[binary file]".into(),
            Ok(text) => sanitize(text),
            Err(e) if truncated && e.error_len().is_none() => {
                sanitize(std::str::from_utf8(&bytes[..e.valid_up_to()])?)
            }
            Err(_) => "[binary file]".into(),
        };
        if truncated {
            text.push_str("\n[preview truncated at 64 KiB]");
        }
        Ok(Self { text, scroll: 0 })
    }

    pub fn scroll_by(&mut self, n: i16) {
        self.scroll = self.scroll.saturating_add_signed(n).min(
            self.text
                .lines()
                .count()
                .saturating_sub(1)
                .min(u16::MAX as usize) as u16,
        );
    }
}

fn sanitize(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            match chars.next() {
                Some('[') => {
                    chars.by_ref().find(|c| ('@'..='~').contains(c));
                }
                Some(']' | 'P' | '^' | '_' | 'X') => {
                    let mut esc = false;
                    for c in chars.by_ref() {
                        if c == '\u{7}' || (esc && c == '\\') {
                            break;
                        }
                        esc = c == '\u{1b}';
                    }
                }
                _ => {}
            }
        } else if c == '\n' || c == '\t' || !c.is_control() {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn vfs4_viewer_bounded_regular_text_binary_and_scroll() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let p = dir.path().join("preview");
        fs::write(
            &p,
            format!("\x1b[31mred\x1b[0m\x1b]0;title\x07\n{}", "x".repeat(LIMIT)),
        )?;
        let mut preview = Viewer::start(p.clone()).recv()??;
        assert!(preview.text.starts_with("red\nx"));
        assert!(preview.text.ends_with("[preview truncated at 64 KiB]"));
        preview.scroll_by(10);
        assert_eq!(preview.scroll, 2);
        fs::write(&p, b"hello\0world")?;
        assert_eq!(Viewer::read(&p)?.text, "[binary file]");
        assert!(Viewer::read(dir.path()).is_err());
        Ok(())
    }
}
