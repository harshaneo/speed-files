//! Turning, flipping and cutting photos without making them worse. A JPEG has a small note in it that says which side is
//! up, and every app goes by it. So however often it is turned, turning it back gives the same photo again. A PNG is
//! exact anyway, so its dots are put in their new places and written once more, just as they were.

use crate::{jpeg, png};

/// What can be done to a photo without cutting it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Way {
    /// By a quarter.
    Right,
    Left,
    /// As in a mirror: left and right change places, or top and bottom.
    Across,
    Over,
}

impl Way {
    pub const ALL: [Way; 4] = [Way::Right, Way::Left, Way::Across, Way::Over];

    /// The one that undoes it.
    pub fn back(self) -> Way {
        match self {
            Way::Right => Way::Left,
            Way::Left => Way::Right,
            same => same,
        }
    }

    pub fn is_flip(self) -> bool {
        matches!(self, Way::Across | Way::Over)
    }

    /// Which side is up of a photo that stood straight before.
    pub fn up(self) -> u16 {
        next(1, self)
    }
}

/// The part of a photo that stays, in dots, as the person sees it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cut {
    pub x: u32,
    pub y: u32,
    pub wide: u32,
    pub high: u32,
}

/// What the start of a photo says: how big it is, as the person sees it, and where it can be cut.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Head {
    pub wide: u32,
    pub high: u32,
    /// Which side is up, from 1 to 8.
    up: u16,
    /// Of the photo as it is written: an edge at the left and at the top can only be at every so many dots.
    step: (u32, u32),
}

/// Whether what is written across is seen from the top down, and whether across or down begins at the other end.
fn seen(up: u16) -> (bool, bool, bool) {
    (up >= 5, matches!(up, 2 | 3 | 7 | 8), matches!(up, 3 | 4 | 6 | 7))
}

impl Head {
    /// None if this kind of photo cannot be cut. The start of the file is enough.
    pub fn of(start: &[u8]) -> Option<Head> {
        let (wide, high, up, step) = if let Some(h) = jpeg::head(start) {
            (h.wide, h.high, up(start), h.step)
        } else {
            let (wide, high) = png::size(start)?;
            (wide, high, 1, (1, 1))
        };
        let (wide, high) = if seen(up).0 { (high, wide) } else { (wide, high) };
        Some(Head { wide, high, up, step })
    }

    /// How big it is as it is written.
    fn written(&self) -> (u32, u32) {
        if seen(self.up).0 { (self.high, self.wide) } else { (self.wide, self.high) }
    }

    /// From how it is seen to how it is written.
    fn inside(&self, c: Cut) -> Cut {
        let (turned, x_back, y_back) = seen(self.up);
        let (w, h) = self.written();
        let c = if turned { Cut { x: c.y, y: c.x, wide: c.high, high: c.wide } } else { c };
        Cut { x: if x_back { w - c.x - c.wide } else { c.x }, y: if y_back { h - c.y - c.high } else { c.y }, ..c }
    }

    /// And the other way.
    fn outside(&self, c: Cut) -> Cut {
        let (turned, x_back, y_back) = seen(self.up);
        let (w, h) = self.written();
        let c = Cut { x: if x_back { w - c.x - c.wide } else { c.x }, y: if y_back { h - c.y - c.high } else { c.y }, ..c };
        if turned { Cut { x: c.y, y: c.x, wide: c.high, high: c.wide } } else { c }
    }

    /// An edge can be at every so many dots, across and down, as the person sees it.
    pub fn steps(&self) -> (u32, u32) {
        if seen(self.up).0 { (self.step.1, self.step.0) } else { self.step }
    }

    /// The same as `fit`, but it keeps its size and goes to where the nearest step is.
    pub fn place(&self, wish: Cut) -> Cut {
        let (wide, high) = (wish.wide.clamp(1, self.wide), wish.high.clamp(1, self.high));
        let c = self.inside(Cut { x: wish.x.min(self.wide - wide), y: wish.y.min(self.high - high), wide, high });
        let (w, h) = self.written();
        let near = |at: u32, len: u32, all: u32, step: u32| ((at + step / 2) / step * step).min((all - len) / step * step);
        self.outside(Cut { x: near(c.x, c.wide, w, self.step.0), y: near(c.y, c.high, h, self.step.1), ..c })
    }

