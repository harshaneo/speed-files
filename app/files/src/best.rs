//! Finds photos of the same scene and versions of the same document, and says which one is the best and why. All of it
//! happens on this PC and in memory: nothing of what is in the files is written down or sent anywhere.
//!
//! How photos are compared is in `alike.rs`. Two documents are versions of each other if most of the shorter one is in
//! the longer one, word for word, whatever they are called. It only reads: what goes is up to the person.

use crate::hands::Do;
use crate::talk::{Dialog, Part, Sheet};
use crate::{Act, Files, say};
use crate::alike::{Close, Print, Quality, Shot, judge, really, same_scene};
use speed_base::index::{BURIED, FOLDER, GONE, Id, Index, LINK, ONLINE, QUIET};
use speed_base::names;
use speed_base::shelf::Shelf;
use speed_base::words;
use speed_change::notes::{notes_of, up_of};
use speed_change::photos::{Head, Notes};
use speed_change::{Path, name_of};
use speed_window::{Seen, many_pictures, picture_seen};
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::fs::File;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Read;
use std::os::windows::ffi::OsStringExt;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};

/// What the page is called, and what tells how it finds out.
pub const WHICH: &str = "Which is the best one?";
pub const HOW: &str = "How it decides";

const PHOTOS: [&str; 10] = ["jpg", "jpeg", "jpe", "png", "webp", "heic", "heif", "tif", "tiff", "bmp"];
const PAPERS: [&str; 18] = ["pdf", "docx", "docm", "doc", "rtf", "odt", "pptx", "pptm", "ppt", "odp", "xlsx", "xlsm", "xls", "ods", "pages", "numbers", "key", "ppsx"];
/// Smaller pictures are signs and buttons, and bigger ones would hold up all the others.
const PHOTO: std::ops::Range<u64> = 20_000..200 << 20;
/// The start of a photo mostly holds a small one, and that is enough for a first look.
const START: u64 = 128 << 10;
/// Photos taken within so many seconds may be further apart: people walk around in them.
const MOMENT: u64 = 60;
/// A photo is only compared with so many others that look the most like it.
const NEAREST: usize = 40;
/// So many of the 64 places may be different, and for photos of one moment.
const OFF: u32 = 16;
const OFF_IN_A_MOMENT: u32 = 28;
/// So much has to be found again at the first look, and then at the closer one.
const MAYBE: f32 = 0.45;
/// The same for two pictures of a screen.
const MAYBE_SCREEN: f32 = 0.95;
const SAME: f32 = 0.65;
const SAME_IN_A_MOMENT: f32 = 0.45;
/// Pictures of a screen mostly are alike, and one other word is what they are about.
const SAME_SCREEN: f32 = 0.995;
/// More photos of one kind are not looked at in one go, because all of them are in memory at once.
const AT_ONCE: usize = 400;
/// So many words that follow each other count as one piece.
const PIECE: usize = 4;
/// Shorter documents say too little to be compared.
const FEWEST: usize = 25;
/// So much of the shorter one has to be in the longer one, and so long the shorter one has to be next to it.
const SHARED: f32 = 0.6;
const SHORTEST: f32 = 0.25;
/// Bills and minutes are written over the one before. They are only the same if hardly a word is different.
const SHARED_IN_A_ROW: f32 = 0.985;
/// What stands in more documents than this is on everybody's letter paper.
const COMMON: usize = 60;
/// So long a search waits for somebody who looked into a folder and comes back.
const STAYS: Duration = Duration::from_secs(600);

/// Where to look.
#[derive(Clone, Debug, PartialEq)]
pub struct Asked {
    /// Empty for the whole PC.
    pub at: Path,
    pub hidden: bool,
}

/// A file as it was when it was read, and what is said of it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct One {
    pub path: Path,
    pub size: u64,
    pub time: u64,
    /// Why it is the best one, or what the best one has over it.
    pub says: String,
    /// More of it, for those who want to know.
    pub more: String,
    /// How much there is in it next to the others, up to 1.
    pub part: f32,
    /// Nothing is lost without it.
    pub extra: bool,
}

/// Files that belong together. The first one is the best.
#[derive(Clone, Debug, PartialEq)]
pub struct Set {
    pub photos: bool,
    pub files: Vec<One>,
}

impl Set {
    fn newest(&self) -> u64 {
        self.files.iter().map(|f| f.time).max().unwrap_or(0)
    }
}

/// How far a search is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Far {
    /// So many files of so many were looked at.
    Looking(usize, usize),
    /// So many of those that look alike were compared closely.
    Comparing(usize, usize),
    Over,
}

#[derive(Default)]
struct Work {
    stop: AtomicBool,
    /// Who shows it. One of them is `Finder` itself, which only keeps it.
    look: OnceLock<Weak<Look>>,
    found: Mutex<Vec<Set>>,
    read: AtomicUsize,
    all: AtomicUsize,
    done: AtomicUsize,
    total: AtomicUsize,
    /// How many could not be read, and documents without words.
    shut: AtomicUsize,
    over: AtomicBool,
}

