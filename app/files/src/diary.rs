//! Remembers what went away, so that "Where did it go?" has an answer: it was moved or got another name, it is in the
//! recycle bin, or it is gone. Kept are only names, places, sizes and dates, next to the list of the drives, and never
//! anything that was in a file. The person can turn it off, and then all of it is forgotten.

use crate::kept;
use crate::net::{Net, One};
use speed_base::index::{BURIED, FOLDER, GONE, HIDDEN, Id, Index, LINK, QUIET, TOP};
use speed_base::lost::{Inner, Lost, inside};
use speed_base::names;
use speed_base::recent::{Used, recent};
use speed_base::shelf::Shelf;
use speed_base::windows::{ARRIVED, DELETED, Drive, DriveKind, LEFT, Numbered, Numbers, Reached, journal, now, number_of, reached};
use speed_change::{Path, Step, is_in, join, name_of, parent};
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

const FILE: &str = "Speed Files gone.bin";
/// The first letters of the file. The number goes up when what comes after them changes.
const HEAD: &[u8] = b"Speed Files gone 2\n";
/// The same without what Windows says about each.
const OLD_HEAD: &[u8] = b"Speed Files gone 1\n";
/// So many things that went are remembered, and so many files that went along in a folder. The oldest are forgotten first.
const MOST: usize = 20_000;
const MOST_INSIDE: usize = 20_000;
/// It is written this long after something went, so that many at once are written once.
const LATER: Duration = Duration::from_secs(30);
/// Under another name and in another folder, a file with a date of whole seconds has to be at least this big to be known again.
const TELLING: u64 = 4096;
/// The journal of a drive is read from this long before something was missed.
const EARLIER: u64 = 6_000_000_000; // ten minutes
/// From a folder that is gone, so many files are looked for elsewhere, to find out where it is.
const ASKED: usize = 60;

/// What became of it.
#[derive(Clone, Debug, PartialEq)]
pub enum Now {
    /// The same thing is there now.
    Here(Path),
    /// It is in the recycle bin, alone or with the folder it was in. This is what has to be undone to get it back.
    Bin(Step),
    /// It was deleted for good, but the safety net holds it: where each file goes, and its second name.
    Net(Vec<(Path, Path)>),
    Lost,
}

/// One thing that is not where it was.
#[derive(Clone, Debug, PartialEq)]
pub struct Gone {
    pub path: Path,
    pub folder: bool,
    pub size: u64,
    pub time: u64,
    /// When it was missed. If `since` is not 0, it went at some time between the two.
    pub seen: u64,
    pub since: u64,
    pub fate: Now,
    /// It went along with the folder it was in.
    pub along: bool,
    /// Windows says that it was deleted.
    pub deleted: bool,
    /// It was on a drive that is not plugged in.
    pub away: bool,
    /// Its name in small letters, for finding.
    plain: Vec<u8>,
}

/// All there is to show, the newest first.
#[derive(Debug, Default, PartialEq)]
pub struct Seen {
    /// When it began to remember. 0 while it does not.
    pub start: u64,
    pub gone: Vec<Gone>,
    /// What went along in folders.
    pub along: Vec<Gone>,
}

impl Gone {
    /// Whether it is somewhere else now with its old name, so that everybody finds it anyway.
    pub fn is_easy(&self) -> bool {
        matches!(&self.fate, Now::Here(at) if plain(name_of(at)) == plain(name_of(&self.path)))
    }

    /// Where it is now, in a few words.
    pub fn says(&self) -> String {
        let text = String::from_utf16_lossy;
        match &self.fate {
            Now::Here(at) if self.is_easy() => format!("now in {}", text(name_of(parent(at).unwrap_or_default()))),
            Now::Here(at) if parent(at) == parent(&self.path) => format!("now called {}", text(name_of(at))),
            Now::Here(at) => format!("now {} in {}", text(name_of(at)), text(name_of(parent(at).unwrap_or_default()))),
            Now::Bin(Step::Binned { from, .. }) if self.along => format!("in the bin with {}", text(name_of(from))),
            Now::Bin(_) => "in the bin".into(),
            Now::Net(_) => "in the safety net".into(),
            Now::Lost if self.deleted => "deleted".into(),
            Now::Lost if self.away => "drive not plugged in".into(),
            Now::Lost => "not found".into(),
        }
    }
}

impl Seen {
    /// Those with all of these words in their names, and how many there are.
    pub fn find(&self, typed: &[u16], within: &[u16], most: usize, counts: impl Fn(&Gone) -> bool) -> (Vec<&Gone>, usize) {
        let plain = plain(typed);
        let words: Vec<&[u8]> = plain.split(|&c| c == b' ').filter(|w| !w.is_empty()).collect();
        let fits = |g: &&Gone| (within.is_empty() || is_in(&g.path, within)) && words.iter().all(|w| g.plain.windows(w.len()).any(|part| part == *w)) && counts(g);
        let mut found: Vec<&Gone> = if words.is_empty() { Vec::new() } else { self.gone.iter().chain(&self.along).filter(fits).collect() };
        found.sort_by_key(|g| (g.along, std::cmp::Reverse(g.seen)));
        let all = found.len();
        found.truncate(most);
        (found, all)
    }
}

fn plain(name: &[u16]) -> Vec<u8> {
    let mut plain = Vec::new();
    names::push_plain(name, &mut plain);
    plain
}

#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub lost: Lost,
    /// Where it was found the last time. It may have been worked on since, and then nothing else tells that it is the same.
    now: Path,
    /// The number its drive gave it, or 0. With that, Windows can say where it is, whatever it is called.
    number: u64,
    deleted: bool,
    /// Windows was asked already what became of it.
    asked: bool,
    /// The drive it was on is not plugged in.
    away: bool,
}

impl Event {
    fn new(lost: Lost) -> Event {
        Event { lost, now: Vec::new(), number: 0, deleted: false, asked: false, away: false }
    }

    /// Something that Windows wrote down before anybody watched here.
    pub fn from_before(lost: Lost, number: u64, deleted: bool) -> Event {
        Event { number, deleted, asked: true, ..Event::new(lost) }
    }

    #[cfg(test)]
    pub fn tells(&self) -> (&Lost, u64, bool) {
        (&self.lost, self.number, self.deleted)
    }
}

/// So that another one of us can read them.
pub fn pack_events(events: Vec<Event>) -> Vec<u8> {
    Book { start: 1, events, ..Book::default() }.pack()
}

/// What is written down.
#[derive(Debug, Default)]
struct Book {
    /// Whether anything is remembered at all.
    on: bool,
    start: u64,
    /// Everything that went before this was forgotten on purpose.
    forgotten: u64,
    events: Vec<Event>,
    /// What Windows noted about files from before was gone through.
    looked_back: bool,
    loaded: bool,
    /// Something is not written yet, since then.
    dirty: Option<Instant>,
    /// They are there again, so what another window wrote about them does not count.
    back: HashSet<Path>,
    /// Goes up with every change.
    turn: u64,
}

#[derive(Default)]
struct Shared {
    /// The same as in the book, for those who cannot wait for it.
    on: AtomicBool,
    book: Mutex<Book>,
    /// Somebody wants to see it.
    asked: Mutex<bool>,
    wake: Condvar,
    /// None until it was worked out for the first time.
    seen: Mutex<Option<Arc<Seen>>>,
}

#[derive(Clone, Default)]
pub struct Diary(Arc<Shared>);

#[cfg(test)]
impl Diary {
    /// As if this had been worked out.
    pub fn show(&self, seen: Seen) {
        *self.0.seen.lock().unwrap() = Some(Arc::new(seen));
    }
}

#[cfg(test)]
impl Gone {
    pub fn made_up(path: Path, now: Now, seen: u64) -> Gone {
        Gone { plain: plain(name_of(&path)), path, folder: false, size: 5000, time: 1, seen, since: 0, fate: now, along: false, deleted: false, away: false }
    }
}

impl Diary {
    pub fn new(on: bool) -> Diary {
        let diary = Diary::default();
        diary.0.book.lock().unwrap().on = on;
        diary.0.on.store(on, Relaxed);
        diary
    }

