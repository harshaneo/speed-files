//! Compares two folders and everything in them, in the background. It only reads: what to do about it is up to the person.
//! Names, sizes and dates tell nearly everything. Where only the date is different, every byte is compared.

use crate::twice::equal;
use speed_base::index::{CLOSED, FOLDER, HIDDEN, Id, Index, LINK, ONLINE, READ};
use speed_base::names;
use speed_base::shelf::Shelf;
use speed_change::{Had, Job, Pair, Path, is_in, join, name_of, parent, same_name};
use speed_window::wide;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

/// Some drives, and most USB sticks, only keep every second second.
const NEARLY: u64 = 2 * 10_000_000;
/// So long nothing is looked at again after a comparison, times how long that took.
const REST: u32 = 10;

#[derive(Clone, Debug, PartialEq)]
pub struct Asked {
    pub sides: [Path; 2],
    /// Compare the bytes of all files, also of those that look the same.
    pub every: bool,
    pub hidden: bool,
}

/// How two things of the same name are different. In the order in which they are shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Which {
    /// Only on this side.
    Only(usize),
    /// It was changed later on this side.
    Newer(usize),
    /// They have the same date, or one is a folder and the other is not.
    Other,
}

/// One of the two, as it was when it was looked at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fact {
    pub folder: bool,
    pub size: u64,
    pub time: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Diff {
    pub which: Which,
    /// The way to it in both folders.
    pub way: Path,
    pub sides: [Option<Fact>; 2],
}

/// What came of it.
#[derive(Clone, Debug, Default)]
pub struct Found {
    pub diffs: Vec<Diff>,
    /// How many files are the same.
    pub same: usize,
    /// Folders that nobody could look into, and links, which are never followed.
    pub shut: usize,
    /// Hidden things that were left out.
    pub unseen: usize,
    /// One of the two folders is not there.
    pub gone: bool,
}

/// Two files that look the same but for their date, so only their bytes can tell.
struct Unsure {
    way: Path,
    sides: [Fact; 2],
}

/// Whether two files had the same bytes, by their way, and how both were then.
type Known = HashMap<Path, ([Fact; 2], bool)>;

#[derive(Default)]
struct Work {
    stop: AtomicBool,
    running: AtomicBool,
    /// How much had changed on the drives when they were looked at last. See `Index::changes`.
    seen: AtomicU64,
    found: Mutex<Arc<Found>>,
    known: Mutex<Known>,
    /// It was done to its end at least once.
    over: AtomicBool,
    done: AtomicU64,
    total: AtomicU64,
}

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
    pub fn found(&self) -> Arc<Found> {
        self.work.found.lock().unwrap().clone()
    }

    pub fn is_over(&self) -> bool {
        self.work.over.load(Relaxed)
    }

    /// How many bytes were compared, and of how many.
    pub fn far(&self) -> (u64, u64) {
        let total = self.work.total.load(Relaxed);
        (self.work.done.load(Relaxed).min(total), total)
    }

    /// Starts again if anything on the drives has changed since. Until that is done, what was found last still stands.
    fn go(&self, shelf: &Arc<Shelf>, changes: u64, tell: &Arc<dyn Fn() + Send + Sync>) {
        if self.is_over() && self.work.seen.load(Relaxed) == changes || self.work.running.swap(true, Relaxed) {
            return;
        }
        let (asked, work, shelf, tell) = (self.asked.clone(), self.work.clone(), shelf.clone(), tell.clone());
        std::thread::spawn(move || {
            let since = Instant::now();
            // Before all drives were read, half of it would seem to be missing.
            while (shelf.is_counting() || shelf.is_checking()) && !work.stop.load(Relaxed) {
                std::thread::sleep(Duration::from_millis(20));
            }
            let walking = Instant::now();
            let (mut found, unsure) = {
                let index = shelf.index.read().unwrap();
                work.seen.store(index.changes(), Relaxed);
                walk(&index, &asked)
            };
            let walked = walking.elapsed();
            read(&mut found, unsure, &asked, &work, &*tell);
            if work.stop.load(Relaxed) {
                return;
            }
            found.diffs.sort_by(|a, b| (a.which, !a.is_folder()).cmp(&(b.which, !b.is_folder())).then_with(|| lower(&a.way).cmp(&lower(&b.way))));
            *work.found.lock().unwrap() = Arc::new(found);
            work.over.store(true, Relaxed);
            tell();
            // Something changes on every PC all the time. It is not walked again and again for that.
            std::thread::sleep((walked * REST).min(Duration::from_secs(3)).saturating_sub(since.elapsed()));
            work.running.store(false, Relaxed);
            if work.seen.load(Relaxed) != shelf.index.read().unwrap().changes() {
                tell();
            }
        });
    }
}

