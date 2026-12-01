//! Translate typed Spot phases at the terminal boundary; secrets cannot enter the event vocabulary.
use super::tg_i18n::{UiLang, current_lang};
use crate::{
    cli::{TgArgs, TgSpotSubcommand as S, TgSubcommand as T},
    command_progress::CommandPolicy,
    output::Context,
};
use std::{
    cell::RefCell,
    path::Path,
    sync::{Arc, Mutex},
};
use vibe_core::progress::ProgressTask;
use vibe_registry::spot::progress::{self, Phase};
pub(crate) fn policy(a: &TgArgs) -> CommandPolicy {
    let network = match a.command.as_ref() {
        Some(T::Status { check, .. }) => *check,
        Some(T::Logout { .. } | T::Login { .. }) => true,
        Some(T::Spot(s)) => return spot_policy(&s.command),
        _ => false,
    };
    if network {
        CommandPolicy::ExistingRoot
    } else {
        CommandPolicy::FastMetadata
    }
}
fn with_chat(mut text: String, chat: Option<String>) -> String {
    if let Some(chat) = chat {
        text.push_str(" · ");
        text.push_str(&chat);
    }
    text
}
fn destination(l: UiLang, chat: Option<String>) -> String {
    match (l, chat) {
        (_, None) => "Telegram".into(),
        (UiLang::En, Some(c)) => format!("\"{c}\""),
        (UiLang::Ru, Some(c)) => format!("«{c}»"),
    }
}
fn byte_size(l: UiLang, bytes: u64) -> String {
    for (scale, en, ru) in [
        (1 << 30, "GiB", "ГиБ"),
        (1 << 20, "MiB", "МиБ"),
        (1 << 10, "KiB", "КиБ"),
    ] {
        if bytes >= scale {
            return format!("{:.1} {}", bytes as f64 / scale as f64, l.tr(en, ru));
        }
    }
    format!("{bytes} {}", l.tr("B", "Б"))
}
pub(crate) fn label(l: UiLang, p: Phase) -> String {
    match p {
        Phase::Daemon => l
            .tr(
                "Connecting to Telegram daemon",
                "Подключение к демону Telegram",
            )
            .into(),
        Phase::OpenRepo(repo) => match l {
            UiLang::En => format!("Opening repository \"{repo}\""),
            UiLang::Ru => format!("Открытие репозитория «{repo}»"),
        },
        Phase::ConnectedChat { repo, chat } => match (l, repo) {
            (UiLang::En, Some(r)) => format!("Telegram channel for \"{r}\": {chat}"),
            (UiLang::Ru, Some(r)) => format!("Канал Telegram для «{r}»: {chat}"),
            (UiLang::En, None) => format!("Telegram channel: {chat}"),
            (UiLang::Ru, None) => format!("Канал Telegram: {chat}"),
        },
        Phase::ReadIndex { repo, chat } => with_chat(
            match l {
                UiLang::En => format!("Reading repository index for \"{repo}\""),
                UiLang::Ru => format!("Чтение индекса репозитория «{repo}»"),
            },
            chat,
        ),
        Phase::BatchItem {
            index,
            total,
            package,
        } => {
            let package = package
                .split('/')
                .map(progress::safe_label)
                .collect::<Vec<_>>()
                .join("/");
            match l {
                UiLang::En => format!("Package {index}/{total}: {package}"),
                UiLang::Ru => format!("Пакет {index}/{total}: {package}"),
            }
        }
        Phase::BatchDelay {
            millis,
            next_index,
            total,
        } => match l {
            UiLang::En => format!("Waiting {millis} ms before package {next_index}/{total}"),
            UiLang::Ru => format!("Пауза {millis} мс перед пакетом {next_index}/{total}"),
        },
        Phase::PackPackage(pkg) => match l {
            UiLang::En => format!("Packing package {pkg}"),
            UiLang::Ru => format!("Упаковка пакета {pkg}"),
        },
        Phase::PrepareImage(file) => match l {
            UiLang::En => format!("Preparing image {file}"),
            UiLang::Ru => format!("Подготовка изображения {file}"),
        },
        Phase::FloodWait { seconds } => match l {
            UiLang::En => format!("Telegram rate limit: waiting {seconds}s…"),
            UiLang::Ru => format!("Ограничение Telegram: ожидание {seconds} с…"),
        },
        Phase::TransferProgress { filename, .. } => filename,
        Phase::UploadPackage {
            bytes,
            filename,
            chat,
            part,
            total,
        } => {
            let size = bytes
                .map(|b| format!(" ({})", byte_size(l, b)))
                .unwrap_or_default();
            let dest = destination(l, chat);
            let part = if total <= 1 {
                String::new()
            } else {
                format!(" ({} {part}/{total})", l.tr("part", "часть"))
            };
            match l {
                UiLang::En => format!("Uploading package {filename}{size}{part} to {dest}"),
                UiLang::Ru => format!("Отправка пакета {filename}{size}{part} в {dest}"),
            }
        }
        Phase::UpdateIndex {
            filename,
            generation,
            reuse,
        } => match (l, reuse) {
            (UiLang::En, true) => {
                format!("Updating index {filename} (generation {generation}, existing post)")
            }
            (UiLang::Ru, true) => {
                format!("Обновление индекса {filename} (поколение {generation}, в текущем посте)")
            }
            (UiLang::En, false) => {
                format!("Publishing index {filename} (generation {generation}, new post)")
            }
            (UiLang::Ru, false) => {
                format!("Публикация индекса {filename} (поколение {generation}, новым постом)")
            }
        },
        Phase::VerifyIndex(file) => match l {
            UiLang::En => format!("Verifying saved index {file}"),
            UiLang::Ru => format!("Проверка сохранённого индекса {file}"),
        },
        Phase::CreateChat(title) => match l {
            UiLang::En => format!("Creating Telegram chat \"{title}\""),
            UiLang::Ru => format!("Создание чата Telegram «{title}»"),
        },
        Phase::ChannelHandle(handle) => match l {
            UiLang::En => format!("Assigning public address @{handle}"),
            UiLang::Ru => format!("Назначение публичного адреса @{handle}"),
        },
        Phase::DownloadPackage(name) => match l {
            UiLang::En => format!("Downloading package {name} from Telegram"),
            UiLang::Ru => format!("Скачивание пакета {name} из Telegram"),
        },
        Phase::DownloadAccess => l
            .tr(
                "Downloading access file from Telegram",
                "Загрузка файла доступа из Telegram",
            )
            .into(),
        Phase::VerifyAccess => l
            .tr("Verifying access descriptor", "Проверка файла доступа")
            .into(),
        Phase::PostAccess { filename, chat } => {
            let dest = destination(l, chat);
            match l {
                UiLang::En => format!("Posting access file {filename} to {dest}"),
                UiLang::Ru => format!("Отправка файла доступа {filename} в {dest}"),
            }
        }
        Phase::ScanHistory { repo, chat } => with_chat(
            match l {
                UiLang::En => format!("Scanning package history for \"{repo}\""),
                UiLang::Ru => format!("Сканирование истории пакетов «{repo}»"),
            },
            chat,
        ),
        Phase::RecoverIndex { repo, chat } => with_chat(
            match l {
                UiLang::En => format!("Recovering index pointer for \"{repo}\""),
                UiLang::Ru => format!("Восстановление указателя индекса «{repo}»"),
            },
            chat,
        ),
        Phase::DialogScan(n) => format!(
            "{} · {n}",
            l.tr(
                "Scanning Telegram dialogs",
                "Поиск чата в диалогах Telegram"
            )
        ),
        Phase::Direct => l
            .tr("Direct Telegram transport", "Прямой транспорт Telegram")
            .into(),
        Phase::CacheHit => l
            .tr(
                "Chat found in local peer cache",
                "Чат найден в локальном кэше",
            )
            .into(),
        Phase::RpcResolve => l
            .tr("Resolving Telegram chat", "Запрос данных чата в Telegram")
            .into(),
        Phase::RpcGetMessage(id) => match l {
            UiLang::En => format!("Reading Telegram message #{id}"),
            UiLang::Ru => format!("Чтение сообщения Telegram #{id}"),
        },
        Phase::RpcDownloadDoc { bytes } => match l {
            UiLang::En => format!("Downloaded document ({bytes} B)"),
            UiLang::Ru => format!("Загружен документ ({bytes} Б)"),
        },
        Phase::RpcUploadDoc { filename, bytes } => match l {
            UiLang::En => format!("Uploaded {filename} ({bytes} B)"),
            UiLang::Ru => format!("Отправлен файл {filename} ({bytes} Б)"),
        },
        Phase::RpcEditDoc {
            msg_id,
            filename,
            bytes,
        } => match l {
            UiLang::En => format!("Replaced {filename} in message #{msg_id} ({bytes} B)"),
            UiLang::Ru => format!("Заменён файл {filename} в сообщении #{msg_id} ({bytes} Б)"),
        },
        Phase::RpcEditAbout => l
            .tr(
                "Updated chat description (index pointer)",
                "Обновлено описание чата (указатель индекса)",
            )
            .into(),
    }
}

