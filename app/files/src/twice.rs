//! Looks for files that are there twice or more, in the background. Two files count as the same only if every byte of
//! them is, whatever they are called. It only reads: what to do about them is up to the person.

use speed_base::index::{BURIED, FOLDER, GONE, Id, Index, LINK, ONLINE, QUIET};
use speed_base::shelf::Shelf;
use speed_base::windows::which_file;
use speed_change::{Path, name_of};
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::fs::File;
use std::hash::{DefaultHasher, Hasher};
use std::io::{self, Read};
use std::os::windows::ffi::OsStringExt;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock, Weak};
use std::time::{Duration, Instant};

/// So much of the start is read, to tell most files apart quickly. More than one place would make a disk jump about.
const TASTE: usize = 64 << 10;
/// Files from this size on are looked at first, then those from the next. What takes the most room is found soon.
const STEPS: [u64; 3] = [1 << 20, 100 << 10, 0];
/// So many files that lie next to each other go to one thread.
const TOGETHER: usize = 32;
/// So much of a file is compared at a time. A disk has to go back and forth between the two, so it is a lot.
const BITE: usize = 8 << 20;
/// Files bigger than this come last, or one pair of films would hold up everything else for minutes.
const GIANT: u64 = 256 << 20;
/// So long a search waits for somebody who looked into a folder and comes back. What was found is still right then.
const STAYS: Duration = Duration::from_secs(600);

/// Where to look.
#[derive(Clone, Debug, PartialEq)]
pub struct Asked {
    /// Empty for the whole PC.
    pub at: Path,
    pub hidden: bool,
}

/// A file as it was when it was read: where it is, and when it was changed last.
#[derive(Clone, Debug, PartialEq)]
pub struct One {
    pub path: Path,
    pub time: u64,
}

/// Files that are the same, all of this size. The first one is the oldest, or has the plainest name.
#[derive(Clone, Debug, PartialEq)]
pub struct Set {
    pub size: u64,
    pub files: Vec<One>,
}

impl Set {
    /// So much would be free if only one of them were left.
    pub fn spare(&self) -> u64 {
        self.size * (self.files.len() as u64 - 1)
    }
}

#[derive(Default)]
struct Work {
    stop: AtomicBool,
    /// Who shows it. One of them is `Twice` itself, which only keeps it.
    look: OnceLock<Weak<Look>>,
    found: Mutex<Vec<Set>>,
    /// How many files a little was read of, and of how many.
    read: AtomicUsize,
    all: AtomicUsize,
    /// How much was compared to the last byte, and of how much, while that is being done.
    done: AtomicU64,
    total: AtomicU64,
    /// How many could not be read.
    shut: AtomicUsize,
    over: AtomicBool,
}

/// How far a search is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Far {
    /// So many files of so many were looked at.
    Looking(usize, usize),
    /// So many bytes of so many were compared.
    Comparing(u64, u64),
    Over,
}

