//! The pages about automations: all of them, one of them, and where a new one is written in plain English. What was
//! understood is said back while it is typed, with the files it is about right now, so nobody has to guess.

use crate::auto::{Found, Leave, can_start_from, find, serial_of, whereis, why_not};
use crate::field::Field;
use crate::hands::{Do, place_name, text};
use crate::page::is_vault_name;
use crate::rules::Running;
use crate::sentence::{Auto, Folders, Heard, Mark, Spot, Verb, When, hear};
use speed_base::shelf::Shelf;
use crate::talk::{Dialog, Part, Sheet, Talk};
use crate::{Act, Files, say};
use speed_base::index::{BURIED, FOLDER, GONE, HIDDEN, Index, LINK, QUIET, TOP};
use speed_base::windows::{Known, known_folder, local, now};
use speed_change::{Path, has_bin, join, name_of, parent, same_name};
use speed_window::wide;
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const AUTOMATIONS: &str = "Automations";
pub const AUTOMATE: &str = "Automate this folder";

// ---------- The folders of this PC ----------

type Names = HashMap<String, Vec<Path>>;

/// So many folders are known by their name, and so many with the same one.
const MOST: usize = 200_000;
const SAME: usize = 6;
const DEEP: usize = 8;

/// All folders of the person by their names in small letters. Those that are not deep in others come first.
fn names(index: &Index, home: Option<Path>) -> Names {
    let mut names = Names::new();
    let home = home.and_then(|h| Some((index.lookup(&h)?, h)));
    let mut line: VecDeque<(_, Path, usize)> = home.iter().map(|h| (h.0, h.1.clone(), 0)).collect();
    line.extend(index.inside(TOP).map(|id| (id, crate::page::path(index, id), 0)));
    let mut many = 0;
    while let Some((at, path, deep)) = line.pop_front() {
        for id in index.inside(at) {
            let e = index.get(id);
            if !e.is(FOLDER) || e.is(HIDDEN | LINK | BURIED | QUIET | GONE) || home.as_ref().is_some_and(|h| h.0 == id) || is_vault_name(index.name(id)) {
                continue;
            }
            let mut name = Vec::new();
            speed_base::names::wide(index.name(id), &mut name);
            let own = join(&path, &name);
            let same = names.entry(text(&name).to_lowercase()).or_default();
            if same.len() < SAME {
                same.push(own.clone());
            }
            many += 1;
            if many >= MOST {
                return names;
            }
            if deep < DEEP {
                line.push_back((id, own, deep + 1));
            }
        }
    }
    names
}

struct Pc<'a> {
    files: &'a Files,
    names: Option<&'a Names>,
    here: Option<&'a Path>,
}

impl Folders for Pc<'_> {
    fn known(&self, name: &str) -> Option<Path> {
        let name = name.strip_prefix("my ").unwrap_or(name);
        known_folder(match name {
            "downloads" | "download" => Known::Downloads,
            "documents" | "document" => Known::Documents,
            "desktop" => Known::Desktop,
            "pictures" | "picture" => Known::Pictures,
            "music" => Known::Music,
            "videos" | "video" => Known::Videos,
            _ => return None,
        })
    }

    fn named(&self, name: &str) -> Vec<Path> {
        self.names.and_then(|n| n.get(name)).cloned().unwrap_or_default()
    }

    fn is_there(&self, path: &Path) -> bool {
        is_folder(self.files, path)
    }

    fn here(&self) -> Option<Path> {
        self.here.cloned()
    }

    fn drive(&self, name: &str) -> Option<Path> {
        let drives = self.files.shelf.drives();
        let path = |letter: char| vec![letter as u16, 58];
        if let Some(d) = drives.iter().find(|d| !d.label.is_empty() && d.label.to_lowercase() == name) {
            return Some(path(d.letter));
        }
        if !matches!(name, "usb" | "stick" | "usb stick" | "flash" | "usb flash" | "pendrive" | "pen" | "memory stick" | "memory card" | "sd card" | "card") {
            return None;
        }
        let mut out = drives.iter().filter(|d| d.can_leave);
        out.next().filter(|_| out.next().is_none()).map(|d| path(d.letter))
    }
}

fn is_folder(files: &Files, path: &Path) -> bool {
    let index = files.shelf.index.read().unwrap();
    index.lookup(path).is_some_and(|id| index.get(id).is(FOLDER))
}

/// The name of a folder, or "drive D".
fn called(path: &Path) -> String {
    if path.len() < 3 { format!("drive {}", text(path).trim_end_matches(':')) } else { place_name(path) }
}

// ---------- Writing one ----------

/// A folder the person chose, for as long as the sentence says the same about it.
type Choice = Option<(Spot, Path)>;

/// What was understood, until something changes.
struct Read {
    key: (Vec<u16>, Option<Verb>, Choice, Choice, bool),
    heard: Heard,
    from: Option<Path>,
    into: Option<Path>,
    auto: Option<Auto>,
    why: Option<String>,
}

/// What it is about right now, looked up in the background.
struct Preview {
    auto: Auto,
    since: Instant,
    age: u64,
    running: bool,
    slot: Arc<Mutex<Option<Found>>>,
    last: Option<Found>,
}

#[derive(Default)]
struct Written {
    field: Field,
    /// The number of the one that gets changed.
    changes: Option<u32>,
    verb: Option<Verb>,
    from: Choice,
    into: Choice,
    /// What is there already stays.
    leaves: bool,
    here: Option<Path>,
}

enum Page {
    All,
    One(u32),
    Write(Written),
}

