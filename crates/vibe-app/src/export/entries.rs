//! The text of platform menu metadata the projection writes
//! (`PROP-059#launcher-runtime`): a freedesktop `.desktop` file on Linux and
//! the `Info.plist` of a macOS `.app` bundle. Executable launchers themselves
//! are emitted by `runner_emit.rs` as direct `exe-runner` binaries (or lossless
//! managed scripts when `LauncherMode::Script` is selected).

specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime");

use specmark::spec;
use std::collections::BTreeMap;

/// `group/name#id` of a launcher key: the unversioned spelling.
pub(crate) fn unversioned(key: &str) -> String {
    match crate::catalog::split_launcher_key(key) {
        Some((package, id)) => {
            let package = package.rsplit_once('@').map_or(package, |(name, _)| name);
            format!("{package}#{id}")
        }
        None => key.to_owned(),
    }
}

/// A file-name-safe slug of the unversioned key, stable across updates.
pub(crate) fn slug(key: &str) -> String {
    unversioned(key)
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-') {
                ch
            } else {
                '-'
            }
        })
        .collect()
}

/// A display name as a file name on every platform.
pub(crate) fn file_name(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|ch| {
            if ch.is_control() || matches!(ch, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
            {
                '-'
            } else {
                ch
            }
        })
        .collect();
    let trimmed = cleaned.trim().trim_end_matches('.').to_owned();
    if trimmed.is_empty() {
        "launcher".into()
    } else {
        trimmed
    }
}

/// What one menu entry describes, gathered from a catalog row.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct EntryText {
    pub(crate) key: String,
    pub(crate) home: String,
    pub(crate) name: String,
    pub(crate) names: BTreeMap<String, String>,
    pub(crate) generic_name: Option<String>,
    pub(crate) comment: Option<String>,
    pub(crate) comments: BTreeMap<String, String>,
    /// The whole command line, program first.
    pub(crate) command: Vec<String>,
    /// A theme icon name or an absolute file.
    pub(crate) icon: Option<String>,
    pub(crate) terminal: bool,
    pub(crate) categories: Vec<String>,
    pub(crate) keywords: Vec<String>,
    pub(crate) mime_types: Vec<String>,
    pub(crate) window_class: Option<String>,
}

impl EntryText {
    /// Gather menu metadata from one catalog row.
    pub(crate) fn from_launcher(
        home: &std::path::Path,
        launcher: &vibe_wire::generated::application_launchers_all::Launcher,
        command: Vec<String>,
        icon: Option<String>,
    ) -> Self {
        Self {
            key: launcher.key.clone(),
            home: home.display().to_string(),
            name: launcher.display_name.clone(),
            names: launcher.names.clone(),
            generic_name: launcher.generic_name.clone(),
            comment: launcher.description.clone(),
            comments: launcher.descriptions.clone(),
            command,
            icon,
            terminal: !matches!(
                launcher.kind,
                vibe_wire::generated::application_launchers_all::LauncherKind::Gui
            ),
            categories: launcher.categories.clone(),
            keywords: launcher.keywords.clone(),
            mime_types: launcher.mime_types.clone(),
            window_class: launcher.window_class.clone(),
        }
    }
}

/// A desktop-entry string value: the escapes of the specification's
/// `string` type.
fn escaped(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('\n', "\\n")
        .replace('\t', "\\t")
        .replace('\r', "\\r")
}

/// A `;`-list value; a `;` inside an item is escaped.
fn list(items: &[String]) -> String {
    items
        .iter()
        .map(|item| format!("{};", escaped(item).replace(';', r"\;")))
        .collect()
}

/// One `Exec` argument: quoted when it holds a reserved character, with
/// `"`, `` ` ``, `$` and `\` escaped inside the quotes, and `%` doubled so
/// no field code is read into it.
fn exec_argument(argument: &str) -> String {
    let reserved = |ch: char| {
        ch.is_whitespace()
            || matches!(
                ch,
                '"' | '\''
                    | '\\'
                    | '>'
                    | '<'
                    | '~'
                    | '|'
                    | '&'
                    | ';'
                    | '$'
                    | '*'
                    | '?'
                    | '#'
                    | '('
                    | ')'
                    | '`'
            )
    };
    let argument = argument.replace('%', "%%");
    if argument.is_empty() || argument.contains(reserved) {
        let mut quoted = String::from('"');
        for ch in argument.chars() {
            if matches!(ch, '"' | '`' | '$' | '\\') {
                quoted.push('\\');
            }
            quoted.push(ch);
        }
        quoted.push('"');
        quoted
    } else {
        argument
    }
}

