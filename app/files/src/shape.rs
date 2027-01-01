//! The four ways to see what is in a folder, and where each thing stands then.

use crate::Pane;
use crate::page::{Body, Group, Place};
use speed_change::{Path, is_in, join};
use speed_window::wide;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Shape {
    #[default]
    Tiles,
    List,
    Big,
    /// One of them as big as it gets, and the others small below it.
    One,
}

impl Shape {
    pub const ALL: [Shape; 4] = [Shape::Tiles, Shape::List, Shape::Big, Shape::One];

    pub fn name(self) -> &'static str {
        match self {
            Shape::Tiles => "Tiles",
            Shape::List => "List",
            Shape::Big => "Big",
            Shape::One => "One by one",
        }
    }

    /// The least width, the height, and the air between two.
    fn sizes(self) -> (f32, f32, f32) {
        match self {
            Shape::List => (0.0, 38.0, 0.0),
            Shape::Big => (184.0, 194.0, 14.0),
            _ => (222.0, 78.0, 8.0),
        }
    }
}

/// What a choice of shape belongs to: a folder, or one of the pages that are not a folder.
pub fn key(pane: &Pane) -> Path {
    match &pane.place {
        _ if pane.finding() => wide("*found"),
        Place::At(at) => at.clone(),
        Place::Zip(zip, inside) if inside.is_empty() => zip.clone(),
        Place::Zip(zip, inside) => join(zip, inside),
        Place::Biggest(_) => wide("*biggest"),
        Place::Twice(_) => wide("*twice"),
        Place::Best(_) => wide("*best"),
        Place::Hollow(_) => wide("*empty"),
        Place::Gone(_) => wide("*gone"),
        Place::Happened(_) => wide("*happened"),
        Place::Grown(_) => wide("*grown"),
        Place::Versions(_) => wide("*versions"),
        Place::Label(_) => wide("*label"),
        Place::Compare(..) => wide("*compare"),
        Place::JustUsed => wide("*used"),
        Place::Home => wide("*home"),
    }
}

/// The shape wanted there. A folder does as the nearest one around it that somebody chose for. What went away is a list
/// at first, because where it is now is the point, and that needs room. To choose the best photo one has to see them.
pub fn wanted(chosen: &[(Path, Shape)], key: &[u16]) -> Shape {
    chosen.iter().filter(|c| is_in(key, &c.0)).max_by_key(|c| c.0.len()).map_or_else(|| if ["*gone", "*happened", "*grown", "*versions"].iter().any(|k| key == wide(k)) { Shape::List } else if key == wide("*best") { Shape::Big } else { Shape::default() }, |c| c.1)
}

/// Chooses for a folder and everything in it.
pub fn choose(chosen: &mut Vec<(Path, Shape)>, key: Path, shape: Shape) {
    chosen.retain(|c| !is_in(&c.0, &key));
    if wanted(chosen, &key) != shape {
        chosen.push((key, shape));
    }
}

/// The air left and right of everything on a page.
pub const INSET: f32 = 24.0;
/// The name of a group and its line, up to the first thing in it.
const NAMED: f32 = 50.0;
const AFTER: f32 = 18.0;
const END: f32 = 16.0;

/// One group on the page: its rows from `from` to before `to`, and where its name and its first line are.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Block {
    pub from: usize,
    pub to: usize,
    pub top: f32,
    pub first: f32,
}

/// Where everything stands, from the top left of the page.
#[derive(Clone, Debug, Default)]
pub struct Lay {
    pub shape: Shape,
    pub cols: usize,
    /// The size of one thing, and how far it is to the next line.
    pub w: f32,
    pub h: f32,
    pub gap: f32,
    air: f32,
    pub blocks: Vec<Block>,
    pub tall: f32,
}

impl Lay {
    /// `most` is the width of the page, and `top` where the first group begins.
    pub fn new(shape: Shape, groups: &[Group], rows: usize, most: f32, top: f32) -> Lay {
        let room = (most - INSET * 2.0).max(60.0);
        let (least, h, air) = shape.sizes();
        let least = if shape == Shape::List || (shape == Shape::Tiles && room < 500.0 && room < least * 2.0 + air) { room } else { least };
        let cols = ((room + air) / (least + air)).floor().max(1.0);
        let mut lay = Lay { shape, cols: cols as usize, w: (room - (cols - 1.0) * air) / cols, h, gap: h + air, air, blocks: Vec::with_capacity(groups.len()), tall: 0.0 };
        let mut y = top;
        for (n, group) in groups.iter().enumerate() {
            let to = groups.get(n + 1).map_or(rows, |g| g.from);
            lay.blocks.push(Block { from: group.from, to, top: y, first: y + NAMED });
            y += NAMED + (to - group.from).div_ceil(lay.cols) as f32 * lay.gap + AFTER;
        }
        if groups.is_empty() && rows > 0 {
            lay.blocks.push(Block { from: 0, to: rows, top: y, first: y });
            y += rows.div_ceil(lay.cols) as f32 * lay.gap;
        }
        lay.tall = y + END;
        lay
    }

