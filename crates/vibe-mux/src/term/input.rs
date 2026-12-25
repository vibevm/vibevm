#![deny(unsafe_code)]
use super::Terminal;
pub fn sanitize(text: &str) -> String {
    text.replace("\r\n","\n").replace('\r',"\n").replace("\x1b[201~","␛[201~").chars().filter(|&c|matches!(c,'\t'|'\n') || (!c.is_control() && !matches!(c,'\u{061c}'|'\u{200e}'|'\u{200f}'|'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))).collect()
}
#[derive(Default, Clone, Copy)]
pub struct Key {
    pub ch: char,
    pub vk: u16,
    pub scan: u16,
    pub shift: bool,
    pub alt: bool,
    pub ctrl: bool,
    pub repeat: u16,
    pub release: bool,
}
impl Terminal {
    pub fn key(&self, k: Key) -> String {
        let m = self.modes();
        let repeat = k.repeat.max(1);
        let mods = u8::from(k.shift) + 2 * u8::from(k.alt) + 4 * u8::from(k.ctrl);
        if m.win32_input_mode {
            let flags = 16 * u8::from(k.shift) + 2 * u8::from(k.alt) + 8 * u8::from(k.ctrl);
            return k
                .ch
                .encode_utf16(&mut [0; 2])
                .iter()
                .map(|u| {
                    format!(
                        "\x1b[{};{};{u};{};{flags};{repeat}_",
                        k.vk,
                        k.scan,
                        u8::from(!k.release)
                    )
                })
                .collect();
        }
        let flags = self.grid().flags();
        if k.release && flags & 2 == 0 {
            return String::new();
        }
        let mut s = if let Some(dir) = match k.vk {
            37 => Some('D'),
            38 => Some('A'),
            39 => Some('C'),
            40 => Some('B'),
            36 => Some('H'),
            35 => Some('F'),
            _ => None,
        } {
            if mods != 0 {
                format!("\x1b[1;{}{dir}", mods + 1)
            } else if m.application_cursor {
                format!("\x1bO{dir}")
            } else {
                format!("\x1b[{dir}")
            }
        } else if flags != 0 && (mods != 0 || flags & 8 != 0 || k.ch.is_control() || k.release) {
            let event = if k.release { ":3" } else { "" };
            format!("\x1b[{};{}{event}u", k.ch as u32, mods + 1)
        } else {
            let c = if k.ctrl && k.ch.is_ascii() {
                (k.ch as u8 & 31) as char
            } else {
                k.ch
            };
            c.to_string()
        };
        if k.alt && flags == 0 && k.ch != '\0' {
            s.insert(0, '\x1b')
        }
        s.repeat(repeat as usize)
    }
    pub fn paste(&self, text: &str) -> Vec<Vec<u8>> {
        self.paste_forced(text, false)
    }
    pub fn paste_forced(&self, text: &str, forced: bool) -> Vec<Vec<u8>> {
        let s = sanitize(text);
        let win32 = self.modes().win32_input_mode;
        let s = if forced {
            s
        } else {
            s.replace('\n', if win32 { "\x1b\r" } else { "\r" })
        };
        let s = if forced || (self.modes().bracketed_paste && !win32) {
            format!("\x1b[200~{s}\x1b[201~")
        } else {
            s
        };
        let mut chunks = Vec::new();
        let mut rest = &s[..];
        while !rest.is_empty() {
            let end = rest.floor_char_boundary(4096.min(rest.len()));
            chunks.push(rest.as_bytes()[..end].to_vec());
            rest = &rest[end..]
        }
        chunks
    }
    pub fn mouse(&self, button: u8, x: u16, y: u16, release: bool) -> Option<String> {
        (self.modes().mouse != 0 && self.modes().sgr_mouse).then(|| {
            format!(
                "\x1b[<{button};{};{}{}",
                x.saturating_add(1),
                y.saturating_add(1),
                if release { 'm' } else { 'M' }
            )
        })
    }
}
