#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A08-pult-and-sets#sets");
use super::*;
use std::{io, path::Path};
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetStore {
    sets: Vec<NamedSet>,
    pub show_pinned_in_groups: bool,
    next: u64,
}
impl Default for SetStore {
    fn default() -> Self {
        Self {
            sets: vec![NamedSet {
                id: PINNED.into(),
                name: "Pinned".into(),
                members: vec![],
                collapsed: false,
                phone_default: false,
            }],
            show_pinned_in_groups: false,
            next: 1,
        }
    }
}
type Change<T = ()> = Result<T, &'static str>;
fn valid(m: &SetMember) -> bool {
    !m.key().host.0.trim().is_empty() && !m.key().id.trim().is_empty()
}
impl SetStore {
    pub fn sets(&self) -> &[NamedSet] {
        &self.sets
    }
    fn get_mut(&mut self, id: &str) -> Change<&mut NamedSet> {
        self.sets
            .iter_mut()
            .find(|s| s.id == id)
            .ok_or("unknown set")
    }
    fn check(&self, id: &str, name: &str) -> Change {
        if name.trim().is_empty()
            || self
                .sets
                .iter()
                .any(|s| s.id != id && s.name == name.trim())
        {
            Err("empty or duplicate name")
        } else {
            Ok(())
        }
    }
    pub fn create(&mut self, name: &str) -> Change<String> {
        self.check("", name)?;
        let id = format!("set-{}", self.next);
        self.next = self.next.checked_add(1).ok_or("set limit")?;
        self.sets.push(NamedSet {
            id: id.clone(),
            name: name.trim().into(),
            members: vec![],
            collapsed: false,
            phone_default: false,
        });
        Ok(id)
    }
    pub fn rename(&mut self, id: &str, name: &str) -> Change {
        self.check(id, name)?;
        self.get_mut(id)?.name = name.trim().into();
        Ok(())
    }
    pub fn delete(&mut self, id: &str) -> Change {
        if id == PINNED {
            return Err("permanent set");
        }
        self.get_mut(id)?;
        self.sets.retain(|s| s.id != id);
        Ok(())
    }
    pub fn add(&mut self, id: &str, m: SetMember) -> Change {
        if !valid(&m) {
            return Err("missing host or id");
        }
        let v = &mut self.get_mut(id)?.members;
        if !v.contains(&m) {
            v.push(m)
        }
        Ok(())
    }
    pub fn remove(&mut self, id: &str, m: &SetMember) -> Change {
        self.get_mut(id)?.members.retain(|x| x != m);
        Ok(())
    }
    pub fn move_member(&mut self, id: &str, idx: usize, new_idx: usize) -> Change {
        let v = &mut self.get_mut(id)?.members;
        if idx.max(new_idx) >= v.len() {
            return Err("invalid position");
        }
        let m = v.remove(idx);
        v.insert(new_idx, m);
        Ok(())
    }
    pub fn toggle_collapsed(&mut self, id: &str) -> Change {
        let s = self.get_mut(id)?;
        s.collapsed = !s.collapsed;
        Ok(())
    }
    pub fn set_phone_default(&mut self, id: Option<&str>) -> Change {
        if let Some(id) = id {
            self.get_mut(id)?;
        }
        for s in &mut self.sets {
            s.phone_default = id == Some(&s.id)
        }
        Ok(())
    }
    pub fn phone_view(&self) -> PhoneSetView {
        PhoneSetView {
            sets: self.sets.clone(),
            selector: self
                .sets
                .iter()
                .find(|s| s.phone_default)
                .map_or(View::All, |s| View::OnlySet(s.id.clone())),
            show_pinned_in_groups: self.show_pinned_in_groups,
        }
    }
    pub fn load(path: &Path) -> io::Result<Self> {
        let bytes = match std::fs::read(path) {
            Ok(b) => b,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e),
        };
        let data: Self = serde_json::from_slice(&bytes)?;
        let mut ids = BTreeSet::new();
        if !data.sets.iter().any(|s| s.id == PINNED)
            || data.sets.iter().filter(|s| s.phone_default).count() > 1
            || data.sets.iter().any(|s| {
                !ids.insert(&s.id)
                    || data.check(&s.id, &s.name).is_err()
                    || (s.id != PINNED
                        && !s
                            .id
                            .strip_prefix("set-")
                            .and_then(|x| x.parse::<u64>().ok())
                            .is_some_and(|n| n < data.next))
                    || !s.members.iter().all(valid)
                    || s.members.iter().collect::<BTreeSet<_>>().len() != s.members.len()
            })
        {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "invalid sets"));
        }
        Ok(data)
    }
    pub fn save(&self, path: &Path) -> io::Result<()> {
        let dir = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        std::fs::create_dir_all(dir)?;
        let mut file = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer(&mut file, self)?;
        file.as_file().sync_all()?;
        file.persist(path)?;
        Ok(())
    }
}
