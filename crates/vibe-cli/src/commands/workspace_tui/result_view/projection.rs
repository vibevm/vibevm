use super::{GcApproval, ResultKind, ResultView, StatusState, safety};
use crate::commands::tree::tui::ui::format_bytes;
use serde_json::Value;

fn find(payloads: &[Value], key: &str) -> Option<Value> {
    payloads
        .iter()
        .rev()
        .find(|p| p.get(key).is_some())
        .cloned()
}
fn row(view: &mut ResultView, en: &str, ru: &str, value: impl Into<String>) {
    view.rows.push((view.lang.tr(en, ru).into(), value.into()));
}
fn text(view: &mut ResultView, p: &Value, key: &str, en: &str, ru: &str) {
    if let Some(value) = p[key].as_str() {
        row(view, en, ru, safety::safe_text(value));
    }
}
fn number(view: &mut ResultView, p: &Value, key: &str, en: &str, ru: &str) {
    if let Some(value) = p[key].as_u64() {
        row(view, en, ru, value.to_string());
    }
}
fn boolean(view: &mut ResultView, p: &Value, key: &str, en: &str, ru: &str) {
    if let Some(value) = p[key].as_bool() {
        row(
            view,
            en,
            ru,
            if value {
                view.lang.tr("Yes", "Да")
            } else {
                view.lang.tr("No", "Нет")
            },
        );
    }
}
fn links(view: &mut ResultView, p: &Value) {
    for (key, en, ru) in [
        ("public_url", "Public link", "Публичная ссылка"),
        ("share_url", "Share link", "Ссылка на сообщение"),
    ] {
        if let Some(link) = p[key].as_str().and_then(safety::public_url) {
            row(view, en, ru, &link);
            if key == "share_url"
                && let Some(social) = vibe_registry::spot::format_social_telegram_url(&link)
            {
                row(view, "Social link", "Текстовая ссылка", &social);
                if view.kind == ResultKind::Share {
                    row(
                        view,
                        "Install command",
                        "Команда установки",
                        format!("vibe install {social}"),
                    );
                }
            }
        }
    }
}
fn mode(view: &mut ResultView, p: &Value) {
    view.badge = match p["mode"].as_str() {
        Some("raw") => Some("spot:raw".into()),
        Some("plain") => Some("spot:plain".into()),
        Some("encrypted") => Some("spot:enc".into()),
        _ => None,
    };
}

