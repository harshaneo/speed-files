//! Picking things, and moving, copying, renaming and deleting them. What really changes files is in the part called
//! `change`; here is what the person does and what they are told.

use crate::elsewhere::{From, in_zip, is_far, is_phone, is_zip};
use crate::field::Field;
use crate::page::{Body, HOW_FAR, Place, SINCE, SIZES, SOUGHT, Since, Sought, WHERE};
use crate::kinds::{self, Icon, Kind};
use crate::say;
use crate::{Act, Files, Look, Pane, page};
use speed_base::index::{FOLDER, Id, Index, TOP};
use speed_base::shelf::Shelf;
use crate::more::More;
use speed_change::{Done, History, Job, NameTrouble, Path, Progress, Rules, Step, Taken, Trouble, Why, ending_at, is_in, join, name_of, parent, run, take_out_drive, tops, trouble_with_name};
use speed_window::{Event, Fate, Held, Load, Rect, Words, copy_files, copy_text, forget_files, has_files, key, open_with, run_as_admin, paste_files, wide};
use std::collections::{HashSet, VecDeque};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// Things that can be done, from a button, the menu or the keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Do {
    Open,
    /// As big as the window.
    Big,
    InTab,
    Move,
    Copy,
    Rename,
    /// To the recycle bin.
    Delete,
    /// Lets the person choose the app.
    OpenWith,
    /// Runs a program as an administrator.
    Admin,
    /// All there is to know about it, or what is in it again.
    Details,
    ReadOnly(bool),
    /// What other apps and Windows can do with it, one of those, and the wait for them.
    Others,
    Other(usize),
    Wait,
    NewFolder,
    NewFile,
    /// The address of a thing, for another app.
    CopyPath,
    /// Keep a folder in the side panel, or take it off again.
    Pin,
    Unpin,
    /// Whether hidden things show.
    Hidden(bool),
    Pack,
    Unpack,
    /// Goes to the folder a thing is in.
    Show,
    /// Every press picks one more, until that is ended again.
    PickMore,
    /// The menu of what is in the hand.
    More,
    /// Goes to this row.
    Jump(usize),
    Look(Look),
    /// New things take the names they wanted.
    Replace,
    /// So that a USB drive can be pulled out.
    TakeOut,
    Kind(Option<Sought>),
    Time(Option<Since>),
    Size(u64),
    Inside(bool),
    Here(bool),
    /// The biggest files in it, however deep.
    Biggest,
    /// Put what is being carried into the folder on the screen.
    Put,
    Undo,
    Redo,
    PickAll,
    Clear,
    Cancel,
    Stop,
    ForGood,
    Keep,
    StopAndClose,
}

/// Taken along, until the person says where it belongs.
pub struct Carry {
    pub what: Vec<Path>,
    pub copy: bool,
}

pub struct Drag {
    pub what: Vec<Path>,
    pub copy: bool,
    /// Where it would go now, and what on the screen stands for that.
    pub to: Option<(Path, Act)>,
    from: (f32, f32),
    /// Waiting over a tab opens it.
    tab: Option<(usize, Instant)>,
    /// They come from another app.
    foreign: bool,
    /// They were taken out of the window, so Windows says where the mouse is.
    out: bool,
    /// Outside of the window right now.
    away: bool,
    /// Whether the person can choose between moving and copying.
    choice: bool,
}

/// The dragged words after they were let go: into their new place, or back to where they came from.
pub struct Flight {
    pub words: String,
    pub icon: Icon,
    pub from: (f32, f32),
    pub to: (f32, f32),
    pub since: Instant,
    pub landed: bool,
}

pub struct Menu {
    pub what: Vec<Path>,
    pub items: Vec<(String, &'static str, Do)>,
    /// The corner it opens from.
    pub at: (f32, f32),
    pub on: Option<usize>,
    pub since: Instant,
}

/// A name that is being changed, in its place.
pub struct Naming {
    pub path: Path,
    /// All that get the same name, with numbers. Empty if it is only one.
    pub many: Vec<Path>,
    folder: bool,
    pub field: Field,
    /// As it was drawn, to know which letter was clicked.
    pub words: Option<(Words, f32, f32)>,
    /// A letter was typed that no name can have.
    pub refused: Option<Instant>,
}

pub struct Busy {
    pub progress: Arc<Progress>,
    pub words: String,
    pub since: Instant,
}

/// Something only the person can decide.
pub enum Ask {
    ForGood(Vec<Path>, String),
    Close,
}

/// Something to be done as soon as what came before it is done. What there is to undo is only known by then.
enum Next {
    Do(Job),
    Undo,
    Redo,
}

#[derive(Default)]
pub struct Hands {
    pub carry: Option<Carry>,
    /// Where the button went down on something that could be dragged.
    press: Option<(f32, f32)>,
    pub drag: Option<Drag>,
    pub flight: Option<Flight>,
    pub menu: Option<Menu>,
    more: More,
    pub naming: Option<Naming>,
    pub busy: Option<Busy>,
    line: VecDeque<Next>,
    results: Arc<Mutex<Vec<(Job, Done)>>>,
    pub history: History,
    /// What is said now is about the last thing done, so it can be undone, or done again, right there.
    offer: Option<Do>,
    /// What got a number just now, and could have the name it wanted.
    taken: Vec<Taken>,
    pub ask: Option<Ask>,
    /// What just arrived. Its line lights up for a moment.
    pub fresh: HashSet<Path>,
    pub fresh_since: Option<Instant>,
    /// Bring this into view as soon as it is on the page, and maybe start naming it.
    wish: Option<(Path, bool)>,
    /// What was picked last, so its check draws itself.
    pub ticked: Option<(Path, Instant)>,
    /// Close as soon as the last job has stopped.
    closing: bool,
}

impl Hands {
    /// Taken along right now, so it is shown pale where it still is.
    pub fn is_away(&self, path: &Path) -> bool {
        self.drag.as_ref().is_some_and(|d| !d.copy && d.what.contains(path)) || self.carry.as_ref().is_some_and(|c| !c.copy && c.what.contains(path))
    }