pub(crate) fn safe_basename(path: &Path) -> String {
    progress::safe_basename(path)
}
thread_local! {static OUTPUT:RefCell<Option<Context>>=const{RefCell::new(None)};}
pub(crate) struct Active {
    _scope: Option<progress::Scope>,
    previous: Option<Context>,
    task: Arc<Mutex<Option<ProgressTask>>>,
}
impl Active {
    pub(crate) fn complete(&self, ok: bool) {
        if let Ok(mut state) = self.task.lock()
            && let Some(t) = state.take()
        {
            if ok { t.finish() } else { t.fail("Telegram") }
        }
    }
}
impl Drop for Active {
    fn drop(&mut self) {
        OUTPUT.with(|s| s.replace(self.previous.take()));
    }
}
pub(crate) fn input<T>(f: impl FnOnce() -> T) -> T {
    let ctx = OUTPUT.with(|s| s.borrow().clone());
    if let Some(c) = ctx {
        let previous = OUTPUT.with(|s| s.take());
        let _reset = Reset(previous);
        c.with_terminal_released(f)
    } else {
        f()
    }
}
pub(crate) fn install(ctx: &Context) -> Active {
    let task = Arc::new(Mutex::new(None::<ProgressTask>));
    let previous = OUTPUT.with(|s| s.replace(Some(ctx.clone())));
    let root = ctx.progress();
    let verbose = ctx.verbose_requested();
    let scope = if root.has_observer() {
        let t = task.clone();
        let language = std::sync::OnceLock::new();
        Some(progress::scope(Arc::new(move |p| {
            if let Phase::TransferProgress { done, total, .. } = p {
                if let Ok(mut step) = t.lock() {
                    step.get_or_insert_with(|| root.task("Telegram"))
                        .set_progress(done, (total > 0).then_some(total), "B");
                }
                return;
            }
            let is_verbose = p.verbose();
            if is_verbose && !verbose {
                return;
            }
            let is_dialog_scan = matches!(&p, Phase::DialogScan(_) | Phase::FloodWait { .. });
            let l = *language.get_or_init(current_lang);
            let text = label(l, p);
            if let Ok(mut step) = t.lock() {
                if is_verbose || is_dialog_scan {
                    step.get_or_insert_with(|| root.task("Telegram"))
                        .detail(text)
                } else {
                    if let Some(old) = step.take() {
                        old.finish()
                    }
                    *step = Some(root.task(text));
                }
            }
        })))
    } else {
        None
    };
    Active {
        _scope: scope,
        previous,
        task,
    }
}

