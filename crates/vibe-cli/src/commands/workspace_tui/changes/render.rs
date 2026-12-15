specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);

use super::{ChangesMode, ChangesProviderState, descendant, plural_files_for};
use crate::commands::{tg_i18n::UiLang, tree::tui::theme::Theme, workspace_tui::repos::safe_text};
use ratatui_core::{
    buffer::Buffer,
    layout::{Constraint, Direction, Layout, Rect},
    style::Style,
    text::Line,
    widgets::Widget,
};
use ratatui_widgets::{block::Block, paragraph::Paragraph};
use vibe_wt::git_client::{CheckState, DiffLineKind, RevisionSource};

impl ChangesProviderState {
    pub(crate) fn draw(&self, area: Rect, buf: &mut Buffer, theme: &Theme, lang: UiLang) {
        let title = match &self.mode {
            ChangesMode::CarryOutsideGit {
                source_label,
                target_label,
            } => format!(
                " {}: {} → {} ",
                lang.tr("Carry files outside Git", "Перенос файлов вне Git"),
                safe_text(source_label),
                safe_text(target_label)
            ),
            ChangesMode::CommitSelected => self.branch.as_ref().map_or_else(
                || {
                    format!(
                        " {} ",
                        lang.tr("Commit selected changes", "Коммит выбранных изменений")
                    )
                },
                |branch| {
                    format!(
                        " {} · {} ",
                        lang.tr("Commit selected changes", "Коммит выбранных изменений"),
                        safe_text(branch)
                    )
                },
            ),
        };
        let frame = Block::bordered()
            .title(title)
            .style(theme.panel())
            .border_style(theme.border());
        let inner = frame.inner(area);
        frame.render(area, buf);
        let areas = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Min(0),
                Constraint::Length(1),
                Constraint::Length(1),
                Constraint::Length(1),
                Constraint::Length(1),
                Constraint::Length(1),
            ])
            .split(inner);
        let panes = Layout::default()
            .direction(Direction::Horizontal)
            .constraints(if self.diff_preview.is_some() {
                vec![Constraint::Percentage(50), Constraint::Percentage(50)]
            } else {
                vec![Constraint::Percentage(100)]
            })
            .split(areas[0]);
        self.draw_tree(panes[0], buf, theme, lang);
        if let Some(diff) = &self.diff_preview {
            let block = Block::bordered()
                .title(format!(
                    "{} · {}",
                    lang.tr("Diff", "Различия"),
                    safe_text(&diff.rel_path)
                ))
                .border_style(theme.border());
            let content = block.inner(panes[1]);
            block.render(panes[1], buf);
            let mut lines = Vec::new();
            if diff.is_secret_masked {
                lines.push(Line::styled(
                    if diff
                        .rel_path
                        .rsplit('/')
                        .next()
                        .is_some_and(|p| p.starts_with(".env"))
                    {
                        lang.tr(
                            "Hidden: the file name matches .env* · r: reveal",
                            "Скрыто: имя файла соответствует .env* · r: показать",
                        )
                    } else {
                        lang.tr(
                            "Hidden: protected secret or key file · r: reveal",
                            "Скрыто: защищённый файл секрета или ключа · r: показать",
                        )
                    },
                    theme.warning(),
                ));
            }
            if diff.is_binary && !diff.is_secret_masked {
                lines.push(Line::styled(
                    lang.tr("Binary file", "Двоичный файл"),
                    theme.dim(),
                ));
            }
            for hunk in diff.hunks.iter().filter(|_| !diff.is_secret_masked) {
                let header = if hunk.header == format!("{:?}", diff.source) {
                    match &diff.source {
                        RevisionSource::Worktree => lang.tr("Worktree", "Рабочее дерево").into(),
                        RevisionSource::Index => lang.tr("Index", "Индекс").into(),
                        RevisionSource::Head => lang.tr("Head", "Текущий коммит").into(),
                        RevisionSource::Shelf(id) => {
                            format!("{}: {}", lang.tr("Shelf", "Полка"), safe_text(id))
                        }
                    }
                } else {
                    safe_text(&hunk.header)
                };
                lines.push(Line::styled(header, theme.dim()));
                for line in &hunk.lines {
                    let style = match line.kind {
                        DiffLineKind::Added => theme.success(),
                        DiffLineKind::Removed => theme.danger(),
                        DiffLineKind::Masked => theme.warning(),
                        _ => theme.text(),
                    };
                    // Explicit reveal permits credential content, never terminal controls.
                    // Filenames and UI messages still use the credential-safe sanitizer.
                    let content = if self.reveal_secrets {
                        line.text.chars().filter(|c| !c.is_control()).collect()
                    } else {
                        safe_text(&line.text)
                    };
                    lines.push(Line::styled(content, style));
                }
            }
            if diff.truncated && !diff.is_secret_masked {
                lines.push(Line::styled(
                    lang.tr("[preview truncated]", "[просмотр сокращён]"),
                    theme.warning(),
                ));
            }
            Paragraph::new(lines).render(content, buf);
        }
        text(
            areas[1],
            buf,
            &"─".repeat(usize::from(inner.width)),
            theme.border(),
        );
        let (selected, bytes, left, left_bytes) = self.selected_summary();
        let summary = if let Some(msg) = &self.commit_message {
            format!(
                "{}: {}_",
                lang.tr("Commit message", "Сообщение коммита"),
                safe_text(msg)
            )
        } else {
            match self.mode {
                ChangesMode::CarryOutsideGit { .. } => format!(
                    "{}: {}, {} · {}: {}, {} ({})",
                    lang.tr("carried", "переносится"),
                    plural_files_for(selected, lang),
                    size(bytes, lang),
                    lang.tr("left behind", "остаётся"),
                    plural_files_for(left, lang),
                    size(left_bytes, lang),
                    lang.tr("to trash", "в корзину")
                ),
                ChangesMode::CommitSelected => format!(
                    "{}: {}, {} · {}: {}",
                    lang.tr("selected", "выбрано"),
                    plural_files_for(selected, lang),
                    size(bytes, lang),
                    lang.tr("uncommitted", "без коммита"),
                    plural_files_for(left, lang)
                ),
            }
        };
        text(areas[2], buf, &summary, theme.text());
        let notice = self
            .error
            .as_deref()
            .map(|error| localized_notice(error, lang))
            .unwrap_or_else(|| {
                if self.filter_active || !self.filter.is_empty() {
                    format!(
                        "{}: {}{}",
                        lang.tr("Filter", "Фильтр"),
                        safe_text(&self.filter),
                        if self.filter_active { "_" } else { "" }
                    )
                } else {
                    String::new()
                }
            });
        text(areas[3], buf, &notice, theme.warning());
        let buttons = match self.mode {
            ChangesMode::CarryOutsideGit { .. } => format!(
                "[ {} {} ]   [ {} ]   [ {} ]   [ {} ]",
                lang.tr("Carry", "Перенести"),
                if selected == 0 {
                    lang.tr("none", "ничего").into()
                } else {
                    plural_files_for(selected, lang)
                },
                lang.tr("All", "Всё"),
                lang.tr("None", "Ничего"),
                lang.tr("Cancel", "Отмена")
            ),
            ChangesMode::CommitSelected if self.commit_message.is_some() => lang
                .tr("[ Commit ]   [ Back ]", "[ Коммит ]   [ Назад ]")
                .into(),
            ChangesMode::CommitSelected => lang
                .tr(
                    "[ Next: message ]   [ All ]   [ None ]   [ Cancel ]",
                    "[ Далее: сообщение ]   [ Всё ]   [ Ничего ]   [ Отмена ]",
                )
                .into(),
        };
        text(areas[4], buf, &buttons, theme.accent());
        text(areas[5], buf, self.hint(lang), theme.dim());
    }

    fn draw_tree(&self, area: Rect, buf: &mut Buffer, theme: &Theme, lang: UiLang) {
        let size_w = area.width.min(8);
        // The full-width view reserves room for the complete cache explanation.
        // With a diff, give filenames a larger share of the narrower tree pane.
        let name_w = (area.width / if self.diff_preview.is_some() { 3 } else { 4 })
            .clamp(16, 40)
            .min(area.width.saturating_sub(size_w + 8));
        let status_w = area.width.saturating_sub(name_w + size_w);
        for (x, width, label) in [
            (
                area.x,
                name_w,
                truncate_cells(
                    lang.tr("File", "Файл"),
                    usize::from(name_w.saturating_sub(1)),
                ),
            ),
            (
                area.x + name_w,
                status_w,
                truncate_cells(
                    lang.tr("Status", "Статус"),
                    usize::from(status_w.saturating_sub(1)),
                ),
            ),
            (
                area.right() - size_w,
                size_w,
                right_aligned(lang.tr("Size", "Размер"), size_w),
            ),
        ] {
            text(
                Rect::new(x, area.y, width, area.height.min(1)),
                buf,
                &label,
                theme.dim(),
            );
        }
        let area = Rect::new(
            area.x,
            area.y.saturating_add(area.height.min(1)),
            area.width,
            area.height.saturating_sub(1),
        );
        let visible = self.visible_rows();
        let cursor = self.cursor.min(visible.len().saturating_sub(1));
        let offset = cursor.saturating_sub(usize::from(area.height).saturating_sub(1));
        for (screen_y, (position, &index)) in visible
            .iter()
            .enumerate()
            .skip(offset)
            .take(usize::from(area.height))
            .enumerate()
        {
            let row = &self.rows[index];
            let selectable = self
                .leaf_paths
                .iter()
                .any(|p| p == &row.rel_path || row.is_dir && descendant(p, &row.rel_path));
            let state = if selectable {
                self.selection
                    .state_for_with_leaves(&row.rel_path, row.is_dir, &self.leaf_paths)
            } else {
                CheckState::Unchecked
            };
            let check = match state {
                CheckState::Checked => "[x]",
                CheckState::Partial => "[-]",
                CheckState::Unchecked => "[ ]",
            };
            let detail = if row.is_cache {
                format!(
                    "{} · {}",
                    plural_files_for(row.collapsed_file_count.unwrap_or(0), lang),
                    lang.tr(
                        "build cache · not carried by default · removed with the worktree",
                        "кэш сборки · по умолчанию не переносится · удаляется с рабочим деревом"
                    )
                )
            } else if row.is_dir {
                let leaves: Vec<_> = self
                    .leaf_paths
                    .iter()
                    .filter(|p| descendant(p, &row.rel_path))
                    .collect();
                let selected = leaves
                    .iter()
                    .filter(|p| self.selection.is_selected(p))
                    .count();
                if selected == 0 {
                    plural_files_for(leaves.len(), lang)
                } else {
                    format!("{selected} {} {}", lang.tr("of", "из"), leaves.len())
                }
            } else {
                safe_text(if lang == UiLang::Ru {
                    match row.status_tag.as_str() {
                        "cache" => "кэш",
                        "new" => "новый",
                        "changed" => "изменён",
                        "staged" => "в индексе",
                        "deleted" => "удалён",
                        "untracked" => "неотслеживаемый",
                        "modified" => "изменён",
                        other => other,
                    }
                } else {
                    &row.status_tag
                })
            };
            let marker = if row.is_dir {
                if self.collapsed_dirs.contains(&row.rel_path) {
                    "▸ "
                } else {
                    "▾ "
                }
            } else {
                ""
            };
            let label = format!(
                "{}{} {}{}{}",
                " ".repeat(row.depth.saturating_mul(4)),
                check,
                marker,
                safe_text(&row.name),
                if row.is_dir { "/" } else { "" }
            );
            let style = if row.is_cache {
                theme.dim()
            } else if position == cursor {
                theme.row_selection()
            } else {
                theme.text()
            };
            let label = truncate_cells(&label, usize::from(name_w.saturating_sub(1)));
            let detail = truncate_cells(&detail, usize::from(status_w.saturating_sub(1)));
            let bytes = right_aligned(&size(row.size_bytes, lang), size_w);
            let y = area.y + screen_y as u16;
            text(Rect::new(area.x, y, name_w, 1), buf, &label, style);
            text(
                Rect::new(area.x + name_w, y, status_w, 1),
                buf,
                &detail,
                style,
            );
            text(
                Rect::new(area.right() - size_w, y, size_w, 1),
                buf,
                &bytes,
                style,
            );
        }
    }
}