    /// Whether any row has to be looked at more closely while drawing.
    pub fn cares(&self) -> bool {
        self.drag.is_some() || self.carry.is_some() || self.naming.is_some() || self.ticked.is_some() || !self.fresh.is_empty()
    }
}

/// What the bar at the bottom says, and what can be answered.
pub struct Strip {
    pub words: String,
    pub buttons: Vec<(String, Act)>,
    /// How much is done, from 0 to 1.
    pub part: Option<f32>,
}

const UNPIN: &str = "Take it off the side";

fn text(path: &[u16]) -> String {
    String::from_utf16_lossy(path)
}

/// "plan.txt", or "3 things".
fn called(what: &[Path]) -> String {
    if let [one] = what { text(name_of(one)) } else { say::many(what.len(), "thing") }
}

fn reason(why: Why) -> String {
    match why {
        Why::NotHere => "it is not there any more".into(),
        Why::NoPlace => "the folder it should go to is not there any more".into(),
        Why::AlreadyThere => "it is already here".into(),
        Why::InsideItself => "a folder cannot go inside itself".into(),
        Why::Needed => "Windows needs it where it is".into(),
        Why::Taken => "something else here has that name".into(),
        Why::BadName => "Windows cannot use that name".into(),
        Why::InUse => "it is open in another app".into(),
        Why::NotAllowed => "Windows does not allow it".into(),
        Why::ReadOnlyDrive => "that drive can only be read".into(),
        Why::NoRoom(0, _) => "there is not enough room".into(),
        Why::NoRoom(needed, free) => format!("it needs {}, and only {} is free", say::size(needed), if free == 0 { "nothing".into() } else { say::size(free) }),
        Why::TooBigForDrive => "that drive cannot hold a file this big".into(),
        Why::NoBin => "this drive has no recycle bin".into(),
        Why::TooBigForBin => "it is too big for the recycle bin".into(),
        Why::BinCannot => "the recycle bin cannot hold a name like this".into(),
        Why::Changed => "it changed while it was being copied".into(),
        Why::OldOneStays => "the old one could not be taken away".into(),
        Why::NotEmpty => "there is something in it now".into(),
        Why::Drive => "it is a whole drive".into(),
        Why::Stopped => "you stopped it".into(),
        Why::Damaged => "the zip is damaged".into(),
        Why::Locked => "it needs a password, and Speed Files cannot ask for one yet".into(),
        Why::OtherZip => "it is packed in a way that Speed Files does not know".into(),
        Why::Other(n) => format!("Windows says no, with number {n}"),
    }
}

/// "plan.txt stayed where it was: it is open in another app."
fn trouble(all: &[Trouble]) -> String {
    let Some(first) = all.first() else { return String::new() };
    let name = text(name_of(&first.path));
    if first.why == Why::OldOneStays {
        return format!("{name} is safe in its new place, but {}, so it is in both.", reason(first.why));
    }
    match all.len() {
        1 => format!("{name} stayed where it was: {}.", reason(first.why)),
        n if all.iter().all(|t| t.why == first.why) => format!("{} stayed where they were. For each: {}.", say::many(n, "thing"), reason(first.why)),
        n => format!("{} stayed where they were. The first is {name}: {}.", say::many(n, "thing"), reason(first.why)),
    }
}

fn place_name(path: &[u16]) -> String {
    text(name_of(path))
}

/// The same for things that stay where they are anyway: "plan.txt was not packed: it is open in another app."
fn not_done(all: &[Trouble], what: &str) -> String {
    let Some(first) = all.first() else { return String::new() };
    let name = text(name_of(&first.path));
    match all.len() {
        1 => format!("{name} was not {what}: {}.", reason(first.why)),
        n => format!("{} were not {what}. The first is {name}: {}.", say::many(n, "thing"), reason(first.why)),
    }
}

/// Why nothing came of a job, for whoever only wanted one thing of it.
pub fn trouble_with(job: &Job, done: &Done) -> String {
    match outcome(job, done) {
        words if words.is_empty() => "That did not work.".into(),
        words => words,
    }
}

/// What is being done, for the bar at the bottom.
fn doing(job: &Job) -> String {
    match job {
        Job::RenameMany { what, .. } => format!("Changing {}", say::many(what.len(), "name")),
        Job::NewFile { .. } => "Making a file".into(),
        Job::Replace { .. } => "Replacing the old one".into(),
        Job::Pack { what, .. } => format!("Packing {}", called(what)),
        Job::Unpack { zip, .. } => format!("Unpacking {}", place_name(zip)),
        Job::Fetch { what, into } => format!("Copying {} from the phone to {}", say::many(what.len(), "thing"), place_name(into)),
        Job::Send { what, .. } => format!("Copying {} to the phone", called(what)),
        Job::Move { what, into } => format!("Moving {} to {}", called(what), place_name(into)),
        Job::Copy { what, into } => format!("Copying {} to {}", called(what), place_name(into)),
        Job::Delete { what } => format!("Putting {} in the recycle bin", called(what)),
        Job::DeleteForGood { what } => format!("Deleting {}", called(what)),
        Job::Rename { .. } => "Changing the name".into(),
        Job::NewFolder { .. } => "Making a folder".into(),
        Job::ReadOnly { .. } => "Changing it".into(),
        Job::Undo { .. } => "Putting it back".into(),
        Job::Redo { .. } => "Doing it again".into(),
    }
}

/// What can be run as an administrator.
fn is_program(name: &[u16]) -> bool {
    let name = text(name).to_lowercase();
    [".exe", ".bat", ".cmd", ".com", ".msc", ".lnk"].iter().any(|end| name.ends_with(end))
}

/// What came of it, in words. Empty if the page itself shows it well enough.
fn outcome(job: &Job, done: &Done) -> String {
    let news: Vec<&Path> = done.steps.iter().map(|s| match s { Step::Moved { to, .. } | Step::Copied { to } => to, Step::Binned { from, .. } => from, Step::Made { at } | Step::Removed { at } | Step::ReadOnly { at, .. } => at }).collect();
    let (n, are) = (news.len(), if news.len() == 1 { "is" } else { "are" });
    let names = match news[..] {
        [one] => text(name_of(one)),
        _ => say::many(n, "thing"),
    };
    let mut words: Vec<String> = Vec::new();
    match job {
        Job::Move { into, .. } if n > 0 => words.push(format!("{names} {are} now in {}.", place_name(into))),
        Job::Copy { into, .. } if n > 0 => words.push(if n == 1 { format!("A copy of {names} is now in {}.", place_name(into)) } else { format!("Copies of {names} are now in {}.", place_name(into)) }),
        Job::Delete { .. } if n > 0 => words.push(format!("{names} {are} in the recycle bin.")),
        Job::DeleteForGood { .. } if done.count > 0 => words.push(format!("{} {} gone.", say::many(done.count, "thing"), if done.count == 1 { "is" } else { "are" })),
        Job::RenameMany { .. } if n > 0 => words.push(format!("{} {} a new name.", say::many(n, "thing"), if n == 1 { "has" } else { "have" })),
        Job::Replace { .. } if n > 0 => {
            let moved: Vec<&Path> = done.steps.iter().filter_map(|s| if let Step::Moved { to, .. } = s { Some(to) } else { None }).collect();
            words.push(match moved[..] {
                [one] => format!("The new {} has the name now. The old one is in the recycle bin.", text(name_of(one))),
                _ => format!("{} have their names now. The old ones are in the recycle bin.", say::many(moved.len(), "new thing")),
            });
        }
        Job::Pack { .. } if n > 0 => words.push(format!("{names} is ready.")),
        Job::Unpack { into, .. } | Job::Fetch { into, .. } if n > 0 => words.push(format!("{names} {are} now in {}.", place_name(into))),
        Job::Send { .. } if done.count > 0 => words.push(format!("{} copied to the phone. What is here stays here.", say::many(done.count, "thing"))),
        Job::Rename { what, .. } if n > 0 => words.push(format!("{} is now called {names}.", text(name_of(what)))),
        Job::ReadOnly { on: true, .. } if n > 0 => words.push(format!("{names} {are} read only now, so nobody changes {} by mistake.", if n == 1 { "it" } else { "them" })),
        Job::ReadOnly { .. } if n > 0 => words.push(format!("{names} can be changed again.")),
        Job::Undo { .. } if done.count > 0 => words.push("Back as it was.".into()),
        Job::Redo { .. } if done.count > 0 => words.push("Done again.".into()),
        _ => {}
    }
    if done.numbered > 0 && !matches!(job, Job::NewFolder { .. } | Job::NewFile { .. }) {
        words.push(if done.numbered == 1 { "One name was taken, so it got a number.".into() } else { format!("{} names were taken, so they got numbers.", say::count(done.numbered)) });
    }
    if done.stopped {
        words.push(match job {
            Job::Pack { .. } => "Stopped. No zip was made.".into(),
            Job::Unpack { .. } | Job::Fetch { .. } | Job::Send { .. } => "Stopped. The rest was left out.".into(),
            _ if n == 0 => "Stopped. Everything is where it was.".into(),
            _ => "Stopped. The rest is where it was.".into(),
        });
    }
    if !done.troubles.is_empty() {
        words.push(match job {
            Job::Rename { .. } if done.troubles[0].why == Why::Taken => "Something else here has that name already.".into(),
            Job::NewFolder { .. } => format!("No folder was made: {}.", reason(done.troubles[0].why)),
            Job::NewFile { .. } => format!("No file was made: {}.", reason(done.troubles[0].why)),
            Job::RenameMany { .. } => not_done(&done.troubles, "renamed"),
            Job::Replace { .. } => not_done(&done.troubles, "replaced"),
            Job::Pack { .. } => format!("No zip was made: {}.", reason(done.troubles[0].why)),
            Job::Unpack { .. } => not_done(&done.troubles, "unpacked"),
            Job::Fetch { .. } | Job::Send { .. } => not_done(&done.troubles, "copied"),
            Job::DeleteForGood { .. } => not_done(&done.troubles, "deleted"),
            Job::Undo { .. } | Job::Redo { .. } if done.troubles[0].why == Why::OldOneStays => trouble(&done.troubles),
            Job::Undo { .. } => format!("{} could not go back: {}.", text(name_of(&done.troubles[0].path)), reason(done.troubles[0].why)),
            Job::Redo { .. } => format!("It did not work again for {}: {}.", text(name_of(&done.troubles[0].path)), reason(done.troubles[0].why)),
            _ => trouble(&done.troubles),
        });
    }
    words.join(" ")
}

/// The folders that look different after a job.
fn touched(job: &Job, done: &Done) -> Vec<Path> {
    let mut folders: Vec<Path> = Vec::new();
    let mut add = |path: &[u16]| {
        if let Some(up) = parent(path)
            && !folders.iter().any(|f| f == up)
        {
            folders.push(up.to_vec());
        }
    };
    let steps = done.steps.iter().chain(if let Job::Undo { steps } | Job::Redo { steps } = job { &steps[..] } else { &[] });
    for step in steps {
        match step {
            Step::Moved { from, to } => [from, to].into_iter().for_each(|p| add(p)),
            Step::Copied { to: at } | Step::Binned { from: at, .. } | Step::Made { at } | Step::Removed { at } | Step::ReadOnly { at, .. } => add(at),
        }
    }
    done.troubles.iter().for_each(|t| add(&t.path));
    if let Job::DeleteForGood { what } = job {
        what.iter().for_each(|p| add(p));
    }
    folders
}

impl Pane {
    /// The places on This PC stay where they are, and so do drives.
    pub fn can_pick(&self, row: usize) -> bool {
        self.page.rows.get(row).is_some_and(|r| r.drive.is_none() && r.extra.is_none() && self.page.body == Body::List)
    }

    /// Only while the page is of the same age as the list, or its numbers mean something else.
    pub fn row_path(&self, index: &Index, row: usize) -> Option<Path> {
        let row = self.page.rows.get(row).filter(|r| r.extra.is_none())?;
        Some(page::path(self.page.index(index), row.id))
    }

    pub fn let_go(&mut self) {
        self.picked.clear();
        self.picked_size = 0;
        self.anchor = None;
        self.picking = false;
    }

    /// Drops what is not on the page any more, and adds up the rest.
    pub fn recount(&mut self, index: &Index) {
        if self.picked.is_empty() {
            return;
        }
        let index = self.page.index(index);
        let on_page: HashSet<Id> = self.page.rows.iter().map(|r| r.id).collect();
        let mut size = 0;
        self.picked.retain(|path| {
            let id = index.lookup(path).filter(|id| on_page.contains(id));
            size += id.map_or(0, |id| index.get(id).size);
            id.is_some()
        });
        self.picked_size = size;
    }

    /// The folder on this side, if it is one that things can be put into.
    pub fn folder(&self) -> Option<Path> {
        // A PC only has shared folders, and a phone only has its storages.
        let whole = |at: &[u16]| is_far(at) && !at[2..].contains(&92);
        match &self.place {
            Place::At(at) if !self.finding() && !whole(at) => Some(at.clone()),
            _ => None,
        }
    }

    /// The same, but only where new things can be made.
    pub fn made_in(&self) -> Option<Path> {
        self.folder().filter(|f| !is_phone(f))
    }

    /// What the page on the screen is of, as other apps would write it.
    pub fn address(&self) -> Option<Path> {
        match &self.place {
            _ if self.finding() => None,
            Place::At(at) => Some(at.clone()),
            Place::Zip(zip, inside) if inside.is_empty() => Some(zip.clone()),
            Place::Zip(zip, inside) => Some(join(zip, inside)),
            _ => None,
        }
    }
}

impl Files {
    fn pane(&self) -> &Pane {
        &self.tabs[self.tab].panes[self.at()]
    }

    pub fn path_of_row(&self, pane: usize, row: usize) -> Option<(Path, bool)> {
        let index = self.shelf.index.read().unwrap();
        let id = self.row_id(&index, pane, row)?;
        let index = self.tabs[self.tab].panes[pane].page.index(&index);
        Some((page::path(index, id), index.get(id).is(FOLDER)))
    }

