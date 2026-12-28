//! Where every box and line goes, in millimetres before scaling.

pub const CARD_W: f32 = 42.0;
const COUPLE_GAP: f32 = 7.0;
const SIBLING_GAP: f32 = 5.0;
const LEVEL_GAP: f32 = 18.0;
const INDENT: f32 = 10.0;
const COLUMN_GAP: f32 = 12.0;
const LINK_GAP: f32 = 15.0;
/// Line thickness.
const LINE: f32 = 0.35;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Card {
    pub relation: String,
    pub name: String,
    pub age: String,
    pub numbers: String,
    pub deceased: bool,
}

/// One person, their husband or wife, and their children.
#[derive(Debug, Default)]
pub struct Unit {
    pub member: Card,
    pub spouse: Option<Card>,
    pub children: Vec<Unit>,
    pub my_parent: bool,
}

#[derive(Debug, Default)]
pub struct Chart {
    pub width: f32,
    pub height: f32,
    pub card_height: f32,
    /// Top-left corner and contents.
    pub cards: Vec<(f32, f32, Card)>,
    /// Thin upright or level bars: left, top, width, height.
    pub lines: Vec<(f32, f32, f32, f32)>,
}

impl Chart {
    fn new(card_height: f32) -> Self {
        Self {
            card_height,
            ..Self::default()
        }
    }

    fn line(&mut self, a: (f32, f32), b: (f32, f32)) {
        self.lines.push((
            a.0.min(b.0) - LINE / 2.0,
            a.1.min(b.1) - LINE / 2.0,
            (a.0 - b.0).abs() + LINE,
            (a.1 - b.1).abs() + LINE,
        ));
    }
}

fn couple_width(unit: &Unit) -> f32 {
    if unit.spouse.is_some() {
        CARD_W * 2.0 + COUPLE_GAP
    } else {
        CARD_W
    }
}

/// Childless brothers and sisters can sit under one another to save width.
fn stacked(unit: &Unit, stack: bool) -> bool {
    stack && unit.children.len() > 1 && unit.children.iter().all(|c| c.children.is_empty())
}

fn size(unit: &Unit, stack: bool, h: f32) -> (f32, f32) {
    let own = couple_width(unit);
    if unit.children.is_empty() {
        return (own, h);
    }
    if stacked(unit, stack) {
        let wide = unit.children.iter().map(couple_width).fold(0.0, f32::max);
        let tall = unit.children.len() as f32 * (h + SIBLING_GAP);
        return (own.max(wide + INDENT), h + LEVEL_GAP + tall - SIBLING_GAP);
    }
    let mut width = -SIBLING_GAP;
    let mut height: f32 = 0.0;
    for child in &unit.children {
        let (w, t) = size(child, stack, h);
        width += w + SIBLING_GAP;
        height = height.max(t);
    }
    (own.max(width), h + LEVEL_GAP + height)
}

/// Draws the couple at (`x`, `y`) and returns where the line to the children starts.
fn couple(chart: &mut Chart, unit: &Unit, x: f32, y: f32) -> (f32, f32) {
    let h = chart.card_height;
    chart.cards.push((x, y, unit.member.clone()));
    let Some(spouse) = &unit.spouse else {
        return (x + CARD_W / 2.0, y + h);
    };
    chart
        .cards
        .push((x + CARD_W + COUPLE_GAP, y, spouse.clone()));
    let mid = y + h / 2.0;
    chart.line((x + CARD_W, mid), (x + CARD_W + COUPLE_GAP, mid));
    (x + CARD_W + COUPLE_GAP / 2.0, mid)
}

