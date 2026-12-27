//! Makes zips and takes things out of them, by the same rules as every other copy: nothing is replaced, and nothing has
//! its real name before it is whole.

use crate::{Done, HELPERS, Kind, NameTrouble, Path, Progress, Step, Thing, Trouble, Why, beside, deflate, file, join, kind as kind_of, list, long, name_of, names, number, patiently, remove_tree, set_dates, trouble_with_name, why, win, with_free_name};
use speed_base::packs::{Pack, Taker};
use speed_base::windows::local;
use speed_base::zip::{self, Packed, Sum, Zip};
use std::collections::VecDeque;
use std::fs::{self, File};
use std::io::{BufWriter, Read, Seek, SeekFrom, Write};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

/// Pieces of this size are packed at the same time, each on its own thread.
pub const PIECE: usize = 1 << 20;
const BIG: u64 = 0xFFFF_FFFF;

/// A name that is ours alone until the thing is whole.
pub fn half_way(into: &Path, name: &[u16], taken: &[Order]) -> Path {
    (1..).map(|n| join(into, &names::unfinished(name, n))).find(|half| !taken.iter().any(|o| o.half == *half) && fs::symlink_metadata(file(half)).is_err()).unwrap_or_default()
}

/// Gives what is whole its real name, or takes it away again if it did not become whole.
pub fn name_it(half: &Path, into: &Path, name: &[u16], folder: bool, made: Result<(), Why>, done: &mut Done) -> Result<(), Why> {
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
    progress.all.store(crate::files_in(all.iter().map(|a| &a.1)), Relaxed);
    let half = half_way(into, name, &[]);
    let made = write(&all, &half, progress);
    if let Err(Why::InUse | Why::NotAllowed | Why::NotHere) = made {
        progress.stuck_at(&join(into, name), progress.now.lock().unwrap().clone());
    }
    name_it(&half, into, name, false, made, done)
}

