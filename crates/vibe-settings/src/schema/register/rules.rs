#![deny(unsafe_code)]
use super::{KeyType, Platform};
use toml::{Table, Value};
pub const CARD_ORDER: &[&str] = &[
    "status",
    "unread",
    "ci",
    "branch",
    "issue",
    "linear-issue",
    "jira-issue",
    "pr",
    "automation",
    "cli",
    "comment",
    "ports",
    "inline-agents",
    "host",
];
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    Flag(bool),
    /// Min, max, step and default in hundredths, to avoid fractional step drift.
    Decimal(i64, i64, i64, i64),
    Contrast,
    CacheTtl,
    OptionalFlag,
    OptionalTable,
    AccountMap,
    ObjectEntry(&'static str, &'static str),
    Processes,
    OptionalText,
    OptionalStrings,
    MemoryLimits,
    IdleSuspend,
    Literal(&'static str),
    BoolMap,
    WorkspaceScope,
    Tabs,
    Formatter,
    Stepped(i64, i64, i64, i64),
    Number(i64, i64, i64),
    Choice(&'static [&'static str]),
    // TOML represents null by absence, never by a sentinel scalar.
    OptionalChoice(&'static [&'static str]),
    OptionalNumber(i64, i64),
    Consent,
    ForgeAccounts,
    Text,
    Strings,
    Records,
    Object,
    Auth,
    CleanupOverride,
    Secret,
    Unavailable,
    Chord,
    Separators,
    Card,
    Indicators,
    Events,
    Hours,
    Retention(i64),
    Hibernate,
    LinuxPaste,
    WindowsPaste,
    Reuse,
    Launchers,
}
use Rule::*;
fn list(items: &[&str]) -> Value {
    Value::Array(items.iter().map(|s| Value::from(*s)).collect())
}
impl Rule {
    pub fn kind(self) -> KeyType {
        match self {
            OptionalFlag | Flag(_) | LinuxPaste | WindowsPaste | Reuse => KeyType::Bool,
            // Legacy form controls have no decimal widget. Use text input,
            // not integer input; the rule validates the TOML decimal.
            Decimal(..) | Contrast => KeyType::String,
            CacheTtl | Processes | Stepped(..) | Number(..) | OptionalNumber(..) => KeyType::Int,
            Choice(_) | OptionalChoice(_) => KeyType::Enum,
            Tabs | OptionalStrings | ForgeAccounts | Strings | Records | Events | Card
            | Indicators | Launchers => KeyType::Array,
            OptionalTable | AccountMap | ObjectEntry(..) | BoolMap | WorkspaceScope | Formatter
            | Consent | Object | Retention(_) | Auth => KeyType::Table,
            _ => KeyType::String,
        }
    }
    pub fn default_for(self, p: Platform) -> Option<Value> {
        Some(match self {
            OptionalTable | OptionalFlag | Contrast | OptionalStrings | OptionalText
            | MemoryLimits | Processes | OptionalChoice(_) | OptionalNumber(..) | Secret
            | Unavailable | CleanupOverride | Chord => return None,
            Flag(b) => b.into(),
            Decimal(_, _, _, d) => (d as f64 / 100.).into(),
            CacheTtl => 300000.into(),
            IdleSuspend => "60000".into(),
            Literal(s) => s.into(),
            Stepped(_, _, _, d) | Number(_, _, d) => d.into(),
            Choice(c) => c[0].into(),
            Text | Hours => "".into(),
            Tabs | ForgeAccounts | Strings | Records => list(&[]),
            ObjectEntry(k, v) => Value::Table(Table::from_iter([(k.into(), v.into())])),
            AccountMap | Formatter | WorkspaceScope | BoolMap | Consent | Object => {
                Value::Table(Table::new())
            }
            Auth => Value::Table(Table::from_iter([(
                "method".into(),
                "oauth-personal".into(),
            )])),
            Separators => " ()[]{}',\"`".into(),
            Card => list(
                &CARD_ORDER
                    .iter()
                    .copied()
                    .filter(|s| !matches!(*s, "ci" | "branch"))
                    .collect::<Vec<_>>(),
            ),
            Indicators => list(&["attention"]),
            Events => list(&["asking", "failed", "review"]),
            Retention(days) => Value::Table(Table::from_iter([
                ("enabled".into(), false.into()),
                ("after_days".into(), days.into()),
            ])),
            Hibernate => "off".into(),
            LinuxPaste => matches!(p, Platform::Linux | Platform::Mac).into(),
            WindowsPaste => (p == Platform::Windows).into(),
            Reuse => matches!(p, Platform::Linux | Platform::Mac).into(),
            Launchers => Value::Array(vec![Value::Table(Table::from_iter([
                ("label".into(), "VS Code".into()),
                ("command".into(), "code".into()),
            ]))]),
        })
    }
    pub fn valid(self, v: &Value) -> bool {
        let range = |a, b| v.as_integer().is_some_and(|x| (a..=b).contains(&x));
        let strings = |allowed: &[&str]| {
            v.as_array().is_some_and(|a| {
                let mut seen = std::collections::BTreeSet::new();
                a.iter().all(|item| {
                    item.as_str().is_some_and(|s| {
                        seen.insert(s) && (allowed.is_empty() || allowed.contains(&s))
                    })
                })
            })
        };
        match self {
            CleanupOverride => v.is_table() || v.as_str() == Some("off"),
            Secret | Unavailable => false,
            OptionalFlag | Flag(_) | LinuxPaste | WindowsPaste | Reuse => v.is_bool(),
            Stepped(a, b, step, _) => {
                range(a, b)
                    && v.as_integer()
                        .is_some_and(|n| n.abs_diff(a) % step as u64 == 0)
            }
            OptionalNumber(a, b) | Number(a, b, _) => range(a, b),
            OptionalChoice(c) | Choice(c) => v.as_str().is_some_and(|s| c.contains(&s)),
            Literal(_) | OptionalText | Text => v.is_str(),
            CacheTtl => matches!(v.as_integer(), Some(300000 | 3600000)),
            Processes => range(64, u32::MAX as i64) || v.as_integer() == Some(0),
            MemoryLimits => v.as_str().is_some_and(memory_limits),
            IdleSuspend => v.as_str().is_some_and(|s| {
                matches!(s, "off" | "false" | "default") || s.parse::<i32>().is_ok_and(|n| n >= 0)
            }),
            Decimal(min, max, step, _) => decimal(v, min, max, step),
            Contrast => decimal(v, 100, 2100, 10),
            BoolMap => v
                .as_table()
                .is_some_and(|t| t.iter().all(|(k, x)| !k.trim().is_empty() && x.is_bool())),
            Formatter => v.as_table().is_some_and(|t| {
                t.is_empty()
                    || t.get("command")
                        .and_then(Value::as_str)
                        .is_some_and(|s| !s.trim().is_empty() && s.chars().count() <= 4096)
                        && t.get("globs")
                            .is_none_or(|a| Strings.valid(a) && a.as_array().unwrap().len() <= 32)
            }),
            WorkspaceScope => v.as_table().is_some_and(|t| {
                t.iter().all(|(k, x)| match k.as_str() {
                    "default_for_future" => x.is_bool(),
                    "enabled" | "disabled" => {
                        Strings.valid(x) && x.as_array().unwrap().len() <= 1000
                    }
                    _ => false,
                })
            }),
            Tabs => Records.valid(v) && v.as_array().unwrap().len() <= 256,
            OptionalStrings | Strings => v.as_array().is_some_and(|a| a.iter().all(Value::is_str)),
            Records => v.as_array().is_some_and(|a| a.iter().all(Value::is_table)),
            Consent => v.as_table().is_some_and(|t| {
                t.iter().all(|(agent, decision)| {
                    !agent.trim().is_empty()
                        && matches!(decision.as_str(), Some("granted" | "declined"))
                })
            }),
            ForgeAccounts => v.as_array().is_some_and(|rows| {
                rows.iter().all(|row| {
                    row.as_table()
                        .is_some_and(|t| nonblank(t, "repo") && nonblank(t, "sign_in"))
                })
            }),
            AccountMap => v
                .as_table()
                .is_some_and(|t| t.values().all(|a| Strings.valid(a))),
            OptionalTable | ObjectEntry(..) | Object => v.is_table(),
            Auth => v
                .as_table()
                .is_some_and(|t| match t.get("method").and_then(Value::as_str) {
                    Some("oauth-enterprise") => {
                        ["project", "location"].iter().all(|k| nonblank(t, k))
                    }
                    Some("oauth-personal" | "api-key" | "adc") => true,
                    _ => false,
                }),
            Chord => {
                v.as_bool() == Some(false)
                    || v.as_str().is_some_and(|s| {
                        !s.trim().is_empty() && s.len() <= 128 && !s.chars().any(char::is_control)
                    })
            }
            Separators => v.is_str(),
            Card => Strings.valid(v),
            Indicators => strings(&[]),
            Events => strings(&[
                "asking",
                "failed",
                "review",
                "shell-bell",
                "ci",
                "pr",
                "suggestion",
                "automation",
            ]),
            Hours => v.as_str().is_some_and(|s| {
                s.is_empty() || s.split_once('-').is_some_and(|(a, b)| clock(a) && clock(b))
            }),
            Retention(_) => v.as_table().is_some_and(|t| {
                t.len() == 2
                    && t.get("enabled").is_some_and(Value::is_bool)
                    && t.get("after_days")
                        .and_then(Value::as_integer)
                        .is_some_and(|d| (1..=3650).contains(&d))
            }),
            Hibernate => v.as_str() == Some("off") || range(1, 1440),
            Launchers => v.as_array().is_some_and(|a| {
                a.len() <= 8
                    && a.iter().all(|item| {
                        item.as_table().is_some_and(|t| {
                            nonblank(t, "label")
                                && nonblank(t, "command")
                                && t.get("args").is_none_or(|args| Strings.valid(args))
                        })
                    })
            }),
        }
    }
}
fn nonblank(t: &Table, k: &str) -> bool {
    t.get(k)
        .and_then(Value::as_str)
        .is_some_and(|s| !s.trim().is_empty())
}
fn clock(s: &str) -> bool {
    s.len() == 5
        && s.split_once(':').is_some_and(|(h, m)| {
            h.len() == 2
                && h.bytes().chain(m.bytes()).all(|b| b.is_ascii_digit())
                && h < "24"
                && m < "60"
        })
}

