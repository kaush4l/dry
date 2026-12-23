//! layout.rs: where the boxes of a flow stand, and how its arrows go, from sizes alone.
//!
//! ```text
//!   row 0   [ person ]              a box is below every box that leads to it; an arrow that leads
//!              │   ▲                back up is turned round for this, and its head put at the top
//!   row 1   (adds)(shows)           each arrow's words have a place of their own in the row between,
//!              ▼   │                so no words lie on other words
//!   row 2   [  page  ]
//! ```
//!
//! An arrow past more than one row has a narrow place in each row it passes, so it goes between the
//! boxes there and never through one.

/// Between two things side by side, and between two rows: the room an arrow bends in.
const APART: f32 = 24.;
const ROWS_APART: f32 = 26.;
/// The place an arrow has in a row it only passes.
const PASSES: f32 = 10.;
/// How often the rows are put in order, and moved under each other.
const ORDERINGS: usize = 12;
const MOVES: usize = 24;

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Spot {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Spot {
    pub fn foot(&self) -> f32 {
        self.y + self.height
    }
}

pub struct Arrow {
    pub from: usize,
    pub to: usize,
    /// How large its words are.
    pub words: (f32, f32),
}

#[derive(Debug, Default)]
pub struct Laid {
    pub width: f32,
    pub height: f32,
    pub boxes: Vec<Spot>,
    pub arrows: Vec<Way>,
}

/// How one arrow goes: from its first point to its last, which has the head.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Way {
    pub points: Vec<(f32, f32)>,
    pub words: Spot,
}

/// One thing in a row: a box, an arrow's words, or an arrow that passes.
struct Place {
    size: (f32, f32),
    row: usize,
    above: Vec<usize>,
    below: Vec<usize>,
    /// Its middle.
    x: f32,
}

/// Lay the boxes out from the top down. An arrow from a box to itself is not drawn as one: leave it
/// out.
pub fn lay(boxes: &[(f32, f32)], arrows: &[Arrow]) -> Laid {
    let turned = turned(boxes.len(), arrows);
    let rows = rows(boxes.len(), arrows, &turned);
    let mut places: Vec<Place> = boxes.iter().zip(&rows).map(|(size, row)| Place { size: *size, row: row * 2, above: vec![], below: vec![], x: 0. }).collect();
    let mut chains = Vec::new();
    for (arrow, turned) in arrows.iter().zip(&turned) {
        let (top, end) = if *turned { (arrow.to, arrow.from) } else { (arrow.from, arrow.to) };
        let (first, last) = (places[top].row, places[end].row);
        let mut chain = vec![top];
        for row in first + 1..last {
            // The words are next to where the arrow begins.
            let has_words = if *turned { row == last - 1 } else { row == first + 1 };
            places.push(Place { size: if has_words { arrow.words } else { (PASSES, 0.) }, row, above: vec![], below: vec![], x: 0. });
            chain.push(places.len() - 1);
        }
        chain.push(end);
        for pair in chain.windows(2) {
            places[pair[0]].below.push(pair[1]);
            places[pair[1]].above.push(pair[0]);
        }
        chains.push(chain);
    }
    let count = places.iter().map(|place| place.row + 1).max().unwrap_or(0);
    let mut order: Vec<Vec<usize>> = (0..count).map(|row| (0..places.len()).filter(|at| places[*at].row == row).collect()).collect();
    put_in_order(&mut order, &places);
    move_under_each_other(&order, &mut places);
    drawn(boxes.len(), &turned, &chains, &order, &places)
}

