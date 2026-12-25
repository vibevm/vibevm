use super::*;

impl Search {
    pub fn reset(&mut self) {
        self.scope = Scope::All;
        self.query.clear();
        self.selected = 0;
        self.action = None;
        self.hits.clear();
    }

    pub fn scope(&self) -> Scope {
        self.scope
    }

    pub fn cycle_scope(&mut self, reverse: bool, items: &[Item], lang: UiLang) {
        let i = SCOPES.iter().position(|&s| s == self.scope).unwrap();
        let step = if reverse { SCOPES.len() - 1 } else { 1 };
        self.scope = SCOPES[(i + step) % SCOPES.len()];
        self.selected = 0;
        self.action = None;
        self.refresh(items, lang);
    }

    /// In the dedicated launcher Tab toggles item actions instead of changing scope.
    pub(crate) fn actions_open(&self) -> bool {
        self.action.is_some()
    }
    pub fn tab(&mut self) {
        if matches!(self.activate(), Some(Intent::Launch(..))) {
            self.action = self.action.is_none().then_some(0);
        }
    }
}

#[test]
fn cycle_filters_and_wraps() {
    let mut search = Search::default();
    let items = [
        Item::window(WindowId(1), "git", "", None),
        Item {
            name: "git".into(),
            preview: String::new(),
            intent: Intent::Command(ShellAction::Sessions),
        },
    ];
    let lang = UiLang::En;
    search.set(Scope::All, "git", &items, lang);
    for scope in SCOPES.into_iter().skip(1).chain([Scope::All]) {
        search.cycle_scope(false, &items, lang);
        assert_eq!(search.scope(), scope);
        if matches!(scope, Scope::Windows | Scope::Commands) {
            assert_eq!(search.hits.len(), 1);
            assert_eq!(search.activate().unwrap().scope(), scope);
        }
    }
    search.cycle_scope(true, &items, lang);
    assert_eq!(search.scope(), Scope::Settings);
}
