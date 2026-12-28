//! Keeps the safety net right: the person's own files are held in it, so that they can come back for a while even after
//! they were deleted for good. Only if the person turned it on. How a file is held is in `speed_change::net`.

use crate::diary::is_passing;
use crate::kept;
use speed_base::index::{BURIED, FOLDER, GONE, HIDDEN, Id, Index, LINK, ONLINE, QUIET};
use speed_base::shelf::Shelf;
use speed_base::windows::{let_others_first, now, number_of, room_on};
use speed_change::net::{all, hold, let_go, names, tidy};
use speed_change::{Path, name_of};
use std::collections::{HashMap, HashSet};
use std::os::windows::ffi::OsStrExt;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Condvar, Mutex, RwLock};
use std::time::Duration;

const FILE: &str = "Speed Files net.bin";
const HEAD: &[u8] = b"Speed Files net 1\n";
/// So many days it holds on to a file that is gone.
pub const DAYS: u64 = 30;
const DAY: u64 = 864_000_000_000;
/// A bigger file would keep too much room from the person who deleted it to get some.
pub const BIGGEST: u64 = 2_000_000_000;
/// Of a drive that is fuller than this many parts in a hundred, the oldest are let go.
const FULL: u64 = 95;
const OFTEN: Duration = Duration::from_secs(60);

/// A file that is held.
#[derive(Clone, Debug, PartialEq)]
pub struct One {
    pub path: Path,
    pub size: u64,
    pub time: u64,
    pub number: u64,
    pub link: Path,
    /// When it was seen that nothing else leads to it any more. 0 while it is still there.
    pub gone: u64,
}

/// How much is in it, for telling the person.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Holds {
    pub files: usize,
    pub gone: usize,
    pub room: u64,
}

#[derive(Default)]
struct Shared {
    on: AtomicBool,
    ones: RwLock<Vec<One>>,
    /// Which one has this path, in small letters, and which this number on its drive.
    places: RwLock<HashMap<Path, usize>>,
    /// What the person marked besides their own folders.
    pins: Mutex<Vec<Path>>,
    asked: Mutex<Option<Wish>>,
    /// Goes up whenever something else is held.
    turn: AtomicU64,
    wake: Condvar,
}

#[derive(Clone, Copy, PartialEq)]
enum Wish {
    Look,
    /// Let go of what is gone, or of everything.
    Empty,
    Off,
}

#[derive(Clone, Default)]
pub struct Net(Arc<Shared>);

fn small(path: &[u16]) -> Path {
    String::from_utf16_lossy(path).to_lowercase().encode_utf16().collect()
}

/// The folder where the app keeps its things.
pub fn own() -> Option<Path> {
    Some(std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("speed.exe").as_os_str().encode_wide().collect())
}

impl Net {
    pub fn new(on: bool, pins: Vec<Path>) -> Net {
        let net = Net::default();
        net.0.on.store(on, Relaxed);
        *net.0.pins.lock().unwrap() = pins;
        net
    }

    pub fn is_on(&self) -> bool {
        self.0.on.load(Relaxed)
    }

    /// All that would be gone if it was not held.
    pub fn gone(&self) -> Vec<One> {
        self.0.ones.read().unwrap().iter().filter(|o| o.gone > 0).cloned().collect()
    }

    /// Whether a file that is still there would come back from here.
    pub fn has(&self, path: &[u16]) -> bool {
        self.is_on() && self.0.places.read().unwrap().contains_key(&small(path))
    }

    pub fn changes(&self) -> u64 {
        self.0.turn.load(Relaxed)
    }

    pub fn holds(&self) -> Holds {
        let ones = self.0.ones.read().unwrap();
        let gone = ones.iter().filter(|o| o.gone > 0);
        gone.fold(Holds { files: ones.len(), ..Holds::default() }, |all, o| Holds { gone: all.gone + 1, room: all.room + o.size, ..all })
    }

    pub fn turn(&self, on: bool) {
        self.0.on.store(on, Relaxed);
        *self.0.asked.lock().unwrap() = Some(if on { Wish::Look } else { Wish::Off });
        self.0.wake.notify_one();
    }

    /// Looks again now, and not in a minute.
    pub fn look(&self) {
        if self.is_on() {
            self.wish(Wish::Look);
        }
    }

    /// Lets go of these files at once, if nothing else leads to them any more: by drive and number.
    pub fn let_go_of(&self, files: &[(u16, u64)]) {
        let files: HashSet<&(u16, u64)> = files.iter().collect();
        for one in self.0.ones.read().unwrap().iter().filter(|o| files.contains(&(o.path.first().map_or(0, |c| c | 32), o.number))) {
            if names(&one.link) == Some(1) {
                let_go(&one.link);
            }
        }
        self.look();
    }