pub(super) fn populate(view: &mut ResultView, payloads: &[Value]) {
    if payloads
        .iter()
        .any(|p| p.get("error").is_some_and(|e| !e.is_null()) || p["ok"] == false)
    {
        view.mark_error();
        return;
    }
    match view.kind {
        ResultKind::InfoAndLink => info(view, payloads),
        ResultKind::Warm | ResultKind::CachePrune | ResultKind::Restore => {
            if let Some(p) = payloads.last() {
                for (key, en, ru) in [
                    ("new_alias", "New repository", "Новый репозиторий"),
                    ("target_account", "Account", "Аккаунт"),
                ] {
                    text(view, p, key, en, ru);
                }
                for (key, en, ru) in [
                    ("removed_files", "Files removed", "Удалено файлов"),
                    ("freed_bytes", "Bytes freed", "Освобождено байт"),
                    (
                        "restored_count",
                        "Packages restored",
                        "Восстановлено пакетов",
                    ),
                    ("meta_generation", "META generation", "Поколение META"),
                    ("cached_packages", "Cached packages", "Пакетов в кэше"),
                ] {
                    number(view, p, key, en, ru);
                }
                if let Some(missing) = p["skipped_missing"].as_array() {
                    row(
                        view,
                        "Skipped missing",
                        "Пропущено отсутствующих",
                        missing.len().to_string(),
                    );
                }
            }
        }
        ResultKind::Copy => {
            if let Some(p) = find(payloads, "copied") {
                text(view, &p, "source", "Source", "Источник");
                text(view, &p, "target", "Destination", "Назначение");
                for (key, en, ru) in [
                    ("copied", "Copied", "Скопировано"),
                    ("skipped", "Skipped", "Пропущено"),
                    ("failed", "Failed", "Ошибок"),
                    (
                        "deleted_old_msg_ids",
                        "Old messages removed",
                        "Удалено старых сообщений",
                    ),
                ] {
                    if let Some(items) = p[key].as_array() {
                        row(view, en, ru, items.len().to_string());
                    }
                }
                number(
                    view,
                    &p,
                    "meta_generation",
                    "META generation",
                    "Поколение META",
                );
            }
        }
        ResultKind::Gc => gc(view, payloads),
        ResultKind::TgStatus => status(view, payloads),
        ResultKind::Publish => {
            if let Some(p) = find(payloads, "pub_id") {
                for (key, en, ru) in [
                    ("repo", "Repository", "Репозиторий"),
                    ("group", "Group", "Группа"),
                    ("name", "Package", "Пакет"),
                    ("version", "Version", "Версия"),
                ] {
                    text(view, &p, key, en, ru);
                }
                number(view, &p, "parts", "Parts", "Части");
                number(view, &p, "meta_msg_id", "META message", "Сообщение META");
                number(
                    view,
                    &p,
                    "meta_generation",
                    "META generation",
                    "Поколение META",
                );
                if p.get("old_delete_error").is_some_and(|e| !e.is_null()) {
                    row(
                        view,
                        "Cleanup",
                        "Очистка",
                        view.lang.tr(
                            "Old posts could not be deleted",
                            "Не удалось удалить старые посты",
                        ),
                    );
                }
            }
        }
        ResultKind::Share => {
            if let Some(p) = find(payloads, "message_id") {
                text(view, &p, "package", "Package", "Пакет");
                number(view, &p, "message_id", "Message", "Сообщение");
                links(view, &p);
            }
        }
        ResultKind::ExportAccess => {
            if let Some(p) = find(payloads, "exported") {
                text(view, &p, "registry", "Repository", "Репозиторий");
                boolean(view, &p, "exported", "File written", "Файл записан");
                links(view, &p);
            }
        }
        ResultKind::CreateSpot => {
            if let Some(p) = find(payloads, "peer_kind") {
                text(view, &p, "name", "Repository", "Репозиторий");
                if p["exported_access_path"].is_string() {
                    row(
                        view,
                        "Access file",
                        "Файл доступа",
                        view.lang
                            .tr("Written (path hidden)", "Записан (путь скрыт)"),
                    );
                }
            }
        }
        ResultKind::Install => install(view, payloads),
        ResultKind::Deploy => deploy(view, payloads),
    }
}

fn deploy(view: &mut ResultView, payloads: &[Value]) {
    let Some(document) = find(payloads, "deploy_summary") else {
        return;
    };
    let summary = &document["deploy_summary"];
    boolean(view, summary, "complete", "Complete", "Завершено");
    number(
        view,
        summary,
        "packages",
        "Staged packages",
        "Выбранные пакеты",
    );
    number(view, summary, "targets", "Targets", "Назначения");
    number(
        view,
        summary,
        "meta_updates_planned",
        "Planned META updates",
        "Плановые обновления META",
    );
    if let Some(operations) = summary["operations"].as_array() {
        for operation in operations {
            text(view, operation, "target", "Target", "Назначение");
            // Status is a closed local vocabulary, never raw backend error text.
            let status = match operation["status"].as_str() {
                Some("published") => view.lang.tr("Published", "Опубликовано"),
                Some("not_started") => view.lang.tr("Not started", "Не запускалось"),
                _ => view.lang.tr(
                    "Partial or unknown; inspect before retrying",
                    "Частично или неизвестно; проверьте перед повтором",
                ),
            };
            row(view, "Status", "Статус", status);
            number(view, operation, "succeeded", "Published", "Опубликовано");
            number(view, operation, "failed", "Failed", "Ошибки");
            number(
                view,
                operation,
                "cleanup_warnings",
                "Cleanup warnings",
                "Предупреждения очистки",
            );
            if let Some(packages) = operation["packages"].as_array() {
                for package in packages {
                    text(view, package, "coordinate", "Package", "Пакет");
                    text(view, package, "version", "Version", "Версия");
                }
            }
        }
    }
    row(
        view,
        "Automatic retry",
        "Автоматический повтор",
        view.lang.tr("Disabled", "Выключен"),
    );
}

