//! Looks into zip files and takes things out of them. Everything in a zip may come from a stranger, so nothing in it
//! is trusted: names cannot lead out of the zip, numbers are checked, and what comes out is counted and compared.

use crate::lock::Password;
use crate::windows::{Aes, Hasher, from_local, stretch};
use std::fs::File;
use std::io::{self, BufReader, Read, Seek, SeekFrom, Write};
use std::path::Path;

/// One thing in a zip.
#[derive(Clone, Debug, PartialEq)]
pub struct Packed {
    /// Its names from the top of the zip, put right so that Windows can use them.
    pub path: Vec<String>,
    pub folder: bool,
    pub size: u64,
    /// How many bytes it takes in the zip.
    pub small: u64,
    pub time: u64,
    /// It needs a password.
    pub locked: bool,
    /// Things of the same lot are packed together, so they only come out one after the other.
    pub lot: usize,
    pub(crate) how: u16,
    pub(crate) sum: u32,
    pub(crate) at: u64,
    pub(crate) seal: Seal,
}

/// How a thing in a zip is locked.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Seal {
    None,
    /// The way of the first zips, which is weak. This byte shows whether the password is right.
    Old(u8),
    /// How long the key is, from 1 to 3, and whether there is a check number of what is in it as well.
    Aes(u8, bool),
    /// Something else that nobody uses.
    Odd,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trouble {
    NotAZip,
    Damaged,
    Locked,
    /// This is not the password.
    Wrong,
    /// It has a password, and Windows opens this kind only without one.
    OnlyItsApp,
    /// Packed in a way we cannot read. The number says which.
    Unknown(u16),
    Stopped,
    /// Windows' own number.
    Drive(u32),
}

impl From<io::Error> for Trouble {
    fn from(error: io::Error) -> Trouble {
        error.raw_os_error().map_or(Trouble::Damaged, |n| Trouble::Drive(n as u32))
    }
}

pub struct Zip {
    file: File,
    pub all: Vec<Packed>,
    /// How many were left out, because their names lead out of the zip.
    pub odd: usize,
}

const END: u32 = 0x0605_4B50;
const END_64: u32 = 0x0606_4B50;
const WAY_64: u32 = 0x0706_4B50;
const LISTED: u32 = 0x0201_4B50;
const LOCAL: u32 = 0x0403_4B50;
/// A list of names longer than this is not real.
const MOST_LIST: u64 = 1 << 30;

fn n2(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?))
}

fn n4(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

fn n8(b: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(b.get(at..at + 8)?.try_into().ok()?))
}

impl Zip {
    pub fn open(path: &Path) -> Result<Zip, Trouble> {
        let mut file = File::open(path)?;
        let len = file.seek(SeekFrom::End(0))?;
        let mut read = |at: u64, bytes: u64| -> Result<Vec<u8>, Trouble> {
            if at.checked_add(bytes).is_none_or(|end| end > len) {
                return Err(Trouble::Damaged);
            }
            file.seek(SeekFrom::Start(at))?;
            let mut data = vec![0; bytes as usize];
            file.read_exact(&mut data)?;
            Ok(data)
        };
        // The end says where the list is. A remark of up to 65,535 bytes may follow it.
        let tail_at = len.saturating_sub(65_557);
        let tail = read(tail_at, len - tail_at)?;
        let end = (0..=tail.len().checked_sub(22).ok_or(Trouble::NotAZip)?).rev().find(|&i| n4(&tail, i) == Some(END)).ok_or(Trouble::NotAZip)?;
        let small = |at: usize| n4(&tail, end + at).map(u64::from).ok_or(Trouble::Damaged);
        let (mut size, mut from, mut before) = (small(12)?, small(16)?, tail_at + end as u64);
        if end >= 20 && n4(&tail, end - 20) == Some(WAY_64) {
            let at = n8(&tail, end - 12).ok_or(Trouble::Damaged)?;
            let big = read(at, 56)?;
            (size, from, before) = match (n4(&big, 0), n8(&big, 40), n8(&big, 48)) {
                (Some(END_64), Some(size), Some(from)) => (size, from, at),
                _ => return Err(Trouble::Damaged),
            };
        }
        if size > MOST_LIST {
            return Err(Trouble::Damaged);
        }
        // Something may stand in front of the zip, such as an app that unpacks itself. Then everything is that much further.
        let shift = before.checked_sub(size).and_then(|real| real.checked_sub(from)).ok_or(Trouble::Damaged)?;
        let list = read(from + shift, size)?;
        let (mut all, mut odd, mut at) = (Vec::new(), 0, 0);
        while at < list.len() {
            let (packed, len) = listed(&list[at..], shift).ok_or(Trouble::Damaged)?;
            match packed {
                Some(packed) => all.push(packed),
                None => odd += 1,
            }
            at += len;
        }
        Ok(Zip { file, all, odd })
    }

