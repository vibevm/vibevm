//! Scrollable exact-plan review, defaulting to Cancel.
use super::DeployPlan;
use crate::commands::{tg_i18n::UiLang, tree::tui::theme::Theme};
use ratatui_core::{buffer::Buffer, layout::Rect, widgets::Widget};
use ratatui_crossterm::crossterm::event::{KeyCode, KeyEvent, KeyEventKind};
use ratatui_widgets::paragraph::{Paragraph, Wrap};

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
        let mut lines = vec![
            lang.tr(
                "Confirm staged deployment",
                "Подтвердите публикацию выбранных",
            )
            .to_owned(),
            format!(
                "{}: {} · META: {}",
                lang.tr("Staged packages", "Выбранные пакеты"),
                plan.package_count(),
                plan.meta_updates()
            ),
        ];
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
                    options.push("replace");
                }
                if package.settings.delete_old {
                    options.push("delete-old");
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
        let height = area.height.saturating_sub(2);
        let body = Rect::new(area.x, area.y, area.width, height);
        Paragraph::new(lines.join("\n"))
            .style(theme.panel())
            .wrap(Wrap { trim: false })
            .scroll((self.scroll, 0))
            .render(body, buf);
        if area.height > 0 {
            let buttons = if self.deploy_selected {
                lang.tr(
                    "[ Deploy Now ]    Cancel   · ↑↓ scroll · Esc cancel",
                    "[ Опубликовать ]    Отмена   · ↑↓ прокрутка · Esc отмена",
                )
            } else {
                lang.tr(
                    "  Deploy Now    [ Cancel ] · Tab select · Enter confirm",
                    "  Опубликовать    [ Отмена ] · Tab выбор · Enter подтвердить",
                )
            };
            Paragraph::new(buttons)
                .style(theme.panel())
                .render(Rect::new(area.x, area.bottom() - 1, area.width, 1), buf);
        }
    }
}
fn safe(value: &str) -> String {
    value.chars().filter(|c| !c.is_control()).collect()
}
