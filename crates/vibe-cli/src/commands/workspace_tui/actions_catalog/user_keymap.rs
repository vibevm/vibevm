#![deny(unsafe_code)]
//! Workspace-owned snapshot. Only construction and explicit mutations access the store.
use super::{ActionAddr, Keymap, UiLang, WorkspaceActionBundle as Bundle};
use std::{collections::BTreeSet, path::PathBuf};
use vibe_actions::{BindingValidationError, Key, KeymapOverlay, OverlayIssueKind, RawBindingEntry};
use vibe_core::keymap_store::{KeymapFileIssueKind, LoadedKeymapFile, load_keymap_file};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeymapDiagnostic {
    pub line: Option<usize>,
    pub entry: Option<String>,
    pub text_en: String,
    pub text_ru: String,
}
impl KeymapDiagnostic {
    fn new(line: Option<usize>, entry: Option<String>, en: &str, ru: &str) -> Self {
        let (text_en, text_ru) = match line {
            Some(n) => (
                format!("keymap.toml line {n}: {en}"),
                format!("keymap.toml, строка {n}: {ru}"),
            ),
            None => (format!("keymap.toml: {en}"), format!("keymap.toml: {ru}")),
        };
        Self {
            line,
            entry,
            text_en,
            text_ru,
        }
    }
}

pub struct UserKeymapState {
    register: super::register_keymap::RegisterMap,
    root: Option<PathBuf>,
    path: PathBuf,
    // None means no settings root (also used for hermetic test fixtures).
    loaded: Option<LoadedKeymapFile>,
    overlay: KeymapOverlay,
    effective: Keymap,
    issues: Vec<KeymapDiagnostic>,
    preserve_keys: BTreeSet<String>,
    pub revision: u64,
}

#[derive(Debug)]
pub enum EditError {
    Validation(BindingValidationError),
    Save(std::io::Error),
}
impl From<BindingValidationError> for EditError {
    fn from(value: BindingValidationError) -> Self {
        Self::Validation(value)
    }
}
#[allow(dead_code)]
impl EditError {
    pub fn reason(&self, lang: UiLang) -> &'static str {
        use BindingValidationError::*;
        match self {
            Self::Validation(ProtectedCannotBeEmpty | WouldEmptyProtected { .. }) => lang.tr(
                "Keep at least one shortcut for this protected action",
                "Оставьте хотя бы одно сочетание для защищённого действия",
            ),
            Self::Validation(UnknownAction) => lang.tr("Unknown action", "Неизвестное действие"),
            Self::Validation(ReadOnlyAction) => {
                lang.tr("Read-only action", "Действие только для чтения")
            }
            Self::Validation(TextInputBareChar) => lang.tr(
                "Use Ctrl or Alt in text fields",
                "В текстовом поле используйте Ctrl или Alt",
            ),
            Self::Validation(ReservedCaptureKey) => {
                lang.tr("Reserved key", "Зарезервированная клавиша")
            }
            Self::Validation(SameScopeConflict { .. }) => {
                lang.tr("Shortcut already in use", "Сочетание уже используется")
            }
            Self::Save(error) if error.kind() == std::io::ErrorKind::PermissionDenied => lang.tr(
                "No permission to save shortcuts",
                "Нет прав на запись сочетаний",
            ),
            Self::Save(_) => lang.tr(
                "Cannot save shortcuts; check settings.toml and keymap.toml and reload",
                "Не удалось сохранить сочетания; проверьте settings.toml и keymap.toml",
            ),
        }
    }
}