    /// Writes one thing out, whole and checked, or says why not. `more` hears how many bytes were written, and answers
    /// whether to go on.
    pub fn unpack(&self, packed: &Packed, to: &mut dyn Write, more: &mut dyn FnMut(u64) -> bool) -> Result<(), Trouble> {
        Zip::unpack_from(&self.file, packed, None, to, more)
    }

    /// The same from a file that was opened on its own, so that several things can come out at once.
    pub fn unpack_from(mut file: &File, packed: &Packed, password: Option<&Password>, to: &mut dyn Write, more: &mut dyn FnMut(u64) -> bool) -> Result<(), Trouble> {
        if packed.locked && password.is_none() {
            return Err(Trouble::Locked);
        }
        file.seek(SeekFrom::Start(packed.at))?;
        let mut head = [0; 30];
        file.read_exact(&mut head)?;
        let (Some(LOCAL), Some(name), Some(extra)) = (n4(&head, 0), n2(&head, 26), n2(&head, 28)) else { return Err(Trouble::Damaged) };
        file.seek(SeekFrom::Start(packed.at + 30 + name as u64 + extra as u64))?;
        let mut out = Counted { to, sum: Sum::default(), left: packed.size, more };
        let form = password.map(Password::form).unwrap_or_default();
        let mut unsealed = Unsealed::new(file, packed, &form)?;
        let mut from = BufReader::with_capacity(1 << 17, &mut unsealed);
        match packed.how {
            0 => {
                let mut space = vec![0; 1 << 17];
                loop {
                    let n = from.read(&mut space)?;
                    if n == 0 {
                        break;
                    }
                    out.write(&space[..n])?;
                }
            }
            8 => inflate(from, &mut |bytes| out.write(bytes))?,
            how => return Err(Trouble::Unknown(how)),
        }
        let (left, sum) = (out.left, out.sum.end());
        let whole = unsealed.end()?;
        if left != 0 || !whole || (sum != packed.sum && !matches!(packed.seal, Seal::Aes(_, false))) { Err(Trouble::Damaged) } else { Ok(()) }
    }
}

// ---------- Locked things in a zip. They are only ever opened, never made. ----------

/// Gives what is really in there. Things that are not locked go through as they are.
struct Unsealed<'a> {
    from: io::Take<&'a File>,
    way: Open,
}

enum Open {
    Plain,
    Old([u32; 3]),
    /// The key, the number of the next block, what is left of the last one, and the hash of all that went by.
    Aes { aes: Aes, next: u128, held: Vec<u8>, given: usize, sum: Hasher },
}

fn old_step(keys: &mut [u32; 3], byte: u8) {
    let crc = |c: u32, b: u8| (c >> 8) ^ LOOK[0][((c ^ b as u32) & 255) as usize];
    keys[0] = crc(keys[0], byte);
    keys[1] = keys[1].wrapping_add(keys[0] & 255).wrapping_mul(134_775_813).wrapping_add(1);
    keys[2] = crc(keys[2], (keys[1] >> 24) as u8);
}

