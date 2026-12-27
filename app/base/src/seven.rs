//! Looks into 7z files and takes things out of them. Many files are packed as one long piece there, so they only come
//! out one after the other. As with zips, nothing in it is trusted, and what comes out is counted and compared.

use crate::lock::{Password, Unlocked};
use crate::zip::{Packed, Seal, Sum, Trouble, clean, inflate};
use std::fs::File;
use std::io::{self, BufReader, Read};
use std::os::windows::fs::FileExt;
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::Receiver;

pub const START: [u8; 6] = *b"7z\xBC\xAF\x27\x1C";
/// Lists longer than this are not real.
const MOST_LIST: u64 = 1 << 30;
/// No more memory than this is taken for one piece.
const MOST_MEMORY: usize = 1 << 30;

fn damaged<T>() -> Result<T, Trouble> {
    Err(Trouble::Damaged)
}

/// One step of unpacking.
#[derive(Clone, Debug)]
struct Step {
    way: u64,
    /// How many streams go in. One comes out.
    ins: usize,
    about: Vec<u8>,
    size: u64,
}

/// A piece: the streams it is in, and the steps that turn them into files.
#[derive(Clone, Debug, Default)]
struct Piece {
    steps: Vec<Step>,
    /// Which way in is fed by which step.
    pairs: Vec<(usize, usize)>,
    /// Which way in is fed by which stream in the file.
    streams: Vec<usize>,
    sum: Option<u32>,
    first_stream: usize,
    /// The sizes and sums of the files in it.
    files: Vec<(u64, Option<u32>)>,
}

impl Piece {
    fn main(&self) -> Option<usize> {
        (0..self.steps.len()).find(|&n| !self.pairs.iter().any(|p| p.1 == n))
    }

    fn size(&self) -> u64 {
        self.main().map_or(0, |n| self.steps[n].size)
    }

    fn locked(&self) -> bool {
        self.steps.iter().any(|s| s.way == AES)
    }
}

pub struct Seven {
    file: Arc<File>,
    pub all: Vec<Packed>,
    pub odd: usize,
    /// Where each stream is, and how long.
    streams: Vec<(u64, u64)>,
    pieces: Vec<Piece>,
    password: Option<Arc<Password>>,
}

const AES: u64 = 0x06F1_0701;

/// Goes through a list, byte by byte.
struct List<'a>(&'a [u8]);

impl<'a> List<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], Trouble> {
        let (a, b) = self.0.split_at_checked(n).ok_or(Trouble::Damaged)?;
        self.0 = b;
        Ok(a)
    }

    fn byte(&mut self) -> Result<u8, Trouble> {
        Ok(self.take(1)?[0])
    }

    /// Numbers take one byte and up to eight more, as the first one says.
    fn number(&mut self) -> Result<u64, Trouble> {
        let first = self.byte()?;
        let more = first.leading_ones() as usize;
        let low = self.take(more)?.iter().rev().fold(0u64, |n, &b| n << 8 | b as u64);
        let high = if more < 7 { (first as u64 & (0x7F >> more)) << (8 * more) } else { 0 };
        Ok(low | high)
    }

    /// How many of something there are. Each takes room, so there cannot be more than there are bytes.
    fn count(&mut self) -> Result<usize, Trouble> {
        let n = self.number()?;
        if n > MOST_LIST { damaged() } else { Ok(n as usize) }
    }

    fn bits(&mut self, count: usize) -> Result<Vec<bool>, Trouble> {
        let bytes = self.take(count.div_ceil(8))?;
        Ok((0..count).map(|i| bytes[i / 8] & (0x80 >> (i % 8)) != 0).collect())
    }

    /// The same, but one byte may say that it is all of them.
    fn some(&mut self, count: usize) -> Result<Vec<bool>, Trouble> {
        if self.byte()? != 0 { if count as u64 > MOST_LIST { damaged() } else { Ok(vec![true; count]) } } else { self.bits(count) }
    }

    fn sums(&mut self, count: usize) -> Result<Vec<Option<u32>>, Trouble> {
        let there = self.some(count)?;
        there.into_iter().map(|there| Ok(if there { Some(u32::from_le_bytes(self.take(4)?.try_into().unwrap())) } else { None })).collect()
    }
}

fn read_piece(list: &mut List) -> Result<Piece, Trouble> {
    let mut piece = Piece::default();
    let count = list.count()?;
    if !(1..=32).contains(&count) {
        return damaged();
    }
    let mut ins = 0;
    for _ in 0..count {
        let flags = list.byte()?;
        let way = list.take((flags & 15) as usize)?.iter().fold(0u64, |n, &b| n << 8 | b as u64);
        let (mut inside, mut outs) = (1, 1);
        if flags & 0x10 != 0 {
            (inside, outs) = (list.count()?, list.count()?);
        }
        if outs != 1 || inside > 32 || flags & 0x80 != 0 {
            return damaged();
        }
        let about = if flags & 0x20 != 0 {
            let n = list.count()?;
            list.take(n)?.to_vec()
        } else {
            Vec::new()
        };
        ins += inside;
        piece.steps.push(Step { way, ins: inside, about, size: 0 });
    }
    for _ in 0..count - 1 {
        piece.pairs.push((list.count()?, list.count()?));
    }
    let streams = ins.checked_sub(count - 1).filter(|&n| n > 0).ok_or(Trouble::Damaged)?;
    if streams == 1 {
        piece.streams.push((0..ins).find(|&i| !piece.pairs.iter().any(|p| p.0 == i)).ok_or(Trouble::Damaged)?);
    } else {
        for _ in 0..streams {
            piece.streams.push(list.count()?);
        }
    }
    Ok(piece)
}

