#![deny(unsafe_code)]
use super::comments::{Comment, List, Source};
use crate::{
    delivery::*,
    transfer::format_extra::{Review, review},
};
use std::collections::BTreeMap;
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Scope {
    One(String),
    File(String),
    All,
}
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Menu {
    pub host: String,
    pub owner: String,
    pub scope: Scope,
}
impl Menu {
    fn includes(&self, c: &Comment) -> bool {
        !self.owner.is_empty()
            && self.owner == c.worktree_id
            && c.sent_at.is_none()
            && match &self.scope {
                Scope::One(i) => *i == c.id,
                Scope::File(f) => *f == c.file_path,
                Scope::All => true,
            }
    }
}
pub struct Open {
    pub menu: Menu,
    pub nonce: u64,
    pub expires: u64,
}
impl Open {
    pub fn claim(
        slot: &mut Option<Self>,
        host: &str,
        owner: &str,
        nonce: u64,
        now: u64,
    ) -> Option<Menu> {
        let o = slot.as_ref()?;
        (o.menu.host == host && o.menu.owner == owner && nonce == o.nonce && now < o.expires)
            .then(|| slot.take().unwrap().menu)
    }
}
pub fn basename(path: &str) -> &str {
    if path.as_bytes().get(1) == Some(&b':') && path.starts_with(|c: char| c.is_ascii_alphabetic())
    {
        path.rsplit(['/', '\\']).next().unwrap_or(path)
    } else {
        path.rsplit('/').next().unwrap_or(path)
    }
}
pub struct Target {
    pub host: String,
    pub owner: String,
    pub agent: String,
    pub kind: String,
    pub row: Option<usize>,
}
pub fn targets<'a>(menu: &Menu, folder: Option<&str>, items: &'a [Target]) -> Vec<&'a Target> {
    let mut out: Vec<_> = items
        .iter()
        .filter(|t| {
            t.host == menu.host && (t.owner == menu.owner || Some(t.owner.as_str()) == folder)
        })
        .collect();
    out.sort_by_key(|t| (t.owner != menu.owner, t.row.unwrap_or(usize::MAX)));
    out
}
#[derive(Clone)]
pub struct Snapshot(Vec<Comment>);
impl Snapshot {
    pub fn len(&self) -> usize {
        self.0.len()
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn notes(&self) -> &[Comment] {
        &self.0
    }
    pub fn clear(&self, list: &mut List) {
        for c in &self.0 {
            if list.get(&c.id).is_some_and(|n| c.matches(n)) {
                list.remove(&c.id);
            }
        }
    }
    /// Include the reviewed line in an editable draft, not as Markdown source.
    pub fn conversation_draft(mut self) -> Option<String> {
        for note in &mut self.0 {
            if note.source == Some(Source::Diff)
                && let Some(line) = note.selected_text.as_deref().filter(|s| !s.is_empty())
            {
                note.body = format!("+{}\n{}", line.replace("\n", "\n+"), note.body);
            }
        }
        self.prompt(None)
    }
    /// Folder targets pass the repository root in the target's path dialect.
    pub fn prompt(&self, root: Option<&str>) -> Option<String> {
        if self.is_empty() {
            return None;
        }
        let paths: Vec<_> = self
            .0
            .iter()
            .map(|c| {
                root.map_or_else(
                    || c.file_path.clone(),
                    |r| format!("{}/{}", r.trim_end_matches('/'), c.file_path),
                )
            })
            .collect();
        if self.0.iter().any(|c| c.line_number == 0 || c.outdated) {
            let mut parts = Vec::new();
            for (note, path) in self.0.iter().zip(&paths) {
                if note.line_number == 0 || note.outdated {
                    parts.push(format!("{path} ({})\n{}", note.anchor(false), note.body));
                } else {
                    parts.push(Self(vec![note.clone()]).prompt(root)?);
                }
            }
            return Some(parts.join("\n\n"));
        }
        review(
            &self
                .0
                .iter()
                .zip(&paths)
                .map(|(c, path)| Review {
                    path,
                    start: c.start_line.unwrap_or(c.line_number),
                    end: c.line_number,
                    markdown: c
                        .selected_text
                        .as_deref()
                        .filter(|_| c.source != Some(Source::Diff)),
                    comment: &c.body,
                })
                .collect::<Vec<_>>(),
        )
    }
    pub fn composer(&self, id: String, root: Option<&str>) -> Option<Request> {
        Some(Request {
            id,
            text: self.prompt(root)?,
            mode: DeliveryMode::Insert,
            human: true,
        })
    }
}
#[derive(Default)]
pub struct Holds {
    counts: Vec<(Comment, usize)>,
    pending: BTreeMap<String, (Snapshot, DeliveryMode)>,
}
pub enum Settlement {
    Pending,
    Released,
    Removed,
    RetryRemove(Snapshot),
}
impl Settlement {
    pub fn warning(&self, ru: bool) -> Option<&'static str> {
        matches!(self, Self::RetryRemove(_)).then_some(if ru {
            "Заметки отправлены, но остались в списке. Повторить удаление"
        } else {
            "Notes sent but still listed. Retry removal"
        })
    }
}
impl Holds {
    fn held(&self, c: &Comment) -> bool {
        self.counts.iter().any(|(n, _)| n.matches(c))
    }
    pub fn menu(&self, list: &List, menu: &Menu) -> Option<Snapshot> {
        let mut items = list.values().filter(|c| menu.includes(c)).peekable();
        items.peek()?;
        Some(Snapshot(items.filter(|c| !self.held(c)).cloned().collect()))
    }
    pub fn begin(&mut self, list: &List, snapshot: Snapshot, id: &str, mode: DeliveryMode) -> bool {
        if id.is_empty()
            || self.pending.contains_key(id)
            || snapshot.is_empty()
            || snapshot.0.iter().any(|c| {
                self.held(c)
                    || list
                        .get(&c.id)
                        .is_none_or(|n| n.sent_at.is_some() || !n.matches(c))
            })
        {
            return false;
        }
        for c in &snapshot.0 {
            if let Some((_, n)) = self.counts.iter_mut().find(|(note, _)| note.matches(c)) {
                *n += 1
            } else {
                self.counts.push((c.clone(), 1))
            }
        }
        self.pending.insert(id.into(), (snapshot, mode));
        true
    }
    pub fn dispatch(
        &mut self,
        list: &List,
        snapshot: Snapshot,
        request: Request,
        engine: &mut DeliveryEngine,
        port: &mut impl Port,
        stops: &holds::TurnStopRegister,
    ) -> Result<Receipt, Refusal> {
        let id = request.id.clone();
        if !self.begin(list, snapshot, &id, request.mode) {
            return Err(Refusal::Busy);
        }
        let result = engine.deliver(port, stops, request);
        if result.is_err() {
            self.cancel(&id)
        }
        result
    }
    pub fn cancel(&mut self, id: &str) {
        if let Some((s, _)) = self.pending.remove(id) {
            for c in s.0 {
                if let Some((_, n)) = self.counts.iter_mut().find(|(note, _)| note.matches(&c)) {
                    *n -= 1
                }
            }
            self.counts.retain(|(_, n)| *n > 0)
        }
    }
    /// The cleanup callback must compare delivered snapshots on the host and
    /// acknowledge disappearance, not just successful RPC transport.
    pub fn settle(
        &mut self,
        list: &mut List,
        r: &Receipt,
        explicit_queue: bool,
        now: f64,
        cleanup: impl FnOnce(&Snapshot) -> bool,
    ) -> Settlement {
        let id = &r.request_id;
        let Some((s, mode)) = self.pending.get(id) else {
            return Settlement::Released;
        };
        if r.held.is_some() && !explicit_queue {
            return Settlement::Pending;
        }
        let confirmed = r.withheld_for.is_none()
            && ((r.held.is_some() && explicit_queue)
                || (r.input_accepted
                    && match mode {
                        DeliveryMode::Insert => {
                            r.paste_at.is_none()
                                || matches!(r.render, Some(Render::Draft | Render::Quiet))
                        }
                        DeliveryMode::SubmitNow => r.submitted_at.is_some(),
                    }));
        let result = if !confirmed {
            Settlement::Released
        } else if cleanup(s) {
            s.clear(list);
            Settlement::Removed
        } else {
            for c in &s.0 {
                if let Some(n) = list.get_mut(&c.id)
                    && n.matches(c)
                {
                    n.sent_at = Some(if now.is_finite() { now } else { n.created_at })
                }
            }
            Settlement::RetryRemove(s.clone())
        };
        self.cancel(id);
        result
    }
}