    /// Lets go of all that is gone.
    pub fn empty(&self) {
        self.wish(Wish::Empty);
    }

    pub fn pins(&self, pins: &[Path]) {
        *self.0.pins.lock().unwrap() = pins.to_vec();
    }

    fn wish(&self, wish: Wish) {
        let mut asked = self.0.asked.lock().unwrap();
        // Only looking can wait for the next time, what the person said cannot.
        if wish != Wish::Look || asked.is_none() {
            *asked = Some(wish);
        }
        self.0.wake.notify_one();
    }

    /// The second name of a file that was at this place, if that is all that is left of it. `number` may be 0.
    pub fn of(&self, path: &[u16], size: u64, time: u64, number: u64) -> Option<Path> {
        let ones = self.0.ones.read().unwrap();
        if ones.is_empty() {
            return None;
        }
        let one = &ones[*self.0.places.read().unwrap().get(&small(path))?];
        let same = if number != 0 { one.number == number } else { size == 0 || (one.size, one.time) == (size, time) || one.gone > 0 };
        (same && names(&one.link) == Some(1)).then(|| one.link.clone())
    }

    /// From now on it is looked after in the background. `tell` is called when something else is held.
    pub fn open(&self, shelf: Arc<Shelf>, tell: impl Fn() + Send + 'static) {
        let shared = self.0.clone();
        std::thread::spawn(move || {
            let_others_first();
            let Some(own) = own() else { return };
            let mut mine = None;
            let mut done = None;
            loop {
                let wish = {
                    let asked = shared.asked.lock().unwrap();
                    shared.wake.wait_timeout_while(asked, if done.is_none() { Duration::from_secs(5) } else { OFTEN }, |a| a.is_none()).unwrap().0.take()
                };
                let on = shared.on.load(Relaxed);
                if (!on && wish.is_none()) || shelf.is_opening() || shelf.is_counting() || shelf.is_checking() {
                    if let Some(wish) = wish {
                        shared.asked.lock().unwrap().get_or_insert(wish);
                        std::thread::sleep(Duration::from_millis(200));
                    }
                    continue;
                }
                // With two windows open, one of them looks after it, and the other reads what that one wrote.
                if mine.is_none() {
                    mine = lock("Speed Files net.lock");
                    if mine.is_some() || done.is_none() {
                        shared.put(kept::read(FILE).and_then(|b| unpack(&b)).unwrap_or_default());
                    }
                    if mine.is_some() {
                        let mut ones = shared.ones.read().unwrap().clone();
                        let drives: Vec<Path> = shelf.drives().iter().filter(|d| !d.can_leave && d.system == "NTFS").map(|d| vec![d.letter as u16, 58]).collect();
                        adopt(&mut ones, drives.iter().flat_map(|drive| all(drive, &own)).collect());
                        shared.put(ones);
                    }
                }
                if mine.is_none() {
                    shared.put(kept::read(FILE).and_then(|b| unpack(&b)).unwrap_or_default());
                    done = Some(0);
                    tell();
                    continue;
                }
                let pins = shared.pins.lock().unwrap().clone();
                let (changes, wanted) = {
                    let index = shelf.index.read().unwrap();
                    let changes = index.changes() ^ (pins.len() as u64) << 48;
                    if wish.is_none() && done == Some(changes) {
                        continue;
                    }
                    (changes, if on && wish != Some(Wish::Off) { wanted(&index, &homes(&shelf, &index, &pins), &|_, size| size <= BIGGEST) } else { Vec::new() })
                };
                let before = shared.ones.read().unwrap().clone();
                let after = match wish {
                    Some(Wish::Off) => {
                        let mut drives: Vec<Path> = before.iter().map(|o| o.path[..2].to_vec()).chain([own[..2].to_vec()]).collect();
                        drives.sort();
                        drives.dedup();
                        for drive in &drives {
                            all(drive, &own).iter().for_each(|link| {
                                let_go(link);
                            });
                            tidy(drive, &own);
                        }
                        Vec::new()
                    }
                    Some(Wish::Empty) => before.iter().filter(|o| names(&o.link) != Some(1) || !let_go(&o.link)).cloned().collect(),
                    _ => look(before.clone(), wanted, now(), &own, &|| !shared.on.load(Relaxed)),
                };
                let after = if wish == Some(Wish::Off) { after } else { make_room(after, &room_on) };
                done = Some(changes);
                if after != before {
                    kept::write(FILE, &pack(&after));
                    shared.put(after);
                    tell();
                }
            }
        });
    }
}