    /// From now on it works in the background, and says when there is something new to see.
    pub fn open(&self, shelf: Arc<Shelf>, net: Net, tell: impl Fn() + Send + 'static) {
        let shared = self.0.clone();
        std::thread::spawn(move || {
            let mut notes = Notes::default();
            let mut worked = None;
            let mut ticks = Ticks::default();
            loop {
                let asked = {
                    let asked = shared.asked.lock().unwrap();
                    *shared.wake.wait_timeout_while(asked, LATER, |asked| !*asked).unwrap().0
                };
                if shelf.is_opening() || shelf.is_counting() {
                    std::thread::sleep(Duration::from_millis(100));
                    continue; // whoever asked still waits
                }
                let mut book = shared.book.lock().unwrap();
                book.load();
                book.add(shelf.lost());
                let drives = shelf.drives();
                book.meet(&drives);
                if !shelf.is_checking() && book.on {
                    if !std::mem::replace(&mut book.looked_back, true) {
                        let used = recent();
                        book.look_back(used, &shelf.index.read().unwrap(), &drives);
                    }
                    if book.events.iter().any(|e| !e.asked && !e.away) {
                        book.leave_out_what_is_there(&shelf.index.read().unwrap());
                        book.ask_windows(&drives, &ticks);
                    }
                    ticks.mark(&drives);
                }
                if book.dirty.is_some_and(|since| since.elapsed() >= LATER) {
                    if !shelf.is_checking() {
                        book.leave_out_what_is_there(&shelf.index.read().unwrap());
                    }
                    book.save();
                }
                if !asked {
                    continue;
                }
                *shared.asked.lock().unwrap() = false;
                let stamp = (shelf.index.read().unwrap().changes(), book.turn, shelf.is_checking(), net.changes());
                if worked == Some(stamp) {
                    continue;
                }
                notes.read(&shelf);
                // A drive may have to wake up to answer, and nobody else should have to wait for that.
                let asks: Vec<(u16, u64)> = {
                    let index = shelf.index.read().unwrap();
                    book.events.iter().filter(|e| e.number != 0 && !e.away && (e.now.is_empty() || index.lookup(&e.now).is_none())).map(|e| (e.lost.path[0], e.number)).collect()
                };
                let numbers: HashMap<u16, Numbers> = drives.iter().filter_map(|d| Some((d.letter as u16, Numbers::new(d.letter)?))).collect();
                let answers: HashMap<(u16, u64), Numbered> = asks.into_iter().filter_map(|key| Some((key, numbers.get(&key.0)?.ask(key.1)))).collect();
                let held: Vec<One> = net.gone().into_iter().filter(|o| speed_change::net::names(&o.link) == Some(1)).collect();
                let fresh = {
                    let index = shelf.index.read().unwrap();
                    if !shelf.is_checking() {
                        book.leave_out_what_is_there(&index);
                    }
                    let ask = |path: &[u16], number: u64| answers.get(&(path[0], number)).cloned().unwrap_or(Numbered::Silent);
                    work_out(&mut book, &index, &notes.all, &ask, &|path, size, time, number| net.of(path, size, time, number), &held)
                };
                worked = Some((stamp.0, book.turn, stamp.2, stamp.3));
                drop(book);
                let mut seen = shared.seen.lock().unwrap();
                if seen.as_deref() != Some(&fresh) {
                    *seen = Some(Arc::new(fresh));
                    drop(seen);
                    tell();
                }
                // A PC on which much goes on is not kept busy by a page that is only looked at.
                std::thread::sleep(Duration::from_millis(250));
            }
        });
    }

    /// What is known right now. If more comes to light, it is told.
    pub fn seen(&self) -> Option<Arc<Seen>> {
        *self.0.asked.lock().unwrap() = true;
        self.0.wake.notify_one();
        self.0.seen.lock().unwrap().clone()
    }

    pub fn is_on(&self) -> bool {
        self.0.on.load(Relaxed)
    }

    /// Starts to remember, or stops and forgets everything.
    pub fn turn(&self, on: bool, shelf: &Shelf) {
        shelf.heed(on);
        self.0.on.store(on, Relaxed);
        kept::forget_sticks();
        let mut book = self.0.book.lock().unwrap();
        *book = Book { on, start: if on { now() } else { 0 }, forgotten: now(), looked_back: true, loaded: true, turn: book.turn + 1, ..Book::default() };
        book.write();
        // What was only known from the memory is not shown one moment longer.
        *self.0.seen.lock().unwrap() = None;
    }

    /// Takes in what a helper read from Windows' journals. Gives how many of these were not known, and when the first of all
    /// went. None if it cannot be read.
    pub fn further(&self, bytes: &[u8], shelf: &Shelf) -> Option<(usize, u64)> {
        let more = unpack(bytes)?.events;
        let mut book = self.0.book.lock().unwrap();
        book.load();
        let drives = shelf.drives();
        let me: Path = std::env::var_os("USERPROFILE").map(|me| std::os::windows::ffi::OsStrExt::encode_wide(&*me).collect()).unwrap_or_default();
        let said = book.further(more, &shelf.index.read().unwrap(), &drives, &me);
        if book.dirty.is_some() {
            book.save();
        }
        drop(book);
        self.seen();
        Some(said)
    }

    /// Writes what is not written yet. For when the app closes, and before the list of the drives is written.
    pub fn put_away(&self, shelf: &Shelf) {
        let mut book = self.0.book.lock().unwrap();
        book.load();
        book.add(shelf.lost());
        if book.dirty.is_some() {
            book.save();
        }
    }
}

/// Files that apps make for themselves while they work. They always go again.
pub fn is_passing(name: &[u16]) -> bool {
    const START: [&str; 3] = ["~$", "~wrl", ".~lock"];
    const END: [&str; 12] = [".tmp", ".temp", ".crdownload", ".part", ".partial", ".download", ".opdownload", ".lock", ".lck", "-journal", "-wal", "-shm"];
    let name = String::from_utf8_lossy(&plain(name)).into_owned();
    START.iter().any(|s| name.starts_with(s)) || END.iter().any(|e| name.ends_with(e)) || name.contains(" (not finished")
}

impl Book {
    fn load(&mut self) {
        if std::mem::replace(&mut self.loaded, true) || !self.on {
            return;
        }
        match kept::read(FILE).and_then(|bytes| unpack(&bytes)) {
            Some(old) if old.start > 0 => (self.start, self.forgotten, self.events, self.looked_back) = (old.start, old.forgotten, old.events, old.looked_back),
            _ => {
                self.start = now();
                self.dirty = Some(Instant::now());
            }
        }
        self.turn += 1;
    }

    fn add(&mut self, lost: Vec<Lost>) {
        if !self.on {
            return;
        }
        // An empty file or folder is no loss.
        let mut new: Vec<Lost> = lost.into_iter().filter(|l| if l.folder { l.files > 0 } else { l.size > 0 && !is_passing(name_of(&l.path)) }).collect();
        // The list of the drives may be older than this book. What was seen going since then is missed there once more, and
        // what was forgotten since then must stay forgotten.
        let known: HashMap<&[u16], u64> = self.events.iter().map(|e| (&e.lost.path[..], e.lost.seen)).collect();
        new.retain(|l| l.since == 0 || (l.since >= self.forgotten && known.get(&l.path[..]).is_none_or(|&seen| seen < l.since)));
        if new.is_empty() {
            return;
        }
        let paths: HashSet<&[u16]> = new.iter().map(|l| &l.path[..]).collect();
        self.events.retain(|e| !paths.contains(&e.lost.path[..]));
        self.back.retain(|p| !paths.contains(&p[..]));
        self.events.extend(new.into_iter().map(Event::new));
        self.keep_small();
        self.changed();
    }

    /// A drive that can be pulled out may have another letter now, or not be here at all.
    fn meet(&mut self, drives: &[Drive]) {
        let mut any = false;
        for e in self.events.iter_mut().filter(|e| e.lost.drive != 0) {
            let letter = drives.iter().find(|d| d.serial == e.lost.drive).map(|d| d.letter as u16);
            any |= e.away != letter.is_none();
            e.away = letter.is_none();
            if let Some(letter) = letter.filter(|&l| l != e.lost.path[0]) {
                if e.now.first() == Some(&e.lost.path[0]) {
                    e.now[0] = letter;
                }
                e.lost.path[0] = letter;
                any = true;
            }
        }
        self.turn += any as u64;
    }

    /// Files that were opened some time before anybody watched, and that are not there any more. Windows keeps a short
    /// list of those by itself.
    fn look_back(&mut self, used: Vec<Used>, index: &Index, drives: &[Drive]) {
        let known: HashSet<Path> = self.events.iter().map(|e| e.lost.path.clone()).collect();
        for mut u in used {
            u.path.iter_mut().take(1).for_each(|letter| *letter &= !32);
            let Some(drive) = drives.iter().find(|d| u.path.first() == Some(&(d.letter as u16)) && matches!(d.kind, DriveKind::Fixed | DriveKind::Removable)) else { continue };
            if u.used <= self.forgotten || known.contains(&u.path) || index.lookup(&u.path).is_some() || is_passing(name_of(&u.path)) || (!u.folder && u.size == 0) || is_nobodys(&u.path, index) {
                continue;
            }
            let lost = Lost { path: u.path, folder: u.folder, size: u.size, time: u.time, seen: u.used, since: u.used, files: 0, inside: Vec::new(), drive: if drive.can_leave { drive.serial } else { 0 } };
            self.events.push(Event { number: u.number, ..Event::new(lost) });
        }
        self.changed();
    }

