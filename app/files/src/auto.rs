//! Automations: what a person said once, in plain English, happens by itself from then on. It works while Speed Files is
//! open, and catches up when it opens. `sentence.rs` knows what was said, this one knows when and with which files.
//!
//! Nobody watches when it runs, so it is more careful than a person: what is open or was changed just now waits, hidden
//! things and those that are only online stay, taken names get a number, and what goes away goes to the recycle bin.

use crate::elsewhere::{is_far, is_vault_here};
use crate::hands::{place_name, reason, text};
use crate::kinds::ending;
use crate::page::is_vault_name;
use crate::rules::{Rules, Running};
use crate::sentence::{ALL_DAYS, Auto, Verb, When};
use crate::{Files, say, tidy};
use speed_base::index::{FOLDER, HIDDEN, Id, Index, LINK, ONLINE, SYSTEM};
use speed_base::windows::{Drive, from_local, local, now};
use speed_change::{Done, Flow, Job, Path, Step, Why, are_same, has_bin, is_in, join, parent, same_name};
use speed_window::wide;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const SECOND: u64 = 10_000_000;
const DAY: u64 = 86_400 * SECOND;
/// So long a file has to stay just as it is before it is touched, and a folder.
const SETTLED: u64 = 10 * SECOND;
const FOLDER_SETTLED: u64 = 60 * SECOND;
/// What did not work is tried again after this long.
const AGAIN: Duration = Duration::from_secs(120);
/// The longest it sleeps while something may be due.
const NAP: Duration = Duration::from_secs(20);
/// No more at a time, so that what the person wants done never waits long.
const BATCH: (usize, u64) = (300, 1_000_000_000);
/// Only one Speed Files does the automations, however many windows there are. It holds this file open.
const LOCK: &str = "Speed Files automations.lock";

// ---------- When ----------

/// 0 is Monday.
fn weekday(y: u16, m: u16, d: u16) -> u8 {
    let shift = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4][(m as usize).clamp(1, 12) - 1];
    let y = y as u32 - (m < 3) as u32;
    ((y + y / 4 - y / 100 + y / 400 + shift + d as u32 + 6) % 7) as u8
}

/// The last time before now that it should have run. 0 if there was none.
fn last_due(days: u8, hour: u8, minute: u8, now: u64) -> u64 {
    let today = local(now);
    let noon = from_local([today.year, today.month, today.day, 12, 0, 0]);
    (0..8).filter_map(|ago| {
        let d = local(noon.saturating_sub(ago * DAY));
        let at = from_local([d.year, d.month, d.day, hour as u16, minute as u16, 0]);
        (days >> weekday(d.year, d.month, d.day) & 1 == 1 && at <= now).then_some(at)
    }).next().unwrap_or(0)
}

/// Whether one that ran last at `last` has to run now.
fn is_due(when: When, last: u64, now: u64) -> bool {
    match when {
        When::Comes => true,
        When::Every(minutes) => now.saturating_sub(last) >= minutes as u64 * 60 * SECOND || last > now,
        When::At { days, hour, minute } => last < last_due(days & ALL_DAYS, hour, minute, now),
    }
}

// ---------- Which files ----------

/// What an automation has to do right now.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    /// From where to where. Not more than a batch.
    pub what: Vec<(Path, Path)>,
    pub many: usize,
    pub size: u64,
    /// There is more that has to wait a moment.
    pub waits: bool,
}

/// What stays where it is, whatever was said.
#[derive(Clone, Default)]
pub struct Leave {
    /// Where automations put things. They are not taken away from there again by one for the folder around it.
    pub goals: Vec<Path>,
    /// What the person took back.
    pub alone: HashSet<Path>,
    /// What did not work just now.
    /// Those something was done with a moment ago, and from when they were then. One that is newer now is another thing.
    pub tried: HashMap<Path, u64>,
    /// Folders on the screen. They do not go away under anybody's eyes.
    pub open: Vec<Path>,
    /// Somebody pressed for it, so nothing has to settle first.
    pub at_once: bool,
}

/// When it came to this drive. A file can be much older than that.
pub fn born(path: &Path) -> u64 {
    fs::symlink_metadata(crate::elsewhere::real_path(path)).map_or(0, |m| m.creation_time())
}

