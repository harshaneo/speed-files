//! What filled the drive. Once a day the sizes of the big folders are noted, in a small file next to the others we keep.
//! From that the page tells what grew, and where. Until there is something to compare with, it goes by the dates of
//! the files.

use crate::page::{Since, path};
use crate::{kept, say};
use speed_base::index::{FOLDER, GONE, Id, Index, LINK, ONLINE, SYSTEM, TOP};
use speed_base::shelf::Shelf;
use speed_base::windows::{Drive, DriveKind, local, now};
use speed_change::Path;
use speed_window::wide;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const FILLED: &str = "What filled my drive?";
pub const GREW: &str = "What got bigger?";

const FILE: &str = "Speed Files sizes.txt";
const HEAD: &str = "Speed Files sizes 1";
const DAY: u64 = 24 * 3600 * 10_000_000;
const MB: u64 = 1_000_000;
/// Smaller folders are not noted. There are very many of them, and none fills a drive.
const NOTED: u64 = 30 * MB;
/// Nor is a smaller change worth a line.
const LEAST: u64 = 20 * MB;
const MOST_LINES: usize = 60;
const NONE: u32 = u32::MAX;

/// One look at all drives that stay in the PC.
#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub time: u64,
    /// The letter, Windows' number for the drive, and how much was free.
    pub drives: Vec<(char, u32, u64)>,
}

/// All that was noted. Each folder has as many sizes as there are notes, in MB.
#[derive(Default, Debug, PartialEq)]
pub struct Past {
    pub notes: Vec<Note>,
    folders: HashMap<Path, Vec<u32>>,
}

fn stays(d: &Drive) -> bool {
    d.kind == DriveKind::Fixed && !d.can_leave
}

/// Which of these times are kept: every day of the last week, then one each week, and later one each month.
fn worth(times: &[u64], now: u64) -> Vec<bool> {
    let mut seen = HashSet::new();
    times.iter().map(|&time| {
        let day = time / DAY;
        let part = match now.saturating_sub(time) / DAY {
            0..=8 => (0, day),
            9..=36 => (1, day / 7),
            37..=400 => (2, day / 30),
            _ => return false,
        };
        time <= now + DAY && seen.insert(part)
    }).collect()
}

impl Past {
    fn pack(&self) -> Vec<u16> {
        let mut text = wide(HEAD);
        for n in &self.notes {
            let drives: Vec<String> = n.drives.iter().map(|d| format!("{},{:08x},{}", d.0, d.1, d.2)).collect();
            text.extend(wide(&format!("\r\nday\t{}\t{}", n.time, drives.join(" "))));
        }
        for (path, sizes) in &self.folders {
            let sizes: Vec<String> = sizes.iter().map(|&s| if s == NONE { String::new() } else { s.to_string() }).collect();
            text.extend(wide(&format!("\r\n{}\t", sizes.join(","))));
            text.extend(path);
        }
        text
    }

    fn unpack(text: &[u16]) -> Option<Past> {
        let mut lines = text.split(|&c| c == 10).map(|l| l.strip_suffix(&[13]).unwrap_or(l));
        if lines.next()? != wide(HEAD) {
            return None;
        }
        let mut past = Past::default();
        for line in lines {
            let cut = line.iter().position(|&c| c == 9)?;
            let (head, rest) = (String::from_utf16(&line[..cut]).ok()?, &line[cut + 1..]);
            if head == "day" {
                let text = String::from_utf16(rest).ok()?;
                let (time, drives) = text.split_once('\t')?;
                let drive = |d: &str| {
                    let mut parts = d.split(',');
                    Some((parts.next()?.chars().next()?, u32::from_str_radix(parts.next()?, 16).ok()?, parts.next()?.parse().ok()?))
                };
                past.notes.push(Note { time: time.parse().ok()?, drives: drives.split(' ').filter(|d| !d.is_empty()).map(drive).collect::<Option<_>>()? });
            } else {
                let sizes: Vec<u32> = head.split(',').map(|s| if s.is_empty() { Some(NONE) } else { s.parse().ok() }).collect::<Option<_>>()?;
                if sizes.len() != past.notes.len() || rest.is_empty() {
                    return None;
                }
                past.folders.insert(rest.to_vec(), sizes);
            }
        }
        Some(past)
    }

