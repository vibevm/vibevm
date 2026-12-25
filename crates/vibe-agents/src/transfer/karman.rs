#![deny(unsafe_code)]
use super::Provenance;
use super::{Fragment, SourceKind};
use std::{
    collections::VecDeque,
    fs::{File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};
const LIMIT: usize = 32 * 1024 * 1024;

// Lock a stable sibling: replacement changes the data file inode.
pub(crate) fn lock(path: &Path) -> io::Result<File> {
    let mut name = path.as_os_str().to_owned();
    name.push(".lock");
    let mut options = OpenOptions::new();
    options.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let file = options.open(name)?;
    file.lock()?;
    Ok(file)
}
pub(crate) fn read_rows<T: serde::de::DeserializeOwned>(
    path: &Path,
    limit: usize,
    count: usize,
) -> io::Result<Vec<T>> {
    let meta = match path.symlink_metadata() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(vec![]),
        other => other?,
    };
    if !meta.is_file() || meta.len() > limit as u64 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut bytes = Vec::new();
    File::open(path)?
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Err(io::ErrorKind::InvalidData.into());
    }
    struct Rows<T>(usize, std::marker::PhantomData<T>);
    impl<'de, T: serde::de::DeserializeOwned> serde::de::Visitor<'de> for Rows<T> {
        type Value = Vec<T>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("bounded list")
        }
        fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut seq: A) -> Result<Vec<T>, A::Error> {
            let mut rows = vec![];
            while let Some(item) = seq.next_element()? {
                if rows.len() == self.0 {
                    return Err(serde::de::Error::custom("too many entries"));
                }
                rows.push(item)
            }
            Ok(rows)
        }
    }
    let mut de = serde_json::Deserializer::from_slice(&bytes);
    let result =
        serde::Deserializer::deserialize_seq(&mut de, Rows(count, std::marker::PhantomData))?;
    de.end()?;
    Ok(result)
}
pub(crate) fn replace(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap_or(Path::new(".")))?;
    tmp.write_all(bytes)?;
    tmp.as_file().sync_all()?;
    tmp.persist(path)?;
    Ok(())
}

