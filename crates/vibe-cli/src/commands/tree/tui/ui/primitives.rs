#![deny(unsafe_code)]
//! Small, composable render-only primitives and transient notifications.
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-cli/PROP-037#components");

use std::time::{Duration, Instant};

use ratatui_core::{buffer::Buffer, layout::Rect, style::Style};

use super::super::theme::{Role, Theme};
use crate::commands::tg_i18n::UiLang;

fn write_row(buf: &mut Buffer, area: Rect, row: u16, text: &str, style: Style) {
    if row < area.height && area.width > 0 {
        buf.set_stringn(area.x, area.y + row, text, usize::from(area.width), style);
    }
}

/// A padded semantic label.
#[derive(Debug, Clone)]
pub struct Badge {
    label: String,
    role: Role,
}

impl Badge {
    fn new(label: impl Into<String>, role: Role) -> Self {
        Self {
            label: label.into(),
            role,
        }
    }
    pub fn neutral(label: impl Into<String>) -> Self {
        Self::new(label, Role::Muted)
    }
    pub fn accent(label: impl Into<String>) -> Self {
        Self::new(label, Role::Accent)
    }
    pub fn success(label: impl Into<String>) -> Self {
        Self::new(label, Role::Foam)
    }
    pub fn warning(label: impl Into<String>) -> Self {
        Self::new(label, Role::Gold)
    }
    pub fn danger(label: impl Into<String>) -> Self {
        Self::new(label, Role::Love)
    }

    pub fn render(&self, area: Rect, buf: &mut Buffer, theme: &Theme) {
        // Brackets preserve the chip shape even on monochrome terminals.
        let text = if theme.tier() == super::super::theme::Tier::T0 {
            format!("[ {} ]", self.label)
        } else {
            format!(" {} ", self.label)
        };
        write_row(buf, area, 0, &text, theme.badge(self.role));
    }
}

/// Semantic state of a status pill.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusState {
    Active,
    Inactive,
    Warning,
    Danger,
    Info,
}

/// A status marker and label, distinguishable without colour.
#[derive(Debug, Clone)]
pub struct StatusPill {
    label: String,
    state: StatusState,
}

impl StatusPill {
    pub fn new(label: impl Into<String>, state: StatusState) -> Self {
        Self {
            label: label.into(),
            state,
        }
    }
    pub fn render(&self, area: Rect, buf: &mut Buffer, theme: &Theme) {
        let (marker, style) = match self.state {
            StatusState::Active => ("●", theme.success()),
            StatusState::Inactive => ("○", theme.dim()),
            StatusState::Warning => ("●", theme.warning()),
            StatusState::Danger => ("●", theme.danger()),
            StatusState::Info => ("●", theme.accent()),
        };
        let marker = if theme.tier() == super::super::theme::Tier::T0 {
            if self.state == StatusState::Inactive {
                "o"
            } else {
                "*"
            }
        } else {
            marker
        };
        write_row(buf, area, 0, &format!("{marker} {}", self.label), style);
    }
}

/// Title with a horizontal rule.
#[derive(Debug, Clone)]
pub struct SectionHeader {
    title: String,
}
impl SectionHeader {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
        }
    }
    pub fn render(&self, area: Rect, buf: &mut Buffer, theme: &Theme) {
        if area.width == 0 || area.height == 0 {
            return;
        }
        let rule = if theme.tier() == super::super::theme::Tier::T0 {
            "-"
        } else {
            "─"
        };
        let line = rule.repeat(usize::from(area.width));
        write_row(buf, area, 0, &line, theme.border());
        if area.width > 4 {
            let title = format!(" {} ", self.title);
            buf.set_stringn(
                area.x + 4,
                area.y,
                title,
                usize::from(area.width - 4),
                theme.title(),
            );
        }
    }
}

