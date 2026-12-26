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
    pending: Option<(u64, Instant)>,
    attempted: Option<u64>,
}
impl Options {
    pub(super) fn load(root: &std::path::Path) -> Self {
        let Ok(paths) = crate::commands::prefs::layer_paths(root) else {
            return Self::default();
        };
        vibe_settings::loader::load_all(&paths.l1, &paths.l2, &paths.l3)
            .ok()
            .and_then(|raw| Self::resolve(&raw))
            .unwrap_or_default()
    }
    pub(super) fn resolve(raw: &LayeredRaw) -> Option<Self> {
        let resolved = AgentSettings::resolve(raw).ok()?;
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
        if let Some(value) = resolved.values.get("middleClickPaste") {
            values.insert("middleClickPaste".into(), value.clone());
        }
        Some(Self {
            values,
            ..Self::default()
        })
    }
    pub(in super::super) fn flag(&self, key: &str) -> Option<bool> {
        self.values.get(key)?.as_bool()
    }
    fn text(&self, key: &str) -> Option<&str> {
        self.values.get(key)?.as_str()
    }
    pub(in super::super) fn configure(&self, editor: &mut SessionEditor) {
        if let Markdown(e) = editor {
            match self.text("markdown_default_view") {
                Some("source") => e.set_mode(PreviewMode::Source),
                Some("preview") => e.set_mode(PreviewMode::Reading),
                Some("split") => e.set_mode(PreviewMode::Split),
                _ => {}
            }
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
        use encoding_rs::{Encoding, UTF_8};
        let label = self.text("diff_file_encoding").filter(|s| !s.is_empty());
        let guess = self.flag("diff_guess_encoding").unwrap_or(label.is_none());
        if guess || Encoding::for_bom(bytes).is_some() {
            let (text, info, _) = encoding::decode_bytes(bytes);
            return (!info.roundtrip_lossy).then(|| text.into());
        }
        let encoding = match label {
            Some(label) => Encoding::for_label(label.as_bytes())?,
            None => UTF_8,
        };
        let text = encoding.decode_without_bom_handling_and_without_replacement(bytes)?;
        Some(text.replace("\r\n", "\n").into())
    }
    pub(in super::super) fn diff_prefs(&self) -> DiffPrefs {
        let mut prefs = DiffPrefs::default();
        prefs.view_mode = match self.text("diff_default_view") {
            Some("split" | "side-by-side") => DiffViewMode::SideBySide,
            _ => DiffViewMode::Unified,
        };
        if self.flag("diff_show_whitespace") != Some(true) {
            prefs.whitespace = crate::commands::tree::tui::ui::diff::WhitespaceMode::All;
        }
        prefs
    }
    pub(in super::super) fn diff_bytes(&self, text: &str) -> Arc<[u8]> {
        if self.flag("diff_show_whitespace") == Some(true) {
            Arc::from(text.replace(' ', "·").replace('\t', "→").into_bytes())
        } else {
            Arc::from(text.as_bytes())
        }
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
        let options = &self.review_view.options;
        let eol = match options.text("end_of_line") {
            Some("lf") => Some(Eol::Lf),
            Some("crlf") => Some(Eol::CrLf),
            _ => None,
        };
        let newline = options.flag("insert_final_newline") == Some(true);
        match &mut self.editor {
            Source(e) => {
                if e.document().encoding().roundtrip_lossy {
                    return Ok(());
                }
                if options.flag("format_on_save") == Some(true)
                    && self.path.extension().is_some_and(|s| s == "json")
                {
                    let old = e.document().rope().to_string();
                    let mut pretty = pretty_json(&old)?;
                    if old.ends_with('\n') {
                        pretty.push('\n');
                    }
                    if pretty != old {
                        let pos = e.position();
                        e.replace(0..e.document().len_chars(), &pretty);
                        e.restore_position(pos);
                    }
                }
                let n = e.document().len_chars();
                if newline && n > 0 && e.document().rope().char(n - 1) != '\n' {
                    let pos = e.position();
                    e.replace(n..n, "\n");
                    e.restore_position(pos);
                }
                if let Some(end) = eol {
                    e.widget.document_mut().set_eol(end);
                }
            }
            Markdown(e) => {
                if newline && e.trailing.is_empty() && !e.value().is_empty() {
                    e.trailing = "\n";
                }
                if let Some(end) = eol {
                    self.md_eol = end;
                }
            }
        }
        Ok(())
    }
}