/// Looks through the list, without reading the drive. `most` is how many files and bytes are named, but all are counted.
pub fn find(index: &Index, auto: &Auto, leave: &Leave, now: u64, most: (usize, u64), born: &dyn Fn(&Path) -> u64) -> Found {
    let mut found = Found::default();
    let is_folder = |id: &Id| index.get(*id).is(FOLDER);
    let Some(top) = index.lookup(&auto.from).filter(is_folder) else { return found };
    let copies = auto.verb == Verb::Copy;
    let whole = auto.verb == Verb::Move && auto.is_whole();
    let ago = |days: u32| now.saturating_sub(days as u64 * DAY);
    let goal_top = if copies { index.lookup(&auto.into).filter(is_folder) } else { None };
    let mut line = vec![(top, auto.from.clone(), goal_top, auto.into.clone())];
    while let Some((folder, at, goal, into)) = line.pop() {
        let inside = index.inside(folder);
        // With many files it is much faster to know all the names there first.
        let there: Option<HashMap<&[u8], Id>> = goal.filter(|_| copies).map(|g| index.inside(g).map(|id| (index.plain(id), id)).collect());
        for id in inside {
            let e = index.get(id);
            if e.is(HIDDEN) || e.is(SYSTEM) || e.is(LINK) || e.is(ONLINE) {
                continue;
            }
            let name = text_of(index, id);
            if e.is(FOLDER) && !whole && !auto.deep {
                continue;
            }
            if !e.is(FOLDER) && !auto.takes(&name, e.size, e.time, now) {
                continue;
            }
            let path = join(&at, &wide(&name));
            // Two names that only differ in an accent look the same in the list, so there it is asked for exactly.
            let old = there.as_ref().and_then(|t| t.get(index.plain(id))).copied().and_then(|o| if index.name(o).eq_ignore_ascii_case(index.name(id)) { Some(o) } else { goal.and_then(|g| index.child(g, &wide(&name))) });
            if e.is(FOLDER) {
                let is_goal = |g: &Path| is_in(g, &path) || is_in(&path, g);
                if copies {
                    if !is_in(&path, &auto.into) {
                        line.push((id, path, old.filter(is_folder), join(&into, &wide(&name))));
                    }
                } else if leave.goals.iter().chain([&auto.into]).filter(|g| !g.is_empty()).any(is_goal) {
                    // One of them, or one of them is in it.
                } else if whole {
                    if e.size == 0 || leave.alone.contains(&path) || leave.open.iter().any(|o| is_in(o, &path)) {
                        continue;
                    }
                    if !leave.at_once && now.abs_diff(e.time) < FOLDER_SETTLED || leave.tried.get(&path) == Some(&e.time) || is_loading(index, id) {
                        found.waits = true;
                        continue;
                    }
                    add(&mut found, path, join(&into, &wide(&name)), e.size, most);
                } else if !is_vault_name(index.name(id)) {
                    line.push((id, path, None, into.clone()));
                }
                continue;
            }
            // An empty one is mostly a place that a browser keeps for what it is loading.
            if e.size == 0 && auto.verb == Verb::Move || leave.alone.contains(&path) {
                continue;
            }
            if let Some(old) = old.map(|o| index.get(o))
                && (old.is(FOLDER) || are_same((e.size, e.time), (old.size, old.time)) || old.time + 2 * SECOND >= e.time)
            {
                continue;
            }
            if auto.older.is_some_and(|n| born(&path) >= ago(n)) {
                continue;
            }
            if !leave.at_once && now.abs_diff(e.time) < SETTLED || leave.tried.get(&path) == Some(&e.time) {
                found.waits = true;
                continue;
            }
            let to = if auto.verb == Verb::Bin { Path::new() } else { join(&into, &wide(&name)) };
            add(&mut found, path, to, e.size, most);
        }
    }
    found
}

fn add(found: &mut Found, from: Path, to: Path, size: u64, most: (usize, u64)) {
    if found.what.is_empty() || found.what.len() < most.0 && found.size + size <= most.1 {
        found.what.push((from, to));
    }
    found.many += 1;
    found.size += size;
}

fn text_of(index: &Index, id: Id) -> String {
    String::from_utf16_lossy(&{
        let mut name = Vec::new();
        speed_base::names::wide(index.name(id), &mut name);
        name
    })
}

/// Whether a browser or another app is still loading something in this folder.
fn is_loading(index: &Index, folder: Id) -> bool {
    let mut line = vec![folder];
    while let Some(at) = line.pop() {
        for id in index.inside(at) {
            if index.get(id).is(FOLDER) {
                line.push(id);
            } else if ending(&text_of(index, id)).is_some_and(|e| ["crdownload", "part", "partial", "opdownload", "!ut"].iter().any(|u| e.eq_ignore_ascii_case(u))) {
                return true;
            }
        }
    }
    false
}