impl Work {
    /// Waits while no page shows it, so that it never reads for nobody. False when it is to end.
    fn goes_on(&self) -> bool {
        let since = Instant::now();
        while !self.stop.load(Relaxed) && self.look.get().is_some_and(|l| l.strong_count() < 2) {
            if since.elapsed() > STAYS {
                self.stop.store(true, Relaxed);
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        !self.stop.load(Relaxed)
    }

    fn put(&self, set: Set) {
        let mut found = self.found.lock().unwrap();
        let place = found.partition_point(|s| s.newest() >= set.newest());
        found.insert(place, set);
    }
}

/// One search. It waits while no page shows it, and ends when nobody keeps it any more.
pub struct Look {
    pub asked: Asked,
    work: Arc<Work>,
}

impl Drop for Look {
    fn drop(&mut self) {
        self.work.stop.store(true, Relaxed);
    }
}

impl Look {
    /// What belongs together, the newest first.
    pub fn found(&self) -> Vec<Set> {
        self.work.found.lock().unwrap().clone()
    }

    /// The set this file is in.
    pub fn set_of(&self, path: &[u16]) -> Option<Set> {
        self.work.found.lock().unwrap().iter().find(|s| s.files.iter().any(|f| f.path == path)).cloned()
    }

    pub fn far(&self) -> Far {
        let total = self.work.total.load(Relaxed);
        match () {
            _ if self.work.over.load(Relaxed) => Far::Over,
            _ if total > 0 => Far::Comparing(self.work.done.load(Relaxed).min(total), total),
            _ => Far::Looking(self.work.read.load(Relaxed), self.work.all.load(Relaxed)),
        }
    }

    pub fn shut(&self) -> usize {
        self.work.shut.load(Relaxed)
    }
}

pub struct Finder {
    /// The one that was asked for last, and when.
    kept: Mutex<Option<(Arc<Look>, Instant)>>,
    tell: Arc<dyn Fn() + Send + Sync>,
}

impl Finder {
    pub fn new(tell: impl Fn() + Send + Sync + 'static) -> Finder {
        Finder { kept: Mutex::default(), tell: Arc::new(tell) }
    }

    /// The next one who asks gets a new search.
    pub fn forget(&self) {
        let old = self.kept.lock().unwrap().take();
        drop(old);
    }

    /// The search for this. It starts with the first one who asks.
    pub fn get(&self, shelf: &Arc<Shelf>, asked: Asked) -> Arc<Look> {
        let mut kept = self.kept.lock().unwrap();
        kept.take_if(|k| k.1.elapsed() > STAYS || k.0.asked != asked || k.0.work.stop.load(Relaxed));
        if let Some((look, when)) = &mut *kept {
            *when = Instant::now();
            return look.clone();
        }
        let work = Arc::new(Work::default());
        let look = Arc::new(Look { asked: asked.clone(), work: work.clone() });
        *kept = Some((look.clone(), Instant::now()));
        _ = work.look.set(Arc::downgrade(&look));
        let (shelf, tell) = (shelf.clone(), self.tell.clone());
        std::thread::spawn(move || {
            while (shelf.is_counting() || shelf.is_checking()) && !work.stop.load(Relaxed) {
                std::thread::sleep(Duration::from_millis(100));
            }
            if !work.stop.load(Relaxed) {
                let (photos, papers) = candidates(&shelf.index.read().unwrap(), &asked);
                go(&photos, &papers, &work, &*tell);
            }
            work.over.store(true, Relaxed);
            tell();
        });
        look
    }
}

fn ending(name: &str) -> String {
    name.rsplit_once('.').map_or(String::new(), |n| n.1.to_ascii_lowercase())
}

/// The photos and the documents there are. What belongs to Windows and to apps is left out.
fn candidates(index: &Index, asked: &Asked) -> (Vec<One>, Vec<One>) {
    let within = if asked.at.is_empty() { None } else { Some(index.lookup(&asked.at)) };
    if within == Some(None) {
        return Default::default();
    }
    let within = within.flatten();
    let quiet = if within.is_some_and(|folder| index.get(folder).is(QUIET)) { 0 } else { QUIET };
    let never = GONE | FOLDER | LINK | ONLINE | quiet | if asked.hidden { 0 } else { BURIED };
    let (mut photos, mut papers) = (Vec::new(), Vec::new());
    for (id, e) in index.entries().iter().enumerate().skip(1).filter(|(_, e)| !e.is(never) && e.size > 0) {
        let name = names::text(index.name(id as Id));
        let end = ending(&name);
        let into = match () {
            _ if PHOTOS.contains(&&end[..]) && PHOTO.contains(&e.size) => &mut photos,
            // What a document that is open right now leaves beside it.
            _ if PAPERS.contains(&&end[..]) && words::worth(&name, e.size) && !name.starts_with("~$") => &mut papers,
            _ => continue,
        };
        if within.is_none_or(|folder| index.is_within(id as Id, folder)) {
            into.push(One { path: index.path(id as Id), size: e.size, time: e.time, ..One::default() });
        }
    }
    // Folder by folder, because files of one folder mostly lie next to each other on a disk.
    photos.sort_unstable_by(|a, b| a.path.cmp(&b.path));
    papers.sort_unstable_by(|a, b| a.path.cmp(&b.path));
    (photos, papers)
}

struct Teller<'a> {
    last: Mutex<Instant>,
    tell: &'a (dyn Fn() + Send + Sync),
}

impl Teller<'_> {
    fn tick(&self) {
        if let Ok(mut last) = self.last.try_lock()
            && last.elapsed() > Duration::from_millis(250)
        {
            *last = Instant::now();
            (self.tell)();
        }
    }
}

/// Does this with each one, on a few threads, until it is stopped. What comes out keeps its order.
fn on_threads<T: Sync, R: Send>(all: &[T], work: &Work, each: impl Fn(&T) -> R + Sync) -> Vec<Option<R>> {
    let next = AtomicUsize::new(0);
    let out: Mutex<Vec<Option<R>>> = Mutex::new(all.iter().map(|_| None).collect());
    std::thread::scope(|scope| {
        for _ in 0..std::thread::available_parallelism().map_or(2, |n| n.get() / 2).clamp(1, 4) {
            scope.spawn(|| many_pictures(|| {
                while work.goes_on() {
                    let n = next.fetch_add(1, Relaxed);
                    let Some(one) = all.get(n) else { return };
                    let is = each(one);
                    out.lock().unwrap()[n] = Some(is);
                }
            }));
        }
    });
    out.into_inner().unwrap()
}