/// Places one branch and returns the middle of its own person, for the parent's line.
fn down(chart: &mut Chart, unit: &Unit, left: f32, top: f32, stack: bool) -> f32 {
    let h = chart.card_height;
    let (width, _) = size(unit, stack, h);
    let own = couple_width(unit);
    let below = top + h + LEVEL_GAP;
    let bus = top + h + LEVEL_GAP / 2.0;
    if unit.children.is_empty() || stacked(unit, stack) {
        let x = left + (width - own) / 2.0;
        let start = couple(chart, unit, x, top);
        if !unit.children.is_empty() {
            let trunk = left + INDENT / 2.0;
            chart.line(start, (start.0, bus));
            chart.line((start.0, bus), (trunk, bus));
            let mut y = below;
            for child in &unit.children {
                couple(chart, child, left + INDENT, y);
                chart.line((trunk, y + h / 2.0), (left + INDENT, y + h / 2.0));
                y += h + SIBLING_GAP;
            }
            chart.line((trunk, bus), (trunk, y - SIBLING_GAP - h / 2.0));
        }
        return x + CARD_W / 2.0;
    }
    let row: f32 = unit
        .children
        .iter()
        .map(|c| size(c, stack, h).0 + SIBLING_GAP)
        .sum::<f32>()
        - SIBLING_GAP;
    let mut x = left + (width - row) / 2.0;
    let mut anchors = Vec::new();
    for child in &unit.children {
        anchors.push(down(chart, child, x, below, stack));
        x += size(child, stack, h).0 + SIBLING_GAP;
    }
    let first = anchors.first().copied().unwrap_or(left);
    let last = anchors.last().copied().unwrap_or(left);
    let x = ((first + last) / 2.0 - own / 2.0).clamp(left, left + width - own);
    let start = couple(chart, unit, x, top);
    chart.line(start, (start.0, bus));
    chart.line((first.min(start.0), bus), (last.max(start.0), bus));
    for anchor in anchors {
        chart.line((anchor, bus), (anchor, below));
    }
    x + CARD_W / 2.0
}

/// One family, head at the top.
pub fn family(head: &Unit, stack: bool, card_height: f32) -> Chart {
    let mut chart = Chart::new(card_height);
    (chart.width, chart.height) = size(head, stack, card_height);
    down(&mut chart, head, 0.0, 0.0, stack);
    chart
}

fn couple_height(unit: &Unit, h: f32) -> f32 {
    // My parent's husband or wife is on the other side.
    if unit.spouse.is_some() && !unit.my_parent {
        h * 2.0 + COUPLE_GAP
    } else {
        h
    }
}

fn branch_height(unit: &Unit, h: f32) -> f32 {
    let own = couple_height(unit, h);
    if unit.my_parent || unit.children.is_empty() {
        return own;
    }
    let below: f32 = unit
        .children
        .iter()
        .map(|c| branch_height(c, h) + SIBLING_GAP)
        .sum();
    own.max(below - SIBLING_GAP)
}

fn columns(unit: &Unit, depth: usize) -> usize {
    if unit.my_parent {
        return depth + 1;
    }
    unit.children
        .iter()
        .map(|c| columns(c, depth + 1))
        .max()
        .unwrap_or(depth + 1)
}