fn old_open(keys: &mut [u32; 3], byte: &mut u8) {
    let t = (keys[2] | 2) & 0xFFFF;
    *byte ^= (t.wrapping_mul(t ^ 1) >> 8) as u8;
    old_step(keys, *byte);
}

impl<'a> Unsealed<'a> {
    /// The file stands where the thing starts.
    fn new(mut file: &'a File, packed: &Packed, password: &[u8]) -> Result<Unsealed<'a>, Trouble> {
        let mut left = packed.small;
        let way = match packed.seal {
            Seal::None => Open::Plain,
            Seal::Old(check) => {
                left = left.checked_sub(12).ok_or(Trouble::Damaged)?;
                let mut keys = [0x1234_5678, 0x2345_6789, 0x3456_7890];
                password.iter().for_each(|&b| old_step(&mut keys, b));
                let mut head = [0; 12];
                file.read_exact(&mut head)?;
                head.iter_mut().for_each(|b| old_open(&mut keys, b));
                if head[11] != check {
                    return Err(Trouble::Wrong);
                }
                Open::Old(keys)
            }
            Seal::Aes(strength, _) => {
                let (key, salt) = (8 + 8 * strength as usize, 4 + 4 * strength as usize);
                left = left.checked_sub(salt as u64 + 12).ok_or(Trouble::Damaged)?;
                let mut head = vec![0; salt + 2];
                file.read_exact(&mut head)?;
                let keys = stretch(password, &head[..salt], 1000, key * 2 + 2).ok_or(Trouble::Unknown(99))?;
                if keys[key * 2..] != head[salt..] {
                    return Err(Trouble::Wrong);
                }
                let (Some(aes), Some(sum)) = (Aes::each(&keys[..key]), Hasher::signed(&keys[key..key * 2])) else { return Err(Trouble::Unknown(99)) };
                Open::Aes { aes, next: 1, held: Vec::new(), given: 0, sum }
            }
            Seal::Odd => return Err(Trouble::Unknown(99)),
        };
        Ok(Unsealed { from: file.take(left), way })
    }

    /// After all of it was read: whether nobody changed anything.
    fn end(mut self) -> Result<bool, Trouble> {
        io::copy(&mut self, &mut io::sink())?;
        let Open::Aes { sum, .. } = self.way else { return Ok(true) };
        let mut said = [0; 10];
        self.from.into_inner().read_exact(&mut said)?;
        Ok(sum.end().is_some_and(|sum| sum[..10] == said))
    }
}

impl Read for Unsealed<'_> {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let n = self.from.read(out)?;
        let out = &mut out[..n];
        match &mut self.way {
            Open::Plain => {}
            Open::Old(keys) => out.iter_mut().for_each(|b| old_open(keys, b)),
            Open::Aes { aes, next, held, given, sum } => {
                if !sum.add(out) {
                    return Err(io::Error::other("no hash"));
                }
                // Every block has a number, and the locked number is laid over it.
                let mut at = 0;
                while at < n {
                    if *given == held.len() {
                        *held = (0..(n - at).div_ceil(16) as u128).flat_map(|i| (*next + i).to_le_bytes()).collect();
                        *next += held.len() as u128 / 16;
                        *given = 0;
                        if !aes.turn(held, true) {
                            return Err(io::Error::other("no key"));
                        }
                    }
                    let some = (n - at).min(held.len() - *given);
                    out[at..at + some].iter_mut().zip(&held[*given..]).for_each(|(b, k)| *b ^= k);
                    at += some;
                    *given += some;
                }
            }
        }
        Ok(n)
    }
}