    fn load() -> Past {
        let bytes = kept::read(FILE).unwrap_or_default();
        Past::unpack(&bytes.as_chunks::<2>().0.iter().map(|&c| u16::from_le_bytes(c)).collect::<Vec<u16>>()).unwrap_or_default()
    }

    /// Notes how it is now, and lets go of what is too old.
    fn add(&mut self, index: &Index, drives: &[Drive], time: u64) {
        let drives: Vec<(char, u32, u64)> = drives.iter().filter(|d| stays(d)).map(|d| (d.letter, d.serial, d.free)).collect();
        self.folders.values_mut().for_each(|s| s.push(NONE));
        for (id, _) in index.entries().iter().enumerate().skip(1).filter(|(_, e)| e.size >= NOTED && e.flags & (FOLDER | LINK | GONE) == FOLDER) {
            let path = path(index, id as Id);
            if drives.iter().any(|d| path.first() == Some(&(d.0 as u16))) {
                let count = self.notes.len() + 1;
                *self.folders.entry(path).or_insert_with(|| vec![NONE; count]).last_mut().unwrap() = (index.get(id as Id).size / MB) as u32;
            }
        }
        self.notes.push(Note { time, drives });
        let keep = worth(&self.notes.iter().map(|n| n.time).collect::<Vec<_>>(), time);
        let mut all = keep.iter();
        self.notes.retain(|_| *all.next().unwrap());
        self.folders.retain(|_, sizes| {
            let mut all = keep.iter();
            sizes.retain(|_| *all.next().unwrap());
            sizes.iter().any(|&s| s != NONE)
        });
    }

    /// The note to compare with, for what grew in this time. None if they do not go back far enough.
    fn from(&self, since: Option<Since>, now: u64) -> Option<usize> {
        let first = now.saturating_sub(self.notes.first()?.time);
        let span = match since {
            None => return (first >= DAY).then_some(0),
            Some(Since::Today) => {
                let today = say::day(local(now));
                return self.notes.iter().rposition(|n| say::day(local(n.time)) < today);
            }
            Some(Since::Week) => 7 * DAY,
            Some(Since::Month) => 30 * DAY,
            Some(Since::Year) => 365 * DAY,
        };
        // A day early or late is as good. One from the middle of it is better than only dates.
        let near = self.notes.iter().rposition(|n| now.saturating_sub(n.time) + DAY >= span);
        near.or((first >= span / 2 && first >= DAY).then_some(0))
    }
}

/// Keeps the notes. The file is only read when somebody wants to know.
#[derive(Clone)]
pub struct Growth(Arc<Mutex<Shared>>);

struct Shared {
    on: bool,
    past: Option<Arc<Past>>,
}

impl Growth {
    pub fn new(on: bool) -> Growth {
        Growth(Arc::new(Mutex::new(Shared { on, past: None })))
    }

    /// From now on it is noted once a day how big the folders are.
    pub fn open(&self, shelf: Arc<Shelf>) {
        let growth = self.clone();
        std::thread::spawn(move || {
            // The start belongs to what the person came for.
            std::thread::sleep(Duration::from_secs(20));
            loop {
                growth.note(&shelf);
                std::thread::sleep(Duration::from_secs(120));
            }
        });
    }

    /// Notes today, if that was not done yet.
    pub fn note(&self, shelf: &Shelf) {
        if shelf.is_opening() || shelf.is_counting() || shelf.is_checking() {
            return;
        }
        let time = now();
        let today = say::day(local(time));
        let mut shared = self.0.lock().unwrap();
        let done = |past: &Past| past.notes.last().is_some_and(|n| say::day(local(n.time)) == today);
        if !shared.on || shared.past.as_ref().is_some_and(|p| done(p)) {
            return;
        }
        // Another window may have done it.
        let mut past = Past::load();
        if !done(&past) {
            past.add(&shelf.index.read().unwrap(), &shelf.drives(), time);
            kept::write(FILE, &past.pack().into_iter().flat_map(u16::to_le_bytes).collect::<Vec<u8>>());
        }
        shared.past = Some(Arc::new(past));
    }

    pub fn past(&self) -> Arc<Past> {
        let mut shared = self.0.lock().unwrap();
        if !shared.on {
            return Arc::default();
        }
        shared.past.get_or_insert_with(|| Arc::new(Past::load())).clone()
    }