/// Says that there is something new, but not too often.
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
    /// What is there twice, and first of all what takes the most room for nothing.
    pub fn found(&self) -> Vec<Set> {
        self.work.found.lock().unwrap().clone()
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

pub struct Twice {
    looks: Mutex<Vec<Weak<Look>>>,
    /// The one that was asked for last, and when.
    kept: Mutex<Option<(Arc<Look>, Instant)>>,
    tell: Arc<dyn Fn() + Send + Sync>,
}

impl Twice {
    pub fn new(tell: impl Fn() + Send + Sync + 'static) -> Twice {
        Twice { looks: Mutex::default(), kept: Mutex::default(), tell: Arc::new(tell) }
    }

    /// The next one who asks gets a new search.
    pub fn forget(&self) {
        self.looks.lock().unwrap().clear();
        let old = self.kept.lock().unwrap().take();
        drop(old);
    }

    /// The search for this. It starts with the first one who asks.
    pub fn get(&self, shelf: &Arc<Shelf>, asked: Asked) -> Arc<Look> {
        let mut looks = self.looks.lock().unwrap();
        let mut kept = self.kept.lock().unwrap();
        kept.take_if(|k| k.1.elapsed() > STAYS);
        looks.retain(|l| l.strong_count() > 0);
        if let Some(look) = looks.iter().filter_map(Weak::upgrade).find(|l| l.asked == asked && !l.work.stop.load(Relaxed)) {
            *kept = Some((look.clone(), Instant::now()));
            return look;
        }
        let work = Arc::new(Work::default());
        let look = Arc::new(Look { asked: asked.clone(), work: work.clone() });
        looks.push(Arc::downgrade(&look));
        *kept = Some((look.clone(), Instant::now()));
        _ = work.look.set(Arc::downgrade(&look));
        let (shelf, tell) = (shelf.clone(), self.tell.clone());
        std::thread::spawn(move || {
            // Before all drives were read there would be too few to compare.
            while (shelf.is_counting() || shelf.is_checking()) && !work.stop.load(Relaxed) {
                std::thread::sleep(Duration::from_millis(100));
            }
            if !work.stop.load(Relaxed) {
                let todo = alike(&shelf.index.read().unwrap(), &asked);
                go(&todo, &work, &*tell);
            }
            work.over.store(true, Relaxed);
            tell();
        });
        look
    }
}

/// Files of the same size, the biggest first. All others cannot be the same.
fn alike(index: &Index, asked: &Asked) -> Vec<Set> {
    let within = if asked.at.is_empty() { None } else { Some(index.lookup(&asked.at)) };
    if within == Some(None) {
        return Vec::new(); // it is gone
    }
    let within = within.flatten();
    // What belongs to Windows, to apps and to tools has its copies for a reason.
    let quiet = if within.is_some_and(|folder| index.get(folder).is(QUIET)) { 0 } else { QUIET };
    let never = GONE | FOLDER | LINK | ONLINE | quiet | if asked.hidden { 0 } else { BURIED };
    let mut all: Vec<(u64, Id)> = index.entries().iter().enumerate().filter(|(id, e)| *id > 0 && !e.is(never) && e.size > 0).map(|(id, e)| (e.size, id as Id)).filter(|&(_, id)| within.is_none_or(|folder| index.is_within(id, folder))).collect();
    all.sort_unstable();
    let mut sets: Vec<Set> = all.chunk_by(|a, b| a.0 == b.0).filter(|c| c.len() > 1).map(|c| Set { size: c[0].0, files: c.iter().map(|&(_, id)| One { path: index.path(id), time: index.get(id).time }).collect() }).collect();
    sets.reverse();
    sets
}

/// Tastes them all, and compares what is left of them. The giants wait until the end.
fn go(todo: &[Set], work: &Work, tell: &(dyn Fn() + Send + Sync)) {
    work.all.store(todo.iter().map(|s| s.files.len()).sum(), Relaxed);
    tell();
    let teller = Teller { last: Mutex::new(Instant::now()), tell };
    let (mut from, mut giants) = (0, Vec::new());
    for least in STEPS {
        let to = from + todo[from..].partition_point(|s| s.size >= least);
        let mut maybe = maybe_same(&todo[from..to], work, &teller);
        giants.extend(maybe.extract_if(.., |s| s.size > GIANT));
        compare(maybe, work, &teller);
        from = to;
    }
    compare(giants, work, &teller);
}

/// Compares these to the last byte, the biggest first, and keeps what is really the same.
fn compare(mut maybe: Vec<Set>, work: &Work, teller: &Teller) {
    maybe.sort_by_key(|s| Reverse(s.size));
    work.done.store(0, Relaxed);
    work.total.store(maybe.iter().map(Set::spare).sum(), Relaxed);
    // One after another: a disk that has to read many files at once hardly gets anywhere.
    for set in &maybe {
        let same = really_same(set, work, teller);
        if work.stop.load(Relaxed) {
            return;
        }
        let mut found = work.found.lock().unwrap();
        for set in same {
            let place = found.partition_point(|s| s.spare() >= set.spare());
            found.insert(place, set);
        }
    }
    work.total.store(0, Relaxed);
}

/// Does this with each set, on a few threads, until it is stopped.
fn on_threads<T: Sync>(sets: &[T], work: &Work, each: impl Fn(&T) + Sync) {
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..std::thread::available_parallelism().map_or(2, |n| n.get() / 2).clamp(1, 4) {
            scope.spawn(|| {
                while work.goes_on()
                    && let Some(set) = sets.get(next.fetch_add(1, Relaxed))
                {
                    each(set);
                }
            });
        }
    });
}

