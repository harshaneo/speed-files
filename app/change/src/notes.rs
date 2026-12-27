//! What a camera wrote into a photo: when, where and with what. It stands in every kind of photo in the same form, only
//! in another place. So it can go along when a photo becomes another kind of file.

use crate::photos::{NOTE, Notes, clean};
use crate::{jpeg, png};

/// The notes, wherever this kind of file has them.
pub fn notes_of(file: &[u8]) -> Option<Vec<u8>> {
    let plain = |t: &[u8]| t.strip_prefix(b"Exif\0\0").unwrap_or(t).to_vec();
    let found = if file.starts_with(&[0xFF, 0xD8, 0xFF]) {
        let mut all = jpeg::Pieces::new(file)?;
        std::iter::from_fn(|| all.next()).find_map(|(kind, inside)| inside.strip_prefix(b"Exif\0\0").filter(|_| kind == 0xE1)).map(<[u8]>::to_vec)
    } else if file.starts_with(b"RIFF") && file.get(8..12) == Some(b"WEBP") {
        let mut rest = file.get(12..)?;
        std::iter::from_fn(move || {
            let long = u32::from_le_bytes(*rest.get(4..)?.first_chunk()?) as usize;
            let (name, inside) = (rest.get(..4)?, rest.get(8..8usize.checked_add(long)?)?);
            rest = rest.get(8 + long.next_multiple_of(2)..).unwrap_or_default();
            Some((name, inside))
        })
        .find(|c| c.0 == b"EXIF")
        .map(|c| plain(c.1))
    } else if file.get(4..8) == Some(b"ftyp") {
        in_boxes(file).map(|t| plain(&t))
    } else {
        png::pieces(file).find(|p| p.0 == b"eXIf").map(|p| plain(p.1))
    };
    found.filter(|t| Notes::of(t).is_some())
}

/// Which side is up, from 1 to 8. Photos of the newest phones (HEIC) are put right while they are read.
pub fn up_of(file: &[u8]) -> u16 {
    if file.get(4..8) == Some(b"ftyp") {
        return 1;
    }
    // A TIFF is a list of such notes itself.
    let tags = if Notes::of(file).is_some() { file.to_vec() } else { notes_of(file).unwrap_or_default() };
    let up = || {
        let notes = Notes::of(&tags)?;
        notes.two(notes.line(notes.four(4)? as usize, NOTE)? + 8)
    };
    up().filter(|n| (1..=8).contains(n)).unwrap_or(1)
}

/// Puts the notes into a new JPEG or PNG in which the right side is up.
pub fn with_notes(made: Vec<u8>, notes: &[u8], wide: u32, high: u32) -> Vec<u8> {
    let mut tags = notes.to_vec();
    clean(&mut tags, wide, high);
    let place = Notes::of(&tags).and_then(|n| Some((n.line(n.four(4)? as usize, NOTE)? + 8, n.big)));
    if let Some((at, big)) = place
        && let Some(two) = tags.get_mut(at..at + 2)
    {
        two.copy_from_slice(&if big { 1u16.to_be_bytes() } else { 1u16.to_le_bytes() });
    }
    if made.starts_with(&[0xFF, 0xD8, 0xFF]) {
        // Behind the one thing that wants to be first. Too much for one piece stays out.
        let first = if made[3] == 0xE0 { made.get(4..6).map_or(2, |l| 4 + u16::from_be_bytes([l[0], l[1]]) as usize) } else { 2 };
        if tags.len() + 8 > 65_535 || first > made.len() {
            return made;
        }
        let piece = jpeg::piece(0xE1, &[&b"Exif\0\0"[..], &tags].concat());
        return [&made[..first], &piece, &made[first..]].concat();
    }
    if made.len() > 33 && png::pieces(&made).next().is_some() {
        let mut new = made[..33].to_vec();
        png::part(&mut new, b"eXIf", &tags);
        new.extend(&made[33..]);
        return new;
    }
    made
}

/// The parts of such a file, each with its name. Parts can have parts in them.
fn boxes(mut rest: &[u8]) -> impl Iterator<Item = (&[u8], &[u8])> {
    std::iter::from_fn(move || {
        let long = u32::from_be_bytes(*rest.first_chunk()?) as usize;
        let name = rest.get(4..8)?;
        let (from, long) = match long {
            0 => (8, rest.len()),
            1 => (16, usize::try_from(u64::from_be_bytes(*rest.get(8..)?.first_chunk()?)).ok()?),
            n => (8, n),
        };
        let inside = rest.get(from..long)?;
        rest = &rest[long..];
        Some((name, inside))
    })
}

/// Reads numbers one after the other.
struct Numbers<'a>(&'a [u8]);

impl Numbers<'_> {
    fn next(&mut self, bytes: usize) -> Option<u64> {
        let (now, rest) = (self.0.get(..bytes)?, &self.0[bytes..]);
        self.0 = rest;
        Some(now.iter().fold(0, |n, &b| n << 8 | u64::from(b)))
    }
}