    /// The part that can really be cut out and is nearest to this one. Never empty, and never outside of the photo.
    pub fn fit(&self, wish: Cut) -> Cut {
        let (wide, high) = (wish.wide.clamp(1, self.wide), wish.high.clamp(1, self.high));
        let c = self.inside(Cut { x: wish.x.min(self.wide - wide), y: wish.y.min(self.high - high), wide, high });
        // The far edge stays. The near one goes to where a step begins that is not behind it.
        let near = |at: u32, len: u32, step: u32| {
            let to = (at + step / 2) / step * step;
            let to = if to < at + len { to } else { at / step * step };
            (to, at + len - to)
        };
        let ((x, wide), (y, high)) = (near(c.x, c.wide, self.step.0), near(c.y, c.high, self.step.1));
        self.outside(Cut { x, y, wide, high })
    }
}

/// Only this part of the photo. None if it cannot be cut there, or if it is not built as it should be.
pub fn cut(file: &[u8], part: Cut) -> Option<Vec<u8>> {
    let head = Head::of(file)?;
    let inside = |at: u32, len: u32, all: u32| len > 0 && at.checked_add(len).is_some_and(|end| end <= all);
    if !inside(part.x, part.wide, head.wide) || !inside(part.y, part.high, head.high) || head.fit(part) != part {
        return None;
    }
    let c = head.inside(part);
    if jpeg::head(file).is_none() {
        return png::cut(file, (c.x, c.y, c.wide, c.high));
    }
    jpeg::cut(file, (c.x, c.y, c.wide, c.high), |kind, inside| kept(kind, inside, (c.wide, c.high)))
}

/// Many photos carry a small one of themselves, for lists. In a cut photo that would still show what was cut away.
fn kept(kind: u8, inside: &[u8], (wide, high): (u32, u32)) -> Option<Vec<u8>> {
    match kind {
        0xE0 if inside.starts_with(b"JFIF\0") => {
            let mut lines = inside.get(..12)?.to_vec();
            lines.extend([0, 0]);
            Some(jpeg::piece(kind, &lines))
        }
        0xE1 if inside.starts_with(b"Exif\0\0") => {
            let mut new = inside.to_vec();
            clean(&mut new[6..], wide, high);
            Some(jpeg::piece(kind, &new))
        }
        // Other photos in the same file, and what belongs to them.
        0xE2 if inside.starts_with(b"MPF\0") => None,
        _ if holds(inside, b"\xFF\xD8\xFF") || holds(inside, b"xmpGImg") || holds(inside, b"GContainer") || holds(inside, b"/9j/") => None,
        0xE0 => None,
        _ => Some(jpeg::piece(kind, inside)),
    }
}

fn holds(all: &[u8], some: &[u8]) -> bool {
    all.windows(some.len()).any(|w| w == some)
}

/// Takes the small photo out of the notes of a camera, and writes the new size into them. Everything stays in its place.
pub fn clean(tags: &mut [u8], wide: u32, high: u32) {
    let mut at = 0;
    while let Some(start) = tags.get(at..).and_then(|t| t.windows(3).position(|w| w == [0xFF, 0xD8, 0xFF])).map(|p| p + at) {
        let end = tags[start..].windows(2).position(|w| w == [0xFF, 0xD9]).map_or(tags.len(), |p| start + p + 2);
        tags[start..end].fill(0);
        at = end;
    }
    let Some(notes) = Notes::of(tags) else { return };
    let mut write: Vec<(usize, u32, bool)> = Vec::new();
    let mut lists = notes.four(4).map(|at| at as usize).into_iter().collect::<Vec<_>>();
    if let Some(&first) = lists.first() {
        // No second list, which is about the small photo.
        if let Some(many) = notes.two(first) {
            write.push((first + 2 + many as usize * 12, 0, true));
        }
        lists.extend(notes.line(first, 0x8769).and_then(|line| notes.four(line + 8)).map(|at| at as usize));
    }
    for list in lists {
        for (tag, size) in [(0x0100, wide), (0x0101, high), (0xA002, wide), (0xA003, high)] {
            if let Some(line) = notes.line(list, tag) {
                write.push((line + 8, size, notes.two(line + 2) == Some(4)));
            }
        }
    }
    let big = notes.big;
    for (at, n, long) in write {
        let (four, two) = (if big { n.to_be_bytes() } else { n.to_le_bytes() }, if big { (n as u16).to_be_bytes() } else { (n as u16).to_le_bytes() });
        let bytes = if long { &four[..] } else { &two[..] };
        if let Some(place) = tags.get_mut(at..at + bytes.len()) {
            place.copy_from_slice(bytes);
        }
    }
}

