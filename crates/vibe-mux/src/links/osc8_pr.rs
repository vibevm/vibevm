#![deny(unsafe_code)]
use super::{Target, file, routing, unc, url};
pub fn classify(s: &str, approval: &unc::Approval) -> Option<Target> {
    if s.starts_with("mailto:") {
        return routing::mailto(s).ok().map(|m| Target::Mail(m.into()));
    }
    if url::scheme(s) {
        let (r, u) = url::scan(s).into_iter().next()?;
        return (r == (0..s.len())).then_some(Target::Web(u));
    }
    if s.contains("://") && !s.starts_with("file:") {
        return None;
    }
    let f = file::parse(s)?;
    let path = f.path.replace('/', "\\");
    if path.starts_with(r"\\") && unc::host(&path).is_none() {
        return None;
    }
    if let Some(host) = unc::host(&path)
        && !approval.allowed(host)
    {
        return None;
    }
    Some(Target::File(f))
}
#[derive(Default)]
pub struct PullRequests {
    carry: Vec<u8>,
    seen: std::collections::BTreeSet<String>,
    escape: u8,
    invalid: bool,
}
impl PullRequests {
    pub fn feed(&mut self, chunk: &[u8]) -> Vec<String> {
        let mut out = vec![];
        for &b in chunk {
            match self.escape {
                1 => {
                    self.escape = 0;
                    match b {
                        b'[' => {
                            self.escape = 2;
                            continue;
                        }
                        b']' | b'\\' => {
                            self.finish(&mut out);
                            continue;
                        }
                        _ => self.invalid = true,
                    }
                }
                2 => {
                    if (64..=126).contains(&b) {
                        self.escape = 0;
                        if b != b'm' {
                            self.invalid = true
                        }
                    }
                    continue;
                }
                _ => (),
            }
            if b == 27 {
                self.escape = 1;
                continue;
            }
            if b.is_ascii_whitespace()
                || matches!(b, 7 | b'"' | b'\'' | b'<' | b'>' | 0x9c)
                    && self.carry.last().is_none_or(|c| *c < 128)
            {
                self.finish(&mut out);
                continue;
            }
            if b.is_ascii_control() {
                self.invalid = true
            }
            self.carry.push(b);
            if self.carry.len() > 512 {
                self.carry.remove(0);
            }
            if ["。", "，", "）", "】", "、"]
                .iter()
                .any(|p| self.carry.ends_with(p.as_bytes()))
            {
                self.carry.truncate(self.carry.len() - 3);
                self.finish(&mut out)
            }
        }
        out
    }
    fn finish(&mut self, out: &mut Vec<String>) {
        if !self.invalid {
            for (_, u) in url::scan(&String::from_utf8_lossy(&self.carry)) {
                if u.rsplit_once("/pull/")
                    .is_some_and(|(_, n)| n.parse::<u64>().is_ok())
                    && self.seen.insert(u.clone())
                {
                    out.push(u)
                }
            }
        }
        self.invalid = false;
        self.carry.clear()
    }
}
#[test]
fn stream() {
    let data = b"\x1b]8;id=42;https://github.com/o/r/pull/42\x1b\\PR\x1b]8;;\x1b\\\n";
    for i in 0..=data.len() {
        let mut d = PullRequests::default();
        let mut v = d.feed(&data[..i]);
        v.extend(d.feed(&data[i..]));
        assert_eq!(v, ["https://github.com/o/r/pull/42"]);
        assert!(d.feed(data).is_empty());
        assert!(
            d.feed(b"https://github.com/o/r/pull/1\x1b[1D2\n")
                .is_empty()
        );
        assert_eq!(
            d.feed("查看https://github.com/o/r/pull/77。完成".as_bytes())
                .len(),
            1
        )
    }
}
