#![deny(unsafe_code)]
use std::collections::HashSet;
pub const LABEL: (&str, &str) = ("Open in external app", "Открыть во внешнем");
pub const PRESETS: [(&str, &str); 4] = [
    ("VS Code", "code"),
    ("Cursor", "cursor"),
    ("Zed", "zed"),
    ("Antigravity IDE", "antigravity"),
];
/// Host preferences only; never included in portable document state.
#[derive(Debug)]
pub struct HostApp {
    pub id: String,
    pub label: String,
    pub command: String,
}
pub fn local_apps(
    local_desktop: bool,
    rows: &[(&str, &str, &str)],
    resolved: impl Fn(&str) -> bool,
) -> Vec<HostApp> {
    if !local_desktop {
        return vec![];
    }
    let mut seen = HashSet::new();
    rows.iter()
        .enumerate()
        .filter_map(|(i, (id, label, command))| {
            let (label, command) = (label.trim(), command.trim());
            let id = if id.trim().is_empty() {
                format!("app-{i}")
            } else {
                id.trim().to_owned()
            };
            if label.is_empty()
                || command.is_empty()
                || [&id, label, command]
                    .iter()
                    .any(|v| v.chars().any(char::is_control))
                || !seen.insert(id.clone())
            {
                return None;
            }
            Some(HostApp {
                id,
                label: label.into(),
                command: command.into(),
            })
        })
        .take(8)
        .filter(|a| resolved(&a.command))
        .collect()
}
pub fn preferred<'a>(visual: Option<&'a str>, editor: Option<&'a str>) -> Option<&'a str> {
    [visual, editor]
        .into_iter()
        .flatten()
        .map(str::trim)
        .find(|s| !s.is_empty())
}
#[derive(Clone, PartialEq, Debug)]
pub struct Location {
    pub document: String,
    pub byte: usize,
}
pub struct Symbol {
    pub name: String,
    pub target: Location,
    pub children: Vec<Symbol>,
}
pub fn outline<'a>(symbols: &'a [Symbol], query: &str) -> Vec<&'a Symbol> {
    let mut stack: Vec<_> = symbols.iter().rev().collect();
    let q = query.to_lowercase();
    let mut result = vec![];
    while let Some(node) = stack.pop() {
        if node.name.to_lowercase().contains(&q) {
            result.push(node)
        }
        stack.extend(node.children.iter().rev())
    }
    result
}
#[derive(Default)]
pub struct History {
    entries: Vec<Location>,
    cursor: usize,
}
impl History {
    pub fn jump(&mut self, location: Location) {
        if self.entries.get(self.cursor) == Some(&location) {
            return;
        }
        self.entries.truncate(self.cursor + 1);
        self.cursor = self.entries.len();
        self.entries.push(location)
    }
    pub fn alt_arrow(&mut self, tab: u8, right: bool) -> Option<&Location> {
        if tab != 2 {
            return None;
        }
        let next = if right {
            self.cursor + 1
        } else {
            self.cursor.checked_sub(1)?
        };
        let result = self.entries.get(next)?;
        self.cursor = next;
        Some(result)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local() {
        let rows = [
            ("x", " A ", " code "),
            ("x", "B", "zed"),
            ("", "C", "missing"),
        ];
        assert_eq!(local_apps(true, &rows, |s| s == "code").len(), 1);
        assert!(local_apps(false, &rows, |_| panic!()).is_empty());
        assert_eq!(
            local_apps(true, &[("", "label", "app"); 12], |_| true).len(),
            8
        );
        assert_eq!(preferred(Some("v"), Some("e")), Some("v"))
    }
    #[test]
    fn scoped() {
        let mut h = History::default();
        for byte in 0..3 {
            h.jump(Location {
                document: "a".into(),
                byte,
            })
        }
        assert!(h.alt_arrow(1, false).is_none());
        assert_eq!(h.alt_arrow(2, false).unwrap().byte, 1);
        assert_eq!(h.alt_arrow(2, true).unwrap().byte, 2)
    }
}