struct Automate {
    page: Page,
    names: Arc<Mutex<Option<Arc<Names>>>>,
    asked: bool,
    /// A folder from Windows' own window, and whether it is the one things come from.
    picked: Arc<Mutex<Option<(bool, Path)>>>,
    read: RefCell<Option<Read>>,
    preview: RefCell<Option<Preview>>,
}

const VERBS: usize = 10;
const FROM: usize = 20;
const INTO: usize = 40;
const LEAVES: usize = 60;
const EXAMPLES: usize = 70;
pub const ONCE: usize = 100;
pub const RUN: usize = 101;
pub const BACK: usize = 102;
pub const NEW: usize = 103;
pub const STOP_ALL: usize = 104;
pub const START: usize = 105;
pub const STOP: usize = 109;
pub const NOW: usize = 106;
pub const CHANGE: usize = 107;
pub const DELETE: usize = 108;
const AUTOS: usize = 1000;
const TIDY: usize = 2000;
const STICKS: usize = 3000;
/// The buttons at the end of the lines: start this one, stop this one.
pub const STARTS: usize = 4000;
pub const STOPS: usize = 5000;
/// So many can be left as they are. It is a list of names, and should stay a short one.
const LEFT: usize = 2000;

fn act(text: &str, n: usize) -> (String, Act) {
    (text.to_string(), Act::Do(Do::Tick(n)))
}

fn close(text: &str) -> (String, Act) {
    (text.to_string(), Act::Do(Do::Hide))
}

fn upper(text: &str) -> String {
    let mut letters = text.chars();
    letters.next().map(|c| c.to_uppercase().collect::<String>() + letters.as_str()).unwrap_or_default()
}

/// What it does, without when.
fn does(auto: &Auto) -> String {
    let all = auto.say(true);
    all.strip_suffix(&auto.say_when()).unwrap_or(&all).trim_end().to_string()
}

fn quoted(all: &[String]) -> String {
    let all: Vec<String> = all.iter().map(|w| format!("\u{201c}{}\u{201d}", say::cut(w, 40))).collect();
    match &all[..] {
        [] => String::new(),
        [one] => one.clone(),
        [most @ .., last] => format!("{} and {last}", most.join(", ")),
    }
}

/// What to say about words that nobody understood.
fn not_known(odd: &[String]) -> String {
    let is = |all: &[&str]| odd.iter().any(|w| all.contains(&&w.to_lowercase()[..]));
    let (means, it) = if odd.len() == 1 { ("means", "it") } else { ("mean", "them") };
    // Everybody has another idea of these.
    let hint = if is(&["big", "large", "huge", "heavy"]) {
        "Say how big, for example \u{201c}over 100 MB\u{201d}.".to_string()
    } else if is(&["small", "tiny", "little"]) {
        "Say how small, for example \u{201c}under 1 MB\u{201d}.".into()
    } else if is(&["old", "ancient"]) {
        "Say how old, for example \u{201c}older than 30 days\u{201d}.".into()
    } else {
        format!("Leave {it} out, or say it another way.")
    };
    format!("Speed Files does not know what {} {means} here. {hint}", quoted(odd))
}

/// The same for a folder, or for all of the PC with another drive for copies.
fn examples(here: Option<&Path>, other: Option<char>) -> Vec<String> {
    if let Some(here) = here {
        let mut all = vec!["Move photos from this folder to Pictures".to_string(), "Copy everything from this folder to Documents every day at 18:00".into(), "Delete zips older than 30 days from this folder".into()];
        // Nothing goes from a folder to itself.
        let same = |known: Known| known_folder(known).is_some_and(|k| same_name(&k, here));
        if same(Known::Pictures) {
            all[0] = "Move videos from this folder to Videos".into();
        }
        if same(Known::Documents) {
            all[1] = "Copy everything from this folder to Desktop every day at 18:00".into();
        }
        return all;
    }
    let mut all = vec!["Move photos from Downloads to Pictures".to_string(), "Move pdfs with \"invoice\" in the name from Downloads to Documents".into(), "Delete zips older than 30 days from Downloads".into()];
    let goal = other.map_or("Desktop".into(), |d| format!("drive {d}"));
    all.push(format!("Copy everything from Documents to {goal} every Friday at 18:00"));
    all
}

/// How often it did something, and when the last time was.
fn so_far(run: &Running) -> String {
    let when = say::when(run.did, local(now()));
    if run.count == 0 || when.is_empty() { "Nothing yet.".into() } else { format!("{} so far, last {when}.", say::many(run.count as usize, "thing")) }
}

impl Written {
    /// Sentences to begin with. All of them can run as they are.
    fn examples(&self, files: &Files) -> Vec<String> {
        let windows = std::env::var("SystemDrive").unwrap_or_default();
        let other = files.shelf.drives().into_iter().find(|d| !windows.starts_with(d.letter) && matches!(d.kind, speed_base::windows::DriveKind::Fixed | speed_base::windows::DriveKind::Removable));
        examples(self.here.as_ref(), other.map(|d| d.letter))
    }

    fn of(run: &Running) -> Written {
        // The short way to say it, if it can only mean the same. The folders are known already.
        let short = run.auto.say(true);
        let heard = hear(&short, &crate::sentence::Nobody);
        let same = heard.odd.is_empty() && heard.verb == Some(run.auto.verb) && Auto { from: run.auto.from.clone(), into: run.auto.into.clone(), ..heard.auto } == run.auto;
        let known = heard.from != Spot::Unsaid && (heard.into != Spot::Unsaid) != (run.auto.verb == Verb::Bin);
        let mut written = Written { changes: Some(run.id), ..Written::default() };
        written.field.put(&wide(&if same && known { short } else { run.auto.say(false) }));
        written
    }

