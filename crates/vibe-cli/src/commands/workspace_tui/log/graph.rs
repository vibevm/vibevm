//! Streaming, topologically ordered commit lanes. No history is retained.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GraphCommitInput {
    pub oid: String,
    pub parents: Vec<String>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GraphCell {
    pub ch_unicode: char,
    pub ch_ascii: char,
    pub lane_color: u8,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GraphRow {
    pub oid: String,
    pub commit_lane: usize,
    pub lane_color: u8,
    pub cells: Vec<GraphCell>,
}
impl GraphRow {
    pub(crate) fn render_text(&self, ascii: bool) -> String {
        let mut text = String::with_capacity(self.cells.len() * 2);
        for cell in &self.cells {
            if !text.is_empty() {
                text.push(' ');
            }
            text.push(if ascii {
                cell.ch_ascii
            } else {
                cell.ch_unicode
            });
        }
        text
    }
}
fn cell(lane: usize, (ch_unicode, ch_ascii): (char, char)) -> GraphCell {
    GraphCell {
        ch_unicode,
        ch_ascii,
        lane_color: (lane % 7) as u8,
    }
}
pub(crate) struct GraphLayouter {
    active_lanes: Vec<Option<String>>,
    max_lanes: usize,
}
impl GraphLayouter {
    pub(crate) fn new() -> Self {
        Self {
            active_lanes: vec![],
            max_lanes: 32,
        }
    }
    pub(crate) fn clear(&mut self) {
        self.active_lanes.clear();
    }
    pub(crate) fn push_batch(&mut self, commits: &[GraphCommitInput]) -> Vec<GraphRow> {
        commits.iter().map(|commit| self.push(commit)).collect()
    }
    fn find(&self, oid: &str) -> Option<usize> {
        self.active_lanes
            .iter()
            .position(|v| v.as_deref() == Some(oid))
    }
    // The last column is only a truncation indicator, never a pending OID.
    fn vacant(&mut self, reserved: Option<usize>) -> Option<usize> {
        if let Some(i) = self
            .active_lanes
            .iter()
            .enumerate()
            .position(|(i, slot)| Some(i) != reserved && slot.is_none())
        {
            return Some(i);
        }
        let i = self.active_lanes.len();
        if i + 1 >= self.max_lanes {
            return None;
        }
        self.active_lanes.push(None);
        Some(i)
    }
    fn push(&mut self, commit: &GraphCommitInput) -> GraphRow {
        let lane = self.find(&commit.oid).or_else(|| self.vacant(None));
        let index = lane.unwrap_or(self.max_lanes - 1);
        let mut cells: Vec<_> = self
            .active_lanes
            .iter()
            .enumerate()
            .map(|(i, slot)| {
                cell(
                    i,
                    if slot.is_some() {
                        ('│', '|')
                    } else {
                        (' ', ' ')
                    },
                )
            })
            .collect();
        // Reserve the current lane until all side parents have been placed.
        let mut next = None;
        let mut overflow = false;
        for (pos, parent) in commit.parents.iter().enumerate() {
            if next.as_ref() == Some(parent) {
                continue;
            }
            let tracked = self.find(parent);
            if pos == 0 && tracked.is_none() && lane.is_some() {
                next = Some(parent.clone());
                continue;
            }
            let target = tracked.or_else(|| {
                let slot = self.vacant(lane)?;
                self.active_lanes[slot] = Some(parent.clone());
                Some(slot)
            });
            let Some(to) = target else {
                overflow = true;
                continue;
            };
            if to == cells.len() {
                cells.push(cell(to, (' ', ' ')));
            }
            let glyph = match (tracked.is_some(), to < index) {
                (true, true) => ('╰', '/'),
                (true, false) => ('╯', '\\'),
                (false, true) => ('╭', '+'),
                (false, false) => ('╮', '+'),
            };
            cells[to] = cell(to, glyph);
            for i in index.min(to) + 1..index.max(to) {
                cells[i] = match cells[i].ch_unicode {
                    ' ' | '─' => cell(index, ('─', '-')),
                    '│' => cell(i, ('┼', '+')),
                    _ => cell(i, ('┬', '+')),
                };
            }
        }
        if let Some(i) = lane {
            self.active_lanes[i] = next;
            cells[i] = cell(i, ('●', '*'));
            if overflow {
                cells.push(cell(self.max_lanes - 1, ('…', '>')));
            }
        } else {
            cells.push(cell(index, ('◉', '@')));
        }
        while self.active_lanes.last() == Some(&None) {
            self.active_lanes.pop();
        }
        GraphRow {
            oid: commit.oid.clone(),
            commit_lane: index,
            lane_color: cells[index].lane_color,
            cells,
        }
    }
}
