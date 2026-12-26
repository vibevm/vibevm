#![deny(unsafe_code)]
use super::*;

// Sorted ID projection of FOLD24-S1 SETTINGS-STATE.jsonl. Keep independent of ROWS.
#[test]
fn complete_register() {
    let mut ids: Vec<_> = inventory().map(|d| d.id).collect();
    ids.sort_unstable();
    assert_eq!(ids.len(), 834);
    assert_eq!(
        ids,
        include_str!("register_ids.txt").lines().collect::<Vec<_>>()
    );
}

// Group 1 unit contracts. Choice defaults are first; optional rules default to absence.
#[rustfmt::skip]
const CONTRACTS:&[(&str,&str,Access,Rule)]=&[
    ("SET-TERMINAL-MAX-RUNNING-TERMINALS", "agents.terminalLimit", Shared, Number(1,4096,256)),
    ("SET-AGENTS-KEEP-COMPUTER-AWAKE", "agents.keep_awake", Shared, Choice(&["off", "auto", "on"])),
    ("SET-AGENTS-KEEP-SCREEN-ON", "agents.keep_display_on", Shared, Flag(false)),
    ("SET-AGENTS-CLAUDE-AGENT-TEAMS-MODE", "agents.agent_teams_mode", Personal, Choice(&["off", "in-process", "native-panes"])),
    ("SET-AGENTS-HOOK-CONSENT", "agents.hook_consent", Host, Consent),
    ("SET-AGENTS-HOOK-PROMPT-POLICY", "agents.hook_prompt_policy", Host, OptionalChoice(&["never","all"])),
    ("SET-REPO-HOOK-AGENT-STARTUP-POLICY", "agents.repo.hook_agent_startup_policy", Personal, Choice(&["start-immediately", "wait-for-setup"])),
    ("SET-REPO-HOOK-COMMAND-SOURCE-POLICY", "agents.repo.hook_command_source_policy", Personal, Choice(&["shared-only", "local-only", "run-both"])),
    ("SET-REPO-HOOK-SETUP-RUN-POLICY", "agents.repo.hook_setup_run_policy", Personal, Choice(&["run-by-default", "ask", "skip-by-default"])),
    ("SET-WORKSPACES-INLINE-AGENT-DETAIL", "agents.workspaces.inline_agent_detail", Shared, Choice(&["compact", "full"])),
    ("SET-WORKSPACES-CARD-PROPERTIES", "agents.workspaces.card_properties", Shared, Card),
    ("SET-GIT-WORKTREE-CREATE-TIMEOUT", "agents.git.worktree_create_timeout", Personal, Number(180000,1800000,180000)),
    ("SET-WORKSPACES-PROJECT-ORDER-BY", "agents.workspaces.project_order_by", Shared, Choice(&["manual", "recent"])),
    ("SET-WORKSPACES-MULTI-CHECKOUT-GROUPING", "agents.workspaces.multi_checkout_grouping", Shared, OptionalChoice(&["repository","separate"])),
    ("SET-APPEARANCE-SHOW-GIT-IGNORED-FILES", "agents.appearance.show_git_ignored_files", Shared, Flag(true)),
    ("SET-AGENTS-CLI-UPDATE-MODE", "agents.cli_update_mode", Host, Choice(&["remind", "off", "auto"])),
    ("SET-NOTIFICATIONS-PERF-DISK-ALMOST-FULL", "agents.perf_notices.disk_almost_full", Personal, Flag(true)),
    ("SET-NOTIFICATIONS-PERF-HIDDEN-BROWSER-TABS", "agents.perf_notices.hidden_browser_tabs", Personal, Flag(true)),
    ("SET-NOTIFICATIONS-PERF-LARGE-CHAT-HISTORY", "agents.perf_notices.large_chat_history", Personal, Flag(true)),
    ("SET-AGENTS-LIST-COMPACT-MODE", "agents.list_compact_mode", Shared, Flag(true)),
    ("SET-AGENTS-LIST-GROUP-BY", "agents.list_group_by", Shared, Choice(&["status", "none", "project", "workspace", "agent"])),
    ("SET-SESSION-HISTORY-RETENTION-DAYS", "agents.session_history.retention_days", Personal, OptionalNumber(1,3650)),
    ("SET-ACCOUNTS-ANTIGRAVITY-SWITCH-RUNNING-SESSIONS", "agents.accounts.antigravity_switch_running_sessions", Host, Choice(&["ask", "restart", "keep"])),
    ("SET-ACCOUNTS-CLAUDE-SWITCH-RUNNING-SESSIONS", "agents.accounts.claude_switch_running_sessions", Host, Choice(&["ask", "restart", "keep"])),
    ("SET-AGENTS-PERMISSION-DEFAULT", "agents.permission_default", Personal, Choice(&["own", "ask", "accept-edits", "auto", "full-access"])),
    ("SET-CHAT-DEFAULT-SURFACE", "agents.chat.default_surface", Shared, Choice(&["terminal", "chat"])),
    ("SET-CHAT-AUTO-CONTINUE-USAGE-LIMIT", "agents.chat.auto_continue_usage_limit", Shared, Flag(true)),
    ("SET-CHAT-IDLE-COMPACTION", "agents.chat.idle_compaction", Shared, Flag(true)),
    ("SET-CHAT-RESUME-ON-RESTART", "agents.chat.resume_on_restart", Personal, Flag(true)),
    ("SET-CHAT-IDLE-STOP-MINUTES", "agents.chat.idle_stop_minutes", Shared, Number(0,86400,30)),
    ("SET-CHAT-SEND-SHORTCUT", "agents.chat.send_shortcut", Personal, Choice(&["enter", "mod-enter", "shift-enter"])),
    ("SET-GIT-BRANCH-PREFIX-STRATEGY", "agents.git.branch_prefix_strategy", Personal, Choice(&["git-username", "custom-prefix", "none"])),
    ("SET-GIT-PR-AUTO-REFRESH", "agents.git.pr_auto_refresh", Personal, Choice(&["normal", "minimal", "off"])),
    ("SET-GIT-SOURCE-CONTROL-VIEW-MODE", "agents.git.source_control_view_mode", Personal, Choice(&["list", "tree"])),
    ("SET-GIT-GITHUB-CLI-TIMEOUT", "agents.git.github_cli_timeout", Personal, Number(1,86400,30000)),
    ("SET-BROWSER-LINK-PLACEMENT", "agents.browser.link_placement", Personal, Choice(&["split", "tab"])),
    ("SET-BROWSER-TERMINAL-URL-MIDDLE-CLICK", "agents.browser.terminal_url_middle_click", Personal, Choice(&["open", "actions", "none"])),
    ("SET-APPEARANCE-LANGUAGE", "vibe.ui.language", Host, Choice(&["system", "ru", "en"])),
    ("NATIVE-FORGE-SIGN-IN", "agents.hosts.forge_repos.sign_in", Host, ForgeAccounts),
];
#[test]
fn settings_contracts() {
    assert!(descriptor("agents.language").is_none());
    for &(id, key, access, rule) in CONTRACTS {
        let d = descriptor(key).unwrap_or_else(|| panic!("missing {id}: {key}"));
        assert_eq!((d.id, d.access, d.rule), (id, access, rule), "{key}");
        let (kind,default)=match rule {
 Flag(b)=>(KeyType::Bool,Some(Value::from(b))),
 Number(_,_,n)=>(KeyType::Int,Some(n.into())),
 Choice(c)=>(KeyType::Enum,Some(c[0].into())),
 OptionalChoice(_)=>(KeyType::Enum,None),OptionalNumber(..)=>(KeyType::Int,None),
 Consent=>(KeyType::Table,Some(Value::Table(Default::default()))),
 ForgeAccounts=>(KeyType::Array,Some(Value::Array(vec![]))),
 Card=>(KeyType::Array,Some(Value::Array("status unread issue linear-issue jira-issue pr automation cli comment ports inline-agents host".split_whitespace().map(Value::from).collect()))),
 _=>panic!("missing contract {key}"),};
        assert_eq!(
            (d.kind(), d.default_for(Platform::current())),
            (kind, default),
            "{key}"
        );
    }
}

