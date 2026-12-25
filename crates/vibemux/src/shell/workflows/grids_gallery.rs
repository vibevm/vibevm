use super::slot_picker::Paint;
use crate::{
    input::KeyCode,
    services::settings::{Grid, VibemuxSettings},
};
use ratatui_core::{buffer::Buffer, layout::Rect, style::Color};
use vibe_mux::wm::grid::{GridSlot, GridSpec};
use vibe_tui_kit::theme::{UiTier, mix_color, palette::*};

pub(super) const COLORS: [Color; 6] = [BLUE, GREEN, AMBER, PINK, TEAL, ORANGE];
pub(super) const NAMES: [&str; 6] = ["blue", "green", "amber", "pink", "teal", "orange"];
pub(super) fn color(s: &GridSlot, i: usize) -> Color {
    COLORS[NAMES
        .iter()
        .position(|n| Some(*n) == s.color.as_deref())
        .unwrap_or(i % 6)]
}
pub(super) fn clip(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}
#[derive(Clone, Debug)]
pub struct Layout {
    pub spec: GridSpec,
    pub labels: Vec<String>,
    pub tag: String,
}
impl Layout {
    pub fn from_settings(id: &str, g: &Grid) -> Option<Self> {
        let t = &g.layout;
        let string = |key: &str| t.get(key)?.as_str();
        let mut labels = vec![];
        let mut spec = if let Some(wire) = string("vmx1") {
            labels = string("labels")
                .unwrap_or("")
                .split('\n')
                .map(String::from)
                .collect();
            GridSpec::from_vmx1(wire)?
        } else {
            let mut slots = vec![];
            for (i, v) in t.get("slots")?.as_array()?.iter().enumerate() {
                let m = v.as_table()?;
                let num = |key: &str| u8::try_from(m.get(key)?.as_integer()?).ok();
                let field = |key: &str| Some(m.get(key)?.as_str()?.to_owned());
                let mut s =
                    GridSlot::new(num("col")?, num("row")?, num("col_span")?, num("row_span")?);
                s.cwd = field("cwd");
                s.start_cmd = field("start_cmd");
                s.color = field("color");
                s.fill_order = num("fill_order").map(u32::from).unwrap_or(i as u32);
                s.z_order = m
                    .get("z_order")
                    .and_then(|v| v.as_integer())
                    .and_then(|n| n.try_into().ok())
                    .unwrap_or(i as i32);
                labels.push(field("name").unwrap_or_else(|| format!("Слот {}", i + 1)));
                slots.push(s);
            }
            GridSpec {
                id: id.into(),
                name: string("name").unwrap_or(id).into(),
                cols: t.get("cols")?.as_integer()?.try_into().ok()?,
                rows: t.get("rows")?.as_integer()?.try_into().ok()?,
                slots,
            }
        };
        spec.id = id.into();
        labels.resize(spec.slots.len(), String::new());
        spec.valid().then(|| Self {
            spec,
            labels,
            tag: string("tag").unwrap_or("моя").into(),
        })
    }
    pub fn save(&self, settings: &mut VibemuxSettings) -> Result<(), String> {
        let mut g = Grid {
            layout: Default::default(),
            start_cmd: settings.start_cmd(&self.spec.id).map(String::from),
        };
        g.layout.insert(
            "vmx1".into(),
            self.spec.to_vmx1().ok_or("invalid grid")?.into(),
        );
        g.layout
            .insert("labels".into(), self.labels.join("\n").into());
        settings.put_grid(self.spec.id.clone(), g)
    }
    pub(super) fn layers(&self) -> Vec<usize> {
        let mut order: Vec<_> = (0..self.spec.slots.len()).collect();
        order.sort_by_key(|&i| self.spec.slots[i].z_order);
        order
    }
    pub(super) fn under(&self, i: usize) -> Option<usize> {
        let a = &self.spec.slots[i];
        self.layers()
            .into_iter()
            .take_while(|&j| j != i)
            .filter(|&j| {
                let b = &self.spec.slots[j];
                a.col < b.col + b.col_span
                    && b.col < a.col + a.col_span
                    && a.row < b.row + b.row_span
                    && b.row < a.row + a.row_span
            })
            .last()
    }
    fn thumb(&self, p: &mut Paint, r: Rect) {
        let g = &self.spec;
        p.fill(r, mix_color(BG, BLACK, 0.1));
        for i in self.layers() {
            let s = &g.slots[i];
            let c = color(s, i);
            let dx = |n: u8| (n as f32 * r.width as f32 / g.cols as f32).round_ties_even() as u16;
            let dy = |n: u8| (n as f32 * r.height as f32 / g.rows as f32).round_ties_even() as u16;
            // The main/stack thumbnail uses a 7:5 split, independent of desktop sizing.
            let (left, width) = if g.id == "main-vertical" {
                let split = (r.width as f32 * 7.0 / 12.0).round_ties_even() as u16;
                if s.col == 0 {
                    (0, split)
                } else {
                    (split, r.width - split)
                }
            } else {
                (dx(s.col), dx(s.col_span))
            };
            p.outline(
                Rect::new(
                    r.x + left,
                    r.y + dy(s.row),
                    width.max(2),
                    dy(s.row_span).max(2),
                ),
                c,
                // Match round-to-even for the amber blue channel at 60.5.
                mix_color(
                    CARD,
                    c,
                    if c == AMBER {
                        0.25 - f32::EPSILON
                    } else {
                        0.25
                    },
                ),
                false,
            );
        }
    }
    fn preview(&self, p: &mut Paint, desk: u16) {
        let g = &self.spec;
        p.fill(Rect::new(86, 2, 33, 32), CARD);
        p.bold(88, 3, &g.name, TXT, CARD);
        let overlaps = (0..g.slots.len())
            .filter(|&i| self.under(i).is_some())
            .count();
        p.text(
            88,
            4,
            &format!(
                "{} слота · {}×{} · {overlaps} поверх",
                g.slots.len(),
                g.cols,
                g.rows
            ),
            DIM,
            CARD,
        );
        self.thumb(p, Rect::new(88, 6, 30, 12));
        for (i, s) in g.slots.iter().take(6).enumerate() {
            let y = 19 + i as u16;
            p.number(88, y, 3, i, color(s, i));
            p.text(92, y, &clip(&self.labels[i], 9), TXT, CARD);
            let info = [s.cwd.as_deref(), s.start_cmd.as_deref()]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" · ");
            let summary = if info.chars().count() > 16 {
                s.start_cmd.as_deref().unwrap_or(&info)
            } else {
                &info
            };
            p.text(102, y, &clip(summary, 16), DIM, CARD);
        }
        for (i, (key, label)) in [
            ("Enter", format!("Применить к столу {desk}").as_str()),
            ("E", "Изменить"),
            ("D", "Дублировать"),
            ("*", "По умолчанию для столов"),
            ("Del", "Удалить"),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 25 + i as u16;
            let x = p.badge(88, y, key) + 1;
            p.write(x, y, label, if i == 0 { TXT } else { DIM }, CARD, i == 0);
        }
        p.text(88, 31, "Окна встанут в слоты по номерам;", DIM, CARD);
        p.text(88, 32, "лишние — на новый стол.", DIM, CARD);
    }
}