/// Where the streams are, and how they become pieces.
fn read_streams(list: &mut List) -> Result<(Vec<(u64, u64)>, Vec<Piece>), Trouble> {
    let (mut streams, mut pieces): (Vec<(u64, u64)>, Vec<Piece>) = (Vec::new(), Vec::new());
    loop {
        match list.number()? {
            0 => break,
            6 => {
                let mut at = 32u64.checked_add(list.number()?).ok_or(Trouble::Damaged)?;
                let count = list.count()?;
                loop {
                    match list.number()? {
                        0 => break,
                        9 => {
                            for _ in 0..count {
                                let size = list.number()?;
                                streams.push((at, size));
                                at = at.checked_add(size).ok_or(Trouble::Damaged)?;
                            }
                        }
                        0xA => drop(list.sums(count)?),
                        _ => return damaged(),
                    }
                }
            }
            7 => {
                if list.number()? != 0xB {
                    return damaged();
                }
                let count = list.count()?;
                if list.byte()? != 0 {
                    return damaged();
                }
                let mut first = 0;
                for _ in 0..count {
                    let mut piece = read_piece(list)?;
                    piece.first_stream = first;
                    first += piece.streams.len();
                    pieces.push(piece);
                }
                if list.number()? != 0xC {
                    return damaged();
                }
                for step in pieces.iter_mut().flat_map(|p| &mut p.steps) {
                    step.size = list.number()?;
                }
                loop {
                    match list.number()? {
                        0 => break,
                        0xA => {
                            for (piece, sum) in pieces.iter_mut().zip(list.sums(count)?) {
                                piece.sum = sum;
                            }
                        }
                        _ => return damaged(),
                    }
                }
                for piece in &mut pieces {
                    piece.files = vec![(piece.size(), piece.sum)];
                }
            }
            8 => {
                let mut kind = list.number()?;
                if kind == 0xD {
                    for piece in &mut pieces {
                        let count = list.count()?;
                        // Each file but the last has its size in the list, so this cannot be a lie either.
                        if count > list.0.len() + 1 {
                            return damaged();
                        }
                        piece.files = if count == 1 { vec![(piece.size(), piece.sum)] } else { vec![(0, None); count] };
                    }
                    kind = list.number()?;
                }
                for piece in pieces.iter_mut().filter(|p| p.files.len() > 1) {
                    let mut left = piece.size();
                    let last = piece.files.len() - 1;
                    for file in &mut piece.files[..last] {
                        if kind != 9 {
                            return damaged();
                        }
                        file.0 = list.number()?;
                        left = left.checked_sub(file.0).ok_or(Trouble::Damaged)?;
                    }
                    piece.files[last].0 = left;
                }
                if kind == 9 {
                    kind = list.number()?;
                }
                loop {
                    match kind {
                        0 => break,
                        0xA => {
                            let mut open: Vec<_> = pieces.iter_mut().filter(|p| p.files.len() != 1 || p.sum.is_none()).flat_map(|p| &mut p.files).collect();
                            for (file, sum) in list.sums(open.len())?.into_iter().enumerate() {
                                open[file].1 = sum;
                            }
                        }
                        _ => return damaged(),
                    }
                    kind = list.number()?;
                }
            }
            _ => return damaged(),
        }
    }
    for piece in &pieces {
        piece.main().ok_or(Trouble::Damaged)?;
        streams.get(piece.first_stream..piece.first_stream + piece.streams.len()).ok_or(Trouble::Damaged)?;
    }
    Ok((streams, pieces))
}

impl Seven {
    /// Without the password, only what is not locked can be seen.
    pub fn open(path: &Path, password: Option<&Arc<Password>>) -> Result<Seven, Trouble> {
        let file = Arc::new(File::open(path)?);
        let long = file.metadata()?.len();
        let mut head = [0u8; 32];
        file.as_ref().read_exact(&mut head).map_err(|_| Trouble::NotAZip)?;
        if head[..6] != START {
            return Err(Trouble::NotAZip);
        }
        let n8 = |at: usize| u64::from_le_bytes(head[at..at + 8].try_into().unwrap());
        let (at, size, sum) = (n8(12), n8(20), u32::from_le_bytes(head[28..32].try_into().unwrap()));
        let mut seven = Seven { file: file.clone(), all: Vec::new(), odd: 0, streams: Vec::new(), pieces: Vec::new(), password: password.cloned() };
        if size == 0 {
            return Ok(seven);
        }
        let from = at.checked_add(32).filter(|from| from.checked_add(size).is_some_and(|end| end <= long)).ok_or(Trouble::Damaged)?;
        if size > MOST_LIST {
            return damaged();
        }
        let mut list = vec![0; size as usize];
        Stream { file, at: from, left: size }.read_exact(&mut list)?;
        if sum_of(&list) != sum {
            return damaged();
        }
        // The list itself is mostly packed too, sometimes more than once.
        for _ in 0..4 {
            let mut read = List(&list);
            match read.number()? {
                1 => {
                    seven.read_list(&mut read)?;
                    return Ok(seven);
                }
                0x17 => {
                    let (streams, pieces) = read_streams(&mut read)?;
                    let piece = pieces.first().ok_or(Trouble::Damaged)?;
                    if piece.locked() && password.is_none() {
                        return Err(Trouble::Locked);
                    }
                    if piece.size() > MOST_LIST {
                        return damaged();
                    }
                    let mut new = Vec::new();
                    let done = unpack(&seven.file, &streams, piece, password.map(|p| &**p), &mut |bytes| {
                        new.extend_from_slice(bytes);
                        Ok(())
                    });
                    if done.is_err() || new.len() as u64 != piece.size() || piece.files[0].1.is_some_and(|sum| sum != sum_of(&new)) {
                        // With another password there comes something out too, but nothing that makes sense.
                        return Err(match done {
                            Err(trouble) if !matches!(trouble, Trouble::Damaged) => trouble,
                            _ if piece.locked() => Trouble::Wrong,
                            _ => Trouble::Damaged,
                        });
                    }
                    list = new;
                }
                _ => return damaged(),
            }
        }
        damaged()
    }

    fn read_list(&mut self, list: &mut List) -> Result<(), Trouble> {
        loop {
            match list.number()? {
                0 => return Ok(()),
                2 => loop {
                    if list.number()? == 0 {
                        break;
                    }
                    let n = list.count()?;
                    list.take(n)?;
                },
                3 => drop(read_streams(list)?),
                4 => (self.streams, self.pieces) = read_streams(list)?,
                5 => self.read_files(list)?,
                _ => return damaged(),
            }
        }
    }

