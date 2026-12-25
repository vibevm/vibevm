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
pub struct KarmanStore {
    path: Option<PathBuf>,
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
            let rows = read_rows::<(String, Provenance)>(path, LIMIT, self.capacity)?;
            let mut ring = VecDeque::new();
            for (text, provenance) in rows {
                TextAdmission::default()
                    .write(&text)
                    .map_err(|_| io::ErrorKind::InvalidData)?;
                ring.push_back(Fragment {
                    text,
                    provenance,
                    secret: false,
                });
            }
            self.ring = ring;
        }
        Ok(())
    }
    fn mutate<R>(&mut self, change: impl FnOnce(&mut VecDeque<Fragment>) -> R) -> io::Result<R> {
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
            let row = serde_json::to_vec(&(&f.text, &f.provenance))?;
            if bytes.len() + row.len() + 2 > LIMIT {
                if keep == 0 {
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
        self.mutate(|ring| ring.remove(index))
    }
    pub fn remove(&mut self, index: usize) -> Option<Fragment> {
        self.try_remove(index).ok().flatten()
    }
    pub fn capture(&mut self, f: Fragment) -> Result<bool, TextError> {
        if f.secret || self.capacity == 0 {
            return Ok(false);
        }
        TextAdmission::default().write(&f.text)?;
        let capacity = self.capacity;
        self.mutate(|ring| {
            ring.push_front(f);
            ring.truncate(capacity)
        })
        .map_err(|_| TextError::Unavailable)?;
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
    assert_eq!(b.ring[0].text, "first");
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
