//! Cutting a JPEG without making it worse. It is made of small squares of dots. They are taken out as they are, and only
//! packed again, so what stays is exactly what was there. That is why an edge can only be where a square begins.

/// So many squares fit in the memory of an ordinary PC. A photo of 100 megapixels has about half of that.
const MOST_SQUARES: usize = 4 << 20;

type Square = [i16; 64];

/// Where each number of a square stands, in the order they are written.
const ORDER: [u8; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38,
    31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

/// One layer of the photo: its light, or one of its colours.
struct Layer {
    name: u8,
    /// How many squares of it belong to one step, across and down.
    h: usize,
    v: usize,
    table: u8,
    /// How many squares it has across, with those that only fill up the last step, and without.
    across: usize,
    real: (usize, usize),
    squares: Vec<Square>,
    last: i32,
}

/// What its first lines say.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Head {
    pub wide: u32,
    pub high: u32,
    /// Where an edge can be: at every so many dots.
    pub step: (u32, u32),
}

/// The pieces of a JPEG up to its dots, each with its kind and what is in it.
pub struct Pieces<'a> {
    file: &'a [u8],
    pub at: usize,
}

impl<'a> Pieces<'a> {
    pub fn new(file: &'a [u8]) -> Option<Pieces<'a>> {
        file.starts_with(&[0xFF, 0xD8, 0xFF]).then_some(Pieces { file, at: 2 })
    }

    /// The end has kind 0xD9 and nothing in it.
    pub fn next(&mut self) -> Option<(u8, &'a [u8])> {
        loop {
            if *self.file.get(self.at)? != 0xFF {
                return None;
            }
            match *self.file.get(self.at + 1)? {
                0xFF => self.at += 1,
                0xD9 => return Some((0xD9, &[])),
                0 | 1 | 0xD0..=0xD8 => return None,
                kind => {
                    let len = u16::from_be_bytes(*self.file.get(self.at + 2..)?.first_chunk()?) as usize;
                    let inside = self.file.get(self.at + 4..self.at + 2 + len)?;
                    self.at += 2 + len;
                    return Some((kind, inside));
                }
            }
        }
    }
}

/// How big it is and how it is made. Only the ways that nearly all photos use: 8 bits, whole or getting clearer.
fn frame(kind: u8, inside: &[u8]) -> Option<(Head, Vec<Layer>)> {
    if !(0xC0..=0xC2).contains(&kind) || *inside.first()? != 8 {
        return None;
    }
    let high = u16::from_be_bytes([*inside.get(1)?, *inside.get(2)?]) as u32;
    let wide = u16::from_be_bytes([*inside.get(3)?, *inside.get(4)?]) as u32;
    let many = *inside.get(5)? as usize;
    if wide == 0 || high == 0 || !matches!(many, 1 | 3 | 4) {
        return None;
    }
    let mut layers: Vec<Layer> = Vec::new();
    for l in inside.get(6..6 + many * 3)?.as_chunks::<3>().0 {
        let (h, v) = ((l[1] >> 4) as usize, (l[1] & 15) as usize);
        if !(1..=4).contains(&h) || !(1..=4).contains(&v) || layers.iter().any(|o| o.name == l[0]) {
            return None;
        }
        // Where there is only one layer, its squares come one by one, whatever it says here.
        let (h, v) = if many == 1 { (1, 1) } else { (h, v) };
        layers.push(Layer { name: l[0], h, v, table: l[2], across: 0, real: (0, 0), squares: Vec::new(), last: 0 });
    }
    let (most_h, most_v) = (layers.iter().map(|l| l.h).max()?, layers.iter().map(|l| l.v).max()?);
    if layers.iter().map(|l| l.h * l.v).sum::<usize>() > 10 {
        return None;
    }
    let head = Head { wide, high, step: (most_h as u32 * 8, most_v as u32 * 8) };
    for l in &mut layers {
        l.across = (wide.div_ceil(head.step.0)) as usize * l.h;
        let part = |all: u32, of: usize, most: usize| (all as usize * of).div_ceil(most).div_ceil(8);
        l.real = (part(wide, l.h, most_h), part(high, l.v, most_v));
    }
    Some((head, layers))
}

/// Reads no further than it has to.
pub fn head(file: &[u8]) -> Option<Head> {
    let mut pieces = Pieces::new(file)?;
    loop {
        match pieces.next()? {
            (0xD9 | 0xDA, _) => return None,
            (kind @ (0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF), inside) => return Some(frame(kind, inside)?.0),
            _ => {}
        }
    }
}

/// Which bits stand for which number.
#[derive(Clone)]
struct Codes {
    /// For the next 9 bits: how many of them count, and the number. 0 if it takes more of them.
    short: Vec<(u8, u8)>,
    /// For each length: the first code after those, moved to the left end of 16 bits, and what to add to find its number.
    ends: [u32; 17],
    from: [i32; 17],
    numbers: Vec<u8>,
}

impl Codes {
    fn new(counts: &[u8; 16], numbers: &[u8]) -> Option<Codes> {
        let mut codes = Codes { short: vec![(0, 0); 512], ends: [0; 17], from: [0; 17], numbers: numbers.to_vec() };
        let (mut code, mut n) = (0u32, 0usize);
        for len in 1..=16 {
            codes.from[len] = n as i32 - code as i32;
            for _ in 0..counts[len - 1] {
                if code >= 1 << len {
                    return None;
                }
                if len <= 9 {
                    let first = (code << (9 - len)) as usize;
                    codes.short[first..first + (1 << (9 - len))].fill((len as u8, *numbers.get(n)?));
                }
                (code, n) = (code + 1, n + 1);
            }
            codes.ends[len] = code << (16 - len);
            code <<= 1;
        }
        Some(codes)
    }
}

/// The packed dots, bit by bit.
struct Bits<'a> {
    data: &'a [u8],
    at: usize,
    held: u64,
    many: u32,
    /// Bits that are not there, but were asked for.
    made_up: u32,
}