    fn read_files(&mut self, list: &mut List) -> Result<(), Trouble> {
        let count = list.count()?;
        // A name takes at least two bytes.
        if count > list.0.len() {
            return damaged();
        }
        let (mut names, mut times, mut looks) = (Vec::new(), vec![0u64; count], vec![0u32; count]);
        let (mut empty, mut empty_files, mut anti) = (vec![false; count], Vec::new(), Vec::new());
        loop {
            let kind = list.number()?;
            if kind == 0 {
                break;
            }
            let size = list.count()?;
            let mut about = List(list.take(size)?);
            let empties = empty.iter().filter(|e| **e).count();
            match kind {
                0xE => empty = about.bits(count)?,
                0xF => empty_files = about.bits(empties)?,
                0x10 => anti = about.bits(empties)?,
                0x11 => {
                    if about.byte()? != 0 {
                        return damaged();
                    }
                    let units: Vec<u16> = about.0.as_chunks::<2>().0.iter().map(|&c| u16::from_le_bytes(c)).collect();
                    names = units.split(|&c| c == 0).take(count).map(String::from_utf16_lossy).collect();
                }
                0x14 | 0x15 => {
                    let there = about.some(count)?;
                    if about.byte()? != 0 {
                        return damaged();
                    }
                    for n in (0..count).filter(|&n| there[n]) {
                        if kind == 0x14 {
                            times[n] = u64::from_le_bytes(about.take(8)?.try_into().unwrap());
                        } else {
                            looks[n] = u32::from_le_bytes(about.take(4)?.try_into().unwrap());
                        }
                    }
                }
                _ => {}
            }
        }
        if names.len() != count {
            return damaged();
        }
        let mut streams = self.pieces.iter().enumerate().flat_map(|(n, p)| p.files.iter().enumerate().map(move |(i, f)| (n, i, *f, p.locked())));
        let mut nothing = 0;
        for n in 0..count {
            let (mut folder, mut gone) = (false, false);
            let (lot, at, (size, sum), locked) = if empty[n] {
                folder = !empty_files.get(nothing).copied().unwrap_or(false);
                gone = anti.get(nothing).copied().unwrap_or(false);
                nothing += 1;
                (usize::MAX, 0, (0, Some(0)), false)
            } else {
                streams.next().ok_or(Trouble::Damaged)?
            };
            // Links from other systems only hold the way to somewhere else, and that means nothing here.
            gone |= looks[n] & 0x8000 != 0 && looks[n] >> 28 == 0xA;
            if gone {
                continue;
            }
            match clean(&names[n]) {
                Some(path) => self.all.push(Packed { path, folder, size, small: 0, time: times[n], locked, lot, how: sum.is_some() as u16, sum: sum.unwrap_or(0), at: at as u64, seal: Seal::None }),
                None => self.odd += 1,
            }
        }
        Ok(())
    }

    /// How much memory it takes to unpack a lot.
    pub fn memory(&self, lot: usize) -> usize {
        self.pieces.get(lot).map_or(0, |p| p.steps.iter().map(|s| dictionary(s).min(s.size.min(usize::MAX as u64) as usize)).sum())
    }

    /// Whether the password is right for what is in it. Mostly the list is locked too, and then it is known already.
    pub fn check(&self, all: &[Packed]) -> Result<(), Trouble> {
        let Some(first) = all.iter().filter(|p| p.locked).min_by_key(|p| self.pieces[p.lot].size()) else { return Ok(()) };
        let (piece, mut size) = (&self.pieces[first.lot], 0u64);
        let (mut sum, mut left, mut file) = (Sum::default(), piece.files[0].0, 0);
        // The first files of it will do. Without the right password, there is hardly one byte that makes sense.
        let done = unpack(&self.file, &self.streams, piece, self.password.as_deref(), &mut |mut bytes| {
            size += bytes.len() as u64;
            while left <= bytes.len() as u64 {
                sum.add(&bytes[..left as usize]);
                bytes = &bytes[left as usize..];
                if piece.files[file].1.is_some_and(|said| said != sum.end()) {
                    return damaged();
                }
                file += 1;
                (sum, left) = (Sum::default(), piece.files.get(file).ok_or(Trouble::Stopped)?.0);
            }
            sum.add(bytes);
            left -= bytes.len() as u64;
            if size > 1 << 27 { Err(Trouble::Stopped) } else { Ok(()) }
        });
        match done {
            Ok(()) | Err(Trouble::Stopped) => Ok(()),
            Err(Trouble::Damaged) => Err(Trouble::Wrong),
            Err(trouble) => Err(trouble),
        }
    }

    /// Takes these out of a lot. They have to be in the order of the list.
    pub fn take(&self, lot: usize, things: &[&Packed], to: &mut dyn super::packs::Taker) -> Result<(), Trouble> {
        let Some(piece) = self.pieces.get(lot) else {
            // Things with nothing in them.
            for thing in things {
                to.start(thing)?;
                to.end()?;
            }
            return Ok(());
        };
        if piece.locked() && self.password.is_none() {
            return Err(Trouble::Locked);
        }
        let mut things = things.iter().peekable();
        let (mut file, mut left, mut sum) = (0, piece.files.first().map_or(0, |f| f.0), Sum::default());
        let mut open = false;
        // Everything in the piece goes by, and what is wanted is given on.
        let mut give = |mut bytes: &[u8], to: &mut dyn super::packs::Taker| -> Result<bool, Trouble> {
            loop {
                let Some(&next) = things.peek() else { return Ok(false) };
                let wanted = next.at as usize == file;
                if wanted && !open {
                    to.start(next)?;
                    open = true;
                }
                let n = left.min(bytes.len() as u64) as usize;
                if wanted {
                    to.bytes(&bytes[..n])?;
                    sum.add(&bytes[..n]);
                }
                left -= n as u64;
                bytes = &bytes[n..];
                if left > 0 {
                    return Ok(true);
                }
                if wanted {
                    if piece.files[file].1.is_some_and(|right| right != sum.end()) {
                        return damaged();
                    }
                    to.end()?;
                    (sum, open) = (Sum::default(), false);
                    things.next();
                }
                file += 1;
                match piece.files.get(file) {
                    Some(f) => left = f.0,
                    None => return Ok(false),
                }
            }
        };
        let done = unpack(&self.file, &self.streams, piece, self.password.as_deref(), &mut |bytes| if give(bytes, to)? { Ok(()) } else { Err(Trouble::Stopped) });
        // It is stopped on purpose when all that was wanted is out.
        match done {
            _ if things.peek().is_none() => Ok(()),
            Ok(()) => damaged(),
            Err(trouble) => Err(trouble),
        }
    }
}

fn sum_of(bytes: &[u8]) -> u32 {
    let mut sum = Sum::default();
    sum.add(bytes);
    sum.end()
}

// ---------- The steps ----------

/// A part of the file, read on its own.
struct Stream {
    file: Arc<File>,
    at: u64,
    left: u64,
}

impl Read for Stream {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        let most = self.left.min(out.len() as u64) as usize;
        if most == 0 {
            return Ok(0);
        }
        let n = self.file.seek_read(&mut out[..most], self.at)?;
        self.at += n as u64;
        self.left -= n as u64;
        Ok(n)
    }
}

/// What goes wrong inside of a step, on its way through the others.
fn broken() -> io::Error {
    io::Error::other("damaged")
}

fn dictionary(step: &Step) -> usize {
    match (step.way, &step.about[..]) {
        (0x30101, [_, size @ ..]) => size.first_chunk().map_or(0, |&s| u32::from_le_bytes(s) as usize),
        (0x21, [40, ..]) => u32::MAX as usize,
        (0x21, [n, ..]) if *n < 40 => (2 | *n as usize & 1) << (n / 2 + 11),
        _ => 0,
    }
}

