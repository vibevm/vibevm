#![deny(unsafe_code)]
use super::*;

impl RulerState {
    pub(crate) fn layout_drag(&self) -> Option<DocLayoutDelta> {
        self.drag?;
        self.focus?.layout().then(|| self.preview())
    }

    #[cfg(test)]
    pub fn status_hint(&self, l: UiLang) -> Option<String> {
        self.hint(l, None)
    }
    pub(crate) fn frame_hint(&self, l: UiLang, sheet: SheetPlan) -> Option<String> {
        self.hint(l, Some(sheet))
    }
    fn hint(&self, l: UiLang, sheet: Option<SheetPlan>) -> Option<String> {
        let h = self.focus?;
        let d = self.draft;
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
            width(d.width(), sheet.map_or(u16::MAX, |p| p.paper().width)),
            l.tr("text", "текст"),
            width(
                d.text_width.into(),
                sheet.map_or(u16::MAX, |p| p.text.width)
            )
        );
        let name = match h {
            LeftEdge | RightEdge => {
                let (name, x) = if h == LeftEdge {
                    (
                        l.tr("Left sheet edge", "Левый край листа"),
                        d.sheet_left_offset,
                    )
                } else {
                    (
                        l.tr("Right sheet edge", "Правый край листа"),
                        d.sheet_right_offset,
                    )
                };
                if self.drag.is_some() {
                    format!("{name}: {x:+} {}", l.tr("from center", "от центра"))
                } else {
                    name.to_owned()
                }
            }
            ListMarker | ListText => format!(
                "{}: {} {}",
                if h == ListMarker {
                    l.tr("▼ list indent", "▼ отступ пункта")
                } else {
                    l.tr("▲ text indent", "▲ отступ текста")
                },
                l.tr("Level", "Уровень"),
                self.level()
            ),
            TableColumn(n) => format!(
                "{} {n}: {} {}",
                l.tr("Column", "Столбец"),
                l.tr("width", "ширина"),
                self.column_width(n)
            ),
            _ => {
                let i = margin_index(h);
                let name = [
                    l.tr("Left margin", "Поле слева"),
                    l.tr("Right margin", "Поле справа"),
                    l.tr("Top margin", "Поле сверху"),
                    l.tr("Bottom margin", "Поле снизу"),
                ][i];
                format!("{name}: {}", d.margins[i])
            }
        };
        if self.drag.is_none() {
            let name = match h {
                ListMarker | ListText | TableColumn(_) => {
                    name.split_once(": ").map_or(name.as_str(), |(n, _)| n)
                }
                _ => &name,
            };
            let keys = l.tr(
                "←/→: move · Tab: next · Esc: exit",
                "←/→: сдвиг · Tab: далее · Esc: выйти",
            );
            let lock = if self.locked {
                l.tr("lock on", "замок закрыт")
            } else {
                l.tr("lock off", "замок открыт")
            };
            let hint = format!("{name} · {keys} · {lock}: Ctrl+L");
            let full = format!("{hint} · {sizes}");
            return Some(
                if sheet.is_some_and(|p| full.chars().count() > usize::from(p.area.width)) {
                    hint
                } else {
                    full
                },
            );
        }
        let keys = l.tr(
            "Ctrl: this side only · Esc: cancel",
            "Ctrl: только эта сторона · Esc: отменить",
        );
        let full = format!("{name} · {sizes} · {keys}");
        if sheet.is_some_and(|p| full.chars().count() > usize::from(p.area.width)) {
            return Some(format!(
                "{name} · {sizes} · {}",
                l.tr("Ctrl: side · Esc: cancel", "Ctrl: край · Esc: отмена")
            ));
        }
        Some(full)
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
