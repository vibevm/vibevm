#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::{
    keymap_bridge,
    ui::{
        PreviewMode,
        diff::{DiffPrefs, DiffViewMode},
    },
};
use std::time::Duration;
use vibe_settings::{agents::AgentSettings, loader::LayeredRaw};

// Preserve object order, duplicate keys, numeric precision and string escapes.
// A value round-trip through a JSON object model would silently change these.
fn pretty_json(text: &str) -> Result<String> {
    serde_json::from_str::<serde::de::IgnoredAny>(text)?;
    let mut out = String::new();
    let mut depth = 0usize;
    let mut quoted = false;
    let mut escaped = false;
    let mut last = ' ';
    for c in text.chars() {
        if quoted {
            out.push(c);
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == '"' {
                quoted = false;
            }
            continue;
        }
        if c.is_ascii_whitespace() {
            continue;
        }
        let close = matches!(c, ']' | '}');
        if close {
            depth -= 1;
        }
        let opened = matches!(last, '[' | '{');
        if last == ',' || opened != close {
            out.push('\n');
            out.push_str(&"  ".repeat(depth));
        }
        out.push(c);
        if c == ':' {
            out.push(' ');
        }
        if matches!(c, '[' | '{') {
            depth += 1;
            ensure!(depth <= 128, "JSON nesting limit exceeded");
        }
        quoted = c == '"';
        last = c;
    }
    Ok(out)
}

#[derive(Default)]
pub(in super::super) struct Options {
    values: toml::Table,
    pub(in super::super) selection: Option<String>,
    pub(in super::super) insert: bool,
    pub(in super::super) formatter: super::formatter::Formatter,