impl Shared {
    fn put(&self, ones: Vec<One>) {
        let places = ones.iter().enumerate().map(|(n, o)| (small(&o.path), n)).collect();
        let mut all = self.ones.write().unwrap();
        *self.places.write().unwrap() = places;
        *all = ones;
        self.turn.fetch_add(1, Relaxed);
    }
}

/// Only one window may look after the net, and one after the versions. It is held open until the program ends.
pub fn lock(name: &str) -> Option<std::fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    let at = kept::list_file()?.with_file_name(name);
    std::fs::OpenOptions::new().write(true).create(true).truncate(false).share_mode(0).open(at).ok()
}

/// The person's own folders and those they marked, on the drives that always stay.
pub fn homes(shelf: &Shelf, index: &Index, pins: &[Path]) -> Vec<Id> {
    let known = shelf.known(index).into_iter().map(|k| k.1);
    let stays = |p: &Path| shelf.drives().iter().any(|d| !d.can_leave && d.system == "NTFS" && p.first() == Some(&(d.letter as u16)));
    known.chain(pins.iter().filter_map(|p| index.lookup(p))).filter(|&id| stays(&crate::page::path(index, id))).collect()
}

/// The files in these folders that are worth keeping, with their size and date. `may` is asked by name and size.
pub fn wanted(index: &Index, folders: &[Id], may: &dyn Fn(&str, u64) -> bool) -> Vec<(Path, u64, u64)> {
    let mut found = Vec::new();
    let mut seen = HashSet::new();
    let mut line: Vec<Id> = folders.to_vec();
    while let Some(folder) = line.pop() {
        if !seen.insert(folder) {
            continue;
        }
        for id in index.inside(folder) {
            let e = index.get(id);
            if e.is(GONE | HIDDEN | BURIED | QUIET | LINK | ONLINE) {
                continue;
            }
            if e.is(FOLDER) {
                line.push(id);
            } else if e.size > 0 && may(std::str::from_utf8(index.name(id)).unwrap_or(""), e.size) {
                let path = crate::page::path(index, id);
                if !is_passing(name_of(&path)) {
                    found.push((path, e.size, e.time));
                }
            }
        }
    }
    found
}

/// Second names that are not in the list, because it was lost or not written any more. They are taken in again, or what
/// they hold would never be let go.
fn adopt(ones: &mut Vec<One>, links: Vec<Path>) {
    let known: HashSet<Path> = ones.iter().map(|o| small(&o.link)).collect();
    for link in links.into_iter().filter(|link| !known.contains(&small(link))) {
        let name = name_of(&link);
        let Ok(number) = u64::from_str_radix(&String::from_utf16_lossy(&name[..16]), 16) else { continue };
        // Where it was is not known any more, only what it was called.
        let path = [&link[..3], &name[17..]].concat();
        ones.push(One { path, size: 0, time: 0, number, link, gone: 0 });
    }
}

/// Holds what is new, follows what moved, and lets go of what was away long enough. Gives what is held then.
fn look(mut ones: Vec<One>, wanted: Vec<(Path, u64, u64)>, now: u64, own: &[u16], stop: &dyn Fn() -> bool) -> Vec<One> {
    let key = |path: &[u16], number: u64| (path.first().map_or(0, |c| c | 32), number);
    let mut places: HashMap<Path, usize> = ones.iter().enumerate().map(|(n, o)| (o.path.clone(), n)).collect();
    let mut numbers: HashMap<(u16, u64), usize> = ones.iter().enumerate().map(|(n, o)| (key(&o.path, o.number), n)).collect();
    let mut seen = vec![false; ones.len()];
    let mut taken: HashSet<Path> = HashSet::new();
    for (path, size, time) in wanted {
        if stop() {
            return ones;
        }
        if let Some(&n) = places.get(&path)
            && (ones[n].size, ones[n].time, ones[n].gone) == (size, time, 0)
        {
            seen[n] = true;
            continue;
        }
        let number = number_of(&path);
        if number == 0 {
            continue;
        }
        if let Some(&n) = numbers.get(&key(&path, number)) {
            (ones[n].size, ones[n].time, ones[n].gone) = (size, time, 0);
            ones[n].path.clone_from(&path);
            seen[n] = true;
        } else if let Ok(link) = hold(&path, number, own) {
            numbers.insert(key(&path, number), ones.len());
            ones.push(One { path: path.clone(), size, time, number, link, gone: 0 });
            seen.push(true);
        }
        taken.insert(path);
    }
    places.clear();
    let mut n = 0;
    ones.retain_mut(|one| {
        n += 1;
        if seen[n - 1] {
            return true;
        }
        match names(&one.link) {
            // A drive may be away for a while, and what is held on it is still there then.
            None => room_on(one.path[0] as u8 as char).is_none(),
            Some(1) => {
                // Apps often write a file anew under the old name. Then the old one is not what anybody misses.
                let over = taken.contains(&one.path) || (one.gone > 0 && now.saturating_sub(one.gone) > DAYS * DAY);
                one.gone = if one.gone > 0 { one.gone } else { now };
                !(over && let_go(&one.link))
            }
            // It moved out of these folders, or it is in the recycle bin.
            Some(_) => {
                one.gone = 0;
                true
            }
        }
    });
    ones
}

