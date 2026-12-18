#![deny(unsafe_code)]

use super::{
    super::{OpenClass, TextDocument, document::SpliceRecord, encoding::PLAIN_THRESHOLD_BYTES},
    LanguageChoice, LanguageId, LanguageRegistry,
    protocol::*,
    worker::SyntaxWorker,
};
use crate::commands::tree::tui::theme::SyntaxToken;
use ropey::Rope;
use std::{ops::Range, sync::Arc};

#[derive(Default)]
pub(crate) struct SyntaxSession {
    registry: LanguageRegistry,
    worker: Option<SyntaxWorker>,
    choice: LanguageChoice,
    incarnation: u64,
    choice_epoch: u64,
    open_blocked: bool,
    large: bool,
    failed: bool,
    demand: Option<Demand>,
    pending: bool,
    rope: Rope,
    edits: Vec<SpliceRecord>,
    visible: Range<usize>,
    view: SyntaxCacheView,
    cached: Option<u64>,
}

impl SyntaxSession {
    pub(crate) fn new(registry: LanguageRegistry) -> Self {
        Self {
            registry,
            ..Self::default()
        }
    }
    pub(crate) fn attach(
        &mut self,
        doc: &TextDocument,
        class: OpenClass,
        raw_bytes: usize,
        visible: Range<usize>,
    ) {
        self.incarnation += 1;
        self.open_blocked = class != OpenClass::Full || raw_bytes > PLAIN_THRESHOLD_BYTES;
        self.set_choice(doc, LanguageChoice::Auto, visible);
    }
    pub(crate) fn set_choice(
        &mut self,
        doc: &TextDocument,
        choice: LanguageChoice,
        visible: Range<usize>,
    ) {
        self.choice_epoch += 1;
        self.choice = choice;
        self.failed = false;
        self.on_document_edited(doc, visible);
    }
    fn resolve(&self, doc: &TextDocument) -> Option<DocKey> {
        if self.large || self.failed {
            return None;
        }
        let language = match &self.choice {
            LanguageChoice::Plain => return None,
            LanguageChoice::Use(id) => id.clone(),
            LanguageChoice::Auto => {
                let head: String = doc
                    .rope()
                    .chars()
                    .take(512)
                    .take_while(|c| *c != '\n')
                    .collect();
                self.registry
                    .detect(doc.path().map(|p| p.as_path()), &head)?
            }
        };
        Some(DocKey {
            incarnation: self.incarnation,
            language,
            generation: self.registry.generation(),
            choice_epoch: self.choice_epoch,
        })
    }
    fn clear(&mut self) {
        self.cached = None;
        self.view = Arc::default();
        self.pending = false;
        self.demand = None;
        self.rope = Rope::new();
        self.edits.clear();
    }
    pub(crate) fn on_document_edited(&mut self, doc: &TextDocument, visible: Range<usize>) {
        if let Some(worker) = &mut self.worker {
            worker.cancel();
        }
        self.large = self.open_blocked || doc.rope().len_bytes() > PLAIN_THRESHOLD_BYTES;
        let Some(key) = self.resolve(doc) else {
            self.clear();
            return;
        };
        let version = doc.version();
        if let Some(old) = self.demand.as_ref().filter(|d| d.key == key) {
            if let Some(records) = doc.splice_records_since(old.version) {
                if !records.is_empty() {
                    self.view =
                        Arc::new(
                            self.view
                                .remap(&self.rope, doc.rope(), records, visible.clone()),
                        );
                    self.edits.extend_from_slice(records);
                    self.edits.drain(..self.edits.len().saturating_sub(64));
                }
            } else {
                self.edits.clear();
                self.view = Arc::new(self.view.remap_gap(&self.rope, doc.rope(), visible.clone()));
            }
        } else {
            self.clear();
        }
        self.rope = doc.rope().clone();
        self.visible = visible;
        self.demand = Some(Demand {
            key,
            version,
            seq: 0,
        });
        self.submit();
    }
    pub(crate) fn on_viewport_changed(&mut self, visible: Range<usize>) {
        if self.visible == visible {
            return;
        }
        if let Some(d) = &mut self.demand {
            d.seq += 1;
            self.visible = visible;
            self.submit();
        }
    }
    fn submit(&mut self) {
        if self.worker.is_none() {
            self.worker = SyntaxWorker::start();
        }
        let Some(worker) = &mut self.worker else {
            self.failed = true;
            self.clear();
            return;
        };
        self.pending = true;
        worker.submit(SyntaxRequest {
            demand: self.demand.clone().unwrap(),
            rope: self.rope.clone(),
            edits: self.edits.clone(),
            visible: self.visible.clone(),
            epoch: 0,
        });
    }
    pub(crate) fn poll_replies(&mut self) -> bool {
        if !self.pending {
            return false;
        }
        let Some(worker) = &mut self.worker else {
            return false;
        };
        if !worker.stopped() {
            let Some(reply) = worker.poll() else {
                return false;
            };
            if Some(&reply.demand) != self.demand.as_ref() {
                return false;
            }
            if let Some(cache) = reply.cache {
                self.cached = Some(reply.demand.version);
                self.pending = false;
                self.edits.clear();
                let changed = *self.view != cache;
                self.view = Arc::new(cache);
                return changed;
            }
        } else {
            self.worker = None;
        }
        self.failed = true;
        self.clear();
        true
    }
    pub(crate) fn has_pending(&self) -> bool {
        self.pending
    }
    pub(crate) fn cached_version(&self) -> Option<u64> {
        self.cached
    }
    pub(crate) fn parse_count(&self) -> u64 {
        self.worker.as_ref().map_or(0, SyntaxWorker::parses)
    }
    pub(crate) fn token_at(&self, line: usize, col: usize) -> Option<SyntaxToken> {
        self.view
            .runs(line)
            .iter()
            .find(|r| r.local_chars.contains(&col))
            .map(|r| r.token)
    }
    pub(crate) fn status_label(&self, ascii_t0: bool) -> String {
        if self.large {
            return if ascii_t0 {
                "Plain | large file"
            } else {
                "Plain · large file"
            }
            .into();
        }
        if let Some(d) = &self.demand {
            if let Some((_, name)) = self
                .language_choices()
                .into_iter()
                .find(|(id, _)| id == &d.key.language)
            {
                return name;
            }
        }
        "Plain text".into()
    }
    pub(crate) fn cache_view(&self) -> SyntaxCacheView {
        self.view.clone()
    }
    pub(crate) fn sampled_line_tokens(
        &self,
    ) -> Option<Arc<super::super::minimap::MinimapTokenColors>> {
        (self.view.sampled.lines != 0).then(|| self.view.sampled.clone())
    }
    pub(crate) fn language_choices(&self) -> Vec<(LanguageId, String)> {
        self.registry.list_languages()
    }
}
