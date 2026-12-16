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
    pub overflowed: bool,
    pub cells: Vec<GraphCell>,
}
impl GraphRow {
    // Remap the node even when the logical layouter has already folded its lane.
    pub(super) fn visible(&self, width: usize) -> impl Iterator<Item = GraphCell> + '_ {
        let node = 2 * self.commit_lane;
        let clipped = self.cells.len() > width || self.overflowed;
        let last = width.saturating_sub(1);
        let at = node.min(last.saturating_sub(usize::from(clipped)));
        self.cells
            .iter()
            .take(width)
            .enumerate()
            .map(move |(j, c)| {
                if j == at {
                    cell(self.commit_lane, ('●', '*'))
                } else if clipped && j == last {
                    cell(self.commit_lane, ('…', '>'))
                } else {
                    c.clone()
                }
            })
    }

    pub(crate) fn render_text(&self, ascii: bool) -> String {
        self.cells
            .iter()
            .map(|c| if ascii { c.ch_ascii } else { c.ch_unicode })
            .collect::<String>()
            .trim_end()
            .into()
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
            max_lanes: 12,
        }
    }
    pub(crate) fn clear(&mut self) {
        self.active_lanes.clear();
    }
    pub(crate) fn push_batch(&mut self, commits: &[GraphCommitInput]) -> Vec<GraphRow> {
        commits.iter().map(|commit| self.push(commit)).collect()
    }

    fn push(&mut self, commit: &GraphCommitInput) -> GraphRow {
        let lanes = &mut self.active_lanes;
        let matching: Vec<_> = lanes
            .iter()
            .enumerate()
            .filter_map(|(i, x)| (x.as_ref() == Some(&commit.oid)).then_some(i))
            .collect();
        let lane = matching.first().copied().unwrap_or_else(|| {
            lanes
                .iter()
                .position(Option::is_none)
                .unwrap_or(lanes.len())
        });
        let mut cols = vec![ColMask::default(); 2 * lanes.len().max(lane + 1) - 1];
        for (i, target) in lanes.iter().enumerate() {
            cols[2 * i].up = target.is_some();
            cols[2 * i].down = target.is_some() && target.as_ref() != Some(&commit.oid);
        }
        cols[2 * lane].is_commit = true;
        for &i in matching.iter().skip(1) {
            lanes[i] = None;
            connect(&mut cols, lane, i);
        }
        if lane == lanes.len() {
            lanes.push(None);
        }
        lanes[lane] = commit.parents.first().cloned();
        cols[2 * lane].down = lanes[lane].is_some();
        for parent in commit.parents.iter().skip(1) {
            // Incoming rails (including converging ones) cannot be reused on this row.
            let k = (lane + 1..lanes.len())
                .chain(0..lane)
                .find(|&i| lanes[i].is_none() && !cols[2 * i].up)
                .unwrap_or(lanes.len());
            if k == lanes.len() {
                lanes.push(None);
                cols.extend([ColMask::default(); 2]);
            }
            lanes[k] = Some(parent.clone());
            cols[2 * k].down = true;
            connect(&mut cols, lane, k);
        }
        while lanes.last() == Some(&None) {
            lanes.pop();
        }
        let overflowed = cols.len() > 2 * self.max_lanes - 1;
        let mut cells: Vec<_> = cols
            .iter()
            .take(2 * self.max_lanes - 1)
            .enumerate()
            .map(|(i, m)| cell(i / 2, m.glyph()))
            .collect();
        if overflowed {
            cells.push(cell(
                lane,
                if lane >= self.max_lanes {
                    ('◉', '@')
                } else {
                    ('…', '>')
                },
            ));
        }
        GraphRow {
            oid: commit.oid.clone(),
            commit_lane: lane,
            lane_color: (lane % 7) as u8,
            cells,
            overflowed,
        }
    }
}
#[derive(Default, Clone, Copy, Debug)]
struct ColMask {
    up: bool,
    down: bool,
    left: bool,
    right: bool,
    is_commit: bool,
}
fn connect(cols: &mut [ColMask], a: usize, b: usize) {
    for i in 2 * a.min(b)..2 * a.max(b) {
        cols[i].right = true;
        cols[i + 1].left = true;
    }
}
impl ColMask {
    fn glyph(self) -> (char, char) {
        if self.is_commit {
            return ('●', '*');
        }
        match (self.up, self.down, self.left, self.right) {
            (true, true, true, true) => ('┼', '+'),
            (true, false, true, true) => ('┴', '+'),
            (false, true, true, true) => ('┬', '+'),
            (true, true, false, true) => ('├', '+'),
            (true, true, true, false) => ('┤', '+'),
            (true, true, false, false) => ('│', '|'),
            (false, false, true, true) => ('─', '-'),
            (true, false, true, false) => ('╯', '/'),
            (true, false, false, true) => ('╰', '\\'),
            (false, true, true, false) => ('╮', '\\'),
            (false, true, false, true) => ('╭', '/'),
            (false, false, false, false) => (' ', ' '),
            _ => unreachable!("one-ended rail"),
        }
    }
}

