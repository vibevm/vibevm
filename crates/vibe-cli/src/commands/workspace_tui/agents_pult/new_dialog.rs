#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A08-pult-and-sets#launch");
use super::*;
use vibe_agents::catalog::{
    options::Catalog,
    preflight::{Check, Verdict},
};
const MODES: [&str; 5] = ["own", "ask", "accept-edits", "auto", "full-access"];
const MODE_RU: [&str; 5] = [
    "как в настройках агента",
    "спрашивать разрешения",
    "принимать правки",
    "автоматически",
    "полный доступ",
];
const SOURCES: [&str; 5] = ["New branch", "Branch", "PR/MR", "From task", "This tree"];
const RU: [&str; 5] = ["Новая ветка", "Ветка", "PR/MR", "Из задачи", "Это дерево"];
#[derive(Default)]
pub struct NewDialog {
    pub task: String,
    pub from: String,
    pub branch: String,
    pub tree: String,
    pub model: String,
    pub effort: String,
    pub preflight: BTreeMap<Tier1Agent, Preflight>,
    pub(crate) provider: usize,
    pub(crate) choices: Vec<usize>,
    source: usize,
    mode: usize,
    field: usize,
}
pub struct Preflight {
    pub model_flag: bool,
    pub ready: bool,
    pub detail: String,
}
impl NewDialog {
    pub fn agent(&self) -> Tier1Agent {
        Tier1Agent::ALL[self.provider]
    }
    fn check(&self) -> Option<&Preflight> {
        self.preflight.get(&self.agent())
    }
    fn catalog(&self) -> Catalog {
        // The dialog keeps only the capability bit from preflight.
        Catalog::new(
            &Check {
                agent: self.agent(),
                executable: None,
                status: Verdict::Unknown,
                version: None,
                minimum_version: None,
                model_flag: self.check().is_some_and(|c| c.model_flag),
            },
            Default::default(),
        )
    }
    fn model_enabled(&self) -> bool {
        self.catalog().model_input
    }
    fn branch(&self) -> String {
        if self.source == 0 && self.branch.is_empty() {
            let name = self
                .task
                .split_whitespace()
                .take(5)
                .collect::<Vec<_>>()
                .join("-")
                .to_lowercase();
            format!(
                "agent/{}",
                name.chars()
                    .filter(|c| c.is_alphanumeric() || *c == '-')
                    .collect::<String>()
            )
        } else {
            self.branch.clone()
        }
    }
    pub fn args(&self) -> Vec<String> {
        let branch = self.branch();
        let mut a = vec![
            "agents".into(),
            "new".into(),
            "--agent".into(),
            self.agent().slug().into(),
            "--permission-mode".into(),
            MODES[self.mode].into(),
        ];
        let from = match self.source {
            1 => format!("branch:{}", self.from),
            2 if !self.from.starts_with("https://") => format!("pr:{}", self.from),
            3 => format!("task:{}", self.from),
            4 => "current".into(),
            _ => self.from.clone(),
        };
        if !from.is_empty() {
            a.extend(["--from".into(), from]);
        }
        if !matches!(self.source, 1 | 4) && !branch.is_empty() {
            a.extend(["--branch".into(), branch]);
        }
        for (flag, value) in [
            (
                "--model",
                if self.model_enabled() {
                    &self.model
                } else {
                    ""
                },
            ),
            ("--effort", self.effort.as_str()),
            ("--prompt", &self.task),
        ] {
            if !value.is_empty() {
                a.extend([flag.into(), value.into()])
            }
        }
        a
    }
    pub fn command(&self) -> String {
        let mut cmd = "vibe".to_string();
        for arg in self.args() {
            cmd.push(' ');
            if arg
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_/.:".contains(c))
            {
                cmd.push_str(&arg)
            } else {
                cmd.push_str(&format!("'{}'", arg.replace('\'', "'\\''")))
            }
        }
        cmd
    }
    fn ready(&self) -> bool {
        self.check().is_some_and(|c| c.ready)
            && !self.task.trim().is_empty()
            && (!matches!(self.source, 1..=3) || !self.from.trim().is_empty())
    }
    fn allowed(&self) -> bool {
        match self.field {
            2 | 4 => self.source != 4,
            3 => !matches!(self.source, 1 | 4),
            6 => self.model_enabled(),
            _ => true,
        }
    }
    pub(super) fn key(&mut self, k: KeyEvent) -> (bool, PultAction) {
        use PultAction as A;
        match k.code {
            K::Esc => return (false, A::None),
            K::F(7) => return (true, A::CopyCommand(self.command())),
            K::Enter if k.modifiers.intersects(M::CONTROL | M::ALT) && self.ready() => {
                return (
                    false,
                    A::Launch {
                        args: self.args(),
                        enter: k.modifiers.contains(M::ALT),
                    },
                );
            }
            K::Tab | K::BackTab | K::Up | K::Down => loop {
                self.field = (self.field
                    + if matches!(k.code, K::Up | K::BackTab) {
                        8
                    } else {
                        1
                    })
                    % 9;
                if self.allowed() {
                    break;
                }
            },
            K::Left | K::Right => {
                let (idx, n) = match self.field {
                    1 => (&mut self.source, 5),
                    5 => {
                        let previous = self.provider;
                        if !self.choices.is_empty() {
                            let n = self.choices.len();
                            let i = self
                                .choices
                                .iter()
                                .position(|p| *p == self.provider)
                                .unwrap_or(0);
                            self.provider =
                                self.choices[(i + if k.code == K::Left { n - 1 } else { 1 }) % n];
                        } else {
                            let n = Tier1Agent::ALL.len();
                            self.provider =
                                (previous + if k.code == K::Left { n - 1 } else { 1 }) % n;
                        }
                        if previous != self.provider {
                            self.model.clear();
                            self.effort.clear();
                            self.mode = 0;
                        }
                        return (true, A::None);
                    }
                    8 => {
                        let modes = self.catalog().permissions.unwrap_or_default();
                        let count = modes.len() + 1;
                        let current = modes
                            .iter()
                            .position(|m| m.name() == MODES[self.mode])
                            .map_or(0, |i| i + 1);
                        let next =
                            (current + if k.code == K::Left { count - 1 } else { 1 }) % count;
                        self.mode = next
                            .checked_sub(1)
                            .and_then(|i| MODES.iter().position(|name| *name == modes[i].name()))
                            .unwrap_or(0);
                        return (true, A::None);
                    }
                    _ => return (true, A::None),
                };
                *idx = (*idx + if k.code == K::Left { n - 1 } else { 1 }) % n
            }
            _ => {
                let value = match self.field {
                    0 => &mut self.task,
                    2 => &mut self.from,
                    3 => &mut self.branch,
                    4 => &mut self.tree,
                    6 => &mut self.model,
                    7 => &mut self.effort,
                    _ => return (true, A::None),
                };
                match k.code {
                    K::Char(c) => value.push(c),
                    K::Backspace => {
                        value.pop();
                    }
                    _ => {}
                }
            }
        }
        (true, A::None)
    }
    fn restriction(&self, lang: UiLang) -> Option<String> {
        self.catalog().settings_line(lang == UiLang::Ru)
    }
    fn mode_label(&self, l: UiLang) -> &'static str {
        l.tr(
            match self.mode {
                0 => "as in agent settings",
                1 => "ask permissions",
                _ => MODES[self.mode],
            },
            MODE_RU[self.mode],
        )
    }
    pub(super) fn draw(&self, p: &mut Paint, a: Rect) {
        let iris = p.style(Role::Iris);
        let title = p.tr("New agent", "Новый агент");
        let a = if a.width >= 50 && a.height >= 18 {
            let w = a.width.min(104);
            let h = a.height.min(29);
            let r = Rect::new(a.x + (a.width - w) / 2, a.y + (a.height - h) / 2, w, h);
            p.dim_backdrop(a);
            popups::panel(p, r, title, "", Role::Muted);
            Rect::new(r.x + 2, r.y + 1, r.width - 4, r.height - 2)
        } else {
            p.clear(a);
            p.line(a, 0, title, iris);
            a
        };
        let wide = a.width >= 100 && a.height >= 23;
        let w = if wide { a.width / 2 } else { a.width };
        let h = a.height as usize;
        let source = p.tr(SOURCES[self.source], RU[self.source]);
        let branch = self.branch();
        let mode = self.mode_label(p.lang);
        let danger = p.theme.role_fg_bold(Role::Love);
        let ink = |i: usize, style: Style| {
            if i == 8 && MODES[self.mode] == "full-access" {
                style.patch(danger)
            } else {
                style
            }
        };
        for (i, (title, value)) in [
            (p.tr("Task", "Задача"), self.task.as_str()),
            (p.tr("Source", "Откуда"), source),
            (p.tr("From / ID", "От / ID"), &self.from),
            (
                p.tr("Branch", "Ветка"),
                if self.source == 1 {
                    &self.from
                } else if self.source == 4 {
                    "-"
                } else {
                    &branch
                },
            ),
            (
                p.tr("Worktree", "Дерево"),
                if self.source == 4 { "." } else { &self.tree },
            ),
            (p.tr("Agent", "Агент"), self.agent().display_name()),
            (p.tr("Model", "Модель"), &self.model),
            (p.tr("Effort", "Усилие"), &self.effort),
            (p.tr("Mode", "Режим"), mode),
        ]
        .into_iter()
        .enumerate()
        {
            let right = wide && i >= 5;
            let r = Rect::new(a.x + if right { w } else { 0 }, a.y, w, a.height);
            let y = if wide {
                [1, 6, 9, 12, 15, 1, 5, 8, 11][i]
            } else {
                2 + i
            };
            let marker = if i == self.field { ">" } else { " " };
            let line = (i == 6)
                .then(|| self.restriction(p.lang))
                .flatten()
                .unwrap_or_else(|| format!("{title}: {value}"));
            if wide {
                let field = Rect::new(r.x, r.y + y as u16, w - 2, 1);
                p.line(
                    field,
                    0,
                    title,
                    p.theme.role_fg_bold(if i == self.field {
                        Role::Iris
                    } else {
                        Role::Subtext
                    }),
                );
                let value_rect = Rect {
                    y: field.y + 1,
                    ..field
                };
                let style = if i == self.field {
                    p.theme.row_selection()
                } else {
                    p.theme.surface_band()
                };
                let style = ink(i, style);
                p.buf.set_style(value_rect, style);
                let value = if i == 6 && !self.model_enabled() {
                    &line
                } else {
                    value
                };
                p.line(value_rect, 0, format!("{marker} {value}"), style);
                continue;
            }
            p.line(
                r,
                y,
                format!("{marker} {line}"),
                ink(
                    i,
                    if i == self.field {
                        iris
                    } else {
                        p.theme.text()
                    },
                ),
            )
        }
        let (badge, style) = match self.check() {
            Some(c) if c.ready && !self.ready() => (
                p.tr(
                    "[ ] Complete required fields",
                    "[ ] Заполните обязательные поля",
                )
                .into(),
                p.theme.dim(),
            ),
            Some(c) => (
                if c.ready {
                    p.tr("[OK] ready", "[OK] готово").into()
                } else {
                    match c.detail.as_str() {
                        "Missing" => p.tr("[!] not installed", "[!] не установлен"),
                        "CwdAccessDenied" => {
                            p.tr("[!] directory inaccessible", "[!] каталог недоступен")
                        }
                        "TooOld" => p.tr("[!] update needed", "[!] нужно обновление"),
                        "Unknown" => p.tr("[!] unknown version", "[!] неизвестная версия"),
                        "checking" => p.tr("[?] checking", "[?] проверка"),
                        _ => p.tr("[!] check failed", "[!] ошибка проверки"),
                    }
                    .to_owned()
                },
                if c.ready {
                    p.theme.success()
                } else {
                    p.theme.danger()
                },
            ),
            None => (
                p.tr("[?] Preflight needed", "[?] Нужна проверка").into(),
                p.theme.warning(),
            ),
        };
        let check_y = if wide { h - 7 } else { 11 };
        if wide {
            p.line(
                a,
                check_y - 1,
                p.glyph("-", "─").repeat(a.width as usize),
                p.theme.dim(),
            );
            p.line(
                a,
                check_y,
                format!("{}   {badge}", p.tr("Preflight", "Проверка")),
                style,
            );
            p.line(
                a,
                check_y + 1,
                format!("{}   {}", p.tr("Command", "Команда"), self.command()),
                p.style(Role::Foam),
            );
        } else {
            p.line(a, check_y, badge, style);
            for (i, chunk) in self
                .command()
                .chars()
                .collect::<Vec<_>>()
                .chunks(a.width as usize)
                .take(h.saturating_sub(15))
                .enumerate()
            {
                p.line(a, 13 + i, chunk.iter().collect::<String>(), p.theme.dim())
            }
        }
        p.line(
            a,
            h.saturating_sub(2),
            p.tr(
                "Ctrl+Enter Launch   Alt+Enter Launch and enter",
                "Ctrl+Enter Запустить   Alt+Enter Запустить и войти",
            ),
            if self.ready() { iris } else { p.theme.dim() },
        );
        p.line(
            a,
            h.saturating_sub(1),
            p.tr(
                "F7 Command   Tab Field   Left/Right Choose   Esc Cancel",
                if p.ascii {
                    "F7 Команда   Tab Поле   Влево/Вправо Выбор   Esc Отмена"
                } else {
                    "F7 Команда   Tab Поле   ←/→ Выбор   Esc Отмена"
                },
            ),
            p.theme.text(),
        )
    }
}