    /// What Windows wrote down before anybody watched here, and what of it nobody knew. `me` is the person's own folder:
    /// what other people on this PC had is not told.
    fn further(&mut self, more: Vec<Event>, index: &Index, drives: &[Drive], me: &[u16]) -> (usize, u64) {
        let mut known: HashMap<Vec<u8>, usize> = self.events.iter().enumerate().map(|(n, e)| (plain(&e.lost.path), n)).collect();
        let first = more.iter().map(|e| e.lost.seen).min().unwrap_or_default();
        let people = parent(me).unwrap_or_default().to_vec();
        let mut finder = Finder::new(index);
        let mut new = 0;
        for e in more {
            let path = &e.lost.path;
            let theirs = is_in(path, &people) && !is_in(path, me) && !is_in(path, &join(&people, &"Public".encode_utf16().collect::<Path>()));
            if !self.on || theirs || e.lost.seen <= self.forgotten || !drives.iter().any(|d| d.letter as u16 == path[0]) || finder.find(path).is_some() || is_nobodys(path, index) {
                continue;
            }
            match known.get(&plain(path)) {
                // Of this it was only known when it was opened last, and now it is known when it went.
                Some(&n) if self.events[n].lost.since == self.events[n].lost.seen => {
                    let old = &self.events[n].lost;
                    let (size, time) = if e.lost.size > 0 { (e.lost.size, e.lost.time) } else { (old.size, old.time) };
                    self.events[n] = Event { lost: Lost { size, time, ..e.lost }, ..e };
                }
                Some(_) => {}
                None => {
                    known.insert(plain(path), self.events.len());
                    self.events.push(e);
                    new += 1;
                }
            }
        }
        self.changed();
        self.keep_small();
        (new, first)
    }

    /// Windows writes down in the journal of a drive which file left which folder, and which was deleted. It says no names,
    /// but the numbers of the files, and those lead to where they are now.
    fn ask_windows(&mut self, drives: &[Drive], ticks: &Ticks) {
        for d in drives {
            let mine = |e: &Event| !e.asked && !e.away && e.lost.path[0] == d.letter as u16;
            let all: Vec<usize> = (0..self.events.len()).filter(|&n| mine(&self.events[n])).collect();
            if all.is_empty() {
                continue;
            }
            all.iter().for_each(|&n| self.events[n].asked = true);
            self.changed();
            let Some(numbers) = Numbers::new(d.letter).filter(|_| d.system == "NTFS") else { continue };
            let mut folders: HashMap<Path, u64> = HashMap::new();
            for &n in &all {
                let up = parent(&self.events[n].lost.path).unwrap_or_default();
                folders.entry(up.to_vec()).or_insert_with(|| number_of(&if up.len() == 2 { [up, &[92]].concat() } else { up.to_vec() }));
            }
            let mut left: HashMap<u64, Vec<Left>> = folders.values().filter(|&&n| n != 0).map(|&n| (n, Vec::new())).collect();
            let known: HashSet<u64> = all.iter().map(|&n| self.events[n].number).filter(|&n| n != 0).collect();
            let mut ends: HashMap<u64, (u64, bool)> = HashMap::new();
            let first = all.iter().map(|&n| { let l = &self.events[n].lost; if l.since > 0 { l.since } else { l.seen } }).min().unwrap_or_default();
            journal(d.letter, ticks.before(d.letter, first.saturating_sub(EARLIER)), false, |line| {
                if line.why & (LEFT | DELETED) == 0 || line.why & (DELETED | ARRIVED) == ARRIVED {
                    return;
                }
                let gone = line.why & DELETED != 0;
                if known.contains(&line.number) {
                    ends.insert(line.number, (line.time, gone));
                }
                if let Some(all) = left.get_mut(&line.parent) {
                    // The same change is written down more than once until the file is closed.
                    all.retain(|l| l.number != line.number);
                    all.push(Left { number: line.number, time: line.time, folder: line.attributes & 0x10 != 0, gone });
                }
            });
            let mut of: HashMap<u64, Vec<usize>> = HashMap::new();
            for &n in &all {
                let e = &mut self.events[n];
                if e.number != 0 {
                    let is = numbers.ask(e.number);
                    e.deleted = is == Numbered::Gone;
                    if let Some(&(time, _)) = ends.get(&e.number) {
                        (e.lost.seen, e.lost.since) = (time, 0);
                    }
                    if is != Numbered::Silent {
                        continue;
                    }
                }
                of.entry(folders[parent(&e.lost.path).unwrap_or_default()]).or_default().push(n);
            }
            for (folder, events) in of {
                let Some(left) = left.get(&folder) else { continue };
                settle(&mut self.events, &events, left, &numbers);
            }
        }
    }

    fn changed(&mut self) {
        self.turn += 1;
        self.dirty.get_or_insert_with(Instant::now);
    }

    fn keep_small(&mut self) {
        self.events.sort_by_key(|e| e.lost.seen);
        self.events.drain(..self.events.len().saturating_sub(MOST));
        let mut room = MOST_INSIDE;
        for e in self.events.iter_mut().rev() {
            e.lost.inside.truncate(room);
            room -= e.lost.inside.len();
        }
    }

    /// Many apps write a file anew and give it the old name, so for a moment it was away. It is not gone.
    fn leave_out_what_is_there(&mut self, index: &Index) {
        let mut finder = Finder::new(index);
        let there = |e: &Event, finder: &mut Finder| {
            let Some(id) = Some(&e.lost.path).filter(|_| !e.away).and_then(|p| finder.find(p)) else { return false };
            // An app may have made the folder again, but with nothing in it.
            index.get(id).is(FOLDER) == e.lost.folder && (!e.lost.folder || e.lost.inside.is_empty() || e.lost.inside.iter().take(8).any(|i| index.lookup(&join(&e.lost.path, &i.way)).is_some()))
        };
        let (back, still): (Vec<Event>, Vec<Event>) = std::mem::take(&mut self.events).into_iter().partition(|e| there(e, &mut finder));
        self.events = still;
        if !back.is_empty() {
            self.back.extend(back.into_iter().map(|e| e.lost.path));
            self.changed();
        }
    }

    /// Another window may have written something in the meantime.
    fn save(&mut self) {
        if let Some(disk) = kept::read(FILE).and_then(|bytes| unpack(&bytes)) {
            self.join(disk);
        }
        self.write();
    }

    fn join(&mut self, other: Book) {
        self.forgotten = self.forgotten.max(other.forgotten);
        if other.start > 0 {
            self.start = self.start.min(other.start).max(self.forgotten);
        }
        self.looked_back |= other.looked_back;
        let forgotten = self.forgotten;
        self.events.retain(|e| e.lost.seen > forgotten);
        let have: HashSet<Path> = self.events.iter().map(|e| e.lost.path.clone()).collect();
        self.events.extend(other.events.into_iter().filter(|e| e.lost.seen > forgotten && !have.contains(&e.lost.path) && !self.back.contains(&e.lost.path)));
        self.keep_small();
        self.turn += 1;
    }

    fn write(&mut self) {
        if kept::write(FILE, &self.pack()) {
            self.dirty = None;
        }
    }

    fn pack(&self) -> Vec<u8> {
        let mut out = HEAD.to_vec();
        let text = |out: &mut Vec<u8>, text: &[u16]| {
            out.extend((text.len() as u32).to_le_bytes());
            out.extend(text.iter().flat_map(|c| c.to_le_bytes()));
        };
        [self.start, self.forgotten, self.looked_back as u64, self.events.len() as u64].iter().for_each(|n| out.extend(n.to_le_bytes()));
        for Event { lost, now, number, deleted, asked, .. } in &self.events {
            [*number, *deleted as u64 | (*asked as u64) << 1 | (lost.drive as u64) << 32, lost.folder as u64, lost.size, lost.time, lost.seen, lost.since, lost.files as u64, lost.inside.len() as u64].iter().for_each(|n| out.extend(n.to_le_bytes()));
            text(&mut out, &lost.path);
            text(&mut out, now);
            for i in &lost.inside {
                [i.size, i.time].iter().for_each(|n| out.extend(n.to_le_bytes()));
                text(&mut out, &i.way);
            }
        }
        out
    }
}

