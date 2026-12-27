//! The index of the whole PC, kept right in the background: it is filled once, and after that every change on a
//! drive is looked at within a moment.
//!
//! An app can keep the list between starts. Then it is there at once the next time, and what changed since is put
//! right straight away, what is on the screen first. Windows keeps a journal of what changed on most drives, so only
//! those folders are looked at. On a drive without one, every folder is. A while later all of them are looked at once
//! more in peace, so that nothing wrong can stay.

use crate::index::{FOLDER, Id, Index, Listing, QUIET, READ, TOP};
use crate::kept::{self, Kept, Mark};
use crate::lost::{Heard, Lost, missing};
use crate::scan::{check_all, read_again, read_all, read_up_to, read_way};
use crate::names;
use crate::windows::{Drive, DriveKind, Known, Reached, Reader, Watch, changed_since, drives, go_first, known_folder, now, pulse, reached};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Condvar, Mutex, RwLock};
use std::time::{Duration, Instant};

const HELPERS: usize = 8; // the fastest on a PC with four cores; more only get in each other's way
/// Changes come in bursts, so wait a little and look once.
const SOON: Duration = Duration::from_millis(250);
/// The same for folders that nobody is looking at.
const LATER: Duration = Duration::from_secs(3);
/// A check of the kept list that takes longer than this is worth a word on the screen.
const LONG: Duration = Duration::from_secs(2);

/// How old the kept list may get before it is worth writing again. It is never trusted for long, so this only
/// decides how much the next start has to put right.
const OLD_AT_START: Duration = Duration::from_secs(3600);
const OLD_WHILE_OPEN: Duration = Duration::from_secs(1800);
const OLD_AT_THE_END: Duration = Duration::from_secs(60);

/// With more changed folders than this, looking at all of them is as fast.
const MANY: usize = 20_000;
/// It takes a moment until we hear of a change. By now we surely have.
const HEARD: Duration = Duration::from_secs(10);
/// The look at everything that was not in the journal waits until the PC has nothing better to do, and stays small.
const IN_PEACE: Duration = Duration::from_secs(20);
const QUIET_HELPERS: usize = 2;

/// How often drives that can be pulled out are asked, and how often all of one is looked at if it has no journal.
const ASK_STICKS: Duration = Duration::from_secs(5);
const ALL_OF_A_STICK: Duration = Duration::from_secs(60);

/// How far the journals of all drives were at one moment.
type Journals = Vec<(char, Reached)>;

/// Where an app keeps the list between starts. The base itself writes nothing.
pub struct Keeping {
    pub load: fn() -> Option<Vec<u8>>,
    /// Says whether it worked.
    pub save: fn(&[u8]) -> bool,
    /// Folders the app shows from the first moment on. They are read while the list is still being unpacked.
    pub first: Vec<Vec<u16>>,
    /// Whether the app wants to hear what went away. See `Shelf::lost`.
    pub heed: bool,
    /// Where the lists of drives that can be pulled out are kept, by the serial number of the drive. They are only used
    /// to hear what went while a drive was away, and only as long as the app wants to hear that.
    pub sticks: Option<Sticks>,
}

#[derive(Clone, Copy)]
pub struct Sticks {
    pub load: fn(u32) -> Option<Vec<u8>>,
    pub save: fn(u32, &[u8]) -> bool,
}

pub struct Shelf {
    pub index: RwLock<Index>,
    drives: RwLock<Vec<Drive>>,
    known: RwLock<HashMap<Known, Vec<u16>>>,
    counting: AtomicBool,
    /// The list from last time is still being unpacked.
    opening: AtomicBool,
    /// Whether what the app shows first was read, and who waits for that.
    first: (Mutex<bool>, Condvar),
    /// Since when the list from last time is being checked.
    checking: Mutex<Option<Instant>>,
    keeping: Option<Keeping>,
    /// When the kept list was packed. 0 if there is none.
    kept_at: Mutex<u64>,
    /// Folders read in place of the drives.
    places: Option<Vec<String>>,
    /// Goes up when the numbers of all things change.
    age: AtomicU64,
    changed: Mutex<Changed>,
    wake: Condvar,
    /// Held by whoever looks at folders again, so that no two do it at once.
    looking: Mutex<()>,
    /// Everything in the journals up to here is in the list.
    reached: Mutex<Journals>,
    /// All folders are being looked at in peace. Things must keep their numbers until that is done.
    quietly: AtomicBool,
    /// The drives that can be pulled out whose list is whole, and since when.
    whole: Mutex<HashMap<u32, Instant>>,
}

