#![deny(unsafe_code)]
use super::{Fragment, SourceKind};
use std::collections::VecDeque;
use vibe_mux::clipboard::{TextAdmission, TextError, WriteQueue};
pub struct KarmanStore {
    capacity: usize,
    ring: VecDeque<Fragment>,
}
impl Default for KarmanStore {
    fn default() -> Self {
        Self::new(50)
    }
}
impl KarmanStore {
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity,
            ring: VecDeque::new(),
        }
    }
    pub fn remove(&mut self, index: usize) -> Option<Fragment> {
        self.ring.remove(index)
    }
    pub fn capture(&mut self, f: Fragment) -> Result<bool, TextError> {
        if f.secret || self.capacity == 0 {
            return Ok(false);
        }
        TextAdmission::default().write(&f.text)?;
        self.ring.push_front(f);
        self.ring.truncate(self.capacity);
        Ok(true)
    }
    pub fn copy(&mut self, f: Fragment, q: &mut WriteQueue) -> Result<(), TextError> {
        if f.secret {
            return q.write_secret_text(f.text);
        }
        let text = f.text.clone();
        self.capture(f)?;
        q.push(text, 0)
    }
    pub fn search(
        &self,
        kind: Option<SourceKind>,
        agent: Option<&str>,
        query: &str,
    ) -> impl Iterator<Item = &Fragment> {
        let needle = query.to_lowercase();
        self.ring.iter().filter(move |f| {
            let p = &f.provenance;
            kind.is_none_or(|k| k == p.source_kind)
                && agent.is_none_or(|a| Some(a) == p.agent_id.as_deref())
                && (needle.is_empty()
                    || [
                        Some(&f.text),
                        p.path.as_ref(),
                        p.url.as_ref(),
                        p.terminal_title.as_ref(),
                    ]
                    .into_iter()
                    .flatten()
                    .any(|s| s.to_lowercase().contains(&needle)))
        })
    }
}
#[test]
fn history() {
    let mut store = KarmanStore::new(1);
    let mut f = Fragment::default();
    f.provenance.agent_id = Some("a".into());
    for t in ["a", "Тест"] {
        f.text = t.into();
        store.capture(f.clone()).unwrap();
    }
    f.secret = true;
    store.copy(f, &mut WriteQueue::default()).unwrap();
    assert_eq!(store.search(None, None, "").count(), 1);
    assert_eq!(
        store
            .search(Some(SourceKind::Output), Some("a"), "те")
            .count(),
        1
    );
    assert_eq!(store.search(None, Some("b"), "").count(), 0);
}