/// Unpacks a whole piece. `out` may say that it has enough.
fn unpack(file: &Arc<File>, streams: &[(u64, u64)], piece: &Piece, password: Option<&Password>, out: &mut dyn FnMut(&[u8]) -> Result<(), Trouble>) -> Result<(), Trouble> {
    let main = piece.main().ok_or(Trouble::Damaged)?;
    let mut from = feed(file, streams, piece, password, main, 0)?;
    let mut left = piece.size();
    let mut space = vec![0; 1 << 18];
    while left > 0 {
        let most = left.min(space.len() as u64) as usize;
        let n = from.read(&mut space[..most])?;
        if n == 0 {
            return damaged();
        }
        out(&space[..n])?;
        left -= n as u64;
    }
    Ok(())
}

/// What comes out of a step, with everything in front of it.
fn feed(file: &Arc<File>, streams: &[(u64, u64)], piece: &Piece, password: Option<&Password>, n: usize, deep: usize) -> Result<Box<dyn Read + Send>, Trouble> {
    let step = &piece.steps[n];
    if deep > 16 {
        return damaged();
    }
    let first = piece.steps[..n].iter().map(|s| s.ins).sum::<usize>();
    let mut ins: Vec<Box<dyn Read + Send>> = Vec::new();
    for i in first..first + step.ins {
        ins.push(if let Some(pair) = piece.pairs.iter().find(|p| p.0 == i) {
            if pair.1 >= piece.steps.len() {
                return damaged();
            }
            feed(file, streams, piece, password, pair.1, deep + 1)?
        } else {
            let which = piece.streams.iter().position(|&s| s == i).ok_or(Trouble::Damaged)?;
            let (at, left) = *streams.get(piece.first_stream + which).ok_or(Trouble::Damaged)?;
            Box::new(Stream { file: file.clone(), at, left })
        });
    }
    let mut ins = ins.into_iter();
    let mut one = || ins.next().ok_or(Trouble::Damaged);
    Ok(match step.way {
        0 => one()?,
        0x30101 => {
            let how = *step.about.first().ok_or(Trouble::Damaged)?;
            Box::new(Lzma::new(one()?, dictionary(step), step.size, Some(how))?)
        }
        0x21 => Box::new(Lzma::new(one()?, dictionary(step), step.size, None)?),
        0x40108 => Box::new(Pipe::new(one()?)),
        0x40202 => Box::new(Bzip::new(one()?)),
        3 => Box::new(Turned::new(one()?, Turn::Delta { far: *step.about.first().ok_or(Trouble::Damaged)? as usize + 1, last: [0; 256], at: 0 })),
        4 | 0x0303_0103 => Box::new(Turned::new(one()?, Turn::X86 { mask: 0, last: 0u32.wrapping_sub(5) })),
        5 | 0x0303_0205 => Box::new(Turned::new(one()?, Turn::Ppc)),
        7 | 0x0303_0501 => Box::new(Turned::new(one()?, Turn::Arm)),
        8 | 0x0303_0701 => Box::new(Turned::new(one()?, Turn::Thumb)),
        0xA => Box::new(Turned::new(one()?, Turn::Arm64)),
        0x0303_011B => {
            let (Ok(main), Ok(calls), Ok(jumps), Ok(says)) = (one(), one(), one(), one()) else { return damaged() };
            Box::new(Four::new([main, calls, jumps, says]))
        }
        AES => Box::new(Unlocked::new(one()?, &step.about, password.ok_or(Trouble::Locked)?, step.size)?),
        way => return Err(Trouble::Unknown(way as u16)),
    })
}

/// "Inflate" gives its bytes when it has them. Here somebody asks for them, so it works on a thread of its own.
struct Pipe {
    from: Receiver<Result<Vec<u8>, ()>>,
    held: Vec<u8>,
    given: usize,
}

impl Pipe {
    fn new(from: Box<dyn Read + Send>) -> Pipe {
        let (to, end) = std::sync::mpsc::sync_channel(4);
        std::thread::spawn(move || {
            // If nobody wants more, sending fails, and that ends it.
            let done = inflate(BufReader::with_capacity(1 << 17, from), &mut |bytes| to.send(Ok(bytes.to_vec())).map_err(|_| Trouble::Stopped));
            if done.is_err() {
                let _ = to.send(Err(()));
            }
        });
        Pipe { from: end, held: Vec::new(), given: 0 }
    }
}

impl Read for Pipe {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        while self.given == self.held.len() {
            match self.from.recv() {
                Ok(Ok(bytes)) => (self.held, self.given) = (bytes, 0),
                Ok(Err(())) => return Err(broken()),
                Err(_) => return Ok(0),
            }
        }
        let n = out.len().min(self.held.len() - self.given);
        out[..n].copy_from_slice(&self.held[self.given..self.given + n]);
        self.given += n;
        Ok(n)
    }
}

/// Bytes, one after the other, read ahead.
struct Bytes {
    from: Box<dyn Read + Send>,
    held: Vec<u8>,
    at: usize,
    end: usize,
    /// How many were made up because there are no more.
    past: usize,
}

impl Bytes {
    fn new(from: Box<dyn Read + Send>) -> Bytes {
        Bytes { from, held: vec![0; 1 << 16], at: 0, end: 0, past: 0 }
    }

    #[inline(always)]
    fn next(&mut self) -> u8 {
        if self.at < self.end {
            self.at += 1;
            return self.held[self.at - 1];
        }
        self.more()
    }

    #[cold]
    fn more(&mut self) -> u8 {
        self.end = self.from.read(&mut self.held).unwrap_or(0);
        self.at = 1;
        if self.end == 0 {
            (self.at, self.past) = (0, self.past + 1);
            return 0;
        }
        self.held[0]
    }
}

// ---------- LZMA ----------

/// Bits that are guessed from what came before. The better the guess, the less room a bit takes.
struct Guess {
    range: u32,
    code: u32,
}

const HALF: u16 = 1024;

impl Guess {
    fn start(&mut self, from: &mut Bytes) {
        from.next();
        (self.range, self.code) = (u32::MAX, (0..4).fold(0, |n, _| n << 8 | from.next() as u32));
    }

    #[inline(always)]
    fn fill(&mut self, from: &mut Bytes) {
        if self.range < 1 << 24 {
            self.range <<= 8;
            self.code = self.code << 8 | from.next() as u32;
        }
    }

    #[inline(always)]
    fn bit(&mut self, from: &mut Bytes, chance: &mut u16) -> usize {
        self.fill(from);
        let edge = (self.range >> 11) * *chance as u32;
        if self.code < edge {
            self.range = edge;
            *chance += (2048 - *chance) >> 5;
            0
        } else {
            self.range -= edge;
            self.code -= edge;
            *chance -= *chance >> 5;
            1
        }
    }

