#![deny(unsafe_code)]
use ratatui_crossterm::crossterm::event::KeyCode as K;
use vibe_agents::state_api::{Action, RecoveryPlan, store::Snapshot};
pub struct Recovery {
    plan: Box<RecoveryPlan>,
    pub index: usize,
    error: String,
    recovered: Option<(Snapshot, std::path::PathBuf)>,
}
#[derive(Debug)]
pub enum Decision {
    Stay,
    Copy(String),
    Exit,
    Open { snapshot: Snapshot, read_only: bool },
}
fn date(timestamp: u64) -> String {
    i64::try_from(if timestamp > 100_000_000_000 {
        timestamp / 1000
    } else {
        timestamp
    })
    .ok()
    .and_then(|seconds| chrono::DateTime::from_timestamp(seconds, 0))
    .map_or_else(
        || "-".into(),
        |dt| {
            dt.with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M")
                .to_string()
        },
    )
}
impl Recovery {
    pub fn new(plan: Box<RecoveryPlan>) -> Self {
        Self {
            index: plan.backups.len() + 1 + usize::from(!plan.repairable_sections.is_empty()),
            plan,
            error: String::new(),
            recovered: None,
        }
    }
    pub fn rows(&self) -> Vec<String> {
        if let Some((_, path)) = &self.recovered {
            return vec![
                format!("Карантин: {}", path.display()),
                "Enter · Продолжить".into(),
            ];
        }
        let p = &self.plan;
        let mut rows = vec![];
        if !p.repairable_sections.is_empty() {
            rows.push("Починить разделы".to_string());
        }
        for b in &p.backups {
            rows.push(format!(
                "Вернуть копию от {} · {} Б",
                date(b.timestamp),
                b.bytes
            ))
        }
        rows.extend(["Открыть только для чтения".into(), "Выйти".into()]);
        rows.push(if p.damaged.is_empty() {
            "Повреждён файл: agents-state.db".into()
        } else {
            format!("Повреждены разделы: {}", p.damaged.join(", "))
        });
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
        if let Some((_, path)) = &self.recovered {
            return vec![
                format!("Quarantine: {}", path.display()),
                "Enter · Continue".into(),
            ];
        }
        rows.into_iter()
            .map(|r| {
                r.replace("Починить разделы", "Repair sections")
                    .replace("Повреждён файл", "Damaged file")
                    .replace("Повреждены разделы", "Damaged sections")
                    .replace("Восстановление не удалось.", "Recovery failed.")
                    .replace("Вернуть копию от", "Restore backup from")
                    .replace("Открыть только для чтения", "Open read-only")
                    .replace("Выйти", "Exit")
                    .replace("нет копии", "no backup")
                    .replace(" Б", " B")
            })
            .collect()
    }
    pub fn key(&mut self, k: K) -> Decision {
        if self.recovered.is_some() {
            return match k {
                K::Enter => Decision::Open {
                    snapshot: self.recovered.take().unwrap().0,
                    read_only: false,
                },
                K::Esc => Decision::Exit,
                _ => Decision::Stay,
            };
        }
        let repair = usize::from(!self.plan.repairable_sections.is_empty());
        let last = self.plan.backups.len() + 1 + repair;
        match k {
            K::Esc => return Decision::Exit,
            K::Char('c' | 'C') => return Decision::Copy(self.plan.command.clone()),
            K::Up => self.index = self.index.saturating_sub(1),
            K::Down => self.index = (self.index + 1).min(last),
            K::Enter => {
                let action = match self.index {
                    0 if repair == 1 => Action::Repair,
                    i if i == last => return Decision::Exit,
                    i if i == last - 1 => Action::ReadOnly,
                    i => Action::Rollback(self.plan.backups[i - repair].timestamp),
                };
                let read_only = matches!(action, Action::ReadOnly);
                match self.plan.confirmed(action) {
                    Ok(outcome) => {
                        let snapshot = outcome.snapshot;
                        if let Some(path) = outcome.quarantine {
                            self.index = 0;
                            self.recovered = Some((snapshot, path));
                            return Decision::Stay;
                        }
                        return Decision::Open {
                            snapshot,
                            read_only,
                        };
                    }
                    Err(_) => self.error = "Восстановление не удалось.".into(),
                }
            }
            _ => (),
        }
        Decision::Stay
    }
}

#[test]
fn database_recovery_actions() {
    use vibe_agents::state_api::store::{Error, Profile};
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("profile");
    let mut p = Profile::open(&dir, "local").unwrap();
    p.commit(0, [("ui".into(), Some("1".into()))].into())
        .unwrap();
    p.rotate(1700000000).unwrap();
    drop(p);
    std::fs::write(dir.join("agents-state.db"), b"broken").unwrap();
    let Err(Error::Recovery(plan)) = Profile::open(&dir, "local") else {
        panic!()
    };
    let mut r = Recovery::new(plan);
    let rows = r.localized(false).join(" ");
    assert!(rows.contains("agents-state.db") && rows.contains("vibe agents recover --backup"));
    assert!(
        !rows.contains("Repair sections")
            && !rows.contains("1700000000")
            && !rows.contains("--profile-id")
    );
    assert!(matches!(r.key(K::Enter), Decision::Exit));
    r.index = 0;
    assert!(matches!(r.key(K::Enter), Decision::Stay));
    let path = &r.recovered.as_ref().unwrap().1;
    assert!(path.join("backup-index.json").is_file());
    for (ru, label) in [(true, "Карантин"), (false, "Quarantine")] {
        assert_eq!(r.localized(ru)[0], format!("{label}: {}", path.display()));
    }
    assert!(matches!(
        r.key(K::Enter),
        Decision::Open {
            read_only: false,
            ..
        }
    ));
}