impl Bits<'_> {
    fn fill(&mut self) {
        while self.many <= 48 {
            let byte = match self.data.get(self.at) {
                Some(0xFF) if self.data.get(self.at + 1) == Some(&0) => {
                    self.at += 2;
                    0xFF
                }
                // Another piece begins here, or the file ends.
                Some(0xFF) | None => {
                    self.made_up += 8;
                    0
                }
                Some(&byte) => {
                    self.at += 1;
                    byte
                }
            };
            self.held |= (byte as u64) << (56 - self.many);
            self.many += 8;
        }
    }

    fn take(&mut self, n: u32) -> u32 {
        if n == 0 {
            return 0;
        }
        if self.many < n {
            self.fill();
        }
        let got = (self.held >> (64 - n)) as u32;
        self.held <<= n;
        self.many -= n;
        got
    }

    fn number(&mut self, codes: &Codes) -> Option<u8> {
        if self.many < 16 {
            self.fill();
        }
        let next = (self.held >> 48) as u32;
        let (len, number) = codes.short[(next >> 7) as usize];
        if len > 0 {
            self.held <<= len;
            self.many -= len as u32;
            return Some(number);
        }
        let len = (10..=16).find(|&l| next < codes.ends[l])?;
        self.held <<= len;
        self.many -= len as u32;
        codes.numbers.get(((next >> (16 - len)) as i32 + codes.from[len]) as usize).copied()
    }

    /// A number of so many bits, of which the first says whether it is below zero.
    fn signed(&mut self, n: u32) -> i32 {
        let got = self.take(n) as i32;
        if n == 0 || got >= 1 << (n - 1) { got } else { got - (1 << n) + 1 }
    }

    /// Whether more was read than there is.
    fn is_over(&self) -> bool {
        self.made_up > self.many
    }

    /// To the piece behind the packed dots.
    fn end(&mut self) -> Option<()> {
        if self.is_over() {
            return None;
        }
        (self.held, self.many, self.made_up) = (0, 0, 0);
        while !(self.data.get(self.at) == Some(&0xFF) && self.data.get(self.at + 1).is_some_and(|&b| b != 0 && b != 0xFF)) {
            if self.at >= self.data.len() {
                return None;
            }
            self.at += 1;
        }
        Some(())
    }
}

/// What one pass over the photo brings: which numbers of each square, and which bits of them.
#[derive(Clone, Copy)]
struct Pass {
    clearer: bool,
    from: usize,
    to: usize,
    had: u32,
    low: u32,
}

