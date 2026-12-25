//! The list below the filters: groups that open, with what they hold.

use std::collections::HashSet;
use std::ops::Range;

use fitting::{Branch, Key, Node};

const HEIGHT: f32 = 24.0;
const HULL_HEIGHT: f32 = 32.0;
/// With the counts of its fits.
const TALL_HULL_HEIGHT: f32 = 36.0;
/// Drawn above and below what is visible, so a scroll does not show a gap.
const MARGIN: f32 = 100.0;

/// What can be opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Opened {
    Branch(Key),
    Hull(i32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind<'a> {
    Branch(&'a Branch),
    /// With how many fits are shown in it.
    Hull(i32, usize),
    /// By its place in what `Leaves::Hulls` gives.
    Fit(i32, usize),
    NoItem,
    Type(i32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row<'a> {
    pub kind: Kind<'a>,
    pub depth: usize,
    pub open: bool,
    pub height: f32,
}

/// What the types in a tree are.
pub enum Leaves<'a> {
    Types,
    /// Each opens to its fits, of which this gives how many.
    Hulls(&'a dyn Fn(i32) -> usize),
}

/// The rows that are not in a closed group.
pub fn rows<'a>(nodes: &'a [Node], open: &HashSet<Opened>, leaves: &Leaves) -> Vec<Row<'a>> {
    let mut rows = Vec::new();
    add(nodes, 0, open, leaves, &mut rows);
    rows
}

fn add<'a>(nodes: &'a [Node], depth: usize, open: &HashSet<Opened>, leaves: &Leaves, rows: &mut Vec<Row<'a>>) {
    for node in nodes {
        match (node, leaves) {
            (Node::Branch(branch), _) => {
                let is_open = open.contains(&Opened::Branch(branch.key));
                rows.push(Row { kind: Kind::Branch(branch), depth, open: is_open, height: HEIGHT });
                if is_open {
                    add(&branch.nodes, depth + 1, open, leaves, rows);
                }
            }
            (&Node::Type(hull), Leaves::Hulls(count)) => {
                let is_open = open.contains(&Opened::Hull(hull));
                let fits = count(hull);
                let height = if fits > 0 { TALL_HULL_HEIGHT } else { HULL_HEIGHT };
                rows.push(Row { kind: Kind::Hull(hull, fits), depth, open: is_open, height });
                if is_open {
                    let leaf = |kind| Row { kind, depth: depth + 1, open: false, height: HEIGHT };
                    rows.extend((0..fits).map(|index| leaf(Kind::Fit(hull, index))));
                    rows.extend((fits == 0).then(|| leaf(Kind::NoItem)));
                }
            }
            (&Node::Type(one), Leaves::Types) => {
                rows.push(Row { kind: Kind::Type(one), depth, open: false, height: HEIGHT });
            }
        }
    }
}

/// The rows to draw, and how much room to leave above and below them.
pub fn visible(rows: &[Row], top: f32, height: f32) -> (Range<usize>, f32, f32) {
    let (mut above, mut below, mut at) = (0.0, 0.0, 0.0);
    let mut range = 0..0;
    for (index, row) in rows.iter().enumerate() {
        let next = at + row.height;
        if next < top - MARGIN {
            above += row.height;
            range = index + 1..index + 1;
        } else if at > top + height + MARGIN {
            below += row.height;
        } else {
            range.end = index + 1;
        }
        at = next;
    }
    (range, above, below)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_groups_and_draws_only_what_is_visible() {
        let branch = Branch {
            key: Key::Group(1),
            label: "Frigate".to_owned(),
            icon: None,
            nodes: (0..100).map(Node::Type).collect(),
        };
        let nodes = [Node::Branch(branch)];
        let mut open = HashSet::new();
        let leaves = Leaves::Hulls(&|hull| usize::from(hull == 0));
        assert_eq!(rows(&nodes, &open, &leaves).len(), 1);

        open.extend([Opened::Branch(Key::Group(1)), Opened::Hull(0), Opened::Hull(1)]);
        let rows = rows(&nodes, &open, &leaves);
        assert_eq!(rows.len(), 103);
        assert_eq!((rows[2].kind, rows[4].kind), (Kind::Fit(0, 0), Kind::NoItem));

        let total: f32 = rows.iter().map(|row| row.height).sum();
        let (range, above, below) = visible(&rows, 1000.0, 400.0);
        let drawn: f32 = rows[range.clone()].iter().map(|row| row.height).sum();
        assert_eq!(above + drawn + below, total);
        assert!(above <= 900.0 && above + drawn >= 1500.0 && range.len() < 25);
    }
}
