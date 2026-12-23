#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A04-hooks#providers");
use super::{Envelope, normalize::*};
use crate::*;
use serde_json::{Value, json};
use {BaseState::*, HookEdge::*, Tier1Agent::*};
fn child(id: &str, state: BaseState) -> ChildStatus {
    ChildStatus {
        id: line(id, 200),
        agent_type: None,
        kind: ChildKind::Agent,
        residency: None,
        state,
        ask_kind: (state == Waiting).then_some(AskKind::Permission),
        monitoring: false,
    }
}
fn uuid(s: &str) -> bool {
    s.len() == 36
        && s.bytes().enumerate().all(|(i, c)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                c == b'-'
            } else {
                c.is_ascii_hexdigit()
            }
        })
}
fn lifecycle(
    p: Tier1Agent,
    n: &str,
    v: &Value,
    r: &AgentStatusRecord,
    replay: bool,
) -> Option<HookEdge> {
    Some(match (p, n) {
        (Claude | Qwen | Codex, "SessionStart")
            if matches!(
                v["source"].as_str(),
                None | Some("startup" | "resume" | "fork" | "clear")
            ) =>
        {
            SessionStart
        }
        (Claude | Qwen | Codex, "UserPromptSubmit")
            if v["is_compact_continuation"] != true
                && !v["prompt"].as_str().is_some_and(|s| {
                    s.starts_with("This session is being continued from a previous conversation")
                }) =>
        {
            TurnStart
        }
        (Claude | Qwen | Codex, "SessionEnd") => {
            if matches!(v["reason"].as_str(), Some("logout" | "prompt_input_exit")) {
                Quit
            } else {
                SessionEnd
            }
        }
        (Claude | Qwen | Codex, "StopFailure") => StopFailure,
        (Claude | Qwen | Codex, "Interrupt") => Interrupt,
        (Claude | Qwen | Codex, "Cancel" | "Cancelled" | "Canceled") => Cancel,
        (Claude | Qwen | Codex, "Elicitation" | "PostToolUseFailure") => Update,
        (Claude, "PostCompact")
            if r.base_state == Done
                && v["trigger"] == "manual"
                && v["prompt_id"].as_str().is_some_and(uuid)
                && r.owner
                    .session_id
                    .as_ref()
                    .is_some_and(|s| v["session_id"] == s.0) =>
        {
            SessionStart
        }
        (OpenCode, "SessionStart") | (Agy, "SessionStart") | (Hermes, "on_session_start") => {
            SessionStart
        }
        (OpenCode, "MessagePart") if v["role"] == "user" => TurnStart,
        (
            OpenCode,
            "SessionIdle" | "SessionBusy" | "MessagePart" | "AskUserQuestion" | "PermissionRequest",
        ) => {
            if v["root_state"] == "done" || n == "SessionIdle" && v["root_state"].is_null() {
                match text(v, &["root_turn_error_name"]) {
                    Some("MessageAbortedError") => Interrupt,
                    Some(_) => StopFailure,
                    None => Stop,
                }
            } else {
                Update
            }
        }
        (Hermes, "pre_llm_call") | (Pi, "before_agent_start") | (Agy, "PreInvocation") => TurnStart,
        (
            Hermes,
            "post_llm_call" | "on_session_end" | "on_session_finalize" | "on_session_reset",
        ) => Stop,
        (Hermes, "pre_approval_request" | "post_approval_response") if v["surface"] != "smart" => {
            Update
        }
        (Hermes, "pre_tool_call" | "post_tool_call") if r.outcome.is_none() => Update,
        (Pi, _) if v["ui_prompt_active"] == true => Update,
        (Pi, "ui_prompt_end") if v["is_idle"] == true => Stop,
        (
            Pi,
            "agent_start"
            | "compaction_start"
            | "tool_call"
            | "tool_execution_start"
            | "tool_execution_end"
            | "message_end"
            | "ui_prompt_start"
            | "ui_prompt_end",
        ) => Update,
        (Agy, "TuiConversationChanged")
            if !replay
                && v["agent_state"] == "idle"
                && text(v, &["conversation_id", "conversationId"]).is_some_and(|s| {
                    uuid(s) && r.owner.session_id.as_ref().is_none_or(|old| old.0 != s)
                }) =>
        {
            SessionStart
        }
        (Agy, "PostInvocation" | "AskUserQuestion") => Update,
        (Agy, "Stop") if v["fullyIdle"] == false => Update,
        (Claude | Qwen | Codex | Agy, "Stop") | (Pi, "agent_end") => {
            if v["interrupted"] == true
                || v["is_interrupt"] == true
                || v["terminationReason"] == "USER_CANCELED"
            {
                Interrupt
            } else if v["terminationReason"] == "ERROR" || v["turn_failed"] == true {
                StopFailure
            } else {
                Stop
            }
        }
        (Claude | Qwen | Codex | Agy, "PreToolUse" | "PostToolUse" | "PermissionRequest") => Update,
        _ => return None,
    })
}
pub(super) fn project(
    r: &AgentStatusRecord,
    e: &Envelope,
    n: &str,
    m: &mut Memory,
) -> Option<(HookEdge, LeadStatus)> {
    let v = &e.payload;
    let p = e.provider;
    let old = &r.lead;
    let mut lead = old.clone();
    if p == Agy
        && (text(v, &["parentConversationId", "rootConversationId"]).is_some()
            || v["origin"] == "SYSTEM"
            || n == "PostToolUse" && r.outcome.is_some())
    {
        return None;
    }
    if matches!(p, Claude | Codex | Qwen)
        && let Some(id) = text(v, &["agent_id", "teammate_name"])
    {
        if id.starts_with("hook-agent-")
            || !matches!(
                n,
                "SubagentStart"
                    | "SubagentStop"
                    | "TeammateIdle"
                    | "PreToolUse"
                    | "PermissionRequest"
                    | "PostToolUse"
                    | "PostToolUseFailure"
            )
        {
            return None;
        }
        let roster = &mut lead.details.children;
        roster.retain(|c| c.id != id);
        if !matches!(n, "SubagentStop" | "TeammateIdle") && roster.len() < 128 {
            roster.push(child(
                id,
                if n == "PermissionRequest" {
                    Waiting
                } else {
                    Working
                },
            ))
        }
        return Some((Update, lead));
    }
    if p == Pi && matches!(n, "subagents_update" | "model_select") && v["ui_prompt_active"] != true
    {
        r.source?;
        if n == "model_select" {
            lead.details.model = Some(line(text(v, &["model"])?, 120))
        } else {
            lead.details.children = v["subagents"]
                .as_array()?
                .iter()
                .take(128)
                .filter_map(|s| {
                    Some(child(
                        text(s, &["id"])?,
                        match s["state"].as_str() {
                            Some("waiting" | "blocked") => Waiting,
                            Some("done") => Done,
                            _ => Working,
                        },
                    ))
                })
                .collect()
        }
        return Some((Update, lead));
    }
    if n == "ElicitationResult" && p == Claude {
        return Some((Update, m.displaced.take()?));
    }
    if p == Codex
        && n == "UserPromptSubmit"
        && v["prompt"]
            .as_str()
            .is_some_and(|s| s.contains("<send_user_message_question_reply>"))
    {
        m.questions.pop_front()?;
        return Some((
            Update,
            m.questions
                .front()
                .map(|(_, l)| l.clone())
                .unwrap_or_else(|| LeadStatus::new(Working)),
        ));
    }
    let mut edge = lifecycle(p, n, v, r, e.is_replay)?;
    let call = &v["toolCall"];
    let tool = text(v, &["tool_name", "permission", "toolName"])
        .or_else(|| text(call, &["name"]))
        .unwrap_or(match n {
            "pre_approval_request" => "approval",
            "AskUserQuestion" => n,
            _ => "",
        });
    let input = v
        .get("tool_input")
        .or_else(|| call.get("args"))
        .or_else(|| v.get("metadata"))
        .or_else(|| v.get("input"))
        .unwrap_or(v);
    let id = text(v, &["tool_use_id", "toolCallId"])
        .or_else(|| text(call, &["id"]))
        .map(|s| ToolUseId(line(s, 512)));
    let step = v["stepIdx"].as_u64().unwrap_or_default();
    let plugin = id
        .as_ref()
        .is_some_and(|i| i.0.starts_with("toolu_plugin_"));
    if plugin && old.state == Done && n == "PreToolUse" {
        return None;
    }
    if plugin
        && n == "PostToolUse"
        && id == old.details.tool_use_id
        && let Some(prev) = m.displaced.take()
    {
        return Some((Update, prev));
    }
    if matches!(edge, TurnStart | SessionStart) {
        lead = LeadStatus::new(Working);
        m.questions.clear();
        m.displaced = None;
        lead.details.prompt = text(v, &["prompt", "user_message", "text"]).map(|s| line(s, 200));
    }
    lead.state = Working;
    let d = &mut lead.details;
    d.tool_name = None;
    d.tool_input = None;
    d.interactive_prompt = None;
    d.ask_kind = None;
    d.tool_use_id = None;
    d.session_boundary = v["session_boundary"] == true || edge == SessionStart;
    if let Some(model) = text(v, &["model", "modelName"]) {
        d.model = Some(line(model, 120))
    }
    if let Some(reply) = if edge == StopFailure {
        text(
            v,
            &[
                "last_assistant_message",
                "error_details",
                "error",
                "root_turn_error_name",
            ],
        )
    } else if v["role"] == "assistant" {
        text(v, &["text"])
    } else {
        text(
            v,
            &[
                "last_assistant_message",
                "assistant_response",
                "response_text",
                "tool_response",
                "error",
            ],
        )
    } {
        d.last_assistant_message = Some(message(reply))
    }
    if matches!(
        edge,
        Stop | StopFailure | SessionStart | Interrupt | Cancel | SessionEnd | Quit
    ) {
        m.questions.clear();
        m.displaced = None;
        lead.state = Done;
        if edge == StopFailure {
            d.failure = Some(json!({"error":"error","message":d.last_assistant_message}))
        }
        if p == Codex && v["subagents"].is_null() {
            d.children.clear()
        }
        return Some((edge, lead));
    }
    let post = matches!(
        n,
        "PostToolUse" | "PostToolUseFailure" | "post_tool_call" | "tool_execution_end"
    );
    if p == Agy {
        if n == "Stop" {
            m.questions.clear()
        } else if post {
            m.questions.retain(|(_, q)| q.details.tool_use_id != id)
        } else if n == "PreToolUse" {
            m.questions.retain(|(s, _)| *s >= step)
        }
    }
    let async_ask = p == Codex && tool == "request_user_input_async" && post;
    let question = async_ask
        || !post
            && (matches!(
                tool,
                "AskUserQuestion"
                    | "ask_user"
                    | "ask_question"
                    | "request_user_input"
                    | "ask_user_question"
            ) || n == "Elicitation");
    let permission = !post
        && (n == "PermissionRequest" && v["auto_reviewer"] != true
            || n == "pre_approval_request"
            || tool == "ask_permission");
    let ui = n == "ui_prompt_start" || p == Pi && v["ui_prompt_active"] == true;
    if !ui && (!post || async_ask) {
        d.tool_name = (!tool.is_empty()).then(|| line(tool, 60));
        d.tool_input = preview(tool, input).or_else(|| {
            v["patterns"].as_array().map(|a| {
                line(
                    &a.iter()
                        .filter_map(Value::as_str)
                        .collect::<Vec<_>>()
                        .join(", "),
                    160,
                )
            })
        });
        d.tool_use_id = id.clone()
    }
    if ui || permission || question || p == OpenCode && v["root_state"] == "waiting" {
        if n == "Elicitation" || plugin && old.state == Done {
            m.displaced = Some(old.clone())
        }
        lead.state = if question && p == Pi && !ui {
            Blocked
        } else {
            Waiting
        };
        d.ask_kind = Some(if ui {
            AskKind::Input
        } else if question {
            AskKind::Question
        } else {
            AskKind::Permission
        });
        d.interactive_prompt = Some(interactive(
            input,
            d,
            v["permission_suggestions"]
                .as_array()
                .is_some_and(Vec::is_empty),
        ));
        if (async_ask || p == Agy && matches!(tool, "ask_question" | "ask_permission"))
            && m.questions.len() < 32
            && !m.questions.iter().any(|(_, q)| q.details.tool_use_id == id)
        {
            if tool == "ask_question" {
                m.questions.push_front((step, lead.clone()))
            } else {
                m.questions.push_back((step, lead.clone()))
            }
        }
    } else if post && id.is_some() && old.state != Done && p != Agy {
        edge = ToolEnd;
        d.tool_use_id = id;
    }
    if let Some((_, wait)) = m.questions.front() {
        return Some((Update, wait.clone()));
    }
    Some((edge, lead))
}