pub fn flow_of(verb: Verb) -> Flow {
    match verb {
        Verb::Move => Flow::Move,
        Verb::Copy => Flow::Copy,
        Verb::Bin => Flow::Bin,
    }
}

// ---------- Whether it may ----------

/// Whether what `a` does gives `b` something to do. The kinds are those that got this far.
fn feeds(a: &Auto, b: &Auto, kinds: u16) -> Option<u16> {
    let own = |auto: &Auto| if auto.which.kinds == 0 || !auto.which.ends.is_empty() { u16::MAX } else { auto.which.kinds };
    let left = kinds & own(a) & own(b);
    let meet = !a.into.is_empty() && (same_name(&a.into, &b.from) || b.deep && is_in(&a.into, &b.from) || a.verb == Verb::Copy && a.deep && is_in(&b.from, &a.into));
    (meet && left != 0).then_some(left)
}

/// Another one with which this one would go round in circles for ever.
fn circle<'a>(new: &Auto, others: &[&'a Auto]) -> Option<&'a Auto> {
    let mut line: Vec<(&Auto, u16, usize)> = vec![(new, u16::MAX, 0)];
    while let Some((at, kinds, long)) = line.pop() {
        if long > 0 && feeds(at, new, kinds).is_some() {
            return others.iter().find(|o| std::ptr::eq(**o, at)).copied();
        }
        if long <= others.len() {
            line.extend(others.iter().filter_map(|o| Some((*o, feeds(at, o, kinds)?, long + 1))));
        }
    }
    None
}

/// Whether Windows or an app needs this place just as it is.
fn is_theirs(at: &Path) -> bool {
    let var = |name: &str| std::env::var(name).ok().map(|v| wide(&v));
    ["SystemRoot", "ProgramFiles", "ProgramFiles(x86)", "ProgramData", "APPDATA", "LOCALAPPDATA"].iter().any(|n| var(n).is_some_and(|v| is_in(at, &v)))
}

fn is_system_drive(at: &Path) -> bool {
    parent(at).is_none() && std::env::var("SystemDrive").is_ok_and(|d| same_name(at, &wide(&d)))
}

/// Whether something could happen by itself with what is in this folder. The rest is told when it is written.
pub fn can_start_from(at: &Path) -> bool {
    !at.is_empty() && !is_far(at) && !is_theirs(at) && !is_system_drive(at) && !is_vault_here(at)
}

/// Why this one cannot run, in words. `others` are the ones there are already, without itself.
pub fn why_not(files: &Files, auto: &Auto, others: &[&Auto]) -> Option<String> {
    let name = |p: &Path| if p.len() < 3 { format!("drive {}", text(p).trim_end_matches(':')) } else { place_name(p) };
    let far = |p: &Path| is_far(p) || p.is_empty();
    let drives = files.shelf.drives();
    let has_drive = |p: &Path| drives.iter().any(|d| p.first() == Some(&(d.letter as u16)));
    if far(&auto.from) || auto.verb != Verb::Bin && far(&auto.into) {
        return Some("This only works with folders on the drives of this PC. Phones and folders in the network come and go.".into());
    }
    for p in [&auto.from, &auto.into].into_iter().filter(|p| !p.is_empty()) {
        if !has_drive(p) {
            return Some(format!("There is no drive {} right now.", text(&p[..1])));
        }
    }
    {
        let index = files.shelf.index.read().unwrap();
        if !index.lookup(&auto.from).is_some_and(|id| index.get(id).is(FOLDER)) {
            return Some(format!("The folder {} is not there.", text(&auto.from)));
        }
    }
    if is_vault_here(&auto.from) || is_vault_here(&auto.into) {
        return Some("A vault asks for its password each time, so nothing can go in or out of it by itself.".into());
    }
    if is_theirs(&auto.from) || is_system_drive(&auto.from) {
        return Some(format!("Windows and apps need {} just as it is. This only works for your own folders.", name(&auto.from)));
    }
    if auto.verb != Verb::Copy && ["USERPROFILE", "PUBLIC"].iter().any(|n| std::env::var(n).is_ok_and(|v| same_name(&auto.from, &wide(&v)))) {
        return Some(format!("{} holds all your folders, and Windows needs them there. Choose one of the folders in it.", name(&auto.from)));
    }
    let rules = speed_change::Rules::of_this_pc();
    if auto.verb != Verb::Copy && rules.allow(&join(&auto.from, &wide("x"))).is_err() || auto.verb != Verb::Bin && (is_theirs(&auto.into) || rules.allow(&join(&auto.into, &wide("x"))).is_err()) {
        return Some("Windows and apps need that folder just as it is. This only works for your own folders.".into());
    }
    if auto.verb == Verb::Bin {
        if auto.has_no_choice() {
            return Some("Say which files should go, such as \u{201c}older than 30 days\u{201d} or \u{201c}zips\u{201d}. Everything is too much to delete by itself.".into());
        }
        if !has_bin(&auto.from) {
            return Some("That drive has no recycle bin, and nothing is ever deleted for good by itself.".into());
        }
        return None;
    }
    if same_name(&auto.from, &auto.into) {
        return Some("They are in that folder already. Say where they should go.".into());
    }
    if fs::metadata(crate::elsewhere::real_path(&auto.into)).is_ok_and(|m| !m.is_dir()) {
        return Some(format!("{} is a file and not a folder.", name(&auto.into)));
    }
    if others.contains(&auto) {
        return Some("You have this automation already.".into());
    }
    circle(auto, others).map(|o| format!("It would go round in circles with another one: \u{201c}{}\u{201d}.", o.say(true)))
}

