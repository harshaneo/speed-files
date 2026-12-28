//! "What happened here?" for one folder and everything in it: what came, what was changed and what left, the last first.
//! Nothing is written down for this. Windows knows when each file was made here and when it was changed, the drive keeps a
//! list of what was moved, and the diary knows what left. It only reads.

use crate::diary::{Gone, Now, is_passing};
use crate::origin::{self, Came, How};
use crate::page::{Body, Extra, Filter, Group, Page, Row, View, is_vault_name};
use crate::talk::{Dialog, Part, Sheet};
use crate::hands::Do;
use crate::{Act, Files, say};
use speed_base::index::{BURIED, CLOSED, FOLDER, HIDDEN, Id, Index, LINK, QUIET};
use speed_base::names;
use speed_base::shelf::Shelf;
use speed_base::windows::{ARRIVED, DELETED, LEFT, Line, Numbered, Numbers, Reached, journal, let_others_first, local, now};
use speed_change::{Path, is_in, join, name_of, parent};
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet, hash_map::Entry};
use std::ffi::OsString;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::os::windows::{ffi::{OsStrExt, OsStringExt}, fs::MetadataExt};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

pub const HAPPENED: &str = "What happened here?";
pub const HOW: &str = "How is this known?";
/// So many of the newest are kept, and so many are on the page.
const MOST: usize = 5000;
const MOST_ROWS: usize = 1000;
/// So many kinds of files are kept in mind for a folder.
const KINDS: usize = 50;
/// So many files are asked which website they are from.
const ASKED: usize = 300;
const MINUTE: u64 = 600_000_000;
const HOUR: u64 = 60 * MINUTE;
const DAY: u64 = 24 * HOUR;
/// The journal says that something was made.
const MADE: u32 = 0x100;
/// How often it is looked whether something is new, and how much longer than the looking itself.
const PAUSE: Duration = Duration::from_millis(700);
const REST: u32 = 5;

/// The last thing that happened to something that is there.
#[derive(Clone, Debug, PartialEq)]
pub enum What {
    /// It was made here. Then it may have been worked on for a while.
    New,
    /// It came here with an older date, so it is a copy or was taken out of something.
    Came,
    Changed,
    /// It was moved here from this folder, if that is still known.
    Moved(Option<Path>),
    Renamed,
    /// We brought it here ourselves, so it is known from where.
    Brought(Came),
    /// It is from this website.
    Web(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct One {
    pub path: Path,
    pub folder: bool,
    pub what: What,
    /// When that was.
    pub time: u64,
    /// When it was made here, and changed last. As Windows counts time, or 0.
    pub made: u64,
    pub changed: u64,
    /// So many files came along with this folder.
    pub along: usize,
    /// One name of each kind of them, so that the folder shows for whoever wants to see photos.
    pub such: Vec<Path>,
}

#[derive(Clone, Debug, Default)]
pub struct Found {
    /// The last first.
    pub all: Vec<One>,
    /// There were more, and those are older.
    pub cut: bool,
    /// Of so many things nobody knows when they came. They are older than the folder.
    pub unknown: usize,
}

// ---------- By the dates ----------

/// What the dates of something tell, that lies in a folder that was made at `home`. None if it is older than its folder and
/// was not changed since: then it came some time later, and nothing says when.
fn tells(made: u64, changed: u64, home: u64) -> Option<(What, u64)> {
    if made == 0 || made + MINUTE < home {
        return (changed > 0 && (made == 0 || changed > home + HOUR)).then_some((What::Changed, changed));
    }
    let other_day = || say::day(local(changed)) != say::day(local(made));
    Some(match () {
        _ if made > changed + HOUR => (What::Came, made),
        _ if changed > made + HOUR && other_day() => (What::Changed, changed),
        _ => (What::New, made.max(changed)),
    })
}

/// A folder that is looked into.
struct Folder {
    path: Path,
    made: u64,
    /// It came here with this one, or is this one: its place in the list, and when that was.
    with: Option<(usize, u64)>,
}

/// What is known about one thing in a folder.
struct Fact {
    path: Path,
    folder: bool,
    made: u64,
    changed: u64,
}

#[derive(Default)]
struct Walk {
    folders: Vec<One>,
    files: Vec<One>,
    unknown: usize,
    cut: bool,
}

impl Walk {
    /// Adds one thing that is in `home`. Tells what a folder came with, for what is in it.
    fn add(&mut self, fact: Fact, home: &Folder) -> Option<(usize, u64)> {
        let told = tells(fact.made, if fact.folder { fact.made } else { fact.changed }, home.made);
        // What was copied or unpacked together is one thing that happened.
        if let Some((n, time)) = home.with
            && told.as_ref().is_none_or(|t| t.1 <= time + HOUR)
        {
            if !fact.folder {
                let (top, name) = (&mut self.folders[n], name_of(&fact.path));
                top.along += 1;
                let kind = |name: &[u16]| name.iter().rposition(|&c| c == 46).map(|dot| name[dot..].to_vec());
                if top.such.len() < KINDS && !top.such.iter().any(|s| kind(s) == kind(name)) {
                    top.such.push(name.to_vec());
                }
            }
            return home.with;
        }
        let Some((what, time)) = told else {
            self.unknown += 1;
            return None;
        };
        let one = One { path: fact.path, folder: fact.folder, what, time, made: fact.made, changed: fact.changed, along: 0, such: Vec::new() };
        if one.folder {
            self.folders.push(one);
            return Some((self.folders.len() - 1, time));
        }
        self.files.push(one);
        if self.files.len() > MOST * 4 {
            self.files.select_nth_unstable_by_key(MOST, |o| Reverse(o.time));
            self.files.truncate(MOST);
            self.cut = true;
        }
        None
    }
}

// ---------- By the journal of the drive ----------

/// When something came into a folder the last time, by the numbers of what it left and where it is.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Move {
    time: u64,
    from: u64,
    to: u64,
}

/// What the journal of a drive says about moving. It goes on where it stopped the last time.
#[derive(Default)]
struct Moves {
    reached: Reached,
    made: HashMap<u64, u64>,
    left: HashMap<u64, u64>,
    last: HashMap<u64, Move>,
}

impl Moves {
    fn read(&mut self, letter: char) {
        let from = self.reached;
        let mut lines = std::mem::take(self);
        let new = journal(letter, from, false, |line| lines.add(&line));
        // Another journal has other numbers in it, but the numbers of the files stay the same.
        lines.reached = new.unwrap_or_default();
        *self = lines;
    }

