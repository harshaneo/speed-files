//! Looks after the older versions of the person's documents: whenever one was changed, how it is now is kept as well.
//! Only if the person turned it on, and never more than they gave it room for. How one is kept, and how a document gets
//! it back, is in `speed_change::versions`.

use crate::kept;
use crate::kinds::{Kind, ending, kind};
use crate::net::{DAYS, homes, lock, own, wanted};
use speed_base::shelf::Shelf;
use speed_base::windows::{let_others_first, now, number_of, room_on};
use speed_change::versions::{Is, Kept, all, called, follow, id_of, keep, let_go, of, tidy};
use speed_change::{Path, Progress, Why, is_in, name_of};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex, RwLock};
use std::time::{Duration, SystemTime};

const FILE: &str = "Speed Files versions.bin";
const HEAD: &[u8] = b"Speed Files versions 1\n";
const SECOND: u64 = 10_000_000;
const DAY: u64 = 24 * 3600 * SECOND;
/// How much room they may take, and how much if nothing was said.
pub const ROOMS: [u64; 3] = [2_000_000_000, 10_000_000_000, 50_000_000_000];
pub const ROOM: u64 = ROOMS[1];
/// Bigger ones are hardly ever written by hand, and would take the room of many others.
pub const BIGGEST: u64 = 100_000_000;
/// So many of one document. Those that say the least go first.
pub const MOST: usize = 100;
/// Whoever is still writing saves again in a moment.
const CALM: u64 = 10 * SECOND;
const OFTEN: Duration = Duration::from_secs(30);
const SOON: Duration = Duration::from_secs(10);

/// A document that has versions.
#[derive(Clone, Debug, PartialEq)]
struct Doc {
    /// Empty if there is no more than its versions.
    path: Path,
    /// Its number on its drive, which stays the same when it moves.
    number: u64,
    /// When it was seen that it is not there any more. 0 while it is.
    gone: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Book {
    on: bool,
    limit: u64,
    /// When it was turned on. What was written before that is only kept as long as there is much room.
    since: u64,
    /// What is as old as this had to go to make room, and is not kept once more.
    floor: u64,
    docs: HashMap<u64, Doc>,
}

/// How much there is, for telling the person.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Holds {
    pub documents: usize,
    pub versions: usize,
    pub room: u64,
}

#[derive(Default)]
struct Shared {
    on: AtomicBool,
    limit: AtomicU64,
    holds: Mutex<Holds>,
    docs: RwLock<HashMap<u64, Doc>>,
    pins: Mutex<Vec<Path>>,
    asked: Mutex<bool>,
    /// The person said something new, which is more than what the file says.
    said: AtomicBool,
    wake: Condvar,
    /// Being turned off ends the copy that is just being made.
    progress: Progress,
}

#[derive(Clone, Default)]
pub struct Versions(Arc<Shared>);

/// Whether a file is a document that somebody writes on.
pub fn is_kept(name: &str) -> bool {
    match kind(name) {
        Kind::Document | Kind::Sheet | Kind::Slides | Kind::Pdf => true,
        Kind::Text | Kind::Other => ending(name).is_some_and(|end| ["txt", "md", "tex", "docm", "xlsb", "pptm", "odg", "key", "numbers", "one"].iter().any(|e| end.eq_ignore_ascii_case(e))),
        _ => false,
    }
}

impl Versions {
    pub fn new(pins: Vec<Path>) -> Versions {
        let versions = Versions::default();
        *versions.0.pins.lock().unwrap() = pins;
        versions.0.hear(&load());
        versions
    }

    pub fn is_on(&self) -> bool {
        self.0.on.load(Relaxed)
    }

    pub fn limit(&self) -> u64 {
        self.0.limit.load(Relaxed)
    }

    pub fn holds(&self) -> Holds {
        *self.0.holds.lock().unwrap()
    }

    pub fn pins(&self, pins: &[Path]) {
        *self.0.pins.lock().unwrap() = pins.to_vec();
    }

    /// The versions of the document at this place, the newest first. It looks into one small folder.
    pub fn of(&self, path: &[u16]) -> Vec<Kept> {
        own().map_or_else(Vec::new, |own| of(id_of(path), &own))
    }

