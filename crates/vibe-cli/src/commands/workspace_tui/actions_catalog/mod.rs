#![deny(unsafe_code)]
//! Workspace presentation and default bindings. Effects belong to the owning screen.
use super::{Screen, UiLang, WorkspaceApp};
use vibe_actions::{
    Action, ActionAddr, ActionScope, BUILTIN_DEFAULT_WEIGHT, BindingPolicy, Capability, Catalogue,
    Ctx, Enablement, InvokeOutcome, Keymap, MessageKey, Msg, Registry, SearchMeta, format_chord,
    parse_chord,
};
mod scopes;
pub use scopes::*;
mod context;
mod dispatch;
mod register_keymap;
#[cfg(test)]
mod register_keymap_tests;
pub(super) mod sync;
pub(in crate::commands::workspace_tui) mod terminal_check;
pub(super) mod user_keymap;
#[cfg(test)]
mod user_keymap_tests;
pub use context::WorkspaceActionCtx;
pub(super) use dispatch::{editor_action, editor_action_for};
pub(crate) use dispatch::{scope_chain_for, surface_keymap};

#[cfg(test)]
mod tests;

pub struct WorkspaceActionBundle {
    pub order: Vec<ActionAddr>,
    pub registry: Registry,
    pub keymap: Keymap,
    pub ru: Catalogue,
}

// Each row names one action, not one shortcut. A comma separates alternatives;
// spaces separate strokes of a chord.
macro_rules! rows {
 ($b:ident, $scope:ident, $group:literal; $($id:literal, $en:literal, $ru:literal, $keys:literal, $cap:ident;)*) => {
 $($b.add(&$scope, $group, $id, $en, $ru, $keys, Capability::$cap);)*
 };
}
mod dialogs;
mod diff;
mod editor_shell;
mod files;

// A comma immediately following a modifier separator is the key itself.
fn alternatives(mut keys: &str) -> impl Iterator<Item = &str> {
    std::iter::from_fn(move || {
        if keys.is_empty() {
            return None;
        }
        let end = keys
            .match_indices(',')
            .find(|(i, _)| !keys[..*i].ends_with('+') || keys[..*i].ends_with("++") || *i == 1)
            .map_or(keys.len(), |(i, _)| i);
        let (key, rest) = keys.split_at(end);
        keys = rest.strip_prefix(',').unwrap_or(rest);
        Some(key)
    })
}

mod git;
// Commit chooses the staging projection instead of list selection for each focus.
pub static SCOPE_COMMIT_STAGING: std::sync::LazyLock<ActionScope> =
    std::sync::LazyLock::new(|| {
        ActionScope::screen(
            "commit.staging",
            Msg::new(MessageKey::new("scope.commit.staging"), "Commit: staging"),
        )
    });
pub static SCOPE_COMMIT_DIFF_STAGING: std::sync::LazyLock<ActionScope> =
    std::sync::LazyLock::new(|| {
        ActionScope::screen(
            "commit.diff.staging",
            Msg::new(
                MessageKey::new("scope.commit.diff.staging"),
                "Commit: staging diff",
            ),
        )
    });
