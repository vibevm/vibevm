#![deny(unsafe_code)]
use super::*;
use ratatui_core::style::Style;
use unicode_width::UnicodeWidthStr;
use vibe_agents::browser::session::{LogFilter, Session};

#[derive(Default)]
pub(super) struct Window {
    pub hits: Vec<(Rect, String)>,
    pub picked: Option<String>,
    pub controls: Vec<(Rect, String)>,
    pub editing: bool,
    pub tools: Rect,
    pub tools_focus: bool,
    pub driver: Option<String>,
    pub scroll: usize,
    pub max_scroll: usize,
}
fn errors(n: usize, l: UiLang) -> String {
    let label = if l == UiLang::En {
        if n == 1 { "error" } else { "errors" }
    } else {
        match (n % 100, n % 10) {
            (11..=14, _) => "ошибок",
            (_, 1) => "ошибка",
            (_, 2..=4) => "ошибки",
            _ => "ошибок",
        }
    };
    format!("{n} {label}")
}
fn host(url: &str) -> &str {
    url.split_once("://")
        .map_or(url, |(_, v)| v)
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default()
        .rsplit('@')
        .next()
        .unwrap_or_default()
}
impl Preview {
    pub(super) fn render_session(
        &mut self,
        s: &Session,
        tree: &str,
        b: &mut Buffer,
        t: &Theme,
        l: UiLang,
        a: Rect,
        ascii: bool,
    ) {
        let clean = |v: &str| super::super::agents_bridge::display_text(v, ascii, l);
        let profile = std::path::Path::new(tree)
            .file_name()
            .and_then(|v| v.to_str())
            .unwrap_or("—");
        let driver = s.gate.driver.as_deref();
        let owner = if let Some(name) = &s.gate.waiting {
            format!("{name} {}", l.tr("waiting", "ждёт"))
        } else if let Some(name) = driver {
            format!("{} {name}", l.tr("driven by", "ведёт"))
        } else {
            l.tr("manual", "вручную").into()
        };
        let current = s.tabs.current();
        let active = s.tabs.list().find(|(i, _)| Some(**i) == current);
        self.inspector = active.is_some_and(|(_, tab)| tab.inspector_on_stage);
        let w = &mut self.window;
        w.driver = driver.map(str::to_owned);
        w.hits.clear();
        w.controls.clear();
        w.tools = Rect::default();
        w.editing = false;
        let profile = format!("{} {profile}", l.tr("profile", "профиль"));
        let r = Panel::paint_chrome(
            a,
            ChromePanelSpec {
                left_title: Line::from(vec![
                    Span::styled(clean(" ◉ "), t.role_fg(Role::Foam)),
                    Span::styled(l.tr("Browser", "Браузер"), t.role_fg_bold(Role::Text)),
                    Span::styled(clean(&format!(" · {profile} · ")), t.dim()),
                    Span::styled(clean(&owner), t.role_fg(Role::Iris)),
                ]),
                right_title: Some(Line::styled(
                    clean(if self.inspector {
                        " DevTools ● "
                    } else {
                        " DevTools ○ "
                    }),
                    t.role_fg(if self.inspector {
                        Role::Success
                    } else {
                        Role::Muted
                    }),
                )),
                bottom_right: None,
                border_style: t.role_fg(Role::Iris),
                bg: t.base(),
                rounded: true,
                focused: true,
                inset_x: 1,
            },
            t,
            b,
        )
        .inner;
        if r.height < 4 || r.width < 6 {
            return;
        }
        let row = |y| Rect::new(r.x, r.y + y, r.width, 1);
        for y in [0, 1] {
            b.set_style(row(y), t.surface_band());
        }
        let mut put = |x: u16, y: u16, text: &str, style: Style| {
            let mut hit = Rect::default();
            if x < r.width && y < r.height {
                let end = b
                    .set_stringn(r.x + x, r.y + y, clean(text), (r.width - x) as usize, style)
                    .0;
                hit = Rect::new(r.x + x, r.y + y, end.saturating_sub(r.x + x), 1);
            }
            hit
        };
        let mut x = 0;
        let prefs = vibe_agents::browser::preferences_for(tree.as_ref());
        let mut tabs = s.tabs.list().collect::<Vec<_>>();
        tabs.sort_by_key(|(id, _)| Some(**id) != current);
        for (i, tab) in tabs {
            let label = tab.label(tree, &prefs);
            let title = s
                .pages
                .get(i)
                .and_then(|p| p.nodes.iter().find(|v| v["role"]["value"] == "RootWebArea"))
                .and_then(|v| v["name"]["value"].as_str());
            if x + 3 >= r.width {
                break;
            }
            let text = ((r.width - x - 3) as usize).min(35);
            let mut name = host(&label).to_owned();
            if let Some(title) = title {
                name.push_str(&format!(" — {title}"));
            }
            let mut visible = String::from(" ");
            for c in name.chars() {
                if visible.width() + unicode_width::UnicodeWidthChar::width(c).unwrap_or(0) > text {
                    break;
                }
                visible.push(c);
            }
            let hit = put(
                x,
                0,
                &visible,
                if Some(*i) == current {
                    t.surface_raised().patch(t.role_fg_bold(Role::Text))
                } else {
                    t.key_desc()
                },
            );
            x += hit.width + 1;
            w.controls.push((hit, format!("tab:{i}")));
        }
        w.controls.push((
            put(x.min(r.width - 2), 0, " +", t.role_fg_bold(Role::Iris)),
            "Ctrl+T".into(),
        ));
        let Some((id, tab)) = active else {
            put(0, 1, l.tr("No tabs", "Нет вкладок"), t.dim());
            return;
        };
        w.editing = tab.address.is_some() || tab.find.as_ref().is_some_and(|f| f.focused);
        for (x, label, key) in [
            (1, "‹", "Backspace"),
            (3, "›", "Shift+Backspace"),
            (5, "↻", "Ctrl+R"),
        ] {
            w.controls
                .push((put(x, 1, label, t.key_desc()), key.into()));
        }
        let address = tab.address.as_ref().map_or(tab.url(), |a| a.selected());
        put(8, 1, address, t.role_fg_bold(Role::Text));
        if r.width > 42 {
            put(
                r.width - 16,
                1,
                l.tr(" Ctrl+L address ", " Ctrl+L адрес   "),
                t.dim(),
            );
        }
        if r.width > 8 {
            w.controls
                .push((Rect::new(r.x + 8, r.y + 1, r.width - 8, 1), "Ctrl+L".into()));
        }
        let page = s.pages.get(id);
        let logs = page
            .map(|p| {
                p.console.query(
                    LogFilter {
                        level: Some("error"),
                        ..Default::default()
                    },
                    None,
                )
            })
            .unwrap_or_default();
        let count = errors(logs.len(), l);
        let mut bottom = r.height;
        if let Some((a, class, kind)) = &s.pending {
            bottom -= 1;
            put(
                0,
                bottom,
                &format!(
                    "{} {class:?} {kind} · {}",
                    a.name,
                    l.tr("1 Yes · 2 Always · 3 No", "1 Да · 2 Всегда · 3 Нет")
                ),
                t.role_fg(Role::Gold),
            );
        } else if let Some(f) = &tab.find {
            bottom -= 1;
            put(
                0,
                bottom,
                &format!(
                    "{}: {} · {}/{}  {}",
                    l.tr("Find", "Найти"),
                    f.query,
                    if f.matches.is_empty() {
                        0
                    } else {
                        f.current + 1
                    },
                    f.matches.len(),
                    l.tr(
                        "Enter/Shift+Enter · then n/N · Esc close",
                        "Enter/Shift+Enter · затем n/N · Esc закрыть"
                    )
                ),
                t.role_fg(Role::Gold),
            );
        }
        if self.inspector && bottom >= 5 {
            bottom -= 2;
            w.tools = Rect {
                height: 2,
                ..row(bottom)
            };
            let net = page.map_or(0, |p| p.network.len());
            let missing = page.map_or(0, |p| {
                p.network
                    .query(
                        LogFilter {
                            status: Some(404),
                            ..Default::default()
                        },
                        None,
                    )
                    .len()
            });
            let downloads = page.map_or(0, |p| {
                p.network
                    .iter()
                    .filter(|v| v["method"] == "Browser.downloadWillBegin")
                    .count()
            });
            let mut network = format!("{} {net}", l.tr("Network", "Сеть"));
            if missing > 0 {
                network.push_str(&format!(" · {missing} × 404"));
            }
            let mut x = 1;
            for (text, role) in [
                (
                    format!("{} {count}", l.tr("Console", "Консоль")),
                    if logs.is_empty() {
                        Role::Subtext
                    } else {
                        Role::Love
                    },
                ),
                (network, Role::Gold),
                (l.tr("Elements", "Элементы").into(), Role::Subtext),
                (
                    format!("{} {downloads}", l.tr("Downloads", "Загрузки")),
                    Role::Muted,
                ),
            ] {
                x += put(x, bottom, &text, t.role_fg(role)).width + 4;
            }
            let recent = logs
                .iter()
                .rev()
                .take(2)
                .filter_map(|v| {
                    v["text"]
                        .as_str()
                        .or_else(|| v.pointer("/params/entry/text")?.as_str())
                        .or_else(|| v.pointer("/params/args/0/value")?.as_str())
                })
                .map(|v| format!("× {v}"))
                .collect::<Vec<_>>()
                .join(" · ");
            put(1, bottom + 1, &recent, t.key_desc());
        }
        let pick = w.picked.as_deref().filter(|_| self.selected && bottom >= 6);
        let mut diagnostic = None;
        if pick.is_some() {
            bottom -= 2;
        }
        let mut strip = bottom;
        if let Some(page) = page {
            let mut y = if bottom > 8 { 3 } else { 2 };
            let mut gap = y > 2;
            w.max_scroll = page.nodes.len().saturating_sub(1);
            w.scroll = w.scroll.min(w.max_scroll);
            for node in page.nodes.iter().skip(w.scroll) {
                if y >= bottom {
                    break;
                }
                let Some(name) = node["name"]["value"].as_str().filter(|s| !s.is_empty()) else {
                    continue;
                };
                let role = node["role"]["value"].as_str().unwrap_or("text");
                if role == "RootWebArea" || node["ignored"] == true {
                    continue;
                }
                let selector = node["selector"].as_str().unwrap_or(role);
                let detail = format!("{selector} «{name}»");
                let picked = pick == Some(detail.as_str());
                let thumbnail = node["thumbnail"] == true && r.width >= 24;
                let caption = node["caption"] == true;
                let indent = if thumbnail || (caption && r.width >= 24) {
                    11
                } else {
                    1
                };
                if thumbnail {
                    let style = t.surface_raised().patch(t.role_fg(Role::Iris));
                    for (dy, pattern) in [(0, " ▒▒░░▒▒ "), (1, " ░░▒▒░░ ")]
                    {
                        if y + dy < bottom {
                            put(1, y + dy, if ascii { " [====] " } else { pattern }, style);
                        }
                    }
                }
                if let Some(value) = node["trailing"].as_str() {
                    let col = 61.min((r.width as usize).saturating_sub(value.width() + 1));
                    if col > indent as usize + name.width() {
                        put(col as u16, y, value, t.role_fg_bold(Role::Text));
                    }
                }
                let (x, text, style) = match role {
                    "button" => {
                        let padding = 24usize.saturating_sub(name.width() + 3).clamp(3, 21);
                        let text = format!("   {name}{}", " ".repeat(padding));
                        let x = r
                            .width
                            .saturating_sub(text.width().min(u16::MAX as usize) as u16)
                            / 2;
                        (
                            x,
                            text,
                            t.role_fg_bold(Role::Success)
                                .add_modifier(Modifier::REVERSED),
                        )
                    }
                    "link" if !thumbnail => (
                        1,
                        name.into(),
                        t.role_fg(Role::Foam).add_modifier(Modifier::UNDERLINED),
                    ),
                    "heading" => (1, name.into(), t.role_fg_bold(Role::Text)),
                    _ if caption => (indent, name.into(), t.key_desc()),
                    _ => (indent, name.into(), t.text()),
                };
                let outline = picked
                    && role == "button"
                    && x > 0
                    && y + 1 < bottom
                    && (gap || y + 2 < bottom);
                if outline && !gap {
                    y += 1;
                }
                let hit = put(
                    x,
                    y,
                    &text,
                    if picked && !outline {
                        t.role_fg_bold(Role::Gold).add_modifier(Modifier::REVERSED)
                    } else {
                        style
                    },
                );
                if outline {
                    let border = t.role_fg(Role::Gold);
                    let dash = if ascii { "-" } else { "┄" }.repeat(hit.width.into());
                    let (tl, tr, bl, br, side) = if ascii {
                        ("+", "+", "+", "+", "|")
                    } else {
                        ("┌", "┐", "└", "┘", "┊")
                    };
                    put(x - 1, y - 1, &format!("{tl}{dash}{tr}"), border);
                    put(x - 1, y + 1, &format!("{bl}{dash}{br}"), border);
                    put(x - 1, y, side, border);
                    put(x + hit.width, y, side, border);
                }
                if picked {
                    let label = if l == UiLang::En {
                        format!("\"{name}\"")
                    } else {
                        format!("«{name}»")
                    };
                    let mut info = format!("  {label} · {}×{}", hit.width, hit.height);
                    if let Some(px) = node["overlapPx"].as_u64() {
                        info.push_str(&format!(
                            " · {} {px} px",
                            l.tr("overlapped by", "перекрыт на")
                        ));
                    }
                    diagnostic = Some((selector, info));
                }
                w.hits.push((hit, detail));
                gap = role == "heading" || caption;
                y += if gap || outline { 2 } else { 1 };
            }
            strip = strip.min(y);
        }
        if let Some(pick) = pick {
            let bottom = strip;
            let (selector, info) = diagnostic.unwrap_or((pick, String::new()));
            let label = put(2, bottom, selector, t.role_fg_bold(Role::Gold));
            put(2 + label.width, bottom, &info, t.key_desc());
            put(
                2,
                bottom + 1,
                &format!(
                    "{} {} · {} — {} DevTools",
                    l.tr("P — to Pocket · Q — quote", "В — в Карман · Ц — цитировать"),
                    driver.unwrap_or_default(),
                    l.tr("O", "О"),
                    l.tr("in", "в")
                ),
                t.key_desc(),
            );
        }
        if a.bottom().saturating_add(3) == b.area.bottom() {
            let area = b.area;
            let line = |n| Rect::new(area.x, area.bottom() - n, area.width, 1);
            for y in line(3).y..b.area.bottom() {
                for x in b.area.x..b.area.right() {
                    b[(x, y)].reset();
                    b[(x, y)].set_style(t.base());
                }
            }
            b.set_stringn(line(3).x,line(3).y,clean(l.tr("Browser: click to select element · select page text as text · agents see the same via DevTools","Браузер: щелчок — выбрать элемент · текст страницы выделяется как текст · агенты видят то же через DevTools")),b.area.width as usize,t.key_desc());
            let status = driver.map_or_else(
                || owner.clone(),
                |name| format!("{name} {}", l.tr("driving", "ведёт")),
            );
            let parts = [
                (l.tr("Browser", "Браузер"), Role::Text),
                (host(tab.url()), Role::Subtext),
                (&profile, Role::Subtext),
                (&count, Role::Love),
                (&status, Role::Iris),
            ]
            .map(|(v, role)| StatusSegmentStyled {
                text: clean(v),
                role: Some(role),
                bold: false,
            });
            draw_agents_status(
                line(2),
                &parts,
                Some(&ModeToggle {
                    left: l.tr("Desk", "Пульт").into(),
                    right: l.tr("Agent", "Агент").into(),
                    right_active: false,
                }),
                t,
                b,
            );
            footer::keys(b, t, l, line(1));
        }
    }
}
