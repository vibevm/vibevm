#![deny(unsafe_code)]
use super::usage::Window;
use std::collections::{BTreeMap, BTreeSet};
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Account {
    pub id: String,
    pub label: String,
    pub runtime: String,
    pub paused: bool,
    pub subscription: bool,
    pub authenticated_ms: u64,
    pub signed_out_ms: Option<u64>,
    pub cooldown_ms: u64,
    pub windows: Vec<Window>,
}
impl Account {
    fn rank(&self, now: u64) -> Option<bool> {
        if self.paused
            || !self.subscription
            || self.cooldown_ms > now
            || self
                .signed_out_ms
                .is_some_and(|t| t >= self.authenticated_ms)
        {
            return None;
        }
        let mut unknown = true;
        for w in &self.windows {
            if w.current(now, self.authenticated_ms) {
                if w.remaining == 0 {
                    return None;
                }
                unknown = false;
            }
        }
        Some(unknown)
    }
}
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct Cut {
    pub source: String,
    pub observed_ms: u64,
    pub reset_ms: u64,
    pub verified_subscription: bool,
}
pub struct Switch {
    from: String,
    to: String,
    revision: u64,
    start: u64,
    cut: Cut,
}
impl Switch {
    pub fn destination(&self) -> &str {
        &self.to
    }
}
#[derive(Debug)]
pub struct Card {
    pub from: String,
    pub to: String,
    pub reset_ms: u64,
}
impl Card {
    pub fn render(&self, ru: bool, local_time: &str) -> String {
        if ru {
            format!(
                "аккаунт: {} → {} · лимит до {local_time}",
                self.from, self.to
            )
        } else {
            format!(
                "account: {} → {} · limit until {local_time}",
                self.from, self.to
            )
        }
    }
}
/// One registry per host, runtime and shared provider pool. All times are milliseconds.
#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct Registry {
    pub automatic: bool,
    provider: String,
    accounts: Vec<Account>,
    active: String,
    revision: u64,
    floor: u64,
    tried: BTreeSet<String>,
    chain_until: u64,
    #[serde(skip)]
    pending_terminals: Option<TerminalPolicy>,
}
impl Registry {
    pub fn new(provider: &str, accounts: Vec<Account>, active: &str) -> Option<Self> {
        if !accounts.iter().any(|a| a.id == active)
            || accounts
                .iter()
                .map(|a| &a.id)
                .collect::<BTreeSet<_>>()
                .len()
                != accounts.len()
        {
            return None;
        }
        Some(Self {
            automatic: false,
            provider: provider.into(),
            accounts,
            active: active.into(),
            revision: 0,
            floor: 0,
            tried: BTreeSet::new(),
            chain_until: 0,
            pending_terminals: None,
        })
    }
    /// Apply the host account preferences before issuing any rotation plans.
    pub fn configure(&mut self, settings: &serde_json::Value, now: u64) {
        if let Some(auto) = settings["automatic_switching"].as_bool() {
            self.automatic = auto;
        }
        if let Some(id) = settings[format!("active_{}", self.provider)].as_str()
            && matches!(self.provider.as_str(), "claude" | "codex")
            && id != self.active
        {
            self.manual(id, now);
        }
        let ids = |key: &str| {
            settings[key]
                .get(&self.provider)
                .unwrap_or(&settings[key])
                .as_array()
        };
        let paused = ids("paused_accounts");
        for account in &mut self.accounts {
            if let Some(paused) = paused {
                account.paused = paused.iter().any(|id| id == &account.id);
            }
            let names = &settings["managed_display_names"];
            if let Some(name) = names
                .get(format!("{}/{}", self.provider, account.id))
                .or_else(|| names.get(&account.id))
                .and_then(serde_json::Value::as_str)
                .filter(|s| !s.trim().is_empty())
            {
                account.label = name.into();
            }
        }
        if let Some(order) = ids("provider_order") {
            self.accounts
                .sort_by_key(|a| order.iter().position(|v| v == &a.id).unwrap_or(usize::MAX));
        }
    }
    pub(crate) fn valid(&self, provider: &str) -> bool {
        self.provider == provider && self.accounts.iter().any(|a| a.id == self.active)
    }
    pub(crate) fn register(&mut self, account: Account) -> bool {
        if self.accounts.iter().any(|a| a.id == account.id) {
            return false;
        }
        self.accounts.push(account);
        self.revision += 1;
        true
    }
    pub fn active(&self) -> &Account {
        self.accounts.iter().find(|a| a.id == self.active).unwrap()
    }
    pub fn accounts(&self) -> &[Account] {
        &self.accounts
    }
    pub fn revision(&self) -> u64 {
        self.revision
    }
    pub fn floor(&self) -> u64 {
        self.floor
    }
    pub fn priority_visible(&self) -> bool {
        self.accounts.len() > 1
    }
    pub fn pause(&mut self, id: &str, value: bool) {
        if let Some(a) = self.accounts.iter_mut().find(|a| a.id == id) {
            a.paused = value;
            self.revision += 1;
        }
    }
    fn reorder(&mut self, id: &str, delta: isize) -> bool {
        if let Some(i) = self.accounts.iter().position(|a| a.id == id)
            && let Some(j) = i.checked_add_signed(delta)
            && j < self.accounts.len()
        {
            self.accounts.swap(i, j);
            self.revision += 1;
            return true;
        }
        false
    }
    pub fn move_up(&mut self, id: &str) -> bool {
        self.reorder(id, -1)
    }
    pub fn move_down(&mut self, id: &str) -> bool {
        self.reorder(id, 1)
    }
    /// Consume once after a successful switch, while the host owns the session lock.
    pub fn take_terminal_policy(&mut self) -> Option<TerminalPolicy> {
        self.pending_terminals.take()
    }
    fn switching_terminals(&mut self) {
        if matches!(self.provider.as_str(), "claude" | "antigravity" | "agy") {
            self.pending_terminals =
                Some(super::placement::Placement::current().switch(&self.provider));
        }
    }
    pub fn manual(&mut self, id: &str, now: u64) -> bool {
        if !self
            .accounts
            .iter()
            .any(|a| a.id == id && a.runtime == self.active().runtime)
        {
            return false;
        }
        if self.active != id {
            self.switching_terminals();
        }
        self.active = id.into();
        self.revision += 1;
        self.floor = self.floor.max(now);
        self.tried.clear();
        self.chain_until = 0;
        true
    }
    /// Only a current, exhausted subscription window with a known reset can
    /// trigger a background switch. A cooldown alone only excludes a target.
    pub(crate) fn sweep_item(&self, now: u64) -> Option<(String, u64, String, Cut)> {
        let active = self.active();
        if !self.automatic
            || !active.subscription
            || active
                .signed_out_ms
                .is_some_and(|t| t >= active.authenticated_ms)
        {
            return None;
        }
        let (reset_ms, observed_ms) = active
            .windows
            .iter()
            .filter(|w| {
                w.remaining == 0
                    && w.measured_ms > self.floor
                    && w.current(now, active.authenticated_ms)
            })
            .filter_map(|w| Some((w.reset_ms?, w.measured_ms)))
            .max()?;
        let cut = Cut {
            source: active.id.clone(),
            observed_ms,
            reset_ms,
            verified_subscription: true,
        };
        // Reconsider when order, pauses, or time-dependent eligibility change.
        let ranks: Vec<_> = self.accounts.iter().map(|a| (&a.id, a.rank(now))).collect();
        let state = format!("{}:{ranks:?}", self.revision);
        Some((self.provider.clone(), self.floor, state, cut))
    }
    pub fn plan(&self, cut: &Cut, now: u64) -> Option<Switch> {
        if !self.automatic
            || !cut.verified_subscription
            || !self.active().subscription
            || cut.source != self.active
            || cut.observed_ms <= self.floor
            || cut.observed_ms > now
            || cut.reset_ms <= now
        {
            return None;
        }
        let continuing = now < self.chain_until;
        let max = if matches!(self.provider.as_str(), "claude" | "codex") {
            3
        } else {
            self.accounts.len() - 1
        };
        if continuing && self.tried.len() >= max {
            return None;
        }
        let target = self
            .accounts
            .iter()
            .filter(|a| {
                a.runtime == self.active().runtime
                    && a.id != self.active
                    && !(continuing && self.tried.contains(&a.id))
            })
            .filter_map(|a| Some((a.rank(now)?, a)))
            .min_by_key(|(unknown, _)| *unknown)?
            .1;
        Some(Switch {
            from: self.active.clone(),
            to: target.id.clone(),
            revision: self.revision,
            start: now,
            cut: cut.clone(),
        })
    }
    /// Drop the plan on failure. No cooldown or handled marker exists before the commit guard.
    pub fn commit(&mut self, s: Switch, now: u64) -> Option<Card> {
        if self.revision != s.revision
            || self.active != s.from
            || now < s.start
            || now - s.start >= 15000
            || self.plan(&s.cut, now)?.to != s.to
        {
            return None;
        }
        let to = self.accounts.iter().find(|a| a.id == s.to)?.label.clone();
        self.switching_terminals();
        let from = self.accounts.iter_mut().find(|a| a.id == s.from)?;
        from.cooldown_ms = from.cooldown_ms.max(s.cut.reset_ms);
        if now >= self.chain_until {
            self.tried.clear();
        }
        self.chain_until = s.cut.reset_ms;
        self.tried.insert(s.from);
        self.active = s.to;
        self.revision += 1;
        Some(Card {
            from: from.label.clone(),
            to,
            reset_ms: s.cut.reset_ms,
        })
    }
}
#[derive(Default)]
pub struct Sweep {
    last: Option<u64>,
    batches: BTreeMap<String, (u64, String, BTreeSet<Cut>, u64)>,
    busy: BTreeMap<Cut, (u64, u8, u64)>,
}
#[derive(PartialEq, Eq, Debug)]
pub enum Busy {
    Retry,
    Inconclusive,
}
impl Sweep {
    pub fn due(
        &mut self,
        now: u64,
        items: impl IntoIterator<Item = (String, u64, String, Cut)>,
    ) -> BTreeMap<String, BTreeSet<Cut>> {
        let mut out = BTreeMap::new();
        if self.last.is_some_and(|t| now.saturating_sub(t) < 10000) {
            return out;
        }
        self.last = Some(now);
        let mut batches = BTreeMap::new();
        for (pool, floor, state, cut) in items {
            let (_, _, cuts) = batches
                .entry(pool)
                .or_insert((floor, state, BTreeSet::new()));
            cuts.insert(cut);
        }
        for (pool, (floor, state, cuts)) in batches {
            if self.batches.get(&pool).is_some_and(|(f, s, c, until)| {
                (*f, s, c) == (floor, &state, &cuts) && *until > now
            }) {
                continue;
            }
            self.batches.insert(
                pool.clone(),
                (floor, state, cuts.clone(), now.saturating_add(300000)),
            );
            out.insert(pool, cuts);
        }
        out
    }
    pub fn failed(&mut self, pool: &str, now: u64) {
        if let Some(row) = self.batches.get_mut(pool) {
            row.3 = now.saturating_add(60000)
        }
    }
    pub fn agy_busy(&mut self, pool: &str, cut: Cut, mid_run: bool, now: u64) -> Busy {
        self.busy.retain(|_, (_, _, until)| *until > now);
        if self.busy.len() >= 1024
            && !self.busy.contains_key(&cut)
            && let Some(key) = self
                .busy
                .iter()
                .min_by_key(|(_, v)| v.2)
                .map(|(k, _)| k.clone())
        {
            self.busy.remove(&key);
        }
        let age = now.saturating_sub(cut.observed_ms);
        let (start, count, until) =
            self.busy
                .entry(cut)
                .or_insert((now, 0, now.saturating_add(300000)));
        if *count >= if mid_run { 2 } else { 4 }
            || now.saturating_sub(*start) >= 45000
            || age >= 60000
        {
            *count = 4;
            return Busy::Inconclusive;
        }
        *count += 1;
        *until = now.saturating_add(300000);
        if let Some(row) = self.batches.get_mut(pool) {
            row.3 = now.saturating_add(10000)
        }
        Busy::Retry
    }
}
#[derive(Default, Debug, PartialEq, Eq, Copy, Clone)]
pub enum TerminalPolicy {
    #[default]
    Ask,
    Restart,
    Keep,
}
impl TerminalPolicy {
    pub fn restart(self, consent: bool) -> bool {
        self == Self::Restart || self == Self::Ask && consent
    }
}
/// Evaluate under the session lock, immediately before releasing its process.
pub struct LiveChat<'a> {
    pub home: &'a str,
    pub live: bool,
    pub turning: bool,
    pub background: bool,
    pub wake_pending: bool,
}
impl LiveChat<'_> {
    pub fn release(&self, registry: &Registry, committed: u64, reauth: Option<&str>) -> bool {
        registry.revision == committed
            && self.live
            && !self.turning
            && !self.background
            && !self.wake_pending
            // Explicit reauthentication is not an account rotation. Preserve legacy
            // chat release when no running-session preference was configured.
            && (reauth.is_some() || super::placement::Placement::current()
                .configured_switch(&registry.provider).is_none_or(|policy| policy.restart(false)))
            && reauth.map_or(self.home != registry.active, |home| self.home == home)
    }
}

#[test]
fn provider_order_and_pauses_are_scoped() {
    let accounts = ["a", "b"].map(|id| Account {
        id: id.into(),
        label: id.into(),
        runtime: id.into(),
        paused: false,
        subscription: true,
        authenticated_ms: 1,
        signed_out_ms: None,
        cooldown_ms: 0,
        windows: vec![],
    });
    let mut r = Registry::new("codex", accounts.into(), "a").unwrap();
    r.configure(&serde_json::json!({"paused_accounts":{"codex":["a"],"claude":["b"]},"provider_order":{"codex":["b"],"claude":["a"]}}),2);
    assert_eq!(r.accounts()[0].id, "b");
    assert!(!r.accounts()[0].paused);
    assert!(r.active().paused);
    r.configure(
        &serde_json::json!({"managed_display_names":{
            "codex/a":"qualified", "a":"wrong", "claude/b":"other provider", "b":"legacy"
        }}),
        3,
    );
    assert_eq!(r.active().label, "qualified");
    assert_eq!(
        r.accounts().iter().find(|a| a.id == "b").unwrap().label,
        "legacy"
    );
}