#[derive(Default)]
struct Changed {
    folders: HashSet<Vec<u16>>,
    /// The folders on the screen. They are looked at first.
    watching: Vec<Vec<u16>>,
    drives: bool,
    /// Everything is to be looked at once more.
    again: bool,
}

pub const KNOWN: [Known; 6] = [Known::Desktop, Known::Documents, Known::Downloads, Known::Pictures, Known::Music, Known::Videos];

impl Shelf {
    /// Starts reading at once and returns at once. `tell` is called from another thread whenever there is something new to show.
    /// `places` are folders to read in place of the drives, for testing.
    pub fn open(places: Option<Vec<String>>, keeping: Option<Keeping>, tell: impl Fn() + Send + Sync + 'static) -> Arc<Shelf> {
        let drives = if places.is_some() { Vec::new() } else { drives() };
        let names = places.clone().unwrap_or_else(|| drives.iter().map(|d| format!("{}:", d.letter)).collect());
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let index = Index { heard: keeping.as_ref().is_some_and(|k| k.heed).then(Heard::default), ..Index::new(&names) };
        let shelf = Arc::new(Shelf {
            index: RwLock::new(index),
            drives: RwLock::new(drives),
            known: RwLock::default(),
            counting: AtomicBool::new(true),
            opening: AtomicBool::new(keeping.is_some()),
            first: (Mutex::new(keeping.is_none()), Condvar::new()),
            checking: Mutex::new(None),
            keeping,
            kept_at: Mutex::new(0),
            places,
            age: AtomicU64::new(0),
            changed: Mutex::default(),
            wake: Condvar::new(),
            looking: Mutex::new(()),
            reached: Mutex::default(),
            quietly: AtomicBool::new(false),
            whole: Mutex::default(),
        });
        let tell: Arc<dyn Fn() + Send + Sync> = Arc::new(tell);
        let keeper = shelf.clone();
        std::thread::spawn(move || keeper.keep(tell));
        shelf
    }

    /// Still reading the drives for the first time, so sizes are still growing.
    pub fn is_counting(&self) -> bool {
        self.counting.load(SeqCst)
    }

    /// The list from last time will be there in a moment. Until then only a few folders are known, and no sizes.
    pub fn is_opening(&self) -> bool {
        self.opening.load(SeqCst)
    }

    /// Waits until the folders that are shown first are known, but not longer than this.
    pub fn wait_for_first(&self, most: Duration) {
        let done = self.first.0.lock().unwrap();
        drop(self.first.1.wait_timeout_while(done, most, |done| !*done).unwrap());
    }

    /// The list is from last time, and not all of it has been checked yet. Folders on the screen are checked first.
    pub fn is_checking(&self) -> bool {
        self.checking.lock().unwrap().is_some()
    }

    /// The same, but only once it takes long enough to talk about.
    pub fn is_checking_long(&self) -> bool {
        self.checking.lock().unwrap().is_some_and(|since| since.elapsed() >= LONG)
    }

    /// Hands the list over to be kept, if what is kept is no longer fresh. For when the app closes.
    pub fn put_away(&self) {
        self.keep_list(OLD_AT_THE_END);
        self.keep_sticks(&self.drives());
    }

    /// Keeps the lists of these drives if they can be pulled out, so that it can be told what went while they were away.
    fn keep_sticks(&self, drives: &[Drive]) {
        let Some(sticks) = self.keeping.as_ref().and_then(|k| k.sticks) else { return };
        for d in drives.iter().filter(|d| is_stick(d)) {
            let index = self.index.read().unwrap();
            if index.heard.is_some() && self.whole.lock().unwrap().contains_key(&d.serial) {
                let bytes = kept::pack(&index, &[(format!("{}:", d.letter), d.serial)], &[], now());
                drop(index);
                (sticks.save)(d.serial, &bytes);
            }
        }
    }

