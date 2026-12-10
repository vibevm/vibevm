//! Cursor for the SQL subset. JSON literals consume exactly one complete value.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
use serde_json::Value;
pub(super) struct Cursor<'a>(pub &'a str);
impl<'a> Cursor<'a> {
    pub fn eat(&mut self, token: &str) -> bool {
        if let Some(rest) = self.0.trim_start().strip_prefix(token) {
            self.0 = rest;
            true
        } else {
            false
        }
    }
    pub fn ident(&mut self) -> Option<&'a str> {
        let s = self.0.trim_start();
        let n = s
            .bytes()
            .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
            .count();
        if n == 0 || s.as_bytes()[0].is_ascii_digit() {
            return None;
        }
        self.0 = &s[n..];
        Some(&s[..n])
    }
    pub fn json(&mut self) -> Option<Value> {
        let s = self.0.trim_start();
        // A jq ')' is not an allowed serde stream separator after a JSON number.
        // Locate the literal boundary first, then let the strict JSON parser validate it.
        let mut depth = 0usize;
        let (mut quote, mut escape) = (false, false);
        let mut n = 0;
        for b in s.bytes() {
            if quote {
                if escape {
                    escape = false
                } else if b == b'\\' {
                    escape = true
                } else if b == b'"' {
                    quote = false
                }
            } else {
                match b {
                    b',' | b')' | b']' | b'}' if depth == 0 => break,
                    b' ' | b'\t' | b'\n' | b'\r' if depth == 0 => break,
                    b'[' | b'{' => depth += 1,
                    b']' | b'}' => depth = depth.checked_sub(1)?,
                    b'"' => quote = true,
                    _ => (),
                }
            }
            n += 1;
            if !quote && depth == 0 && matches!(b, b'"' | b']' | b'}') {
                break;
            }
        }
        let v = crate::store::strict_json(&s.as_bytes()[..n]).ok()?;
        self.0 = &s[n..];
        Some(v)
    }
    pub fn key(&mut self) -> Option<String> {
        if self.0.trim_start().starts_with('"') {
            Some(self.json()?.as_str()?.to_owned())
        } else {
            Some(self.ident()?.into())
        }
    }
    pub fn path(&mut self) -> Option<Vec<String>> {
        self.eat(".").then_some(())?;
        let mut p = Vec::new();
        if let Some(k) = self.key() {
            p.push(k)
        }
        loop {
            let save = self.0;
            if self.eat("[") {
                if self.eat("]") {
                    self.0 = save;
                    break;
                }
                p.push(self.json()?.as_str()?.into());
                self.eat("]").then_some(())?;
            } else if self.eat(".") {
                p.push(self.key()?)
            } else {
                break;
            }
        }
        Some(p)
    }
}
