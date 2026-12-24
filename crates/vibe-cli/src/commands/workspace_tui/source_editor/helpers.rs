#![deny(unsafe_code)]
use super::*;

impl SourceEditor {
    pub(in super::super) fn open(
        file: std::fs::File,
        size: u64,
        path: &Path,
        lang: UiLang,
        prefs: EditorPrefs,
    ) -> anyhow::Result<Self> {
        Self::open_with_bytes(file, size, path, lang, prefs).map(|(editor, _)| editor)
    }
    pub(in super::super) fn open_with_bytes(
        mut file: std::fs::File,
        size: u64,
        path: &Path,
        lang: UiLang,
        prefs: EditorPrefs,
    ) -> anyhow::Result<(Self, Vec<u8>)> {
        let mut bytes = Vec::new();
        file.by_ref().take(8192).read_to_end(&mut bytes)?;
        let plain =
            match encoding::classify_open(usize::try_from(size).unwrap_or(usize::MAX), &bytes) {
                OpenClass::Binary => anyhow::bail!("Binary file — open with F3 Viewer"),
                OpenClass::TooLarge { bytes } => {
                    anyhow::bail!("File exceeds 100 MiB ({bytes} B) — open with F3 Viewer")
                }
                OpenClass::PlainOnly => true,
                OpenClass::Full => false,
            };
        file.take(size.saturating_sub(bytes.len() as u64) + 1)
            .read_to_end(&mut bytes)?;
        anyhow::ensure!(bytes.len() as u64 == size, "File changed while opening");
        let doc = TextDocument::from_bytes(&bytes, Some(path.to_owned()));
        let editor = Self::from_document(doc, path.display().to_string(), lang, prefs, plain);
        Ok((editor, bytes))
    }
    pub(in super::super) fn from_document(
        doc: TextDocument,
        title: String,
        lang: UiLang,
        prefs: EditorPrefs,
        plain_only: bool,
    ) -> Self {
        let mut widget = TextEditorWidget::new(doc);
        widget.set_surface_fill(true);
        widget.set_paint_caret(true);
        widget.set_highlight_cursor_line(true);
        widget.set_chrome(true, true, false);
        if std::env::var_os("SSH_CONNECTION").is_some() {
            widget.set_clipboard_mode(ClipboardMode::Osc52);
        }
        let mut ed = Self {
            zen: false,
            live_changes: None,
            review_chrome: Default::default(),
            primary_due: None,
            remote_link: false,
            widget,
            title,
            lang,
            prefs,
            plain_only,
            minimap_style: MinimapStyle::default(),
            right_docked: false,
            outline_cache: Default::default(),
            minimap_width: MinimapWidth::default(),
            minimap_visible: false,
            overlay: None,
            osc52: None,
            last_minimap_rect: Rect::default(),
            capabilities: Default::default(),
            last_match: None,
            pending_nav_checkpoint: None,
            pending_navigation: None,
            show_line_numbers: true,
            viewport_restored: false,
            key_hits: Vec::new(),
            last_body_rect: Rect::default(),
            dragging_text: false,
            syntax: SyntaxSession::new(LanguageRegistry::builtin_core()),
            syntax_colors: None,
            search_ranges: Arc::default(),
            active_search_range: None,
            search_hit_lines: Vec::new(),
            active_search_line: None,
        };
        ed.init_syntax();
        ed.apply_prefs(prefs);
        ed
    }
    #[cfg(test)]
    pub(in super::super) fn from_text(
        text: &str,
        title: &str,
        lang: UiLang,
        prefs: EditorPrefs,
        plain_only: bool,
    ) -> Self {
        Self::from_document(
            TextDocument::from_str(
                text,
                (!title.is_empty()).then(|| std::path::PathBuf::from(title)),
            ),
            title.into(),
            lang,
            prefs,
            plain_only,
        )
    }
}
