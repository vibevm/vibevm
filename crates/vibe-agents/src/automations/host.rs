#![deny(unsafe_code)]
//! Host-owned admission state. A tick never starts a stopped host or calls a provider.
use super::*;
use std::collections::BTreeMap;
#[derive(Default)]
pub struct Host {
    rules: BTreeMap<String, Entry>,
    paused: bool,
}
struct Entry {
    rule: Rule,
    trust: String,
    clock: Clock,
    lane: Lane,
    events: Events,
    hook: Webhook,
    latest_event: Option<String>,
}
#[derive(Debug, PartialEq, Eq)]
pub struct Missed {
    pub name: String,
    pub latest: i64,
    pub count: u64,
}
impl Missed {
    pub fn notice(&self, time: &str, reason: &str, ru: bool) -> String {
        let more = self.count.saturating_sub(1);
        let suffix = match (more, ru) {
            (0, _) => String::new(),
            (_, true) => format!(" (и ещё {more})"),
            _ => format!(" (and {more} more)"),
        };
        if ru {
            format!(
                "Пропущен запуск „{}“ в {time}{suffix}: {reason} · Запустить",
                self.name
            )
        } else {
            format!(
                "Missed run '{}' at {time}{suffix}: {reason} · Run",
                self.name
            )
        }
    }
}
impl Host {
    pub fn install(&mut self, c: Caller, text: &str, receipt: &str, now: i64) -> Checked<()> {
        person(c)?;
        let rule = Rule::parse(text)?;
        if !rule.trusted(receipt) {
            return Err("Trust this text");
        }
        let name = rule.meta.name.clone();
        if self.rules.get(&name).is_some_and(|e| e.trust == receipt) {
            return Ok(());
        }
        self.rules.insert(
            name,
            Entry {
                rule,
                trust: receipt.into(),
                clock: Clock {
                    through: now,
                    ..Default::default()
                },
                lane: Lane::default(),
                events: Events::default(),
                hook: Webhook::default(),
                latest_event: None,
            },
        );
        Ok(())
    }
    fn entry(&mut self, name: &str) -> Checked<&mut Entry> {
        self.rules.get_mut(name).ok_or("unknown rule")
    }
    pub fn pause(&mut self, c: Caller, name: Option<&str>, value: bool) -> Checked<()> {
        person(c)?;
        if let Some(name) = name {
            self.entry(name)?.clock.pause(c, value)?
        } else {
            self.paused = value
        }
        Ok(())
    }
    pub fn event(
        &mut self,
        name: &str,
        event: &str,
        subject: &str,
        payload: &str,
        available: bool,
    ) -> Checked<()> {
        if event == "webhook" {
            return Err("signed request required");
        }
        let e = self.entry(name)?;
        e.events.record(&e.rule, event, subject, payload, available)
    }
    pub fn webhook(
        &mut self,
        name: &str,
        key: &[u8],
        headers: &[(&str, &str)],
        body: &[u8],
        now: i64,
        cap: usize,
    ) -> Checked<()> {
        let e = self.entry(name)?;
        if !e.rule.meta.on.iter().any(|v| v == "webhook") {
            return Err("no webhook");
        }
        e.hook.verify(key, headers, body, now, cap)?;
        // Never put raw body or authentication headers in the instruction stream.
        e.events.record(
            &e.rule,
            "webhook",
            &format!("{:x}", Sha256::digest(body)),
            "signed webhook",
            true,
        )
    }
    pub fn tick(&mut self, now: i64, settled: bool) {
        if !settled {
            return;
        }
        for (name, e) in &mut self.rules {
            if !e.rule.meta.enabled {
                continue;
            }
            let paused = e.clock.paused;
            e.clock.paused |= self.paused;
            if let Some(schedule) = e.rule.schedule()
                && let Some(slot) =
                    e.clock
                        .tick(schedule, name, now, true, e.rule.meta.grace_minutes)
                && e.lane.enqueue(Caller::Owner, Cause::Scheduled).is_err()
            {
                e.clock.latest = Some(slot);
                e.clock.missed = e.clock.missed.saturating_add(1);
            }
            e.clock.paused = paused;
            if paused || self.paused {
                continue;
            }
            for ((event, _), (quoted, _)) in e.events.drain(true) {
                let cause = match source_kind(&event) {
                    Ok(Source::Webhook) => Cause::Webhook,
                    Ok(Source::Forge) => Cause::Forge,
                    _ => Cause::Event,
                };
                if let Ok((id, _)) = e.lane.enqueue(Caller::Owner, cause) {
                    e.latest_event = Some(quoted.clone());
                    e.lane.payload(id, quoted)
                }
            }
        }
    }
    pub fn manual(&mut self, c: Caller, name: &str) -> Checked<(u64, Gate)> {
        person(c)?;
        let e = self.entry(name)?;
        let run = e.lane.enqueue(c, Cause::Manual)?;
        if let Some(event) = &e.latest_event {
            e.lane.payload(run.0, event.clone());
        }
        Ok(run)
    }
    pub fn inbox(&self) -> Vec<Missed> {
        self.rules
            .iter()
            .filter_map(|(name, e)| {
                Some(Missed {
                    name: name.clone(),
                    latest: e.clock.latest?,
                    count: e.clock.missed,
                })
            })
            .collect()
    }
    pub fn acknowledge(&mut self, c: Caller, name: &str) -> Checked<()> {
        person(c)?;
        let e = self.entry(name)?;
        e.clock.missed = 0;
        e.clock.latest = None;
        Ok(())
    }
    pub fn dispatch(
        &mut self,
        name: &str,
        current_text: &str,
        settled: bool,
        check: impl FnOnce(&str, Option<u32>) -> Checked<()>,
        launch: impl FnOnce(u64, Cause, &Rule, &Gate, Option<&str>) -> Checked<()>,
    ) -> Checked<u64> {
        if self.paused {
            return Err("paused");
        }
        let e = self.entry(name)?;
        if e.clock.paused {
            return Err("paused");
        }
        if digest(current_text) != e.trust {
            return Err("Trust this text");
        }
        if e.rule.meta.bot.is_some() {
            crate::bots::preferences::Bots::check_host()?;
        }
        let quoted = e.lane.front_payload();
        e.lane.dispatch(
            &e.rule,
            &e.trust,
            settled,
            check,
            |id, cause, rule, gate| launch(id, cause, rule, gate, quoted.as_deref()),
        )
    }
}
