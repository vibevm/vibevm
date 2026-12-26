#![deny(unsafe_code)]
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, io, path::Path};
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Window {
    pub name: String,
    pub remaining: u64,
    pub measured_ms: u64,
    pub fresh_until_ms: u64,
    pub reset_ms: Option<u64>,
}
impl Window {
    pub fn current(&self, now: u64, authenticated: u64) -> bool {
        self.measured_ms >= authenticated
            && self.measured_ms <= now
            && self.reset_ms.is_none_or(|t| t > now)
            && (self.fresh_until_ms > now || self.remaining == 0 && self.reset_ms.is_some())
    }
}
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Totals {
    pub input: u64,
    pub output: u64,
    pub cost_micros: u64,
    pub turns: u64,
}
impl Totals {
    pub(crate) fn add(&mut self, v: Self) {
        self.input = self.input.saturating_add(v.input);
        self.output = self.output.saturating_add(v.output);
        self.cost_micros = self.cost_micros.saturating_add(v.cost_micros);
        self.turns = self.turns.saturating_add(v.turns);
    }
}
#[derive(Default, Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snapshot {
    pub total: Totals,
    pub windows: BTreeMap<String, Window>,
    pub days: BTreeMap<u64, Totals>,
}
impl Snapshot {
    pub fn range(&self, start_day: u64, end_day: u64) -> Totals {
        let mut result = Totals::default();
        for (_, v) in self.days.range(start_day..=end_day.max(start_day)) {
            result.add(*v)
        }
        result
    }
    fn record(&mut self, day: u64, delta: Totals) {
        self.total.add(delta);
        self.days.entry(day).or_default().add(delta)
    }
}
#[derive(Default, Serialize, Deserialize)]
pub struct Ledger {
    accounts: BTreeMap<String, BTreeMap<String, Snapshot>>,
}
impl Ledger {
    pub fn record(
        &mut self,
        provider: &str,
        account: &str,
        now_ms: u64,
        delta: Totals,
        windows: impl IntoIterator<Item = Window>,
    ) {
        let view = self
            .accounts
            .entry(provider.into())
            .or_default()
            .entry(account.into())
            .or_default();
        view.record(now_ms / 86_400_000, delta);
        for w in windows {
            if view
                .windows
                .get(&w.name)
                .is_none_or(|old| old.measured_ms <= w.measured_ms)
            {
                view.windows.insert(w.name.clone(), w);
            }
        }
    }
    pub fn accounts(&self, provider: &str) -> Option<&BTreeMap<String, Snapshot>> {
        self.accounts.get(provider)
    }
    pub fn provider(&self, provider: &str) -> Snapshot {
        let mut view = Snapshot::default();
        if let Some(accounts) = self.accounts(provider) {
            for (account, s) in accounts {
                view.total.add(s.total);
                for (day, delta) in &s.days {
                    view.days.entry(*day).or_default().add(*delta)
                }
                for (name, w) in &s.windows {
                    view.windows
                        .insert(format!("{}:{account}:{name}", account.len()), w.clone());
                }
            }
        }
        view
    }
    pub fn save(&self, path: &Path) -> io::Result<()> {
        let mut f =
            tempfile::NamedTempFile::new_in(path.parent().ok_or(io::ErrorKind::InvalidInput)?)?;
        serde_json::to_writer(&mut f, &(1u8, self))?;
        f.as_file().sync_all()?;
        f.persist(path)?;
        Ok(())
    }
    pub fn load(path: &Path) -> Self {
        std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice::<(u8, Self)>(&b).ok())
            .filter(|(v, _)| *v == 1)
            .map(|(_, data)| data)
            .unwrap_or_default()
    }
}
