#![deny(unsafe_code)]
use super::*;

impl RulerState {
    pub(crate) fn layout_drag(&self) -> Option<DocLayoutDelta> {
        self.drag?;
        self.focus?.layout().then(|| self.preview())
    }

    pub(crate) fn frame_hint(&self, l: UiLang, sheet: SheetPlan) -> Option<String> {
        let h = self.focus?;
        let d = self.preview();
        let width = |saved: i32, visible: u16| {
            if i32::from(visible) < saved {
                format!("{saved} ({visible})")
            } else {
                saved.to_string()
            }
        };
        let sizes = format!(
            "{} {} · {} {}",
            l.tr("sheet", "лист"),
            width(d.width(), sheet.paper().width),
            l.tr("text", "текст"),
            width(d.text_width.into(), sheet.text.width)
        );
        if self.drag.is_some() {
            let value = if matches!(h, LeftEdge | RightEdge) {
                sizes
            } else {
                self.status_hint(l)?
            };
            return Some(format!(
                "{value} · {}",
                l.tr(
                    "Ctrl: this side only · Esc: cancel",
                    "Ctrl: только эта сторона · Esc: отменить"
                )
            ));
        }
        let lock = if self.locked {
            l.tr("locked", "закрыт")
        } else {
            l.tr("unlocked", "открыт")
        };
        let label = match h {
            LeftEdge => l.tr("Left", "Слева").to_owned(),
            RightEdge => l.tr("Right", "Справа").to_owned(),
            _ => self.status_hint(l)?,
        };
        let value = if matches!(h, LeftEdge | RightEdge | ListMarker | ListText) {
            format!("{label} · {sizes}")
        } else {
            label
        };
        Some(format!(
            "{value} · Tab · Esc · {} {lock} Ctrl+L",
            l.tr("Lock", "Замок")
        ))
    }
}

impl DocLayoutDelta {
    pub(crate) fn sheet(self, saved: SheetSpec) -> SheetSpec {
        SheetSpec {
            text_width: self.text_width,
            fit_to_window: false,
            pad_left: self.margins[0],
            pad_right: self.margins[1],
            sheet_left_offset: self.sheet_left_offset,
            sheet_right_offset: self.sheet_right_offset,
            ..saved
        }
    }
}