    /// These drives were just read. Tells what was on them the last time and is not there any more.
    fn meet_sticks(&self) {
        let Some(sticks) = self.keeping.as_ref().and_then(|k| k.sticks) else { return };
        let mut new = Vec::new();
        for d in self.drives().iter().filter(|d| is_stick(d)) {
            if self.index.read().unwrap().heard.is_none() || self.whole.lock().unwrap().contains_key(&d.serial) {
                continue;
            }
            self.whole.lock().unwrap().insert(d.serial, Instant::now());
            new.push(d.clone());
            let Some(old) = (sticks.load)(d.serial).and_then(|bytes| kept::unpack(&bytes)).filter(|k| k.places.len() == 1 && k.places[0].1 == d.serial) else { continue };
            let lost = {
                let index = self.index.read().unwrap();
                let name = format!("{}:", d.letter);
                let is = index.inside(TOP).find(|&id| names::text(index.name(id)) == name);
                match (old.index.inside(TOP).next(), is) {
                    (Some(was), Some(is)) => missing(&old.index, was, &index, is, old.time),
                    _ => continue,
                }
            };
            if let Some(heard) = &mut self.index.write().unwrap().heard {
                heard.lost.extend(lost);
            }
        }
        // From here on it is told as it happens, so the old list has done its work.
        self.keep_sticks(&new);
    }

    /// Nothing of ours may stay open on a drive that can be pulled out. So it is not watched, but asked every now and then
    /// whether anything was written to it.
    fn mind_the_sticks(self: Arc<Shelf>) {
        let mut known: HashMap<u32, (Reached, u64)> = HashMap::new();
        let mut last: HashMap<u32, Instant> = HashMap::new();
        loop {
            std::thread::sleep(ASK_STICKS);
            for d in self.drives().iter().filter(|d| is_stick(d)) {
                let Some(since) = self.whole.lock().unwrap().get(&d.serial).copied() else { continue };
                let Some(pulse) = pulse(d.letter) else { continue };
                let Some(&old) = known.get(&d.serial).filter(|_| last.get(&d.serial).is_none_or(|l| *l >= since)) else {
                    known.insert(d.serial, pulse);
                    last.insert(d.serial, Instant::now());
                    continue;
                };
                if old == pulse {
                    continue;
                }
                // With a journal only a few folders are looked at. Without one it is all of them, so not so often.
                let few = changed_since(d.letter, old.0, MANY);
                if few.is_none() && last[&d.serial].elapsed() < ALL_OF_A_STICK {
                    continue;
                }
                let mut found: HashSet<Vec<u16>> = HashSet::new();
                match few {
                    Some(few) => found.extend(few),
                    None => self.every_folder_of(&[d.letter as u16, 58], &mut found),
                }
                known.insert(d.serial, pulse);
                last.insert(d.serial, Instant::now());
                if !found.is_empty() {
                    self.changed.lock().unwrap().folders.extend(found);
                    self.wake.notify_all();
                }
            }
        }
    }

    fn keep_list(&self, old: Duration) {
        let Some(keeping) = &self.keeping else { return };
        let mut kept_at = self.kept_at.lock().unwrap();
        // A list that is only half right must never take the place of a whole one.
        if self.is_counting() || self.is_checking() || u128::from(now().abs_diff(*kept_at)) * 100 < old.as_nanos() {
            return;
        }
        let time = now();
        let marks = self.marks();
        let reached: Vec<Reached> = {
            let all = self.reached.lock().unwrap();
            marks.iter().map(|m| all.iter().find(|r| Some(r.0) == letter(&m.0)).map(|r| r.1).unwrap_or_default()).collect()
        };
        let bytes = kept::pack(&self.index.read().unwrap(), &marks, &reached, time);
        if (keeping.save)(&bytes) {
            *kept_at = time;
        }
    }

