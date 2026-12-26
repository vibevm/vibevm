#![deny(unsafe_code)]
use super::{Duration, Instant, Path, ResolvedPrefs, UiLang, Value};
use std::sync::mpsc::{self, Receiver};
use vibe_agents::browser::{Tabs, session};
const GIB: u64 = 1 << 30;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Notice {
    Disk,
    Tabs,
    History,
}
#[derive(Default)]
pub(super) struct Monitor {
    settings: toml::Table,
    disk_probe: Option<fn(&Path) -> Option<(u64, u64)>>,
    last: Option<Instant>,
    pending: Option<Receiver<Option<Notice>>>,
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
#[cfg(unix)]
fn space(root: &Path) -> Option<(u64, u64)> {
    if !root.is_dir() || !root.is_absolute() {
        return None;
    }
    let out = std::process::Command::new("/bin/df")
        .arg("-Pk")
        .arg(root)
        .env("LC_ALL", "C")
        .stdin(std::process::Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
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
fn space(_: &Path) -> Option<(u64, u64)> {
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
                Ok(result) => self.active = result,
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
            let prefs = self.settings.clone();
            let root = root.to_owned();
            let _ = std::thread::Builder::new()
                .name("performance-notices".into())
                .spawn(move || {
                    let state = crate::commands::agents::state_dir().ok();
                    let notice = evaluate(
                        &prefs,
                        || disk(&root),
                        || {
                            state
                                .as_ref()
                                .and_then(|d| session::read(d, root.to_str()?).ok())
                                .map_or(0, |s| discardable(&s.tabs))
                        },
                        || {
                            state
                                .as_ref()
                                .and_then(|d| d.join("sessions.db").symlink_metadata().ok())
                                .filter(|m| m.is_file())
                                .map_or(0, |m| m.len())
                        },
                    );
                    let _ = tx.send(notice);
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
