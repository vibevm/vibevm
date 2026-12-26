#![deny(unsafe_code)]
//! Typed host view over the same defaults and wire names as the register.
use super::{Platform, layers};
use serde::Deserialize;
use toml::Value;
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Preferences {
    #[serde(skip)]
    pub language: String,
    pub theme: String,
    pub pane_theme: String,
    pub bold_bright: bool,
    pub inactive_dim: u8,
    pub cursor_style: String,
    pub cursor_blink: bool,
    pub new_menu_order: Vec<String>,
    pub new_menu_hidden: Vec<String>,
    pub quick_commands: Vec<String>,
    pub scrollback: u32,
    pub scroll_speed: u8,
    pub bell: bool,
    pub wrap: bool,
    pub shell: String,
    #[serde(rename = "shell_args")]
    #[serde(default)]
    pub shell_args: Vec<String>,
    pub word_separators: String,
    pub copy_on_select: bool,
    pub trim_gutter: bool,
    pub right_click_paste: bool,
    pub middle_click_paste: bool,
    pub focus_follows_mouse: bool,
    pub close_guard: bool,
    pub terminal_limit: u16,
    #[serde(rename = "keep_awake", alias = "keepAwake")]
    pub keep_awake: String,
    #[serde(rename = "keep_display_on", alias = "keepDisplayOn")]
    pub keep_display_on: bool,
    pub hibernation: Value,
    #[serde(rename = "agent_teams_mode")]
    pub agent_teams_mode: String,
    #[serde(rename = "workspace_trust")]
    pub workspace_trust: String,
    #[serde(rename = "hook_consent")]
    pub hook_consent: std::collections::BTreeMap<String, String>,
    pub terminal: Terminal,
    pub links: LinksSettings,
    pub attention: Attention,
    pub workspaces: Workspaces,
    pub cleanup: Cleanup,
    pub orchestration: Orchestration,
    pub accounts: Accounts,
    pub drafts: Drafts,
    pub automations: Automations,
    pub browser: Browser,
    pub hosts: Hosts,
}
impl Default for Preferences {
    fn default() -> Self {
        Self::from_values(&layers::defaults(Platform::current())).expect("registered defaults")
    }
}
impl Preferences {
    pub(super) fn from_values(values: &toml::Table) -> Result<Self, toml::de::Error> {
        // Preserve the legacy integer/UI projection without rounding the wire values.
        let mut view = values.clone();
        for (key, scale) in [("inactiveDim", 100.), ("scrollSpeed", 1.)] {
            if let Some(n) = view[key].as_float() {
                view[key] = ((n * scale).round() as i64).into();
            }
        }
        if let Some(n) = view["orchestration"]["worker_nesting_limit"].as_integer() {
            view["orchestration"]["worker_nesting_limit"] = n.min(u8::MAX as i64).into();
        }
        // Keep the event-list API for consumers, never for persistence.
        view["attention"]["notify"] = Value::Array(
            values["attention"]["notify"]
                .as_table()
                .expect("registered notification flags")
                .iter()
                .filter(|(_, enabled)| enabled.as_bool() == Some(true))
                .map(|(name, _)| Value::from(name.clone()))
                .collect(),
        );
        let muted = view["attention"]["muted_workspaces"].as_bool();
        view["attention"]
            .as_table_mut()
            .unwrap()
            .insert("muted_workspace".into(), muted.unwrap_or(false).into());
        if muted.is_some() {
            view["attention"]["muted_workspaces"] = Value::Array(vec![]);
        }
        view["hosts"]
            .as_table_mut()
            .unwrap()
            .entry("default_host")
            .or_insert_with(|| Value::from(""));
        let mut prefs: Self = Value::Table(view).try_into()?;
        prefs.language = values["vibe"]["ui"]["language"]
            .as_str()
            .unwrap_or("system")
            .to_owned();
        Ok(prefs)
    }
}
macro_rules! group {
 ($name:ident {$($field:ident:$ty:ty),*})=>{
 #[derive(Debug,Deserialize)]
 pub struct $name {$(pub $field:$ty),*}
 };
}
group!(Terminal {
    windows_shell: String,
    windows_powershell_version: String
});
group!(LinksSettings{unc_hosts:Vec<String>});
group!(Workspaces{card_properties:Vec<String>,sleep:bool,sleep_minutes:u16,wake_on_open:bool});
group!(Orchestration {
    coordinator_approvals: bool,
    worker_nesting_limit: u8,
    worker_auto_release: bool,
    worker_cap: u16
});
group!(Accounts{automatic_switching:bool,provider_order:std::collections::BTreeMap<String,Vec<String>>,paused_accounts:std::collections::BTreeMap<String,Vec<String>>,skip_claude_reset_confirm:bool,skip_codex_reset_confirm:bool});
group!(Drafts {
    model: String,
    prompt: String
});
group!(Automations {
    enabled: bool,
    webhook_listen: String,
    concurrency_limit: u16
});
group!(Browser{agent_browser_use:bool,computer_use:bool,hidden_apps:Vec<String>});
group!(Hosts {
    default_host: String,
    ssh_connection_reuse: bool,
    ssh_reconnect_on_launch: bool,
    forge_repos: ForgeRepos
});
group!(ForgeRepos { sign_in: Vec<toml::Table> });
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cleanup {
    pub bot_workspaces: bool,
    pub merged: bool,
    pub unchanged: Retention,
    pub inactive: Retention,
    pub automation_runs: bool,
    pub orchestration_workers: bool,
    #[serde(deserialize_with = "ignored_policy")]
    pub keep_ignored_files: bool,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Retention {
    pub enabled: bool,
    pub after_days: u16,
}
group!(Attention{enabled:bool,notify:Vec<String>,bell:bool,window_title:bool,os_notification:bool,quiet_hours:String,digest_minutes:u8,escalate_after_minutes:u16,waiting_minutes:u16,snooze_minutes:u16,default_priority:String,call_outside_set:String,muted_hosts:Vec<String>,muted_workspace:bool,muted_workspaces:Vec<String>,rules:Vec<toml::Table>});
impl Attention {
    pub fn notifies(&self, event: &str) -> bool {
        let name = match event {
            "ask" => "asking",
            "done" => "review",
            "error" => "failed",
            other => other,
        };
        self.enabled && self.notify.iter().any(|e| e == name)
    }
    pub fn badge(&self) -> bool {
        true
    }
}

fn ignored_policy<'de, D: serde::Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    match Value::deserialize(d)? {
        Value::Boolean(b) => Ok(b),
        Value::String(s) if s == "uncommitted" => Ok(false),
        Value::String(s) if s == "any-local-files" => Ok(true),
        _ => Err(serde::de::Error::custom("invalid ignored file policy")),
    }
}

#[test]
fn workspace_mute_preserves_flag_and_legacy_ids() {
    let mut values = layers::defaults(Platform::current());
    for flag in [true, false] {
        values["attention"]["muted_workspaces"] = flag.into();
        assert_eq!(
            Preferences::from_values(&values)
                .unwrap()
                .attention
                .muted_workspace,
            flag
        );
    }
    values["attention"]["muted_workspaces"] = Value::Array(vec!["dev".into()]);
    let a = Preferences::from_values(&values).unwrap().attention;
    assert!(!a.muted_workspace);
    assert_eq!(a.muted_workspaces, ["dev"]);
}

#[test]
fn account_lists_keep_provider_boundaries() {
    let mut values = layers::defaults(Platform::current());
    for key in ["provider_order", "paused_accounts"] {
        values["accounts"][key] =
            Value::Table(toml::from_str("a=[\"second\",\"first\"]\nb=[\"first\"]").unwrap());
    }
    let accounts = Preferences::from_values(&values).unwrap().accounts;
    assert_eq!(accounts.provider_order["a"], ["second", "first"]);
    assert_eq!(accounts.paused_accounts["b"], ["first"]);
}
