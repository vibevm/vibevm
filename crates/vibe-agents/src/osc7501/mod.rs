#![deny(unsafe_code)]
//! Passive observations only. No terminal input sink is accepted.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A02-osc7501-and-rules#wire"
);
mod records;
use crate::*;
use base64::{
    Engine,
    engine::general_purpose::{STANDARD, STANDARD_NO_PAD},
};
pub use records::*;
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Frame {
    Query,
    Capabilities,
    Reset,
    Prompt,
    Report(Report),
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub id: Option<String>,
    pub app: Option<String>,
    pub state: ProgramState,
    pub kind: Option<ProgramKind>,
    pub progress: Option<u8>,
    pub title: Option<String>,
    pub msg: Option<String>,
}
pub use vibe_mux::term::display_text;
pub struct Osc7501Extension;
impl vibe_mux::term::OscExtension for Osc7501Extension {
    fn handle(&mut self, code: u16, body: &str, _bell: bool) -> term::OscAction {
        use term::{Event, OscAction};
        if code != 7501 {
            return OscAction::Ignore;
        }
        match parse(body){Some(Frame::Query)=>OscAction::Reply(b"\x1b]7501;?:states=idle,working,done,blocked,error:kinds=permission,question,auth\x07".to_vec()),Some(_)=>OscAction::Event(Event::CustomOsc{code,body:body.into()}),None=>OscAction::Ignore}
    }
}
pub fn terminal_config() -> term::TerminalConfig {
    term::TerminalConfig {
        extension: Some(Box::new(Osc7501Extension)),
        ..Default::default()
    }
}
fn decode(s: &str, max: usize) -> Option<String> {
    if s.len() > max.div_ceil(3) * 4 {
        return None;
    }
    let v = STANDARD
        .decode(s)
        .or_else(|_| STANDARD_NO_PAD.decode(s))
        .ok()?;
    if v.len() > max {
        return None;
    }
    let text = String::from_utf8(v).ok()?;
    if text.chars().any(char::is_control) {
        return None;
    }
    Some(display_text(&text, 800))
}
fn segment(s: &str) -> bool {
    (1..=32).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.+-".contains(&b))
}
pub fn parse(body: &str) -> Option<Frame> {
    use ProgramState::*;
    if body.len() > 4087 {
        return None;
    }
    match body.trim() {
        "?" => return Some(Frame::Query),
        "?:states=idle,working,done,blocked,error:kinds=permission,question,auth" => {
            return Some(Frame::Capabilities);
        }
        _ => (),
    }
    let (mut state, mut id, mut app, mut kind, mut progress, mut title, mut msg) =
        (None, None, None, None, None, None, None);
    for pair in body.split(':') {
        let Some((k, v)) = pair.split_once('=') else {
            continue;
        };
        let k = k.trim();
        if k.len() > 16 {
            return None;
        }
        match k {
            "state" => {
                state = Some(match v {
                    "working" => Working,
                    "done" => Done,
                    "blocked" => Blocked,
                    "clear" => Clear,
                    "error" => Error,
                    "idle" => Idle,
                    _ => return None,
                })
            }
            "id" => {
                if v.len() > 128 || v.split('/').count() > 8 || !v.split('/').all(segment) {
                    return None;
                }
                id = Some(v.to_owned())
            }
            "app" => {
                if v.len() > 32 {
                    return None;
                }
                if segment(v) {
                    app = Some(v.to_owned())
                }
            }
            "title" => title = Some(decode(v, 192)?),
            "msg" => msg = Some(decode(v, 2048)?),
            "kind" => {
                kind = Some(match v {
                    "auth" => ProgramKind::Auth,
                    "permission" => ProgramKind::Permission,
                    "question" => ProgramKind::Question,
                    _ => continue,
                })
            }
            "progress" if v.bytes().all(|b| b.is_ascii_digit()) => {
                if let Ok(n @ 0..=100) = v.parse::<u8>() {
                    progress = Some(n)
                }
            }
            _ => (),
        }
    }
    let state = state?;
    if state != Blocked {
        kind = None
    }
    if !matches!(state, Working | Blocked) {
        progress = None
    }
    Some(Frame::Report(Report {
        id,
        app,
        state,
        kind,
        progress,
        title,
        msg,
    }))
}
#[derive(Default)]
pub struct Scanner {
    esc: bool,
    frame: Option<Vec<u8>>,
}
impl Scanner {
    pub fn feed(&mut self, chunk: &[u8], replay: bool) -> Vec<Frame> {
        let mut out = vec![];
        if replay {
            *self = Self::default();
            return out;
        }
        for &b in chunk {
            if matches!(b, 0x18 | 0x1a) {
                *self = Self::default();
                continue;
            }
            if self.esc {
                self.esc = false;
                match b {
                    b']' => self.frame = Some(vec![]),
                    b'c' => {
                        self.frame = None;
                        out.push(Frame::Reset)
                    }
                    b'\\' => self.finish(&mut out),
                    _ => {
                        self.frame = None;
                        self.esc = b == 27
                    }
                }
                continue;
            }
            match b {
                27 => self.esc = true,
                7 => self.finish(&mut out),
                _ => {
                    if let Some(v) = &mut self.frame {
                        if v.len() < 4092 {
                            v.push(b)
                        } else {
                            self.frame = None
                        }
                    }
                }
            }
        }
        out
    }
    fn finish(&mut self, out: &mut Vec<Frame>) {
        let Some(v) = self.frame.take() else { return };
        let Ok(s) = std::str::from_utf8(&v) else {
            return;
        };
        if s == "133;A" || s.starts_with("133;A;") {
            out.push(Frame::Prompt)
        } else if let Some(frame) = s.strip_prefix("7501;").and_then(parse) {
            out.push(frame)
        }
    }
}

#[cfg(test)]
mod tests;
#[test]
fn queries() {
    let mut t = term::Terminal::configured(20, 5, 0, terminal_config());
    let q=b"\x1b[>0q\x1b[?u\x1b]7501;?\x1b\\\x1b[0c\x1b[?2026$p\x1b_Ga=q;AAA\x1b\\xx\x1b[6n\x1b]10;?\x1b\\\x1b]11;?\x1b\\";
    let got: Vec<_> = q.iter().flat_map(|b| t.feed(&[*b])).collect();
    assert_eq!(got,b"\x1bP>|vibe(1)\x1b\\\x1b[?0u\x1b]7501;?:states=idle,working,done,blocked,error:kinds=permission,question,auth\x07\x1b[?1;2c\x1b[?2026;2$y\x1b[1;3R\x1b]10;rgb:dddd/eeee/ffff\x1b\\\x1b]11;rgb:1010/1818/2020\x1b\\");
    t.replay(q);
    assert!(t.feed(b"").is_empty())
}
