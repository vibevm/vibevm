#![deny(unsafe_code)]
//! Clipboard access is confined to explicit copy actions, never rendering.
use base64::{Engine as _, engine::general_purpose::STANDARD};
use std::io::{IsTerminal, Write};

pub(crate) const WINDOWS_CRLF_MAX_CHARS: usize = 262_144;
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
pub(crate) fn personal_copy_label(l: super::UiLang) -> &'static str {
    l.tr("Personal copy", "Личная копия")
}
pub(crate) fn osc52_allowed_label(l: super::UiLang) -> &'static str {
    l.tr(
        "Clipboard write without request (OSC 52) · allowed",
        "Запись в буфер без запроса (OSC 52) · разрешено",
    )
}
pub(crate) fn osc52_provenance_title(l: super::UiLang, personal: bool, title: &str) -> String {
    let base = if personal {
        personal_copy_label(l)
    } else {
        osc52_allowed_label(l)
    };
    let t = title.trim();
    if t.is_empty() || t == "—" {
        base.into()
    } else if t.contains(base) {
        t.into()
    } else {
        format!("{base} · {t}")
    }
}
pub(crate) fn primary_label(l: super::UiLang) -> &'static str {
    l.tr("primary selection", "основной выбор")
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
pub(crate) fn lf(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}
pub(super) fn primary(text: &str) -> Result<(), ()> {
    let text = lf(text);
    if ClipboardMode::current() != ClipboardMode::Local
        || !sanitized(&text)
        || text.chars().count() > 65536
    {
        return Err(());
    }
    local(&text, true)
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
    write_with_lang(text, crate::commands::tg_i18n::current_lang())
}
pub(crate) fn write_with_lang(text: &str, lang: super::UiLang) -> Result<ClipboardRoute, ()> {
    write_with_mode(text, ClipboardMode::current(), None, lang)
}
fn write_with_mode(
    text: &str,
    mode: ClipboardMode,
    pocket: Option<&mut vibe_agents::transfer::KarmanStore>,
    lang: super::UiLang,
) -> Result<ClipboardRoute, ()> {
    if text.len() > MAX_COPY_BYTES {
        return Err(());
    }
    let clean = lf(text);
    if !sanitized(&clean) {
        return Err(());
    }
    let text = clean.as_str();
    match mode {
        ClipboardMode::Unavailable => Err(()),
        ClipboardMode::Local
            if local(&os_clipboard_payload(text, cfg!(windows)), false).is_ok() =>
        {
            Ok(ClipboardRoute::System)
        }
        _ if text.len() > OSC_LIMIT => {
            let mut file = tempfile::Builder::new()
                .prefix("vibe-clip-")
                .suffix(".txt")
                .tempfile()
                .map_err(|_| ())?;
            file.write_all(text.as_bytes()).map_err(|_| ())?;
            let (_, path) = file.keep().map_err(|_| ())?;
            capture_fallback_copy(&clean, &path, pocket, lang);
            Ok(ClipboardRoute::File(path))
        }
        _ => {
            let sequence = osc52(&clean).ok_or(())?;
            let mut stdout = std::io::stdout().lock();
            stdout.write_all(sequence.as_bytes()).map_err(|_| ())?;
            stdout.flush().map_err(|_| ())?;
            Ok(ClipboardRoute::Terminal)
        }
    }
}
fn capture_fallback_copy(
    clean: &str,
    path: &std::path::Path,
    pocket: Option<&mut vibe_agents::transfer::KarmanStore>,
    lang: super::UiLang,
) {
    use vibe_agents::transfer::{Fragment, Provenance};
    let provenance = Provenance {
        agent_id: None,
        path: Some(path.display().to_string()),
        terminal_title: Some(personal_copy_label(lang).into()),
        captured_at_ms: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64,
        ..Default::default()
    };
    if let Some(store) = pocket {
        if store
            .search(None, None, "")
            .next()
            .is_none_or(|f| f.text != clean)
        {
            let _ = store.capture(Fragment::output(clean, None, provenance));
        }
        return;
    }
    let _ = crate::commands::agents::runtime::request(
        "karman.push",
        serde_json::json!({"text":clean,"provenance":provenance,"secret":false}),
    );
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

    #[test]
    fn large_outbound_fallback_captures_personal_copy_into_karman() {
        use super::super::UiLang;
        use vibe_agents::transfer::KarmanStore;
        let payload = "a".repeat(OSC_LIMIT + 128);
        for (lang, expected_label, expected_route) in [
            (UiLang::Ru, "Личная копия", "буфер: файл"),
            (UiLang::En, "Personal copy", "clipboard: file"),
        ] {
            let mut store = KarmanStore::default();
            let route =
                write_with_mode(&payload, ClipboardMode::Osc52, Some(&mut store), lang).unwrap();
            assert!(route.label(lang).starts_with(expected_route));
            let ClipboardRoute::File(path) = route else {
                panic!("expected fallback file route");
            };
            assert_eq!(std::fs::read_to_string(&path).unwrap().len(), payload.len());
            let _ = std::fs::remove_file(&path);
            let items: Vec<_> = store.search(None, None, "").collect();
            assert_eq!(items.len(), 1);
            assert_eq!(items[0].text.len(), payload.len());
            assert_eq!(
                items[0].provenance.terminal_title.as_deref(),
                Some(expected_label)
            );
        }
    }

    #[test]
    fn code_block_writes_lf_only() {
        let expected = format!("```rust\n{}\nb\n```", "a".repeat(OSC_LIMIT));
        for sep in ["\r\n", "\r", "\n"] {
            let raw = expected.replace("\n", sep);
            let ClipboardRoute::File(path) =
                write_with_mode(&raw, ClipboardMode::Osc52, None, super::super::UiLang::En)
                    .unwrap()
            else {
                panic!("expected file")
            };
            let bytes = std::fs::read(&path).unwrap();
            std::fs::remove_file(path).unwrap();
            assert!(bytes == expected.as_bytes());
        }
    }
    #[test]
    fn jargon_free_karman_and_localized_primary_labels() {
        use super::super::UiLang;
        assert_eq!(primary_label(UiLang::Ru), "основной выбор");
        assert_eq!(primary_label(UiLang::En), "primary selection");
        assert_eq!(
            osc52_allowed_label(UiLang::Ru),
            "Запись в буфер без запроса (OSC 52) · разрешено"
        );
        assert_eq!(
            osc52_allowed_label(UiLang::En),
            "Clipboard write without request (OSC 52) · allowed"
        );
        assert_eq!(
            osc52_provenance_title(UiLang::Ru, false, "auth-retry"),
            "Запись в буфер без запроса (OSC 52) · разрешено · auth-retry"
        );
        assert_eq!(
            osc52_provenance_title(UiLang::En, true, "auth-retry"),
            "Personal copy · auth-retry"
        );
        for lang in [UiLang::Ru, UiLang::En] {
            assert!(!osc52_allowed_label(lang).contains("Спонтанная"));
            assert_ne!(primary_label(lang), "PRIMARY");
        }
    }
}

fn os_clipboard_payload(clean: &str, windows: bool) -> std::borrow::Cow<'_, str> {
    if windows && clean.chars().count() <= WINDOWS_CRLF_MAX_CHARS {
        clean.replace("\n", "\r\n").into()
    } else {
        clean.into()
    }
}
#[test]
fn windows_line_endings_use_normalized_character_count() {
    for input in ["a\nb", "a\r\nb", "a\rb"] {
        assert_eq!(os_clipboard_payload(&lf(input), false), "a\nb");
        assert_eq!(os_clipboard_payload(&lf(input), true), "a\r\nb");
    }
    let prefix = "я".repeat(WINDOWS_CRLF_MAX_CHARS - 1);
    let at = format!("{prefix}\n");
    assert_eq!(os_clipboard_payload(&at, true), format!("{prefix}\r\n"));
    let over = format!("{at}x");
    assert_eq!(os_clipboard_payload(&over, true), over);
}