    /// The places whose list is kept. Not those that can be pulled out: what is on them is nobody's business once
    /// they are gone, and they are often not even this person's.
    fn marks(&self) -> Vec<Mark> {
        match &self.places {
            Some(places) => places.iter().map(|p| (p.trim_end_matches('\\').to_owned(), 0)).collect(),
            None => self.drives.read().unwrap().iter().filter(|d| !d.can_leave).map(|d| (format!("{}:", d.letter), d.serial)).collect(),
        }
    }

    /// How far the journals are now.
    fn journals(&self) -> Journals {
        let mut letters: Vec<char> = self.marks().iter().filter_map(|m| letter(&m.0)).collect();
        letters.dedup();
        letters.into_iter().filter_map(|l| Some((l, reached(l)?))).collect()
    }

    pub fn drives(&self) -> Vec<Drive> {
        self.drives.read().unwrap().clone()
    }

    /// Numbers of things are only good as long as this stays the same. Ask while holding the index.
    pub fn age(&self) -> u64 {
        self.age.load(SeqCst)
    }

    /// Whether what goes away is noted from now on. What was noted so far is thrown away.
    pub fn heed(&self, on: bool) {
        self.index.write().unwrap().heard = on.then(Heard::default);
        if on && !self.is_counting() {
            let here = self.drives().iter().filter(|d| is_stick(d)).map(|d| (d.serial, Instant::now())).collect();
            *self.whole.lock().unwrap() = here;
        }
    }

    /// What went away since this was asked the last time. Nothing from places on other PCs.
    pub fn lost(&self) -> Vec<Lost> {
        if self.index.read().unwrap().heard.as_ref().is_none_or(|h| h.lost.is_empty()) {
            return Vec::new();
        }
        let mut lost = self.index.write().unwrap().heard.as_mut().map(|h| std::mem::take(&mut h.lost)).unwrap_or_default();
        if self.places.is_none() {
            let drives = self.drives.read().unwrap();
            lost.retain_mut(|l| {
                let Some(d) = drives.iter().find(|d| l.path.first() == Some(&(d.letter as u16))) else { return false };
                l.drive = if d.can_leave { d.serial } else { 0 };
                !d.can_leave || is_stick(d)
            });
        }
        lost
    }

    /// Reads a folder at once, on its own thread, while the rest is still being counted.
    pub fn hurry(self: &Arc<Shelf>, path: Vec<u16>, tell: impl Fn() + Send + 'static) {
        let shelf = self.clone();
        std::thread::spawn(move || {
            let looking = shelf.looking.lock().unwrap();
            read_up_to(&shelf.index, &path, shelf.is_checking());
            drop(looking);
            tell();
        });
    }

    /// Desktop, Documents and so on, as far as they were found.
    pub fn known(&self, index: &Index) -> Vec<(Known, Id)> {
        let known = self.known.read().unwrap();
        KNOWN.iter().filter_map(|k| Some((*k, index.lookup(known.get(k)?)?))).collect()
    }

    /// Says which folders are on the screen. They are looked at again now, and first from now on.
    pub fn look_at(&self, folders: Vec<Vec<u16>>) {
        let mut changed = self.changed.lock().unwrap();
        changed.folders.extend(folders.iter().cloned());
        changed.watching = folders;
        self.wake.notify_all();
    }

    /// Looks at folders again before it returns. For whoever just changed something in them and wants to show it.
    pub fn look_now(&self, folders: &[Vec<u16>]) {
        let _looking = self.looking.lock().unwrap();
        let (mut reader, mut listing) = (Reader::default(), Listing::default());
        for folder in folders {
            read_again(&self.index, folder, &mut reader, &mut listing);
        }
    }

    /// Looks at every folder of every drive once more, for whoever does not trust the list.
    pub fn read_again(&self) {
        self.changed.lock().unwrap().again = true;
        self.wake.notify_all();
    }

    /// A drive came or went.
    pub fn look_at_drives(&self) {
        self.changed.lock().unwrap().drives = true;
        self.wake.notify_all();
    }

