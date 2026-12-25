//! The index of the whole PC, kept right in the background: it is filled once, and after that every change on a
//! drive is looked at within a moment.
//!
//! An app can keep the list between starts. Then it is there at once the next time, and every folder is looked
//! at again right away, those on the screen first.

use crate::index::{FOLDER, Id, Index, Listing, QUIET, READ, TOP};
use crate::kept::{self, Kept, Mark};
use crate::scan::{check_all, read_again, read_all, read_up_to, read_way};
use crate::windows::{Drive, Known, Reader, Watch, drives, known_folder, now};
use std::collections::{HashMap, HashSet};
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

/// Where an app keeps the list between starts. The base itself writes nothing.
pub struct Keeping {
    pub load: fn() -> Option<Vec<u8>>,
    /// Says whether it worked.
    pub save: fn(&[u8]) -> bool,
}

pub struct Shelf {
    pub index: RwLock<Index>,
    drives: RwLock<Vec<Drive>>,
    known: RwLock<HashMap<Known, Vec<u16>>>,
    counting: AtomicBool,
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
}

#[derive(Default)]
struct Changed {
    folders: HashSet<Vec<u16>>,
    /// The folders on the screen. They are looked at first.
    watching: Vec<Vec<u16>>,
    drives: bool,
}

pub const KNOWN: [Known; 6] = [Known::Desktop, Known::Documents, Known::Downloads, Known::Pictures, Known::Music, Known::Videos];

impl Shelf {
    /// Starts reading at once and returns at once. `tell` is called from another thread whenever there is something new to show.
    /// `places` are folders to read in place of the drives, for testing.
    pub fn open(places: Option<Vec<String>>, keeping: Option<Keeping>, tell: impl Fn() + Send + Sync + 'static) -> Arc<Shelf> {
        let drives = if places.is_some() { Vec::new() } else { drives() };
        let names = places.clone().unwrap_or_else(|| drives.iter().map(|d| format!("{}:", d.letter)).collect());
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let shelf = Arc::new(Shelf {
            index: RwLock::new(Index::new(&names)),
            drives: RwLock::new(drives),
            known: RwLock::default(),
            counting: AtomicBool::new(true),
            checking: Mutex::new(None),
            keeping,
            kept_at: Mutex::new(0),
            places,
            age: AtomicU64::new(0),
            changed: Mutex::default(),
            wake: Condvar::new(),
            looking: Mutex::new(()),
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
    }

    fn keep_list(&self, old: Duration) {
        let Some(keeping) = &self.keeping else { return };
        let mut kept_at = self.kept_at.lock().unwrap();
        // A list that is only half right must never take the place of a whole one.
        if self.is_counting() || self.is_checking() || u128::from(now().abs_diff(*kept_at)) * 100 < old.as_nanos() {
            return;
        }
        let time = now();
        let bytes = kept::pack(&self.index.read().unwrap(), &self.marks(), time);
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

    pub fn drives(&self) -> Vec<Drive> {
        self.drives.read().unwrap().clone()
    }

    /// Numbers of things are only good as long as this stays the same. Ask while holding the index.
    pub fn age(&self) -> u64 {
        self.age.load(SeqCst)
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

    /// A drive came or went.
    pub fn look_at_drives(&self) {
        self.changed.lock().unwrap().drives = true;
        self.wake.notify_all();
    }

    fn keep(self: Arc<Shelf>, tell: Arc<dyn Fn() + Send + Sync>) {
        let kept = self.keeping.as_ref().and_then(|k| kept::unpack(&(k.load)()?));
        let check = kept.is_some_and(|kept| self.take_over(kept));
        if self.places.is_none() {
            self.first_things_first();
        }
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
        self.count(all, &tell, check);
        self.keep_list(OLD_AT_START);

        let (mut reader, mut listing) = (Reader::default(), Listing::default());
        let mut full_look = Instant::now();
        loop {
            let (now, drives) = {
                let mut changed = self.changed.lock().unwrap();
                loop {
                    let seen = changed.watching.iter().any(|f| changed.folders.contains(f));
                    if changed.drives || seen || (!changed.folders.is_empty() && full_look.elapsed() >= LATER) {
                        break;
                    }
                    let wait = if changed.folders.is_empty() { Duration::from_secs(3600) } else { LATER.saturating_sub(full_look.elapsed()) + Duration::from_millis(1) };
                    changed = self.wake.wait_timeout(changed, wait).unwrap().0;
                }
                let drives = std::mem::take(&mut changed.drives);
                let now: Vec<Vec<u16>> = if full_look.elapsed() >= LATER {
                    full_look = Instant::now();
                    changed.folders.drain().collect()
                } else {
                    let seen = changed.watching.clone();
                    seen.into_iter().filter(|f| changed.folders.remove(f)).collect()
                };
                (now, drives)
            };
            if drives {
                self.count_drives(&tell);
            }
            let mut any = drives;
            let looking = self.looking.lock().unwrap();
            for path in now {
                any |= read_again(&self.index, &path, &mut reader, &mut listing);
            }
            if self.index.read().unwrap().is_messy() {
                let mut index = self.index.write().unwrap();
                index.tidy();
                self.age.fetch_add(1, SeqCst);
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
        index.tidy();
        index.add_up();

        let _looking = self.looking.lock().unwrap();
        let mut ours = self.index.write().unwrap();
        // In this order, so that there is no moment in which the list seems to be whole.
        *self.checking.lock().unwrap() = Some(Instant::now());
        self.counting.store(index.inside(TOP).any(|id| !index.get(id).is(READ)), SeqCst);
        *self.kept_at.lock().unwrap() = kept.time;
        *ours = index;
        self.age.fetch_add(1, SeqCst);
        true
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
        self.index.write().unwrap().add_up();
        self.counting.store(false, SeqCst);
        *self.checking.lock().unwrap() = None;
        tell();
    }

    fn count_drives(self: &Arc<Shelf>, tell: &Arc<dyn Fn() + Send + Sync>) {
        let now = drives();
        let which = |drives: &[Drive]| -> Vec<Mark> { drives.iter().map(|d| (format!("{}:", d.letter), d.serial)).collect() };
        let (before, after) = (which(&self.drives()), which(&now));
        *self.drives.write().unwrap() = now;
        if before == after {
            return;
        }
        let new = {
            let mut index = self.index.write().unwrap();
            // Another drive under the same letter is a new one.
            let still = top(after.iter().filter(|d| before.contains(d)).map(|d| d.0.as_str()));
            index.replace(TOP, &still);
            index.replace(TOP, &top(after.iter().map(|d| d.0.as_str()))).map(|c| c.unread).unwrap_or_default()
        };
        self.watch_drives(&new);
        self.count(new, tell, false);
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

/// The top of the list, with these places in it.
fn top<'a>(places: impl Iterator<Item = &'a str>) -> Listing {
    let mut listing = Listing::default();
    places.for_each(|p| listing.push(&p.encode_utf16().collect::<Vec<_>>(), 0, 0, FOLDER));
    listing
}
