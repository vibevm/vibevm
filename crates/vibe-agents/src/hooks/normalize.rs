#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A04-hooks#providers");
use super::{Envelope, matches_secret, providers};
use crate::*;
use Tier1Agent::*;
use serde_json::{Value, json};
use std::collections::{BTreeMap, VecDeque};
pub(super) fn text<'a>(v: &'a Value, keys: &[&str]) -> Option<&'a str> {
    keys.iter()
        .filter_map(|k| v[*k].as_str())
        .find(|s| !s.trim().is_empty())
}
pub fn session(s: &str) -> Option<SessionId> {
    let t = s.trim();
    (!t.is_empty()
        && !t.starts_with('-')
        && t.encode_utf16().count() <= 512
        && !s.chars().any(|c| c.is_ascii_control()))
    .then(|| t.into())
}
pub(super) fn cap(s: &str, mut n: usize) -> String {
    s.chars()
        .take_while(|c| {
            if c.len_utf16() > n {
                return false;
            }
            n -= c.len_utf16();
            true
        })
        .collect()
}
pub(super) fn line(s: &str, n: usize) -> String {
    cap(&s.split_whitespace().collect::<Vec<_>>().join(" "), n)
}
pub(super) fn message(s: &str) -> String {
    let mut result = String::new();
    let mut blank = false;
    for l in s
        .replace("\r\n", "\n")
        .split(['\n', '\r', '\u{2028}', '\u{2029}'])
    {
        if l.trim().is_empty() {
            blank = true;
            continue;
        }
        if !result.is_empty() {
            result.push_str(if blank { "\n\n" } else { "\n" })
        }
        blank = false;
        result.push_str(l);
        if result.len() > 32000 {
            break;
        }
    }
    cap(result.trim(), 8000)
}
fn path_field(v: &Value, keys: &[&str]) -> Option<String> {
    let raw = text(v, keys)?;
    (!raw.chars().any(char::is_control)).then(|| cap(raw.trim(), 4096))
}
pub(super) fn safe(s: &str) -> String {
    let lower = s.to_ascii_lowercase();
    if [
        "token",
        "secret",
        "password",
        "passwd",
        "api_key",
        "api-key",
        "bearer ",
        "authorization",
        "sk-",
        "://",
        "private key",
        "credential",
    ]
    .iter()
    .any(|x| lower.contains(x))
    {
        "[redacted]".into()
    } else {
        line(s, 160)
    }
}
pub fn preview(tool: &str, input: &Value) -> Option<String> {
    let value = match tool {
        "__proto__" | "prototype" | "constructor" | "toString" | "hasOwnProperty" | "valueOf" => {
            return None;
        }
        "apply_patch" => input["command"].as_str()?.lines().find_map(|s| {
            ["*** Update File: ", "*** Add File: ", "*** Delete File: "]
                .iter()
                .find_map(|p| s.strip_prefix(p))
        })?,
        "Agent" | "Task" | "agent" => input["description"].as_str()?,
        "skill" | "Skill" => input["skill"].as_str()?,
        _ if input["questions"].is_array() => {
            let questions = input["questions"]
                .as_array()?
                .iter()
                .filter_map(|q| text(q, &["question", "title"]))
                .take(20)
                .collect::<Vec<_>>()
                .join(", ");
            return Some(safe(&questions));
        }
        _ => text(
            input,
            &[
                "question",
                "command",
                "cmd",
                "CommandLine",
                "filepath",
                "file_path",
                "path",
                "url",
                "pattern",
            ],
        )?,
    };
    Some(safe(value))
}
pub(super) fn interactive(input: &Value, d: &Details, no_always: bool) -> String {
    let mut obj = if d.ask_kind == Some(AskKind::Permission) {
        json!({"approval":{"tool":d.tool_name,"summary":d.tool_input}})
    } else {
        let questions:Vec<_>=input["questions"].as_array().into_iter().flatten().take(32).map(|q|json!({"question":safe(text(q,&["question","title"]).unwrap_or_default()),"options":q["options"].as_array().into_iter().flatten().take(12).filter_map(|v|v.as_str().or_else(||v["label"].as_str())).map(safe).collect::<Vec<_>>() })).collect();
        json!({"questions":questions,"summary":d.tool_input})
    };
    if no_always {
        obj["disallow_always"] = json!(true)
    }
    let s = obj.to_string();
    if s.encode_utf16().count() > 16000 {
        json!({"summary":d.tool_input}).to_string()
    } else {
        s
    }
}
#[derive(Clone, Default)]
pub(super) struct Memory {
    pub questions: VecDeque<(u64, LeadStatus)>,
    pub displaced: Option<LeadStatus>,
    pub children: Vec<String>,
}
#[derive(Default)]
pub struct Normalizer {
    memory: BTreeMap<AgentId, (String, Memory)>,
    challenges: VecDeque<(AgentId, u32, u32)>,
}
impl Normalizer {
    /// The process host probes the incumbent asynchronously; only it may retire and re-register a pane.
    pub fn take_challenge(&mut self) -> Option<(AgentId, u32, u32)> {
        self.challenges.pop_front()
    }
    pub fn forget(&mut self, id: &AgentId) {
        self.memory.remove(id);
    }
    pub fn ingest(&mut self, engine: &mut StatusEngine, e: Envelope, now: u64) -> bool {
        if !e.valid() {
            return false;
        }
        let id = AgentId::from(e.pane_key.as_str());
        let Some(row) = engine.get(&id) else {
            return false;
        };
        let o = &row.owner;
        if row.ended
            || o.provider.is_some_and(|p| p != e.provider)
            || !matches_secret(&o.launch_token, &e.launch_token)
        {
            return false;
        }
        if let (Some(a), Some(b)) = (o.pid, e.agent_process.as_ref())
            && a != b.pid
        {
            if !e.is_replay && self.challenges.len() < 64 {
                self.challenges.push_back((id, a, b.pid))
            }
            return false;
        }
        let v = &e.payload;
        let p = e.provider;
        if e.notify {
            let root = o.session_id.clone();
            return p == Codex
                && v["type"] == "agent-turn-complete"
                && text(v, &["thread_id", "thread-id"])
                    .and_then(session)
                    .is_some_and(|t| {
                        Some(&t) == root.as_ref()
                            && engine.notify(&id, "agent-turn-complete", Some(&t), now)
                    });
        }
        let Some(name) = text(v, &["hook_event_name", "event", "type"]) else {
            return false;
        };
        let sid = match [
            "session_id",
            "sessionID",
            "conversation_id",
            "conversationId",
            "thread_id",
        ]
        .iter()
        .find_map(|key| v.get(key))
        {
            None => None,
            Some(raw) => {
                let Some(id) = raw.as_str().and_then(session) else {
                    return false;
                };
                if p == Claude && id.0.starts_with("ses_") {
                    return false;
                }
                Some(id)
            }
        };
        let mut mem = self
            .memory
            .get(&id)
            .filter(|(token, _)| token == &e.launch_token)
            .map(|(_, m)| m.clone())
            .unwrap_or_default();
        if p == Hermes {
            if v["platform"] == "subagent" {
                if let Some(s) = sid
                    && mem.children.len() < 128
                {
                    mem.children.push(s.0);
                    self.memory.insert(id, (e.launch_token, mem));
                }
                return false;
            }
            if sid.as_ref().is_some_and(|s| mem.children.contains(&s.0)) {
                return false;
            }
        }
        let child = v.get("agent_id").is_some_and(Value::is_string)
            || matches!(name, "SubagentStart" | "SubagentStop" | "TeammateIdle");
        let provider_session = match p {
            Hermes => {
                matches!(
                    name,
                    "on_session_start" | "on_session_reset" | "pre_llm_call"
                ) && matches!(
                    v["platform"].as_str(),
                    Some("cli" | "tui" | "desktop" | "acp")
                )
            }
            Pi => text(v, &["session_file"]).is_some(),
            _ => !child,
        };
        let session_id = if provider_session {
            sid.or_else(|| o.session_id.clone())
        } else {
            o.session_id.clone()
        };
        let Some((edge, mut lead)) = providers::project(row, &e, name, &mut mem) else {
            return false;
        };
        if row.resume_retired == Some(true) && (e.is_replay || edge != HookEdge::TurnStart) {
            return false;
        }
        lead.details.agent_type = Some(p.slug().into());
        lead.normalize();
        let input = HookInputEvent {
            id: id.clone(),
            provider: p,
            pid: e.agent_process.map(|a| a.pid).or(o.pid),
            launch_token: e.launch_token.clone(),
            session_id,
            continues: text(v, &["continues"]).and_then(session),
            turn_id: text(v, &["turn_id"]).and_then(session).map(|s| TurnId(s.0)),
            edge,
            lead,
        };
        let (transcript, cwd) = if provider_session
            && !child
            && (p != Claude
                || name == "SessionStart"
                    && matches!(v["source"].as_str(), Some("startup" | "resume")))
        {
            let keys: &[&str] = if p == Pi {
                &["session_file"]
            } else {
                &["transcript_path", "transcriptPath"]
            };
            (path_field(v, keys), path_field(v, &["launch_cwd", "cwd"]))
        } else {
            (None, None)
        };
        if engine.ingest_with_paths(input, now, transcript, cwd) {
            self.memory.insert(id, (e.launch_token, mem));
            true
        } else {
            false
        }
    }
}