    /// Turns it on, with so much room, or off. Then all versions go for good.
    pub fn turn(&self, on: bool, limit: u64) {
        self.0.on.store(on, Relaxed);
        self.0.limit.store(limit, Relaxed);
        self.0.progress.stop.store(!on, Relaxed);
        self.0.said.store(true, Relaxed);
        self.wake();
    }

    /// Looks again now, and not in half a minute.
    pub fn look(&self) {
        if self.is_on() {
            self.wake();
        }
    }

    fn wake(&self) {
        *self.0.asked.lock().unwrap() = true;
        self.0.wake.notify_one();
    }

    /// The versions of these files, and of all in these folders, go for good.
    pub fn forget(&self, what: &[Path]) {
        let Some(own) = own() else { return };
        let mut ids: HashSet<u64> = what.iter().map(|p| id_of(p)).collect();
        ids.extend(self.0.docs.read().unwrap().iter().filter(|(_, d)| what.iter().any(|w| is_in(&d.path, w))).map(|d| *d.0));
        for id in ids {
            of(id, &own).iter().for_each(|k| _ = let_go(&k.at));
        }
        self.look();
    }

    /// From now on they are looked after in the background. `tell` is called when there is something new.
    pub fn open(&self, shelf: Arc<Shelf>, tell: impl Fn() + Send + 'static) {
        let shared = self.0.clone();
        std::thread::spawn(move || {
            let_others_first();
            let Some(own) = own() else { return };
            let mut mine = None;
            let mut book = load();
            let mut read = kept::changed(FILE);
            // What was looked at last, and whether something is still to be done there.
            let (mut done, mut waits) = (None, true);
            loop {
                let asked = {
                    let asked = shared.asked.lock().unwrap();
                    std::mem::take(&mut *shared.wake.wait_timeout_while(asked, if waits { SOON } else { OFTEN }, |a| !*a).unwrap().0)
                };
                // Another window may have written there, and what the person said last is what counts.
                if kept::changed(FILE) != read {
                    (book, read) = (load(), kept::changed(FILE));
                    if !shared.said.load(Relaxed) {
                        shared.hear(&book);
                    }
                }
                let before = book.clone();
                if shared.said.swap(false, Relaxed) {
                    book.say(shared.on.load(Relaxed), shared.limit.load(Relaxed), now());
                }
                if !book.on {
                    if before.on || done.is_some() || waits {
                        all(&own).iter().for_each(|k| _ = let_go(&k.at));
                        tidy(&own);
                        book.docs.clear();
                        keep_book(&book, &before, &mut read);
                        shared.show(&book, &HashMap::new());
                        tell();
                    }
                    (done, waits) = (None, false);
                    continue;
                }
                if book.on != before.on || book.limit != before.limit {
                    keep_book(&book, &before, &mut read);
                    done = None;
                }
                if shelf.is_opening() || shelf.is_counting() || shelf.is_checking() {
                    waits = true;
                    continue;
                }
                // With two windows open, one of them looks after it, and the other only tells.
                if mine.is_none() {
                    mine = lock("Speed Files versions.lock");
                    if mine.is_some() {
                        tidy(&own);
                    }
                }
                if mine.is_none() {
                    shared.show(&book, &sorted(all(&own)));
                    (done, waits) = (Some(0), false);
                    tell();
                    continue;
                }
                let pins = shared.pins.lock().unwrap().clone();
                let (changes, wanted) = {
                    let index = shelf.index.read().unwrap();
                    let changes = index.changes() ^ (pins.len() as u64) << 48;
                    if !asked && !waits && done == Some(changes) {
                        continue;
                    }
                    (changes, wanted(&index, &homes(&shelf, &index, &pins), &|name, size| size <= BIGGEST && is_kept(name)))
                };
                let mut there = sorted(all(&own));
                let old = book.clone();
                let free = room_on(own[0] as u8 as char).map_or(u64::MAX, |r| r.0);
                let round = Round { own: &own, now: now(), free, progress: &shared.progress };
                let (new, more) = round.look(&mut book, &mut there, wanted);
                if shared.said.load(Relaxed) {
                    // Something else is wanted since, and that comes first.
                    *shared.asked.lock().unwrap() = true;
                }
                (done, waits) = (Some(changes), more);
                keep_book(&book, &old, &mut read);
                if shared.show(&book, &there) || new {
                    tell();
                }
            }
        });
    }
}

