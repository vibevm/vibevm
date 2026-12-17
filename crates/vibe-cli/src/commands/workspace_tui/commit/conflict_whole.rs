//! Whole-file choices share one stage-presence decision for labels and keys.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::{
    Theme, Tier, UiLang, clean_text,
    conflict_resolver::{ConflictResolverModal, ResolverAction},
};
use ratatui_core::{buffer::Buffer, layout::Rect, text::Line, widgets::Widget};
use ratatui_crossterm::crossterm::event::{KeyCode as K, KeyEvent, KeyModifiers as M};
use ratatui_widgets::{
    block::Block,
    paragraph::{Paragraph, Wrap},
};
use vibe_wt::git_client::{ConflictFileKind as Kind, ConflictResolution::*, ConflictSide as Side};
pub(super) fn resolver_hint(
    layout: super::conflict_resolver::ResolverLayout,
    width: u16,
    l: UiLang,
) -> &'static str {
    use super::conflict_resolver::ResolverLayout::*;
    let full = match layout {
        ThreeColumn => l.tr("n/p: next/prev · a: ours · b: theirs · 3: both · A: auto · e: edit · ←/→: scroll · Ctrl+S: save · Esc: close", "n/p: след/пред · a: наше · b: их · 3: оба · A: авто · e: правка · ←/→: прокрутка · Ctrl+S: сохранить · Esc: закрыть"),
        TwoColumn => l.tr("s: side · n/p: next/prev · a: ours · b: theirs · 3: both · A: auto · e: edit · Ctrl+S: save · Esc: close", "s: сторона · n/p: след/пред · a: наше · b: их · 3: оба · A: авто · e: правка · Ctrl+S: сохранить · Esc: закрыть"),
        OneColumn => return l.tr("Tab: pane · a: ours · b: theirs · 3: both · Ctrl+S · Esc", "Tab: панель · a: наше · b: их · 3: оба · Ctrl+S · Esc"),
    };
    let medium = l.tr(
        "s: side · n/p · a: ours · b: theirs · 3: both · A: auto · e: edit · Ctrl+S · Esc: close",
        "s: сторона · n/p · a: наше · b: их · 3: оба · A: авто · e: правка · Ctrl+S · Esc: закрыть",
    );
    let compact = l.tr(
        "s: side · n/p · a: ours · b: theirs · 3: both · Esc: close",
        "s: сторона · n/p · a: наше · b: их · 3: оба · Esc: закрыть",
    );
    [full, medium, compact]
        .into_iter()
        .find(|s| Line::raw(*s).width() <= width as usize)
        .unwrap_or(l.tr("Esc: close", "Esc: закрыть"))
}

pub(super) fn prompt(area: Rect, top: u16, buf: &mut Buffer, theme: &Theme, l: UiLang) -> u16 {
    let text = l.tr(
        "unresolved — a: ours · b: theirs · 3: both",
        "не решён — a: наше · b: их · 3: оба",
    );
    let mut lines = vec![String::new()];
    for word in text.split_whitespace() {
        let Some(line) = lines.last_mut() else { break };
        if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > area.width as usize
        {
            lines.push(word.into());
        } else {
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(word);
        }
    }
    let h = (lines.len() as u16).min(area.height - top - 5);
    Paragraph::new(lines.join("\n"))
        .style(theme.warning())
        .render(Rect::new(area.x, area.y + top, area.width, h), buf);
    h
}
fn size(n: u64) -> String {
    format!("{:.1} KB ({n} B)", n as f64 / 1024.)
}
impl ConflictResolverModal {
    pub(crate) fn with_sizes(mut self, ours: Option<u64>, theirs: Option<u64>) -> Self {
        self.ours_size = ours;
        self.theirs_size = theirs;
        self
    }
    fn kept(&self) -> Option<Side> {
        match self.kind {
            Kind::ModifyDelete { kept_side } => Some(kept_side),
            Kind::Binary => match (self.ours_size, self.theirs_size) {
                (Some(_), None) => Some(Side::Ours),
                (None, Some(_)) => Some(Side::Theirs),
                _ => None,
            },
            _ => None,
        }
    }
    pub(super) fn whole_key(&self, key: KeyEvent) -> Option<ResolverAction> {
        if !matches!(
            self.kind,
            Kind::ModifyDelete { .. } | Kind::Binary | Kind::Special
        ) {
            return None;
        }
        Some(match (key.code, key.modifiers) {
            (K::Esc, M::NONE) => ResolverAction::Close,
            (K::Char('a'), M::NONE) => {
                ResolverAction::ChooseWhole(if self.kept() == Some(Side::Theirs) {
                    DeleteFile
                } else {
                    AcceptOurs
                })
            }
            (K::Char('b'), M::NONE) => {
                ResolverAction::ChooseWhole(if self.kept() == Some(Side::Ours) {
                    DeleteFile
                } else {
                    AcceptTheirs
                })
            }
            _ => ResolverAction::Handled,
        })
    }

