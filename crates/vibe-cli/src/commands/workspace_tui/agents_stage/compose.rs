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
#[derive(Clone, Copy, PartialEq, Eq)]
enum Delivery {
    Paste,
    SendNow,
    File,
}
impl Message {
    fn delivery(&self) -> Delivery {
        match self.mode {
            1 => Delivery::SendNow,
            2 => Delivery::File,
            _ => Delivery::Paste,
        }
    }
    pub fn action(&self, ru: bool) -> &'static str {
        match (self.delivery(), ru) {
            (Delivery::Paste, true) => "Вставить в ввод",
            (Delivery::Paste, false) => "Paste into input",
            (Delivery::SendNow, true) => "Отправить сразу",
            (Delivery::SendNow, false) => "Send now",
            (Delivery::File, true) => "Передать файлом",
            (Delivery::File, false) => "As file",
        }
    }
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
            let data = serde_json::json!({"text":m.body(),"file":m.delivery()==Delivery::File,"submit":m.delivery()==Delivery::SendNow,"human":true,"threshold":self.settings.threshold,"index":m.edit,"confirm":m.confirm,"state":if state==A::Unknown&&m.confirm{A::Idle}else{state}});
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
        self.message_rows_for(m, false)
    }
    pub fn message_rows_for(&self, m: &Message, ascii: bool) -> Vec<String> {
        let tr = |en: &'static str, ru: &'static str| if self.ru { ru } else { en };
        let Some(target) = &m.recipient else {
            return vec![];
        };
        let Some(session) = self.sessions.get(&target.0) else {
            return vec![];
        };
        let plan = match session.attention.unwrap_or(A::Unknown) {
            A::Idle => match m.delivery() {
                Delivery::Paste => tr("Idle · paste into input", "Свободен · вставить в ввод"),
                Delivery::SendNow => {
                    tr("Idle · will send immediately", "Свободен · отправлю сразу")
                }
                Delivery::File => tr("Idle · as file", "Свободен · передать файлом"),
            },
            A::Asking => tr("Asking · hold until answered", "Вопрос · ждать ответа"),
            A::Working => tr("Working · queue until idle", "Работает · в очередь"),
            _ => tr(
                "Unknown · confirm delivery",
                "Состояние неизвестно · спросить",
            ),
        };
        let mut rows = vec![format!(
            "{} [{}] · {}",
            tr("To:", "Кому:"),
            self.title(&target.0),
            plan
        )];
        if !session.delivery_notice.is_empty() {
            rows.push(session.delivery_notice.clone());
        }
        rows.push(String::new());
        if let Some((source, text)) = &m.quote {
            rows.extend(format_quote_preview(source, text, self.ru, ascii));
        }
        rows.extend(
            m.draft
                .lines()
                .take(6)
                .map(|s| s.chars().take(68).collect::<String>()),
        );
        if rows.len() < 11 {
            rows.resize(11, String::new());
        }
        let mut modes = tr("How:", "Как:").to_owned();
        for i in 0..3 {
            let option = Message {
                mode: i,
                ..Default::default()
            };
            let label = option.action(self.ru);
            modes.push_str(&format!(
                " ({}) {label}",
                if m.delivery() == option.delivery() {
                    '*'
                } else {
                    ' '
                }
            ));
        }
        rows.push(modes);
        let bytes = m.body().len();
        rows.push(format!(
            "{} {}",
            tr("Size:", "Размер:"),
            format_message_size(bytes, self.settings.threshold, self.ru)
        ));
        if m.delivery() == Delivery::File || bytes > self.settings.threshold {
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
                    "Unknown state. Confirm? F2 yes · Esc cancel",
                    "Состояние неизвестно. Подтвердить? F2 да · Esc отмена",
                )
                .into(),
            );
        }
        rows.push(format!(
            "F2 / Ctrl+Enter {} · F5 {} · F6 {} · Tab {}",
            m.action(self.ru),
            tr("recipient", "адресат"),
            tr("Pocket", "Карман"),
            tr("mode", "режим")
        ));
        if !session.queue.is_empty() {
            rows.push(
                match (self.ru, ascii) {
                    (false, _) => "F4 queue · Enter edit · Delete remove · Shift+Up/Down move",
                    (true, true) => {
                        "F4 очередь · Enter изменить · Delete — убрать · Shift+Вверх/Вниз переместить"
                    }
                    (true, false) => {
                        "F4 очередь · Enter изменить · Delete — убрать · Shift+↑/↓ переместить"
                    }
                }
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

pub(crate) fn format_message_size(bytes: usize, threshold_bytes: usize, ru: bool) -> String {
    let limit_kb = threshold_bytes / 1024;
    if bytes < 1024 {
        if ru {
            format!("{bytes} Б из {limit_kb} КБ")
        } else {
            format!("{bytes} B of {limit_kb} KB")
        }
    } else {
        let kb = format!("{:.1}", bytes as f64 / 1024.0);
        if ru {
            format!("{} КБ из {limit_kb} КБ", kb.replace('.', ","))
        } else {
            format!("{kb} KB of {limit_kb} KB")
        }
    }
}

pub(crate) fn format_quote_preview(source: &str, text: &str, ru: bool, ascii: bool) -> Vec<String> {
    let mut out = Vec::new();
    if !source.is_empty() {
        out.push(format!("> {source}"));
    }
    let lines: Vec<&str> = text.lines().collect();
    if lines.len() <= 6 {
        for s in lines {
            out.push(format!("> {}", s.chars().take(68).collect::<String>()));
        }
        return out;
    }
    let mut open_fence: Option<&str> = None;
    for s in &lines[..5] {
        let trimmed = s.trim_start();
        for fence in ["````", "```", "~~~"] {
            if let Some(rest) = trimmed.strip_prefix(fence) {
                if let Some(cur) = open_fence {
                    if trimmed.starts_with(cur) && rest.trim().is_empty() {
                        open_fence = None;
                    }
                } else {
                    open_fence = Some(fence);
                }
                break;
            }
        }
        out.push(format!("> {}", s.chars().take(68).collect::<String>()));
    }
    if let Some(fence) = open_fence {
        out.push(format!("> {fence}"));
    }
    let remaining = lines.len() - 5;
    let ellipsis = if ascii { "..." } else { "…" };
    let more = if ru {
        let unit = crate::commands::tg_i18n::ru_plural(remaining, "строка", "строки", "строк");
        format!("> {ellipsis}ещё {remaining} {unit}")
    } else if remaining == 1 {
        format!("> {ellipsis}1 more line")
    } else {
        format!("> {ellipsis}{remaining} more lines")
    };
    out.push(more);
    out
}

#[cfg(test)]
mod compose_tests {
    use super::*;
    use vibe_agents::sets::HostQualifiedId;

    fn demo_stage(ru: bool) -> (Stage, Id) {
        let mut s = Stage {
            ru,
            ..Default::default()
        };
        let id = Id::Agent(HostQualifiedId {
            host: "local".into(),
            id: "one".into(),
        });
        s.sessions.insert(
            id.clone(),
            Session {
                title: "auth-retry".into(),
                generation: "g1".into(),
                attention: Some(A::Idle),
                ..Default::default()
            },
        );
        s.order.push(id.clone());
        s.layout.place(1, id.clone());
        s.activated = true;
        (s, id)
    }

    #[test]
    fn compose_formats_bytes_and_localized_kb_decimals() {
        assert_eq!(format_message_size(0, 32 * 1024, true), "0 Б из 32 КБ");
        assert_eq!(format_message_size(0, 32 * 1024, false), "0 B of 32 KB");
        assert_eq!(format_message_size(60, 32 * 1024, true), "60 Б из 32 КБ");
        assert_eq!(format_message_size(60, 32 * 1024, false), "60 B of 32 KB");
        assert_eq!(
            format_message_size(1229, 32 * 1024, true),
            "1,2 КБ из 32 КБ"
        );
        assert_eq!(
            format_message_size(1229, 32 * 1024, false),
            "1.2 KB of 32 KB"
        );
        assert_eq!(
            format_message_size(40 * 1024, 32 * 1024, true),
            "40,0 КБ из 32 КБ"
        );
        assert_eq!(
            format_message_size(40 * 1024, 32 * 1024, false),
            "40.0 KB of 32 KB"
        );
    }

    #[test]
    fn compose_queue_keys_and_delivery_notice() {
        for (ru, ascii, notice, expected_keys) in [
            (
                true,
                true,
                "вставлено, не отправлено",
                "F4 очередь · Enter изменить · Delete — убрать · Shift+Вверх/Вниз переместить",
            ),
            (
                true,
                false,
                "вставлено, не отправлено",
                "F4 очередь · Enter изменить · Delete — убрать · Shift+↑/↓ переместить",
            ),
            (
                false,
                true,
                "inserted, not sent",
                "F4 queue · Enter edit · Delete remove · Shift+Up/Down move",
            ),
        ] {
            let (mut st, id) = demo_stage(ru);
            let sess = st.sessions.get_mut(&id).unwrap();
            sess.delivery_notice = notice.into();
            sess.queue = vec!["src/main.rs".into(), "src/lib.rs".into()];
            st.compose(None);
            st.message.as_mut().unwrap().draft = "x".repeat(60);
            let rows = st.message_rows_for(st.message.as_ref().unwrap(), ascii);
            assert!(rows.iter().any(|r| r == notice), "{rows:?}");
            assert!(rows.iter().any(|r| r == expected_keys), "{rows:?}");
            assert!(!rows.iter().any(|r| r.contains("0.0")), "{rows:?}");
        }
    }

    #[test]
    fn compose_quote_preview_preserves_closing_fence_and_truncates_cleanly() {
        let short = "guide.md:3\n```md\nCheck the retry path.\n```";
        let rows = format_quote_preview("", short, true, false);
        assert_eq!(
            rows,
            vec![
                "> guide.md:3",
                "> ```md",
                "> Check the retry path.",
                "> ```",
            ]
        );

        let long = "main.rs:1-8\n```rust\nlet a = 1;\nlet b = 2;\nlet c = 3;\nlet d = 4;\nlet e = 5;\nlet f = 6;\nlet g = 7;\n```";
        let ru_t3 = format_quote_preview("", long, true, false);
        assert_eq!(
            ru_t3,
            vec![
                "> main.rs:1-8",
                "> ```rust",
                "> let a = 1;",
                "> let b = 2;",
                "> let c = 3;",
                "> ```",
                "> …ещё 5 строк",
            ]
        );
        let ru_t0 = format_quote_preview("", long, true, true);
        assert_eq!(ru_t0.last().unwrap(), "> ...ещё 5 строк");
        let en_t0 = format_quote_preview("", long, false, true);
        assert_eq!(en_t0.last().unwrap(), "> ...5 more lines");
        let en_t3 = format_quote_preview("", long, false, false);
        assert_eq!(en_t3.last().unwrap(), "> …5 more lines");
    }

    #[test]
    fn radio_summary_action_and_wire_agree() {
        for (ru, mode, summary, action, wrong) in [
            (true, 0, "вставить в ввод", "Вставить в ввод", "отправ"),
            (true, 1, "отправлю сразу", "Отправить сразу", "встав"),
            (false, 0, "paste into input", "Paste into input", "send"),
            (false, 1, "will send immediately", "Send now", "paste"),
        ] {
            let (mut st, id) = demo_stage(ru);
            st.compose(None);
            let m = st.message.as_mut().unwrap();
            m.mode = mode;
            m.draft = "check".into();
            let rows = st.message_rows(st.message.as_ref().unwrap());
            assert!(rows[0].contains(summary));
            assert!(rows.iter().any(|r| r.contains(&format!("(*) {action}"))));
            assert!(rows.last().unwrap().contains(action));
            for row in [&rows[0], rows.last().unwrap()] {
                assert!(!row.to_lowercase().contains(wrong));
            }
            st.sessions.get_mut(&id).unwrap().attention = Some(A::Working);
            assert!(
                st.message_rows(st.message.as_ref().unwrap())[0].contains(if ru {
                    "в очередь"
                } else {
                    "queue"
                })
            );
            st.sessions.get_mut(&id).unwrap().attention = Some(A::Idle);
            st.compose_key(KeyEvent::new(K::F(2), M::NONE));
            let Request::Delivery(_, _, data) = st.requests.back().unwrap() else {
                panic!()
            };
            assert_eq!(data["submit"], mode == 1);
        }
    }
}
