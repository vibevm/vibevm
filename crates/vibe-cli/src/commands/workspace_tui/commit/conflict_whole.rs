#![deny(unsafe_code)]
//! Whole-file choices share one stage-presence decision for labels and keys.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::{
    Theme, UiLang, clean_text,
    conflict_resolver::{ConflictResolverModal, ResolverAction},
};
use crate::commands::tree::tui::ui::system::{
    panel::Panel,
    wrap::{display, wrap_text},
};
use ratatui_core::{buffer::Buffer, layout::Rect, widgets::Widget};
use ratatui_crossterm::crossterm::event::{KeyCode as K, KeyEvent, KeyModifiers as M};
use ratatui_widgets::paragraph::{Paragraph, Wrap};
use vibe_wt::git_client::{ConflictFileKind as Kind, ConflictResolution::*, ConflictSide as Side};
pub(super) fn resolver_hint(
    layout: super::conflict_resolver::ResolverLayout,
    width: u16,
    l: UiLang,
) -> &'static str {
    use super::conflict_resolver::ResolverLayout::*;
    if layout == TwoColumn && width < 80 {
        return l.tr(
            "Ctrl+S: save · e: edit · s: side · n/p: jump · Esc: close",
            "Ctrl+S: сохранить · e: правка · s: сторона · n/p: шаг · Esc: закрыть",
        );
    }
    if layout == TwoColumn && width < 96 {
        return l.tr("Ctrl+S: save · e: edit · a: ours · b: theirs · n/p: jump · Esc: close · s: side","Ctrl+S: сохранить · e: правка · a: наше · b: их · n/p: шаг · Esc: закрыть · s: сторона");
    }
    match layout {
 ThreeColumn=>l.tr("Ctrl+S: save · e: edit · a: ours · b: theirs · 3: both · A: auto · n/p: next/prev · ←/→: scroll · Esc: close","Ctrl+S: сохранить · e: правка · a: наше · b: их · 3: оба · A: авто · n/p: след/пред · ←/→: прокрутка · Esc: закрыть"),
 TwoColumn=>l.tr("Ctrl+S: save · e: edit · a: ours · b: theirs · s: side · 3: both · A: auto · n/p: next/prev · Esc: close","Ctrl+S: сохранить · e: правка · a: наше · b: их · s: сторона · 3: оба · A: авто · n/p: след/пред · Esc: закрыть"),
 OneColumn=>l.tr("Ctrl+S: save · Tab: pane · a: ours · b: theirs · e: edit · 3: both · Esc: close","Ctrl+S: сохранить · Tab: панель · a: наше · b: их · e: правка · 3: оба · Esc: закрыть"),
 }
}
pub(super) fn footer(area: Rect, buf: &mut Buffer, theme: &Theme, lang: UiLang, text: &str) {
    use crate::commands::tree::tui::ui::system::hint_bar::HintBar;
    let mut hints = super::render::hint_entries(text);
    hints.extend(super::render::hint_entries(
        lang.tr("?: Help", "?: Справка"),
    ));
    HintBar::paint(
        Rect::new(area.x, area.bottom().saturating_sub(1), area.width, 1),
        &hints,
        true,
        theme,
        buf,
    );
}
pub(super) fn prompt(
    area: Rect,
    top: u16,
    buf: &mut Buffer,
    theme: &Theme,
    l: UiLang,
    label: &impl Fn(&str) -> String,
) -> u16 {
    let text = l.tr(
        "unresolved — a: ours · b: theirs · 3: both",
        "не решён — a: наше · b: их · 3: оба",
    );
    let lines = wrap_text(&display(&label(text), theme.tier()), area.width as usize);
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
        label: &impl Fn(&str) -> String,
    ) -> bool {
        let kind = match self.kind {
            Kind::ModifyDelete { .. } => l.tr("Modify/Delete", "Изменение/удаление"),
            Kind::Binary => l.tr("Binary", "Бинарный файл"),
            Kind::Special => l.tr("Special conflict", "Особый конфликт"),
            _ => return false,
        };
        let inner = Panel::paint(
            Rect {
                height: area.height - 1,
                ..area
            },
            &format!("{} · {kind}", clean_text(&self.rel_path)),
            true,
            theme,
            buf,
        );
        let body = self.whole_text(l);
        let (description, actions) = body.split_once("\n\n").unwrap_or((&body, ""));
        let actions = label(actions);
        Paragraph::new(display(&format!("{description}\n\n{actions}"), theme.tier()).into_owned())
            .wrap(Wrap { trim: true })
            .render(inner, buf);
        footer(area, buf, theme, l, &actions);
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
