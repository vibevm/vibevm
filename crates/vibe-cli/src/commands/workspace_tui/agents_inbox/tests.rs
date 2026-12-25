#![deny(unsafe_code)]
specmark::scope!(
    "spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A09-inbox-and-search#inbox"
);
use super::super::{
    Screen, agents_nav as nav, agents_search as search,
    search_everywhere::{Activation, SearchState},
};
use super::*;
use crate::commands::tree::tui::theme::{PaletteName, Tier};
use State::*;
use UiLang::*;
use ratatui_core::{buffer::Buffer, layout::Rect};
use ratatui_crossterm::crossterm::event::{
    KeyCode::{self, *},
    KeyEvent, KeyModifiers as Mods,
};
use vibe_agents::{PaneOwner, StatusEngine, TurnOutcome, WorkspaceRef};
pub(super) fn row(id: &str, state: State, t: u64) -> AgentStatusRecord {
    let mut e = StatusEngine::default();
    assert!(e.register(
        PaneOwner {
            id: id.into(),
            workspace: WorkspaceRef {
                host: "local".into(),
                worktree_id: "tree".into()
            },
            provider: None,
            pid: None,
            session_id: None,
            launch_token: "launch".into(),
            structured: false,
            local: true
        },
        t
    ));
    let mut r = e.snapshot().rows.remove(0);
    r.attention_state = state;
    r.state_started_ms = t;
    r.received_ms = t;
    r.unseen = true;
    if state == Failed {
        r.outcome = Some(TurnOutcome::Interruption)
    }
    r
}
pub(super) fn store(snapshot: &StatusSnapshot) -> ActivityMarksStore {
    let mut m = ActivityMarksStore::default();
    for r in &snapshot.rows {
        assert!(m.insert(ActivityItem::new(
            EventId(r.owner.id.0.clone()),
            r,
            r.received_ms
        )))
    }
    m
}
fn fixture() -> (Inbox, StatusSnapshot, ActivityMarksStore) {
    let s = StatusSnapshot {
        rows: vec![
            row("a", Asking, 10),
            row("b", Failed, 20),
            row("c", Review, 30),
        ],
    };
    let m = store(&s);
    let mut i = Inbox::default();
    i.refresh(&s, &m, None, 100);
    (i, s, m)
}
fn key(c: KeyCode) -> KeyEvent {
    KeyEvent::new(c, Mods::NONE)
}
fn ids(i: &Inbox) -> String {
    i.rows.iter().map(|r| r.item.agent_id.0.as_str()).collect()
}
#[test]
fn cards_skip_missing_and_blank_details() {
    let (_, mut snapshot, _) = fixture();
    for r in &mut snapshot.rows {
        r.owner.workspace.worktree_id = "vibevm".into();
    }
    snapshot.rows[1].lead.details.prompt = Some("   ".into());
    snapshot.rows[2].lead.details.prompt = Some("Review changes".into());
    let mut inbox = Inbox::default();
    inbox.filter.compact = false;
    inbox.refresh(&snapshot, &store(&snapshot), None, 100);
    let theme = Theme::new(PaletteName::RosePine, Tier::T3);
    let area = Rect::new(0, 0, 64, 24);
    let mut buf = Buffer::empty(area);
    for row in &snapshot.rows {
        inbox
            .titles
            .insert(vibe_agents::sets::SetMember::agent(row), "Build".into());
    }
    draw(area, &mut buf, &inbox, &theme, En, None);
    let text = buf.content.iter().map(|c| c.symbol()).collect::<String>();
    assert!(
        text.contains("Preview  Build") && text.matches("Build").count() > 1,
        "{text}"
    );
    let lines: Vec<String> = buf
        .content()
        .chunks(64)
        .map(|line| line.iter().map(|c| c.symbol()).collect())
        .collect();
    assert!(!lines.iter().any(|line| line.contains("vibevm")));
    assert_eq!(lines[3].trim(), "Failures");
    assert_eq!(lines[5].trim(), "Done");
    assert_eq!(lines[7].trim(), "Review changes");
}
#[test]
fn split_and_stacked_preview_bilingual() {
    let (i, _, _) = fixture();
    for (w, h) in [(120, 36), (64, 24)] {
        for tier in [Tier::T0, Tier::T3] {
            for l in [En, Ru] {
                let theme = Theme::new(PaletteName::MisanthropicDark, tier);
                let area = Rect::new(0, 0, w, h);
                let mut buf = Buffer::empty(area);
                draw(
                    area,
                    &mut buf,
                    &i,
                    &theme,
                    l,
                    Some((&EventId("a".into()), "latest 🔥")),
                );
                let text: String = buf.content().iter().map(|c| c.symbol()).collect();
                assert!(text.contains("latest"));
                assert_eq!(text.is_ascii(), tier == Tier::T0 && !matches!(l, Ru));
                let ru = matches!(l, Ru);
                for expected in if ru {
                    [
                        "Нужен ответ",
                        "Сбои",
                        "Готово",
                        "Прочитано сегодня",
                        "прерван",
                        "Просмотр",
                        "Enter Открыть",
                        "Shift+Г",
                        "Я Отложить",
                        "У/Backspace",
                    ]
                } else {
                    [
                        "Needs answer",
                        "Failures",
                        "Done",
                        "Read today",
                        "interrupted",
                        "Preview",
                        "Enter Open",
                        "Shift+U",
                        "Z Snooze",
                        "E/Backspace",
                    ]
                } {
                    assert!(text.contains(expected), "{expected}: {text}")
                }
                assert_eq!(text.find("latest").unwrap() < usize::from(w) * 4, w == 120);
            }
        }
    }
}
#[test]
fn answer_keeps_identity_across_insert_and_rejects_stale_ask() {
    let (mut i, mut s, mut m) = fixture();
    let newer = row("new", Asking, 50);
    m.insert(ActivityItem::new(EventId("new".into()), &newer, 50));
    s.rows.push(newer);
    for n in 1..=3 {
        assert_eq!(
            i.handle(key(Char((b'0' + n) as char)), false, &s, &mut m, None, 100),
            InboxAction::AnswerInPlace {
                agent_id: "a".into(),
                choice: n
            }
        )
    }
    assert_eq!(i.cursor, 1);
    s.rows[0].attention_state = Working;
    assert_eq!(
        i.handle(key(Char('1')), false, &s, &mut m, None, 100),
        InboxAction::Ignored
    );
    assert_eq!(i.cursor, 1);
    assert_eq!(
        i.handle(key(Enter), false, &s, &mut m, None, 100),
        InboxAction::Open("a".into())
    );
    assert!(i.selected().unwrap().read);
}
#[test]
fn clear_advances_then_falls_back_to_list() {
    let (mut i, s, mut m) = fixture();
    for c in [Char('J'), Up, Down, Char('k'), Down] {
        i.handle(key(c), false, &s, &mut m, None, 100);
    }
    assert_eq!(i.cursor, 1);
    for (c, expected) in [(Char('У'), "ac"), (Char('E'), "a"), (Backspace, "")] {
        i.handle(key(c), false, &s, &mut m, None, 100);
        assert_eq!(ids(&i), expected)
    }
    assert!(i.selected().is_none())
}
#[test]
fn marks_snooze_and_bulk_are_scoped() {
    for (toggle, snooze) in [('Г', 'Я'), ('U', 'Z')] {
        let (mut i, s, mut m) = fixture();
        i.handle(key(Char(toggle)), false, &s, &mut m, None, 100);
        assert!(i.selected().unwrap().read);
        i.handle(key(Char(toggle)), false, &s, &mut m, None, 100);
        assert!(!i.selected().unwrap().read);
        i.handle(key(Char(snooze)), false, &s, &mut m, None, 100);
        assert_eq!(ids(&i), "bc");
        assert_eq!(
            m.get(&EventId("a".into())).unwrap().snoozed_until_ms,
            Some(900100)
        );
        let scope = SetScope::from(["b".into()]);
        i.handle(
            KeyEvent::new(Char(toggle), Mods::SHIFT),
            false,
            &s,
            &mut m,
            Some(&scope),
            100,
        );
        assert!(m.get(&EventId("b".into())).unwrap().read);
        assert!(!m.get(&EventId("c".into())).unwrap().read);
        i.refresh(&s, &m, None, 900100);
        assert_eq!(ids(&i), "abc");
    }
}
#[test]
fn physical_triage_commutes_with_command_normalization() {
    use super::super::screens::normalize_command_char;
    for (raw, en, mods) in [
        ('г', 'u', Mods::NONE),
        ('Г', 'U', Mods::SHIFT),
        ('у', 'e', Mods::NONE),
        ('я', 'z', Mods::NONE),
        ('о', 'j', Mods::NONE),
        ('л', 'k', Mods::NONE),
    ] {
        let run = |c| {
            let (mut i, s, mut m) = fixture();
            i.cursor = 1;
            let result = i.handle(KeyEvent::new(Char(c), mods), false, &s, &mut m, None, 100);
            (
                result,
                i.cursor,
                ids(&i),
                ["a", "b", "c"].map(|id| m.get(&EventId(id.into())).cloned()),
            )
        };
        assert_eq!(run(raw), run(en));
        assert_eq!(run(raw), run(normalize_command_char(raw)));
    }
}
#[test]
fn input_guards() {
    let (mut i, s, mut m) = fixture();
    for (k, editing) in [
        (key(Char('e')), true),
        (KeyEvent::new(Esc, Mods::SHIFT), false),
        (KeyEvent::new(Char('u'), Mods::CONTROL), false),
    ] {
        assert_eq!(
            i.handle(k, editing, &s, &mut m, None, 100),
            InboxAction::Ignored
        )
    }
    assert_eq!(ids(&i), "abc")
}
#[test]
fn visit_priority_reset_and_unread_filter() {
    let (mut i, s, mut m) = fixture();
    i.filter.grouping = Grouping::None;
    i.filter.prioritize_unreads = true;
    m.toggle_read(&EventId("c".into()), 100);
    i.committed.clear();
    i.refresh(&s, &m, None, 100);
    assert_eq!(ids(&i), "bac");
    m.mark_all_visible_read(&[EventId("b".into())], 101);
    i.refresh(&s, &m, None, 101);
    assert_eq!(ids(&i), "bac");
    i.filter.prioritize_unreads = false;
    i.refresh(&s, &m, None, 101);
    assert_eq!(ids(&i), "cba");
    let (mut i, s, mut m) = fixture();
    i.filter.state = Some(Review);
    i.filter.unreads_only = true;
    i.refresh(&s, &m, None, 100);
    assert_eq!(ids(&i), "c");
    assert!(i.preview_ready(&mut m, 100));
    assert!(!i.preview_ready(&mut m, 101));
    i.refresh(&s, &m, None, 102);
    assert_eq!(ids(&i), "c");
    i.handle(
        KeyEvent::new(Char('u'), Mods::SHIFT),
        false,
        &s,
        &mut m,
        None,
        102,
    );
    assert!(i.selected().is_none());
}
#[test]
fn normalized_filters_and_caps() {
    let (mut i, s, m) = fixture();
    i.info.insert(
        "b".into(),
        ThreadInfo {
            branch: "한글".into(),
            ..Default::default()
        },
    );
    i.filter.query = "한글".into();
    i.refresh(&s, &m, None, 100);
    assert_eq!(ids(&i), "b");
    i.filter.query = "a".repeat(2049);
    i.refresh(&s, &m, None, 100);
    assert!(i.selected().is_none());
    let items: Vec<_> = (0..90)
        .map(|n| {
            let mut item = ActivityItem::new(
                EventId(n.to_string()),
                &row(&n.to_string(), Review, 100 - n),
                100 - n,
            );
            item.read = n != 89;
            item
        })
        .collect();
    let (history, overflow) = retain_history(items.iter().collect());
    assert_eq!((history.len(), overflow.len()), (81, 9));
    assert_eq!(history.last().unwrap().event_id.0, "89");
    let mut busy = items.clone();
    for i in &mut busy {
        i.agent_id = "one".into()
    }
    busy[0].attention_state = Working;
    assert_eq!(retain_history(busy.iter().collect()).0.len(), 6);
}
#[test]
fn agents_nav_keys_and_scope() {
    use nav::Direction::*;
    for (c, d) in [
        ('`', Forward),
        ('ё', Forward),
        ('~', Backward),
        ('Ё', Backward),
    ] {
        assert_eq!(nav::direction(key(Char(c)), true), Some(d));
        assert_eq!(nav::direction(key(Char(c)), false), None)
    }
    assert_eq!(
        nav::direction(KeyEvent::new(Down, Mods::CONTROL | Mods::SHIFT), true),
        None
    );
    let (_, mut s, _) = fixture();
    s.rows.push(row("old", Asking, 1));
    let cycle = |id: &str, d| {
        nav::next_waiting(&s, None, Some(&id.into()), d, Ru)
            .unwrap()
            .0
    };
    assert_eq!(cycle("outside", Forward), "old");
    assert_eq!(cycle("old", Forward), "a");
    assert_eq!(cycle("a", Forward), "b");
    assert_eq!(cycle("b", Forward), "old");
    assert_eq!(cycle("old", Backward), "b");
    let scope = SetScope::from(["b".into()]);
    assert_eq!(
        nav::next_waiting(&s, Some(&scope), None, Forward, En),
        Ok("b".into())
    );
    for l in [En, Ru] {
        assert_eq!(
            nav::next_waiting(&s, Some(&SetScope::new()), None, Forward, l),
            Err(l
                .tr(
                    "None waiting in set · outside set: 3",
                    "В подборке никто не ждёт · вне подборки: 3"
                )
                .into())
        )
    }
    s.rows.retain(|r| r.attention_state == Review);
    assert_eq!(
        nav::next_waiting(&s, None, None, Forward, Ru),
        Ok("c".into())
    );
    s.rows[0].unseen = false;
    for l in [En, Ru] {
        assert_eq!(
            nav::next_waiting(&s, None, None, Forward, l),
            Err(l.tr("No agents waiting", "Никто не ждёт").into())
        )
    }
}
fn place(r: &AgentStatusRecord) -> search::Placement {
    search::Placement {
        title: format!("retry-{}", r.owner.id.0),
        repo: "core".into(),
        tab: r.owner.id.0.clone(),
        group: "g".into(),
        aliases: vec!["alias".into()],
        ..Default::default()
    }
}
#[test]
fn agents_search_quality_chips_and_folding() {
    use search::*;
    let (_, mut s, _) = fixture();
    s.rows[1].owner.workspace.host = "remote".into();
    s.rows[2].lead.details.prompt = Some("Re: 회의록 정리".into());
    let query = |q: &str| rank(&s, q, &Chips::default(), place, 100, Ru);
    let results = query("RETRY");
    assert_eq!(results[0].id.agent.0, "a");
    assert!(results[0].subtitle.contains("ждёт вас"));
    assert!(results[1].subtitle.contains("прерван"));
    assert!(results[2].subtitle.contains("●"));
    assert_eq!(query("retry-c")[0].quality, Quality::Visible);
    let result = &query("회의록")[0];
    assert_eq!(result.quality, Quality::Fuzzy);
    let (text, (a, b)) = result.snippet.as_ref().unwrap();
    assert_eq!(&text[*a..*b], "회의록");
    let mut chips = Chips::default();
    chips.hosts.insert("local".into());
    assert_eq!(rank(&s, "", &chips, place, 100, En).len(), 2);
    chips.hosts.insert("alias".into());
    assert_eq!(rank(&s, "", &chips, place, 100, En).len(), 3);
    chips.repos.insert("other".into());
    assert!(rank(&s, "", &chips, place, 100, En).is_empty());
    assert!(query(&"a".repeat(2049)).is_empty());
    assert!(query(&"retry ".repeat(33)).is_empty());
    let single = |q: &str| {
        rank(
            &s,
            q,
            &Chips::default(),
            |r| Placement {
                title: "终端".into(),
                ..place(r)
            },
            100,
            En,
        )
    };
    assert!(single("t").is_empty());
    assert!(single("端").is_empty());
    assert_eq!(single("终")[0].quality, Quality::Partial);
}
#[test]
fn agents_search_age_and_linger() {
    use search::*;
    for (ms, token) in [
        (45000, "45s"),
        (300000, "5m"),
        (10800000, "3h"),
        (172800000, "2d"),
    ] {
        assert_eq!(age(ms + 1, 1, En).unwrap(), token)
    }
    assert_eq!(age(100, 0, En), None);
    for (ms, token) in [
        (1000, "1с"),
        (60000, "1м"),
        (3600000, "1ч"),
        (86400000, "1д"),
    ] {
        assert_eq!(age(ms + 1, 1, Ru).as_deref(), Some(token));
    }
    let (_, mut s, _) = fixture();
    let mut live = LiveRows::default();
    live.hits = rank(&s, "retry", &Chips::default(), place, 100, En);
    live.closed_ms = Some(100);
    s.rows[0].attention_state = Working;
    live.refresh(&s, place, 399, true, En);
    assert!(live.hits[0].subtitle.contains("working"));
    s.rows[0].attention_state = Unknown;
    live.refresh(&s, place, 400, true, En);
    assert!(live.hits[0].subtitle.contains("working"));
}
#[test]
fn agents_search_two_phase_activation() {
    use Decision::*;
    use search::*;
    let (_, s, _) = fixture();
    let id = &rank(&s, "retry", &Chips::default(), place, 100, En)[0].id;
    let mut state = SearchState::default();
    state.query = "retry".into();
    let valid = || Inventory::from_snapshot(&s, place);
    let run = |q: &str, pending, dropped, selected, mode, l, after| {
        activate(
            &state,
            Guard {
                ranked_query: q,
                pending,
                dropped,
                explicit: if selected { Some(("retry", id)) } else { None },
                displayed: id,
            },
            id,
            mode,
            l,
            &valid(),
            |_| after,
        )
    };
    assert_eq!(
        run(
            "retry ",
            false,
            false,
            false,
            Activation::Primary,
            Ru,
            valid()
        ),
        Defer
    );
    assert_eq!(
        run("retry", true, true, false, Activation::Primary, Ru, valid()),
        Discard
    );
    for (mode, foreground) in [(Activation::Primary, false), (Activation::Alternate, true)] {
        assert_eq!(
            run("retry", true, true, true, mode, Ru, valid()),
            Open {
                agent_id: "a".into(),
                foreground
            }
        )
    }
    for l in [En, Ru] {
        assert!(hint(l).contains(&format!("[{}]", Screen::Agents.digit())));
        for n in 0..4 {
            let mut inv = valid();
            let msg = match n {
                0 => {
                    inv.trees.clear();
                    l.tr("Worktree removed", "Дерево удалено")
                }
                1 => {
                    inv.live.clear();
                    l.tr("Agent already closed", "Агент уже закрыт")
                }
                _ => {
                    if n == 2 {
                        inv.tabs.clear()
                    } else {
                        inv.tabs.push(id.clone())
                    }
                    l.tr("Tab closed", "Вкладка закрыта")
                }
            };
            assert_eq!(
                run("retry", false, false, false, Activation::Primary, l, inv),
                Notice(msg)
            )
        }
    }
}

pub(super) fn export_frame(buf: &Buffer, name: &str) {
    use ratatui_core::style::Color;
    use std::fmt::Write;
    let Some(dir) = std::env::var_os("FOLD21_C1_FRAMES_DIR") else {
        return;
    };
    let mut ansi = String::new();
    for row in buf.content.chunks(120) {
        let mut last = None;
        for cell in row {
            if last != Some((cell.fg, cell.bg)) {
                ansi.push_str("\x1b[0m");
                for (code, color) in [(38, cell.fg), (48, cell.bg)] {
                    if let Color::Rgb(r, g, b) = color {
                        write!(ansi, "\x1b[{code};2;{r};{g};{b}m").unwrap();
                    }
                }
                last = Some((cell.fg, cell.bg));
            }
            ansi.push_str(cell.symbol());
        }
        ansi.push_str("\x1b[0m\n");
    }
    std::fs::write(
        std::path::PathBuf::from(dir).join(format!("{name}-ru-T3.ansi")),
        ansi,
    )
    .unwrap();
}