// The editor consumes the mutation API separately from the read-only views.
#[allow(dead_code)]
impl UserKeymapState {
    pub fn load(bundle: &Bundle) -> Self {
        #[cfg(not(test))]
        if let Some(path) = vibe_core::settings::keymap_toml_path() {
            return Self::from_path(path, bundle);
        }
        Self::default_in_memory(bundle)
    }
    pub fn default_in_memory(bundle: &Bundle) -> Self {
        Self {
            register: Default::default(),
            root: None,
            path: PathBuf::new(),
            loaded: None,
            overlay: Default::default(),
            effective: bundle.keymap.clone(),
            issues: vec![],
            preserve_keys: Default::default(),
            revision: 0,
        }
    }
    pub fn from_path(path: PathBuf, bundle: &Bundle) -> Self {
        Self::from_workspace(path, bundle, None)
    }
    pub(super) fn bind_root(&mut self, root: &std::path::Path, b: &Bundle) {
        if self.loaded.is_some() && self.root.as_deref() != Some(root) {
            let revision = self.revision;
            *self = Self::from_workspace(self.path.clone(), b, Some(root.to_owned()));
            self.revision = revision;
        }
    }
    pub(super) fn from_workspace(path: PathBuf, bundle: &Bundle, root: Option<PathBuf>) -> Self {
        let mut loaded = load_keymap_file(&path);
        let mut raw = loaded
            .entries
            .iter()
            .map(|(addr, entry)| {
                (
                    addr.clone(),
                    RawBindingEntry {
                        line: entry.line,
                        keys: entry.keys.clone(),
                    },
                )
            })
            .collect::<std::collections::BTreeMap<_, _>>();
        // Keep the original file snapshot for compare-and-save and diagnostics.
        let mut sources = std::collections::BTreeMap::new();
        for (old, canonical) in [
            ("action://vibe.commit/check", "action://vibe.commit/mark"),
            (
                "action://vibe.commit.diff/stage.toggle",
                "action://vibe.commit.diff/mark",
            ),
        ] {
            if let Some(entry) = raw.remove(old)
                && !raw.contains_key(canonical)
                && !loaded
                    .issues
                    .iter()
                    .any(|issue| issue.entry.as_deref() == Some(canonical))
            {
                raw.insert(canonical.to_owned(), entry);
                sources.insert(canonical, old);
            }
        }
        let (mut overlay, invalid) = KeymapOverlay::from_raw_bindings(&raw, &bundle.registry);

        let mut issues = Vec::new();
        for issue in &loaded.issues {
            use KeymapFileIssueKind::*;
            let (en, ru) = match issue.kind {
                ReadError => ("cannot read file", "ошибка чтения"),
                SyntaxError => ("syntax error", "ошибка синтаксиса"),
                UnsupportedSchema => ("expected schema = 1", "ожидается schema = 1"),
                InvalidBindingsTable => ("expected [bindings]", "ожидается [bindings]"),
                InvalidBindingValue => ("expected a list of keys", "ожидается список клавиш"),
            };
            issues.push(KeymapDiagnostic::new(
                issue.line,
                issue.entry.clone(),
                en,
                ru,
            ));
        }
        for mut issue in invalid {
            if let Some(source) = sources.get(issue.address.as_str()) {
                issue.address = source.to_string();
            }
            use OverlayIssueKind::*;
            let (en, ru) = match issue.kind {
                InvalidAddress => ("invalid action name", "неверное имя действия"),
                UnknownAction => ("unknown action", "неизвестное действие"),
                ReadOnlyAction => ("read-only action", "действие только для чтения"),
                MultiKeyChordUnsupported => (
                    "expected a single key combination",
                    "ожидается одно сочетание",
                ),
                ProtectedCannotBeEmpty => (
                    "protected action needs a shortcut",
                    "защищённому действию нужна клавиша",
                ),
                TextInputBareChar => (
                    "text input needs Ctrl or Alt",
                    "для ввода нужен Ctrl или Alt",
                ),
                InvalidKey => {
                    let value = loaded.entries[&issue.address]
                        .keys
                        .iter()
                        .find(|k| Key::parse(k).is_err())
                        .expect("invalid key");
                    let key: String = value.chars().filter(|c| !c.is_control()).take(32).collect();
                    issues.push(KeymapDiagnostic::new(
                        Some(issue.line),
                        Some(issue.address),
                        &format!("invalid key '{key}'"),
                        &format!("неверная клавиша «{key}»"),
                    ));
                    continue;
                }
            };
            issues.push(KeymapDiagnostic::new(
                Some(issue.line),
                Some(issue.address),
                en,
                ru,
            ));
        }
        issues.sort_by_key(|i| i.line);
        let preserve_keys = issues.iter().filter_map(|i| i.entry.clone()).collect();
        let register = super::register_keymap::RegisterMap::load(
            &path,
            root.as_deref(),
            &mut loaded,
            &mut overlay,
            bundle,
        );
        for key in &register.warnings {
            issues.push(KeymapDiagnostic {
                line: None,
                entry: Some(key.clone()),
                text_en: format!("settings.toml: cannot load or migrate {key}"),
                text_ru: format!("settings.toml: не удалось загрузить или перенести {key}"),
            });
        }
        overlay.prune_defaults(&bundle.keymap);
        let effective = overlay.apply(&bundle.keymap, &bundle.registry);
        Self {
            register,
            root,
            path,
            loaded: Some(loaded),
            overlay,
            effective,
            issues,
            preserve_keys,
            revision: 0,
        }
    }
    pub fn effective_keymap(&self) -> &Keymap {
        &self.effective
    }
    pub fn surface_keymap(&self, bundle: &Bundle, scopes: &[&str]) -> Keymap {
        let mut map = Keymap::new();
        for b in self.effective.bindings() {
            if bundle
                .registry
                .get(&b.addr)
                .is_some_and(|a| scopes.contains(&a.scope().id))
            {
                map.bind(b.chord.clone(), b.addr.clone(), b.params.clone(), b.weight);
            }
        }
        map
    }
    pub fn is_modified(&self, addr: &ActionAddr, defaults: &Keymap) -> bool {
        self.overlay.is_modified(addr, defaults)
    }
    pub fn issues(&self) -> &[KeymapDiagnostic] {
        &self.issues
    }
    pub fn issue_banner(&self, lang: UiLang) -> Option<String> {
        self.issues.first().map(|i| {
            let reason = if matches!(lang, UiLang::Ru) {
                &i.text_ru
            } else {
                &i.text_en
            };
            let outcome = if self.loaded.as_ref().is_some_and(|f| f.syntax_corrupt) {
                lang.tr(
                    "default shortcuts in effect",
                    "действуют стандартные сочетания",
                )
            } else {
                lang.tr("entry skipped", "запись пропущена")
            };
            format!("{reason} · {outcome}")
        })
    }
    // Publish only after a successful compare-and-save, never on a stale-file error.
    pub(in crate::commands::workspace_tui) fn issue_detail_path(
        &self,
        lang: UiLang,
    ) -> Option<String> {
        (!self.issues.is_empty()).then(|| {
            let path = if self.issues[0].text_en.starts_with("settings.toml:") {
                self.path.with_file_name("settings.toml")
            } else {
                self.path.clone()
            };
            format!("{} {}", lang.tr("File:", "Файл:"), path.display())
                .replace(char::is_control, "�")
        })
    }
    fn save(&mut self, b: &Bundle, next: KeymapOverlay) -> Result<(), EditError> {
        let revision = self.revision + 1;
        if let Some(prev) = &self.loaded {
            self.register
                .save(
                    &self.path,
                    prev,
                    next.to_raw_bindings(),
                    &self.preserve_keys,
                )
                .map_err(EditError::Save)?;
            *self = Self::from_workspace(self.path.clone(), b, self.root.clone());
        } else {
            self.effective = next.apply(&b.keymap, &b.registry);
            self.overlay = next;
        }
        self.revision = revision;
        Ok(())
    }
    pub fn replace_primary(
        &mut self,
        b: &Bundle,
        addr: &ActionAddr,
        key: Key,
        steal: bool,
    ) -> Result<(), EditError> {
        let mut next = self.overlay.clone();
        next.replace_primary(&b.keymap, &b.registry, addr, key, steal)?;
        self.save(b, next)
    }
    pub fn add_secondary(
        &mut self,
        b: &Bundle,
        addr: &ActionAddr,
        key: Key,
        steal: bool,
    ) -> Result<(), EditError> {
        let mut next = self.overlay.clone();
        next.add_secondary(&b.keymap, &b.registry, addr, key, steal)?;
        self.save(b, next)
    }
    pub fn remove_binding(
        &mut self,
        b: &Bundle,
        addr: &ActionAddr,
        chord: &[Key],
    ) -> Result<(), EditError> {
        let mut next = self.overlay.clone();
        next.remove_binding(&b.keymap, &b.registry, addr, chord)?;
        self.save(b, next)
    }
    pub fn unbind_all(&mut self, b: &Bundle, addr: &ActionAddr) -> Result<(), EditError> {
        let mut next = self.overlay.clone();
        next.unbind_all(&b.keymap, &b.registry, addr)?;
        self.save(b, next)
    }
    pub fn reset_one(&mut self, b: &Bundle, addr: &ActionAddr) -> Result<(), EditError> {
        let mut next = self.overlay.clone();
        if !b.is_rebindable(addr) {
            return Err(BindingValidationError::ReadOnlyAction.into());
        }
        next.reset_one(addr);
        self.save(b, next)
    }
    pub fn reset_all(&mut self, b: &Bundle) -> Result<(), EditError> {
        let mut next = self.overlay.clone();
        next.reset_all();
        self.save(b, next)
    }
}