// A junction in ASCII is ambiguous. Decode the paired Unicode directions and
// check the ASCII projection independently before following the rails.
#[cfg(test)]
pub(crate) fn verify_graph_connectivity(
    commits: &[GraphCommitInput],
    rows: &[GraphRow],
) -> Result<(), String> {
    if rows.len() != commits.len() {
        return Err("row count".into());
    }
    let mut pending = Vec::<Option<&str>>::new();
    for (r, (c, row)) in commits.iter().zip(rows).enumerate() {
        let node = 2 * row.commit_lane;
        let error = || format!("invalid graph row {r}: {}", row.render_text(false));
        let n = row
            .cells
            .len()
            .checked_sub(row.overflowed as usize)
            .ok_or_else(error)?;
        if row.oid != c.oid
            || (!row.overflowed && (node >= n || pending.iter().skip(n).any(Option::is_some)))
        {
            return Err(error());
        }
        if row.overflowed && row.cells[n].ch_ascii != if node >= n { '@' } else { '>' } {
            return Err(error());
        }
        pending.resize(n, None);
        let mut right = false;
        let mut splits = Vec::new();
        let mut endpoints = vec![node];
        for (i, g) in row.cells[..n].iter().enumerate() {
            let incoming = pending[i];
            let mut m = ColMask {
                up: "┼┴├┤│╯╰".contains(g.ch_unicode),
                down: "┼┬├┤│╮╭".contains(g.ch_unicode),
                left: "┼┴┬┤─╯╮".contains(g.ch_unicode),
                right: "┼┴┬├─╰╭".contains(g.ch_unicode),
                is_commit: g.ch_unicode == '●',
            };
            if m.glyph() != (g.ch_unicode, g.ch_ascii) || m.is_commit != (i == node) {
                return Err(error());
            }
            if m.is_commit {
                m.up = incoming.is_some();
                m.down = !c.parents.is_empty();
                m.left = right;
                m.right = i + 1 < n && row.cells[i + 1].ch_unicode == '─';
            }
            if m.up != incoming.is_some() || m.left != right || (i % 2 == 1 && (m.up || m.down)) {
                return Err(error());
            }
            right = m.right;
            if m.is_commit || (m.up && !m.down) {
                if incoming.is_some_and(|oid| oid != c.oid) || (!m.is_commit && i < node) {
                    return Err(error());
                }
                pending[i] = None;
                endpoints.push(i);
            } else if incoming == Some(c.oid.as_str()) {
                return Err(error());
            }
            if m.down && !m.up && !m.is_commit {
                splits.push(i);
                endpoints.push(i);
            }
        }
        // A through rail at a crossing is independent of the horizontal path.
        let lo = *endpoints.iter().min().unwrap();
        let hi = *endpoints.iter().max().unwrap();
        for i in (1..n).step_by(2) {
            if (row.cells[i].ch_unicode == '─') != (i > lo && (i < hi || row.overflowed && right))
            {
                return Err(error());
            }
        }
        if !row.overflowed && (right || splits.len() != c.parents.len().saturating_sub(1)) {
            return Err(error());
        }
        splits.sort_by_key(|&i| (i < node, i));
        for (i, parent) in std::iter::once(node).chain(splits).zip(&c.parents) {
            if i < n {
                pending[i] = Some(parent);
            }
        }
    }
    if pending.iter().any(Option::is_some) {
        return Err("dangling parent".into());
    }
    Ok(())
}
