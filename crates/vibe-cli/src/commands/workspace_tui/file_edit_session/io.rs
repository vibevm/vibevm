#![deny(unsafe_code)]
use super::*;
mod formatter;
mod legacy;
mod options;
pub(super) use options::Options;

impl FileEditSession {
    pub(super) fn open(
        path: PathBuf,
        origin: Origin,
        pos: Option<EditorPosition>,
        app: &WorkspaceApp,
        markdown: bool,
    ) -> Result<Self> {
        parent(&path)?;
        let lang = app.lang;
        let (snapshot, saved_raw) = match fs::symlink_metadata(&path) {
            Err(e) if markdown && e.kind() == std::io::ErrorKind::NotFound => (None, None),
            m => {
                let stamp = regular(&m?)?;
                let raw = reload::read_disk(&path, stamp, markdown)?;
                (Some(stamp), Some(raw))
            }
        };
        let options = Options::load(&app.root);
        let mut prefs = app.editor_prefs;
        if let Some(value) = options.flag("minimap") {
            prefs.minimap_visible = value;
        }
        if let Some(value) = options.flag("word_wrap") {
            prefs.page.soft_wrap = value;
        }
        let (mut editor, md_encoding, md_eol, _) = reload::decode(
            &path,
            saved_raw.as_deref().unwrap_or_default(),
            markdown,
            lang,
            prefs,
        )?;
        if let Some(raw) = &saved_raw {
            history::opened(app.history_sink.as_ref(), &path, raw.clone());
        }
        let p = &prefs.page;
        match (&mut editor, &app.layout) {
            (Markdown(e), Some(l)) => e.set_page_with_layout(p, Some(&path), l),
            (Markdown(e), None) => e.set_page(p, Some(&path), None),
            (Source(e), Some(l)) => e.set_page_in(p, &path, l),
            (Source(e), None) => e.set_page(p, Some(&path), None),
        }
        if let Source(e) = &mut editor {
            e.remote_link = transfer::forge(&path).is_some();
        }
        if let Markdown(e) = &mut editor {
            e.preview_path = transfer::relative(&path);
        }
        options.configure(&mut editor);
        let reload_prefs = prefs;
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
            gutter_menu: None,
            path,
            origin,
            snapshot,
            saved_sha256: saved_raw.as_deref().map(reload::sha),
            goto_pick: None,
            goto_changes: None,
            live_git: None,
            live: Default::default(),
            review_view: Default::default(),
            anchors: Default::default(),
            blame: Default::default(),
            review_anchor: 0,
            review_settings: None,
            review: None,
            compare: None,
            jump_from: None,
            saved_raw,
            before_external_raw: None,
            last_external_poll: Instant::now(),
            external_conflict: None,
            external_error: None,
            compare_request: None,
            reload_prefs,
            md_encoding,
            md_eol,
            zen: None,
            shell,
            cached_stats: None,
            #[cfg(test)]
            test_paths: None,
            prompt: None,
            buttons: Default::default(),
        };
        session.blame.enabled = options.flag("inline_blame") == Some(true);
        session.review_view.options = options;
        session.review_view.lang = Some(lang);
        session.refresh_git_changes();
        Ok(session)
    }
    pub(super) fn save(&mut self, busy: bool, sink: &dyn HistorySink, lang: UiLang) -> Result<()> {
        ensure!(!self.original(), "Read-only");
        ensure!(!busy, "Worktree operation in progress; save refused");
        self.prepare_save()?;
        let bytes = self.save_bytes(lang)?;
        let mut temp = tempfile::NamedTempFile::new_in(parent(&self.path)?)?;
        temp.write_all(&bytes)?;
        temp.flush()?;
        temp.as_file().sync_all()?;
        if self.snapshot.is_some() {
            match self.check_external_change(ReloadTrigger::PreSave, sink, lang) {
                ExternalCheckOutcome::Unchanged => (),
                ExternalCheckOutcome::Unavailable(reason) => anyhow::bail!(reason),
                ExternalCheckOutcome::ReloadedClean => {
                    anyhow::bail!(lang.tr("Reloaded external change", "Файл обновлён снаружи"))
                }
                _ => anyhow::bail!(lang.tr(
                    "File changed externally; save refused",
                    "Файл изменён снаружи; сохранение отменено"
                )),
            }
            let stamp = self.snapshot.unwrap();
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
        history::saved(sink, &self.path, bytes.clone());
        self.saved_sha256 = Some(reload::sha(&bytes));
        self.saved_raw = Some(bytes);
        self.before_external_raw = None;
        self.external_conflict = None;
        self.snapshot = Some(regular(&fs::symlink_metadata(&self.path)?)?);
        match &mut self.editor {
            Markdown(e) => e.mark_saved(),
            Source(e) => e.mark_saved(),
        }
        self.refresh_git_changes();
        Ok(())
    }
}

#[cfg(test)]
#[path = "../source_editor/effects.rs"]
mod effects;