/// Tries a password on a zip, in each way it can be written down.
pub(crate) fn check(path: &Path, all: &[Packed], password: &Password) -> Result<(), Trouble> {
    let mut locked: Vec<&Packed> = all.iter().filter(|p| p.locked && !p.folder).collect();
    locked.sort_unstable_by_key(|p| p.small);
    let Some(&first) = locked.first() else { return Ok(()) };
    let file = File::open(path)?;
    for n in 0..password.bytes().len() {
        password.set_form(n);
        // For old ones a single byte says whether it is right, so one of 256 wrong passwords would pass. The check number
        // is better. Nobody waits for more than a few megabytes, and then a few things together have to do.
        let good = if first.size < 1 << 26 {
            Zip::unpack_from(&file, first, Some(password), &mut io::sink(), &mut |_| true)
        } else {
            locked.iter().take(6).try_for_each(|p| match Zip::unpack_from(&file, p, Some(password), &mut io::sink(), &mut |_| false) {
                Err(Trouble::Stopped) => Ok(()),
                other => other,
            })
        };
        match good {
            Err(Trouble::Wrong) => {}
            Err(Trouble::Damaged) if matches!(first.seal, Seal::Old(_)) => {}
            other => return other,
        }
    }
    password.set_form(0);
    Err(Trouble::Wrong)
}

struct Counted<'a> {
    to: &'a mut dyn Write,
    sum: Sum,
    /// The zip says how big it will be. Not one byte more is written, so a small zip cannot fill a drive by surprise.
    left: u64,
    more: &'a mut dyn FnMut(u64) -> bool,
}

impl Counted<'_> {
    fn write(&mut self, bytes: &[u8]) -> Result<(), Trouble> {
        self.left = self.left.checked_sub(bytes.len() as u64).ok_or(Trouble::Damaged)?;
        self.sum.add(bytes);
        self.to.write_all(bytes)?;
        if (self.more)(bytes.len() as u64) { Ok(()) } else { Err(Trouble::Stopped) }
    }
}

/// One line of the list, and how long it is. None in the first place if its name leads somewhere else.
fn listed(b: &[u8], shift: u64) -> Option<(Option<Packed>, usize)> {
    if n4(b, 0)? != LISTED {
        return None;
    }
    let (flags, mut how) = (n2(b, 8)?, n2(b, 10)?);
    let (name_len, extra_len, remark_len) = (n2(b, 28)? as usize, n2(b, 30)? as usize, n2(b, 32)? as usize);
    let raw = b.get(46..46 + name_len)?;
    let mut extra = b.get(46 + name_len..46 + name_len + extra_len)?;
    let len = 46 + name_len + extra_len + remark_len;
    b.get(..len)?;
    let (sum, mut small, mut size, mut at) = (n4(b, 16)?, n4(b, 20)? as u64, n4(b, 24)? as u64, n4(b, 42)? as u64);
    let (clock, date) = (n2(b, 12)?, n2(b, 14)?);
    let mut seal = match flags & 0x41 {
        1 if how != 99 => Seal::Old(if flags & 8 != 0 { (clock >> 8) as u8 } else { (sum >> 24) as u8 }),
        n if n & 1 == 0 => Seal::None,
        _ => Seal::Odd,
    };
    let mut time = from_local([(date >> 9) + 1980, date >> 5 & 15, date & 31, clock >> 11, clock >> 5 & 63, (clock & 31) * 2]);
    while let (Some(kind), Some(bytes)) = (n2(extra, 0), n2(extra, 2)) {
        let Some(data) = extra.get(4..4 + bytes as usize) else { break };
        match kind {
            1 => {
                // Only the numbers that did not fit are here, in this order.
                let mut next = 0;
                for n in [&mut size, &mut small, &mut at] {
                    if *n == 0xFFFF_FFFF {
                        *n = n8(data, next)?;
                        next += 8;
                    }
                }
            }
            0x5455 if data.first().is_some_and(|f| f & 1 == 1) => {
                if let Some(seconds) = n4(data, 1) {
                    time = (seconds as i32 as i64 + 11_644_473_600) as u64 * 10_000_000;
                }
            }
            0x9901 if how == 99 && flags & 0x41 == 1 => {
                if let (Some(version), Some(&strength @ 1..=3), Some(real)) = (n2(data, 0), data.get(4), n2(data, 5)) {
                    (seal, how) = (Seal::Aes(strength, version == 1), real);
                }
            }
            _ => {}
        }
        extra = &extra[4 + bytes as usize..];
    }
    let text = match std::str::from_utf8(raw) {
        Ok(text) => text.to_string(),
        Err(_) if flags & 0x800 != 0 => String::from_utf8_lossy(raw).into_owned(),
        Err(_) => raw.iter().map(|&b| if b < 128 { b as char } else { OLD_LETTERS[b as usize - 128] }).collect(),
    };
    let folder = text.ends_with(['/', '\\']);
    let path = clean(&text).map(|path| Packed { path, folder, size: if folder { 0 } else { size }, small, time, locked: flags & 1 == 1, lot: 0, how, sum, at: at.saturating_add(shift), seal });
    Some((path, len))
}