/// None if this is not whole, or not what we wrote.
fn unpack(bytes: &[u8]) -> Option<Book> {
    let old = bytes.starts_with(OLD_HEAD);
    let mut rest = bytes.strip_prefix(if old { OLD_HEAD } else { HEAD })?;
    let number = |rest: &mut &[u8]| {
        let (n, more) = rest.split_first_chunk::<8>()?;
        *rest = more;
        Some(u64::from_le_bytes(*n))
    };
    let text = |rest: &mut &[u8]| {
        let (n, more) = rest.split_first_chunk::<4>()?;
        let long = (u32::from_le_bytes(*n) as usize).checked_mul(2)?;
        let (text, more) = more.split_at_checked(long)?;
        *rest = more;
        Some(text.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect::<Path>())
    };
    let mut book = Book { start: number(&mut rest)?, forgotten: number(&mut rest)?, ..Book::default() };
    book.looked_back = !old && number(&mut rest)? != 0;
    for _ in 0..number(&mut rest)? {
        let (own, marks) = if old { (0, 0) } else { (number(&mut rest)?, number(&mut rest)?) };
        let [folder, size, time, seen, since, files, all] = [(); 7].map(|_| number(&mut rest));
        let mut lost = Lost { path: text(&mut rest)?, folder: folder? != 0, size: size?, time: time?, seen: seen?, since: since?, files: files? as u32, inside: Vec::new(), drive: (marks >> 32) as u32 };
        let now = text(&mut rest)?;
        for _ in 0..all? {
            let (size, time) = (number(&mut rest)?, number(&mut rest)?);
            lost.inside.push(Inner { size, time, way: text(&mut rest)? });
        }
        let whole = |p: &[u16]| matches!(p, [_, 58, 92, _, ..]) && !p.contains(&0);
        if whole(&lost.path) && (now.is_empty() || whole(&now)) {
            book.events.push(Event { now, number: own, deleted: marks & 1 != 0, asked: marks & 2 != 0, ..Event::new(lost) });
        }
    }
    rest.is_empty().then_some(book)
}

// ---------- What Windows wrote down ----------

/// Something that was in a folder and left it, or was deleted there.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Left {
    number: u64,
    time: u64,
    folder: bool,
    gone: bool,
}

/// How far the journals were at some moments, so that not all of them has to be read each time.
#[derive(Default)]
struct Ticks(Vec<(u64, char, Reached)>);

impl Ticks {
    fn mark(&mut self, drives: &[Drive]) {
        let time = now();
        // One for each drive and minute is enough, and an hour of them.
        if self.0.last().is_some_and(|t| time.saturating_sub(t.0) < 600_000_000) {
            return;
        }
        self.0.retain(|t| time.saturating_sub(t.0) < 36_000_000_000);
        self.0.extend(drives.iter().filter_map(|d| Some((time, d.letter, reached(d.letter)?))));
    }

    /// From where on all is written that happened after this time. Nothing if that is not known, and then all of it is read.
    fn before(&self, letter: char, time: u64) -> Reached {
        self.0.iter().rfind(|t| t.1 == letter && t.0 <= time).map(|t| t.2).unwrap_or_default()
    }
}

/// Finds out which of the things that left a folder is which of those that are missed from it.
fn settle(events: &mut [Event], missed: &[usize], left: &[Left], numbers: &Numbers) {
    let mut missed = missed.to_vec();
    // Those that are still somewhere. What only got the old name back is not one of them.
    let (mut alive, mut dead) = (Vec::new(), Vec::new());
    for l in left {
        match if l.gone { Numbered::Gone } else { numbers.ask(l.number) } {
            Numbered::Gone => dead.push(*l),
            Numbered::At { path, folder, size, time } if missed.iter().all(|&n| events[n].lost.path != path) => alive.push((*l, path, folder, size, time)),
            _ => {}
        }
    }
    let found = |e: &mut Event, l: &Left| {
        e.number = l.number;
        (e.lost.seen, e.lost.since) = (l.time, 0);
    };
    let same_end = |a: &[u16], b: &[u16]| { let end = |p: &[u16]| { let n = plain(name_of(p)); n.iter().rposition(|&c| c == b'.').map(|at| n[at..].to_vec()) }; end(a) == end(b) };
    missed.retain(|&n| {
        let e = &mut events[n];
        let is = |a: &(Left, Path, bool, u64, u64)| a.2 == e.lost.folder && if a.2 { a.4 == e.lost.time || e.lost.inside.iter().take(3).any(|i| number_of(&join(&a.1, &i.way)) != 0) } else { (a.3, a.4) == (e.lost.size, e.lost.time) };
        let Some(at) = alive.iter().position(is) else { return true };
        found(e, &alive.swap_remove(at).0);
        false
    });
    for folder in [false, true] {
        let rest: Vec<usize> = missed.iter().copied().filter(|&n| events[n].lost.folder == folder).collect();
        let gone: Vec<&Left> = dead.iter().filter(|l| l.folder == folder).collect();
        let still: Vec<_> = alive.iter().filter(|a| a.2 == folder).collect();
        match (&rest[..], &gone[..], &still[..]) {
            // It was worked on after it got another name, so it has another size and date. But nothing else left.
            ([n], [], [one]) if folder || same_end(&events[*n].lost.path, &one.1) => found(&mut events[*n], &one.0),
            // As many were deleted as are missed. Which was when is only known if it was one, or all at once.
            (rest, gone, _) if !rest.is_empty() && gone.len() >= rest.len() => {
                let (first, last) = gone.iter().fold((u64::MAX, 0), |all, l| (all.0.min(l.time), all.1.max(l.time)));
                for &n in rest {
                    events[n].deleted = true;
                    if last - first < 600_000_000 {
                        (events[n].lost.seen, events[n].lost.since) = (last, 0);
                    }
                }
            }
            _ => {}
        }
    }
}

/// Whether a place belongs to Windows, to an app or to a tool, or does not show. What is not there any more goes by the
/// folder above it.
fn is_nobodys(path: &[u16], index: &Index) -> bool {
    let mut up = parent(path);
    while let Some(at) = up {
        if let Some(id) = index.lookup(at) {
            return index.get(id).is(HIDDEN | QUIET | BURIED);
        }
        if name_of(at).first().is_some_and(|&c| c == 46 || c == 36) || plain(name_of(at)) == b"node_modules" {
            return true;
        }
        up = parent(at);
    }
    false
}

// ---------- The recycle bin ----------

/// One thing in the bin.
#[derive(Clone, Debug, PartialEq)]
struct Note {
    from: Path,
    /// Where it lies now, under a name that Windows made up.
    bin: Path,
    folder: bool,
    size: u64,
    time: u64,
    deleted: u64,
    inside: Vec<Inner>,
}

/// What Windows wrote about each thing in the bin. That never changes, so each is read once.
#[derive(Default)]
struct Notes {
    read: HashMap<Path, Option<(Path, u64)>>,
    all: Vec<Note>,
}

/// What is in the bins of all drives, as far as this person may see it.
fn bins(index: &Index) -> Vec<Id> {
    index.inside(TOP).filter_map(|drive| index.inside(drive).find(|&id| index.plain(id) == b"$recycle.bin")).collect()
}

impl Notes {
    fn read(&mut self, shelf: &Shelf) {
        self.all.clear();
        let mut known = HashMap::new();
        let found: Vec<(Path, Note)> = {
            let index = shelf.index.read().unwrap();
            let mut found = Vec::new();
            for folder in bins(&index).into_iter().flat_map(|bin| index.inside(bin)).filter(|&id| index.get(id).is(FOLDER)) {
                let notes: HashSet<&[u8]> = index.inside(folder).map(|id| index.name(id)).filter(|n| n.starts_with(b"$I")).collect();
                for id in index.inside(folder) {
                    let mut name = index.name(id).to_vec();
                    if !name.starts_with(b"$R") {
                        continue;
                    }
                    name[1] = b'I';
                    if notes.contains(&name[..]) {
                        let e = index.get(id);
                        let bin = crate::page::path(&index, id);
                        let mut note = bin.clone();
                        let at = note.len() - name_of(&bin).len() + 1;
                        note[at] = b'I' as u16;
                        found.push((note, Note { from: Vec::new(), bin, folder: e.is(FOLDER), size: e.size, time: e.time, deleted: 0, inside: inside(&index, id).1 }));
                    }
                }
            }
            found
        };
        for (path, mut note) in found {
            let words = self.read.remove(&path).unwrap_or_else(|| std::fs::read(std::path::PathBuf::from(OsString::from_wide(&path))).ok().and_then(|bytes| from_note(&bytes)));
            if let Some((from, deleted)) = &words {
                (note.from, note.deleted) = (from.clone(), *deleted);
                self.all.push(note);
            }
            known.insert(path, words);
        }
        self.read = known;
    }
}

/// Where it was, and when it was deleted. There are two kinds: since Windows 10 the length of the name comes before it.
fn from_note(bytes: &[u8]) -> Option<(Path, u64)> {
    let number = |at: usize| Some(u64::from_le_bytes(*bytes.get(at..)?.first_chunk()?));
    let name = match number(0)? {
        1 => bytes.get(24..)?,
        2 => bytes.get(28..)?,
        _ => return None,
    };
    let name: Path = name.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).take_while(|&c| c != 0).collect();
    matches!(&name[..], [_, 58, 92, _, ..]).then_some((name, number(16)?))
}

// ---------- What became of each ----------