fn open(path: &Path) -> io::Result<File> {
    File::open(OsString::from_wide(path))
}

/// Those that are the same as far as their start tells.
fn maybe_same(sets: &[Set], work: &Work, teller: &Teller) -> Vec<Set> {
    // Folder by folder, because files of one folder mostly lie next to each other on a disk.
    let mut all: Vec<(&One, u64)> = sets.iter().flat_map(|s| s.files.iter().map(|one| (one, s.size))).collect();
    all.sort_unstable_by(|a, b| a.0.path.cmp(&b.0.path));
    let parts: Vec<&[(&One, u64)]> = all.chunks(TOGETHER).collect();
    type Tasted = (HashSet<(u32, u64)>, HashMap<(u64, u64), Vec<One>>);
    let tasted: Mutex<Tasted> = Mutex::default();
    on_threads(&parts, work, |part| {
        let mut start = vec![0; TASTE];
        for &(one, size) in *part {
            if !work.goes_on() {
                return;
            }
            let tasted_one = open(&one.path).and_then(|mut file| Ok((which_file(&file).ok_or(io::ErrorKind::Other)?, taste(&mut file, &mut start)?)));
            match tasted_one {
                Ok((which, taste)) => {
                    // One file can have several names. Then there is nothing to win, and taking away "the other one" would be a mistake.
                    let mut tasted = tasted.lock().unwrap();
                    if tasted.0.insert(which) {
                        tasted.1.entry((size, taste)).or_default().push(one.clone());
                    }
                }
                Err(_) => _ = work.shut.fetch_add(1, Relaxed),
            }
            work.read.fetch_add(1, Relaxed);
            teller.tick();
        }
    });
    if work.stop.load(Relaxed) {
        return Vec::new();
    }
    tasted.into_inner().unwrap().1.into_iter().filter(|(_, files)| files.len() > 1).map(|((size, _), files)| Set { size, files }).collect()
}

/// Those of them that are the same to the last byte.
fn really_same(set: &Set, work: &Work, teller: &Teller) -> Vec<Set> {
    // Nearly always they are all the same, so each is compared with the first of every set.
    let mut same: Vec<Vec<One>> = Vec::new();
    for (n, one) in set.files.iter().enumerate() {
        let mut counted = 0;
        let place = same.iter().position(|set_of| {
            equal(&set_of[0].path, &one.path, set.size, || work.goes_on(), |more| {
                let more = more.min(set.size - counted);
                counted += more;
                work.done.fetch_add(more, Relaxed);
                teller.tick();
            })
        });
        if work.stop.load(Relaxed) {
            return Vec::new(); // what was not compared to its end is not the same
        }
        if n > 0 {
            work.done.fetch_add(set.size - counted, Relaxed);
        }
        match place {
            Some(place) => same[place].push(one.clone()),
            None => same.push(vec![one.clone()]),
        }
    }
    teller.tick();
    same.into_iter().filter(|s| s.len() > 1).map(|mut files| {
        // A copy keeps the date of the first one, and mostly gets a longer name: "plan (2)", "plan copy".
        files.sort_by_key(|one| (one.time, name_of(&one.path).len(), one.path.len()));
        Set { size: set.size, files: files.into_iter().map(|one| One { path: one.path[4..].to_vec(), time: one.time }).collect() }
    }).collect()
}

