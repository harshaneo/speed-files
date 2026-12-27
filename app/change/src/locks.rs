//! Locks files with a password: into one 7z file, or into a vault, where each file is a small 7z file of its own. The
//! encryption is the one in Windows, and the form is the usual one, so 7-Zip and others open them with the password too.
//!
//! What was locked is read back and compared before any old file may go away.

use crate::zips::{PIECE, Piece, half_way, name_it, put, reason};
use crate::{Done, HELPERS, Kind, Path, Progress, Rules, Seen, Step, Thing, Trouble, Why, beside, deflate, delete, file, is_in, join, list, long, name_of, names, number, patiently, put_down, remove_copied, remove_tree, seen, side_by_side, why, win};
use speed_base::lock::{self, Password};
use speed_base::packs::{Pack, Taker};
use speed_base::windows::{Aes, random};
use speed_base::zip::{self, Packed, Sum};
use std::collections::{BTreeMap, VecDeque};
use std::fs::{self, File};
use std::io::{BufWriter, Read, Seek, SeekFrom, Write};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex};

/// What happens to the files that were locked, once that is done and right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Old {
    Stay,
    Bin,
    /// They cannot come back out of the recycle bin. The person asked for that.
    Gone,
}

/// One file or folder on its way in, and what the list needs to know of it.
struct Row<'a> {
    from: Path,
    thing: &'a Thing,
    /// With / between its parts.
    name: Vec<u16>,
    time: u64,
    size: u64,
    sum: u32,
    start: [u8; 16],
    /// How big it is packed, and whether it is not packed at all, because that would not make it smaller.
    small: u64,
    plain: bool,
    seen: Option<Seen>,
}

impl<'a> Row<'a> {
    fn new(from: Path, thing: &'a Thing, name: &[u16]) -> Row<'a> {
        let name = name.iter().map(|&c| if c == 92 { 47 } else { c }).collect();
        Row { from, thing, name, time: 0, size: 0, sum: 0, start: [0; 16], small: 0, plain: false, seen: None }
    }

    fn folder(&self) -> bool {
        self.thing.kind == Kind::Folder
    }
}

/// Locks what goes through, block by block.
struct Sealer {
    aes: Aes,
    rest: Vec<u8>,
}

impl Sealer {
    fn new(key: &[u8; 32], start: &[u8; 16]) -> Result<Sealer, Why> {
        Ok(Sealer { aes: Aes::new(key, start).ok_or(Why::NoLock)?, rest: Vec::new() })
    }