impl Shared {
    fn hear(&self, book: &Book) {
        self.on.store(book.on, Relaxed);
        self.limit.store(book.limit, Relaxed);
        self.progress.stop.store(!book.on, Relaxed);
    }

    /// True if there is more or less than before.
    fn show(&self, book: &Book, there: &HashMap<u64, Vec<Kept>>) -> bool {
        self.docs.write().unwrap().clone_from(&book.docs);
        let holds = Holds { documents: there.len(), versions: there.values().map(Vec::len).sum(), room: room_of(there) };
        std::mem::replace(&mut *self.holds.lock().unwrap(), holds) != holds
    }
}

impl Book {
    fn say(&mut self, on: bool, limit: u64, now: u64) {
        if on && !self.on {
            self.since = now;
        }
        if on != self.on || limit != self.limit {
            self.floor = 0;
        }
        (self.on, self.limit) = (on, limit);
    }
}

/// The list as it was written down. If it is lost but there are versions, it was on: then they are looked after again.
fn load() -> Book {
    kept::read(FILE).and_then(|bytes| unpack(&bytes)).unwrap_or_else(|| {
        let on = own().is_some_and(|own| !all(&own).is_empty());
        Book { on, limit: ROOM, since: if on { now() } else { 0 }, ..Book::default() }
    })
}

fn keep_book(book: &Book, before: &Book, read: &mut Option<SystemTime>) {
    if book != before {
        kept::write(FILE, &pack(book));
        *read = kept::changed(FILE);
    }
}

fn room_of(there: &HashMap<u64, Vec<Kept>>) -> u64 {
    there.values().flatten().map(|k| k.size).sum()
}

/// All versions by their document, the newest first.
fn sorted(all: Vec<Kept>) -> HashMap<u64, Vec<Kept>> {
    let mut there: HashMap<u64, Vec<Kept>> = HashMap::new();
    all.into_iter().for_each(|k| there.entry(k.id).or_default().push(k));
    there.values_mut().for_each(|v| v.sort_by_key(|k| std::cmp::Reverse(k.saved)));
    there
}

/// Which one of many is missed the least: one that is close to its neighbours for how old it is. So there are many of
/// the last days, and fewer the further back it goes. The newest and the first stay.
fn least(there: &[Kept], now: u64) -> Option<usize> {
    let gap = |i: usize| there[i - 1].saved.saturating_sub(there[i + 1].saved) as f64 / now.saturating_sub(there[i].saved).max(1) as f64;
    match there.len() {
        0 | 1 => None,
        2 => Some(1),
        n => (1..n - 1).min_by(|&a, &b| gap(a).total_cmp(&gap(b))),
    }
}

pub fn is_there(path: &[u16]) -> bool {
    use std::os::windows::ffi::OsStringExt;
    !path.is_empty() && std::fs::symlink_metadata(std::ffi::OsString::from_wide(path)).is_ok()
}

struct Round<'a> {
    own: &'a [u16],
    now: u64,
    /// Bytes on the drive where the versions are.
    free: u64,
    progress: &'a Progress,
}

