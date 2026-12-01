use super::{ReposState, safe};
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{
        theme::Theme,
        ui::{Card, Window},
    },
};
use ratatui_core::{buffer::Buffer, layout::Rect, text::Line};

pub(super) fn draw(
    state: &mut ReposState,
    area: Rect,
    buf: &mut Buffer,
    theme: &Theme,
    lang: UiLang,
) {
    if let Some(share) = &mut state.profile.share {
        share.draw(area, buf, theme, lang);
        return;
    }
    if state.preview.full {
        let inner = Window::centered(
            area,
            buf,
            Line::styled(
                lang.tr(" Full preview · Esc ", " Полное превью · Esc "),
                theme.title(),
            ),
            area.width.saturating_sub(2),
            area.height.saturating_sub(2),
            theme,
        );
        super::preview::panel(inner, &state.preview.view, true, false, buf, theme, lang);
        return;
    }
    if let Some(card) = &mut state.profile.card {
        card.draw(area, buf, theme, lang, &state.preview.view);
        return;
    }
    if !state.profile.repo_detail {
        return;
    }
    let Some(repo) = state.selected_repo() else {
        return;
    };
    let inner = Window::centered(
        area,
        buf,
        Line::styled(
            lang.tr(" Repository details ", " Репозиторий "),
            theme.title(),
        ),
        area.width.min(78),
        area.height.min(20),
        theme,
    );
    let mut details = Card::new(Line::styled(safe(&repo.name), theme.title()));
    details.push(
        lang.tr("Repository type", "Тип репозитория"),
        repo.kind.badge(),
    );
    details.push(lang.tr("Scope", "Область"), safe(&repo.source_scope));
    details.push(
        lang.tr("Channel / source", "Канал / источник"),
        safe(&repo.channel_or_source),
    );
    if let Some(a) = &repo.account {
        details.push(lang.tr("Account", "Аккаунт"), safe(a));
    }
    if let Some(depth) = repo.depth {
        details.push(lang.tr("History depth", "Глубина истории"), depth);
    }
    if let Some(id) = &repo.repo_id {
        details.push(lang.tr("Repository ID", "ID репозитория"), safe(id));
    }
    details.push(
        lang.tr("Actions", "Действия"),
        lang.tr(
            "[C] Cache & Restore · [s] ↗ Share · Esc Close",
            "[C] Кэш и восстановление · [s] ↗ Поделиться · Esc Закрыть",
        ),
    );
    details.render(inner, buf, theme);
}