/// Looks up very many paths. All that are in one folder take one walk through it.
struct Finder<'a> {
    index: &'a Index,
    folders: HashMap<Path, HashMap<&'a [u8], Id>>,
}

impl<'a> Finder<'a> {
    fn new(index: &'a Index) -> Finder<'a> {
        Finder { index, folders: HashMap::new() }
    }

    fn find(&mut self, path: &[u16]) -> Option<Id> {
        let up = parent(path)?;
        if !self.folders.contains_key(up) {
            let index = self.index;
            let names = index.lookup(up).map(|id| index.inside(id).map(|id| (index.plain(id), id)).collect()).unwrap_or_default();
            self.folders.insert(up.to_vec(), names);
        }
        self.folders[up].get(&plain(name_of(path))[..]).copied()
    }
}

/// Every file on the drives that has the size and the date of one of these.
struct Alike<'a> {
    index: &'a Index,
    found: HashMap<(u64, u64), Vec<Id>>,
}

/// More files than this with the same size and date tell nothing.
const ALIKE: usize = 16;

impl<'a> Alike<'a> {
    fn new(index: &'a Index, wanted: impl Iterator<Item = (u64, u64)>) -> Alike<'a> {
        let mut found: HashMap<(u64, u64), Vec<Id>> = wanted.filter(|w| w.0 > 0 && w.1 > 0).map(|w| (w, Vec::new())).collect();
        if found.is_empty() {
            return Alike { index, found };
        }
        // Almost no file is one of them, so most are passed by with one look.
        let place = |(size, time): (u64, u64)| ((time ^ size.rotate_left(17)).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 44) as usize;
        let mut some = vec![0u64; 1 << 14];
        found.keys().for_each(|w| some[place(*w) >> 6] |= 1 << (place(*w) & 63));
        // What lies in the recycle bin is not somewhere else, and the second names in the safety net are no place at all.
        let net: Vec<u8> = speed_change::net::NET.bytes().map(|c| c.to_ascii_lowercase()).collect();
        let nets = index.inside(TOP).filter_map(|drive| index.inside(drive).find(|&id| index.plain(id) == net));
        let bins: Vec<Id> = bins(index).into_iter().chain(nets).collect();
        for (id, e) in index.entries().iter().enumerate() {
            let key = (e.size, e.time);
            if e.flags & (FOLDER | LINK | GONE) == 0
                && some[place(key) >> 6] & 1 << (place(key) & 63) != 0
                && let Some(ids) = found.get_mut(&key)
                && ids.len() < ALIKE
                && !bins.iter().any(|&bin| index.is_within(id as Id, bin))
            {
                ids.push(id as Id);
            }
        }
        Alike { index, found }
    }

    fn of(&self, size: u64, time: u64) -> &[Id] {
        self.found.get(&(size, time)).map_or(&[], |ids| ids)
    }

    /// Where a file is now that was at `path`.
    fn file(&self, path: &[u16], size: u64, time: u64) -> Option<Path> {
        let index = self.index;
        let ids = self.of(size, time);
        let name = plain(name_of(path));
        let up = parent(path).unwrap_or_default();
        // The person's own places come first.
        let best = |ids: Vec<Id>| ids.into_iter().min_by_key(|&id| (index.get(id).flags & (HIDDEN | QUIET) != 0, id)).map(|id| crate::page::path(index, id));
        best(ids.iter().copied().filter(|&id| index.plain(id) == name).collect()).or_else(|| {
            // Under another name, only a date that is exact to a part of a second tells. Files from a zip or from a
            // camera have whole seconds, and then it has to be in the same folder still.
            let exact = !time.is_multiple_of(10_000_000);
            // Or it is the only one like it, not a small one, and of the same kind.
            let here = |id: Id| index.lookup(up) == Some(index.get(id).parent);
            let end = |name: &[u8]| name.iter().rposition(|&c| c == b'.').map(|at| name[at..].to_vec());
            let alone = |id: Id| ids.len() == 1 && size >= TELLING && end(index.plain(id)) == end(&name);
            best(ids.iter().copied().filter(|&id| exact || here(id) || alone(id)).collect())
        })
    }

    /// Where a folder is now, going by the files that were in it.
    fn folder(&self, path: &[u16], inside: &[Inner]) -> Option<Path> {
        // How many were found there, and how many of those deeper inside, which happens less by chance.
        let mut votes: HashMap<Path, (usize, usize)> = HashMap::new();
        let mut asked = 0;
        for i in inside.iter().filter(|i| i.size > 0 && i.time > 0).take(ASKED) {
            asked += 1;
            let way = plain(&i.way);
            for at in self.of(i.size, i.time).iter().map(|&id| crate::page::path(self.index, id)) {
                if let Some(cut) = at.len().checked_sub(i.way.len() + 1)
                    && at[cut] == 92
                    && plain(&at[cut + 1..]) == way
                {
                    let vote = votes.entry(at[..cut].to_vec()).or_default();
                    *vote = (vote.0 + 1, vote.1 + i.way.contains(&92) as usize);
                }
            }
        }
        // The one that has the same name still is meant first.
        let name = plain(name_of(path));
        let (best, n) = votes.into_iter().max_by_key(|(at, n)| (*n, plain(name_of(at)) == name, std::cmp::Reverse(at.clone())))?;
        (n.0 * 2 >= asked && parent(&best).is_some() && best != path).then_some(best)
    }
}

/// What Windows says about the number of a file that was at this place.
type Ask<'a> = &'a dyn Fn(&[u16], u64) -> Numbered;
/// The second name of a file in the safety net, by its place, size, date and number.
type Held<'a> = &'a dyn Fn(&[u16], u64, u64, u64) -> Option<Path>;

fn work_out(book: &mut Book, index: &Index, notes: &[Note], ask: Ask, held: Held, only_held: &[One]) -> Seen {
    let keys = book.events.iter().flat_map(|e| std::iter::once((e.lost.size, e.lost.time)).filter(|_| !e.lost.folder).chain(e.lost.inside.iter().map(|i| (i.size, i.time))));
    let alike = Alike::new(index, keys);
    let mut by_place: HashMap<Vec<u8>, Vec<usize>> = HashMap::new();
    notes.iter().enumerate().for_each(|(n, note)| by_place.entry(plain(&note.from)).or_default().push(n));
    let mut used = HashSet::new();
    let mut fates: HashMap<Path, Now> = HashMap::new();
    let mut seen = Seen { start: if book.on { book.start } else { 0 }, ..Seen::default() };
    let mut moved = false;
    // What went last comes first, so that where something went later is known already.
    book.events.sort_by_key(|e| std::cmp::Reverse(e.lost.seen));
    for Event { lost, now, number, deleted, away, .. } in &mut book.events {
        let own = |n: &&usize| notes[**n].folder == lost.folder && (lost.folder || (notes[**n].size, notes[**n].time) == (lost.size, lost.time)) && !used.contains(*n);
        let binned = by_place.get(&plain(&lost.path)).and_then(|all| all.iter().filter(own).max_by_key(|n| notes[**n].deleted).copied());
        // Something that is where it was found last does not have to be asked for again.
        let settled = !now.is_empty() && index.lookup(now).is_some_and(|id| index.get(id).is(FOLDER) == lost.folder);
        let is = if binned.is_some() || *number == 0 || *away || settled { Numbered::Silent } else { ask(&lost.path, *number) };
        if is == Numbered::Gone {
            (*number, *deleted, moved) = (0, true, true);
        }
        let binned = binned.or_else(|| if let Numbered::At { path, .. } = &is { notes.iter().enumerate().position(|(n, note)| note.bin == *path && !used.contains(&n)) } else { None });
        let numbered = if let Numbered::At { path, folder, .. } = is { Some(path).filter(|p| folder == lost.folder && *p != lost.path && binned.is_none()) } else { None };
        let found = if binned.is_some() { None } else if numbered.is_some() { numbered } else if settled && *number != 0 { Some(now.clone()) } else if lost.folder { alike.folder(&lost.path, &lost.inside) } else { alike.file(&lost.path, lost.size, lost.time) };
        let fate = if let Some(n) = binned {
            used.insert(n);
            Now::Bin(Step::Binned { from: notes[n].from.clone(), bin: notes[n].bin.clone() })
        } else if let Some(at) = found {
            if *now != at {
                now.clone_from(&at);
                moved = true;
            }
            Now::Here(at)
        } else if now.is_empty() {
            Now::Lost
        } else if settled && !(*away && now[0] == lost.path[0]) {
            Now::Here(now.clone()) // it was worked on there
        } else {
            fates.get(now).cloned().unwrap_or(Now::Lost) // it went on from there
        };
        // Nothing else is left of it, but it may be held.
        let fate = if fate != Now::Lost {
            fate
        } else {
            let all: Vec<(Path, Path)> = if lost.folder {
                lost.inside.iter().filter_map(|i| { let at = join(&lost.path, &i.way); held(&at, i.size, i.time, 0).map(|link| (at, link)) }).collect()
            } else {
                held(&lost.path, lost.size, lost.time, *number).map(|link| (lost.path.clone(), link)).into_iter().collect()
            };
            if all.is_empty() { Now::Lost } else { Now::Net(all) }
        };
        fates.insert(lost.path.clone(), fate.clone());
        // Windows knows to the second when it was deleted.
        let (when, since) = binned.map_or((lost.seen, lost.since), |n| (notes[n].deleted, 0));
        for i in &lost.inside {
            let path = join(&lost.path, &i.way);
            let there = if let Now::Here(at) = &fate { Some(join(at, &i.way)).filter(|at| index.lookup(at).is_some()) } else { None };
            let fate = match &fate {
                Now::Bin(_) => fate.clone(),
                Now::Net(all) if all.iter().any(|(at, _)| *at == path) => Now::Net(all.iter().filter(|(at, _)| *at == path).cloned().collect()),
                _ => there.or_else(|| alike.file(&path, i.size, i.time)).map_or(Now::Lost, Now::Here),
            };
            fates.insert(path.clone(), fate.clone());
            seen.along.push(Gone { plain: plain(name_of(&path)), path, folder: false, size: i.size, time: i.time, seen: when, since, fate, along: true, deleted: *deleted, away: *away });
        }
        seen.gone.push(Gone { path: lost.path.clone(), folder: lost.folder, size: lost.size, time: lost.time, seen: when, since, fate, along: false, deleted: *deleted, away: *away, plain: plain(name_of(&lost.path)) });
    }
    if moved {
        book.dirty.get_or_insert_with(Instant::now);
    }
    // What was deleted before anybody looked is known from the bin.
    for (_, note) in notes.iter().enumerate().filter(|(n, _)| !used.contains(n)) {
        let fate = Now::Bin(Step::Binned { from: note.from.clone(), bin: note.bin.clone() });
        for i in &note.inside {
            let path = join(&note.from, &i.way);
            seen.along.push(Gone { plain: plain(name_of(&path)), path, folder: false, size: i.size, time: i.time, seen: note.deleted, since: 0, fate: fate.clone(), along: true, deleted: false, away: false });
        }
        seen.gone.push(Gone { path: note.from.clone(), folder: note.folder, size: note.size, time: note.time, seen: note.deleted, since: 0, fate, along: false, deleted: false, away: false, plain: plain(name_of(&note.from)) });
    }
    // The same goes for the safety net: what is only there still has to be seen, or it could not come back.
    for one in only_held.iter().filter(|o| !fates.contains_key(&o.path) && index.lookup(&o.path).is_none()) {
        let fate = Now::Net(vec![(one.path.clone(), one.link.clone())]);
        seen.gone.push(Gone { path: one.path.clone(), folder: false, size: one.size, time: one.time, seen: one.gone, since: 0, fate, along: false, deleted: true, away: false, plain: plain(name_of(&one.path)) });
    }
    seen.gone.sort_by(|a, b| b.seen.cmp(&a.seen).then_with(|| a.path.cmp(&b.path)));
    seen
}

#[cfg(test)]
mod tests {
    use super::*;
    use speed_base::index::Listing;
    use speed_window::wide;