/// The parts of a name, each one as Windows can take it. None if it climbs out of the zip.
pub(crate) fn clean(name: &str) -> Option<Vec<String>> {
    let mut parts = Vec::new();
    for part in name.split(['/', '\\']) {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            return None;
        }
        let good: String = part.chars().map(|c| if (c as u32) < 32 || "<>:\"|?*".contains(c) { '_' } else { c }).collect();
        let good = good.trim_end_matches(['.', ' ']);
        parts.push(if good.is_empty() { "_".into() } else { good.to_string() });
    }
    (!parts.is_empty()).then_some(parts)
}

/// How the first PCs wrote a letter down.
pub(crate) fn old_letter(c: char) -> Option<u8> {
    if c.is_ascii() { Some(c as u8) } else { OLD_LETTERS.iter().position(|&o| o == c).map(|n| n as u8 + 128) }
}

/// The letters of the first PCs, that old zips still use for names.
const OLD_LETTERS: [char; 128] = [
    'Ç', 'ü', 'é', 'â', 'ä', 'à', 'å', 'ç', 'ê', 'ë', 'è', 'ï', 'î', 'ì', 'Ä', 'Å', 'É', 'æ', 'Æ', 'ô', 'ö', 'ò', 'û', 'ù', 'ÿ', 'Ö', 'Ü', '¢', '£', '¥', '₧', 'ƒ', 'á', 'í', 'ó', 'ú', 'ñ', 'Ñ', 'ª', 'º', '¿', '⌐', '¬', '½', '¼', '¡', '«', '»', '░', '▒', '▓', '│', '┤', '╡', '╢', '╖', '╕', '╣', '║', '╗', '╝', '╜', '╛', '┐', '└', '┴', '┬', '├', '─', '┼', '╞', '╟', '╚', '╔', '╩', '╦', '╠', '═', '╬', '╧', '╨', '╤', '╥', '╙', '╘', '╒', '╓', '╫', '╪', '┘', '┌', '█', '▄', '▌', '▐', '▀', 'α', 'ß', 'Γ', 'π', 'Σ', 'σ', 'µ', 'τ', 'Φ', 'Θ', 'Ω', 'δ', '∞', 'φ', 'ε', '∩', '≡', '±', '≥', '≤', '⌠', '⌡', '÷', '≈', '°', '∙', '·', '√', 'ⁿ', '²', '■', '\u{A0}',
];

// ---------- The check number ----------

/// CRC-32, eight bytes at a time.
#[derive(Clone)]
pub struct Sum(u32);

const TABLES: [[u32; 256]; 8] = {
    let mut t = [[0u32; 256]; 8];
    let mut i = 0;
    while i < 256 {
        let (mut c, mut k) = (i as u32, 0);
        while k < 8 {
            c = if c & 1 == 1 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            k += 1;
        }
        t[0][i] = c;
        i += 1;
    }
    let mut n = 1;
    while n < 8 {
        i = 0;
        while i < 256 {
            t[n][i] = (t[n - 1][i] >> 8) ^ t[0][(t[n - 1][i] & 255) as usize];
            i += 1;
        }
        n += 1;
    }
    t
};

static LOOK: [[u32; 256]; 8] = TABLES;

impl Default for Sum {
    fn default() -> Sum {
        Sum(!0)
    }
}

