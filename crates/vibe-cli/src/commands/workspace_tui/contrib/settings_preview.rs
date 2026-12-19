#![deny(unsafe_code)]
//! Local cover decoding happens on workers; draw only consumes completed pixels.
use crate::commands::{tg_i18n::UiLang, tree::tui::theme::Theme, workspace_tui::image_view};
use ratatui_core::{buffer::Buffer, layout::Rect};
use std::{
    path::PathBuf,
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};
use vibe_registry::spot::wire::{PreviewRgba, decode_preview_file};

type Reply = (PathBuf, Option<Arc<PreviewRgba>>);

pub(super) struct CoverPreview {
    current: Option<PathBuf>,
    pending: Option<Instant>,
    tx: mpsc::Sender<Reply>,
    rx: mpsc::Receiver<Reply>,
    running: bool,
    image: Option<Arc<PreviewRgba>>,
    complete: bool,
}

impl Default for CoverPreview {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            current: None,
            pending: None,
            tx,
            rx,
            running: false,
            image: None,
            complete: false,
        }
    }
}

impl CoverPreview {
    pub fn refresh(&mut self, path: Option<PathBuf>) -> bool {
        let mut changed = false;
        if self.current != path {
            self.current = path;
            self.image = None;
            self.complete = false;
            self.pending = self
                .current
                .as_ref()
                .map(|_| Instant::now() + Duration::from_millis(180));
            changed = true;
        }
        while let Ok((path, image)) = self.rx.try_recv() {
            self.running = false;
            if self.current.as_ref() == Some(&path) {
                self.image = image;
                self.complete = true;
                changed = true;
            }
        }
        if !self.running && self.pending.is_some_and(|at| Instant::now() >= at) {
            self.pending = None;
            if let Some(path) = self.current.clone() {
                self.running = true;
                let tx = self.tx.clone();
                std::thread::spawn(move || {
                    let image = decode_preview_file(&path, 512, 512).ok().map(Arc::new);
                    let _ = tx.send((path, image));
                });
            }
        }
        changed
    }

    pub fn draw(&self, area: Rect, buf: &mut Buffer, theme: &Theme, lang: UiLang) {
        if area.is_empty() {
            return;
        }
        if let Some(image) = &self.image {
            image_view::draw(area, image, theme, buf);
        } else {
            let msg = if self.current.is_none() {
                lang.tr("Cover preview", "Превью обложки")
            } else if self.complete {
                lang.tr("Image unavailable", "Изображение недоступно")
            } else {
                lang.tr("Loading cover...", "Загрузка обложки...")
            };
            buf.set_stringn(area.x, area.y, msg, usize::from(area.width), theme.dim());
        }
    }
}