    pub fn is_on(&self) -> bool {
        self.0.lock().unwrap().on
    }

    /// Starts to note, or stops and forgets.
    pub fn turn(&self, on: bool) {
        let mut shared = self.0.lock().unwrap();
        (shared.on, shared.past) = (on, None);
        kept::remove(FILE);
    }
}

/// Goes down to where it grew. What it gives does not overlap, so together it is all of it: folders, and files if one
/// file is the reason.
struct Search<'a> {
    index: &'a Index,
    /// How much a folder grew.
    more: &'a dyn Fn(Id) -> i64,
    /// All of it is new, so what is in it needs no line of its own.
    whole: &'a dyn Fn(Id) -> bool,
    fresh: &'a dyn Fn(Id) -> bool,
    least: i64,
    found: Vec<(Id, u64)>,
}

impl Search<'_> {
    fn go(&mut self, id: Id) {
        let more = (self.more)(id);
        if more < self.least {
            return;
        }
        if (self.whole)(id) {
            return self.found.push((id, more as u64));
        }
        let (mut rest, mut files) = (more, Vec::new());
        for kid in self.index.inside(id) {
            let e = self.index.get(kid);
            if e.is(LINK | GONE) {
                continue;
            }
            if !e.is(FOLDER) {
                if e.size as i64 >= self.least && (self.fresh)(kid) {
                    files.push((e.size as i64, kid));
                }
                continue;
            }
            let more = (self.more)(kid);
            if more.abs() >= self.least {
                rest -= more;
                self.go(kid);
            }
        }
        files.sort_unstable_by(|a, b| b.cmp(a));
        for (size, kid) in files {
            // The numbers of folders are rounded.
            if size <= rest + 2 * MB as i64 {
                rest -= size;
                self.found.push((kid, size as u64));
            }
        }
        if rest >= self.least {
            self.found.push((id, rest as u64));
        }
    }
}

/// What the page shows: what grew by how much, the most first, and the words above it.
pub struct Grown {
    pub lines: Vec<(Id, u64)>,
    /// It is how big things are, and not by how much they grew.
    pub sizes: bool,
    pub about: String,
}

