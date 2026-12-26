#![deny(unsafe_code)]
use super::{Duration, Instant, Path, ResolvedPrefs, UiLang, Value};
use std::sync::mpsc::{self, Receiver};
use vibe_agents::browser::{Tabs, session};
const GIB: u64 = 1 << 30;
const SCAN_LIMIT: Duration = Duration::from_secs(15);
const HISTORY_INTERVAL: Duration = Duration::from_secs(86_400);

#[derive(Default, Clone, Copy)]
struct History {
    completed: Option<Instant>,
}
impl History {
    fn measure(
        &mut self,
        now: impl Fn() -> Instant,
        force: bool,
        scan: impl FnOnce(Instant) -> Option<u64>,
    ) -> u64 {
        let start = now();
        if !force
            && self
                .completed
                .is_some_and(|t| start.duration_since(t) < HISTORY_INTERVAL)
        {
            return 0;
        }
        let Some(bytes) = scan(start + SCAN_LIMIT) else {
            return 0;
        };
        self.completed = Some(now());
        bytes
    }
}

// Only the session journal and session trees belong to chat history. In
// particular, the sibling history directory stores shell commands.
fn history_bytes(state: &Path, deadline: Instant) -> Option<u64> {
    let mut pending = vec![state.join("sessions.db"), state.join("sessions")];
    let mut total = 0u64;
    while let Some(path) = pending.pop() {
        if Instant::now() >= deadline {
            return None;
        }
        let meta = match path.symlink_metadata() {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(_) => return None,
        };
        if meta.is_file() {
            total = total.saturating_add(meta.len());
        } else if meta.is_dir() {
            for entry in path.read_dir().ok()? {
                if Instant::now() >= deadline {
                    return None;
                }
                pending.push(entry.ok()?.path());
            }
        }
    }
    (Instant::now() < deadline).then_some(total)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Notice {
    Disk,
    Tabs,
    History,
}
#[derive(Default)]
pub(super) struct Monitor {
    settings: toml::Table,
    disk_probe: Option<fn(&Path, Instant) -> Option<(u64, u64)>>,
    last: Option<Instant>,
    history: History,
    pending: Option<Receiver<(Option<Notice>, History)>>,
    active: Option<Notice>,
}
fn discardable(tabs: &Tabs) -> usize {
    tabs.list()
        .filter(|(id, t)| {
            let i = &t.inhibitors;
            Some(**id) != tabs.current()
                && !t.inspector
                && !i.grabbing
                && !i.recording
                && !i.unsaved
                && !i.interception
        })
        .count()
}
fn evaluate(
    settings: &toml::Table,
    disk: impl FnOnce() -> Option<(u64, u64)>,
    tabs: impl FnOnce() -> usize,
    history: impl FnOnce() -> u64,
) -> Option<Notice> {
    let enabled = |k: &str| settings.get(k).and_then(Value::as_bool).unwrap_or(true);
    if enabled("disk_almost_full")
        && disk().is_some_and(|(free, total)| free < (10 * GIB).min(total / 20))
    {
        Some(Notice::Disk)
    } else if enabled("hidden_browser_tabs") && tabs() >= 10 {
        Some(Notice::Tabs)
    } else if enabled("large_chat_history") && history() >= 5 * GIB {
        Some(Notice::History)
    } else {
        None
    }
}
// Filesystem calls can stall on an unplugged volume. Bound the caller's
// wait independently of the worker's cooperative deadline checks.
fn bounded<T: Send + 'static>(
    deadline: Instant,
    probe: impl FnOnce() -> Option<T> + Send + 'static,
) -> Option<T> {
    if Instant::now() >= deadline {
        return None;
    }
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new()
        .spawn(move || {
            let _ = tx.send(probe());
        })
        .ok()?;
    rx.recv_timeout(deadline.saturating_duration_since(Instant::now()))
        .ok()?
}
#[cfg(unix)]
fn space(root: &Path, deadline: Instant) -> Option<(u64, u64)> {
    if !root.is_absolute() || !root.is_dir() || Instant::now() >= deadline {
        return None;
    }
    let mut child = std::process::Command::new("/bin/df")
        .arg("-Pk")
        .arg(root)
        .env("LC_ALL", "C")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .ok()?;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(10));
            }
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
    let out = child.wait_with_output().ok()?;
    if !out.status.success() || !root.is_dir() {
        return None;
    }
    let parts: Vec<_> = std::str::from_utf8(&out.stdout)
        .ok()?
        .lines()
        .nth(1)?
        .split_whitespace()
        .collect();
    let bytes = |j: usize| parts.get(j)?.parse::<u64>().ok()?.checked_mul(1024);
    Some((bytes(3)?, bytes(1)?))
}
#[cfg(not(unix))]
fn space(_: &Path, _: Instant) -> Option<(u64, u64)> {
    None
}
impl Monitor {
    pub(super) fn new(prefs: &ResolvedPrefs) -> Self {
        Self {
            settings: prefs
                .get_section("agents.perf_notices")
                .cloned()
                .unwrap_or_default(),
            ..Default::default()
        }
    }
    pub(super) fn take(&mut self, cancel: bool) -> Option<Notice> {
        if cancel {
            self.pending = None;
        }
        self.active.take()
    }
    pub(super) fn poll(&mut self, root: &Path, lang: UiLang) -> Option<&'static str> {
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok((notice, history)) => {
                    self.active = notice;
                    self.history = history;
                }
                Err(mpsc::TryRecvError::Empty) => return None,
                Err(_) => self.active = None,
            }
            self.pending = None;
        }
        if self
            .last
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(600))
        {
            let (tx, rx) = mpsc::channel();
            self.pending = Some(rx);
            self.last = Some(Instant::now());
            let disk = self.disk_probe.unwrap_or(space);
            let mut history = self.history;
            let prefs = self.settings.clone();
            let root = root.to_owned();
            let _ = std::thread::Builder::new()
                .name("performance-notices".into())
                .spawn(move || {
                    let state = crate::commands::agents::state_dir().ok();
                    let notice = evaluate(
                        &prefs,
                        || {
                            let deadline = Instant::now() + SCAN_LIMIT;
                            let path = root.clone();
                            bounded(deadline, move || disk(&path, deadline))
                        },
                        || {
                            state
                                .as_ref()
                                .and_then(|d| session::read(d, root.to_str()?).ok())
                                .map_or(0, |s| discardable(&s.tabs))
                        },
                        || {
                            history.measure(Instant::now, false, |deadline| {
                                let dir = state.clone()?;
                                bounded(deadline, move || history_bytes(&dir, deadline))
                            })
                        },
                    );
                    let _ = tx.send((notice, history));
                });
        }
        self.active.map(|n| match n {
            Notice::Disk => lang.tr(
                "Low disk space · Alt+F worktrees · Alt+X cancel",
                "Мало места · Alt+F рабочие деревья · Alt+X отмена",
            ),
            Notice::Tabs => lang.tr(
                "Many hidden tabs · Alt+F close inactive · Alt+X cancel",
                "Много вкладок · Alt+F закрыть неактивные · Alt+X отмена",
            ),
            Notice::History => lang.tr(
                "Large chat history · Alt+F history · Alt+X cancel",
                "Большая история · Alt+F история · Alt+X отмена",
            ),
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn history_scan_obeys_deadline_and_counts_nested_files() {
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path();
        let nested = state.join("sessions/2026/01");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::write(nested.join("chat"), b"chat").unwrap();
        std::fs::write(state.join("sessions.db"), b"db").unwrap();
        std::fs::write(state.join("other"), b"unrelated").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(state, nested.join("loop")).unwrap();
        let now = Instant::now();
        assert_eq!(history_bytes(state, now), None);
        assert_eq!(bounded::<u64>(now, || panic!("expired probe")), None);
        assert_eq!(history_bytes(state, now + SCAN_LIMIT), Some(6));
    }

    #[test]
    fn history_floor_starts_on_completion_and_allows_force() {
        let mut history = History::default();
        let start = Instant::now();
        let end = start + Duration::from_secs(3);
        let clock = std::cell::Cell::new(start);
        let now = || clock.get();
        assert_eq!(history.measure(now, false, |_| None), 0);
        assert_eq!(history.completed, None);
        assert_eq!(
            history.measure(now, false, |deadline| {
                assert_eq!(deadline, start + Duration::from_secs(15));
                clock.set(end);
                Some(7)
            }),
            7
        );
        for seconds in [600, 86_399] {
            clock.set(end + Duration::from_secs(seconds));
            assert_eq!(history.measure(now, false, |_| panic!("early scan")), 0);
        }
        clock.set(end + Duration::from_secs(86_400));
        assert_eq!(history.measure(now, false, |_| Some(8)), 8);
        assert_eq!(history.measure(now, true, |_| Some(9)), 9);
    }

    fn prefs(key: &str, value: bool) -> toml::Table {
        let raw: toml::Table =
            toml::from_str(&format!("agents.perf_notices.{key}={value}")).unwrap();
        raw["agents"]["perf_notices"].as_table().unwrap().clone()
    }
    #[test]
    // effect-witness: SET-NOTIFICATIONS-PERF-DISK-ALMOST-FULL
    fn cancel_preserves_future_opt_outs() {
        let mut m = Monitor {
            settings: prefs("future_id", false),
            active: Some(Notice::Tabs),
            ..Default::default()
        };
        assert_eq!(m.take(true), Some(Notice::Tabs));
        assert_eq!(m.take(false), None);
        assert_eq!(m.settings["future_id"].as_bool(), Some(false));
    }
    #[test]
    fn disk() {
        for value in [true, false] {
            assert_eq!(
                evaluate(
                    &prefs("disk_almost_full", value),
                    || {
                        assert!(value);
                        Some((GIB, 100 * GIB))
                    },
                    || 0,
                    || 0
                ),
                value.then_some(Notice::Disk)
            );
        }
    }
    #[test]
    // effect-witness: SET-NOTIFICATIONS-PERF-HIDDEN-BROWSER-TABS
    fn hidden() {
        let mut tabs = Tabs::default();
        for _ in 0..11 {
            tabs.open("https://example.org", None, 0).unwrap();
        }
        for value in [true, false] {
            assert_eq!(
                evaluate(
                    &prefs("hidden_browser_tabs", value),
                    || None,
                    || {
                        assert!(value);
                        discardable(&tabs)
                    },
                    || 0
                ),
                value.then_some(Notice::Tabs)
            );
        }
    }
    #[test]
    // effect-witness: SET-NOTIFICATIONS-PERF-LARGE-CHAT-HISTORY
    fn history() {
        for value in [true, false] {
            assert_eq!(
                evaluate(
                    &prefs("large_chat_history", value),
                    || None,
                    || 0,
                    || {
                        assert!(value);
                        5 * GIB
                    }
                ),
                value.then_some(Notice::History)
            );
        }
    }
}

pub(super) fn close_hidden(root: &Path) -> anyhow::Result<()> {
    let state = crate::commands::agents::state_dir()?;
    session::transaction(
        &state,
        root.to_str()
            .ok_or_else(|| anyhow::anyhow!("Invalid path"))?,
        |_, s| {
            let ids = s
                .tabs
                .list()
                .filter(|(id, t)| t.suspended(Some(**id) == s.tabs.current()))
                .map(|(id, _)| *id)
                .collect::<Vec<_>>();
            for id in ids {
                if s.tabs.close(id).is_ok() {
                    s.pages.remove(&id);
                }
            }
        },
    )?;
    Ok(())
}

#[cfg(test)]
mod prefs_effects_tests;
