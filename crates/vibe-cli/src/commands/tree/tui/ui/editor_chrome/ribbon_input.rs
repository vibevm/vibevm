#![deny(unsafe_code)]
use super::*;

impl RibbonState {
    pub fn handle(&mut self, event: &Event, now: Instant) -> RibbonEvent {
        if let Event::Mouse(m) = event
            && m.kind == MouseEventKind::Down(MouseButton::Left)
        {
            if let Some(hit) = self.hit(m.column, m.row) {
                return self.choose(hit);
            }
            return if self.focused() {
                self.focus = Inactive;
                RibbonEvent::Consumed
            } else {
                RibbonEvent::Ignored
            };
        }
        let Event::Key(k) = event else {
            return RibbonEvent::Ignored;
        };
        if k.kind != KeyEventKind::Press {
            return if self.focused() {
                RibbonEvent::Consumed
            } else {
                RibbonEvent::Ignored
            };
        }
        if k.code == K::Esc {
            return self.escape(now);
        }
        self.last_esc_exit = None;
        let letter = match event_to_key(event).map(|key| key.code) {
            Some(vibe_actions::KeyCode::Char(c)) => Some(c.to_ascii_uppercase()),
            _ => None,
        };
        if matches!(
            (k.code, k.modifiers),
            (K::F(9), M::SHIFT) | (K::F(1), M::CONTROL)
        ) {
            return self.set_mode(
                if matches!(self.mode, RibbonMode::Full | RibbonMode::Compact) {
                    RibbonMode::Tabs
                } else {
                    self.expanded
                },
            );
        }
        if k.code == K::F(9) || (letter == Some('T') && k.modifiers == M::CONTROL) {
            return self.choose(if self.focused() {
                RibbonHit::All
            } else {
                RibbonHit::Entry
            });
        }
        if self.focus == TabStrip && letter == Some('Q') {
            return self.choose(RibbonHit::All);
        }
        let enter = matches!(k.code, K::Enter | K::Char(' '));
        let back = matches!(k.code, K::Left | K::Up | K::BackTab);
        let arrow = back || matches!(k.code, K::Right | K::Down | K::Tab);
        match self.focus {
            Inactive | TabStrip => {
                if self.focus == Inactive && k.modifiers != M::ALT {
                    return RibbonEvent::Ignored;
                }
                if letter.is_some()
                    && let Some(i) = self.tabs.iter().position(|t| t.physical() == letter)
                {
                    self.select(i)
                } else if self.focus == Inactive {
                    return RibbonEvent::Ignored;
                } else if enter || k.code == K::Down {
                    self.select(self.active_tab)
                } else if arrow {
                    self.hits.clear();
                    self.active_tab = step(self.active_tab, self.tabs.len(), back)
                }
            }
            TabBody { item_idx } => {
                let found = self
                    .tab()
                    .items()
                    .position(|c| Some(c.keytip.physical) == letter);
                if let Some(i) = found.or(enter.then_some(item_idx)) {
                    return self.choose(RibbonHit::Item(i));
                }
                if arrow {
                    self.focus = TabBody {
                        item_idx: self.navigate(item_idx, k.code, back),
                    }
                }
            }
            focus => {
                let mut commands = self.children();
                let idx = match focus {
                    FileMenu { idx } => {
                        commands = self.tabs[0].items().cloned().collect();
                        idx
                    }
                    StyleGallery { idx } => idx,
                    Dropdown { sub_idx, .. } => sub_idx,
                    _ => 0,
                };
                let mode = matches!(
                    focus,
                    Dropdown {
                        item_idx: COLLAPSE,
                        ..
                    }
                );
                let found = if mode {
                    "1234".chars().position(|c| Some(c) == letter)
                } else {
                    commands
                        .iter()
                        .position(|c| Some(c.keytip.physical) == letter)
                };
                if let Some(i) = found.or(enter.then_some(idx)) {
                    return self.choose(RibbonHit::Sub(i));
                }
                if arrow {
                    let idx = step(idx, if mode { 4 } else { commands.len() }, back);
                    self.focus = match focus {
                        FileMenu { .. } => FileMenu { idx },
                        StyleGallery { .. } => StyleGallery { idx },
                        Dropdown { item_idx, .. } => Dropdown {
                            item_idx,
                            sub_idx: idx,
                        },
                        _ => focus,
                    };
                }
            }
        }
        RibbonEvent::Consumed
    }
    pub(super) fn visible_items(&self) -> impl Iterator<Item = (usize, Rect)> + '_ {
        self.hits.iter().filter_map(|&(r, h)| match h {
            RibbonHit::Item(i) => Some((i, r)),
            _ => None,
        })
    }
    fn navigate(&self, i: usize, key: K, back: bool) -> usize {
        let mut starts = vec![];
        let mut n = 0;
        let visible: Vec<_> = self.visible_items().collect();
        for g in &self.tab().groups {
            if !g.commands.is_empty()
                && (visible.is_empty() || visible.iter().any(|&(j, _)| j == n))
            {
                starts.push(n);
            }
            n += g.commands.len();
        }
        if matches!(key, K::Tab | K::BackTab) && !starts.is_empty() {
            let group = starts.partition_point(|&j| j <= i).saturating_sub(1);
            return starts[step(group, starts.len(), back)];
        }
        let Some(&(_, r)) = visible.iter().find(|&&(j, _)| j == i) else {
            return visible.first().map_or_else(|| step(i, n, back), |p| p.0);
        };
        if matches!(key, K::Up | K::Down) {
            return visible
                .iter()
                .filter(|(_, p)| p.y != r.y)
                .min_by_key(|(_, p)| p.x.abs_diff(r.x))
                .map_or(i, |p| p.0);
        }
        let row: Vec<_> = visible
            .iter()
            .filter(|(_, p)| p.y == r.y)
            .map(|p| p.0)
            .collect();
        row[step(
            row.iter().position(|&j| j == i).unwrap_or(0),
            row.len(),
            back,
        )]
    }
}