    fn add(&mut self, line: &Line) {
        if line.why & DELETED != 0 {
            self.made.remove(&line.number);
            self.left.remove(&line.number);
            self.last.remove(&line.number);
        } else if line.why & ARRIVED != 0 {
            // The same change is written down again when the file is closed.
            let Some(from) = self.left.remove(&line.number) else { return };
            // An app writes a file somewhere else first and then moves it. That is how it was made.
            if self.made.get(&line.number).is_some_and(|&made| line.time < made + HOUR) {
                return;
            }
            self.last.insert(line.number, Move { time: line.time, from, to: line.parent });
        } else if line.why & LEFT != 0 {
            self.left.insert(line.number, line.parent);
        } else if line.why & MADE != 0 {
            self.made.entry(line.number).or_insert(line.time);
        }
    }

    /// What was moved into one of these folders, or got another name in it.
    fn came_to(&self, walked: &HashSet<Path>, ask: &dyn Fn(u64) -> Numbered) -> Vec<One> {
        let mut asked: HashMap<u64, Option<Path>> = HashMap::new();
        let mut place = |number: u64| asked.entry(number).or_insert_with(|| if let Numbered::At { path, folder: true, .. } = ask(number) { Some(path) } else { None }).clone();
        let mut all = Vec::new();
        for (&number, m) in &self.last {
            if !place(m.to).is_some_and(|to| walked.contains(&to)) {
                continue;
            }
            let Numbered::At { path, folder, time: changed, .. } = ask(number) else { continue };
            // It is not where the journal left it, or an app has only just written it under this name.
            if is_passing(name_of(&path)) || !parent(&path).is_some_and(|up| walked.contains(up)) || !folder && changed.abs_diff(m.time) < 10 * MINUTE {
                continue;
            }
            let what = if m.from == m.to { What::Renamed } else { What::Moved(place(m.from)) };
            all.push(One { path, folder, what, time: m.time, made: 0, changed, along: 0, such: Vec::new() });
        }
        all
    }
}

// ---------- In the background ----------

#[derive(Clone, Debug, PartialEq)]
pub struct Asked {
    pub at: Path,
    pub hidden: bool,
}

#[derive(Default)]
struct Work {
    stop: AtomicBool,
    over: AtomicBool,
    found: Mutex<Arc<Found>>,
    done: AtomicUsize,
    total: AtomicUsize,
}

/// It goes on for as long as somebody keeps it.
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

    /// It was done to its end at least once.
    pub fn is_over(&self) -> bool {
        self.work.over.load(Relaxed)
    }

    /// How many folders were looked into, and of how many.
    pub fn far(&self) -> (usize, usize) {
        (self.work.done.load(Relaxed), self.work.total.load(Relaxed))
    }
}

pub struct Happened {
    look: Mutex<Vec<Weak<Look>>>,
    tell: Arc<dyn Fn() + Send + Sync>,
}

impl Happened {
    pub fn new(tell: impl Fn() + Send + Sync + 'static) -> Happened {
        Happened { look: Mutex::default(), tell: Arc::new(tell) }
    }

    pub fn get(&self, shelf: &Arc<Shelf>, asked: Asked) -> Arc<Look> {
        let mut looks = self.look.lock().unwrap();
        looks.retain(|l| l.strong_count() > 0);
        if let Some(look) = looks.iter().filter_map(Weak::upgrade).find(|l| l.asked == asked) {
            return look;
        }
        let look = Arc::new(Look { asked: asked.clone(), work: Arc::default() });
        looks.push(Arc::downgrade(&look));
        let (work, shelf, tell) = (look.work.clone(), shelf.clone(), self.tell.clone());
        std::thread::spawn(move || {
            let_others_first();
            watch(&asked, &work, &shelf, &*tell);
        });
        look
    }
}

