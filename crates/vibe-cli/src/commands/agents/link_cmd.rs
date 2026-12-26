#![deny(unsafe_code)]
use super::{surface::*, *};
use serde_json::{Value, json};
pub const SPECS: &[Spec] = &[
    ("list", "worktree", ""),
    ("find", "!query worktree", "query"),
    ("add", "worktree +link", "link"),
    ("remove", "worktree +link", "link"),
];
fn field<'a>(s: &'a str, name: &str) -> Option<&'a str> {
    s.lines()
        .filter_map(|line| line.split_once(':'))
        .find(|(k, _)| k.trim().eq_ignore_ascii_case(name))
        .map(|(_, v)| v.trim())
}
fn uuid(s: &str) -> bool {
    s.len() == 36
        && s.bytes().enumerate().all(|(i, b)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        })
}
pub fn reference(s: &str, flag: &str) -> Result<String> {
    if flag != "terminal"
        && let Some(session) = field(s, "Session ID")
            .or_else(|| field(s, "Structured Session ID"))
            .or_else(|| field(s, "Agent Session ID"))
    {
        ensure!(!session.is_empty(), "empty session ID");
        return Ok(if flag == "to" {
            format!("session:{session}")
        } else {
            session.to_owned()
        });
    }
    let id = field(s, "Terminal Tab ID")
        .or_else(|| field(s, "Tab ID"))
        .unwrap_or(s)
        .trim();
    if !uuid(id) {
        ensure!(!id.chars().any(char::is_control), "invalid reference");
        return Ok(id.to_owned());
    }
    resolve(&rpc("pty.roster", json!({}))?, id, flag)
}
fn resolve(v: &Value, id: &str, flag: &str) -> Result<String> {
    let ids: Vec<_> = v
        .as_array()
        .context("missing roster")?
        .iter()
        .filter(|row| {
            ["tab_id", "tabId", "id"].iter().any(|key| {
                row[*key]
                    .as_str()
                    .is_some_and(|s| s.eq_ignore_ascii_case(id))
            })
        })
        .filter_map(|row| row["id"].as_str())
        .collect();
    match ids.as_slice() {
        [one] => Ok(one.to_string()),
        [] => anyhow::bail!("terminal_not_ready"),
        _ => anyhow::bail!(
            "ambiguous split tab: {}",
            ids.iter()
                .map(|s| format!("--{flag} {s}"))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}
pub fn run(cmd: &str, p: Value) -> Result<Value> {
    let root = worktree_cmd::resolve(p["worktree"].as_str().unwrap_or("current"))?;
    let key = root.to_str().context("non-UTF8 workspace")?;
    worktree_cmd::catalog(|data| {
        let mut links: Vec<String> = if data["links"][key].is_null() {
            vec![]
        } else {
            serde_json::from_value(data["links"][key].clone())?
        };
        let mut results = vec![];
        if matches!(cmd, "add" | "remove") {
            for link in p["link"].as_array().context("expected --link")? {
                let s = link.as_str().context("invalid link")?;
                ensure!(
                    !s.chars().any(char::is_whitespace)
                        && (s
                            .strip_prefix("https://")
                            .or_else(|| s.strip_prefix("http://"))
                            .is_some_and(|s| s
                                .split_once('/')
                                .is_some_and(|(host, path)| !host.is_empty() && !path.is_empty()))
                            || s.split_once('-').is_some_and(|(k, n)| !k.is_empty()
                                && k.bytes()
                                    .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
                                && n.parse::<u64>().is_ok())),
                    "expected issue URL or tracker key"
                );
                let outcome = match (cmd, links.iter().position(|v| v == s)) {
                    ("add", None) => {
                        links.push(s.into());
                        "changed"
                    }
                    ("add", Some(_)) => "already linked",
                    (_, Some(i)) => {
                        links.remove(i);
                        "changed"
                    }
                    _ => "not linked",
                };
                results.push(json!({"link":s,"outcome":outcome}));
            }
            data["links"][key] = json!(links);
        }
        if cmd == "find" {
            let query = text(&p, "query")?;
            links.retain(|v| v.contains(query))
        }
        Ok(json!({"workspace":key,"links":links,"results":results}))
    })
}
#[test]
fn split_refusal() {
    let msg = resolve(
        &json!([{"tab_id":"one","id":"a"},{"tab_id":"one","id":"b"}]),
        "one",
        "to",
    )
    .unwrap_err()
    .to_string();
    assert!(msg.contains("--to a") && msg.contains("--to b"));
    assert_eq!(
        reference("Tab ID: abc\r\nSession ID: xyz", "id").unwrap(),
        "xyz"
    );
}