/// The notes of a camera: lists of lines, and each line is one note.
pub struct Notes<'a> {
    tags: &'a [u8],
    pub big: bool,
}

impl<'a> Notes<'a> {
    pub fn of(tags: &'a [u8]) -> Option<Notes<'a>> {
        let big = match tags.get(..4)? {
            b"MM\0\x2A" => true,
            b"II\x2A\0" => false,
            _ => return None,
        };
        Some(Notes { tags, big })
    }

    pub fn two(&self, at: usize) -> Option<u16> {
        let bytes = *self.tags.get(at..)?.first_chunk()?;
        Some(if self.big { u16::from_be_bytes(bytes) } else { u16::from_le_bytes(bytes) })
    }

    pub fn four(&self, at: usize) -> Option<u32> {
        let bytes = *self.tags.get(at..)?.first_chunk()?;
        Some(if self.big { u32::from_be_bytes(bytes) } else { u32::from_le_bytes(bytes) })
    }

    /// Where this note stands in a list.
    pub fn line(&self, list: usize, tag: u16) -> Option<usize> {
        let many = self.two(list)? as usize;
        (0..many).map(|n| list + 2 + n * 12).find(|&line| self.two(line) == Some(tag)).filter(|line| line + 12 <= self.tags.len())
    }
}

/// Which side is up. 1 if it does not say.
fn up(file: &[u8]) -> u16 {
    match turned(file, Way::Right) {
        Some(Turned::Note { was, big, .. }) => Some(if big { u16::from_be_bytes(was) } else { u16::from_le_bytes(was) }).filter(|n| (1..=8).contains(n)).unwrap_or(1),
        _ => 1,
    }
}

/// What has to be written to turn it.
#[derive(Debug, PartialEq)]
pub enum Turned {
    /// It has the note already: these two bytes go there.
    Note { at: usize, was: [u8; 2], now: [u8; 2], big: bool },
    /// It has none, or is a PNG, so this is the whole file.
    Whole(Vec<u8>),
}

/// Which side is up, as cameras count it from 1 to 8. The even way round are those for photos seen in a mirror.
fn next(now: u16, way: Way) -> u16 {
    // Each one becomes the one after it when it is turned to the right.
    const ROUND: [[u16; 4]; 2] = [[1, 6, 3, 8], [2, 7, 4, 5]];
    let now = if (1..=8).contains(&now) { now } else { 1 };
    match way {
        Way::Across => return [2, 1, 4, 3, 6, 5, 8, 7][now as usize - 1],
        Way::Over => return [4, 3, 2, 1, 8, 7, 6, 5][now as usize - 1],
        _ => {}
    }
    let round = ROUND.iter().find(|r| r.contains(&now)).unwrap_or(&ROUND[0]);
    let n = round.iter().position(|&r| r == now).unwrap_or(0);
    round[(n + if way == Way::Right { 1 } else { 3 }) % 4]
}

pub const NOTE: u16 = 0x0112;
/// A piece of a JPEG says how long it is in two bytes, which count too.
const MOST: usize = 65_533;

/// None if this is no JPEG and no PNG, or one that is not built as it should be. Then it is left alone.
pub fn turned(file: &[u8], way: Way) -> Option<Turned> {
    if !file.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return png::turned(file, way).map(Turned::Whole);
    }
    let mut at = 2;
    // Where a new note belongs: at the start, but behind the one thing that wants to be first.
    let mut place = 2;
    loop {
        if *file.get(at)? != 0xFF {
            return None;
        }
        let kind = *file.get(at + 1)?;
        match kind {
            0xFF => at += 1,
            // The photo itself starts, and no note came before it.
            0xDA => break,
            0xD8 | 0xD9 | 0x01 | 0xD0..=0xD7 => return None,
            _ => {
                let len = u16::from_be_bytes([*file.get(at + 2)?, *file.get(at + 3)?]) as usize;
                let inside = file.get(at + 4..(at + 2).checked_add(len)?)?;
                if kind == 0xE1 && let Some(tags) = inside.strip_prefix(b"Exif\0\0") {
                    return in_tags(file, at, tags, way);
                }
                at += 2 + len;
                if kind == 0xE0 && place == 2 {
                    place = at;
                }
            }
        }
    }
    let mut tags = b"MM\0\x2A\0\0\0\x08\0\x01".to_vec();
    tags.extend(entry(true, way.up()));
    tags.extend([0; 4]);
    Some(Turned::Whole([&file[..place], &piece(&tags), &file[place..]].concat()))
}