/// HEIC and AVIF have a list of what is in them, and another one of where it is.
fn in_boxes(file: &[u8]) -> Option<Vec<u8>> {
    let meta = boxes(file).find(|b| b.0 == b"meta")?.1.get(4..)?;
    let find = |name: &[u8]| boxes(meta).find(|b| b.0 == name).map(|b| b.1);
    let list = find(b"iinf")?;
    let lines = list.get(if list.first()? == &0 { 6 } else { 8 }..)?;
    let wanted = boxes(lines).filter(|b| b.0 == b"infe").find_map(|(_, one)| {
        let short = match one.first()? {
            2 => 2,
            3 => 4,
            _ => return None,
        };
        let mut n = Numbers(one.get(4..)?);
        let id = n.next(short)?;
        n.next(2)?;
        n.0.starts_with(b"Exif").then_some(id)
    })?;
    let mut n = Numbers(find(b"iloc")?);
    let kind = n.next(1)?;
    n.next(3)?;
    let (a, b) = (n.next(1)?, n.next(1)?);
    let (offset, length, base, index) = ((a >> 4) as usize, (a & 15) as usize, (b >> 4) as usize, if kind == 0 { 0 } else { (b & 15) as usize });
    if [offset, length, base, index].iter().any(|&n| n > 8) {
        return None;
    }
    let wide = if kind < 2 { 2 } else { 4 };
    for _ in 0..n.next(wide)? {
        let id = n.next(wide)?;
        let how = if kind > 0 { n.next(2)? & 15 } else { 0 };
        n.next(2)?;
        let start = n.next(base)?;
        let mut all = Vec::new();
        for _ in 0..n.next(2)? {
            n.next(index)?;
            let (from, long) = (n.next(offset)?, n.next(length)?);
            if id == wanted {
                let from = usize::try_from(start.checked_add(from)?).ok()?;
                let place = if how == 1 { find(b"idat")? } else { file };
                all.extend(place.get(from..from.checked_add(usize::try_from(long).ok()?)?)?);
            }
        }
        if id == wanted {
            let skip = u32::from_be_bytes(*all.first_chunk()?) as usize;
            return all.get(4usize.checked_add(skip)?..).map(<[u8]>::to_vec);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Turned to the right, and taken with a made-up camera.
    fn tags() -> Vec<u8> {
        let mut t = b"II\x2A\0\x08\0\0\0\x02\0".to_vec();
        t.extend(b"\x0F\x01\x02\0\x03\0\0\0Me\0\0");
        t.extend(b"\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0");
        t
    }

    fn a_box(name: &[u8; 4], inside: &[u8]) -> Vec<u8> {
        [&(inside.len() as u32 + 8).to_be_bytes()[..], name, inside].concat()
    }

    #[test]
    fn notes_go_along() {
        let jpg = [&[0xFF, 0xD8][..], &jpeg::piece(0xE1, &[&b"Exif\0\0"[..], &tags()].concat()), &[0xFF, 0xDA, 0, 2, 0xFF, 0xD9]].concat();
        assert_eq!((notes_of(&jpg), up_of(&jpg)), (Some(tags()), 6));
        let webp = [&b"RIFF\0\0\0\0WEBPVP8 \x03\0\0\0abc\0EXIF"[..], &(tags().len() as u32).to_le_bytes(), &tags()].concat();
        assert_eq!((notes_of(&webp), up_of(&webp)), (Some(tags()), 6));
        // HEIC: the list says that number 7 is the notes, and the other list says where that is.
        let start = a_box(b"ftyp", b"heic");
        let what = a_box(b"iinf", &[&[0, 0, 0, 0, 0, 1][..], &a_box(b"infe", b"\x02\0\0\0\0\x07\0\0Exif\0")].concat());
        let make = |at: u32| {
            let place = a_box(b"iloc", &[&[0, 0, 0, 0, 0x44, 0, 0, 1, 0, 7, 0, 0, 0, 1][..], &at.to_be_bytes(), &(tags().len() as u32 + 10).to_be_bytes()].concat());
            [start.clone(), a_box(b"meta", &[&[0; 4][..], &what, &place].concat())].concat()
        };
        let at = make(0).len() as u32 + 8;
        let heic = [make(at), a_box(b"mdat", &[&b"\0\0\0\x06Exif\0\0"[..], &tags()].concat())].concat();
        assert_eq!((notes_of(&heic), up_of(&heic)), (Some(tags()), 1));
        for end in 0..heic.len() {
            notes_of(&heic[..end]); // half a file must not break anything
        }

        let new = with_notes(vec![0xFF, 0xD8, 0xFF, 0xDA, 0, 2, 0xFF, 0xD9], &tags(), 10, 20);
        assert_eq!(up_of(&new), 1, "it stands right now");
        assert!(notes_of(&new).unwrap().windows(2).any(|w| w == b"Me"));
        let dots = crate::Dots { width: 1, height: 1, dots: vec![1, 2, 3, 255] };
        let new = with_notes(png::png(&dots).unwrap(), &tags(), 1, 1);
        assert_eq!((up_of(&new), png::size(&new)), (1, Some((1, 1))));
        assert_eq!((notes_of(b""), up_of(b"")), (None, 1));
    }
}
