//! Makes zips and takes things out of them, by the same rules as every other copy: nothing is replaced, and nothing has
//! its real name before it is whole.

use crate::{Done, HELPERS, Kind, NameTrouble, Path, Progress, Step, Thing, Trouble, Why, beside, deflate, file, join, kind as kind_of, list, long, name_of, names, number, patiently, remove_tree, set_dates, trouble_with_name, why, win, with_free_name};
use speed_base::windows::local;
use speed_base::zip::{self, Packed, Sum, Zip};
use std::collections::VecDeque;
use std::fs::{self, File};
use std::io::{BufWriter, Read, Seek, SeekFrom, Write};
use std::sync::Mutex;
use std::sync::atomic::Ordering::Relaxed;

/// Pieces of this size are packed at the same time, each on its own thread.
const PIECE: usize = 1 << 20;
const BIG: u64 = 0xFFFF_FFFF;

/// A name that is ours alone until the thing is whole.
fn half_way(into: &Path, name: &[u16]) -> Path {
    (1..).map(|n| join(into, &names::unfinished(name, n))).find(|half| fs::symlink_metadata(file(half)).is_err()).unwrap_or_default()
}

/// Gives what is whole its real name, or takes it away again if it did not become whole.
fn name_it(half: &Path, into: &Path, name: &[u16], folder: bool, made: Result<(), Why>, done: &mut Done) -> Result<(), Why> {
    let named = made.and_then(|()| with_free_name(into, name, folder, |to| patiently(|| win::rename(&long(half), &long(to)))));
    match named {
        Ok((to, numbered)) => {
            done.note(numbered, &to, join(into, name));
            done.steps.push(Step::Copied { to });
            Ok(())
        }
        Err(why) => {
            if fs::symlink_metadata(file(half)).is_ok() {
                let _ = remove_tree(half);
            }
            Err(why)
        }
    }
}

// ---------- Packing ----------

/// One file or folder in the zip, as the list at its end needs it.
struct Line {
    name: Vec<u8>,
    folder: bool,
    attributes: u32,
    time: u64,
    sum: u32,
    small: u64,
    size: u64,
    at: u64,
}

pub fn pack(what: &[Path], into: &Path, name: &[u16], progress: &Progress, done: &mut Done) -> Result<(), Why> {
    let mut all: Vec<(Path, Thing, Vec<u8>)> = Vec::new();
    let mut tops: Vec<Vec<u16>> = Vec::new();
    for path in what {
        // Two things from different folders may have the same name.
        let own = (1..).map(|n| names::numbered(name_of(path), false, n)).find(|n| !tops.iter().any(|t| win::same(t, n))).unwrap_or_default();
        for thing in list(path, progress)? {
            // A link only makes sense on the PC it is on.
            if matches!(thing.kind, Kind::Folder | Kind::File) {
                let mut inner = String::from_utf16_lossy(&beside(&own, &thing.way)).replace('\\', "/");
                if thing.kind == Kind::Folder {
                    inner.push('/');
                }
                all.push((beside(path, &thing.way), thing, inner.into_bytes()));
            }
        }
        tops.push(own);
    }
    progress.total.store(all.iter().map(|a| a.1.size).sum(), Relaxed);
    let half = half_way(into, name);
    let made = write(&all, &half, progress);
    name_it(&half, into, name, false, made, done)
}

/// A piece of a file on its way into the zip.
struct Piece {
    /// Which file, and whether the piece starts and ends it.
    of: usize,
    first: bool,
    last: bool,
    data: Vec<u8>,
}

