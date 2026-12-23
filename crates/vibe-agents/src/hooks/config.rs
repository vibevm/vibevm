#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A04-hooks#install");
use super::*;
use serde_json::Value;
use std::ops::Range;
// Mask comments in a parsing copy only. Offsets always refer to the original bytes.
struct Document {
    buf: Vec<u8>,
    root: Range<usize>,
}
fn skip(b: &[u8], mut i: usize) -> usize {
    while b.get(i).is_some_and(u8::is_ascii_whitespace) {
        i += 1
    }
    i
}
fn end(b: &[u8], mut i: usize) -> io::Result<usize> {
    let mut depth = 0;
    let mut quoted = false;
    while let Some(&c) = b.get(i) {
        i += 1;
        match c {
            b'\\' if quoted => i += 1,
            b'"' => {
                quoted = !quoted;
                if !quoted && depth == 0 {
                    return Ok(i);
                }
            }
            _ if quoted => (),
            b'[' | b'{' => depth += 1,
            b']' | b'}' if depth > 0 => {
                depth -= 1;
                if depth == 0 {
                    return Ok(i);
                }
            }
            b',' | b']' | b'}' if depth == 0 => return Ok(i - 1),
            _ => (),
        }
    }
    Err(invalid())
}
impl Document {
    fn parse(raw: &str) -> io::Result<Self> {
        let mut b = raw.as_bytes().to_vec();
        if raw.starts_with('\u{feff}') {
            b[..3].fill(b' ')
        }
        let mut i = 0;
        while i < b.len() {
            match b[i] {
                b'"' => i = end(&b, i)?,
                b'/' if b.get(i + 1) == Some(&b'/') => {
                    while i < b.len() && b[i] != b'\n' {
                        b[i] = b' ';
                        i += 1
                    }
                }
                b'/' if b.get(i + 1) == Some(&b'*') => {
                    let j = b[i + 2..]
                        .windows(2)
                        .position(|w| w == b"*/")
                        .ok_or_else(invalid)?
                        + i
                        + 4;
                    b[i..j].fill(b' ');
                    i = j
                }
                _ => i += 1,
            }
        }
        let mut clean = b.clone();
        let mut i = 0;
        while i < b.len() {
            if b[i] == b'"' {
                i = end(&b, i)?;
                continue;
            }
            if b[i] == b',' && matches!(b.get(skip(&b, i + 1)), Some(b'}' | b']')) {
                clean[i] = b' ';
            }
            i += 1
        }
        let v = serde_json::from_slice::<Value>(&clean).map_err(|_| invalid())?;
        if !v.is_object() {
            return Err(invalid());
        }
        let start = skip(&b, 0);
        let root = start..end(&b, start)?;
        Ok(Self { buf: clean, root })
    }
    fn members(
        &self,
        range: Range<usize>,
        object: bool,
    ) -> io::Result<Vec<(String, Range<usize>, Range<usize>)>> {
        let b = &self.buf;
        if b[range.start] != if object { b'{' } else { b'[' } {
            return Err(invalid());
        }
        let mut list = vec![];
        let mut i = skip(b, range.start + 1);
        let mut prev = None;
        let mut seen = std::collections::BTreeSet::new();
        while i < range.end - 1 {
            let start = i;
            let key = if object {
                let j = end(b, i)?;
                let key: String = serde_json::from_slice(&b[i..j])?;
                if !seen.insert(key.clone()) {
                    return Err(invalid());
                }
                i = skip(b, skip(b, j) + 1);
                key
            } else {
                String::new()
            };
            let j = end(b, i)?;
            let after = skip(b, j);
            let comma = b.get(after) == Some(&b',');
            let remove = if comma {
                start..after + 1
            } else {
                prev.unwrap_or(start)..j
            };
            list.push((key, i..j, remove));
            prev = Some(after);
            i = if comma { skip(b, after + 1) } else { after };
        }
        Ok(list)
    }
    fn field(
        &self,
        r: Range<usize>,
        key: &str,
    ) -> io::Result<Option<(Range<usize>, Range<usize>)>> {
        Ok(self
            .members(r, true)?
            .into_iter()
            .find(|(k, _, _)| k == key)
            .map(|(_, v, rm)| (v, rm)))
    }
    fn insert(&self, s: &mut String, r: Range<usize>, entry: &str) {
        let pos = r.start + 1;
        let comma = if skip(&self.buf, pos) == r.end - 1 {
            ""
        } else {
            ","
        };
        s.insert_str(pos, &format!("{entry}{comma}"))
    }
}
pub(super) fn edit(raw: &str, entries: &Value, remove: bool) -> io::Result<String> {
    let mut s = raw.to_owned();
    Document::parse(&s)?;
    for (name, groups) in entries["hooks"].as_object().ok_or_else(invalid)? {
        let owned = &groups[0];
        loop {
            let doc = Document::parse(&s)?;
            let Some((hooks, _)) = doc.field(doc.root.clone(), "hooks")? else {
                if !remove {
                    doc.insert(
                        &mut s,
                        doc.root.clone(),
                        &format!("\"hooks\":{{\"{name}\":{groups}}}"),
                    )
                }
                break;
            };
            let Some((arr, rm)) = doc.field(hooks.clone(), name)? else {
                if !remove {
                    doc.insert(&mut s, hooks, &format!("\"{name}\":{groups}"))
                }
                break;
            };
            let items = doc.members(arr.clone(), false)?;
            let mut matches = vec![];
            for (_, range, del) in &items {
                if serde_json::from_slice::<Value>(&doc.buf[range.clone()])? == *owned {
                    matches.push(del.clone())
                }
            }
            if matches.is_empty() {
                if !remove {
                    doc.insert(&mut s, arr, &owned.to_string())
                }
                break;
            }
            if !remove && matches.len() == 1 {
                break;
            }
            let cut = if items.len() == 1 {
                rm
            } else {
                matches.pop().ok_or_else(invalid)?
            };
            s.replace_range(cut, "");
        }
    }
    if remove && s != raw {
        let doc = Document::parse(&s)?;
        if let Some((h, rm)) = doc.field(doc.root.clone(), "hooks")?
            && doc.members(h, true)?.is_empty()
        {
            s.replace_range(rm, "")
        }
    }
    Document::parse(&s)?;
    Ok(s)
}
