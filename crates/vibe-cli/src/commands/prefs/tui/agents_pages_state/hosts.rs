#![deny(unsafe_code)]
use super::*;
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;
impl AgentsPagesState {
    pub(in super::super) fn host_name(&self, i: usize, l: UiLang) -> &str {
        i.checked_sub(1)
            .and_then(|i| self.draft.ssh_hosts.get(i))
            .map(String::as_str)
            .unwrap_or(l.tr("here", "здесь"))
    }
    pub(in super::super) fn health(&self, i: usize, l: UiLang) -> &'static str {
        if i == 0 {
            return l.tr("● available", "● доступен");
        }
        match self
            .probes
            .get(self.host_name(i, l))
            .map(|probe| probe.get())
        {
            Some(None) => l.tr("◌ connecting", "◌ подключается"),
            Some(Some(true)) => l.tr("● available", "● доступен"),
            Some(Some(false)) => l.tr("× blocked", "× заблокирован"),
            None => l.tr("○ disconnected", "○ отключён"),
        }
    }
    pub(super) fn host_input(&mut self, code: K, l: UiLang) {
        if let Some(text) = &mut self.adding_host {
            match code {
                K::Esc => self.adding_host = None,
                K::Backspace => {
                    text.pop();
                }
                K::Char(c)
                    if text.len() < 253 && (c.is_ascii_alphanumeric() || ".-:".contains(c)) =>
                {
                    text.push(c)
                }
                K::Enter => {
                    let (name, port) = text.split_once(':').unwrap_or((text, "22"));
                    if name.is_empty() || !port.parse::<u16>().is_ok_and(|p| p > 0) {
                        return;
                    }
                    let address = format!("{name}:{port}");
                    if !self.draft.ssh_hosts.contains(&address) {
                        self.draft.ssh_hosts.push(address.clone());
                    }
                    self.host_index = self
                        .draft
                        .ssh_hosts
                        .iter()
                        .position(|v| v == &address)
                        .unwrap()
                        + 1;
                    self.adding_host = None;
                    self.recount();
                }
                _ => (),
            }
            return;
        }
        let last = self.draft.ssh_hosts.len();
        self.host_index = self.host_index.min(last);
        match code {
            K::Char('n' | 'N' | '+') => self.adding_host = Some(String::new()),
            K::Up => self.host_index = self.host_index.saturating_sub(1),
            K::Down => self.host_index = (self.host_index + 1).min(last),
            K::Home => self.host_index = 0,
            K::End => self.host_index = last,
            K::Enter if self.host_index == 0 => self.local_shells = true,
            K::Left | K::Right | K::Enter => {
                let current = self
                    .draft
                    .ssh_hosts
                    .iter()
                    .position(|v| v == &self.draft.launch_host)
                    .map_or(0, |i| i + 1);
                let i = match code {
                    K::Left => (current + last) % (last + 1),
                    K::Right => (current + 1) % (last + 1),
                    _ => self.host_index,
                };
                self.draft.launch_host = if i == 0 {
                    String::new()
                } else {
                    self.host_name(i, l).to_owned()
                };
                self.recount();
            }
            K::Delete if self.host_index > 0 => {
                let address = self.draft.ssh_hosts.remove(self.host_index - 1);
                self.probes.remove(&address);
                if address == self.draft.launch_host {
                    self.draft.launch_host.clear();
                }
                self.host_index -= 1;
                self.recount();
            }
            K::Char('p' | 'P' | 'п' | 'П') if self.host_index > 0 => {
                let address = self.host_name(self.host_index, l).to_owned();
                if self.probes.get(&address).is_some_and(|r| r.get().is_none()) {
                    return;
                }
                let result = std::sync::Arc::new(std::sync::OnceLock::new());
                self.probes.insert(address.clone(), result.clone());
                std::thread::spawn(move || {
                    let ok = address.to_socket_addrs().ok().is_some_and(|mut addrs| {
                        addrs
                            .any(|a| TcpStream::connect_timeout(&a, Duration::from_secs(3)).is_ok())
                    });
                    let _ = result.set(ok);
                });
            }
            _ => (),
        }
    }
}