/// What grew in this folder, or on all drives that stay, if there is none.
pub fn grown(index: &Index, drives: &[Drive], growth: &Growth, within: Option<Id>, since: Option<Since>, from: u64, known: &[Id]) -> Grown {
    let time = now();
    let past = growth.past();
    let letter = |id: Id| drives.iter().find(|d| index.name(id) == [d.letter as u8, b':']);
    let mut roots: Vec<Id> = match within {
        Some(id) => vec![id],
        None => index.inside(TOP).filter(|&id| letter(id).is_none_or(stays)).collect(),
    };
    let drive_of = |mut id: Id| {
        while index.get(id).parent != TOP {
            id = index.get(id).parent;
        }
        letter(id)
    };
    // How much was free then on the drive this is on.
    let on = |n: &Note, id: Id| drive_of(id).and_then(|d| n.drives.iter().find(|o| (o.0, o.1) == (d.letter, d.serial)).map(|o| o.2));
    let note = past.from(since, time).filter(|&n| roots.iter().any(|&id| on(&past.notes[n], id).is_some()));
    let is_drive = |id: Id| index.get(id).parent == TOP;
    let search = |roots: &[Id], more: &dyn Fn(Id) -> i64, whole: &dyn Fn(Id) -> bool, fresh: &dyn Fn(Id) -> bool, least: i64| {
        let mut search = Search { index, more, whole, fresh, least, found: Vec::new() };
        roots.iter().for_each(|&id| search.go(id));
        search.found.sort_by_key(|f| std::cmp::Reverse(f.1));
        search.found.truncate(MOST_LINES);
        search.found
    };
    let Some(n) = note else {
        let all: u64 = roots.iter().map(|&id| index.get(id).size).sum();
        let remembers = if growth.is_on() { " How much folders grow is noted from today on." } else { " How much folders grow is not noted, because nothing is to be remembered." };
        if from == 0 {
            // Everything there is, by where it lies.
            let lines = search(&roots, &|id| index.get(id).size as i64, &|_| false, &|_| true, (all / 150).max(LEAST) as i64);
            return Grown { lines, sizes: true, about: format!("{} in all, and where the most of it lies.{remembers}", say::size(all)) };
        }
        // How much in each folder has a new date. What Windows keeps for itself has one every day.
        let mut new: HashMap<Id, u64> = HashMap::new();
        for (id, e) in index.entries().iter().enumerate().skip(1).filter(|(_, e)| e.time >= from && e.size > 0 && e.flags & (FOLDER | LINK | GONE | ONLINE | SYSTEM) == 0) {
            let mut at = id as Id;
            while at != TOP {
                at = index.get(at).parent;
                *new.entry(at).or_default() += e.size;
            }
        }
        let more = |id: Id| new.get(&id).copied().unwrap_or(0) as i64;
        let whole = |id: Id| !is_drive(id) && Some(id) != within && !known.contains(&id) && more(id) as u64 >= index.get(id).size / 10 * 9;
        let lines = search(&roots, &more, &whole, &|id| index.get(id).time >= from && !index.get(id).is(SYSTEM), LEAST as i64);
        let all: u64 = roots.iter().map(|&id| more(id) as u64).sum();
        return Grown { lines, sizes: true, about: format!("{} of files came or changed.{remembers}", say::size(all)) };
    };

    let then = &past.notes[n];
    roots.retain(|&id| on(then, id).is_some());
    let was = |id: Id| past.folders.get(&path(index, id)).map(|s| s[n]).filter(|&s| s != NONE);
    let more = |id: Id| {
        let size = index.get(id).size;
        // What was not noted was small.
        if size < LEAST && size < NOTED { 0 } else { (size / MB * MB) as i64 - was(id).map_or(0, |s| s as u64 * MB) as i64 }
    };
    let whole = |id: Id| !is_drive(id) && Some(id) != within && !known.contains(&id) && was(id).is_none();
    let lines = search(&roots, &more, &whole, &|id| index.get(id).time + DAY >= then.time, LEAST as i64);
    let d = local(then.time);
    let day = format!("{} {} {}", d.day, say::month(d.month), d.year);
    let (more, what) = match within.filter(|&id| !is_drive(id)) {
        Some(id) => (more(id), "in here"),
        None => (roots.iter().map(|&id| on(then, id).unwrap_or(0) as i64 - drive_of(id).map_or(0, |d| d.free) as i64).sum(), "in use"),
    };
    let about = match more.unsigned_abs() {
        0..10_000_000 => format!("About as much is {what} as on {day}."),
        by if more > 0 => format!("{} more is {what} than on {day}.", say::size(by)),
        by => format!("{} less is {what} than on {day}, but some of it grew.", say::size(by)),
    };
    Grown { lines, sizes: false, about }
}

#[cfg(test)]
mod tests {
    use super::*;
    use speed_base::index::Listing;

    fn drive() -> Drive {
        Drive { letter: 'Q', label: String::new(), kind: DriveKind::Fixed, system: "NTFS".into(), total: 1000 * MB * 1000, free: 500 * MB * 1000, serial: 7, can_leave: false }
    }

    /// `films` holds `old.mkv`, `games\big` holds a file of this size, and `new` one that came with it.
    fn index(time: u64, game: u64, new: u64) -> Index {
        let mut index = Index::new(&["Q:"]);
        let mut put = |at: &str, things: &[(&str, u64, u64, u16)]| {
            let mut found = Listing::default();
            things.iter().for_each(|t| found.push(&wide(t.0), t.1 * MB, t.2, t.3));
            let id = index.lookup(&wide(at)).unwrap();
            index.add(id, &found);
        };
        let old = time - 90 * DAY;
        put("Q:", &[("films", 0, old, FOLDER), ("games", 0, old, FOLDER), ("page.sys", 900, time, SYSTEM)]);
        put(r"Q:\films", &[("old.mkv", 700, old, 0), ("tiny.txt", 1, time, 0)]);
        put(r"Q:\games", &[("big", 0, old, FOLDER)]);
        put(r"Q:\games\big", &[("a.pak", game, time, 0)]);
        if new > 0 {
            let mut found = Listing::default();
            [("films", 0, old, FOLDER), ("games", 0, old, FOLDER), ("new", 0, time, FOLDER), ("page.sys", 900, time, SYSTEM)].iter().for_each(|t| found.push(&wide(t.0), t.1 * MB, t.2, t.3));
            let id = index.lookup(&wide("Q:")).unwrap();
            index.replace(id, &found);
            for (at, name, folder) in [(r"Q:\new", "in it", true), (r"Q:\new\in it", "film.mkv", false)] {
                let mut found = Listing::default();
                found.push(&wide(name), if folder { 0 } else { new * MB }, time, if folder { FOLDER } else { 0 });
                let id = index.lookup(&wide(at)).unwrap();
                index.add(id, &found);
            }
        }
        index.add_up();
        index
    }