    fn whole_text(&self, l: UiLang) -> String {
        let a = clean_text(&self.ours_label);
        let b = clean_text(&self.theirs_label);
        let ru = matches!(l, UiLang::Ru);
        let close = l.tr("Esc: close", "Esc: закрыть");
        let (description, choices) = match self.kept() {
            Some(Side::Ours) => {
                let description = if let (Kind::Binary, Some(bytes)) = (self.kind, self.ours_size) {
                    let n = size(bytes);
                    if ru {
                        format!("{a} изменила этот бинарный файл ({n}), {b} удалила его")
                    } else {
                        format!("{a} changed this binary file ({n}), {b} deleted it")
                    }
                } else if ru {
                    format!("{a} изменила этот файл, {b} удалила его")
                } else {
                    format!("{a} changed this file, {b} deleted it")
                };
                (
                    description,
                    if ru {
                        format!("a: оставить файл ({a}) · b: удалить файл")
                    } else {
                        format!("a: keep the file ({a}) · b: delete the file")
                    },
                )
            }
            Some(Side::Theirs) => {
                let description = if let (Kind::Binary, Some(bytes)) = (self.kind, self.theirs_size)
                {
                    let n = size(bytes);
                    if ru {
                        format!("{a} удалила этот бинарный файл, {b} изменила его ({n})")
                    } else {
                        format!("{a} deleted this binary file, {b} changed it ({n})")
                    }
                } else if ru {
                    format!("{a} удалила этот файл, {b} изменила его")
                } else {
                    format!("{a} deleted this file, {b} changed it")
                };
                (
                    description,
                    if ru {
                        format!("a: удалить файл · b: оставить файл ({b})")
                    } else {
                        format!("a: delete the file · b: keep the file ({b})")
                    },
                )
            }
            None => {
                if let (Kind::Binary, Some(x), Some(y)) =
                    (self.kind, self.ours_size, self.theirs_size)
                {
                    let intro = l.tr(
                        "Binary file changed on both sides — choose one version",
                        "Бинарный файл изменён с обеих сторон — выберите одну версию",
                    );
                    (
                        format!("{intro}\n{a}: {}\n{b}: {}", size(x), size(y)),
                        if ru {
                            format!("a: оставить {a} · b: оставить {b}")
                        } else {
                            format!("a: keep {a} · b: keep {b}")
                        },
                    )
                } else {
                    let intro = if self.kind == Kind::Binary {
                        l.tr("Binary conflict — stage presence unknown; inspect via git status or choose side carefully","Бинарный конфликт — наличие версий неизвестно; проверьте git status или осторожно выберите сторону")
                    } else {
                        l.tr(
                            "Special conflict — choose a side",
                            "Особый конфликт — выберите сторону",
                        )
                    };
                    (
                        intro.into(),
                        if ru {
                            format!("a: применить состояние {a} · b: применить состояние {b}")
                        } else {
                            format!("a: apply {a} state · b: apply {b} state")
                        },
                    )
                }
            }
        };
        format!("{description}\n\n{choices} · {close}")
    }
    pub(super) fn draw_whole(
        &self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        l: UiLang,
    ) -> bool {
        let kind = match self.kind {
            Kind::ModifyDelete { .. } => l.tr("Modify/Delete", "Изменение/удаление"),
            Kind::Binary => l.tr("Binary", "Бинарный файл"),
            Kind::Special => l.tr("Special conflict", "Особый конфликт"),
            _ => return false,
        };
        let mut block = Block::bordered()
            .title(format!("{} · {kind}", clean_text(&self.rel_path)))
            .border_style(theme.accent());
        if theme.tier() == Tier::T0 {
            block = block.border_set(ratatui_core::symbols::border::Set {
                top_left: "+",
                top_right: "+",
                bottom_left: "+",
                bottom_right: "+",
                vertical_left: "|",
                vertical_right: "|",
                horizontal_top: "-",
                horizontal_bottom: "-",
            });
        }
        Paragraph::new(self.whole_text(l))
            .block(block)
            .wrap(Wrap { trim: true })
            .render(area, buf);
        true
    }
}

pub(super) fn pane_tabs(pane: usize, lang: UiLang) -> String {
    let labels = [
        lang.tr("Ours", "Наше"),
        lang.tr("Result", "Результат"),
        lang.tr("Theirs", "Их"),
    ];
    labels
        .iter()
        .enumerate()
        .map(|(i, s)| format!("[{s}{}]", if pane == i { "*" } else { "" }))
        .collect::<Vec<_>>()
        .join(" ")
        + lang.tr(" · Tab: pane", " · Tab: панель")
}
