#![deny(unsafe_code)]
use super::{Target, file, osc8_pr, routing, unc, url};
use crate::term::Grid;
#[derive(Debug)]
pub struct Link {
    pub start: (usize, usize),
    pub end: (usize, usize),
    pub target: Target,
}
impl Link {
    pub fn active(&self) -> bool {
        !matches!(&self.target,Target::File(f) if f.origin!=file::Origin::Direct)
    }
}
pub fn settle(links: &mut Vec<Link>, verify: impl FnOnce(&[&file::Location]) -> Vec<bool>) {
    let guesses = links
        .iter()
        .filter_map(|l| match &l.target {
            Target::File(f) if !l.active() => Some(f),
            _ => None,
        })
        .collect::<Vec<_>>();
    let mut answers = verify(&guesses).into_iter();
    links.retain_mut(|l| {
        if !l.active()
            && let Target::File(f) = &mut l.target
        {
            if answers.next() != Some(true) {
                return false;
            }
            f.origin = file::Origin::Direct
        }
        true
    })
}
#[derive(Default)]
struct Line {
    text: String,
    positions: Vec<(usize, usize)>,
    explicit: Vec<(std::ops::Range<usize>, String)>,
}
impl Line {
    fn flush(&mut self, out: &mut Vec<Link>, approval: &unc::Approval) {
        let s = &self.text;
        let mut mask = vec![false; s.len()];
        let mut emit = |r: std::ops::Range<usize>, target| {
            if !r.is_empty() {
                out.push(Link {
                    start: self.positions[r.start],
                    end: self.positions[r.end - 1],
                    target,
                })
            }
        };
        for (r, v) in self.explicit.drain(..) {
            mask[r.clone()].fill(true);
            if let Some(t) = osc8_pr::classify(&v, approval) {
                emit(r, t)
            }
        }
        for (r, u) in url::scan(s) {
            if !mask[r.clone()].contains(&true) {
                mask[r.clone()].fill(true);
                emit(r, Target::Web(u))
            }
        }
        for (i, _) in s.match_indices("mailto:") {
            let text = s[i..].split_whitespace().next().unwrap();
            let r = i..i + text.len();
            if !mask[r.clone()].contains(&true) {
                mask[r.clone()].fill(true);
                if routing::mailto(text).is_ok() {
                    emit(r, Target::Mail(text.into()))
                }
            }
        }
        for (r, f) in file::candidates(s, &mut mask) {
            emit(r, Target::File(f))
        }
        self.text.clear();
        self.positions.clear();
    }
}
pub fn scan(grid: &Grid, approval: &unc::Approval) -> Vec<Link> {
    let mut out = vec![];
    let mut line = Line::default();
    let mut framed = false;
    let mut wrapped = false;
    for (y, row) in grid.rows.iter().enumerate() {
        let cells = &row.cells;
        let mut begin = 0;
        let mut end = cells.len();
        let blank = |i: usize| cells[i].text.trim().is_empty() && cells[i].link.is_none();
        while end > 0 && blank(end - 1) {
            end -= 1
        }
        while begin < end && blank(begin) {
            begin += 1
        }
        let boxed = end > begin + 1
            && matches!(cells[begin].text.as_str(), "│" | "┃" | "|")
            && cells[end - 1].text == cells[begin].text;
        if boxed {
            begin += 1;
            end -= 1;
            while begin < end && blank(begin) {
                begin += 1
            }
            while begin < end && blank(end - 1) {
                end -= 1
            }
        }
        let prefix = cells[begin..end]
            .iter()
            .take(8)
            .map(|c| c.text.as_str())
            .collect::<String>();
        if !wrapped && !(boxed && framed && !prefix.starts_with('(') && !url::scheme(&prefix)) {
            line.flush(&mut out, approval)
        }
        framed = boxed;
        wrapped = row.wrapped;
        for (x, c) in cells.iter().enumerate().take(end).skip(begin) {
            if c.continuation {
                continue;
            }
            let i = line.text.len();
            line.text
                .push_str(if c.text.is_empty() { " " } else { &c.text });
            let j = line.text.len();
            line.positions.resize(j, (y, x));
            if let Some(uri) = &c.link {
                if let Some((r, last)) = line.explicit.last_mut()
                    && last == uri.as_ref()
                    && r.end == i
                {
                    r.end = j
                } else {
                    line.explicit.push((i..j, uri.to_string()))
                }
            }
        }
    }
    line.flush(&mut out, approval);
    out.sort_by_key(|l| l.start);
    out
}
#[test]
fn framed() {
    let mut t = crate::term::Terminal::new(60, 4, 0);
    t.feed("│ https://x.org/Foo_( │\r\n│ bar) │\r\n│ (note) │".as_bytes());
    let v = scan(t.grid(), &Default::default());
    assert_eq!(v[0].target, Target::Web("https://x.org/Foo_(bar)".into()));
    assert_eq!(v[0].end.0, 1);
}
