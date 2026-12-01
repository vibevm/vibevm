//! Exact visible action labels, with modal input kept inside its current owner.
use super::*;
use crate::commands::tree::tui::ui::hit_map::{HitMap, HitTarget};

pub(super) fn label_hits(
    area: Rect,
    buf: &Buffer,
    label: &str,
    target: HitTarget,
    hits: &mut HitMap,
) {
    let width = ratatui_core::text::Line::raw(label).width() as u16;
    if width == 0 || width > area.width {
        return;
    }
    for y in area.y..area.bottom() {
        for x in area.x..=area.right().saturating_sub(width) {
            let visible: String = (x..x + width).map(|col| buf[(col, y)].symbol()).collect();
            if visible == label {
                hits.push(Rect::new(x, y, width, 1), target);
            }
        }
    }
}

impl PackageCard {
    pub(in crate::commands::workspace_tui::repos) fn draw_with_hits(
        &mut self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        lang: UiLang,
        preview: &super::super::preview::View,
        hits: &mut HitMap,
    ) {
        hits.block(area);
        if self.message.draw_editor(area, buf, theme, lang) {
            return;
        }
        render::draw_with_hits(self, area, buf, theme, lang, preview, hits);
    }

    pub(in crate::commands::workspace_tui::repos) fn mouse_action(
        &mut self,
        index: usize,
        approve: Option<bool>,
        lang: UiLang,
    ) -> CardEvent {
        if self.message.editor_active() {
            return CardEvent::Keep;
        }
        if let Some(approve) = approve {
            if self.dialog.is_none() {
                return CardEvent::Keep;
            }
            // Exactly one local reducer call. No key is delivered to a parent/new modal.
            self.confirm = approve;
            return self.handle_dialog(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE), lang);
        }
        if self.dialog.is_some() || !self.editing {
            return CardEvent::Keep;
        }
        if index >= self.fields() {
            return CardEvent::Keep;
        }
        self.focus = index;
        self.text_edit = None;
        if index == self.save_focus() {
            self.request_save(lang);
        } else if index == self.save_focus() + 1 {
            return self.handle(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE), lang);
        } else if index == 3
            || index == self.save_focus().saturating_sub(1)
            || (self.replace && matches!(index, 5 | 6))
        {
            self.edit_field(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
        }
        CardEvent::Keep
    }
}

impl super::super::ReposState {
    pub(crate) fn mouse_package(&mut self, index: usize, approve: Option<bool>, lang: UiLang) {
        if self.profile.share.is_some() || self.preview.full {
            return;
        }
        let event = match self.profile.card.as_mut() {
            Some(card) => card.mouse_action(index, approve, lang),
            None => return,
        };
        self.profile_event(event, lang);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn complete_label_only_and_adjacent_padding_is_not_clickable() {
        let area = Rect::new(0, 0, 24, 2);
        let mut buf = Buffer::empty(area);
        buf.set_string(2, 0, "[ Save ]", ratatui_core::style::Style::default());
        let mut hits = HitMap::default();
        hits.block(area);
        label_hits(
            area,
            &buf,
            "[ Save ]",
            HitTarget::PackageField(2),
            &mut hits,
        );
        assert_eq!(hits.hit(2, 0), Some(HitTarget::PackageField(2)));
        assert_eq!(hits.hit(9, 0), Some(HitTarget::PackageField(2)));
        assert_eq!(hits.hit(10, 0), Some(HitTarget::Block));
        label_hits(
            Rect::new(0, 0, 8, 1),
            &buf,
            "[ Save ]",
            HitTarget::PackageField(3),
            &mut hits,
        );
        assert_eq!(hits.hit(2, 0), Some(HitTarget::PackageField(2)));
    }
}
