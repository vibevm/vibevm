use super::actions::{ActionKind, ActionTarget};
use crate::commands::tg_i18n::UiLang;

pub(super) enum FieldKind {
    Text {
        value: String,
        required: bool,
        secret: bool,
    },
    Toggle(bool),
    Message,
    Choice {
        options: Vec<(String, String)>,
        index: usize,
    },
}

pub(super) struct Field {
    pub id: &'static str,
    pub label: String,
    pub kind: FieldKind,
}

impl Field {
    fn text(id: &'static str, label: &str, required: bool, secret: bool, default: &str) -> Self {
        Self {
            id,
            label: label.to_owned(),
            kind: FieldKind::Text {
                value: default.to_owned(),
                required,
                secret,
            },
        }
    }
    fn toggle(id: &'static str, label: &str) -> Self {
        Self {
            id,
            label: label.to_owned(),
            kind: FieldKind::Toggle(false),
        }
    }
    fn choice(id: &'static str, label: &str, options: &[(&str, &str)]) -> Self {
        Self {
            id,
            label: label.to_owned(),
            kind: FieldKind::Choice {
                options: options
                    .iter()
                    .map(|(value, name)| ((*value).to_owned(), (*name).to_owned()))
                    .collect(),
                index: 0,
            },
        }
    }
    pub fn value(&self) -> String {
        match &self.kind {
            FieldKind::Text { value, .. } => value.clone(),
            FieldKind::Toggle(value) => value.to_string(),
            FieldKind::Message => String::new(),
            FieldKind::Choice { options, index } => {
                options.get(*index).map(|v| v.0.clone()).unwrap_or_default()
            }
        }
    }
}