/// Bound text by terminal cells, keeping combining marks with the retained prefix.
pub(super) fn truncate_cells(value: &str, width: usize) -> String {
    if width == 0 {
        return String::new();
    }
    if Line::raw(value).width() <= width {
        return value.into();
    }
    let mut end = 0;
    for (index, ch) in value.char_indices() {
        let next = index + ch.len_utf8();
        if Line::raw(&value[..next]).width() > width - 1 {
            break;
        }
        end = next;
    }
    format!("{}…", &value[..end])
}

fn right_aligned(value: &str, width: u16) -> String {
    let value = truncate_cells(value, usize::from(width));
    format!("{:>w$}", value, w = usize::from(width))
}

fn text(area: Rect, buf: &mut Buffer, value: &str, style: Style) {
    Paragraph::new(value).style(style).render(area, buf);
}
fn size(bytes: u64, lang: UiLang) -> String {
    if bytes >= 1024 * 1024 * 1024 {
        format!(
            "{:.1} {}",
            bytes as f64 / (1024.0 * 1024.0 * 1024.0),
            lang.tr("G", "Г")
        )
    } else if bytes >= 1024 * 1024 {
        format!(
            "{:.1} {}",
            bytes as f64 / (1024.0 * 1024.0),
            lang.tr("M", "М")
        )
    } else if bytes >= 1024 {
        format!("{:.0} {}", bytes as f64 / 1024.0, lang.tr("K", "К"))
    } else {
        format!("{bytes} {}", lang.tr("B", "Б"))
    }
}

