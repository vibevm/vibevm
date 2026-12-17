#![deny(unsafe_code)]

use base64::{Engine, engine::general_purpose::STANDARD};

pub(crate) const OSC52_MAX_BYTES: usize = 49_146;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ClipboardMode {
    System,
    Osc52,
    InternalOnly,
}

pub(crate) fn select_mode(is_ssh: bool, has_system_clipboard: bool) -> ClipboardMode {
    if is_ssh {
        ClipboardMode::Osc52
    } else if has_system_clipboard {
        ClipboardMode::System
    } else {
        ClipboardMode::InternalOnly
    }
}

pub(crate) fn format_osc52(text: &str) -> Option<String> {
    if text.is_empty() {
        return None;
    }
    let slice = &text[..text.floor_char_boundary(OSC52_MAX_BYTES)];
    let encoded = STANDARD.encode(slice.as_bytes());
    Some(format!("\x1b]52;c;{encoded}\x07"))
}

pub(crate) fn sanitize_paste(raw: &str, max_bytes: usize) -> String {
    let mut result = String::with_capacity(raw.len().min(max_bytes));
    let mut chars = raw.chars().peekable();
    while let Some(ch) = chars.next() {
        let ch = match ch {
            '\r' => {
                chars.next_if_eq(&'\n');
                '\n'
            }
            '\n' | '\t' => ch,
            '\x00'..='\x1f' | '\x7f' => continue,
            _ => ch,
        };
        if result.len() + ch.len_utf8() > max_bytes {
            break;
        }
        result.push(ch);
    }
    result
}

#[derive(Clone, Debug)]
pub(crate) struct ClipboardBridge {
    mode: ClipboardMode,
    internal: Option<String>,
}

impl ClipboardBridge {
    pub(crate) fn new(mode: ClipboardMode) -> Self {
        Self {
            mode,
            internal: None,
        }
    }

    pub(crate) fn mode(&self) -> ClipboardMode {
        self.mode
    }

    pub(crate) fn copy(&mut self, text: &str) -> Option<String> {
        self.internal = Some(text.to_owned());
        match self.mode {
            ClipboardMode::Osc52 => format_osc52(text),
            ClipboardMode::System => {
                let _ = arboard::Clipboard::new().and_then(|mut c| c.set_text(text.to_owned()));
                None
            }
            ClipboardMode::InternalOnly => None,
        }
    }

    pub(crate) fn paste(&self) -> Option<String> {
        match self.mode {
            ClipboardMode::System => arboard::Clipboard::new()
                .and_then(|mut c| c.get_text())
                .ok()
                .or_else(|| self.internal.clone()),
            ClipboardMode::Osc52 | ClipboardMode::InternalOnly => self.internal.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ssh_bounds_only_the_wire_copy() {
        let mut bridge = ClipboardBridge::new(select_mode(true, true));
        assert_eq!(bridge.mode(), ClipboardMode::Osc52);
        assert_eq!(bridge.paste(), None);
        let prefix = "a".repeat(OSC52_MAX_BYTES - 1);
        let text = format!("{prefix}界");
        let seq = bridge.copy(&text).unwrap();
        assert_eq!(seq, format!("\x1b]52;c;{}\x07", STANDARD.encode(prefix)));
        assert_eq!(bridge.paste(), Some(text));
    }

    #[test]
    fn paste_limits_normalized_utf8_prefix() {
        assert_eq!(sanitize_paste("\x7f\r\r\n界a", 4), "\n\n");
        assert_eq!(sanitize_paste("\x7f\r\r\n界a", 5), "\n\n界");
        assert_eq!(sanitize_paste("x", 0), "");
    }
}