/// Puts what was written for one square into it.
fn square(bits: &mut Bits, s: &mut Square, last: &mut i32, run: &mut u32, pass: Pass, dc: Option<&Codes>, ac: Option<&Codes>) -> Option<()> {
    if !pass.clearer {
        let n = bits.number(dc?)? as u32;
        if n > 11 {
            return None;
        }
        *last += bits.signed(n);
        s[0] = i16::try_from(*last).ok()?;
        let ac = ac?;
        let mut k = 1;
        while k < 64 {
            let both = bits.number(ac)?;
            let (zeros, n) = ((both >> 4) as usize, (both & 15) as u32);
            if n == 0 {
                if zeros < 15 {
                    break;
                }
                k += 16;
                continue;
            }
            k += zeros;
            *s.get_mut(*ORDER.get(k)? as usize)? = i16::try_from(bits.signed(n)).ok()?;
            k += 1;
        }
        return Some(());
    }
    if pass.from == 0 {
        if pass.had == 0 {
            let n = bits.number(dc?)? as u32;
            if n > 11 {
                return None;
            }
            *last += bits.signed(n);
            s[0] = i16::try_from(*last << pass.low).ok()?;
        } else {
            s[0] |= (bits.take(1) << pass.low) as i16;
        }
        return Some(());
    }
    let ac = ac?;
    if pass.had == 0 {
        if *run > 0 {
            *run -= 1;
            return Some(());
        }
        let mut k = pass.from;
        while k <= pass.to {
            let both = bits.number(ac)?;
            let (zeros, n) = ((both >> 4) as usize, (both & 15) as u32);
            if n == 0 {
                if zeros < 15 {
                    *run = (1 << zeros) - 1 + bits.take(zeros as u32);
                    break;
                }
                k += 16;
                continue;
            }
            k += zeros;
            if k > pass.to {
                return None;
            }
            s[ORDER[k] as usize] = i16::try_from(bits.signed(n) << pass.low).ok()?;
            k += 1;
        }
        return Some(());
    }
    // One bit more for what is there already, and new ones in between.
    let one = 1i16 << pass.low;
    let better = |bits: &mut Bits, n: &mut i16| {
        if bits.take(1) == 1 && *n & one == 0 {
            *n += if *n > 0 { one } else { -one };
        }
    };
    let mut k = pass.from;
    if *run == 0 {
        while k <= pass.to {
            let both = bits.number(ac)?;
            let (mut zeros, n) = ((both >> 4) as usize, both & 15);
            let new = match n {
                0 if zeros < 15 => {
                    *run = (1 << zeros) + bits.take(zeros as u32);
                    break;
                }
                0 => 0,
                1 => if bits.take(1) == 1 { one } else { -one },
                _ => return None,
            };
            while k <= pass.to {
                let n = &mut s[ORDER[k] as usize];
                if *n != 0 {
                    better(bits, n);
                } else if zeros == 0 {
                    *n = new;
                    k += 1;
                    break;
                } else {
                    zeros -= 1;
                }
                k += 1;
            }
        }
    }
    if *run > 0 {
        while k <= pass.to {
            let n = &mut s[ORDER[k] as usize];
            if *n != 0 {
                better(bits, n);
            }
            k += 1;
        }
        *run -= 1;
    }
    Some(())
}

/// Reads all passes over the photo, from the first one on.
struct Reading {
    head: Head,
    layers: Vec<Layer>,
    clearer: bool,
    dc: [Option<Codes>; 4],
    ac: [Option<Codes>; 4],
    restart: usize,
}

impl Reading {
    fn codes(&mut self, mut inside: &[u8]) -> Option<()> {
        while !inside.is_empty() {
            let (which, counts) = (inside[0], inside.get(1..17)?.first_chunk::<16>()?);
            let many = counts.iter().map(|&c| c as usize).sum::<usize>();
            let codes = Codes::new(counts, inside.get(17..17 + many)?)?;
            *(if which >> 4 == 0 { &mut self.dc } else { &mut self.ac }).get_mut((which & 15) as usize)? = Some(codes);
            inside = &inside[17 + many..];
        }
        Some(())
    }

