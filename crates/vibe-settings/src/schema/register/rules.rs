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
            Flag(_) | LinuxPaste | WindowsPaste | Reuse => KeyType::Bool,
            Number(..) | OptionalNumber(..) => KeyType::Int,
            Choice(_) | OptionalChoice(_) => KeyType::Enum,
            ForgeAccounts | Strings | Records | Events | Card | Indicators | Launchers => {
                KeyType::Array
            }
            Consent | Object | Retention(_) | Auth => KeyType::Table,
            _ => KeyType::String,
        }
    }
    pub fn default_for(self, p: Platform) -> Option<Value> {
        Some(match self {
            OptionalChoice(_) | OptionalNumber(..) | Secret | Unavailable | CleanupOverride
            | Chord => return None,
            Flag(b) => b.into(),
            Number(_, _, d) => d.into(),
            Choice(c) => c[0].into(),
            Text | Hours => "".into(),
            ForgeAccounts | Strings | Records => list(&[]),
            Consent | Object => Value::Table(Table::new()),
            Auth => Value::Table(Table::from_iter([(
                "method".into(),
                "oauth-personal".into(),
            )])),
            Separators => " ,:;()[]{}".into(),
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
            LinuxPaste => (p == Platform::Linux).into(),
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
            Flag(_) | LinuxPaste | WindowsPaste | Reuse => v.is_bool(),
            OptionalNumber(a, b) | Number(a, b, _) => range(a, b),
            OptionalChoice(c) | Choice(c) => v.as_str().is_some_and(|s| c.contains(&s)),
            Text => v.is_str(),
            Strings => v.as_array().is_some_and(|a| a.iter().all(Value::is_str)),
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
            Object => v.is_table(),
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
            Separators => crate::portable::valid("wordSeparators", v),
            Card => {
                strings(CARD_ORDER)
                    && ["status", "unread"].iter().all(|k| {
                        v.as_array()
                            .unwrap()
                            .iter()
                            .any(|item| item.as_str() == Some(k))
                    })
            }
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