/// A piece of a file on its way into the zip.
pub struct Piece {
    /// Which file, and whether the piece starts and ends it.
    pub of: usize,
    pub first: bool,
    pub last: bool,
    pub data: Vec<u8>,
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
        if progress.goes_on() { Ok(()) } else { Err(Why::Stopped) }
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
            progress.begin(path);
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
            progress.files.fetch_add(1, Relaxed);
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
pub fn put(out: &mut Vec<u8>, numbers: &[(u64, usize)]) {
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

pub fn reason(trouble: zip::Trouble) -> Why {
    match trouble {
        zip::Trouble::NotAZip | zip::Trouble::Damaged => Why::Damaged,
        zip::Trouble::Locked => Why::Locked,
        zip::Trouble::Wrong => Why::WrongPassword,
        zip::Trouble::OnlyItsApp => Why::OnlyItsApp,
        zip::Trouble::Unknown(_) => Why::OtherZip,
        zip::Trouble::Stopped => Why::Stopped,
        zip::Trouble::Drive(n) => why(n),
    }
}

/// One thing that is wanted, with everything in it.
pub struct Order<'a> {
    /// The way to it in the zip. Empty for all of it.
    pick: Vec<String>,
    things: Vec<&'a Packed>,
    name: Vec<u16>,
    folder: bool,
    half: Path,
    /// So many files are not out yet.
    left: AtomicUsize,
}

/// Unpacking takes no more memory than this, whatever a file asks for.
const MEMORY: usize = 2 << 30;

/// Takes things out of a zip, or out of anything else that can be looked into. `what` are their paths in it. Without any, all of it comes out, in a folder of its own if
/// there is more than one thing at the top.
pub fn unpack(from: &Path, what: &[Path], into: &Path, progress: &Progress, done: &mut Done) {
    let blame = |why: Why| Trouble { path: from.clone(), why };
    if !fs::metadata(file(into)).is_ok_and(|m| m.is_dir()) {
        return done.troubles.push(blame(Why::NoPlace));
    }
    let zip = match Pack::open(&file(from)) {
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
    progress.all.store(found.iter().flat_map(|f| &f.1).filter(|p| !p.folder).count() as u64, Relaxed);
    if let Some(free) = win::room(&long(into)).filter(|&free| free < total) {
        return done.troubles.push(blame(Why::NoRoom(total, free)));
    }
    // Windows marks what came from the internet, and asks before such an app is started. The mark goes along.
    let mark = fs::read(file(&[from, &":Zone.Identifier".encode_utf16().collect::<Vec<_>>()[..]].concat())).ok();
    let mut orders: Vec<Order> = Vec::new();
    for (pick, things) in found {
        let name = match pick.last() {
            Some(name) => safe(name),
            None => {
                let name = name_of(from);
                let stem = &name[..names::ending_at(name, false)];
                // "plan.tar.gz" has two endings.
                let tar: Vec<u16> = ".tar".encode_utf16().collect();
                stem.strip_suffix(&tar[..]).filter(|s| !s.is_empty()).unwrap_or(stem).to_vec()
            }
        };
        let folder = pick.is_empty() || things.iter().any(|p| p.folder || p.path.len() > pick.len());
        let left = AtomicUsize::new(things.iter().filter(|p| !p.folder).count());
        let half = half_way(into, &name, &orders);
        orders.push(Order { pick, things, name, folder, half, left });
    }
    // Out of a zip, one thing comes after the other. Elsewhere files hang together, so all of them come out in one go.
    let at_once = if zip.is_zip() { 1 } else { orders.len().max(1) };
    for orders in orders.chunks(at_once) {
        if !progress.goes_on() {
            done.stopped = true;
            return;
        }
        let trouble = take_out(from, &zip, orders, mark.as_deref(), progress).err();
        for order in orders {
            let made = match trouble {
                _ if order.things.is_empty() && !order.pick.is_empty() => Err(Why::NotHere),
                Some(why) if order.left.load(Relaxed) > 0 || fs::symlink_metadata(file(&order.half)).is_err() => Err(why),
                _ => Ok(()),
            };
            match name_it(&order.half, into, &order.name, order.folder, made, done) {
                Ok(()) => {}
                Err(Why::Stopped) => done.stopped = true,
                Err(why) => done.troubles.push(Trouble { path: if order.pick.is_empty() { from.clone() } else { join(from, &order.pick.join("\\").encode_utf16().collect::<Vec<_>>()) }, why }),
            }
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

/// A file on its way out.
struct New {
    at: Path,
    out: BufWriter<File>,
    time: u64,
}

/// Knows where each thing goes, and writes it there.
struct Places<'a> {
    orders: &'a [Order<'a>],
    of: std::collections::HashMap<usize, &'a Order<'a>>,
    mark: Option<&'a [u8]>,
}

impl Places<'_> {
    fn place(&self, order: &Order, p: &Packed) -> Path {
        p.path[order.pick.len()..].iter().fold(order.half.clone(), |at, part| join(&at, &safe(part)))
    }

    fn start(&self, p: &Packed) -> Result<New, Why> {
        let order = self.of.get(&std::ptr::from_ref(p).addr()).ok_or(Why::NotHere)?;
        let at = self.place(order, p);
        // Two files in a zip may have the same name. The second gets a number, like everywhere.
        let mut new = None;
        with_free_name(crate::parent(&at).ok_or(Why::Drive)?, name_of(&at), false, |to| {
            new = Some((to.clone(), File::options().write(true).create_new(true).open(file(to)).map_err(|e| number(&e))?));
            Ok(())
        })?;
        let Some((at, out)) = new else { return Err(Why::NoPlace) };
        Ok(New { at, out: BufWriter::with_capacity(1 << 17, out), time: p.time })
    }

    fn end(&self, p: usize, mut new: New) -> Result<(), Why> {
        new.out.flush().map_err(|e| why(number(&e)))?;
        drop(new.out);
        if let Some(mark) = self.mark {
            let _ = fs::write(file(&[&new.at[..], &":Zone.Identifier".encode_utf16().collect::<Vec<_>>()].concat()), mark);
        }
        if new.time > 0 {
            let _ = set_dates(&new.at, new.time, None);
        }
        if let Some(order) = self.of.get(&p) {
            order.left.fetch_sub(1, Relaxed);
        }
        Ok(())
    }
}

/// Files that come out one after the other.
struct Row<'a> {
    places: &'a Places<'a>,
    progress: &'a Progress,
    now: Option<(usize, New)>,
    /// What went wrong on this side.
    why: Option<Why>,
}

impl Row<'_> {
    fn said<T>(&mut self, it: Result<T, Why>) -> Result<T, zip::Trouble> {
        it.map_err(|why| {
            self.why = Some(why);
            zip::Trouble::Stopped
        })
    }
}

impl Taker for Row<'_> {
    fn start(&mut self, which: &Packed) -> Result<(), zip::Trouble> {
        self.progress.begin(&last_name(which));
        let new = self.places.start(which);
        self.now = Some((std::ptr::from_ref(which).addr(), self.said(new)?));
        Ok(())
    }

    fn bytes(&mut self, bytes: &[u8]) -> Result<(), zip::Trouble> {
        if let Some((_, new)) = &mut self.now {
            new.out.write_all(bytes)?;
        }
        self.progress.done.fetch_add(bytes.len() as u64, Relaxed);
        if self.progress.goes_on() { Ok(()) } else { Err(zip::Trouble::Stopped) }
    }

    fn end(&mut self) -> Result<(), zip::Trouble> {
        match self.now.take() {
            Some((which, new)) => {
                let ended = self.places.end(which, new);
                self.progress.files.fetch_add(1, Relaxed);
                self.said(ended)
            }
            None => Ok(()),
        }
    }
}

