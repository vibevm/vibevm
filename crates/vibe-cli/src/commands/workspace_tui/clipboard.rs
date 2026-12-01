//! Clipboard access is confined to explicit copy actions, never rendering.
use base64::{Engine as _, engine::general_purpose::STANDARD};
use std::io::{IsTerminal, Write};

pub(super) const MAX_COPY_BYTES: usize = 4096;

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

fn sanitized(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= MAX_COPY_BYTES
        && text.chars().all(|c| {
            !c.is_control() && !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
}

pub(super) fn osc52(text: &str) -> Option<String> {
    sanitized(text).then(|| format!("\x1b]52;c;{}\x07", STANDARD.encode(text)))
}

/// The caller must invoke this only for an explicitly selected, allowlisted row.
/// Recheck the live environment so a stale modal cannot bypass SSH/TTY guards.
pub(super) fn copy(text: &str, requested: ClipboardMode) -> Result<(), ()> {
    if !sanitized(text) || requested != ClipboardMode::current() {
        return Err(());
    }
    match requested {
        ClipboardMode::Local => arboard::Clipboard::new()
            .and_then(|mut clipboard| clipboard.set_text(text.to_owned()))
            .map_err(|_| ()),
        ClipboardMode::Osc52 => {
            let sequence = osc52(text).ok_or(())?;
            let mut stdout = std::io::stdout().lock();
            stdout.write_all(sequence.as_bytes()).map_err(|_| ())?;
            stdout.flush().map_err(|_| ())
        }
        ClipboardMode::Unavailable => Err(()),
    }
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
        for bad in ["\x1b]52;c;bad\x07", "line\nnext", "\u{202e}abc", ""] {
            assert!(osc52(bad).is_none());
        }
        assert!(osc52(&"x".repeat(MAX_COPY_BYTES + 1)).is_none());
        assert!(osc52(&"x".repeat(MAX_COPY_BYTES)).is_some());
    }
}