#[test]
fn only_markdown_notes_quote_markdown_source() {
    for source in ["diff", "markdown"] {
        let comment = serde_json::from_value(serde_json::json!({"id":"a","worktreeId":"w","filePath":"a.md","lineNumber":1,"body":"note","createdAt":1.0,"selectedText":"excerpt","source":source,"side":"modified"})).unwrap();
        let prompt = Snapshot(vec![comment]).prompt(None).unwrap();
        assert_eq!(prompt.contains("Markdown source:"), source == "markdown");
        assert_eq!(prompt.contains("excerpt"), source == "markdown");
    }
}

#[test]
fn review_range_file_and_drift() {
    let mut range: Comment=serde_json::from_value(serde_json::json!({"id":"a","worktreeId":"w","filePath":"a.rs","startLine":2,"lineNumber":3,"body":"note","createdAt":1.0,"side":"modified"})).unwrap();
    let mut file = range.clone();
    file.id = "b".into();
    file.line_number = 0;
    assert!(!file.valid());
    file.start_line = None;
    assert!(file.valid());
    let before = ["a", "b", "c", "d"];
    let after = ["x", "a", "b", "c", "y"];
    range.refresh(&before, &after);
    file.refresh(&before, &after);
    assert_eq!(range.anchor(false), "3-4");
    assert_eq!(file.anchor(false), "file");
    let text = Snapshot(vec![range.clone(), file.clone()])
        .conversation_draft()
        .unwrap();
    assert!(
        text.contains("3-4") && text.contains("a.rs (file)"),
        "{text}"
    );
    range.refresh(&after, &["a", "b", "y"]);
    assert!(range.outdated && range.anchor(true).contains("устарело"));
    let bytes = serde_json::to_vec(&[range.clone(), file]).unwrap();
    assert_eq!(super::comments::parse("w", &bytes).unwrap()["a"], range);
}
