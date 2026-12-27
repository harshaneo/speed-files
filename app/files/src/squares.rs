//! The square code a phone's camera reads (a QR code): up to 106 letters, and a seventh of it may be dirty. The standard
//! is ISO 18004. Only what an address needs is here: bytes, the level M, and the sizes 1 to 6.

/// For each size: bytes to repair with per block, blocks, and bytes per block.
const SIZES: [(usize, usize, usize); 6] = [(10, 1, 16), (16, 1, 28), (26, 1, 44), (18, 2, 32), (24, 2, 43), (16, 4, 27)];

/// So many squares in a row, and which are dark, line by line.
#[derive(Clone, Debug, PartialEq)]
pub struct Code {
    pub side: usize,
    pub dark: Vec<bool>,
}

/// Times in the numbers this code counts with: 256 of them, and 0x11D brings the rest back in.
fn times(a: u8, b: u8) -> u8 {
    let (mut a, mut sum) = (a as u16, 0u16);
    for bit in 0..8 {
        if b >> bit & 1 == 1 {
            sum ^= a;
        }
        a = if a & 0x80 != 0 { a << 1 ^ 0x11D } else { a << 1 };
    }
    sum as u8
}

/// The bytes that repair these (Reed and Solomon).
fn repair(data: &[u8], count: usize) -> Vec<u8> {
    // The numbers to divide by: the product of (x - 2^n).
    let mut by = vec![0u8; count];
    by[count - 1] = 1;
    let mut root = 1u8;
    for _ in 0..count {
        for i in 0..count {
            by[i] = times(by[i], root) ^ by.get(i + 1).copied().unwrap_or(0);
        }
        root = times(root, 2);
    }
    let mut rest = vec![0u8; count];
    for &b in data {
        let first = b ^ rest.remove(0);
        rest.push(0);
        rest.iter_mut().zip(&by).for_each(|(r, &d)| *r ^= times(d, first));
    }
    rest
}

fn turned(mask: usize, x: usize, y: usize) -> bool {
    (match mask {
        0 => (x + y) % 2,
        1 => y % 2,
        2 => x % 3,
        3 => (x + y) % 3,
        4 => (x / 3 + y / 2) % 2,
        5 => x * y % 2 + x * y % 3,
        6 => (x * y % 2 + x * y % 3) % 2,
        _ => ((x + y) % 2 + x * y % 3) % 2,
    }) == 0
}

/// The fifteen bits that say how the rest is to be read.
fn how(mask: usize) -> u32 {
    let mut rest = (mask as u32) << 10;
    for bit in (10..15).rev() {
        if rest >> bit & 1 == 1 {
            rest ^= 0x537 << (bit - 10);
        }
    }
    ((mask as u32) << 10 | rest) ^ 0x5412
}

struct Sheet {
    side: usize,
    dark: Vec<bool>,
    /// Not for what is written.
    taken: Vec<bool>,
}

impl Sheet {
    fn set(&mut self, x: usize, y: usize, dark: bool) {
        (self.dark[y * self.side + x], self.taken[y * self.side + x]) = (dark, true);
    }

    fn new(size: usize) -> Sheet {
        let side = 17 + 4 * size;
        let mut s = Sheet { side, dark: vec![false; side * side], taken: vec![false; side * side] };
        for i in 0..side {
            s.set(6, i, i % 2 == 0);
            s.set(i, 6, i % 2 == 0);
        }
        for (cx, cy) in [(3i32, 3i32), (side as i32 - 4, 3), (3, side as i32 - 4)] {
            for (dx, dy) in (-4..=4).flat_map(|y| (-4..=4).map(move |x| (x, y))) {
                let (x, y, far) = (cx + dx, cy + dy, i32::max(dx.abs(), dy.abs()));
                if (0..side as i32).contains(&x) && (0..side as i32).contains(&y) {
                    s.set(x as usize, y as usize, far != 2 && far != 4);
                }
            }
        }
        if size > 1 {
            let c = side - 7;
            for (dx, dy) in (0..5usize).flat_map(|y| (0..5usize).map(move |x| (x, y))) {
                s.set(c - 2 + dx, c - 2 + dy, dx.abs_diff(2).max(dy.abs_diff(2)) != 1);
            }
        }
        s.say_how(0);
        s
    }