    fn keep(self: Arc<Shelf>, tell: Arc<dyn Fn() + Send + Sync>) {
        go_first(true);
        // Before anything is read, so that whatever changes from now on is in the journals after this.
        let start = self.journals();
        if self.is_opening() {
            let (shelf, tell) = (self.clone(), tell.clone());
            std::thread::spawn(move || {
                go_first(true);
                shelf.show_first();
                *shelf.first.0.lock().unwrap() = true;
                shelf.first.1.notify_all();
                tell();
            });
        }
        let kept = self.keeping.as_ref().and_then(|k| kept::unpack(&(k.load)()?));
        if kept.is_none() {
            self.opening.store(false, SeqCst);
        }
        let old: Vec<(String, Reached)> = kept.as_ref().map(|k| k.places.iter().map(|p| p.0.clone()).zip(k.reached.iter().copied()).collect()).unwrap_or_default();
        let check = kept.is_some_and(|kept| self.take_over(kept));
        if self.places.is_none() {
            self.first_things_first();
        }
        self.opening.store(false, SeqCst);
        go_first(false);
        tell();
        // Watching starts before reading, so that nothing which changes in between is missed.
        let all: Vec<Id> = self.index.read().unwrap().inside(TOP).collect();
        self.watch_drives(&all);
        if check {
            // What is on the screen comes before everything else.
            let seen = self.changed.lock().unwrap().watching.clone();
            let _looking = self.looking.lock().unwrap();
            seen.iter().for_each(|folder| read_up_to(&self.index, folder, true));
            tell();
        }
        let (sure, unsure) = if check { self.catch_up(all, &old, &tell) } else { (Vec::new(), all) };
        self.count(unsure, &tell, check);
        self.meet_sticks();
        if self.places.is_none() && self.keeping.as_ref().is_some_and(|k| k.sticks.is_some()) {
            let shelf = self.clone();
            std::thread::spawn(move || shelf.mind_the_sticks());
        }
        *self.reached.lock().unwrap() = start;
        self.keep_list(OLD_AT_START);
        if !sure.is_empty() {
            let (shelf, tell) = (self.clone(), tell.clone());
            std::thread::spawn(move || shelf.look_in_peace(sure, &*tell));
        }

        let (mut reader, mut listing) = (Reader::default(), Listing::default());
        let mut full_look = Instant::now();
        let mut journals: VecDeque<(Instant, Journals)> = VecDeque::new();
        loop {
            let (now, drives, all_of_it, again) = {
                let mut changed = self.changed.lock().unwrap();
                loop {
                    let seen = changed.watching.iter().any(|f| changed.folders.contains(f));
                    if changed.drives || changed.again || seen || (!changed.folders.is_empty() && full_look.elapsed() >= LATER) {
                        break;
                    }
                    let wait = if changed.folders.is_empty() { Duration::from_secs(3600) } else { LATER.saturating_sub(full_look.elapsed()) + Duration::from_millis(1) };
                    changed = self.wake.wait_timeout(changed, wait).unwrap().0;
                }
                let drives = std::mem::take(&mut changed.drives);
                let again = std::mem::take(&mut changed.again);
                let all_of_it = full_look.elapsed() >= LATER;
                let now: Vec<Vec<u16>> = if all_of_it {
                    full_look = Instant::now();
                    changed.folders.drain().collect()
                } else {
                    let seen = changed.watching.clone();
                    seen.into_iter().filter(|f| changed.folders.remove(f)).collect()
                };
                (now, drives, all_of_it, again)
            };
            let began = Instant::now();
            if drives {
                self.count_drives(&tell);
            }
            // The quiet look goes through all folders anyway, and two at once would only be in each other's way.
            if again && !self.quietly.load(SeqCst) {
                *self.checking.lock().unwrap() = Some(began);
                tell();
                let all = self.index.read().unwrap().inside(TOP).collect();
                self.count(all, &tell, true);
            }
            // Every change up to HEARD ago is in what we look at now.
            if all_of_it && journals.back().is_none_or(|j| j.0.elapsed() >= HEARD) {
                journals.push_back((began, self.journals()));
            }
            let mut any = drives;
            let looking = self.looking.lock().unwrap();
            for path in now {
                any |= read_again(&self.index, &path, &mut reader, &mut listing);
            }
            while all_of_it && let Some(j) = journals.pop_front_if(|j| began - j.0 >= HEARD) {
                *self.reached.lock().unwrap() = j.1;
            }
            if !self.quietly.load(SeqCst) && self.index.read().unwrap().is_messy() {
                // Nobody else changes the list as long as we are looking, so the window only waits for the swap.
                let fresh = self.index.read().unwrap().tidied().0;
                let old = {
                    let mut index = self.index.write().unwrap();
                    self.age.fetch_add(1, SeqCst);
                    let heard = index.heard.take();
                    std::mem::replace(&mut *index, Index { heard, ..fresh })
                };
                drop(old);
                any = true;
            }
            drop(looking);
            if any {
                tell();
                self.keep_list(OLD_WHILE_OPEN);
            }
            std::thread::sleep(SOON);
        }
    }

