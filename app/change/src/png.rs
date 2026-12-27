//! Writes a picture as a PNG, for one that was only on the clipboard. And turns or cuts one that is there: its dots are
//! read, put in their new places, and written again just as they were, with everything else that is in the file.

use crate::deflate;
use crate::photos::{Way, clean};
use speed_base::zip::{Sum, Trouble, inflate};

/// Dots from the top left, each with its red, green, blue and how solid it is.
#[derive(Clone, PartialEq)]
pub struct Dots {
    pub width: u32,
    pub height: u32,
    pub dots: Vec<u8>,
}

impl std::fmt::Debug for Dots {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} by {}", self.width, self.height)
    }
}

pub fn part(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend((data.len() as u32).to_be_bytes());
    out.extend(kind);
    out.extend(data);
    let mut sum = Sum::default();
    sum.add(kind);
    sum.add(data);
    out.extend(sum.end().to_be_bytes());
}

fn adler(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    // So many fit before the numbers get too big.
    for some in data.chunks(5552) {
        for &byte in some {
            a += byte as u32;
            b += a;
        }
        (a, b) = (a % 65521, b % 65521);
    }
    b << 16 | a
}

/// What stands between the left, the upper, and the one between them, as PNG wants it.
fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let (x, y, z) = (a as i32, b as i32, c as i32);
    let p = x + y - z;
    let (pa, pb, pc) = ((p - x).abs(), (p - y).abs(), (p - z).abs());
    if pa <= pb && pa <= pc { a } else if pb <= pc { b } else { c }
}

/// None if the dots are not as many as they should be.
pub fn png(picture: &Dots) -> Option<Vec<u8>> {
    let (w, h) = (picture.width as usize, picture.height as usize);
    if w == 0 || h == 0 || picture.dots.len() != w.checked_mul(h)?.checked_mul(4)? {
        return None;
    }
    let solid = picture.dots.as_chunks::<4>().0.iter().all(|d| d[3] == 255);
    let mut out = START.to_vec();
    let head = [&picture.width.to_be_bytes()[..], &picture.height.to_be_bytes(), &[8, if solid { 2 } else { 6 }, 0, 0, 0]].concat();
    part(&mut out, b"IHDR", &head);
    let packed = if solid {
        let dots: Vec<u8> = picture.dots.as_chunks::<4>().0.iter().flat_map(|d| [d[0], d[1], d[2]]).collect();
        pack(&dots, w * 3, 3, true)
    } else {
        pack(&picture.dots, w * 4, 4, true)
    };
    part(&mut out, b"IDAT", &packed);
    part(&mut out, b"IEND", &[]);
    Some(out)
}

const START: &[u8] = b"\x89PNG\r\n\x1A\n";

/// Lines of `long` bytes, packed. `each` is how many belong to one dot. Where dots are only numbers of colours, the
/// difference between two of them says nothing, so `differ` is off.
fn pack(dots: &[u8], long: usize, each: usize, differ: bool) -> Vec<u8> {
    let nothing = vec![0u8; long];
    let mut above = &nothing[..];
    let mut raw = Vec::with_capacity(dots.len() + dots.len() / long + 1);
    let mut tries = [const { Vec::new() }; 4];
    for line in dots.chunks_exact(long) {
        if !differ {
            raw.push(0);
            raw.extend(line);
            continue;
        }
        // Each line is written as what is different from its neighbours, in the way that leaves the least.
        for (kind, out) in tries.iter_mut().enumerate() {
            out.clear();
            out.extend((0..long).map(|n| {
                let (left, up, corner) = (if n >= each { line[n - each] } else { 0 }, above[n], if n >= each { above[n - each] } else { 0 });
                line[n].wrapping_sub(match kind {
                    0 => 0,
                    1 => left,
                    2 => up,
                    _ => paeth(left, up, corner),
                })
            }));
        }
        let best = (0..4).min_by_key(|&n| tries[n].iter().map(|&b| (b as i8).unsigned_abs() as u64).sum::<u64>()).unwrap_or(0);
        raw.push([0, 1, 2, 4][best]);
        raw.extend(&tries[best]);
        above = line;
    }
    zlib(&raw)
}

