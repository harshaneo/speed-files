//! Makes bytes smaller the way every zip app understands: what was there before is not written again, only how far
//! back it was, and what comes up often gets a short code.

use speed_base::zip::{DISTANCES, LENGTHS, ORDER};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

const BACK: usize = 32 * 1024;
const LONGEST: usize = 258;
/// How many earlier places are looked at for each letter. More makes it a little smaller and a lot slower.
const TRIES: usize = 24;
/// A repeat this long is good enough, so nobody looks for a better one.
const GOOD: usize = 64;
/// So many letters and repeats share one set of codes.
const BLOCK: usize = 40_000;
const NOTHING: u32 = u32::MAX;
const HASH: u32 = 15;

/// Bits, the lowest first.
#[derive(Default)]
struct Out {
    bytes: Vec<u8>,
    held: u64,
    count: u32,
}

impl Out {
    fn put(&mut self, value: u32, bits: u32) {
        self.held |= (value as u64) << self.count;
        self.count += bits;
        while self.count >= 8 {
            self.bytes.push(self.held as u8);
            self.held >>= 8;
            self.count -= 8;
        }
    }

    fn fill_byte(&mut self) {
        if self.count > 0 {
            self.put(0, 8 - self.count);
        }
    }
}

/// One letter, or a repeat: how long, and how far back. A letter has 0 for the distance.
#[derive(Clone, Copy)]
struct Mark {
    what: u16,
    back: u16,
}

/// Remembers where every three letters came up last, and before that.
struct Finder<'a> {
    data: &'a [u8],
    heads: Vec<u32>,
    before: Vec<u32>,
}

impl Finder<'_> {
    /// Writes this place down, and gives the last one that may start with the same letters.
    fn note(&mut self, i: usize) -> u32 {
        let Some(&[a, b, c]) = self.data[i..].first_chunk::<3>() else { return NOTHING };
        let key = (u32::from_le_bytes([a, b, c, 0]).wrapping_mul(0x9E37_79B1) >> (32 - HASH)) as usize;
        let last = std::mem::replace(&mut self.heads[key], i as u32);
        self.before[i % BACK] = last;
        last
    }

    /// The longest repeat for this place that is longer than `least`. The distance is 0 if there is none.
    fn longest(&self, i: usize, mut place: u32, least: usize) -> (usize, usize) {
        let here = &self.data[i..self.data.len().min(i + LONGEST)];
        let (mut len, mut back) = (least, 0);
        for _ in 0..TRIES {
            let p = place as usize;
            if place == NOTHING || i - p > BACK - 300 || len >= here.len() {
                break;
            }
            if self.data[p + len] == here[len] {
                let same = same(&self.data[p..], here);
                if same > len {
                    (len, back) = (same, i - p);
                    if same >= GOOD {
                        break;
                    }
                }
            }
            place = self.before[p % BACK];
            if place != NOTHING && place as usize >= p {
                break; // that slot was used again since
            }
        }
        (len, back)
    }
}

/// How many letters are the same, eight at a time.
fn same(a: &[u8], b: &[u8]) -> usize {
    let (x, y) = (a.as_chunks::<8>().0, b.as_chunks::<8>().0);
    let mut n = 0;
    for (a, b) in x.iter().zip(y) {
        let other = u64::from_le_bytes(*a) ^ u64::from_le_bytes(*b);
        if other != 0 {
            return n + other.trailing_zeros() as usize / 8;
        }
        n += 8;
    }
    n + a[n..].iter().zip(&b[n..]).take_while(|(a, b)| a == b).count()
}