impl Sum {
    pub fn add(&mut self, bytes: &[u8]) {
        let (eights, rest) = bytes.as_chunks::<8>();
        let mut c = self.0;
        for e in eights {
            let v = u64::from_le_bytes(*e) ^ c as u64;
            c = (0..8).fold(0, |c, i| c ^ LOOK[7 - i][(v >> (8 * i) & 255) as usize]);
        }
        for &b in rest {
            c = (c >> 8) ^ LOOK[0][((c ^ b as u32) & 255) as usize];
        }
        self.0 = c;
    }

    pub fn end(&self) -> u32 {
        !self.0
    }
}

// ---------- Unpacking ----------

/// How far back a repeat may reach.
const BACK: usize = 32 * 1024;
/// Codes up to this long are read in one step.
const QUICK: u32 = 10;

/// What a length or distance number starts at, and how many more bits follow it.
pub const LENGTHS: [(u16, u8); 29] = [(3, 0), (4, 0), (5, 0), (6, 0), (7, 0), (8, 0), (9, 0), (10, 0), (11, 1), (13, 1), (15, 1), (17, 1), (19, 2), (23, 2), (27, 2), (31, 2), (35, 3), (43, 3), (51, 3), (59, 3), (67, 4), (83, 4), (99, 4), (115, 4), (131, 5), (163, 5), (195, 5), (227, 5), (258, 0)];
pub const DISTANCES: [(u16, u8); 30] = [(1, 0), (2, 0), (3, 0), (4, 0), (5, 1), (7, 1), (9, 2), (13, 2), (17, 3), (25, 3), (33, 4), (49, 4), (65, 5), (97, 5), (129, 6), (193, 6), (257, 7), (385, 7), (513, 8), (769, 8), (1025, 9), (1537, 9), (2049, 10), (3073, 10), (4097, 11), (6145, 11), (8193, 12), (12289, 12), (16385, 13), (24577, 13)];
/// The order in which the lengths of the length codes are written.
pub const ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];

struct Bits<R> {
    from: R,
    held: u64,
    count: u32,
    /// How many bits past the end were made up. A few are normal, because we read ahead.
    past: u32,
}

impl<R: io::BufRead> Bits<R> {
    fn fill(&mut self) -> Result<(), Trouble> {
        while self.count <= 56 {
            let space = self.from.fill_buf()?;
            if let Some(eight) = space.first_chunk::<8>() {
                self.held |= u64::from_le_bytes(*eight) << self.count;
                let bytes = (63 - self.count) / 8;
                self.from.consume(bytes as usize);
                self.count += bytes * 8;
                // Bits above the count are the start of what comes next. They must be empty for the next time.
                self.held &= u64::MAX >> (64 - self.count);
                return Ok(());
            }
            match space.first() {
                Some(&b) => {
                    self.held |= (b as u64) << self.count;
                    self.from.consume(1);
                }
                None => self.past += 8,
            }
            self.count += 8;
        }
        Ok(())
    }

    /// Up to 16 bits.
    #[inline]
    fn take(&mut self, n: u32) -> Result<u32, Trouble> {
        if self.count < n {
            self.fill()?;
        }
        let v = (self.held & ((1 << n) - 1)) as u32;
        self.leave(n)?;
        Ok(v)
    }

    #[inline]
    fn leave(&mut self, n: u32) -> Result<(), Trouble> {
        self.held >>= n;
        self.count -= n;
        // Now something was used that is not there.
        if self.past > self.count { Err(Trouble::Damaged) } else { Ok(()) }
    }
}

/// A set of codes, built from nothing but their lengths.
struct Codes {
    /// For the next `QUICK` bits: what they mean, times 16, plus how many of them it took. 0 if the code is longer.
    quick: Box<[u16; 1 << QUICK]>,
    /// How many codes there are of each length, and what they mean, shortest first.
    counts: [u16; 16],
    means: Vec<u16>,
}