/// Packs bytes the way that PNG and PDF want it.
pub fn zlib(raw: &[u8]) -> Vec<u8> {
    let mut packed = vec![0x78, 0x9C];
    // In pieces, side by side, as with zips.
    let pieces: Vec<&[u8]> = raw.chunks(1 << 20).collect();
    let last = pieces.len().saturating_sub(1);
    for group in pieces.chunks(4).enumerate() {
        let done: Vec<Vec<u8>> = std::thread::scope(|s| {
            let all: Vec<_> = group.1.iter().enumerate().map(|(n, piece)| s.spawn(move || deflate::pack(piece, group.0 * 4 + n == last))).collect();
            all.into_iter().map(|t| t.join().unwrap()).collect()
        });
        done.iter().for_each(|d| packed.extend(d));
    }
    packed.extend(adler(raw).to_be_bytes());
    packed
}

/// The most that is read into memory: about 250 megapixels.
const MOST: usize = 1 << 30;

/// The pieces of a PNG, each with its name and what is in it.
pub fn pieces(file: &[u8]) -> impl Iterator<Item = (&[u8; 4], &[u8])> {
    let mut rest = file.strip_prefix(START).unwrap_or_default();
    std::iter::from_fn(move || {
        let len = u32::from_be_bytes(*rest.first_chunk()?) as usize;
        let (name, inside) = (rest.get(4..)?.first_chunk()?, rest.get(8..8usize.checked_add(len)?)?);
        rest = rest.get(12 + len..)?;
        Some((name, inside))
    })
}

/// How big it is, if it can be turned and cut: not one that comes in seven passes, and not one that moves.
pub fn size(start: &[u8]) -> Option<(u32, u32)> {
    let inside = start.strip_prefix(START).filter(|s| s[..s.len().min(8)] == *b"\0\0\0\x0DIHDR")?.get(8..21)?;
    let (wide, high) = (u32::from_be_bytes(*inside.first_chunk()?), u32::from_be_bytes(*inside[4..].first_chunk()?));
    (wide > 0 && high > 0 && inside[12] == 0 && !pieces(start).any(|p| p.0 == b"acTL")).then_some((wide, high))
}

/// A PNG with its dots unpacked, each in as many bytes as it needs, but at least one.
struct Open<'a> {
    file: &'a [u8],
    head: [u8; 13],
    bits: usize,
    each: usize,
    wide: usize,
    high: usize,
    dots: Vec<u8>,
}