/// Packs one piece of a file. Pieces are packed on their own, so many can be worked on at once, and written one
/// after the other they are the packed file. Only the last piece of a file says so.
pub fn pack(data: &[u8], last: bool) -> Vec<u8> {
    let mut out = Out { bytes: Vec::with_capacity(data.len() / 2 + 64), ..Out::default() };
    if is_noise(data) || data.is_empty() {
        plain(data, last, &mut out);
        end(last, &mut out);
        return out.bytes;
    }
    let mut marks: Vec<Mark> = Vec::with_capacity(BLOCK + 1);
    let mut finder = Finder { data, heads: vec![NOTHING; 1 << HASH], before: vec![NOTHING; BACK] };
    let (mut at, mut from) = (0, 0);
    let mut waiting: Option<(usize, usize)> = None; // the repeat that starts one letter earlier
    while at < data.len() {
        let place = finder.note(at);
        let (len, back) = finder.longest(at, place, waiting.map_or(2, |w| w.0));
        match waiting.take() {
            // Nothing better starts here, so the one before stands.
            Some((old, old_back)) if back == 0 => {
                marks.push(Mark { what: old as u16, back: old_back as u16 });
                let to = at - 1 + old;
                (at + 1..to).for_each(|i| _ = finder.note(i));
                at = to;
            }
            old => {
                if old.is_some() {
                    marks.push(Mark { what: data[at - 1] as u16, back: 0 });
                }
                if back > 0 {
                    waiting = Some((len, back));
                } else {
                    marks.push(Mark { what: data[at] as u16, back: 0 });
                }
                at += 1;
            }
        }
        if marks.len() >= BLOCK && waiting.is_none() {
            block(&marks, &data[from..at], false, &mut out);
            marks.clear();
            from = at;
        }
    }
    if let Some((len, back)) = waiting {
        marks.push(Mark { what: len as u16, back: back as u16 });
    }
    block(&marks, &data[from..], last, &mut out);
    end(last, &mut out);
    out.bytes
}
/// Photos, films and zips are packed already. Trying again takes time and wins nothing.
fn is_noise(data: &[u8]) -> bool {
    if data.len() < 4096 {
        return false;
    }
    let mut counts = [0u32; 256];
    let step = (data.len() / 16_384).max(1);
    let looked = data.iter().step_by(step).map(|&b| counts[b as usize] += 1).count() as f64;
    let bits: f64 = counts.iter().filter(|&&c| c > 0).map(|&c| -(c as f64) * (c as f64 / looked).log2()).sum::<f64>() / looked;
    bits > 7.9
}

/// The next piece starts at a whole byte. The last one simply ends.
fn end(last: bool, out: &mut Out) {
    if !last {
        out.put(0, 3); // an empty piece of the plain kind
        out.fill_byte();
        out.bytes.extend([0, 0, 255, 255]);
    }
    out.fill_byte();
}

/// As it is.
fn plain(data: &[u8], last: bool, out: &mut Out) {
    let mut parts = data.chunks(65_535).peekable();
    if parts.peek().is_none() && last {
        out.put(1, 3);
        out.fill_byte();
        out.bytes.extend([0, 0, 255, 255]);
    }
    while let Some(part) = parts.next() {
        out.put((last && parts.peek().is_none()) as u32, 3);
        out.fill_byte();
        let len = part.len() as u16;
        out.bytes.extend(len.to_le_bytes());
        out.bytes.extend((!len).to_le_bytes());
        out.bytes.extend(part);
    }
}

/// Which number stands for a length or a distance, how many more bits it takes, and what they say.
fn number(of: u16, table: &[(u16, u8)]) -> (usize, u32, u32) {
    let n = table.partition_point(|t| t.0 <= of) - 1;
    (n, table[n].1 as u32, (of - table[n].0) as u32)
}