impl Round<'_> {
    /// Keeps what changed, follows what moved, and lets go of what was gone long enough or is too much. Says whether
    /// there is something new, and whether something could not be done yet.
    fn look(&self, book: &mut Book, there: &mut HashMap<u64, Vec<Kept>>, wanted: Vec<(Path, u64, u64)>) -> (bool, bool) {
        let (mut new, mut waits) = (false, false);
        // Never more than a quarter of what would be free without them.
        let limit = book.limit.min(self.free.saturating_add(room_of(there)) / 4);
        book.docs.retain(|id, _| there.contains_key(id));
        for (id, kept) in &mut *there {
            // Versions without a word about where they belong are kept for as long as those of a document that is gone.
            book.docs.entry(*id).or_insert_with(|| Doc { path: Vec::new(), number: 0, gone: self.now });
            debug_assert!(!kept.is_empty());
        }
        let mut wanted: Vec<(u64, Path, u64, u64)> = wanted.into_iter().map(|(path, size, time)| (id_of(&path), path, size, time)).collect();
        // The ones used last come first, for as long as there is room.
        wanted.sort_by_key(|w| std::cmp::Reverse(w.3));
        let seen: HashSet<u64> = wanted.iter().map(|w| w.0).collect();
        // Those that are not where they were, by their number and by how they were at the end.
        let away: Vec<(u64, &Doc)> = book.docs.iter().filter(|(id, d)| !seen.contains(id) && !is_there(&d.path)).map(|(id, d)| (*id, d)).collect();
        let mut numbers: HashMap<(u16, u64), u64> = away.iter().filter(|(_, d)| d.number != 0).map(|(id, d)| ((d.path[0] | 32, d.number), *id)).collect();
        let mut looks: HashMap<(u64, u64), u64> = away.iter().map(|(id, _)| ((there[id][0].size, there[id][0].time), *id)).collect();
        let mut total = room_of(there);
        for (id, path, size, time) in wanted {
            if !self.progress.goes_on() {
                return (new, true);
            }
            if !there.contains_key(&id) && !(numbers.is_empty() && looks.is_empty()) {
                let number = number_of(&path);
                let same_end = |old: &u64| ending(&String::from_utf16_lossy(called(&there[old][0].at))).map(str::to_lowercase) == ending(&String::from_utf16_lossy(name_of(&path))).map(str::to_lowercase);
                let old = numbers.get(&(path[0] | 32, number)).copied().or_else(|| looks.get(&(size, time)).copied().filter(same_end));
                if let Some(old) = old {
                    let moved = there.remove(&old).unwrap_or_default();
                    let (mut with, mut left) = (Vec::new(), Vec::new());
                    for k in moved {
                        match follow(&k, &path, self.own) {
                            Some(k) => with.push(k),
                            None => left.push(k),
                        }
                    }
                    numbers.retain(|_, n| *n != old);
                    looks.retain(|_, n| *n != old);
                    if left.is_empty() {
                        book.docs.remove(&old);
                    } else {
                        there.insert(old, left);
                    }
                    if !with.is_empty() {
                        there.insert(id, with);
                        book.docs.insert(id, Doc { path: path.clone(), number, gone: 0 });
                        new = true;
                    }
                }
            }
            let kept = there.get(&id).map_or(&[][..], |k| k);
            if let Some(doc) = book.docs.get_mut(&id).filter(|d| d.path != path || d.gone > 0) {
                *doc = Doc { path: path.clone(), number: number_of(&path), gone: 0 };
            }
            if kept.iter().any(|k| (k.size, k.time) == (size, time)) || time <= book.floor {
                continue;
            }
            // How it was before all this began is only good to have.
            if time <= book.since && total + size > limit / 5 * 4 || size > limit / 5 {
                continue;
            }
            if self.now.abs_diff(time) < CALM {
                waits = true;
                continue;
            }
            match keep(&path, kept, self.own, self.now, self.progress) {
                Ok(Is::There) => {}
                Ok(Is::Same(k)) => there.get_mut(&id).unwrap()[0] = k,
                Ok(Is::New(k)) => {
                    total += k.size;
                    there.entry(id).or_default().insert(0, k);
                    book.docs.insert(id, Doc { path: path.clone(), number: number_of(&path), gone: 0 });
                    new = true;
                    total -= self.thin(there.get_mut(&id).unwrap(), limit / 5);
                    if total > limit {
                        total -= self.make_room(book, there, total - limit);
                    }
                }
                Err(Why::InUse | Why::Changed) => waits = true,
                Err(Why::NoRoom(..)) => break,
                Err(_) => {}
            }
        }
        if total > limit {
            self.make_room(book, there, total - limit);
        }
        self.let_old_go(book, there, &seen);
        there.retain(|_, k| !k.is_empty());
        book.docs.retain(|id, _| there.contains_key(id));
        (new, waits)
    }

    /// Too many of one document, or too big together. Gives how much room that made.
    fn thin(&self, kept: &mut Vec<Kept>, most: u64) -> u64 {
        let mut freed = 0;
        while kept.len() > MOST || kept.iter().map(|k| k.size).sum::<u64>() > most {
            let Some(n) = least(kept, self.now).filter(|&n| let_go(&kept[n].at)) else { break };
            freed += kept.remove(n).size;
        }
        freed
    }

    /// Lets the oldest go until there is so much more room. Gives how much it was.
    fn make_room(&self, book: &mut Book, there: &mut HashMap<u64, Vec<Kept>>, much: u64) -> u64 {
        let mut old: Vec<(u64, u64, u64, Path)> = there.values().flatten().map(|k| (k.saved, k.time, k.size, k.at.clone())).collect();
        old.sort();
        let mut freed = 0;
        for (_, time, size, at) in old {
            if freed >= much {
                break;
            }
            if let_go(&at) {
                freed += size;
                book.floor = book.floor.max(time.min(self.now));
            }
            there.values_mut().for_each(|v| v.retain(|k| k.at != at));
        }
        there.retain(|_, k| !k.is_empty());
        freed
    }

    /// A document that is gone could still come back for a while. A drive that is away is not the same as gone.
    fn let_old_go(&self, book: &mut Book, there: &mut HashMap<u64, Vec<Kept>>, seen: &HashSet<u64>) {
        for (id, doc) in &mut book.docs {
            if seen.contains(id) {
                continue;
            }
            if is_there(&doc.path) {
                doc.gone = 0;
            } else if doc.gone == 0 {
                let away = doc.path.first().is_some_and(|&c| room_on(c as u8 as char).is_none());
                doc.gone = if away { 0 } else { self.now };
            } else if self.now.saturating_sub(doc.gone) > DAYS * DAY
                && let Some(kept) = there.get_mut(id)
            {
                kept.retain(|k| !let_go(&k.at));
            }
        }
    }
}

