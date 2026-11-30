use crate::commands::tg_i18n::UiLang;
use ratatui_crossterm::crossterm::event::KeyCode;
use std::collections::BTreeMap;

#[derive(Clone, Default)]
pub(in crate::commands::workspace_tui) struct ActionTarget {
    pub repo: String,
    pub coordinate: Option<String>,
    pub peer_id: Option<String>,
    pub is_spot: bool,
    pub is_git: bool,
    pub enabled: bool,
    pub has_project: bool,
    pub scope: String,
}
#[derive(Clone)]
pub(in crate::commands::workspace_tui) struct ActionValues {
    pub target: ActionTarget,
    pub values: BTreeMap<String, String>,
}
macro_rules! actions {
    ($( $name:ident => ($en:literal, $ru:literal, $key:expr) ),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub(in crate::commands::workspace_tui) enum ActionKind { $( $name ),+ }
        #[derive(Clone)]
        pub(in crate::commands::workspace_tui) enum PendingAction { $( $name(ActionValues) ),+ }
        impl PendingAction {
            pub fn preferred_alias(&self) -> Option<String> {
                let (kind, data) = self.parts();
                if matches!(kind, ActionKind::CreateSpot | ActionKind::Add | ActionKind::Import) {
                    data.values.get("alias").filter(|s| !s.is_empty()).cloned()
                } else { (!data.target.repo.is_empty()).then(|| data.target.repo.clone()) }
            }
            pub(super) fn parts(&self) -> (ActionKind, &ActionValues) {
                match self { $( Self::$name(v) => (ActionKind::$name, v) ),+ }
            }
        }
        impl ActionKind {
            pub const ALL: [Self; 19] = [$( Self::$name ),+];
            pub fn pending(self, target: ActionTarget, values: BTreeMap<String, String>) -> PendingAction {
                let v = ActionValues { target, values };
                match self { $( Self::$name => PendingAction::$name(v) ),+ }
            }
            pub fn label(self, lang: UiLang) -> &'static str { match self { $( Self::$name => lang.tr($en, $ru) ),+ } }
            pub fn shortcut(self) -> KeyCode { match self { $( Self::$name => $key ),+ } }
        }
    };
}
actions! {
    CreateSpot => ("Create Spot repository", "Создать Spot-репозиторий", KeyCode::Char('c')),
    Add => ("Add repository", "Добавить репозиторий", KeyCode::Char('+')),
    Import => ("Import Spot access", "Импортировать доступ Spot", KeyCode::Char('i')),
    InfoAndLink => ("Repository info and link", "Сведения и ссылка подключения", KeyCode::Char('l')),
    EditSettings => ("Edit Spot settings", "Настройки Spot-репозитория", KeyCode::Char('e')),
    Toggle => ("Enable / disable locally", "Включить / отключить локально", KeyCode::Char(' ')),
    Recover => ("Recover Spot index", "Восстановить индекс META", KeyCode::Char('R')),
    Gc => ("Prune orphaned posts", "Очистить лишние посты", KeyCode::Char('g')),
    Export => ("Export Spot access", "Экспортировать доступ", KeyCode::Char('x')),
    Sync => ("Sync Git registries", "Синхронизировать Git-реестры", KeyCode::Char('S')),
    Forget => ("Forget repository", "Удалить из конфигурации", KeyCode::Char('d')),
    DeleteRemote => ("Delete remote channel", "Удалить канал в Telegram", KeyCode::Char('D')),
    Install => ("Install package", "Установить пакет", KeyCode::Char('I')),
    Publish => ("Publish package", "Опубликовать пакет", KeyCode::Char('p')),
    Share => ("Share archive", "Отправить архив", KeyCode::Char('s')),
    EditCaption => ("Edit post caption", "Изменить подпись поста", KeyCode::Char('E')),
    UpdateMeta => ("Update META", "Обновить META", KeyCode::Char('u')),
    RemoveVersion => ("Remove version", "Удалить версию", KeyCode::Delete),
    DeleteMessages => ("Delete package messages", "Удалить сообщения пакета", KeyCode::Char('X')),
}
impl ActionKind {
    pub fn available(self, t: &ActionTarget) -> bool {
        let managed = t.is_spot && matches!(t.scope.as_str(), "global" | "user");
        match self {
            Self::DeleteRemote => managed && t.peer_id.as_ref().is_some_and(|s| !s.is_empty()),
            Self::CreateSpot | Self::Add | Self::Import | Self::Share => true,
            Self::Sync => t.is_git,
            Self::Forget => !t.repo.is_empty() && (!t.is_spot || managed),
            Self::Install => t.coordinate.is_some(),
            Self::EditCaption | Self::UpdateMeta | Self::RemoveVersion | Self::DeleteMessages => {
                managed && t.coordinate.is_some()
            }
            _ => managed,
        }
    }
}