fn go(photos: &[One], papers: &[One], work: &Work, tell: &(dyn Fn() + Send + Sync)) {
    work.all.store(photos.len() + papers.len(), Relaxed);
    tell();
    let teller = Teller { last: Mutex::new(Instant::now()), tell };
    // There are fewer documents, so they are done sooner.
    let texts = on_threads(papers, work, |one| {
        let text = Pieces::new(&words_of(&one.path));
        work.shut.fetch_add(usize::from(text.is_none()), Relaxed);
        work.read.fetch_add(1, Relaxed);
        teller.tick();
        text
    });
    let texts: Vec<(usize, Pieces)> = texts.into_iter().enumerate().filter_map(|(n, t)| Some((n, t??))).collect();
    let sets = versions(papers, &texts);
    drop(texts);
    on_threads(&sets, work, |set| {
        let files: Vec<&One> = set.iter().map(|&n| &papers[n]).collect();
        if let Some(set) = judge_papers(&files, &files.iter().map(|f| words_of(&f.path)).collect::<Vec<_>>()) {
            work.put(set);
            teller.tick();
        }
    });
    let looked = on_threads(photos, work, |one| {
        let photo = Photo::new(one);
        work.shut.fetch_add(usize::from(photo.is_none()), Relaxed);
        work.read.fetch_add(1, Relaxed);
        teller.tick();
        photo
    });
    let looked: Vec<(usize, Photo)> = looked.into_iter().enumerate().filter_map(|(n, p)| Some((n, p??))).collect();
    if !work.goes_on() {
        return;
    }
    let looked = without_copies(looked, photos);
    let maybe = maybe_same(&looked, work);
    #[cfg(test)]
    if std::env::var_os("SPEED_TEST_LONG").is_some() {
        let mut long: Vec<usize> = maybe.iter().map(Vec::len).collect();
        long.sort_unstable_by_key(|&n| Reverse(n));
        println!("without copies {}, of a screen {}, maybe {:?} in {}, the longest {:?}", looked.len(), looked.iter().filter(|p| p.1.screen).count(), long.iter().sum::<usize>(), long.len(), &long[..long.len().min(30)]);
    }
    work.total.store(maybe.iter().map(Vec::len).sum::<usize>().max(1), Relaxed);
    on_threads(&maybe, work, |some| {
        let some: Vec<(&One, &Photo)> = some.iter().map(|&n| (&photos[looked[n].0], &looked[n].1)).collect();
        for set in judge_photos(&some, work, &teller) {
            work.put(set);
        }
        teller.tick();
    });
}

fn std_path(path: &Path) -> std::path::PathBuf {
    OsString::from_wide(path).into()
}

/// The paths of the list start with `\\?\`, and no person writes them like that.
fn plain(one: &One) -> One {
    One { path: one.path.strip_prefix(&[92, 92, 63, 92][..]).unwrap_or(&one.path).to_vec(), ..one.clone() }
}

// ---------- Photos ----------

/// What the first look at a photo gives.
struct Photo {
    print: Print,
    /// When it was taken, in seconds, if a camera wrote that into it.
    taken: Option<u64>,
    /// It is a PNG without the notes of a camera, so most likely it shows a screen.
    screen: bool,
}

impl Photo {
    fn new(one: &One) -> Option<Photo> {
        let mut file = File::open(std_path(&one.path)).ok()?;
        let mut bytes = Vec::new();
        file.by_ref().take(START).read_to_end(&mut bytes).ok()?;
        let is_jpeg = bytes.starts_with(&[0xFF, 0xD8, 0xFF]);
        if is_jpeg && let Some(tags) = notes_of(&bytes) {
            let taken = taken(&tags);
            if let Some(print) = small_one(&tags, &bytes) {
                return Some(Photo { print, taken, screen: false });
            }
        }
        file.take(PHOTO.end).read_to_end(&mut bytes).ok()?;
        let tags = notes_of(&bytes);
        let seen = picture_seen(&bytes, up_of(&bytes), 192)?;
        Some(Photo { print: Print::new(&seen)?, taken: tags.as_deref().and_then(taken), screen: tags.is_none() && bytes.starts_with(b"\x89PNG") })
    }
}

/// When it was taken: "2026:12:24 18:03:21". The months are all taken for as long, because only what is close counts.
fn taken(tags: &[u8]) -> Option<u64> {
    let notes = Notes::of(tags)?;
    let list = notes.four(notes.line(notes.four(4)? as usize, 0x8769)? + 8)? as usize;
    let at = notes.four(notes.line(list, 0x9003)? + 8)? as usize;
    let text = tags.get(at..at.checked_add(19)?)?;
    let n = |from: usize, to: usize| std::str::from_utf8(&text[from..to]).ok()?.parse::<u64>().ok();
    let (year, month, day) = (n(0, 4)?, n(5, 7)?, n(8, 10)?);
    (year > 1900 && month > 0).then_some((((year * 12 + month) * 31 + day) * 24 + n(11, 13)?) * 3600 + n(14, 16)? * 60 + n(17, 19)?)
}

/// The small photo that most cameras put into the big one. Many have black bars, which are cut off.
fn small_one(tags: &[u8], start: &[u8]) -> Option<Print> {
    let notes = Notes::of(tags)?;
    let first = notes.four(4)? as usize;
    let second = notes.four(first + 2 + notes.two(first)? as usize * 12)? as usize;
    let at = notes.four(notes.line(second, 0x0201)? + 8)? as usize;
    let long = notes.four(notes.line(second, 0x0202)? + 8)? as usize;
    let head = Head::of(start)?;
    let mut seen = picture_seen(tags.get(at..at.checked_add(long)?)?, up_of(start), 192)?;
    let is = head.wide as f32 / head.high as f32;
    let (wide, high) = (seen.wide as f32, seen.high as f32);
    if (wide / high / is).ln().abs() > 0.01 {
        // One more dot on each side, because the edge of the bars is soft.
        let (w, h) = if wide / high > is { ((high * is) as u32, seen.high) } else { (seen.wide, (wide / is) as u32) };
        seen = cut(&seen, w.saturating_sub(2), h.saturating_sub(2))?;
    }
    if seen.wide.max(seen.high) < 120 {
        return None;
    }
    Print::new(&seen)
}