fn write(all: &[(Path, Thing, Vec<u8>)], half: &Path, progress: &Progress) -> Result<(), Why> {
    let said = |e: std::io::Error| why(number(&e));
    let mut to = BufWriter::with_capacity(PIECE, File::options().write(true).create_new(true).open(file(half)).map_err(said)?);
    let mut lines: Vec<Line> = Vec::with_capacity(all.len());
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get());
    let mut at = 0u64;
    let mut pieces: Vec<Piece> = Vec::new();
    // Hands the pieces out, and writes what comes back in the same order.
    let mut flush = |pieces: &mut Vec<Piece>, lines: &mut Vec<Line>| -> Result<(), Why> {
        let todo = Mutex::new((0..pieces.len()).collect::<VecDeque<_>>());
        let packed: Vec<Mutex<Vec<u8>>> = pieces.iter().map(|_| Mutex::default()).collect();
        let help = || {
            while let Some(i) = { todo.lock().unwrap().pop_front() } {
                *packed[i].lock().unwrap() = deflate::pack(&pieces[i].data, pieces[i].last);
            }
        };
        if pieces.len() > 1 { std::thread::scope(|s| (0..threads.min(pieces.len())).for_each(|_| drop(s.spawn(help)))) } else { help() }
        for (piece, packed) in pieces.iter().zip(packed) {
            let packed = packed.into_inner().unwrap();
            let line = &mut lines[piece.of];
            if piece.first {
                line.at = at;
            }
            line.small += packed.len() as u64;
            // The head of a small file is written once. One of many pieces is put right when all of it is known.
            if piece.first {
                let head = head(line);
                to.write_all(&head).map_err(said)?;
                at += head.len() as u64;
            }
            to.write_all(&packed).map_err(said)?;
            at += packed.len() as u64;
            if piece.last && !piece.first {
                to.seek(SeekFrom::Start(line.at)).map_err(said)?;
                to.write_all(&head(line)).map_err(said)?;
                to.seek(SeekFrom::Start(at)).map_err(said)?;
            }
        }
        pieces.clear();
        if progress.stop.load(Relaxed) { Err(Why::Stopped) } else { Ok(()) }
    };
    for (n, (path, thing, name)) in all.iter().enumerate() {
        let folder = thing.kind == Kind::Folder;
        let time = fs::symlink_metadata(file(path)).map_or(0, |m| std::os::windows::fs::MetadataExt::last_write_time(&m));
        lines.push(Line { name: name.clone(), folder, attributes: thing.attributes & 0x37, time, sum: 0, small: 0, size: 0, at: 0 });
        if name.len() > 60_000 {
            return Err(Why::BadName);
        }
        if folder {
            pieces.push(Piece { of: n, first: true, last: true, data: Vec::new() });
        } else {
            let from = File::open(file(path)).map_err(said)?;
            let mut sum = Sum::default();
            let mut first = true;
            // One piece is read ahead, to know which one is the last.
            let read = || -> Result<Vec<u8>, Why> {
                let mut data = Vec::with_capacity(thing.size.min(PIECE as u64) as usize + 1);
                (&from).take(PIECE as u64).read_to_end(&mut data).map_err(said)?;
                progress.done.fetch_add(data.len() as u64, Relaxed);
                Ok(data)
            };
            let mut data = read()?;
            loop {
                sum.add(&data);
                lines[n].size += data.len() as u64;
                let next = if data.len() < PIECE { Vec::new() } else { read()? };
                let last = next.is_empty();
                if last {
                    lines[n].sum = sum.end();
                }
                pieces.push(Piece { of: n, first, last, data });
                if last {
                    break;
                }
                (data, first) = (next, false);
                if pieces.len() >= threads * 2 {
                    flush(&mut pieces, &mut lines)?;
                }
            }
        }
        if pieces.len() >= threads * 8 || pieces.iter().map(|p| p.data.len()).sum::<usize>() >= PIECE * threads * 2 {
            flush(&mut pieces, &mut lines)?;
        }
    }
    flush(&mut pieces, &mut lines)?;
    // The list of everything, and the end that says where it is.
    let (from, count) = (at, lines.len() as u64);
    let mut end = Vec::new();
    for line in &lines {
        listed(line, &mut end);
    }
    let size = end.len() as u64;
    if from >= BIG || size >= BIG || count >= 0xFFFF {
        let here = from + size;
        put(&mut end, &[(0x0606_4B50, 4), (44, 8), (45, 2), (45, 2), (0, 4), (0, 4), (count, 8), (count, 8), (size, 8), (from, 8)]);
        put(&mut end, &[(0x0706_4B50, 4), (0, 4), (here, 8), (1, 4)]);
    }
    let short = count.min(0xFFFF);
    put(&mut end, &[(0x0605_4B50, 4), (0, 2), (0, 2), (short, 2), (short, 2), (size.min(BIG), 4), (from.min(BIG), 4), (0, 2)]);
    to.write_all(&end).map_err(said)?;
    to.into_inner().map_err(|e| said(e.into_error()))?.sync_all().map_err(said)
}

/// Numbers, each in so many bytes, the lowest byte first.
fn put(out: &mut Vec<u8>, numbers: &[(u64, usize)]) {
    numbers.iter().for_each(|(n, bytes)| out.extend(&n.to_le_bytes()[..*bytes]));
}

/// Date and time the old way, on the clock on the wall, in steps of two seconds.
fn old_time(time: u64) -> (u64, u64) {
    let d = local(time);
    if d.year < 1980 {
        return (0, 1 << 5 | 1);
    }
    ((d.hour as u64) << 11 | (d.minute as u64) << 5, ((d.year as u64 - 1980) & 127) << 9 | (d.month as u64) << 5 | d.day as u64)
}

/// Seconds since 1970, exact and the same all over the world. Not every date fits.
fn new_time(time: u64) -> Option<u64> {
    u32::try_from((time / 10_000_000).checked_sub(11_644_473_600)?).ok().filter(|&s| s <= i32::MAX as u32).map(u64::from)
}

const UTF8: u64 = 0x800;

