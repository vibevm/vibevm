#![deny(unsafe_code)]
use super::super::{
    file_manager::{DiffSideSpec as Side, PairViewer},
    log::live_keys::LiveKeys,
};
use super::*;
use crate::commands::tree::tui::ui::hit_map::{HitMap, HitTarget};
use vibe_actions::Keymap;

struct Target {
    root: PathBuf,
    relative: String,
    file: bool,
}
#[derive(Default)]
pub(crate) struct Comparison {
    picker: Option<(RevPickerModal, Target)>,
    directory: Option<Box<DirDiffModal>>,
    pair: Option<Box<PairViewer>>,
    map: Option<Keymap>,
    keys: LiveKeys,
    hits: HitMap,
    pub(crate) inspection_only: bool,
}
impl Comparison {
    pub fn set_keymap(&mut self, defaults: &Keymap, effective: &Keymap) {
        self.keys = LiveKeys::new("vibe.diff", defaults, effective);
        let mut map = Keymap::new();
        for b in effective.bindings().iter().filter(|b| {
            b.addr.group() == "vibe.files.compare"
                || (b.addr.group() == "core" && b.addr.name() == "quit")
        }) {
            map.bind(b.chord.clone(), b.addr.clone(), b.params.clone(), b.weight);
        }
        self.map = Some(map);
    }
    pub fn active(&self) -> bool {
        self.picker.is_some() || self.directory.is_some() || self.pair.is_some()
    }
    pub(crate) fn pair_mut(&mut self) -> Option<&mut PairViewer> {
        self.pair.as_deref_mut()
    }
    pub fn diff(&self) -> bool {
        self.pair.is_some()
    }
    pub fn listing(&self) -> bool {
        !self.diff() && self.directory.is_some()
    }
    pub fn commands(&self) -> bool {
        self.diff() || self.directory.as_ref().is_some_and(|d| !d.editing)
    }
    pub fn busy(&self) -> bool {
        self.picker.as_ref().is_some_and(|(p, _)| p.busy())
            || self.directory.as_ref().is_some_and(|d| d.busy())
            || self.pair.as_ref().is_some_and(|p| p.busy())
    }
    pub fn reset(&mut self) {
        self.directory = None;
        self.picker = None;
        self.pair = None;
    }
    pub fn dirs(&mut self, source: DirDiffSource) {
        self.directory = Some(Box::new(DirDiffModal::start(source)));
    }
    pub fn revision(&mut self, root: PathBuf, rev: String, label: String, prefix: Option<String>) {
        self.dirs(DirDiffSource::RevisionVsWorktree {
            worktree_root: root,
            rev,
            rev_label: label,
            rel_dir_prefix: prefix,
            include_untracked: true,
        });
    }
    pub fn pick(&mut self, root: PathBuf, relative: String, file: bool, mode: RevPickerMode) {
        self.picker = Some((
            RevPickerModal::start(root.clone(), mode),
            Target {
                root,
                relative,
                file,
            },
        ));
    }
    fn selected(&mut self, action: RevPickerAction) {
        match action {
            RevPickerAction::Continue => {}
            RevPickerAction::Cancelled => self.picker = None,
            RevPickerAction::Selected { rev, label } => {
                let Some((
                    _,
                    Target {
                        root,
                        relative,
                        file,
                    },
                )) = self.picker.take()
                else {
                    return;
                };
                if file {
                    let right = Side::File(root.join(&relative));
                    let left = Side::Revision {
                        worktree_root: root,
                        rev,
                        label: format!("{label}:{relative}"),
                        rel_path: relative,
                    };
                    self.open(left, right);
                } else {
                    self.revision(root, rev, label, (!relative.is_empty()).then_some(relative));
                }
            }
        }
    }
    pub fn open(&mut self, left: Side, right: Side) {
        self.pair = Some(Box::new(PairViewer::start_pair(
            left,
            right,
            Default::default(),
        )));
    }
    pub fn poll(&mut self) -> bool {
        if let Some((picker, _)) = &mut self.picker {
            let busy = picker.busy();
            let action = picker.poll();
            self.selected(action);
            return busy && !self.busy() || self.picker.is_none();
        }
        self.pair.as_mut().is_some_and(|p| p.poll())
            | self.directory.as_mut().is_some_and(|d| d.poll())
    }
    pub fn mouse(&mut self, m: MouseEvent) {
        if let Some(p) = &mut self.pair {
            if !p.mouse(m)
                && m.kind == MouseEventKind::Down(MouseButton::Left)
                && let Some(HitTarget::Pane(n @ 2..=10)) = self.hits.hit(m.column, m.row)
                && !(self.inspection_only && n == 8)
                && p.handle_key(KeyEvent::new(KeyCode::F(n), KeyModifiers::NONE))
            {
                self.pair = None;
            }
        } else if let Some(d) = &mut self.directory {
            d.handle_mouse(m);
        } else if let Some((p, _)) = &mut self.picker {
            p.handle_mouse(m);
        }
    }
    pub fn pair_key(&self, k: KeyEvent) -> Option<KeyEvent> {
        let k = self.keys.event(k, |_| true)?;
        if self.inspection_only && matches!(k.code, KeyCode::Char('u' | 'U') | KeyCode::F(8)) {
            return None;
        }
        Some(k)
    }
    pub fn key(&mut self, k: KeyEvent) -> Option<(PathBuf, Option<usize>)> {
        if k.kind == KeyEventKind::Release {
            return None;
        }
        if self.pair.is_some() {
            let k = self.pair_key(k)?;
            let p = self.pair.as_mut()?;
            if p.handle_key(k) {
                self.pair = None;
            } else {
                return p.take_edit();
            }
        } else if let Some((p, _)) = &mut self.picker {
            let action = p.handle_key(k);
            self.selected(action);
        } else if let Some(d) = &mut self.directory {
            d.inspection_only = self.inspection_only;
            let action = match &self.map {
                Some(map) => d.handle_key_with_map(k, map),
                None => d.handle_key(k),
            };
            match action {
                DirDiffAction::Close => self.directory = None,
                DirDiffAction::Continue => {}
                DirDiffAction::OpenFileDiff { entry, source } => {
                    let path = entry.rel_path;
                    let (left, right) = match source {
                        DirDiffSource::Dirs {
                            left_root,
                            right_root,
                            ..
                        } => (Side::File(left_root.join(&path)), right_root.join(&path)),
                        DirDiffSource::RevisionVsWorktree {
                            worktree_root,
                            rev,
                            rev_label,
                            ..
                        } => {
                            let right = worktree_root.join(&path);
                            (
                                Side::Revision {
                                    worktree_root,
                                    rev,
                                    label: format!("{rev_label}:{path}"),
                                    rel_path: path.clone(),
                                },
                                right,
                            )
                        }
                    };
                    let missing = || Side::Empty {
                        label: format!("∅:{path}"),
                    };
                    self.open(
                        if entry.status == DirEntryStatus::RightOnly {
                            missing()
                        } else {
                            left
                        },
                        if entry.status == DirEntryStatus::LeftOnly {
                            missing()
                        } else {
                            Side::File(right)
                        },
                    );
                }
            }
        }
        None
    }
    pub fn draw(&mut self, a: Rect, b: &mut Buffer, t: &Theme, l: UiLang) {
        if let Some(p) = &self.pair {
            self.hits.clear();
            p.draw(a, b, t, &mut self.hits, l);
        } else if let Some(d) = &mut self.directory {
            if let Some(map) = &self.map {
                d.draw_with_map(a, t, l, b, map);
            } else {
                d.draw(a, t, l, b);
            }
        } else if let Some((p, _)) = &self.picker {
            p.draw(a, t, l, b);
        }
    }
}
