#![deny(unsafe_code)]
use super::*;
use vibe_agents::AttentionState as A;
#[derive(Default)]
pub struct Message {
    pub draft: String,
    pub quote: Option<(String, String)>,
    pub mode: usize,
    pub recipient: Option<Target>,
    pub queue: Option<usize>,
    pub edit: Option<usize>,
    pub confirm: bool,
}
impl Message {
    pub fn body(&self) -> String {
        match &self.quote {
            Some((source, text)) => {
                format!("{source}\n> {}\n{}", text.replace('\n', "\n> "), self.draft)
            }
            None => self.draft.clone(),
        }
    }
}
impl Stage {
    pub fn compose(&mut self, quote: Option<(String, String)>) {
        let recipient = self.layout.current().map(|id| self.target(id));
        self.message = Some(Message {
            recipient,
            quote,
            ..Default::default()
        });
    }
    pub fn compose_key(&mut self, k: KeyEvent) {
        let Some(mut m) = self.message.take() else {
            return;
        };
        let Some(target) = m.recipient.clone() else {
            return;
        };
        let Some(session) = self.sessions.get(&target.0) else {
            return;
        };
        let state = session.attention.unwrap_or(A::Unknown);
        let n = session.queue.len();
        let send = k.code == K::F(2) || k.code == K::Enter && k.modifiers.contains(M::CONTROL);
        if matches!(k.code, K::Esc | K::F(10)) {
            return;
        }
        if k.kind == KeyEventKind::Release {
            self.message = Some(m);
            return;
        }
        if send && k.kind == KeyEventKind::Press && !m.body().trim().is_empty() {
            if state == A::Unknown && !m.confirm && m.edit.is_none() {
                m.confirm = true;
                self.message = Some(m);
                return;
            }
            let data = serde_json::json!({"text":m.body(),"file":m.mode==2,"submit":m.mode==1,"human":true,"threshold":self.settings.threshold,"index":m.edit,"confirm":m.confirm,"state":if state==A::Unknown&&m.confirm{A::Idle}else{state}});
            self.requests.push_back(Request::Delivery(
                target,
                if m.edit.is_some() {
                    "delivery.queue.edit"
                } else {
                    "delivery.send"
                },
                data,
            ));
            return;
        }
        m.confirm = false;
        match k.code {
            K::F(5) => {
                let mut ids = self.order.iter().filter(|id| self.live(id));
                let next = ids
                    .by_ref()
                    .skip_while(|id| **id != target.0)
                    .nth(1)
                    .or_else(|| self.order.iter().find(|id| self.live(id)));
                m.recipient = next.map(|id| self.target(id));
                m.queue = None;
                m.edit = None;
            }
            K::F(6) => {
                if let Some(f) = self.pocket.search(None, None, "").next() {
                    m.quote = Some((
                        f.provenance.terminal_title.clone().unwrap_or_default(),
                        f.text.clone(),
                    ));
                }
            }
            K::Tab | K::BackTab => m.mode = (m.mode + if k.code == K::Tab { 1 } else { 2 }) % 3,
            K::F(4) if n > 0 => m.queue = if m.queue.is_some() { None } else { Some(0) },
            K::Up | K::Down if m.queue.is_some() && n > 0 => {
                let i = m.queue.unwrap();
                let up = k.code == K::Up;
                let j = if up {
                    i.saturating_sub(1)
                } else {
                    (i + 1).min(n - 1)
                };
                if k.modifiers.contains(M::SHIFT) && i != j {
                    self.requests.push_back(Request::Delivery(
                        target,
                        "delivery.queue.reorder",
                        serde_json::json!({"index":i,"up":up}),
                    ));
                }
                m.queue = Some(j);
            }
            K::Delete if m.queue.is_some() => {
                self.requests.push_back(Request::Delivery(
                    target,
                    "delivery.queue.remove",
                    serde_json::json!({"index":m.queue}),
                ));
                m.queue = None;
            }
            K::Enter if m.queue.is_some() => {
                if let Some(text) = session.queue.get(m.queue.unwrap()) {
                    m.draft = text.clone();
                    m.quote = None;
                    m.edit = m.queue.take();
                }
            }
            K::Enter => m.draft.push('\n'),
            K::Backspace => {
                m.draft.pop();
            }
            K::Char(c) if (k.modifiers - M::SHIFT).is_empty() && m.draft.len() < 262144 => {
                m.draft.push(c)
            }
            _ => (),
        }
        self.message = Some(m);
    }
    pub fn message_rows(&self, m: &Message) -> Vec<String> {
        let tr = |en: &'static str, ru: &'static str| if self.ru { ru } else { en };
        let Some(target) = &m.recipient else {
            return vec![];
        };
        let Some(session) = self.sessions.get(&target.0) else {
            return vec![];
        };
        let plan = match session.attention.unwrap_or(A::Unknown) {
            A::Idle => tr("Idle · insert", "Свободен · вставить"),
            A::Asking => tr("Asking · hold until answered", "Вопрос · ждать ответа"),
            A::Working => tr("Working · queue until idle", "Работает · в очередь"),
            _ => tr(
                "Unknown · confirm before inserting",
                "Состояние неизвестно · спросить",
            ),
        };
        let mut rows = vec![
            format!(
                "{} [{}] · {}",
                tr("To:", "Кому:"),
                self.title(&target.0),
                plan
            ),
            String::new(),
        ];
        if let Some((source, text)) = &m.quote {
            if !source.is_empty() {
                rows.push(format!("> {source}"));
            }
            rows.extend(
                text.lines()
                    .take(3)
                    .map(|s| format!("> {}", s.chars().take(62).collect::<String>())),
            );
        }
        rows.extend(
            m.draft
                .lines()
                .take(6)
                .map(|s| s.chars().take(60).collect::<String>()),
        );
        rows.resize(11, String::new());
        let mut modes = tr("How:", "Как:").to_owned();
        for (i, label) in [
            tr("Insert", "Вставить в ввод"),
            tr("Send now", "Отправить сразу"),
            tr("As file", "Передать файлом"),
        ]
        .iter()
        .enumerate()
        {
            modes.push_str(&format!(
                " ({}) {label}",
                if m.mode == i { '*' } else { ' ' }
            ));
        }
        rows.push(modes);
        rows.push(format!(
            "{} {:.1} {} {} {}",
            tr("Size:", "Размер:"),
            m.body().len() as f64 / 1024.,
            tr("KB of", "КБ из"),
            self.settings.threshold / 1024,
            tr("KB", "КБ")
        ));
        if m.mode == 2 || m.body().len() > self.settings.threshold {
            rows.push(tr("File · one-line link", "Файл · ссылка в одну строку").into());
        }
        rows.push(
            tr(
                "Never paste over a question or permission request.",
                "В окно вопроса или разрешения текст не вставляется никогда.",
            )
            .into(),
        );
        if m.confirm {
            rows.push(
                tr(
                    "Unknown state. Insert? F2 yes · Esc cancel",
                    "Состояние неизвестно. Вставить? F2 да · Esc отмена",
                )
                .into(),
            );
        }
        rows.push(
            tr(
                "F2 / Ctrl+Enter send · F5 recipient · F6 Pocket · Tab mode",
                "F2 / Ctrl+Enter отправить · F5 адресат · F6 Карман · Tab режим",
            )
            .into(),
        );
        if !session.queue.is_empty() {
            rows.push(
                tr(
                    "F4 queue · Enter edit · Delete · Shift+Up/Down move",
                    "F4 очередь · Enter изменить · Delete · Shift+↑↓ переместить",
                )
                .into(),
            );
        }
        for (i, text) in session.queue.iter().enumerate().take(4) {
            rows.push(format!(
                "{} {}",
                if m.queue == Some(i) { ">" } else { " " },
                text.lines().next().unwrap_or_default()
            ));
        }
        rows
    }
}