/// The middle of it, so wide and so high.
fn cut(seen: &Seen, wide: u32, high: u32) -> Option<Seen> {
    if wide == 0 || high == 0 || wide > seen.wide || high > seen.high {
        return None;
    }
    let (x, y) = ((seen.wide - wide) / 2, (seen.high - high) / 2);
    let line = seen.wide as usize * 3;
    let dots = (y..y + high).flat_map(|y| &seen.dots[y as usize * line + x as usize * 3..][..wide as usize * 3]).copied().collect();
    Some(Seen { wide, high, full: seen.full, dots })
}

fn in_a_moment(a: &Photo, b: &Photo) -> bool {
    a.taken.zip(b.taken).is_some_and(|(a, b)| a.abs_diff(b) <= MOMENT)
}

/// One of each: the very same file belongs on the page about files that are there twice, and need not be looked at closely.
/// As long to the byte and the same small picture to the dot is enough here. To read them all takes minutes, and nothing
/// is deleted because of it.
fn without_copies(all: Vec<(usize, Photo)>, photos: &[One]) -> Vec<(usize, Photo)> {
    let mut like: HashMap<(u64, u64), Vec<usize>> = HashMap::new();
    let mut kept: Vec<(usize, Photo)> = Vec::new();
    for (n, photo) in all {
        let same = like.entry((photos[n].size, photo.print.mark())).or_default();
        if !same.iter().any(|&k| kept[k].1.print == photo.print) {
            same.push(kept.len());
            kept.push((n, photo));
        }
    }
    kept
}

/// Photos that look alike at the first look, by their numbers in the list. Only these are looked at more closely.
fn maybe_same(all: &[(usize, Photo)], work: &Work) -> Vec<Vec<usize>> {
    let numbers: Vec<usize> = (0..all.len()).collect();
    let pairs = on_threads(&numbers, work, |&n| {
        let one = &all[n].1;
        let mut near: Vec<(u32, usize)> = (n + 1..all.len()).filter_map(|m| {
            let off = one.print.off(&all[m].1.print);
            (off <= OFF || off <= OFF_IN_A_MOMENT && in_a_moment(one, &all[m].1)).then_some((off, m))
        }).collect();
        near.sort_unstable();
        near.truncate(NEAREST);
        // Two pictures of a screen have to be nearly the same in the end, so they have to be by now.
        let least = |m: usize| if one.screen && all[m].1.screen { MAYBE_SCREEN } else { MAYBE };
        near.into_iter().map(|(_, m)| m).filter(|&m| same_scene(&one.print, &all[m].1.print).share >= least(m)).collect::<Vec<_>>()
    });
    let mut top: Vec<usize> = (0..all.len()).collect();
    for (n, near) in pairs.into_iter().enumerate() {
        for m in near.unwrap_or_default() {
            let (a, b) = (root(&mut top, n), root(&mut top, m));
            top[a.max(b)] = a.min(b);
        }
    }
    let mut sets: HashMap<usize, Vec<usize>> = HashMap::new();
    for n in 0..all.len() {
        sets.entry(root(&mut top, n)).or_default().push(n);
    }
    let mut sets: Vec<Vec<usize>> = sets.into_values().filter(|s| s.len() > 1).flat_map(|mut s| {
        s.sort_by_key(|&n| (all[n].1.taken, n));
        s.chunks(AT_ONCE).map(<[usize]>::to_vec).collect::<Vec<_>>()
    }).collect();
    sets.sort_unstable();
    sets
}

fn root(top: &mut [usize], mut n: usize) -> usize {
    while top[n] != n {
        top[n] = top[top[n]];
        n = top[n];
    }
    n
}

/// Puts those together that fit one of them, which is the one that the most fit. Nobody is in two sets, and nobody is
/// there only because he looks like somebody who looks like the first one.
fn sets_of(many: usize, fits: &HashSet<(usize, usize)>) -> Vec<Vec<usize>> {
    let fit = |a: usize, b: usize| fits.contains(&(a.min(b), a.max(b)));
    let mut left: Vec<usize> = (0..many).collect();
    let mut sets = Vec::new();
    loop {
        let count = |n: usize| left.iter().filter(|&&m| m != n && fit(n, m)).count();
        let Some((first, with)) = left.iter().map(|&n| (n, count(n))).max_by_key(|&(n, with)| (with, Reverse(n))) else { break };
        if with == 0 {
            break;
        }
        let set: Vec<usize> = left.iter().copied().filter(|&m| m == first || fit(first, m)).collect();
        left.retain(|n| !set.contains(n));
        sets.push(set);
    }
    sets
}