    /// Gives back what is ready. The last piece is filled up with zeros.
    fn turn(&mut self, bytes: &[u8], last: bool) -> Result<Vec<u8>, Why> {
        let mut all = std::mem::take(&mut self.rest);
        all.extend_from_slice(bytes);
        if last {
            all.resize(all.len().next_multiple_of(16), 0);
        }
        self.rest = all.split_off(all.len() / 16 * 16);
        if self.aes.turn(&mut all, true) { Ok(all) } else { Err(Why::NoLock) }
    }
}

/// Numbers as they stand in a 7z file: small ones take less room.
fn n(out: &mut Vec<u8>, number: u64) {
    let more = (0..8).find(|&k| number < 1 << (7 * (k + 1))).unwrap_or(8);
    let high = if more == 8 { 0 } else { (number >> (8 * more)) as u8 };
    out.push(!(0xFFu16 >> more) as u8 | high);
    out.extend(&number.to_le_bytes()[..more]);
}

/// How a piece was made: locked, and packed before that.
fn piece(out: &mut Vec<u8>, salt: &[u8; 16], start: &[u8; 16], plain: bool) {
    let about = lock::say_about(salt, start);
    out.push(if plain { 1 } else { 2 });
    out.extend([0x24, 6, 0xF1, 7, 1, about.len() as u8]);
    out.extend(about);
    if !plain {
        out.extend([3, 4, 1, 8, 1, 0]);
    }
}

fn bits(out: &mut Vec<u8>, all: impl Iterator<Item = bool>) {
    let all: Vec<bool> = all.collect();
    out.extend(all.chunks(8).map(|eight| eight.iter().enumerate().fold(0, |b, (i, &on)| b | (on as u8) << (7 - i))));
}

fn sum_of(bytes: &[u8]) -> u32 {
    let mut sum = Sum::default();
    sum.add(bytes);
    sum.end()
}

/// Writes a locked 7z file. With `wait`, it is on the drive when this comes back.
fn write(rows: &mut [Row], half: &Path, password: &Password, salt: &[u8; 16], threads: usize, wait: bool, progress: &Progress) -> Result<(), Why> {
    let said = |e: std::io::Error| why(number(&e));
    let key = password.key(lock::TIMES, salt).map_err(|_| Why::NoLock)?;
    let mut to = BufWriter::with_capacity(PIECE, File::options().write(true).create_new(true).open(file(half)).map_err(said)?);
    to.write_all(&[0; 32]).map_err(said)?;
    let mut pieces: Vec<Piece> = Vec::new();
    let mut sealer: Option<Sealer> = None;
    // Packing takes the time, so it goes side by side. Locking has to go in order, and is quick.
    let mut flush = |pieces: &mut Vec<Piece>, rows: &mut [Row], to: &mut BufWriter<File>| -> Result<(), Why> {
        let todo = Mutex::new((0..pieces.len()).collect::<VecDeque<_>>());
        let packed: Vec<Mutex<Vec<u8>>> = pieces.iter().map(|_| Mutex::default()).collect();
        let help = || {
            while let Some(i) = { todo.lock().unwrap().pop_front() } {
                if pieces[i].first || !rows[pieces[i].of].plain {
                    *packed[i].lock().unwrap() = deflate::pack(&pieces[i].data, pieces[i].last);
                }
            }
        };
        if pieces.len() > 1 && threads > 1 { std::thread::scope(|s| (0..threads.min(pieces.len())).for_each(|_| drop(s.spawn(help)))) } else { help() }
        for (piece, packed) in pieces.iter().zip(packed) {
            let (packed, row) = (packed.into_inner().unwrap(), &mut rows[piece.of]);
            if piece.first {
                row.plain = packed.len() as u64 * 100 > piece.data.len() as u64 * 97;
                row.start = random().ok_or(Why::NoLock)?;
                sealer = Some(Sealer::new(&key, &row.start)?);
            }
            let bytes = if row.plain { &piece.data } else { &packed };
            row.small += bytes.len() as u64;
            to.write_all(&sealer.as_mut().ok_or(Why::NoLock)?.turn(bytes, piece.last)?).map_err(said)?;
        }
        pieces.clear();
        if progress.goes_on() { Ok(()) } else { Err(Why::Stopped) }
    };
    for of in 0..rows.len() {
        if rows[of].folder() {
            rows[of].time = fs::symlink_metadata(file(&rows[of].from)).map_or(0, |m| std::os::windows::fs::MetadataExt::last_write_time(&m));
            continue;
        }
        let path = rows[of].from.clone();
        progress.begin(&path);
        let (before, _) = seen(&path)?;
        let from = File::open(file(&path)).map_err(said)?;
        let mut sum = Sum::default();
        let read = || -> Result<Vec<u8>, Why> {
            let mut data = Vec::with_capacity(before.0.min(PIECE as u64) as usize + 1);
            (&from).take(PIECE as u64).read_to_end(&mut data).map_err(said)?;
            progress.done.fetch_add(data.len().div_ceil(2) as u64, Relaxed); // reading it back is the other half
            Ok(data)
        };
        let (mut data, mut first) = (read()?, true);
        while !data.is_empty() {
            sum.add(&data);
            rows[of].size += data.len() as u64;
            // One piece is read ahead, to know which one is the last.
            let next = if data.len() < PIECE { Vec::new() } else { read()? };
            pieces.push(Piece { of, first, last: next.is_empty(), data });
            (data, first) = (next, false);
            if pieces.len() >= threads * 2 {
                flush(&mut pieces, rows, &mut to)?;
            }
        }
        drop(from);
        // Nobody may have written to it meanwhile, or half of it would be old and half new.
        if rows[of].size != before.0 || seen(&path)?.0 != before {
            return Err(Why::Changed);
        }
        let row = &mut rows[of];
        (row.time, row.sum, row.seen) = (before.1, sum.end(), Some(before));
    }
    flush(&mut pieces, rows, &mut to)?;
    let end = to.stream_position().map_err(said)?;

    // The list with the names, which is locked as well.
    let list = list_of(rows, salt);
    let packed: Vec<u8> = list.chunks(PIECE).enumerate().flat_map(|(i, c)| deflate::pack(c, (i + 1) * PIECE >= list.len())).collect();
    let start = random().ok_or(Why::NoLock)?;
    let locked = Sealer::new(&key, &start)?.turn(&packed, true)?;
    to.write_all(&locked).map_err(said)?;
    // What is needed to open the list. This part can be read by everybody, and says nothing else.
    let mut open = vec![0x17, 6];
    n(&mut open, end - 32);
    open.extend([1, 9]);
    n(&mut open, locked.len() as u64);
    open.extend([0, 7, 0xB, 1, 0]);
    piece(&mut open, salt, &start, false);
    open.push(0xC);
    n(&mut open, packed.len() as u64);
    n(&mut open, list.len() as u64);
    open.extend([0xA, 1]);
    open.extend(sum_of(&list).to_le_bytes());
    open.extend([0, 0]);
    to.write_all(&open).map_err(said)?;
    let mut where_it_is = Vec::new();
    put(&mut where_it_is, &[(end - 32 + locked.len() as u64, 8), (open.len() as u64, 8), (sum_of(&open) as u64, 4)]);
    to.seek(SeekFrom::Start(0)).map_err(said)?;
    to.write_all(&[b"7z\xBC\xAF\x27\x1C\0\x04", &sum_of(&where_it_is).to_le_bytes()[..], &where_it_is].concat()).map_err(said)?;
    let whole = to.into_inner().map_err(|e| said(e.into_error()))?;
    if !wait && win::hand_over(&whole) { Ok(()) } else { whole.sync_all().map_err(said) }
}

/// Everything about the files: where they are, how they were made, and what they are called.
fn list_of(rows: &[Row], salt: &[u8; 16]) -> Vec<u8> {
    let full: Vec<&Row> = rows.iter().filter(|r| r.size > 0).collect();
    let mut out = vec![1];
    if !full.is_empty() {
        out.extend([4, 6, 0]);
        n(&mut out, full.len() as u64);
        out.push(9);
        full.iter().for_each(|r| n(&mut out, r.small.next_multiple_of(16)));
        out.extend([0, 7, 0xB]);
        n(&mut out, full.len() as u64);
        out.push(0);
        full.iter().for_each(|r| piece(&mut out, salt, &r.start, r.plain));
        out.push(0xC);
        for r in &full {
            n(&mut out, r.small);
            if !r.plain {
                n(&mut out, r.size);
            }
        }
        out.extend([0, 8, 0xA, 1]);
        full.iter().for_each(|r| out.extend(r.sum.to_le_bytes()));
        out.extend([0, 0]);
    }
    out.push(5);
    n(&mut out, rows.len() as u64);
    let mut part = |kind: u8, about: Vec<u8>| {
        out.push(kind);
        n(&mut out, about.len() as u64);
        out.extend(about);
    };
    if full.len() < rows.len() {
        let mut empty = Vec::new();
        bits(&mut empty, rows.iter().map(|r| r.size == 0));
        part(0xE, empty);
        let mut files = Vec::new();
        bits(&mut files, rows.iter().filter(|r| r.size == 0).map(|r| !r.folder()));
        part(0xF, files);
    }
    part(0x11, [0].into_iter().chain(rows.iter().flat_map(|r| r.name.iter().chain(&[0]).flat_map(|c| c.to_le_bytes()))).collect());
    part(0x14, [1, 0].into_iter().chain(rows.iter().flat_map(|r| r.time.to_le_bytes())).collect());
    part(0x15, [1, 0].into_iter().chain(rows.iter().flat_map(|r| (r.thing.attributes & 0x37).to_le_bytes())).collect());
    out.extend([0, 0]);
    out
}

/// Reads a locked file from the start to the end, and only looks whether all of it is right.
struct Check<'a>(&'a Progress);

