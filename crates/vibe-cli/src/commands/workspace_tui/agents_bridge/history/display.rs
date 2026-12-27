#![deny(unsafe_code)]
use std::path::Path;
use vibe_agents::chat::preferences::Chat;

#[derive(Default)]
pub(super) struct Display {
    chat: Chat,
    hidden: Vec<&'static str>,
}
impl Display {
    pub fn load(root: &Path) -> Self {
        let values = crate::commands::prefs::load(root)
            .ok()
            .and_then(|p| vibe_settings::agents::AgentSettings::resolve(&p.raw).ok())
            .map(|s| s.values)
            .unwrap_or_default();
        let mut hidden = Vec::new();
        for (key, markers) in [
            (
                "opened_pull_requests",
                &["PR:", "PR #", "[PR]", "Opened PR:"][..],
            ),
            ("inline_visuals", &["Visual:", "[visual]", "!["]),
            ("ci_result_lines", &["CI:", "[CI]", "CI #"]),
            ("mark_new_messages", &["── ● ──", "[new]", "[unread]"]),
            ("turn_diff_summary", &["Diff:", "[diff]"]),
        ] {
            if values
                .get("chat")
                .and_then(|v| v.get(key))
                .and_then(toml::Value::as_bool)
                == Some(false)
            {
                hidden.extend_from_slice(markers);
            }
        }
        Self {
            chat: Chat::resolved(values),
            hidden,
        }
    }
    pub fn columns(&self, width: usize) -> usize {
        self.chat.columns(width)
    }
    pub fn diff<'a>(&self, diff: &'a str) -> &'a str {
        if self.hidden.contains(&"Diff:") {
            ""
        } else {
            diff
        }
    }
    // Journal output prefixes are presentation, not part of the metadata tag.
    pub fn filter(&self, text: &str) -> String {
        text.lines()
            .filter_map(|line| {
                let content = line.strip_prefix("→ ").unwrap_or(line).trim_start();
                let marker = self.hidden.iter().find(|m| content.starts_with(**m));
                match marker {
                    Some(&tag @ ("[new]" | "[unread]" | "── ● ──")) => {
                        let rest = content[tag.len()..].trim_start();
                        (!rest.is_empty()).then_some(rest)
                    }
                    Some(_) => None,
                    None => Some(line),
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}
