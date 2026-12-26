#![deny(unsafe_code)]
//! FOLD-22 inventory. Rows with no TOML owner are discoverable, never writable.
use super::KeyType;
use crate::loader::Layer;
use std::sync::LazyLock;
use toml::Value;
mod active;
mod deferred;
mod labels;
mod rules;
mod shortcuts;
pub use rules::{CARD_ORDER, Rule};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    Mvp,
    VibevmWide,
    PhoneLater,
    GuiLater,
    LaterWithFeature,
    NotDoing,
    Absorbed,
    Native,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    Shared,
    Personal,
    Host,
    Local,
    External,
}
impl Access {
    pub fn layers(self) -> &'static [Layer] {
        use Layer::*;
        match self {
            Self::Shared => &[L1, L2, L3],
            Self::Personal => &[L1, L3],
            Self::Host => &[L1],
            Self::Local => &[L3],
            Self::External => &[],
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Linux,
    Mac,
    Windows,
    Other,
}
impl Platform {
    pub const fn current() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else if cfg!(target_os = "macos") {
            Self::Mac
        } else if cfg!(target_os = "linux") {
            Self::Linux
        } else {
            Self::Other
        }
    }
}
#[derive(Debug)]
pub struct Descriptor {
    pub domain: Option<Domain>,
    pub id: &'static str,
    pub key: String,
    pub class: Class,
    pub rule: Rule,
    pub access: Access,
    pub label_en: String,
    pub label_ru: String,
    pub description_en: String,
    pub description_ru: String,
}
/// Ownership at the settings boundary. Product effects beyond the reader are
/// tracked separately; registration alone does not establish a feature effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ownership {
    Layered {
        editor: &'static str,
        reader: &'static str,
    },
    Deferred(Class),
    External(&'static str),
}
impl Descriptor {
    pub fn ownership(&self) -> Ownership {
        if self.access != External && self.key.starts_with("vibe.") {
            return Ownership::Layered {
                editor: "persist::write_layer",
                reader: "resolver::ResolvedPrefs::get",
            };
        }
        if self.access != External {
            return Ownership::Layered {
                editor: "agents::save_setting",
                reader: "agents::AgentSettings::resolve_checked",
            };
        }
        match self.rule {
            Secret => Ownership::External("credential store"),
            Chord if matches!(self.class, Class::Mvp | Class::VibevmWide) => {
                Ownership::External("fixed keybinding")
            }
            Unavailable | Chord => Ownership::Deferred(self.class),
            _ if self.key == "worktree_path_template" => {
                Ownership::External("worktree_path_template")
            }
            _ => Ownership::Deferred(self.class),
        }
    }
    pub fn kind(&self) -> KeyType {
        self.rule.kind()
    }
    pub fn default_for(&self, platform: Platform) -> Option<Value> {
        self.rule.default_for(platform)
    }
    pub fn visible(&self, platform: Platform) -> bool {
        if !matches!(self.class, Class::Mvp | Class::VibevmWide | Class::Native) {
            return false;
        }
        if self.id.contains("-WINDOWS-") || self.id.starts_with("SET-WSL-") {
            return platform == Platform::Windows;
        }
        if self.id.contains("-MACOS-") {
            return platform == Platform::Mac;
        }
        match self.id {
            "SET-CLI-TERMINAL-MEMORY-LIMITS" => platform == Platform::Linux,
            "SET-GENERAL-TRUSTED-UNC-SHARES" => platform == Platform::Windows,
            "SET-SSH-CONNECTION-REUSE" => matches!(platform, Platform::Linux | Platform::Mac),
            "SET-GENERAL-CONFIRM-REMOVE-PHONE" => false,
            _ => true,
        }
    }
    pub fn relative(&self) -> &str {
        self.key.strip_prefix("agents.").unwrap_or(&self.key)
    }
}
/// Register vocabulary is richer than TOML. Retain descriptive, platform and
/// inherited values as JSON literals, including for non-editable rows.
#[derive(Debug, Clone, Copy)]
pub struct Domain {
    pub value_type: &'static str,
    pub values_json: &'static str,
    pub default_json: &'static str,
    pub scope: &'static str,
    pub person_only: bool,
    pub code_bearing: Option<&'static str>,
    pub rebindable: bool,
    pub editors: &'static [&'static str],
}
impl Domain {
    const fn with_code_bearing(mut self, classes: &'static str) -> Self {
        self.code_bearing = Some(classes);
        self
    }
    const fn new(
        value_type: &'static str,
        values_json: &'static str,
        default_json: &'static str,
        scope: &'static str,
        person_only: bool,
        rebindable: bool,
        editors: &'static [&'static str],
    ) -> Self {
        Self {
            value_type,
            values_json,
            default_json,
            scope,
            person_only,
            code_bearing: None,
            rebindable,
            editors,
        }
    }
}
type Row = (
    &'static str,
    Class,
    &'static str,
    Rule,
    Access,
    &'static str,
    Domain,
);
type NativeRow = (
    &'static str,
    Class,
    &'static str,
    Rule,
    Access,
    &'static str,
);
use Access::*;
use Class::Native;
use Rule::*;
// Native keys without a one-to-one inventory row retain their own namespace.
#[rustfmt::skip]
const EXTRA: &[NativeRow]=&[
 ("SET-BROWSER-POPUP-MODE",Native,"browser.popup_mode",Choice(&["allow","block"]),Personal,"Всплывающие окна"),
 ("SET-VIBEMUX-LAUNCH-SHOW",Native,"launch.show",Choice(&["terminal","all"]),Personal,"Фильтр запуска"),
 ("KEY-PANES-RESIZE-UP",Native,"keybindings.common.panes_resize_up",Chord,Personal,"Изменить размер панели вверх"),
 ("KEY-PANES-RESIZE-DOWN",Native,"keybindings.common.panes_resize_down",Chord,Personal,"Изменить размер панели вниз"),
 ("KEY-PANES-RESIZE-LEFT",Native,"keybindings.common.panes_resize_left",Chord,Personal,"Изменить размер панели влево"),
 ("KEY-PANES-RESIZE-RIGHT",Native,"keybindings.common.panes_resize_right",Chord,Personal,"Изменить размер панели вправо"),

 ("NATIVE-DELIVERY-THRESHOLD",Native,"delivery.large_text_threshold_bytes",Number(1,16777216,32768),Shared,""),
 ("NATIVE-DELIVERY-SETTLE",Native,"delivery.settle_ms",Object,Shared,""),
 ("NATIVE-RING-CAPACITY",Native,"karman.ring_capacity",Number(1,i64::MAX,50),Shared,""),
 ("NATIVE-OSC52-PROVIDERS",Native,"osc52_allow_providers",Strings,Local,""),
 ("NATIVE-PRESETS",Native,"presets",Records,Shared,""),
 ("NATIVE-LINK-PREVIEW",Native,"links.load_preview",Flag(true),Shared,""),
 ("NATIVE-LINK-OPEN",Native,"linkOpenMode",Choice(&["ask","external","internal","off"]),Shared,""),
 ("NATIVE-TERMINAL-BELL",Native,"bell",Flag(false),Shared,""),
 ("NATIVE-TERMINAL-WRAP",Native,"wrap",Flag(true),Shared,""),
 ("NATIVE-TERMINAL-FONT",Native,"terminalFontSize",Number(6,96,14),Shared,""),
 ("NATIVE-TERMINAL-PALETTE",Native,"paneTheme",Choice(&["system","light","dark"]),Shared,""),
 ("NATIVE-MENU-ORDER",Native,"newMenuOrder",Strings,Shared,""),
 ("NATIVE-MENU-HIDDEN",Native,"newMenuHidden",Strings,Shared,""),
 ("NATIVE-QUICK-COMMANDS",Native,"quickCommands",Strings,Shared,""),
 ("NATIVE-HIBERNATION",Native,"hibernation",Hibernate,Shared,""),
 ("NATIVE-ATTENTION-NOTIFY-FAILED",Native,"attention.notify.failed",Flag(true),Shared,""),
 ("NATIVE-ATTENTION-NOTIFY-CI",Native,"attention.notify.ci",Flag(false),Shared,""),
 ("NATIVE-ATTENTION-NOTIFY-PR",Native,"attention.notify.pr",Flag(false),Shared,""),
 ("NATIVE-ATTENTION-NOTIFY-SUGGESTION",Native,"attention.notify.suggestion",Flag(false),Shared,""),
 ("NATIVE-ATTENTION-NOTIFY-AUTOMATION",Native,"attention.notify.automation",Flag(false),Shared,""),
 ("NATIVE-ATTENTION-BELL",Native,"attention.bell",Flag(false),Shared,""),
 ("NATIVE-ATTENTION-TITLE",Native,"attention.window_title",Flag(false),Shared,""),
 ("NATIVE-ATTENTION-OS",Native,"attention.os_notification",Flag(true),Shared,""),
 ("NATIVE-ATTENTION-HOURS",Native,"attention.quiet_hours",Hours,Shared,""),
 ("NATIVE-ATTENTION-DIGEST",Native,"attention.digest_minutes",Number(0,60,0),Shared,""),
 ("NATIVE-ATTENTION-ESCALATE",Native,"attention.escalate_after_minutes",Number(0,1440,0),Shared,""),
 ("NATIVE-ATTENTION-PRIORITY",Native,"attention.default_priority",Choice(&["normal","low","high"]),Shared,""),
 ("NATIVE-ATTENTION-SNOOZE",Native,"attention.snooze_minutes",Number(1,1440,15),Shared,""),
 ("NATIVE-ATTENTION-WAITING",Native,"attention.waiting_minutes",Number(0,1440,0),Shared,""),
 ("NATIVE-ATTENTION-RULES",Native,"attention.rules",Records,Shared,""),
 ("NATIVE-WORKSPACES-WAKE",Native,"workspaces.wake_on_open",Flag(true),Shared,""),
 ("NATIVE-WORKER-CAP",Native,"orchestration.worker_cap",Number(1,1024,16),Host,""),
 ("NATIVE-DRAFTS-MODEL",Native,"drafts.model",Text,Personal,""),
 ("NATIVE-DRAFTS-PROMPT",Native,"drafts.prompt",Text,Personal,""),
 ("NATIVE-AUTOMATIONS-LISTEN",Native,"automations.webhook_listen",Text,Host,""),
 ("NATIVE-AUTOMATIONS-LIMIT",Native,"automations.concurrency_limit",Number(1,1024,4),Host,""),
 ("NATIVE-BROWSER-DESKTOP",Native,"browser.computer_use",Flag(false),Host,""),
 ("NATIVE-BROWSER-HIDDEN",Native,"browser.hidden_apps",Strings,Host,""),
 ("NATIVE-FORGE-SIGN-IN",Native,"hosts.forge_repos.sign_in",ForgeAccounts,Host,""),
];
fn row(
    id: &'static str,
    class: Class,
    path: &str,
    rule: Rule,
    access: Access,
    localized: &str,
) -> Descriptor {
    let key = if matches!(path, "worktree_path_template" | "vibe.ui.language") {
        path.to_owned()
    } else {
        format!("agents.{path}")
    };
    let (label_en, mut label_ru) = labels::label(id);
    if !localized.is_empty() {
        label_ru = localized.into()
    }
    let (en, ru) = match access {
        Shared => ("all layers", "все уровни"),
        Personal => ("personal layers only", "только личные настройки"),
        Host => ("local host only", "только этот компьютер"),
        Local => ("local project only", "только локально в проекте"),
        External => (
            "not editable in settings TOML",
            "не редактируется в TOML настроек",
        ),
    };
    Descriptor {
        domain: None,
        id,
        key,
        class,
        rule,
        access,
        description_en: format!("{label_en} ({en})"),
        description_ru: format!("{label_ru} ({ru})"),
        label_en,
        label_ru,
    }
}
pub static REGISTER: LazyLock<Vec<Descriptor>> = LazyLock::new(|| {
    let mut rows: Vec<_> = active::ROWS
        .iter()
        .map(|&(id, c, k, r, a, ru, domain)| Descriptor {
            domain: Some(domain),
            ..row(id, c, k, r, a, ru)
        })
        .chain(
            EXTRA
                .iter()
                .map(|&(id, c, k, r, a, ru)| row(id, c, k, r, a, ru)),
        )
        .collect();
    for (id, c, ru, domain) in shortcuts::ROWS.iter().copied().chain(
        deferred::ROWS
            .iter()
            .map(|&(id, c, domain)| (id, c, "", domain)),
    ) {
        let shortcut = id.starts_with("KEY-");
        let section = if shortcut {
            "keybindings.common"
        } else {
            "reserved"
        };
        let name = id[4..].replace('-', "_").to_ascii_lowercase();
        let a = if shortcut && domain.rebindable && matches!(c, Class::Mvp | Class::VibevmWide) {
            Personal
        } else {
            External
        };
        rows.push(Descriptor {
            domain: Some(domain),
            ..row(
                id,
                c,
                &format!("{section}.{name}"),
                if shortcut { Chord } else { Unavailable },
                a,
                ru,
            )
        });
    }
    rows
});
pub fn inventory() -> impl Iterator<Item = &'static Descriptor> {
    REGISTER.iter().filter(|d| d.class != Native)
}
pub fn descriptor(key: &str) -> Option<&'static Descriptor> {
    if let Some(name) = key.strip_prefix("vibe.git.") {
        let legacy = format!("agents.git.{}", name.replace('-', "_"));
        return REGISTER.iter().find(|r| r.key == legacy);
    }
    REGISTER.iter().find(|r| r.key == key)
}

#[cfg(test)]
mod contract;
