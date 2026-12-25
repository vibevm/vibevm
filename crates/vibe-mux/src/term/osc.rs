#![deny(unsafe_code)]
use super::*;

impl State {
    fn hyperlink(&mut self, url: &str) {
        self.link = None;
        if url.len() > 2048
            || url.chars().any(|c| c.is_control() || c.is_whitespace())
            || !["https://", "http://", "file://", "mailto:"]
                .iter()
                .any(|p| url.starts_with(p))
        {
            return;
        }
        if let Some(link) = self.links.iter().find(|l| l.as_ref() == url) {
            self.link = Some(link.clone());
            return;
        }
        if self.links.len() >= 1024 {
            self.links.retain(|l| Arc::strong_count(l) > 1)
        }
        if self.links.len() < 1024 {
            let link: Arc<str> = url.into();
            self.links.push(link.clone());
            self.link = Some(link)
        }
    }
    pub(super) fn osc(&mut self, p: &[&[u8]], bell: bool) {
        let raw = p.join(&b';');
        let Ok(s) = std::str::from_utf8(&raw) else {
            return;
        };
        let Some((code, body)) = s.split_once(';') else {
            return;
        };
        if matches!(code, "9" | "777" | "99") {
            if !self.replay
                && let Some(n) = Notification::parse(code, body)
            {
                if self.notifications.len() == 64 {
                    self.notifications.pop_front();
                }
                self.notifications.push_back(n);
            }
            return;
        }
        if code == "52" {
            if !self.replay
                && let Ok(write) = osc52::parse(body)
            {
                self.emit(Event::Osc52(write));
            }
            return;
        }
        if body.chars().any(char::is_control) {
            return;
        }
        if code == "1337"
            && !self.replay
            && body.starts_with("File=")
            && let Some((_, data)) = body.split_once(':')
        {
            self.images.push(data.as_bytes());
            if let Ok(Some(_)) = self.images.finish_png() {
                self.image_id = self.image_id.wrapping_add(1);
                self.grid.rows[self.grid.y].image = Some((self.image_id, self.grid.x as u16));
            }
            return;
        }
        match code {
            "0" | "2" => self.title = display_text(body, 512),
            "8" => self.hyperlink(body.split_once(';').map_or("", |x| x.1)),
            "133" => {
                if let Some(mark) = osc133::parse(body) {
                    let g = &mut self.grid;
                    g.rows[g.y].marks.push(RowMark { col: g.x, mark });
                    self.emit(Event::ShellMark(mark))
                }
            }
            "10" | "11" if body == "?" => {
                let [r, g, b] = self.colors[usize::from(code == "11")].map(|x| u16::from(x) * 257);
                let end = if bell { "\x07" } else { "\x1b\\" };
                self.send(&format!("\x1b]{code};rgb:{r:04x}/{g:04x}/{b:04x}{end}"))
            }
            _ => {
                if !self.replay
                    && let Ok(code) = code.parse()
                    && let Some(ext) = self.config.extension.as_mut()
                {
                    match ext.handle(code, body, bell) {
                        OscAction::Ignore => (),
                        OscAction::Reply(bytes) => self.reply.extend(bytes),
                        OscAction::Event(event) => self.emit(event),
                        OscAction::ReplyAndEvent(bytes, event) => {
                            self.reply.extend(bytes);
                            self.emit(event)
                        }
                    }
                }
            }
        }
    }
}

impl Notification {
    fn parse(code: &str, data: &str) -> Option<Self> {
        let (protocol, title, body) = match code {
            "9" => (9, "", data),
            "777" => {
                let (title, body) = data.strip_prefix("notify;")?.split_once(';')?;
                (777, title, body)
            }
            "99" => (99, "", data.split_once(';')?.1),
            _ => return None,
        };
        let clean = |text: &str, limit: usize| {
            let mut out = String::new();
            for ch in text.chars().filter(|c| !c.is_control() && !matches!(*c,'\u{200b}'..='\u{200f}'|'\u{202a}'..='\u{202e}'|'\u{2060}'..='\u{2069}'|'\u{feff}')) {
                if out.len() + ch.len_utf8() > limit {
                    break;
                }
                out.push(ch);
            }
            out
        };
        let title = clean(title, 256);
        let body = clean(body, 512 - title.len());
        (!title.is_empty() || !body.is_empty()).then_some(Self {
            protocol,
            title,
            body,
        })
    }
}