    /// One pass. `data` starts right behind its first lines. Says where the next piece is.
    fn pass(&mut self, inside: &[u8], data: &[u8]) -> Option<usize> {
        let many = *inside.first()? as usize;
        let mut which = Vec::new();
        for s in inside.get(1..1 + many * 2)?.as_chunks::<2>().0 {
            which.push((self.layers.iter().position(|l| l.name == s[0])?, (s[1] >> 4) as usize, (s[1] & 15) as usize));
        }
        let rest: [u8; 3] = *inside.get(1 + many * 2..)?.first_chunk()?;
        let pass = Pass { clearer: self.clearer, from: rest[0] as usize, to: rest[1] as usize, had: (rest[2] >> 4) as u32, low: (rest[2] & 15) as u32 };
        let bad = pass.from > pass.to || pass.to > 63 || pass.low > 13 || (pass.from > 0 && many != 1) || (pass.clearer && pass.from == 0 && pass.to != 0);
        if which.is_empty() || (pass.clearer && bad) || which.iter().any(|w| w.1 > 3 || w.2 > 3) || which.iter().enumerate().any(|(n, w)| which[..n].iter().any(|o| o.0 == w.0)) {
            return None;
        }
        let mut bits = Bits { data, at: 0, held: 0, many: 0, made_up: 0 };
        let mut run = 0;
        self.layers.iter_mut().for_each(|l| l.last = 0);
        let steps = if many == 1 { self.layers[which[0].0].real } else { (self.head.wide.div_ceil(self.head.step.0) as usize, self.head.high.div_ceil(self.head.step.1) as usize) };
        for step in 0..steps.0 * steps.1 {
            if self.restart > 0 && step > 0 && step % self.restart == 0 {
                bits.end()?;
                if !(0xD0..=0xD7).contains(&bits.data[bits.at + 1]) {
                    return None;
                }
                bits.at += 2;
                run = 0;
                self.layers.iter_mut().for_each(|l| l.last = 0);
            }
            let (x, y) = (step % steps.0, step / steps.0);
            for &(n, dc, ac) in &which {
                let (dc, ac) = (self.dc[dc].as_ref(), self.ac[ac].as_ref());
                let l = &mut self.layers[n];
                let (h, v) = if many == 1 { (1, 1) } else { (l.h, l.v) };
                for down in 0..v {
                    for right in 0..h {
                        let at = (y * v + down) * l.across + x * h + right;
                        square(&mut bits, l.squares.get_mut(at)?, &mut l.last, &mut run, pass, dc, ac)?;
                    }
                }
            }
            if bits.is_over() {
                return None;
            }
        }
        bits.end()?;
        Some(bits.at)
    }
}

/// Codes made for exactly these numbers, by how often each comes. As the inventors of JPEG describe it.
fn best_codes(often: &[u32; 256]) -> ([u8; 16], Vec<u8>) {
    let mut left: Vec<u64> = often.iter().map(|&n| n as u64).chain([1]).collect(); // the last one keeps the code of only ones free
    let (mut len, mut next) = ([0usize; 257], [usize::MAX; 257]);
    loop {
        // The two that come least, and of the same ones the last.
        let least = |not: usize, left: &[u64]| (0..257).filter(|&n| n != not && left[n] > 0).min_by_key(|&n| (left[n], usize::MAX - n));
        let Some(a) = least(usize::MAX, &left) else { break };
        let Some(b) = least(a, &left) else { break };
        left[a] += left[b];
        left[b] = 0;
        let mut end = a;
        len[end] += 1;
        while next[end] != usize::MAX {
            end = next[end];
            len[end] += 1;
        }
        next[end] = b;
        end = b;
        len[end] += 1;
        while next[end] != usize::MAX {
            end = next[end];
            len[end] += 1;
        }
    }
    let mut counts = [0i32; 260];
    len.iter().filter(|&&l| l > 0).for_each(|&l| counts[l] += 1);
    // None may be longer than 16 bits.
    for l in (17..260).rev() {
        while counts[l] > 0 {
            let mut shorter = l - 2;
            while counts[shorter] == 0 {
                shorter -= 1;
            }
            counts[l] -= 2;
            counts[l - 1] += 1;
            counts[shorter + 1] += 2;
            counts[shorter] -= 1;
        }
    }
    if let Some(longest) = (1..=16).rev().find(|&l| counts[l] > 0) {
        counts[longest] -= 1;
    }
    let mut numbers: Vec<u8> = (0..=255).filter(|&n| often[n as usize] > 0).collect();
    numbers.sort_by_key(|&n| len[n as usize]);
    (std::array::from_fn(|l| counts[l + 1] as u8), numbers)
}

/// Where the numbers of a square go: once they are only counted, and then they are written.
trait Out {
    /// A number out of one of the four tables, and so many bits behind it.
    fn put(&mut self, table: usize, number: u8, more: u32, bits: u32);
    /// Only bits.
    #[cfg(test)]
    fn plain(&mut self, bits: u32, many: u32);
}

struct Count([[u32; 256]; 4]);

impl Out for Count {
    fn put(&mut self, table: usize, number: u8, _: u32, _: u32) {
        self.0[table][number as usize] += 1;
    }
    #[cfg(test)]
    fn plain(&mut self, _: u32, _: u32) {}
}

struct Write {
    codes: [[(u32, u32); 256]; 4],
    out: Vec<u8>,
    held: u64,
    many: u32,
}

impl Write {
    fn bits(&mut self, bits: u32, n: u32) {
        self.held = self.held << n | bits as u64;
        self.many += n;
        while self.many >= 8 {
            self.many -= 8;
            let byte = (self.held >> self.many) as u8;
            self.out.push(byte);
            if byte == 0xFF {
                self.out.push(0);
            }
        }
    }

