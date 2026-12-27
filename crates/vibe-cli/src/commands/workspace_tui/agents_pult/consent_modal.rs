#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A08-pult-and-sets#consent"
);
use super::*;
use crate::commands::tree::tui::ui::system::modal::*;
use sha2::{Digest, Sha256};
use vibe_agents::hooks::installer::{Batch, ConsentPlan};
pub struct ConsentModal {
    approve: bool,
    plan: ConsentPlan,
    batch: Option<Batch>,
    row: usize,
    scroll: usize,
}
impl ConsentModal {
    pub fn new(plan: ConsentPlan) -> Self {
        Self {
            plan,
            approve: false,
            batch: None,
            row: 0,
            scroll: 0,
        }
    }
    pub(super) fn key(&mut self, k: KeyEvent) -> bool {
        match k.code {
            K::Esc => return false,
            K::PageUp => self.scroll = self.scroll.saturating_sub(5),
            K::PageDown => self.scroll = self.scroll.saturating_add(5),
            K::Char('r' | 'R' | 'к' | 'К') if self.batch.is_some() => {
                if let Some(batch) = self.plan.retry(self.batch.as_ref().unwrap()) {
                    self.batch = Some(batch);
                    self.scroll = 0
                }
            }
            K::Enter if self.batch.is_some() => return false,
            K::Enter if !self.approve => return false,
            K::Tab | K::Left | K::Right if self.batch.is_none() => self.approve = !self.approve,
            _ if self.batch.is_some() => {}
            K::Enter
                if k.kind == KeyEventKind::Press
                    && self.plan.targets().iter().any(|t| t.selected) =>
            {
                self.batch = Some(self.plan.install(true));
                self.scroll = 0
            }
            _ => {
                let detected: Vec<_> = self
                    .plan
                    .targets()
                    .iter()
                    .filter(|t| t.detected)
                    .map(|t| (t.provider, t.selected))
                    .collect();
                if detected.is_empty() {
                    return true;
                }
                match k.code {
                    K::Down => self.row = (self.row + 1) % detected.len(),
                    K::Up => self.row = (self.row + detected.len() - 1) % detected.len(),
                    K::Char(' ') => {
                        let (provider, on) = detected[self.row];
                        self.approve = false;
                        self.plan.select(provider, !on)
                    }
                    _ => return true,
                }
                self.scroll = 0
            }
        }
        true
    }
    pub(super) fn draw(&self, p: &mut Paint, a: Rect) {
        if self.batch.is_none() {
            self.preview(p, a);
            return;
        }
        p.clear(a);
        let iris = p.style(Role::Iris);
        let h = a.height as usize;
        let mut y = 1;
        let mut lines = vec![];
        let foot = if let Some(batch) = &self.batch {
            let failed = batch.results.iter().any(|r| r.state == "error");
            p.line(
                a,
                0,
                p.tr("Hook installation", "Установка хуков"),
                if failed { p.theme.danger() } else { iris },
            );
            for r in &batch.results {
                let state = match r.state {
                    "error" => {
                        let reason = match r.failure_kind {
                            Some("parse") => {
                                p.tr("parse or symlink error", "ошибка разбора или симлинк")
                            }
                            Some("write") if r.detail.contains("Free disk space") => {
                                p.tr("disk full", "нет места на диске")
                            }
                            Some("write") if r.detail.contains("Check configuration and retry") => {
                                p.tr("write failed", "ошибка записи")
                            }
                            Some("write") => p.tr("no write permission", "нет прав на запись"),
                            Some("read") => p.tr(
                                "cannot read configuration",
                                "не удалось прочитать настройки",
                            ),
                            Some("race") => p.tr("concurrent edit", "одновременное изменение"),
                            _ => p.tr("installation failed", "не удалось установить хуки"),
                        };
                        format!("{}: {reason}", p.tr("error", "ошибка"))
                    }
                    "skipped" => p.tr("skipped", "пропущено").into(),
                    "installed" => p.tr("installed", "установлено").into(),
                    other => other.into(),
                };
                lines.push(format!(
                    "{}  {state} {} {}",
                    r.provider.slug(),
                    p.glyph("-", "—"),
                    r.config_path.display()
                ));
            }
            if failed {
                p.tr("R Retry   Esc Dismiss", "К Повторить   Esc Закрыть")
            } else {
                p.tr("Esc Dismiss", "Esc Закрыть")
            }
        } else {
            return;
        };
        let mut wrapped = vec![];
        for l in lines.join("\n").lines() {
            for c in l.chars().collect::<Vec<_>>().chunks(a.width as usize) {
                wrapped.push(c.iter().collect::<String>())
            }
        }
        let count = h.saturating_sub(y + 1);
        let skip = self.scroll.min(wrapped.len().saturating_sub(count));
        for (i, l) in wrapped.iter().skip(skip).take(count).enumerate() {
            p.line(a, y + i, l, p.theme.text())
        }
        p.line(a, h - 1, foot, iris)
    }
}

mod review;
pub use review::Review;