    /// Starts with the list from last time. False if nothing in it is of use.
    fn take_over(&self, kept: Kept) -> bool {
        let mut index = kept.index;
        // A drive that is not there, or is another one than it was, is left out.
        let now = self.marks();
        let (still, gone): (Vec<Mark>, Vec<Mark>) = kept.places.into_iter().partition(|p| now.contains(p));
        if still.is_empty() {
            return false;
        }
        let here: Vec<String> = match &self.places {
            Some(_) => now.into_iter().map(|p| p.0).collect(),
            None => self.drives().iter().map(|d| format!("{}:", d.letter)).collect(),
        };
        if !gone.is_empty() {
            index.replace(TOP, &top(still.iter().map(|p| p.0.as_str())));
        }
        index.replace(TOP, &top(here.iter().map(String::as_str)));
        if index.gone > 0 {
            index.tidy();
        }
        index.add_up();

        let _looking = self.looking.lock().unwrap();
        let mut ours = self.index.write().unwrap();
        // In this order, so that there is no moment in which the list seems to be whole.
        *self.checking.lock().unwrap() = Some(Instant::now());
        self.counting.store(index.inside(TOP).any(|id| !index.get(id).is(READ)), SeqCst);
        *self.kept_at.lock().unwrap() = kept.time;
        // What is found missing now went at some time since then.
        index.heard = ours.heard.is_some().then(|| Heard { since: kept.time, ..Heard::default() });
        *ours = index;
        self.age.fetch_add(1, SeqCst);
        true
    }

    /// Looks at what the journals say was changed since the list was kept. Gives the places that are right now, and
    /// those whose folders all have to be looked at.
    fn catch_up(&self, all: Vec<Id>, old: &[(String, Reached)], tell: &Arc<dyn Fn() + Send + Sync>) -> (Vec<Id>, Vec<Id>) {
        let (mut sure, mut unsure, mut folders) = (Vec::new(), Vec::new(), Vec::new());
        for id in all {
            let name = {
                let index = self.index.read().unwrap();
                index.now(id).filter(|&id| index.get(id).is(READ)).map(|id| names::text(index.name(id)))
            };
            let changed = name.and_then(|name| changed_since(letter(&name)?, old.iter().find(|o| o.0 == name)?.1, MANY));
            match changed {
                Some(changed) => {
                    sure.push(id);
                    folders.extend(changed);
                }
                None => unsure.push(id),
            }
        }
        // A folder before what is in it.
        folders.sort_unstable_by(|a, b| a.len().cmp(&b.len()).then_with(|| a.cmp(b)));
        folders.dedup();
        let (mut reader, mut listing, mut any) = (Reader::default(), Listing::default(), false);
        for folder in &folders {
            let _looking = self.looking.lock().unwrap();
            any |= read_again(&self.index, folder, &mut reader, &mut listing);
        }
        if any {
            tell();
        }
        (sure, unsure)
    }