    /// Exact to a part of a second, as a file has it that was made on this PC.
    const T: u64 = 134_000_000_000_000_001;

    fn lost(path: &str, size: u64, time: u64, seen: u64) -> Lost {
        Lost { path: wide(path), folder: false, size, time, seen, since: 0, files: 0, inside: Vec::new(), drive: 0 }
    }

    fn folder(path: &str, inside: &[(&str, u64, u64)], seen: u64) -> Lost {
        let inside: Vec<Inner> = inside.iter().map(|(way, size, time)| Inner { way: wide(way), size: *size, time: *time }).collect();
        Lost { folder: true, files: inside.len() as u32, inside, ..lost(path, 0, 0, seen) }
    }

    /// A drive with these files, by their whole paths.
    fn drive(files: &[(&str, u64, u64)]) -> Index {
        let mut index = Index::new(&["C:"]);
        let mut line = vec![(1, String::from("C:"))];
        while let Some((id, at)) = line.pop() {
            let start = format!("{at}\\");
            let mut found = Listing::default();
            let mut names: Vec<(String, u64, u64, u16)> = Vec::new();
            for (path, size, time) in files {
                let Some(rest) = path.strip_prefix(&start) else { continue };
                let one = match rest.split_once('\\') {
                    Some((name, _)) => (name.into(), 0, 0, FOLDER),
                    None => (rest.into(), *size, *time, 0),
                };
                if !names.iter().any(|n| n.0 == one.0) {
                    names.push(one);
                }
            }
            names.iter().for_each(|n| found.push(&wide(&n.0), n.1, n.2, n.3));
            let ids = index.add(id, &found).unwrap();
            line.extend(ids.zip(&names).filter(|(_, n)| n.3 == FOLDER).map(|(id, n)| (id, format!("{at}\\{}", n.0))));
        }
        index.add_up();
        index
    }

    fn fates(book: &mut Book, index: &Index, notes: &[Note]) -> Vec<(String, String)> {
        let seen = work_out(book, index, notes, &|_, _| Numbered::Silent, &|_, _, _, _| None, &[]);
        seen.gone.iter().chain(&seen.along).map(|g| {
            let fate = match &g.fate {
                Now::Here(at) => String::from_utf16_lossy(at),
                Now::Bin(Step::Binned { bin, .. }) => String::from_utf16_lossy(bin),
                Now::Bin(_) | Now::Net(_) => "?".into(),
                Now::Lost => "lost".into(),
            };
            (String::from_utf16_lossy(&g.path), fate)
        }).collect()
    }

    fn book(lost: Vec<Lost>) -> Book {
        let mut book = Book { on: true, loaded: true, start: 1, ..Book::default() };
        book.add(lost);
        book
    }

    fn says(all: &[(&str, &str)]) -> Vec<(String, String)> {
        all.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()
    }

    #[test]
    fn moved_renamed_and_lost() {
        let index = drive(&[(r"C:\Old\plan.txt", 5, T), (r"C:\Work\new name.txt", 6, T), (r"C:\Work\zip b.txt", 7, 20_000_000), (r"C:\Other\zip d.txt", 8, 20_000_000)]);
        let mut book = book(vec![
            lost(r"C:\Work\plan.txt", 5, T, 9), // in another folder now
            lost(r"C:\Work\old name.txt", 6, T, 8), // called differently now
            lost(r"C:\Work\zip a.txt", 7, 20_000_000, 7), // the same, with a date that is not exact
            lost(r"C:\Work\zip c.txt", 8, 20_000_000, 6), // may be any other file
            lost(r"C:\Work\gone.txt", 9, T, 5),
            lost(r"C:\Work\empty.txt", 0, T, 4),
            lost(r"C:\Work\~$plan.docx", 9, T, 4),
            lost(r"C:\Work\film.mp4.crdownload", 9, T, 4),
        ]);
        let want = says(&[(r"C:\Work\plan.txt", r"C:\Old\plan.txt"), (r"C:\Work\old name.txt", r"C:\Work\new name.txt"), (r"C:\Work\zip a.txt", r"C:\Work\zip b.txt"), (r"C:\Work\zip c.txt", "lost"), (r"C:\Work\gone.txt", "lost")]);
        assert_eq!(fates(&mut book, &index, &[]), want);
        // It was worked on there since, so it has another size and date. And then it went on.
        let index = drive(&[(r"C:\Old\plan.txt", 50, T + 5)]);
        assert_eq!(fates(&mut book, &index, &[])[0].1, r"C:\Old\plan.txt");
        book.add(vec![lost(r"C:\Old\plan.txt", 50, T + 5, 20)]);
        let index = drive(&[(r"C:\Last\plan.txt", 50, T + 5)]);
        assert_eq!(fates(&mut book, &index, &[])[..2], says(&[(r"C:\Old\plan.txt", r"C:\Last\plan.txt"), (r"C:\Work\plan.txt", r"C:\Last\plan.txt")]));
    }

