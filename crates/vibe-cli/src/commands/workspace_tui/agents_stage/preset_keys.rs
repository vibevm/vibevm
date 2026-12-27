#![deny(unsafe_code)]
use super::*;
use vibe_settings::agents::{Kind, Origin, PresetScope};
impl Stage {
    pub fn edit_preset(&mut self, slot: Option<char>) {
        let Some(key) = slot.or_else(|| {
            "абвгдежзийклмнопрстуфхцчшщъыьэюя"
                .chars()
                .find(|c| !self.slots.contains_key(c))
        }) else {
            self.status = if self.ru {
                "Нет свободных ячеек"
            } else {
                "No free slots"
            }
            .into();
            return;
        };
        let mut d = Dialog::new(if self.ru {
            "Заготовка · Enter — сохранить"
        } else {
            "Preset · Enter — save"
        });
        d.rename = Some(
            self.slots
                .get(&key)
                .map(|p| p.text.clone())
                .unwrap_or_default(),
        );
        d.add(key.to_string(), Item::EditPreset(key));
        self.dialog = Some(d);
    }
    pub(super) fn preset_key(&mut self, d: &mut Dialog, k: KeyEvent) -> bool {
        let Some((_, item)) = d.rows.get(d.index) else {
            return false;
        };
        if let Item::EditPreset(key) = item
            && k.code == K::Enter
        {
            let text = d.rename.take().unwrap_or_default();
            if !text.trim().is_empty() && !text.contains(['\x1b', '\0']) {
                let shell = self
                    .layout
                    .current()
                    .and_then(|id| self.sessions.get(id))
                    .is_some_and(|s| s.shell);
                let p = self
                    .slots
                    .entry(*key)
                    .or_insert_with(|| vibe_settings::agents::Preset {
                        slot: *key,
                        id: format!("preset-{key}"),
                        label: text
                            .lines()
                            .next()
                            .unwrap_or_default()
                            .chars()
                            .take(80)
                            .collect(),
                        text: String::new(),
                        kind: if shell {
                            Kind::ShellCommand
                        } else {
                            Kind::AgentPrompt
                        },
                        scope: PresetScope::Global,
                        enter: Some(false),
                        origin: Origin::User,
                    });
                p.text = text;
                self.requests.push_back(Request::SaveSettings);
            }
            return true;
        }
        if !matches!(item, Item::Slot(_) | Item::Run(..)) {
            return false;
        }
        match k.code {
            K::F(7) => self.edit_preset(None),
            K::F(4) => match item {
                Item::Slot(key) => self.edit_preset(Some(*key)),
                Item::Run(_, q) => {
                    self.edit_preset(None);
                    if let Some(d) = &mut self.dialog {
                        d.rename = Some(q.text.clone());
                    }
                }
                _ => return false,
            },
            K::Enter if k.modifiers == M::CONTROL => match item.clone() {
                Item::Slot(key) => {
                    if let Some(p) = self.slots.get(&key) {
                        let old = p.enter;
                        let next = !p.enter();
                        self.slots.get_mut(&key).unwrap().enter = Some(next);
                        self.run_slot(key);
                        self.slots.get_mut(&key).unwrap().enter = old;
                    }
                }
                Item::Run(t, mut q) => {
                    q.enter = !q.enter;
                    self.perform(Item::Run(t, q));
                }
                _ => return false,
            },
            _ => return false,
        }
        true
    }
}