/// The arrows that lead back to a box they came through: found by walking from the first box.
fn turned(boxes: usize, arrows: &[Arrow]) -> Vec<bool> {
    #[derive(Clone, Copy, PartialEq)]
    enum Seen {
        No,
        Now,
        Done,
    }
    fn walk(at: usize, arrows: &[Arrow], seen: &mut [Seen], turned: &mut [bool]) {
        seen[at] = Seen::Now;
        for (number, arrow) in arrows.iter().enumerate().filter(|(_, arrow)| arrow.from == at) {
            match seen[arrow.to] {
                Seen::Now => turned[number] = true,
                Seen::No => walk(arrow.to, arrows, seen, turned),
                Seen::Done => {}
            }
        }
        seen[at] = Seen::Done;
    }
    let (mut seen, mut turned) = (vec![Seen::No; boxes], vec![false; arrows.len()]);
    for at in 0..boxes {
        if seen[at] == Seen::No {
            walk(at, arrows, &mut seen, &mut turned);
        }
    }
    turned
}

/// Each box's row: one under the lowest that leads to it.
fn rows(boxes: usize, arrows: &[Arrow], turned: &[bool]) -> Vec<usize> {
    let mut rows = vec![0; boxes];
    // No row is further down than there are boxes, so this many passes settle all.
    for _ in 0..boxes {
        for (arrow, turned) in arrows.iter().zip(turned) {
            let (above, below) = if *turned { (arrow.to, arrow.from) } else { (arrow.from, arrow.to) };
            rows[below] = rows[below].max(rows[above] + 1);
        }
    }
    rows
}

/// Each row in the order in which its arrows cross least: every thing goes to the middle of what it
/// is joined to in the row before, from the top down and then back up, and the best order seen stays.
fn put_in_order(order: &mut Vec<Vec<usize>>, places: &[Place]) {
    let mut best = (crossings(order, places), order.clone());
    for turn in 0..ORDERINGS {
        let down = turn % 2 == 0;
        let rows: Vec<usize> = if down { (1..order.len()).collect() } else { (0..order.len().saturating_sub(1)).rev().collect() };
        for row in rows {
            let near = order[if down { row - 1 } else { row + 1 }].clone();
            let middle = |at: usize| {
                let joined = if down { &places[at].above } else { &places[at].below };
                let found: Vec<usize> = joined.iter().filter_map(|other| near.iter().position(|one| one == other)).collect();
                (!found.is_empty()).then(|| found.iter().sum::<usize>() as f32 / found.len() as f32)
            };
            let mut keyed: Vec<(f32, usize)> = order[row].iter().enumerate().map(|(now, at)| (middle(*at).unwrap_or(now as f32), *at)).collect();
            keyed.sort_by(|one, other| one.0.total_cmp(&other.0));
            order[row] = keyed.into_iter().map(|(_, at)| at).collect();
        }
        let crossed = crossings(order, places);
        if crossed < best.0 {
            best = (crossed, order.clone());
        }
    }
    *order = best.1;
}

fn crossings(order: &[Vec<usize>], places: &[Place]) -> usize {
    let between = |pair: &[Vec<usize>]| {
        let lines: Vec<(usize, usize)> = pair[0].iter().enumerate().flat_map(|(from, at)| places[*at].below.iter().filter_map(move |to| Some((from, pair[1].iter().position(|one| one == to)?)))).collect();
        lines.iter().enumerate().map(|(at, one)| lines[at + 1..].iter().filter(|other| (one.0 < other.0 && one.1 > other.1) || (one.0 > other.0 && one.1 < other.1)).count()).sum::<usize>()
    };
    order.windows(2).map(between).sum()
}

/// Each thing as near under what it is joined to as its neighbours let it.
fn move_under_each_other(order: &[Vec<usize>], places: &mut [Place]) {
    for turn in 0..MOVES {
        let rows: Vec<usize> = if turn % 2 == 0 { (0..order.len()).collect() } else { (0..order.len()).rev().collect() };
        for row in rows {
            let wanted = |at: &usize| {
                let joined: Vec<f32> = places[*at].above.iter().chain(&places[*at].below).map(|other| places[*other].x).collect();
                if joined.is_empty() { places[*at].x } else { joined.iter().sum::<f32>() / joined.len() as f32 }
            };
            let wanted: Vec<f32> = order[row].iter().map(wanted).collect();
            let widths: Vec<f32> = order[row].iter().map(|at| places[*at].size.0).collect();
            for (at, x) in order[row].iter().zip(spread(&wanted, &widths)) {
                places[*at].x = x;
            }
        }
    }
}