fn judge_photos(some: &[(&One, &Photo)], work: &Work, teller: &Teller) -> Vec<Set> {
    let mut seen: Vec<(usize, Close, Shot)> = Vec::new();
    for (n, (one, _)) in some.iter().enumerate() {
        if !work.goes_on() {
            return Vec::new();
        }
        let close = || {
            let bytes = std::fs::read(std_path(&one.path)).ok()?;
            let seen = picture_seen(&bytes, up_of(&bytes), 2048)?;
            Some((n, Close::new(&seen)?, Shot { quality: Quality::new(&seen), full: seen.full, size: one.size, time: one.time }))
        };
        seen.extend(close());
        work.done.fetch_add(1, Relaxed);
        teller.tick();
    }
    let mut fits = HashSet::new();
    for (a, one) in seen.iter().enumerate() {
        if !work.goes_on() {
            return Vec::new();
        }
        for (b, other) in seen.iter().enumerate().skip(a + 1) {
            let (p, q) = (some[one.0].1, some[other.0].1);
            let least = match () {
                _ if p.screen && q.screen => SAME_SCREEN,
                _ if in_a_moment(p, q) => SAME_IN_A_MOMENT,
                _ => SAME,
            };
            if really(&one.1, &other.1) >= least {
                fits.insert((a, b));
            }
        }
    }
    sets_of(seen.len(), &fits).into_iter().filter_map(|set| {
        // The very same file is on the page about files that are there twice.
        let mut kept: Vec<usize> = Vec::new();
        for n in set {
            let one = some[seen[n].0].0;
            if !kept.iter().any(|&k| {
                let other = some[seen[k].0].0;
                other.size == one.size && crate::twice::equal(&one.path, &other.path, one.size, || true, |_| {})
            }) {
                kept.push(n);
            }
        }
        if kept.len() < 2 {
            return None;
        }
        let shots: Vec<Shot> = kept.iter().map(|&n| seen[n].2).collect();
        let files = judge(&shots).into_iter().enumerate().map(|(place, said)| {
            let shot = &shots[said.which];
            let more = format!("{} by {}. Light {} of 100{}.", shot.full.0, shot.full.1, (shot.quality.light / 2.55).round(), if shot.quality.lost > 0.05 { format!(", {} of 100 wholly black or white", (shot.quality.lost * 100.0).round()) } else { String::new() });
            One { says: said.says, more, part: said.detail, extra: place > 0, ..plain(some[seen[kept[said.which]].0].0) }
        }).collect();
        Some(Set { photos: true, files })
    }).collect()
}

// ---------- Documents ----------

/// All words, as they are compared: small letters, and only letters and numbers.
fn words_of(path: &Path) -> Vec<String> {
    let name = String::from_utf16_lossy(name_of(path));
    let text = words::how(&name).and_then(|how| words::whole(&std_path(path), how)).unwrap_or_default();
    split(&text)
}

fn split(text: &str) -> Vec<String> {
    // A word that was cut in two at the end of a line is one word.
    let text = text.replace('\u{AD}', "").replace("-\n", "");
    text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect()
}

fn number(words: &[String]) -> u32 {
    let mut hasher = DefaultHasher::new();
    words.hash(&mut hasher);
    hasher.finish() as u32
}

/// Every four words that follow each other, as numbers. Of long documents only some of them: always the same ones.
struct Pieces {
    /// One of so many is kept. Always a power of two.
    of: u32,
    all: Vec<u32>,
}

impl Pieces {
    /// Of a book nobody needs more.
    const MOST: usize = 4096;

    fn new(words: &[String]) -> Option<Pieces> {
        if words.len() < FEWEST {
            return None;
        }
        let mut all: Vec<u32> = words.windows(PIECE).map(number).collect();
        all.sort_unstable();
        all.dedup();
        let mut of = 1;
        while all.len() > Pieces::MOST {
            of *= 2;
            all.retain(|n| n % of == 0);
        }
        Some(Pieces { of, all })
    }

    /// How much of the shorter one is in the longer one, and how long it is next to it.
    fn shared(&self, other: &Pieces) -> (f32, f32) {
        let of = self.of.max(other.of);
        let count = |p: &Pieces| p.all.iter().filter(|&n| n % of == 0).count();
        let (a, b) = (count(self), count(other));
        let have: HashSet<u32> = other.all.iter().copied().collect();
        let both = self.all.iter().filter(|&n| n % of == 0 && have.contains(n)).count();
        let (short, long) = (a.min(b).max(1) as f32, a.max(b).max(1) as f32);
        (both as f32 / short, short / long)
    }
}

/// Whether two names are the same but for a number or a date, like "Bill 1041" and "Bill 1042". Those are no versions
/// of each other. "Report 2" and "Report v3" may be.
fn in_a_row(a: &str, b: &str) -> bool {
    let parts = |name: &str| {
        let stem = name.rsplit_once('.').map_or(name, |n| n.0).to_lowercase();
        let digits: String = stem.chars().filter(char::is_ascii_digit).collect();
        const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
        let words: Vec<String> = stem.split(|c: char| !c.is_alphabetic()).filter(|w| !w.is_empty()).map(str::to_string).collect();
        let month = words.iter().position(|w| w.len() >= 3 && MONTHS.iter().any(|m| w.starts_with(m)));
        (digits, month.map(|n| words[n].clone()), words.into_iter().enumerate().filter(|(n, _)| Some(*n) != month).map(|w| w.1).collect::<Vec<_>>())
    };
    let ((a, month_a, words_a), (b, month_b, words_b)) = (parts(a), parts(b));
    words_a == words_b && (month_a != month_b && month_a.is_some() && month_b.is_some() || a != b && a.len().min(b.len()) >= 3)
}

/// Documents of which most of one is in the other, by their numbers in the list.
fn versions(papers: &[One], texts: &[(usize, Pieces)]) -> Vec<Vec<usize>> {
    // Which documents have the same piece. A few pieces of each are enough to meet.
    let mut who: HashMap<u32, Vec<u32>> = HashMap::new();
    for (n, (_, text)) in texts.iter().enumerate() {
        let every = (text.all.len() as u32 * text.of / 256).next_power_of_two().max(text.of);
        for &piece in text.all.iter().filter(|&p| p % every.min(256) == 0) {
            who.entry(piece).or_default().push(n as u32);
        }
    }
    let mut met: HashSet<(usize, usize)> = HashSet::new();
    for all in who.into_values().filter(|w| (2..=COMMON).contains(&w.len())) {
        for (n, &a) in all.iter().enumerate() {
            met.extend(all[n + 1..].iter().map(|&b| (a as usize, b as usize)));
        }
    }
    let name = |n: usize| String::from_utf16_lossy(name_of(&papers[texts[n].0].path));
    met.retain(|&(a, b)| {
        let (shared, long) = texts[a].1.shared(&texts[b].1);
        shared >= SHARED && long >= SHORTEST && (shared >= SHARED_IN_A_ROW && long >= SHARED_IN_A_ROW || !in_a_row(&name(a), &name(b)))
    });
    sets_of(texts.len(), &met).into_iter().map(|set| set.into_iter().map(|n| texts[n].0).collect()).collect()
}