    /// Makes the codes of one table and says in the file what they are.
    fn table(&mut self, table: usize, often: &[u32; 256]) {
        let (counts, numbers) = best_codes(often);
        let (mut code, mut n) = (0, 0);
        for len in 1..=16 {
            for _ in 0..counts[len - 1] {
                self.codes[table][numbers[n] as usize] = (code, len as u32);
                (code, n) = (code + 1, n + 1);
            }
            code <<= 1;
        }
        self.out.extend(piece(0xC4, &[&[((table / 2) << 4 | table % 2) as u8], &counts[..], &numbers].concat()));
    }

    /// The last byte is filled up with ones.
    fn end(&mut self) {
        if self.many > 0 {
            let rest = 8 - self.many;
            self.bits((1 << rest) - 1, rest);
        }
    }
}

impl Out for Write {
    fn put(&mut self, table: usize, number: u8, more: u32, bits: u32) {
        let (code, len) = self.codes[table][number as usize];
        self.bits(code, len);
        self.bits(more, bits);
    }
    #[cfg(test)]
    fn plain(&mut self, bits: u32, many: u32) {
        self.bits(bits, many);
    }
}

/// How many bits it takes, and those bits.
fn sized(n: i32) -> (u32, u32) {
    let bits = 32 - n.unsigned_abs().leading_zeros();
    (bits, if n < 0 { (n - 1) as u32 & ((1u32 << bits) - 1) } else { n as u32 })
}

/// The part of the photo that stays, in steps: from where, and how many.
struct Stays {
    at: (usize, usize),
    many: (usize, usize),
}

/// None if a number is too big for the simple kind of JPEG that is written.
fn write(layers: &[Layer], stays: &Stays, out: &mut impl Out) -> Option<()> {
    let mut last = [0i32; 4];
    for y in stays.at.1..stays.at.1 + stays.many.1 {
        for x in stays.at.0..stays.at.0 + stays.many.0 {
            for (n, l) in layers.iter().enumerate() {
                let table = (n > 0) as usize;
                for (down, right) in (0..l.v).flat_map(|d| (0..l.h).map(move |r| (d, r))) {
                    let s = l.squares.get((y * l.v + down) * l.across + x * l.h + right)?;
                    let (bits, more) = sized(s[0] as i32 - last[n]);
                    last[n] = s[0] as i32;
                    if bits > 11 {
                        return None;
                    }
                    out.put(table, bits as u8, more, bits);
                    let mut zeros = 0;
                    for &k in &ORDER[1..] {
                        let number = s[k as usize] as i32;
                        if number == 0 {
                            zeros += 1;
                            continue;
                        }
                        while zeros > 15 {
                            out.put(2 + table, 0xF0, 0, 0);
                            zeros -= 16;
                        }
                        let (bits, more) = sized(number);
                        if bits > 10 {
                            return None;
                        }
                        out.put(2 + table, (zeros << 4) as u8 | bits as u8, more, bits);
                        zeros = 0;
                    }
                    if zeros > 0 {
                        out.put(2 + table, 0, 0, 0);
                    }
                }
            }
        }
    }
    Some(())
}

pub fn piece(kind: u8, inside: &[u8]) -> Vec<u8> {
    [&[0xFF, kind], &(inside.len() as u16 + 2).to_be_bytes()[..], inside].concat()
}