    /// So many bits, the highest first.
    #[inline(always)]
    fn tree(&mut self, from: &mut Bytes, chances: &mut [u16], bits: u32) -> usize {
        let mut n = 1;
        for _ in 0..bits {
            n = n << 1 | self.bit(from, &mut chances[n]);
        }
        n - (1 << bits)
    }

    /// The lowest first.
    fn back(&mut self, from: &mut Bytes, chances: &mut [u16], bits: u32) -> usize {
        let (mut n, mut out) = (1, 0);
        for i in 0..bits {
            let bit = self.bit(from, &mut chances[n]);
            n = n << 1 | bit;
            out |= bit << i;
        }
        out
    }

    /// Bits that nobody can guess.
    fn plain(&mut self, from: &mut Bytes, bits: u32) -> usize {
        let mut out = 0;
        for _ in 0..bits {
            self.fill(from);
            self.range >>= 1;
            let bit = self.code >= self.range;
            if bit {
                self.code -= self.range;
            }
            out = out << 1 | bit as usize;
        }
        out
    }
}

struct Lengths {
    choice: [u16; 2],
    low: [[u16; 8]; 16],
    middle: [[u16; 8]; 16],
    high: [u16; 256],
}

impl Lengths {
    const NEW: Lengths = Lengths { choice: [HALF; 2], low: [[HALF; 8]; 16], middle: [[HALF; 8]; 16], high: [HALF; 256] };

    #[inline(always)]
    fn read(&mut self, guess: &mut Guess, from: &mut Bytes, side: usize) -> usize {
        if guess.bit(from, &mut self.choice[0]) == 0 {
            2 + guess.tree(from, &mut self.low[side], 3)
        } else if guess.bit(from, &mut self.choice[1]) == 0 {
            10 + guess.tree(from, &mut self.middle[side], 3)
        } else {
            18 + guess.tree(from, &mut self.high, 8)
        }
    }
}

/// Everything that is learnt along the way.
struct Chances {
    again: [[u16; 16]; 12],
    old: [u16; 12],
    old_first: [u16; 12],
    old_one: [[u16; 16]; 12],
    old_second: [u16; 12],
    old_third: [u16; 12],
    slot: [[u16; 64]; 4],
    far: [u16; 128],
    near: [u16; 16],
    lengths: Lengths,
    old_lengths: Lengths,
}

impl Chances {
    const NEW: Chances = Chances { again: [[HALF; 16]; 12], old: [HALF; 12], old_first: [HALF; 12], old_one: [[HALF; 16]; 12], old_second: [HALF; 12], old_third: [HALF; 12], slot: [[HALF; 64]; 4], far: [HALF; 128], near: [HALF; 16], lengths: Lengths::NEW, old_lengths: Lengths::NEW };
}

/// Both ways 7z mostly uses: LZMA, and LZMA2, which is the same in portions.
struct Lzma {
    from: Bytes,
    /// Portions are read whole, and then unpacked from here.
    portions: bool,
    guess: Guess,
    chances: Box<Chances>,
    letters: Vec<u16>,
    /// How a letter depends on the one before it and on where it stands.
    before: u32,
    place: usize,
    side: usize,
    state: usize,
    last: [usize; 4],
    /// What came out last, as far back as repeats may reach.
    window: Vec<u8>,
    dictionary: usize,
    at: usize,
    /// Nothing before this belongs to what comes now.
    floor: usize,
    /// The number of the byte at the start of the window.
    moved: usize,
    given: usize,
    left: u64,
    ended: bool,
    ready: bool,
}

/// The longest repeat.
const LONGEST: usize = 273;
const PORTION: usize = 1 << 21;

impl Lzma {
    fn new(from: Box<dyn Read + Send>, dictionary: usize, size: u64, how: Option<u8>) -> Result<Lzma, Trouble> {
        // What comes out may be smaller than what repeats could reach back to.
        let dictionary = dictionary.max(4096).min(size.min(1 << 40) as usize + 1);
        let long = (dictionary + (dictionary / 2).max(PORTION) + LONGEST + 1).min(size.min(1 << 40) as usize + PORTION + LONGEST + 1);
        if dictionary > MOST_MEMORY {
            return Err(Trouble::Unknown(0x21));
        }
        let mut window = Vec::new();
        window.try_reserve_exact(long).map_err(|_| Trouble::Drive(8))?;
        window.resize(long, 0);
        let mut new = Lzma { from: Bytes::new(from), portions: how.is_none(), guess: Guess { range: 0, code: 0 }, chances: Box::new(Chances::NEW), letters: Vec::new(), before: 0, place: 0, side: 0, state: 0, last: [0; 4], window, dictionary, at: 0, floor: 0, moved: 0, given: 0, left: size, ended: false, ready: false };
        if let Some(how) = how {
            new.set(how)?;
            new.guess.start(&mut new.from);
        }
        Ok(new)
    }

    fn set(&mut self, how: u8) -> Result<(), Trouble> {
        let how = how as usize;
        if how >= 225 {
            return damaged();
        }
        (self.before, self.place, self.side) = ((how % 9) as u32, (1 << (how / 9 % 5)) - 1, (1 << (how / 45)) - 1);
        if self.portions && how % 9 + how / 9 % 5 > 4 {
            return damaged();
        }
        self.letters.clear();
        self.letters.resize(0x300 << (how % 9 + how / 9 % 5), HALF);
        self.forget();
        self.ready = true;
        Ok(())
    }

    fn forget(&mut self) {
        *self.chances = Chances::NEW;
        self.letters.fill(HALF);
        (self.state, self.last) = (0, [0; 4]);
    }

    /// Makes room at the end of the window, once all of it was given on.
    fn make_room(&mut self) {
        if self.at + PORTION + LONGEST >= self.window.len() && self.at > self.dictionary {
            let cut = self.at - self.dictionary;
            self.window.copy_within(cut..self.at, 0);
            self.at -= cut;
            self.moved = self.moved.wrapping_add(cut);
            self.floor = self.floor.saturating_sub(cut);
        }
        self.given = self.at;
    }

