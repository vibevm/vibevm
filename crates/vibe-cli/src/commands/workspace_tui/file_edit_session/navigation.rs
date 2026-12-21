#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::ui::editor::{
    AnchoredNavLocation, NavResolution,
    anchors::{Bias, Unit},
    anchors_l2_l3::compute_fingerprint,
};
impl FileEditSession {
    pub(super) fn anchored(&mut self, location: NavLocation) -> AnchoredNavLocation {
        let doc = self.editor.document();
        self.anchors.sync(doc);
        let p = &location.position;
        let at = doc.line_col_to_char(p.line, p.col);
        let bias = (Bias::Right, Bias::Right);
        let id = self.anchors.insert(at..at, Unit::Chars, bias);
        let fp = compute_fingerprint(at..at, Unit::Chars, bias, doc.rope(), &Default::default());
        AnchoredNavLocation {
            location,
            anchor_id: Some(id),
            fingerprint: Some(fp),
        }
    }
    pub(super) fn push_nav(&mut self, nav: &mut NavigationStack, position: EditorPosition) {
        let entry = self.anchored(NavLocation {
            path: self.path.clone(),
            position,
        });
        nav.push_anchored(entry.location, entry.anchor_id, entry.fingerprint);
        nav.retain_live(&mut self.anchors);
    }
    pub(super) fn detach(&self, nav: &mut NavigationStack) {
        nav.detach_path_to_fingerprints(&self.path, |id, _| {
            let a = self.anchors.get(id)?;
            Some(compute_fingerprint(
                a.range.clone(),
                a.unit,
                a.bias,
                self.editor.stats_rope(),
                &Default::default(),
            ))
        });
    }
    pub(super) fn resolve_jump(
        &mut self,
        nav: &mut NavigationStack,
        here: AnchoredNavLocation,
        back: bool,
        lang: UiLang,
    ) -> EditorPosition {
        let resolve = |entry: AnchoredNavLocation| {
            entry.resolve(self.editor.stats_rope(), Some(&self.anchors))
        };
        let dest = if back {
            nav.back_resolved(here, resolve)
        } else {
            nav.forward_resolved(here, resolve)
        }
        .expect("destination checked before opening");
        match dest.resolution {
            NavResolution::Approximate => self
                .shell
                .set_notice(lang.tr("Approximate position", "Примерная позиция")),
            NavResolution::Lost => self.shell.set_notice(lang.tr(
                "Position lost; using saved line",
                "Позиция потеряна, переход к сохранённой строке",
            )),
            _ => {}
        }
        dest.location.position
    }
}
