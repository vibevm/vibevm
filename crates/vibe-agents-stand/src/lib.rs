#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A06-model-stand#scripts");
pub mod coexistence;
pub mod harness;
mod http;
pub mod verify;
mod wire;
pub use http::{Exchange, Stand};
use serde::Deserialize;
use serde_json::{Value as V, json};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs, io, path::Path};
pub const DEFAULT_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/scenarios");
#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Scenario {
    pub slug: String,
    pub expected: String,
    pub seed: u64,
    pub steps: Vec<Step>,
}
#[derive(Deserialize, Debug)]
#[serde(tag = "op", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Step {
    Text {
        text: String,
        repeat: Option<usize>,
        rate: Option<f64>,
    },
    Think {
        seconds: f64,
    },
    Thinking {
        text: String,
    },
    Call {
        action: String,
        #[serde(default)]
        args: V,
        #[serde(default)]
        invalid: bool,
        #[serde(default)]
        branches: BTreeMap<String, String>,
    },
    Error {
        codes: Vec<u16>,
        #[serde(default)]
        headers: BTreeMap<String, String>,
        message: String,
        #[serde(default)]
        recover: bool,
    },
    Stall {
        seconds: f64,
    },
    Cut {
        bytes: usize,
    },
    Malformed,
    Stop {
        reason: String,
    },
    Echo,
    Recall,
}
pub type Catalogue = BTreeMap<String, Scenario>;
pub fn load(dir: impl AsRef<Path>) -> io::Result<Catalogue> {
    let mut all = Catalogue::new();
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        if path.extension().is_some_and(|x| x == "json") {
            let s: Scenario = serde_json::from_slice(&fs::read(path)?)?;
            if s.steps.is_empty() || s.slug.is_empty() || all.insert(s.slug.clone(), s).is_some() {
                return Err(io::Error::other("empty or duplicate scenario"));
            }
        }
    }
    Ok(all)
}
fn text(v: &V) -> String {
    if let Some(a) = v.as_array() {
        a.iter().filter_map(|x| x["text"].as_str()).collect()
    } else {
        v.as_str().unwrap_or_default().into()
    }
}
#[derive(Default)]
struct Turn {
    slug: String,
    user: String,
    previous: String,
    results: Vec<V>,
}
fn turn(req: &V) -> Turn {
    let mut t = Turn::default();
    let input = req.get("input").unwrap_or(&req["messages"]);
    if input.is_string() {
        t.user = text(input)
    }
    for m in input.as_array().into_iter().flatten() {
        let c = &m["content"];
        if m["type"] == "function_call_output" {
            t.results.push(m["output"].clone())
        } else if m["role"] == "tool" {
            t.results.push(c.clone())
        } else if m["role"] == "user" {
            let before = t.results.len();
            for b in c
                .as_array()
                .into_iter()
                .flatten()
                .filter(|b| b["type"] == "tool_result")
            {
                t.results.push(b.clone())
            }
            if t.results.len() == before {
                t.previous = std::mem::replace(&mut t.user, text(c));
                t.results.clear()
            }
        }
    }
    t.slug = t
        .user
        .rsplit_once("[[stand:")
        .and_then(|(_, v)| v.split_once("]]"))
        .map(|x| x.0)
        .or_else(|| req["model"].as_str()?.strip_prefix("stand-"))
        .unwrap_or("echo")
        .into();
    t
}
#[derive(Debug, PartialEq)]
pub struct NotApplicable(pub String);
/// An advertised list is authoritative, even if it is empty.
pub fn resolve(action: &str, req: &V, cli: &str) -> Result<String, NotApplicable> {
    let names = match action {
        "ask-user" => "AskUserQuestion request_user_input question ask_user clarify",
        "run-command" | "background-command" => {
            "Bash exec_command shell_command shell run_shell_command terminal"
        }
        "read-file" => "Read read_file readfile",
        "edit-file" => "Edit edit_file replace apply_patch patch",
        "write-file" => "Write write_file",
        "exit-plan" => "ExitPlanMode exit_plan_mode plan_exit",
        "update-plan" => "TodoWrite update_plan todo_write todo",
        "spawn-subagent" => "Agent Task spawn_agent delegate_task",
        "web-fetch" => "WebFetch web_fetch web_extract",
        x => x.strip_prefix("mcp-tool:").unwrap_or(""),
    };
    let norm = |s: &str| s.replace(['-', '_'], "").to_lowercase();
    if let Some(tools) = req.get("tools") {
        let offered: Vec<_> = tools
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|t| {
                t["name"]
                    .as_str()
                    .or_else(|| t["function"]["name"].as_str())
            })
            .collect();
        for alias in std::iter::once(action).chain(names.split_whitespace()) {
            if let Some(n) = offered.iter().find(|n| {
                norm(n) == norm(alias)
                    || (action.starts_with("mcp-tool:") && n.ends_with(&format!("__{alias}")))
            }) {
                return Ok(n.to_string());
            }
        }
    } else if !names.is_empty() && !action.starts_with("mcp-tool:") {
        let first = names.split_whitespace().next().unwrap();
        let fallback = match (cli, action) {
            ("claude", _) => first,
            ("codex", "ask-user") => "request_user_input",
            ("codex", "run-command") => "exec_command",
            ("codex", "update-plan") => "update_plan",
            ("qwen", "run-command") => "run_shell_command",
            ("hermes", "run-command") => "terminal",
            ("pi" | "opencode", "run-command") => "bash",
            _ => "",
        };
        if !fallback.is_empty() {
            return Ok(fallback.into());
        }
    }
    Err(NotApplicable(format!("{cli}: no offered {action}")))
}
fn arguments(name: &str, mut a: V) -> V {
    match name {
        "exec_command" => {
            a = json!({"cmd":a["command"],"sandbox_permissions":a.get("sandbox_permissions").cloned().unwrap_or(json!("use_default"))})
        }
        "request_user_input" | "question" => {
            if let Some(q) = a["questions"].as_array_mut() {
                for (i, item) in q.iter_mut().enumerate() {
                    if name == "question" {
                        item["multiple"] = item["multiSelect"].take()
                    } else {
                        item["id"] = json!(format!("q{i}"));
                        item.as_object_mut().unwrap().remove("multiSelect");
                    }
                }
            }
        }
        "read" | "edit" | "write" => {
            a["path"] = a["file_path"].take();
            if name == "edit" {
                a["oldText"] = a["old_string"].take();
                a["newText"] = a["new_string"].take()
            }
        }
        "update_plan" => {
            a = json!({"plan":a["todos"].as_array().into_iter().flatten().map(|t|json!({"step":t["content"],"status":t["status"]})).collect::<Vec<_>>()})
        }
        _ => {}
    }
    a
}
#[derive(Default, Debug)]
struct Reply {
    text: String,
    thinking: String,
    tool: Option<(String, V, bool)>,
    stop: String,
    delay: f64,
    stall: f64,
    cut: Option<usize>,
    malformed: bool,
    rate: f64,
    error: Option<(u16, BTreeMap<String, String>)>,
    na: Option<String>,
    id: String,
}
fn play(s: &Scenario, t: &Turn, req: &V, cli: &str, attempt: usize) -> Reply {
    let mut r = Reply {
        stop: "end_turn".into(),
        id: format!("{}_{}", s.seed, t.results.len()),
        ..Default::default()
    };
    let mut results = t.results.iter();
    for step in &s.steps {
        match step {
            Step::Text { text, repeat, rate } => {
                r.text.push_str(&text.repeat(repeat.unwrap_or(1)));
                r.rate = rate.unwrap_or_default()
            }
            Step::Think { seconds } => r.delay += seconds,
            Step::Thinking { text } => r.thinking = text.clone(),
            Step::Echo => {
                r.text = format!(
                    "{}\nbytes={}\nsha256={:x}",
                    t.user,
                    t.user.len(),
                    Sha256::digest(t.user.as_bytes())
                )
            }
            Step::Recall => r.text = t.previous.clone(),
            Step::Stop { reason } => {
                r.stop = reason.clone();
                break;
            }
            Step::Cut { bytes } => r.cut = Some(*bytes),
            Step::Stall { seconds } => r.stall = *seconds,
            Step::Malformed => r.malformed = true,
            Step::Error {
                codes,
                headers,
                message,
                recover,
            } => {
                if let Some(code) = codes
                    .get(attempt)
                    .or_else(|| if *recover { None } else { codes.last() })
                {
                    r.error = Some((*code, headers.clone()));
                    r.text = message.clone();
                    break;
                }
            }
            Step::Call {
                action,
                args,
                invalid,
                branches,
            } => {
                if let Some(result) = results.next() {
                    r = Reply {
                        stop: "end_turn".into(),
                        id: r.id,
                        ..Default::default()
                    };
                    let value = result.get("content").unwrap_or(result);
                    let answer = value
                        .as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(|| value.to_string());
                    let lower = answer.to_lowercase();
                    let key = if ["denied", "rejected", "declined", "not allowed"]
                        .iter()
                        .any(|w| lower.contains(w))
                    {
                        "denied"
                    } else if result["is_error"] == true || lower.contains("error") {
                        "error"
                    } else if action == "ask-user" {
                        "answer"
                    } else {
                        "approved"
                    };
                    if let Some(msg) = branches.get(&answer).or_else(|| branches.get(key)) {
                        r.text = msg.replace("{answer}", &answer);
                        break;
                    }
                    continue;
                }
                match resolve(action, req, cli) {
                    Ok(n) => {
                        let mut a = arguments(&n, args.clone());
                        if n == "exec_command"
                            && (s.slug.starts_with("permission-") && s.slug != "permission-auto"
                                || s.slug == "interrupt-in-prompt")
                        {
                            a["sandbox_permissions"] = json!("require_escalated");
                            a["justification"] = json!("Allow the fixture write?");
                        }
                        r.tool = Some((n, a, *invalid));
                        r.stop = "tool_use".into()
                    }
                    Err(NotApplicable(reason)) => {
                        r.text = format!("NotApplicable({reason})");
                        r.na = Some(reason)
                    }
                }
                break;
            }
        }
    }
    r
}

#[cfg(target_os = "linux")]
pub mod pty_driver;