/// The words of one that are not in the other one, there or anywhere else: how many, and how the first of them go.
fn missing(words: &[String], other: &HashSet<u32>) -> (usize, String) {
    let mut held = vec![false; words.len()];
    for (n, piece) in words.windows(PIECE).enumerate() {
        if other.contains(&number(piece)) {
            held[n..n + PIECE].fill(true);
        }
    }
    let first = held.iter().position(|h| !h);
    let some = first.map_or(String::new(), |from| words[from..].iter().zip(&held[from..]).take_while(|w| !w.1).take(8).map(|w| &w.0[..]).collect::<Vec<_>>().join(" "));
    (held.iter().filter(|h| !**h).count(), some)
}

/// PDFs are made of other documents, so nobody writes on in them.
fn is_pdf(one: &One) -> bool {
    ending(&String::from_utf16_lossy(name_of(&one.path))) == "pdf"
}

fn judge_papers(files: &[&One], words: &[Vec<String>]) -> Option<Set> {
    // The very same file is on the page about files that are there twice.
    let mut kept: Vec<usize> = Vec::new();
    for n in 0..files.len() {
        if !words[n].is_empty() && !kept.iter().any(|&k| files[k].size == files[n].size && crate::twice::equal(&files[k].path, &files[n].path, files[n].size, || true, |_| {})) {
            kept.push(n);
        }
    }
    if kept.len() < 2 {
        return None;
    }
    let pieces: Vec<HashSet<u32>> = words.iter().map(|w| w.windows(PIECE).map(number).collect()).collect();
    // A PDF repeats the top and the bottom of each page, and that is nothing that would be missing.
    let holds = |a: usize, b: usize| {
        let gone = missing(&words[b], &pieces[a]).0;
        gone == 0 || is_pdf(files[a]) != is_pdf(files[b]) && gone * 50 <= words[b].len()
    };
    let held: HashMap<usize, usize> = kept.iter().map(|&a| (a, kept.iter().filter(|&&b| b != a && holds(a, b)).count())).collect();
    let all = kept.len() - 1;
    let newest = kept.iter().copied().max_by_key(|&n| files[n].time)?;
    // The one that has everything. If there is none, the newest.
    let best = kept.iter().copied().filter(|n| held[n] == all).max_by_key(|&n| (!is_pdf(files[n]), files[n].time)).unwrap_or(newest);
    let whole = held[&best] == all;
    kept.sort_by_key(|&n| (n != best, Reverse(files[n].time)));
    let most = kept.iter().map(|&n| words[n].len()).max().unwrap_or(1) as f32;
    let files = kept.iter().map(|&n| {
        let (gone, first) = missing(&words[n], &pieces[best]);
        let end = ending(&String::from_utf16_lossy(name_of(&files[n].path))).to_uppercase();
        let bigger = files[n].size > files[best].size + files[best].size / 3;
        let (says, extra) = match () {
            _ if n == best && whole && best == newest => ("Newest, has it all".into(), false),
            _ if n == best && whole => ("Has all the others have".into(), false),
            _ if n == best => ("The newest".into(), false),
            _ if is_pdf(files[n]) != is_pdf(files[best]) && holds(best, n) && holds(n, best) => (format!("The same words, as {end}"), false),
            _ if gone > 0 => (format!("{} only here", say::many(gone, "word")), false),
            // Pictures are not compared, and a bigger file may have more of them.
            _ if bigger => ("Same words, bigger file".into(), false),
            _ if holds(n, best) => ("The same words".into(), true),
            _ => ("The best one has it all".into(), true),
        };
        let more = format!("{} words.{}", say::count(words[n].len()), if gone > 0 && n != best && !first.is_empty() { format!(" Only in here: \u{201c}{first}\u{201d}{}", if gone > 8 { " and more." } else { "." }) } else { String::new() });
        One { says, more, part: words[n].len() as f32 / most, extra, ..plain(files[n]) }
    }).collect();
    Some(Set { photos: false, files })
}

// ---------- How it decides ----------

/// Shows what was measured of one set, or says how all of it works.
pub struct How {
    pub set: Option<Set>,
    /// So many files could not be compared.
    pub shut: usize,
}