    #[test]
    fn folders_with_what_was_in_them() {
        let inside = [("a.txt", 5, T), (r"deep\b.txt", 6, T + 1), ("c.txt", 7, T + 2)];
        let index = drive(&[(r"C:\New\Trip 2026\a.txt", 5, T), (r"C:\New\Trip 2026\deep\b.txt", 6, T + 1), (r"C:\Else\c.txt", 7, T + 2), (r"C:\Else\a.txt", 5, T)]);
        let mut one = book(vec![folder(r"C:\Trip", &inside, 9), folder(r"C:\Nothing in it", &[], 8)]);
        let want = says(&[(r"C:\Trip", r"C:\New\Trip 2026"), (r"C:\Trip\a.txt", r"C:\New\Trip 2026\a.txt"), (r"C:\Trip\deep\b.txt", r"C:\New\Trip 2026\deep\b.txt"), (r"C:\Trip\c.txt", r"C:\Else\c.txt")]);
        assert_eq!(fates(&mut one, &index, &[]), want);
        let seen = work_out(&mut one, &index, &[], &|_, _| Numbered::Silent, &|_, _, _, _| None, &[]);
        let any = |_: &Gone| true;
        let found = seen.find(&wide("B TX"), &[], 9, any);
        assert_eq!((found.1, &found.0[0].path), (1, &wide(r"C:\Trip\deep\b.txt")));
        assert_eq!((seen.find(&wide("trip"), &wide(r"C:\Work"), 9, any).1, seen.find(&wide(" "), &[], 9, any).1, seen.find(&wide("txt"), &wide(r"C:\Trip"), 2, any)), (0, 0, (seen.along.iter().take(2).collect(), 3)));
    }

    fn far(numbers: &Numbers) -> impl Fn(&[u16], u64) -> Numbered {
        |_, number| numbers.ask(number)
    }