impl Codes {
    fn new(lengths: &[u8]) -> Result<Codes, Trouble> {
        let mut counts = [0u16; 16];
        lengths.iter().for_each(|&l| counts[l as usize] += 1);
        counts[0] = 0;
        let mut left = 1i32;
        let mut next = [0u16; 16];
        for l in 1..16 {
            left = left * 2 - counts[l] as i32;
            if left < 0 {
                return Err(Trouble::Damaged); // more codes than can be told apart
            }
            next[l] = next[l - 1] + counts[l - 1];
        }
        let mut means = vec![0; counts.iter().map(|&c| c as usize).sum()];
        for (meaning, &l) in lengths.iter().enumerate().filter(|l| *l.1 > 0) {
            means[next[l as usize] as usize] = meaning as u16;
            next[l as usize] += 1;
        }
        let mut quick = Box::new([0u16; 1 << QUICK]);
        let (mut code, mut at) = (0u32, 0);
        for l in 1..=QUICK {
            for _ in 0..counts[l as usize] {
                let turned = code.reverse_bits() >> (32 - l);
                for i in (turned as usize..1 << QUICK).step_by(1 << l) {
                    quick[i] = means[at] << 4 | l as u16;
                }
                code += 1;
                at += 1;
            }
            code <<= 1;
        }
        Ok(Codes { quick, counts, means })
    }

    #[inline]
    fn read<R: io::BufRead>(&self, bits: &mut Bits<R>) -> Result<usize, Trouble> {
        if bits.count < 15 {
            bits.fill()?;
        }
        let q = self.quick[(bits.held & ((1 << QUICK) - 1)) as usize];
        if q != 0 {
            bits.leave((q & 15) as u32)?;
            return Ok((q >> 4) as usize);
        }
        // Bit by bit: each length has its codes in one row.
        let (mut code, mut first, mut at) = (0i32, 0i32, 0i32);
        for l in 1..16 {
            code |= (bits.held >> (l - 1) & 1) as i32;
            let count = self.counts[l as usize] as i32;
            if code - count < first {
                bits.leave(l)?;
                return Ok(self.means[(at + code - first) as usize] as usize);
            }
            at += count;
            first = (first + count) << 1;
            code <<= 1;
        }
        Err(Trouble::Damaged)
    }
}

/// Undoes "deflate", the way nearly everything in a zip is packed.
pub fn inflate(from: impl io::BufRead, out: &mut dyn FnMut(&[u8]) -> Result<(), Trouble>) -> Result<(), Trouble> {
    let mut bits = Bits { from, held: 0, count: 0, past: 0 };
    // Always holds the last 32 KB in front, because repeats reach back to them.
    let mut done: Vec<u8> = Vec::with_capacity(BACK * 5);
    let mut given = 0;
    let mut give = |done: &mut Vec<u8>, all: bool| -> Result<(), Trouble> {
        if all || done.len() >= BACK * 4 {
            out(&done[given..])?;
            let cut = done.len().saturating_sub(BACK);
            done.copy_within(cut.., 0);
            done.truncate(done.len() - cut);
            given = done.len();
        }
        Ok(())
    };
    loop {
        let last = bits.take(1)? == 1;
        match bits.take(2)? {
            0 => {
                // As it is. It starts at a whole byte, with its length and the same turned around.
                bits.leave(bits.count % 8)?;
                let len = bits.take(16)?;
                if bits.take(16)? != len ^ 0xFFFF {
                    return Err(Trouble::Damaged);
                }
                for _ in 0..len {
                    done.push(bits.take(8)? as u8);
                }
                give(&mut done, false)?;
            }
            kind @ (1 | 2) => {
                let (letters, distances) = if kind == 1 { plain_codes()? } else { read_codes(&mut bits)? };
                loop {
                    // One round never adds more than 258 bytes, so there is always room before the next look.
                    give(&mut done, false)?;
                    match letters.read(&mut bits)? {
                        letter @ 0..=255 => done.push(letter as u8),
                        256 => break,
                        n => {
                            let (start, more) = *LENGTHS.get(n - 257).ok_or(Trouble::Damaged)?;
                            let len = start as usize + bits.take(more as u32)? as usize;
                            let (start, more) = *DISTANCES.get(distances.read(&mut bits)?).ok_or(Trouble::Damaged)?;
                            let back = start as usize + bits.take(more as u32)? as usize;
                            let from = done.len().checked_sub(back).ok_or(Trouble::Damaged)?;
                            if back >= len {
                                done.extend_from_within(from..from + len);
                            } else {
                                (0..len).for_each(|i| done.push(done[from + i])); // it repeats itself
                            }
                        }
                    }
                }
            }
            _ => return Err(Trouble::Damaged),
        }
        if last {
            return give(&mut done, true);
        }
    }
}

