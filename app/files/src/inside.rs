//! Looks for words inside files, in the background. What was found so far is on the screen while the rest is read.

use crate::page::Filter;
use speed_base::index::{BURIED, FOLDER, GONE, Index, ONLINE};
use speed_base::shelf::Shelf;
use speed_base::words::{LARGEST, holds, how, plain};
use speed_change::Path;
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

/// What is looked for, and where.
#[derive(Clone, Debug, PartialEq)]
pub struct Asked {
    pub typed: String,
    pub filter: Filter,
    pub hidden: bool,
    /// Only what is somewhere in this folder.
    pub within: Option<Path>,
}

#[derive(Default)]
struct Work {
    stop: AtomicBool,
    found: Mutex<Vec<Path>>,
    read: AtomicUsize,
    /// How many there are to read. None yet if it is 0 and nothing is over.
    all: AtomicUsize,
    over: AtomicBool,
}

/// One search. It stops by itself when no page shows it any more.
pub struct Look {
    asked: Asked,
    work: Arc<Work>,
}

impl Drop for Look {
    fn drop(&mut self) {
        self.work.stop.store(true, Relaxed);
    }
}

impl Look {
    /// The files that hold the words, the newest first.
    pub fn found(&self) -> Vec<Path> {
        self.work.found.lock().unwrap().clone()
    }

    /// How many files were read, of how many. The last says that there are no more to come.
    pub fn far(&self) -> (usize, usize, bool) {
        (self.work.read.load(Relaxed), self.work.all.load(Relaxed), self.work.over.load(Relaxed))
    }
}

pub struct Inside {
    looks: Mutex<Vec<Weak<Look>>>,
    tell: Arc<dyn Fn() + Send + Sync>,
}

impl Inside {
    pub fn new(tell: impl Fn() + Send + Sync + 'static) -> Inside {
        Inside { looks: Mutex::default(), tell: Arc::new(tell) }
    }

    /// The search for this. It starts with the first one who asks.
    pub fn get(&self, shelf: &Arc<Shelf>, asked: Asked) -> Arc<Look> {
        let mut looks = self.looks.lock().unwrap();
        looks.retain(|l| l.strong_count() > 0);
        if let Some(look) = looks.iter().filter_map(Weak::upgrade).find(|l| l.asked == asked) {
            return look;
        }
        let work = Arc::new(Work::default());
        let look = Arc::new(Look { asked: asked.clone(), work: work.clone() });
        looks.push(Arc::downgrade(&look));
        let (shelf, tell) = (shelf.clone(), self.tell.clone());
        std::thread::spawn(move || {
            // Whoever is still typing starts a new search with every letter, so this one waits a moment.
            std::thread::sleep(Duration::from_millis(300));
            if !work.stop.load(Relaxed) {
                let todo = worth(&shelf.index.read().unwrap(), &asked);
                go(&todo, &asked.typed, &work, &*tell);
            }
            work.over.store(true, Relaxed);
            tell();
        });
        look
    }
}

/// The files worth a look. The newest first: those are the ones people mostly mean.
fn worth(index: &Index, asked: &Asked) -> Vec<Path> {
    let never = if asked.hidden { GONE | FOLDER | ONLINE } else { BURIED | GONE | FOLDER | ONLINE };
    let since = asked.filter.since();
    let within = asked.within.as_ref().map(|folder| index.lookup(folder));
    if within == Some(None) {
        return Vec::new(); // it is gone
    }
    let within = within.flatten();
    let mut ids: Vec<_> = (1..index.len() as u32)
        .filter(|&id| {
            let e = index.get(id);
            let name = std::str::from_utf8(index.name(id)).unwrap_or("");
            !e.is(never) && e.size > 0 && e.size >= asked.filter.size && e.size <= LARGEST && e.time >= since && how(name).is_some() && within.is_none_or(|folder| index.is_within(id, folder)) && asked.filter.fits_kind(name, false)
        })
        .collect();
    ids.sort_unstable_by_key(|&id| std::cmp::Reverse(index.get(id).time));
    ids.into_iter().map(|id| index.path(id)).collect()
}