fn block(marks: &[Mark], raw: &[u8], last: bool, out: &mut Out) {
    let (mut letters, mut distances) = ([0u32; 286], [0u32; 30]);
    letters[256] = 1;
    for m in marks {
        if m.back == 0 {
            letters[m.what as usize] += 1;
        } else {
            letters[257 + number(m.what, &LENGTHS).0] += 1;
            distances[number(m.back, &DISTANCES).0] += 1;
        }
    }
    let (of_letters, mut of_distances) = (lengths(&letters, 15), lengths(&distances, 15));
    if of_distances.iter().all(|&l| l == 0) {
        of_distances[0] = 1; // some apps want at least one
    }
    let last_of = |l: &[u8], least: usize| l.iter().rposition(|&l| l > 0).map_or(least, |i| (i + 1).max(least));
    let (many, far) = (last_of(&of_letters, 257), last_of(&of_distances, 1));
    // The lengths of both sets in one row, itself packed: 16 repeats the one before, 17 and 18 are rows of zeros.
    let all: Vec<u8> = of_letters[..many].iter().chain(&of_distances[..far]).copied().collect();
    let mut row: Vec<(u8, u32, u32)> = Vec::new();
    let mut i = 0;
    while i < all.len() {
        let run = all[i..].iter().take_while(|&&l| l == all[i]).count();
        let (one, took) = match (all[i], run) {
            (0, 11..) => ((18, 7, run.min(138) as u32 - 11), run.min(138)),
            (0, 3..) => ((17, 3, run as u32 - 3), run),
            (l, _) if i > 0 && all[i - 1] == l && run >= 3 => ((16, 2, run.min(6) as u32 - 3), run.min(6)),
            (l, _) => ((l, 0, 0), 1),
        };
        row.push(one);
        i += took;
    }
    let mut used = [0u32; 19];
    row.iter().for_each(|r| used[r.0 as usize] += 1);
    let of_row = lengths(&used, 7);
    let count = ORDER.iter().rposition(|&o| of_row[o] > 0).map_or(4, |i| (i + 1).max(4));

    let (code_letters, code_distances, code_row) = (codes(&of_letters), codes(&of_distances), codes(&of_row));
    let bits: u64 = letters.iter().zip(&of_letters).enumerate().map(|(n, (&c, &l))| c as u64 * (l as u64 + if n > 256 { LENGTHS[n - 257].1 as u64 } else { 0 })).sum::<u64>()
        + distances.iter().zip(&of_distances).enumerate().map(|(n, (&c, &l))| c as u64 * (l as u64 + DISTANCES[n].1 as u64)).sum::<u64>();
    if bits / 8 + 60 > raw.len() as u64 + 5 {
        return plain_block(raw, last, out);
    }
    out.put(last as u32 | 2 << 1, 3);
    out.put(many as u32 - 257, 5);
    out.put(far as u32 - 1, 5);
    out.put(count as u32 - 4, 4);
    ORDER[..count].iter().for_each(|&o| out.put(of_row[o] as u32, 3));
    for (n, bits, value) in row {
        out.put(code_row[n as usize], of_row[n as usize] as u32);
        out.put(value, bits);
    }
    for m in marks {
        if m.back == 0 {
            out.put(code_letters[m.what as usize], of_letters[m.what as usize] as u32);
            continue;
        }
        let (n, bits, value) = number(m.what, &LENGTHS);
        out.put(code_letters[257 + n], of_letters[257 + n] as u32);
        out.put(value, bits);
        let (n, bits, value) = number(m.back, &DISTANCES);
        out.put(code_distances[n], of_distances[n] as u32);
        out.put(value, bits);
    }
    out.put(code_letters[256], of_letters[256] as u32);
}

/// When codes would only make it bigger. Nothing at all still has to say whether it was the last.
fn plain_block(raw: &[u8], last: bool, out: &mut Out) {
    if raw.is_empty() && !last {
        return;
    }
    plain(raw, last, out);
}

