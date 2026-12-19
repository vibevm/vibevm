#![deny(unsafe_code)]
use super::*;
use crate::commands::tree::tui::theme::{PaletteName, SyntaxToken, Tier};

fn modal() -> ConflictResolverModal {
    ConflictResolverModal::new(
        "demo.rs".into(),
        "main".into(),
        "topic".into(),
        vec![ResolverChunk {
            id: 0,
            kind: ResolverChunkKind::Conflict,
            resolved: false,
            ours: vec!["let old = 1;".into(), format!("{}old", "x ".repeat(50))],
            theirs: vec!["let new = 1;".into(), format!("{}new", "x ".repeat(50))],
            result: vec!["let mid = 1;".into(), format!("{}mid", "x ".repeat(50))],
        }],
    )
}
fn draw(m: &ConflictResolverModal, t: &Theme, lang: UiLang, w: u16) -> Buffer {
    let mut b = Buffer::empty(Rect::new(0, 0, w, if w == 120 { 36 } else { 24 }));
    m.draw(b.area, &mut b, t, lang);
    b
}
fn line(b: &Buffer, y: u16) -> String {
    (0..b.area.width).map(|x| b[(x, y)].symbol()).collect()
}
fn key(m: &mut ConflictResolverModal, k: K) {
    m.handle_key(KeyEvent::new(k, M::NONE), UiLang::En);
}
#[test]
fn responsive_panes_signs_and_edges() {
    for tier in [Tier::T3, Tier::T0] {
        let t = Theme::new(PaletteName::MisanthropicDark, tier);
        for lang in [UiLang::En, UiLang::Ru] {
            for w in [120, 84, 64, 56] {
                let mut m = modal();
                let layouts: &[&str] = match w {
                    120 => &["~!~"],
                    56 => &["!", "~", "~"],
                    _ => &["!~", "!~"],
                };
                for signs in layouts {
                    let b = draw(&m, &t, lang, w);
                    let y = (0..b.area.height)
                        .find(|&y| line(&b, y).contains("let "))
                        .unwrap();
                    let width = w / signs.len() as u16;
                    for (i, s) in signs.chars().enumerate() {
                        let x = i as u16 * width + 1;
                        assert_eq!(b[(x, y)].symbol(), s.to_string(), "{}", line(&b, y));
                        assert_eq!(b[(x, y + 1)].symbol(), s.to_string());
                        assert_eq!(
                            b[(x + width - 3, y + 1)].symbol(),
                            match (tier == Tier::T0, s == '!') {
                                (true, true) => ">",
                                (true, false) => "*",
                                (false, true) => "…",
                                (false, false) => "»",
                            },
                            "{}",
                            line(&b, y + 1)
                        );
                    }
                    assert!(
                        line(&b, b.area.height - 1).ends_with(lang.tr("?: Help", "?: Справка"))
                    );
                    if tier == Tier::T0 && w == 120 {
                        let code = line(&b, y);
                        for word in ["{+old+}", "let mid", "{+new+}"] {
                            assert!(code.contains(word), "{code}");
                        }
                    }
                    key(&mut m, if w == 56 { K::Tab } else { K::Char('s') });
                }
            }
        }
    }
}
#[test]
fn result_uses_conflict_syntax_and_word_roles() {
    let t = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let mut m = modal();
    let b = draw(&m, &t, UiLang::En, 120);
    let y = (0..36).find(|&y| line(&b, y).contains("let mid")).unwrap();
    assert_eq!(Some(b[(41, y)].fg), t.diff_conflict_sign().fg);
    assert_eq!(b[(52, y)].bg, t.diff_conflict_bg());
    assert_eq!(
        Some(b[(52, y)].fg),
        t.diff_syntax_style(SyntaxToken::Keyword).fg
    );
    assert_eq!(b[(56, y)].bg, t.diff_conflict_bg());
    key(&mut m, K::Char('e'));
    key(&mut m, K::End);
    key(&mut m, K::Char(' '));
    key(&mut m, K::Char('7'));
    key(&mut m, K::Esc);
    let b = draw(&m, &t, UiLang::En, 120);
    let y = (0..36).find(|&y| line(&b, y).contains("let mid")).unwrap();
    assert_eq!(b[(41, y)].symbol(), "~");
    assert_eq!(b[(47, y)].bg, t.diff_modified_bg());
    assert!(matches!(
        m.handle_key(KeyEvent::new(K::Char('s'), M::CONTROL), UiLang::En),
        ResolverAction::SaveResolved(_)
    ));
}

