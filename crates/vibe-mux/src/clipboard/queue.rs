#![deny(unsafe_code)]
use super::text::{ClipboardRoute, MAX_TEXT, TextAdmission, TextError};
use std::collections::VecDeque;

struct Write {
    text: String,
    units: usize,
    bytes: usize,
    secret: bool,
}
#[derive(Default)]
pub struct WriteQueue {
    items: VecDeque<Write>,
    units: usize,
    bytes: usize,
    clear: SecretAutoClear,
}
impl WriteQueue {
    pub fn push(&mut self, text: String, extra_bytes: usize) -> Result<(), TextError> {
        self.enqueue(text, extra_bytes, false)
    }
    pub fn write_secret_text(&mut self, text: String) -> Result<(), TextError> {
        self.enqueue(text, 0, true)
    }
    fn enqueue(&mut self, text: String, extra: usize, secret: bool) -> Result<(), TextError> {
        let units = TextAdmission::default().write(&text)?;
        let bytes = text.len().saturating_add(extra);
        if self.items.len() >= 32
            || self.units + units > MAX_TEXT
            || bytes > 3 * MAX_TEXT - self.bytes
        {
            return Err(TextError::Busy);
        }
        self.units += units;
        self.bytes += bytes;
        self.items.push_back(Write {
            text,
            units,
            bytes,
            secret,
        });
        Ok(())
    }
    /// Secret publication requires a readable system clipboard. No fallback to disk.
    pub fn publish_next(
        &mut self,
        mut publish: impl FnMut(&str, bool) -> Result<ClipboardRoute, TextError>,
        clock: impl FnOnce() -> u64,
    ) -> Option<Result<ClipboardRoute, TextError>> {
        let op = self.items.pop_front()?;
        self.units -= op.units;
        self.bytes -= op.bytes;
        Some(publish(&op.text, op.secret).map(|route| {
            self.clear.replace(clock(), op.secret.then_some(op.text));
            route
        }))
    }
    pub fn generation(&self) -> u64 {
        self.clear.generation
    }
    /// Run from the same serialized publisher as writes. Read only once due.
    pub fn expire(
        &mut self,
        generation: u64,
        now: u64,
        read: impl FnOnce() -> Result<String, TextError>,
        publish: impl FnOnce(&str) -> Result<(), TextError>,
    ) -> Result<bool, TextError> {
        if !self.clear.due(generation, now) {
            return Ok(false);
        }
        if self.clear.value.as_deref() == Some(&read()?) {
            publish("")?;
            self.clear.value = None;
            Ok(true)
        } else {
            self.clear.value = None;
            Ok(false)
        }
    }
}
#[derive(Default)]
pub struct SecretAutoClear {
    generation: u64,
    deadline: u64,
    value: Option<String>,
}
impl SecretAutoClear {
    fn replace(&mut self, now: u64, value: Option<String>) {
        self.generation = self.generation.wrapping_add(1);
        self.deadline = now.saturating_add(60000);
        self.value = value;
    }
    fn due(&self, generation: u64, now: u64) -> bool {
        self.value.is_some() && generation == self.generation && now >= self.deadline
    }
}
#[derive(Default)]
pub struct PrimaryPolicy {
    enabled: bool,
    duplicate_until: Option<u64>,
    pending: Option<(u64, String)>,
}
impl PrimaryPolicy {
    pub fn new(local_linux: bool) -> Self {
        Self {
            enabled: local_linux,
            ..Self::default()
        }
    }
    pub fn capture(
        &mut self,
        mut selections: Vec<(usize, usize, &str)>,
        eol: &str,
        password: bool,
        restoring: bool,
        now: u64,
    ) {
        self.pending = None;
        if !self.enabled
            || password
            || restoring
            || selections.is_empty()
            || selections.len() > 65536
        {
            return;
        }
        selections.sort_by_key(|s| (s.0, s.1));
        let mut text = String::new();
        let mut count = 0;
        for (_, _, s) in selections {
            if s.is_empty() {
                return;
            }
            for part in [if text.is_empty() { "" } else { eol }, s] {
                count += part.chars().take(65537).count();
                if count > 65536 {
                    return;
                }
                text.push_str(part)
            }
        }
        if self.read(&text).is_ok() {
            self.pending = Some((now.saturating_add(100), text))
        }
    }
    pub fn take_ready(&mut self, now: u64) -> Option<String> {
        if self.pending.as_ref()?.0 > now {
            return None;
        }
        self.pending.take().map(|p| p.1)
    }
    pub fn read(&self, s: &str) -> Result<usize, TextError> {
        if !self.enabled {
            return Err(TextError::Unavailable);
        }
        TextAdmission::with_limit(262144.try_into().unwrap()).read(s)
    }
    pub fn injected(&mut self, now: u64) {
        if self.enabled {
            self.duplicate_until = Some(now.saturating_add(750))
        }
    }
    pub fn suppress(&mut self, now: u64, x11_native: bool) -> bool {
        x11_native && self.duplicate_until.take().is_some_and(|t| now < t)
    }
}
#[test]
fn secrets() {
    let mut q = WriteQueue::default();
    for t in 0..2 {
        q.write_secret_text("key".into()).unwrap();
        q.publish_next(
            |_, secret| {
                assert!(secret);
                Ok(ClipboardRoute::System)
            },
            || t,
        )
        .unwrap()
        .unwrap();
    }
    for (g, t, s) in [(1, 60001, "key"), (2, 60000, "key"), (2, 60001, "key ")] {
        assert!(!q.expire(g, t, || Ok(s.into()), |_| panic!()).unwrap());
    }
    q.write_secret_text("value".into()).unwrap();
    q.publish_next(|_, _| Ok(ClipboardRoute::System), || 1)
        .unwrap()
        .unwrap();
    assert!(
        q.expire(
            3,
            60001,
            || Ok("value".into()),
            |s| {
                assert!(s.is_empty());
                Ok(())
            }
        )
        .unwrap()
    );
}
#[test]
fn bounds() {
    let mut q = WriteQueue::default();
    assert_eq!(q.push(String::new(), usize::MAX), Err(TextError::Busy));
    for _ in 0..32 {
        q.push("x".into(), 0).unwrap()
    }
    assert_eq!(q.push("x".into(), 0), Err(TextError::Busy));
}
#[test]
fn primary() {
    let mut p = PrimaryPolicy::new(true);
    p.capture(vec![(2, 1, "b"), (1, 3, "a")], "\n", false, false, 10);
    assert!(p.take_ready(109).is_none());
    assert_eq!(p.take_ready(110).as_deref(), Some("a\nb"));
    p.capture(vec![(1, 1, "x")], "", true, false, 10);
    assert!(p.take_ready(200).is_none());
    p.injected(0);
    assert!(!p.suppress(1, false));
    assert!(p.suppress(749, true));
    assert!(!p.suppress(749, true));
}