/// A number for the start of the file. Files with different numbers are different.
fn taste(file: &mut File, bytes: &mut [u8]) -> io::Result<u64> {
    let read = fill(file, bytes)?;
    let mut hasher = DefaultHasher::new();
    hasher.write(&bytes[..read]);
    Ok(hasher.finish())
}

/// Reads until it is full, or until the file ends.
fn fill(file: &mut File, into: &mut [u8]) -> io::Result<usize> {
    let mut far = 0;
    while far < into.len() {
        match file.read(&mut into[far..]) {
            Ok(0) => break,
            Ok(read) => far += read,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(far)
}

/// Whether every byte is the same. What cannot be read to its end is not. It says how much it has compared.
pub fn equal(one: &Path, other: &Path, size: u64, goes_on: impl Fn() -> bool, mut far: impl FnMut(u64)) -> bool {
    let (Ok(mut one), Ok(mut other)) = (open(one), open(other)) else { return false };
    let bite = size.clamp(1, BITE as u64) as usize;
    let (mut a, mut b) = (vec![0; bite], vec![0; bite]);
    loop {
        match (fill(&mut one, &mut a), fill(&mut other, &mut b)) {
            _ if !goes_on() => return false,
            (Ok(0), Ok(0)) => return true,
            (Ok(x), Ok(y)) if x == y && a[..x] == b[..y] => far(x as u64),
            _ => return false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use speed_window::wide;

    /// How long it takes on this PC. Only numbers are said, no names.
    #[test]
    #[ignore = "reads the whole PC"]
    fn how_long_on_this_pc() {
        let shelf = Shelf::open(None, None, || {});
        while shelf.is_counting() || shelf.is_checking() {
            std::thread::sleep(Duration::from_millis(50));
        }
        let asked = Asked { at: Vec::new(), hidden: false };
        let sets = alike(&shelf.index.read().unwrap(), &asked);
        println!("{} sizes, the most of one {}, biggest {:?}", sets.len(), sets.iter().map(|s| s.files.len()).max().unwrap_or(0), sets.iter().take(12).map(|s| (s.size >> 20, s.files.len())).collect::<Vec<_>>());
        let mut places: HashMap<String, (usize, u64)> = HashMap::new();
        let mut steps = [(1u64 << 20, 0), (100 << 10, 0), (10 << 10, 0), (0, 0)];
        for set in &sets {
            steps.iter_mut().find(|s| set.size >= s.0).unwrap().1 += set.files.len();
            for one in &set.files {
                let path = String::from_utf16_lossy(&one.path[4..]).to_lowercase();
                let kind = ["\\appdata\\", "\\windows\\", "\\program files", "\\programdata\\", "\\node_modules\\", "\\target\\", "\\.cargo\\", "\\.rustup\\", "\\.git\\", "\\.claude\\", "\\users\\"].into_iter().find(|k| path.contains(k)).unwrap_or("else");
                let sum = places.entry(kind.into()).or_default();
                (sum.0, sum.1) = (sum.0 + 1, sum.1 + set.size);
            }
        }
        println!("{steps:?}\n{places:?}");
        let twice = Twice::new(|| {});
        let (look, since) = (twice.get(&shelf, asked), Instant::now());
        while look.far() != Far::Over && since.elapsed().as_secs() < 75 {
            std::thread::sleep(Duration::from_secs(3));
            println!("{:?}: {:?}, {} sets, {} shut", since.elapsed(), look.far(), look.found().len(), look.shut());
        }
        println!("{:?}", look.found().iter().take(12).map(|s| (s.size >> 20, s.files.len())).collect::<Vec<_>>());
    }

    #[test]
    fn only_what_is_the_same_to_the_last_byte() {
        let place = std::env::temp_dir().join(format!("speed files twice {}", std::process::id()));
        for folder in ["Work", "Old/deep", ".hidden"] {
            std::fs::create_dir_all(place.join(folder)).unwrap();
        }
        let big: Vec<u8> = (0..3_000_000u32).map(|n| (n >> 3) as u8).collect();
        let put = |name: &str, bytes: &[u8]| std::fs::write(place.join(name), bytes).unwrap();
        put("Work/film.mp4", &big);
        std::thread::sleep(Duration::from_millis(30));
        put("Old/film again.mp4", &big);
        put("Old/deep/another name.bin", &big);
        // One byte is different, and not where a quick look would see it.
        let mut nearly = big.clone();
        nearly[700_001] ^= 1;
        put("Work/nearly.mp4", &nearly);
        put("Work/nearly too.mp4", &nearly);
        nearly[2_000_003] ^= 1;
        put("Work/alone.mp4", &nearly);
        put("Work/a.txt", b"hello");
        put("Old/a.txt", b"hello");
        put("Old/b.txt", b"world");
        put("Work/empty.txt", b"");
        put("Old/empty.txt", b"");
        // The same file under a second name is no copy.
        put("Work/two names.txt", b"one file, two names");
        std::fs::hard_link(place.join("Work/two names.txt"), place.join("Old/other name.txt")).unwrap();

        let shelf = Shelf::open(Some(vec![place.to_str().unwrap().into()]), None, || {});
        let twice = Twice::new(|| {});
        let whole = |asked: Asked| {
            let look = twice.get(&shelf, asked);
            let since = Instant::now();
            while look.far() != Far::Over {
                assert!(since.elapsed().as_secs() < 60, "never done");
                std::thread::sleep(Duration::from_millis(2));
            }
            look
        };
        let names = |look: &Look| look.found().iter().map(|s| s.files.iter().map(|f| String::from_utf16_lossy(name_of(&f.path))).collect::<Vec<_>>()).collect::<Vec<_>>();
        let look = whole(Asked { at: Vec::new(), hidden: false });
        let found = names(&look);
        assert_eq!(found.len(), 3, "{found:?}");
        // The oldest is the first, and what takes the most room is on top.
        assert_eq!((found[0].len(), found[0][0].as_str()), (3, "film.mp4"));
        let mut two = found[1].clone();
        two.sort();
        assert_eq!(two, ["nearly too.mp4", "nearly.mp4"]);
        assert_eq!(found[2], ["a.txt", "a.txt"]);
        assert_eq!((look.found()[0].spare(), look.shut()), (6_000_000, 0));
        // Asked again, it is the same search. After forgetting it is another one.
        assert!(Arc::ptr_eq(&look, &twice.get(&shelf, Asked { at: Vec::new(), hidden: false })));
        twice.forget();
        assert!(!Arc::ptr_eq(&look, &whole(Asked { at: Vec::new(), hidden: false })));
        // While no page shows it, it waits. It goes on for the next page, and ends when it is not kept either.
        let asked = Asked { at: Vec::new(), hidden: true };
        let look = whole(asked.clone());
        let work = look.work.clone();
        drop(look);
        std::thread::scope(|scope| {
            let waits = scope.spawn(|| work.goes_on());
            std::thread::sleep(Duration::from_millis(250));
            assert!(!waits.is_finished());
            let back = twice.get(&shelf, asked);
            assert!(waits.join().unwrap() && Arc::ptr_eq(&back.work, &work));
        });
        twice.forget();
        assert!(!work.goes_on());
        // Only in one folder, and in one that is not there.
        let work = wide(place.join("Work").to_str().unwrap());
        assert_eq!(names(&whole(Asked { at: work, hidden: false })).len(), 1);
        assert!(names(&whole(Asked { at: wide(r"Q:\gone"), hidden: false })).is_empty());
        drop(shelf);
        std::fs::remove_dir_all(&place).unwrap();
    }
}
