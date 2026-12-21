#![deny(unsafe_code)]
use super::*;

impl FileEditSession {
    pub(super) fn open(
        path: PathBuf,
        origin: Origin,
        pos: Option<EditorPosition>,
        app: &WorkspaceApp,
        markdown: bool,
    ) -> Result<Self> {
        let dir = parent(&path)?;
        let lang = app.lang;
        let (mut editor, snapshot, md_encoding, md_eol, md_trailing_eol) = if !markdown {
            regular(&fs::symlink_metadata(&path)?)?;
            let file = options().read(true).open(&path)?;
            let stamp = regular(&file.metadata()?)?;
            let (editor, raw) =
                SourceEditor::open_with_bytes(file, stamp.0, &path, lang, app.editor_prefs)?;
            history::opened(app.history_sink.as_ref(), &path, raw.into());
            (
                Source(Box::new(editor)),
                Some(stamp),
                encoding::decode_bytes(&[]).1,
                Eol::Lf,
                "",
            )
        } else {
            let (snapshot, (text, info, eol, trailing)) =
                history::open_markdown(&path, app.history_sink.as_ref())?;
            let config =
                MarkdownEditorConfig::document(path.display().to_string(), lang).with_base_dir(dir);
            let mut editor = MarkdownEditor::with_config(&text, config);
            editor.file_session = true;
            editor.set_reading_locked(info.roundtrip_lossy);
            editor.column_width = app.editor_prefs.column_width;
            (Markdown(Box::new(editor)), snapshot, info, eol, trailing)
        };
        let p = &app.editor_prefs.page;
        match (&mut editor, &app.layout) {
            (Markdown(e), Some(l)) => e.set_page_with_layout(p, Some(&path), l),
            (Markdown(e), None) => e.set_page(p, Some(&path), None),
            (Source(e), Some(l)) => e.set_page_in(p, &path, l),
            (Source(e), None) => e.set_page(p, Some(&path), None),
        }
        let (prefs, spec) = editor.geometry(&app.theme);
        let mut shell = editor.contribute(|c| EditorShell::new(lang, prefs, spec, c, &app.actions));
        if let Some(pos) = pos {
            editor.restore_position(pos);
        }
        let info = match &editor {
            Source(e) => e.document().encoding(),
            Markdown(_) => md_encoding,
        };
        let notice = if info.roundtrip_lossy {
            encode_notice(
                EncodeError::LossyRoundtrip {
                    encoding: info.encoding.name(),
                },
                lang,
            )
        } else {
            String::new()
        };
        shell.set_notice(notice);
        let mut session = Self {
            editor,
            path,
            origin,
            snapshot,
            md_encoding,
            md_eol,
            md_trailing_eol,
            zen: None,
            shell,
            cached_stats: None,
            #[cfg(test)]
            test_paths: None,
            prompt: None,
            buttons: Default::default(),
        };
        session.refresh_git_changes();
        Ok(session)
    }
    pub(super) fn save(&mut self, busy: bool, sink: &dyn HistorySink, lang: UiLang) -> Result<()> {
        ensure!(!busy, "Worktree operation in progress; save refused");
        let bytes = match &self.editor {
            Source(e) => e.to_bytes(),
            Markdown(_) if self.md_encoding.roundtrip_lossy => Err(EncodeError::LossyRoundtrip {
                encoding: self.md_encoding.encoding.name(),
            }),
            Markdown(e) => {
                let mut text = e.value();
                text.push_str(self.md_trailing_eol);
                encoding::encode_text(&text, self.md_encoding, self.md_eol)
            }
        }
        .map_err(|err| anyhow::anyhow!(encode_notice(err, lang)))?;
        let bytes: std::sync::Arc<[u8]> = bytes.into();
        let mut temp = tempfile::NamedTempFile::new_in(parent(&self.path)?)?;
        temp.write_all(&bytes)?;
        temp.flush()?;
        temp.as_file().sync_all()?;
        if let Some(stamp) = self.snapshot {
            let m = fs::symlink_metadata(&self.path)?;
            if regular(&m)? != stamp {
                history::conflict(sink, &self.path);
                anyhow::bail!("File changed externally; save refused");
            }
            temp.as_file().set_permissions(m.permissions())?;
            temp.persist(&self.path)?;
        } else {
            temp.persist_noclobber(&self.path)?;
        }
        history::saved(sink, &self.path, bytes);
        self.snapshot = Some(regular(&fs::symlink_metadata(&self.path)?)?);
        match &mut self.editor {
            Markdown(e) => e.mark_saved(),
            Source(e) => e.mark_saved(),
        }
        self.refresh_git_changes();
        Ok(())
    }
}