/// Grows left to right. Returns the middle of this branch's own person.
fn across(
    chart: &mut Chart,
    unit: &Unit,
    depth: usize,
    top: f32,
    parent: &mut Option<(f32, f32)>,
) -> f32 {
    let h = chart.card_height;
    let x = depth as f32 * (CARD_W + COLUMN_GAP);
    let own = couple_height(unit, h);
    let height = branch_height(unit, h);
    let mut anchors = Vec::new();
    if !unit.my_parent && !unit.children.is_empty() {
        let used: f32 = unit
            .children
            .iter()
            .map(|c| branch_height(c, h) + SIBLING_GAP)
            .sum::<f32>()
            - SIBLING_GAP;
        let mut y = top + (height - used) / 2.0;
        for child in &unit.children {
            anchors.push(across(chart, child, depth + 1, y, parent));
            y += branch_height(child, h) + SIBLING_GAP;
        }
    }
    let y = match (anchors.first(), anchors.last()) {
        (Some(a), Some(b)) => ((a + b) / 2.0 - own / 2.0).clamp(top, top + height - own),
        _ => top + (height - own) / 2.0,
    };
    chart.cards.push((x, y, unit.member.clone()));
    let mut start = (x + CARD_W / 2.0, y + h / 2.0);
    if let Some(spouse) = unit.spouse.as_ref().filter(|_| !unit.my_parent) {
        chart.cards.push((x, y + h + COUPLE_GAP, spouse.clone()));
        chart.line((start.0, y + h), (start.0, y + h + COUPLE_GAP));
        start.1 = y + h + COUPLE_GAP / 2.0;
    }
    if unit.my_parent {
        *parent = Some((x + CARD_W, y + h / 2.0));
    }
    if let (Some(&first), Some(&last)) = (anchors.first(), anchors.last()) {
        let bus = x + CARD_W + COLUMN_GAP / 2.0;
        chart.line(start, (bus, start.1));
        chart.line((bus, first.min(start.1)), (bus, last.max(start.1)));
        for anchor in anchors {
            chart.line((bus, anchor), (x + CARD_W + COLUMN_GAP, anchor));
        }
    }
    y + h / 2.0
}

/// A side's chart, where my parent's line leaves it, and its width.
type Side = (Chart, Option<(f32, f32)>, f32);

/// Father's side from the left, mother's side from the right, me between them.
pub fn two_sided(father: &Unit, mother: &Unit, me: Card, card_height: f32) -> Chart {
    let h = card_height;
    let sides: Vec<Side> = [father, mother]
        .into_iter()
        .map(|root| {
            let mut side = Chart::new(h);
            let mut parent = None;
            across(&mut side, root, 0, 0.0, &mut parent);
            let width = columns(root, 0) as f32 * (CARD_W + COLUMN_GAP) - COLUMN_GAP;
            side.height = branch_height(root, h);
            (side, parent, width)
        })
        .collect();
    // Both parents sit level with me.
    let meet = sides
        .iter()
        .filter_map(|s| s.1.map(|p| p.1))
        .fold(h / 2.0, f32::max);
    let half = sides.iter().map(|s| s.2).fold(0.0, f32::max);
    let mut chart = Chart::new(h);
    chart.width = half * 2.0 + LINK_GAP * 2.0 + CARD_W;
    chart.height = meet + h / 2.0;
    let me_x = half + LINK_GAP;
    for (index, (side, parent, width)) in sides.into_iter().enumerate() {
        let mirrored = index == 1;
        let dx = half - width;
        let dy = meet - parent.map_or(meet, |p| p.1);
        let total = chart.width;
        let flip = |x: f32, w: f32| if mirrored { total - x - dx - w } else { x + dx };
        chart.height = chart.height.max(side.height + dy);
        chart.cards.extend(
            side.cards
                .into_iter()
                .map(|(x, y, card)| (flip(x, CARD_W), y + dy, card)),
        );
        chart.lines.extend(
            side.lines
                .into_iter()
                .map(|(x, y, w, t)| (flip(x, w), y + dy, w, t)),
        );
        if let Some(p) = parent {
            let edge = if mirrored { me_x + CARD_W } else { me_x };
            chart.line((flip(p.0, 0.0), meet), (edge, meet));
        }
    }
    chart.cards.push((me_x, meet - h / 2.0, me));
    chart
}

#[cfg(test)]
pub(crate) fn overlaps(chart: &Chart) -> bool {
    let h = chart.card_height;
    chart.cards.iter().enumerate().any(|(i, a)| {
        chart
            .cards
            .iter()
            .skip(i + 1)
            .any(|b| (a.0 - b.0).abs() < CARD_W - 0.1 && (a.1 - b.1).abs() < h - 0.1)
            || a.0 < -0.1
            || a.1 < -0.1
            || a.0 + CARD_W > chart.width + 0.1
            || a.1 + h > chart.height + 0.1
    })
}
