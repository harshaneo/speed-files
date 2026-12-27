//! Turning a photo without touching its dots. A JPEG has a small note in it that says which side is up, and every app
//! goes by it. So nothing gets worse, however often it is turned, and turning it back gives the same photo again.

/// What has to be written to turn it.
#[derive(Debug, PartialEq)]
pub enum Turned {
    /// It has the note already: these two bytes go there.
    Note { at: usize, was: [u8; 2], now: [u8; 2] },
    /// It has none, so this is the whole file with one.
    Whole(Vec<u8>),
}

/// Which side is up, as cameras count it from 1 to 8. The even way round are those for photos seen in a mirror.
fn next(now: u16, right: bool) -> u16 {
    // Each one becomes the one after it when it is turned to the right.
    const ROUND: [[u16; 4]; 2] = [[1, 6, 3, 8], [2, 7, 4, 5]];
    let now = if (1..=8).contains(&now) { now } else { 1 };
    let round = ROUND.iter().find(|r| r.contains(&now)).unwrap_or(&ROUND[0]);
    let n = round.iter().position(|&r| r == now).unwrap_or(0);
    round[(n + if right { 1 } else { 3 }) % 4]
}

const NOTE: u16 = 0x0112;
/// A piece of a JPEG says how long it is in two bytes, which count too.
const MOST: usize = 65_533;

/// None if this is no JPEG, or one that is not built as it should be. Then it is left alone.
pub fn turned(file: &[u8], right: bool) -> Option<Turned> {
    if !file.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return None;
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
                    return in_tags(file, at, tags, right);
                }
                at += 2 + len;
                if kind == 0xE0 && place == 2 {
                    place = at;
                }
            }
        }
    }
    let mut tags = b"MM\0\x2A\0\0\0\x08\0\x01".to_vec();
    tags.extend(entry(true, next(1, right)));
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
fn in_tags(file: &[u8], start: usize, tags: &[u8], right: bool) -> Option<Turned> {
    let big = match tags.get(..4)? {
        b"MM\0\x2A" => true,
        b"II\x2A\0" => false,
        _ => return None,
    };
    let two = |at: usize| Some(if big { u16::from_be_bytes(*tags.get(at..)?.first_chunk()?) } else { u16::from_le_bytes(*tags.get(at..)?.first_chunk()?) });
    let four = |at: usize| Some(if big { u32::from_be_bytes(*tags.get(at..)?.first_chunk()?) } else { u32::from_le_bytes(*tags.get(at..)?.first_chunk()?) });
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
            let now = next(two(line + 8)?, right);
            // Behind the start of the piece, its length and "Exif".
            let at = start + 10 + line + 8;
            return Some(Turned::Note { at, was: *file.get(at..)?.first_chunk()?, now: if big { now.to_be_bytes() } else { now.to_le_bytes() } });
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
    new.extend(entry(big, next(1, right)));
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

    fn up(file: &[u8]) -> u16 {
        // Turning it to the right and asking what stood there before says which side is up now.
        match turned(file, true) {
            Some(Turned::Note { was, .. }) => if was[0] == 0 { was[1] as u16 } else { was[0] as u16 },
            _ => 0,
        }
    }

    fn turn(file: &[u8], right: bool) -> Vec<u8> {
        match turned(file, right).unwrap() {
            Turned::Whole(new) => new,
            Turned::Note { at, was, now } => {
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
            let four = (0..4).fold(start, |now, _| next(now, true));
            assert_eq!((four, next(next(start, true), false)), (start, start));
        }
        assert_eq!([1, 6, 3, 8, 2, 7, 4, 5, 0, 99].map(|n| next(n, true)), [6, 3, 8, 1, 7, 4, 5, 2, 6, 6]);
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
    fn what_is_no_photo_is_left_alone() {
        let good = turn(&[&[0xFF, 0xD8][..], REST].concat(), true);
        for bad in [&b""[..], b"\x89PNG\r\n", b"\xFF\xD8\xFF", b"\xFF\xD8\xFF\xE1\xFF\xFFExif\0\0MM"] {
            assert_eq!(turned(bad, true), None);
        }
        // Cut off or wrong anywhere, it never breaks, and never reaches behind the end.
        for n in 0..good.len() {
            let _ = turned(&good[..n], true);
            for wrong in [0, 0x7F, 0xFF] {
                let mut bad = good.clone();
                bad[n] = wrong;
                if let Some(Turned::Note { at, .. }) = turned(&bad, true) {
                    assert!(at + 2 <= bad.len());
                }
            }
        }
    }
}
