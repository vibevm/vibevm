#![deny(unsafe_code)]
//! Absolute UNIX seconds at the boundary, local wall minutes inside the matcher.
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
const BAD: &str = "expected five cron fields or HOURLY, DAILY, WEEKLY calendar rule";
type Result<T> = std::result::Result<T, &'static str>;
fn decimal(s: &str) -> Result<usize> {
    if !s.bytes().all(|c| c.is_ascii_digit()) {
        return Err(BAD);
    }
    s.parse().map_err(|_| BAD)
}
fn field(s: &str, lo: usize, hi: usize, names: &[&str]) -> Result<u64> {
    let mut mask = 0;
    let parse = |v: &str| {
        names
            .iter()
            .position(|n| {
                n.eq_ignore_ascii_case(v)
                    || (hi == 7 && v.len() == 2 && n[..2].eq_ignore_ascii_case(v))
            })
            .map(|i| i + lo)
            .map_or_else(|| decimal(v), Ok)
    };
    for item in s.split(',') {
        let (range, step) = item.split_once('/').unwrap_or((item, "1"));
        let step = decimal(step)?;
        if !(1..=hi + 1 - lo).contains(&step) {
            return Err(BAD);
        }
        let (a, b) = if range == "*" {
            (lo, hi)
        } else if let Some((a, b)) = range.split_once('-') {
            (parse(a)?, parse(b)?)
        } else {
            let a = parse(range)?;
            (a, if item.contains('/') { hi } else { a })
        };
        if a < lo || a > b || b > hi {
            return Err(BAD);
        }
        for i in (a..=b).step_by(step) {
            mask |= 1u64 << if hi == 7 && i == 7 { 0 } else { i };
        }
    }
    Ok(mask)
}
fn calendar(s: &str) -> Result<[&str; 5]> {
    let mut p = BTreeMap::new();
    for kv in s.split(';') {
        let (k, v) = kv.split_once('=').ok_or(BAD)?;
        if p.insert(k, v).is_some() {
            return Err(BAD);
        }
    }
    let f = p.remove("FREQ").ok_or(BAD)?;
    let m = p.remove("BYMINUTE").ok_or(BAD)?;
    let h = match f {
        "HOURLY" => "*",
        "DAILY" | "WEEKLY" => p.remove("BYHOUR").ok_or(BAD)?,
        _ => return Err(BAD),
    };
    let d = if f == "WEEKLY" {
        let days = p.remove("BYDAY").ok_or(BAD)?;
        if !days
            .split(',')
            .all(|v| v.len() == 2 && v.chars().all(|c| c.is_ascii_uppercase()))
        {
            return Err(BAD);
        }
        days
    } else {
        "*"
    };
    if !p.is_empty() || decimal(m)? > 59 || f != "HOURLY" && decimal(h)? > 23 {
        return Err(BAD);
    }
    Ok([m, h, "*", "*", d])
}
// TZif transitions are immutable per schedule. Never mutate the process TZ.
fn zone(name: &str) -> Result<Vec<(i64, i64)>> {
    const ERR: &str = "unknown or unsupported IANA timezone";
    if matches!(name, "UTC" | "Etc/UTC" | "GMT") {
        return Ok(vec![(i64::MIN, 0)]);
    }
    if name.len() > 128
        || name.split('/').any(|p| {
            p.is_empty()
                || !p
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"_+-".contains(&c))
        })
    {
        return Err(ERR);
    }
    let data =
        std::fs::read(std::path::Path::new("/usr/share/zoneinfo").join(name)).map_err(|_| ERR)?;
    let int = |i: usize| -> Result<i32> {
        Ok(i32::from_be_bytes(
            data.get(i..i + 4).ok_or(ERR)?.try_into().unwrap(),
        ))
    };
    let mut at = 0;
    for width in [4usize, 8] {
        if data.get(at..at + 4) != Some(b"TZif") {
            return Err(ERR);
        }
        let count = |i| {
            int(at + i).and_then(|v| {
                if (0..=100000).contains(&v) {
                    Ok(v as usize)
                } else {
                    Err(ERR)
                }
            })
        };
        let n = count(32)?;
        let types = count(36)?;
        let start = at + 44;
        let ids = start + n * width;
        let table = ids + n;
        if width == 4 && data[at + 4] != 0 {
            at = table + types * 6 + count(40)? + count(28)? * 8 + count(24)? + count(20)?;
            continue;
        }
        let mut out = vec![(i64::MIN, i64::from(int(table)?))];
        for i in 0..n {
            let pos = start + i * width;
            let t = if width == 4 {
                i64::from(int(pos)?)
            } else {
                i64::from_be_bytes(data.get(pos..pos + 8).ok_or(ERR)?.try_into().unwrap())
            };
            let id = *data.get(ids + i).ok_or(ERR)? as usize;
            if id >= types {
                return Err(ERR);
            }
            out.push((t, int(table + 6 * id)?.into()));
        }
        return Ok(out);
    }
    Err(ERR)
}
fn days(year: i64) -> [i64; 12] {
    [
        31,
        if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) {
            29
        } else {
            28
        },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ]
}
fn has(mask: u64, n: i64) -> bool {
    mask & (1u64 << n) != 0
}
#[derive(Clone, Debug)]
pub struct Schedule {
    minute: u64,
    hour: u64,
    day: u64,
    month: u64,
    weekday: u64,
    either: bool,
    fixed: bool,
    offsets: Vec<(i64, i64)>,
}
impl Schedule {
    pub fn parse(text: &str, tz: &str) -> Result<Self> {
        let text = match text {
            "hourly" => "0 * * * *",
            "daily" => "0 9 * * *",
            "weekdays" => "0 9 * * MON-FRI",
            "weekly" => "0 9 * * MON",
            _ => text,
        };
        if text.len() > 256 {
            return Err(BAD);
        }
        let [m, h, d, mo, w] = if text.contains('=') {
            calendar(text)?
        } else {
            text.split_whitespace()
                .collect::<Vec<_>>()
                .try_into()
                .map_err(|_| BAD)?
        };
        let minute = field(m, 0, 59, &[])?;
        let hour = field(h, 0, 23, &[])?;
        let day = field(d, 1, 31, &[])?;
        let month = field(
            mo,
            1,
            12,
            &[
                "JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC",
            ],
        )?;
        let weekday = field(w, 0, 7, &["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"])?;
        let either = !d.starts_with('*') && !w.starts_with('*');
        if !either
            && !(1..=12)
                .any(|i| has(month, i) && (1..=days(2000)[i as usize - 1]).any(|j| has(day, j)))
        {
            return Err(BAD);
        }
        Ok(Self {
            minute,
            hour,
            day,
            month,
            weekday,
            either,
            fixed: !m.starts_with('*') && (!h.starts_with('*') || hour & (hour >> 1) == 0),
            offsets: zone(tz)?,
        })
    }
    fn wall(&self, t: i64) -> bool {
        if !has(self.minute, t.div_euclid(60).rem_euclid(60))
            || !has(self.hour, t.div_euclid(3600).rem_euclid(24))
        {
            return false;
        }
        let n = t.div_euclid(86400);
        let dow = has(self.weekday, (n + 4).rem_euclid(7));
        let mut y = 1970 + 400 * n.div_euclid(146097);
        let mut left = n.rem_euclid(146097);
        loop {
            let lengths = days(y);
            let len = 337 + lengths[1];
            if left < len {
                for (i, l) in lengths.into_iter().enumerate() {
                    if left < l {
                        let dom = has(self.day, left + 1);
                        return has(self.month, i as i64 + 1)
                            && if self.either { dom || dow } else { dom && dow };
                    }
                    left -= l;
                }
            }
            left -= len;
            y += 1;
        }
    }
    pub fn matches(&self, t: i64) -> bool {
        if t % 60 != 0 || t.abs_diff(0) > 253402300799 {
            return false;
        }
        let i = self.offsets.partition_point(|(start, _)| *start <= t) - 1;
        let (start, off) = self.offsets[i];
        if self.fixed && i > 0 {
            let prev = self.offsets[i - 1].1;
            if t - start < (off - prev).abs() {
                return off > prev && (self.wall(t + prev) || self.wall(t + off));
            }
        }
        self.wall(t + off)
    }
    pub fn next(&self, after: i64) -> Option<i64> {
        let t = after.div_euclid(60).checked_add(1)?.checked_mul(60)?;
        if t.abs_diff(0) > 253402300799 {
            return None;
        }
        (0..8 * 366 * 1440i64)
            .map(|i| t + i * 60)
            .find(|v| self.matches(*v))
    }
    pub fn spread(&self, id: &str) -> i64 {
        if self.minute.count_ones() > 1 {
            0
        } else {
            i64::from(Sha256::digest(id)[0] % 60)
        }
    }
}
#[derive(Default, Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Clock {
    pub through: i64,
    pub paused: bool,
    pub missed: u64,
    pub latest: Option<i64>,
}
impl Clock {
    pub fn pause(&mut self, caller: super::Caller, value: bool) -> Result<()> {
        super::person(caller)?;
        self.paused = value;
        Ok(())
    }
    pub fn tick(
        &mut self,
        s: &Schedule,
        id: &str,
        now: i64,
        settled: bool,
        grace_minutes: u32,
    ) -> Option<i64> {
        if !settled || now <= self.through {
            return None;
        }
        let spread = s.spread(id);
        let mut last = None;
        let mut t = self
            .through
            .saturating_sub(spread)
            .div_euclid(60)
            .saturating_mul(60);
        while let Some(next) = t.checked_add(60) {
            t = next;
            if t > now.saturating_sub(spread) {
                break;
            }
            if s.matches(t) {
                if let Some(previous) = last.replace(t) {
                    self.latest = Some(previous);
                    self.missed = self.missed.saturating_add(1);
                }
            }
        }
        self.through = now;
        let t = last?;
        if !self.paused && now - t - spread <= i64::from(grace_minutes) * 60 {
            Some(t)
        } else {
            self.missed = self.missed.saturating_add(1);
            self.latest = Some(t);
            None
        }
    }
}
