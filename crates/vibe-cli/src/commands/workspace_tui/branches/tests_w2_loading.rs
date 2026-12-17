use super::super::*;
use ratatui_core::{buffer::Buffer, layout::Rect};

#[test]
fn w2_loading_branches_is_centered_vertically_and_horizontally_in_muted_style() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = BranchesState::new(dir.path().to_path_buf());
    state.start_refresh(dir.path());
    assert!(state.inventory.is_none() && state.is_loading());

    let area = Rect::new(0, 0, 100, 24);
    let mut buf = Buffer::empty(area);
    let theme = Theme::default();
    state.draw(area, &mut buf, &theme, UiLang::En);

    let rows: Vec<String> = (0..area.height)
        .map(|y| {
            (0..area.width)
                .map(|x| buf[(x, y)].symbol())
                .collect::<String>()
        })
        .collect();
    let found_y = rows
        .iter()
        .position(|line| line.contains("Loading branches…"))
        .expect("Loading branches… must render while loading");

    // Must be vertically centered inside the panel, not pinned to the top row (y <= 3).
    assert!(
        found_y >= 8 && found_y <= 16,
        "Loading branches… must be vertically centered in 24-row screen, found at y={found_y}"
    );
    let found_x = (0..area.width)
        .find(|&x| {
            (x..area.width)
                .map(|cx| buf[(cx, found_y as u16)].symbol())
                .collect::<String>()
                .starts_with("Loading branches…")
        })
        .expect("loading text column");
    assert!(
        found_x >= 10,
        "Loading branches… must be horizontally centered inside left panel, found at x={found_x}"
    );
    assert_eq!(
        buf[(found_x, found_y as u16)].fg,
        theme.dim().fg.unwrap(),
        "Loading branches… must use muted theme.dim() foreground"
    );
}