    fn say_how(&mut self, mask: usize) {
        let (bits, side) = (how(mask), self.side);
        let bit = |n: usize| bits >> n & 1 == 1;
        for n in 0..15 {
            let (x, y) = match n {
                0..=5 => (8, n),
                6 | 7 => (8, n + 1),
                8 => (7, 8),
                _ => (14 - n, 8),
            };
            self.set(x, y, bit(n));
            let (x, y) = if n < 8 { (side - 1 - n, 8) } else { (8, side - 15 + n) };
            self.set(x, y, bit(n));
        }
        self.set(8, side - 8, true);
    }

    /// Where the bits go, one after the other: two columns at a time from the right, up and down in turn.
    fn way(&self) -> Vec<(usize, usize)> {
        let mut way = Vec::new();
        let mut right = self.side as i32 - 1;
        let mut up = true;
        while right > 0 {
            if right == 6 {
                right -= 1; // that column only has dots to count by
            }
            for n in 0..self.side {
                let y = if up { self.side - 1 - n } else { n };
                way.extend([right as usize, right as usize - 1].into_iter().filter(|&x| !self.taken[y * self.side + x]).map(|x| (x, y)));
            }
            (right, up) = (right - 2, !up);
        }
        way
    }

    /// How hard it is to read. The best of the eight ways to turn squares has the least.
    fn trouble(&self) -> usize {
        let n = self.side;
        let at = |x: usize, y: usize| self.dark[y * n + x];
        let mut sum = 0;
        for line in 0..n {
            for across in [true, false] {
                let row: Vec<bool> = (0..n).map(|i| if across { at(i, line) } else { at(line, i) }).collect();
                sum += row.chunk_by(|a, b| a == b).filter(|run| run.len() >= 5).map(|run| run.len() - 2).sum::<usize>();
                const EYE: [bool; 11] = [true, false, true, true, true, false, true, false, false, false, false];
                sum += 40 * row.windows(11).filter(|w| **w == EYE || w.iter().rev().eq(EYE.iter())).count();
            }
        }
        for (x, y) in (0..n - 1).flat_map(|y| (0..n - 1).map(move |x| (x, y))) {
            sum += 3 * (at(x, y) == at(x + 1, y) && at(x, y) == at(x, y + 1) && at(x, y) == at(x + 1, y + 1)) as usize;
        }
        let dark = self.dark.iter().filter(|d| **d).count() * 100 / (n * n);
        sum + dark.abs_diff(50) / 5 * 10
    }
}