    /// Real files in a folder of our own, and the real journal of the drive it is on.
    #[test]
    fn what_windows_wrote_down() {
        let room = std::env::temp_dir().join(format!("speed-files-diary-{}", std::process::id()));
        ["a", "b", r"a\Old", "c"].iter().for_each(|f| std::fs::create_dir_all(room.join(f)).unwrap());
        let at = |name: &str| std::fs::canonicalize(&room).unwrap().join(name).to_str().unwrap().trim_start_matches(r"\\?\").encode_utf16().collect::<Path>();
        let files = [(r"a\one.txt", "one"), (r"a\two.txt", "two two"), (r"a\Old\in.txt", "inside"), (r"c\worked.txt", "short")];
        files.iter().for_each(|(name, what)| std::fs::write(room.join(name), what).unwrap());
        let letter = at("a")[0] as u8 as char;
        let drives: Vec<Drive> = speed_base::windows::drives().into_iter().filter(|d| d.letter == letter).collect();
        let Some(numbers) = Numbers::new(letter).filter(|_| reached(letter).is_some()) else { return };
        let mut ticks = Ticks::default();
        ticks.mark(&drives);
        let about = |name: &str| { let Numbered::At { size, time, .. } = numbers.ask(number_of(&at(name))) else { panic!() }; (size, time) };
        let miss = |name: &str| { let (size, time) = about(name); Lost { path: at(name), ..lost("", size, time, now()) } };
        let old = Lost { folder: true, size: 0, inside: vec![Inner { way: wide("in.txt"), size: 6, time: 1 }], ..miss(r"a\Old") };
        let all = vec![miss(r"a\one.txt"), miss(r"a\two.txt"), Lost { files: 1, ..old }, miss(r"c\worked.txt")];
        // Moved and renamed at once, twice even; deleted for good; a folder moved and renamed; one worked on afterwards.
        std::fs::rename(room.join(r"a\one.txt"), room.join(r"b\else.txt")).unwrap();
        std::fs::rename(room.join(r"b\else.txt"), room.join(r"b\again.md")).unwrap();
        std::fs::remove_file(room.join(r"a\two.txt")).unwrap();
        std::fs::rename(room.join(r"a\Old"), room.join(r"b\New")).unwrap();
        std::fs::rename(room.join(r"c\worked.txt"), room.join(r"b\better.txt")).unwrap();
        std::fs::write(room.join(r"b\better.txt"), "much longer than before").unwrap();
        let mut book = book(all);
        book.ask_windows(&drives, &ticks);
        // The list of the drives knows nothing of it, so all of this is what Windows says.
        let index = drive(&[]);
        let seen = work_out(&mut book, &index, &[], &far(&numbers), &|_, _, _, _| None, &[]);
        let is = |name: &str| seen.gone.iter().find(|g| g.path == at(name)).map(|g| (g.fate.clone(), g.deleted)).unwrap();
        assert_eq!(is(r"a\one.txt"), (Now::Here(at(r"b\again.md")), false));
        assert_eq!(is(r"a\two.txt"), (Now::Lost, true));
        assert_eq!(is(r"a\Old"), (Now::Here(at(r"b\New")), false));
        assert_eq!(is(r"c\worked.txt"), (Now::Here(at(r"b\better.txt")), false));
        assert!(seen.gone.iter().all(|g| g.since == 0));
        // It is still followed after a restart, and told when it goes for good.
        let mut book = unpack(&book.pack()).unwrap();
        std::fs::rename(room.join(r"b\again.md"), room.join(r"c\third.txt")).unwrap();
        std::fs::remove_file(room.join(r"b\better.txt")).unwrap();
        let seen = work_out(&mut book, &index, &[], &far(&numbers), &|_, _, _, _| None, &[]);
        let is = |name: &str| seen.gone.iter().find(|g| g.path == at(name)).map(|g| (g.fate.clone(), g.deleted)).unwrap();
        assert_eq!((is(r"a\one.txt"), is(r"c\worked.txt")), ((Now::Here(at(r"c\third.txt")), false), (Now::Lost, true)));
        // What is held can come back, one by one and as a folder.
        let mut book = unpack(&book.pack()).unwrap();
        let held = |path: &[u16], _: u64, _: u64, _: u64| (path == at(r"a\two.txt")).then(|| wide("link"));
        let seen = work_out(&mut book, &index, &[], &far(&numbers), &held, &[]);
        let two_held = One { path: at(r"a\two.txt"), size: 7, time: 1, number: 1, link: wide("link"), gone: 9 };
        let three_held = One { path: at(r"a\three.txt"), ..two_held.clone() };
        // What nobody remembers any more still shows as long as it is held, but nothing twice.
        let more = work_out(&mut unpack(&book.pack()).unwrap(), &index, &[], &far(&numbers), &held, &[two_held, three_held]);
        assert_eq!((more.gone.len(), more.gone.iter().filter(|g| g.says() == "in the safety net").count()), (seen.gone.len() + 1, 2));
        let two = seen.gone.iter().find(|g| g.path == at(r"a\two.txt")).unwrap();
        assert_eq!((two.fate.clone(), two.says()), (Now::Net(vec![(at(r"a\two.txt"), wide("link"))]), "in the safety net".into()));
        std::fs::remove_dir_all(room).unwrap();
    }

    #[test]
    fn a_stick_with_another_letter() {
        let stick = |letter: char, serial: u32| Drive { letter, label: String::new(), kind: DriveKind::Removable, system: "exFAT".into(), total: 1, free: 1, serial, can_leave: true };
        let mut book = book(vec![Lost { drive: 7, ..lost(r"C:\Old\plan.txt", 5, T, 1000) }]);
        let index = drive(&[(r"C:\Old\plan.txt", 99, T + 5)]);
        // Another drive has that letter now, so what is on it does not count.
        book.meet(&[stick('C', 8)]);
        book.leave_out_what_is_there(&index);
        let seen = work_out(&mut book, &index, &[], &|_, _| Numbered::Silent, &|_, _, _, _| None, &[]);
        assert_eq!((seen.gone.len(), seen.gone[0].says()), (1, "drive not plugged in".into()));
        let mut book = unpack(&book.pack()).unwrap();
        book.meet(&[stick('C', 8), stick('F', 7)]);
        assert_eq!((String::from_utf16_lossy(&book.events[0].lost.path), book.events[0].away), (r"F:\Old\plan.txt".into(), false));
    }

    #[test]
    fn from_before_anybody_watched() {
        let index = drive(&[(r"C:\Work\here.txt", 5, T), (r"C:\Work\new name.txt", 5000, T), (r"C:\.tool\x.txt", 1, 1)]);
        let used = |path: &str, size: u64, used: u64| Used { path: wide(path), folder: false, size, time: T, number: 0, used };
        let drives = [Drive { letter: 'C', label: String::new(), kind: DriveKind::Fixed, system: "exFAT".into(), total: 1, free: 1, serial: 1, can_leave: false }];
        let mut book = Book { forgotten: 50, ..book(Vec::new()) };
        book.look_back(vec![used(r"C:\Work\here.txt", 5, 100), used(r"C:\Work\old.txt", 5000, 100), used(r"c:\Work\gone.txt", 7, 200), used(r"C:\Work\forgotten.txt", 7, 40), used(r"C:\.tool\made.txt", 7, 100), used(r"X:\other.txt", 7, 100), used(r"C:\Work\~$plan.docx", 7, 100)], &index, &drives);
        let mut told = fates(&mut book, &index, &[]);
        told.sort();
        assert_eq!(told, says(&[(r"C:\Work\gone.txt", "lost"), (r"C:\Work\old.txt", r"C:\Work\new name.txt")]));
        // The journals know better when it went, and nothing is told of what is there, of others, or of tools.
        let went = |path: &str| Event::from_before(lost(path, 0, 0, 300), 0, true);
        let mut drives = drives;
        drives[0].serial = 2;
        let more = [r"C:\Work\gone.txt", r"C:\Work\here.txt", r"C:\Work\first.txt", r"C:\Users\Other\secret.txt", r"C:\Users\Me\mine.txt", r"C:\.tool\made.txt", r"X:\other.txt"].map(went);
        assert_eq!(unpack(&pack_events(more.to_vec())).unwrap().events, more);
        assert_eq!(book.further(more.to_vec(), &index, &drives, &wide(r"C:\Users\Me")), (2, 300));
        let e = book.events.iter().find(|e| e.lost.path == wide(r"C:\Work\gone.txt")).unwrap();
        assert_eq!((e.lost.size, e.lost.seen, e.lost.since, e.deleted), (7, 300, 0, true));
    }

    #[test]
    fn what_is_in_the_bin() {
        let note = |from: &str, name: &str, folder, size, deleted, inside: Vec<Inner>| Note { from: wide(from), bin: wide(&format!(r"C:\$Recycle.Bin\S-1\{name}")), folder, size, time: T, deleted, inside };
        // The one in the bin is what went, and not the copy that looks just like it.
        let index = drive(&[(r"C:\Copy\plan.txt", 5, T), (r"C:\$Recycle.Bin\S-1\$R1.txt", 5, T), (r"C:\$Recycle.Bin\S-1\$R3.txt", 9, T)]);
        let deep = vec![Inner { way: wide("in it.txt"), size: 3, time: T }];
        let notes = [note(r"C:\Work\PLAN.txt", "$R1.txt", false, 5, 7, Vec::new()), note(r"C:\Before", "$R2", true, 3, 2, deep), note(r"C:\Work\other.txt", "$R3.txt", false, 9, 6, Vec::new())];
        // Another file with that name lies in the bin, and this one does not.
        let mut book = book(vec![lost(r"C:\Work\plan.txt", 5, T, 9), lost(r"C:\Work\other.txt", 10, T, 8)]);
        let bin = |name: &str| format!(r"C:\$Recycle.Bin\S-1\{name}");
        let want = says(&[(r"C:\Work\other.txt", "lost"), (r"C:\Work\plan.txt", &bin("$R1.txt")), (r"C:\Work\other.txt", &bin("$R3.txt")), (r"C:\Before", &bin("$R2")), (r"C:\Before\in it.txt", &bin("$R2"))]);
        assert_eq!(fates(&mut book, &index, &notes), want);
    }

    #[test]
    fn the_notes_windows_writes() {
        let numbers = |all: &[u64]| all.iter().flat_map(|n| n.to_le_bytes()).collect::<Vec<u8>>();
        let text = |t: &str, long: usize| wide(t).into_iter().chain(std::iter::repeat(0)).take(long).flat_map(u16::to_le_bytes).collect::<Vec<u8>>();
        let old = [numbers(&[1, 500, 77]), text(r"C:\a.txt", 260)].concat();
        let new = [numbers(&[2, 500, 77]), 9u32.to_le_bytes().to_vec(), text(r"C:\a.txt", 9)].concat();
        assert_eq!((from_note(&old), from_note(&new)), (Some((wide(r"C:\a.txt"), 77)), Some((wide(r"C:\a.txt"), 77))));
        assert_eq!([&b""[..], &[3; 60], &new[..29], &numbers(&[2, 1, 1, 1])].map(from_note), [const { None }; 4]);
    }

    #[test]
    fn what_came_back_is_not_gone() {
        let index = drive(&[(r"C:\Work\plan.txt", 6, T + 9), (r"C:\Full\a.txt", 5, T), (r"C:\Made again\new.txt", 5, T)]);
        let mut book = book(vec![lost(r"C:\Work\plan.txt", 5, T, 9), folder(r"C:\Full", &[("a.txt", 5, T)], 8), folder(r"C:\Made again", &[("a.txt", 5, T + 3)], 7), lost(r"C:\Work\b.txt", 5, T, 6)]);
        book.leave_out_what_is_there(&index);
        assert_eq!(book.events.iter().map(|e| String::from_utf16_lossy(&e.lost.path)).collect::<Vec<_>>(), [r"C:\Work\b.txt", r"C:\Made again"]);
        // Another window does not bring it back, but what only that one saw is taken over.
        let other = self::book(vec![lost(r"C:\Work\plan.txt", 5, T, 9), lost(r"C:\theirs.txt", 5, T, 3), lost(r"C:\before.txt", 5, T, 1)]);
        book.join(Book { forgotten: 2, ..other });
        assert_eq!(book.events.iter().map(|e| String::from_utf16_lossy(&e.lost.path)).collect::<Vec<_>>(), [r"C:\theirs.txt", r"C:\Work\b.txt", r"C:\Made again"]);
    }

    #[test]
    fn missed_once_more() {
        let missed = |path: &str, since: u64| Lost { since, ..lost(path, 5, T, 100) };
        let seen = |book: &Book| book.events.iter().map(|e| (String::from_utf16_lossy(&e.lost.path), e.lost.seen)).collect::<Vec<_>>();
        let mut book = book(vec![lost(r"C:a.txt", 5, T, 50), lost(r"C:.txt", 5, T, 30)]);
        // The list is from 40: it has `a` still, which was seen going. But `b` must have come back before that and went again.
        book.add(vec![missed(r"C:a.txt", 40), missed(r"C:.txt", 40), missed(r"C:c.txt", 40)]);
        assert_eq!(seen(&book), [(r"C:a.txt".to_string(), 50), (r"C:.txt".into(), 100), (r"C:c.txt".into(), 100)]);
        let mut empty = Book { on: true, loaded: true, start: 1, forgotten: 60, ..Book::default() };
        empty.add(vec![missed(r"C:a.txt", 40), missed(r"C:.txt", 70)]);
        assert_eq!(seen(&empty), [(r"C:.txt".to_string(), 100)]);
    }

    #[test]
    fn written_and_read() {
        let mut some = book(vec![lost(r"C:\Work\මගේ 😀.txt", 5, T, 9), folder(r"C:\Trip", &[("a.txt", 5, T), (r"deep\b.txt", 6, T)], 8)]);
        some.events[0].now = wide(r"D:\Trip");
        let bytes = some.pack();
        let again = unpack(&bytes).unwrap();
        assert_eq!((again.start, again.events), (some.start, some.events));
        assert!((0..bytes.len()).all(|n| unpack(&bytes[..n]).is_none()));
        // Whatever is in the file, it is only ever refused.
        let mut seed = 7u64;
        for _ in 0..20_000 {
            let mut odd = bytes.clone();
            for _ in 0..3 {
                seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                let at = HEAD.len() + (seed >> 33) as usize % (odd.len() - HEAD.len());
                odd[at] = (seed >> 20) as u8;
            }
            let _ = unpack(&odd);
        }
        let mut many = Book { on: true, ..Book::default() };
        many.add((0..MOST as u64 + 5).map(|n| lost(&format!(r"C:\{n}.txt"), 5, T, n + 1)).collect());
        assert_eq!((many.events.len(), &many.events[0].lost.path), (MOST, &wide(r"C:\5.txt")));
    }

    /// How long it takes on a PC with very many files, if very much went.
    #[test]
    #[ignore = "measures"]
    fn how_fast() {
        let files: Vec<(String, u64, u64)> = (0..1_000_000u64).map(|n| (format!(r"C:\{}\{}\{n}.txt", n % 100, n % 1000), n + 1, T + n)).collect();
        let mut index = Index::new(&["C:"]);
        let mut found = Listing::default();
        (0..100).for_each(|n| found.push(&wide(&n.to_string()), 0, 0, FOLDER));
        for (n, up) in index.add(1, &found).unwrap().enumerate() {
            found.clear();
            files.iter().skip(n).step_by(100).for_each(|f| found.push(name_of(&wide(&f.0)), f.1, f.2, 0));
            index.add(up, &found);
        }
        let mut book = book((0..MOST as u64).map(|n| lost(&format!(r"C:\old\{n}.txt"), n * 40 + 1, T + n * 40, n + 1)).collect());
        let start = Instant::now();
        book.leave_out_what_is_there(&index);
        let seen = work_out(&mut book, &index, &[], &|_, _| Numbered::Silent, &|_, _, _, _| None, &[]);
        println!("{:?} for {} of {} files", start.elapsed(), seen.gone.len(), index.len());
        assert!(seen.gone.iter().all(|g| matches!(g.fate, Now::Here(_))));
        let start = Instant::now();
        println!("{} found in {:?}", seen.find(&wide("99"), &[], 5, |_| true).1, start.elapsed());
        let start = Instant::now();
        println!("{} bytes in {:?}", book.pack().len(), start.elapsed());
    }
}