impl Open<'_> {
    fn new(file: &[u8]) -> Option<Open<'_>> {
        let (w, h) = size(file)?;
        let (wide, high) = (w as usize, h as usize);
        let head: [u8; 13] = pieces(file).next()?.1.try_into().ok()?;
        let bits = head[8] as usize * match head[9] { 0 | 3 => 1, 2 => 3, 4 => 2, 6 => 4, _ => return None };
        if !matches!(head[8], 1 | 2 | 4 | 8 | 16) || (head[8] < 8 && bits != head[8] as usize) {
            return None;
        }
        let (long, each) = (wide.checked_mul(bits)?.div_ceil(8), bits.div_ceil(8));
        let all = (long + 1).checked_mul(high).filter(|&n| n <= MOST && wide * high * each <= MOST)?;
        if !pieces(file).any(|p| p.0 == b"IEND") {
            return None;
        }
        let packed: Vec<u8> = pieces(file).filter(|p| p.0 == b"IDAT").flat_map(|p| p.1.iter().copied()).collect();
        let mut raw = Vec::with_capacity(all);
        inflate(packed.get(2..)?, &mut |some| if raw.len() + some.len() > all { Err(Trouble::Damaged) } else { raw.extend(some); Ok(()) }).ok()?;
        if raw.len() != all || packed.len() < 6 || packed[packed.len() - 4..] != adler(&raw).to_be_bytes() {
            return None;
        }
        let mut dots = vec![0u8; long * high];
        let nothing = vec![0u8; long];
        for (y, line) in raw.chunks_exact(long + 1).enumerate() {
            let (before, now) = dots.split_at_mut(y * long);
            let (above, now) = (if y > 0 { &before[(y - 1) * long..] } else { &nothing[..] }, &mut now[..long]);
            now.copy_from_slice(&line[1..]);
            match line[0] {
                0 => {}
                1 => (each..long).for_each(|n| now[n] = now[n].wrapping_add(now[n - each])),
                2 => now.iter_mut().zip(above).for_each(|(n, a)| *n = n.wrapping_add(*a)),
                3 => (0..long).for_each(|n| now[n] = now[n].wrapping_add(((if n >= each { now[n - each] } else { 0 } as u16 + above[n] as u16) / 2) as u8)),
                4 => (0..long).for_each(|n| {
                    let (left, corner) = if n >= each { (now[n - each], above[n - each]) } else { (0, 0) };
                    now[n] = now[n].wrapping_add(paeth(left, above[n], corner));
                }),
                _ => return None,
            }
        }
        if bits < 8 {
            // Several dots share a byte, the first one at its left end.
            let mask = (1u8 << bits) - 1;
            dots = dots.chunks_exact(long).flat_map(|line| (0..wide).map(move |x| line[x * bits / 8] >> (8 - bits - x * bits % 8) & mask)).collect();
        }
        Some(Open { file, head, bits, each, wide, high, dots })
    }

    /// The same file with other dots. `turned` says that across became down.
    fn write(mut self, turned: bool, is_cut: bool) -> Vec<u8> {
        self.head[..4].copy_from_slice(&(self.wide as u32).to_be_bytes());
        self.head[4..8].copy_from_slice(&(self.high as u32).to_be_bytes());
        let long = (self.wide * self.bits).div_ceil(8);
        if self.bits < 8 {
            let bits = self.bits;
            self.dots = self.dots.chunks_exact(self.wide).flat_map(|line| line.chunks(8 / bits).map(move |some| some.iter().enumerate().fold(0, |byte, (n, dot)| byte | dot << (8 - bits - n * bits)))).collect();
        }
        let packed = pack(&self.dots, long, self.each, self.bits >= 8 && self.head[9] != 3);
        let (mut out, mut written) = (START.to_vec(), false);
        for (name, inside) in pieces(self.file) {
            match name {
                b"IHDR" => part(&mut out, name, &self.head),
                b"IDAT" if written => {}
                b"IDAT" => {
                    written = true;
                    part(&mut out, name, &packed);
                }
                // How many dots there are to a metre, across and down.
                b"pHYs" if turned && inside.len() == 9 => part(&mut out, name, &[&inside[4..8], &inside[..4], &inside[8..]].concat()),
                b"eXIf" if is_cut => {
                    let mut new = inside.to_vec();
                    clean(&mut new, self.wide as u32, self.high as u32);
                    part(&mut out, name, &new);
                }
                _ => part(&mut out, name, inside),
            }
            if name == b"IEND" {
                break;
            }
        }
        out
    }
}

pub fn turned(file: &[u8], way: Way) -> Option<Vec<u8>> {
    let mut png = Open::new(file)?;
    let (w, h, each) = (png.wide, png.high, png.each);
    let quarter = !way.is_flip();
    let (wide, high) = if quarter { (h, w) } else { (w, h) };
    let mut dots = Vec::with_capacity(png.dots.len());
    if way == Way::Over {
        png.dots.chunks_exact(w * each).rev().for_each(|line| dots.extend(line));
    } else {
        for y in 0..high {
            for x in 0..wide {
                let (from_x, from_y) = match way {
                    Way::Right => (y, h - 1 - x),
                    Way::Left => (w - 1 - y, x),
                    _ => (w - 1 - x, y),
                };
                let at = (from_y * w + from_x) * each;
                dots.extend(&png.dots[at..at + each]);
            }
        }
    }
    (png.wide, png.high, png.dots) = (wide, high, dots);
    Some(png.write(quarter, false))
}