/// What stands in front of a file. It always has the same length, so it can be put right later.
fn head(line: &Line) -> Vec<u8> {
    let mut out = Vec::with_capacity(60 + line.name.len());
    let (clock, date) = old_time(line.time);
    let how = if line.folder { 0 } else { 8 };
    let small = if line.folder { 0 } else { line.small };
    // The place for big numbers is there from the start if the file may need it. Only packing tells how small it gets.
    let big = line.size >= PIECE as u64;
    let time = new_time(line.time);
    let extra = if big { 20 } else { 0 } + if time.is_some() { 9 } else { 0 };
    put(&mut out, &[(0x0403_4B50, 4), (if big { 45 } else { 20 }, 2), (UTF8, 2), (how, 2), (clock, 2), (date, 2), (line.sum as u64, 4), (if big { BIG } else { small }, 4), (if big { BIG } else { line.size }, 4), (line.name.len() as u64, 2), (extra, 2)]);
    out.extend(&line.name);
    if big {
        put(&mut out, &[(1, 2), (16, 2), (line.size, 8), (small, 8)]);
    }
    if let Some(time) = time {
        put(&mut out, &[(0x5455, 2), (5, 2), (1, 1), (time, 4)]);
    }
    out
}

fn listed(line: &Line, out: &mut Vec<u8>) {
    let (clock, date) = old_time(line.time);
    let how = if line.folder { 0 } else { 8 };
    let small = if line.folder { 0 } else { line.small };
    let mut big = Vec::new();
    for n in [line.size, small, line.at] {
        if n >= BIG {
            put(&mut big, &[(n, 8)]);
        }
    }
    let time = new_time(line.time);
    let extra = if big.is_empty() { 0 } else { 4 + big.len() as u64 } + if time.is_some() { 9 } else { 0 };
    let needs = if big.is_empty() { 20 } else { 45 };
    put(out, &[(0x0201_4B50, 4), (needs, 2), (needs, 2), (UTF8, 2), (how, 2), (clock, 2), (date, 2), (line.sum as u64, 4), (small.min(BIG), 4), (line.size.min(BIG), 4)]);
    put(out, &[(line.name.len() as u64, 2), (extra, 2), (0, 2), (0, 2), (0, 2), (line.attributes as u64, 4), (line.at.min(BIG), 4)]);
    out.extend(&line.name);
    if !big.is_empty() {
        put(out, &[(1, 2), (big.len() as u64, 2)]);
        out.extend(big);
    }
    if let Some(time) = time {
        put(out, &[(0x5455, 2), (5, 2), (1, 1), (time, 4)]);
    }
}

// ---------- Unpacking ----------

fn reason(trouble: zip::Trouble) -> Why {
    match trouble {
        zip::Trouble::NotAZip | zip::Trouble::Damaged => Why::Damaged,
        zip::Trouble::Locked => Why::Locked,
        zip::Trouble::Unknown(_) => Why::OtherZip,
        zip::Trouble::Stopped => Why::Stopped,
        zip::Trouble::Drive(n) => why(n),
    }
}

/// Takes things out of a zip. `what` are their paths in it. Without any, all of it comes out, in a folder of its own if
/// there is more than one thing at the top.
pub fn unpack(from: &Path, what: &[Path], into: &Path, progress: &Progress, done: &mut Done) {
    let blame = |why: Why| Trouble { path: from.clone(), why };
    if !fs::metadata(file(into)).is_ok_and(|m| m.is_dir()) {
        return done.troubles.push(blame(Why::NoPlace));
    }
    let zip = match Zip::open(&file(from)) {
        Ok(zip) => zip,
        Err(trouble) => return done.troubles.push(blame(reason(trouble))),
    };
    let parts = |path: &Path| String::from_utf16_lossy(path).split('\\').map(String::from).collect::<Vec<_>>();
    let mut picks: Vec<Vec<String>> = what.iter().map(parts).collect();
    if picks.is_empty() {
        let mut tops: Vec<&String> = zip.all.iter().map(|p| &p.path[0]).collect();
        tops.sort_unstable();
        tops.dedup();
        picks.push(if let [one] = tops[..] { vec![one.clone()] } else { Vec::new() });
    }
    let found: Vec<(Vec<String>, Vec<&Packed>)> = picks.into_iter().map(|pick| (zip.all.iter().filter(|p| p.path.starts_with(&pick)).collect(), pick)).map(|(f, p)| (p, f)).collect();
    let total: u64 = found.iter().flat_map(|f| &f.1).map(|p| p.size).sum();
    progress.total.store(total, Relaxed);
    if let Some(free) = win::room(&long(into)).filter(|&free| free < total) {
        return done.troubles.push(blame(Why::NoRoom(total, free)));
    }
    // Windows marks what came from the internet, and asks before such an app is started. The mark goes along.
    let mark = fs::read(file(&[from, &":Zone.Identifier".encode_utf16().collect::<Vec<_>>()[..]].concat())).ok();
    for (pick, things) in found {
        if progress.stop.load(Relaxed) {
            done.stopped = true;
            return;
        }
        let name = match pick.last() {
            Some(name) => safe(name),
            None => {
                let name = name_of(from);
                let stem = &name[..names::ending_at(name, false)];
                stem.to_vec()
            }
        };
        let folder = pick.is_empty() || things.iter().any(|p| p.folder || p.path.len() > pick.len());
        let half = half_way(into, &name);
        let made = if things.is_empty() && !pick.is_empty() { Err(Why::NotHere) } else { take_out(from, &things, pick.len(), &half, folder, mark.as_deref(), progress) };
        match name_it(&half, into, &name, folder, made, done) {
            Ok(()) => {}
            Err(Why::Stopped) => done.stopped = true,
            Err(why) => done.troubles.push(Trouble { path: if pick.is_empty() { from.clone() } else { join(from, &pick.join("\\").encode_utf16().collect::<Vec<_>>()) }, why }),
        }
    }
}

