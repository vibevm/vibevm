#![deny(unsafe_code)]
use std::borrow::Cow;

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum AllowPassthrough {
    #[default]
    Off,
    On,
    All,
}

const PREFIX: &[u8] = b"\x1bPtmux;";
const ESC: u8 = 0x1b;
const MAX_PAYLOAD: usize = 16 * 1024 * 1024;

/// Frame before VTE sees the first doubled ESC. Keep incomplete frames across
/// PTY reads and release nothing until ST, even for an inner OSC ending in BEL.
#[derive(Default)]
pub(super) struct Decoder {
    matched: usize,
    escaped: bool,
    discard: bool,
    payload: Vec<u8>,
}

impl Decoder {
    pub(super) fn decode<'a>(
        &mut self,
        input: &'a [u8],
        policy: AllowPassthrough,
    ) -> Cow<'a, [u8]> {
        if self.matched == 0 && !input.contains(&ESC) {
            return Cow::Borrowed(input);
        }
        let mut out = Vec::with_capacity(input.len());
        for &byte in input {
            if self.matched < PREFIX.len() {
                if byte == PREFIX[self.matched] {
                    self.matched += 1;
                    if self.matched == PREFIX.len() {
                        self.discard = policy == AllowPassthrough::Off;
                    }
                } else {
                    out.extend_from_slice(&PREFIX[..self.matched]);
                    self.matched = usize::from(byte == ESC);
                    if byte != ESC {
                        out.push(byte);
                    }
                }
                continue;
            }
            if self.escaped {
                self.escaped = false;
                match byte {
                    b'\\' => {
                        if !self.discard {
                            out.extend_from_slice(&self.payload);
                        }
                        self.payload.clear();
                        self.matched = 0;
                        continue;
                    }
                    ESC => (),
                    _ => self.discard = true,
                }
            } else if byte == ESC {
                self.escaped = true;
                continue;
            }
            if self.payload.len() == MAX_PAYLOAD {
                self.discard = true;
            }
            if !self.discard {
                self.payload.push(byte);
            }
        }
        Cow::Owned(out)
    }
}