/// How long the code for each should be: short for what comes up often, and never longer than `most`.
fn lengths(counts: &[u32], most: u8) -> Vec<u8> {
    let mut lengths = vec![0u8; counts.len()];
    let used: Vec<usize> = (0..counts.len()).filter(|&i| counts[i] > 0).collect();
    if used.len() < 3 {
        used.iter().for_each(|&i| lengths[i] = 1);
        return lengths;
    }
    // The two rarest join, again and again, until all are one tree.
    let mut heap: BinaryHeap<Reverse<(u64, usize)>> = used.iter().enumerate().map(|(n, &i)| Reverse((counts[i] as u64, n))).collect();
    let mut above = vec![0usize; used.len() * 2 - 1];
    let mut next = used.len();
    while let (Some(Reverse(a)), Some(Reverse(b))) = (heap.pop(), heap.pop()) {
        (above[a.1], above[b.1]) = (next, next);
        heap.push(Reverse((a.0 + b.0, next)));
        next += 1;
        if next == above.len() {
            break;
        }
    }
    let mut deep = vec![0u32; above.len()];
    let mut of_length = vec![0u32; 64];
    for n in (0..above.len() - 1).rev() {
        deep[n] = deep[above[n]] + 1;
        if n < used.len() {
            of_length[deep[n].min(63) as usize] += 1;
        }
    }
    // What is too long moves up, and something shorter makes room for it.
    let most = most as usize;
    for l in (most + 1..64).rev() {
        while of_length[l] > 0 {
            let room = (1..l - 1).rev().find(|&s| of_length[s] > 0).unwrap_or(1);
            of_length[l] -= 2;
            of_length[l - 1] += 1;
            of_length[room + 1] += 2;
            of_length[room] -= 1;
        }
    }
    let mut order = used;
    order.sort_by_key(|&i| (counts[i], i));
    let mut rarest = order.into_iter();
    for l in (1..=most).rev() {
        for i in rarest.by_ref().take(of_length[l] as usize) {
            lengths[i] = l as u8;
        }
    }
    lengths
}

/// The codes that go with the lengths, turned around, because the first bit is written first.
fn codes(lengths: &[u8]) -> Vec<u32> {
    let mut next = [0u32; 17];
    for l in 1..16 {
        next[l + 1] = (next[l] + lengths.iter().filter(|&&x| x as usize == l).count() as u32) << 1;
    }
    lengths
        .iter()
        .map(|&l| {
            if l == 0 {
                return 0;
            }
            next[l as usize] += 1;
            (next[l as usize] - 1).reverse_bits() >> (32 - l as u32)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use speed_base::zip::inflate;

    fn back(packed: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        inflate(packed, &mut |b| {
            out.extend_from_slice(b);
            Ok(())
        })
        .unwrap();
        out
    }

    #[test]
    fn what_goes_in_comes_out() {
        let mut n = 7u32;
        let mut next = move || {
            n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            n >> 16
        };
        let words = ["the ", "plan ", "for ", "a ", "trip ", "to the sea ", "\r\n", "2026 "];
        let text: Vec<u8> = (0..60_000).flat_map(|_| words[next() as usize % 8].bytes()).collect();
        let noise: Vec<u8> = (0..100_000).map(|_| next() as u8).collect();
        let odd: Vec<u8> = (0..150_000).map(|_| (next() % 5 * next() % 11 * (next() % 3)) as u8).collect();
        // Letters that come up twice as often as the next one, so that their codes would get too long.
        let steep: Vec<u8> = (0..22u32).flat_map(|l| vec![l as u8 * 7; 1 << l.min(17)]).collect();
        for data in [&text[..], &noise, &odd, &steep, &[], b"a", b"ab", b"abc", b"aaaaaaaaaaaaaaaaaaaaaaaaaaa", &[0; 100_000], &text[..258], &text[..259]] {
            assert!(back(&pack(data, true)) == data);
            // In pieces, one after the other.
            let pieces: Vec<&[u8]> = data.chunks(33_333).collect();
            let mut all: Vec<u8> = pieces.iter().flat_map(|p| pack(p, false)).collect();
            all.extend(pack(&[], true));
            assert!(back(&all) == data);
        }
        assert!(pack(&text, true).len() < text.len() / 5);
        assert!(pack(&noise, true).len() < noise.len() + 60);
        for n in 0..600 {
            let data: Vec<u8> = (0..n).map(|_| (next() % 9) as u8).collect();
            assert!(back(&pack(&data, true)) == data);
        }
    }
}