/// Looks, and looks again when something in the folder is different.
fn watch(asked: &Asked, work: &Work, shelf: &Shelf, tell: &dyn Fn()) {
    let (mut seen, mut like) = (None, None);
    let (mut moves, mut webs) = (Moves::default(), HashMap::new());
    let stops = || work.stop.load(Relaxed);
    let rest = |long: Duration| {
        let since = Instant::now();
        while since.elapsed() < long && !stops() {
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    // All of it is read only once. After that it goes on from there, so it says nothing about how long the next look takes.
    if let Some(letter) = letter_of(&asked.at) {
        moves.read(letter);
    }
    while !stops() {
        if shelf.is_counting() || shelf.is_checking() {
            std::thread::sleep(Duration::from_millis(20));
            continue;
        }
        let since = Instant::now();
        let index = shelf.index.read().unwrap();
        let changes = index.changes();
        // Something changes on every PC all the time. Mostly it is somewhere else.
        let news = if seen == Some(changes) { None } else { Some(folders(&index, asked)).filter(|f| like != Some(f.1)) };
        drop(index);
        seen = Some(changes);
        let Some((folders, now_like)) = news else {
            rest((since.elapsed() * REST).max(PAUSE));
            continue;
        };
        like = Some(now_like);
        let mut found = look_at(asked, folders, shelf, work, &mut moves);
        if stops() {
            return;
        }
        put_webs(&mut found.all, &webs);
        *work.found.lock().unwrap() = Arc::new(found.clone());
        work.over.store(true, Relaxed);
        tell();
        // Each of these files has to be opened, so that comes after everything else.
        let before = webs.len();
        for one in found.all.iter().filter(|o| !o.folder && matches!(o.what, What::New | What::Came)).take(ASKED) {
            if stops() {
                return;
            }
            if let Entry::Vacant(new) = webs.entry((one.path.clone(), one.made)) {
                new.insert(origin::website(&one.path));
            }
        }
        if webs.len() > before && put_webs(&mut found.all, &webs) {
            *work.found.lock().unwrap() = Arc::new(found);
            tell();
        }
        rest((since.elapsed() * REST).clamp(PAUSE, Duration::from_secs(300)));
    }
}

fn put_webs(all: &mut [One], webs: &HashMap<(Path, u64), Option<String>>) -> bool {
    let mut any = false;
    for one in all.iter_mut().filter(|o| matches!(o.what, What::New | What::Came)) {
        if let Some(Some(site)) = webs.get(&(one.path.clone(), one.made)) {
            one.what = What::Web(site.clone());
            any = true;
        }
    }
    any
}

/// What is left out: what is hidden, and what tools make for themselves. Not where somebody asks about just that.
fn unseen(index: &Index, at: Id, hidden: bool) -> u16 {
    if hidden || index.get(at).is(HIDDEN | BURIED | QUIET) { 0 } else { HIDDEN | BURIED | QUIET }
}

/// The folders to look into, the outer ones first, and a number that is another one when anything in them is different.
fn folders(index: &Index, asked: &Asked) -> (Vec<Path>, u64) {
    let Some(at) = index.lookup(&asked.at).filter(|&id| index.get(id).is(FOLDER)) else { return (Vec::new(), 0) };
    let mut all: Vec<(Id, Path)> = vec![(at, asked.at.clone())];
    let mut like = DefaultHasher::new();
    let shut = LINK | CLOSED | unseen(index, at, asked.hidden);
    let mut n = 0;
    while n < all.len() {
        for id in index.inside(all[n].0) {
            let e = index.get(id);
            index.name(id).hash(&mut like);
            (e.size, e.time, e.flags).hash(&mut like);
            if e.is(FOLDER) && !e.is(shut) && !is_vault_name(index.name(id)) {
                let mut name = Vec::new();
                names::wide(index.name(id), &mut name);
                let path = join(&all[n].1, &name);
                all.push((id, path));
            }
        }
        n += 1;
    }
    (all.into_iter().map(|f| f.1).collect(), like.finish())
}

fn letter_of(path: &[u16]) -> Option<char> {
    path.first().and_then(|&c| char::from_u32(c as u32)).filter(|_| path.get(1) == Some(&58))
}

fn look_at(asked: &Asked, folders: Vec<Path>, shelf: &Shelf, work: &Work, moves: &mut Moves) -> Found {
    let mut walk = Walk::default();
    let mut known: HashMap<Path, Folder> = HashMap::new();
    let real = |path: &[u16]| OsString::from_wide(&[&speed_window::wide(r"\\?\")[..], path, if path.len() < 3 { &[92] } else { &[] }].concat());
    let made = std::fs::metadata(real(&asked.at)).map_or(0, |m| m.creation_time());
    known.insert(asked.at.clone(), Folder { path: asked.at.clone(), made, with: None });
    let walked: HashSet<Path> = folders.iter().cloned().collect();
    work.done.store(0, Relaxed);
    work.total.store(folders.len(), Relaxed);
    for path in folders {
        if work.stop.load(Relaxed) {
            return Found::default();
        }
        // The folder it is in was read before this one.
        let Some(home) = known.remove(&path) else { continue };
        for one in std::fs::read_dir(real(&home.path)).into_iter().flatten().flatten() {
            let name: Path = one.file_name().encode_wide().collect();
            let Ok(about) = one.metadata() else { continue };
            const SHUT: u32 = 2 | 4; // hidden, or of the system
            if is_passing(&name) || !asked.hidden && about.file_attributes() & SHUT != 0 {
                continue;
            }
            let path = join(&home.path, &name);
            let fact = Fact { path: path.clone(), folder: about.is_dir(), made: about.creation_time(), changed: about.last_write_time() };
            let made = fact.made;
            let with = walk.add(fact, &home);
            if walked.contains(&path) {
                known.insert(path.clone(), Folder { path, made, with });
            }
        }
        work.done.fetch_add(1, Relaxed);
    }
    let mut all: HashMap<Path, One> = walk.folders.into_iter().chain(walk.files).map(|o| (o.path.clone(), o)).collect();
    // What was moved keeps its dates, so only the drive can tell.
    if let Some(letter) = letter_of(&asked.at) {
        moves.read(letter);
        if let Some(numbers) = Numbers::new(letter) {
            for new in moves.came_to(&walked, &|n| numbers.ask(n)) {
                match all.entry(new.path.clone()) {
                    Entry::Occupied(mut old) if old.get().time <= new.time => {
                        let old = old.get_mut();
                        (old.what, old.time) = (new.what, new.time);
                    }
                    Entry::Occupied(_) => {}
                    Entry::Vacant(place) => {
                        place.insert(new);
                        // Now it is known when it came.
                        walk.unknown = walk.unknown.saturating_sub(1);
                    }
                }
            }
        }
        let home = shelf.drives().iter().find(|d| d.letter == letter).map_or(0, |d| d.serial);
        for came in origin::came_into(&asked.at, home) {
            // It may have been put there again since, or worked on. Then that is the last thing.
            if let Some(one) = all.values_mut().find(|o| o.path.len() == came.to.len() && is_in(&o.path, &came.to)).filter(|o| matches!(o.what, What::New | What::Came | What::Moved(_)) && o.time <= came.time + MINUTE && came.time < o.time + DAY) {
                one.what = What::Brought(came);
            }
        }
    }
    let mut all: Vec<One> = all.into_values().collect();
    all.sort_by(|a, b| b.time.cmp(&a.time).then_with(|| a.path.cmp(&b.path)));
    let cut = walk.cut || all.len() > MOST;
    all.truncate(MOST);
    Found { all, cut, unknown: walk.unknown }
}

// ---------- The page ----------

/// What is said of a row, in place of what kind of file it is.
#[derive(Clone, Debug, PartialEq)]
pub struct News {
    pub says: String,
    pub time: u64,
    /// When it was made here, if that was another time.
    pub made: Option<String>,
}

/// What a thing did, for the numbers on top.
#[derive(Clone, Copy, PartialEq)]
enum Did {
    Came,
    Changed,
    Left,
}

fn text(path: &[u16]) -> String {
    String::from_utf16_lossy(path)
}

/// A folder by its name, and a drive by its letter.
fn called(path: &[u16]) -> String {
    text(if path.len() < 4 { path } else { name_of(path) })
}

/// What happened, in a few words. `folder` is where it is, if that is not the folder that was asked about.
fn says(one: &One, folder: Option<&str>) -> String {
    let (within, then) = folder.map_or((String::new(), String::new()), |f| (format!(" in {f}"), format!(", in {f}")));
    let with = if one.along > 0 { format!(", with {}", say::many(one.along, "file")) } else { String::new() };
    let is_bin = |from: &Path| text(from).to_lowercase().contains(r"\$recycle.bin");
    match &one.what {
        What::New if one.folder => format!("new folder{within}{with}"),
        What::New => format!("new{within}"),
        What::Came => format!("came here{then}{with}"),
        What::Changed => format!("changed{within}"),
        What::Moved(Some(from)) if is_bin(from) => format!("came back from the bin{then}"),
        What::Moved(Some(from)) => format!("came from {}{then}", called(from)),
        What::Moved(None) => format!("was moved here{then}"),
        What::Renamed => format!("got this name{then}"),
        What::Web(site) => format!("from {site}{then}"),
        What::Brought(came) => {
            let from = if came.from.len() > 3 { called(parent(&came.from).unwrap_or(&came.from)) } else { text(&came.from) };
            match came.how {
                How::Copied => format!("copied from {from}{then}{with}"),
                How::Moved => format!("came from {from}{then}{with}"),
                How::Unpacked => format!("taken out of {}{then}{with}", called(&came.from)),
                How::Fetched => format!("copied from a phone{then}{with}"),
            }
        }
    }
}

/// What became of something that left. `folder` as above.
fn left(gone: &Gone, folder: Option<&str>) -> String {
    let was = folder.map_or(String::new(), |f| format!(", was in {f}"));
    let what = match &gone.fate {
        Now::Here(to) if name_of(to) == name_of(&gone.path) => format!("moved to {}", called(parent(to).unwrap_or(to))),
        Now::Here(to) if parent(to) == parent(&gone.path) => format!("called {} now", text(name_of(to))),
        Now::Here(to) => format!("moved to {} as {}", called(parent(to).unwrap_or(to)), text(name_of(to))),
        Now::Bin(_) => "deleted, in the bin".into(),
        Now::Net(_) => "deleted, in the safety net".into(),
        Now::Lost if gone.deleted => "deleted".into(),
        Now::Lost => "gone".into(),
    };
    what + &was
}

/// The same where something moved within the folder or came into it, going by the diary.
fn moved(gone: &Gone, to: &[u16], folder: Option<&str>) -> String {
    let then = folder.map_or(String::new(), |f| format!(", in {f}"));
    if parent(&gone.path) == parent(to) { format!("was called {}{then}", text(name_of(&gone.path))) } else { format!("came from {}{then}", called(parent(&gone.path).unwrap_or(&gone.path))) }
}

/// Fills the page. `at` is not empty, and is there.
pub fn fill(page: &mut Page, index: &Index, view: &View, at: &[u16], look: &Look, filter: Filter) {
    let (found, seen, since, today) = (look.found(), view.diary.seen(), filter.since(), local(now()));
    page.spread = true;
    if !look.is_over() {
        let (done, total) = look.far();
        page.body = Body::Empty("Looking what happened here.");
        page.about = if total > 1 { format!("Looked into {} of {}.", say::count(done), say::many(total, "folder")) } else { String::new() };
        return;
    }
    /// A row that may be on the page: when, its name, and what it is.
    struct Line<'a> {
        time: u64,
        did: Did,
        what: Result<(Id, News), (&'a Gone, String)>,
    }
    // Which folder in here something is in, or was.
    let sub = |path: &[u16]| parent(path).filter(|up| up.len() > at.len()).map(|up| text(name_of(up)));
    let gone = || seen.iter().flat_map(|s| &s.gone);
    let mut came: HashMap<&[u16], &Gone> = HashMap::new();
    for g in gone() {
        if let Now::Here(to) = &g.fate
            && to.len() > at.len()
            && is_in(to, at)
            && came.get(&to[..]).is_none_or(|old| old.seen < g.seen)
        {
            came.insert(to, g);
        }
    }
    let out = index.lookup(at).map_or(0, |id| unseen(index, id, view.hidden));
    let shown = |path: &[u16]| index.lookup(path).filter(|&id| !index.get(id).is(out));
    let fits = |path: &[u16], folder: bool, time: u64| time >= since && filter.fits_kind(&text(name_of(path)), folder);
    // Not where it would only say the same again.
    let made = |one: &One| (one.made > 0 && one.made.abs_diff(one.time) > HOUR).then(|| say::when(one.made, today));
    let mut lines: Vec<Line> = Vec::new();
    for one in &found.all {
        let g = came.remove(&one.path[..]);
        let folder = sub(&one.path);
        // The diary sees a move a little later than the drive writes it down.
        let g = g.filter(|g| g.seen + 10 * MINUTE >= one.time);
        let time = match (&one.what, g) {
            (What::Moved(_) | What::Renamed | What::Brought(_), _) | (_, None) => one.time,
            (_, Some(g)) => g.seen,
        };
        let Some(id) = shown(&one.path).filter(|_| fits(&one.path, one.folder, time) || time >= since && one.such.iter().any(|s| filter.fits_kind(&text(s), false))) else { continue };
        let words = match g {
            Some(g) if !matches!(one.what, What::Brought(_)) => moved(g, &one.path, folder.as_deref()),
            _ => says(one, folder.as_deref()),
        };
        let did = if matches!(one.what, What::Changed) && g.is_none() || words.starts_with("was called") || one.what == What::Renamed { Did::Changed } else { Did::Came };
        lines.push(Line { time, did, what: Ok((id, News { says: words, time, made: made(one) })) });
    }
    // Of these the diary does know when they came.
    let unknown = found.unknown.saturating_sub(came.len());
    for (to, g) in came {
        let Some(id) = shown(to).filter(|_| fits(to, g.folder, g.seen)) else { continue };
        let words = moved(g, to, sub(to).as_deref());
        let did = if words.starts_with("was called") { Did::Changed } else { Did::Came };
        lines.push(Line { time: g.seen, did, what: Ok((id, News { says: words, time: g.seen, made: None })) });
    }
    for g in gone().filter(|g| g.path.len() > at.len() && is_in(&g.path, at) && !matches!(&g.fate, Now::Here(to) if is_in(to, at)) && fits(&g.path, g.folder, g.seen)) {
        lines.push(Line { time: g.seen, did: Did::Left, what: Err((g, left(g, sub(&g.path).as_deref()))) });
    }
    lines.sort_by_key(|l| Reverse(l.time));
    let all = lines.len();
    lines.truncate(MOST_ROWS);

    let start = seen.as_ref().map_or(0, |s| s.start);
    let known = if start > 0 { format!("What left is remembered since {}.", say::date(start)) } else { "Of what left only the recycle bin is known.".into() };
    let unknown = match unknown {
        _ if since > 0 || filter.kind.is_some() => String::new(),
        0 => String::new(),
        1 => " Nobody knows when 1 thing came.".into(),
        n => format!(" Nobody knows when {} things came.", say::count(n)),
    };
    if lines.is_empty() {
        page.body = Body::Empty(match () {
            _ if filter.is_picky() => "Nothing like that. Try any time and any kind.",
            _ => "Nothing that anybody noted.",
        });
        page.about = known + &unknown;
        return;
    }
    let count = |did: Did| lines.iter().filter(|l| l.did == did).count();
    let parts: Vec<String> = [(count(Did::Came), "came"), (count(Did::Changed), "changed"), (count(Did::Left), "left")].iter().filter(|p| p.0 > 0).map(|p| format!("{} {}", say::count(p.0), p.1)).collect();
    let parts = match &parts[..] {
        [first @ .., last] if !first.is_empty() => format!("{} and {last}", first.join(", ")),
        parts => parts.concat(),
    };
    let more = if all > MOST_ROWS || found.cut { format!("The last {}: {parts}. ", say::count(lines.len())) } else { format!("{parts}. ") };
    page.about = more + &known + &unknown;
    page.body = Body::List;
    for line in lines {
        let day = say::on_day(line.time, today);
        if page.groups.last().is_none_or(|last| last.name != day) {
            page.groups.push(Group { name: day, from: page.rows.len() });
        }
        match line.what {
            Ok((id, news)) => {
                page.news.insert(id, news);
                page.rows.push(Row { id, drive: None, known: None, extra: None });
            }
            Err((g, says)) => page.put(Extra { what: says, ..Extra::gone(g) }),
        }
    }
}

/// Says where all of this is from, and what nobody can know.
pub struct Known;

impl Dialog for Known {
    fn sheet(&self, files: &Files) -> Option<Sheet> {
        let on = files.view.diary.is_on();
        let parts = vec![
            Part::Head("What came and what was changed".into()),
            Part::Words("Windows keeps two dates for each file: when it was made in this place, and when it was changed last. So of several changes only the last one shows.".into()),
            Part::Words("What was moved keeps its old dates. For that the drive has a list of its own, which reaches back hours on a busy drive and months on a quiet one. Before that, nobody knows when it came.".into()),
            Part::Words("A folder that came with everything in it is one line here.".into()),
            Part::Head("What left".into()),
            Part::Words(if on { "Speed Files remembers what was deleted, moved or got another name since you first used it, and it looks into the recycle bin. With “Look further back” Windows tells more, but only to an administrator." } else { "Right now nothing is remembered, so only what is in the recycle bin shows. You can change that under “Where did it go?”." }.into()),
            Part::Head("What it cannot tell".into()),
            Part::Words("Who did it: a person, an app or another PC. And what was in a file before.".into()),
            Part::Soft("All of it stays on this PC, and nothing new is written down for this page.".into()),
        ];
        let mut buttons = vec![("Close".into(), Act::Do(Do::Hide))];
        if on {
            buttons.push(("Look further back".into(), Act::Do(Do::Further)));
        }
        Some(Sheet { which: 34, title: HOW.into(), parts, buttons })
    }

    fn press(&mut self, _: usize, _: &mut Files) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diary::Seen;
    use crate::page::{Place, Since, Sought};
    use crate::{Pane, kept};
    use speed_change::Step;
    use speed_window::wide;
    use std::os::windows::fs::FileTimesExt;
    use std::time::SystemTime;

    #[test]
    fn dates_tell_what_happened() {
        let home = 1000 * DAY;
        // Noon somewhere, so that an hour more is the same day everywhere nearby.
        let noon = |n: u64| home + n * DAY;
        assert_eq!(tells(noon(5), noon(5) + 1, home), Some((What::New, noon(5) + 1)));
        assert_eq!(tells(noon(5), noon(9), home), Some((What::Changed, noon(9))));
        assert_eq!(tells(noon(5), noon(2), home), Some((What::Came, noon(5))));
        // It is older than its folder, so it came later, and nothing says when. Unless it was changed after that.
        assert_eq!(tells(noon(0) - DAY, noon(0) - DAY, home), None);
        assert_eq!(tells(noon(0) - DAY, noon(3), home), Some((What::Changed, noon(3))));
        // Some drives do not keep when it was made.
        assert_eq!(tells(0, noon(3), 0), Some((What::Changed, noon(3))));
        assert_eq!(tells(0, 0, 0), None);
    }

    #[test]
    fn what_came_together_is_one_line() {
        let fact = |path: &str, folder: bool, made: u64, changed: u64| Fact { path: wide(path), folder, made, changed };
        let mut walk = Walk::default();
        let top = Folder { path: wide(r"D:\Work"), made: 100 * DAY, with: None };
        let with = walk.add(fact(r"D:\Work\Trip", true, 200 * DAY, 0), &top);
        let trip = Folder { path: wide(r"D:\Work\Trip"), made: 200 * DAY, with };
        // Copied with it, in a folder in it, older than it because it was moved, and three that were there later.
        walk.add(fact(r"D:\Work\Trip\a.jpg", false, 200 * DAY + MINUTE, 50 * DAY), &trip);
        let with = walk.add(fact(r"D:\Work\Trip\Raw", true, 200 * DAY + MINUTE, 0), &trip);
        assert_eq!(with, trip.with);
        let raw = Folder { path: wide(r"D:\Work\Trip\Raw"), made: 200 * DAY + MINUTE, with };
        walk.add(fact(r"D:\Work\Trip\Raw\b.jpg", false, 200 * DAY + 2 * MINUTE, 50 * DAY), &raw);
        walk.add(fact(r"D:\Work\Trip\Raw\c.jpg", false, 20 * DAY, 20 * DAY), &raw);
        walk.add(fact(r"D:\Work\Trip\d.jpg", false, 230 * DAY, 230 * DAY), &trip);
        walk.add(fact(r"D:\Work\Trip\e.txt", false, 200 * DAY + MINUTE, 240 * DAY), &trip);
        walk.add(fact(r"D:\Work\old.txt", false, 20 * DAY, 20 * DAY), &top);
        assert_eq!(walk.folders.iter().map(|o| (o.along, o.what.clone())).collect::<Vec<_>>(), [(3, What::New)]);
        assert_eq!(walk.files.iter().map(|o| (text(name_of(&o.path)), o.what.clone())).collect::<Vec<_>>(), [("d.jpg".to_string(), What::New), ("e.txt".to_string(), What::Changed)]);
        assert_eq!(walk.unknown, 1);
        assert_eq!(says(&walk.folders[0], None), "new folder, with 3 files");
    }

    #[test]
    fn the_drive_tells_what_was_moved() {
        let line = |number: u64, parent: u64, time: u64, why: u32| Line { number, parent, time, why, ..Line::default() };
        let mut moves = Moves::default();
        for l in [
            line(1, 10, DAY, LEFT), line(1, 20, DAY, ARRIVED), line(1, 20, DAY, ARRIVED | 0x8000_0000), // from 10 to 20
            line(2, 20, DAY, LEFT), line(2, 20, DAY, ARRIVED), // another name
            line(3, 10, DAY, MADE), line(3, 10, DAY + MINUTE, LEFT), line(3, 20, DAY + MINUTE, ARRIVED), // an app made it
            line(4, 10, DAY, LEFT), line(4, 20, DAY, ARRIVED), line(4, 20, DAY, DELETED),
            line(5, 20, DAY, LEFT), line(5, 30, DAY, ARRIVED), // out of here
            line(6, 40, DAY, LEFT), line(6, 20, DAY, ARRIVED), // from a folder that is gone
            line(7, 10, DAY, LEFT), line(7, 20, DAY, ARRIVED), // written by an app at the same time
        ] {
            moves.add(&l);
        }
        let at = |path: &str, folder: bool, time: u64| Numbered::At { path: wide(path), folder, size: 1, time };
        let ask = |n: u64| match n {
            10 => at(r"D:\Downloads", true, 1),
            20 => at(r"D:\Work", true, 1),
            30 => at(r"D:\Else", true, 1),
            1 => at(r"D:\Work\one.txt", false, 5),
            2 => at(r"D:\Work\two.txt", false, 5),
            5 => at(r"D:\Else\five.txt", false, 5),
            6 => at(r"D:\Work\six", true, 5),
            7 => at(r"D:\Work\seven.txt", false, DAY + MINUTE),
            _ => Numbered::Gone,
        };
        let mut all = moves.came_to(&HashSet::from([wide(r"D:\Work")]), &ask);
        all.sort_by(|a, b| a.path.cmp(&b.path));
        let words: Vec<String> = all.iter().map(|o| format!("{} {}", text(name_of(&o.path)), says(o, None))).collect();
        assert_eq!(words, ["one.txt came from Downloads", "six was moved here", "two.txt got this name"]);
        // From another place in the folder it is said where in it that is, and out of the bin it came back.
        let back = One { what: What::Moved(Some(wide(r"D:\$RECYCLE.BIN\S-1"))), ..all[0].clone() };
        assert_eq!(says(&back, Some("Photos")), "came back from the bin, in Photos");
    }

    /// How long it takes for the folders in SPEED_LOOK_AT, with ";" between them. It only reads, and only says how many.
    #[test]
    #[ignore = "looks at real folders"]
    fn how_long_it_takes() {
        for at in std::env::var("SPEED_LOOK_AT").unwrap().split(';') {
            let shelf = Shelf::open(Some(vec![at.into()]), None, || {});
            while shelf.is_counting() || shelf.is_checking() {
                std::thread::sleep(Duration::from_millis(5));
            }
            let asked = Asked { at: wide(at), hidden: false };
            let since = Instant::now();
            let (folders, _) = folders(&shelf.index.read().unwrap(), &asked);
            let (listed, many) = (since.elapsed(), folders.len());
            let mut moves = Moves::default();
            let since = Instant::now();
            moves.read(char::from_u32(asked.at[0] as u32).unwrap());
            let read = since.elapsed();
            let since = Instant::now();
            let found = look_at(&asked, folders, &shelf, &Work::default(), &mut moves);
            let looked = since.elapsed();
            let since = Instant::now();
            let sites = found.all.iter().filter(|o| !o.folder && matches!(o.what, What::New | What::Came)).take(ASKED).filter(|o| origin::website(&o.path).is_some()).count();
            let count = |is: fn(&What) -> bool| found.all.iter().filter(|o| is(&o.what)).count();
            println!("{} letters: {many} folders listed in {listed:?}, journal {read:?} ({} moves), looked {looked:?}, sites {:?} ({sites}); {} lines, new {}, came {}, changed {}, moved {}, renamed {}, unknown {}, cut {}", at.len(), moves.last.len(), since.elapsed(), found.all.len(), count(|w| *w == What::New), count(|w| *w == What::Came), count(|w| *w == What::Changed), count(|w| matches!(w, What::Moved(_))), count(|w| *w == What::Renamed), found.unknown, found.cut);
        }
    }

    #[test]
    fn the_page_tells_what_happened() {
        let room = std::env::temp_dir().join(format!("speed-files-test-happened-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&room);
        std::fs::create_dir_all(room.join("Work/Photos")).unwrap();
        let today = SystemTime::now();
        let days = |n: u64| today - Duration::from_secs(n * 24 * 3600);
        let put = |way: &str, made: SystemTime, changed: SystemTime| {
            std::fs::write(room.join(way), "words").unwrap();
            let file = std::fs::File::options().write(true).open(room.join(way)).unwrap();
            file.set_times(std::fs::FileTimes::new().set_modified(changed).set_created(made)).unwrap();
        };
        let folder = |way: &str, made: SystemTime| {
            use std::os::windows::fs::OpenOptionsExt;
            let file = std::fs::File::options().write(true).custom_flags(0x0200_0000).open(room.join(way)).unwrap();
            file.set_times(std::fs::FileTimes::new().set_created(made)).unwrap();
        };
        put("Work/new.txt", days(3), days(3));
        put("Work/worked on.txt", days(90), days(40));
        put("Work/a copy.txt", days(4), days(700));
        put("Work/nobody knows.txt", days(900), days(900));
        put("Work/came.txt", days(900), days(900));
        put("Work/~$worked on.txt", days(1), days(1));
        put("Work/Photos/beach.jpg", days(60), days(60));
        put("Work/Photos/later.jpg", days(5), days(5));
        folder("Work/Photos", days(60));
        folder("Work", days(400));
        let shelf = Shelf::open(Some(vec![room.to_str().unwrap().into()]), None, || {});
        while shelf.is_counting() || shelf.is_checking() {
            std::thread::sleep(Duration::from_millis(2));
        }
        let at = |way: &str| wide(room.join(way).to_str().unwrap());
        let view = View::new(kept::Wishes::default(), || {});
        let ago = |n: u64| now() - n * DAY;
        let bin = Now::Bin(Step::Binned { from: at(r"Work\Photos\blurred.jpg"), bin: at(r"$Recycle.Bin\S\$R1.jpg") });
        let gone = vec![
            Gone::made_up(at(r"Work\Photos\blurred.jpg"), bin, ago(2)),
            Gone::made_up(at(r"Work\list.txt"), Now::Here(at(r"Else\list.txt")), ago(6)),
            Gone::made_up(at(r"Downloads\came.txt"), Now::Here(at(r"Work\came.txt")), ago(0)),
            Gone::made_up(at(r"Work\old name.txt"), Now::Here(at(r"Work\new.txt")), ago(1)),
            Gone::made_up(at(r"Else\other.txt"), Now::Lost, ago(1)),
        ];
        view.diary.show(Seen { start: ago(50), gone, along: Vec::new() });
        let mut pane = Pane::new(Place::Happened(at("Work")));
        let refresh = |pane: &mut Pane| pane.refresh(&shelf, &shelf.index.read().unwrap(), &view);
        refresh(&mut pane);
        let since = Instant::now();
        while pane.page.is_looking() {
            assert!(since.elapsed() < Duration::from_secs(20));
            std::thread::sleep(Duration::from_millis(5));
            refresh(&mut pane);
        }
        let rows = |pane: &Pane| {
            let index = shelf.index.read().unwrap();
            pane.page.rows.iter().map(|r| {
                let name = r.extra.map_or_else(|| crate::page::name(&index, r.id), |n| pane.page.extras[n].name.clone());
                format!("{}: {}", text(&name), crate::page::what(&pane.page, &index, *r))
            }).collect::<Vec<_>>()
        };
        assert_eq!(rows(&pane), [
            "came.txt: came from Downloads", "new.txt: was called old name.txt", "blurred.jpg: deleted, in the bin, was in Photos", "a copy.txt: came here", "later.jpg: new in Photos", "list.txt: moved to Else",
            "worked on.txt: changed", "Photos: new folder, with 1 file",
        ]);
        assert!(pane.page.about.starts_with("4 came, 2 changed and 2 left. What left is remembered since "), "{}", pane.page.about);
        // "came.txt" is not among those: the diary knows when that was.
        assert!(pane.page.about.ends_with("Nobody knows when 1 thing came."), "{}", pane.page.about);
        assert_eq!(pane.page.groups[0].name, "Today");
        assert_eq!(pane.page.groups[1].name, "Yesterday");

        pane.filter.time = Some(Since::Week);
        refresh(&mut pane);
        assert_eq!(pane.page.rows.len(), 6);
        pane.filter.kind = Some(Sought::Photo);
        refresh(&mut pane);
        assert_eq!(rows(&pane), ["blurred.jpg: deleted, in the bin, was in Photos", "later.jpg: new in Photos"]);
        // Of a folder that came with photos in it only the folder shows.
        pane.filter.time = None;
        refresh(&mut pane);
        assert_eq!(rows(&pane)[2..], ["Photos: new folder, with 1 file"]);
        pane.filter.kind = Some(Sought::Music);
        refresh(&mut pane);
        assert!(rows(&pane).is_empty());
        pane.filter = Filter::default();

        // Something new shows by itself.
        std::fs::write(room.join("Work/just now.txt"), "x").unwrap();
        let since = Instant::now();
        while !rows(&pane).iter().any(|r| r == "just now.txt: new") {
            assert!(since.elapsed() < Duration::from_secs(20), "{:?}", rows(&pane));
            shelf.look_now(&[at("Work")]);
            std::thread::sleep(Duration::from_millis(50));
            refresh(&mut pane);
        }
        drop(pane);
        std::fs::remove_dir_all(&room).unwrap();
    }
}
