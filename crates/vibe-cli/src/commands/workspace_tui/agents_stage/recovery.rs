#![deny(unsafe_code)]
use ratatui_crossterm::crossterm::event::KeyCode as K;
use vibe_agents::state_api::{Action, RecoveryPlan, store::Snapshot};
pub struct Recovery {
    plan: Box<RecoveryPlan>,
    pub index: usize,
    error: String,
}
#[derive(Debug)]
pub enum Decision {
    Stay,
    Copy(String),
    Exit,
    Open { snapshot: Snapshot, read_only: bool },
}
fn date(timestamp: u64) -> String {
    i64::try_from(timestamp)
        .ok()
        .and_then(|seconds| chrono::DateTime::from_timestamp(seconds, 0))
        .map_or_else(
            || "-".into(),
            |dt| dt.format("%Y-%m-%d %H:%M UTC").to_string(),
        )
}
impl Recovery {
    pub fn new(plan: Box<RecoveryPlan>) -> Self {
        Self {
            index: plan.backups.len() + 2,
            plan,
            error: String::new(),
        }
    }
    pub fn rows(&self) -> Vec<String> {
        let p = &self.plan;
        let mut rows = vec!["Починить разделы".to_string()];
        for b in &p.backups {
            rows.push(format!(
                "Вернуть копию от {} · {} Б",
                date(b.timestamp),
                b.bytes
            ))
        }
        rows.extend(["Открыть только для чтения".into(), "Выйти".into()]);
        for section in &p.damaged {
            let backup = p
                .repairable_sections
                .get(section)
                .copied()
                .flatten()
                .and_then(|ts| p.backups.iter().find(|b| b.timestamp == ts));
            rows.push(format!(
                "{section}: {}",
                backup.map_or_else(
                    || "нет копии".into(),
                    |b| format!("{} · {} Б", date(b.timestamp), b.bytes)
                )
            ))
        }
        rows.push(format!("C · {}", p.command));
        rows.push(self.error.clone());
        rows
    }
    pub fn localized(&self, ru: bool) -> Vec<String> {
        let rows = self.rows();
        if ru {
            return rows;
        }
        rows.into_iter()
            .map(|r| {
                r.replace("Починить разделы", "Repair sections")
                    .replace("Вернуть копию от", "Restore backup from")
                    .replace("Открыть только для чтения", "Open read-only")
                    .replace("Выйти", "Exit")
                    .replace("нет копии", "no backup")
                    .replace(" Б", " B")
            })
            .collect()
    }
    pub fn key(&mut self, k: K) -> Decision {
        let last = self.plan.backups.len() + 2;
        match k {
            K::Esc => return Decision::Exit,
            K::Char('c' | 'C') => return Decision::Copy(self.plan.command.clone()),
            K::Up => self.index = self.index.saturating_sub(1),
            K::Down => self.index = (self.index + 1).min(last),
            K::Enter => {
                let action = match self.index {
                    0 => Action::Repair,
                    i if i == last => return Decision::Exit,
                    i if i == last - 1 => Action::ReadOnly,
                    i => Action::Rollback(self.plan.backups[i - 1].timestamp),
                };
                let read_only = matches!(action, Action::ReadOnly);
                match self.plan.confirmed(action) {
                    Ok(snapshot) => {
                        return Decision::Open {
                            snapshot,
                            read_only,
                        };
                    }
                    Err(err) => self.error = err.to_string(),
                }
            }
            _ => (),
        }
        Decision::Stay
    }
}