impl Taker for Check<'_> {
    fn start(&mut self, _: &Packed) -> Result<(), zip::Trouble> {
        Ok(())
    }
    fn bytes(&mut self, bytes: &[u8]) -> Result<(), zip::Trouble> {
        self.0.done.fetch_add(bytes.len() as u64 / 2, Relaxed);
        if self.0.goes_on() { Ok(()) } else { Err(zip::Trouble::Stopped) }
    }
    fn end(&mut self) -> Result<(), zip::Trouble> {
        Ok(())
    }
}

fn read_back(half: &Path, rows: &[Row], password: &Arc<Password>, threads: usize, progress: &Progress) -> Result<(), Why> {
    let pack = Pack::open_with(&file(half), Some(password.clone())).map_err(reason)?;
    // The same things in the same order, or the list is not what it should be.
    let same = pack.odd == 0 && pack.all.len() == rows.len() && pack.all.iter().zip(rows).all(|(p, r)| p.size == r.size && p.folder == r.folder() && p.time == r.time);
    if !same {
        return Err(Why::Damaged);
    }
    let mut lots: BTreeMap<usize, Vec<&Packed>> = BTreeMap::new();
    pack.all.iter().filter(|p| !p.folder && p.size > 0).for_each(|p| lots.entry(p.lot).or_default().push(p));
    let (todo, trouble) = (Mutex::new(lots), Mutex::new(None));
    let help = || {
        while trouble.lock().unwrap().is_none() {
            let Some((lot, things)) = ({ todo.lock().unwrap().pop_first() }) else { break };
            if let Err(e) = pack.take(lot, &things, &mut Check(progress)) {
                trouble.lock().unwrap().get_or_insert(reason(e));
            }
        }
    };
    if threads > 1 { std::thread::scope(|s| (0..threads).for_each(|_| drop(s.spawn(help)))) } else { help() }
    trouble.into_inner().unwrap().map_or(Ok(()), Err)
}