impl Dialog for How {
    fn sheet(&self, _: &Files) -> Option<Sheet> {
        let mut parts = Vec::new();
        if let Some(set) = &self.set {
            parts.push(Part::Head(if set.photos { "How much there is to see in each" } else { "How many words there are in each" }.into()));
            for (n, one) in set.files.iter().enumerate().take(12) {
                let name = String::from_utf16_lossy(name_of(&one.path));
                parts.push(Part::Thing { name: if n == 0 { format!("Best: {name}") } else { name }, note: format!("{}. {}", one.says, one.more), amount: format!("{:.0}%", one.part * 100.0), bar: Some(one.part) });
            }
            if set.files.len() > 12 {
                parts.push(Part::Soft(format!("And {} more.", set.files.len() - 12)));
            }
        }
        let is = |photos: bool| self.set.as_ref().is_none_or(|s| s.photos == photos);
        if is(true) {
            parts.push(Part::Head("How photos are compared".into()));
            parts.push(Part::Words("Each photo is made very small and cut into pieces. If most pieces are found at nearly the same place in another photo, both show the same scene. Then the two are looked at again, much closer, and their colours too.".into()));
            parts.push(Part::Words("The best one has the finest lines: a shaken photo keeps its shapes but loses those. After that count the light, how much is washed out, and how big it is.".into()));
            parts.push(Part::Words("It only counts dots. It does not know who is in a photo, so it cannot see closed eyes or who smiles best. Look at them before you delete any.".into()));
        }
        if is(false) {
            parts.push(Part::Head("How documents are compared".into()));
            parts.push(Part::Words("All words of two documents are compared, four at a time. If most of the shorter one is in the longer one, they are versions of each other, whatever they are called.".into()));
            parts.push(Part::Words("The best one has every word that the others have. If none does, it is the newest, and you see how many words are only in the others. Pictures, colours and scanned pages without words are not compared.".into()));
        }
        if self.set.is_none() && self.shut > 0 {
            parts.push(Part::Words(format!("{} could not be compared: they cannot be read, or have hardly any words in them.", say::many(self.shut, "file"))));
        }
        parts.push(Part::Soft("All of it happens on this PC. Nothing is sent anywhere, and nothing of it is written down.".into()));
        Some(Sheet { which: 33, title: if self.set.is_some() { "Which one is the best, and why" } else { HOW }.into(), parts, buttons: vec![("Close".into(), Act::Do(Do::Hide))] })
    }