#[test]
fn boundaries_and_fallbacks() {
    use crate::{agents::AgentSettings, loader::LayeredRaw, portable};
    for n in [0, 1, 4096, 4097] {
        let v = Value::Integer(n);
        let expected = (1..=4096).contains(&n);
        assert_eq!(portable::valid("terminalLimit", &v), expected);
        assert_eq!(
            descriptor("agents.terminalLimit").unwrap().rule.valid(&v),
            expected
        );
    }
    for (ms, expected) in [(-1, 180000), (200000, 200000), (1800001, 1800000)] {
        let mut raw = LayeredRaw::new();
        raw.l1 = toml::from_str(&format!(
            r#"
 vibe.ui.language="ru"
 [agents]
 keepAwake="while-working"
 list_group_by="unknown"
 hook_consent={{example="granted"}}
 git.worktree_create_timeout={ms}
 workspaces.inline_agent_detail="unknown"
 workspaces.project_order_by="unknown"
 workspaces.card_properties=["branch","unread","status","ci"]
 "#
        ))
        .unwrap();
        let settings = AgentSettings::resolve_checked(&raw).unwrap();
        assert_eq!(settings.preferences.language, "ru");
        assert_eq!(settings.preferences.keep_awake, "auto");
        assert_eq!(settings.values["list_group_by"].as_str(), Some("status"));
        assert_eq!(
            settings.values["git"]["worktree_create_timeout"].as_integer(),
            Some(expected)
        );
        assert_eq!(
            settings.values["workspaces"]["inline_agent_detail"].as_str(),
            Some("compact")
        );
        assert_eq!(
            settings.values["workspaces"]["project_order_by"].as_str(),
            Some("manual")
        );
        assert_eq!(
            settings.preferences.workspaces.card_properties,
            ["status", "unread", "ci", "branch"]
        );
    }
    for bad in [
        "hook_consent={test='ask'}",
        "hook_prompt_policy='ask'",
        "workspaces.card_properties=['unread']",
        "workspaces.card_properties=['status']",
        "hosts.forge_repos.sign_in=true",
        "session_history.retention_days=0",
        "session_history.retention_days=3651",
    ] {
        let mut raw = LayeredRaw::new();
        raw.l1 = toml::from_str(&format!("agents.{bad}")).unwrap();
        assert!(AgentSettings::resolve_checked(&raw).is_err(), "{bad}");
    }
}