/// Something that was picked, all that is in it, and what each file was like when it was locked.
struct Picked {
    path: Path,
    things: Vec<Thing>,
    copied: Vec<Option<Seen>>,
}

impl Picked {
    fn new(path: &Path, progress: &Progress) -> Result<Picked, Why> {
        let things = list(path, progress)?;
        Ok(Picked { path: path.clone(), copied: vec![None; things.len()], things })
    }

    /// Links only make sense where they are, so they do not go along.
    fn rows(&self, name: &[u16]) -> Vec<(usize, Row<'_>)> {
        self.things.iter().enumerate().filter(|(_, t)| matches!(t.kind, Kind::Folder | Kind::File)).map(|(i, t)| (i, Row::new(beside(&self.path, &t.way), t, &beside(name, &t.way)))).collect()
    }

    /// Whether the old one is still just what was locked, with nothing in it that was left out.
    fn is_whole(&self, progress: &Progress) -> bool {
        let same = |(t, was): (&Thing, &Option<Seen>)| match t.kind {
            Kind::Folder => true,
            Kind::File => was.is_some_and(|was| seen(&beside(&self.path, &t.way)).is_ok_and(|now| now.0 == was)),
            _ => false,
        };
        self.things.iter().zip(&self.copied).all(same) && list(&self.path, progress).is_ok_and(|now| now.len() == self.things.len())
    }
}

/// Takes the old ones away, if that was wanted. What is not just as it was locked stays.
fn away(picked: &[Picked], old: Old, rules: &Rules, done: &mut Done) {
    // It is too late to stop here: what is locked is locked, and only half of the old ones would be gone.
    let quiet = Progress::default();
    for p in picked {
        let good = old == Old::Stay
            || rules.allow(&p.path).is_ok()
                && p.is_whole(&quiet)
                && match old {
                    Old::Gone => {
                        let gone = remove_copied(&p.path, &p.things, &p.copied).is_ok();
                        done.count += gone as usize;
                        gone
                    }
                    _ => {
                        let mut binned = Done::default();
                        delete(std::slice::from_ref(&p.path), rules, &quiet, &mut binned);
                        done.steps.append(&mut binned.steps);
                        binned.troubles.is_empty()
                    }
                };
        if !good {
            done.troubles.push(Trouble { path: p.path.clone(), why: Why::OldOneStays });
        }
    }
}