use vibe_mux::clipboard::{TextAdmission, TextError, WriteQueue};
#[derive(Clone)]
pub struct KarmanEntry {
    pub id: String,
    pub fragment: Fragment,
}
#[derive(serde::Deserialize)]
#[serde(untagged)]
enum Row {
    Current(String, String, Provenance),
    Legacy(String, Provenance),
}
pub struct KarmanStore {
    path: Option<PathBuf>,
    capacity: usize,
    ring: VecDeque<KarmanEntry>,
}
impl Default for KarmanStore {
    fn default() -> Self {
        Self::new(50)
    }
}
impl KarmanStore {
    pub fn new(capacity: usize) -> Self {
        Self {
            path: None,
            capacity,
            ring: VecDeque::new(),
        }
    }
    pub fn open_persisted(path: impl Into<PathBuf>) -> io::Result<Self> {
        let mut store = Self {
            path: Some(path.into()),
            ..Self::default()
        };
        store.reload()?;
        Ok(store)
    }
    /// Refresh the borrowed search snapshot. Mutations refresh under lock automatically.
    pub fn reload(&mut self) -> io::Result<()> {
        if let Some(path) = &self.path {
            let rows = read_rows::<Row>(path, LIMIT, self.capacity)?;
            let mut ring = VecDeque::new();
            let mut ids = std::collections::BTreeSet::new();
            for (i, row) in rows.into_iter().enumerate() {
                let (id, text, provenance) = match row {
                    Row::Current(id, t, p) => (id, t, p),
                    Row::Legacy(t, p) => (format!("legacy-{i}"), t, p),
                };
                if id.is_empty() || !ids.insert(id.clone()) {
                    return Err(io::ErrorKind::InvalidData.into());
                }
                TextAdmission::default()
                    .write(&text)
                    .map_err(|_| io::ErrorKind::InvalidData)?;
                ring.push_back(KarmanEntry {
                    id,
                    fragment: Fragment {
                        text,
                        provenance,
                        secret: false,
                    },
                });
            }
            self.ring = ring;
        }
        Ok(())
    }
    fn mutate<R>(
        &mut self,
        evict: bool,
        change: impl FnOnce(&mut VecDeque<KarmanEntry>) -> R,
    ) -> io::Result<R> {
        let Some(path) = self.path.clone() else {
            return Ok(change(&mut self.ring));
        };
        let _guard = lock(&path)?;
        self.reload()?;
        let mut next = self.ring.clone();
        let result = change(&mut next);
        // Bound total size as well as entry count; evict oldest first.
        let mut bytes = vec![b'['];
        let mut keep = 0;
        for f in &next {
            let row = serde_json::to_vec(&(&f.id, &f.fragment.text, &f.fragment.provenance))?;
            if bytes.len() + row.len() + 2 > LIMIT {
                if !evict || keep == 0 {
                    return Err(io::ErrorKind::InvalidData.into());
                }
                break;
            }
            if keep > 0 {
                bytes.push(b',')
            }
            bytes.extend(row);
            keep += 1;
        }
        bytes.push(b']');
        next.truncate(keep);
        replace(&path, &bytes)?;
        self.ring = next;
        Ok(result)
    }
    pub fn try_remove(&mut self, index: usize) -> io::Result<Option<Fragment>> {
        self.mutate(false, |ring| ring.remove(index).map(|e| e.fragment))
    }
    pub fn remove(&mut self, index: usize) -> Option<Fragment> {
        self.try_remove(index).ok().flatten()
    }
    pub fn capture(&mut self, f: Fragment) -> Result<bool, TextError> {
        self.capture_with_id(f).map(|id| id.is_some())
    }
    pub fn entries(&self) -> &VecDeque<KarmanEntry> {
        &self.ring
    }
    pub fn projection(rows: Vec<KarmanEntry>) -> Self {
        Self {
            ring: rows.into(),
            ..Self::default()
        }
    }
    pub fn remove_by_id(&mut self, id: &str) -> io::Result<Option<Fragment>> {
        self.mutate(false, |ring| {
            let i = ring.iter().position(|e| e.id == id)?;
            ring.remove(i).map(|e| e.fragment)
        })
    }
    pub fn update_provenance(
        &mut self,
        id: &str,
        update: impl FnOnce(&mut Provenance),
    ) -> io::Result<bool> {
        self.mutate(false, |ring| {
            let Some(e) = ring.iter_mut().find(|e| e.id == id) else {
                return false;
            };
            update(&mut e.fragment.provenance);
            true
        })
    }
    pub fn capture_with_id(&mut self, f: Fragment) -> Result<Option<String>, TextError> {
        if f.secret || self.capacity == 0 {
            return Ok(None);
        }
        TextAdmission::default().write(&f.text)?;
        let capacity = self.capacity;
        self.mutate(true, |ring| {
            use std::sync::atomic::{AtomicU64, Ordering};
            static SERIAL: AtomicU64 = AtomicU64::new(0);
            let time = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let id = loop {
                let id = format!(
                    "{time:x}-{:x}-{:x}",
                    std::process::id(),
                    SERIAL.fetch_add(1, Ordering::Relaxed)
                );
                if !ring.iter().any(|e| e.id == id) {
                    break id;
                }
            };
            ring.push_front(KarmanEntry {
                id: id.clone(),
                fragment: f,
            });
            ring.truncate(capacity);
            Some(id)
        })
        .map_err(|_| TextError::Unavailable)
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
        self.ring.iter().map(|e| &e.fragment).filter(move |f| {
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

#[test]
fn shared_snapshots_and_bounds() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ring.json");
    let mut a = KarmanStore::open_persisted(&path).unwrap();
    let mut b = KarmanStore::open_persisted(&path).unwrap();
    a.capture(Fragment::output("first", None, Default::default()))
        .unwrap();
    b.capture(Fragment::output("second", None, Default::default()))
        .unwrap();
    a.reload().unwrap();
    assert_eq!(a.ring.len(), 2);
    assert_eq!(a.remove(0).unwrap().text, "second");
    b.reload().unwrap();
    assert_eq!(b.ring[0].fragment.text, "first");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(path.metadata().unwrap().permissions().mode() & 0o777, 0o600);
    }
    std::fs::write(
        &path,
        serde_json::to_vec(&vec![("a", Provenance::default()); 51]).unwrap(),
    )
    .unwrap();
    assert!(b.reload().is_err());
    File::create(&path)
        .unwrap()
        .set_len(LIMIT as u64 + 1)
        .unwrap();
    assert!(b.reload().is_err());
}

#[test]
fn legacy_ids_survive_interleaved_capture_and_update() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("ring.json");
    std::fs::write(
        &path,
        serde_json::to_vec(&vec![("same", Provenance::default()); 2]).unwrap(),
    )
    .unwrap();
    let mut store = KarmanStore::open_persisted(&path).unwrap();
    let first = store.entries()[0].id.clone();
    let second = store.entries()[1].id.clone();
    assert_ne!(first, second);
    let mut other = KarmanStore::open_persisted(&path).unwrap();
    assert_eq!(other.entries()[1].id, second);
    let new = other
        .capture_with_id(Fragment::output("same", None, Default::default()))
        .unwrap()
        .unwrap();
    assert!(
        store
            .update_provenance(&second, |p| p.agent_id = Some("worker".into()))
            .unwrap()
    );
    assert!(other.remove_by_id(&first).unwrap().is_some());
    store.reload().unwrap();
    assert_eq!(store.entries().len(), 2);
    assert_eq!(store.entries()[0].id, new);
    assert!(store.entries()[0].fragment.provenance.agent_id.is_none());
    assert_eq!(store.entries()[1].id, second);
    assert_eq!(
        store.entries()[1].fragment.provenance.agent_id.as_deref(),
        Some("worker")
    );
}
