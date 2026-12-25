use vibe_tui_kit::UiLang;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LaunchAction {
    NewWindow,
    NewDesktop,
    GridSlot,
    Floating,
    WithArguments,
    Favorite(bool),
    Hide,
    OpenFiles,
}

impl LaunchAction {
    pub fn choices(pinned: bool) -> [Self; 8] {
        use LaunchAction::*;
        [
            NewWindow,
            NewDesktop,
            GridSlot,
            Floating,
            WithArguments,
            Favorite(!pinned),
            Hide,
            OpenFiles,
        ]
    }

    pub fn label(self, l: UiLang) -> &'static str {
        use LaunchAction::*;
        match self {
            NewWindow => l.tr("Open in new window", "Открыть в новом окне"),
            NewDesktop => l.tr("Open on new desktop", "Открыть на новом столе"),
            GridSlot => l.tr("Open in grid slot", "В слот сетки…"),
            Floating => l.tr("Open floating", "Открыть плавающим окном"),
            WithArguments => l.tr("Open with arguments", "С аргументами…"),
            Favorite(true) => l.tr("Pin to favorites", "Закрепить"),
            Favorite(false) => l.tr("Unpin from favorites", "Убрать из избранного"),
            Hide => l.tr("Hide from launch", "Скрыть из запуска"),
            OpenFiles => l.tr("Show files", "Показать файлы"),
        }
    }
}