/// All that was picked, or nothing at all if one of them cannot be read.
fn look(what: &[Path], into: &Path, progress: &Progress) -> Result<Vec<Picked>, (Path, Why)> {
    let picked = what.iter().map(|path| Picked::new(path, progress).map_err(|why| (path.clone(), why))).collect::<Result<Vec<_>, _>>()?;
    let total: u64 = picked.iter().flat_map(|p| &p.things).map(|t| t.size).sum();
    progress.total.store(total, Relaxed);
    progress.all.store(crate::files_in(picked.iter().flat_map(|p| &p.things)), Relaxed);
    match win::room(&long(into)) {
        Some(free) if free < total => Err((into.clone(), Why::NoRoom(total, free))),
        _ => Ok(picked),
    }
}

/// Two things from different folders may have the same name. The next one gets a number, like everywhere.
fn own_name(path: &[u16], taken: &mut Vec<Vec<u16>>) -> Vec<u16> {
    let name = (1..).map(|n| names::numbered(name_of(path), false, n)).find(|n| !taken.iter().any(|t| win::same(t, n))).unwrap_or_default();
    taken.push(name.clone());
    name
}

/// Everything into one locked file.
#[allow(clippy::too_many_arguments)]
pub fn lock(what: &[Path], into: &Path, name: &[u16], password: &Arc<Password>, old: Old, rules: &Rules, progress: &Progress, done: &mut Done) {
    let mut picked = match look(what, into, progress) {
        Ok(picked) => picked,
        Err((_, Why::Stopped)) => return done.stopped = true,
        Err((path, why)) => return done.troubles.push(Trouble { path, why }),
    };
    let mut taken = Vec::new();
    let (mut from, mut rows): (Vec<(usize, usize)>, Vec<Row>) = (Vec::new(), Vec::new());
    for (p, one) in picked.iter().enumerate() {
        for (i, row) in one.rows(&own_name(&one.path, &mut taken)) {
            from.push((p, i));
            rows.push(row);
        }
    }
    let half = half_way(into, name, &[]);
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get());
    let made = random().ok_or(Why::NoLock).and_then(|salt| write(&mut rows, &half, password, &salt, threads, true, progress)).and_then(|()| read_back(&half, &rows, password, threads.min(HELPERS), progress));
    if let Err(Why::InUse | Why::NotAllowed | Why::NotHere | Why::Changed) = made {
        progress.stuck_at(&join(into, name), progress.now.lock().unwrap().clone());
    }
    let copied: Vec<Option<Seen>> = rows.iter().map(|r| r.seen).collect();
    drop(rows);
    for ((p, i), copied) in from.into_iter().zip(copied) {
        picked[p].copied[i] = copied;
    }
    match name_it(&half, into, name, false, made, done) {
        Ok(()) => {
            let steps = done.steps.len();
            away(&picked, old, rules, done);
            if old == Old::Gone && done.count > 0 {
                // Undoing it would take the only one away.
                done.steps.truncate(steps - 1);
            }
        }
        Err(Why::Stopped) => done.stopped = true,
        Err(why) => done.troubles.push(Trouble { path: join(into, name), why }),
    }
}

// ---------- Vaults ----------

const README: &str = "This folder is a vault, made with Speed Files.\r\n\r\nEach .7z file in it is one of your files, locked with your password. Their real names are locked too.\r\nPlease change nothing in here by hand. The whole folder can be copied, moved and backed up like any other.\r\n\r\nWithout Speed Files, the free app 7-Zip opens each of them with the same password.\r\n\r\nWithout the password nobody can open them, not even the people who made Speed Files.\r\nA forgotten password cannot be brought back.\r\n";

/// A new vault with nothing in it. It gets its name last, when it is whole.
pub fn new_vault(into: &Path, name: &[u16], password: &Arc<Password>, done: &mut Done) -> Result<Path, Why> {
    let half = half_way(into, name, &[]);
    let make = || {
        fs::create_dir(file(&half)).map_err(|e| why(number(&e)))?;
        let thing = Thing { way: Path::new(), kind: Kind::Folder, size: 0, attributes: 0x10 };
        let start = join(&half, &lock::START.encode_utf16().collect::<Vec<_>>());
        let mut rows = [Row::new(half.clone(), &thing, &"vault".encode_utf16().collect::<Vec<_>>())];
        let quiet = Progress::default();
        write(&mut rows, &start, password, &salt_of(password)?, 1, true, &quiet)?;
        read_back(&start, &rows, password, 1, &quiet)?;
        fs::write(file(&join(&half, &"read me.txt".encode_utf16().collect::<Vec<_>>())), README).map_err(|e| why(number(&e)))
    };
    let made = make();
    let steps = done.steps.len();
    name_it(&half, into, name, true, made, done)?;
    // Undoing the first thing that was put in must not take away what came later.
    match done.steps.drain(steps..).next() {
        Some(Step::Copied { to }) => Ok(to),
        _ => Err(Why::NoPlace),
    }
}