impl Diff {
    fn is_folder(&self) -> bool {
        self.sides.iter().flatten().any(|f| f.folder)
    }

    /// The side it is shown from: the one that has it, or the newer one.
    pub fn side(&self) -> usize {
        match self.which {
            Which::Only(side) | Which::Newer(side) => side,
            Which::Other => 0,
        }
    }
}

pub struct Compare {
    looks: Mutex<Vec<Weak<Look>>>,
    tell: Arc<dyn Fn() + Send + Sync>,
}

impl Compare {
    pub fn new(tell: impl Fn() + Send + Sync + 'static) -> Compare {
        Compare { looks: Mutex::default(), tell: Arc::new(tell) }
    }

    /// The comparison of these two. It goes on for as long as somebody keeps it.
    /// `changes` are those of the list now.
    pub fn get(&self, shelf: &Arc<Shelf>, changes: u64, asked: Asked) -> Arc<Look> {
        let mut looks = self.looks.lock().unwrap();
        looks.retain(|l| l.strong_count() > 0);
        let look = looks.iter().filter_map(Weak::upgrade).find(|l| l.asked == asked).unwrap_or_else(|| {
            let look = Arc::new(Look { asked, work: Arc::default() });
            looks.push(Arc::downgrade(&look));
            look
        });
        look.go(shelf, changes, &self.tell);
        look
    }
}

fn lower(way: &[u16]) -> String {
    String::from_utf16_lossy(way).to_lowercase()
}

fn wide_name(index: &Index, id: Id) -> Path {
    let mut name = Vec::new();
    names::wide(index.name(id), &mut name);
    name
}

/// Everything that names, sizes and dates tell, and the files that only their bytes can tell apart.
fn walk(index: &Index, asked: &Asked) -> (Found, Vec<Unsure>) {
    let (mut found, mut unsure) = (Found::default(), Vec::new());
    let [Some(left), Some(right)] = [0, 1].map(|n| index.lookup(&asked.sides[n]).filter(|&id| index.get(id).is(FOLDER))) else {
        found.gone = true;
        return (found, unsure);
    };
    let fact = |id: Id| {
        let e = index.get(id);
        Fact { folder: e.is(FOLDER), size: e.size, time: e.time }
    };
    let mut line = vec![([left, right], Path::new())];
    while let Some((both, way)) = line.pop() {
        // What is in there is not known, or not all of it. Then nothing may be called missing.
        if both.iter().any(|&id| !index.get(id).is(READ) || index.get(id).is(CLOSED | LINK)) {
            found.shut += 1;
            continue;
        }
        // Those with the same name stand next to each other. Small letters without accents bring them near, and the
        // real names decide.
        let mut all: Vec<(&[u8], usize, Id)> = both.iter().enumerate().flat_map(|(side, &id)| index.inside(id).map(move |id| (index.plain(id), side, id))).collect();
        all.sort_unstable();
        for near in all.chunk_by(|a, b| a.0 == b.0) {
            let (ours, theirs): (Vec<Id>, Vec<Id>) = (near.iter().filter(|n| n.1 == 0).map(|n| n.2).collect(), near.iter().filter(|n| n.1 == 1).map(|n| n.2).collect());
            let mut theirs: Vec<(Id, Path)> = theirs.into_iter().map(|id| (id, wide_name(index, id))).collect();
            let mut pairs: Vec<(Path, [Option<Id>; 2])> = Vec::new();
            for id in ours {
                let name = wide_name(index, id);
                let twin = theirs.iter().position(|t| t.1 == name).or_else(|| theirs.iter().position(|t| same_name(&t.1, &name))).map(|n| theirs.swap_remove(n).0);
                pairs.push((name, [Some(id), twin]));
            }
            pairs.extend(theirs.into_iter().map(|(id, name)| (name, [None, Some(id)])));
            for (name, ids) in pairs {
                if !asked.hidden && ids.iter().flatten().all(|&id| index.get(id).is(HIDDEN)) {
                    found.unseen += 1;
                    continue;
                }
                if ids.iter().flatten().any(|&id| index.get(id).is(LINK)) {
                    found.shut += 1;
                    continue;
                }
                let way = if way.is_empty() { name } else { join(&way, &name) };
                let sides = ids.map(|id| id.map(fact));
                let which = match (sides, ids) {
                    ([Some(_), None], _) => Which::Only(0),
                    ([None, _], _) => Which::Only(1),
                    ([Some(a), Some(b)], [Some(one), Some(other)]) => {
                        if a.folder && b.folder {
                            line.push(([one, other], way));
                            continue;
                        }
                        let near = a.time.abs_diff(b.time) <= NEARLY;
                        if a.folder != b.folder {
                            Which::Other
                        } else if a.size == b.size {
                            // Reading what is kept online would bring all of it here.
                            let away = index.get(one).is(ONLINE) || index.get(other).is(ONLINE);
                            if near && (!asked.every || away) || a.size == 0 {
                                found.same += 1;
                                continue;
                            }
                            if !away {
                                unsure.push(Unsure { way, sides: [a, b] });
                                continue;
                            }
                            Which::Newer((b.time > a.time) as usize)
                        } else if near {
                            Which::Other
                        } else {
                            Which::Newer((b.time > a.time) as usize)
                        }
                    }
                    _ => continue,
                };
                found.diffs.push(Diff { which, way, sides });
            }
        }
    }
    (found, unsure)
}