    /// Looks at every folder of these places, slowly, in case a journal did not say everything.
    fn look_in_peace(&self, places: Vec<Id>, tell: &(dyn Fn() + Send + Sync)) {
        let names: Vec<Vec<u8>> = {
            let index = self.index.read().unwrap();
            places.into_iter().filter_map(|id| Some(index.name(index.now(id)?).to_vec())).collect()
        };
        std::thread::sleep(IN_PEACE);
        {
            let _looking = self.looking.lock().unwrap();
            self.quietly.store(true, SeqCst);
        }
        // The numbers may be others by now.
        let places = {
            let index = self.index.read().unwrap();
            index.inside(TOP).filter(|&id| names.iter().any(|n| n == index.name(id))).collect()
        };
        let changed = AtomicBool::new(false);
        check_all(&self.index, places, QUIET_HELPERS, &changed);
        if changed.load(SeqCst) {
            self.index.write().unwrap().add_up();
            tell();
        }
        self.quietly.store(false, SeqCst);
    }

    /// Reads what the app shows first, so that its first picture is whole. The list then takes the place of all this.
    fn show_first(&self) {
        // Another drive may have to wake up first, and the list would wait for it.
        let awake = std::env::var("SystemDrive").ok().and_then(|d| letter(&d));
        let known = KNOWN.iter().filter(|_| self.places.is_none()).filter_map(|&k| Some((Some(k), known_folder(k)?)));
        let first = self.keeping.iter().flat_map(|k| k.first.iter().map(|p| (None, p.clone())));
        for (which, path) in known.chain(first) {
            if self.places.is_none() && (awake.is_none() || letter(&String::from_utf16_lossy(&path)) != awake) {
                continue;
            }
            // Whoever holds this cannot have the list changed under it.
            let _looking = self.looking.lock().unwrap();
            if !self.is_opening() || self.is_checking() {
                return;
            }
            if read_way(&self.index, &path, false).is_some() {
                read_up_to(&self.index, &path, false);
                if let Some(which) = which {
                    self.known.write().unwrap().insert(which, path);
                }
            }
        }
    }

    /// The person's own folders are found before the rest, so the first page is whole straight away.
    fn first_things_first(&self) {
        // The last one is where apps keep their own things. Some people have it unhidden.
        for value in ["SystemRoot", "ProgramFiles", "ProgramFiles(x86)", "ProgramData", "APPDATA"].iter().filter_map(|n| std::env::var(n).ok()) {
            let path: Vec<u16> = value.strip_suffix("\\Roaming").unwrap_or(&value).encode_utf16().collect();
            if let Some(id) = read_way(&self.index, &path, self.is_checking()) {
                let mut index = self.index.write().unwrap();
                if let Some(id) = index.now(id) {
                    index.mark(id, QUIET);
                }
            }
        }
        for which in KNOWN {
            if let Some(path) = known_folder(which)
                && read_way(&self.index, &path, self.is_checking()).is_some()
            {
                self.known.write().unwrap().insert(which, path);
            }
        }
    }

    /// Reads these places and everything in them. With `check`, most of it is known from last time.
    fn count(&self, places: Vec<Id>, tell: &Arc<dyn Fn() + Send + Sync>, check: bool) {
        if !check {
            self.counting.store(true, SeqCst);
        }
        let (done, changed) = (AtomicBool::new(false), AtomicBool::new(false));
        std::thread::scope(|s| {
            let teller = s.spawn(|| {
                // While it is counting, the sizes on the screen grow. A check stays quiet as long as all is as it was.
                let mut said = false;
                while !done.load(SeqCst) {
                    std::thread::park_timeout(Duration::from_millis(120));
                    let say = !said && self.is_checking_long();
                    said |= say;
                    if !check || changed.swap(false, SeqCst) {
                        self.index.write().unwrap().add_up();
                        tell();
                    } else if say {
                        tell();
                    }
                }
            });
            if check {
                check_all(&self.index, places, HELPERS, &changed);
            } else {
                read_all(&self.index, places, HELPERS, &AtomicBool::new(false));
            }
            done.store(true, SeqCst);
            teller.thread().unpark();
        });
        {
            let mut index = self.index.write().unwrap();
            index.add_up();
            if let Some(heard) = &mut index.heard {
                heard.since = 0; // from now on it is seen as it happens
            }
        }
        self.counting.store(false, SeqCst);
        *self.checking.lock().unwrap() = None;
        tell();
    }