    /// Whether something is a folder, as far as the page or the list knows it.
    fn is_folder(&self, path: &[u16]) -> bool {
        self.is_folder_in(&self.shelf.index.read().unwrap(), self.at(), path)
    }

    /// The same, for whoever has the list open already.
    fn is_folder_in(&self, index: &Index, pane: usize, path: &[u16]) -> bool {
        let index = self.tabs[self.tab].panes[pane].page.index(index);
        index.lookup(path).is_some_and(|id| index.get(id).is(FOLDER))
    }

    /// What the keys mean right now: what is picked, or else what is in the hand, if that is where the keys are.
    fn what(&self) -> Vec<Path> {
        let pane = self.pane();
        let on_row = pane.touched && matches!(self.focus, Act::Row(p, _) if p == self.at());
        if pane.picked.is_empty() && !(on_row && pane.can_pick(pane.held)) { Vec::new() } else { self.in_hand() }
    }

    /// What is in the hand, whatever it is.
    pub fn in_hand(&self) -> Vec<Path> {
        self.in_hand_of(&self.shelf.index.read().unwrap(), self.at())
    }

    pub fn in_hand_of(&self, index: &Index, pane: usize) -> Vec<Path> {
        let pane = &self.tabs[self.tab].panes[pane];
        if !pane.picked.is_empty() {
            return tops(pane.picked.iter().cloned().collect());
        }
        if pane.picking {
            return Vec::new();
        }
        match pane.page.extra(pane.held).map(|e| &e.place) {
            Some(Place::At(at)) => vec![at.clone()],
            Some(_) => Vec::new(),
            None if pane.page.age != self.shelf.age() && pane.page.own.is_none() => pane.card_path().into_iter().collect(),
            None => pane.row_path(index, pane.held).into_iter().collect(),
        }
    }

    pub fn do_in_hand(&mut self, act: Do) {
        let what = self.in_hand();
        self.do_to(act, what);
    }

    /// The folder on the other side, when both are on the screen.
    fn other_folder(&self) -> Option<Path> {
        self.other_folder_of(self.at())
    }

    fn other_folder_of(&self, pane: usize) -> Option<Path> {
        let tab = &self.tabs[self.tab];
        (tab.panes.len() == 2).then(|| tab.panes[1 - pane].folder()).flatten()
    }

    pub fn tell(&mut self, words: impl Into<String>) {
        self.said = words.into();
        self.hands.offer = None;
        self.hands.taken.clear();
        self.window.redraw();
    }

    // ---------- Picking ----------

    /// Picks a row or lets go of it. With `range`, everything from the last one to here.
    pub fn pick(&mut self, pane: usize, row: usize, range: bool) {
        let shelf = self.shelf.clone();
        let index = shelf.index.read().unwrap();
        if self.row_id(&index, pane, row).is_none() || !self.tabs[self.tab].panes[pane].can_pick(row) {
            return;
        }
        self.turn_to(pane);
        let me = &mut self.tabs[self.tab].panes[pane];
        let from = me.anchor.filter(|&a| range && a < me.page.rows.len());
        let Some(path) = me.row_path(&index, row) else { return };
        if let Some(from) = from {
            for n in from.min(row)..=from.max(row) {
                if me.can_pick(n) {
                    me.picked.extend(me.row_path(&index, n));
                }
            }
        } else {
            if !me.picked.remove(&path) {
                me.picked.insert(path.clone());
            }
            me.anchor = Some(row);
        }
        me.recount(&index);
        self.hands.ticked = Some((path, Instant::now()));
        self.said.clear();
        self.window.redraw();
    }

    /// Shift and an arrow: exactly what lies between where it started and here.
    pub fn stretch(&mut self, from: Option<usize>) {
        let Act::Row(pane, row) = self.focus else { return };
        let shelf = self.shelf.clone();
        let index = shelf.index.read().unwrap();
        if self.row_id(&index, pane, row).is_none() {
            return;
        }
        let me = &mut self.tabs[self.tab].panes[pane];
        let start = *me.anchor.get_or_insert(from.unwrap_or(row));
        me.picked = (start.min(row)..=start.max(row)).filter(|&n| me.can_pick(n)).filter_map(|n| me.row_path(&index, n)).collect();
        me.recount(&index);
        self.said.clear();
        self.window.redraw();
    }

    fn pick_all(&mut self) {
        let shelf = self.shelf.clone();
        let index = shelf.index.read().unwrap();
        if self.me().page.age != shelf.age() {
            return;
        }
        let me = self.me();
        me.picked = (0..me.page.rows.len()).filter(|&n| me.can_pick(n)).filter_map(|n| me.row_path(&index, n)).collect();
        me.recount(&index);
        self.said.clear();
        self.window.redraw();
    }

    // ---------- The menu ----------