// ---------- Doing it ----------

/// What is known about one of them while the app is open.
#[derive(Default)]
struct State {
    /// How much had changed on the drives when it was looked through last.
    age: Option<u64>,
    /// Not before this. A big folder is not looked through all the time.
    rest: Option<Instant>,
    /// At this time it is looked through again, whether anything changed or not.
    again: Option<Instant>,
    /// What stood in the way the last time.
    trouble: String,
}

struct Look {
    id: u32,
    auto: Auto,
    age: u64,
    found: Found,
    took: Duration,
}

#[derive(Default)]
pub struct Autos {
    lock: Option<fs::File>,
    asked: Option<Instant>,
    states: HashMap<u32, State>,
    tried: HashMap<Path, (Instant, u64)>,
    looking: bool,
    looked: Arc<Mutex<Option<Look>>>,
    waking: Arc<Mutex<Option<Instant>>>,
    /// What somebody pressed for, as soon as the files for it are found.
    once: Arc<Mutex<Option<(Job, bool)>>>,
}

impl Autos {
    /// Whether this is the window that does them.
    fn is_ours(&mut self) -> bool {
        if self.lock.is_none() && self.asked.is_none_or(|a| a.elapsed() >= NAP) {
            self.asked = Some(Instant::now());
            self.lock = crate::kept::place(LOCK).and_then(|at| fs::File::options().write(true).create(true).truncate(false).share_mode(0).open(at).ok());
        }
        self.lock.is_some()
    }

    pub fn trouble(&self, id: u32) -> &str {
        self.states.get(&id).map_or("", |s| &s.trouble)
    }

    /// Looks at this one again soon, as if nothing had been tried.
    pub fn forget(&mut self, id: u32) {
        self.states.remove(&id);
    }
}

/// The folder where it is now. A drive may have another letter than the last time, or not be there.
pub fn whereis(path: &Path, serial: u32, drives: &[Drive]) -> Option<Path> {
    if path.is_empty() {
        return Some(Path::new());
    }
    let drive = drives.iter().find(|d| if serial == 0 { path.first() == Some(&(d.letter as u16)) } else { d.serial == serial })?;
    Some([&[drive.letter as u16], &path[1..]].concat())
}

pub fn serial_of(path: &Path, drives: &[Drive]) -> u32 {
    drives.iter().find(|d| path.first() == Some(&(d.letter as u16))).map_or(0, |d| d.serial)
}

impl Files {
    /// Where automations and tidy folders put things.
    pub fn goals(&self) -> Vec<Path> {
        let rules = &self.tidying.rules;
        let tidy = rules.tidy.iter().flat_map(|t| tidy::GROUPS.iter().map(|g| join(&t.at, &wide(g.0))));
        rules.autos.iter().map(|r| r.auto.into.clone()).filter(|p| !p.is_empty()).chain(tidy).collect()
    }

    pub fn leave(&self) -> Leave {
        let open = self.tabs.iter().flat_map(|t| &t.panes).filter_map(|p| p.folder()).collect();
        let tried = self.autos.tried.iter().filter(|t| t.1.0.elapsed() < AGAIN).map(|t| (t.0.clone(), t.1.1)).collect();
        Leave { goals: self.goals(), alone: self.tidying.rules.alone.iter().cloned().collect(), tried, open, at_once: false }
    }

