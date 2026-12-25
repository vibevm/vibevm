#![deny(unsafe_code)]
use std::collections::BTreeSet;
use vibe_mux::term::Osc52Write;

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub enum Policy {
    #[default]
    Ask,
    Allow,
    Deny,
}
/// Shared by the panes in a session. Persist provider pairs in workspace settings.
#[derive(Default)]
pub struct Settings {
    pub policy: Policy,
    pub providers: BTreeSet<(String, String)>,
    blocked: bool,
}
#[derive(Debug, PartialEq, Eq)]
pub struct Accepted {
    pub pty: String,
    pub workspace: String,
    pub provider: String,
    pub text: String,
    pub primary: bool,
}
#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    Silent,
    Prompt,
    BlockedNotice,
    Capture(Accepted),
}
#[derive(Clone, Copy)]
pub enum Choice {
    Enter,
    Escape,
    Always,
    Never,
}
pub struct Osc52Gate {
    pty: String,
    source: (String, String),
    local_linux: bool,
    human: Option<u64>,
    pending: Option<(u64, Osc52Write)>,
}
impl Osc52Gate {
    pub fn new(pty: &str, workspace: &str, provider: &str, local_linux: bool) -> Self {
        Self {
            pty: pty.into(),
            source: (workspace.into(), provider.into()),
            local_linux,
            human: None,
            pending: None,
        }
    }
    /// Only the human input route calls this, never automated delivery.
    pub fn human_send(&mut self, now: u64) {
        self.human = Some(now)
    }
    fn capture(&self, w: Osc52Write) -> Action {
        Action::Capture(Accepted {
            pty: self.pty.clone(),
            workspace: self.source.0.clone(),
            provider: self.source.1.clone(),
            primary: self.local_linux && w.selections.starts_with('p'),
            text: w.text,
        })
    }
    /// One dispatch tick. None means settings are not hydrated yet.
    pub fn tick(
        &mut self,
        now: u64,
        settings: Option<&mut Settings>,
        writes: impl IntoIterator<Item = Osc52Write>,
    ) -> Action {
        self.expire(now);
        let Some(s) = settings else {
            self.pending = None;
            return Action::Silent;
        };
        let Some(w) = writes.into_iter().last() else {
            return Action::Silent;
        };
        self.pending = None;
        if s.policy == Policy::Deny {
            return if std::mem::replace(&mut s.blocked, true) {
                Action::Silent
            } else {
                Action::BlockedNotice
            };
        }
        if s.policy == Policy::Allow
            || s.providers.contains(&self.source)
            || self
                .human
                .is_some_and(|t| now.checked_sub(t).is_some_and(|age| age <= 1000))
        {
            return self.capture(w);
        }
        self.pending = Some((now, w));
        Action::Prompt
    }
    fn expire(&mut self, now: u64) {
        if self
            .pending
            .as_ref()
            .is_some_and(|(t, _)| now.saturating_sub(*t) >= 60000)
        {
            self.pending = None
        }
    }
    pub fn choose(&mut self, now: u64, focused: bool, s: &mut Settings, key: Choice) -> Action {
        self.expire(now);
        if !focused {
            return Action::Silent;
        }
        let Some((t, _)) = &self.pending else {
            return Action::Silent;
        };
        if matches!(key, Choice::Enter | Choice::Always) && now.saturating_sub(*t) < 300 {
            return Action::Prompt;
        }
        let (_, write) = self.pending.take().unwrap();
        if s.policy == Policy::Deny {
            return Action::Silent;
        }
        match key {
            Choice::Escape => return Action::Silent,
            Choice::Never => {
                s.policy = Policy::Deny;
                return Action::Silent;
            }
            Choice::Always => {
                s.providers.insert(self.source.clone());
            }
            Choice::Enter => (),
        }
        self.capture(write)
    }
    /// Header and full status line.
    pub fn strip(&mut self, now: u64, name: &str, cols: u16, ru: bool) -> Option<(String, String)> {
        self.expire(now);
        let size = format!("{:.1}", self.pending.as_ref()?.1.text.len() as f64 / 1024.0);
        let (short, full) = if ru {
            let size = size.replace('.', ",");
            (
                format!("буфер {size} КБ · Enter да · Esc нет · →"),
                format!("{name} пишет в буфер {size} КБ · Enter — разрешить · Esc — нет · → ещё"),
            )
        } else {
            (
                format!("clipboard {size} KB · Enter yes · Esc no · →"),
                format!(
                    "{name} writes {size} KB to clipboard · Enter — allow · Esc — deny · → more"
                ),
            )
        };
        Some((if cols < 74 { short } else { full.clone() }, full))
    }
}
pub fn blocked_notice(ru: bool) -> &'static str {
    if ru {
        "Запись в буфер запрещена · 0 Настройки ▸ Запись в буфер от программ в окнах"
    } else {
        "Clipboard write blocked · 0 Settings ▸ Clipboard writes from programs"
    }
}
pub fn failure_notice(ru: bool) -> &'static str {
    if ru {
        "Не удалось записать в буфер · Сохранить в файл"
    } else {
        "Clipboard write failed · Save to file"
    }
}
#[test]
fn policy_and_timing() {
    let mut g = Osc52Gate::new("a", "w", "p", true);
    let mut s = Settings::default();
    let w = |text: &str| Osc52Write {
        selections: "p".into(),
        text: text.into(),
    };
    use Action::*;
    g.human_send(100);
    assert!(
        matches!(g.tick(1100,Some(&mut s),[w("a"),w("b")]),Capture(a) if a.primary && a.text=="b")
    );
    assert_eq!(g.tick(1101, Some(&mut s), [w("a")]), Prompt);
    assert_eq!(g.tick(61000, Some(&mut s), [w(&"x".repeat(1229))]), Prompt);
    assert_eq!(
        g.strip(61000, "name", 73, true).unwrap().0,
        "буфер 1,2 КБ · Enter да · Esc нет · →"
    );
    assert_eq!(g.choose(61299, true, &mut s, Choice::Enter), Prompt);
    assert!(matches!(g.choose(61300,true,&mut s,Choice::Enter),Capture(a) if a.text.len()==1229));
    g.tick(62000, Some(&mut s), [w("a")]);
    assert_eq!(g.choose(122000, true, &mut s, Choice::Enter), Silent);
    g.tick(123000, Some(&mut s), [w("a")]);
    g.choose(123300, true, &mut s, Choice::Always);
    assert!(matches!(g.tick(124000, Some(&mut s), [w("a")]), Capture(_)));
    s.policy = Policy::Deny;
    assert_eq!(g.tick(125000, None, [w("a")]), Silent);
    assert_eq!(g.tick(126000, Some(&mut s), [w("a")]), BlockedNotice);
    assert_eq!(g.tick(127000, Some(&mut s), [w("a")]), Silent);
}
