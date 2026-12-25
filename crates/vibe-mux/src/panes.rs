#![deny(unsafe_code)]
use crate::term::Grid;
use std::collections::VecDeque;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Size(pub u16, pub u16);
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Surface {
    Preview,
    Interactive,
    Constrained,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Layout,
    Place,
    Enter,
    Key,
    Take,
}
#[derive(Default, Clone)]
pub struct Ownership {
    recent: VecDeque<(String, Surface, Size, String)>,
    last: Option<Size>,
}
impl Ownership {
    pub fn update(
        &mut self,
        id: &str,
        surface: Surface,
        action: Action,
        size: Size,
    ) -> Option<Size> {
        self.update_labeled(id, surface, action, size, id.to_owned())
    }
    pub fn update_labeled(
        &mut self,
        id: &str,
        surface: Surface,
        action: Action,
        size: Size,
        client_label: String,
    ) -> Option<Size> {
        if surface == Surface::Preview
            || id.is_empty()
            || size.0 == 0
            || size.1 == 0
            || usize::from(size.0) * usize::from(size.1) > 250_000
        {
            return None;
        }
        let owner = self.recent.front().map(|r| r.0.as_str());
        if owner != Some(id)
            && (action == Action::Layout
                || (surface == Surface::Constrained && action != Action::Take))
        {
            if let Some(row) = self.recent.iter_mut().find(|r| r.0 == id) {
                row.2 = size
            }
            return None;
        }
        self.recent.retain(|r| r.0 != id);
        self.recent
            .push_front((id.into(), surface, size, client_label));
        self.changed()
    }
    fn changed(&mut self) -> Option<Size> {
        let size = self.recent.front()?.2;
        (self.last.replace(size) != Some(size)).then_some(size)
    }
    pub fn attached(&self) -> bool {
        !self.recent.is_empty()
    }
    pub fn detach(&mut self, id: &str) -> Option<Size> {
        self.recent.retain(|r| r.0 != id);
        self.changed()
    }
    pub fn banner(&self, id: &str, en: bool) -> Option<String> {
        let (other, kind, _, client_label) = self.recent.front()?;
        if id == other {
            return None;
        }
        Some(match (*kind == Surface::Constrained, en) {
            (true, true) => format!("Size owned by {client_label} · reclaim"),
            (true, false) => format!("Размер задаёт {client_label} · вернуть"),
            (false, true) => "Size owned by another window · take".into(),
            _ => "Размер задаёт другое окно · взять".into(),
        })
    }
}
/// A preview never holds a session or an input channel.
pub fn crop(grid: &Grid, size: Size) -> String {
    let end = grid
        .rows
        .iter()
        .rposition(|r| r.cells.iter().any(|c| !c.text.trim().is_empty()))
        .map_or(0, |i| i + 1);
    grid.rows[end.saturating_sub(size.1.into())..end]
        .iter()
        .take(size.1.into())
        .map(|r| {
            let n = usize::from(size.0);
            let end = if r.cells.get(n).is_some_and(|c| c.continuation) {
                n.saturating_sub(1)
            } else {
                n
            };
            r.cells
                .iter()
                .take(end)
                .filter(|c| !c.continuation)
                .map(|c| if c.text.is_empty() { " " } else { &c.text })
                .collect::<String>()
                .trim_end()
                .to_owned()
        })
        .collect::<Vec<_>>()
        .join("\n")
}
#[test]
fn transfers() {
    use Action::*;
    use Surface::*;
    let mut s = Ownership::default();
    let a = Size(120, 40);
    let b = Size(60, 20);
    assert_eq!(s.update("a", Interactive, Place, a), Some(a));
    assert_eq!(s.update("other", Interactive, Key, b), Some(b));
    assert_eq!(s.detach("other"), Some(a));
    assert_eq!(s.update("b", Preview, Take, b), None);
    assert_eq!(s.update("b", Constrained, Key, b), None);
    assert_eq!(s.update("b", Constrained, Take, b), Some(b));
    assert!(s.banner("a", false).unwrap().contains("вернуть"));
    assert_eq!(s.detach("b"), Some(a));
    assert_eq!(s.detach("a"), None);
}

#[test]
fn latest_rows() {
    let mut t = crate::term::Terminal::new(20, 50, 100);
    for i in 0..45 {
        t.feed(format!("row {i}\r\n").as_bytes());
    }
    assert_eq!(crop(t.grid(), Size(20, 2)), "row 43\nrow 44");
}
