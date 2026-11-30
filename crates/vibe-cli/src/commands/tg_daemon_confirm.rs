//! Independent native approval, or a controlling-terminal challenge for attended commands.
use crate::cli::DaemonMode;
use std::{
    fs::OpenOptions,
    io::{self, BufRead, IsTerminal, Write},
};
use vibe_registry::spot::{daemon::*, transport::TelegramError};
pub(super) struct Presentation {
    pub mode: DaemonMode,
    pub mock: bool,
}
fn describe(s: &WriteOpSummary) -> String {
    format!(
        "{}{:?}\nAccount: {}\nTarget: {}\n{}",
        if s.kind.destructive() {
            "HIGH-RISK DESTRUCTIVE: "
        } else {
            ""
        },
        s.kind,
        s.account_alias.as_deref().unwrap_or("unknown"),
        s.peer_label,
        s.detail
    )
}
#[specmark::spec(
    deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
    reason = "ambient-env: select a local presentation surface for Telegram write approval (PROP-080#TG-ACCOUNT)"
)]
fn desktop() -> bool {
    let set = |k| std::env::var_os(k).is_some_and(|v| !v.is_empty());
    set("DISPLAY")
        || set("WAYLAND_DISPLAY")
        || cfg!(any(windows, target_os = "macos")) && !set("SSH_CONNECTION")
}
impl WriteConfirmGate for Presentation {
    fn confirm_write(&self, s: &WriteOpSummary, _: bool) -> GateDecision {
        match self.mode {
            DaemonMode::DenyAll => return GateDecision::Denied("lockdown".into()),
            DaemonMode::Tty => return GateDecision::RequireTtyChallenge,
            DaemonMode::Auto if self.mock || !desktop() => {
                return GateDecision::RequireTtyChallenge;
            }
            _ => {}
        }
        if self.mock || !desktop() {
            return GateDecision::Denied("no trusted dialog".into());
        }
        if rfd::MessageDialog::new()
            .set_title("Approve Telegram write?")
            .set_description(describe(s))
            .set_buttons(rfd::MessageButtons::YesNo)
            .show()
            == rfd::MessageDialogResult::Yes
        {
            GateDecision::Approved
        } else {
            GateDecision::Denied("declined".into())
        }
    }
}
pub(super) struct Terminal;
impl TtyConfirmHandler for Terminal {
    fn confirm_challenge(
        &self,
        s: &WriteOpSummary,
        pin: bool,
    ) -> Result<Option<Option<String>>, TelegramError> {
        if !io::stdin().is_terminal() {
            return Ok(None);
        }
        Ok(prompt(s, pin).unwrap_or(None))
    }
}
fn prompt(s: &WriteOpSummary, pin: bool) -> io::Result<Option<Option<String>>> {
    let (input, output) = if cfg!(windows) {
        ("CONIN$", "CONOUT$")
    } else {
        ("/dev/tty", "/dev/tty")
    };
    let input = OpenOptions::new().read(true).open(input)?;
    let mut out = OpenOptions::new().write(true).open(output)?;
    write!(
        out,
        "\n--- Telegram write confirmation ---\n{}\nApprove this Telegram write operation? [y/N]: ",
        describe(s)
    )?;
    out.flush()?;
    let mut line = String::new();
    io::BufReader::new(input).read_line(&mut line)?;
    if !matches!(line.trim(), "y" | "Y") {
        return Ok(None);
    }
    if pin {
        #[cfg(unix)]
        if !foreground_input() {
            return Ok(None);
        }
        write!(out, "Write-PIN: ")?;
        out.flush()?;
        Ok(super::tg_auth::masked_keys(&mut out)?.map(Some))
    } else {
        Ok(Some(None))
    }
}

// console reads keys from stdin when it is a terminal. A different PTY is not the controlling terminal.
#[cfg(unix)]
#[specmark::spec(
    deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
    reason = "unsafe-gate: tcgetpgrp only queries the open stdin descriptor; match the current foreground process group before accepting PIN keystrokes (PROP-080#TG-ACCOUNT)"
)]
#[allow(unsafe_code)]
fn foreground_input() -> bool {
    // SAFETY: neither POSIX query takes pointers or changes terminal settings.
    unsafe { libc::tcgetpgrp(libc::STDIN_FILENO) == libc::getpgrp() }
}
