#![deny(unsafe_code)]
use super::{Chat, Kind, Value};
use serde_json::json;

impl Chat {
    pub(super) fn surface(&self, agent: &str) -> Kind {
        let selected = self
            .chat
            .get("per_agent_surface")
            .and_then(|v| v.get(agent))
            .and_then(Value::as_str)
            .filter(|s| matches!(*s, "chat" | "terminal"))
            .or_else(|| self.text("default_surface"));
        if selected == Some("chat") {
            Kind::Chat
        } else {
            Kind::Terminal
        }
    }

    pub(super) fn idle_limit(&self) -> usize {
        self.chat
            .get("idle_stop_minutes")
            .and_then(Value::as_integer)
            .filter(|n| *n >= 0)
            .map(|n| usize::try_from(n).unwrap_or(usize::MAX))
            .unwrap_or(30)
    }

    pub fn shortcut(&self) -> &str {
        match self.text("send_shortcut") {
            Some(key @ ("mod-enter" | "shift-enter")) => key,
            _ => "enter",
        }
    }

    pub fn queue_follow_ups(&self) -> bool {
        self.flag("queue_follow_ups", true)
    }

    pub fn markdown_enabled(&self) -> bool {
        self.flag("composer_markdown", true)
    }

    pub fn scroll_on_send(&self) -> bool {
        self.flag("scroll_to_latest_on_send", true)
    }

    /// Owner preflight: resolve targets without running a naming command or sending text.
    pub(crate) fn plan(
        &self,
        agent: &str,
        prompt: &str,
        native: Option<&str>,
    ) -> serde_json::Value {
        let mut tools = Vec::new();
        self.register_tools(agent, |name| tools.push(name.to_owned()));
        let mut resume = false;
        self.after_reset(|| resume = true);
        let naming = self.title(agent, prompt, |target, _| Some(target.to_owned()));
        let mut predictor = None;
        let suggestion = self.suggestion(agent, native.map(str::to_owned), |target| {
            predictor = Some(target.to_owned());
            None
        });
        json!({
            "surface": if self.surface(agent) == Kind::Chat {"chat"} else {"terminal"},
            "naming_agent": naming,
            "tools": tools,
            "after_reset": if resume {"continue"} else {"none"},
            "idle_stop_minutes": self.idle_limit(),
            "background_compaction": agent == "claude" && self.flag("background_compaction", false),
            "idle_compaction": agent == "claude" && self.flag("idle_compaction", true),
            "restart": if self.flag("resume_on_restart", true) {"restore_live"} else {"fresh"},
            "busy_follow_up": if self.queue_follow_ups() {"queue"} else {"steer_if_supported"},
            "suggestion": suggestion,
            "predictor": predictor,
            "composer": {
                "shortcut": self.shortcut(), "markdown": self.markdown_enabled(),
                "preview": self.compose(prompt, agent), "scroll_to_latest": self.scroll_on_send()
            }
        })
    }
}