#[test]
fn provider_settings_follow_preflight() {
    for agent in [Tier1Agent::Hermes, Tier1Agent::Qwen] {
        let mut d = NewDialog {
            provider: Tier1Agent::ALL.iter().position(|a| *a == agent).unwrap(),
            ..Default::default()
        };
        d.preflight.insert(
            agent,
            Preflight {
                model_flag: false,
                ready: true,
                detail: String::new(),
            },
        );
        let name = agent.display_name();
        assert!(!d.model_enabled());
        assert_eq!(
            d.restriction(UiLang::En),
            Some(format!("Model: in {name} settings"))
        );
        assert_eq!(
            d.restriction(UiLang::Ru),
            Some(format!("Модель: в настройках {name}"))
        );
        d.preflight.get_mut(&agent).unwrap().model_flag = true;
        assert!(d.model_enabled());
        assert_eq!(d.restriction(UiLang::Ru), None);
    }
}

#[test]
fn readiness_requires_fields_and_preflight() {
    let mut d = NewDialog::default();
    d.preflight.insert(
        d.agent(),
        Preflight {
            ready: true,
            model_flag: false,
            detail: String::new(),
        },
    );
    assert!(!d.ready());
    d.task = "test".into();
    assert!(d.ready());
    d.source = 2;
    assert!(!d.ready());
    d.from = "42".into();
    assert!(d.ready());
    d.task = "  ".into();
    assert!(!d.ready());
}