    fn names(index: &Index, grown: &Grown) -> Vec<(String, u64)> {
        grown.lines.iter().map(|&(id, more)| (String::from_utf16(&path(index, id)).unwrap(), more / MB)).collect()
    }

    #[test]
    fn what_grew_and_where() {
        let time = now();
        let mut past = Past::default();
        past.add(&index(time, 100, 0), &[Drive { free: 502 * MB * 1000, ..drive() }], time - 7 * DAY);
        assert_eq!(Past::unpack(&past.pack()), Some(Past { notes: past.notes.clone(), folders: past.folders.clone() }));
        assert!(past.folders.contains_key(&wide(r"Q:\games\big")));
        let growth = |past| Growth(Arc::new(Mutex::new(Shared { on: true, past: Some(Arc::new(past)) })));
        let index_now = index(time, 400, 250);
        let known = growth(past);
        let got = grown(&index_now, &[drive()], &known, None, Some(Since::Week), time - 7 * DAY, &[]);
        assert_eq!(names(&index_now, &got), [(r"Q:\games\big".into(), 300), (r"Q:\new".into(), 250)]);
        assert!(got.about.starts_with("2.0 GB more is in use than on "), "{}", got.about);
        let games = index_now.lookup(&wide(r"Q:\games"));
        let got = grown(&index_now, &[drive()], &known, games, Some(Since::Week), time - 7 * DAY, &[]);
        assert_eq!(names(&index_now, &got), [(r"Q:\games\big".into(), 300)]);
        assert!(got.about.starts_with("300 MB more is in here than on "), "{}", got.about);
        // Another drive under the same letter has nothing to do with it, so the dates have to do.
        let got = grown(&index_now, &[Drive { serial: 8, ..drive() }], &known, None, Some(Since::Week), time - 7 * DAY, &[]);
        assert_eq!(names(&index_now, &got), [(r"Q:\games".into(), 400), (r"Q:\new".into(), 250)]);
        // With no time at all it is where everything lies, down to single files.
        let got = grown(&index_now, &[drive()], &growth(Past::default()), None, None, 0, &[]);
        assert_eq!(names(&index_now, &got).iter().map(|l| l.1).collect::<Vec<_>>(), [900, 700, 400, 250]);
    }

    #[test]
    fn fewer_notes_the_older_they_are() {
        let time = 200_000 * DAY;
        let mut days: Vec<u64> = Vec::new();
        for day in 0..800 {
            days.push(time + day * DAY);
            let keep = worth(&days, time + day * DAY);
            let mut all = keep.iter();
            days.retain(|_| *all.next().unwrap());
        }
        assert!((20..=30).contains(&days.len()), "{}", days.len());
        let end = time + 799 * DAY;
        assert!((0..9).all(|d| days.contains(&(end - d * DAY))));
        let past = Past { notes: days.iter().map(|&time| Note { time, drives: Vec::new() }).collect(), folders: HashMap::new() };
        let back = |since| (end - past.notes[past.from(since, end).unwrap()].time) / DAY;
        assert_eq!((back(Some(Since::Today)), back(Some(Since::Week))), (1, 7.min(back(Some(Since::Week)))));
        assert!((29..=40).contains(&back(Some(Since::Month))) && (364..=400).contains(&back(Some(Since::Year))));
        let short = Past { notes: vec![Note { time: end - 3 * DAY, drives: Vec::new() }], folders: HashMap::new() };
        assert_eq!((short.from(Some(Since::Week), end), short.from(None, end), short.from(Some(Since::Today), end)), (None, Some(0), Some(0)));
        assert_eq!(Past::default().from(None, end), None);
    }
}