/// The `.desktop` file of one launcher. `X-Vibe-Key` is the marker that
/// makes the file vibe's, so a removal never deletes a file someone else
/// wrote under the same name.
#[spec(implements = "spec://org.vibevm.core/vibevm/common/PROP-059#launcher-runtime")]
pub(crate) fn desktop_entry(entry: &EntryText) -> String {
    let mut text = String::from("[Desktop Entry]\nType=Application\nVersion=1.5\n");
    let mut line = |key: &str, value: &str| text.push_str(&format!("{key}={value}\n"));
    line("Name", &escaped(&entry.name));
    for (language, name) in &entry.names {
        line(&format!("Name[{}]", locale(language)), &escaped(name));
    }
    if let Some(generic) = &entry.generic_name {
        line("GenericName", &escaped(generic));
    }
    if let Some(comment) = &entry.comment {
        line("Comment", &escaped(comment));
    }
    for (language, comment) in &entry.comments {
        line(&format!("Comment[{}]", locale(language)), &escaped(comment));
    }
    let exec: Vec<String> = entry.command.iter().map(|arg| exec_argument(arg)).collect();
    // The string escapes apply on top of the quoting (desktop entry
    // specification, "The Exec key").
    line("Exec", &escaped(&exec.join(" ")));
    if let Some(icon) = &entry.icon {
        line("Icon", &escaped(icon));
    }
    line("Terminal", if entry.terminal { "true" } else { "false" });
    for (key, items) in [
        ("Categories", &entry.categories),
        ("Keywords", &entry.keywords),
        ("MimeType", &entry.mime_types),
    ] {
        if !items.is_empty() {
            line(key, &list(items));
        }
    }
    if let Some(class) = &entry.window_class {
        line("StartupWMClass", &escaped(class));
    }
    line("X-Vibe-Key", &escaped(&entry.key));
    line("X-Vibe-Home", &escaped(&entry.home));
    text
}

/// A language tag as a desktop entry spells its locale (`de-DE` → `de_DE`).
fn locale(tag: &str) -> String {
    tag.replace('-', "_")
}

/// XML text with the five predefined entities.
fn xml(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// The `Info.plist` of a macOS bundle. `VibeKey` is its marker, the
/// counterpart of `X-Vibe-Key`.
pub(crate) fn info_plist(
    entry: &EntryText,
    identifier: &str,
    executable: &str,
    icon: Option<&str>,
) -> String {
    let mut keys = vec![
        ("CFBundleDisplayName", entry.name.clone()),
        ("CFBundleExecutable", executable.to_owned()),
        ("CFBundleIdentifier", identifier.to_owned()),
        ("CFBundleName", entry.name.clone()),
        ("CFBundlePackageType", "APPL".to_owned()),
        ("CFBundleShortVersionString", "1.0".to_owned()),
        ("VibeHome", entry.home.clone()),
        ("VibeKey", entry.key.clone()),
    ];
    if let Some(icon) = icon {
        keys.push(("CFBundleIconFile", icon.to_owned()));
    }
    keys.sort();
    let body: String = keys
        .iter()
        .map(|(key, value)| format!("  <key>{key}</key>\n  <string>{}</string>\n", xml(value)))
        .collect();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n<dict>\n{body}</dict>\n</plist>\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desktop::{DesktopFile, exec_words};

    fn entry() -> EntryText {
        EntryText {
            key: "org.example/editor@1.0.0#edit".into(),
            home: "/home/u/.vibe".into(),
            name: "My \"Editor\"".into(),
            names: BTreeMap::from([("de-DE".into(), "Bearbeiter".into())]),
            comment: Some("Edits;things".into()),
            command: vec![
                "/home/u/my vibe/applications/launchers/org.example-editor-edit".into(),
                "100%".into(),
            ],
            icon: Some("vibe-org.example-editor-edit".into()),
            terminal: true,
            categories: vec!["Development".into(), "Utility".into()],
            ..EntryText::default()
        }
    }

    #[test]
    fn the_desktop_entry_reads_back_through_the_reader_with_the_same_command() {
        let text = desktop_entry(&entry());
        let file = DesktopFile::parse(&text).unwrap();
        let main = DesktopFile::MAIN;
        assert_eq!(file.string(main, "Name").as_deref(), Some("My \"Editor\""));
        assert_eq!(file.localised(main, "Name")["de-DE"], "Bearbeiter");
        assert_eq!(file.boolean(main, "Terminal"), Some(true));
        assert_eq!(file.list(main, "Categories"), ["Development", "Utility"]);
        assert_eq!(
            file.string(main, "X-Vibe-Key").as_deref(),
            Some("org.example/editor@1.0.0#edit")
        );
        let exec = file.string(main, "Exec").unwrap();
        assert_eq!(exec_words(&exec).unwrap(), entry().command);
    }

    #[test]
    fn the_info_plist_escapes_xml_and_keeps_vibe_markers() {
        let plist = info_plist(
            &entry(),
            "org.vibevm.launcher.x",
            "vibe-launcher",
            Some("icon.icns"),
        );
        assert!(plist.contains("<key>VibeKey</key>\n  <string>org.example/editor@1.0.0#edit"));
        assert!(plist.contains("<key>VibeHome</key>\n  <string>/home/u/.vibe</string>"));
        assert!(plist.contains("<key>CFBundleIconFile</key>\n  <string>icon.icns</string>"));
        assert!(plist.contains("My &quot;Editor&quot;"));
    }
}