/// A centred explanation for an empty view.
#[derive(Debug, Clone)]
pub struct EmptyState {
    icon: String,
    title: String,
    explanation: String,
    action: Option<String>,
}
impl EmptyState {
    pub fn new(title: impl Into<String>, explanation: impl Into<String>) -> Self {
        Self {
            icon: "◇".into(),
            title: title.into(),
            explanation: explanation.into(),
            action: None,
        }
    }
    pub fn with_icon(mut self, icon: impl Into<String>) -> Self {
        self.icon = icon.into();
        self
    }
    pub fn with_action(mut self, action: impl Into<String>) -> Self {
        self.action = Some(action.into());
        self
    }
    pub fn render(&self, area: Rect, buf: &mut Buffer, theme: &Theme) {
        let count = if self.action.is_some() { 4 } else { 3 };
        let start = area.height.saturating_sub(count) / 2;
        let icon = if theme.tier() == super::super::theme::Tier::T0 {
            "o"
        } else {
            &self.icon
        };
        let rows = [
            (icon, theme.accent()),
            (self.title.as_str(), theme.title()),
            (self.explanation.as_str(), theme.dim()),
            (self.action.as_deref().unwrap_or(""), theme.key()),
        ];
        for (i, (text, style)) in rows.into_iter().take(usize::from(count)).enumerate() {
            let row = start + i as u16;
            if row >= area.height || area.width == 0 {
                continue;
            }
            // set_stringn handles display-width truncation; char count is only a centring estimate.
            let len = text.chars().count().min(usize::from(area.width)) as u16;
            let x = area.x + area.width.saturating_sub(len) / 2;
            buf.set_stringn(x, area.y + row, text, usize::from(area.right() - x), style);
        }
    }
}

/// Notification severity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Success,
    Warning,
    Error,
}

/// A non-blocking notification with an explicit expiry time.
#[derive(Debug, Clone)]
pub struct Toast {
    message: String,
    kind: ToastKind,
    created: Instant,
    ttl: Duration,
}
impl Toast {
    pub fn new(message: impl Into<String>, kind: ToastKind, ttl: Duration) -> Self {
        Self {
            message: message.into(),
            kind,
            created: Instant::now(),
            ttl,
        }
    }
    pub(crate) fn pill(&self, area: Rect) -> Rect {
        let w = (ratatui_core::text::Span::raw(&self.message)
            .width()
            .saturating_add(4))
        .min(area.width as usize) as u16;
        Rect::new(
            area.right() - w,
            area.bottom().saturating_sub(1),
            w,
            area.height.min(1),
        )
    }
    pub fn is_expired(&self) -> bool {
        self.is_expired_at(Instant::now())
    }
    pub fn is_expired_at(&self, now: Instant) -> bool {
        now.checked_duration_since(self.created)
            .is_some_and(|elapsed| elapsed >= self.ttl)
    }
    pub fn render(&self, area: Rect, buf: &mut Buffer, theme: &Theme) {
        let (prefix, style) = match self.kind {
            ToastKind::Info => ("i", theme.accent()),
            ToastKind::Success => ("+", theme.success()),
            ToastKind::Warning => ("!", theme.warning()),
            ToastKind::Error => ("!", theme.danger()),
        };
        let style = Style::reset().patch(style);
        write_row(buf, area, 0, &format!(" {prefix} {} ", self.message), style);
    }
}

/// Format bytes in binary units, localizing unit labels.
#[must_use]
pub fn format_bytes(bytes: u64, lang: UiLang) -> String {
    let units = match lang {
        UiLang::En => ["B", "KiB", "MiB", "GiB"],
        UiLang::Ru => ["Б", "КиБ", "МиБ", "ГиБ"],
    };
    let mut unit = 0;
    let mut divisor = 1_u64;
    while unit < 3 && bytes / divisor >= 1024 {
        divisor *= 1024;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} {}", units[unit])
    } else {
        format!("{:.1} {}", bytes as f64 / divisor as f64, units[unit])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui_core::layout::Position;
    #[test]
    fn bytes_use_binary_localized_units() {
        assert_eq!(format_bytes(0, UiLang::En), "0 B");
        assert_eq!(format_bytes(1536, UiLang::En), "1.5 KiB");
        assert_eq!(format_bytes(1048576, UiLang::Ru), "1.0 МиБ");
        assert_eq!(format_bytes(1073741824, UiLang::Ru), "1.0 ГиБ");
    }
    #[test]
    fn badge_and_empty_state_render() {
        let theme = Theme::default();
        let mut buf = Buffer::empty(Rect::new(0, 0, 20, 6));
        Badge::danger("Stop").render(Rect::new(0, 0, 10, 1), &mut buf, &theme);
        assert_eq!(buf[Position::new(1, 0)].symbol(), "S");
        assert_eq!(buf[Position::new(1, 0)].bg, theme.color(Role::Love));
        EmptyState::new("Empty", "No items")
            .with_action("[a] Add")
            .render(Rect::new(0, 1, 20, 5), &mut buf, &theme);
        assert_eq!(buf[Position::new(9, 1)].symbol(), "◇");
    }
    #[test]
    fn toast_expires_at_deadline() {
        let toast = Toast::new("Saved", ToastKind::Success, Duration::from_secs(2));
        assert!(!toast.is_expired_at(toast.created + Duration::from_secs(1)));
        assert!(toast.is_expired_at(toast.created + Duration::from_secs(2)));
    }
}
