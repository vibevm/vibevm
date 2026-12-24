#![deny(unsafe_code)]
//! Clipboard access is confined to explicit copy actions, never rendering.
use base64::{Engine as _, engine::general_purpose::STANDARD};
use std::io::{IsTerminal, Write};

pub(crate) const MAX_COPY_BYTES: usize = 16 * 1024 * 1024;
const OSC_LIMIT: usize = 65536;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ClipboardMode {
    Local,
    Osc52,
    Unavailable,
}

#[derive(Default)]
pub(super) struct ClipboardEnvironment {
    pub ssh: bool,
    pub linux: bool,
    pub desktop: bool,
    pub tty: bool,
    pub dumb: bool,
}

impl ClipboardMode {
    pub(super) fn detect(env: &ClipboardEnvironment) -> Self {
        if !env.tty || env.dumb {
            Self::Unavailable
        } else if !env.ssh && (!env.linux || env.desktop) {
            Self::Local
        } else {
            Self::Osc52
        }
    }

    pub(super) fn current() -> Self {
        let present = |name| crate::read_env_opt(name).is_some();
        Self::detect(&ClipboardEnvironment {
            ssh: ["SSH_CONNECTION", "SSH_TTY", "SSH_CLIENT"]
                .into_iter()
                .any(present),
            linux: cfg!(target_os = "linux"),
            desktop: present("DISPLAY") || present("WAYLAND_DISPLAY"),
            tty: std::io::stdout().is_terminal(),
            dumb: crate::read_env_opt("TERM").is_none_or(|s| s == "dumb"),
        })
    }
}

pub(crate) fn fenced(text: &str, lang: &str) -> String {
    let n = text.split(|c| c != '`').map(str::len).max().unwrap_or(0);
    let ticks = "`".repeat(3.max(n + 1));
    format!("{ticks}{lang}\n{text}\n{ticks}")
}
fn sanitized(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= MAX_COPY_BYTES
        && text.chars().all(|c| {
            (!c.is_control() || matches!(c, '\n' | '\t'))
                && !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
}

pub(super) fn osc52(text: &str) -> Option<String> {
    (text.len() <= OSC_LIMIT && sanitized(text))
        .then(|| format!("\x1b]52;c;{}\x07", STANDARD.encode(text)))
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ClipboardRoute {
    System,
    Terminal,
    File(std::path::PathBuf),
}
impl ClipboardRoute {
    pub(crate) fn label(&self, l: super::UiLang) -> String {
        match self {
            Self::System => l.tr("clipboard: system", "буфер: система").into(),
            Self::Terminal => l
                .tr("clipboard: terminal (OSC 52)", "буфер: терминал (OSC 52)")
                .into(),
            Self::File(path) => format!(
                "{} {}",
                l.tr("clipboard: file", "буфер: файл"),
                path.display()
            ),
        }
    }
}
// Keep the X11 selection owner alive past the write.
thread_local! {static OWNER:std::cell::RefCell<Option<arboard::Clipboard>>=const{std::cell::RefCell::new(None)};}
fn local(text: &str, primary: bool) -> Result<(), ()> {
    OWNER.with_borrow_mut(|owner| {
        if owner.is_none() {
            *owner = arboard::Clipboard::new().ok()
        }
        let c = owner.as_mut().ok_or(())?;
        #[cfg(target_os = "linux")]
        if primary {
            use arboard::{LinuxClipboardKind, SetExtLinux};
            return c
                .set()
                .clipboard(LinuxClipboardKind::Primary)
                .text(text.to_owned())
                .map_err(|_| ());
        }
        if primary {
            return Err(());
        }
        c.set_text(text.to_owned()).map_err(|_| ())
    })
}
pub(super) fn primary(text: &str) -> Result<(), ()> {
    if ClipboardMode::current() != ClipboardMode::Local
        || !sanitized(&text.replace("\r\n", "\n"))
        || text.chars().count() > 65536
    {
        return Err(());
    }
    local(text, true)
}
/// Secrets require a readable local clipboard. Never export to a file or terminal.
pub(super) fn copy_secret(text: &str) -> Result<(), ()> {
    if ClipboardMode::current() != ClipboardMode::Local || !sanitized(text) {
        return Err(());
    }
    local(text, false)?;
    let expected = text.to_owned();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(60));
        if let Ok(mut c) = arboard::Clipboard::new()
            && c.get_text().as_deref().ok() == Some(expected.as_str())
        {
            let _ = c.clear();
        }
    });
    Ok(())
}
pub(super) fn copy(text: &str, requested: ClipboardMode) -> Result<(), ()> {
    if requested != ClipboardMode::current() {
        return Err(());
    }
    write(text).map(drop)
}
pub(crate) fn write(text: &str) -> Result<ClipboardRoute, ()> {
    if text.len() > MAX_COPY_BYTES || !sanitized(&text.replace("\r\n", "\n")) {
        return Err(());
    }
    match ClipboardMode::current() {
        ClipboardMode::Unavailable => Err(()),
        ClipboardMode::Local if local(text, false).is_ok() => Ok(ClipboardRoute::System),
        _ if text.len() > OSC_LIMIT => {
            let mut file = tempfile::Builder::new()
                .prefix("vibe-clip-")
                .suffix(".txt")
                .tempfile()
                .map_err(|_| ())?;
            file.write_all(text.as_bytes()).map_err(|_| ())?;
            let (_, path) = file.keep().map_err(|_| ())?;
            Ok(ClipboardRoute::File(path))
        }
        _ => {
            let sequence = osc52(&text.replace("\r\n", "\n")).ok_or(())?;
            let mut stdout = std::io::stdout().lock();
            stdout.write_all(sequence.as_bytes()).map_err(|_| ())?;
            stdout.flush().map_err(|_| ())?;
            Ok(ClipboardRoute::Terminal)
        }
    }
}
#[test]
fn multiline_limits() {
    assert!(osc52("x\n\ty").is_some());
    assert!(osc52(&"x".repeat(OSC_LIMIT + 1)).is_none());
    assert!(sanitized(&"x".repeat(MAX_COPY_BYTES)));
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_and_headless_never_select_system_clipboard() {
        for ssh in [false, true] {
            for desktop in [false, true] {
                for tty in [false, true] {
                    let env = ClipboardEnvironment {
                        ssh,
                        desktop,
                        tty,
                        linux: true,
                        dumb: false,
                    };
                    let mode = ClipboardMode::detect(&env);
                    if !tty {
                        assert_eq!(mode, ClipboardMode::Unavailable);
                    } else if ssh || !desktop {
                        assert_eq!(mode, ClipboardMode::Osc52);
                    } else {
                        assert_eq!(mode, ClipboardMode::Local);
                    }
                }
            }
        }
        assert_eq!(
            ClipboardMode::detect(&ClipboardEnvironment {
                tty: true,
                dumb: true,
                ..Default::default()
            }),
            ClipboardMode::Unavailable
        );
    }

    #[test]
    fn osc52_is_bounded_and_cannot_inject_terminal_controls() {
        assert_eq!(osc52("abc").as_deref(), Some("\x1b]52;c;YWJj\x07"));
        for bad in ["\x1b]52;c;bad\x07", "line\rnext", "\u{202e}abc", ""] {
            assert!(osc52(bad).is_none());
        }
        assert!(osc52(&"x".repeat(MAX_COPY_BYTES + 1)).is_none());
        assert!(osc52(&"x".repeat(OSC_LIMIT)).is_some());
    }
}
