#![deny(unsafe_code)]
//! Preview loading is debounced, bounded and never performed by rendering.
use super::{
    data::{PackageRow, RepoEntry},
    preview_data,
};
use crate::commands::{tg_i18n::UiLang, tree::tui::theme::Theme, workspace_tui::image_view};
use ratatui_core::{
    buffer::Buffer,
    layout::{Constraint, Layout, Rect},
    widgets::Widget,
};
use ratatui_widgets::paragraph::Paragraph;
use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::{Arc, mpsc},
    time::{Duration, Instant, SystemTime},
};
use vibe_registry::spot::wire::{PreviewRgba, decode_preview_file};

#[derive(Clone, PartialEq, Eq)]
enum Key {
    File(PathBuf),
    Package(String, String, String, String),
}
#[derive(Clone)]
enum Job {
    File(PathBuf),
    Package(Box<RepoEntry>, PackageRow, bool, bool),
}
#[derive(Clone)]
pub(super) enum View {
    Empty,
    Loading,
    NotCached,
    NoCover,
    Missing,
    Invalid,
    Image(Arc<PreviewRgba>),
}
struct ResultItem {
    key: Key,
    stamp: Option<SystemTime>,
    view: View,
    generation: u64,
}
pub(super) struct PreviewState {
    generation: u64,
    current: Option<Key>,
    pending: Option<(Key, Job, Instant)>,
    running: bool,
    tx: mpsc::Sender<ResultItem>,
    rx: mpsc::Receiver<ResultItem>,
    cache: VecDeque<(Key, Option<SystemTime>, View)>,
    pub(super) view: View,
    pub(super) full: bool,
}
impl Default for PreviewState {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            generation: 0,
            current: None,
            pending: None,
            running: false,
            tx,
            rx,
            cache: VecDeque::new(),
            view: View::Empty,
            full: false,
        }
    }
}
impl PreviewState {
    pub(super) fn form(&mut self, root: &std::path::Path, path: Option<&str>) {
        let Some(path) = path.filter(|s| !s.trim().is_empty()) else {
            self.clear();
            return;
        };
        let path = PathBuf::from(path);
        let path = if path.is_absolute() {
            path
        } else {
            root.join(path)
        };
        let key = Key::File(path.clone());
        if self.current.as_ref() == Some(&key) {
            return;
        }
        self.generation = self.generation.wrapping_add(1);
        self.current = Some(key.clone());
        self.view = View::Loading;
        self.pending = Some((
            key,
            Job::File(path),
            Instant::now() + Duration::from_millis(180),
        ));
    }
    pub(super) fn package(
        &mut self,
        repo: &RepoEntry,
        row: &PackageRow,
        offline: bool,
        network: bool,
    ) {
        let key = Key::Package(
            repo.name.clone(),
            row.group.clone(),
            row.name.clone(),
            row.version.clone(),
        );
        self.generation = self.generation.wrapping_add(1);
        self.current = Some(key.clone());
        self.view = View::Loading;
        self.pending = Some((
            key,
            Job::Package(Box::new(repo.clone()), row.clone(), offline, network),
            Instant::now(),
        ));
    }
    pub(super) fn clear(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.current = None;
        self.pending = None;
        self.view = View::Empty;
        self.full = false;
    }
    pub(super) fn poll(&mut self) -> bool {
        let mut changed = false;
        while let Ok(result) = self.rx.try_recv() {
            self.running = false;
            if self.generation == result.generation && self.current.as_ref() == Some(&result.key) {
                self.view = result.view.clone();
                changed = true;
            }
            self.cache.retain(|(k, _, _)| k != &result.key);
            self.cache
                .push_back((result.key, result.stamp, result.view));
            while self.cache.len() > 8 {
                self.cache.pop_front();
            }
        }
        if !self.running
            && self
                .pending
                .as_ref()
                .is_some_and(|(_, _, at)| Instant::now() >= *at)
            && let Some((key, job, _)) = self.pending.take()
        {
            self.running = true;
            let tx = self.tx.clone();
            let generation = self.generation;
            // Metadata and decoding both happen off the UI thread.
            let cached = self.cache.iter().find(|(k, _, _)| k == &key).cloned();
            std::thread::spawn(move || {
                let (stamp, view) = match job {
                    Job::File(path) => {
                        let stamp = std::fs::metadata(&path)
                            .ok()
                            .and_then(|m| m.modified().ok());
                        if let Some((_, old, view)) =
                            cached.filter(|(_, old, _)| stamp.is_some() && *old == stamp)
                        {
                            let _ = old;
                            (stamp, view)
                        } else if !path.is_file() {
                            (stamp, View::Missing)
                        } else {
                            (
                                stamp,
                                decode_preview_file(&path, 512, 512)
                                    .map_or(View::Invalid, |v| View::Image(Arc::new(v))),
                            )
                        }
                    }
                    Job::Package(repo, row, offline, network) => (
                        None,
                        match preview_data::package(&repo, &row, offline, network) {
                            Ok(Some(v)) => View::Image(Arc::new(v)),
                            Ok(None)
                                if !network
                                    && !offline
                                    && repo.enabled
                                    && matches!(
                                        repo.kind,
                                        super::data::RepoKind::SpotRaw
                                            | super::data::RepoKind::SpotPlain
                                            | super::data::RepoKind::SpotEncrypted
                                    ) =>
                            {
                                View::NotCached
                            }
                            Ok(None) => View::NoCover,
                            Err(_) => View::Invalid,
                        },
                    ),
                };
                let _ = tx.send(ResultItem {
                    key,
                    stamp,
                    view,
                    generation,
                });
            });
        }
        changed
    }
}
pub(super) fn split(area: Rect) -> (Rect, Option<Rect>) {
    if area.width < 74 {
        return (area, None);
    }
    let [left, right] =
        Layout::horizontal([Constraint::Percentage(58), Constraint::Percentage(42)]).areas(area);
    (left, Some(right))
}
pub(super) fn panel(
    area: Rect,
    view: &View,
    package: bool,
    thumbnail: bool,
    buf: &mut Buffer,
    theme: &Theme,
    lang: UiLang,
) {
    let inner = super::surface::Panel::paint(area, lang.tr("Preview", "Превью"), false, theme, buf);
    let (body, note) = if thumbnail && inner.height > 1 {
        let [a, b] = Layout::vertical([Constraint::Min(0), Constraint::Length(1)]).areas(inner);
        (a, Some(b))
    } else {
        (inner, None)
    };
    match view {
        View::Image(img) => image_view::draw(body, img, theme, buf),
        _ => {
            let msg = match view {
                View::NotCached => lang.tr(
                    "Press [v] to load cover from Telegram",
                    "Нажмите [v], чтобы загрузить обложку из Telegram",
                ),
                View::NoCover => lang.tr("No cover available", "Обложка недоступна"),
                View::Empty if package => lang.tr("No cover loaded", "Обложка не загружена"),
                View::Empty => lang.tr(
                    "Enter image path for live preview",
                    "Укажите путь к картинке для превью",
                ),
                View::Loading => lang.tr("Loading…", "Загрузка…"),
                View::Missing => lang.tr("File not found", "Файл не найден"),
                View::Invalid => lang.tr(
                    "Image unavailable or invalid",
                    "Изображение недоступно или повреждено",
                ),
                View::Image(_) => "",
            };
            Paragraph::new(
                crate::commands::tree::tui::ui::system::wrap::display(msg, theme.tier())
                    .into_owned(),
            )
            .style(theme.dim())
            .wrap(ratatui_widgets::paragraph::Wrap { trim: true })
            .render(body, buf);
        }
    }
    if let Some(note) = note {
        buf.set_stringn(
            note.x,
            note.y,
            if theme.tier() == crate::commands::tree::tui::theme::Tier::T0 {
                lang.tr("-> JPEG thumbnail <=320x320", "-> миниатюра JPEG <=320x320")
            } else {
                lang.tr("→ JPEG thumbnail ≤320×320", "→ миниатюра JPEG ≤320×320")
            },
            note.width as usize,
            theme.dim(),
        );
    }
}
