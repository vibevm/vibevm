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
        // Input is already decoded. Do not reinterpret literal shell escapes.
        let mut lines = vec![origin.to_owned()];
        lines.extend(decoded.lines().map(str::to_owned));
        Self {
            script: true,
            lines,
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
        let enter = if self.approve && self.valid() {
            l.tr("approve", "разрешить")
        } else {
            l.tr("cancel", "отмена")
        };
        let keys = format!(
            "Enter — {enter} · {}",
            l.tr(
                "Tab — switch button · Esc — cancel",
                "Tab — к кнопке · Esc — отмена"
            )
        );
        let mut spec = ModalSpec {
            kind: ModalKind::Danger,
            title,
            blocks: vec![
                ModalBlock::Heading(safe.first().map_or("", String::as_str)),
                ModalBlock::Warning(note),
                ModalBlock::Paragraph(&digest),
                ModalBlock::Note(l.tr("PgUp/PgDn — entire file", "PgUp/PgDn — весь файл")),
            ],
            buttons: vec![
                ModalButton {
                    label: if !self.approve && t.tier() != Tier::T0 {
                        l.tr("▸ Cancel", "▸ Отмена")
                    } else {
                        l.tr("Cancel", "Отмена")
                    },
                    destructive: false,
                    enabled: true,
                },
                ModalButton {
                    label: if self.approve && t.tier() != Tier::T0 {
                        l.tr("▸ Approve", "▸ Разрешить")
                    } else {
                        l.tr("Approve", "Разрешить")
                    },
                    destructive: true,
                    enabled: self.valid(),
                },
            ],
            focused_button: usize::from(self.approve),
            max_width: 100,
            max_height: 32,
            hint_entries: vec![],
        };
        if !self.script {
            spec.blocks.push(ModalBlock::Note(&keys));
        }
        let width = Modal::measure(a, &spec, t).body.width as usize;
        if width == 0 {
            return;
        }
        // ListRows preserves indentation and repeated spaces, unlike prose wrapping.
        let mut rows = Vec::new();
        for (number, line) in safe.iter().skip(1).enumerate() {
            let prefix = if self.script {
                format!("{}  ", number + 1)
            } else {
                String::new()
            };
            let mut gutter = prefix.len();
            let mut text = prefix;
            let mut used = text.len();
            for token in line.split_inclusive(char::is_whitespace) {
                use unicode_width::UnicodeWidthStr;
                if used > gutter && used + token.width() > width {
                    rows.push((std::mem::take(&mut text), line, gutter));
                    used = 0;
                    gutter = 0;
                }
                for c in token.chars() {
                    let cells = unicode_width::UnicodeWidthChar::width(c).unwrap_or_default();
                    if used + cells > width {
                        rows.push((std::mem::take(&mut text), line, gutter));
                        gutter = 0;
                        used = 0;
                    }
                    text.push(c);
                    used += cells;
                }
            }
            rows.push((text, line, gutter));
        }
        spec.blocks.push(ModalBlock::ListRows(
            rows.iter()
                .map(|(text, _, _)| ListRow {
                    label: text,
                    active: false,
                })
                .collect(),
        ));
        if self.script {
            spec.blocks.push(ModalBlock::Note(&keys));
        }
        let layout = Modal::paint_scrolled(a, &spec, self.scroll, t, b);
        for (index, rect) in layout.items {
            let (_, line, prefix) = &rows[index];
            if self.script {
                if *prefix > 0 {
                    b.set_style(
                        Rect {
                            width: (*prefix as u16).min(rect.width),
                            ..rect
                        },
                        t.role_fg(Role::Muted),
                    );
                }
            } else {
                let role = if line.starts_with("+") {
                    Role::Success
                } else if line.starts_with("-") || line.starts_with("−") {
                    Role::Love
                } else {
                    Role::Iris
                };
                b.set_style(rect, t.role_fg(role));
            }
        }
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
        for offset in 0..targets.len() {
            let i = (self.row + offset) % targets.len();
            let v = targets[i];
            let setting = if v.provider == Tier1Agent::Qwen {
                " · QWEN_CODE_SYSTEM_SETTINGS_PATH"
            } else {
                ""
            };
            paths.push(format!(
                "{} [{}] {} ─ {}{setting}",
                if self.row == i { ">" } else { " " },
                if v.selected { "x" } else { " " },
                v.provider.slug(),
                v.path.display()
            ));
            if v.selected {
                let diff =
                    serde_json::to_string_pretty(&v.entries).expect("serializable hook entries");
                paths.extend(diff.lines().map(|line| format!("+ {line}")));
            }
        }
        // Cursor movement must not reorder the hashed plan.
        for v in targets.iter().filter(|v| v.selected) {
            entries.push(serde_json::json!([v.provider.slug(), v.path, v.entries]));
        }
        let hash = if entries.is_empty() {
            String::new()
        } else {
            format!(
                "{:x}",
                Sha256::digest(serde_json::to_vec(&entries).unwrap_or_default())
            )
        };
        let mut review = Review::foreign(
            p.tr("Hooks · Space toggle", "Хуки · Пробел выбор"),
            &paths,
            "",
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
