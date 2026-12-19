#![deny(unsafe_code)]
//! Scrollable exact-plan review, defaulting to Cancel.
use super::super::widgets::*;
use super::DeployPlan;
use crate::commands::tree::tui::ui::system::modal::*;
use crate::commands::{tg_i18n::UiLang, tree::tui::theme::Theme};
use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyEventKind};

pub(in crate::commands::workspace_tui) struct DeployConfirmation {
    plan: Option<DeployPlan>,
    deploy_selected: bool,
    scroll: u16,
}
pub(in crate::commands::workspace_tui) enum DeployDecision {
    Stay,
    Cancel,
    Deploy(DeployPlan),
}
impl DeployConfirmation {
    pub fn new(plan: DeployPlan) -> Self {
        Self {
            plan: Some(plan),
            deploy_selected: false,
            scroll: 0,
        }
    }
    pub fn key(&mut self, key: KeyEvent) -> DeployDecision {
        if key.kind != KeyEventKind::Press {
            return DeployDecision::Stay;
        }
        match key.code {
            KeyCode::Esc => return DeployDecision::Cancel,
            KeyCode::Tab | KeyCode::BackTab | KeyCode::Left | KeyCode::Right => {
                self.deploy_selected = !self.deploy_selected;
            }
            KeyCode::Up => self.scroll = self.scroll.saturating_sub(1),
            KeyCode::Down => self.scroll = self.scroll.saturating_add(1),
            KeyCode::PageUp => self.scroll = self.scroll.saturating_sub(10),
            KeyCode::PageDown => self.scroll = self.scroll.saturating_add(10),
            KeyCode::Enter => {
                if !self.deploy_selected {
                    return DeployDecision::Cancel;
                }
                return self
                    .plan
                    .take()
                    .map(DeployDecision::Deploy)
                    .unwrap_or(DeployDecision::Cancel);
            }
            _ => {}
        }
        DeployDecision::Stay
    }
    pub fn draw(&self, area: Rect, buf: &mut Buffer, theme: &Theme, lang: UiLang) {
        let Some(plan) = &self.plan else {
            return;
        };
        let mut destructive = false;
        let mut lines = vec![format!(
            "{}: {} · META: {}",
            lang.tr("Staged packages", "Выбранные пакеты"),
            plan.package_count(),
            plan.meta_updates()
        )];
        for group in &plan.groups {
            lines.push(format!("→ {}", safe(&group.label)));
            if group.target.is_spot() {
                lines.push(format!(
                    "  {}: {}–{} ms · {}",
                    lang.tr("Pause", "Пауза"),
                    group.min_ms,
                    group.max_ms,
                    if group.new_meta {
                        lang.tr("new META", "новое META")
                    } else {
                        lang.tr("update META", "обновить META")
                    }
                ));
            }
            for package in &group.packages {
                let mut options = Vec::new();
                if package.settings.replace {
                    options.push(lang.tr("replace", "заменить"));
                }
                if package.settings.delete_old {
                    destructive = true;
                    options.push(lang.tr("delete-old", "удалить старые"));
                }
                if package.settings.zip {
                    options.push("zip");
                }
                lines.push(format!(
                    "  {}@{} [{}]",
                    safe(&package.coordinate),
                    package.version,
                    options.join(", ")
                ));
                lines.push(format!(
                    "    {}",
                    safe(&package.directory.to_string_lossy())
                ));
            }
        }
        lines.push(
            lang.tr(
                "Write-Gate approval remains required. No automatic retries.",
                "Также требуется разрешение Write-Gate. Автоповторов нет.",
            )
            .into(),
        );
        let review = lines.join("\n");
        let cancel = lang.tr("Cancel", "Отмена");
        let deploy = lang.tr("Deploy packages", "Опубликовать пакеты");
        let spec = ModalSpec {
            kind: if destructive {
                ModalKind::Danger
            } else {
                ModalKind::Confirm
            },
            title: lang.tr(
                "Confirm staged deployment",
                "Подтвердите публикацию выбранных",
            ),
            blocks: vec![ModalBlock::Paragraph(&review)],
            buttons: vec![
                button(cancel),
                ModalButton {
                    destructive,
                    ..button(deploy)
                },
            ],
            focused_button: usize::from(self.deploy_selected),
            max_width: 100,
            max_height: area.height,
            hint_entries: vec![
                hint("Enter", if self.deploy_selected { deploy } else { cancel }),
                hint("Tab", lang.tr("Switch", "Сменить")),
                hint("↑/↓", lang.tr("Scroll", "Прокрутка")),
                hint("Esc", cancel),
            ],
        };
        Modal::paint_scrolled(area, &spec, self.scroll.into(), theme, buf);
    }
}
fn safe(value: &str) -> String {
    value.chars().filter(|c| !c.is_control()).collect()
}
