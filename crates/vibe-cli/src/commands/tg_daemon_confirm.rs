//! Independent native approval, or a controlling-terminal challenge for attended commands.
use crate::{
    cli::DaemonMode,
    commands::tg_i18n::{UiLang, current_lang, tr},
};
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
    describe_in(s, current_lang())
}
pub(crate) fn describe_in(s: &WriteOpSummary, l: UiLang) -> String {
    let (en, ru) = match s.kind {
        WriteOpKind::CreatePeer => ("Create chat", "Создать чат"),
        WriteOpKind::JoinInvite => ("Join private chat", "Вступить по приглашению"),
        WriteOpKind::SendDocument => ("Send document", "Отправить файл"),
        WriteOpKind::SendText => ("Send message", "Отправить сообщение"),
        WriteOpKind::EditPeerAbout => ("Edit chat description", "Изменить описание"),
        WriteOpKind::EditMessageCaption => ("Edit message caption", "Изменить подпись сообщения"),
        WriteOpKind::EditMessageDocument => ("Replace document", "Заменить документ в сообщении"),
        WriteOpKind::EditPeerTitle => ("Rename chat", "Изменить название"),
        WriteOpKind::SetChannelUsername => ("Set public address", "Изменить публичный адрес"),
        WriteOpKind::DeletePeer => ("Delete chat", "Удалить чат"),
        WriteOpKind::DeleteMessages => ("Delete messages", "Удалить сообщения"),
        WriteOpKind::RevokeSession => ("Revoke session", "Отозвать сеанс"),
    };
    let op = l.tr(en, ru);
    let detail = if l == UiLang::Ru {
        s.detail_ru.as_deref().unwrap_or(&s.detail)
    } else {
        &s.detail
    };
    let target = match s.peer_label.as_str() {
        "new chat" => l.tr("new chat", "новый чат"),
        "private chat" => l.tr("private chat", "закрытый чат"),
        "account" => l.tr("account", "учётная запись"),
        other => other,
    };
    format!(
        "{}{op}\n{}: {}\n{}: {}\n{detail}",
        if s.kind.destructive() {
            l.tr("HIGH-RISK DESTRUCTIVE: ", "НЕОБРАТИМОЕ ДЕЙСТВИЕ: ")
        } else {
            ""
        },
        l.tr("Account", "Учётная запись"),
        s.account_alias.as_deref().unwrap_or("—"),
        l.tr("Target", "Назначение"),
        target
    )
}
fn desktop() -> bool {
    desktop_available(
        super::tg_daemon::is_remote_ssh(),
        cfg!(any(windows, target_os = "macos")),
        |name| crate::read_env_opt(name).is_some(),
    )
}
fn desktop_available(ssh: bool, native: bool, present: impl Fn(&str) -> bool) -> bool {
    !ssh && (native || present("DISPLAY") || present("WAYLAND_DISPLAY"))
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
            .set_title(tr(
                "Approve Telegram write?",
                "Разрешить запись в Telegram?",
            ))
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
    crate::commands::tg_progress::input(|| {
        let (input, output) = if cfg!(windows) {
            ("CONIN$", "CONOUT$")
        } else {
            ("/dev/tty", "/dev/tty")
        };
        let input = OpenOptions::new().read(true).open(input)?;
        let mut out = OpenOptions::new().write(true).open(output)?;
        write!(
            out,
            "\n{}\n{}\n{}",
            tr(
                "--- Telegram write confirmation ---",
                "Подтверждение записи в Telegram"
            ),
            describe(s),
            tr(
                "Approve this Telegram write operation? [y/N]: ",
                "Разрешить эту операцию в Telegram? [д/Н]: "
            )
        )?;
        out.flush()?;
        let mut line = String::new();
        io::BufReader::new(input).read_line(&mut line)?;
        if !matches!(line.trim(), "y" | "Y" | "д" | "Д") {
            return Ok(None);
        }
        if pin {
            #[cfg(unix)]
            if !foreground_input() {
                return Ok(None);
            }
            write!(out, "{}", tr("Write-PIN: ", "PIN для записи: "))?;
            out.flush()?;
            Ok(super::tg_auth::masked_keys(&mut out)?.map(Some))
        } else {
            Ok(Some(None))
        }
    })
}

// console reads keys from stdin when it is a terminal. A different PTY is not the controlling terminal.
#[cfg(unix)]
#[specmark::spec(
    deviates = "spec://core-ai-native/mechanisms/ENGINE-CONFORM-v0.1#rules",
    reason = "unsafe-gate: tcgetpgrp only queries the open stdin descriptor; match the current foreground process group before accepting PIN keystrokes (PROP-088#TG-ACCOUNT)"
)]
#[allow(unsafe_code)]
fn foreground_input() -> bool {
    // SAFETY: neither POSIX query takes pointers or changes terminal settings.
    unsafe { libc::tcgetpgrp(libc::STDIN_FILENO) == libc::getpgrp() }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ssh_suppresses_native_x11_and_wayland_dialogs_on_every_os() {
        for native in [false, true] {
            for display in [None, Some("DISPLAY"), Some("WAYLAND_DISPLAY")] {
                let present = |name: &str| display == Some(name);
                assert!(!desktop_available(true, native, present));
                assert_eq!(
                    desktop_available(false, native, present),
                    native || display.is_some()
                );
            }
        }
    }
    #[test]
    fn localized_descriptions_preserve_specifics() {
        let summary = WriteOpSummary {
            kind: WriteOpKind::SendDocument,
            account_id: None,
            account_alias: Some("work".into()),
            peer_label: "Archives (@archive)".into(),
            detail: "SpotDemo-1.0.0.tar.gz (14 KiB)".into(),
            detail_ru: Some("SpotDemo-1.0.0.tar.gz (14 КиБ)".into()),
        };
        for lang in [UiLang::En, UiLang::Ru] {
            let text = describe_in(&summary, lang);
            for expected in [
                "work",
                "Archives (@archive)",
                "SpotDemo-1.0.0.tar.gz",
                lang.tr("14 KiB", "14 КиБ"),
            ] {
                assert!(text.contains(expected), "{text}");
            }
        }
    }
}