pub(super) fn fields(kind: ActionKind, target: &ActionTarget, lang: UiLang) -> Vec<Field> {
    let mut f = Vec::new();
    macro_rules! text {
        ($id:literal, $en:literal, $ru:literal, $required:expr, $secret:expr, $default:expr) => {
            f.push(Field::text(
                $id,
                lang.tr($en, $ru),
                $required,
                $secret,
                $default,
            ))
        };
    }
    macro_rules! toggle {
        ($id:literal, $en:literal, $ru:literal) => {
            f.push(Field::toggle($id, lang.tr($en, $ru)))
        };
    }
    macro_rules! choice {
        ($id:literal, $en:literal, $ru:literal, $options:expr) => {
            f.push(Field::choice($id, lang.tr($en, $ru), $options))
        };
    }
    match kind {
        ActionKind::CreateSpot => {
            text!("alias", "Alias", "Псевдоним", true, false, "");
            text!("title", "Channel title", "Название канала", true, false, "");
            choice!(
                "mode",
                "Mode",
                "Режим",
                &[
                    ("raw", "Raw"),
                    ("plain", "Plain"),
                    ("encrypted", lang.tr("Encrypted", "Шифрованный"))
                ]
            );
            choice!(
                "kind",
                "Chat kind",
                "Тип чата",
                &[
                    (
                        "private-channel",
                        lang.tr("Private channel", "Закрытый канал")
                    ),
                    (
                        "public-channel",
                        lang.tr("Public channel", "Публичный канал")
                    ),
                    ("supergroup", lang.tr("Supergroup", "Супергруппа"))
                ]
            );
            text!(
                "handle",
                "Public @handle",
                "Публичный @адрес",
                false,
                false,
                ""
            );
            choice!(
                "data_transport",
                "Data transport",
                "Транспорт данных",
                &[
                    ("telegram", "Telegram"),
                    ("torrent", lang.tr("BitTorrent", "Торрент"))
                ]
            );
            text!(
                "tracker",
                "Tracker URL (optional)",
                "URL трекера (необязательно)",
                false,
                true,
                ""
            );
            text!("about", "Description", "Описание", false, false, "");
            text!("account", "Account", "Аккаунт", false, false, "");
            text!(
                "export_access",
                "Export access path",
                "Путь экспорта доступа",
                false,
                true,
                ""
            );
        }
        ActionKind::Add => {
            choice!(
                "kind",
                "Kind",
                "Тип",
                &[
                    ("spot-raw", "Spot raw"),
                    ("spot-plain", "Spot plain"),
                    ("git", "Git"),
                    ("local", lang.tr("Local directory", "Локальный каталог"))
                ]
            );
            text!("alias", "Alias", "Псевдоним", true, false, "");
            text!(
                "url",
                "URL / chat link / path",
                "URL / ссылка / путь",
                true,
                true,
                ""
            );
            text!("account", "Account", "Аккаунт", false, false, "");
        }
        ActionKind::Import => {
            text!("alias", "Alias", "Псевдоним", true, false, "");
            text!(
                "access_file",
                "Access file or message link",
                "Файл доступа или ссылка",
                true,
                true,
                ""
            );
            text!("account", "Account", "Аккаунт", false, false, "");
        }
        ActionKind::EditSettings => {
            text!("title", "Title", "Название", false, false, "");
            text!("about", "Description", "Описание", false, false, "");
            text!(
                "depth",
                "History depth",
                "Глубина истории",
                false,
                false,
                ""
            );
            text!("account", "Account", "Аккаунт", false, false, "");
        }
        ActionKind::Export => {
            choice!(
                "destination",
                "Destination",
                "Назначение",
                &[
                    ("file", lang.tr("Save to file", "Сохранить в файл")),
                    ("chat", lang.tr("Post to chat", "Отправить в чат"))
                ]
            );
            text!("path", "Output path", "Путь файла", false, true, "");
            text!(
                "post",
                "Destination chat URL",
                "Ссылка на чат",
                false,
                true,
                ""
            );
            toggle!("zip", "ZIP format", "Формат ZIP");
            f.push(Field {
                id: "message_source",
                label: lang.tr("Message", "Сообщение").into(),
                kind: FieldKind::Message,
            });
        }
        ActionKind::Publish | ActionKind::Share => {
            text!(
                "package_dir",
                "Package directory",
                "Каталог пакета",
                true,
                false,
                "."
            );
            if matches!(kind, ActionKind::Share) {
                text!(
                    "post",
                    "Destination chat URL",
                    "Ссылка на чат",
                    true,
                    true,
                    ""
                );
            }
            if matches!(kind, ActionKind::Publish) {
                toggle!("replace", "Replace existing", "Заменить существующий");
                toggle!("delete_old", "Delete old posts", "Удалить старые сообщения");
                toggle!("new_meta", "New META post", "Новое сообщение META");
            }
            toggle!("zip", "ZIP format", "Формат ZIP");
            text!("filename", "Custom filename", "Имя файла", false, false, "");
            text!(
                "image",
                "Cover image path",
                "Путь к обложке",
                false,
                false,
                ""
            );
            f.push(Field {
                id: "message_source",
                label: lang.tr("Message", "Сообщение").into(),
                kind: FieldKind::Message,
            });
        }
        ActionKind::EditCaption => {
            f.push(Field {
                id: "message_source",
                label: lang.tr("Message", "Сообщение").into(),
                kind: FieldKind::Message,
            });
        }
        ActionKind::UpdateMeta => {
            text!("description", "Description", "Описание", false, false, "");
            text!(
                "image",
                "Cover image path",
                "Путь к обложке",
                false,
                false,
                ""
            );
            toggle!("new_meta", "New META post", "Новое сообщение META");
        }
        ActionKind::Install => {
            let mut options = vec![("global", lang.tr("Global (-g)", "Глобально (-g)"))];
            if target.has_project {
                options.push(("project", lang.tr("Project", "Проект")));
            }
            choice!(
                "target",
                "Install target (configured source priority)",
                "Место установки (по приоритету источников)",
                &options
            );
            toggle!("refresh", "Refresh same version", "Обновить ту же версию");
        }
        ActionKind::Forget
        | ActionKind::RemoveVersion
        | ActionKind::DeleteMessages
        | ActionKind::Gc
        | ActionKind::DeleteRemote => {}
        ActionKind::InfoAndLink | ActionKind::Toggle | ActionKind::Recover | ActionKind::Sync => {}
    }
    f
}