fn localized_notice(error: &str, lang: UiLang) -> String {
    if lang == UiLang::Ru {
        // Match complete generated errors, never replace words in paths or Git output.
        for (reason, translated) in [
            (
                "commit message must not be empty",
                "Сообщение коммита не должно быть пустым",
            ),
            (
                "hunk commits are reserved; select whole files",
                "Коммит фрагментов пока недоступен; выберите файлы целиком",
            ),
            ("no selected leaf paths", "Нет выбранных файлов"),
            (
                "directory prefixes cannot be committed",
                "Нельзя включить каталог целиком; выберите файлы",
            ),
            (
                "git index is locked (index.lock exists)",
                "Индекс Git заблокирован (существует index.lock)",
            ),
            (
                "diff requires a regular file or symlink",
                "Для просмотра нужен обычный файл или символическая ссылка",
            ),
            ("path absent from shelf", "Путь отсутствует на полке"),
            ("a working tree is required", "Требуется рабочее дерево"),
            (
                "expected a safe relative leaf path",
                "Требуется безопасный относительный путь к файлу",
            ),
            (
                "path ancestor is not a real directory",
                "Родитель пути не является обычным каталогом",
            ),
        ] {
            if error
                == (vibe_wt::WtError::MergePrecondition {
                    reason: reason.into(),
                })
                .to_string()
            {
                return translated.into();
            }
        }
    }
    safe_text(if lang == UiLang::Ru {
        match error {
            "cache excluded from file carry (rebuilt in target; subject to trash cache-eviction quota)" => {
                "Кэш не переносится (будет создан заново; в корзине действует квота очистки кэша)"
            }
            "Ignored cache excluded from commit" => "Игнорируемый кэш исключён из коммита",
            "No selectable regular files in this row" => {
                "В этой строке нет доступных для выбора обычных файлов"
            }
            "Select at least one file to commit" => "Выберите хотя бы один файл для коммита",
            other => other,
        }
    } else {
        error
    })
}