fn plain_codes() -> Result<(Codes, Codes), Trouble> {
    let mut lengths = [8u8; 288];
    lengths[144..256].fill(9);
    lengths[256..280].fill(7);
    Ok((Codes::new(&lengths)?, Codes::new(&[5; 30])?))
}

fn read_codes<R: io::BufRead>(bits: &mut Bits<R>) -> Result<(Codes, Codes), Trouble> {
    let letters = bits.take(5)? as usize + 257;
    let distances = bits.take(5)? as usize + 1;
    let count = bits.take(4)? as usize + 4;
    let mut of_lengths = [0u8; 19];
    for &i in &ORDER[..count] {
        of_lengths[i] = bits.take(3)? as u8;
    }
    let codes = Codes::new(&of_lengths)?;
    let mut lengths: Vec<u8> = Vec::with_capacity(320);
    while lengths.len() < letters + distances {
        let (value, times) = match codes.read(bits)? {
            l @ 0..=15 => (l as u8, 1),
            16 => (*lengths.last().ok_or(Trouble::Damaged)?, 3 + bits.take(2)?),
            17 => (0, 3 + bits.take(3)?),
            _ => (0, 11 + bits.take(7)?),
        };
        lengths.extend((0..times).map(|_| value));
    }
    if lengths.len() > letters + distances || lengths[256] == 0 {
        return Err(Trouble::Damaged);
    }
    Ok((Codes::new(&lengths[..letters])?, Codes::new(&lengths[letters..])?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_stay_in_the_zip() {
        let c = |name: &str| clean(name).map(|p| p.join("/"));
        assert_eq!(c("a/b.txt"), Some("a/b.txt".into()));
        assert_eq!(c("/a//./b.txt"), Some("a/b.txt".into()));
        assert_eq!((c("../a"), c("a/../../b"), c("a\\..\\b"), c("/")), (None, None, None, None));
        assert_eq!(c(r"C:\Windows\x"), Some("C_/Windows/x".into()));
        assert_eq!(c("what? / end. /..."), Some("what_/ end/_".into()));
    }

    #[test]
    fn sums() {
        let mut sum = Sum::default();
        sum.add(b"1234");
        sum.add(b"56789");
        assert_eq!(sum.end(), 0xCBF4_3926); // the one everybody checks with
        let mut long = Sum::default();
        long.add(b"123456789");
        assert_eq!(long.end(), 0xCBF4_3926);
    }

    #[test]
    fn unpacks_the_simplest_ones() {
        let run = |packed: &[u8]| {
            let mut out = Vec::new();
            inflate(packed, &mut |b| {
                out.extend_from_slice(b);
                Ok(())
            })
            .map(|()| out)
        };
        assert_eq!(run(&[1, 3, 0, 252, 255, 97, 98, 99]), Ok(b"abc".to_vec()));
        assert_eq!(run(&[0x4B, 0x4C, 0x4A, 0x06, 0]), Ok(b"abc".to_vec()));
        assert_eq!(run(&[0x4B, 0x4C, 0x4A]), Err(Trouble::Damaged)); // the end is missing
        assert_eq!(run(&[7]), Err(Trouble::Damaged));
        // Whatever nonsense comes in, an answer comes out.
        let mut n = 1u32;
        for _ in 0..3000 {
            let mut next = || {
                n = n.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (n >> 24) as u8
            };
            let _ = run(&(0..60).map(|_| next()).collect::<Vec<u8>>());
        }
    }
}
