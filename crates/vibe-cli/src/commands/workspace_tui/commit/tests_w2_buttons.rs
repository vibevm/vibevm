#![deny(unsafe_code)]
use super::button_lines;
use crate::commands::{
    tg_i18n::UiLang, tree::tui::theme::Theme, workspace_tui::commit::CommitScreenState,
};
use ratatui_core::{buffer::Buffer, layout::Rect};

#[test]
fn russian_commit_and_push_button_matches_message_hint() {
    let mut state = CommitScreenState::default();
    state.focus_message();
    for (w, h) in [(80, 24), (120, 36)] {
        let frame = super::super::tests::render(&state, UiLang::Ru, w, h, "Ctrl+S");
        assert!(frame.contains("[ Коммит (Ctrl+S) ]"), "{frame}");
        assert!(frame.contains("[ Коммит и отправка ]"), "{frame}");
        assert!(frame.contains("Ctrl+Shift+K: Коммит и отправка"), "{frame}");
        assert!(!frame.contains("[ Коммит и Push ]"), "{frame}");
    }
}

#[test]
fn w2_commit_button_lines_have_blank_line_after_amend_centered_row_and_reason_below() {
    let state = CommitScreenState::default();
    let theme = Theme::default();

    // Wide left column (50 cols): Amend, blank line, single centered button row, reason below.
    let lines = button_lines(
        &state,
        50,
        &theme,
        UiLang::En,
        "Ctrl+S",
        Some("Select files to commit"),
    );
    assert_eq!(lines.len(), 4, "expected Amend + blank + buttons + reason");
    let row0 = lines[0].to_string();
    let row1 = lines[1].to_string();
    let row2 = lines[2].to_string();
    let row3 = lines[3].to_string();

    assert!(
        row0.starts_with("[ ] Amend"),
        "row0 must be left-aligned Amend: {row0:?}"
    );
    assert!(
        row1.trim().is_empty(),
        "row1 must be blank separator line: {row1:?}"
    );
    assert!(
        row2.contains("[ Commit (Ctrl+S) ]") && row2.contains("[ Commit and Push ]"),
        "row2 must hold both buttons on one row: {row2:?}"
    );
    let leading = row2.chars().take_while(|&c| c == ' ').count();
    let content_len = row2.trim().chars().count();
    let expected_pad = (50usize.saturating_sub(content_len)) / 2;
    assert_eq!(
        leading, expected_pad,
        "button row must be centered in 50-col column: row2={row2:?}"
    );
    assert!(
        row3.contains("Select files to commit"),
        "reason line must stay below buttons: {row3:?}"
    );
}

#[test]
fn w2_commit_narrow_screen_keeps_wrapped_centered_buttons_and_reason_visible() {
    let mut state = CommitScreenState::default();
    state.seed_for_cache_test();
    let theme = Theme::default();
    let area = Rect::new(0, 0, 60, 24);
    let mut buf = Buffer::empty(area);
    state.draw(area, &mut buf, &theme, UiLang::En, "Ctrl+Enter");

    let rendered: Vec<String> = (0..area.height)
        .map(|y| {
            (0..area.width)
                .map(|x| buf[(x, y)].symbol())
                .collect::<String>()
        })
        .collect();
    let full = rendered.join("\n");
    assert!(
        full.contains("[ ] Amend"),
        "Amend missing at 60x24:\n{full}"
    );
    assert!(
        full.contains("[ Commit (Ctrl+Enter) ]"),
        "Commit button missing at 60x24:\n{full}"
    );
    assert!(
        full.contains("[ Commit and Push ]"),
        "Commit and Push button missing at 60x24:\n{full}"
    );
    let amend_y = rendered
        .iter()
        .position(|l| l.contains("[ ] Amend"))
        .unwrap();
    let commit_y = rendered
        .iter()
        .position(|l| l.contains("[ Commit (Ctrl+Enter) ]"))
        .unwrap();
    assert!(
        commit_y >= amend_y + 2,
        "must have a blank row between Amend (y={amend_y}) and Commit button (y={commit_y})"
    );
}

#[test]
fn w2_commit_100x24_left_pane_wraps_centered_buttons_and_keeps_fifth_notice_row_visible() {
    let mut state = CommitScreenState::default();
    state.seed_for_cache_test();
    state.notice = Some("Check notice".into());
    let theme = Theme::default();
    let area = Rect::new(0, 0, 100, 24);
    let mut buf = Buffer::empty(area);
    state.draw(area, &mut buf, &theme, UiLang::En, "Ctrl+Enter");

    // At 100x24 split layout, left pane width = 100 * 38 / 100 = 38 cols (< 44 min single-row).
    let left_rows: Vec<String> = (0..area.height)
        .map(|y| (0..38).map(|x| buf[(x, y)].symbol()).collect::<String>())
        .collect();
    let amend_y = left_rows
        .iter()
        .position(|l| l.contains("[ ] Amend"))
        .expect("Amend row in 38-col left pane");
    assert!(
        left_rows[amend_y + 1].trim().is_empty(),
        "blank row expected after Amend: {:?}",
        left_rows[amend_y + 1]
    );
    let commit_row = &left_rows[amend_y + 2];
    let push_row = &left_rows[amend_y + 3];
    let notice_row = &left_rows[amend_y + 4];

    assert!(
        commit_row.contains("[ Commit (Ctrl+Enter) ]"),
        "wrapped Commit row expected at Amend+2: {commit_row:?}"
    );
    assert_eq!(
        commit_row.chars().take_while(|&c| c == ' ').count(),
        7,
        "23-col Commit button centered in 38 cols needs 7 leading spaces: {commit_row:?}"
    );
    assert!(
        push_row.contains("[ Commit and Push ]"),
        "wrapped Commit and Push row expected at Amend+3: {push_row:?}"
    );
    assert_eq!(
        push_row.chars().take_while(|&c| c == ' ').count(),
        9,
        "19-col Commit and Push button centered in 38 cols needs 9 leading spaces: {push_row:?}"
    );
    assert!(
        notice_row.contains("Check notice"),
        "5th notice row must not be clipped at Amend+4: {notice_row:?}"
    );
}