/// Names that Windows keeps for itself get a line in front.
fn safe(name: &str) -> Vec<u16> {
    let mut wide: Vec<u16> = name.encode_utf16().collect();
    if matches!(trouble_with_name(&wide), Some(NameTrouble::Kept)) {
        wide.insert(0, 95);
    }
    wide
}

fn take_out(from: &Path, things: &[&Packed], skip: usize, half: &Path, folder: bool, mark: Option<&[u8]>, progress: &Progress) -> Result<(), Why> {
    if things.iter().any(|p| p.locked) {
        return Err(Why::Locked);
    }
    let place = |p: &Packed| p.path[skip..].iter().fold(half.clone(), |at, part| join(&at, &safe(part)));
    let make = |at: &Path| fs::create_dir_all(file(at)).map_err(|e| why(number(&e)));
    if folder {
        make(half)?;
    }
    // Folders first. A zip does not have to name them, so the ones above each file count too.
    let mut made: std::collections::HashSet<Path> = std::collections::HashSet::new();
    for p in things.iter().filter(|p| p.path.len() > skip) {
        let at = place(p);
        let up = if p.folder { &at[..] } else { crate::parent(&at).unwrap_or_default() };
        if folder && made.insert(up.to_vec()) {
            make(&up.to_vec())?;
        }
    }
    let todo: Mutex<VecDeque<&Packed>> = Mutex::new(things.iter().filter(|p| !p.folder).copied().collect());
    let trouble: Mutex<Option<Why>> = Mutex::new(None);
    let one = |zip: &File, p: &Packed| -> Result<(), Why> {
        let at = place(p);
        // Two files in a zip may have the same name. The second gets a number, like everywhere.
        let mut new = None;
        with_free_name(crate::parent(&at).ok_or(Why::Drive)?, name_of(&at), false, |to| {
            new = Some((to.clone(), File::options().write(true).create_new(true).open(file(to)).map_err(|e| number(&e))?));
            Ok(())
        })?;
        let Some((at, out)) = new else { return Err(Why::NoPlace) };
        let mut out = BufWriter::with_capacity(1 << 17, out);
        Zip::unpack_from(zip, p, &mut out, &mut |bytes| {
            progress.done.fetch_add(bytes, Relaxed);
            !progress.stop.load(Relaxed)
        })
        .map_err(reason)?;
        out.flush().map_err(|e| why(number(&e)))?;
        drop(out);
        if let Some(mark) = mark {
            let _ = fs::write(file(&[&at[..], &":Zone.Identifier".encode_utf16().collect::<Vec<_>>()].concat()), mark);
        }
        if p.time > 0 {
            let _ = set_dates(&at, p.time, None);
        }
        Ok(())
    };
    let help = || {
        let zip = match File::open(file(from)) {
            Ok(zip) => zip,
            Err(e) => return *trouble.lock().unwrap() = Some(why(number(&e))),
        };
        while trouble.lock().unwrap().is_none() {
            let Some(p) = ({ todo.lock().unwrap().pop_front() }) else { break };
            if let Err(why) = one(&zip, p) {
                trouble.lock().unwrap().get_or_insert(why);
            }
        }
    };
    let files = todo.lock().unwrap().len();
    std::thread::scope(|s| (0..HELPERS.min(files)).for_each(|_| drop(s.spawn(help))));
    if let Some(why) = trouble.into_inner().unwrap() {
        return Err(why);
    }
    for p in things.iter().rev().filter(|p| p.folder && p.time > 0) {
        let _ = set_dates(&place(p), p.time, None);
    }
    debug_assert!(!folder || kind_of(fs::symlink_metadata(file(half)).unwrap().file_type()) == Kind::Folder);
    Ok(())
}
