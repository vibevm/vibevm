#![deny(unsafe_code)]
use crate::Tier1Agent;
use std::{io, time::Duration};
#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Off,
    WhileWorking,
    Always,
}
#[derive(Default)]
pub struct Power {
    pub mode: Mode,
    pub prevent_display_sleep: bool,
    pub team_block: bool,
}
/// The backend returns a live OS assertion whose Drop releases it.
pub trait Assertion: Send {
    fn held(&mut self) -> bool;
}
#[derive(Default)]
pub struct Awake {
    assertion: Option<(bool, Box<dyn Assertion>)>,
    runs: std::collections::BTreeSet<String>,
}
impl Awake {
    pub fn handle_count(&self) -> usize {
        self.runs.len()
    }
    pub fn sync_runs(
        &mut self,
        runs: std::collections::BTreeSet<String>,
        p: &Power,
        start: impl FnOnce(bool) -> io::Result<Box<dyn Assertion>>,
    ) -> io::Result<()> {
        self.runs = runs;
        self.reconcile(p, !self.runs.is_empty(), start)
    }
    pub fn reconcile(
        &mut self,
        p: &Power,
        working: bool,
        start: impl FnOnce(bool) -> io::Result<Box<dyn Assertion>>,
    ) -> io::Result<()> {
        if p.team_block || p.mode == Mode::Off || p.mode == Mode::WhileWorking && !working {
            self.assertion = None;
            return Ok(());
        }
        if !self
            .assertion
            .as_mut()
            .is_some_and(|(display, h)| *display == p.prevent_display_sleep && h.held())
        {
            self.assertion = None;
            self.assertion = Some((p.prevent_display_sleep, start(p.prevent_display_sleep)?));
        }
        Ok(())
    }
    pub fn badge(&mut self, en: bool) -> Option<&'static str> {
        self.assertion
            .as_mut()?
            .1
            .held()
            .then_some(if en { "awake" } else { "не спит" })
    }
}
#[derive(Default, Clone, Copy)]
pub enum Sleep {
    #[default]
    Off,
    HalfHour,
    Hour,
    FourHours,
    Custom(Duration),
}
impl Sleep {
    fn due(self, idle: Duration) -> bool {
        let after = match self {
            Self::Off => return false,
            Self::HalfHour => Duration::from_secs(1800),
            Self::Hour => Duration::from_secs(3600),
            Self::FourHours => Duration::from_secs(14400),
            Self::Custom(d) => d,
        };
        !after.is_zero() && idle >= after
    }
}
pub const RESUMABLE: [Tier1Agent; 7] = Tier1Agent::ALL;
pub struct Candidate {
    pub provider: Tier1Agent,
    pub verified_locator: String,
    pub completed: bool,
    pub idle: Duration,
    pub attached: bool,
    pub running_command: bool,
    pub pending_input: bool,
}
#[derive(Default)]
pub struct Hibernate(Option<(Tier1Agent, String)>);
impl Hibernate {
    pub fn park(
        &mut self,
        policy: Sleep,
        c: &Candidate,
        checkpoint_and_stop: impl FnOnce() -> io::Result<()>,
        rollback: impl FnOnce(),
    ) -> io::Result<bool> {
        if !policy.due(c.idle) {
            return Ok(false);
        }
        self.park_now(c, checkpoint_and_stop, rollback)
    }
    pub(super) fn park_now(
        &mut self,
        c: &Candidate,
        checkpoint_and_stop: impl FnOnce() -> io::Result<()>,
        rollback: impl FnOnce(),
    ) -> io::Result<bool> {
        if self.0.is_some()
            || !c.completed
            || !RESUMABLE.contains(&c.provider)
            || c.verified_locator.trim().is_empty()
            || c.attached
            || c.running_command
            || c.pending_input
        {
            return Ok(false);
        }
        self.0 = Some((c.provider, c.verified_locator.clone()));
        if let Err(e) = checkpoint_and_stop() {
            self.0 = None;
            rollback();
            return Err(e);
        }
        Ok(true)
    }
    pub fn notice(&self) -> Option<&'static str> {
        self.0
            .as_ref()
            .map(|_| "Агент спит · Enter — разбудить и продолжить сессию")
    }
    pub fn enter(
        &mut self,
        resume: impl FnOnce(Tier1Agent, &str) -> io::Result<()>,
    ) -> io::Result<()> {
        if let Some((a, id)) = &self.0 {
            resume(*a, id)?;
            self.0 = None
        }
        Ok(())
    }
}
pub enum RestoreFailure {
    Partial,
    History,
}
impl RestoreFailure {
    pub fn notice(self, en: bool) -> &'static str {
        match (self, en) {
            (Self::Partial, false) => "Часть вывода пропущена: восстановить её с хоста не удалось.",
            (Self::History, false) => "Историю этого терминала не удалось восстановить с хоста.",
            (Self::Partial, true) => {
                "Some output was skipped: it could not be recovered from the host."
            }
            _ => "This terminal's history could not be restored from its host.",
        }
    }
}
#[derive(Default, PartialEq, Eq)]
pub enum Choice {
    #[default]
    Cancel,
    Confirm,
}
pub struct Confirmation {
    pub text: String,
    pub choice: Choice,
}
impl Confirmation {
    pub fn tree(agents: &[String], shells: &[(String, Option<String>)]) -> Self {
        let names = shells
            .iter()
            .map(|(name, cmd)| match cmd {
                Some(c) => format!("{name}: {c}"),
                None => name.clone(),
            })
            .collect::<Vec<_>>();
        Self {
            text: format!(
                "Усыпить дерево… Агенты: {}. Оболочки будут остановлены: {}.",
                agents.join(", "),
                names.join(", ")
            ),
            choice: Choice::default(),
        }
    }
    pub fn quit(n: usize, en: bool) -> Self {
        Self {
            text: if en {
                format!("Quit and stop local agents: {n}. Remote sessions keep running.")
            } else {
                format!(
                    "Выйти и остановить агентов… Локальных агентов: {n}. Сеансы на удалённых хостах продолжат работу."
                )
            },
            choice: Choice::default(),
        }
    }
}
pub fn plain_exit(n: usize, en: bool) -> Option<String> {
    if en {
        (n > 0).then(|| format!("Agents running in background: {n} · vibe agents ls"))
    } else {
        crate::daemon::service::exit_summary(n)
    }
}
pub fn access_label(saved_full: bool, team_block: bool) -> &'static str {
    match (saved_full, team_block) {
        (true, true) => {
            "Ask — restricted by team policy / спрашивать — ограничено политикой команды"
        }
        (true, false) => "Full access / полный доступ",
        _ => "Ask / спрашивать",
    }
}
#[test]
fn rollback_and_retry() {
    let mut h = Hibernate::default();
    let c = Candidate {
        provider: RESUMABLE[0],
        verified_locator: "exact".into(),
        completed: true,
        idle: Duration::from_secs(3600),
        attached: false,
        running_command: false,
        pending_input: false,
    };
    assert!(
        !h.park(Sleep::default(), &c, || panic!(), || panic!())
            .unwrap()
    );
    let mut undone = false;
    assert!(
        h.park(
            Sleep::Hour,
            &c,
            || Err(io::Error::other("failed")),
            || undone = true
        )
        .is_err()
    );
    assert!(undone && h.notice().is_none());
    assert!(h.park(Sleep::Hour, &c, || Ok(()), || panic!()).unwrap());
    assert!(h.enter(|_, _| Err(io::Error::other("offline"))).is_err());
    h.enter(|_, id| {
        assert_eq!(id, "exact");
        Ok(())
    })
    .unwrap();
    assert!(h.notice().is_none())
}