/// Compares the bytes of those that need it. What was compared before and has not changed since is known.
fn read(found: &mut Found, unsure: Vec<Unsure>, asked: &Asked, work: &Work, tell: &(dyn Fn() + Send + Sync)) {
    let old = std::mem::take(&mut *work.known.lock().unwrap());
    let mut known = Known::new();
    // Two that were different and are as old as each other look no different once one was copied over the other, so
    // these are read again.
    let told = |one: &Unsure, same: bool| same || one.sides[0].time.abs_diff(one.sides[1].time) > NEARLY;
    let is_known = |one: &Unsure| old.get(&one.way).filter(|k| k.0 == one.sides && told(one, k.1)).map(|k| k.1);
    work.done.store(0, Relaxed);
    work.total.store(unsure.iter().filter(|u| is_known(u).is_none()).map(|u| u.sides[0].size).sum(), Relaxed);
    let last = Mutex::new(Instant::now());
    for one in unsure {
        if work.stop.load(Relaxed) {
            return;
        }
        let same = is_known(&one).unwrap_or_else(|| {
            let [a, b] = [0, 1].map(|n| [&wide(r"\\?\")[..], &join(&asked.sides[n], &one.way)].concat());
            let mut counted = 0;
            let same = equal(&a, &b, one.sides[0].size, || !work.stop.load(Relaxed), |more| {
                let more = more.min(one.sides[0].size - counted);
                counted += more;
                work.done.fetch_add(more, Relaxed);
                let mut last = last.lock().unwrap();
                if last.elapsed() > Duration::from_millis(250) {
                    *last = Instant::now();
                    tell();
                }
            });
            work.done.fetch_add(one.sides[0].size - counted, Relaxed);
            same
        });
        if work.stop.load(Relaxed) {
            return; // what was not compared to its end says nothing
        }
        known.insert(one.way.clone(), (one.sides, same));
        if same {
            found.same += 1;
        } else {
            let [a, b] = one.sides;
            let which = if a.time.abs_diff(b.time) <= NEARLY { Which::Other } else { Which::Newer((b.time > a.time) as usize) };
            found.diffs.push(Diff { which, way: one.way, sides: one.sides.map(Some) });
        }
    }
    *work.known.lock().unwrap() = known;
}

/// What to call the two. If both have the same name, it says where they are too.
pub fn names_of(sides: &[Path; 2]) -> [String; 2] {
    let text = |path: &[u16]| String::from_utf16_lossy(name_of(path));
    let names = [0, 1].map(|n| text(&sides[n]));
    if !same_name(&wide(&names[0]), &wide(&names[1])) {
        return names;
    }
    // Up on both ways, to the first folders that have different names.
    let mut ups = [&sides[0][..], &sides[1][..]];
    while let (Some(a), Some(b)) = (parent(ups[0]), parent(ups[1])) {
        ups = [a, b];
        if !same_name(name_of(a), name_of(b)) {
            break;
        }
    }
    [0, 1].map(|n| {
        let up = text(ups[n]);
        format!("{} {} {up}", names[n], if up.ends_with(':') { "on" } else { "in" })
    })
}

/// What the person wants to do about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Wish {
    /// This side becomes like the other one.
    Like(usize),
    /// Both get what they do not have, and the newer one of what they both have.
    Both,
}

/// What that means, before it is done.
#[derive(Debug, Default, PartialEq)]
pub struct Plan {
    pub copied: usize,
    pub replaced: usize,
    /// So many of the replaced ones are newer than what comes in their place.
    pub newer: usize,
    pub deleted: usize,
    /// So many are different, and nobody can say which one is right.
    pub left: usize,
    pub take: Vec<Pair>,
    pub away: Vec<(Path, Had)>,
}

impl Plan {
    /// With `picked`, only those of them, or what is in them.
    pub fn new(asked: &Asked, found: &Found, wish: Wish, picked: &[Path]) -> Plan {
        let mut plan = Plan::default();
        for diff in &found.diffs {
            let paths = [0, 1].map(|n| join(&asked.sides[n], &diff.way));
            if !picked.is_empty() && !picked.iter().any(|p| paths.iter().any(|path| is_in(path, p))) {
                continue;
            }
            // The side that gets something.
            let to = match (wish, diff.which) {
                (Wish::Like(side), _) => side,
                (Wish::Both, Which::Only(side) | Which::Newer(side)) => 1 - side,
                (Wish::Both, Which::Other) => {
                    plan.left += 1;
                    continue;
                }
            };
            let had = diff.sides[to].map_or(Had::Nothing, |f| if f.folder { Had::Folder(f.size) } else { Had::File(f.size, f.time) });
            let [left, right] = paths;
            let (from, at) = if to == 1 { (left, right) } else { (right, left) };
            match diff.sides[1 - to] {
                None => {
                    plan.deleted += 1;
                    plan.away.push((at, had));
                }
                Some(fact) => {
                    if had == Had::Nothing {
                        plan.copied += 1;
                    } else {
                        plan.replaced += 1;
                        plan.newer += (diff.which == Which::Newer(to)) as usize;
                    }
                    plan.take.push(Pair { from, to: at, size: fact.size, had });
                }
            }
        }
        // All that goes into the same folder is done together.
        plan.take.sort_by(|a, b| parent(&a.to).cmp(&parent(&b.to)));
        plan
    }

    pub fn is_empty(&self) -> bool {
        self.take.is_empty() && self.away.is_empty()
    }

    pub fn job(self, for_good: Vec<Path>) -> Job {
        Job::Match { take: self.take, away: self.away, for_good }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use speed_change::{Progress, Rules, run};
    use std::fs;

    #[test]
    fn what_to_call_them() {
        let names = |a: &str, b: &str| names_of(&[wide(a), wide(b)]);
        assert_eq!(names(r"C:\Photos", r"D:\Backup"), ["Photos", "Backup"]);
        assert_eq!(names(r"C:\Me\Photos", r"D:\Me\photos"), ["Photos on C:", "photos on D:"]);
        assert_eq!(names(r"C:\Old\2024\Photos", r"C:\New\2024\Photos"), ["Photos in Old", "Photos in New"]);
    }

    #[test]
    fn two_folders() {
        let room = std::env::temp_dir().join(format!("speed files compare {}", std::process::id()));
        let _ = fs::remove_dir_all(&room);
        // One time for all: on a busy PC seconds go by between two files that have to be equally old.
        let now = std::time::SystemTime::now();
        let put = |name: &str, says: &str, age: u64| {
            let file = room.join(name);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(&file, says).unwrap();
            let time = now - Duration::from_secs(age * 3600);
            fs::File::options().write(true).open(&file).unwrap().set_modified(time).unwrap();
        };
        put("one/same.txt", "the same", 5);
        put("two/same.txt", "the same", 5);
        put("one/touched.txt", "same words", 5);
        put("two/Touched.txt", "same words", 3);
        put("one/deep/plan.txt", "the newer plan", 1);
        put("two/deep/plan.txt", "old plan", 9);
        put("one/deep/other.txt", "just as long", 1);
        put("two/deep/other.txt", "just as LONG", 9);
        put("one/deep/back.txt", "older", 9);
        put("two/deep/back.txt", "newer than that", 1);
        put("one/trick.txt", "one byte is A", 5);
        put("two/trick.txt", "one byte is B", 5);
        put("one/new/a.txt", "a", 5);
        put("two/only.txt", "only here", 5);
        put("one/resume.txt", "without accents", 5);
        put("two/r\u{e9}sum\u{e9}.txt", "with accents", 5);
        put("one/thing", "a file", 5);
        put("two/thing/in it.txt", "a folder", 5);
        let shelf = Shelf::open(Some(vec![room.to_str().unwrap().into()]), None, || {});
        let compare = Compare::new(|| {});
        let side = |n: usize| wide(room.join(["one", "two"][n]).to_str().unwrap());
        let asked = |every: bool| Asked { sides: [side(0), side(1)], every, hidden: false };
        let whole = |asked: Asked| {
            let since = Instant::now();
            // Somebody has to keep it, or it ends.
            let changes = || shelf.index.read().unwrap().changes();
            let look = compare.get(&shelf, changes(), asked.clone());
            loop {
                compare.get(&shelf, changes(), asked.clone());
                if look.is_over() && !look.work.running.load(Relaxed) && look.work.seen.load(Relaxed) == changes() {
                    return look;
                }
                assert!(since.elapsed().as_secs() < 20, "never done");
                std::thread::sleep(Duration::from_millis(2));
            }
        };
        let says = |look: &Look| look.found().diffs.iter().map(|d| (d.which, String::from_utf16_lossy(&d.way))).collect::<Vec<_>>();
        let expected = |more: Option<&str>| {
            let mut all = vec![(Which::Only(0), "new"), (Which::Only(0), "resume.txt"), (Which::Only(1), "only.txt"), (Which::Only(1), "r\u{e9}sum\u{e9}.txt"), (Which::Newer(0), r"deep\other.txt"), (Which::Newer(0), r"deep\plan.txt"), (Which::Newer(1), r"deep\back.txt"), (Which::Other, "thing")];
            all.extend(more.map(|m| (Which::Other, m)));
            all.into_iter().map(|(w, n)| (w, n.to_string())).collect::<Vec<_>>()
        };
        let look = whole(asked(false));
        assert_eq!(says(&look), expected(None));
        assert_eq!((look.found().same, look.found().shut), (3, 0));
        // Only the bytes can tell that these two are different.
        let every = whole(asked(true));
        assert_eq!(says(&every), expected(Some("trick.txt")));
        // The plans, without doing them.
        let numbers = |wish: Wish, picked: &[Path]| {
            let plan = Plan::new(&every.asked, &every.found(), wish, picked);
            (plan.copied, plan.replaced, plan.newer, plan.deleted, plan.left)
        };
        assert_eq!(numbers(Wish::Like(1), &[]), (2, 5, 1, 2, 0));
        assert_eq!(numbers(Wish::Like(0), &[]), (2, 5, 2, 2, 0));
        assert_eq!(numbers(Wish::Both, &[]), (4, 3, 0, 0, 2));
        assert_eq!(numbers(Wish::Like(1), &[join(&side(1), &wide("only.txt"))]), (0, 0, 0, 1, 0));
        // Both get everything, and then the second becomes just like the first.
        for (wish, left) in [(Wish::Both, vec![(Which::Other, "thing".to_string()), (Which::Other, "trick.txt".into())]), (Wish::Like(1), vec![])] {
            let look = whole(asked(true));
            let done = run(&Plan::new(&look.asked, &look.found(), wish, &[]).job(Vec::new()), &Rules::of_this_pc(), &Progress::default());
            assert!(done.troubles.is_empty(), "{done:?}");
            shelf.look_now(&["one", "two", "one/deep", "two/deep", "two/new", "one/new"].map(|n| wide(room.join(n).to_str().unwrap().replace('/', "\\").as_str())));
            assert_eq!(says(&whole(asked(true))), left);
        }
        assert_eq!(fs::read_to_string(room.join("two/thing")).unwrap(), "a file");
        assert_eq!(fs::read_to_string(room.join("one/deep/back.txt")).unwrap(), "newer than that");
        // One that is not there.
        assert!(whole(Asked { sides: [side(0), wide(r"Q:\gone")], every: false, hidden: false }).found().gone);
        drop(shelf);
        fs::remove_dir_all(&room).unwrap();
    }
}