/// None if it is too long.
pub fn code(text: &str) -> Option<Code> {
    let text = text.as_bytes();
    let size = 1 + SIZES.iter().position(|s| s.1 * s.2 >= text.len() + 2)?;
    let (fix, blocks, each) = SIZES[size - 1];
    // Four bits say that bytes come, eight how many. Then the bytes, four empty bits, and two numbers in turn to fill up.
    let mut data = vec![0x40 | (text.len() >> 4) as u8];
    let mut last = text.len() as u8;
    for &b in text {
        data.push(last << 4 | b >> 4);
        last = b;
    }
    data.push(last << 4);
    data.extend([0xEC, 0x11].iter().cycle().take(blocks * each - data.len()));
    let parts: Vec<&[u8]> = data.chunks(each).collect();
    let fixes: Vec<Vec<u8>> = parts.iter().map(|p| repair(p, fix)).collect();
    // One byte of each block in turn, so a stain does not hit one block alone.
    let all = (0..each).flat_map(|i| parts.iter().map(move |p| p[i])).chain((0..fix).flat_map(|i| fixes.iter().map(move |f| f[i])));
    let bits: Vec<bool> = all.flat_map(|b| (0..8).rev().map(move |n| b >> n & 1 == 1)).collect();
    let mut best: Option<(usize, Vec<bool>)> = None;
    for mask in 0..8 {
        let mut sheet = Sheet::new(size);
        sheet.say_how(mask);
        for (n, (x, y)) in sheet.way().into_iter().enumerate() {
            sheet.dark[y * sheet.side + x] = bits.get(n).copied().unwrap_or(false) ^ turned(mask, x, y);
        }
        let trouble = sheet.trouble();
        if best.as_ref().is_none_or(|b| trouble < b.0) {
            best = Some((trouble, sheet.dark));
        }
    }
    Some(Code { side: 17 + 4 * size, dark: best?.1 })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads one the way a phone does, from nothing but the squares.
    fn read(code: &Code) -> String {
        let (side, at) = (code.side, |x: usize, y: usize| code.dark[y * code.side + x]);
        let size = (side - 17) / 4;
        let mut bits = 0u32;
        for (n, (x, y)) in [(8, 0), (8, 1), (8, 2), (8, 3), (8, 4), (8, 5), (8, 7), (8, 8), (7, 8), (5, 8), (4, 8), (3, 8), (2, 8), (1, 8), (0, 8)].into_iter().enumerate() {
            bits |= (at(x, y) as u32) << n;
        }
        let mask = (0..8).find(|&m| how(m) == bits).expect("it says how it is to be read");
        let bits: Vec<bool> = Sheet::new(size).way().into_iter().map(|(x, y)| at(x, y) ^ turned(mask, x, y)).collect();
        let bytes: Vec<u8> = bits.chunks_exact(8).map(|b| b.iter().fold(0, |sum, &b| sum << 1 | b as u8)).collect();
        let (fix, blocks, each) = SIZES[size - 1];
        assert_eq!(bytes.len(), blocks * (fix + each), "every place is used");
        let mut data: Vec<u8> = Vec::new();
        for b in 0..blocks {
            let block: Vec<u8> = bytes.iter().skip(b).step_by(blocks).copied().collect();
            // Whole blocks give nothing at every power of two.
            let mut root = 1;
            for _ in 0..fix {
                assert_eq!(block.iter().fold(0, |sum, &c| times(sum, root) ^ c), 0);
                root = times(root, 2);
            }
            data.extend(&block[..each]);
        }
        assert_eq!(data[0] >> 4, 4);
        let len = ((data[0] & 15) << 4 | data[1] >> 4) as usize;
        String::from_utf8((0..len).map(|i| data[i + 1] << 4 | data[i + 2] >> 4).collect()).unwrap()
    }

    #[test]
    fn numbers_from_the_standard() {
        // The example every description of these codes uses: "HELLO WORLD", size 1, level M.
        let data = [32, 91, 11, 120, 209, 114, 220, 77, 67, 64, 236, 17, 236, 17, 236, 17];
        assert_eq!(repair(&data, 10), [196, 35, 39, 119, 235, 215, 231, 226, 93, 23]);
        // And the example for the bits that say how: level M, turned the sixth way.
        assert_eq!(how(5), 0b100_0000_1100_1110);
        assert_eq!(how(0), 0b101_0100_0001_0010);
    }

    #[test]
    fn every_size_can_be_read() {
        for len in [1, 14, 15, 26, 27, 42, 43, 62, 63, 84, 85, 106] {
            let text: String = "http://192.168.1.23:51234/k7m2q9xw4t/".chars().cycle().take(len).collect();
            let code = code(&text).unwrap();
            assert_eq!(read(&code), text);
        }
        assert_eq!(code(&"a".repeat(107)), None);
        assert_eq!(code("http://192.168.1.23:51234/k7m2q9xw4tbc/").unwrap().side, 29);
    }
}
