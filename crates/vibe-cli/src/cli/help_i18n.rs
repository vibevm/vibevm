//! Translate clap metadata without translating the grammar or interpolating argv.
use crate::commands::tg_i18n::UiLang;
use clap::Command;
pub(super) fn localize(cmd: Command, lang: UiLang) -> Command {
    if lang == UiLang::En {
        return cmd;
    }
    cmd.mut_args(arg)
        .mut_subcommands(|sub| match sub.get_name() {
            "tg" | "lang" | "publish" => tree(sub, ""),
            "update" => sub.mut_arg("global", |a| a.help("Обновить глобальное приложение; без имени — все глобальные приложения (как -g --all)")),
            "registry" => sub
                .about("Управление реестрами и публикация пакетов")
                .mut_subcommands(|c| {
                    if matches!(c.get_name(), "spot" | "publish") {
                        tree(c, "registry")
                    } else {
                        c
                    }
                }),
            _ => sub,
        })
}
fn tree(mut c: Command, parent: &str) -> Command {
    let n = c.get_name().to_owned();
    let about = match (parent, n.as_str()) {
        (_, "lang") => {
            "Выбрать или показать язык CLI/TUI (<lang>: короткий алиас или локаль, например ru, en, ru_RU)"
        }
        (_, "tg") => "Управление учётными записями Telegram",
        ("tg", "spot") => "Совместимый алиас команды vibe registry spot",
        (_, "spot") => "Управление репозиториями и пакетами Spot в Telegram",
        (_, "default") => "Выбрать учётную запись Telegram по умолчанию",
        (_, "login") => "Подключить учётную запись Telegram",
        (_, "logout") => "Отозвать сеанс Telegram и удалить локальную запись",
        ("tg", "remove") => "Удалить локальную запись без отзыва сеанса",
        (_, "protect") => "Настроить PIN для операций записи",
        (_, "rename") => "Переименовать локальную учётную запись",
        (_, "status") => "Показать состояние",
        (_, "social-link") => "Преобразовать ссылку Telegram в текстовый формат",
        (_, "cache") => "Управлять локальным кэшем",
        (_, "clear") => "Очистить кэш истории",
        (_, "daemon") => "Управлять фоновым процессом Telegram",
        (_, "start") => "Запустить демон",
        (_, "stop") => "Остановить демон",
        (_, "stop-all") => "Остановить все зарегистрированные демоны",
        (_, "kill") => "Принудительно завершить демон",
        (_, "serve") => "Обслуживать локальные запросы",
        (_, "pkg") => "Работать с пакетами Spot",
        ("tg", "list") => "Показать учётные записи Telegram",
        ("spot", "list") => "Показать репозитории Spot",
        (_, "list") => "Показать версии пакетов",
        (_, "share") => "Отправить архив пакета в чат без изменения индекса",
        (_, "create") => "Создать репозиторий Spot в новом чате Telegram",
        (_, "init") => "Инициализировать репозиторий в существующем чате",
        (_, "add") => "Подключить открытый репозиторий по ссылке",
        (_, "import") => "Подключить репозиторий по файлу доступа",
        (_, "export-access") => "Записать или отправить файл доступа к репозиторию",
        (_, "set-depth") => "Изменить глубину просмотра истории",
        (_, "set-account") => "Выбрать учётную запись репозитория",
        (_, "set-meta") => "Изменить название или описание чата",
        (_, "recover") => "Восстановить указатель на индекс META",
        (_, "enable") => "Включить локальный репозиторий",
        (_, "local-disable") => "Отключить репозиторий локально",
        (_, "disable") => "Снять метку Spot, сохранив чат и сообщения",
        (_, "delete-remote") => "Удалить удалённый чат Telegram",
        (_, "forget") => "Убрать репозиторий из локальных настроек",
        (_, "publish") => "Опубликовать каталог пакета в реестре",
        (_, "install") => "Установить проверенную версию пакета",
        (_, "remove") => "Убрать версию из индекса без удаления сообщений",
        (_, "delete-messages") => "Удалить сообщения выбранной версии пакета",
        (_, "update-meta") => "Обновить описание или обложку пакета",
        ("spot", "info") => "Показать состояние репозитория и индекса META",
        ("spot", "link") => "Показать безопасную команду подключения",
        (_, "add-redirect") => "Добавить перенаправление на публикацию",
        _ => return c,
    };
    let examples = c
        .get_after_help()
        .map(|s| s.to_string().replacen("Examples:", "Примеры:", 1));
    let mut template = String::from("{about}\n\nИспользование: {usage}\n");
    if c.get_subcommands().any(|s| !s.is_hide_set()) {
        template.push_str("\nКоманды:\n{subcommands}\n")
    }
    if c.get_positionals().next().is_some() {
        template.push_str("\nАргументы:\n{positionals}\n")
    }
    template.push_str("\nПараметры:\n{options}\n{after-help}");
    c = c
        .about(about)
        .long_about(about)
        .help_template(template)
        .mut_args(arg);
    if let Some(ex) = examples {
        c = c.after_help(ex)
    }
    c.mut_subcommands(|sub| tree(sub, &n))
}
fn arg(a: clap::Arg) -> clap::Arg {
    let text = match a.get_id().as_str() {
        "lang" => "Код языка или локаль; без аргумента — список языков",
        "name" => "Локальное имя",
        "new" => "Новое имя",
        "old" => "Прежнее имя",
        "account" => "Имя учётной записи или её ID",
        "new_default" => "Новая учётная запись по умолчанию",
        "no_daemon" => "Не использовать демон (прямой доступ к Telegram — только чтение)",
        "qr" => "Войти по QR-коду",
        "phone" => "Войти по номеру телефона",
        "allow_file_session" => "Явно разрешить хранение сеанса без шифрования",
        "keyring" => "Требовать системное хранилище ключей",
        "check" => "Проверить сеанс через Telegram",
        "clear" => "Снять защиту PIN",
        "force" => "При необходимости завершить процесс принудительно",
        "yes" | "assume_yes" => "Подтвердить операцию без дополнительного вопроса",
        "confirm_peer" => "Точный ID чата для подтверждения удаления",
        "confirm_mode" => "Способ подтверждения записи",
        "settings_dir" => "Каталог настроек",
        "peer" => "Идентификатор чата",
        "group" => "Группа пакета",
        "repo" | "registry" => "Имя репозитория",
        "version" => "Версия пакета",
        "package_dir" | "source" => "Каталог публикуемого пакета",
        "dest_dir" => "Каталог назначения",
        "url" | "chat_link" => "Ссылка Telegram",
        "target_url" => "Ссылка на целевую публикацию",
        "post" => "Отправить файл в указанный чат",
        "filename" => "Имя документа в Telegram",
        "new_meta" => "Создать новое сообщение META вместо редактирования прежнего",
        "raw" => "Открытые архивы и индекс JSON, без шифрования",
        "zip" => "Упаковать файл доступа в ZIP (без шифрования)",
        "message" => "Подпись публикации в Markdown",
        "message_file" => "Прочитать Markdown из файла UTF-8 (до 64 КиБ)",
        "description" => "Текст описания",
        "image" | "cover" => "Изображение для обложки или миниатюры (PNG, JPEG, BMP, TIFF)",
        "title" => "Название чата",
        "about" => "Описание чата",
        "kind" => "Тип чата",
        "handle" | "username" => {
            "Публичный адрес канала (t.me/<handle>); без --kind выбирает public-channel"
        }
        "access_file" => "Файл доступа или ссылка на сообщение",
        "export_access" => "Записать файл доступа для владельца",
        "path" => "Путь к файлу или каталогу",
        "depth" => "Число сообщений истории (0 — вся история)",
        "op_id" => "Идентификатор операции для продолжения",
        "plain" => "Обычный режим без дополнительного оформления или шифрования",
        "repo_url" => "URL удалённого Git-репозитория",
        "dry_run" => "Показать план без публикации",
        "index_checkout" => "Путь к рабочей копии индекса",
        "push_index" => "Отправить изменения индекса",
        "replace" => "Заменить существующую публикацию",
        "json" => "Вывести результат в формате JSON",
        "verbose" => "Подробный вывод",
        "quiet" => "Только итог операции",
        "offline" => "Не обращаться к сети",
        "unattended" => "Не задавать интерактивных вопросов",
        "no_progress" => "Отключить показ хода операции",
        "progress_format" => "Формат сообщений о ходе операции",
        "stop_file" => "Файл для запроса остановки",
        "invoked_by" => "Источник вызова",
        "agent_mode" => "Режим запуска",
        "no_recommends" => "Не устанавливать рекомендуемые зависимости",
        "refresh"
            if a.get_help()
                .is_some_and(|h| h.to_string().contains("same-version")) =>
        {
            "Повторно получить изменённую версию пакета из зафиксированного источника и установить её"
        }
        "refresh" => "Обновить кэш",
        "remap" => "Переназначение источника",
        "accept_remap" => "Принять переназначение",
        "reject_remap" => "Отклонить переназначение",
        "help" => "Показать справку",
        _ => return a,
    };
    a.help(text).long_help(text)
}