    fn read(&self, files: &Files, names: Option<Arc<Names>>) -> Read {
        let key = (self.field.text().to_vec(), self.verb, self.from.clone(), self.into.clone(), names.is_some());
        let pc = Pc { files, names: names.as_deref(), here: self.here.as_ref() };
        let said = text(self.field.text());
        let mut heard = hear(&said, &pc);
        if let (None, Some(verb)) = (heard.verb, self.verb) {
            // The rest depends on it, so it is as if it had been typed.
            let word = match verb { Verb::Move => "move", Verb::Copy => "copy", Verb::Bin => "delete" };
            heard = hear(&format!("{word} {said}"), &pc);
            // Only what was really typed gets a colour.
            let more = word.len() + 1;
            heard.marks = heard.marks.into_iter().filter(|m| m.0.start >= more).map(|(at, mark)| (at.start - more..at.end - more, mark)).collect();
        }
        let choose = |spot: &Spot, own: &Choice| match (own, spot) {
            (Some((then, path)), _) if then == spot => Some(path.clone()),
            (_, Spot::Is(path)) => Some(path.clone()),
            _ => None,
        };
        let from = choose(&heard.from, &self.from);
        let bins = heard.verb == Some(Verb::Bin);
        let into = if bins { Some(Path::new()) } else { choose(&heard.into, &self.into) };
        let auto = match (&from, &into, heard.verb) {
            (Some(from), Some(into), Some(verb)) if heard.odd.is_empty() => Some(Auto { verb, from: from.clone(), into: into.clone(), ..heard.auto.clone() }),
            _ => None,
        };
        let others: Vec<&Auto> = files.tidying.rules.autos.iter().filter(|r| Some(r.id) != self.changes).map(|r| &r.auto).collect();
        let why = auto.as_ref().and_then(|a| if bins && heard.into != Spot::Unsaid { Some("What is deleted goes to the recycle bin. Leave out the other folder, or say \u{201c}move\u{201d}.".into()) } else { why_not(files, a, &others) });
        Read { key, heard, from, into, auto, why }
    }
}

impl Automate {
    fn new(page: Page) -> Automate {
        Automate { page, names: Arc::default(), asked: false, picked: Arc::default(), read: RefCell::default(), preview: RefCell::default() }
    }

    /// Begins to write. The folders of this PC are read by their names meanwhile, which takes a moment.
    fn write(&mut self, written: Written, files: &Files) {
        (self.page, *self.read.borrow_mut(), *self.preview.borrow_mut()) = (Page::Write(written), None, None);
        if !std::mem::replace(&mut self.asked, true) {
            let (shelf, names, bell) = (files.shelf.clone(), self.names.clone(), files.window.bell());
            std::thread::spawn(move || {
                let home = std::env::var("USERPROFILE").ok().map(|h| wide(&h));
                let all = self::names(&shelf.index.read().unwrap(), home);
                *names.lock().unwrap() = Some(Arc::new(all));
                bell.ring();
            });
        }
    }

    /// Begins with an automation as it is, with the folders it has.
    fn change(&mut self, run: &Running, files: &Files) {
        let mut written = Written::of(run);
        let read = written.read(files, None);
        let drives = files.shelf.drives();
        let own = |path: &Path, serial: u32| whereis(path, serial, &drives).unwrap_or(path.clone());
        written.from = Some((read.heard.from, own(&run.auto.from, run.drives.0)));
        if run.auto.verb != Verb::Bin {
            written.into = Some((read.heard.into, own(&run.auto.into, run.drives.1)));
        }
        self.write(written, files);
    }

    fn understand(&self, written: &Written, files: &Files) {
        let names = self.names.lock().unwrap().clone();
        let mut read = self.read.borrow_mut();
        let is_same = |r: &Read| r.key.0 == written.field.text() && r.key.1 == written.verb && r.key.2 == written.from && r.key.3 == written.into && r.key.4 == names.is_some();
        if !read.as_ref().is_some_and(is_same) {
            *read = Some(written.read(files, names));
        }
    }

    /// What it would do now. Nothing as long as nobody knows.
    fn look(&self, auto: &Auto, files: &Files) -> Option<Found> {
        let mut now_ = self.preview.borrow_mut();
        let age = files.shelf.index.read().unwrap().changes();
        if now_.as_ref().is_none_or(|p| p.auto != *auto) {
            *now_ = Some(Preview { auto: auto.clone(), since: Instant::now(), age: age.wrapping_sub(1), running: false, slot: Arc::default(), last: None });
        }
        let p = now_.as_mut()?;
        if let Some(found) = p.slot.lock().unwrap().take() {
            (p.last, p.running) = (Some(found), false);
        }
        if !p.running && p.age != age && (p.last.is_none() || p.since.elapsed() > Duration::from_secs(3)) {
            (p.running, p.age, p.since) = (true, age, Instant::now());
            let (shelf, slot, bell, auto): (Arc<Shelf>, _, _, _) = (files.shelf.clone(), p.slot.clone(), files.window.bell(), auto.clone());
            let leave = Leave { at_once: true, open: Vec::new(), ..files.leave() };
            std::thread::spawn(move || {
                let found = find(&shelf.index.read().unwrap(), &auto, &leave, now(), (LEFT, u64::MAX), &crate::auto::born);
                *slot.lock().unwrap() = Some(found);
                bell.ring();
            });
        }
        p.last.clone()
    }