struct Reset(Option<Context>);
impl Drop for Reset {
    fn drop(&mut self) {
        OUTPUT.with(|s| s.replace(self.0.take()));
    }
}

pub(crate) fn spot_policy(s: &S) -> CommandPolicy {
    if match s {
        S::Cache {
            command: crate::cli::SpotCacheCommand::Inspect | crate::cli::SpotCacheCommand::Prune(_),
        }
        | S::List
        | S::Browse { .. }
        | S::Link { .. }
        | S::Enable { .. }
        | S::LocalDisable { .. }
        | S::SetAccount { .. }
        | S::SetDepth { .. }
        | S::Forget { .. } => false,
        S::ExportAccess { post, .. } => post.is_some(),
        _ => true,
    } {
        CommandPolicy::ExistingRoot
    } else {
        CommandPolicy::FastMetadata
    }
}

/// Keep the recovery context of the original error while translating its retry advice.
pub(crate) fn flood_hint(error: anyhow::Error) -> anyhow::Error {
    use vibe_registry::spot::transport::TelegramError;
    // Transparent domain errors can forward Display without exposing their leaf as a source.
    let seconds = error.chain().find_map(|cause| {
        if let Some(TelegramError::FloodWait { seconds }) = cause.downcast_ref::<TelegramError>() {
            return Some(*seconds);
        }
        cause
            .to_string()
            .split_once("Telegram rate limit: retry after ")
            .and_then(|(_, s)| s.split_once("s (FLOOD_WAIT)"))
            .and_then(|(n, _)| n.parse::<u32>().ok())
    });
    match seconds {
        Some(n) if current_lang() == UiLang::Ru => {
            error.context(format!("Ограничение Telegram: повторите через {n} с"))
        }
        _ => error,
    }
}

#[cfg(test)]
mod transfer_tests {
    use super::*;
    use vibe_core::progress::{Progress, ProgressEvent, ProgressEventKind as K, ProgressObserver};
    #[derive(Default)]
    struct Events(Mutex<Vec<ProgressEvent>>);
    impl ProgressObserver for Events {
        fn observe(&self, event: ProgressEvent) {
            self.0.lock().unwrap().push(event);
        }
    }
    #[test]
    fn chunks_update_one_task() {
        let events = Arc::new(Events::default());
        let ctx = Context::from_flags(false, false, None, false, crate::cli::AgentModeArg::Auto)
            .with_machine_progress()
            .with_progress_scope(Progress::new(events.clone()));
        let active = install(&ctx);
        progress::emit(Phase::DownloadPackage("demo".into()));
        for done in [16, 32, 48] {
            progress::emit(Phase::TransferProgress {
                upload: false,
                filename: "demo".into(),
                done,
                total: 0,
            });
        }
        active.complete(true);
        let events = events.0.lock().unwrap();
        assert_eq!(
            events
                .iter()
                .filter(|e| matches!(e.kind, K::Started { .. }))
                .count(),
            1
        );
        assert_eq!(
            events
                .iter()
                .filter(|e| matches!(e.kind, K::Finished { .. }))
                .count(),
            1
        );
        assert_eq!(
            events
                .iter()
                .filter(|e| matches!(&e.kind,K::Progress{total:None,unit,..} if unit=="B"))
                .count(),
            3
        );
        assert_eq!(byte_size(UiLang::En, 14 * 1024), "14.0 KiB");
        assert_eq!(byte_size(UiLang::Ru, 1536 * 1024), "1.5 МиБ");
    }
}
