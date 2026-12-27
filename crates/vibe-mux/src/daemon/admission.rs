#![deny(unsafe_code)]
use std::{
    collections::VecDeque,
    io,
    time::{Duration, Instant},
};
pub const LIMIT_ENV: &str = "VIBE_DAEMON_MAX_HOST_TERMINALS";
pub const DEFERRED: &str = "в очереди · предел автоматизаций";
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Intent {
    Interactive,
    UserResume,
    AutomaticRestore,
    Automation,
}
impl Intent {
    pub fn automatic(self) -> bool {
        matches!(self, Self::AutomaticRestore | Self::Automation)
    }
}
#[derive(Debug, PartialEq, Eq)]
pub enum Refusal {
    Full(String),
    Deferred(&'static str),
}
#[derive(Clone, Copy, Debug)]
pub struct Limit {
    pub count: usize,
    pub source: &'static str,
    pub editable: bool,
}
impl Limit {
    pub fn resolve(value: Option<&str>) -> io::Result<Self> {
        match value {
            None => Ok(Self {
                count: 256,
                source: "default",
                editable: true,
            }),
            Some(v) => {
                let Some(count) = v.parse::<usize>().ok().filter(|n| (1..=4096).contains(n)) else {
                    return Ok(Self {
                        count: 256,
                        source: "default-invalid",
                        editable: true,
                    });
                };
                Ok(Self {
                    count,
                    source: LIMIT_ENV,
                    editable: false,
                })
            }
        }
    }
    pub fn environment() -> io::Result<Self> {
        let v = std::env::var_os(LIMIT_ENV);
        Self::resolve(v.as_deref().map(|x| x.to_str().unwrap_or("")))
    }
    pub fn notice(self, ru: bool) -> Option<String> {
        (self.source == "default-invalid").then(|| {
            if ru {
                format!("Неверный предел в окружении · применяется {}", self.count)
            } else {
                format!("Invalid environment limit · using {}", self.count)
            }
        })
    }
    pub fn configuration_warning(self) -> Option<&'static str> {
        (self.source == "default-invalid")
            .then_some("Invalid VIBE_DAEMON_MAX_HOST_TERMINALS; using 256")
    }
    pub fn warning(self, used: usize) -> Option<String> {
        (used.saturating_mul(10) >= self.count * 9)
            .then(|| format!("терминалы {used}/{}", self.count))
    }
}
#[derive(Default)]
pub struct Pressure {
    last: Option<(Instant, u64)>,
    since: Option<Instant>,
    rises: u32,
}
impl Pressure {
    pub fn sample(&mut self, now: Instant, count: u64) -> bool {
        if let Some((then, n)) = self.last.replace((now, count))
            && now > then
            && count.saturating_sub(n) as f64 >= 40.0 * (now - then).as_secs_f64()
        {
            self.rises += 1;
            let start = self.since.get_or_insert(then);
            return self.rises >= 3 && now.duration_since(*start) >= Duration::from_secs(10);
        }
        self.since = None;
        self.rises = 0;
        false
    }
}
pub struct Admission {
    pub limit: Limit,
    pause: Option<String>,
    tokens: u32,
    refill: Instant,
    resumes: VecDeque<Instant>,
    pub pressure: Pressure,
}
impl Admission {
    pub fn new(limit: Limit, now: Instant) -> Self {
        Self {
            limit,
            pause: None,
            tokens: 3,
            refill: now,
            resumes: VecDeque::new(),
            pressure: Pressure::default(),
        }
    }
    pub fn pause(&mut self, reason: &str) -> String {
        self.pause = Some(reason.into());
        format!("Автоматизации на паузе: {reason}")
    }
    pub fn resume(&mut self) -> Option<String> {
        self.pressure = Pressure::default();
        self.pause.take()
    }
    pub fn paused(&self) -> Option<&str> {
        self.pause.as_deref()
    }
    /// Enforcement has no opt-out. Call within the same critical section as recording the reservation.
    pub fn charge(
        &mut self,
        now: Instant,
        intent: Intent,
        used: usize,
        auto_live: usize,
        starting: usize,
    ) -> Result<(), Refusal> {
        let defer = Err(Refusal::Deferred(DEFERRED));
        if used >= self.limit.count {
            return if intent.automatic() {
                defer
            } else {
                Err(Refusal::Full(format!(
                    "Нельзя запустить: занято {used} из {} терминалов. Предел — 0 Настройки ▸ Агенты ▸ Лимиты",
                    self.limit.count
                )))
            };
        }
        if intent == Intent::Interactive {
            return Ok(());
        }
        if starting >= 3 {
            return defer;
        }
        if intent == Intent::UserResume {
            self.resumes
                .retain(|t| now.saturating_duration_since(*t) < Duration::from_secs(10));
            if self.resumes.len() >= 4 {
                return defer;
            }
            self.resumes.push_back(now);
            return Ok(());
        }
        let elapsed = now.saturating_duration_since(self.refill).as_secs();
        self.tokens = (self.tokens + elapsed.min(3) as u32).min(3);
        self.refill += Duration::from_secs(elapsed);
        if self.pause.is_some() || auto_live >= 8 || self.tokens == 0 {
            return defer;
        }
        self.tokens -= 1;
        Ok(())
    }
}
#[test]
fn enforce() {
    let now = Instant::now();
    let limit = Limit::resolve(None).unwrap();
    assert_eq!(limit.warning(231).unwrap(), "терминалы 231/256");
    assert_eq!(limit.warning(230), None);
    assert!(!Limit::resolve(Some("128")).unwrap().editable);
    for v in ["4097", "0", "no"] {
        let l = Limit::resolve(Some(v)).unwrap();
        assert_eq!(l.count, 256);
        assert!(l.configuration_warning().is_some());
    }
    let mut a = Admission::new(limit, now);
    assert!(matches!(
        a.charge(now, Intent::Interactive, 256, 0, 0),
        Err(Refusal::Full(_))
    ));
    for _ in 0..3 {
        a.charge(now, Intent::Automation, 1, 1, 0).unwrap()
    }
    assert!(a.charge(now, Intent::Automation, 1, 1, 0).is_err());
    assert_eq!(DEFERRED, "в очереди · предел автоматизаций");
    assert_eq!(a.pause("pressure"), "Автоматизации на паузе: pressure");
    a.charge(now, Intent::Interactive, 1, 8, 3).unwrap();
    let next = now + Duration::from_secs(2);
    assert!(a.charge(next, Intent::Automation, 1, 1, 0).is_err());
    a.resume();
    a.charge(next, Intent::Automation, 1, 1, 0).unwrap();
    for i in 0..4 {
        assert_eq!(
            a.pressure.sample(now + Duration::from_secs(4 * i), 160 * i),
            i == 3
        )
    }
}