    fn written_sheet(&self, written: &Written, files: &Files) -> Sheet {
        self.understand(written, files);
        let read = self.read.borrow();
        let Some(read) = read.as_ref() else { return Sheet { which: 31, title: String::new(), parts: Vec::new(), buttons: vec![close("Close")] } };
        let examples = written.examples(files);
        // The last word may only be half typed, so it is not wrong yet.
        let end = written.field.text().len();
        let marks = read.heard.marks.iter().filter(|(at, mark)| *mark != Mark::Odd || at.end < end).cloned().collect();
        let mut parts = vec![Part::Typing { n: 0, called: "Say it in your own words", field: written.field.clone(), ghost: examples[0].clone(), marks }];
        let first = if written.changes.is_some() || has_any(files) { act("Back", BACK) } else { close("Cancel") };
        let mut buttons = vec![first];
        let title = if written.changes.is_some() { "Change this automation" } else { "What should happen by itself?" };
        if written.field.is_blank() {
            parts.push(Part::Head("For example".into()));
            parts.extend(examples.into_iter().enumerate().map(|(n, e)| Part::line(e, "", "", EXAMPLES + n)));
            parts.push(Part::Soft("Say what to move, copy or delete, from which folder, and to which. You can add which files, how old or how big, and when. Before anything starts, you see what was understood.".into()));
            return Sheet { which: 31, title: title.into(), parts, buttons };
        }
        if let Some(auto) = &read.auto {
            parts.push(Part::Head(format!("{}.", auto.say(true))));
        }
        if !read.heard.odd.is_empty() {
            parts.push(Part::Words(not_known(&read.heard.odd)));
        }
        if read.heard.verb.is_none() || written.verb.is_some() && hear(&text(written.field.text()), &crate::sentence::Nobody).verb.is_none() {
            parts.push(Part::Words("What should happen to them?".into()));
            for (n, (verb, name, note)) in [(Verb::Move, "Move them", ""), (Verb::Copy, "Copy them", ""), (Verb::Bin, "Delete them", "They go to the recycle bin.")].into_iter().enumerate() {
                parts.push(Part::one_of(read.heard.verb == Some(verb), name, note, VERBS + n));
            }
        }
        let is_ready = read.key.4;
        self.folder_parts(true, read, files, is_ready, &mut parts);
        if read.heard.verb != Some(Verb::Bin) {
            self.folder_parts(false, read, files, is_ready, &mut parts);
        }
        if let Some(why) = &read.why {
            parts.push(Part::Words(why.clone()));
        }
        let Some(auto) = read.auto.as_ref().filter(|_| read.why.is_none()) else { return Sheet { which: 31, title: title.into(), parts, buttons } };
        let found = self.look(auto, files);
        parts.push(Part::Words(match &found {
            None => "Looking at what is there now.".into(),
            Some(found) => right_now(auto, found),
        }));
        if auto.verb == Verb::Move && auto.when == When::Comes && found.as_ref().is_some_and(|f| (1..=LEFT).contains(&f.many)) {
            parts.push(Part::choice(written.leaves, "Leave what is there now", "Then only what comes from now on is moved.", "", LEAVES));
        }
        parts.push(Part::Soft(match auto.verb {
            Verb::Move => "If a name is taken, the new one gets a number. What is still open or being downloaded waits. Undo brings things back.".into(),
            Verb::Copy => format!("Only what is new or newer is copied, and nothing is deleted there. {}", if has_bin(&auto.into) { "An older copy goes to the recycle bin." } else { "That drive has no recycle bin, so an older copy is gone for good when the newer one takes its place." }),
            Verb::Bin => "They go to the recycle bin and never away for good. Undo brings them back.".into(),
        }));
        parts.push(Part::Soft(if auto.when == When::Comes { "It runs while Speed Files is open, and catches up the next time you open it." } else { "It runs while Speed Files is open. If it is closed at that time, it catches up the next time you open it." }.into()));
        if found.is_some_and(|f| f.many > 0) {
            buttons.push(act("Do it only once", ONCE));
        }
        buttons.push(act("Start", RUN));
        Sheet { which: 31, title: title.into(), parts, buttons }
    }

    /// One of the two folders: which one it is, or what is still to be said about it.
    fn folder_parts(&self, is_from: bool, read: &Read, files: &Files, is_ready: bool, parts: &mut Vec<Part>) {
        let (own, spot, base) = if is_from { (&read.from, &read.heard.from, FROM) } else { (&read.into, &read.heard.into, INTO) };
        let word = if is_from { "From" } else { "To" };
        if let Some(path) = own {
            let there = is_folder(files, path);
            let note = if there || is_from { text(path) } else { format!("{}. This folder is made when it is needed.", text(path)) };
            return parts.push(Part::line(format!("{word} {}", called(path)), note, "", base));
        }
        match spot {
            Spot::New(_) | Spot::Which(..) if !is_ready => parts.push(Part::Soft("Looking at your folders.".into())),
            Spot::Which(name, all) => {
                parts.push(Part::Words(format!("You have several folders called {}. Which one is it?", say::cut(name, 60))));
                parts.extend(all.iter().enumerate().map(|(n, p)| Part::one_of(false, format!("{word} the one in {}", called(&parent(p).unwrap_or(p).to_vec())), text(p), base + 1 + n)));
                parts.push(Part::line("Another folder", "", "", base));
            }
            Spot::New(name) if is_from => {
                parts.push(Part::Words(format!("There is no folder called {}.", say::cut(name, 60))));
                parts.push(Part::line("Choose the folder they come from", "", "", base));
            }
            Spot::New(name) => {
                parts.push(Part::Words(format!("There is no folder called {} yet. Where should it be?", say::cut(name, 60))));
                parts.extend(new_places(name, read.from.as_ref()).into_iter().enumerate().map(|(n, p)| Part::one_of(false, format!("Make it in {}", called(&parent(&p).unwrap_or(&p).to_vec())), text(&p), base + 1 + n)));
                parts.push(Part::line("Choose another folder", "", "", base));
            }
            _ => parts.push(Part::line(if is_from { "Choose the folder they come from" } else { "Choose the folder they go to" }, "", "", base)),
        }
    }

