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
        let mut prefs: Self = Value::Table(values.clone()).try_into()?;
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
group!(Accounts{automatic_switching:bool,provider_order:Vec<String>,paused_accounts:Vec<String>,skip_claude_reset_confirm:bool,skip_codex_reset_confirm:bool});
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
    pub keep_ignored_files: bool,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Retention {
    pub enabled: bool,
    pub after_days: u16,
}
group!(Attention{enabled:bool,notify:Vec<String>,bell:bool,window_title:bool,os_notification:bool,quiet_hours:String,digest_minutes:u8,escalate_after_minutes:u16,waiting_minutes:u16,snooze_minutes:u16,default_priority:String,call_outside_set:String,muted_hosts:Vec<String>,muted_workspaces:Vec<String>,rules:Vec<toml::Table>});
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