/// What stays of the photo: `x` and `y` have to be where a step begins. `keep` gets every piece that is not about the
/// dots, and says what becomes of it. None if this is no JPEG we know, or a broken one. Then it is left alone.
pub fn cut(file: &[u8], (x, y, wide, high): (u32, u32, u32, u32), mut keep: impl FnMut(u8, &[u8]) -> Option<Vec<u8>>) -> Option<Vec<u8>> {
    let mut pieces = Pieces::new(file)?;
    let mut out = vec![0xFF, 0xD8];
    let mut early = Reading { head: Head { wide: 0, high: 0, step: (8, 8) }, layers: Vec::new(), clearer: false, dc: [const { None }; 4], ac: [const { None }; 4], restart: 0 };
    let (mut tables, mut fine, mut passes) = (Vec::new(), false, 0);
    loop {
        let (kind, inside) = pieces.next()?;
        match kind {
            0xD9 => break,
            0xC4 => early.codes(inside)?,
            0xDB => {
                // Another table in the middle would mean something else for what was read before.
                if passes > 0 {
                    return None;
                }
                fine |= inside.first()? >> 4 != 0;
                tables.extend(piece(0xDB, inside));
            }
            0xDD => early.restart = u16::from_be_bytes(*inside.first_chunk()?) as usize,
            0xC0..=0xC2 if early.layers.is_empty() => {
                (early.head, early.layers) = frame(kind, inside)?;
                early.clearer = kind == 0xC2;
                let down = early.head.high.div_ceil(early.head.step.1) as usize;
                if early.layers.iter().map(|l| l.across * down * l.v).sum::<usize>() > MOST_SQUARES {
                    return None;
                }
                early.layers.iter_mut().for_each(|l| l.squares = vec![[0; 64]; l.across * down * l.v]);
            }
            0xC0..=0xCF | 0xDC => return None,
            0xDA => {
                if early.layers.is_empty() {
                    return None;
                }
                passes += 1;
                pieces.at += early.pass(inside, file.get(pieces.at..)?)?;
            }
            _ if passes == 0 => out.extend(keep(kind, inside).unwrap_or_default()),
            _ => {}
        }
    }
    let (head, layers) = (early.head, early.layers);
    let fits = |at: u32, len: u32, all: u32, step: u32| len > 0 && at.is_multiple_of(step) && at.checked_add(len).is_some_and(|end| end <= all);
    if passes == 0 || !fits(x, wide, head.wide, head.step.0) || !fits(y, high, head.high, head.step.1) {
        return None;
    }
    let stays = Stays { at: ((x / head.step.0) as usize, (y / head.step.1) as usize), many: (wide.div_ceil(head.step.0) as usize, high.div_ceil(head.step.1) as usize) };
    let mut count = Count([[0; 256]; 4]);
    write(&layers, &stays, &mut count)?;
    out.extend(tables);
    let mut lines = vec![8];
    lines.extend((high as u16).to_be_bytes());
    lines.extend((wide as u16).to_be_bytes());
    lines.push(layers.len() as u8);
    layers.iter().for_each(|l| lines.extend([l.name, (l.h << 4 | l.v) as u8, l.table]));
    out.extend(piece(if fine { 0xC1 } else { 0xC0 }, &lines));
    let mut to = Write { codes: [[(0, 0); 256]; 4], out, held: 0, many: 0 };
    for (table, often) in count.0.iter().enumerate().filter(|t| layers.len() > 1 || t.0 % 2 == 0) {
        to.table(table, often);
    }
    let mut start = vec![layers.len() as u8];
    layers.iter().enumerate().for_each(|(n, l)| start.extend([l.name, if n > 0 { 0x11 } else { 0 }]));
    start.extend([0, 63, 0]);
    to.out.extend(piece(0xDA, &start));
    write(&layers, &stays, &mut to)?;
    to.end();
    to.out.extend([0xFF, 0xD9]);
    Some(to.out)
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// All squares of a photo, layer by layer, without those that only fill up.
    fn squares(file: &[u8]) -> (Head, Vec<Vec<Square>>) {
        let r = read(file);
        (r.head, r.layers.into_iter().map(|l| l.squares.chunks(l.across).take(l.real.1).flat_map(|row| row[..l.real.0].to_vec()).collect()).collect())
    }

    fn squares_with_all(file: &[u8]) -> Vec<Vec<Square>> {
        read(file).layers.into_iter().map(|l| l.squares).collect()
    }

    fn read(file: &[u8]) -> Reading {
        let mut pieces = Pieces::new(file).unwrap();
        let mut r = Reading { head: Head { wide: 0, high: 0, step: (8, 8) }, layers: Vec::new(), clearer: false, dc: [const { None }; 4], ac: [const { None }; 4], restart: 0 };
        loop {
            match pieces.next().unwrap() {
                (0xD9, _) => break,
                (0xC4, i) => r.codes(i).unwrap(),
                (0xDD, i) => r.restart = i[1] as usize,
                (k @ 0xC0..=0xC2, i) => {
                    (r.head, r.layers) = frame(k, i).unwrap();
                    r.clearer = k == 0xC2;
                    let down = r.head.high.div_ceil(r.head.step.1) as usize;
                    r.layers.iter_mut().for_each(|l| l.squares = vec![[0; 64]; l.across * down * l.v]);
                }
                (0xDA, i) => pieces.at += r.pass(i, &file[pieces.at..]).unwrap(),
                _ => {}
            }
        }
        r
    }

    /// Small and made up. Windows made them from dots of ours.
    pub const WHOLE: &[u8] = include_bytes!("made-up/whole.jpg");
    const GREY: &[u8] = include_bytes!("made-up/grey.jpg");

    /// The same photo as one that gets clearer, in all the ways there are: fewer numbers first, fewer bits first.
    fn clearer(file: &[u8]) -> Vec<u8> {
        let mut pieces = Pieces::new(file).unwrap();
        let (mut out, mut layers, mut head) = (vec![0xFF, 0xD8], Vec::new(), None);
        while let Some((kind, inside)) = pieces.next().filter(|p| p.0 != 0xDA) {
            match kind {
                0xC0 => {
                    let (h, mut l) = frame(kind, inside).unwrap();
                    let all = squares_with_all(file);
                    l.iter_mut().zip(all).for_each(|(l, s)| l.squares = s);
                    (head, layers) = (Some(h), l);
                    out.extend(piece(0xC2, inside));
                }
                0xC4 => {}
                _ => out.extend(piece(kind, inside)),
            }
        }
        let head = head.unwrap();
        let steps = (head.wide.div_ceil(head.step.0) as usize, head.high.div_ceil(head.step.1) as usize);
        let pass = |out: &mut Vec<u8>, which: &[usize], last: [u8; 3], put: &dyn Fn(&mut dyn Out)| {
            let mut count = Count([[0; 256]; 4]);
            put(&mut count);
            let mut to = Write { codes: [[(0, 0); 256]; 4], out: std::mem::take(out), held: 0, many: 0 };
            for table in [0, 2] {
                if count.0[table].iter().any(|&n| n > 0) {
                    to.table(table, &count.0[table]);
                }
            }
            let mut start = vec![which.len() as u8];
            which.iter().for_each(|&n| start.extend([layers[n].name, 0]));
            start.extend(last);
            to.out.extend(piece(0xDA, &start));
            put(&mut to);
            to.end();
            *out = to.out;
        };
        let every: Vec<usize> = (0..layers.len()).collect();
        for low in [1, 0] {
            pass(&mut out, &every, [0, 0, if low == 1 { 0x01 } else { 0x10 }], &|to| {
                let mut last = [0; 4];
                for (x, y) in (0..steps.1).flat_map(|y| (0..steps.0).map(move |x| (x, y))) {
                    for (n, l) in layers.iter().enumerate() {
                        for (d, r) in (0..l.v).flat_map(|d| (0..l.h).map(move |r| (d, r))) {
                            let dc = l.squares[(y * l.v + d) * l.across + x * l.h + r][0] as i32;
                            if low == 0 {
                                to.plain(dc as u32 & 1, 1);
                                continue;
                            }
                            let (bits, more) = sized((dc >> 1) - last[n]);
                            last[n] = dc >> 1;
                            to.put(0, bits as u8, more, bits);
                        }
                    }
                }
            });
        }
        for n in every {
            let l = &layers[n];
            let all = || (0..l.real.1).flat_map(|y| (0..l.real.0).map(move |x| l.squares[y * l.across + x]));
            let runs = |to: &mut dyn Out, run: &mut u32| {
                if *run > 0 {
                    let bits = 31 - run.leading_zeros();
                    to.put(2, (bits << 4) as u8, *run - (1 << bits), bits);
                    *run = 0;
                }
            };
            for (from, to) in [(1, 5), (6, 63)] {
                pass(&mut out, &[n], [from as u8, to as u8, 0x02], &|out| {
                    let mut run = 0;
                    for s in all() {
                        let mut zeros = 0;
                        for k in from..=to {
                            let n = s[ORDER[k] as usize] as i32;
                            let n = if n < 0 { -(-n >> 2) } else { n >> 2 };
                            if n == 0 {
                                zeros += 1;
                                continue;
                            }
                            runs(out, &mut run);
                            while zeros > 15 {
                                out.put(2, 0xF0, 0, 0);
                                zeros -= 16;
                            }
                            let (bits, more) = sized(n);
                            out.put(2, (zeros << 4) as u8 | bits as u8, more, bits);
                            zeros = 0;
                        }
                        if zeros > 0 {
                            run += 1;
                            if run == 0x7FFF {
                                runs(out, &mut run);
                            }
                        }
                    }
                    runs(out, &mut run);
                });
            }
            for low in [1u32, 0] {
                pass(&mut out, &[n], [1, 63, ((low as u8 + 1) << 4) | low as u8], &|out| {
                    // Bits for what is there already have to wait until the run before them is written.
                    let (mut run, mut waits) = (0u32, Vec::new());
                    for s in all() {
                        let size = |k: usize| (s[ORDER[k] as usize] as i32).unsigned_abs() >> low;
                        let last_new = (1..64).rev().find(|&k| size(k) == 1).unwrap_or(0);
                        let (mut zeros, mut own) = (0, Vec::new());
                        for k in 1..64 {
                            let n = size(k);
                            if n == 0 {
                                zeros += 1;
                                continue;
                            }
                            while zeros > 15 && k <= last_new {
                                runs(out, &mut run);
                                waits.drain(..).for_each(|b| out.plain(b, 1));
                                out.put(2, 0xF0, 0, 0);
                                own.drain(..).for_each(|b| out.plain(b, 1));
                                zeros -= 16;
                            }
                            if n > 1 {
                                own.push(n & 1);
                                continue;
                            }
                            runs(out, &mut run);
                            waits.drain(..).for_each(|b| out.plain(b, 1));
                            out.put(2, (zeros << 4) as u8 | 1, (s[ORDER[k] as usize] > 0) as u32, 1);
                            own.drain(..).for_each(|b| out.plain(b, 1));
                            zeros = 0;
                        }
                        if zeros > 0 || !own.is_empty() {
                            run += 1;
                            waits.append(&mut own);
                            if run == 0x7FFF {
                                runs(out, &mut run);
                                waits.drain(..).for_each(|b| out.plain(b, 1));
                            }
                        }
                    }
                    runs(out, &mut run);
                    waits.drain(..).for_each(|b| out.plain(b, 1));
                });
            }
        }
        out.extend([0xFF, 0xD9]);
        out
    }

    #[test]
    fn what_stays_is_as_it_was() {
        // A look at them with other apps, whenever they are made anew.
        if let Ok(into) = std::env::var("SPEED_TEST_PHOTOS") {
            std::fs::write(format!("{into}/clearer.jpg"), clearer(WHOLE)).unwrap();
            std::fs::write(format!("{into}/clearer-grey.jpg"), clearer(GREY)).unwrap();
        }
        assert_eq!((squares(&clearer(WHOLE)), squares(&clearer(GREY))), (squares(WHOLE), squares(GREY)));
        for file in [WHOLE, &clearer(WHOLE), GREY] {
            let (head, all) = squares(file);
            assert_eq!(super::head(file), Some(head));
            let same = cut(file, (0, 0, head.wide, head.high), |k, i| Some(piece(k, i))).unwrap();
            assert_eq!(squares(&same), (head, all.clone()));
            let (sx, sy) = head.step;
            // From the third square on, and not to the end, with an edge in the middle of a square.
            let (wide, high) = (sx + 5, sy * 2);
            let part = cut(file, (sx * 2, sy, wide, high), |_, _| None).unwrap();
            let (small, some) = squares(&part);
            assert_eq!(small, Head { wide, high, ..head });
            for (n, (all, some)) in all.iter().zip(&some).enumerate() {
                let (h, v) = if n == 0 { (sx as usize / 8, sy as usize / 8) } else { (1, 1) };
                let (across, across_new) = ((head.wide as usize * h).div_ceil(sx as usize), (wide as usize * h).div_ceil(sx as usize));
                assert!(!some.is_empty() && some.len() % across_new == 0);
                for (k, s) in some.iter().enumerate() {
                    let (x, y) = (k % across_new + 2 * h, k / across_new + v);
                    assert_eq!(*s, all[y * across + x], "layer {n}, square {k}");
                }
            }
        }
    }

    #[test]
    fn nothing_breaks_it() {
        for file in [WHOLE, &clearer(WHOLE)] {
            let head = head(file).unwrap();
            let all = (0, 0, head.wide, head.high);
            for bad in [(1, 0, 8, 8), (0, 0, 0, 8), (0, 0, head.wide + 1, 8), (head.step.0 * 1000, 0, 8, 8), (0, 0, u32::MAX, 8)] {
                assert_eq!(cut(file, bad, |_, _| None), None);
            }
            // It is a lot of work, so three do it side by side.
            std::thread::scope(|s| {
                for part in 0..3 {
                    s.spawn(move || {
                        for n in (part * 3..file.len()).step_by(9) {
                            assert!(cut(&file[..n], all, |_, _| None).is_none(), "cut off at {n}");
                            for wrong in [0, 0x7F, 0xFF] {
                                let mut bad = file.to_vec();
                                bad[n] = wrong;
                                let _ = cut(&bad, all, |_, _| None);
                            }
                        }
                    });
                }
            });
        }
    }

    #[test]
    fn codes_are_never_too_long() {
        // Each one comes about twice as often as the one before it, which makes the longest codes there can be.
        let often: [u32; 256] = std::array::from_fn(|n| if n < 31 { 1 << n } else { 0 });
        let (counts, numbers) = best_codes(&often);
        assert_eq!((counts.iter().map(|&c| c as usize).sum::<usize>(), numbers.len()), (31, 31));
        assert!(Codes::new(&counts, &numbers).is_some());
        // The code of only ones is never used.
        assert!(counts.iter().enumerate().map(|(l, &c)| (c as u32) << (15 - l)).sum::<u32>() < 1 << 16);
    }
}