fn last_name(packed: &Packed) -> Path {
    packed.path.last().map(|name| name.encode_utf16().collect()).unwrap_or_default()
}

fn take_out(from: &Path, zip: &Pack, orders: &[Order], mark: Option<&[u8]>, progress: &Progress) -> Result<(), Why> {
    if orders.iter().flat_map(|o| &o.things).any(|p| p.locked) && (!zip.can_be_opened() || zip.password.is_none()) {
        return Err(if zip.can_be_opened() { Why::Locked } else { Why::OnlyItsApp });
    }
    let of = orders.iter().flat_map(|o| o.things.iter().map(move |p| (std::ptr::from_ref(*p).addr(), o))).collect();
    let places = Places { orders, of, mark };
    let make = |at: &Path| fs::create_dir_all(file(at)).map_err(|e| why(number(&e)));
    // Folders first. A zip does not have to name them, so the ones above each file count too.
    for order in places.orders.iter().filter(|o| o.folder) {
        make(&order.half)?;
        let mut made: std::collections::HashSet<Path> = std::collections::HashSet::new();
        for p in order.things.iter().filter(|p| p.path.len() > order.pick.len()) {
            let at = places.place(order, p);
            let up = if p.folder { &at[..] } else { crate::parent(&at).unwrap_or_default() };
            if made.insert(up.to_vec()) {
                make(&up.to_vec())?;
            }
        }
    }
    let files = || orders.iter().flat_map(|o| &o.things).filter(|p| !p.folder).copied();
    // What hangs together goes to one thread.
    let mut lots: std::collections::BTreeMap<usize, Vec<&Packed>> = std::collections::BTreeMap::new();
    if zip.is_zip() {
        lots.extend(files().map(|p| vec![p]).enumerate());
    } else {
        files().for_each(|p| lots.entry(p.lot).or_default().push(p));
    }
    let most = lots.keys().map(|&lot| zip.memory(lot)).max().unwrap_or(0);
    let threads = HELPERS.min(lots.len()).min((MEMORY / most.max(1)).max(1));
    let todo: Mutex<VecDeque<(usize, Vec<&Packed>)>> = Mutex::new(lots.into_iter().collect());
    let trouble: Mutex<Option<Why>> = Mutex::new(None);
    let one = |file: &File, p: &Packed| -> Result<(), Why> {
        progress.begin(&last_name(p));
        let mut new = places.start(p)?;
        Zip::unpack_from(file, p, zip.password.as_deref(), &mut new.out, &mut |bytes| {
            progress.done.fetch_add(bytes, Relaxed);
            progress.goes_on()
        })
        .map_err(reason)?;
        progress.files.fetch_add(1, Relaxed);
        places.end(std::ptr::from_ref(p).addr(), new)
    };
    // The places above are shared, but the ways to the things in them are only numbers to look up.
    let help = |file: Option<&File>, lot: usize, things: &[&Packed]| match file {
        Some(file) => things.iter().try_for_each(|p| one(file, p)),
        None => {
            let mut row = Row { places: &places, progress, now: None, why: None };
            zip.take(lot, things, &mut row).map_err(|trouble| row.why.unwrap_or(reason(trouble)))
        }
    };
    let work = || {
        let file = match zip.is_zip().then(|| File::open(file(from))).transpose() {
            Ok(file) => file,
            Err(e) => return *trouble.lock().unwrap() = Some(why(number(&e))),
        };
        while trouble.lock().unwrap().is_none() {
            let Some((lot, things)) = ({ todo.lock().unwrap().pop_front() }) else { break };
            if let Err(why) = help(file.as_ref(), lot, &things) {
                trouble.lock().unwrap().get_or_insert(why);
            }
        }
    };
    std::thread::scope(|s| (0..threads).for_each(|_| drop(s.spawn(work))));
    for order in orders {
        for p in order.things.iter().rev().filter(|p| p.folder && p.time > 0) {
            let _ = set_dates(&places.place(order, p), p.time, None);
        }
        debug_assert!(!order.folder || kind_of(fs::symlink_metadata(file(&order.half)).unwrap().file_type()) == Kind::Folder);
    }
    match trouble.into_inner().unwrap() {
        Some(why) => Err(why),
        None => Ok(()),
    }
}