fn info(view: &mut ResultView, payloads: &[Value]) {
    if let Some(p) = find(payloads, "package_count") {
        mode(view, &p);
        for (key, en, ru) in [
            ("repo", "Repository", "Репозиторий"),
            ("channel", "Channel", "Канал"),
            ("account", "Account", "Аккаунт"),
        ] {
            text(view, &p, key, en, ru);
        }
        if let Some(enabled) = p["enabled"].as_bool() {
            view.status = Some((
                if enabled {
                    view.lang.tr("Enabled", "Включён")
                } else {
                    view.lang.tr("Disabled", "Отключён")
                }
                .into(),
                if enabled {
                    StatusState::Active
                } else {
                    StatusState::Inactive
                },
            ));
        }
        for (key, en, ru) in [
            ("depth", "Depth", "Глубина"),
            ("meta_generation", "META generation", "Поколение META"),
            ("package_count", "Packages", "Пакеты"),
        ] {
            number(view, &p, key, en, ru);
        }
        if let Some(bytes) = p["cache_bytes"].as_u64() {
            row(view, "Cache", "Кеш", format_bytes(bytes, view.lang));
        }
    }
    if let Some(p) = find(payloads, "share_command") {
        mode(view, &p);
        links(view, &p);
        // Never trust a CLI-provided shell command: reconstruct from strict public fields.
        if let Some(repo) = p["repo"].as_str().filter(|s| safety::alias(s)) {
            if p["mode"] == "encrypted" {
                row(
                    view,
                    "Share command",
                    "Команда подключения",
                    format!("vibe registry spot export-access {repo} access.zip --zip"),
                );
            } else if let Some(url) = p["public_url"].as_str().and_then(safety::public_url) {
                let raw = if p["mode"] == "raw" { " --raw" } else { "" };
                row(
                    view,
                    "Share command",
                    "Команда подключения",
                    format!("vibe registry spot add {repo} {url}{raw}"),
                );
            }
        }
    }
}

fn gc(view: &mut ResultView, payloads: &[Value]) {
    let Some(p) = find(payloads, "orphans") else {
        return;
    };
    let (Some(repo), Some(generation), Some(orphans), Some(dry_run), Some(deleted)) = (
        p["repo"].as_str(),
        p["meta_generation"].as_u64(),
        p["orphans"].as_array(),
        p["dry_run"].as_bool(),
        p["deleted_msg_ids"].as_array(),
    ) else {
        return;
    };
    let mut ids = Vec::new();
    for orphan in orphans {
        let Some(id) = orphan["msg_id"].as_u64().filter(|n| *n > 0) else {
            return;
        };
        let reason = match orphan["kind"].as_str() {
            Some("old_meta") => view.lang.tr("Old META", "Старый META"),
            Some("orphaned_package") => view.lang.tr("Orphaned package", "Лишний пакет"),
            _ => return,
        };
        if ids.contains(&id) {
            return;
        }
        ids.push(id);
        // Filename is intentionally omitted: it is not ownership evidence or safe text.
        row(view, "Message", "Сообщение", format!("#{id} — {reason}"));
    }
    row(view, "Repository", "Репозиторий", safety::safe_text(repo));
    row(
        view,
        "META generation",
        "Поколение META",
        generation.to_string(),
    );
    row(view, "Orphans", "Лишние посты", ids.len().to_string());
    row(view, "Deleted", "Удалено", deleted.len().to_string());
    view.badge = Some(
        if dry_run {
            view.lang.tr(
                "Preview; nothing deleted",
                "Предпросмотр; ничего не удалено",
            )
        } else {
            view.lang.tr("Prune complete", "Удаление завершено")
        }
        .into(),
    );
    if dry_run
        && deleted.is_empty()
        && !ids.is_empty()
        && safety::alias(repo)
        && let Some(fingerprint) = p["plan_fingerprint"].as_str().filter(|s| {
            s.len() == 64
                && s.bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        })
    {
        view.gc = Some(GcApproval {
            repo: repo.into(),
            expected_plan: fingerprint.into(),
            meta_generation: generation,
            orphan_msg_ids: ids,
        });
    }
}

