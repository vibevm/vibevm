#![deny(unsafe_code)]
use super::*;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LegacyDocument {
    schema: u32,
    revision: u64,
    #[serde(deserialize_with = "unique_places")]
    places: BTreeMap<String, model::LegacyPlace>,
}
// BTreeMap's default deserializer silently replaces duplicate checkout keys.
pub(super) fn unique_places<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> Result<BTreeMap<String, T>, D::Error> {
    struct Places<T>(std::marker::PhantomData<T>);
    impl<'de, T: Deserialize<'de>> serde::de::Visitor<'de> for Places<T> {
        type Value = BTreeMap<String, T>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("unique checkout keys")
        }
        fn visit_map<M: serde::de::MapAccess<'de>>(
            self,
            mut map: M,
        ) -> Result<Self::Value, M::Error> {
            let mut places = BTreeMap::new();
            while let Some((id, p)) = map.next_entry()? {
                if places.insert(id, p).is_some() {
                    return Err(serde::de::Error::custom("duplicate checkout key"));
                }
            }
            Ok(places)
        }
    }
    d.deserialize_map(Places(std::marker::PhantomData))
}
#[derive(Deserialize)]
struct Version {
    schema: u32,
}
fn sync_dir(dir: &Path) -> WtResult<()> {
    #[cfg(unix)]
    File::open(dir)
        .and_then(|f| f.sync_all())
        .map_err(|e| WtError::io(dir, e))?;
    Ok(())
}
fn publish(dir: &Path, name: &str, bytes: &[u8], exclusive: bool) -> WtResult<()> {
    let path = dir.join(name);
    if check(&path, false)? && exclusive {
        let mut existing = Vec::new();
        options()
            .read(true)
            .open(&path)
            .and_then(|f| f.take(bytes.len() as u64 + 1).read_to_end(&mut existing))
            .map_err(|e| WtError::io(&path, e))?;
        if existing != bytes {
            return Err(invalid("existing changelists backup differs from schema 1"));
        }
        return sync_dir(dir);
    }
    let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(|e| WtError::io(dir, e))?;
    tmp.write_all(bytes)
        .and_then(|_| tmp.as_file().sync_all())
        .map_err(|e| WtError::io(tmp.path(), e))?;
    if exclusive {
        tmp.persist_noclobber(&path)
    } else {
        tmp.persist(&path)
    }
    .map_err(|e| WtError::io(&path, e.error))?;
    sync_dir(dir)
}
impl ChangelistStore {
    fn load(&self) -> WtResult<(Document, Option<Vec<u8>>)> {
        let path = self.dir().join("changelists.json");
        if !check(&self.dir(), true)? || !check(&path, false)? {
            return Ok((Document::default(), None));
        }
        let mut bytes = vec![];
        options()
            .read(true)
            .open(&path)
            .and_then(|mut f| f.read_to_end(&mut bytes))
            .map_err(|e| WtError::io(&path, e))?;
        let (doc, backup) = match serde_json::from_slice::<Version>(&bytes)
            .map_err(invalid)?
            .schema
        {
            1 => {
                let old: LegacyDocument = serde_json::from_slice(&bytes).map_err(invalid)?;
                debug_assert_eq!(old.schema, 1);
                (
                    Document {
                        schema: 2,
                        revision: old.revision,
                        places: old
                            .places
                            .into_iter()
                            .map(|(id, p)| (id, p.into()))
                            .collect(),
                    },
                    Some(bytes),
                )
            }
            2 => (serde_json::from_slice(&bytes).map_err(invalid)?, None),
            _ => return Err(invalid("unsupported changelists schema")),
        };
        for (id, p) in &doc.places {
            if id.trim().is_empty() {
                return Err(invalid("empty place ID"));
            }
            p.validate()?;
        }
        Ok((doc, backup))
    }
    pub(super) fn read(&self) -> WtResult<Document> {
        Ok(self.load()?.0)
    }
    pub(super) fn change<T>(&self, edit: impl FnOnce(&mut Document) -> WtResult<T>) -> WtResult<T> {
        let dir = self.dir();
        let _lock = super::super::changelist_io::acquire(&dir)?;
        self.change_locked(edit)
    }
    pub(in crate::git_client) fn publish_live(
        &self,
        live: &super::super::live::Live,
        root: &Path,
        lock: &super::super::changelist_io::Lock,
    ) -> WtResult<()> {
        // Called before the index guard publishes, so the undo journal captures
        // exactly this post-image and can roll it back if publication fails.
        let layout = lock
            .1
            .as_ref()
            .ok_or_else(|| invalid("missing commit layout"))?;
        let view = layout.finish(root, live)?;
        self.change_locked(|doc| {
            if let Some(key) =
                super::super::place_id::legacy_place_key(doc.places.keys(), &live.id, root)?
                && key != live.id
            {
                doc.places.remove(&key);
            }
            // A clean checkout with no stored layout needs no entry just
            // to remember HEAD. Creating one would invalidate sibling undo.
            let implicit = PlaceChangelists {
                base_head: view.base_head.clone(),
                ..Default::default()
            };
            if view != implicit || doc.places.contains_key(&live.id) {
                doc.places.insert(live.id.clone(), view);
            }
            Ok(())
        })
    }
    fn change_locked<T>(&self, edit: impl FnOnce(&mut Document) -> WtResult<T>) -> WtResult<T> {
        let dir = self.dir();
        let (before, backup) = self.load()?;
        let mut after = before.clone();
        let result = edit(&mut after)?;
        if before != after || backup.is_some() {
            for (id, p) in &mut after.places {
                if id.trim().is_empty() {
                    return Err(invalid("empty place ID"));
                }
                p.validate()?;
                let prev = before.places.get(id);
                if prev != Some(p) && (prev.is_some() || p.revision == 0) {
                    p.revision = prev
                        .map_or(0, |p| p.revision)
                        .checked_add(1)
                        .ok_or_else(|| invalid("place revision exhausted"))?;
                }
            }
            after.revision = before
                .revision
                .checked_add(1)
                .ok_or_else(|| invalid("changelists revision exhausted"))?;
            let data = serde_json::to_vec(&after).map_err(invalid)?;
            if let Some(bytes) = backup {
                publish(&dir, "changelists.json.v1.bak", &bytes, true)?;
            }
            publish(&dir, "changelists.json", &data, false)?;
        }
        Ok(result)
    }
    /// Resolve aliases in memory, or migrate under the same lock as other writes.
    pub fn checkout_place(
        &self,
        id: &str,
        root: &Path,
        migrate: bool,
    ) -> WtResult<PlaceChangelists> {
        let resolve = |d: &mut Document| {
            let key = super::super::place_id::legacy_place_key(d.places.keys(), id, root)?;
            if let Some(key) = key
                && key != id
            {
                let p = d.places.remove(&key).unwrap();
                d.places.insert(id.into(), p);
            }
            Ok(d.places.get(id).cloned().unwrap_or_default())
        };
        if migrate {
            self.change(resolve)
        } else {
            resolve(&mut self.read()?)
        }
    }
}