/// The middles nearest to those wanted, in this order, that leave `APART` between each two: things
/// that would lie on each other stand together, as a group, where its members want to be on average.
fn spread(wanted: &[f32], widths: &[f32]) -> Vec<f32> {
    let mut offsets = Vec::with_capacity(widths.len());
    let mut offset = 0.;
    for (at, width) in widths.iter().enumerate() {
        if at > 0 {
            offset += widths[at - 1] / 2. + APART + width / 2.;
        }
        offsets.push(offset);
    }
    // (Sum of what its members want, how many.)
    let mut groups: Vec<(f32, usize)> = Vec::new();
    for (wanted, offset) in wanted.iter().zip(&offsets) {
        let mut group = (wanted - offset, 1);
        while let Some(before) = groups.pop_if(|before| before.0 / before.1 as f32 > group.0 / group.1 as f32) {
            group = (before.0 + group.0, before.1 + group.1);
        }
        groups.push(group);
    }
    let starts = groups.iter().flat_map(|(sum, count)| std::iter::repeat_n(sum / *count as f32, *count));
    starts.zip(&offsets).map(|(start, offset)| start + offset).collect()
}

fn drawn(boxes: usize, turned: &[bool], chains: &[Vec<usize>], order: &[Vec<usize>], places: &[Place]) -> Laid {
    let left = places.iter().map(|place| place.x - place.size.0 / 2.).fold(f32::MAX, f32::min);
    let right = places.iter().map(|place| place.x + place.size.0 / 2.).fold(f32::MIN, f32::max);
    let mut tops = Vec::new();
    let mut y = 0.;
    for row in order {
        let high = row.iter().map(|at| places[*at].size.1).fold(0., f32::max);
        tops.push((y, high));
        y += high + ROWS_APART;
    }
    let spot = |at: usize| {
        let (place, (top, high)) = (&places[at], tops[places[at].row]);
        Spot { x: place.x - place.size.0 / 2. - left, y: top + (high - place.size.1) / 2., width: place.size.0, height: place.size.1 }
    };
    let way = |(number, chain): (usize, &Vec<usize>)| {
        let (top, end) = (chain[0], chain[chain.len() - 1]);
        let (start, finish) = (port(places, chains, top, number, true) - left, port(places, chains, end, number, false) - left);
        let (row_y, row_high) = tops[places[top].row];
        // Straight down to where its row ends, so it bends only where there are no boxes.
        let mut points = vec![(start, spot(top).foot()), (start, row_y + row_high)];
        for at in &chain[1..chain.len() - 1] {
            let ((y, high), x) = (tops[places[*at].row], places[*at].x - left);
            points.extend([(x, y), (x, y + high)]);
        }
        points.extend([(finish, tops[places[end].row].0), (finish, spot(end).y)]);
        let words = spot(if turned[number] { chain[chain.len() - 2] } else { chain[1] });
        if turned[number] {
            points.reverse();
        }
        Way { points, words }
    };
    Laid { width: if places.is_empty() { 0. } else { right - left }, height: (y - ROWS_APART).max(0.), boxes: (0..boxes).map(spot).collect(), arrows: chains.iter().enumerate().map(way).collect() }
}

