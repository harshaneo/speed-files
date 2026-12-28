//! Dialogs: a question before something that cannot be taken back, what is going on and why it takes so long, what did
//! not work and what helps, and what Speed Files knows about the drives.
//!
//! They all look alike and work alike. The first button is always the one that changes nothing, and Esc is the same.

use crate::cause::{Cause, Far, Through, Watching};
use crate::diary::Now;
use crate::field::Field;
use crate::draw::{GAP, PLAIN, SMALL, Scene, TALL, ease, mix, number, scroll_bar};
use crate::hands::{Ask, Do, text};
use crate::know::{self, Known, State};
use crate::number::{Number, in_groups};
use crate::origin::Origin;
use crate::sentence::Mark;
use crate::virus::Check;
use crate::page::{Place, drive_name};
use crate::{Act, Files, Held, edit_words, key, page, say, twice};
use speed_base::index::{FOLDER, Index};
use speed_base::windows::{DriveKind, own};
use speed_change::{Path, Step, Trouble, Why, name_of, parent};
use speed_window::{Colour, Font, Rect, Role, Thing, Words, paste_text, rect, wide};
use std::ops::Range;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// One piece of a dialog, from the top down.
#[derive(Clone, Debug, PartialEq)]
pub enum Part {
    Words(String),
    /// Words that only add something.
    Soft(String),
    /// What the next pieces are about.
    Head(String),
    Bar(f32),
    /// What it is, and the answer.
    Fact(&'static str, String),
    /// A file, a folder or a drive, with a short note under its name and how big it is.
    Thing { name: String, note: String, amount: String, bar: Option<f32> },
    /// A line that can be pressed. With `on` it is a choice that is made or not. It can have a button of its own at its
    /// end, in place of the amount.
    Choice { on: Option<bool>, one: bool, name: String, note: String, amount: String, bar: Option<f32>, act: Act, button: Option<(String, Act)> },
    /// Where a password is typed: its number, what it is called, and what stands in it, which mostly are only dots.
    Secret { n: usize, called: &'static str, field: Field },
    /// Where a sentence is typed, on as many lines as it needs, and what stands there as long as nothing is typed.
    /// What was understood of it has a colour behind it, each kind its own.
    Typing { n: usize, called: &'static str, field: Field, ghost: String, marks: Vec<(Range<usize>, Mark)> },
    /// Black and white squares, so many in a row, and the words under them. A phone reads them.
    Squares { side: usize, dark: Vec<bool>, says: String },
}

impl Part {
    /// One of the lines that can be picked, by its number.
    pub fn choice(on: bool, name: impl Into<String>, note: impl Into<String>, amount: impl Into<String>, n: usize) -> Part {
        Part::Choice { on: Some(on), one: false, name: name.into(), note: note.into(), amount: amount.into(), bar: None, act: Act::Do(Do::Tick(n)), button: None }
    }

    /// One of a few, of which one counts.
    pub fn one_of(on: bool, name: impl Into<String>, note: impl Into<String>, n: usize) -> Part {
        Part::Choice { on: Some(on), one: true, name: name.into(), note: note.into(), amount: String::new(), bar: None, act: Act::Do(Do::Tick(n)), button: None }
    }

    /// A line that does something when it is pressed.
    pub fn line(name: impl Into<String>, note: impl Into<String>, amount: impl Into<String>, n: usize) -> Part {
        Part::Choice { on: None, one: false, name: name.into(), note: note.into(), amount: amount.into(), bar: None, act: Act::Do(Do::Tick(n)), button: None }
    }

    /// The same, with a button at its end.
    pub fn line_with(name: impl Into<String>, note: impl Into<String>, n: usize, (text, does): (&str, usize)) -> Part {
        Part::Choice { on: None, one: false, name: name.into(), note: note.into(), amount: String::new(), bar: None, act: Act::Do(Do::Tick(n)), button: Some((text.into(), Act::Do(Do::Tick(does)))) }
    }
}

/// A dialog that knows itself what its lines and buttons do. All of them are `Do::Tick` with a number.
pub trait Dialog {
    /// None closes it.
    fn sheet(&self, files: &Files) -> Option<Sheet>;
    /// The line or the button with this number was pressed. True closes the dialog.
    fn press(&mut self, n: usize, files: &mut Files) -> bool;
    /// What is typed into, with this number.
    fn field(&mut self, _: usize) -> Option<&mut Field> {
        None
    }
    /// Whether what is typed may be seen and copied. A password may not.
    fn is_open(&self) -> bool {
        false
    }
    /// Something in the background is done. True closes the dialog.
    fn heard(&mut self, _: &mut Files) -> bool {
        false
    }
}

/// A whole dialog.
pub struct Sheet {
    /// Another number is another dialog.
    pub which: u8,
    pub title: String,
    pub parts: Vec<Part>,
    /// The first one changes nothing.
    pub buttons: Vec<(String, Act)>,
}

/// A dialog that tells something, as long as it is open.
pub enum Talk {
    /// What is being done right now.
    Work,
    /// What did not work.
    Troubles,
    /// What Speed Files knows about the drives.
    Known(Arc<Mutex<Option<Known>>>, Watching),
    /// A search that takes long.
    Slow(Watching),
    /// The number that belongs to one file.
    Number(Number),
    /// Where one file or folder is from.
    Origin(Origin),
    /// Whether there are viruses in something.
    Check(Check),
    /// One that knows itself what to do.
    Own(Box<dyn Dialog>),
}

/// How the dialog stands on the screen.
pub struct Shown {
    which: u8,
    since: Instant,
    /// How far it is scrolled, and how far it can be.
    scroll: f32,
    far: f32,
    /// The part of it that scrolls, and the handle of its scroll bar.
    view: Rect,
    handle: (f32, f32),
    /// It never gets lower while it is open, or its buttons would move away under the finger.
    tall: f32,
    /// Where the keys were before.
    was: Act,
    /// Everything the keys can reach: the lines that can be pressed, then the buttons.
    buttons: Vec<Act>,
    lines: usize,
    /// The keys went to a line, so it has to be in view.
    follow: bool,
    /// The sentence that is being typed, and where it stands.
    pub typed: Option<(Words, f32, f32)>,
}

/// Things that something is about to happen to, counted when it is asked: the biggest first.
pub struct Counted {
    some: Vec<(String, u64)>,
    all: usize,
    size: u64,
}

const SOME: usize = 5;

impl Counted {
    pub fn new(index: &Index, what: impl Iterator<Item = Path>) -> Counted {
        let mut all: Vec<(String, u64)> = what.map(|path| {
            let entry = index.lookup(&path).map(|id| index.get(id));
            (text(name_of(&path)) + if entry.is_some_and(|e| e.is(FOLDER)) { ", a folder" } else { "" }, entry.map_or(0, |e| e.size))
        }).collect();
        all.sort_by_key(|a| std::cmp::Reverse(a.1));
        let (many, size) = (all.len(), all.iter().map(|a| a.1).sum());
        all.truncate(SOME);
        Counted { some: all, all: many, size }
    }

    /// Gives them other names than their files have.
    pub fn call(&mut self, name: impl Fn(&str) -> Option<String>) {
        for one in &mut self.some {
            one.0 = name(&one.0).unwrap_or(std::mem::take(&mut one.0));
        }
    }

    fn parts(&self) -> Vec<Part> {
        let size = |n: u64| if n == 0 { "empty".into() } else { say::size(n) };
        let mut parts: Vec<Part> = self.some.iter().map(|(name, n)| Part::Thing { name: name.clone(), note: String::new(), amount: size(*n), bar: None }).collect();
        if self.all > self.some.len() {
            parts.push(Part::Soft(format!("And {} more, {} in all.", say::count(self.all - self.some.len()), size(self.size))));
        }
        parts
    }
}

/// What did not work in the last job.
pub struct Bad {
    pub all: Vec<Trouble>,
    /// What should have happened to them: "moved", "deleted".
    pub what: &'static str,
    /// Picked folders, and which file in them was in the way.
    pub stuck: Vec<(Path, Path)>,
    /// The apps that have them open. It takes a moment to find out.
    pub who: Arc<Mutex<Vec<String>>>,
    /// The same once more, only for these.
    pub again: Option<speed_change::Job>,
}

/// "Word", "Word and Excel", or "another app" as long as nobody knows.
pub fn app_names(who: &[String]) -> String {
    match who {
        [] => "another app".into(),
        [one] => one.clone(),
        [some @ .., last] => format!("{} and {last}", some.join(", ")),
    }
}

/// Why a thing stayed as it was, as a line of its own, and what can be done about it.
pub fn why_and_help(why: Why, who: &[String]) -> (String, String) {
    let app = app_names(who);
    let (words, help): (String, &str) = match why {
        Why::InUse => return (format!("Open in {app}"), if who.is_empty() { "Close the app that has it open, then try again.".into() } else { format!("Close it in {app}, then try again.") }),
        Why::NotAllowed => ("Windows does not allow it".into(), "It belongs to Windows, to an app or to another account. Whoever looks after this PC may be able to do it."),
        Why::NotHere => ("Not there any more".into(), "It was moved, renamed or deleted in the meantime."),
        Why::NoRoom(needed, free) if needed > 0 => return ("Not enough room".into(), format!("It needs {}, and {} is free. Make some room there, then try again.", say::size(needed), if free == 0 { "nothing".into() } else { say::size(free) })),
        Why::NoRoom(..) => ("Not enough room".into(), "Make some room on that drive, then try again."),
        Why::TooBigForDrive => ("Too big for that drive".into(), "That drive was set up in an old way, which only takes files of up to 4 GB."),
        Why::ReadOnlyDrive => ("That drive can only be read".into(), "Some USB drives and memory cards have a small switch on their side for this."),
        Why::Changed => ("It changed while it was being copied".into(), "An app was still writing it. Wait until that is done, then try again."),
        Why::OldOneStays => ("The old one is still there".into(), "The new one is safe in its new place. Close what has the old one open, then delete it."),
        Why::Damaged => ("Damaged".into(), "The file itself is broken. Get it once more from where it came from."),
        Why::Locked => ("It needs a password".into(), "Open it here, type the password, and try again."),
        Why::WrongPassword => ("The password is not the right one".into(), "It may have been locked with another password than the rest."),
        Why::OnlyItsApp => ("Only its own app opens it with a password".into(), "Files like RAR use a lock that Speed Files does not have. The app that packed it can open it."),
        Why::NoLock => ("Windows' own encryption does not work here".into(), "Speed Files locks nothing without it. Nothing was changed."),
        Why::OtherZip => ("Packed in a way Speed Files does not know".into(), "The app that packed it can open it."),
        Why::Taken => ("Something else has that name".into(), "Give one of the two another name first."),
        Why::BadName => ("Windows cannot use that name".into(), "A name cannot hold any of these: \\ / : * ? \" < > |"),
        Why::Needed => ("Windows needs it where it is".into(), "Nothing is wrong. Without it, Windows would not work."),
        Why::Other(n) => {
            // Windows has a sentence of its own for every number.
            let said = std::io::Error::from_raw_os_error(n as i32).to_string();
            let said = said.split(" (os error").next().unwrap_or_default().trim().to_string();
            return ("Windows says no".into(), if said.is_empty() { format!("The number for it is {n}.") } else { format!("In its own words: {said} The number for it is {n}.") });
        }
        why => {
            let words = crate::hands::reason(why);
            let mut letters = words.chars();
            return (letters.next().map(|c| c.to_uppercase().collect::<String>() + letters.as_str()).unwrap_or_default(), String::new());
        }
    };
    (words, help.into())
}

/// Whether it may work the next time.
pub fn may_work_later(why: Why) -> bool {
    matches!(why, Why::InUse | Why::NotAllowed | Why::NoRoom(..) | Why::ReadOnlyDrive | Why::Changed | Why::Other(_))
}

/// How many of the same kind are named.
const NAMED: usize = 12;

fn troubles(bad: &Bad) -> Vec<Part> {
    let who = bad.who.lock().unwrap();
    let mut kinds: Vec<Why> = Vec::new();
    for one in &bad.all {
        if !kinds.contains(&one.why) {
            kinds.push(one.why);
        }
    }
    let mut parts = Vec::new();
    for why in kinds {
        let (words, help) = why_and_help(why, &who);
        parts.push(Part::Head(words));
        if !help.is_empty() {
            parts.push(Part::Words(help));
        }
        let these: Vec<&Trouble> = bad.all.iter().filter(|t| t.why == why).collect();
        for one in these.iter().take(NAMED) {
            let note = bad.stuck.iter().find(|s| s.0 == one.path).map_or(String::new(), |s| {
                let inside = s.1.strip_prefix(&one.path[..]).map_or(&s.1[..], |rest| rest.strip_prefix(&[92]).unwrap_or(rest));
                format!("because of {}", text(inside))
            });
            parts.push(Part::Thing { name: text(name_of(&one.path)), note, amount: String::new(), bar: None });
        }
        if these.len() > NAMED {
            parts.push(Part::Soft(format!("And {} more.", say::count(these.len() - NAMED))));
        }
    }
    parts
}

/// Why it takes as long as it does, and what helps.
fn why_so_long(cause: &Cause) -> Vec<Part> {
    let (what, help) = cause.says();
    let mut parts = vec![Part::Head("Why it takes this long".into()), Part::Words(what)];
    if !help.is_empty() {
        parts.push(Part::Soft(help));
    }
    parts
}

impl Files {
    /// Whether a dialog is open. Then everything else has to wait.
    pub fn is_talking(&self) -> bool {
        self.hands.ask.is_some() || self.talk.is_some()
    }

    pub fn open_talk(&mut self, talk: Talk) {
        (self.talk, self.hands.menu) = (Some(talk), None);
        self.window.redraw();
    }

    /// The same as its first button.
    pub fn end_talk(&mut self) {
        if self.hands.ask.take().is_none() {
            self.talk = None;
        }
        self.window.redraw();
    }

    /// A line or a button of a dialog that knows itself what it does.
    pub fn press_talk(&mut self, n: usize) {
        if let Some(Talk::Own(mut own)) = self.talk.take() {
            let over = own.press(n, self);
            // It may have opened another one, which then takes its place.
            if !over && self.talk.is_none() {
                self.talk = Some(Talk::Own(own));
            }
        }
        self.window.redraw();
    }

    /// The dialog may have waited for something that is known now.
    pub fn talk_heard(&mut self) {
        if let Some(Talk::Own(mut own)) = self.talk.take_if(|t| matches!(t, Talk::Own(_)))
            && !own.heard(self)
            && self.talk.is_none()
        {
            self.talk = Some(Talk::Own(own));
        }
    }

    /// The words that are typed into now, in a dialog.
    fn talk_field(&mut self) -> Option<&mut Field> {
        match (&mut self.talk, self.focus) {
            (Some(Talk::Own(own)), Act::Secret(n)) if self.hands.ask.is_none() => own.field(n),
            _ => None,
        }
    }

    /// Whether a sentence is typed now, and not a password.
    fn is_open_field(&self) -> bool {
        self.hands.ask.is_none() && matches!((&self.talk, self.focus), (Some(Talk::Own(own)), Act::Secret(_)) if own.is_open())
    }

    /// The mouse went down on what is being typed, or goes over it with its button down.
    pub fn talk_mark(&mut self, x: f32, y: f32, more: bool, all: bool) {
        if !self.is_open_field() {
            return;
        }
        let at = self.shown.as_ref().and_then(|s| s.typed.as_ref()).map(|(words, left, top)| words.nearest(x - left, y - top));
        self.caret_since = Instant::now();
        if let (Some(at), Some(field)) = (at, self.talk_field()) {
            // As long as nothing is typed, other words stand there.
            if !field.is_empty() {
                field.go_to(at, more);
            }
            if all {
                field.mark_all();
            }
        }
        self.window.redraw();
    }

    /// Letters for a dialog. True if it has a place for them.
    pub fn talk_typed(&mut self, words: &[u16]) -> bool {
        (self.caret_since, self.by_keys) = (Instant::now(), true);
        let open = self.is_open_field();
        let field = self.talk_field();
        let is = field.is_some();
        if let Some(field) = field {
            field.put(words);
            if !open {
                field.shorten();
            }
        }
        if let Some(shown) = &mut self.shown {
            shown.follow |= is;
        }
        self.window.redraw();
        is
    }

    /// All of it anew, from a program that reads the screen.
    pub fn talk_filled(&mut self, n: usize, words: &[u16]) {
        self.focus = Act::Secret(n);
        let open = self.is_open_field();
        if let Some(field) = self.talk_field() {
            field.mark_all();
            field.put(words);
            if !open {
                field.shorten();
            }
        }
    }

    /// Measures what the drives and we do, from now on.
    fn watch_drives(&self) -> Watching {
        let through = self.shelf.drives().iter().map(|d| if d.kind == DriveKind::Network { Through::Network } else { Through::Drive(d.letter, drive_name(d), d.kind) }).collect();
        Watching::start(through, || Far { bytes: own().bytes, files: 0, paused: false })
    }

    pub fn open_known(&mut self) {
        self.open_talk(Talk::Known(know::start(&self.shelf), self.watch_drives()));
    }

    /// Looks at all drives once more. What was measured before, when nothing was done, says nothing about it.
    pub fn read_again(&mut self) {
        self.shelf.read_again();
        let watch = self.watch_drives();
        if let Some(Talk::Known(_, old)) = &mut self.talk {
            *old = watch;
        }
    }

    /// Why the search on the screen takes so long.
    pub fn open_slow(&mut self) {
        let drives = self.shelf.drives();
        let pane = &self.tabs[self.tab].panes[self.at()];
        let page = &pane.page;
        let at: Vec<Path> = match (&page.look, &page.pairs, &page.compared) {
            (Some(look), ..) => look.asked.within.iter().cloned().collect(),
            (_, Some(pairs), _) => [&pairs.asked.at].into_iter().filter(|a| !a.is_empty()).cloned().collect(),
            (.., Some(sides)) => sides.asked.sides.to_vec(),
            _ => return,
        };
        let mut through: Vec<Through> = at.iter().filter_map(|a| Through::of(a, &drives, drive_name)).collect();
        if at.is_empty() {
            through = drives.iter().filter(|d| d.kind == DriveKind::Fixed).map(|d| Through::Drive(d.letter, drive_name(d), d.kind)).collect();
        }
        through.dedup();
        let look = page.look.clone();
        let far = move || Far { bytes: own().bytes, files: look.as_ref().map_or(0, |l| l.far().0 as u64), paused: false };
        self.open_talk(Talk::Slow(Watching::start(through, far)));
    }

    /// The dialog that is open now, as it is to be drawn.
    pub fn sheet(&self) -> Option<Sheet> {
        let act = |text: &str, what: Do| (text.to_string(), Act::Do(what));
        if let Some(ask) = &self.hands.ask {
            return Some(match ask {
                Ask::ForGood(what, words, counted) => {
                    let title = if let [one] = &what[..] { format!("Delete {} for good?", say::cut(&text(name_of(one)), 60)) } else { format!("Delete {} for good?", say::many(what.len(), "thing")) };
                    let parts = [Part::Words(words.clone())].into_iter().chain(counted.parts()).collect();
                    Sheet { which: 1, title, parts, buttons: vec![act("Keep", Do::Keep), act("Delete for good", Do::ForGood)] }
                }
                Ask::Same(same) => {
                    let mut parts = vec![Part::Words(same.words.clone())];
                    if same.goes.all > 0 {
                        parts.push(Part::Head(if same.goes.all == 1 { "This old one goes".into() } else { "These old ones go".into() }));
                        parts.extend(same.goes.parts());
                    }
                    Sheet { which: 2, title: same.title.clone(), parts, buttons: vec![act("Leave them", Do::Keep), act(same.button, Do::DoSame)] }
                }
                Ask::PutBack(gone) => {
                    let (name, was) = (say::cut(&text(name_of(&gone.path)), 60), text(parent(&gone.path).unwrap_or_default()));
                    let parts = match &gone.fate {
                        Now::Bin(Step::Binned { from, .. }) if gone.along => vec![Part::Words(format!("It is in the recycle bin with the folder {}. All of that folder comes back, to where it was.", say::cut(&text(name_of(from)), 60)))],
                        Now::Net(all) if gone.folder => vec![Part::Words(format!("It was deleted for good, but the safety net holds {} of it. The folder comes back to where it was, with what is held.", say::many(all.len(), "file")))],
                        Now::Net(_) => vec![Part::Words("It was deleted for good, but the safety net holds it. It comes back to where it was.".into())],
                        _ => vec![Part::Words("It is in the recycle bin, and comes back to where it was.".into())],
                    };
                    Sheet { which: 10, title: format!("Put {name} back?"), parts: parts.into_iter().chain([Part::Words(format!("It was in {was}."))]).collect(), buttons: vec![act("Leave it", Do::Keep), act("Put it back", Do::DoPutBack)] }
                }
                Ask::Memory(seen) => {
                    let mut parts = vec![Part::Words("When something is deleted, moved or gets another name, Speed Files keeps its name, where it was, its size and its dates. It never keeps what is in a file.".into())];
                    parts.push(Part::Words("All of it stays on this PC. For drives you pull out it keeps a list of the names on them, to see what went in the meantime. For \u{201c}Where is this from?\u{201d} it keeps from where to where you copied and moved things with it. For “What filled my drive?” it notes once a day how big your big folders are. Forgetting takes all of that away too.".into()));
                    let on = self.view.diary.is_on();
                    parts.push(Part::Words(match seen {
                        _ if !on => "Right now nothing is remembered. The page only shows what is in the recycle bin.".into(),
                        n => format!("Now it knows of {} that moved or went.", say::many(*n, "thing")),
                    }));
                    let buttons = if on { vec![act("Close", Do::Keep), act("Forget all of it", Do::Forget), act("Stop remembering", Do::Remember(false))] } else { vec![act("Close", Do::Keep), act("Remember from now on", Do::Remember(true))] };
                    Sheet { which: 11, title: "What this page remembers".into(), parts, buttons }
                }
                Ask::Further => Sheet {
                    which: 13,
                    title: "Look further back?".into(),
                    parts: vec![
                        Part::Words("Windows keeps its own list on each drive of what was moved, renamed or deleted. On a drive with much going on, as C: mostly is, it reaches back hours or days. On others it can be months.".into()),
                        Part::Words("Windows shows the names in it only to an administrator, so it asks you first. Speed Files then reads that list once and changes nothing.".into()),
                        Part::Words("It shows what went and when, and where it is now. It cannot bring back what was deleted for good.".into()),
                    ],
                    buttons: vec![act("Not now", Do::Keep), act("Look", Do::LookFurther)],
                },
                Ask::Net => {
                    let (on, holds) = (self.view.net.is_on(), self.view.net.holds());
                    let mut parts = vec![
                        Part::Words(format!("With it, a file that was deleted for good can come back for {} days, also if another app deleted it. It holds what is in Desktop, Documents, Downloads, Pictures, Music and Videos, and in the folders you pinned.", crate::net::DAYS)),
                        Part::Words("Each file gets a second name in a hidden folder on the same drive. That takes no room. But a file you delete only frees its room when the net lets go of it.".into()),
                        Part::Words(format!("It does not hold what was in a file before it was changed, files over {} GB, files that are kept online, and drives you pull out.", crate::net::BIGGEST / 1_000_000_000)),
                    ];
                    if on {
                        parts.push(Part::Words(match holds.gone {
                            0 => format!("Now it holds {}. None of them was deleted.", say::many(holds.files, "file")),
                            n => format!("Now it holds {}. {} deleted, and {} {}.", say::many(holds.files, "file"), if n == 1 { "1 of them was".into() } else { format!("{} of them were", say::count(n)) }, if n == 1 { "takes" } else { "take" }, say::size(holds.room)),
                        }));
                    }
                    if holds.gone > 0 {
                        parts.push(Part::Words("If you turn it off, those that were deleted are gone for good.".into()));
                    }
                    let buttons = match (on, holds.gone) {
                        (false, _) => vec![act("Leave it off", Do::Keep), act("Turn it on", Do::Hold(true))],
                        (_, 0) => vec![act("Close", Do::Keep), act("Turn it off", Do::Hold(false))],
                        _ => vec![act("Close", Do::Keep), act("Let go of the deleted ones", Do::LetGo), act("Turn it off", Do::Hold(false))],
                    };
                    Sheet { which: 12, title: "The safety net".into(), parts, buttons }
                }
                Ask::Folders => Sheet {
                    which: 3,
                    title: "Open folders from other apps here?".into(),
                    parts: vec![
                        Part::Words("Folders that you open on the desktop, in Windows' own file window or from other apps then open in Speed Files.".into()),
                        Part::Words("You can turn it off again at any time, in the same menu. Do that before you delete Speed Files, or folders would open nowhere.".into()),
                    ],
                    buttons: vec![act("Leave it", Do::Keep), act("Open them here", Do::FoldersOn)],
                },
                Ask::Close => {
                    let busy = self.hands.busy.as_ref()?;
                    let mut parts = vec![Part::Words(format!("{}. If you close now it stops, and nothing is lost: what is done stays done, and the rest is where it was.", if busy.is_paused() { format!("This is paused: {}", busy.words) } else { busy.words.clone() }))];
                    parts.extend(busy.part().map(Part::Bar));
                    Sheet { which: 4, title: "Stop and close?".into(), parts, buttons: vec![act(if busy.is_paused() { "Keep it" } else { "Keep going" }, Do::Keep), act("Stop and close", Do::StopAndClose)] }
                }
            });
        }
        Some(match self.talk.as_ref()? {
            Talk::Work => self.work_sheet()?,
            Talk::Troubles => {
                let bad = self.hands.bad.as_ref()?;
                let title = if let [one] = &bad.all[..] { format!("{} was not {}", say::cut(&text(name_of(&one.path)), 60), bad.what) } else { format!("{} were not {}", say::many(bad.all.len(), "thing"), bad.what) };
                let mut buttons = vec![act("Close", Do::Hide)];
                if bad.again.is_some() {
                    buttons.push(act("Try again", Do::Again));
                }
                Sheet { which: 6, title, parts: troubles(bad), buttons }
            }
            Talk::Known(known, watch) => {
                let (reading, checking) = (self.shelf.is_counting(), self.shelf.is_checking());
                let title = if reading { "Reading your drives" } else if checking { "Checking your drives" } else { "What Speed Files knows" };
                let mut parts = Vec::new();
                match &*known.lock().unwrap() {
                    None => parts.push(Part::Words("Counting.".into())),
                    Some(known) => {
                        parts.push(Part::Words(match () {
                            _ if reading => format!("{} so far. You can use everything meanwhile. What you open is read first.", say::many(known.things, "thing")),
                            _ if checking => format!("{} are known already. Now every folder is looked at once more, for what changed. You can use everything meanwhile.", say::many(known.things, "thing")),
                            _ => format!("The names, sizes and dates of {}. That is why finding and sorting takes no time.", say::many(known.things, "thing")),
                        }));
                        parts.extend(known.drives.iter().map(drive_part));
                        if reading || checking {
                            parts.extend(why_so_long(&watch.cause()));
                        }
                        let kept = match (known.kept, crate::kept::list_file()) {
                            (n, Some(file)) if n > 0 => format!(" It is kept in {}, with {}, and you can delete it at any time.", file.display(), say::size(n)),
                            _ => String::new(),
                        };
                        parts.push(Part::Soft(format!("This list never leaves your PC, and never holds what is in your files.{kept} While Speed Files is open it takes {} of memory.", say::size(known.memory))));
                    }
                }
                let mut buttons = vec![act("Close", Do::Hide)];
                if !reading && !checking {
                    buttons.push(act("Read everything again", Do::ReadAgain));
                }
                Sheet { which: 7, title: title.into(), parts, buttons }
            }
            Talk::Slow(watch) => self.slow_sheet(watch)?,
            Talk::Own(own) => own.sheet(self)?,
            Talk::Number(number) => number_sheet(number),
            Talk::Origin(origin) => {
                let title = format!("Where is {} from?", say::cut(&text(name_of(&origin.path)), 60));
                let mut buttons = vec![act("Close", Do::Hide)];
                let parts = match origin.found() {
                    None => vec![Part::Words("Looking at what is written down about it.".into())],
                    Some(report) => {
                        if report.address.is_some() {
                            buttons.push(act("Copy the address", Do::CopyOrigin));
                        }
                        report.parts
                    }
                };
                Sheet { which: 14, title, parts, buttons }
            }
            Talk::Check(check) => {
                let mut buttons = vec![act(if check.is_over() { "Close" } else { "Stop" }, Do::Hide)];
                if check.is_over() {
                    let bad = check.bad().len();
                    if bad > 0 {
                        buttons.push(act(if bad == 1 { "Put it in the recycle bin" } else { "Put them in the recycle bin" }, Do::BinBad));
                    }
                    if check.is_file() {
                        buttons.push(act("Ask VirusTotal", Do::AskWebsite));
                    }
                    if check.has_second() {
                        buttons.push(act("Second opinion", Do::AskSecond));
                    }
                }
                Sheet { which: 15, title: check.title(), parts: check.parts(), buttons }
            }
        })
    }

    fn work_sheet(&self) -> Option<Sheet> {
        let busy = self.hands.busy.as_ref()?;
        let progress = &busy.progress;
        let of = |n: &std::sync::atomic::AtomicU64| n.load(Relaxed);
        let (done, total, files, all, found) = (of(&progress.done), of(&progress.total), of(&progress.files), of(&progress.all), of(&progress.found));
        let stopping = progress.stop.load(Relaxed);
        let mut parts = vec![Part::Bar(busy.part().unwrap_or(0.0))];
        if total > 0 {
            parts.push(Part::Fact("Done", format!("{} of {}", if done == 0 { "nothing yet".into() } else { say::size(done.min(total)) }, say::size(total))));
        }
        if all > 0 {
            parts.push(Part::Fact("Files", format!("{} of {}", say::count(files.min(all) as usize), say::count(all as usize))));
        } else if found > 0 {
            parts.push(Part::Fact("Found so far", say::many(found as usize, "thing")));
        }
        if !stopping && !busy.is_paused() {
            let speed = match busy.watching.speed() {
                Some((bytes, many)) if bytes >= 1_000_000 || many == 0 && bytes > 0 => format!("{} a second", say::size(bytes)),
                Some((_, many)) if many > 0 => format!("{} a second", say::many(many as usize, "file")),
                _ => "Measuring".into(),
            };
            parts.push(Part::Fact("Speed", speed));
            parts.push(Part::Fact("Time", busy.left().map_or("Nobody can say yet".into(), say::left)));
        }
        let now = progress.now.lock().unwrap();
        if !now.is_empty() {
            parts.push(Part::Fact("Working on", text(name_of(&now))));
        }
        drop(now);
        let waits = self.hands.waits();
        if waits > 0 {
            parts.push(Part::Fact("After it", format!("{} more to do", say::count(waits))));
        }
        let held = speed_change::held().map(|why| {
            let what = if why == Why::InUse { "Another app has it open, and does not let go of it." } else { "Windows does not let go of it yet." };
            vec![Part::Head("Why it takes this long".into()), Part::Words(what.into()), Part::Soft("Speed Files tries for a few seconds, and then tells you what did not work.".into())]
        });
        parts.extend(if let Some(held) = held { held } else if stopping { vec![Part::Words("Stopping. What is being written right now is taken away again first.".into())] } else { why_so_long(&if busy.is_paused() { Cause::Paused } else { busy.watching.cause() }) });
        let mut buttons = vec![("Hide".to_string(), Act::Do(Do::Hide))];
        if !stopping {
            if busy.can_pause() {
                buttons.push((if busy.is_paused() { "Go on" } else { "Pause" }.into(), Act::Do(Do::Pause)));
            }
            buttons.push(("Stop".into(), Act::Do(Do::Stop)));
        }
        Some(Sheet { which: 5, title: busy.words.clone(), parts, buttons })
    }

    fn slow_sheet(&self, watch: &Watching) -> Option<Sheet> {
        let pane = &self.tabs[self.tab].panes[self.at()];
        let page = &pane.page;
        if let Some(look) = &page.best {
            use crate::best::Far;
            let part = |a: usize, b: usize| a as f32 / b.max(1) as f32;
            let (bar, facts, over) = match look.far() {
                Far::Over => (1.0, None, true),
                Far::Looking(read, all) => (part(read, all) * 0.6, Some(("Looked at", format!("{} of {}", say::count(read), say::many(all, "file")))), false),
                Far::Comparing(done, total) => (0.6 + part(done, total) * 0.4, Some(("Looked closely at", format!("{} of {}", say::count(done), say::many(total, "photo")))), false),
            };
            let mut parts = vec![Part::Bar(bar)];
            parts.extend(facts.map(|f| Part::Fact(f.0, f.1)));
            match over {
                true => parts.push(Part::Words("It is done.".into())),
                false if self.shelf.is_counting() || self.shelf.is_checking() => parts.push(Part::Words("Your drives are still being read. This starts when that is done, so that nothing is left out.".into())),
                false => parts.extend(why_so_long(&watch.cause())),
            }
            return Some(Sheet { which: 8, title: "Looking for the best ones".into(), parts, buttons: vec![("Close".into(), Act::Do(Do::Hide))] });
        }
        let part = |a: u64, b: u64| if b == 0 { 0.0 } else { (a as f64 / b as f64).min(1.0) as f32 };
        let (title, bar, facts, over) = match (&page.look, &page.pairs, &page.compared) {
            (Some(look), ..) => {
                let (read, all, over) = look.far();
                let facts = vec![Part::Fact("Files read", format!("{} of {}", say::count(read), say::count(all))), Part::Fact("Found", say::many(look.found().len(), "file"))];
                (format!("Looking for \u{201c}{}\u{201d} inside files", say::cut(&look.asked.typed, 40)), part(read as u64, all as u64), facts, over)
            }
            (_, Some(pairs), _) => {
                let (bar, facts, over) = match pairs.far() {
                    twice::Far::Over => (1.0, Vec::new(), true),
                    twice::Far::Looking(read, all) => (part(read as u64, all as u64) * 0.5, vec![Part::Fact("Looked at", format!("{} of {}", say::count(read), say::many(all, "file")))], false),
                    twice::Far::Comparing(done, total) => (0.5 + part(done, total) * 0.5, vec![Part::Fact("Compared", format!("{} of {}", say::size(done.max(1)), say::size(total)))], false),
                };
                ("Looking for files you have twice".into(), bar, facts, over)
            }
            (.., Some(sides)) => {
                let (done, total) = sides.far();
                ("Comparing two folders".into(), part(done, total), vec![Part::Fact("Compared", format!("{} of {}", say::size(done.max(1)), say::size(total.max(1))))], sides.is_over())
            }
            _ => return None,
        };
        let mut parts = vec![Part::Bar(if over { 1.0 } else { bar })];
        parts.extend(facts);
        if over {
            parts.push(Part::Words("It is done.".into()));
        } else if self.shelf.is_counting() || self.shelf.is_checking() && matches!(pane.place, Place::Twice(_)) {
            parts.push(Part::Head("Why it takes this long".into()));
            parts.push(Part::Words("Your drives are still being read. This starts for real when that is done, so that nothing is left out.".into()));
            parts.push(Part::Soft("That is only so in the first minutes after Speed Files opens.".into()));
        } else {
            parts.extend(why_so_long(&watch.cause()));
            if page.look.is_some() {
                parts.push(Part::Soft("Looking for names takes no time. Only what is inside the files has to be read each time.".into()));
            }
        }
        Some(Sheet { which: 8, title, parts, buttons: vec![("Close".into(), Act::Do(Do::Hide))] })
    }

    // ---------- Keys and presses ----------

    /// Before it is drawn: a new dialog takes the keys, and when it goes they are back where they were.
    pub fn settle_sheet(&mut self, sheet: Option<&Sheet>) {
        match sheet {
            None => {
                if let Some(shown) = self.shown.take() {
                    self.focus = shown.was;
                }
                // Nothing is left to tell, like when a job is done.
                if self.hands.ask.is_none() {
                    self.talk = None;
                }
            }
            Some(sheet) => {
                let lines = || sheet.parts.iter().flat_map(|p| match p {
                    Part::Choice { act, button, .. } => [Some(*act), button.as_ref().map(|b| b.1)],
                    Part::Secret { n, .. } | Part::Typing { n, .. } => [Some(Act::Secret(*n)), None],
                    _ => [None, None],
                }.into_iter().flatten());
                // Whoever has to type something can start right away.
                let first = lines().find(|act| matches!(act, Act::Secret(_))).unwrap_or(sheet.buttons[0].1);
                let buttons: Vec<Act> = lines().chain(sheet.buttons.iter().map(|b| b.1)).collect();
                if self.shown.as_ref().is_none_or(|s| s.which != sheet.which) {
                    let was = self.shown.take().map_or(self.focus, |s| s.was);
                    self.shown = Some(Shown { which: sheet.which, since: Instant::now(), scroll: 0.0, far: 0.0, view: Rect::default(), handle: (0.0, 0.0), tall: 0.0, was, buttons: Vec::new(), lines: 0, follow: false, typed: None });
                    self.hands.menu = None;
                    self.focus = first;
                }
                if !buttons.contains(&self.focus) {
                    self.focus = first;
                }
                if let Some(shown) = &mut self.shown {
                    (shown.buttons, shown.lines) = (buttons, lines().count());
                }
            }
        }
    }

    pub fn talk_key(&mut self, k: u16, held: Held) {
        self.by_keys = true;
        self.window.redraw();
        let window = self.window;
        let open = self.is_open_field();
        if let Some(field) = self.talk_field() {
            // Nothing of a password goes to the clipboard, where other apps could read it.
            match (k, held.ctrl) {
                (0x56, true) => {
                    let words = paste_text(window);
                    if open {
                        field.put(&words);
                    } else {
                        field.put(page::first_line(&words));
                        field.shorten();
                    }
                }
                (0x43 | 0x58, true) if open => {
                    edit_words(window, field, k, held);
                }
                (key::LEFT | key::RIGHT | key::HOME | key::END | key::BACKSPACE | key::DELETE, _) | (0x41, true) => {
                    edit_words(window, field, k, held);
                }
                // What was understood should be seen before it is done, so Enter only goes to the last button.
                (key::ENTER, _) if open => {
                    if let Some(shown) = &self.shown
                        && shown.buttons.len() > shown.lines + 1
                        && let Some(&last) = shown.buttons.last()
                    {
                        self.focus = last;
                    }
                    return;
                }
                (key::ENTER, _) => return self.talk_enter(),
                (key::UP | key::DOWN | key::TAB | key::ESCAPE, _) => return self.talk_go(k, held.shift),
                _ => {}
            }
            self.caret_since = Instant::now();
            return;
        }
        self.talk_go(k, held.shift);
    }

    /// Enter in a password goes to the next one, or does what the dialog is for.
    fn talk_enter(&mut self) {
        let Some(shown) = &mut self.shown else { return };
        shown.follow = true;
        let at = shown.buttons.iter().position(|b| *b == self.focus).unwrap_or(0);
        match shown.buttons.get(at + 1) {
            Some(&next @ Act::Secret(_)) => self.focus = next,
            _ => {
                if let Some(&last) = shown.buttons.last() {
                    self.act(last, Held::default());
                }
            }
        }
    }

    fn talk_go(&mut self, k: u16, shift: bool) {
        let Some(shown) = &mut self.shown else { return };
        let n = shown.buttons.len();
        let step = |back: bool| {
            let now = shown.buttons.iter().position(|b| *b == self.focus).unwrap_or(0);
            shown.buttons[(now + if back { n - 1 } else { 1 }) % n]
        };
        shown.follow = true;
        match k {
            key::UP | key::DOWN if shown.lines > 0 => self.focus = step(k == key::UP),
            32 if shown.buttons[..shown.lines].contains(&self.focus) => self.act(self.focus, Default::default()),
            key::ESCAPE => self.end_talk(),
            key::ENTER => self.act(self.focus, Default::default()),
            key::TAB => self.focus = step(shift),
            key::LEFT => self.focus = step(true),
            key::RIGHT => self.focus = step(false),
            key::UP | key::DOWN | key::PAGE_UP | key::PAGE_DOWN | key::HOME | key::END => {
                let page = (shown.view.h - 40.0).max(40.0);
                let by = match k {
                    key::UP => -60.0,
                    key::DOWN => 60.0,
                    key::PAGE_UP => -page,
                    key::PAGE_DOWN => page,
                    key::HOME => -shown.far,
                    _ => shown.far,
                };
                shown.scroll = (shown.scroll + by).clamp(0.0, shown.far);
            }
            _ => {}
        }
    }

    pub fn talk_wheel(&mut self, by: f32) {
        if let Some(shown) = &mut self.shown {
            shown.follow = false;
            shown.scroll = (shown.scroll + by * 76.0).clamp(0.0, shown.far);
            self.window.redraw();
        }
    }

    /// The handle of its scroll bar was taken. Gives how far down in it.
    pub fn talk_grip(&self, y: f32) -> f32 {
        self.shown.as_ref().map_or(0.0, |s| if (s.handle.0..s.handle.0 + s.handle.1).contains(&y) { y - s.handle.0 } else { s.handle.1 / 2.0 })
    }

    pub fn talk_drag(&mut self, y: f32) {
        let grip = self.grip;
        if let Some(s) = &mut self.shown {
            s.scroll = ((y - grip - s.view.y) / (s.view.h - s.handle.1).max(1.0) * s.far).clamp(0.0, s.far);
            self.window.redraw();
        }
    }
}

fn number_sheet(number: &Number) -> Sheet {
    let far = number.far();
    let name = say::cut(&text(name_of(&number.path)), 60);
    let mut buttons = vec![("Close".to_string(), Act::Do(Do::Hide))];
    let mut parts = Vec::new();
    match &far.found {
        None => {
            parts.push(Part::Words(format!("Every byte of it goes into this number ({}).", number.name())));
            parts.push(Part::Bar(if far.total == 0 { 0.0 } else { (far.done as f64 / far.total as f64).min(1.0) as f32 }));
            parts.push(Part::Fact("Read", format!("{} of {}", if far.done == 0 { "nothing yet".into() } else { say::size(far.done) }, say::size(far.total))));
        }
        Some(None) => parts.push(Part::Words("It could not be read to its end. It may be open in another app, or not be there any more.".into())),
        Some(Some(found)) => {
            match &number.copied {
                Some(copied) if copied == found => {
                    parts.push(Part::Head("The same as the one you copied".into()));
                    parts.push(Part::Words(if number.kind == 5 { "So it arrived whole. This old kind of number (MD5) says nothing about whether somebody changed it on purpose." } else { "So this is exactly the file that number was made for, whole and not changed." }.into()));
                }
                Some(copied) => {
                    parts.push(Part::Head("Not the one you copied".into()));
                    parts.push(Part::Words("So this is another file, or it did not arrive whole. Do not open it if it came from the internet. Get it once more.".into()));
                    parts.push(Part::Words(format!("You copied {}", in_groups(copied))));
                }
                None => {}
            }
            parts.push(Part::Head(number.name().into()));
            parts.push(Part::Words(in_groups(found)));
            parts.push(Part::Soft(if number.copied.is_some() { "Two files with the same number are the same, byte for byte." } else { "Two files with the same number are the same, byte for byte. If a website shows one for its download, copy that one there and open this again. Then the two are compared." }.into()));
            buttons.push(("Copy the number".into(), Act::Do(Do::CopyNumber)));
        }
    }
    Sheet { which: 9, title: format!("The number of {name}"), parts, buttons }
}

fn drive_part(d: &know::Drive) -> Part {
    let so_far = match d.state {
        State::Reading if d.things == 0 => "Its turn comes soon".into(),
        State::Reading => format!("{} so far", say::many(d.things, "thing")),
        State::Checking => format!("{} from last time, being checked", say::many(d.things, "thing")),
        State::Shut => "Windows does not let Speed Files read it".into(),
        State::Known if d.leaves => format!("{}, looked at again when you open a folder", say::many(d.things, "thing")),
        State::Known => format!("{}, always up to date", say::many(d.things, "thing")),
    };
    let mut note = if d.kind.is_empty() { so_far } else { format!("{}. {so_far}", d.kind) };
    if d.state == State::Known {
        if d.closed > 0 {
            note += &format!(". {} closed to your account", if d.closed == 1 { "1 folder is".into() } else { format!("{} folders are", say::count(d.closed)) });
        }
        // Windows counts a little differently, so only a real difference is worth words.
        let rest = d.used.saturating_sub(d.size);
        if rest > 1_000_000_000 && rest > d.used / 20 {
            note += &format!(". Another {} is in use where Windows shows no files, such as in {}restore points", say::size(rest), if d.closed > 0 { "closed folders and " } else { "" });
        }
    }
    let part = if d.used == 0 { 0.0 } else { (d.size as f64 / d.used as f64).min(1.0) as f32 };
    Part::Thing { name: d.name.clone(), note: note + ".", amount: if d.size == 0 { String::new() } else { say::size(d.size) }, bar: (d.state == State::Reading).then_some(part) }
}

/// Room around everything, by how wide the dialog is.
fn edge(w: f32) -> f32 {
    if w < 480.0 { 18.0 } else { 28.0 }
}

const HEAD: Font = Font { size: 20.0, spacing: 0.0, line: 1.3 };

/// Words on as many lines as they need. Gives how tall they are, with what is above them.
#[expect(clippy::too_many_arguments)]
fn write(s: &mut Scene, text: &str, font: Font, colour: Colour, x: f32, y: f32, w: f32, above: f32, draw: bool) -> f32 {
    let words = s.p.words(&wide(text), font, Some((w, 0)));
    if draw {
        s.p.write(&words, x, y + above, colour);
        s.hear_words(rect(x, y + above, words.w, words.h), text);
    }
    above + words.h
}

/// Draws one piece, or only says how tall it is.
fn piece(s: &mut Scene, which: u8, part: &Part, x: f32, y: f32, w: f32, first: bool, draw: bool) -> f32 {
    let (ink, soft) = (s.c.ink, s.c.soft);
    match part {
        Part::Words(text) => write(s, text, PLAIN, ink, x, y, w, if first { 0.0 } else { 8.0 }, draw),
        Part::Soft(text) => write(s, text, SMALL, soft, x, y, w, if first { 0.0 } else { 8.0 }, draw),
        Part::Head(text) => write(s, text, HEAD, ink, x, y, w, if first { 0.0 } else { 20.0 }, draw),
        Part::Bar(part) => {
            let above = if first { 4.0 } else { 14.0 };
            if draw {
                let colours = (s.c.rest, s.c.hand);
                s.bar(rect(x, y + above, w, 14.0), *part, colours);
                s.hear_words(rect(x, y + above, w, 14.0), &format!("{} of 100 done", (part * 100.0) as u32));
            }
            above + 14.0 + 8.0
        }
        Part::Fact(called, answer) => {
            let left = if w < 420.0 { 112.0 } else { 140.0 };
            let above = 6.0;
            let words = s.p.words(&wide(answer), PLAIN, Some((w - left, 1)));
            if draw {
                let title = s.p.words(&wide(called), PLAIN, Some((left - 8.0, 1)));
                s.p.write(&title, x, y + above, soft);
                s.p.write(&words, x + left, y + above, ink);
                s.hear_words(rect(x, y + above, w, words.h), &format!("{called}: {answer}"));
            }
            above + words.h
        }
        Part::Thing { name, note, amount, bar } => {
            let above = if first { 0.0 } else { 12.0 };
            let right = s.p.words(&wide(amount), PLAIN, Some((w * 0.4, 1)));
            let room = if amount.is_empty() { w } else { w - right.w - 20.0 };
            let words = s.p.words(&wide(name), PLAIN, Some((room, 1)));
            let under = (!note.is_empty()).then(|| s.p.words(&wide(note), SMALL, Some((w, 0))));
            let mut tall = above + words.h;
            if draw {
                s.p.write(&words, x, y + above, ink);
                s.p.write(&right, x + w - right.w, y + above, ink);
            }
            if let Some(part) = bar {
                if draw {
                    let colours = (s.c.rest, s.c.hand);
                    s.bar(rect(x, y + tall + 6.0, w, 10.0), *part, colours);
                }
                tall += 20.0;
            }
            if let Some(under) = &under {
                if draw {
                    s.p.write(under, x, y + tall + 1.0, soft);
                }
                tall += under.h + 1.0;
            }
            if draw {
                let all = [&name[..], amount, note].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(". ");
                s.hear_words(rect(x, y + above, w, tall - above), &all);
            }
            tall
        }
        Part::Choice { .. } => choice(s, which, part, x, y, w, draw),
        Part::Secret { n, called, field } => secret(s, *n, called, field, x, y, w, if first { 0.0 } else { 14.0 }, draw),
        Part::Typing { n, called, field, ghost, marks } => typing(s, *n, called, field, ghost, marks, x, y, w, if first { 0.0 } else { 14.0 }, draw),
        Part::Squares { side, dark, says } => squares(s, *side, dark, says, x, y, w, draw),
    }
}

/// The box in front of a line that can be picked, and the room it takes.
const BOX: f32 = 22.0;
const BESIDE: f32 = 36.0;

/// A line that can be pressed. The whole of it, not only the box.
fn choice(s: &mut Scene, which: u8, part: &Part, x: f32, y: f32, w: f32, draw: bool) -> f32 {
    let Part::Choice { on, one, name, note, amount, bar, act, button } = part else { return 0.0 };
    let left = if on.is_some() { BESIDE } else { 0.0 };
    let right = s.p.words(&wide(amount), PLAIN, Some((w * 0.4, 1)));
    let sign = button.as_ref().and_then(|b| crate::signs::in_dialog(which, b.1));
    // The button stands at the end, and all words beside it.
    let taken = button.as_ref().map_or(0.0, |b| s.plate_width(&b.0, sign) + 16.0);
    let room = w - left - taken - if amount.is_empty() { 0.0 } else { right.w + 20.0 };
    let words = s.p.words(&wide(name), PLAIN, Some((room, 1)));
    let under = (!note.is_empty()).then(|| s.p.words(&wide(note), SMALL, Some((w - left - taken, 0))));
    let bars = if bar.is_some() { 18.0 } else { 0.0 };
    let tall = (words.h + bars + under.as_ref().map_or(0.0, |u| u.h + 1.0) + 14.0).max(40.0).round();
    if !draw {
        return tall;
    }
    let r = rect(x - 8.0, y, w + 16.0, tall);
    let (ink, soft) = (s.c.ink, s.c.soft);
    if s.over == Some(*act) {
        s.p.fill(r, s.c.hover);
    }
    let mut top = y + (tall - words.h - bars - under.as_ref().map_or(0.0, |u| u.h + 1.0)) / 2.0;
    if let Some(on) = on {
        let square = rect(x, (top + (words.h - BOX) / 2.0).round(), BOX, BOX);
        if *one {
            s.p.frame(square, 2.0, if *on { s.c.hand } else { soft });
            if *on {
                s.p.fill(rect(square.x + 6.0, square.y + 6.0, BOX - 12.0, BOX - 12.0), s.c.hand);
            }
        } else if *on {
            s.p.fill(square, s.c.hand);
            s.check(square.x + BOX / 2.0, square.y + BOX / 2.0, 1.0, s.c.on);
        } else {
            s.p.frame(square, 2.0, soft);
        }
    }
    s.p.write(&words, x + left, top, ink);
    s.p.write(&right, x + w - right.w, top, ink);
    if on.is_none() && (bar.is_none() || s.over == Some(*act)) {
        s.p.line(x, top + words.baseline + 7.0, words.w, 2.0, ink);
    }
    top += words.h;
    if let Some(part) = bar {
        let colours = (s.c.rest, s.c.hand);
        s.bar(rect(x + left, top + 4.0, w - left, 10.0), *part, colours);
        top += bars;
    }
    if let Some(under) = &under {
        s.p.write(under, x + left, top + 1.0, soft);
    }
    s.show_focus(r, *act, ink);
    s.spot(r, *act);
    if let Some((text, does)) = button {
        s.pen = ink;
        s.plate(x + w - taken + 16.0, y, tall, text, sign, *does, false, taken, s.c.panel);
    }
    let all = [&name[..], amount, note].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(". ");
    s.hear(r, Some(*act), number((*act, name)), Thing { role: match (on, one) { (None, _) => Role::Button, (_, true) => Role::Choice, _ => Role::Tick }, name: all, on: *on, ..Thing::default() });
    tall
}

/// A place to type a password.
#[expect(clippy::too_many_arguments)]
fn secret(s: &mut Scene, n: usize, called: &str, field: &Field, x: f32, y: f32, w: f32, above: f32, draw: bool) -> f32 {
    let title = s.p.words(&wide(called), SMALL, Some((w, 1)));
    let tall = 42.0;
    if draw {
        let act = Act::Secret(n);
        let here = s.keys == act;
        s.p.write(&title, x, y + above, s.c.soft);
        let r = rect(x, (y + above + title.h + 4.0).round(), w, tall);
        s.p.fill(r, s.c.paper);
        s.p.frame(r, if here { 3.0 } else { 2.0 }, if here { s.c.hand } else { s.c.soft });
        let words = s.p.words(field.text(), PLAIN, None);
        // A long one moves along, so the place where you type is always in view.
        let past = (words.caret(field.caret()).0 - (r.w - 28.0)).max(0.0);
        s.p.clip(rect(r.x + 8.0, r.y, r.w - 16.0, r.h));
        let (pen, ground) = (std::mem::replace(&mut s.pen, s.c.paper_ink), s.c.paper);
        s.typing(&words, field, r.x + 12.0 - past, r.y + (r.h - words.h) / 2.0, PLAIN.size, ground, here, r.x + 10.0);
        s.pen = pen;
        s.p.unclip();
        s.spot(r, act);
        // What is typed is never read aloud.
        s.hear(r, Some(act), number((act, called)), Thing { role: Role::Field, name: called.into(), ..Thing::default() });
    }
    above + title.h + 4.0 + tall
}

/// What can be said in a sentence, each with its colour. All of them are light, so the words on them stay easy to read.
const SAID: [(Mark, &str, Colour); 4] = [(Mark::Does, "What to do", 0x8DB9FF), (Mark::Which, "Which files", 0x5FD68C), (Mark::Place, "Folders", 0xFFC61A), (Mark::When, "When", 0xC9A8FF)];

/// The colours and what they mean, in as many lines as they need.
fn said(s: &mut Scene, x: f32, y: f32, w: f32, draw: bool) -> f32 {
    const SQUARE: f32 = 13.0;
    let (mut left, mut top, mut tall) = (0.0, 0.0, 0.0);
    for (_, name, colour) in SAID {
        let words = s.p.words(&wide(name), SMALL, None);
        let all = SQUARE + 7.0 + words.w;
        if left > 0.0 && left + all > w {
            (left, top) = (0.0, top + words.h + 2.0);
        }
        if draw {
            let square = rect(x + left, (y + top + (words.h - SQUARE) / 2.0).round(), SQUARE, SQUARE);
            s.p.fill(square, colour);
            s.p.write(&words, x + left + SQUARE + 7.0, y + top, s.c.soft);
        }
        left += all + 20.0;
        tall = top + words.h;
    }
    tall
}

/// A place to type a sentence.
#[expect(clippy::too_many_arguments)]
fn typing(s: &mut Scene, n: usize, called: &str, field: &Field, ghost: &str, marks: &[(Range<usize>, Mark)], x: f32, y: f32, w: f32, above: f32, draw: bool) -> f32 {
    let title = s.p.words(&wide(called), SMALL, Some((w, 1)));
    let words = s.p.words(field.text(), PLAIN, Some((w - 26.0, 0)));
    // Two lines from the start, so that it looks like a place for a whole sentence.
    let line = PLAIN.size * PLAIN.line;
    let tall = (words.h.max(line * 2.0) + 20.0).round();
    if draw {
        let act = Act::Secret(n);
        let here = s.keys == act;
        s.p.write(&title, x, y + above, s.c.soft);
        let r = rect(x, (y + above + title.h + 4.0).round(), w, tall);
        s.p.fill(r, s.c.paper);
        s.p.frame(r, if here { 3.0 } else { 2.0 }, if here { s.c.hand } else { s.c.soft });
        let (left, top) = (r.x + 12.0, r.y + 10.0);
        let (pen, ground) = (std::mem::replace(&mut s.pen, s.c.paper_ink), s.c.paper);
        if field.is_empty() {
            let ghost = s.p.words(&wide(ghost), PLAIN, Some((w - 26.0, 2)));
            s.p.write(&ghost, left, top, mix(s.pen, ground, 0.45));
        }
        for (at, mark) in marks {
            match SAID.iter().find(|said| said.0 == *mark) {
                // A contrast theme has no colours to spare, so it gets a line.
                Some(_) if s.c.edges => s.marked(&words, at.clone(), left, top, s.c.hand, true),
                Some(said) => s.marked(&words, at.clone(), left, top, said.2, false),
                None => s.marked(&words, at.clone(), left, top, if s.c.edges { s.c.ink } else { 0xE5261F }, true),
            }
        }
        s.typing(&words, field, left, top, PLAIN.size, ground, here, r.x + 10.0);
        s.pen = pen;
        s.typed = Some((words, left, top));
        s.spot(r, act);
        s.hear(r, Some(act), number((act, called)), Thing { role: Role::Field, name: called.into(), value: text(field.text()), more: if field.is_empty() { format!("Such as: {ghost}") } else { String::new() }, ..Thing::default() });
    }
    let above = above + title.h + 4.0 + tall + 8.0;
    // In a contrast theme all of them would look the same.
    above + if s.c.edges { 0.0 } else { said(s, x, y + above, w, draw) + 6.0 }
}

/// How tall the squares are drawn. A phone reads them best on white, with white around them.
fn squares(s: &mut Scene, side: usize, dark: &[bool], says: &str, x: f32, y: f32, w: f32, draw: bool) -> f32 {
    let one = (260.0 / (side + 8) as f32).floor().max(3.0);
    let all = one * (side + 8) as f32;
    if draw {
        let r = rect((x + (w - all) / 2.0).round(), y.round() + 8.0, all, all);
        s.p.fill(r, 0xFFFFFF);
        for (n, _) in dark.iter().enumerate().filter(|d| *d.1) {
            s.p.fill(rect(r.x + (n % side + 4) as f32 * one, r.y + (n / side + 4) as f32 * one, one, one), 0x000000);
        }
        s.hear_words(r, says);
    }
    all + 16.0
}

/// Draws the dialog on top of everything.
pub fn draw(s: &mut Scene, sheet: &Sheet, shown: &mut Shown, w: f32, h: f32) {
    let dw = (w - 24.0).min(600.0);
    let edge = edge(dw);
    let inner = dw - edge * 2.0;
    let big = if dw < 480.0 { 25.0 } else { 30.0 };
    let title = s.p.words(&wide(&sheet.title), Font { size: big, spacing: -0.02, line: 1.12 }, Some((inner, 3)));
    // The buttons stand side by side, on as many lines as they need. One that ends what is going on says so.
    let sign = |s: &Scene, (text, act): &(String, Act)| if text.starts_with("Stop") { Some(crate::drawings::sign::STOP) } else { crate::signs::in_dialog(sheet.which, *act).or(s.sign_on(*act)) };
    let mut lines = vec![(0.0f32, 0usize)];
    let widths: Vec<f32> = sheet.buttons.iter().map(|b| s.plate_width(&b.0, sign(s, b)).min(inner)).collect();
    for wide in &widths {
        let last = lines.last_mut().expect("there is always one");
        if last.1 > 0 && last.0 + wide > inner {
            lines.push((wide + GAP, 1));
        } else {
            *last = (last.0 + wide + GAP, last.1 + 1);
        }
    }
    let foot = TALL * lines.len() as f32 + 16.0;
    let above = edge - 4.0 + title.h + 14.0;
    let body: f32 = sheet.parts.iter().enumerate().map(|(n, p)| piece(s, sheet.which, p, 0.0, 0.0, inner, n == 0, false)).sum();
    let most = (h - 24.0).max(120.0);
    // While somebody types, it must not grow under their eyes with every word.
    let least = if sheet.parts.iter().any(|p| matches!(p, Part::Typing { .. })) { 600.0 } else { 0.0 };
    let tall = (above + body + 24.0 + foot).max(shown.tall).max(least).min(most).round();
    shown.tall = tall;
    let r = rect(((w - dw) / 2.0).round(), ((h - tall) * 0.42).max(12.0).round(), dw, tall);

    // It comes down like a menu, and stands still after a tenth of a second.
    let part = ease(shown.since, 0.13, s.motion);
    s.more |= part < 1.0;
    let seen = rect(r.x, r.y, r.w, r.h * part);
    s.spot(r, Act::Sheet);
    s.p.clip(seen);
    s.p.fill(r, s.c.ground);
    s.inside = s.hear(r, Some(Act::Sheet), number("dialog"), Thing { role: Role::Dialog, name: sheet.title.clone(), ..Thing::default() });
    let left = r.x + edge;
    s.p.write(&title, left - title.air().clamp(-4.0, 4.0), r.y + edge - 4.0, s.c.ink);

    let view = rect(r.x + 4.0, r.y + above, r.w - 8.0, (r.bottom() - foot - r.y - above).max(0.0));
    shown.far = (body + 20.0 - view.h).max(0.0);
    if std::mem::take(&mut shown.follow) {
        // The line the keys are on comes into view.
        let mut at = 0.0;
        for (n, part) in sheet.parts.iter().enumerate() {
            let tall = piece(s, sheet.which, part, 0.0, 0.0, inner, n == 0, false);
            if matches!(part, Part::Choice { act, .. } if s.focus == Some(*act)) || matches!(part, Part::Secret { n, .. } | Part::Typing { n, .. } if s.keys == Act::Secret(*n)) {
                shown.scroll = shown.scroll.min(at).max(at + tall + 8.0 - view.h);
            }
            at += tall;
        }
    }
    shown.scroll = shown.scroll.clamp(0.0, shown.far);
    shown.view = view;
    let room = std::mem::replace(&mut s.room, view);
    s.p.clip(view);
    let mut y = (view.y - shown.scroll).round();
    for (n, part) in sheet.parts.iter().enumerate() {
        y += piece(s, sheet.which, part, left, y, inner, n == 0, true);
    }
    s.p.unclip();
    s.room = room;
    shown.typed = s.typed.take();
    if shown.far > 0.0 {
        let handle = (view.h * view.h / (view.h + shown.far)).max(36.0).min(view.h);
        let top = view.y + (view.h - handle) * shown.scroll / shown.far;
        shown.handle = (top, handle);
        scroll_bar(s, Act::Rail, r.right() - 16.0, top, handle, rect(r.right() - 26.0, view.y, 22.0, view.h));
    }

    // What can be answered stands on the colour of the line at the bottom of the window.
    let ground = rect(r.x, r.bottom() - foot, r.w, foot);
    s.p.fill(ground, s.c.panel);
    if s.c.edges {
        s.p.line(r.x, ground.y + 2.0, r.w, 2.0, s.c.ink);
    }
    let (mut x, mut y) = (left, ground.y + 6.0);
    for (button, one) in sheet.buttons.iter().zip(&widths) {
        if x > left && x + one > left + inner {
            (x, y) = (left, y + TALL);
        }
        s.plate(x, y, TALL, &button.0, sign(s, button), button.1, false, inner, s.c.ground);
        x += one + GAP;
    }
    s.inside = 0;
    s.p.unclip();
    s.p.frame(seen, 4.0, s.c.hand);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reason_comes_with_what_helps() {
        let who = ["Word".to_string(), "Excel".to_string(), "Paint".to_string()];
        assert_eq!([&who[..0], &who[..1], &who[..2], &who[..]].map(app_names), ["another app", "Word", "Word and Excel", "Word, Excel and Paint"]);
        assert_eq!(why_and_help(Why::InUse, &who[..1]), ("Open in Word".into(), "Close it in Word, then try again.".into()));
        assert_eq!(why_and_help(Why::NoRoom(2_000_000_000, 0), &[]).1, "It needs 2.0 GB, and nothing is free. Make some room there, then try again.");
        // A number nobody knows is explained by Windows itself.
        let (_, help) = why_and_help(Why::Other(1117), &[]);
        assert!(help.starts_with("In its own words: ") && help.ends_with("The number for it is 1117."), "{help}");
        // What is already safe in its new place is never moved once more.
        assert!(may_work_later(Why::InUse) && !may_work_later(Why::OldOneStays) && !may_work_later(Why::NotHere));
    }

    #[test]
    fn what_goes_is_counted_from_the_biggest() {
        let name = |n: &str| n.encode_utf16().collect::<Vec<u16>>();
        let mut index = Index::new(&["C:"]);
        let mut listing = speed_base::index::Listing::default();
        (1..=7u64).for_each(|n| listing.push(&name(&format!("{n}.txt")), n * 1000, 1, 0));
        let top = index.inside(speed_base::index::TOP).next().unwrap();
        index.add(top, &listing).unwrap();
        let parts = Counted::new(&index, (1..=7).map(|n| name(&format!(r"C:\{n}.txt")))).parts();
        assert_eq!(parts.len(), SOME + 1);
        assert_eq!(parts[0], Part::Thing { name: "7.txt".into(), note: String::new(), amount: "7 KB".into(), bar: None });
        assert_eq!(parts[SOME], Part::Soft("And 2 more, 28 KB in all.".into()));
    }
}
