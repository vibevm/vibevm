#![deny(unsafe_code)]
use super::{
    super::{Column, DataTable, Width},
    Table,
};
use std::{cmp::Ordering, collections::VecDeque};
pub const VIEW_ONLY: (&str, &str) = (
    "Sorting and filtering do not modify the file",
    "Сортировка и фильтр не меняют файл",
);
#[derive(Default, Clone, PartialEq)]
pub struct Pane {
    pub delimiter: Option<char>,
    pub widths: Vec<u16>,
    pub filter: String,
    pub sort: Option<(usize, bool)>,
}
#[derive(Default)]
pub struct PaneCache(VecDeque<((String, u64, char), Pane)>);
impl PaneCache {
    pub fn remember(&mut self, key: (String, u64, char), pane: Pane) {
        self.0.retain(|(k, _)| k != &key);
        if pane != Pane::default() {
            self.0.push_front((key, pane));
            self.0.truncate(64)
        }
    }
    pub fn recall(&mut self, key: (String, u64, char)) -> Pane {
        let Some(i) = self.0.iter().position(|(k, _)| k == &key) else {
            return Pane::default();
        };
        let item = self.0.remove(i).unwrap();
        let value = item.1.clone();
        self.0.push_front(item);
        value
    }
}
fn number(s: &str) -> Option<f64> {
    s.parse::<f64>().ok().filter(|v| v.is_finite())
}
impl Table {
    fn value(&self, r: usize, c: usize) -> &str {
        self.rows[r].cells.get(c).map_or("", |v| &v.value)
    }
    pub fn visible(&self, compare: impl Fn(&str, &str) -> Ordering) -> Vec<usize> {
        let q = self.pane.filter.to_lowercase();
        let mut rows: Vec<_> = (1..self.rows.len())
            .filter(|&i| {
                q.is_empty()
                    || self.rows[i]
                        .cells
                        .iter()
                        .any(|c| c.value.to_lowercase().contains(&q))
            })
            .collect();
        if let Some((col, desc)) = self.pane.sort {
            let numeric = (1..self.rows.len()).all(|i| {
                let v = self.value(i, col);
                number(v).is_some() || !v.chars().any(|c| c.is_ascii_digit())
            });
            rows.sort_by(|&i, &j| {
                let (a, b) = (self.value(i, col), self.value(j, col));
                let order = if numeric {
                    match (number(a), number(b)) {
                        (Some(x), Some(y)) => x.partial_cmp(&y).unwrap_or(Ordering::Equal),
                        (Some(_), None) => compare("0", b),
                        (None, Some(_)) => compare(a, "0"),
                        _ => Ordering::Equal,
                    }
                } else {
                    Ordering::Equal
                }
                .then_with(|| compare(a, b));
                if desc { order.reverse() } else { order }
            })
        }
        rows.insert(0, 0);
        rows
    }
    pub fn grid(&self, order: &[usize]) -> DataTable<'_> {
        let cols = self.rows[0]
            .cells
            .iter()
            .enumerate()
            .map(|(i, c)| {
                Column::new(
                    c.value.as_str(),
                    Width::Fixed(self.pane.widths.get(i).copied().unwrap_or(12)),
                )
            })
            .collect();
        let rows = order
            .iter()
            .skip(1)
            .filter_map(|&r| self.rows.get(r))
            .map(|row| row.cells.iter().map(|c| c.value.as_str().into()).collect())
            .collect();
        let grid = DataTable::new(cols, rows);
        if let Some(i) = order.iter().skip(1).position(|r| *r == self.focus.0) {
            grid.selected(i)
        } else {
            grid
        }
    }
    pub fn pocket(
        &self,
        order: &[usize],
        a: (usize, usize),
        b: (usize, usize),
    ) -> Option<Vec<Vec<String>>> {
        let rows = order.get(a.0.min(b.0)..=a.0.max(b.0))?;
        rows.iter()
            .map(|&r| {
                Some(
                    self.rows
                        .get(r)?
                        .cells
                        .get(a.1.min(b.1)..=a.1.max(b.1))?
                        .iter()
                        .map(|c| c.value.clone())
                        .collect(),
                )
            })
            .collect()
    }
    pub fn tab(&mut self, order: &[usize], reverse: bool) {
        let Some(i) = order.iter().position(|&r| r == self.focus.0) else {
            return;
        };
        let (r, c) = self.focus;
        if reverse {
            if c > 0 {
                self.focus.1 -= 1
            } else if i > 0 {
                let prev = order[i - 1];
                self.focus = (prev, self.rows[prev].cells.len() - 1)
            }
        } else if c + 1 < self.rows[r].cells.len() {
            self.focus.1 += 1
        } else if let Some(&next) = order.get(i + 1) {
            self.focus = (next, 0)
        }
    }
}
/// Candidate only: the host link policy still authorizes the open.
pub fn http(value: &str) -> Option<&str> {
    value.split_whitespace().find(|s| {
        ["https://", "http://"].iter().any(|scheme| {
            s.strip_prefix(scheme).is_some_and(|tail| {
                !tail.is_empty() && !tail.starts_with('/') && !tail.chars().any(char::is_control)
            })
        })
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sorted() {
        let mut t =
            Table::open("id,x\n1,ok\n-10,ok\n-5,bad", false, Pane::default(), false).unwrap();
        t.pane.sort = Some((0, false));
        t.pane.filter = "ok".into();
        let order = t.visible(str::cmp);
        assert_eq!(order, [0, 2, 1]);
        assert_eq!(t.pocket(&order, (1, 0), (2, 1)).unwrap()[0], ["-10", "ok"]);
        t.focus = (1, 1);
        t.tab(&order, false);
        assert_eq!(t.focus, (1, 1));
        assert!(!t.dirty());
        let _ = t.grid(&order);
    }
    #[test]
    fn pane() {
        let mut c = PaneCache::default();
        c.remember(
            ("host:f".into(), 1, ','),
            Pane {
                widths: vec![10],
                ..Pane::default()
            },
        );
        assert!(c.recall(("host:f".into(), 2, ',')).widths.is_empty());
        assert_eq!(http("see https://example.org"), Some("https://example.org"));
        assert_eq!(http("file:///a"), None)
    }
}