pub enum Action {
    Apply(GridSpec),
    Edit(Layout),
    New,
    Delete(String),
    Default(String),
    Back,
}
pub struct Gallery {
    pub grids: Vec<Layout>,
    pub selected: usize,
    pub query: Option<String>,
}
impl Gallery {
    pub fn load(settings: &VibemuxSettings) -> Self {
        let mut grids: Vec<_> = settings
            .effective()
            .grids
            .iter()
            .filter_map(|(id, g)| Layout::from_settings(id, g))
            .collect();
        for (id, name, n) in [
            ("tiled", "Плитка", 4),
            ("main-vertical", "Главная слева", 4),
            ("even-horizontal", "Ровно по горизонтали", 3),
        ] {
            let mut spec = GridSpec::preset(id, n).unwrap();
            spec.name = name.into();
            if n == 4 {
                spec.slots[3].color = Some("teal".into());
            }
            grids.push(Layout {
                spec,
                labels: (1..=n).map(|i| format!("Слот {i}")).collect(),
                tag: format!("встроенная · {id}"),
            });
        }
        Self {
            grids,
            selected: 0,
            query: None,
        }
    }
    pub fn key(&mut self, key: KeyCode) -> Option<Action> {
        use KeyCode::*;
        if let Some(q) = &mut self.query {
            match key {
                Char(c) => q.push(c),
                Backspace => {
                    q.pop();
                }
                _ => {
                    self.query = None;
                    return None;
                }
            }
            if let Some(i) = self
                .grids
                .iter()
                .position(|g| g.spec.name.to_lowercase().contains(&q.to_lowercase()))
            {
                self.selected = i;
            }
            return None;
        }
        let n = self.grids.len();
        let step = match key {
            Left => -1,
            Right => 1,
            Up => -3,
            Down => 3,
            Char('/') => {
                self.query = Some(String::new());
                return None;
            }
            Esc => return Some(Action::Back),
            Char('n' | 'N') => return Some(Action::New),
            Enter if self.selected == n => return Some(Action::New),
            _ => 0,
        };
        if step != 0 {
            self.selected = self.selected.saturating_add_signed(step).min(n);
            return None;
        }
        let g = self.grids.get(self.selected)?;
        Some(match key {
            Enter => Action::Apply(g.spec.clone()),
            Char('e' | 'E') => Action::Edit(g.clone()),
            Char('d' | 'D') => {
                let mut copy = g.clone();
                copy.spec.name.push_str(" · копия");
                while self.grids.iter().any(|g| g.spec.id == copy.spec.id) {
                    copy.spec.id.push_str("-copy");
                }
                copy.tag = "моя".into();
                Action::Edit(copy)
            }
            Char('*') => Action::Default(g.spec.id.clone()),
            Delete => Action::Delete(g.spec.id.clone()),
            _ => return None,
        })
    }
    pub fn render(&self, b: &mut Buffer, tier: UiTier, desk: u16, name: &str) {
        let mut p = Paint(b, tier);
        p.fill(p.0.area, PANEL);
        p.fill(Rect::new(0, 0, p.0.area.width, 1), BAR);
        p.bold(2, 0, "Сетки", TXT, BAR);
        p.text(
            9,
            0,
            &format!("· {} сеток · для стола {desk} · {name}", self.grids.len()),
            DIM,
            BAR,
        );
        p.text(
            86,
            0,
            self.query.as_deref().unwrap_or("⌕ Найти сетку"),
            DIM,
            CARD2,
        );
        p.bold(104, 0, " + Новая сетка ", BG, ACC);
        let start = self.selected / 9 * 9;
        for j in 0..9 {
            let i = start + j;
            if i > self.grids.len() {
                break;
            }
            let x = 2 + (j % 3) as u16 * 28;
            let y = 2 + (j / 3) as u16 * 11;
            let sel = i == self.selected;
            let bg = if sel {
                SEL
            } else if i == self.grids.len() {
                PANEL
            } else {
                CARD
            };
            p.outline(
                Rect::new(x, y, 27, 11),
                if sel { ACC } else { FAINT },
                bg,
                sel,
            );
            if let Some(g) = self.grids.get(i) {
                g.thumb(&mut p, Rect::new(x + 1, y + 1, 25, 7));
                p.bold(x + 2, y + 8, &clip(&g.spec.name, 24), TXT, bg);
                p.text(x + 2, y + 9, &clip(&g.tag, 24), DIM, bg);
                if sel {
                    g.preview(&mut p, desk);
                }
            } else {
                p.bold(x + 8, y + 5, "+ Новая сетка", ACC, bg);
            }
        }
        p.footer(
            BAR,
            &[
                ("стрелки", "выбор"),
                ("Enter", "применить"),
                ("E", "изменить"),
                ("N", "новая"),
                ("/", "найти"),
                ("Esc", "назад"),
            ],
        );
    }
}