    fn all_sheet(&self, files: &Files) -> Sheet {
        let rules = &files.tidying.rules;
        let drives = files.shelf.drives();
        let mut parts = Vec::new();
        if rules.autos.is_empty() {
            parts.push(Part::Words("You say once what should happen, and Speed Files does it from then on.".into()));
        }
        for (n, run) in rules.autos.iter().enumerate() {
            let here = whereis(&run.auto.from, run.drives.0, &drives).is_some() && whereis(&run.auto.into, run.drives.1, &drives).is_some();
            let trouble = files.autos.trouble(run.id);
            let state = if !run.on { "Stopped" } else if here { "Runs" } else { "Waits" };
            let note = format!("{state}. {}. {}", upper(&run.auto.say_when()), if !here { "The drive is not here now.".into() } else if trouble.is_empty() { so_far(run) } else { trouble.to_string() });
            parts.push(Part::line_with(does(&run.auto), note, AUTOS + n, if run.on { ("Stop", STOPS + n) } else { ("Start", STARTS + n) }));
        }
        if !rules.tidy.is_empty() || !rules.sticks.is_empty() {
            parts.push(Part::Head("Also by themselves".into()));
            parts.extend(rules.tidy.iter().enumerate().map(|(n, t)| Part::line(format!("{} keeps itself tidy", place_name(&t.at)), text(&t.at), "", TIDY + n)));
            parts.extend(rules.sticks.iter().enumerate().map(|(n, s)| Part::line(format!("When {} is plugged in", s.name), if s.to_pc { format!("What is new on it is copied to {}.", place_name(&s.here)) } else { format!("What is new in {} is copied to it.", place_name(&s.here)) }, "", STICKS + n)));
        }
        parts.push(Part::Soft("They run while Speed Files is open, and catch up when you open it.".into()));
        let mut buttons = vec![close("Close")];
        if rules.autos.iter().any(|r| r.on) {
            buttons.push(act("Stop all", STOP_ALL));
        }
        buttons.push(act("New automation", NEW));
        Sheet { which: 30, title: AUTOMATIONS.into(), parts, buttons }
    }

    fn one_sheet(&self, run: &Running, files: &Files) -> Sheet {
        let drives = files.shelf.drives();
        let place = |path: &Path, serial: u32| whereis(path, serial, &drives).map_or_else(|| format!("{}, which is not here now", text(path)), |p| text(&p));
        let mut parts = vec![Part::Fact("Now", if run.on { "It runs".into() } else { "Stopped".into() }), Part::Fact("When", upper(&run.auto.say_when())), Part::Fact("From", place(&run.auto.from, run.drives.0))];
        parts.push(Part::Fact("To", if run.auto.verb == Verb::Bin { "The recycle bin".into() } else { place(&run.auto.into, run.drives.1) }));
        parts.push(Part::Fact("So far", if run.count == 0 { "Nothing yet".into() } else { say::many(run.count as usize, "thing") }));
        let last = say::when(run.did, local(now()));
        if run.count > 0 && !last.is_empty() {
            parts.push(Part::Fact("Last time", upper(&last)));
        }
        let trouble = files.autos.trouble(run.id);
        if !trouble.is_empty() {
            parts.push(Part::Words(trouble.into()));
        }
        parts.push(Part::Soft("If you delete this automation, your files stay where they are.".into()));
        let switch = if run.on { act("Stop", STOP) } else { act("Start", START) };
        Sheet { which: 32, title: does(&run.auto), parts, buttons: vec![act("Back", BACK), switch, act("Do it now", NOW), act("Change it", CHANGE), act("Delete", DELETE)] }
    }

    /// Takes the folder with this number, or lets the person choose one.
    fn choose(&mut self, is_from: bool, n: usize, files: &Files) {
        let picked = {
            let read = self.read.borrow();
            let Some(read) = read.as_ref() else { return };
            let spot = if is_from { &read.heard.from } else { &read.heard.into };
            match (n, spot) {
                (0, _) => None,
                (n, Spot::Which(_, all)) => all.get(n - 1).cloned(),
                (n, Spot::New(name)) => new_places(name, read.from.as_ref()).into_iter().nth(n - 1),
                _ => None,
            }
        };
        if let Some(path) = picked {
            return self.took(is_from, path);
        }
        let start = self.read.borrow().as_ref().and_then(|r| if is_from { r.from.clone() } else { r.into.clone().or(r.from.clone()) }).filter(|p| is_folder(files, p)).or_else(|| known_folder(Known::Documents)).unwrap_or_default();
        let (slot, bell) = (self.picked.clone(), files.window.bell());
        files.window.pick_folder(if is_from { "From which folder?" } else { "To which folder?" }, &start, move |picked| {
            if let Some(path) = picked {
                *slot.lock().unwrap() = Some((is_from, path));
            }
            bell.ring();
        });
    }