/// Where on a box's foot (or its top) an arrow is: those there share its width, in the order of
/// where they go, so none crosses another at the box.
fn port(places: &[Place], chains: &[Vec<usize>], at: usize, number: usize, at_its_foot: bool) -> f32 {
    let end = |(number, chain): (usize, &Vec<usize>)| {
        let (this, next) = if at_its_foot { (chain[0], chain[1]) } else { (chain[chain.len() - 1], chain[chain.len() - 2]) };
        (this == at).then(|| (places[next].x, number))
    };
    let mut here: Vec<(f32, usize)> = chains.iter().enumerate().filter_map(end).collect();
    here.sort_by(|one, other| one.0.total_cmp(&other.0));
    let place = here.iter().position(|(_, one)| *one == number).unwrap_or_default();
    let width = places[at].size.0;
    places[at].x - width / 2. + width * (place + 1) as f32 / (here.len() + 1) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arrows(all: &[(usize, usize)]) -> Vec<Arrow> {
        all.iter().map(|(from, to)| Arrow { from: *from, to: *to, words: (90., 18.) }).collect()
    }

    fn overlap(one: &Spot, other: &Spot) -> bool {
        one.x < other.x + other.width && other.x < one.x + one.width && one.y < other.foot() && other.y < one.foot()
    }

    /// What a person sees as a broken drawing: two things on each other, or an arrow through a box.
    fn is_clear(boxes: usize, all: &[(usize, usize)]) {
        let laid = lay(&vec![(120., 40.); boxes], &arrows(all));
        let mut things = laid.boxes.clone();
        things.extend(laid.arrows.iter().map(|way| way.words));
        for (at, one) in things.iter().enumerate() {
            assert!(one.x >= -0.1 && one.x + one.width <= laid.width + 0.1 && one.foot() <= laid.height + 0.1, "{all:?}: {one:?} is outside");
            assert!(things[at + 1..].iter().all(|other| !overlap(one, other)), "{all:?}: something lies on {one:?}");
        }
        for (way, (from, to)) in laid.arrows.iter().zip(all) {
            for pair in way.points.windows(2) {
                let (from_x, from_y, to_x, to_y) = (pair[0].0.min(pair[1].0), pair[0].1.min(pair[1].1), pair[0].0.max(pair[1].0), pair[0].1.max(pair[1].1));
                let through = laid.boxes.iter().position(|spot| from_x < spot.x + spot.width - 1. && to_x > spot.x + 1. && from_y < spot.foot() - 1. && to_y > spot.y + 1.);
                assert_eq!(through, None, "{all:?}: the arrow {from} -> {to} goes through a box");
            }
            let (start, head) = (way.points[0], way.points[way.points.len() - 1]);
            let touches = |at: usize, (x, y): (f32, f32)| x > laid.boxes[at].x && x < laid.boxes[at].x + laid.boxes[at].width && ((y - laid.boxes[at].y).abs() < 0.1 || (y - laid.boxes[at].foot()).abs() < 0.1);
            assert!(touches(*from, start) && touches(*to, head), "{all:?}: {from} -> {to} is not joined");
        }
    }

    #[test]
    fn nothing_lies_on_anything_and_no_arrow_goes_through_a_box() {
        is_clear(4, &[(0, 1), (1, 2), (2, 3), (3, 2), (2, 1), (1, 0)]);
        is_clear(5, &[(0, 1), (1, 2), (2, 3), (3, 4), (0, 4), (4, 0), (1, 4), (3, 0)]);
        is_clear(6, &[(0, 1), (0, 2), (0, 3), (1, 4), (2, 4), (3, 4), (4, 5), (5, 0)]);
        is_clear(3, &[(0, 1), (0, 1), (0, 1), (1, 0)]);
        is_clear(4, &[(0, 1), (2, 3)]);
        is_clear(1, &[]);
    }

    #[test]
    fn what_leads_down_is_above_and_the_way_back_has_its_head_at_the_top() {
        let laid = lay(&[(100., 40.), (100., 40.)], &arrows(&[(0, 1), (1, 0)]));
        assert!(laid.boxes[0].foot() < laid.boxes[1].y);
        assert!(laid.arrows[0].points[0].1 < laid.arrows[0].points.last().unwrap().1);
        assert!(laid.arrows[1].points[0].1 > laid.arrows[1].points.last().unwrap().1);
        // One under the other, the words of the two side by side.
        assert!((laid.boxes[0].x - laid.boxes[1].x).abs() < 0.5);
        assert_eq!(laid.arrows[0].words.y, laid.arrows[1].words.y);
    }
}
