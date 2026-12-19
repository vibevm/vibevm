#![deny(unsafe_code)]
use super::*;

pub(super) struct Picker {
    kind: Kind,
    target: Target,
    options: Vec<String>,
    selected: usize,
}
impl Picker {
    pub(super) fn new(kind: Kind, target: &Target) -> Option<Self> {
        let options: Vec<String> = match kind {
            Kind::Remove | Kind::Revoke if target.is_default => target
                .accounts
                .iter()
                .filter(|a| Some(*a) != target.account.as_ref())
                .cloned()
                .collect(),
            Kind::Remove | Kind::Revoke => return None,
            Kind::Rebind | Kind::RebindAll => std::iter::once("default".into())
                .chain(
                    target
                        .accounts
                        .iter()
                        .filter(|a| a.as_str() != "default")
                        .cloned(),
                )
                .collect(),
            Kind::Pin => target
                .account_ids
                .iter()
                .map(|(alias, _)| alias.clone())
                .collect(),
            _ => return None,
        };
        if options.is_empty()
            || kind == Kind::Rebind && target.repo.is_none()
            || kind == Kind::RebindAll && target.unbound_repos.is_empty()
        {
            return None;
        }
        Some(Self {
            kind,
            target: target.clone(),
            options,
            selected: 0,
        })
    }
    pub(super) fn pin_target(&self, key: KeyEvent) -> Option<Target> {
        if self.kind != Kind::Pin || key.code != KeyCode::Enter {
            return None;
        }
        let mut target = self.target.clone();
        target.account = target
            .account_ids
            .get(self.selected)
            .map(|(_, id)| id.clone());
        Some(target)
    }
    pub(super) fn handle(&mut self, key: KeyEvent) -> Reply {
        match key.code {
            KeyCode::Up | KeyCode::Left | KeyCode::BackTab => {
                self.selected = self.selected.saturating_sub(1)
            }
            KeyCode::Down | KeyCode::Right | KeyCode::Tab => {
                self.selected = (self.selected + 1).min(self.options.len().saturating_sub(1))
            }
            KeyCode::Enter => {
                let Some(account) = self.options.get(self.selected).cloned() else {
                    return Reply::Handled;
                };
                let action = match self.kind {
                    Kind::Rebind => self
                        .target
                        .repo
                        .clone()
                        .map(|repo| PendingAction::Rebind { repo, account }),
                    Kind::RebindAll => Some(PendingAction::RebindAll {
                        repos: self.target.unbound_repos.clone(),
                        account,
                    }),
                    Kind::Remove | Kind::Revoke => self
                        .target
                        .account
                        .clone()
                        .map(|removed| removal(self.kind, removed, account)),
                    _ => None,
                };
                if let Some(action) = action {
                    return Reply::Submit(action);
                }
            }
            _ => {}
        }
        Reply::Handled
    }
    pub(super) fn draw(&self, area: Rect, buf: &mut Buffer, theme: &Theme, lang: UiLang) {
        let title = match self.kind {
            Kind::Remove | Kind::Revoke => lang.tr(
                "Select replacement default account",
                "Выберите новый основной аккаунт",
            ),
            Kind::Pin => lang.tr(
                "Select account for Write-PIN",
                "Выберите аккаунт для PIN записи",
            ),
            _ => lang.tr("Select account", "Выберите аккаунт"),
        };
        let rows: Vec<_> = self
            .options
            .iter()
            .enumerate()
            .map(|(i, a)| {
                format!(
                    "{} {}",
                    if i == self.selected { "(●)" } else { "( )" },
                    if a == "default" && self.kind != Kind::Pin {
                        lang.tr("default (inherit)", "основной (наследовать)")
                            .into()
                    } else {
                        super::super::data::label(a)
                    }
                )
            })
            .collect();
        super::modals::draw_lines(false, title, &rows, self.selected, area, buf, theme, lang);
    }
}
pub(super) fn removal(kind: Kind, account: String, replacement: String) -> PendingAction {
    if kind == Kind::Remove {
        PendingAction::Remove {
            account,
            replacement,
            confirmed: true,
        }
    } else {
        PendingAction::Revoke {
            account,
            replacement,
            confirmed: true,
        }
    }
}