/// On a drive that is almost full, those that went first are let go. `room` gives how much is free, and how much there is.
fn make_room(mut ones: Vec<One>, room: &dyn Fn(char) -> Option<(u64, u64)>) -> Vec<One> {
    let mut gone: Vec<(u64, usize)> = ones.iter().enumerate().filter(|(_, o)| o.gone > 0).map(|(n, o)| (o.gone, n)).collect();
    gone.sort();
    let mut away = HashSet::new();
    for (_, n) in gone {
        let tight = room(ones[n].path[0] as u8 as char).is_some_and(|(free, total)| (total - free.min(total)) as u128 * 100 >= total as u128 * FULL as u128);
        if tight && let_go(&ones[n].link) {
            away.insert(n);
        }
    }
    let mut n = 0;
    ones.retain(|_| {
        n += 1;
        !away.contains(&(n - 1))
    });
    ones
}

fn pack(ones: &[One]) -> Vec<u8> {
    let mut out = HEAD.to_vec();
    out.extend((ones.len() as u64).to_le_bytes());
    for o in ones {
        [o.size, o.time, o.number, o.gone].iter().for_each(|n| out.extend(n.to_le_bytes()));
        for text in [&o.path, &o.link] {
            out.extend((text.len() as u32).to_le_bytes());
            out.extend(text.iter().flat_map(|c| c.to_le_bytes()));
        }
    }
    out
}

fn unpack(bytes: &[u8]) -> Option<Vec<One>> {
    let mut rest = bytes.strip_prefix(HEAD)?;
    let number = |rest: &mut &[u8]| {
        let (n, more) = rest.split_first_chunk::<8>()?;
        *rest = more;
        Some(u64::from_le_bytes(*n))
    };
    let text = |rest: &mut &[u8]| {
        let (n, more) = rest.split_first_chunk::<4>()?;
        let (text, more) = more.split_at_checked((u32::from_le_bytes(*n) as usize).checked_mul(2)?)?;
        *rest = more;
        Some(text.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect::<Path>())
    };
    let mut ones = Vec::new();
    for _ in 0..number(&mut rest)? {
        let [size, time, own, gone] = [(); 4].map(|_| number(&mut rest));
        let one = One { size: size?, time: time?, number: own?, gone: gone?, path: text(&mut rest)?, link: text(&mut rest)? };
        // Only what is a second name of ours is ever taken for one.
        if matches!(&one.path[..], [_, 58, 92, _, ..]) && !one.path.contains(&0) && speed_change::net::is_held(&one.link) {
            ones.push(one);
        }
    }
    rest.is_empty().then_some(ones)
}

#[cfg(test)]
mod tests {
    use super::*;
    use speed_window::wide;
    use std::fs;