    fn more(&mut self) -> Result<(), Trouble> {
        self.make_room();
        let room = self.window.len() - LONGEST - 1;
        if !self.portions {
            let to = (self.at as u64 + self.left).min(room as u64).min((self.at + PORTION) as u64) as usize;
            if to == self.at {
                return damaged();
            }
            return self.go(to);
        }
        let n2 = |from: &mut Bytes| (from.next() as usize) << 8 | from.next() as usize;
        match self.from.next() {
            _ if self.from.past > 0 => damaged(),
            0 => {
                self.ended = true;
                Ok(())
            }
            kind @ (1 | 2) => {
                let size = n2(&mut self.from) + 1;
                if kind == 1 {
                    (self.floor, self.moved) = (self.at, 0usize.wrapping_sub(self.at));
                }
                if self.at + size > room {
                    return damaged();
                }
                for _ in 0..size {
                    self.window[self.at] = self.from.next();
                    self.at += 1;
                }
                if self.from.past > 0 { damaged() } else { Ok(()) }
            }
            3..0x80 => damaged(),
            kind => {
                let size = ((kind as usize & 31) << 16 | n2(&mut self.from)) + 1;
                let _small = n2(&mut self.from) + 1;
                match kind >> 5 & 3 {
                    0 => {}
                    1 => self.forget(),
                    new => {
                        if new == 3 {
                            (self.floor, self.moved) = (self.at, 0usize.wrapping_sub(self.at));
                        }
                        let how = self.from.next();
                        self.set(how)?;
                    }
                }
                if !self.ready || self.at + size > room {
                    return damaged();
                }
                self.guess.start(&mut self.from);
                let to = self.at + size;
                self.go(to)?;
                self.guess.fill(&mut self.from);
                if self.at == to { Ok(()) } else { damaged() }
            }
        }
    }

    /// Unpacks up to here, or a little further.
    fn go(&mut self, to: usize) -> Result<(), Trouble> {
        let Lzma { from, guess, chances, letters, window, .. } = self;
        let (before, place, side_of, moved, floor) = (self.before, self.place, self.side, self.moved, self.floor);
        let (mut at, mut state, mut last) = (self.at, self.state, self.last);
        while at < to {
            let position = at.wrapping_add(moved);
            let side = position & side_of;
            if guess.bit(from, &mut chances.again[state][side]) == 0 {
                let previous = if at > floor { window[at - 1] as usize } else { 0 };
                let set = ((position & place) << before) + (previous >> (8 - before));
                let chances = &mut letters[set * 0x300..set * 0x300 + 0x300];
                let mut n = 1;
                if state >= 7 {
                    if last[0] >= at - floor {
                        return damaged();
                    }
                    let mut other = window[at - last[0] - 1] as usize;
                    while n < 0x100 {
                        other <<= 1;
                        let its = other >> 8 & 1;
                        let bit = guess.bit(from, &mut chances[((1 + its) << 8) + n]);
                        n = n << 1 | bit;
                        if bit != its {
                            break;
                        }
                    }
                }
                while n < 0x100 {
                    n = n << 1 | guess.bit(from, &mut chances[n]);
                }
                window[at] = n as u8;
                at += 1;
                state = [0, 0, 0, 0, 1, 2, 3, 4, 5, 6, 4, 5][state];
                continue;
            }
            let long;
            if guess.bit(from, &mut chances.old[state]) == 0 {
                // From a new place.
                long = chances.lengths.read(guess, from, side);
                let slot = guess.tree(from, &mut chances.slot[(long - 2).min(3)], 6);
                let far = if slot < 4 {
                    slot
                } else {
                    let bits = (slot >> 1) as u32 - 1;
                    let start = (2 | slot & 1) << bits;
                    if slot < 14 { start + guess.back(from, &mut chances.far[start - slot..], bits) } else { start + (guess.plain(from, bits - 4) << 4) + guess.back(from, &mut chances.near, 4) }
                };
                if far == 0xFFFF_FFFF {
                    self.ended = true;
                    break;
                }
                last = [far, last[0], last[1], last[2]];
                state = if state < 7 { 7 } else { 10 };
            } else {
                // From one of the last four places.
                if guess.bit(from, &mut chances.old_first[state]) == 0 {
                    if guess.bit(from, &mut chances.old_one[state][side]) == 0 {
                        if last[0] >= at - floor {
                            return damaged();
                        }
                        window[at] = window[at - last[0] - 1];
                        at += 1;
                        state = if state < 7 { 9 } else { 11 };
                        continue;
                    }
                } else if guess.bit(from, &mut chances.old_second[state]) == 0 {
                    last = [last[1], last[0], last[2], last[3]];
                } else if guess.bit(from, &mut chances.old_third[state]) == 0 {
                    last = [last[2], last[0], last[1], last[3]];
                } else {
                    last = [last[3], last[0], last[1], last[2]];
                }
                long = chances.old_lengths.read(guess, from, side);
                state = if state < 7 { 8 } else { 11 };
            }
            let back = last[0] + 1;
            if back > at - floor {
                return damaged();
            }
            if back >= long {
                window.copy_within(at - back..at - back + long, at);
            } else {
                (at..at + long).for_each(|i| window[i] = window[i - back]);
            }
            at += long;
        }
        (self.at, self.state, self.last) = (at, state, last);
        // Reading ahead takes a few bytes more than there are, at most.
        if self.from.past > 8 { damaged() } else { Ok(()) }
    }
}

impl Read for Lzma {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        while self.given == self.at {
            if self.ended || self.left == 0 || out.is_empty() {
                return Ok(0);
            }
            self.more().map_err(|_| broken())?;
        }
        let n = out.len().min(self.at - self.given).min(self.left as usize);
        out[..n].copy_from_slice(&self.window[self.given..self.given + n]);
        self.given += n;
        self.left -= n as u64;
        if self.left == 0 {
            self.given = self.at;
        }
        Ok(n)
    }
}

// ---------- Apps are turned a little before they are packed ----------

enum Turn {
    Delta { far: usize, last: [u8; 256], at: usize },
    X86 { mask: u32, last: u32 },
    Ppc,
    Arm,
    Thumb,
    Arm64,
}

/// Places in an app are written as how far away they are. Turned into where they are, they repeat more often. This
/// turns them back.
struct Turned {
    from: Box<dyn Read + Send>,
    turn: Turn,
    held: Vec<u8>,
    /// Turned up to here, and given on up to there.
    good: usize,
    given: usize,
    /// How many bytes came before what is held.
    before: u32,
    ended: bool,
}

impl Turned {
    fn new(from: Box<dyn Read + Send>, turn: Turn) -> Turned {
        Turned { from, turn, held: Vec::new(), good: 0, given: 0, before: 0, ended: false }
    }
}

impl Read for Turned {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        while self.given == self.good {
            if self.ended {
                return Ok(0);
            }
            // What is not turned yet stays, because it needs what follows.
            self.held.drain(..self.good);
            self.before = self.before.wrapping_add(self.good as u32);
            let rest = self.held.len();
            self.held.resize(rest + (1 << 16), 0);
            let mut n = rest;
            while n < self.held.len() {
                let more = self.from.read(&mut self.held[n..])?;
                if more == 0 {
                    self.ended = true;
                    break;
                }
                n += more;
            }
            self.held.truncate(n);
            self.given = 0;
            self.good = self.turn.back(&mut self.held, self.before);
            if self.ended {
                self.good = n;
            }
        }
        let n = out.len().min(self.good - self.given);
        out[..n].copy_from_slice(&self.held[self.given..self.given + n]);
        self.given += n;
        Ok(n)
    }
}

