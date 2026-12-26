#![deny(unsafe_code)]
use super::{WhitespaceMode, myers};
use std::{
    collections::BTreeMap,
    ops::Range,
    sync::atomic::{AtomicU64, Ordering},
};

pub const DEFAULT_DIFF_MAX_BYTES: usize = 512 * 1024;
pub const DEFAULT_DIFF_MAX_LINES: usize = 10_000;
pub const HARD_DIFF_MAX_BYTES: usize = 10 * 1024 * 1024;

#[derive(Debug, Clone)]
pub enum DiffLimitState {
    Ready(DiffDocument),
    TooLarge {
        bytes: usize,
        lines: usize,
        hard_capped: bool,
    },
    Binary,
    Loading(String),
    Empty(String),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DiffKind {
    Context,
    Removed,
    Added,
    Modified,
    Conflict,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SourceLine {
    pub number: usize,
    pub text: String,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Pair {
    pub old_idx: Option<usize>,
    pub new_idx: Option<usize>,
    pub kind: DiffKind,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ChangeBlock {
    pub pairs: Range<usize>,
    pub start_old: usize,
    pub start_new: usize,
    pub old_count: usize,
    pub new_count: usize,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DiffDocument {
    pub rev: u64,
    pub whitespace: WhitespaceMode,
    pub old: Vec<SourceLine>,
    pub new: Vec<SourceLine>,
    pub pairs: Vec<Pair>,
    pub changes: Vec<ChangeBlock>,
}

pub type Coordinates = (Option<usize>, Option<usize>);
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckState {
    None,
    Partial,
    All,
}
#[derive(Debug, Clone)]
pub struct HunkCheckbox {
    pub state: CheckState,
    pub expanded: bool,
    pub hunk_indices: Vec<usize>,
}
#[derive(Debug, Clone, Copy)]
pub struct LineCheckbox(pub bool);
#[derive(Debug, Default, Clone)]
pub struct SelectionOverlay {
    pub stage: BTreeMap<usize, CheckState>,
    pub hunks: BTreeMap<usize, HunkCheckbox>,
    pub lines: BTreeMap<Coordinates, LineCheckbox>,
}

impl DiffDocument {
    fn empty(whitespace: WhitespaceMode) -> Self {
        static REV: AtomicU64 = AtomicU64::new(1);
        Self {
            rev: REV.fetch_add(1, Ordering::Relaxed),
            whitespace,
            old: vec![],
            new: vec![],
            pairs: vec![],
            changes: vec![],
        }
    }
    pub fn coordinates(&self, p: Pair) -> Coordinates {
        (
            p.old_idx.map(|i| self.old[i].number),
            p.new_idx.map(|i| self.new[i].number),
        )
    }
    /// Call on the source worker, not during paint. Coordinates are one-based.
    pub fn compare(
        old: &str,
        new: &str,
        mode: WhitespaceMode,
        show_anyway: bool,
    ) -> DiffLimitState {
        let bytes = old.len().max(new.len());
        let lines = old.lines().count().max(new.lines().count());
        let hard_capped = bytes > HARD_DIFF_MAX_BYTES;
        if hard_capped
            || !show_anyway && (bytes > DEFAULT_DIFF_MAX_BYTES || lines > DEFAULT_DIFF_MAX_LINES)
        {
            return DiffLimitState::TooLarge {
                bytes,
                lines,
                hard_capped,
            };
        }
        if old.contains('\0') || new.contains('\0') {
            return DiffLimitState::Binary;
        }
        let mut doc = Self::empty(mode);
        let keys = |s: &str, side: &mut Vec<SourceLine>| {
            let mut keys = vec![];
            for (i, text) in s.split_inclusive('\n').enumerate() {
                let raw = text.strip_suffix('\n').unwrap_or(text);
                side.push(SourceLine {
                    number: i + 1,
                    text: raw.to_owned(),
                });
                if mode == WhitespaceMode::BlankLines && raw.trim().is_empty() {
                    continue;
                }
                let key = match mode {
                    WhitespaceMode::Trailing => raw.trim_end().to_owned(),
                    WhitespaceMode::All => raw.chars().filter(|c| !c.is_whitespace()).collect(),
                    _ => raw.to_owned(),
                };
                keys.push((i, (key, text.ends_with('\n'))));
            }
            keys
        };
        let a = keys(old, &mut doc.old);
        let b = keys(new, &mut doc.new);
        let left = a.iter().map(|x| &x.1).collect::<Vec<_>>();
        let right = b.iter().map(|x| &x.1).collect::<Vec<_>>();
        let (mut x, mut y) = (0, 0);
        for (i, j) in myers::matches(&left, &right)
            .into_iter()
            .chain([(a.len(), b.len())])
        {
            let u = a.get(i).map_or(doc.old.len(), |t| t.0);
            let v = b.get(j).map_or(doc.new.len(), |t| t.0);
            let ignored = mode == WhitespaceMode::BlankLines
                && doc.old[x..u]
                    .iter()
                    .chain(&doc.new[y..v])
                    .all(|l| l.text.trim().is_empty());
            doc.append(x..u, y..v, ignored);
            if i < a.len() {
                doc.append(u..u + 1, v..v + 1, true);
            }
            (x, y) = (u + 1, v + 1);
        }
        DiffLimitState::Ready(doc)
    }
    fn append(&mut self, a: Range<usize>, b: Range<usize>, context: bool) {
        let size = a.len().max(b.len());
        if size == 0 {
            return;
        }
        if !context {
            let start = |side: &[SourceLine], range: &Range<usize>| {
                side.get(range.start).map_or_else(
                    || side.last().map_or(0, |l| l.number),
                    |l| l.number.saturating_sub(usize::from(range.is_empty())),
                )
            };
            self.changes.push(ChangeBlock {
                pairs: self.pairs.len()..self.pairs.len() + size,
                start_old: start(&self.old, &a),
                start_new: start(&self.new, &b),
                old_count: a.len(),
                new_count: b.len(),
            });
        }
        for i in 0..size {
            let old_idx = (i < a.len()).then_some(a.start + i);
            let new_idx = (i < b.len()).then_some(b.start + i);
            let kind = if context {
                DiffKind::Context
            } else if old_idx.is_none() {
                DiffKind::Added
            } else if new_idx.is_none() {
                DiffKind::Removed
            } else {
                DiffKind::Modified
            };
            self.pairs.push(Pair {
                old_idx,
                new_idx,
                kind,
            });
        }
    }
    /// A single file's unified patch. Never manufacture omitted context.
    pub fn from_patch(patch: &str, show_anyway: bool) -> DiffLimitState {
        let bytes = patch.len();
        let lines = patch.lines().count();
        let hard_capped = bytes > HARD_DIFF_MAX_BYTES;
        if hard_capped
            || !show_anyway && (bytes > DEFAULT_DIFF_MAX_BYTES || lines > DEFAULT_DIFF_MAX_LINES)
        {
            return DiffLimitState::TooLarge {
                bytes,
                lines,
                hard_capped,
            };
        }
        let mut doc = Self::empty(WhitespaceMode::None);
        let mut iter = patch.lines().peekable();
        while let Some(line) = iter.next() {
            if line.starts_with("Binary files ") || line.starts_with("GIT binary patch") {
                return DiffLimitState::Binary;
            }
            let Some(header) = line.strip_prefix("@@ -") else {
                continue;
            };
            let Some((old, new)) = header
                .split_once(" @@")
                .and_then(|(h, _)| h.split_once(" +"))
            else {
                continue;
            };
            let parse = |s: &str| {
                let (n, count) = s.split_once(',').unwrap_or((s, "1"));
                Some((n.parse::<usize>().ok()?, count.parse::<usize>().ok()?))
            };
            let (Some((mut x, mut a)), Some((mut y, mut b))) = (parse(old), parse(new)) else {
                continue;
            };
            while (a > 0 || b > 0) && iter.peek().is_some() {
                let (u, v) = (doc.old.len(), doc.new.len());
                let context = iter.peek().is_some_and(|s| s.starts_with(' '));
                while let Some(s) = iter.peek().copied() {
                    if s.starts_with("\\ ") {
                        iter.next();
                        continue;
                    }
                    if context != s.starts_with(' ') {
                        break;
                    }
                    let left = context || s.starts_with('-');
                    let right = context || s.starts_with('+');
                    if (!left && !right) || (left && a == 0) || (right && b == 0) {
                        break;
                    }
                    if left {
                        doc.old.push(SourceLine {
                            number: x,
                            text: s[1..].into(),
                        });
                        x = x.saturating_add(1);
                        a -= 1;
                    }
                    if right {
                        doc.new.push(SourceLine {
                            number: y,
                            text: s[1..].into(),
                        });
                        y = y.saturating_add(1);
                        b -= 1;
                    }
                    iter.next();
                }
                if (u, v) == (doc.old.len(), doc.new.len()) {
                    break;
                }
                doc.append(u..doc.old.len(), v..doc.new.len(), context);
                if !context && let Some(c) = doc.changes.last_mut() {
                    if c.old_count == 0 {
                        c.start_old = x.saturating_sub(usize::from(!old.ends_with(",0")));
                    }
                    if c.new_count == 0 {
                        c.start_new = y.saturating_sub(usize::from(!new.ends_with(",0")));
                    }
                }
            }
        }
        DiffLimitState::Ready(doc)
    }
}

/// Display only: never feed the annotated bytes to a patch writer.
pub(crate) fn link_text(path: &std::path::Path) -> std::io::Result<Vec<u8>> {
    let target = std::fs::read_link(path)?;
    let target = target.to_string_lossy();
    #[cfg(windows)]
    let target = target.replace(char::from(92), "/");
    Ok(format!("symlink -> {target}").into_bytes())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LfsPointer {
    pub oid: String,
    pub size: u64,
}
impl LfsPointer {
    fn parse(bytes: &[u8]) -> Option<Self> {
        if bytes.len() > 1024 {
            return None;
        }
        let mut lines = std::str::from_utf8(bytes).ok()?.lines();
        if lines.next()? != "version https://git-lfs.github.com/spec/v1" {
            return None;
        }
        let oid = lines.next()?.strip_prefix("oid sha256:")?;
        let size = lines.next()?.strip_prefix("size ")?;
        if lines.next().is_some()
            || oid.len() != 64
            || !oid.bytes().all(|b| b.is_ascii_hexdigit())
            || !size.bytes().all(|b| b.is_ascii_digit())
        {
            return None;
        }
        Some(Self {
            oid: oid.into(),
            size: size.parse().ok()?,
        })
    }
}

pub(crate) fn compare_blobs(
    a: &[u8],
    b: &[u8],
    mode: WhitespaceMode,
    show: bool,
) -> DiffLimitState {
    let bytes = a.len().max(b.len());
    if bytes > HARD_DIFF_MAX_BYTES {
        return DiffLimitState::TooLarge {
            bytes,
            lines: 0,
            hard_capped: true,
        };
    }

    if [a, b]
        .iter()
        .any(|side| side[..side.len().min(8192)].contains(&0))
    {
        return DiffLimitState::Binary;
    }
    match (std::str::from_utf8(a), std::str::from_utf8(b)) {
        (Ok(x), Ok(y)) => DiffDocument::compare(x, y, mode, show),
        _ => DiffLimitState::Binary,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ComparisonSummary {
    Lfs([Option<LfsPointer>; 2]),
    UnbornHead,
    InvalidBase(String),
    ReadyEmpty,
}
impl ComparisonSummary {
    pub fn pointers(a: &[u8], b: &[u8]) -> Option<Self> {
        let pointers = [a, b].map(LfsPointer::parse);
        pointers
            .iter()
            .any(Option::is_some)
            .then_some(Self::Lfs(pointers))
    }
    pub fn message(&self, lang: super::UiLang) -> String {
        match self {
            Self::Lfs(_) => "Git LFS".into(),
            Self::UnbornHead => lang
                .tr(
                    "Unborn HEAD: no commits yet",
                    "HEAD ещё не создан: нет коммитов",
                )
                .into(),
            Self::InvalidBase(base) => format!(
                "{}: {base}",
                lang.tr("Invalid base", "Недопустимая база сравнения")
            ),
            Self::ReadyEmpty => lang
                .tr(
                    "0 changes · 0 ahead · 0 behind",
                    "0 изменений · опережение: 0 · отставание: 0",
                )
                .into(),
        }
    }
}
