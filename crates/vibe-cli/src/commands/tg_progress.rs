//! Translate typed Spot phases at the terminal boundary; secrets cannot enter the event vocabulary.
use super::tg_i18n::{UiLang, current_lang};
use crate::{
    cli::{TgArgs, TgSpotSubcommand as S, TgSubcommand as T},
    command_progress::CommandPolicy,
    output::Context,
};
use std::{
    cell::RefCell,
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
fn label(l: UiLang, p: Phase) -> String {
    match p {
        Phase::Daemon => l
            .tr(
                "Connecting to Telegram daemon",
                "Подключение к демону Telegram",
            )
            .into(),
        Phase::Direct => l
            .tr("Direct Telegram transport", "Прямой транспорт Telegram")
            .into(),
        Phase::Resolve => l
            .tr("Resolving Telegram chat", "Поиск чата Telegram")
            .into(),
        Phase::DialogScan(n) => format!(
            "{} · {n}",
            l.tr(
                "Scanning Telegram dialogs",
                "Поиск чата в диалогах Telegram"
            )
        ),
        Phase::CacheHit => l.tr("Peer cache hit", "Чат найден в кэше").into(),
        Phase::Message => l
            .tr("Fetching Telegram message", "Чтение сообщения Telegram")
            .into(),
        Phase::Download => l
            .tr(
                "Downloading Telegram document",
                "Загрузка документа из Telegram",
            )
            .into(),
        Phase::DocumentBytes(n) => format!(
            "{}: {n}",
            l.tr("Document bytes", "Размер документа в байтах")
        ),
        Phase::Access => l
            .tr("Verifying access descriptor", "Проверка файла доступа")
            .into(),
        Phase::Index => l
            .tr(
                "Scanning Spot index and history",
                "Чтение индекса и истории Spot",
            )
            .into(),
        Phase::Part(n) => format!(
            "{} · {n}",
            l.tr(
                "Publishing package to Telegram",
                "Публикация пакета в Telegram"
            )
        ),
        Phase::Meta(n) => format!(
            "{} · {n}",
            l.tr("Updating Spot META", "Обновление META Spot")
        ),
        Phase::ChannelHandle => l
            .tr(
                "Assigning public channel handle",
                "Назначение публичного адреса канала",
            )
            .into(),
    }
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
            if p.verbose() && !verbose {
                return;
            }
            let l = *language.get_or_init(current_lang);
            let text = label(l, p);
            if let Ok(mut step) = t.lock() {
                if p.verbose() {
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
        S::List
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