fn merged_route() -> ConflictResolverModal {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let git = |args: &[&str]| {
        let output = std::process::Command::new("git")
            .current_dir(root)
            .args([
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.org",
                "-c",
                "commit.gpgSign=false",
            ])
            .args(args)
            .output()
            .unwrap();
        assert_eq!(
            output.status.code(),
            Some(i32::from(args[0] == "merge")),
            "{output:?}"
        );
    };
    git(&["init", "-b", "main"]);
    std::fs::create_dir(root.join("src")).unwrap();
    let commit = |policy: &str, limit: u32| {
        let source = format!(
            "use crate::Policy;\n\nfn policy() -> Policy {{\n    Policy::{policy}\n}}\n\n// Retries per request\n// for the active route.\n#[inline]\nfn limit() -> u32 {{\n    {limit}\n}}\n"
        );
        std::fs::write(root.join("src/route.rs"), source).unwrap();
        git(&["add", "src/route.rs"]);
        git(&["commit", "-m", policy]);
    };
    commit("Legacy", 10);
    git(&["branch", "feature"]);
    commit("Strict", 10);
    git(&["checkout", "feature"]);
    commit("Audit", 30);
    git(&["checkout", "main"]);
    git(&["merge", "feature"]);
    let repo = vibe_wt::RepoContext::discover(root).unwrap();
    let file =
        vibe_wt::git_client::inspect_three_way_conflict(&repo, root, "src/route.rs").unwrap();
    ConflictResolverModal::from_three_way(&file, "main".into(), "feature".into())
}

#[test]
fn real_merge_colors_against_index_ancestor_and_auto_keeps_conflict() {
    use ResolverChunkKind::*;
    let mut m = merged_route();
    let changed: Vec<_> = m
        .chunks
        .iter()
        .enumerate()
        .filter(|(_, c)| c.kind != Common)
        .map(|(i, c)| (i, c.kind))
        .collect();
    assert_eq!(
        changed.iter().map(|x| x.1).collect::<Vec<_>>(),
        [Conflict, TheirsOnly]
    );
    let [(a, _), (b, _)] = changed[..] else {
        unreachable!()
    };
    assert_eq!(m.chunk_bases[a], ["    Policy::Legacy"]);
    assert_eq!(m.chunk_bases[b], ["    10"]);
    assert!(m.highlights.chunks[b][0][0].words.is_empty());
    assert!(!m.highlights.chunks[b][2][0].words.is_empty());
    let t = Theme::new(PaletteName::MisanthropicDark, Tier::T3);
    let frame = draw(&m, &t, UiLang::En, 120);
    let y = (0..36)
        .find(|&y| line(&frame, y).contains("11     30"))
        .unwrap();
    assert_eq!(frame[(1, y)].symbol(), " ");
    assert_eq!(frame[(81, y)].symbol(), "~");
    assert_eq!(frame[(87, y)].bg, t.diff_modified_bg());
    assert_eq!(m.unresolved_chunks(), 2);
    key(&mut m, K::Char('A'));
    assert_eq!((m.unresolved_chunks(), m.unresolved_conflicts()), (1, 1));
    assert!(matches!(m.states[a], Unresolved));
    assert!(matches!(m.states[b], AutoMerged));
    assert_eq!(m.chunks[b].result, ["    30"]);
    assert_eq!(draw(&m, &t, UiLang::En, 120)[(41, y)].symbol(), "~");
}