    pending: Option<(u64, Instant)>,
    attempted: Option<u64>,
}
impl Options {
    pub(super) fn load(root: &std::path::Path) -> Self {
        let Ok(paths) = crate::commands::prefs::layer_paths(root) else {
            return Self::default();
        };
        let mut options = vibe_settings::loader::load_all(&paths.l1, &paths.l2, &paths.l3)
            .ok()
            .and_then(|raw| Self::resolve(&raw))
            .unwrap_or_default();
        options.formatter.root = root.to_owned();
        options
    }
    pub(super) fn resolve(raw: &LayeredRaw) -> Option<Self> {
        let mut canonical = LayeredRaw::new();
        canonical.l1 = raw.l1.clone();
        canonical.l2 = raw.l2.clone();
        canonical.l3 = raw.l3.clone();
        for layer in [&mut canonical.l1, &mut canonical.l2, &mut canonical.l3] {
            if let Some(editor) = layer
                .get_mut("agents")
                .and_then(|v| v.get_mut("editor"))
                .and_then(toml::Value::as_table_mut)
            {
                if editor.get("keybindings").is_some_and(toml::Value::is_table) {
                    editor.remove("keybindings");
                }
                if let Some(mode) = editor
                    .get("markdown_default_view")
                    .and_then(toml::Value::as_str)
                {
                    let mode = match mode.to_ascii_lowercase().as_str() {
                        "live" => "Live",
                        "source" => "Source",
                        "preview" | "reading" => "Reading",
                        "split" => "Split",
                        _ => continue,
                    };
                    editor.insert("markdown_default_view".into(), mode.into());
                }
            }
        }
        let resolved = AgentSettings::resolve(&canonical).ok()?;
        let mut values = resolved.values.get("editor")?.as_table()?.clone();
        // Do not override the existing page and document defaults with synthetic registry defaults.
        values.retain(|name, _| {
            [&raw.l1, &raw.l2, &raw.l3].iter().any(|layer| {
                layer
                    .get("agents")
                    .and_then(|a| a.get("editor"))
                    .and_then(|e| e.get(name))
                    .is_some()
            })
        });
        if let Some(value) = [&raw.l3, &raw.l2, &raw.l1]
            .into_iter()
            .find_map(|layer| layer.get("agents")?.get("editor")?.get("keybindings"))
            .filter(|v| v.is_table())
        {
            values.insert("keybindings".into(), value.clone());
        }
        if let Some(value) = resolved.values.get("middleClickPaste") {
            values.insert("middleClickPaste".into(), value.clone());
        }
        if cfg!(target_os = "macos")
            && ![&raw.l1, &raw.l2, &raw.l3].into_iter().any(|layer| {
                layer
                    .get("agents")
                    .and_then(|a| a.get("middleClickPaste"))
                    .is_some()
            })
        {
            values.insert("middleClickPaste".into(), true.into());
        }
        let mut formatter = super::formatter::Formatter::default();
        formatter.recipe = [&raw.l3, &raw.l2, &raw.l1].into_iter().find_map(|layer| {
            layer
                .get("agents")?
                .get("repo")?
                .get("editor_formatter")
                .cloned()
        });
        Some(Self {
            formatter,
            values,
            ..Self::default()
        })
    }
    pub(in super::super) fn flag(&self, key: &str) -> Option<bool> {
        self.values
            .get(key)
            .and_then(toml::Value::as_bool)
            .or_else(|| (key == "diff_collapse_unchanged").then_some(false))
    }
    pub(in super::super) fn text(&self, key: &str) -> Option<&str> {
        self.values.get(key)?.as_str()
    }
    pub(in super::super) fn configure(&self, editor: &mut SessionEditor) {
        if let Markdown(e) = editor {
            let view = self
                .text("markdown_default_view")
                .unwrap_or("Live")
                .to_ascii_lowercase();
            e.set_mode(match view.as_str() {
                "source" => PreviewMode::Source,
                "preview" | "reading" => PreviewMode::Reading,
                "split" => PreviewMode::Split,
                _ => PreviewMode::Live,
            });
        }
    }
    pub(in super::super) fn paste(&self, read: impl FnOnce() -> Option<String>) -> Option<Event> {
        if self.flag("middleClickPaste") != Some(true) {
            return None;
        }
        read()
            .filter(|s| s.len() <= clipboard::MAX_COPY_BYTES)
            .map(Event::Paste)
    }
    pub(in super::super) fn binding(&self, event: &Event) -> Option<A> {
        use ratatui_crossterm::crossterm::event::{KeyEventKind, KeyModifiers};
        let Event::Key(k) = event else { return None };
        if k.kind != KeyEventKind::Press
            || matches!(k.code, K::Char(_))
                && !k
                    .modifiers
                    .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
        {
            return None;
        }
        let bindings = self.values.get("keybindings")?.as_table()?;
        let key = keymap_bridge::event_to_key(event)?;
        let (_, action) = bindings.iter().find(|(name, _)| {
            vibe_actions::parse_chord(name).is_ok_and(|c| c.as_slice() == [key.clone()])
        })?;
        Some(A::Command(match action.as_str()? {
            "blame.toggle" => "blame.toggle",
            "toggle.wrap" => "toggle.wrap",
            "toggle.marks" => "toggle.marks",
            "toggle.fit" => "toggle.fit",
            _ => return None,
        }))
    }
    pub(in super::super) fn revision_text(&self, bytes: &[u8]) -> Option<Arc<str>> {
        use encoding_rs::Encoding;
        let label = self.text("diff_file_encoding").filter(|s| !s.is_empty());
        if Encoding::for_bom(bytes).is_some()
            || std::str::from_utf8(bytes).is_ok()
            || self.flag("diff_guess_encoding").unwrap_or(true)
        {
            let (text, info, _) = encoding::decode_bytes(bytes);
            if !info.roundtrip_lossy {
                return Some(text.into());
            }
            if Encoding::for_bom(bytes).is_some() {
                return None;
            }
        }
        Self::decode_revision(label, bytes)
    }
    fn decode_revision(label: Option<&str>, bytes: &[u8]) -> Option<Arc<str>> {
        use encoding_rs::{Encoding, UTF_8};
        let encoding = match label {
            Some(label) => {
                let label = label.to_ascii_lowercase();
                if let Some(text) = super::legacy::decode(&label, bytes) {
                    return Some(text.replace("\r\n", "\n").into());
                }
                let label = match label.as_str() {
                    "utf16le" => "utf-16le".into(),
                    "utf16be" => "utf-16be".into(),
                    // Part 12 was never assigned; preserve each byte as Latin-1.
                    "iso885912" => {
                        return Some(
                            bytes
                                .iter()
                                .copied()
                                .map(char::from)
                                .collect::<String>()
                                .replace("\r\n", "\n")
                                .into(),
                        );
                    }
                    "cp866" => "ibm866".into(),
                    "koi8r" => "koi8-r".into(),
                    "koi8u" => "koi8-u".into(),
                    "shiftjis" => "shift_jis".into(),
                    "eucjp" => "euc-jp".into(),
                    "euckr" => "euc-kr".into(),
                    "cp950" | "big5hkscs" => "big5".into(),
                    "macroman" => "macintosh".into(),
                    l if l.starts_with("windows") && !l.contains('-') => {
                        format!("windows-{}", &l[7..])
                    }
                    l if l.starts_with("iso8859") && !l.contains('-') => {
                        format!("iso-8859-{}", &l[7..])
                    }
                    _ => label,
                };
                Encoding::for_label(label.as_bytes())?
            }
            None => UTF_8,
        };
        let text = encoding.decode_without_bom_handling_and_without_replacement(bytes)?;
        Some(text.replace("\r\n", "\n").into())
    }
    pub(in super::super) fn diff_prefs(&self) -> DiffPrefs {
        let mut prefs = DiffPrefs::default();
        prefs.view_mode = match self.text("diff_default_view") {
            None | Some("inline" | "unified") => DiffViewMode::Unified,
            _ => DiffViewMode::SideBySide,
        };
        use crate::commands::tree::tui::ui::diff::WhitespaceMode;
        prefs.whitespace = if self.flag("diff_show_whitespace") == Some(true) {
            WhitespaceMode::None
        } else {
            WhitespaceMode::All
        };
        prefs
    }
    pub(in super::super) fn diff_bytes(&self, text: &str) -> Arc<[u8]> {
        Arc::from(text.as_bytes())
    }
}
impl FileEditSession {
    pub(in super::super) fn autosave(
        &mut self,
        now: Instant,
        busy: bool,
        sink: &dyn HistorySink,
        lang: UiLang,
    ) -> bool {
        let rev = self.editor.revision();
        let blocked = busy
            || self.original()
            || self.external_pending()
            || self.prompt.is_some()
            || self.review.is_some()
            || self.compare.is_some();
        let options = &mut self.review_view.options;
        if options.flag("auto_save") != Some(true) || !self.editor.is_dirty() {
            options.pending = None;
            options.attempted = None;
            return false;
        }
        if blocked || options.attempted == Some(rev) {
            return false;
        }
        let delay = options
            .values
            .get("auto_save_delay")
            .and_then(toml::Value::as_integer)
            .unwrap_or(1000);
        let (version, since) = options.pending.get_or_insert((rev, now));
        if *version != rev {
            options.pending = Some((rev, now));
            return false;
        }
        if now.duration_since(*since) < Duration::from_millis(delay as u64) {
            return false;
        }
        options.pending = None;
        if let Err(err) = self.save(false, sink, lang) {
            self.review_view.options.attempted = Some(self.editor.revision());
            self.shell.set_notice(err.to_string());
        }
        true
    }
    pub(super) fn prepare_save(&mut self) -> Result<()> {
        let options = &mut self.review_view.options;
        let existing = self
            .saved_raw
            .as_deref()
            .is_some_and(|raw| encoding::decode_bytes(raw).0.contains(['\r', '\n']));
        let eol = (!existing).then(|| match options.text("end_of_line") {
            Some("lf") => Eol::Lf,
            Some("crlf") => Eol::CrLf,
            _ => match std::env::var("VIBE_REMOTE_PLATFORM")
                .unwrap_or_default()
                .to_ascii_lowercase()
                .as_str()
            {
                "windows" | "win32" => Eol::CrLf,
                "linux" | "macos" | "wsl" => Eol::Lf,
                _ if cfg!(windows) => Eol::CrLf,
                _ => Eol::Lf,
            },
        });
        let format = options.flag("format_on_save") == Some(true);
        match &mut self.editor {
            Source(e) => {
                if e.document().encoding().roundtrip_lossy {
                    return Ok(());
                }
                if format {
                    let old = e.document().rope().to_string();
                    let pretty = if let Some(formatted) = options.formatter.format(
                        &self.path,
                        &old,
                        self.review_view.lang.unwrap_or(UiLang::En),
                    )? {
                        if let Some(message) = options.formatter.notice.take() {
                            self.shell.set_notice(message);
                        }
                        formatted
                    } else if self.path.extension().is_some_and(|s| s == "json") {
                        let mut pretty = pretty_json(&old)?;
                        if old.ends_with('\n') {
                            pretty.push('\n');
                        }
                        pretty
                    } else {
                        old.clone()
                    };
                    if pretty != old {
                        let pos = e.position();
                        e.replace(0..e.document().len_chars(), &pretty);
                        e.restore_position(pos);
                    }
                }
                if let Some(end) = eol {
                    e.widget.document_mut().set_eol(end);
                }
            }
            Markdown(_) => {
                if let Some(end) = eol {
                    self.md_eol = end;
                }
            }
        }
        Ok(())
    }
    pub(super) fn save_bytes(&self, lang: UiLang) -> Result<Arc<[u8]>> {
        if self.review_view.options.flag("insert_final_newline") != Some(true) {
            return self.buffer_bytes(lang);
        }
        let (mut text, info, end) = match &self.editor {
            Source(e) => (
                e.document().rope().to_string(),
                e.document().encoding(),
                e.document().eol(),
            ),
            Markdown(e) => (e.value() + e.trailing, self.md_encoding, self.md_eol),
        };
        if text.is_empty() || info.roundtrip_lossy || text.ends_with('\n') {
            return self.buffer_bytes(lang);
        }
        text.push('\n');
        encoding::encode_text(&text, info, end)
            .map(Into::into)
            .map_err(|err| anyhow::anyhow!(encode_notice(err, lang)))
    }
}

#[cfg(test)]
mod prefs_effects_tests;

#[test]
fn unset_diff_is_inline() {
    assert!(matches!(
        Options::default().diff_prefs().view_mode,
        DiffViewMode::Unified
    ));
}
#[test]
fn registered_encodings_decode() {
    use vibe_settings::schema::register::{Rule, inventory};
    let row = inventory()
        .find(|r| r.id == "SET-EDITOR-DIFF-FILE-ENCODING")
        .unwrap();
    let Rule::Choice(labels) = row.rule else {
        panic!()
    };
    assert_eq!(labels.len(), 49);
    for &label in labels {
        let bytes = match label {
            "utf16le" => &b"A\0"[..],
            "utf16be" => b"\0A",
            _ => b"A",
        };
        assert_eq!(
            Options::decode_revision(Some(label), bytes).as_deref(),
            Some("A"),
            "{label}"
        );
    }
    for (label, b, c) in [
        ("koi8ru", 0xae, "ў"),
        ("koi8t", 0x80, "қ"),
        ("iso885912", 0xe9, "é"),
    ] {
        assert_eq!(
            Options::decode_revision(Some(label), &[b]).as_deref(),
            Some(c),
            "{label}"
        );
    }
}
