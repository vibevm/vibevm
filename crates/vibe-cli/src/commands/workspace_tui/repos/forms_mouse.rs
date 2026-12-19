#![deny(unsafe_code)]
//! Direct destructive actions never inject keys into the next input surface.
use super::*;

impl Form {
    #[expect(
        clippy::too_many_arguments,
        reason = "render context plus optional hit recorder"
    )]
    pub(in crate::commands::workspace_tui::repos) fn draw_with_hits(
        &self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        lang: UiLang,
        preview: &super::super::preview::View,
        raw: bool,
        hits: &mut crate::commands::tree::tui::ui::hit_map::HitMap,
    ) {
        self.draw_impl(area, buf, theme, lang, preview, raw, Some(hits));
    }

    pub(in crate::commands::workspace_tui::repos) fn mouse_danger(
        &mut self,
        prompt: u64,
        approve: bool,
        lang: UiLang,
    ) -> FormEvent {
        if self.danger.is_none() || self.prompt != prompt {
            return FormEvent::Keep;
        }
        let outcome = if approve {
            DangerOutcome::Confirmed
        } else {
            DangerOutcome::Cancelled
        };
        self.danger_outcome(outcome, lang)
    }

    pub(super) fn danger_outcome(&mut self, outcome: DangerOutcome, lang: UiLang) -> FormEvent {
        match outcome {
            DangerOutcome::Pending => FormEvent::Keep,
            DangerOutcome::Cancelled => FormEvent::Cancel,
            DangerOutcome::Confirmed => {
                self.danger = None;
                self.submit(lang)
            }
        }
    }
}

impl Form {
    fn mouse_field(&mut self, index: usize, option: Option<usize>, lang: UiLang) -> FormEvent {
        if self.danger.is_some() || self.message.editor_active() {
            return FormEvent::Keep;
        }
        if index == self.fields.len() {
            return self.submit(lang);
        }
        if index == self.fields.len() + 1 {
            return FormEvent::Cancel;
        }
        if !self
            .fields
            .get(index)
            .is_some_and(|field| self.field_visible(field))
        {
            return FormEvent::Keep;
        }
        self.focus = index;
        self.text_edit = None;
        match &mut self.fields[index].kind {
            FieldKind::Toggle(value) => *value = !*value,
            FieldKind::Choice { options, index } => {
                *index = option
                    .filter(|n| *n < options.len())
                    .unwrap_or_else(|| (*index + 1) % options.len().max(1));
            }
            _ => {}
        }
        self.refresh_defaults();
        self.refresh_base();
        self.error = None;
        FormEvent::Keep
    }
}

impl super::super::ReposState {
    pub(crate) fn mouse_form(&mut self, index: usize, option: Option<usize>, lang: UiLang) {
        let event = match self.form.as_mut() {
            Some(form) => form.mouse_field(index, option, lang),
            None => return,
        };
        self.mouse_form_event(event);
    }
    fn mouse_form_event(&mut self, event: FormEvent) {
        match event {
            FormEvent::Keep => {}
            FormEvent::Cancel => self.form = None,
            FormEvent::Submit(action) => {
                self.capture_publish_defaults();
                self.form = None;
                self.action = Some(action);
            }
        }
    }

    pub(crate) fn mouse_danger(&mut self, prompt: u64, approve: bool, lang: UiLang) {
        let event = match self.form.as_mut() {
            Some(form) => form.mouse_danger(prompt, approve, lang),
            None => return,
        };
        match event {
            FormEvent::Keep => {}
            FormEvent::Cancel => self.form = None,
            FormEvent::Submit(action) => {
                self.capture_publish_defaults();
                self.form = None;
                self.action = Some(action);
            }
        }
    }
}
