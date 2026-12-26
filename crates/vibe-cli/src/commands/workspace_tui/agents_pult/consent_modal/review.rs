#![deny(unsafe_code)]
use super::*;
#[derive(Default)]
pub struct Review {
    script: bool,
    lines: Vec<String>,
    hash: String,
    approve: bool,
    scroll: usize,
}
impl Review {
    pub fn foreign(family: &str, paths: &[String], diff: &str, hash: &str) -> Self {
        let mut lines = vec![family.into()];
        lines.extend_from_slice(paths);
        lines.extend(diff.lines().map(String::from));
        Self {
            lines,
            hash: hash.to_owned(),
            ..Default::default()
        }
    }
    pub fn script(origin: &str, decoded: &str) -> Self {
        Self {
            script: true,
            lines: vec![
                origin.into(),
                serde_json::to_string(decoded).unwrap_or_default(),
            ],
            hash: format!("{:x}", Sha256::digest(decoded.as_bytes())),
            ..Default::default()
        }
    }
    pub fn key(&mut self, k: KeyEvent) -> Option<Option<String>> {
        if k.kind != KeyEventKind::Press {
            return None;
        }
        match k.code {
            K::Tab | K::Left | K::Right => self.approve = !self.approve,
            K::PageUp => self.scroll = self.scroll.saturating_sub(4),
            K::PageDown => self.scroll = self.scroll.saturating_add(4),
            K::Esc => return Some(None),
            K::Enter => return Some((self.approve && self.valid()).then(|| self.hash.clone())),
            _ => {}
        }
        None
    }
    fn valid(&self) -> bool {
        self.hash.len() == 64 && self.hash.bytes().all(|b| b.is_ascii_hexdigit())
    }
    pub fn draw(&self, a: Rect, b: &mut Buffer, t: &Theme, l: UiLang) {
        let title = if self.script {
            l.tr(
                "Trust workspace script?",
                "Доверять скрипту рабочего дерева?",
            )
        } else {
            l.tr(
                "Writing to other programs' files",
                "Запись в файлы других программ",
            )
        };
        let note = if self.script {
            l.tr(
                "Calling another file does not attest its contents.",
                "Вызов другого файла не подтверждает его содержимое.",
            )
        } else {
            l.tr(
                "Ownership ledger: undo only matching entries.",
                "Журнал владения: отмена только при точном совпадении записей.",
            )
        };
        let field = if self.script {
            "script_hash"
        } else {
            "plan_hash"
        };
        let digest = format!("SHA-256 {field}: {}", self.hash);
        let safe = self
            .lines
            .iter()
            .map(|s| {
                s.chars()
                    .flat_map(|c| {
                        if c.is_control()
                            || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
                        {
                            c.escape_unicode().to_string()
                        } else {
                            c.to_string()
                        }
                        .chars()
                        .collect::<Vec<_>>()
                    })
                    .collect::<String>()
            })
            .collect::<Vec<_>>();
        let mut blocks = vec![
            ModalBlock::Heading(safe.first().map_or("", String::as_str)),
            ModalBlock::Warning(note),
            ModalBlock::Paragraph(&digest),
        ];
        blocks.extend(safe.iter().skip(1).map(|s| ModalBlock::Paragraph(s)));
        blocks.push(ModalBlock::Note(l.tr(
            "Tab focus · PgUp/PgDn details · Esc cancel",
            "Tab выбор · PgUp/PgDn детали · Esc отмена",
        )));
        Modal::paint_scrolled(
            a,
            &ModalSpec {
                kind: ModalKind::Danger,
                title,
                blocks,
                buttons: vec![
                    ModalButton {
                        label: l.tr("Cancel", "Отмена"),
                        destructive: false,
                        enabled: true,
                    },
                    ModalButton {
                        label: l.tr("Approve", "Разрешить"),
                        destructive: true,
                        enabled: self.valid(),
                    },
                ],
                focused_button: usize::from(self.approve),
                max_width: 100,
                max_height: 32,
                hint_entries: vec![],
            },
            self.scroll,
            t,
            b,
        );
    }
}
impl ConsentModal {
    pub(super) fn preview(&self, p: &mut Paint, a: Rect) {
        let targets = self
            .plan
            .targets()
            .iter()
            .filter(|v| v.detected)
            .collect::<Vec<_>>();
        let mut paths = Vec::new();
        let mut entries = vec![];
        for (i, v) in targets.iter().enumerate() {
            paths.push(format!(
                "{} [{}] {} {}",
                if self.row == i { ">" } else { " " },
                if v.selected { "x" } else { " " },
                v.provider.slug(),
                v.path.display()
            ));
            if v.provider == Tier1Agent::Qwen {
                paths.push("QWEN_CODE_SYSTEM_SETTINGS_PATH".into())
            }
            if v.selected {
                entries.push(serde_json::json!([v.provider.slug(), v.path, v.entries]))
            }
        }
        let hash = if entries.is_empty() {
            String::new()
        } else {
            format!(
                "{:x}",
                Sha256::digest(serde_json::to_vec(&entries).unwrap_or_default())
            )
        };
        let diff = entries
            .iter()
            .map(|e| format!("+ hooks {}", e[2]))
            .collect::<Vec<_>>()
            .join("\n");
        let mut review = Review::foreign(
            p.tr("Hooks · Space toggle", "Хуки · Пробел выбор"),
            &paths,
            &diff,
            &hash,
        );
        review.approve = self.approve;
        review.scroll = self.scroll;
        review.draw(a, p.buf, p.theme, p.lang)
    }
}
#[test]
fn cancel_default_and_exact_script_hash() {
    let mut v = Review::script(".vwt.toml", "abc");
    let key = |code| KeyEvent::new(code, M::NONE);
    assert_eq!(v.key(key(K::Enter)), Some(None));
    v.key(key(K::Tab));
    assert_eq!(v.key(key(K::Esc)), Some(None));
    assert_eq!(
        v.key(key(K::Enter)).flatten().as_deref(),
        Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
    );
}