mod global;
mod packages;
mod source;
mod stage;
impl WorkspaceActionBundle {
    pub fn build() -> Self {
        let mut b = Self {
            order: Vec::new(),
            registry: Registry::new(),
            keymap: Keymap::new(),
            ru: Catalogue::new("ru"),
        };
        scopes::translate(&mut b.ru);
        b.ru.insert(SCOPE_COMMIT_STAGING.label.key().clone(), "Коммит: индекс");
        b.ru.insert(
            SCOPE_COMMIT_DIFF_STAGING.label.key().clone(),
            "Коммит: изменения индекса",
        );
        global::register(&mut b);
        stage::register(&mut b);
        source::register(&mut b);
        files::register(&mut b);
        editor_shell::register(&mut b);
        git::register(&mut b);
        diff::register(&mut b);
        packages::register(&mut b);
        dialogs::register(&mut b);
        b
    }
    #[allow(clippy::too_many_arguments)]
    fn add(
        &mut self,
        scope: &ActionScope,
        group: &str,
        id: &str,
        en: &'static str,
        ru: &'static str,
        keys: &str,
        cap: Capability,
    ) {
        let addr = ActionAddr::new(group, id).expect("valid built-in action address");
        let policy = match (group, id) {
            ("core", "quit" | "back" | "shortcuts" | "screen.settings" | "settings" | "search")
            | ("vibe.tree", "quit" | "confirm" | "up" | "down")
            | ("vibe.prefs", "quit" | "up" | "down" | "page.open") => BindingPolicy::Protected,
            ("vibe.markdown.editor", "link" | "strike")
            | ("vibe.editor", "copy" | "paste")
            | ("vibe.agents", "pane.find.next" | "pane.find.prev") => BindingPolicy::ReadOnly,
            ("vibe.files.viewer", "find") => BindingPolicy::Rebindable,
            ("vibe.files", _) if keys.starts_with("Ctrl+X ") => BindingPolicy::ReadOnly,
            _ if matches!(
                scope.id,
                "agents"
                    | "files"
                    | "commit"
                    | "commit.staging"
                    | "commit.diff.staging"
                    | "commit.tree_diff"
                    | "diff"
                    | "files.compare"
                    | "commit.diff"
                    | "commit.shelf"
                    | "commit.resolver"
                    | "log"
                    | "log.branches"
                    | "log.reset"
                    | "log.rebase"
                    | "branches"
                    | "branches.snapshot"
                    | "worktrees"
                    | "repos"
                    | "repos.menu"
                    | "repos.packages"
                    | "contributions"
                    | "network"
                    | "network.account"
                    | "network.spot"
                    | "network.torrent"
                    | "network.item"
                    | "editor.markdown"
                    | "editor.shell"
                    | "everywhere"
                    | "everywhere.worktree_tabs"
                    | "everywhere.project"
                    | "tree"
                    | "settings"
                    | "settings.keyboard"
                    | "editor.source"
            ) =>
            {
                BindingPolicy::Rebindable
            }
            _ => BindingPolicy::ReadOnly,
        };
        let synonyms = match (group, id) {
            ("core", "search") => "palette палитра поиск",
            ("core", "shortcuts") => "help hotkeys справка сочетания",
            ("core", "zen") => "workspace fullscreen полный экран полноэкранный",
            ("vibe.editor.shell", name) if name.starts_with("review.") => {
                "review hunk view base рецензирование пометка показ база"
            }
            (_, "blame.toggle") => "git blame annotate авторство аннотации",
            (_, "toggle.zen") => "editor zen дзен редактора",
            ("vibe.prefs", "keyboard.probe") => "diagnostics диагностика",
            ("vibe.prefs", "keyboard.assistant") => "layout раскладка",
            _ => "",
        };
        let scope_id = scope.id;
        let target = addr.clone();
        let action = Action::builder(addr.clone(), en, en)
            .scope(scope.clone())
            .policy(policy)
            .capability(cap)
            .search_meta(SearchMeta::new(
                synonyms.split_whitespace().map(str::to_owned).collect(),
                vec![],
            ))
            .enablement(move |ctx| context::evaluate(ctx, scope_id, &target, cap))
            .build(|_, _| Box::pin(async { Ok(InvokeOutcome::Done) }))
            .expect("complete built-in presentation");
        self.ru
            .insert(action.presentation().name().key().clone(), ru);
        self.ru
            .insert(action.presentation().description().key().clone(), ru);
        self.registry
            .register(action)
            .expect("unique built-in address");
        self.order.push(addr.clone());
        for key in alternatives(keys) {
            let chord =
                parse_chord(key).unwrap_or_else(|_| panic!("invalid shortcut {key} for {addr}"));
            self.keymap.bind(
                chord,
                addr.clone(),
                Default::default(),
                BUILTIN_DEFAULT_WEIGHT,
            );
        }
    }
    pub fn label_en_ru(&self, addr: &ActionAddr, lang: UiLang) -> (String, String) {
        let Some(a) = self.registry.get(addr) else {
            return Default::default();
        };
        let label = |m: &Msg| match lang {
            UiLang::Ru => m.resolve(&self.ru).value().to_owned(),
            _ => m.default_en().to_owned(),
        };
        (label(a.presentation().name()), label(&a.scope().label))
    }
    pub fn is_two_key_chord(&self, addr: &ActionAddr) -> bool {
        self.keymap
            .bindings_for(addr)
            .iter()
            .any(|b| b.chord.len() == 2)
    }
    #[allow(dead_code)]
    pub fn is_rebindable(&self, addr: &ActionAddr) -> bool {
        self.registry
            .get(addr)
            .is_some_and(|a| a.policy() != BindingPolicy::ReadOnly)
    }
    pub fn policy_badge(&self, addr: &ActionAddr, lang: UiLang) -> Option<&'static str> {
        (self.registry.get(addr)?.policy() == BindingPolicy::ReadOnly
            && self.is_two_key_chord(addr))
        .then(|| lang.tr("Read-only", "Только чтение"))
    }
    pub fn shadow_note(&self, addr: &ActionAddr, lang: UiLang) -> Option<String> {
        let (en, ru) = match (addr.group(), addr.name()) {
            ("vibe.repos.packages", "import") => (
                "In Repositories i opens the repository card",
                "В репозиториях i открывает карточку",
            ),
            ("vibe.repos.menu", "share") => (
                "In Repositories s opens sharing",
                "В репозиториях s открывает общий доступ",
            ),
            ("core", "search") | ("vibe.prefs", "search") => (
                "F1 replaces local Tree and Settings search",
                "F1 заменяет поиск дерева и настроек",
            ),
            ("core", "commit") | ("vibe.commit", "message") | ("vibe.markdown.editor", "link") => (
                "Ctrl+K inserts a Markdown link instead of opening Commit",
                "В Markdown Ctrl+K вставляет ссылку вместо открытия коммита",
            ),
            ("core", "subshell" | "picker") | ("vibe.markdown.editor", "spoiler") => (
                "Ctrl+O marks a Markdown spoiler instead of opening the shell or picker",
                "В Markdown Ctrl+O ставит спойлер вместо открытия оболочки или выбора",
            ),
            ("core", "containing") => (
                "In editors Alt+W opens View",
                "В редакторах Alt+W открывает вкладку «Вид»",
            ),
            ("core", "screen.log" | "screen.worktrees" | "screen.tree") => (
                "In Markdown Alt+4–6 apply heading levels",
                "В Markdown Alt+4–6 задают уровни заголовков",
            ),
            ("core", "screen.network") => (
                "In editors Alt+8 toggles formatting marks",
                "В редакторах Alt+8 переключает знаки форматирования",
            ),
            ("core", "next") => (
                "F4 switches screens instead of opening Tree settings",
                "F4 меняет экран вместо настроек дерева",
            ),
            _ => return None,
        };
        Some(lang.tr(en, ru).to_owned())
    }
    #[cfg(test)]
    pub fn search_text(&self, addr: &ActionAddr) -> String {
        self.search_text_for(addr, &self.keymap)
    }
    pub fn search_text_for(&self, addr: &ActionAddr, map: &Keymap) -> String {
        let Some(a) = self.registry.get(addr) else {
            return String::new();
        };
        let (en, s) = self.label_en_ru(addr, UiLang::En);
        let (ru, r) = self.label_en_ru(addr, UiLang::Ru);
        let mut parts = vec![en, ru, s, r];
        parts.extend_from_slice(a.search_meta().synonyms());
        parts.extend(
            map.bindings_for(addr)
                .iter()
                .map(|b| format_chord(&b.chord)),
        );
        parts.join(" ")
    }
}

#[cfg(test)]
mod parity_tests;

#[cfg(test)]
mod live_rebind_tests;