fn decimal(v: &Value, min: i64, max: i64, step: i64) -> bool {
    v.as_float()
        .or_else(|| v.as_integer().map(|n| n as f64))
        .is_some_and(|n| {
            let scaled = n * 100.;
            scaled.is_finite()
                && (scaled - scaled.round()).abs() < 1e-8
                && (min..=max).contains(&(scaled.round() as i64))
                && (scaled.round() as i64 - min) % step == 0
        })
}
fn memory_limits(s: &str) -> bool {
    fn size(s: &str) -> Option<u64> {
        let (digits, shift) = match s.as_bytes().last()? {
            b'K' => (&s[..s.len() - 1], 10),
            b'M' => (&s[..s.len() - 1], 20),
            b'G' => (&s[..s.len() - 1], 30),
            b'T' => (&s[..s.len() - 1], 40),
            _ => (s, 0),
        };
        digits.parse::<u64>().ok()?.checked_mul(1 << shift)
    }
    let (ram, swap) = s.split_once(':').unwrap_or((s, "0"));
    size(ram).is_some_and(|n| n >= 256 << 20) && size(swap).is_some()
}

#[test]
fn card_and_middle_click_register_domains() {
    assert!(Card.valid(&list(&["pr", "future", "pr"])));
    assert!(Card.valid(&list(&[])));
    assert!(!Card.valid(&Value::Array(vec![false.into()])));
    for (platform, expected) in [
        (Platform::Mac, true),
        (Platform::Linux, true),
        (Platform::Windows, false),
    ] {
        assert_eq!(
            LinuxPaste.default_for(platform),
            Some(Value::Boolean(expected))
        );
    }
}