    /// Rings once more after a while, unless it rings earlier anyway.
    fn nap(&self, time: Duration) {
        let at = Instant::now() + time;
        let mut next = self.autos.waking.lock().unwrap();
        if next.is_some_and(|n| n <= at && n > Instant::now()) {
            return;
        }
        *next = Some(at);
        let bell = self.window.bell();
        std::thread::spawn(move || {
            std::thread::sleep(time);
            bell.ring();
        });
    }

    /// Does it right now and only this once. `id` is its number if it is one that runs, or 0.
    pub fn do_once(&mut self, id: u32, auto: Auto) {
        let (shelf, once, bell) = (self.shelf.clone(), self.autos.once.clone(), self.window.bell());
        let leave = Leave { at_once: true, open: Vec::new(), tried: HashMap::new(), ..self.leave() };
        std::thread::spawn(move || {
            let found = find(&shelf.index.read().unwrap(), &auto, &leave, now(), (usize::MAX, u64::MAX), &born);
            let any = !found.what.is_empty();
            *once.lock().unwrap() = Some((Job::Flow { way: flow_of(auto.verb), what: found.what, who: id, by_itself: false }, any));
            bell.ring();
        });
    }

    /// Does the next thing an automation has to do. This is asked very often, so mostly it does nothing.
    pub fn run_autos(&mut self) {
        let once = self.autos.once.lock().unwrap().take();
        match once {
            Some((job, true)) => self.order(job),
            Some(_) => self.tell("There is nothing to do right now."),
            None => {}
        }
        let look = self.autos.looked.lock().unwrap().take();
        if look.is_some() {
            self.autos.looking = false;
        }
        if self.guest || !self.tidying.rules.autos.iter().any(|r| r.on) || !self.autos.is_ours() {
            return;
        }
        if !self.is_calm() || self.shelf.is_counting() || self.shelf.is_opening() || self.shelf.is_checking() {
            // What was found is found again.
            if let Some(look) = look {
                self.autos.states.entry(look.id).or_default().age = None;
            }
            return self.nap(Duration::from_secs(5));
        }
        if let Some(look) = look
            && self.take_look(look)
        {
            return;
        }
        if self.autos.looking {
            return;
        }
        self.autos.tried.retain(|_, t| t.0.elapsed() < AGAIN);
        let (age, time, drives) = (self.shelf.index.read().unwrap().changes(), now(), self.shelf.drives());
        let mut next: Option<(u32, Auto)> = None;
        // When it is worth looking again, if nothing rings before that.
        let mut naps: Option<Duration> = None;
        for r in self.tidying.rules.autos.iter().filter(|r| r.on) {
            let state = self.autos.states.entry(r.id).or_default();
            let mut nap = |time: Duration| naps = Some(naps.map_or(time, |n| n.min(time)));
            if r.auto.when != When::Comes {
                nap(NAP);
            }
            if let Some(at) = state.again {
                nap(at.saturating_duration_since(Instant::now()));
            }
            let (Some(from), Some(into)) = (whereis(&r.auto.from, r.drives.0, &drives), whereis(&r.auto.into, r.drives.1, &drives)) else { continue };
            let rests = state.rest.is_some_and(|t| Instant::now() < t);
            let wants = state.age != Some(age) || state.again.is_some_and(|t| Instant::now() >= t);
            if let Some(at) = state.rest.filter(|_| rests && wants) {
                nap(at.saturating_duration_since(Instant::now()));
            }
            if next.is_none() && !rests && if r.auto.when == When::Comes { wants } else { is_due(r.auto.when, r.last, time) } {
                next = Some((r.id, Auto { from, into, ..r.auto.clone() }));
            }
        }
        if let Some((id, auto)) = next {
            self.autos.looking = true;
            let (shelf, leave, looked, bell) = (self.shelf.clone(), self.leave(), self.autos.looked.clone(), self.window.bell());
            std::thread::spawn(move || {
                let since = Instant::now();
                let (age, found) = {
                    let index = shelf.index.read().unwrap();
                    (index.changes(), find(&index, &auto, &leave, time, BATCH, &born))
                };
                *looked.lock().unwrap() = Some(Look { id, auto, age, found, took: since.elapsed() });
                bell.ring();
            });
        }
        if let Some(time) = naps {
            self.nap(time.clamp(Duration::from_millis(200), NAP));
        }
    }