/// All files of a vault have the same, so the slow part is only done once for all of them.
fn salt_of(password: &Password) -> Result<[u8; 16], Why> {
    password.salt().or_else(random).ok_or(Why::NoLock)
}

/// Puts things into a vault, at this place in it. `password` is known to be the right one.
#[allow(clippy::too_many_arguments)]
#[allow(clippy::too_many_arguments)]
pub fn keep(what: &[Path], vault: &Path, at: &[String], password: &Arc<Password>, old: Old, over: bool, rules: &Rules, progress: &Progress, done: &mut Done) {
    let blame = |why: Why| Trouble { path: vault.clone(), why };
    let pack = match lock::is_vault_at(&file(vault)).then(|| Pack::open_with(&file(vault), Some(password.clone()))) {
        Some(Ok(pack)) => pack,
        Some(Err(trouble)) => return done.troubles.push(blame(reason(trouble))),
        None => return done.troubles.push(blame(Why::NoPlace)),
    };
    let what: Vec<Path> = what
        .iter()
        .filter(|path| {
            let inside = is_in(vault, path) || is_in(path, vault);
            if inside {
                done.troubles.push(Trouble { path: path.to_vec(), why: Why::InsideItself });
            }
            !inside
        })
        .cloned()
        .collect();
    let mut picked = match look(&what, vault, progress) {
        Ok(picked) => picked,
        Err((_, Why::Stopped)) => return done.stopped = true,
        Err((path, why)) => return done.troubles.push(Trouble { path, why }),
    };
    let salt = match salt_of(password) {
        Ok(salt) => salt,
        Err(why) => return done.troubles.push(blame(why)),
    };
    let mut taken: Vec<Vec<u16>> = pack.all.iter().filter(|p| p.path.len() > at.len() && p.path.starts_with(at)).map(|p| p.path[at.len()].encode_utf16().collect()).collect();
    taken.sort_unstable();
    taken.dedup();
    // The locked files of the old ones, if these take their places. Not one that holds more than that.
    let over = over && crate::has_bin(vault);
    let first: Vec<Option<Path>> = picked.iter().map(|one| {
        let name = name_of(&one.path);
        let is = |p: &&Packed| p.path.len() == at.len() + 1 && p.path.starts_with(at) && win::same(&p.path[at.len()].encode_utf16().collect::<Vec<_>>(), name);
        let old = pack.all.iter().find(is).filter(|p| over && !p.folder && !one.things.iter().any(|t| t.kind == Kind::Folder))?;
        let holder = pack.file_of(old)?;
        (pack.all.iter().filter(|p| pack.file_of(p) == Some(holder)).count() == 1).then(|| {
            taken.retain(|t| !win::same(t, name));
            join(vault, &holder.file_name().unwrap_or_default().to_string_lossy().encode_utf16().collect::<Vec<_>>())
        })
    }).collect();
    // One locked file for each. A folder needs one only if there is nothing in it.
    let mut todo: Vec<(usize, usize, Row)> = Vec::new();
    for (p, one) in picked.iter().enumerate() {
        let name = own_name(&one.path, &mut taken);
        done.numbered += (name != name_of(&one.path)) as usize;
        let inner = at.iter().flat_map(|part| part.encode_utf16().chain([92])).chain(name).collect::<Vec<_>>();
        let rows = one.rows(&inner);
        let full: std::collections::HashSet<Path> = one.things.iter().filter_map(|t| crate::parent(&beside(&one.path, &t.way)).map(<[u16]>::to_vec)).collect();
        todo.extend(rows.into_iter().filter(|(_, r)| !r.folder() || !full.contains(&r.from)).map(|(i, r)| (p, i, r)));
    }
    let sizes: Vec<(usize, u64)> = todo.iter().enumerate().map(|(n, t)| (n, t.2.thing.size)).collect();
    let rows: Vec<Mutex<(usize, usize, Row, Option<Path>, Option<Why>)>> = todo.into_iter().map(|(p, i, r)| Mutex::new((p, i, r, None, None))).collect();
    let all_threads = std::thread::available_parallelism().map_or(2, |n| n.get());
    side_by_side(sizes.into_iter(), |n| {
        let mut one = rows[n].lock().unwrap();
        let threads = if one.2.thing.size > 4 * PIECE as u64 { all_threads } else { 1 };
        let made = if progress.goes_on() { one_in(&mut one.2, vault, password, &salt, threads, progress) } else { Err(Why::Stopped) };
        match made {
            Ok(to) => one.3 = Some(to),
            Err(why) => one.4 = Some(why),
        }
        progress.files.fetch_add(1, Relaxed);
        !progress.stop.load(Relaxed)
    });
    // Of what was picked, either all is in the vault or nothing.
    let mut into: Vec<(Vec<Path>, bool, Option<Why>)> = picked.iter().map(|_| (Vec::new(), true, None)).collect();
    let mut seens: Vec<(usize, usize, Option<Seen>)> = Vec::new();
    for row in rows {
        let (p, i, row, to, why) = row.into_inner().unwrap();
        into[p].1 &= to.is_some();
        into[p].0.extend(to);
        into[p].2 = into[p].2.or(why.inspect(|&why| {
            if why != Why::Stopped {
                progress.stuck_at(&picked[p].path, row.from.clone());
            }
        }));
        seens.push((p, i, row.seen));
    }
    for (p, i, seen) in seens {
        picked[p].copied[i] = seen;
    }
    // Everything has to be on the drive before the first old one goes.
    let safe = into.iter().filter(|i| i.1).flat_map(|i| i.0.last()).chain(into.iter().flat_map(|i| &i.0).rev().take(HELPERS)).all(|last| put_down(last, true).is_ok());
    let mut good = Vec::new();
    for ((one, (made, whole, trouble)), first) in picked.into_iter().zip(into).zip(first) {
        if whole {
            if let Some(first) = first.filter(|_| safe) {
                let mut binned = Done::default();
                delete(&[first], rules, &Progress::default(), &mut binned);
                done.over += binned.troubles.is_empty() as usize;
            }
            // What the old ones went to is only one step back as long as they can come back too.
            if old != Old::Gone {
                done.steps.extend(made.into_iter().map(|to| Step::Copied { to }));
            }
            done.kept.push(one.path.clone());
            good.push(one);
            continue;
        }
        for to in &made {
            let _ = remove_tree(to);
        }
        match trouble {
            Some(Why::Stopped) | None => done.stopped = true,
            Some(why) => done.troubles.push(Trouble { path: one.path, why }),
        }
    }
    away(&good, if safe { old } else { Old::Stay }, rules, done);
    if !safe && old != Old::Stay {
        done.troubles.extend(good.iter().map(|p| Trouble { path: p.path.clone(), why: Why::OldOneStays }));
    }
}

/// One file into the vault, under a name that says nothing.
fn one_in(row: &mut Row, vault: &Path, password: &Arc<Password>, salt: &[u8; 16], threads: usize, progress: &Progress) -> Result<Path, Why> {
    loop {
        let name: Vec<u16> = format!("{:016x}.7z", u64::from_le_bytes(random().ok_or(Why::NoLock)?)).encode_utf16().collect();
        let (to, half) = (join(vault, &name), join(vault, &names::unfinished(&name, 1)));
        if fs::symlink_metadata(file(&to)).is_ok() || fs::symlink_metadata(file(&half)).is_ok() {
            continue;
        }
        let row = std::slice::from_mut(row);
        let made = write(row, &half, password, salt, threads, false, progress).and_then(|()| read_back(&half, row, password, 1, progress)).and_then(|()| patiently(|| win::rename(&long(&half), &long(&to))).map_err(why));
        if made.is_err() {
            let _ = fs::remove_file(file(&half)); // ours, and not whole
        }
        return made.map(|()| to);
    }
}