    fn press(&mut self, _: usize, _: &mut Files) -> bool {
        false
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use speed_window::wide;

    /// A made-up scene of 900 by 600 dots, as a BMP. Every number makes another one. It can be blurred, moved and darker.
    pub fn scene(which: u32, blur: usize, moved: usize, light: f32) -> Vec<u8> {
        const W: usize = 900;
        const H: usize = 600;
        let mut n = which.wrapping_mul(2_654_435_761) | 1;
        let mut next = move |most: usize| {
            n ^= n << 13;
            n ^= n >> 17;
            n ^= n << 5;
            n as usize % most
        };
        let mut dots = vec![[90.0f32, 120.0, 150.0]; W * H];
        for _ in 0..70 {
            let (x, y, w, h) = (next(W), next(H), 20 + next(200), 20 + next(160));
            let (colour, stripes) = ([next(256) as f32, next(256) as f32, next(256) as f32], 3 + next(9));
            for y in y..(y + h).min(H) {
                for x in x..(x + w).min(W) {
                    dots[y * W + x] = colour.map(|c| if (x + y) / stripes % 2 == 0 { c } else { c * 0.7 });
                }
            }
        }
        let mut file = b"BM".to_vec();
        let size = W * 3 * H;
        for n in [54 + size as u32, 0, 54, 40, W as u32, H as u32, 1 | 24 << 16, 0, size as u32, 0, 0, 0, 0] {
            file.extend(n.to_le_bytes());
        }
        for y in (0..H).rev() {
            for x in 0..W {
                let mut sum = [0.0f32; 3];
                for b in 0..=blur {
                    let dot = dots[y * W + (x + moved + b).min(W - 1)];
                    (0..3).for_each(|c| sum[c] += dot[c]);
                }
                file.extend(sum.map(|c| (c / (blur + 1) as f32 * light) as u8));
            }
        }
        file
    }

    /// A document that Word can open, with these words.
    pub fn rich(words: &str) -> Vec<u8> {
        format!("{{\\rtf1\\ansi {words}}}").into_bytes()
    }

    #[test]
    fn photos_and_documents() {
        let place = std::env::temp_dir().join(format!("speed files best {}", std::process::id()));
        std::fs::create_dir_all(place.join("Old")).unwrap();
        let put = |name: &str, bytes: &[u8]| {
            std::fs::write(place.join(name), bytes).unwrap();
            std::thread::sleep(Duration::from_millis(30));
        };
        put("Old/beach shaken.bmp", &scene(1, 9, 0, 1.0));
        put("beach.bmp", &scene(1, 0, 0, 1.0));
        put("beach dark.bmp", &scene(1, 0, 6, 0.5));
        put("garden.bmp", &scene(2, 0, 0, 1.0));
        put("house.bmp", &scene(3, 0, 0, 1.0));
        // The very same file belongs on another page.
        put("house again.bmp", &scene(3, 0, 0, 1.0));
        let story = "The old boat lay on the sand all winter and nobody came to look at it until the first warm day when two children found a letter under the seat and ran home with it as fast as they could";
        put("Old/story draft.rtf", &rich(story));
        put("story.rtf", &rich(&format!("{story}. Their mother read it twice and then she put on her coat and went down to the harbour without a word")));
        let report = |end: &str| rich(&format!("Report about the garden. We planted twelve trees along the wall in spring and watered them every evening. Most of them grew well, but the three near the gate did not get enough sun and had to be moved in June. It ends like this: {end}"));
        put("report v1.rtf", &report("seven apples were stolen by a fox"));
        put("report v2.rtf", &report("nothing at all has happened here"));
        // Bills are written over the one before, and are no versions of it.
        for (n, who) in [(1041, "Anna three chairs"), (1042, "Bernd one lamp"), (1043, "Clara two tables")] {
            put(&format!("Bill {n}.rtf"), &rich(&format!("Bill number {n} for {who}. Please pay within fourteen days to the account that is given below. Thank you for buying from us, and come back soon. Goods can be brought back within a month, with this bill, if they are as good as new")));
        }
        put("other.rtf", &rich("Something else entirely is written here, so that there is one more document in this folder that has nothing to do with any of the others, not even one sentence of it"));

        let shelf = Shelf::open(Some(vec![place.to_str().unwrap().into()]), None, || {});
        let finder = Finder::new(|| {});
        let whole = |asked: Asked| {
            let look = finder.get(&shelf, asked);
            let since = Instant::now();
            while look.far() != Far::Over {
                assert!(since.elapsed().as_secs() < 100, "never done");
                std::thread::sleep(Duration::from_millis(5));
            }
            look
        };
        let look = whole(Asked { at: Vec::new(), hidden: false });
        let found: Vec<Vec<(String, String, bool)>> = look.found().iter().map(|s| s.files.iter().map(|f| (String::from_utf16_lossy(name_of(&f.path)), f.says.clone(), f.extra)).collect()).collect();
        let is = |all: &[(&str, &str, bool)]| all.iter().map(|a| (a.0.to_string(), a.1.to_string(), a.2)).collect::<Vec<_>>();
        assert_eq!(found, [
            is(&[("report v2.rtf", "The newest", false), ("report v1.rtf", "7 words only here", false)]),
            is(&[("story.rtf", "Newest, has it all", false), ("story draft.rtf", "The best one has it all", true)]),
            is(&[("beach.bmp", "Sharp, best light", false), ("beach dark.bmp", "Darker", true), ("beach shaken.bmp", "Blurred", true)]),
        ]);
        let set = look.set_of(&wide(place.join("report v1.rtf").to_str().unwrap())).unwrap();
        assert!(set.files[1].more.ends_with("Only in here: \u{201c}seven apples were stolen by a fox\u{201d}."), "{}", set.files[1].more);
        assert_eq!(look.shut(), 0);
        // Asked again, it is the same search, and only in one folder it finds nothing.
        assert!(Arc::ptr_eq(&look, &finder.get(&shelf, Asked { at: Vec::new(), hidden: false })));
        assert!(whole(Asked { at: wide(place.join("Old").to_str().unwrap()), hidden: false }).found().is_empty());
        finder.forget();
        drop(shelf);
        std::fs::remove_dir_all(&place).unwrap();
    }

    #[test]
    fn names_in_a_row() {
        for (a, b, is) in [("Bill 1041.pdf", "Bill 1042.pdf", true), ("Minutes 3 May.docx", "Minutes 10 June.docx", true), ("2026-01-04 plan.docx", "2026-02-11 plan.docx", true), ("Report v1.docx", "Report v2.docx", false), ("Report.docx", "Report final.docx", false), ("Report (2).docx", "Report.docx", false), ("Letter Anna 2025.docx", "Contract 2026.docx", false)] {
            assert_eq!(in_a_row(a, b), is, "{a} {b}");
        }
    }

    #[test]
    fn who_belongs_together() {
        // 0 fits 1 and 2. 3 only fits 2, and 4 fits nobody.
        assert_eq!(sets_of(5, &HashSet::from([(0, 1), (0, 2), (2, 3)])), [vec![0, 1, 2]]);
        assert_eq!(sets_of(4, &HashSet::from([(0, 1), (2, 3)])), [vec![0, 1], vec![2, 3]]);
        assert!(sets_of(0, &HashSet::new()).is_empty());
    }

    /// How long it takes on this PC. Only numbers are said, no names.
    #[test]
    #[ignore = "reads the whole PC"]
    fn how_long_the_best_take() {
        let shelf = Shelf::open(None, None, || {});
        while shelf.is_counting() || shelf.is_checking() {
            std::thread::sleep(Duration::from_millis(50));
        }
        let asked = Asked { at: Vec::new(), hidden: false };
        let (photos, papers) = candidates(&shelf.index.read().unwrap(), &asked);
        println!("{} photos, {} documents", photos.len(), papers.len());
        if std::env::var("SPEED_TEST_ONLY").is_ok() {
            let mut kinds: HashMap<String, (usize, u64, usize, [Duration; 3])> = HashMap::new();
            many_pictures(|| for one in photos.iter().step_by((photos.len() / 500).max(1)) {
                let of = kinds.entry(ending(&String::from_utf16_lossy(name_of(&one.path)))).or_default();
                let a = Instant::now();
                let Ok(bytes) = std::fs::read(std_path(&one.path)) else { continue };
                let b = Instant::now();
                let seen = picture_seen(&bytes, up_of(&bytes), 192);
                let c = Instant::now();
                let quick = notes_of(&bytes).and_then(|tags| small_one(&tags, &bytes)).is_some();
                of.0 += 1;
                of.1 += bytes.len() as u64;
                of.2 += usize::from(quick);
                of.3[0] += b - a;
                of.3[1] += c - b;
                of.3[2] += seen.map_or(Duration::ZERO, |s| Duration::from_nanos(s.full.0 as u64 * s.full.1 as u64));
            });
            for (kind, (n, size, quick, times)) in kinds {
                println!("{kind}: {n}, {} KB each, {quick} with a small one, read {:?}, decode {:?}, {:.1} megapixels", size / 1000 / n as u64, times[0] / n as u32, times[1] / n as u32, times[2].as_nanos() as f64 / n as f64 / 1e6);
            }
            return;
        }
        let finder = Finder::new(|| {});
        let (look, since) = (finder.get(&shelf, asked), Instant::now());
        while look.far() != Far::Over && since.elapsed().as_secs() < std::env::var("SPEED_TEST_LONG").map_or(70, |s| s.parse().unwrap()) {
            std::thread::sleep(Duration::from_secs(2));
            println!("{:?}: {:?}, {} sets, {} shut", since.elapsed(), look.far(), look.found().len(), look.shut());
        }
        let found = look.found();
        for photos in [true, false] {
            println!("photos {photos}: {:?}", found.iter().filter(|s| s.photos == photos).map(|s| (s.files.len(), s.files.iter().filter(|f| f.extra).count())).collect::<Vec<_>>());
        }
    }
}
