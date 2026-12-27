//! A picture on the clipboard, in the form in which Windows passes pictures around.

use speed_change::Dots;

/// Where in its bytes a colour is, and how to make it a number up to 255.
fn part(all: u32, mask: u32) -> u8 {
    if mask == 0 {
        return 0;
    }
    let (value, most) = ((all & mask) >> mask.trailing_zeros(), mask >> mask.trailing_zeros());
    (value as u64 * 255 / most as u64) as u8
}

/// The dots of it from the top left. None for the few kinds that no app of today uses.
pub fn dots(data: &[u8]) -> Option<Dots> {
    /// More dots than any screen has, and still no more memory than this PC can give.
    const MOST: usize = 200_000_000;
    let four = |at: usize| Some(u32::from_le_bytes(*data.get(at..)?.first_chunk()?));
    let two = |at: usize| Some(u16::from_le_bytes(*data.get(at..)?.first_chunk()?));
    let head = four(0)? as usize;
    if head < 40 {
        return None;
    }
    let (width, height) = (four(4)? as i32, four(8)? as i32);
    let (bits, how, colours) = (two(14)?, four(16)?, four(32)? as usize);
    let (w, h) = (usize::try_from(width).ok()?, height.unsigned_abs() as usize);
    if w == 0 || h == 0 || w.checked_mul(h)? > MOST || !matches!(bits, 24 | 32) || !matches!(how, 0 | 3) {
        return None;
    }
    let mut start = head;
    let mut masks = [0xFF_0000, 0xFF00, 0xFF, 0];
    if how == 3 {
        masks = [four(40)?, four(44)?, four(48)?, if head >= 56 { four(52)? } else { 0 }];
        if head == 40 {
            start += 12;
        }
    }
    start = start.checked_add(colours.checked_mul(4)?)?;
    let each = bits as usize / 8;
    let line = (w * each).next_multiple_of(4);
    let all = data.get(start..start.checked_add(line * h)?)?;
    let mut dots = Vec::with_capacity(w * h * 4);
    // Mostly the lowest line comes first.
    for y in 0..h {
        let row = &all[if height > 0 { h - 1 - y } else { y } * line..][..w * each];
        if each == 3 || masks == [0xFF_0000, 0xFF00, 0xFF, 0] {
            row.chunks_exact(each).for_each(|d| dots.extend([d[2], d[1], d[0], 255]));
        } else {
            for d in row.as_chunks::<4>().0 {
                let d = u32::from_le_bytes(*d);
                dots.extend([part(d, masks[0]), part(d, masks[1]), part(d, masks[2]), if masks[3] == 0 { 255 } else { part(d, masks[3]) }]);
            }
        }
    }
    // Many apps say how solid each dot is, and then leave all of it at nothing.
    if dots.as_chunks::<4>().0.iter().all(|d| d[3] == 0) {
        dots.as_chunks_mut::<4>().0.iter_mut().for_each(|d| d[3] = 255);
    }
    Some(Dots { width: w as u32, height: h as u32, dots })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn head(size: u32, w: i32, h: i32, bits: u16, how: u32, more: &[u32]) -> Vec<u8> {
        let mut all = Vec::new();
        [size, w as u32, h as u32, 1 | (bits as u32) << 16, how, 0, 0, 0, 0, 0].iter().chain(more).for_each(|n| all.extend(n.to_le_bytes()));
        all
    }

    #[test]
    fn pictures_as_windows_has_them() {
        // Two by two, from the bottom up, blue first, with two bytes at the end of each line that mean nothing.
        let mut some = head(40, 2, 2, 24, 0, &[]);
        some.extend([1, 2, 3, 4, 5, 6, 0, 0, 7, 8, 9, 10, 11, 12, 0, 0]);
        let want = vec![9, 8, 7, 255, 12, 11, 10, 255, 3, 2, 1, 255, 6, 5, 4, 255];
        assert_eq!(dots(&some).unwrap().dots, want);
        assert!((0..some.len()).all(|n| dots(&some[..n]).is_none()));
        // From the top down, with its colours in places of their own, as a screenshot has them.
        let mut some = head(40, 1, -2, 32, 3, &[0xFF_0000, 0xFF00, 0xFF]);
        some.extend([3, 2, 1, 0, 6, 5, 4, 0]);
        assert_eq!(dots(&some).unwrap().dots, [1, 2, 3, 255, 4, 5, 6, 255]);
        // Half see-through, and one that only says so.
        for (solid, want) in [(128, 128), (0, 255)] {
            let mut some = head(124, 1, 1, 32, 3, &[0xFF_0000, 0xFF00, 0xFF, 0xFF00_0000]);
            some.resize(124, 0);
            some.extend([3, 2, 1, solid]);
            assert_eq!(dots(&some).unwrap().dots, [1, 2, 3, want]);
        }
        assert!(dots(&head(40, i32::MAX, i32::MAX, 32, 0, &[])).is_none() && dots(&head(40, -5, 5, 32, 0, &[])).is_none());
    }
}
