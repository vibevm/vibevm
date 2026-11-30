use ratatui_core::{buffer::Buffer, layout::Rect, text::Line};

use super::{ReposState, safe};
use crate::commands::{
    tg_i18n::UiLang,
    tree::tui::{
        theme::Theme,
        ui::{Card, Window},
    },
};

pub(super) fn draw(state: &ReposState, area: Rect, buf: &mut Buffer, theme: &Theme, lang: UiLang) {
    let (Some(repo), Some(package)) = (
        state.selected_repo(),
        state
            .visible_packages()
            .get(state.package_selection)
            .copied(),
    ) else {
        return;
    };
    let inner = Window::centered(
        area,
        buf,
        Line::styled(
            lang.tr(" Package details ", " Сведения о пакете "),
            theme.title(),
        ),
        area.width.min(76),
        area.height.min(16),
        theme,
    );
    let mut card = Card::new(Line::styled(
        lang.tr(" Details ", " Подробности "),
        theme.title(),
    ));
    card.push(
        lang.tr("Package", "Пакет"),
        format!("{}/{}", safe(&package.group), safe(&package.name)),
    );
    card.push(lang.tr("Version", "Версия"), safe(&package.version));
    card.push(lang.tr("Kind", "Тип"), safe(&package.kind));
    card.push(lang.tr("Repository", "Репозиторий"), safe(&package.repo));
    card.push(
        lang.tr("Channel/Source", "Канал/источник"),
        safe(&repo.channel_or_source),
    );
    card.push(
        "SHA-256",
        package
            .content_sha256
            .as_deref()
            .map(safe)
            .unwrap_or_else(|| "—".to_owned()),
    );
    card.push(
        lang.tr("Description", "Описание"),
        safe(&package.description),
    );
    card.push(lang.tr("Scope", "Область"), safe(&repo.source_scope));
    if let Some(account) = &repo.account {
        card.push(lang.tr("Account", "Аккаунт"), safe(account));
    }
    if let Some(depth) = repo.depth {
        card.push(lang.tr("Depth", "Глубина"), depth);
    }
    if let Some(id) = &repo.repo_id {
        card.push(lang.tr("Repository ID", "ID репозитория"), safe(id));
    }
    card.push(lang.tr("Close", "Закрыть"), "Esc / Enter");
    card.render(
        super::preview::body(inner, Some(super::preview::Source::Package(package))),
        buf,
        theme,
    );
}
