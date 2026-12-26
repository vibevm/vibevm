#![deny(unsafe_code)]
//! Tab-2 delimited document. View coordinates never become storage order.
pub mod open_external;
mod view;
pub use view::*;
pub const LIMIT: usize = 1_048_576;
pub const LABEL: (&str, &str) = ("Table", "Таблица");
pub const POCKET: (&str, &str) = ("Pocket", "Карман");
#[derive(Default, Clone)]
struct Cell {
    raw: String,
    value: String,
}
impl Cell {
    fn edit(&mut self, v: String, d: char) {
        if self.value == v {
            return;
        }
        self.raw = if v.contains([d, '"', '\r', '\n']) {
            format!("\"{}\"", v.replace('"', "\"\""))
        } else {
            v.clone()
        };
        self.value = v
    }
}
struct Row {
    cells: Vec<Cell>,
    end: String,
}
pub struct Table {
    rows: Vec<Row>,
    original: String,
    delimiter: char,
    pub pane: Pane,
    pub focus: (usize, usize),
    pub dock: Option<String>,
    pub source: bool,
}
fn detect(s: &str, tsv: bool) -> char {
    let mut counts = [0; 3];
    let mut quoted = false;
    let options = if tsv {
        ['\t', ',', ';']
    } else {
        [',', ';', '\t']
    };
    for c in s.chars() {
        if c == '"' {
            quoted = !quoted
        } else if !quoted {
            if matches!(c, '\r' | '\n') {
                break;
            }
            if let Some(i) = options.iter().position(|v| *v == c) {
                counts[i] += 1
            }
        }
    }
    options[(0..3)
        .min_by_key(|i| std::cmp::Reverse(counts[*i]))
        .unwrap_or(0)]
}
fn parse(s: &str, d: char) -> Option<Vec<Row>> {
    let b = s.as_bytes();
    let mut rows = Vec::new();
    let mut cells = Vec::new();
    let mut i = 0;
    loop {
        let start = i;
        let value = if b.get(i) == Some(&b'"') {
            i += 1;
            loop {
                match *b.get(i)? {
                    b'"' if b.get(i + 1) == Some(&b'"') => i += 2,
                    b'"' => {
                        i += 1;
                        break;
                    }
                    _ => i += 1,
                }
            }
            s[start + 1..i - 1].replace("\"\"", "\"")
        } else {
            while i < b.len() && b[i] != d as u8 && !matches!(b[i], b'\r' | b'\n') {
                if b[i] == b'"' {
                    return None;
                }
                i += 1
            }
            s[start..i].to_owned()
        };
        cells.push(Cell {
            value,
            raw: s[start..i].into(),
        });
        if b.get(i) == Some(&(d as u8)) {
            i += 1;
            continue;
        }
        let end = i;
        match b.get(i) {
            Some(b'\r') if b.get(i + 1) == Some(&b'\n') => i += 2,
            Some(b'\r' | b'\n') => i += 1,
            None => {}
            _ => return None,
        }
        rows.push(Row {
            cells: std::mem::take(&mut cells),
            end: s[end..i].into(),
        });
        if i == b.len() {
            break;
        }
    }
    Some(rows)
}
impl Table {
    /// Err is the localized status for the source-mode fallback.
    pub fn open(text: &str, tsv: bool, pane: Pane, ru: bool) -> Result<Self, &'static str> {
        if text.len() > LIMIT {
            return Err(if ru {
                "Таблица строится для файлов до 1 МиБ"
            } else {
                "Table view is built for files up to 1 MiB"
            });
        }
        let body = text.trim_start_matches('\u{feff}');
        let delimiter = pane.delimiter.unwrap_or_else(|| detect(body, tsv));
        let rows = matches!(delimiter, ',' | ';' | '\t' | '|')
            .then(|| parse(body, delimiter))
            .flatten()
            .ok_or(if ru {
                "Не удалось показать таблицу: неверный формат"
            } else {
                "Could not display table: malformed fields"
            })?;
        Ok(Self {
            rows,
            original: text.into(),
            delimiter,
            pane,
            focus: (0, 0),
            dock: None,
            source: false,
        })
    }
    pub fn f3(&mut self) {
        self.dock = None;
        self.source = !self.source
    }
    pub fn enter(&mut self) {
        if self.source {
            return;
        }
        let (r, c) = self.focus;
        if let Some(cell) = self.rows.get_mut(r).and_then(|row| row.cells.get_mut(c)) {
            if let Some(v) = self.dock.take() {
                cell.edit(v, self.delimiter)
            } else {
                self.dock = Some(cell.value.clone())
            }
        }
    }
    pub fn serialize(&self) -> String {
        let mut out = String::from(
            &self.original
                [..self.original.len() - self.original.trim_start_matches('\u{feff}').len()],
        );
        for row in &self.rows {
            for (i, cell) in row.cells.iter().enumerate() {
                if i > 0 {
                    out.push(self.delimiter)
                }
                out.push_str(&cell.raw)
            }
            out.push_str(&row.end)
        }
        out
    }
    pub fn dirty(&self) -> bool {
        self.serialize() != self.original
    }
    /// The writer must compare the original again under its document lock.
    pub fn f2(
        &mut self,
        repeat: bool,
        write: impl FnOnce(&str, &str) -> bool,
    ) -> Result<bool, &'static str> {
        if repeat || self.source {
            return Ok(false);
        }
        if self.dock.is_some() {
            self.enter()
        }
        let next = self.serialize();
        if !write(&self.original, &next) {
            return Err("concurrent edit");
        }
        self.original = next;
        Ok(true)
    }
    pub fn column(&mut self, change: Change) -> bool {
        let len = self.rows[0].cells.len();
        if self.rows.iter().any(|r| r.cells.len() != len) || !change.valid(len) {
            return false;
        }
        self.pane.widths.resize(len, 12);
        change.apply(&mut self.pane.widths, 12);
        let mut indices: Vec<_> = (0..len).collect();
        change.apply(&mut indices, usize::MAX);
        self.focus.1 = indices
            .iter()
            .position(|i| *i == self.focus.1)
            .unwrap_or_else(|| self.focus.1.min(indices.len() - 1));
        for row in &mut self.rows {
            change.apply(&mut row.cells, Cell::default())
        }
        self.pane.sort = None;
        self.pin();
        true
    }
    fn pin(&mut self) {
        self.dock = None;
        self.pane.delimiter = Some(self.delimiter)
    }
    pub fn row(&mut self, change: Change) -> bool {
        let len = self.rows.len();
        if !change.valid(len) {
            return false;
        }
        let mut ends: Vec<_> = self.rows.iter().map(|r| r.end.clone()).collect();
        let ending = ends
            .iter()
            .find(|e| !e.is_empty())
            .cloned()
            .unwrap_or_else(|| "\n".into());
        let last = ends.pop().unwrap_or_default();
        let count = self.rows[0].cells.len();
        let mut indices: Vec<_> = (0..len).collect();
        change.apply(&mut indices, usize::MAX);
        self.focus.0 = indices
            .iter()
            .position(|i| *i == self.focus.0)
            .unwrap_or_else(|| self.focus.0.min(indices.len() - 1));
        change.apply(
            &mut self.rows,
            Row {
                cells: vec![Cell::default(); count],
                end: String::new(),
            },
        );
        ends.resize(self.rows.len() - 1, ending);
        ends.push(last);
        for (r, e) in self.rows.iter_mut().zip(ends) {
            r.end = e
        }
        self.pin();
        true
    }
}
#[derive(Clone, Copy)]
pub enum Change {
    Insert(usize),
    Delete(usize),
    Move(usize, usize),
}
impl Change {
    fn valid(self, n: usize) -> bool {
        match self {
            Self::Insert(i) => i <= n,
            Self::Delete(i) => i < n && n > 1,
            Self::Move(i, j) => i < n && j < n,
        }
    }
    fn apply<T>(self, v: &mut Vec<T>, new: T) {
        match self {
            Self::Insert(i) => v.insert(i, new),
            Self::Delete(i) => {
                v.remove(i);
            }
            Self::Move(i, j) => {
                let item = v.remove(i);
                v.insert(j, item)
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preserve() {
        let s = "\u{feff}\"a\n,b\";h\r\n\"c\"\"d\";x";
        let mut t = Table::open(s, false, Pane::default(), false).unwrap();
        assert_eq!(t.serialize(), s);
        t.focus = (1, 1);
        t.enter();
        t.dock = Some("x;y".into());
        assert!(!t.f2(true, |_, _| panic!()).unwrap());
        assert!(t.f2(false, |_, _| false).is_err());
        assert!(t.dirty());
        assert!(
            t.f2(false, |old, next| old == s
                && next == "\u{feff}\"a\n,b\";h\r\n\"c\"\"d\";\"x;y\"")
                .unwrap()
        );
        assert!(!t.dirty())
    }
    #[test]
    fn fallback() {
        assert!(Table::open(&"a".repeat(LIMIT), false, Pane::default(), false).is_ok());
        for bad in [&"a".repeat(LIMIT + 1), "\"x", "\"a\"b"] {
            assert!(Table::open(bad, false, Pane::default(), true).is_err())
        }
    }
    #[test]
    fn structure() {
        let mut t = Table::open("a|b\n1|2", false, Pane::default(), false).unwrap();
        assert_eq!(t.delimiter, ',');
        t.pane.delimiter = Some('|');
        let mut t = Table::open(&t.original, false, t.pane, false).unwrap();
        assert!(t.column(Change::Move(0, 1)));
        assert_eq!(t.focus, (0, 1));
        assert!(t.row(Change::Insert(2)));
        assert_eq!(t.serialize(), "b|a\n2|1\n|");
    }
}