fn status(view: &mut ResultView, payloads: &[Value]) {
    if let Some(p) = find(payloads, "live_state") {
        text(view, &p, "alias", "Account", "Аккаунт");
        // Externally tagged enum: Active contains identity; Unreachable contains arbitrary errors.
        let (en, ru, state) = if p["live_state"].get("Active").is_some() {
            ("Active", "Активен", StatusState::Active)
        } else if p["live_state"] == "Revoked" {
            ("Revoked", "Отозвана", StatusState::Danger)
        } else if p["live_state"] == "Offline" {
            ("Offline", "Без сети", StatusState::Warning)
        } else if p["live_state"].get("Unreachable").is_some() {
            ("Unreachable", "Недоступен", StatusState::Warning)
        } else {
            ("Not checked", "Не проверено", StatusState::Info)
        };
        view.status = Some((view.lang.tr(en, ru).into(), state));
        row(view, "Live check", "Проверка сессии", view.lang.tr(en, ru));
        let protection = match p["protection"].as_str() {
            Some("os_keyring") => view.lang.tr("OS keyring", "Хранилище ОС"),
            Some("file_only") => view.lang.tr("Local file", "Локальный файл"),
            _ => view.lang.tr("Unknown", "Неизвестно"),
        };
        row(view, "Protection", "Защита", protection);
        boolean(
            view,
            &p,
            "write_pin_enabled",
            "Write PIN enabled",
            "PIN записи включён",
        );
        // Optional list payload can supply default state; status alone does not provide it.
        if let Some(list) = find(payloads, "accounts")
            && let Some(accounts) = list["accounts"].as_array()
            && let Some(account) = accounts
                .iter()
                .find(|a| a["account_id"] == p["account_id"] && a["account_id"].is_string())
        {
            boolean(
                view,
                account,
                "session_present",
                "Local session",
                "Локальная сессия",
            );
            boolean(
                view,
                account,
                "is_default",
                "Default account",
                "Аккаунт по умолчанию",
            );
        }
    }
    if let Some(p) = find(payloads, "running") {
        boolean(view, &p, "running", "Daemon running", "Демон запущен");
    }
}

fn install(view: &mut ResultView, payloads: &[Value]) {
    let Some(p) = payloads.iter().rev().find(|p| p["command"] == "install") else {
        return;
    };
    if p["ok"] != true {
        view.mark_error();
        return;
    }
    text(view, p, "project", "Project", "Проект");
    boolean(view, p, "complete", "Complete", "Завершено");
    boolean(view, p, "unchanged", "Unchanged", "Без изменений");
    for (key, en, ru) in [
        ("materialised", "Installed target", "Установленный путь"),
        ("skipped", "Already installed", "Уже установлен"),
    ] {
        if let Some(paths) = p[key].as_array() {
            for path in paths.iter().filter_map(Value::as_str) {
                row(view, en, ru, safety::safe_text(path));
            }
        }
    }
    if p.get("delegation").is_some_and(|v| !v.is_null()) {
        view.badge = Some(
            view.lang
                .tr("Awaiting continuation", "Ожидает продолжения")
                .into(),
        );
    }
}