    fn took(&mut self, is_from: bool, path: Path) {
        // Windows gives the top of a drive with a stroke behind it.
        let path = path.strip_suffix(&[92]).map(<[u16]>::to_vec).unwrap_or(path);
        if let (Page::Write(written), Some(read)) = (&mut self.page, self.read.borrow().as_ref()) {
            if is_from {
                written.from = Some((read.heard.from.clone(), path));
            } else {
                written.into = Some((read.heard.into.clone(), path));
            }
        }
    }

    /// The button that starts it, once or for good. Gives whether the dialog is done.
    fn start(&mut self, once: bool, files: &mut Files) -> bool {
        let Page::Write(written) = &self.page else { return false };
        self.understand(written, files);
        let auto = self.read.borrow().as_ref().filter(|r| r.why.is_none()).and_then(|r| r.auto.clone());
        let Some(auto) = auto else { return false };
        if once {
            files.do_once(0, auto);
            return true;
        }
        let drives = files.shelf.drives();
        let leaves = written.leaves && auto.verb == Verb::Move && auto.when == When::Comes;
        let stay: Vec<Path> = if leaves { self.preview.borrow().as_ref().and_then(|p| p.last.as_ref()).filter(|f| f.many == f.what.len()).map(|f| f.what.iter().map(|w| w.0.clone()).collect()).unwrap_or_default() } else { Vec::new() };
        // It may have been changed in another window meanwhile.
        files.tidying.fresh();
        let rules = &mut files.tidying.rules;
        let new = Running::new(auto, &drives, &rules.autos);
        let id = match written.changes.and_then(|id| rules.autos.iter_mut().find(|r| r.id == id)) {
            Some(old) => {
                let last = if old.auto.when == new.auto.when { old.last } else { new.last };
                *old = Running { id: old.id, did: old.did, count: old.count, last, ..new };
                old.id
            }
            None => {
                rules.autos.push(new);
                rules.autos[rules.autos.len() - 1].id
            }
        };
        for path in stay {
            if !rules.alone.contains(&path) {
                rules.alone.push(path);
            }
        }
        files.tidying.keep();
        files.autos.forget(id);
        files.tell("It runs from now on. You find it under Automations, where you can stop it at any time.");
        files.window.bell().ring();
        true
    }
}

/// Starts or stops the automation with this number. False if it cannot run, and then it is said why.
fn switch(id: u32, on: bool, files: &mut Files) -> bool {
    // It may have been changed in another window meanwhile.
    files.tidying.fresh();
    let Some(at) = files.tidying.rules.autos.iter().position(|r| r.id == id) else { return false };
    let others: Vec<&Auto> = files.tidying.rules.autos.iter().filter(|r| r.id != id && r.on).map(|r| &r.auto).collect();
    let run = &files.tidying.rules.autos[at];
    let drives = files.shelf.drives();
    // What was right when it was written may not be any more. A drive that is away only waits.
    if on
        && serial_of(&run.auto.from, &drives) == run.drives.0
        && serial_of(&run.auto.into, &drives) == run.drives.1
        && let Some(why) = why_not(files, &run.auto, &others)
    {
        files.tell(why);
        return false;
    }
    let run = &mut files.tidying.rules.autos[at];
    run.on = on;
    if on && matches!(run.auto.when, When::At { .. }) {
        run.last = now(); // what it missed while it was stopped is not caught up with
    }
    files.tidying.keep();
    files.autos.forget(id);
    files.said.clear(); // it may still say that it runs
    files.window.bell().ring();
    true
}

/// Whether there is anything that happens by itself.
fn has_any(files: &Files) -> bool {
    let rules = &files.tidying.rules;
    !rules.autos.is_empty() || !rules.tidy.is_empty() || !rules.sticks.is_empty()
}

/// Where a folder that is not there yet could be.
fn new_places(name: &str, from: Option<&Path>) -> Vec<Path> {
    let mut all: Vec<Path> = Vec::new();
    // What Windows cannot use in a name is no folder.
    if name.split('\\').any(|n| speed_change::trouble_with_name(&wide(n)).is_some()) {
        return all;
    }
    let beside = from.and_then(|f| parent(f)).filter(|p| p.len() > 2 && !std::env::var("USERPROFILE").is_ok_and(|h| same_name(p, &wide(&h))));
    for at in [from.cloned(), beside.map(<[u16]>::to_vec), known_folder(Known::Documents)].into_iter().flatten() {
        if !all.iter().any(|p| parent(p).is_some_and(|up| same_name(up, &at))) {
            all.push(join(&at, &wide(name)));
        }
    }
    all
}

/// What it would do now, with a few names.
fn right_now(auto: &Auto, found: &Found) -> String {
    let from = called(&auto.from);
    if found.many == 0 {
        return match auto.verb {
            Verb::Copy => "Right now there is nothing to copy.".into(),
            _ => format!("Right now there is nothing like that in {from}."),
        };
    }
    let mut names: Vec<String> = found.what.iter().take(3).map(|w| say::cut(&text(name_of(&w.0)), 40)).collect();
    if found.many > names.len() {
        names.push(format!("{} more", say::count(found.many - names.len())));
    }
    let names = match &names[..] {
        [one] => one.clone(),
        [most @ .., last] => format!("{} and {last}", most.join(", ")),
        [] => String::new(),
    };
    format!("Right now that is {} ({}): {names}.", say::many(found.many, if auto.verb == Verb::Move && auto.is_whole() { "thing" } else { "file" }), say::size(found.size))
}

