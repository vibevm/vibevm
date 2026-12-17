use ratatui_core::{buffer::Buffer, layout::Rect};

use crate::commands::tree::tui::{
    theme::{PaletteName, Role, Theme, Tier},
    ui::scrim::ScrimCache,
};

#[test]
fn branch_tree_frame_uses_base_panel_so_empty_cells_stay_clean_under_scrim() {
    let area = Rect::new(0, 0, 24, 6);
    let theme = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let mut buf = Buffer::empty(area);
    let inner = super::frame(area, &mut buf, &theme, "Commits");
    assert_eq!(buf[(inner.x, inner.y)].bg, theme.color(Role::Base));

    let before = buf[(inner.x, inner.y)].clone();
    let mut cache = ScrimCache::new();
    cache.apply(area, Rect::default(), &mut buf, &theme);
    assert_eq!(buf[(inner.x, inner.y)], before);
}