fn pack(book: &Book) -> Vec<u8> {
    let mut out = HEAD.to_vec();
    [book.on as u64, book.limit, book.since, book.floor, book.docs.len() as u64].iter().for_each(|n| out.extend(n.to_le_bytes()));
    for (id, doc) in &book.docs {
        [*id, doc.number, doc.gone, doc.path.len() as u64].iter().for_each(|n| out.extend(n.to_le_bytes()));
        out.extend(doc.path.iter().flat_map(|c| c.to_le_bytes()));
    }
    out
}

fn unpack(bytes: &[u8]) -> Option<Book> {
    let mut rest = bytes.strip_prefix(HEAD)?;
    let mut numbers = || {
        let (n, more) = rest.split_first_chunk::<8>()?;
        rest = more;
        Some(u64::from_le_bytes(*n))
    };
    let (on, limit, since, floor, many) = (numbers()?, numbers()?, numbers()?, numbers()?, numbers()?);
    if on > 1 {
        return None; // off means that all of them go, so it has to be sure
    }
    let mut book = Book { on: on == 1, limit: if ROOMS.contains(&limit) { limit } else { ROOM }, since, floor, docs: HashMap::new() };
    for _ in 0..many {
        let mut numbers = || {
            let (n, more) = rest.split_first_chunk::<8>()?;
            rest = more;
            Some(u64::from_le_bytes(*n))
        };
        let (id, number, gone, long) = (numbers()?, numbers()?, numbers()?, numbers()?);
        let (text, more) = rest.split_at_checked(usize::try_from(long).ok()?.checked_mul(2)?)?;
        rest = more;
        let path: Path = text.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
        if path.is_empty() || matches!(&path[..], [_, 58, 92, _, ..]) && !path.contains(&0) && id_of(&path) == id {
            book.docs.insert(id, if path.is_empty() { Doc { path, number: 0, gone: gone.max(1) } } else { Doc { path, number, gone } });
        }
    }
    rest.is_empty().then_some(book)
}