/// From this dot on, so many across and down.
pub fn cut(file: &[u8], (x, y, wide, high): (u32, u32, u32, u32)) -> Option<Vec<u8>> {
    let mut png = Open::new(file)?;
    let (x, y, wide, high) = (x as usize, y as usize, wide as usize, high as usize);
    if wide == 0 || high == 0 || x + wide > png.wide || y + high > png.high {
        return None;
    }
    let long = png.wide * png.each;
    let dots = png.dots.chunks_exact(long).skip(y).take(high).flat_map(|line| &line[x * png.each..(x + wide) * png.each]).copied().collect();
    (png.wide, png.high, png.dots) = (wide, high, dots);
    Some(png.write(false, true))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads one of ours again.
    fn read(png: &[u8]) -> (u32, u32, Vec<u8>) {
        let four = |at: usize| u32::from_be_bytes(*png[at..].first_chunk().unwrap());
        assert!(png.starts_with(b"\x89PNG\r\n\x1A\n"));
        let (w, h, each) = (four(16) as usize, four(20) as usize, if png[25] == 2 { 3 } else { 4 });
        let (mut at, mut raw) = (33, Vec::new());
        while &png[at + 4..at + 8] == b"IDAT" {
            let data = &png[at + 8..at + 8 + four(at) as usize];
            speed_base::zip::inflate(&data[2..data.len() - 4], &mut |b| {
                raw.extend(b);
                Ok(())
            })
            .unwrap();
            assert_eq!(data[data.len() - 4..], adler(&raw).to_be_bytes());
            at += 12 + data.len();
        }
        let long = w * each;
        let mut dots: Vec<u8> = Vec::new();
        for (y, line) in raw.chunks_exact(long + 1).enumerate() {
            for n in 0..long {
                let from = |back: usize, up: usize| if n < back || y < up { 0 } else { dots[dots.len() - back - up * long] };
                let more = match line[0] { 0 => 0, 1 => from(each, 0), 2 => from(0, 1), 4 => paeth(from(each, 0), from(0, 1), from(each, 1)), _ => panic!() };
                dots.push(line[n + 1].wrapping_add(more));
            }
        }
        let all = if each == 4 { dots } else { dots.chunks_exact(3).flat_map(|d| [d[0], d[1], d[2], 255]).collect() };
        (w as u32, h as u32, all)
    }

    #[test]
    fn there_and_back() {
        for (w, h, solid) in [(1, 1, true), (7, 5, false), (900, 700, true)] {
            let dots: Vec<u8> = (0..w * h).flat_map(|n: u32| [(n % w) as u8, (n / w) as u8, (n * 7 / 13) as u8, if solid { 255 } else { n as u8 }]).collect();
            let png = png(&Dots { width: w, height: h, dots: dots.clone() }).unwrap();
            assert_eq!(read(&png), (w, h, dots));
        }
        assert!(png(&Dots { width: 2, height: 2, dots: vec![0; 15] }).is_none());
    }

    /// A PNG of any kind, with these lines in it. Each line says first how it is written.
    fn made(w: u32, h: u32, depth: u8, kind: u8, raw: &[u8], more: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
        let mut out = START.to_vec();
        part(&mut out, b"IHDR", &[&w.to_be_bytes()[..], &h.to_be_bytes(), &[depth, kind, 0, 0, 0]].concat());
        more.iter().for_each(|m| part(&mut out, m.0, m.1));
        // In two pieces, as many apps write it.
        let packed = [&[0x78, 0x9C][..], &deflate::pack(raw, true), &adler(raw).to_be_bytes()].concat();
        let (a, b) = packed.split_at(packed.len() / 2);
        part(&mut out, b"IDAT", a);
        part(&mut out, b"IDAT", b);
        part(&mut out, b"IEND", &[]);
        out
    }

    #[test]
    fn turned_and_cut() {
        // Three across and two down, in colours: a b c / d e f.
        let dot = |n: u8| [n, n + 100, n + 200];
        let of = |all: &[u8]| all.iter().flat_map(|&n| dot(n)).collect::<Vec<u8>>();
        let raw = [&[0][..], &of(&[1, 2, 3]), &[0], &of(&[4, 5, 6])].concat();
        let size = [0, 0, 0, 1, 0, 0, 0, 2, 1];
        let file = made(3, 2, 8, 2, &raw, &[(b"pHYs", &size), (b"tEXt", b"Title\0made up")]);
        let dots = |file: &[u8]| {
            let o = Open::new(file).unwrap();
            (o.wide, o.high, o.dots.chunks(3).map(|d| d[0]).collect::<Vec<_>>())
        };
        let after = |way| dots(&turned(&file, way).unwrap());
        assert_eq!(after(Way::Right), (2, 3, vec![4, 1, 5, 2, 6, 3]));
        assert_eq!(after(Way::Left), (2, 3, vec![3, 6, 2, 5, 1, 4]));
        assert_eq!(after(Way::Across), (3, 2, vec![3, 2, 1, 6, 5, 4]));
        assert_eq!(after(Way::Over), (3, 2, vec![4, 5, 6, 1, 2, 3]));
        assert!(Way::ALL.iter().all(|&way| dots(&turned(&turned(&file, way).unwrap(), way.back()).unwrap()) == dots(&file)));
        assert_eq!(dots(&cut(&file, (1, 0, 2, 2)).unwrap()), (2, 2, vec![2, 3, 5, 6]));
        assert!(cut(&file, (2, 0, 2, 1)).is_none());
        let new = turned(&file, Way::Right).unwrap();
        let phys = pieces(&new).find(|p| p.0 == b"pHYs").unwrap().1;
        assert!(phys == [0, 0, 0, 2, 0, 0, 0, 1, 1] && pieces(&new).any(|p| p.1 == b"Title\0made up"));
        // The same, read by the other reader, which looks at the sum at the end as well.
        let bare = turned(&made(3, 2, 8, 2, &raw, &[]), Way::Right).unwrap();
        assert_eq!((read(&bare).0, read(&bare).1, read(&bare).2.len()), (2, 3, 24));
    }

    #[test]
    fn of_every_kind() {
        // Dots that share a byte: 10 across, one bit each, and with two bits each as numbers of colours.
        let bits = made(10, 2, 1, 0, &[0, 0b1010_0000, 0b0100_0000, 0, 0b1111_1111, 0b1000_0000], &[]);
        let o = Open::new(&bits).unwrap();
        assert_eq!(o.dots, [1, 0, 1, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0]);
        assert_eq!(Open::new(&turned(&bits, Way::Across).unwrap()).unwrap().dots, [1, 0, 0, 0, 0, 0, 0, 1, 0, 1, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1]);
        assert_eq!(Open::new(&cut(&bits, (7, 0, 3, 2)).unwrap()).unwrap().dots, [0, 0, 1, 1, 1, 0]);
        let colours = made(3, 1, 2, 3, &[0, 0b0110_1100], &[(b"PLTE", &[9; 12])]);
        assert_eq!(Open::new(&turned(&colours, Way::Right).unwrap()).unwrap().dots, [1, 2, 3]);
        // Every way a line can be written, with 16 bits and with how solid it is.
        for (kind, each) in [(0, 2), (2, 6), (4, 4), (6, 8)] {
            let (w, h) = (5usize, 6usize);
            let dots: Vec<u8> = (0..w * h * each).map(|n| (n * n * 31 + n * 7) as u8).collect();
            let at = |x: isize, y: isize| if x < 0 || y < 0 { 0 } else { dots[y as usize * w * each + x as usize] };
            let raw: Vec<u8> = (0..h).flat_map(|y| {
                let how = [0, 1, 2, 3, 4, 3][y];
                [how as u8].into_iter().chain((0..w * each).map(move |n| {
                    let (x, y) = (n as isize, y as isize);
                    let (left, up, corner) = (at(x - each as isize, y), at(x, y - 1), at(x - each as isize, y - 1));
                    at(x, y).wrapping_sub([0, left, up, ((left as u16 + up as u16) / 2) as u8, paeth(left, up, corner)][how])
                })).collect::<Vec<_>>()
            }).collect();
            let file = made(w as u32, h as u32, 16, kind, &raw, &[]);
            assert_eq!(Open::new(&file).unwrap().dots, dots);
            assert_eq!(Open::new(&turned(&turned(&file, Way::Left).unwrap(), Way::Right).unwrap()).unwrap().dots, dots);
        }
    }

    #[test]
    fn a_wrong_one_is_left_alone() {
        let good = made(3, 2, 8, 2, &[0; 20], &[]);
        assert!(Open::new(&good).is_some());
        for n in 0..good.len() {
            assert!(turned(&good[..n], Way::Right).is_none());
            for wrong in [0, 1, 0x7F, 0xFF] {
                let mut bad = good.clone();
                bad[n] = wrong;
                let _ = (turned(&bad, Way::Right), cut(&bad, (0, 0, 1, 1)), size(&bad));
            }
        }
        let mut passes = good.clone();
        passes[28] = 1;
        assert_eq!((size(&good), size(&passes), size(&made(3, 2, 8, 2, &[0; 20], &[(b"acTL", &[0; 8])]))), (Some((3, 2)), None, None));
    }
}