    #[test]
    fn held_followed_and_let_go() {
        let room = std::env::temp_dir().join(format!("speed-files-net-{}", std::process::id()));
        for folder in ["mine", "own", "else"] {
            fs::create_dir_all(room.join(folder)).unwrap();
        }
        let at = |name: &str| wide(room.join(name).to_str().unwrap());
        let own = at("own");
        let put = |name: &str, what: &str| fs::write(room.join(name), what).unwrap();
        let about = |name: &str| (at(name), fs::metadata(room.join(name)).unwrap().len(), std::os::windows::fs::MetadataExt::last_write_time(&fs::metadata(room.join(name)).unwrap()));
        let now = 1000 * DAY;
        let look = |ones: Vec<One>, names: &[&str], now: u64| look(ones, names.iter().map(|n| about(n)).collect(), now, &own, &|| false);
        let says = |ones: &[One]| ones.iter().map(|o| (String::from_utf16_lossy(name_of(&o.path)), o.gone / DAY)).collect::<Vec<_>>();
        put(r"mine\a.txt", "one");
        put(r"mine\b.txt", "two");
        put(r"mine\c.txt", "three");
        let ones = look(Vec::new(), &[r"mine\a.txt", r"mine\b.txt", r"mine\c.txt"], now);
        assert_eq!((ones.len(), ones.iter().all(|o| names(&o.link) == Some(2))), (3, true));
        assert_eq!(unpack(&pack(&ones)), Some(ones.clone()));
        // One gets another name, one is deleted for good, and one is written anew by an app.
        fs::rename(room.join(r"mine\a.txt"), room.join(r"mine\z.txt")).unwrap();
        fs::remove_file(room.join(r"mine\b.txt")).unwrap();
        fs::remove_file(room.join(r"mine\c.txt")).unwrap();
        put(r"mine\c.txt", "three and more");
        let ones = look(ones, &[r"mine\z.txt", r"mine\c.txt"], now);
        assert_eq!(says(&ones), [("z.txt".into(), 0), ("b.txt".into(), 1000), ("c.txt".into(), 0)]);
        assert_eq!(fs::read_to_string(std::ffi::OsString::from_utf16_lossy_path(&ones[1].link)).unwrap(), "two");
        // The number of a file leads to its own name, never to the second one, and nowhere if that is all there is.
        let numbers = speed_base::windows::Numbers::new(own[0] as u8 as char).unwrap();
        let place = |n: usize| if let speed_base::windows::Numbered::At { path, .. } = numbers.ask(ones[n].number) { Some(String::from_utf16_lossy(name_of(&path))) } else { None };
        assert_eq!((place(0), place(1), place(2)), (Some("z.txt".into()), None, Some("c.txt".into())));
        assert_eq!(numbers.ask(ones[1].number), speed_base::windows::Numbered::Gone);
        // It is found by where it was, and only while nothing else is left of it.
        let net = Net::default();
        net.0.put(ones.clone());
        assert_eq!(net.of(&at(r"mine\B.txt"), 3, ones[1].time, 0), Some(ones[1].link.clone()));
        assert_eq!((net.of(&at(r"mine\z.txt"), 3, ones[0].time, 0), net.of(&at(r"mine\no.txt"), 3, 1, 0)), (None, None));
        assert_eq!(net.holds(), Holds { files: 3, gone: 1, room: 3 });
        // Without its list it finds all of them again.
        let mut again = Vec::new();
        adopt(&mut again, ones.iter().map(|o| o.link.clone()).collect());
        let mut again = look(again, &[r"mine\z.txt", r"mine\c.txt"], now);
        again.sort_by_key(|o| o.number);
        let mut same = ones.clone();
        same.sort_by_key(|o| o.number);
        assert_eq!(again.iter().map(|o| (o.number, o.gone, &o.link)).collect::<Vec<_>>(), same.iter().map(|o| (o.number, o.gone, &o.link)).collect::<Vec<_>>());
        assert_eq!(again.iter().filter(|o| o.gone == 0).map(|o| &o.path).collect::<HashSet<_>>(), same.iter().filter(|o| o.gone == 0).map(|o| &o.path).collect::<HashSet<_>>());
        adopt(&mut again, same.iter().map(|o| o.link.clone()).collect());
        assert_eq!(again.len(), 3);
        // What moved to another folder stays held. What was away for a month is let go, or sooner if the drive is full.
        fs::rename(room.join(r"mine\z.txt"), room.join(r"else\z.txt")).unwrap();
        let ones = look(ones, &[r"mine\c.txt"], now + 29 * DAY);
        assert_eq!(says(&ones).len(), 3);
        assert_eq!(make_room(ones.clone(), &|_| Some((50, 100))).len(), 3);
        let later = look(ones.clone(), &[r"mine\c.txt"], now + 31 * DAY);
        assert_eq!(says(&later), [("z.txt".into(), 0), ("c.txt".into(), 0)]);
        fs::remove_file(room.join(r"mine\c.txt")).unwrap();
        let ones = look(later, &[], now + 31 * DAY);
        assert_eq!(make_room(ones, &|_| Some((2_000_000, 100_000_000))).len(), 1);
        assert_eq!(fs::read_to_string(room.join(r"else\z.txt")).unwrap(), "one");
        fs::remove_dir_all(room).unwrap();
    }

    trait FromPath {
        fn from_utf16_lossy_path(path: &[u16]) -> std::ffi::OsString;
    }
    impl FromPath for std::ffi::OsString {
        fn from_utf16_lossy_path(path: &[u16]) -> std::ffi::OsString {
            std::os::windows::ffi::OsStringExt::from_wide(path)
        }
    }
}