    fn count_drives(self: &Arc<Shelf>, tell: &Arc<dyn Fn() + Send + Sync>) {
        let now = drives();
        let which = |drives: &[Drive]| -> Vec<Mark> { drives.iter().map(|d| (format!("{}:", d.letter), d.serial)).collect() };
        let (before, after) = (which(&self.drives()), which(&now));
        if before == after {
            *self.drives.write().unwrap() = now;
            return;
        }
        // Whatever is pulled out is still in the list, as it was in the end.
        let gone: Vec<Drive> = self.drives().into_iter().filter(|d| !now.iter().any(|n| (n.letter, n.serial) == (d.letter, d.serial))).collect();
        self.keep_sticks(&gone);
        self.whole.lock().unwrap().retain(|serial, _| !gone.iter().any(|d| d.serial == *serial));
        *self.drives.write().unwrap() = now;
        let new = {
            let mut index = self.index.write().unwrap();
            // Another drive under the same letter is a new one.
            let still = top(after.iter().filter(|d| before.contains(d)).map(|d| d.0.as_str()));
            index.replace(TOP, &still);
            index.replace(TOP, &top(after.iter().map(|d| d.0.as_str()))).map(|c| c.unread).unwrap_or_default()
        };
        self.watch_drives(&new);
        self.count(new, tell, false);
        self.meet_sticks();
    }

    fn watch_drives(self: &Arc<Shelf>, places: &[Id]) {
        let drives = self.drives();
        for &place in places {
            let path = self.index.read().unwrap().path(place);
            // A drive that can be pulled out must not be kept busy by us, or Windows will not let it go.
            let stays = drives.is_empty() || drives.iter().any(|d| !d.can_leave && path.get(4) == Some(&(d.letter as u16)));
            let Some(mut watch) = stays.then(|| Watch::new(&path)).flatten() else { continue };
            let shelf = self.clone();
            // Without the \\?\ in front and the \ behind.
            let root = path[4..path.len() - 1].to_vec();
            std::thread::spawn(move || {
                let mut found = HashSet::new();
                while let Some(whole) = watch.wait(|changed| {
                    let folder = changed.iter().rposition(|&c| c == 92).map_or(&changed[..0], |i| &changed[..i]);
                    let mut path = root.clone();
                    if !folder.is_empty() {
                        path.push(92);
                        path.extend_from_slice(folder);
                    }
                    found.insert(path);
                }) {
                    if !whole {
                        shelf.every_folder_of(&root, &mut found);
                    }
                    shelf.changed.lock().unwrap().folders.extend(found.drain());
                    shelf.wake.notify_all();
                }
            });
        }
    }

    /// Windows lost count of the changes, so every folder of the drive is looked at again.
    fn every_folder_of(&self, root: &[u16], found: &mut HashSet<Vec<u16>>) {
        let index = self.index.read().unwrap();
        let mut line: Vec<Id> = index.lookup(root).into_iter().collect();
        while let Some(id) = line.pop() {
            let path = index.path(id);
            found.insert(path[4..path.len() - 1].to_vec());
            line.extend(index.inside(id).filter(|&id| index.get(id).flags & (FOLDER | crate::index::LINK) == FOLDER));
        }
    }
}

/// A stick, a card or another drive with a plug. Not a disc, and not a folder on another PC.
fn is_stick(d: &Drive) -> bool {
    d.can_leave && d.serial != 0 && matches!(d.kind, DriveKind::Removable | DriveKind::Fixed)
}

/// The letter of the drive a place is on.
fn letter(place: &str) -> Option<char> {
    let mut letters = place.chars();
    let letter = letters.next().filter(char::is_ascii_alphabetic)?;
    (letters.next() == Some(':')).then_some(letter.to_ascii_uppercase())
}

/// The top of the list, with these places in it.
fn top<'a>(places: impl Iterator<Item = &'a str>) -> Listing {
    let mut listing = Listing::default();
    places.for_each(|p| listing.push(&p.encode_utf16().collect::<Vec<_>>(), 0, 0, FOLDER));
    listing
}