/// Reads them all, on a few threads, and keeps those that hold every word.
fn go(todo: &[Path], typed: &str, work: &Work, tell: &(dyn Fn() + Send + Sync)) {
    let words = plain(typed);
    work.all.store(todo.len(), Relaxed);
    tell();
    let next = AtomicUsize::new(0);
    let hits: Mutex<Vec<(usize, Path)>> = Mutex::default();
    let last = Mutex::new(Instant::now());
    std::thread::scope(|scope| {
        for _ in 0..std::thread::available_parallelism().map_or(2, |n| n.get() / 2).clamp(1, 4) {
            scope.spawn(|| {
                while !work.stop.load(Relaxed)
                    && let Some((n, path)) = Some(next.fetch_add(1, Relaxed)).and_then(|n| Some((n, todo.get(n)?)))
                {
                    let file = PathBuf::from(OsString::from_wide(path));
                    let how = path.rsplit(|&c| c == 92).next().and_then(|name| how(&String::from_utf16_lossy(name)));
                    if how.and_then(|how| holds(&file, how, &words)) == Some(true) {
                        let mut hits = hits.lock().unwrap();
                        let place = hits.partition_point(|h| h.0 < n);
                        hits.insert(place, (n, path[4..].to_vec()));
                        *work.found.lock().unwrap() = hits.iter().map(|h| h.1.clone()).collect();
                    }
                    work.read.fetch_add(1, Relaxed);
                    let mut last = last.lock().unwrap();
                    if last.elapsed() > Duration::from_millis(250) {
                        *last = Instant::now();
                        tell();
                    }
                }
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::page::{Since, Sought};
    use speed_base::index::{HIDDEN, Listing, TOP};
    use speed_window::wide;

    #[test]
    fn only_files_that_say_it() {
        let place = std::env::temp_dir().join(format!("speed files inside {}", std::process::id()));
        std::fs::create_dir_all(&place).unwrap();
        let mut index = Index::new(&[place.to_str().unwrap()]);
        let mut listing = Listing::default();
        let now = speed_base::windows::now();
        for (name, says, time, flags) in [("old.txt", "the blue whale", 5, 0), ("new.md", "a Whale, blue", now, 0), ("half.txt", "only blue", now, 0), ("hidden.txt", "blue whale", now, HIDDEN), ("picture.png", "blue whale", now, 0)] {
            std::fs::write(place.join(name), says).unwrap();
            listing.push(&wide(name), says.len() as u64, time, flags);
        }
        index.add(TOP + 1, &listing);
        let find = |filter: Filter, hidden: bool, within: Option<Path>| {
            let work = Work::default();
            go(&worth(&index, &Asked { typed: "BLUE whale".into(), filter, hidden, within }), "BLUE whale", &work, &|| {});
            assert_eq!(work.read.load(Relaxed), work.all.load(Relaxed));
            work.found.into_inner().unwrap().iter().map(|p| String::from_utf16_lossy(speed_change::name_of(p))).collect::<Vec<_>>()
        };
        assert_eq!(find(Filter::default(), false, None), ["new.md", "old.txt"]);
        assert_eq!(find(Filter::default(), false, Some(wide(place.to_str().unwrap()))), ["new.md", "old.txt"]);
        assert_eq!(find(Filter::default(), false, Some(wide(r"C:\not there"))), [""; 0]);
        assert_eq!(find(Filter { time: Some(Since::Week), ..Filter::default() }, false, None), ["new.md"]);
        assert_eq!(find(Filter { kind: Some(Sought::Photo), ..Filter::default() }, false, None), [""; 0]);
        assert_eq!(find(Filter::default(), true, None).len(), 3);
        std::fs::remove_dir_all(&place).unwrap();
    }
}