impl Turn {
    /// Turns what is whole, and says how far that is.
    fn back(&mut self, data: &mut [u8], before: u32) -> usize {
        let whole = |data: &mut [u8], how: &dyn Fn(u32, &mut [u8; 4])| {
            for (n, four) in data.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                how(before.wrapping_add(n as u32 * 4), four);
            }
            data.len() / 4 * 4
        };
        match self {
            Turn::Delta { far, last, at } => {
                for b in data.iter_mut() {
                    *b = b.wrapping_add(last[*at]);
                    last[*at] = *b;
                    *at = (*at + 1) % *far;
                }
                data.len()
            }
            Turn::Ppc => whole(data, &|at, four| {
                let v = u32::from_be_bytes(*four);
                if v & 0xFC00_0003 == 0x4800_0001 {
                    *four = (0x4800_0001 | (v & 0x03FF_FFFC).wrapping_sub(at) & 0x03FF_FFFC).to_be_bytes();
                }
            }),
            Turn::Arm => whole(data, &|at, four| {
                if four[3] == 0xEB {
                    let v = (u32::from_le_bytes([four[0], four[1], four[2], 0]) << 2).wrapping_sub(at.wrapping_add(8)) >> 2;
                    four[..3].copy_from_slice(&v.to_le_bytes()[..3]);
                }
            }),
            Turn::Arm64 => whole(data, &|at, four| {
                let v = u32::from_le_bytes(*four);
                if v & 0xFC00_0000 == 0x9400_0000 {
                    *four = (v.wrapping_sub(at >> 2) & 0x03FF_FFFF | 0x9400_0000).to_le_bytes();
                    return;
                }
                let v = v.wrapping_sub(0x9000_0000);
                let flag = 1u32 << 20;
                if v & 0x9F00_0000 == 0 && v.wrapping_add(flag) & ((1 << 24) - (flag << 1)) == 0 {
                    let v = v.wrapping_add(flag);
                    let z = (v & 0xFFFF_FFE0 | v >> 26).wrapping_sub(at >> 9 & !7);
                    *four = (v & 0x1F | 0x9000_0000 | z << 26 | 0x00FF_FFE0 & (z & ((flag << 1) - 1)).wrapping_sub(flag)).to_le_bytes();
                }
            }),
            Turn::Thumb => {
                let mut i = 0;
                while i + 4 <= data.len() {
                    if data[i + 1] & 0xF8 == 0xF0 && data[i + 3] & 0xF8 == 0xF8 {
                        let v = (data[i + 1] as u32 & 7) << 19 | (data[i] as u32) << 11 | (data[i + 3] as u32 & 7) << 8 | data[i + 2] as u32;
                        let v = (v << 1).wrapping_sub(before.wrapping_add(i as u32 + 4)) >> 1;
                        data[i + 1] = 0xF0 | (v >> 19 & 7) as u8;
                        data[i] = (v >> 11) as u8;
                        data[i + 3] = 0xF8 | (v >> 8 & 7) as u8;
                        data[i + 2] = v as u8;
                        i += 2;
                    }
                    i += 2;
                }
                i.min(data.len())
            }
            Turn::X86 { mask, last } => {
                let edge = |b: u8| b == 0 || b == 0xFF;
                if data.len() < 5 {
                    return 0;
                }
                if before.wrapping_sub(*last) > 5 {
                    *last = before.wrapping_sub(5);
                }
                let mut i = 0;
                while i + 5 <= data.len() {
                    if data[i] & 0xFE != 0xE8 {
                        i += 1;
                        continue;
                    }
                    let here = before.wrapping_add(i as u32);
                    let far = here.wrapping_sub(*last);
                    *last = here;
                    if far > 5 {
                        *mask = 0;
                    } else {
                        (0..far).for_each(|_| *mask = (*mask & 0x77) << 1);
                    }
                    let b = data[i + 4];
                    if edge(b) && [true, true, true, false, true, false, false, false][(*mask >> 1 & 7) as usize] && *mask >> 1 < 0x10 {
                        let mut from = u32::from_le_bytes([data[i + 1], data[i + 2], data[i + 3], b]);
                        let mut to;
                        loop {
                            to = from.wrapping_sub(here.wrapping_add(5));
                            if *mask == 0 {
                                break;
                            }
                            let n = [0, 1, 2, 2, 3, 3, 3, 3][(*mask >> 1 & 7) as usize];
                            if !edge((to >> (24 - n * 8)) as u8) {
                                break;
                            }
                            from = to ^ (1u32 << (32 - n * 8)).wrapping_sub(1);
                        }
                        data[i + 1..i + 4].copy_from_slice(&to.to_le_bytes()[..3]);
                        data[i + 4] = if to >> 24 & 1 != 0 { 0xFF } else { 0 };
                        i += 5;
                        *mask = 0;
                    } else {
                        i += 1;
                        *mask |= if edge(b) { 0x11 } else { 1 };
                    }
                }
                i
            }
        }
    }
}

/// The stronger way for apps: where they jump to is kept in streams of its own.
struct Four {
    main: Bytes,
    calls: Bytes,
    jumps: Bytes,
    says: Bytes,
    guess: Guess,
    chances: [u16; 258],
    previous: u8,
    at: u32,
    /// The last bytes of a place that did not fit.
    waiting: Vec<u8>,
    started: bool,
}

impl Four {
    fn new([main, calls, jumps, says]: [Box<dyn Read + Send>; 4]) -> Four {
        Four { main: Bytes::new(main), calls: Bytes::new(calls), jumps: Bytes::new(jumps), says: Bytes::new(says), guess: Guess { range: 0, code: 0 }, chances: [HALF; 258], previous: 0, at: 0, waiting: Vec::new(), started: false }
    }
}

impl Read for Four {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if !std::mem::replace(&mut self.started, true) {
            self.guess.start(&mut self.says);
        }
        let mut n = 0;
        while n < out.len() {
            if !self.waiting.is_empty() {
                out[n] = self.waiting.remove(0);
                n += 1;
                continue;
            }
            let b = self.main.next();
            if self.main.past > 0 {
                break;
            }
            out[n] = b;
            n += 1;
            self.at = self.at.wrapping_add(1);
            let jumps = b & 0xFE == 0xE8 || self.previous == 0x0F && b & 0xF0 == 0x80;
            if jumps {
                let which = match b {
                    0xE8 => self.previous as usize,
                    0xE9 => 256,
                    _ => 257,
                };
                if self.guess.bit(&mut self.says, &mut self.chances[which]) == 1 {
                    let from = if b == 0xE8 { &mut self.calls } else { &mut self.jumps };
                    let to = (0..4).fold(0u32, |n, _| n << 8 | from.next() as u32);
                    if from.past > 0 {
                        break;
                    }
                    self.at = self.at.wrapping_add(4);
                    let four = to.wrapping_sub(self.at).to_le_bytes();
                    self.waiting.extend(four);
                    self.previous = four[3];
                    continue;
                }
            }
            self.previous = b;
        }
        Ok(n)
    }
}