#[test]
fn permission_defaults_and_translations() {
    let d = NewDialog::default();
    assert!(
        d.args()
            .windows(2)
            .any(|p| p == ["--permission-mode", "own"])
    );
    assert!(
        MODE_RU
            .iter()
            .all(|label| label.chars().any(|c| !c.is_ascii()))
    );
}

#[test]
fn switching_provider_resets_permission_and_localizes_own() {
    for choices in [vec![], vec![0, 1]] {
        let mut d = NewDialog {
            field: 5,
            mode: 4,
            choices,
            ..Default::default()
        };
        let _ = d.key(KeyEvent::new(K::Right, M::NONE));
        assert_eq!(d.provider, 1);
        assert_eq!(d.mode, 0);
        assert_eq!(d.mode_label(UiLang::En), "as in agent settings");
        assert_eq!(d.mode_label(UiLang::Ru), "как в настройках агента");
    }
}

#[test]
fn cycle_permissions_in_both_directions_for_each_provider() {
    for provider in 0..Tier1Agent::ALL.len() {
        let mut d = NewDialog {
            provider,
            field: 8,
            ..Default::default()
        };
        let modes = d.catalog().permissions.unwrap_or_default();
        for mode in &modes {
            let _ = d.key(KeyEvent::new(K::Right, M::NONE));
            assert_eq!(MODES[d.mode], mode.name());
        }
        let _ = d.key(KeyEvent::new(K::Right, M::NONE));
        assert_eq!(d.mode, 0);
        for mode in modes.iter().rev() {
            let _ = d.key(KeyEvent::new(K::Left, M::NONE));
            assert_eq!(MODES[d.mode], mode.name());
        }
        let _ = d.key(KeyEvent::new(K::Left, M::NONE));
        assert_eq!(d.mode, 0);
    }
}