/// One line in the list of notes: which one, that it is a small number, that there is one, and the number.
fn entry(big: bool, up: u16) -> [u8; 12] {
    let mut line = [0; 12];
    let two = |n: u16| if big { n.to_be_bytes() } else { n.to_le_bytes() };
    line[..2].copy_from_slice(&two(NOTE));
    line[2..4].copy_from_slice(&two(3));
    line[4..8].copy_from_slice(&if big { 1u32.to_be_bytes() } else { 1u32.to_le_bytes() });
    line[8..10].copy_from_slice(&two(up));
    line
}

fn piece(tags: &[u8]) -> Vec<u8> {
    let len = (tags.len() + 8) as u16;
    [&[0xFF, 0xE1], &len.to_be_bytes()[..], b"Exif\0\0", tags].concat()
}

/// It has notes from the camera. `start` is where that piece of the file starts.
fn in_tags(file: &[u8], start: usize, tags: &[u8], way: Way) -> Option<Turned> {
    let notes = Notes::of(tags)?;
    let (big, two, four) = (notes.big, |at: usize| notes.two(at), |at: usize| notes.four(at));
    let list = four(4)? as usize;
    let many = two(list)? as usize;
    let first = list + 2;
    let lines = tags.get(first..first + many * 12)?;
    for n in 0..many {
        let line = first + n * 12;
        if two(line)? == NOTE {
            if (two(line + 2)?, four(line + 4)?) != (3, 1) {
                return None;
            }
            let now = next(two(line + 8)?, way);
            // Behind the start of the piece, its length and "Exif".
            let at = start + 10 + line + 8;
            return Some(Turned::Note { at, was: *file.get(at..)?.first_chunk()?, now: if big { now.to_be_bytes() } else { now.to_le_bytes() }, big });
        }
    }
    // The list gets one line more, and with that it needs a new place: behind everything that is there. All other
    // notes stay where they are, because they are found by their distance from the start.
    let mut new = tags.to_vec();
    if new.len() % 2 == 1 {
        new.push(0);
    }
    let to = new.len() as u32;
    new[4..8].copy_from_slice(&if big { to.to_be_bytes() } else { to.to_le_bytes() });
    new.extend(if big { (many as u16 + 1).to_be_bytes() } else { (many as u16 + 1).to_le_bytes() });
    // They have to stand in order.
    let before = (0..many).take_while(|n| two(first + n * 12).is_some_and(|tag| tag < NOTE)).count() * 12;
    new.extend(&lines[..before]);
    new.extend(entry(big, way.up()));
    new.extend(&lines[before..]);
    new.extend(tags.get(first + many * 12..first + many * 12 + 4)?); // where the next list is
    if new.len() + 8 > MOST {
        return None;
    }
    let end = start + 10 + tags.len();
    Some(Turned::Whole([&file[..start], &piece(&new), &file[end..]].concat()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const REST: &[u8] = &[0xFF, 0xDB, 0, 4, 9, 9, 0xFF, 0xDA, 0, 2, 1, 2, 3, 0xFF, 0xD9];

    fn turn(file: &[u8], right: bool) -> Vec<u8> {
        change(file, if right { Way::Right } else { Way::Left })
    }

    fn change(file: &[u8], way: Way) -> Vec<u8> {
        match turned(file, way).unwrap() {
            Turned::Whole(new) => new,
            Turned::Note { at, was, now, .. } => {
                assert_eq!(file[at..at + 2], was);
                let mut new = file.to_vec();
                new[at..at + 2].copy_from_slice(&now);
                new
            }
        }
    }

    #[test]
    fn round_and_round() {
        for start in 1..=8 {
            let four = (0..4).fold(start, |now, _| next(now, Way::Right));
            assert_eq!(four, start);
            assert!(Way::ALL.iter().all(|&way| next(next(start, way), way.back()) == start));
            // Both flips together are half a turn.
            assert_eq!(next(next(start, Way::Across), Way::Over), next(next(start, Way::Right), Way::Right));
            // Seen in a mirror, a turn goes the other way.
            assert_eq!(next(next(next(start, Way::Across), Way::Right), Way::Across), next(start, Way::Left));
        }
        assert_eq!([1, 6, 3, 8, 2, 7, 4, 5, 0, 99].map(|n| next(n, Way::Right)), [6, 3, 8, 1, 7, 4, 5, 2, 6, 6]);
    }

    #[test]
    fn moving_a_part() {
        for up in 1..=8 {
            let (wide, high) = if seen(up).0 { (50, 100) } else { (100, 50) };
            let head = Head { wide, high, up, step: (16, 8) };
            assert_eq!(head.steps(), if seen(up).0 { (8, 16) } else { (16, 8) });
            for wish in (0..12).map(|n| Cut { x: n * 9, y: 110 - n * 10, wide: 20, high: 30 }) {
                let c = head.place(wish);
                // As big as it was, not over the edge, and at a place where it can really be cut.
                assert!((c.wide, c.high) == (20, 30) && c.x + c.wide <= wide && c.y + c.high <= high, "{up} {wish:?} {c:?}");
                assert_eq!(head.fit(c), c, "{up} {wish:?}");
            }
        }
    }

    #[test]
    fn without_a_note() {
        // As a screenshot or a chat app leaves it: no notes at all. The one that wants to be first stays first.
        let first: &[u8] = &[0xFF, 0xD8, 0xFF, 0xE0, 0, 7, b'J', b'F', b'I', b'F', 0];
        let file = [first, REST].concat();
        let new = turn(&file, true);
        assert!(new.starts_with(first) && new.ends_with(REST) && new.len() == file.len() + 36);
        assert_eq!((up(&new), up(&turn(&new, true)), up(&turn(&new, false)), up(&turn(&file, false))), (6, 3, 1, 8));
        // From now on only the note changes.
        assert_eq!(turn(&new, true).len(), new.len());
    }

    #[test]
    fn from_a_camera_without_that_note() {
        for big in [true, false] {
            let two = |n: u16| if big { n.to_be_bytes() } else { n.to_le_bytes() };
            let four = |n: u32| if big { n.to_be_bytes() } else { n.to_le_bytes() };
            // Two notes, one below ours and one above, and something behind the list that they lead to.
            let mut tags = if big { b"MM\0\x2A".to_vec() } else { b"II\x2A\0".to_vec() };
            tags.extend(four(8));
            tags.extend(two(2));
            for (tag, value) in [(0x010F, 38), (0x0132, 40)] {
                [&two(tag)[..], &two(2), &four(3), &four(value)].iter().for_each(|b| tags.extend(*b));
            }
            tags.extend(four(77));
            tags.extend(b"ab\0cd");
            let file = [&[0xFF, 0xD8][..], &piece(&tags), REST].concat();
            let new = turn(&file, false);
            assert!(new.ends_with(REST));
            assert_eq!((up(&new), up(&turn(&new, false))), (8, 3));
            // What was there is still at the same distance, and the new list has all three in order.
            let inside = &new[12..];
            assert_eq!(inside[8..tags.len()], tags[8..]);
            let list = tags.len() + tags.len() % 2;
            assert_eq!(inside[4..8], four(list as u32));
            assert_eq!(inside[list..list + 2], two(3));
            assert_eq!([2, 14, 26].map(|n| [inside[list + n], inside[list + n + 1]]), [two(0x010F), two(NOTE), two(0x0132)]);
            assert_eq!(inside[list + 38..list + 42], four(77));
        }
    }

    #[test]
    fn cut_as_it_is_seen() {
        let whole = jpeg::tests::WHOLE;
        let start = Head::of(whole).unwrap();
        assert_eq!((start.wide, start.high, start.step), (150, 100, (16, 16)));
        for up in 1..=8u16 {
            // The same photo with every side up once.
            let file = match turned(whole, Way::Right).unwrap() {
                Turned::Whole(mut new) => {
                    let at = new.windows(4).position(|w| w == [1, 0x12, 0, 3]).unwrap() + 8;
                    new[at..at + 2].copy_from_slice(&up.to_be_bytes());
                    new
                }
                note => panic!("{note:?}"),
            };
            let head = Head::of(&file).unwrap();
            assert_eq!((head.wide, head.high, head.up), if up < 5 { (150, 100, up) } else { (100, 150, up) });
            for wish in [Cut { x: 0, y: 0, wide: 50, high: 40 }, Cut { x: 33, y: 21, wide: 41, high: 55 }, Cut { x: 99, y: 99, wide: 1, high: 1 }, Cut { x: 7, y: 7, wide: 9999, high: 9999 }, Cut::default()] {
                let fits = head.fit(wish);
                assert_eq!((head.fit(fits), head.outside(head.inside(fits))), (fits, fits), "{up} {wish:?}");
                assert!(fits.x + fits.wide <= head.wide && fits.y + fits.high <= head.high && fits.wide > 0 && fits.high > 0);
                // No edge moves by more than half a step, if there is room for that.
                if (wish.x, wish.wide) == (33, 41) {
                    assert!(fits.x.abs_diff(33) <= 8 && fits.y.abs_diff(21) <= 8 && (fits.x + fits.wide).abs_diff(74) <= 8 && (fits.y + fits.high).abs_diff(76) <= 8, "{fits:?}");
                }
                let new = Head::of(&cut(&file, fits).unwrap()).unwrap();
                assert_eq!((new.wide, new.high, new.up), (fits.wide, fits.high, up));
            }
        }
        assert_eq!(cut(whole, Cut { x: 1, y: 0, wide: 20, high: 20 }), None);
        assert_eq!(cut(whole, Cut { x: 0, y: 0, wide: 151, high: 20 }), None);
    }

    #[test]
    fn nothing_of_what_was_cut_away_stays() {
        let small = [0xFF, 0xD8, 0xFF, 0xDB, 1, 2, 3, 0xFF, 0xD9];
        // Notes with a size, a way to more notes with a size, and a second list with a small photo.
        let mut tags = b"II\x2A\0\x08\0\0\0\x01\0".to_vec();
        tags.extend([0x69, 0x87, 4, 0, 1, 0, 0, 0, 26, 0, 0, 0]);
        tags.extend(44u32.to_le_bytes());
        tags.extend([1, 0, 0x02, 0xA0, 4, 0, 1, 0, 0, 0, 150, 0, 0, 0, 0, 0, 0, 0]);
        tags.extend([0, 0]);
        tags.extend(small);
        let first = |new: &[&[u8]]| [&jpeg::tests::WHOLE[..2], &new.concat(), &jpeg::tests::WHOLE[2..]].concat();
        let other = [&b"MPF\0"[..], &small].concat();
        let file = first(&[&piece(&tags), &jpeg::piece(0xE2, &other), &jpeg::piece(0xE2, b"ICC_PROFILE\0\x01\x01made up"), &jpeg::piece(0xE1, b"http://ns.adobe.com/xap/1.0/\0<a>five stars</a>")]);
        let new = cut(&file, Cut { x: 16, y: 0, wide: 64, high: 32 }).unwrap();
        assert!(!holds(&new[2..], &[0xFF, 0xD8]) && !holds(&new, b"MPF") && holds(&new, b"made up") && holds(&new, b"five stars"));
        let at = new.windows(6).position(|w| w == b"Exif\0\0").unwrap() + 6;
        assert_eq!((new[at + 22..at + 26].to_vec(), new[at + 36..at + 40].to_vec()), (vec![0; 4], vec![64, 0, 0, 0]));
        // Notes that are wrong anywhere never break it.
        for n in 0..tags.len() {
            for wrong in [0, 1, 0x7F, 0xFF] {
                let mut bad = tags.clone();
                bad[n] = wrong;
                clean(&mut bad, 9, 9);
                clean(&mut tags[..n].to_vec(), 9, 9);
            }
        }
    }

    #[test]
    fn what_is_no_photo_is_left_alone() {
        let good = turn(&[&[0xFF, 0xD8][..], REST].concat(), true);
        for bad in [&b""[..], b"\x89PNG\r\n", b"\xFF\xD8\xFF", b"\xFF\xD8\xFF\xE1\xFF\xFFExif\0\0MM"] {
            assert_eq!(turned(bad, Way::Right), None);
        }
        // Cut off or wrong anywhere, it never breaks, and never reaches behind the end.
        for n in 0..good.len() {
            let _ = turned(&good[..n], Way::Right);
            for wrong in [0, 0x7F, 0xFF] {
                let mut bad = good.clone();
                bad[n] = wrong;
                if let Some(Turned::Note { at, .. }) = turned(&bad, Way::Right) {
                    assert!(at + 2 <= bad.len());
                }
            }
        }
    }
}
