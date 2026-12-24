#![deny(unsafe_code)]
use base64::{Engine, engine::general_purpose::STANDARD};

pub const MAX_TEXT: usize = 16 * 1024 * 1024;
pub const OSC_LIMIT: usize = 65536;
const STEP: usize = 262144;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextError {
    CopyTooLarge,
    TargetTooLarge,
    UnsafeControl,
    Busy,
    Unavailable,
}
#[derive(Clone, Copy)]
pub struct TextAdmission(usize);
impl Default for TextAdmission {
    fn default() -> Self {
        Self(MAX_TEXT)
    }
}
impl TextAdmission {
    pub fn with_limit(bytes: std::num::NonZeroUsize) -> Self {
        Self(bytes.get().min(MAX_TEXT))
    }
    pub fn read(self, text: &str) -> Result<usize, TextError> {
        self.measure(text, true, std::thread::yield_now)
    }
    pub fn write(self, text: &str) -> Result<usize, TextError> {
        self.measure(text, false, std::thread::yield_now)
    }
    /// Returns the UTF-16 charge. UI callers supply their event-loop yield hook.
    pub fn measure(
        self,
        text: &str,
        read: bool,
        mut cooperate: impl FnMut(),
    ) -> Result<usize, TextError> {
        if text.len() > self.0 {
            return Err(if read {
                TextError::TargetTooLarge
            } else {
                TextError::CopyTooLarge
            });
        }
        let mut units = 0;
        let mut next = STEP;
        for c in text.chars() {
            if (c.is_control() && !matches!(c, '\n' | '\t' | '\r'))
                || matches!(c,'\u{61c}'|'\u{200e}'|'\u{200f}'|'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{206f}')
            {
                return Err(TextError::UnsafeControl);
            }
            units += c.len_utf16();
            if units >= next {
                cooperate();
                next += STEP;
            }
        }
        Ok(units)
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipboardRoute {
    System,
    TerminalOsc52,
    FileFallback,
}
impl ClipboardRoute {
    pub fn select(system_succeeded: bool, terminal: bool, bytes: usize) -> Self {
        if system_succeeded {
            Self::System
        } else if terminal && bytes <= OSC_LIMIT {
            Self::TerminalOsc52
        } else {
            Self::FileFallback
        }
    }
    pub fn disclosure(self, ru: bool) -> &'static str {
        match (self, ru) {
            (Self::System, true) => "буфер: система",
            (Self::TerminalOsc52, true) => "буфер: терминал (OSC 52)",
            (Self::FileFallback, true) => "буфер: файл",
            (Self::System, false) => "clipboard: system",
            (Self::TerminalOsc52, false) => "clipboard: terminal (OSC 52)",
            (Self::FileFallback, false) => "clipboard: file",
        }
    }
}
pub fn osc52(text: &str, tmux_passthrough: bool) -> Result<String, TextError> {
    TextAdmission(OSC_LIMIT).write(text)?;
    let payload = format!("\x1b]52;c;{}\x07", STANDARD.encode(text));
    Ok(if tmux_passthrough {
        format!("\x1bPtmux;\x1b{payload}\x1b\\")
    } else {
        payload
    })
}
#[test]
fn boundaries() {
    let mut n = 0;
    let a = TextAdmission::default();
    assert_eq!(
        a.measure(&"😀".repeat(STEP), false, || n += 1),
        Ok(STEP * 2)
    );
    assert_eq!(n, 2);
    assert_eq!(a.write("a\n\t"), Ok(3));
    assert!(a.read("\u{202e}").is_err());
    assert_eq!(TextAdmission(1).read("é"), Err(TextError::TargetTooLarge));
    assert_eq!(
        osc52(&"é".repeat(32769), false),
        Err(TextError::CopyTooLarge)
    );
    assert_eq!(
        ClipboardRoute::select(false, true, 65537).disclosure(true),
        "буфер: файл"
    );
    assert_eq!(osc52("abc", false).unwrap(), "\x1b]52;c;YWJj\x07");
}
