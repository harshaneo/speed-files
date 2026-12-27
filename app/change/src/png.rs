//! Writes a picture as a PNG, for one that was only on the clipboard.

use crate::deflate;
use speed_base::zip::Sum;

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

fn part(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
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
    let each = if solid { 3 } else { 4 };
    let long = w * each;
    let mut raw = Vec::with_capacity((long + 1) * h);
    let (mut above, mut line) = (vec![0u8; long], vec![0u8; long]);
    let mut tries = [const { Vec::new() }; 4];
    for row in picture.dots.chunks_exact(w * 4) {
        for (to, from) in line.chunks_exact_mut(each).zip(row.as_chunks::<4>().0) {
            to.copy_from_slice(&from[..each]);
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
        std::mem::swap(&mut above, &mut line);
    }
    let mut out = b"\x89PNG\r\n\x1A\n".to_vec();
    let head = [&picture.width.to_be_bytes()[..], &picture.height.to_be_bytes(), &[8, if solid { 2 } else { 6 }, 0, 0, 0]].concat();
    part(&mut out, b"IHDR", &head);
    let mut packed = vec![0x78, 0x9C];
    // In pieces, side by side, as with zips.
    let pieces: Vec<&[u8]> = raw.chunks(1 << 20).collect();
    let last = pieces.len() - 1;
    for group in pieces.chunks(4).enumerate() {
        let done: Vec<Vec<u8>> = std::thread::scope(|s| {
            let all: Vec<_> = group.1.iter().enumerate().map(|(n, piece)| s.spawn(move || deflate::pack(piece, group.0 * 4 + n == last))).collect();
            all.into_iter().map(|t| t.join().unwrap()).collect()
        });
        done.iter().for_each(|d| packed.extend(d));
    }
    packed.extend(adler(&raw).to_be_bytes());
    part(&mut out, b"IDAT", &packed);
    part(&mut out, b"IEND", &[]);
    Some(out)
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
}
