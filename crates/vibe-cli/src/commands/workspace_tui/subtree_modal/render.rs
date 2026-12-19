#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{
        theme::Theme,
        ui::system::{form::FormField, hint_bar::HintEntry, modal::*},
    },
    workspace_tui::repos::safe_text,
};
use ratatui_core::{buffer::Buffer, layout::Rect};
impl SubtreeModalState {
    pub(crate) fn draw(&self, area: Rect, buf: &mut Buffer, theme: &Theme) {
        self.draw_localized(area, buf, theme, UiLang::En)
    }
    pub(crate) fn draw_localized(&self, area: Rect, buf: &mut Buffer, theme: &Theme, l: UiLang) {
        let copy = self.kind == SubtreeModalKind::Copy;
        let title = if copy {
            l.tr("Copy subtree", "Копировать поддерево")
        } else {
            l.tr("Move subtree", "Переместить поддерево")
        };
        let scope = if self.by_place {
            l.tr(
                "Scope: this worktree and its child worktrees",
                "Область: это рабочее дерево и его потомки",
            )
        } else {
            l.tr(
                "Scope: this branch and its descendant branches",
                "Область: эта ветка и её потомки",
            )
        };
        let counts = match l {
            UiLang::Ru => format!(
                "Мест: {} · Веток: {} · Коммитов: {}",
                self.place_count, self.branch_count, self.commit_count
            ),
            _ => format!(
                "{} · {} · {}",
                counted(self.place_count, "place", "places"),
                counted(self.branch_count, "branch", "branches"),
                counted(self.commit_count, "commit", "commits")
            ),
        };
        let source = safe_text(&self.source_label);
        let header = format!("{}: {source}\n{scope}\n{counts}", l.tr("From", "Откуда"));
        let focused = self.fields()[self.focus % self.fields().len()];
        let dest = self
            .destinations
            .get(self.dest_idx)
            .map(|d| safe_text(d))
            .unwrap_or_default();
        let mut blocks = vec![];
        let reason = self.cannot_confirm().map(|r| {
            let r = match r {
                "Choose an available destination" => l.tr(
                    "Choose an available destination",
                    "Выберите доступное назначение",
                ),
                "Enter a name template" => l.tr("Enter a name template", "Введите шаблон имени"),
                "Catch up cannot be combined with Accumulate" => l.tr(
                    "Catch up cannot be combined with Accumulate",
                    "Нельзя совместить обновление и накопление",
                ),
                _ => r,
            };
            format!(
                "{}: {}",
                if copy {
                    l.tr("Cannot copy", "Нельзя копировать")
                } else {
                    l.tr("Cannot move", "Нельзя переместить")
                },
                safe_text(r)
            )
        });
        if let Some(r) = &reason {
            blocks.push(ModalBlock::Warning(r));
        }
        blocks.push(ModalBlock::Paragraph(&header));
        blocks.push(ModalBlock::Fields(vec![FormField {
            label: l.tr("Into:", "Куда:"),
            value: &dest,
            placeholder: l.tr("No destinations", "Нет назначения"),
            caption: None,
            focused: focused == Field::Destination,
            enabled: true,
        }]));
        use SubtreeModalStrategy::*;
        let choices = [
            (AsIs, l.tr("1: As is", "1: Как есть")),
            (Accumulate, l.tr("2: Accumulate", "2: Накопить")),
            (OwnWork, l.tr("3: Own work", "3: Свои изменения")),
        ];
        let descriptions = choices.map(|(strategy, label)| {
            let text = match l {
                UiLang::Ru => match strategy {
                    AsIs => format!("История сохранится, включая коммиты {source}."),
                    Accumulate => {
                        "Изменения прежних родителей войдут в первый коммит. Файлы не изменятся."
                            .into()
                    }
                    OwnWork => "Перенести только собственные коммиты поддерева.".into(),
                },
                _ => safe_text(&self.strategy_explanation(strategy)),
            };
            format!(
                "({}) {label}\n    {text}",
                if strategy == self.strategy { "*" } else { " " }
            )
        });
        for ((strategy, _), text) in choices.iter().zip(&descriptions) {
            blocks.push(if *strategy != self.strategy {
                ModalBlock::Note(text)
            } else if focused == Field::Strategy {
                ModalBlock::Heading(text)
            } else {
                ModalBlock::Paragraph(text)
            });
        }
        let mut preview = self
            .sample_branch_names
            .iter()
            .take(2)
            .map(|name| safe_text(&self.name_template.replace("{name}", name)))
            .collect::<Vec<_>>()
            .join(", ");
        if self.sample_branch_names.len() > 2 {
            preview.push_str(", …");
        }
        let template = safe_text(&self.name_template);
        if copy {
            blocks.push(ModalBlock::Fields(vec![FormField {
                label: l.tr("Name template:", "Шаблон имени:"),
                value: &template,
                placeholder: "{name}",
                caption: (!preview.is_empty()).then_some(&preview),
                focused: focused == Field::NameTemplate,
                enabled: true,
            }]));
        }
        let mut options = vec![];
        for f in self.fields() {
            let (value,label)=match f{
Field::CreateWorktrees=>(self.create_worktrees,l.tr("Create worktrees","Создать рабочие деревья")),
Field::WithUncommitted=>(self.with_uncommitted,l.tr("Include uncommitted changes","Включить незакоммиченные изменения")),
Field::AllLivingBranches=>(self.all_living_branches,l.tr("Include branches not open in any worktree","Включить неоткрытые ветки")),
Field::RunHooks=>(self.run_hooks,l.tr("Run hooks","Запускать хуки")),
Field::DescendantsTogether=>(self.descendants_together,l.tr("Move descendants together","Переместить вместе с потомками")),
Field::ExternalDependents=>(self.include_external_dependents,l.tr("Include external dependents — also move branches branched off this subtree","Перенести внешние зависимые ветки")),
Field::CatchUp=>(self.catch_up,l.tr("Catch up on target — replay onto latest commits of the target","Перенести поверх последних коммитов цели")),_=>continue};
            options.push((
                format!("[{}] {label}", if value { "x" } else { " " }),
                *f == focused,
            ));
        }
        blocks.push(ModalBlock::Heading(l.tr("Options:", "Параметры:")));
        blocks.push(ModalBlock::ListRows(
            options
                .iter()
                .map(|(label, active)| ListRow {
                    label,
                    active: *active,
                })
                .collect(),
        ));
        let mut notices = Vec::new();
        if self.drops_signatures && self.strategy != AsIs {
            notices.push(
                l.tr(
                    "Rewritten commits lose their signatures",
                    "Перезаписанные коммиты потеряют подписи",
                )
                .to_owned(),
            );
        }
        for (label, items) in [
            (
                l.tr("External dependents", "Внешние зависимости"),
                &self.external_dependents,
            ),
            (
                l.tr("External merges", "Внешние слияния"),
                &self.external_merges,
            ),
            (
                l.tr("Remote", "Удалённый репозиторий"),
                &self.remote_notices,
            ),
        ] {
            for item in items {
                notices.push(format!("{label}: {}", safe_text(item)));
            }
        }
        let warnings = notices.join("\n");
        if !warnings.is_empty() {
            blocks.push(ModalBlock::Warning(&warnings));
        }
        let hint = |key, label, priority| HintEntry {
            key,
            label,
            priority,
            is_help: false,
        };
        let mut hints = vec![
            hint("Tab", l.tr("field", "поле"), 1),
            hint("←/→", l.tr("choice", "выбор"), 1),
            hint("Space", l.tr("toggle", "переключить"), 1),
        ];
        if reason.is_none() {
            hints.push(hint("Enter", l.tr("confirm", "подтвердить"), 1));
        }
        hints.push(HintEntry {
            is_help: true,
            ..hint("Esc", l.tr("cancel", "отмена"), 0)
        });
        let spec = ModalSpec {
            kind: ModalKind::Form,
            title,
            blocks,
            buttons: vec![
                ModalButton {
                    label: title,
                    enabled: reason.is_none(),
                    destructive: false,
                },
                ModalButton {
                    label: l.tr("Cancel", "Отмена"),
                    enabled: true,
                    destructive: false,
                },
            ],
            focused_button: usize::MAX,
            max_width: 140,
            max_height: u16::MAX,
            hint_entries: hints,
        };
        Modal::paint(area, &spec, theme, buf);
    }
}