#[cfg(test)]
mod tests {
    use super::*;
    use speed_window::wide;
    use std::fs;
    use std::os::windows::fs::MetadataExt;
    use std::path::PathBuf;

    struct Room(PathBuf);

    impl Room {
        fn new(name: &str) -> Room {
            let room = std::env::temp_dir().join(format!("speed-files-versions-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&room);
            ["mine", "else", "own"].iter().for_each(|f| fs::create_dir_all(room.join(f)).unwrap());
            Room(room)
        }
        fn at(&self, name: &str) -> Path {
            wide(self.0.join(name).to_str().unwrap())
        }
        /// Writes a document as if it was so many days after 1601.
        fn put(&self, name: &str, what: &str, day: u64) {
            fs::write(self.0.join(name), what).unwrap();
            let time = SystemTime::now() - Duration::from_nanos((now() - day * DAY) * 100);
            fs::File::options().write(true).open(self.0.join(name)).unwrap().set_modified(time).unwrap();
        }
        fn about(&self, name: &str) -> (Path, u64, u64) {
            let about = fs::metadata(self.0.join(name)).unwrap();
            (self.at(name), about.file_size(), about.last_write_time())
        }
        fn look(&self, book: &mut Book, names: &[&str], day: u64) -> (bool, bool) {
            self.with(book, names, day, u64::MAX)
        }
        fn with(&self, book: &mut Book, names: &[&str], day: u64, free: u64) -> (bool, bool) {
            let own = self.at("own");
            let round = Round { own: &own, now: day * DAY, free, progress: &Progress::default() };
            round.look(book, &mut sorted(all(&own)), names.iter().map(|n| self.about(n)).collect())
        }
        fn says(&self, name: &str) -> Vec<String> {
            use std::os::windows::ffi::OsStringExt;
            of(id_of(&self.at(name)), &self.at("own")).iter().map(|k| fs::read_to_string(std::ffi::OsString::from_wide(&k.at)).unwrap()).collect()
        }
    }

    impl Drop for Room {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn on(day: u64) -> Book {
        Book { on: true, limit: ROOM, since: day * DAY, ..Book::default() }
    }

    #[test]
    fn what_changed_is_kept_and_follows() {
        let room = Room::new("follow");
        let mut book = on(150_000);
        room.put(r"mine\a.txt", "one", 149_000);
        assert_eq!(room.look(&mut book, &[r"mine\a.txt"], 150_000), (true, false));
        assert_eq!(room.look(&mut book, &[r"mine\a.txt"], 150_000), (false, false));
        // While somebody is still writing, it waits.
        room.put(r"mine\a.txt", "one and two", 150_001);
        assert_eq!(room.look(&mut book, &[r"mine\a.txt"], 150_001), (false, true));
        assert_eq!(room.look(&mut book, &[r"mine\a.txt"], 150_002), (true, false));
        assert_eq!(room.says(r"mine\a.txt"), ["one and two", "one"]);
        assert_eq!(unpack(&pack(&book)), Some(book.clone()));
        // Another name and another folder, and they are still its versions.
        fs::rename(room.0.join(r"mine\a.txt"), room.0.join(r"else\b.txt")).unwrap();
        room.look(&mut book, &[r"else\b.txt"], 150_003);
        assert_eq!((room.says(r"mine\a.txt").len(), room.says(r"else\b.txt").len(), book.docs.len()), (0, 2, 1));
        // An app that writes a new file under the old name changes the number of it.
        fs::remove_file(room.0.join(r"else\b.txt")).unwrap();
        room.put(r"else\b.txt", "three", 150_004);
        room.look(&mut book, &[r"else\b.txt"], 150_005);
        assert_eq!(room.says(r"else\b.txt"), ["three", "one and two", "one"]);
        // On another drive it has another number, but it looks the same.
        fs::copy(room.0.join(r"else\b.txt"), room.0.join(r"mine\c.txt")).unwrap();
        fs::remove_file(room.0.join(r"else\b.txt")).unwrap();
        room.look(&mut book, &[r"mine\c.txt"], 150_006);
        assert_eq!(room.says(r"mine\c.txt").len(), 3);
        // A copy is a document of its own, and the other one keeps its versions.
        fs::copy(room.0.join(r"mine\c.txt"), room.0.join(r"mine\d.txt")).unwrap();
        room.look(&mut book, &[r"mine\c.txt", r"mine\d.txt"], 150_007);
        assert_eq!((room.says(r"mine\c.txt").len(), room.says(r"mine\d.txt").len()), (3, 1));
        // Without its list, all of it is found again.
        let mut lost = on(150_008);
        room.look(&mut lost, &[r"mine\c.txt", r"mine\d.txt"], 150_008);
        assert_eq!((lost.docs.len(), lost.docs.values().all(|d| d.gone == 0)), (2, true));
    }

    #[test]
    fn gone_for_a_month_or_only_out_of_sight() {
        let room = Room::new("gone");
        let mut book = on(150_000);
        room.put(r"mine\a.txt", "one", 149_000);
        room.put(r"mine\b.txt", "two", 149_000);
        room.look(&mut book, &[r"mine\a.txt", r"mine\b.txt"], 150_000);
        fs::remove_file(room.0.join(r"mine\a.txt")).unwrap();
        room.look(&mut book, &[], 150_001);
        room.look(&mut book, &[], 150_030);
        assert_eq!((room.says(r"mine\a.txt").len(), room.says(r"mine\b.txt").len()), (1, 1));
        room.look(&mut book, &[], 150_032);
        assert_eq!((room.says(r"mine\a.txt").len(), room.says(r"mine\b.txt").len(), book.docs.len()), (0, 1, 1));
    }

    #[test]
    fn never_more_room_than_it_was_given() {
        let room = Room::new("room");
        let mut book = on(150_000);
        let names: Vec<String> = (0..12).map(|n| format!(r"mine\{n}.txt")).collect();
        let names: Vec<&str> = names.iter().map(|n| &n[..]).collect();
        // A quarter of 400 is 100. What was there before only fills 80 of it, the newest first.
        for (n, name) in names.iter().enumerate() {
            room.put(name, &format!("{n:010}"), 149_000 + n as u64);
        }
        let held = |room: &Room| all(&room.at("own")).iter().map(|k| k.size).sum::<u64>();
        room.with(&mut book, &names, 150_000, 400);
        assert_eq!((held(&room), room.says(names[11]).len(), room.says(names[0]).len()), (80, 1, 0));
        // What is written from now on is kept, and the oldest go for it. They do not come back in the next round.
        for day in 1..6 {
            room.put(names[11], &format!("{day:010}"), 150_000 + day);
            room.with(&mut book, &names, 150_001 + day, 400 - held(&room));
        }
        assert!(held(&room) <= 100, "{}", held(&room));
        assert_eq!(room.says(names[11])[0], format!("{:010}", 5));
        let before = all(&room.at("own")).len();
        assert_eq!(room.with(&mut book, &names, 150_010, 400 - held(&room)), (false, false));
        assert_eq!(all(&room.at("own")).len(), before);
        // One document alone never takes more than a fifth.
        assert!(room.says(names[11]).len() <= 2);
    }

    #[test]
    fn the_least_telling_go_first() {
        let one = |saved: u64| Kept { at: Vec::new(), id: 1, saved, size: 1, time: saved };
        // Three on one old day, and some of today.
        let there: Vec<Kept> = [1000, 999, 998, 503, 502, 501, 100].map(one).to_vec();
        assert_eq!(least(&there, 1001), Some(4));
        assert_eq!((least(&there[..1], 1001), least(&there[..2], 1001)), (None, Some(1)));
    }

    #[test]
    fn only_documents() {
        for yes in ["plan.docx", "Budget.XLSX", "talk.pptx", "scan.pdf", "notes.txt", "idea.md", "list.csv", "old.doc"] {
            assert!(is_kept(yes), "{yes}");
        }
        for no in ["beach.jpg", "film.mp4", "a.log", "main.rs", "page.html", "app.exe", "all.zip", "none", "settings.ini"] {
            assert!(!is_kept(no), "{no}");
        }
        assert_eq!(unpack(b"Speed Files versions 1\n"), None);
        assert_eq!(unpack(b""), None);
    }
}