    fn block(&self, row: usize) -> Option<usize> {
        self.blocks.partition_point(|b| b.from <= row).checked_sub(1)
    }

    /// The left and top corner of a row.
    pub fn spot(&self, row: usize) -> (f32, f32) {
        let Some(b) = self.block(row).map(|b| self.blocks[b]) else { return (INSET, 0.0) };
        let k = row - b.from;
        (INSET + (k % self.cols) as f32 * (self.w + self.air), b.first + (k / self.cols) as f32 * self.gap)
    }

    /// The rows of a block that are between two heights.
    pub fn seen(&self, b: &Block, from: f32, to: f32) -> std::ops::Range<usize> {
        let line = |y: f32| ((y - b.first) / self.gap).max(0.0);
        let a = b.from + line(from).floor() as usize * self.cols;
        let z = b.from + line(to).ceil() as usize * self.cols;
        a.min(b.to)..z.min(b.to)
    }

    /// So many lines further up or down, in the same column. Above the first line there is nothing.
    pub fn line_step(&self, mut row: usize, by: isize) -> Option<usize> {
        for _ in 0..by.unsigned_abs() {
            let n = self.block(row)?;
            let (b, cols) = (self.blocks[n], self.cols);
            let column = (row - b.from) % cols;
            let line = (row - b.from) / cols;
            let last = (b.to - b.from - 1) / cols;
            row = if by > 0 {
                match self.blocks.get(n + 1) {
                    _ if line < last => (row + cols).min(b.to - 1),
                    Some(next) => (next.from + column).min(next.to - 1),
                    None => return Some(row),
                }
            } else if line > 0 {
                row - cols
            } else {
                let up = self.blocks[n.checked_sub(1)?];
                (up.from + (up.to - up.from - 1) / cols * cols + column).min(up.to - 1)
            };
        }
        Some(row)
    }
}

/// Which shape this page has. Some pages only have some of them.
pub fn of(pane: &Pane, chosen: &[(Path, Shape)]) -> Shape {
    match (wanted(chosen, &key(pane)), pane.page.body) {
        (Shape::One, Body::Home | Body::Empty(_)) => Shape::Tiles,
        (shape, _) => shape,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choosing() {
        let mut chosen = Vec::new();
        let at = |path: &str| wide(path);
        choose(&mut chosen, at(r"C:\Photos"), Shape::Big);
        choose(&mut chosen, at(r"C:\Photos\Old"), Shape::List);
        assert_eq!([r"C:\", r"C:\Photos", r"C:\Photos\New", r"c:\photos\old\1999", r"C:\Photos 2"].map(|p| wanted(&chosen, &at(p))), [Shape::Tiles, Shape::Big, Shape::Big, Shape::List, Shape::Tiles]);
        // A choice for a folder goes for everything in it.
        choose(&mut chosen, at(r"C:\Photos"), Shape::Tiles);
        assert!(chosen.is_empty());
        let gone = at("*gone");
        assert_eq!(wanted(&chosen, &gone), Shape::List);
        choose(&mut chosen, gone.clone(), Shape::Tiles);
        assert_eq!(wanted(&chosen, &gone), Shape::Tiles);
        choose(&mut chosen, gone, Shape::List);
        assert!(chosen.is_empty());
    }

    #[test]
    fn standing_and_stepping() {
        let groups = [("Folders", 0), ("Files", 5)].map(|(name, from)| Group { name: name.into(), from });
        let lay = Lay::new(Shape::Tiles, &groups, 12, 740.0, 200.0);
        // 692 wide: three of them, with 8 between.
        assert_eq!((lay.cols, lay.gap, lay.blocks.len()), (3, 86.0, 2));
        assert_eq!((lay.spot(0), lay.spot(4).1, lay.spot(5).1), ((INSET, 250.0), 336.0, 250.0 + 172.0 + 18.0 + 50.0));
        // Down goes on in the same column, also in the next group, and to the last one if a line is shorter.
        assert_eq!([(2, 1), (4, 1), (3, 1), (9, 1), (11, 1), (6, -1), (7, -1), (0, 3)].map(|(row, by)| lay.line_step(row, by)), [Some(4), Some(6), Some(5), Some(11), Some(11), Some(4), Some(4), Some(8)]);
        assert_eq!((lay.line_step(1, -1), lay.line_step(8, -9)), (None, None));
        let b = lay.blocks[1];
        assert_eq!((lay.seen(&b, 0.0, 100.0), lay.seen(&b, b.first + 100.0, b.first + 180.0), lay.seen(&b, 0.0, 9999.0)), (5..5, 8..12, 5..12));
        // A list has one column, and a narrow page one wide tile.
        assert_eq!((Lay::new(Shape::List, &groups, 12, 720.0, 0.0).cols, Lay::new(Shape::Tiles, &groups, 12, 330.0, 0.0).cols), (1, 1));
        assert!(Lay::new(Shape::Tiles, &[], 0, 720.0, 0.0).line_step(0, 1).is_none());
    }
}