impl Dialog for Automate {
    fn sheet(&self, files: &Files) -> Option<Sheet> {
        Some(match &self.page {
            Page::All => self.all_sheet(files),
            Page::Write(written) => self.written_sheet(written, files),
            Page::One(id) => match files.tidying.rules.autos.iter().find(|r| r.id == *id) {
                Some(run) => self.one_sheet(run, files),
                None => self.all_sheet(files),
            },
        })
    }

    fn is_open(&self) -> bool {
        true
    }

    fn field(&mut self, _: usize) -> Option<&mut Field> {
        if let Page::Write(written) = &mut self.page { Some(&mut written.field) } else { None }
    }

    fn heard(&mut self, _: &mut Files) -> bool {
        let picked = self.picked.lock().unwrap().take();
        if let Some((is_from, path)) = picked {
            self.took(is_from, path);
        }
        false
    }

    fn press(&mut self, n: usize, files: &mut Files) -> bool {
        match n {
            ONCE | RUN => return self.start(n == ONCE, files),
            BACK => {
                self.page = match &self.page {
                    Page::Write(Written { changes: Some(id), .. }) => Page::One(*id),
                    _ => Page::All,
                };
            }
            NEW => self.write(Written::default(), files),
            STOP_ALL => {
                files.tidying.fresh();
                files.tidying.rules.autos.iter_mut().for_each(|r| r.on = false);
                files.said.clear();
                files.tidying.keep();
            }
            START | STOP | NOW | CHANGE | DELETE => {
                let Page::One(id) = self.page else { return false };
                files.tidying.fresh();
                let Some(at) = files.tidying.rules.autos.iter().position(|r| r.id == id) else {
                    self.page = Page::All;
                    return false;
                };
                match n {
                    CHANGE => {
                        let run = files.tidying.rules.autos[at].clone();
                        self.change(&run, files);
                    }
                    NOW => {
                        let run = files.tidying.rules.autos[at].clone();
                        let drives = files.shelf.drives();
                        let (Some(from), Some(into)) = (whereis(&run.auto.from, run.drives.0, &drives), whereis(&run.auto.into, run.drives.1, &drives)) else {
                            files.tell("The drive it needs is not here now.");
                            return false;
                        };
                        files.do_once(id, Auto { from, into, ..run.auto });
                        return true;
                    }
                    DELETE => {
                        files.tidying.rules.autos.remove(at);
                        files.tidying.keep();
                        self.page = Page::All;
                    }
                    // The other button takes its place, and the keys stay on it.
                    _ => {
                        if switch(id, n == START, files) {
                            files.focus = Act::Do(Do::Tick(if n == START { STOP } else { START }));
                        }
                    }
                }
            }
            LEAVES => {
                if let Page::Write(written) = &mut self.page {
                    written.leaves = !written.leaves;
                }
            }
            n if (EXAMPLES..EXAMPLES + 10).contains(&n) => {
                if let Page::Write(written) = &mut self.page
                    && let Some(example) = written.examples(files).into_iter().nth(n - EXAMPLES)
                {
                    written.field.mark_all();
                    written.field.put(&wide(&example));
                }
            }
            n if (VERBS..VERBS + 3).contains(&n) => {
                if let Page::Write(written) = &mut self.page {
                    written.verb = Some([Verb::Move, Verb::Copy, Verb::Bin][n - VERBS]);
                }
            }
            n if (FROM..FROM + 20).contains(&n) => self.choose(true, n - FROM, files),
            n if (INTO..INTO + 20).contains(&n) => self.choose(false, n - INTO, files),
            n if (AUTOS..TIDY).contains(&n) => {
                if let Some(run) = files.tidying.rules.autos.get(n - AUTOS) {
                    self.page = Page::One(run.id);
                }
            }
            n if (TIDY..STICKS).contains(&n) => {
                if let Some(at) = files.tidying.rules.tidy.get(n - TIDY).map(|t| t.at.clone()) {
                    files.open_tidy(at);
                    return files.talk.is_some();
                }
            }
            n if (STARTS..STOPS + 1000).contains(&n) => {
                let (on, at) = if n < STOPS { (true, n - STARTS) } else { (false, n - STOPS) };
                if let Some(id) = files.tidying.rules.autos.get(at).map(|r| r.id)
                    && switch(id, on, files)
                {
                    files.focus = Act::Do(Do::Tick(at + if on { STOPS } else { STARTS }));
                }
            }
            n if (STICKS..STARTS).contains(&n) => {
                let Some(stick) = files.tidying.rules.sticks.get(n - STICKS).cloned() else { return false };
                match files.shelf.drives().into_iter().find(|d| d.serial == stick.serial) {
                    Some(drive) => {
                        files.open_plugged(&drive);
                        return true;
                    }
                    None => files.tell(format!("Plug {} in to change that.", stick.name)),
                }
            }
            _ => {}
        }
        false
    }
}

