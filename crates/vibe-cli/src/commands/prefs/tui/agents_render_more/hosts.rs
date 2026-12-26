#![deny(unsafe_code)]
use super::*;
impl Page<'_> {
    pub(super) fn hosts(&mut self, a: &PrefsApp) {
        let (t, l, h) = (self.t, a.lang, &a.agents);
        let sub = t.role_fg(Role::Subtext);
        let bold = t.role_fg_bold(Role::Text);
        let y = if self.small { 0 } else { 3 };
        let (kind, status, count) = if self.small {
            (18, 26, 47)
        } else {
            (20, 31, 52)
        };
        self.b.set_style(
            Rect::new(
                self.r.x + 2,
                self.r.y + y,
                self.r.width.saturating_sub(4),
                1,
            ),
            t.surface_band(),
        );
        for (x, label) in [
            (1, l.tr("Host", "Хост")),
            (kind, l.tr("Kind", "Вид")),
            (status, l.tr("Status", "Состояние")),
            (count, l.tr("Agents", "Агентов")),
            (62, l.tr("Project", "Проект")),
        ] {
            self.at(x, y, label, t.dim());
        }
        if h.hosts.is_empty() {
            let rows = h.draft.ssh_hosts.len() + 1;
            let start = h.host_index.saturating_sub(4);
            for i in (start..rows).take(5) {
                let line = y + 1 + (i - start) as u16;
                if h.host_index == i {
                    self.raise(line, true);
                }
                let name = h.host_name(i, l);
                self.at(1, line, name, bold);
                self.at(
                    kind,
                    line,
                    if i == 0 {
                        l.tr("this PC", "этот ПК")
                    } else {
                        "SSH"
                    },
                    sub,
                );
                self.at(status, line, h.health(i, l), sub);
            }
            let dest = if h.draft.launch_host.is_empty() {
                l.tr("here", "здесь")
            } else {
                &h.draft.launch_host
            };
            self.at(
                0,
                y + 7,
                format!(
                    "{} {dest} ▾  ← →",
                    l.tr("Launch new agents on", "Запускать новых агентов")
                ),
                t.surface_band(),
            );
            self.at(
                0,
                y + 9,
                l.tr(
                    "+ Add host…   P Test connection",
                    "+ Добавить хост…   П Проверить связь",
                ),
                bold,
            );
            if let Some(text) = &h.adding_host {
                self.at(
                    0,
                    y + 10,
                    format!("SSH host:port   {text}▏"),
                    t.surface_band(),
                );
            } else {
                self.at(
                    0,
                    y + 10,
                    l.tr(
                        "Enter — local shells · Del — remove",
                        "Enter — локальные оболочки · Del — удалить",
                    ),
                    sub,
                );
            }
            return;
        }
        for (i, host) in h.hosts.iter().enumerate() {
            let y = y + 1 + i as u16;
            if h.host_index == i {
                self.raise(y, true)
            }
            self.at(1, y, host.icon, t.role_fg(Role::Iris));
            self.at(3, y, host.name, bold);
            self.at(kind, y, host.kind, sub);
            self.at(
                status,
                y,
                host.status,
                t.role_fg(match host.status.chars().next() {
                    Some('●') => Role::Success,
                    Some('○') => Role::Muted,
                    _ => Role::Love,
                }),
            );
            self.at(count, y, host.count, t.text());
            self.at(62, y, host.path, sub);
        }
        let host = &h.hosts[h.host_index];
        let y = y + if self.small { 6 } else { 8 };
        self.section(y, &host.name.to_uppercase());
        let project = format!(
            "{} · {}",
            host.path,
            l.tr("same branches as here", "ветки как здесь")
        );
        let key = if host.trusted && host.public_key.is_some() {
            l.tr("trusted", "доверен")
        } else {
            host.key
        };
        for (i, (label, value)) in [
            (l.tr("Address", "Адрес"), host.address),
            (l.tr("Host key", "Ключ хоста"), key),
            (l.tr("Project", "Проект"), &project),
            (
                l.tr("Disconnect", "Обрыв связи"),
                l.tr(
                    "agents continue; Desk shows last known state",
                    "агенты продолжают; Пульт покажет «последнее известное»",
                ),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            self.at(0, y + 1 + i as u16, label, sub);
            self.at_words(16, y + 1 + i as u16, value, t.text());
        }
        let y = y + if self.small { 6 } else { 7 };
        let band = t.surface_band();
        self.at(
            0,
            y,
            l.tr("Launch new agents on", "Запускать новых агентов"),
            sub,
        );
        self.at(26, y, l.tr(" here ▾ ", " здесь ▾ "), band);
        let y = y + if self.small { 1 } else { 2 };
        self.at(
            0,
            y,
            l.tr(" + Add host… ", " + Добавить хост… "),
            band.patch(bold),
        );
        self.at(
            21,
            y,
            l.tr(" P Test connection ", " П Проверить связь "),
            band,
        );
        self.at(43, y, l.tr("SSH · WSL · VM", "SSH · WSL · ВМ"), t.dim());
        if !self.small {
            self.at(0,y+2,l.tr("VM and WSL hosts start on demand; agents need only a terminal and git.","Хост ВМ или WSL запускается по требованию; агентам нужен только терминал и git."),t.dim());
        }
    }
}
