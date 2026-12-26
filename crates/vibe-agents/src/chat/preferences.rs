#![deny(unsafe_code)]
//! Chat host operations against one snapshot of the resolved [agents] table.
use super::{markdown, media, view_bridge::Registry};
use crate::sessions::{
    history::global_agents,
    journal::{Journal, Result},
    session::{Kind, Lease, Session},
};
use std::{path::Path, process::Command};
use toml::{Table, Value};
#[derive(Default)]
pub struct Chat {
    agents: Table,
    chat: Table,
}
fn agent_selection(value: &Value) -> Option<&str> {
    if value.get("mode").and_then(Value::as_str) == Some("auto") {
        return None;
    }
    ["agent", "agent_id", "target_agent", "target"]
        .iter()
        .find_map(|k| value.get(*k)?.as_str())
        .or_else(|| value.as_str())
        .filter(|s| !s.trim().is_empty())
}
impl Chat {
    pub fn load() -> Self {
        Self::resolved(global_agents().unwrap_or_default())
    }
    pub fn for_workspace(root: &Path) -> Self {
        Self::resolved(crate::sessions::history::layered_agents(Some(root)))
    }
    pub fn resolved(mut agents: Table) -> Self {
        let chat = match agents.remove("chat") {
            Some(Value::Table(t)) => t,
            _ => Table::new(),
        };
        Self { agents, chat }
    }
    fn flag(&self, key: &str, default: bool) -> bool {
        self.chat
            .get(key)
            .and_then(Value::as_bool)
            .unwrap_or(default)
    }
    fn text(&self, key: &str) -> Option<&str> {
        self.chat
            .get(key)?
            .as_str()
            .filter(|s| !s.trim().is_empty())
    }
    fn number(&self, key: &str, min: i64, default: i64) -> usize {
        self.chat
            .get(key)
            .and_then(Value::as_integer)
            .filter(|n| (min..=86400).contains(n))
            .unwrap_or(default) as usize
    }
    /// None requests confirmation, Some reports whether the history line existed.
    pub fn delete_history(
        &self,
        index: &mut crate::sessions::history::Index,
        id: &str,
        confirmed: bool,
    ) -> Result<Option<bool>> {
        if !confirmed
            && self
                .agents
                .get("general")
                .and_then(|v| v.get("confirm_delete_chat"))
                .and_then(Value::as_bool)
                != Some(false)
        {
            return Ok(None);
        }
        index.delete_line(id).map(Some)
    }
    pub fn create(
        &self,
        j: &Journal,
        mut session: Session,
        caller: &str,
        decline: Option<&str>,
        ru: bool,
    ) -> Result<Lease> {
        let surface = self
            .chat
            .get("per_agent_surface")
            .and_then(|v| v.get(&session.provider))
            .and_then(Value::as_str)
            .filter(|s| matches!(*s, "chat" | "terminal"))
            .or_else(|| self.text("default_surface"));
        session.kind = if surface == Some("chat") {
            Kind::Chat
        } else {
            Kind::Terminal
        };
        j.create(&session, caller, decline, ru)
    }
    pub fn restore(
        &self,
        path: &Path,
        live: impl Fn(&str, &str) -> bool,
    ) -> std::io::Result<Registry> {
        if self.flag("resume_on_restart", true) {
            Registry::restore_live(path, live)
        } else {
            Ok(Registry::default())
        }
    }
    /// Prepare a fresh child before applying host-owned credentials and hooks.
    pub fn prepare(&self, cmd: &mut Command, agent: &str, shell: &[(String, String)]) {
        if !matches!(agent, "codex" | "claude") {
            return;
        }
        cmd.env_clear();
        for (k, v) in shell {
            if k.is_empty()
                || k.as_bytes()[0].is_ascii_digit()
                || !k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                || v.contains('\0')
            {
                continue;
            }
            if self.flag("inherit_shell_env", true)
                || matches!(k.as_str(), "PATH" | "LANG" | "LANGUAGE" | "SSH_AUTH_SOCK")
                || k.starts_with("LC_")
                || self
                    .chat
                    .get("shell_env_variables")
                    .and_then(Value::as_array)
                    .is_some_and(|names| names.iter().any(|name| name.as_str() == Some(k.as_str())))
            {
                cmd.env(k, v);
            }
        }
        let mut args = Vec::new();
        self.launch_args(agent, &mut args);
        cmd.args(args);
    }
    pub(crate) fn launch_args(&self, agent: &str, args: &mut Vec<String>) {
        if !args
            .iter()
            .any(|a| a == "--model" || a.starts_with("--model="))
            && let Some(model) = self
                .chat
                .get("remembered_session_options")
                .and_then(|v| v.get(agent))
                .and_then(|v| v.get("model"))
                .and_then(Value::as_str)
                .filter(|s| {
                    !s.is_empty()
                        && !s.starts_with('-')
                        && s.bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b"._-/".contains(&b))
                })
        {
            args.extend(["--model", model].map(String::from));
        }
        if args.iter().any(|a| {
            matches!(
                a.split("=").next(),
                Some(
                    "--permission-mode"
                        | "--ask-for-approval"
                        | "-a"
                        | "--sandbox"
                        | "-s"
                        | "--full-auto"
                        | "--dangerously-skip-permissions"
                        | "--dangerously-bypass-approvals-and-sandbox"
                )
            )
        }) {
            return;
        }
        let permission = self
            .agents
            .get("permission_default")
            .and_then(Value::as_str);
        match (agent, permission) {
            ("claude", Some("ask")) => {
                args.extend(["--permission-mode", "default"].map(String::from));
            }
            ("claude", Some("accept-edits")) => {
                args.extend(["--permission-mode", "acceptEdits"].map(String::from));
            }
            ("codex", Some("ask")) => {
                args.extend(["--ask-for-approval", "on-request"].map(String::from));
            }
            ("claude", Some("auto")) => {
                args.extend(["--permission-mode", "auto"].map(String::from))
            }
            ("claude", Some("full-access")) => {
                args.extend(["--permission-mode", "bypassPermissions"].map(String::from))
            }
            ("codex", Some("auto")) => args.extend(
                [
                    "--sandbox",
                    "workspace-write",
                    "--ask-for-approval",
                    "on-request",
                ]
                .map(String::from),
            ),
            ("codex", Some("full-access")) => args.extend(
                [
                    "--sandbox",
                    "danger-full-access",
                    "--ask-for-approval",
                    "never",
                ]
                .map(String::from),
            ),
            _ => {}
        }
    }
    pub fn register_tools(&self, agent: &str, mut register: impl FnMut(&str)) {
        if agent == "claude" && self.flag("claude_artifact_tool", false) {
            register("Artifact")
        }
    }
    pub fn title(
        &self,
        agent: &str,
        prompt: &str,
        name: impl FnOnce(&str, &str) -> Option<String>,
    ) -> Option<String> {
        if !self.flag("auto_name", true)
            || agent == "antigravity" && !self.flag("antigravity_naming", false)
            || prompt.trim().is_empty()
        {
            return None;
        }
        let recipe = self
            .chat
            .get("naming_recipe")
            .and_then(agent_selection)
            .unwrap_or("own");
        name(if recipe == "own" { agent } else { recipe }, prompt).map(|s| {
            s.lines()
                .next()
                .unwrap_or_default()
                .chars()
                .take(128)
                .collect()
        })
    }
    pub fn suggestion(
        &self,
        agent: &str,
        native: Option<String>,
        predict: impl FnOnce(&str) -> Option<String>,
    ) -> Option<String> {
        if !self.flag("prompt_suggestions", true) {
            return None;
        }
        native.or_else(|| {
            if self
                .agents
                .get("chat_prompt_suggestions_fallback")
                .and_then(Value::as_bool)
                != Some(true)
            {
                return None;
            }
            let predictor = self
                .agents
                .get("chat_prompt_suggestions_agent")
                .and_then(agent_selection)
                .filter(|s| !s.is_empty() && *s != "own")
                .unwrap_or(agent);
            predict(predictor)
        })
    }
    pub fn after_reset(&self, continue_turn: impl FnOnce()) {
        if self.flag("auto_continue_usage_limit", true)
            || self
                .agents
                .get("accounts")
                .and_then(|a| a.get("automatic_switching"))
                .and_then(Value::as_bool)
                == Some(true)
        {
            continue_turn()
        }
    }
    pub fn maintenance(
        &self,
        agent: &str,
        idle_minutes: Option<usize>,
        tokens: usize,
        stop: impl FnOnce(),
        compact: impl FnOnce(),
    ) {
        let limit = self.number("idle_stop_minutes", 0, 30);
        if limit > 0 && idle_minutes.is_some_and(|m| m >= limit) {
            stop()
        } else if agent == "claude"
            && tokens > 200_000
            && if idle_minutes.is_some() {
                self.flag("idle_compaction", true)
            } else {
                self.flag("background_compaction", false)
            }
        {
            compact()
        }
    }
    pub fn compose(&self, draft: &str, details: &str) -> String {
        let mut text = if self.flag("composer_markdown", true) {
            markdown::render(draft)
        } else {
            draft.to_owned()
        };
        if !details.is_empty() && self.flag("composer_details", false) {
            text.push('\n');
            text.push_str(details)
        }
        text
    }
    pub fn columns(&self, columns: usize) -> usize {
        columns
            .max(2)
            .min(match self.text("width").unwrap_or("comfortable") {
                "wide" => 120,
                "full" => usize::MAX,
                _ => 80,
            })
    }
    pub fn transcript(&self, turn: Turn<'_>, columns: usize) -> Vec<String> {
        let width = self.columns(columns);
        let mut out = Vec::new();
        let mut append = |s: &str| out.extend(media::wrap_at(&markdown::render(s), width));
        if turn.unread && self.flag("mark_new_messages", true) {
            append("── ● ──")
        }
        append(turn.text);
        for (key, content) in [
            ("opened_pull_requests", turn.pr),
            ("turn_diff_summary", turn.diff),
            ("inline_visuals", turn.visual),
        ] {
            if self.flag(key, true)
                && let Some(s) = content
            {
                append(s)
            }
        }
        if self.flag("ci_result_lines", true) {
            for line in turn.ci.lines() {
                append(line)
            }
        }
        out
    }
    pub fn submit(
        &self,
        state: &mut Composer,
        key: &str,
        busy: bool,
        steer: bool,
        send: impl FnOnce(&str, bool) -> bool,
    ) {
        if key != self.text("send_shortcut").unwrap_or("enter") {
            if matches!(key, "enter" | "shift-enter" | "mod-enter") {
                state.draft.push('\n')
            }
            return;
        }
        self.deliver(state, busy, steer, send)
    }
    pub(crate) fn deliver(
        &self,
        state: &mut Composer,
        busy: bool,
        steer: bool,
        send: impl FnOnce(&str, bool) -> bool,
    ) {
        if state.draft.trim().is_empty() {
            return;
        }
        if busy && (!steer || self.flag("queue_follow_ups", true)) {
            state.pending.push_back(std::mem::take(&mut state.draft));
        } else if send(&state.draft, busy) {
            state.draft.clear()
        } else {
            return;
        }
        if self.flag("scroll_to_latest_on_send", true) {
            state.scroll_back = 0
        }
    }
}
#[derive(Default)]
pub struct Composer {
    pub draft: String,
    pub pending: std::collections::VecDeque<String>,
    pub scroll_back: usize,
}
#[derive(Default)]
pub struct Turn<'a> {
    pub text: &'a str,
    pub unread: bool,
    pub pr: Option<&'a str>,
    pub diff: Option<&'a str>,
    pub visual: Option<&'a str>,
    pub ci: &'a str,
}