impl Files {
    /// All automations, or a new one for this folder.
    pub fn open_automations(&mut self, here: Option<Path>) {
        self.tidying.fresh();
        if let Some(at) = &here
            && !can_start_from(at)
        {
            return self.tell("This only works for your own folders on this PC. Windows and apps need theirs just as they are.");
        }
        let mut page = Automate::new(Page::All);
        if here.is_some() || !has_any(self) {
            page.write(Written { here, ..Written::default() }, self);
        }
        self.open_talk(Talk::Own(Box::new(page)));
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::sentence::Nobody;
    use speed_base::index::Listing;

    #[test]
    fn folders_are_known_by_their_names() {
        let mut index = Index::new(&["C:"]);
        let top = index.inside(TOP).next().unwrap();
        let mut put = |at, all: &[(&str, u16)]| {
            let mut listing = Listing::default();
            all.iter().for_each(|a| listing.push(&wide(a.0), 0, 1, a.1));
            index.add(at, &listing).unwrap().start
        };
        let first = put(top, &[("Me", FOLDER), ("Trips", FOLDER), ("Secret", FOLDER | HIDDEN), ("file", 0)]);
        put(first, &[("trips", FOLDER), ("Töne", FOLDER)]);
        put(first + 2, &[("Deep", FOLDER)]);
        let all = names(&index, Some(wide(r"C:\Me")));
        // Those of the person come first.
        assert_eq!(all["trips"], [wide(r"C:\Me\trips"), wide(r"C:\Trips")]);
        assert_eq!(all["töne"], [wide(r"C:\Me\Töne")]);
        assert!(!all.contains_key("deep") && !all.contains_key("secret") && !all.contains_key("file"));
    }

    #[test]
    fn what_is_changed_begins_with_the_same_sentence() {
        let auto = |say: &str, from: &str, into: &str| Auto { from: wide(from), into: wide(into), ..hear(say, &Nobody).auto };
        let sentence = |auto: Auto| text(Written::of(&Running::new(auto, &[], &[])).field.text());
        assert_eq!(sentence(auto("move photos", r"C:\Me\Downloads", r"D:\Trips")), "Move photos from Downloads to Trips as soon as they come");
        // A folder with a name like this would mean something else, so all of it is said.
        assert_eq!(sentence(auto("move photos", r"C:\Me\Downloads", r"D:\Every day at 6")), r#"Move photos from "C:\Me\Downloads" to "D:\Every day at 6" as soon as they come"#);
        assert_eq!(does(&auto("copy zips every day at 18:00", r"C:\A", r"D:\B")), "Copy zips from A to B");
    }

    #[test]
    fn a_new_folder_has_a_few_places_to_be() {
        let from = wide(r"D:\Work\In");
        let all: Vec<String> = new_places("Bills", Some(&from)).iter().map(|p| text(p)).collect();
        assert_eq!(all[..2], [r"D:\Work\In\Bills", r"D:\Work\Bills"]);
        assert!(new_places("a?b", Some(&from)).is_empty());
    }

    /// Knows the folders everybody has, and a drive D.
    struct Home(Path);

    impl Folders for Home {
        fn known(&self, name: &str) -> Option<Path> {
            ["downloads", "documents", "desktop", "pictures", "music", "videos"].contains(&name).then(|| wide(&format!(r"C:\Me\{name}")))
        }
        fn named(&self, _: &str) -> Vec<Path> {
            Vec::new()
        }
        fn is_there(&self, path: &Path) -> bool {
            text(path) == "D:" || text(path).starts_with(r"C:\Me")
        }
        fn here(&self) -> Option<Path> {
            Some(self.0.clone())
        }
        fn drive(&self, _: &str) -> Option<Path> {
            None
        }
    }

    #[test]
    fn every_example_is_understood() {
        let here = [wide(r"C:\Me\Things"), known_folder(Known::Pictures).unwrap(), known_folder(Known::Documents).unwrap()];
        let mut all: Vec<(String, Path)> = here.iter().flat_map(|h| examples(Some(h), None).into_iter().map(|e| (e, h.clone()))).collect();
        all.extend([None, Some('D')].into_iter().flat_map(|d| examples(None, d)).map(|e| (e, wide(r"C:\Me\Things"))));
        assert_eq!(all.len(), 17);
        for (example, here) in all {
            let heard = hear(&example, &Home(here));
            assert!(heard.odd.is_empty() && heard.verb.is_some() && matches!(heard.from, Spot::Is(_)), "{example}: {heard:?}");
            assert_eq!(matches!(heard.into, Spot::Is(_)), heard.verb != Some(Verb::Bin), "{example}: {heard:?}");
        }
    }

    #[test]
    fn words_nobody_knows_are_named() {
        let odd = |all: &[&str]| not_known(&all.iter().map(|w| w.to_string()).collect::<Vec<_>>());
        assert_eq!(odd(&["nicely"]), "Speed Files does not know what \u{201c}nicely\u{201d} means here. Leave it out, or say it another way.");
        assert_eq!(odd(&["Big", "old"]), "Speed Files does not know what \u{201c}Big\u{201d} and \u{201c}old\u{201d} mean here. Say how big, for example \u{201c}over 100 MB\u{201d}.");
    }

    #[test]
    fn it_says_what_it_would_do() {
        let auto = Auto { from: wide(r"C:\In"), into: wide(r"C:\Out"), ..hear("move photos", &Nobody).auto };
        let found = |many: usize| Found { what: (0..many).map(|n| (wide(&format!(r"C:\In\{n}.jpg")), Path::new())).collect(), many, size: 5_000_000, waits: false };
        assert_eq!(right_now(&auto, &found(0)), "Right now there is nothing like that in In.");
        assert_eq!(right_now(&auto, &found(1)), "Right now that is 1 file (5.0 MB): 0.jpg.");
        assert_eq!(right_now(&auto, &found(12)), "Right now that is 12 files (5.0 MB): 0.jpg, 1.jpg, 2.jpg and 9 more.");
    }
}