    /// Everything that can be done with these things. Without any, it is about the page.
    pub fn items(&self, index: &Index, i: usize, what: &[Path], on_row: bool) -> Vec<(String, &'static str, Do)> {
        let pane = &self.tabs[self.tab].panes[i];
        if on_row && (what.is_empty() || (pane.picked.is_empty() && pane.page.extra(pane.held).is_some())) {
            // A place that is not on the drives: a phone, another PC, or a folder that is not there right now.
            let mut items = Vec::new();
            if let Some(at) = what.first() {
                items.push(("Open".to_string(), "Enter", Do::Open));
                if self.view.pins.contains(at) {
                    items.push((UNPIN.into(), "", Do::Unpin));
                }
            }
            return items;
        }
        let mut items: Vec<(String, &'static str, Do)> = Vec::new();
        let mut add = |text: &str, keys: &'static str, act: Do| items.push((text.into(), keys, act));
        let from = pane.page.from();
        if what.is_empty() {
            if pane.made_in().is_some() {
                add("New folder", "Ctrl Shift N", Do::NewFolder);
                add("New file", "", Do::NewFile);
            }
            if pane.folder().is_some() && (self.hands.carry.is_some() || has_files()) {
                add("Put it here", "Ctrl V", Do::Put);
            }
            if matches!(pane.place, Place::Zip(..)) {
                add("Unpack all of it", "", Do::Unpack);
            }
            if self.hands.history.can_undo() {
                add("Undo", "Ctrl Z", Do::Undo);
            }
            if self.hands.history.can_redo() {
                add("Redo", "Ctrl Y", Do::Redo);
            }
            if (0..pane.page.rows.len()).any(|n| pane.can_pick(n)) {
                add("Pick all", "Ctrl A", Do::PickAll);
            }
            if from.is_none() && !pane.finding() && matches!(pane.place, Place::Home | Place::At(_)) {
                add("Biggest files", "", Do::Biggest);
            }
            if matches!(pane.place, Place::At(_) | Place::Zip(..)) {
                add("Copy the address", "Ctrl Shift C", Do::CopyPath);
            }
            add(if self.view.hidden { "Leave hidden things out" } else { "Show hidden things" }, "Ctrl H", Do::Hidden(!self.view.hidden));
            return items;
        }
        let rules = Rules::of_this_pc();
        let may = what.iter().all(|p| rules.allow(p).is_ok()) && matches!(from, None | Some(From::Net));
        let one = if let [one] = what { Some(one) } else { None };
        let folder = one.is_some_and(|one| self.is_folder_in(index, i, one));
        let zip = one.is_some_and(|one| !folder && is_zip(name_of(one)) && matches!(from, None | Some(From::Net)));
        if one.is_some() && on_row {
            add(if zip { "Look in" } else { "Open" }, "Enter", Do::Open);
            if folder {
                add("Open in a tab", "Ctrl Enter", Do::InTab);
            }
            add("Show it big", "Space", Do::Big);
        }
        if zip {
            add("Unpack", "", Do::Unpack);
        }
        if folder && from.is_none() {
            add("Biggest files", "", Do::Biggest);
        }
        if one.is_some() && !folder && may {
            add("Open with", "", Do::OpenWith);
        }
        let ours = matches!(from, None | Some(From::Net));
        if one.is_some_and(|p| !folder && ours && is_program(name_of(p))) {
            add("Run as administrator", "", Do::Admin);
        }
        let to = self.other_folder_of(i).map(|f| format!(" to {}", place_name(&f))).unwrap_or_default();
        if may {
            add(&format!("Move{to}"), "Ctrl X", Do::Move);
        }
        if what.iter().all(|p| parent(p).is_some()) {
            add(&format!("Copy{to}"), "Ctrl C", Do::Copy);
        }
        if may {
            add("Rename", "F2", Do::Rename);
            add("Delete", "Del", Do::Delete);
            if !zip {
                add("Make a zip", "", Do::Pack);
            }
        }
        if what.iter().all(|p| parent(p).is_some()) {
            add("Copy the address", "Ctrl Shift C", Do::CopyPath);
        }
        if let Some(one) = one.filter(|p| folder && matches!(from, None | Some(From::Net)) && parent(p).is_some()) {
            if self.view.pins.contains(one) {
                add(UNPIN, "", Do::Unpin);
            } else if !pane.page.spots.iter().any(|s| matches!(&s.place, Place::At(at) if at == one)) {
                add("Keep it on the side", "", Do::Pin);
            }
        }
        if self.drive_of(what).is_some() {
            add("Make it safe to pull out", "", Do::TakeOut);
        }
        if on_row && one.is_some() && pane.page.spread {
            add("Show its folder", "", Do::Show);
        }
        if let Some(one) = one.filter(|_| ours && on_row) {
            add("Details", "", Do::Details);
            // Whether it is read only is known once its details are.
            if self.details && !folder && may && let Some(locked) = self.glance.locked(one) {
                add(if locked { "Let it be changed" } else { "Make it read only" }, "", Do::ReadOnly(!locked));
            }
        }
        if ours && what.iter().all(|p| parent(p).is_some()) {
            add("Other apps", "", Do::Others);
        }
        if on_row && pane.can_pick(pane.held) {
            add(if pane.picking { "Stop picking" } else { "Pick more" }, "", Do::PickMore);
        }
        items
    }

    /// The letter, if this is one drive that can be pulled out.
    fn drive_of(&self, what: &[Path]) -> Option<char> {
        let [one] = what else { return None };
        self.shelf.drives().iter().find(|d| d.can_leave && one[..] == [d.letter as u16, 58]).map(|d| d.letter)
    }

    /// The choices for what is found: the kind, the time, or where to look.
    pub fn open_choice(&mut self, pane: usize, which: usize, at: (f32, f32)) {
        self.turn_to(pane);
        let (finding, filter) = (self.pane().finding(), self.pane().filter);
        let line = |text: &str, on: bool, act: Do| (text.to_string(), if on { "✓" } else { "" }, act);
        let items: Vec<(String, &'static str, Do)> = match which {
            0 => SOUGHT.iter().filter(|s| (finding && !filter.inside) || s.0 != Some(Sought::Folder)).map(|s| line(s.1, filter.kind == s.0, Do::Kind(s.0))).collect(),
            1 => SINCE.iter().map(|s| line(s.1, filter.time == s.0, Do::Time(s.0))).collect(),
            2 => WHERE.iter().map(|s| line(s.1, filter.inside == s.0, Do::Inside(s.0))).collect(),
            3 => HOW_FAR.iter().map(|s| line(s.1, filter.here == s.0, Do::Here(s.0))).collect(),
            _ => SIZES.iter().map(|s| line(s.1, filter.size == s.0, Do::Size(s.0))).collect(),
        };
        self.open_list(items, at);
    }

    fn open_list(&mut self, items: Vec<(String, &'static str, Do)>, at: (f32, f32)) {
        let on = items.iter().position(|i| !i.1.is_empty()).filter(|_| self.by_keys);
        self.hands.menu = Some(Menu { what: Vec::new(), items, at, on, since: Instant::now() });
        self.window.redraw();
    }

    /// All groups of the page, to jump to one.
    pub fn open_days(&mut self, pane: usize, at: (f32, f32)) {
        self.turn_to(pane);
        let pane = self.pane();
        let groups = &pane.page.groups;
        let now = groups.partition_point(|g| g.from <= pane.held).saturating_sub(1);
        let items = groups.iter().enumerate().map(|(n, g)| (g.name.clone(), if n == now { "✓" } else { "" }, Do::Jump(g.from))).collect();
        self.open_list(items, at);
    }

    /// How the window looks, and whether hidden things show.
    pub fn open_looks(&mut self, at: (f32, f32)) {
        let mut items: Vec<(String, &'static str, Do)> = [("Same as Windows", Look::Windows), ("Blue sky", Look::Sky), ("Green field", Look::Field), ("Red evening", Look::Evening), ("Night", Look::Night)].map(|(text, look)| (text.to_string(), if look == self.look { "✓" } else { "" }, Do::Look(look))).into();
        items.push((if self.view.hidden { "Leave hidden things out" } else { "Show hidden things" }.into(), "", Do::Hidden(!self.view.hidden)));
        self.open_list(items, at);
    }

    /// The menu of a place in the side panel.
    pub fn open_place_menu(&mut self, pane: usize, n: usize, at: (f32, f32)) {
        self.keep_name();
        self.turn_to(pane);
        let Some(spot) = self.pane().page.spots.get(n) else { return };
        let path = match spot.place.clone() {
            Place::At(path) => path,
            Place::Home => {
                // An empty address is the whole PC.
                let items = vec![("Biggest files".to_string(), "", Do::Biggest)];
                self.hands.menu = Some(Menu { what: vec![Vec::new()], items, at, on: self.by_keys.then_some(0), since: Instant::now() });
                return self.window.redraw();
            }
            _ => return,
        };
        let mut items = vec![("Open".to_string(), "", Do::Open), ("Open in a tab".into(), "", Do::InTab)];
        if self.shelf.index.read().unwrap().lookup(&path).is_some() {
            items.push(("Biggest files".into(), "", Do::Biggest));
        }
        if !is_phone(&path) {
            items.push(("Copy the address".into(), "", Do::CopyPath));
        }
        if self.view.pins.contains(&path) {
            items.push((UNPIN.into(), "", Do::Unpin));
        }
        let what = vec![path];
        if self.drive_of(&what).is_some() {
            items.push(("Make it safe to pull out".into(), "", Do::TakeOut));
        }
        self.hands.menu = Some(Menu { what, items, at, on: self.by_keys.then_some(0), since: Instant::now() });
        self.window.redraw();
    }

    /// Something else is looked for now, so the page starts at its top again.
    fn sifted(&mut self) {
        let pane = self.me();
        pane.let_go();
        pane.start();
        self.stale = true;
    }

    /// The menu of a row, or of the empty part of the page.
    pub fn open_menu(&mut self, pane: usize, row: Option<usize>, at: (f32, f32)) {
        self.keep_name();
        self.turn_to(pane);
        if let Some(row) = row {
            self.hold(pane, row);
        }
        let what = match row {
            None => Vec::new(),
            Some(row) if self.pane().page.extra(row).is_some() => {
                self.me().let_go();
                self.in_hand()
            }
            Some(row) => {
                let Some((path, _)) = self.path_of_row(pane, row) else { return };
                let picked = &self.pane().picked;
                if picked.contains(&path) { tops(picked.iter().cloned().collect()) } else { vec![path] }
            }
        };
        let items = self.items(&self.shelf.index.read().unwrap(), pane, &what, row.is_some());
        if !items.is_empty() {
            self.hands.menu = Some(Menu { what, items, at, on: self.by_keys.then_some(0), since: Instant::now() });
        }
        self.window.redraw();
    }

    pub fn menu_by_key(&mut self) {
        let at = self.at();
        if let Act::Place(p, n) = self.focus {
            if let Some(corner) = self.under(self.focus) {
                self.open_place_menu(p, n, corner);
            }
            return;
        }
        let on = if let Act::Row(p, _) = self.focus && p == at { Some(self.pane().held) } else { None };
        let place = |act: Act| self.spots.iter().find(|s| s.1 == act).map(|s| s.0);
        let corner = match on {
            Some(row) => place(Act::Row(at, row)).map(|r| (r.x + 60.0, r.bottom())),
            None => place(Act::Field(at)).map(|r: Rect| (r.x + 20.0, r.bottom())),
        };
        if let Some(corner) = corner {
            self.open_menu(at, on, corner);
        }
    }

    pub fn menu_key(&mut self, k: u16) {
        let Some(menu) = &mut self.hands.menu else { return };
        let n = menu.items.len();
        match k {
            key::DOWN => menu.on = Some(menu.on.map_or(0, |i| (i + 1) % n)),
            key::UP => menu.on = Some(menu.on.map_or(n - 1, |i| (i + n - 1) % n)),
            key::ENTER => {
                if let Some(i) = menu.on {
                    self.menu_item(i);
                }
            }
            key::ESCAPE | key::TAB | key::MENU | key::LEFT => self.hands.menu = None,
            _ => {}
        }
        self.window.redraw();
    }

    pub fn menu_item(&mut self, i: usize) {
        if let Some(menu) = self.hands.menu.take()
            && let Some(item) = menu.items.get(i)
        {
            match item.2 {
                Do::Others => self.open_others(menu.what, menu.at),
                Do::Wait => self.hands.menu = Some(menu),
                Do::Other(n) if self.hands.more.found().is_some_and(|all| all.get(n).is_some_and(|e| e.opens)) => {
                    self.hands.menu = Some(menu);
                    self.show_others(Some(n));
                }
                act => self.do_to(act, menu.what),
            }
        }
    }

    // ---------- What other apps can do ----------

    pub fn open_others(&mut self, what: Vec<Path>, at: (f32, f32)) {
        if what.is_empty() {
            return;
        }
        if !self.hands.more.ask(&what, self.window.bell()) {
            return self.tell("Windows cannot be asked about so many at once. Pick fewer.");
        }
        self.hands.menu = Some(Menu { what, items: vec![("One moment".into(), "", Do::Wait)], at, on: None, since: Instant::now() });
        self.window.redraw();
    }

    /// The helper has answered.
    pub fn others_heard(&mut self) {
        if self.hands.more.found().is_some() && self.hands.menu.as_ref().is_some_and(|m| m.items[0].2 == Do::Wait) {
            self.show_others(None);
        }
    }

    fn show_others(&mut self, inside: Option<usize>) {
        let (Some(all), Some(menu)) = (self.hands.more.found(), &mut self.hands.menu) else { return };
        menu.items = all.iter().enumerate().filter(|(_, e)| e.inside == inside).map(|(n, e)| (e.text.clone(), if e.opens { "more" } else { "" }, Do::Other(n))).collect();
        if menu.items.is_empty() {
            menu.items.push(("Nothing more for this one".into(), "", Do::Wait));
        }
        (menu.on, menu.since) = (self.by_keys.then_some(0), Instant::now());
        self.window.redraw();
    }

    /// The menu was closed without choosing anything, so the helper is not needed any more.
    pub fn others_left(&mut self) {
        if self.hands.more.is_asking() && !self.hands.menu.as_ref().is_some_and(|m| matches!(m.items[0].2, Do::Wait | Do::Other(_))) {
            self.hands.more.leave();
        }
    }

    // ---------- Doing ----------

    pub fn do_it(&mut self, act: Do) {
        let what = self.what();
        self.do_to(act, what);
    }

    fn do_to(&mut self, act: Do, what: Vec<Path>) {
        match act {
            Do::Big => {
                let at = self.at();
                self.act(Act::Big(at), Held::default());
            }
            Do::Open | Do::InTab => {
                if let Some(path) = what.into_iter().next() {
                    self.open_path(path, act == Do::InTab);
                }
            }
            Do::Move | Do::Copy if what.is_empty() => {}
            Do::Move | Do::Copy => match self.other_folder() {
                Some(into) => self.bring(what, into, act == Do::Copy),
                None => {
                    self.me().let_go();
                    self.said.clear();
                    let copy = act == Do::Copy || self.only_copies();
                    self.hands.carry = Some(Carry { what, copy });
                }
            },
            Do::Rename | Do::Delete if !what.is_empty() && self.only_copies() => {
                self.tell(if self.pane().page.from() == Some(From::Zip) { "What is in a zip stays as it is. Copy it out first, then change it." } else { "Speed Files only looks and copies on a phone. It changes nothing there." });
            }
            Do::Rename => {
                if let [path] = &what[..] {
                    // The name is changed in the hand, so it has to be there.
                    let row = {
                        let index = self.shelf.index.read().unwrap();
                        let page = &self.pane().page;
                        page.index(&index).lookup(path).and_then(|id| page.rows.iter().position(|r| r.id == id && r.extra.is_none()))
                    };
                    let Some(row) = row else { return };
                    self.hold(self.at(), row);
                    let folder = self.is_folder(path);
                    self.start_naming(path.clone(), folder, Vec::new());
                } else if what.len() > 1 {
                    self.name_many(what);
                }
            }
            Do::Delete => {
                if !what.is_empty() {
                    self.order(Job::Delete { what });
                }
            }
            Do::OpenWith => {
                if let Some(path) = what.first() {
                    let (heard, bell, name) = (self.heard.clone(), self.window.bell(), text(name_of(path)));
                    open_with(path, move |worked| {
                        if !worked {
                            *heard.lock().unwrap() = Some(format!("Windows has no list of apps for {name}."));
                            bell.ring();
                        }
                    });
                }
            }
            Do::Admin => {
                if let Some(path) = what.first() {
                    let (heard, bell, name) = (self.heard.clone(), self.window.bell(), text(name_of(path)));
                    run_as_admin(path, move |worked| {
                        if !worked {
                            *heard.lock().unwrap() = Some(format!("Windows could not run {name} as an administrator."));
                            bell.ring();
                        }
                    });
                }
            }
            Do::Details => {
                let (at, framed) = (self.at(), self.big.is_some() || self.me().read.is_framed());
                self.details = !self.details || !framed;
                self.glance.forget();
                // In a small window there is no frame, so they get the whole window.
                if !framed {
                    self.act(Act::Big(at), Held::default());
                }
            }
            Do::ReadOnly(on) => {
                if !what.is_empty() {
                    self.order(Job::ReadOnly { what, on });
                }
            }
            Do::Other(n) => {
                if !self.hands.more.choose(n) {
                    self.tell("That did not work. Try it once more.");
                }
            }
            Do::Others | Do::Wait => {}
            Do::NewFolder | Do::NewFile => match self.pane().made_in() {
                Some(into) if act == Do::NewFile => self.order(Job::NewFile { into, name: wide("New file.txt") }),
                Some(into) => self.order(Job::NewFolder { into, name: wide("New folder") }),
                None => self.tell("Open a folder first. The new one goes in there."),
            },
            Do::CopyPath => {
                let what = if what.is_empty() { self.pane().address().into_iter().collect() } else { what };
                if !what.is_empty() {
                    copy_text(self.window, &what.join(&[13, 10][..]));
                    self.tell(if what.len() == 1 { "The address is copied.".to_string() } else { format!("{} are copied.", say::many(what.len(), "address").replace("addresss", "addresses")) });
                }
            }
            Do::Pin | Do::Unpin => {
                let Some(path) = what.into_iter().next() else { return };
                self.view.pins.retain(|p| *p != path);
                let name = place_name(&path);
                if act == Do::Pin {
                    self.view.pins.push(path);
                }
                self.keep_wishes();
                self.stale = true;
                self.tell(if act == Do::Pin { format!("{name} is on the side now.") } else { format!("{name} is off the side. The folder itself is where it was.") });
            }
            Do::Hidden(on) => {
                self.view.hidden = on;
                self.keep_wishes();
                self.sifted();
            }
            Do::Pack => {
                let Some(into) = what.first().and_then(|p| parent(p)).map(<[u16]>::to_vec) else { return };
                // One thing gives the zip its name, several get the name of their folder.
                let name = match &what[..] {
                    [one] => name_of(one)[..ending_at(name_of(one), self.is_folder(one))].to_vec(),
                    _ if parent(&into).is_none() => wide("Packed"),
                    _ => name_of(&into).to_vec(),
                };
                self.me().let_go();
                self.order(Job::Pack { what, into, name: [name, wide(".zip")].concat() });
            }
            Do::Unpack => {
                let zip = match &self.pane().place {
                    Place::Zip(zip, _) => Some(zip.clone()),
                    _ => what.into_iter().next(),
                };
                if let Some(zip) = zip
                    && let Some(into) = parent(&zip).map(<[u16]>::to_vec)
                {
                    self.order(Job::Unpack { zip, what: Vec::new(), into });
                }
            }
            Do::Show => {
                if let Some(path) = what.into_iter().next() {
                    self.show_folder(path, false);
                }
            }
            Do::PickMore => {
                let (at, me) = (self.at(), self.me());
                if me.picking {
                    me.let_go();
                } else {
                    me.picking = true;
                    let (held, first) = (me.held, me.picked.is_empty() && me.can_pick(me.held));
                    if first {
                        self.pick(at, held, false);
                    }
                }
            }
            Do::More => {
                let at = self.at();
                let corner = self.under(Act::To(at, Do::More)).filter(|_| self.by_keys).unwrap_or(self.mouse);
                self.open_menu(at, Some(self.pane().held), corner);
            }
            Do::Jump(row) => {
                self.hold(self.at(), row);
                let me = self.me();
                let top = me.lay.blocks.iter().find(|b| b.from == row).map_or(0.0, |b| b.top);
                me.show = false;
                me.scroll_to(top - 6.0);
            }
            Do::Look(look) => self.set_look(look),
            Do::Replace => {
                let what = std::mem::take(&mut self.hands.taken);
                if !what.is_empty() {
                    self.order(Job::Replace { what });
                }
            }
            Do::TakeOut => {
                if let Some(letter) = self.drive_of(&what) {
                    self.take_out(letter);
                }
            }
            Do::Kind(kind) => {
                self.me().filter.kind = kind;
                self.sifted();
            }
            Do::Time(time) => {
                self.me().filter.time = time;
                self.sifted();
            }
            Do::Size(size) => {
                self.me().filter.size = size;
                self.sifted();
            }
            Do::Inside(inside) => {
                let filter = &mut self.me().filter;
                (filter.inside, filter.size) = (inside, if inside { 0 } else { filter.size });
                self.sifted();
            }
            Do::Here(here) => {
                self.me().filter.here = here;
                self.sifted();
            }
            Do::Biggest => {
                let at = match (&what[..], &self.pane().place) {
                    ([one], _) => one.clone(),
                    (_, Place::At(at)) => at.clone(),
                    _ => Vec::new(),
                };
                self.go(Place::Biggest(at));
            }
            Do::Put => self.put(),
            Do::Undo => self.begin(Next::Undo),
            Do::Redo => self.begin(Next::Redo),
            Do::PickAll => self.pick_all(),
            Do::Clear => self.me().let_go(),
            Do::Cancel => self.hands.carry = None,
            Do::Stop => {
                self.hands.line.clear();
                if let Some(busy) = &self.hands.busy {
                    busy.progress.stop.store(true, Relaxed);
                }
            }
            Do::ForGood => {
                if let Some(Ask::ForGood(what, _)) = self.hands.ask.take() {
                    self.order(Job::DeleteForGood { what });
                }
            }
            Do::Keep => self.hands.ask = None,
            Do::StopAndClose => {
                self.hands.closing = true;
                self.do_to(Do::Stop, Vec::new());
                self.hands.ask = None;
                if self.hands.busy.is_none() {
                    self.window.close();
                }
            }
        }
        self.window.redraw();
    }

    /// From here things only come as copies: out of a zip, or from a phone.
    fn only_copies(&self) -> bool {
        matches!(self.pane().page.from(), Some(From::Zip | From::Phone))
    }

    pub fn keep_wishes(&self) {
        crate::kept::Wishes { hidden: self.view.hidden, pins: self.view.pins.clone(), shapes: self.view.shapes.clone(), folded: self.folded }.keep();
    }

    fn take_out(&mut self, letter: char) {
        if self.hands.busy.is_some() {
            return self.tell("Something is still being done. Wait for it, then try again.");
        }
        // Nobody may be in there, and least of all we.
        let there = |place: &Place| matches!(place, Place::At(at) | Place::Biggest(at) | Place::Zip(at, _) if at.starts_with(&[letter as u16, 58]));
        for pane in self.tabs.iter_mut().flat_map(|t| t.panes.iter_mut().chain(t.spare.iter_mut())) {
            if there(&pane.place) {
                pane.place = Place::Home;
                pane.let_go();
            }
        }
        self.arrived();
        let (heard, bell) = (self.heard.clone(), self.window.bell());
        std::thread::spawn(move || {
            *heard.lock().unwrap() = Some(match take_out_drive(letter) {
                Ok(()) => format!("Drive {letter} can be pulled out now."),
                Err(Some(who)) => format!("Drive {letter} is still in use, by {who}. Close it and try again."),
                Err(None) => format!("Drive {letter} is still in use, or Windows cannot let go of it. Close what is open on it and try again."),
            });
            bell.ring();
        });
    }

    /// Puts things into a folder, whichever of the two comes from a zip, a phone or another PC.
    fn bring(&mut self, what: Vec<Path>, into: Path, copy: bool) {
        let phone = what.iter().any(|p| is_phone(p));
        let zip = what.first().filter(|_| !phone).and_then(|p| in_zip(p)).map(|z| z.0);
        if is_phone(&into) {
            if phone || zip.is_some() {
                return self.tell("Copy it to this PC first. From here it can go to the phone.");
            }
            match self.view.elsewhere.real(&into) {
                Some(real) => self.order(Job::Send { what, into: real }),
                None => self.tell("The phone does not answer. Unlock it, and open the folder again."),
            }
        } else if phone {
            let what: Vec<(Path, Vec<u16>)> = what.iter().filter_map(|p| Some((self.view.elsewhere.real(p)?, name_of(p).to_vec()))).collect();
            self.order(Job::Fetch { what, into });
        } else if let Some(zip) = zip {
            let what = what.iter().filter(|p| is_in(p, &zip) && p.len() > zip.len()).map(|p| p[zip.len() + 1..].to_vec()).collect::<Vec<_>>();
            self.order(Job::Unpack { zip, what, into });
        } else {
            self.order(if copy { Job::Copy { what, into } } else { Job::Move { what, into } });
        }
    }

    /// Ctrl and X, or Ctrl and C. Other apps can paste it too.
    pub fn take(&mut self, copy: bool) {
        let what = self.what();
        let ours = self.only_copies(); // nobody else could find these
        let copy = copy || ours;
        if !what.is_empty() {
            if !ours {
                copy_files(self.window, &what, !copy);
            }
            self.me().let_go();
            self.said.clear();
            self.hands.carry = Some(Carry { what, copy });
            self.window.redraw();
        }
    }

    /// Puts what is carried, or else the files on the clipboard, into the folder on the screen.
    pub fn put(&mut self) {
        let Some(into) = self.pane().folder() else {
            return self.tell("Open a folder first, then put it there.");
        };
        if let Some(Carry { what, copy }) = self.hands.carry.take() {
            if !copy && paste_files(self.window).is_some_and(|(files, moving)| moving && files == what) {
                forget_files(self.window);
            }
            self.bring(what, into, copy);
        } else if let Some((what, moving)) = paste_files(self.window) {
            if moving {
                forget_files(self.window);
            }
            self.bring(what, into, !moving);
        }
    }

    pub fn has_something_to_put(&self) -> bool {
        self.hands.carry.is_some() || has_files()
    }

    /// One thing after the other, never two at once.
    fn order(&mut self, job: Job) {
        self.begin(Next::Do(job));
    }

    fn begin(&mut self, next: Next) {
        self.said.clear();
        self.hands.ask = None;
        self.hands.taken.clear();
        if self.hands.busy.is_some() {
            self.hands.line.push_back(next);
            return;
        }
        let job = match next {
            Next::Do(job) => job,
            Next::Undo => match self.hands.history.undo() {
                Some(job) => job,
                None => return self.tell("There is nothing to undo."),
            },
            Next::Redo => match self.hands.history.redo() {
                Some(job) => job,
                None => return self.tell("There is nothing to do again."),
            },
        };
        let progress = Arc::new(Progress::default());
        self.hands.busy = Some(Busy { progress: progress.clone(), words: doing(&job), since: Instant::now() });
        let (shelf, results, bell): (Arc<Shelf>, _, _) = (self.shelf.clone(), self.hands.results.clone(), self.window.bell());
        std::thread::spawn(move || {
            let done = run(&job, &Rules::of_this_pc(), &progress);
            // The list knows before the person is told, so both change in the same moment.
            shelf.look_now(&touched(&job, &done));
            results.lock().unwrap().push((job, done));
            bell.ring();
        });
        self.window.redraw();
    }

    /// Looks whether something is done.
    pub fn hear(&mut self) {
        let results = std::mem::take(&mut *self.hands.results.lock().unwrap());
        for (job, done) in results {
            self.hands.busy = None;
            self.finished(&job, done);
            if self.hands.closing {
                self.window.close();
            }
            while !self.hands.closing
                && self.hands.busy.is_none()
                && let Some(next) = self.hands.line.pop_front()
            {
                let (said, offer) = (self.said.clone(), self.hands.offer);
                self.begin(next);
                (self.said, self.hands.offer) = (said, offer);
            }
        }
    }

    fn finished(&mut self, job: &Job, mut done: Done) {
        self.stale = true;
        // Tabs that were somewhere in what moved go along with it.
        let moved = done.steps.iter().filter_map(|s| if let Step::Moved { from, to } = s { Some((from, to)) } else { None });
        for (from, to) in moved.take(200) {
            for pane in self.tabs.iter_mut().flat_map(|t| t.panes.iter_mut().chain(t.spare.iter_mut())) {
                for place in [&mut pane.place].into_iter().chain(pane.back.iter_mut().chain(pane.ahead.iter_mut()).map(|s| &mut s.place)) {
                    if let Place::At(at) | Place::Biggest(at) | Place::Zip(at, _) = place
                        && is_in(at, from)
                    {
                        *at = [&to[..], &at[from.len()..]].concat();
                    }
                }
            }
            // And so do the folders on This PC.
            let mut any = false;
            for pin in self.view.pins.iter_mut().chain(self.view.shapes.iter_mut().map(|t| &mut t.0)).filter(|p| is_in(p, from)) {
                *pin = [&to[..], &pin[from.len()..]].concat();
                any = true;
            }
            if any {
                self.keep_wishes();
            }
        }
        self.view.elsewhere.refresh();
        // What the bin cannot take is asked about, never just deleted.
        let no_bin = |t: &Trouble| matches!(t.why, Why::NoBin | Why::TooBigForBin | Why::BinCannot);
        if matches!(job, Job::Delete { .. }) && done.troubles.iter().any(no_bin) {
            let (ask, other): (Vec<Trouble>, Vec<Trouble>) = done.troubles.drain(..).partition(no_bin);
            done.troubles = other;
            let what: Vec<Path> = ask.iter().map(|t| t.path.clone()).collect();
            let why = if ask.iter().all(|t| t.why == ask[0].why) { reason(ask[0].why) } else { "the recycle bin cannot take them".into() };
            let words = format!("{} still here: {why}. Deleted for good, nothing can bring {} back.", if what.len() == 1 { format!("{} is", called(&what)) } else { format!("{} are", called(&what)) }, if what.len() == 1 { "it" } else { "them" });
            self.hands.ask = Some(Ask::ForGood(what, words));
        }
        let arrived: Vec<Path> = done.steps.iter().filter_map(|s| match s { Step::Moved { to: at, .. } | Step::Copied { to: at } | Step::Made { at } => Some(at.clone()), Step::Binned { .. } | Step::Removed { .. } | Step::ReadOnly { .. } => None }).collect();
        if let Some(first) = arrived.first() {
            self.hands.wish = Some((first.clone(), matches!(job, Job::NewFolder { .. } | Job::NewFile { .. }) && self.hands.naming.is_none()));
            self.hands.fresh = arrived.into_iter().collect();
            self.hands.fresh_since = Some(Instant::now());
        }
        self.glance.forget();
        self.said = outcome(job, &done);
        self.hands.taken.clone_from(&done.taken);
        // Undone can be done again, and the other way round. What did not work can be tried once more.
        self.hands.offer = match job {
            Job::Undo { .. } if !done.steps.is_empty() => Some(Do::Redo),
            Job::Redo { .. } if done.steps.is_empty() => (!done.left.is_empty()).then_some(Do::Redo),
            _ => (!done.steps.is_empty() || !done.left.is_empty()).then_some(Do::Undo),
        };
        self.hands.history.keep(job, &done);
        if matches!(job, Job::Copy { .. } | Job::Unpack { .. } | Job::Fetch { .. } | Job::Send { .. }) {
            self.me().let_go();
        }
        self.look_again(); // the folder on the screen may have a new name itself
        self.window.redraw();
    }

    /// After the pages were worked out again: bring what just came into view.
    pub fn grant(&mut self, index: &Index) {
        let Some((path, name_it)) = self.hands.wish.take() else { return };
        let at = self.at();
        let mut found = None;
        for (i, pane) in self.tabs[self.tab].panes.iter_mut().enumerate() {
            let index = pane.page.index(index);
            let Some(id) = index.lookup(&path).filter(|&id| id != TOP) else { continue };
            let folder = index.get(id).is(FOLDER);
            let Some(row) = pane.page.rows.iter().position(|r| r.id == id && r.extra.is_none()) else { continue };
            found = Some(folder);
            (pane.held, pane.touched, pane.show) = (row, true, true);
            if i == at && (name_it || self.by_keys) {
                self.focus = Act::Row(at, row);
            }
        }
        match found {
            Some(folder) if name_it => self.start_naming(path, folder, Vec::new()),
            // A folder far away takes a moment to be read again.
            None if is_far(&path) && self.hands.fresh_since.is_some() => self.hands.wish = Some((path, name_it)),
            _ => {}
        }
    }

    // ---------- Names ----------

    /// One name for everything that is picked, typed in the place of the first one.
    fn name_many(&mut self, what: Vec<Path>) {
        let ordered: Vec<Path> = {
            let index = self.shelf.index.read().unwrap();
            let pane = self.pane();
            if pane.page.own.is_some() || pane.page.age == self.shelf.age() {
                (0..pane.page.rows.len()).filter_map(|n| pane.row_path(&index, n)).filter(|p| what.contains(p)).collect()
            } else {
                what // the page is about to be worked out again, so its numbers no longer count
            }
        };
        let Some(first) = ordered.first().cloned() else { return };
        self.hands.wish = Some((first.clone(), false)); // brings it into view
        let folder = self.is_folder(&first);
        self.start_naming(first, folder, ordered);
    }

    fn start_naming(&mut self, path: Path, folder: bool, many: Vec<Path>) {
        self.me().show = true; // the field has to be in sight
        if let Err(why) = Rules::of_this_pc().allow(&path) {
            return self.tell(format!("{} keeps its name: {}.", text(name_of(&path)), reason(why)));
        }
        let name = name_of(&path).to_vec();
        let mut field = Field::default();
        // Each of many keeps its own ending.
        field.put(if many.is_empty() { &name } else { &name[..ending_at(&name, folder)] });
        // The part people want to change is marked. The ending says which app opens it, so it stays.
        field.go_to(0, false);
        field.go_to(ending_at(&name, folder), true);
        self.said.clear();
        if many.is_empty() {
            self.me().let_go();
        }
        self.caret_since = Instant::now();
        self.hands.naming = Some(Naming { path, many, folder, field, words: None, refused: None });
        self.window.redraw();
    }

    /// Takes the name as it is typed now. If it cannot be a name, the person keeps typing.
    pub fn keep_name(&mut self) {
        let Some(naming) = self.hands.naming.take() else { return };
        let typed = naming.field.text();
        let from = typed.iter().take_while(|&&c| c == 32).count();
        let to = typed.len() - typed.iter().rev().take_while(|&&c| c == 32 || c == 46).count();
        let name = typed.get(from..to).unwrap_or_default().to_vec();
        self.window.redraw();
        // Nothing typed, or nothing changed: it stays as it was.
        if name.is_empty() || (naming.many.is_empty() && name == name_of(&naming.path)) {
            return;
        }
        match trouble_with_name(&name) {
            None if !naming.many.is_empty() => self.order(Job::RenameMany { what: naming.many, name }),
            None => self.order(Job::Rename { what: naming.path, name }),
            Some(trouble) => {
                self.hands.naming = Some(Naming { refused: Some(Instant::now()), ..naming });
                self.tell(match trouble {
                    NameTrouble::Letter(c) => format!("A name cannot have {c} in it."),
                    NameTrouble::Kept => "Windows keeps that name for itself. Try another one.".into(),
                    NameTrouble::Long => "That is too long for a name.".into(),
                    _ => "Windows cannot use that name.".to_string(),
                });
            }
        }
    }

    pub fn name_typed(&mut self, words: &[u16]) {
        let Some(naming) = &mut self.hands.naming else { return };
        let bad = words.iter().find(|&&c| matches!(trouble_with_name(&[c, 97]), Some(NameTrouble::Letter(_))));
        match bad {
            Some(&c) => {
                naming.refused = Some(Instant::now());
                self.tell(format!("A name cannot have {} in it.", char::from_u32(c as u32).filter(|c| !c.is_control()).map_or("a new line".into(), String::from)));
            }
            None => {
                naming.field.put(words);
                self.said.clear();
            }
        }
        self.caret_since = Instant::now();
        self.window.redraw();
    }

    // ---------- Dragging ----------

    pub fn may_drag(&mut self, at: (f32, f32)) {
        self.hands.press = Some(at);
    }

    /// The mouse moved with the button down. True if something is being dragged.
    pub fn drag(&mut self, x: f32, y: f32, held: Held) -> bool {
        if self.hands.drag.is_none() {
            let (Some((px, py)), Some(Act::Row(pane, row))) = (self.hands.press, self.pressed) else { return false };
            if (x - px).abs() + (y - py).abs() < 7.0 || !self.tabs[self.tab].panes.get(pane).is_some_and(|p| p.can_pick(row)) {
                return false;
            }
            let Some((path, _)) = self.path_of_row(pane, row) else { return false };
            let from = self.tabs[self.tab].panes[pane].page.from();
            let picked = &self.tabs[self.tab].panes[pane].picked;
            let what = if picked.contains(&path) { tops(picked.iter().cloned().collect()) } else { vec![path] };
            self.said.clear();
            self.over = None;
            let choice = !matches!(from, Some(From::Zip | From::Phone));
            self.hands.drag = Some(Drag { what, copy: held.ctrl || !choice, to: None, from: (px, py), tab: None, foreign: false, out: false, away: false, choice });
        }
        if self.hands.drag.as_ref().is_some_and(|d| d.out) {
            return true;
        }
        if !self.window.is_on(x, y) {
            // Over another window, or the desktop. From here on Windows carries it, so that any app can take it.
            let rules = Rules::of_this_pc();
            if let Some(drag) = self.hands.drag.as_mut().filter(|d| d.choice) {
                let may_move = drag.what.iter().all(|p| rules.allow(p).is_ok());
                if self.window.take_out(drag.what.clone(), may_move) {
                    (drag.out, drag.away, drag.to, drag.tab) = (true, true, None, None);
                    self.window.redraw();
                    return true;
                }
            }
        }
        self.aim(held.ctrl);
        true
    }

    /// Files are held over the window, from another app or our own that came back.
    pub fn load_over(&mut self, load: &Load, x: f32, y: f32, held: Held) -> Fate {
        if self.hands.drag.as_ref().is_none_or(|d| d.foreign == load.ours) {
            (self.over, self.hands.menu) = (None, None);
            self.said.clear();
            self.hands.drag = Some(Drag { what: tops(load.files.clone()), copy: false, to: None, from: (x, y), tab: None, foreign: !load.ours, out: true, away: false, choice: true });
        }
        if let Some(drag) = &mut self.hands.drag {
            (drag.away, drag.choice) = (false, load.may_copy && load.may_move);
        }
        (self.mouse, self.by_keys) = ((x, y), false);
        self.aim(load.is_copy(held));
        match &self.hands.drag {
            Some(Drag { to: Some(_), copy: true, .. }) => Fate::Copy,
            Some(Drag { to: Some(_), .. }) => Fate::Move,
            _ => Fate::Nothing,
        }
    }

    pub fn load_gone(&mut self) {
        self.mouse = (-1.0, -1.0);
        match &mut self.hands.drag {
            Some(drag) if !drag.foreign => (drag.away, drag.to, drag.tab) = (true, None, None),
            _ => self.hands.drag = None,
        }
        self.window.redraw();
    }

    pub fn load_dropped(&mut self, load: &Load, x: f32, y: f32, held: Held) -> Fate {
        let fate = self.load_over(load, x, y, held);
        if let Some(drag) = &mut self.hands.drag {
            drag.what = tops(load.files.clone()); // some apps only know the real names now
        }
        self.pressed = None;
        self.drop_it();
        fate
    }

    /// What was dragged out of the window was let go, somewhere or nowhere.
    pub fn taken_out(&mut self, dropped: bool) {
        self.pressed = None;
        self.hands.press = None;
        if let Some(drag) = self.hands.drag.take_if(|d| !d.foreign)
            && dropped
        {
            // The other app has it. It says itself what it did with it, and the list sees by itself what is gone.
            for pane in &mut self.tabs[self.tab].panes {
                if drag.what.iter().any(|w| pane.picked.contains(w)) {
                    pane.let_go();
                }
            }
            self.look_again();
        }
        self.window.redraw();
    }

    /// Works out where the dragged things would go now.
    pub fn aim(&mut self, copy: bool) {
        let Some(drag) = &self.hands.drag else { return };
        let copy = copy || (!drag.choice && !drag.foreign && !drag.out);
        let panes = &self.tabs[self.tab].panes;
        // The check of a row is on it as well.
        let spot = match self.spot(self.mouse.0, self.mouse.1) {
            Some(Act::Check(pane, row)) => Some(Act::Row(pane, row)),
            other => other,
        };
        let whole = |pane: usize| panes.get(pane).and_then(Pane::folder).map(|f| (f, Act::Pane(pane)));
        let to = match spot {
            Some(Act::Place(pane, n)) => match panes[pane].page.spots.get(n).map(|s| &s.place) {
                Some(Place::At(at)) if !(is_far(at) && !at[2..].contains(&92)) && !drag.what.contains(at) => Some((at.clone(), Act::Place(pane, n))),
                _ => None,
            },
            Some(Act::Row(pane, row)) => match self.path_of_row(pane, row) {
                Some((path, true)) if !drag.what.contains(&path) && !matches!(panes[pane].page.from(), Some(From::Zip)) => Some((path, Act::Row(pane, row))),
                _ => whole(pane),
            },
            Some(Act::Way(pane, step)) => match panes[pane].page.way.get(step) {
                Some((_, Place::At(at))) => Some((at.clone(), Act::Way(pane, step))),
                _ => None,
            },
            Some(act) => Files::pane_of(act).and_then(whole),
            None => None,
        };
        // On a phone, things only arrive as copies.
        let copy = copy || to.as_ref().is_some_and(|(into, _)| is_phone(into));
        // Only where it makes sense: not into itself, and not to where it is already.
        let to = to.filter(|(into, _)| !drag.what.iter().any(|w| is_in(into, w)) && (copy || !drag.what.iter().all(|w| parent(w) == Some(&into[..]))));
        let tab = if let Some(Act::Tab(tab)) = spot && tab != self.tab { Some(tab) } else { None };
        if let Some(drag) = &mut self.hands.drag {
            (drag.to, drag.copy) = (to, copy);
            if drag.tab.map(|t| t.0) != tab {
                drag.tab = tab.map(|t| (t, Instant::now()));
            }
        }
        self.window.redraw();
    }

    /// While dragging: scroll at the edges, and open the tab the mouse waits on. True if there is more to come.
    pub fn drag_on(&mut self, step: f32) -> bool {
        let Some(drag) = self.hands.drag.as_ref().filter(|d| !d.away) else { return false };
        if let Some((tab, since)) = drag.tab {
            if since.elapsed().as_millis() > 600 {
                self.show_tab(tab);
                if let Some(drag) = &mut self.hands.drag {
                    drag.tab = None;
                }
            }
            return true;
        }
        let (x, y) = self.mouse;
        let at = self.tabs[self.tab].panes.iter().position(|p| x >= p.area.x && x < p.area.right());
        let Some((area, pane)) = at.map(|p| (self.tabs[self.tab].panes[p].area, p)) else { return false };
        let edge = 44.0;
        let by = if y > area.bottom() - edge { (y - area.bottom() + edge).min(edge) } else if y > area.y - edge && y < area.y + edge { (y - area.y - edge).max(-edge) } else { 0.0 };
        let Some(pane) = self.tabs[self.tab].panes.get_mut(pane) else { return false };
        let before = pane.goal;
        pane.scroll_to(pane.goal + by * 16.0 * step);
        if pane.goal != before {
            pane.scroll = pane.goal;
            let copy = drag.copy;
            self.aim(copy);
            return true;
        }
        false
    }

    /// The button was let go. True if something was being dragged.
    pub fn drop_it(&mut self) -> bool {
        self.hands.press = None;
        let Some(drag) = self.hands.drag.take() else { return false };
        let words = called(&drag.what);
        let landing = drag.to.as_ref().and_then(|(_, act)| self.spots.iter().rev().find(|s| s.1 == *act)).map(|s| s.0);
        let to = match landing {
            Some(r) if r.h < 100.0 => (r.x + r.w.min(300.0) / 2.0, r.y + r.h / 2.0),
            Some(_) => self.mouse,
            None => drag.from,
        };
        self.hands.flight = self.motion.then(|| Flight { words, icon: self.icon_of_all(&drag.what), from: self.mouse, to, since: Instant::now(), landed: drag.to.is_some() });
        if let Some((into, _)) = drag.to {
            for pane in &mut self.tabs[self.tab].panes {
                pane.let_go();
            }
            self.bring(drag.what, into, drag.copy);
        }
        self.window.redraw();
        true
    }

    /// The mouse was taken from us. That is as it should be once Windows does the carrying.
    pub fn drag_lost(&mut self) {
        self.hands.press = None;
        self.hands.drag.take_if(|d| !d.out);
        self.window.redraw();
    }

    pub fn drag_key(&mut self, event: Event) {
        if let Event::Key { key: key::CTRL, .. } | Event::KeyUp { key: key::CTRL, .. } = event
            && self.hands.drag.as_ref().is_some_and(|d| !d.out)
        {
            self.aim(matches!(event, Event::Key { .. }));
        }
    }

    // ---------- What is said ----------

    /// Esc lets go of one thing at a time, the nearest one first. True if there was something.
    pub fn let_go_of_one(&mut self) -> bool {
        self.window.redraw();
        if self.hands.drag.is_some() {
            self.pressed = None;
            self.drag_lost();
        } else if self.hands.ask.is_some() {
            self.hands.ask = None;
        } else if !self.pane().picked.is_empty() || self.pane().picking {
            self.me().let_go();
        } else {
            return false;
        }
        true
    }

    pub fn may_close_now(&mut self) -> bool {
        if self.hands.busy.is_none() {
            return true;
        }
        self.hands.ask = Some(Ask::Close);
        self.window.redraw();
        false
    }

    pub fn strip_says(&self) -> Option<Strip> {
        let hands = &self.hands;
        let strip = |words: String, buttons: &[(&str, Act)]| Some(Strip { words, buttons: buttons.iter().map(|b| (b.0.to_string(), b.1)).collect(), part: None });
        let act = Act::Do;
        if let Some(drag) = &hands.drag {
            let name = called(&drag.what);
            return strip(
                match &drag.to {
                    _ if drag.away => format!("Let go of {name} in the app where it belongs. Esc keeps it here."),
                    Some((to, _)) if !drag.choice => format!("Let go to {} {name} to {}.", if drag.copy { "copy" } else { "move" }, place_name(to)),
                    Some((to, _)) if drag.copy => format!("Let go to copy {name} to {}.", place_name(to)),
                    Some((to, _)) => format!("Let go to move {name} to {}. Hold Ctrl to copy.", place_name(to)),
                    None => format!("Drop {name} on a folder."),
                },
                &[],
            );
        }
        match &hands.ask {
            Some(Ask::ForGood(_, words)) => return strip(words.clone(), &[("Keep", act(Do::Keep)), ("Delete for good", act(Do::ForGood))]),
            Some(Ask::Close) if hands.busy.is_some() => return strip("Still working. If you close now it stops, and nothing is lost.".into(), &[("Keep going", act(Do::Keep)), ("Stop and close", act(Do::StopAndClose))]),
            _ => {}
        }
        if let Some(busy) = &hands.busy
            && busy.since.elapsed().as_millis() > 400
        {
            let (done, total) = (busy.progress.done.load(Relaxed), busy.progress.total.load(Relaxed));
            let stopping = busy.progress.stop.load(Relaxed);
            let words = match () {
                _ if stopping => "Stopping.".into(),
                _ if total > 0 => format!("{}. {} of {}.", busy.words, say::size(done.clamp(1, total)), say::size(total)),
                _ => format!("{}.", busy.words),
            };
            let part = (total > 0).then(|| (done as f64 / total as f64).min(1.0) as f32);
            let stop = [("Stop", act(Do::Stop))];
            return Some(Strip { part, ..strip(words, if stopping { &[] } else { &stop })? });
        }
        if hands.naming.is_some() {
            return strip(self.naming_fact(), &[]);
        }
        if !self.said.is_empty() {
            let mut buttons = Vec::new();
            match hands.taken.len() {
                0 => {}
                1 => buttons.push(("Replace the old one", act(Do::Replace))),
                _ => buttons.push(("Replace the old ones", act(Do::Replace))),
            }
            match hands.offer {
                Some(Do::Undo) => buttons.push(("Undo", act(Do::Undo))),
                Some(Do::Redo) => buttons.push(("Redo", act(Do::Redo))),
                _ => {}
            }
            buttons.push(("Close", Act::Quiet));
            return strip(self.said.clone(), &buttons);
        }
        let pane = self.pane();
        if let Some(carry) = &hands.carry {
            let words = format!("{} {}. Go to where it belongs.", if carry.copy { "Copying" } else { "Moving" }, called(&carry.what));
            let here = pane.folder().map(|f| format!("{} to {}", if carry.copy { "Copy" } else { "Move" }, place_name(&f)));
            let mut buttons: Vec<(String, Act)> = here.into_iter().map(|h| (h, act(Do::Put))).collect();
            buttons.push(("Cancel".into(), act(Do::Cancel)));
            return Some(Strip { words, buttons, part: None });
        }
        None
    }

    /// What a new name means, while it is typed.
    fn naming_fact(&self) -> String {
        let Some(naming) = &self.hands.naming else { return String::new() };
        if naming.many.is_empty() {
            return "Enter keeps the name, Esc leaves it as it was.".into();
        }
        let name = text(naming.field.text());
        let name = if name.trim().is_empty() { "Name" } else { name.trim() };
        let ends: HashSet<String> = naming.many.iter().map(|p| text(name_of(p)).rsplit_once('.').map_or(String::new(), |e| format!(".{}", e.1))).collect();
        let end = if ends.len() == 1 { ends.into_iter().next().unwrap_or_default() } else { String::new() };
        format!("They become {name} 1{end}, {name} 2{end} and so on. Enter keeps it, Esc does not.")
    }

    /// What follows the mouse.
    pub fn ghost(&self) -> Option<(Icon, String)> {
        self.hands.drag.as_ref().filter(|d| !d.away).map(|d| (self.icon_of_all(&d.what), called(&d.what)))
    }

    /// The drawing of the first of them.
    fn icon_of_all(&self, what: &[Path]) -> Icon {
        let Some(first) = what.first() else { return kinds::file(Kind::Other) };
        if parent(first).is_none() || self.is_folder(first) { kinds::folder(None, false, false, true) } else { kinds::file(kinds::kind(&text(name_of(first)))) }
    }
}

impl Naming {
    pub fn is_for(&self, path: &[u16]) -> bool {
        self.path == path
    }

    /// Where the ending of the name starts.
    pub fn stem(&self) -> usize {
        ending_at(self.field.text(), self.folder)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_people_are_told() {
        let (from, to) = (wide(r"C:\Work\plan.txt"), wide(r"D:\Old\plan.txt"));
        let into = wide(r"D:\Old");
        let one = |why| vec![Trouble { path: from.clone(), why }];
        let job = Job::Move { what: vec![from.clone()], into: into.clone() };
        let done = Done { steps: vec![Step::Moved { from: from.clone(), to: to.clone() }], ..Done::default() };
        assert_eq!(outcome(&job, &done), "plan.txt is now in Old.");
        assert_eq!(outcome(&job, &Done { numbered: 1, ..done.clone() }), "plan.txt is now in Old. One name was taken, so it got a number.");
        assert_eq!(outcome(&job, &Done { troubles: one(Why::InUse), ..Done::default() }), "plan.txt stayed where it was: it is open in another app.");
        assert_eq!(outcome(&job, &Done { stopped: true, ..Done::default() }), "Stopped. Everything is where it was.");
        assert_eq!(outcome(&Job::Delete { what: vec![from.clone()] }, &Done { steps: vec![Step::Binned { from: from.clone(), bin: to.clone() }; 2], ..Done::default() }), "2 things are in the recycle bin.");
        assert_eq!(outcome(&Job::Undo { steps: Vec::new() }, &Done { count: 1, ..Done::default() }), "Back as it was.");
        assert_eq!(outcome(&Job::Redo { steps: Vec::new() }, &Done { count: 1, ..Done::default() }), "Done again.");
        assert_eq!(outcome(&Job::Redo { steps: Vec::new() }, &Done { troubles: one(Why::NotHere), ..Done::default() }), "It did not work again for plan.txt: it is not there any more.");
        assert_eq!(touched(&job, &done), [wide(r"C:\Work"), into]);
        assert_eq!(join(&wide("C:"), &wide("a")), wide(r"C:\a"));
        let zip = Job::Pack { what: vec![from.clone()], into: wide(r"C:\Work"), name: wide("plan.zip") };
        assert_eq!(outcome(&zip, &Done { steps: vec![Step::Copied { to: wide(r"C:\Work\plan.zip") }], ..Done::default() }), "plan.zip is ready.");
        assert_eq!(outcome(&zip, &Done { stopped: true, ..Done::default() }), "Stopped. No zip was made.");
        let swap = Job::Replace { what: Vec::new() };
        assert_eq!(outcome(&swap, &Done { steps: vec![Step::Binned { from: to.clone(), bin: from.clone() }, Step::Moved { from: from.clone(), to: to.clone() }], ..Done::default() }), "The new plan.txt has the name now. The old one is in the recycle bin.");
        assert_eq!(outcome(&Job::DeleteForGood { what: Vec::new() }, &Done { troubles: one(Why::InUse), ..Done::default() }), "plan.txt was not deleted: it is open in another app.");
    }
}