// ---------- BZip2 ----------

struct Bzip {
    from: Bytes,
    held: u64,
    count: u32,
    size: usize,
    out: Vec<u8>,
    given: usize,
    ended: bool,
}

impl Bzip {
    fn new(from: Box<dyn Read + Send>) -> Bzip {
        Bzip { from: Bytes::new(from), held: 0, count: 0, size: 0, out: Vec::new(), given: 0, ended: false }
    }

    fn bits(&mut self, n: u32) -> u32 {
        while self.count < n {
            self.held = self.held << 8 | self.from.next() as u64;
            self.count += 8;
        }
        self.count -= n;
        (self.held >> self.count) as u32 & ((1u64 << n) - 1) as u32
    }

    fn block(&mut self) -> Result<(), Trouble> {
        self.out.clear();
        self.given = 0;
        if self.size == 0 {
            // A new one starts with BZh and how big its blocks are. Several may follow each other.
            self.count -= self.count % 8;
            let head = self.bits(24);
            if self.from.past > 0 {
                self.ended = true;
                return Ok(());
            }
            let size = self.bits(8).wrapping_sub(b'0' as u32);
            if head != 0x42_5A68 || !(1..=9).contains(&size) {
                return damaged();
            }
            self.size = size as usize * 100_000;
        }
        let kind = (self.bits(24) as u64) << 24 | self.bits(24) as u64;
        self.bits(32); // the file has a sum of its own
        if kind == 0x1772_4538_5090 {
            self.size = 0;
            return Ok(());
        }
        if kind != 0x3141_5926_5359 || self.bits(1) != 0 {
            return damaged();
        }
        let start = self.bits(24) as usize;
        let rows = self.bits(16);
        let mut used = Vec::new();
        for i in (0..16).filter(|i| rows & (0x8000 >> i) != 0) {
            let row = self.bits(16);
            used.extend((0..16).filter(|j| row & (0x8000 >> j) != 0).map(|j| (i * 16 + j) as u8));
        }
        let (groups, picks) = (self.bits(3) as usize, self.bits(15) as usize);
        if used.is_empty() || !(2..=6).contains(&groups) || picks == 0 {
            return damaged();
        }
        let mut order: Vec<u8> = (0..groups as u8).collect();
        let mut which = Vec::with_capacity(picks);
        for _ in 0..picks {
            let mut n = 0;
            while self.bits(1) == 1 {
                n += 1;
                if n >= groups {
                    return damaged();
                }
            }
            order[..=n].rotate_right(1);
            which.push(order[0] as usize);
        }
        let signs = used.len() + 2;
        // For each group: how many codes there are of each length, and what they mean in order.
        let mut codes: Vec<([usize; 21], Vec<u16>)> = Vec::new();
        for _ in 0..groups {
            let mut long = self.bits(5) as i32;
            let mut lengths = Vec::with_capacity(signs);
            for _ in 0..signs {
                loop {
                    if !(1..=20).contains(&long) {
                        return damaged();
                    }
                    if self.bits(1) == 0 {
                        break;
                    }
                    long += if self.bits(1) == 0 { 1 } else { -1 };
                }
                lengths.push(long as usize);
            }
            let mut counts = [0; 21];
            lengths.iter().for_each(|&l| counts[l] += 1);
            let mut means: Vec<u16> = (0..signs as u16).collect();
            means.sort_by_key(|&m| lengths[m as usize]);
            codes.push((counts, means));
        }
        let mut places = [0usize; 256];
        let mut block: Vec<u32> = Vec::with_capacity(self.size);
        let (mut run, mut weight) = (0usize, 1usize);
        let mut n = 0;
        loop {
            let (counts, means) = &codes[*which.get(n / 50).ok_or(Trouble::Damaged)?];
            n += 1;
            let (mut code, mut first, mut at, mut sign) = (0usize, 0usize, 0usize, None);
            for &count in &counts[1..] {
                code = code << 1 | {
                    if self.count == 0 {
                        self.held = self.from.next() as u64;
                        self.count = 8;
                    }
                    self.count -= 1;
                    (self.held >> self.count) as usize & 1
                };
                first <<= 1;
                if code < first + count {
                    sign = means.get(at + code - first);
                    break;
                }
                first += count;
                at += count;
            }
            let sign = *sign.ok_or(Trouble::Damaged)? as usize;
            if sign < 2 {
                run += weight << sign;
                weight <<= 1;
                if run > self.size {
                    return damaged();
                }
                continue;
            }
            if run > 0 {
                if block.len() + run > self.size {
                    return damaged();
                }
                let b = used[0];
                places[b as usize] += run;
                block.extend(std::iter::repeat_n(b as u32, run));
                (run, weight) = (0, 1);
            }
            if sign == signs - 1 {
                break;
            }
            if block.len() >= self.size || self.from.past > 8 {
                return damaged();
            }
            used[..sign].rotate_right(1);
            places[used[0] as usize] += 1;
            block.push(used[0] as u32);
        }
        if start >= block.len() {
            return damaged();
        }
        // The letters were sorted by what follows them. This puts them back in a row.
        let mut sum = 0;
        for place in &mut places {
            (*place, sum) = (sum, sum + *place);
        }
        for i in 0..block.len() {
            let b = (block[i] & 255) as usize;
            block[places[b]] |= (i as u32) << 8;
            places[b] += 1;
        }
        let mut at = block[start] >> 8;
        let (mut same, mut before) = (0, None);
        for _ in 0..block.len() {
            let one = block[at as usize];
            at = one >> 8;
            let b = one as u8;
            if same == 4 {
                self.out.extend(std::iter::repeat_n(before.unwrap_or(0), b as usize));
                (same, before) = (0, None);
                continue;
            }
            same = if before == Some(b) { same + 1 } else { 1 };
            before = Some(b);
            self.out.push(b);
        }
        Ok(())
    }
}

impl Read for Bzip {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        while self.given == self.out.len() {
            if self.ended || self.from.past > 64 {
                return Ok(0);
            }
            self.block().map_err(|_| broken())?;
        }
        let n = out.len().min(self.out.len() - self.given);
        out[..n].copy_from_slice(&self.out[self.given..self.given + n]);
        self.given += n;
        Ok(n)
    }
}