    /// Something was looked through. Gives whether there is something to do now.
    fn take_look(&mut self, look: Look) -> bool {
        let Some(at) = self.tidying.rules.autos.iter().position(|r| r.id == look.id && r.on) else { return false };
        let state = self.autos.states.entry(look.id).or_default();
        state.rest = Some(Instant::now() + (look.took * 100).max(Duration::from_secs(2)));
        let later = |time: Duration| Some(Instant::now() + time);
        state.again = if look.found.waits { later(Duration::from_nanos(SETTLED * 100 + 500_000_000)) } else if look.auto.older.is_some() { later(Duration::from_secs(3600)) } else { None };
        if look.found.what.is_empty() {
            state.age = Some(look.age);
            if !look.found.waits && self.autos.tried.is_empty() {
                state.trouble.clear();
            }
            // Those that run at a time have had their turn. What is open now waits for the next one.
            if look.auto.when != When::Comes {
                self.tidying.rules.autos[at].last = now();
                self.tidying.keep();
            }
            return false;
        }
        // There may be more than that, so it is looked through again when this is done.
        (state.age, state.rest) = (None, None);
        self.order_quietly(Job::Flow { way: flow_of(look.auto.verb), what: look.found.what, who: look.id, by_itself: true });
        true
    }

    /// One of them did something. Gives whether anybody has to hear of it.
    pub fn flowed(&mut self, job: &Job, done: &Done) -> bool {
        let Job::Flow { way, what, who, by_itself: true } = job else { return true };
        {
            // Those that are gone need no rest.
            let index = self.shelf.index.read().unwrap();
            self.autos.tried.extend(what.iter().filter_map(|w| Some((w.0.clone(), (Instant::now(), index.get(index.lookup(&w.0)?).time)))));
        }
        let many = count(*way, done);
        let state = self.autos.states.entry(*who).or_default();
        // What is gone again or still open is nothing to worry about.
        let bad = done.troubles.iter().filter(|t| !matches!(t.why, Why::NotHere | Why::Changed)).collect::<Vec<_>>();
        state.trouble = match bad[..] {
            [] => String::new(),
            [one] => format!("{} waits: {}.", place_name(&one.path), reason(one.why)),
            [one, ..] => format!("{} wait. The first is {}: {}.", say::many(bad.len(), "thing"), place_name(&one.path), reason(one.why)),
        };
        if !bad.is_empty() {
            state.again = Some(Instant::now() + AGAIN);
        }
        let Some(run) = self.tidying.rules.autos.iter_mut().find(|r| r.id == *who) else { return many > 0 };
        if done.stopped {
            // Whoever stops it does not want it to begin again a moment later.
            run.on = false;
            run.count += many as u64;
            self.tidying.keep();
            return true;
        }
        if many > 0 {
            run.count += many as u64;
            run.did = now();
            self.tidying.keep();
        }
        many > 0
    }

    /// What was taken back stays there. Otherwise it would go again a moment later.
    pub fn leave_what_came_back(&mut self, done: &Done) {
        let rules = &mut self.tidying.rules;
        let before = rules.alone.len();
        for step in &done.steps {
            if let Step::Moved { to, .. } | Step::Copied { to } = step
                && rules.autos.iter().any(|r| r.auto.verb != Verb::Copy && is_in(to, &r.auto.from))
                && !rules.alone.contains(to)
            {
                rules.alone.push(to.clone());
            }
        }
        if rules.alone.len() != before {
            self.tidying.keep();
        }
    }
}

/// How many files and folders something really happened to.
pub fn count(way: Flow, done: &Done) -> usize {
    done.replaced.len() + done.steps.iter().filter(|s| match way {
        Flow::Move => matches!(s, Step::Moved { .. }),
        Flow::Copy => matches!(s, Step::Copied { .. }),
        Flow::Bin => matches!(s, Step::Binned { .. }),
    }).count()
}

/// Takes away what is not there any more, so that another one with the same name is not left alone by mistake.
pub fn prune(rules: &mut Rules, index: &Index) -> bool {
    let before = rules.alone.len();
    rules.alone.retain(|p| index.lookup(p).is_some() || parent(p).is_none_or(|up| index.lookup(up).is_none()));
    rules.alone.len() != before
}