impl Layout {
    pub(super) fn size(&self, s: &GridSlot) -> String {
        format!(
            "{}×{} · {:.0}% × {:.0}%",
            s.col_span,
            s.row_span,
            100.0 * s.col_span as f32 / self.spec.cols as f32,
            100.0 * s.row_span as f32 / self.spec.rows as f32
        )
    }
    pub(super) fn inspector(&self, p: &mut Paint, i: usize) {
        let g = &self.spec;
        let width = p.0.area.width;
        let height = p.0.area.height.saturating_sub(1);
        p.fill(Rect::new(88, 2, 32, 32), CARD);
        p.bold(90, 2, " Слот ", BG, ACC);
        p.text(97, 2, " Сетка ", DIM, CARD2);
        p.text(105, 2, " Слои ", DIM, CARD2);
        let Some(s) = g.slots.get(i) else { return };
        let c = color(s, i);
        p.number(90, 4, 4, i, c);
        let x = p.bold(95, 4, &clip(&self.labels[i], 21), TXT, CARD);
        p.text(x + 2, 4, "✎", DIM, CARD);
        let place = format!(
            "кол. {}–{} · стр. {}–{}",
            s.col + 1,
            s.col + s.col_span,
            s.row + 1,
            s.row + s.row_span
        );
        let order = format!("‹ {} › из {}", s.fill_order as u64 + 1, g.slots.len());
        for (row, (k, v)) in [
            ("Место", place.as_str()),
            ("Размер", &self.size(s)),
            ("Порядок", &order),
            ("Каталог", s.cwd.as_deref().unwrap_or("—")),
            ("Команда", s.start_cmd.as_deref().unwrap_or("—")),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 6 + row as u16 * 2;
            p.text(90, y, k, DIM, CARD);
            p.text(99, y, &clip(v, 21), TXT, CARD);
        }
        p.text(90, 16, "Слой", DIM, CARD);
        p.text(99, 16, " ▲ выше ", TXT, CARD2);
        p.text(108, 16, " ▼ ниже ", TXT, CARD2);
        p.text(90, 18, "Цвет", DIM, CARD);
        for (j, a) in COLORS.into_iter().enumerate() {
            p.write(
                99 + 2 * j as u16,
                18,
                if a == c { "◉" } else { "●" },
                a,
                CARD,
                a == c,
            );
        }
        p.text(90, 20, "Поверх других", DIM, CARD);
        p.bold(
            105,
            20,
            if self.layers().last() == Some(&i) {
                " ━● "
            } else {
                " ●━ "
            },
            BG,
            TEAL,
        );
        p.bold(90, 23, "СЛОИ", FAINT, CARD);
        let mut y = 24;
        for j in self.layers().into_iter().rev().take(7) {
            let bg = if i == j { SEL } else { CARD };
            p.fill(Rect::new(89, y, 30, 1), bg);
            p.text(90, y, "≡ ", FAINT, bg);
            p.number(93, y, 3, j, color(&g.slots[j], j));
            p.write(97, y, &clip(&self.labels[j], 22), TXT, bg, i == j);
            y += 1;
        }
        p.text(
            90,
            y + 1,
            &format!("▦ На столе {width}×{height}:"),
            DIM,
            CARD,
        );
        let w = width as u32 * s.col_span as u32 / g.cols as u32;
        let h = height as u32 * s.row_span as u32 / g.rows as u32;
        p.text(
            90,
            y + 2,
            &format!("слот {} = {w}×{h} клеток", i + 1),
            TXT,
            CARD,
        );
    }
}