impl Running {
    /// A new one, with a number nobody else has.
    pub fn new(auto: Auto, drives: &[Drive], others: &[Running]) -> Running {
        let mut id = (now() / 1000) as u32 | 1;
        while others.iter().any(|o| o.id == id) {
            id = id.wrapping_add(1);
        }
        // With a time of day, today's is not caught up with. "Every hour" begins now.
        let last = if matches!(auto.when, When::At { .. }) { now() } else { 0 };
        let drives = (serial_of(&auto.from, drives), if auto.into.is_empty() { 0 } else { serial_of(&auto.into, drives) });
        Running { id, on: true, last, did: 0, count: 0, drives, auto }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sentence::{Nobody, hear, Spot};
    use speed_base::index::{Listing, TOP};

    const NOW: u64 = 400_000 * DAY / 3;

    fn auto(text: &str) -> Auto {
        let heard = hear(text, &Nobody);
        assert!(heard.odd.is_empty() && heard.verb.is_some(), "{text}: {:?}", heard.odd);
        let is = |spot: Spot| if let Spot::Is(p) = spot { p } else { Path::new() };
        Auto { from: is(heard.from), into: is(heard.into), ..heard.auto }
    }

    /// In: a.jpg, B.PDF, a fresh one, an empty one, a hidden one, one that loads, a folder Trip with one photo, a folder
    /// that loads, and a folder Goal. Out: an older a.jpg, and the same b.pdf.
    fn pc() -> Index {
        let mut index = Index::new(&["C:"]);
        let top = index.inside(TOP).next().unwrap();
        let old = NOW - 40 * DAY;
        let mut put = |at: Id, all: &[(&str, u64, u64, u16)]| {
            let mut listing = Listing::default();
            all.iter().for_each(|a| listing.push(&wide(a.0), a.1, a.2, a.3));
            index.add(at, &listing).unwrap().start
        };
        let first = put(top, &[("In", 0, old, FOLDER), ("Out", 0, old, FOLDER)]);
        let inside = put(first, &[("a.jpg", 5, old, 0), ("B.PDF", 6, old, 0), ("fresh.jpg", 7, NOW - SECOND, 0), ("empty.jpg", 0, old, 0), ("hidden.jpg", 8, old, HIDDEN), ("film.mp4.part", 9, old, 0), ("Trip", 0, old, FOLDER), ("Loads", 0, old, FOLDER), ("Goal", 0, old, FOLDER), ("Empty", 0, old, FOLDER)]);
        put(first + 1, &[("a.jpg", 5, old - DAY, 0), ("b.pdf", 6, old + SECOND, 0)]);
        put(inside + 6, &[("1.jpg", 10, old, 0)]);
        put(inside + 7, &[("x.zip.crdownload", 11, old, 0)]);
        put(inside + 8, &[("mine.jpg", 12, old, 0)]);
        index.add_up();
        index
    }

    fn goes(text: &str, leave: &Leave) -> (Vec<String>, bool) {
        let found = find(&pc(), &auto(text), leave, NOW, (100, 1000), &|_| 0);
        let mut all: Vec<String> = found.what.iter().map(|w| format!("{} > {}", text_after(&w.0, 6), text_after(&w.1, 3))).collect();
        all.sort();
        assert_eq!(all.len(), found.many);
        (all, found.waits)
    }

    fn text_after(path: &Path, n: usize) -> String {
        text(path.get(n..).unwrap_or_default())
    }

    #[test]
    fn it_finds_what_was_said() {
        let leave = Leave { goals: vec![wide(r"C:\In\Goal")], ..Leave::default() };
        let is = |text: &str, all: &[&str], waits: bool| assert_eq!(goes(text, &leave), (all.iter().map(|a| a.to_string()).collect(), waits), "{text}");
        is(r#"move photos from "C:\In" to "C:\Out""#, &[r"a.jpg > Out\a.jpg"], true);
        is(r#"move photos from "C:\In" to "C:\Out" including subfolders"#, &[r"Trip\1.jpg > Out\1.jpg", r"a.jpg > Out\a.jpg"], true);
        is(r#"move everything from "C:\In" to "C:\Out""#, &[r"B.PDF > Out\B.PDF", r"Trip > Out\Trip", r"a.jpg > Out\a.jpg"], true);
        // Only what is newer or not there. A copy may also be made of what another one put there, and of empty files.
        is(r#"copy everything from "C:\In" to "C:\Out""#, &[r"Goal\mine.jpg > Out\Goal\mine.jpg", r"Trip\1.jpg > Out\Trip\1.jpg", r"a.jpg > Out\a.jpg", r"empty.jpg > Out\empty.jpg"], true);
        is(r#"copy everything from "C:\In" to "C:\In\Goal" without subfolders"#, &[r"B.PDF > In\Goal\B.PDF", r"a.jpg > In\Goal\a.jpg", r"empty.jpg > In\Goal\empty.jpg"], true);
        is(r#"delete pdfs older than 30 days from "C:\In""#, &["B.PDF > "], false);
        is(r#"delete pdfs older than 50 days from "C:\In""#, &[], false);
        is(r#"move photos from "C:\Nowhere" to "C:\Out""#, &[], false);
        let left = Leave { alone: [wide(r"C:\In\a.jpg")].into(), tried: [(wide(r"C:\In\B.PDF"), NOW - 40 * DAY), (wide(r"C:\In\Trip\1.jpg"), 5)].into(), open: vec![wide(r"C:\In\Trip")], ..leave.clone() };
        assert_eq!(goes(r#"move everything from "C:\In" to "C:\Out""#, &left), (Vec::new(), true));
        // A file that came to this drive just now is not old, whatever its date says.
        assert_eq!(find(&pc(), &auto(r#"delete pdfs older than 30 days from "C:\In""#), &leave, NOW, (100, 1000), &|_| NOW - DAY).many, 0);
        // More than a batch is counted, but not taken.
        let found = find(&pc(), &auto(r#"move everything from "C:\In" to "C:\Out""#), &leave, NOW, (1, 1000), &|_| 0);
        assert_eq!((found.what.len(), found.many, found.size), (1, 3, 21));
    }

    #[test]
    fn circles_are_found() {
        let a = auto(r#"move photos from "C:\A" to "C:\B""#);
        let round = |new: &str, others: &[&Auto]| circle(&auto(new), others).cloned();
        assert_eq!(round(r#"move photos from "C:\B" to "C:\A""#, &[&a]), Some(a.clone()));
        assert_eq!(round(r#"move videos from "C:\B" to "C:\A""#, &[&a]), None);
        assert_eq!(round(r#"move photos from "C:\B" to "C:\C""#, &[&a]), None);
        let b = auto(r#"copy everything from "C:\B" to "C:\C""#);
        assert_eq!(round(r#"move files from "C:\C" to "C:\A""#, &[&a, &b]), Some(b.clone()));
        assert_eq!(round(r#"copy everything from "C:\C" to "C:\B\Sub""#, &[&b]), Some(b));
        // Two others that go round between themselves do not keep this one from being looked at.
        let (c, d) = (auto(r#"move files from "C:\X" to "C:\Y""#), auto(r#"move files from "C:\Y" to "C:\X""#));
        assert_eq!(round(r#"move files from "C:\Z" to "C:\X""#, &[&c, &d]), None);
    }

    #[test]
    fn it_runs_when_it_should() {
        assert_eq!([(1601, 1, 1), (2026, 12, 28), (2024, 2, 29), (2027, 1, 3)].map(|d| weekday(d.0, d.1, d.2)), [0, 0, 3, 6]);
        let at = |d: u16, h: u16, m: u16| from_local([2026, 12, d, h, m, 0]);
        // The 28th is a Monday.
        assert_eq!(last_due(ALL_DAYS, 18, 0, at(28, 17, 59)), at(27, 18, 0));
        assert_eq!(last_due(ALL_DAYS, 18, 0, at(28, 18, 0)), at(28, 18, 0));
        assert_eq!(last_due(0b001_0000, 6, 30, at(28, 12, 0)), at(25, 6, 30));
        assert_eq!(last_due(1, 13, 0, at(28, 12, 0)), at(21, 13, 0));
        let friday = When::At { days: 0b001_0000, hour: 6, minute: 30 };
        assert!(is_due(friday, at(25, 6, 0), at(28, 12, 0)) && !is_due(friday, at(25, 7, 0), at(28, 12, 0)));
        assert!(is_due(When::Every(60), at(28, 12, 0), at(28, 13, 0)) && !is_due(When::Every(60), at(28, 12, 1), at(28, 13, 0)));
        // A clock that was put back does not stop it for ever.
        assert!(is_due(When::Every(60), at(28, 12, 0), at(27, 13, 0)));
    }

    #[test]
    fn a_drive_is_known_by_its_number() {
        let drive = |letter, serial| Drive { letter, label: String::new(), kind: speed_base::windows::DriveKind::Removable, system: String::new(), total: 0, free: 0, serial, can_leave: true };
        let drives = [drive('E', 5), drive('F', 9)];
        assert_eq!(whereis(&wide(r"E:\x"), 9, &drives), Some(wide(r"F:\x")));
        assert_eq!(whereis(&wide(r"E:\x"), 7, &drives), None);
        assert_eq!(whereis(&wide("E:"), 0, &drives), Some(wide("E:")));
        assert_eq!(serial_of(&wide(r"F:\y"), &drives), 9);
    }
}
