//! Picking things, and moving, copying, renaming and deleting them. What really changes files is in the part called
//! `change`; here is what the person does and what they are told.

use crate::cause::{Far, Through, Watching};
use crate::compare::{Plan, Wish, names_of};
use crate::diary::{Gone, Now};
use crate::elsewhere::{From, in_vault, in_zip, is_far, is_phone, is_vault_here, is_zip, real_path};
use crate::secret::Then;
use crate::field::Field;
use crate::clean::CLEAN;
use crate::phone::SEND;
use crate::grow::{FILLED, GREW};
use crate::best::WHICH;
use crate::happened::HAPPENED;
use crate::page::{Body, HOW_FAR, Place, SINCE, SIZES, SOUGHT, Since, Sought, WENT, WHERE};
use crate::kinds::{self, Icon, Kind};
use crate::items::SLOW;
use crate::say;
use crate::stick::can_have_rule;
use crate::tidy::can_be_tidy;
use crate::talk::{Bad, Counted, Talk, app_names, may_work_later, why_and_help};
use crate::{Act, Files, Look, Pane, page};
use speed_base::index::{FOLDER, HIDDEN, Id, Index, READ, TOP};
use speed_base::shelf::Shelf;
use speed_base::windows::{Known, known_folder, who_has_open};
use crate::more::More;
use crate::number::Number;
use crate::older::{ABOUT, OLDER, Older};
use crate::origin::{How, Origin};
use crate::versions::is_kept;
use crate::virus::{self, Check};
use crate::auto::can_start_from;
use crate::automate::{AUTOMATE, AUTOMATIONS};
use speed_change::{Done, Flow, Folders, Had, History, Job, NameTrouble, Old, Path, Progress, Rules, Step, Taken, Trouble, Way, Why, With, ending_at, has_bin, is_in, join, name_of, parent, run, take_out_drive, tops, trouble_with_name};
use speed_window::{Copied, Event, Fate, Held, Load, Rect, Words, copy_files, copy_text, forget_files, has_files, has_picture, has_text, key, open_with, paste_files, paste_picture, paste_text, print_file, put_on_desktop, ask_admin, run_as_admin, start_of_text, wide};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::ffi::OsString;
use std::os::windows::{ffi::{OsStrExt, OsStringExt}, process::CommandExt};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Things that can be done, from a button, the menu or the keys.
/// The question is about the drive, or about the folder.
fn filled(at: &[u16]) -> &'static str {
    if at.len() > 2 { GREW } else { FILLED }
}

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
    /// To where an address is typed, and to the one on the clipboard.
    ToAddress,
    ToCopied,
    /// The words that are typed.
    CutWords,
    CopyWords,
    PasteWords,
    MarkWords,
    /// So many places back, or forward again.
    Been(bool, usize),
    /// Keep a folder in the side panel, or take it off again.
    Pin,
    Unpin,
    /// Whether hidden things show.
    Hidden(bool),
    Pack,
    Unpack,
    /// Puts them in a new folder, right where they are.
    Gather,
    /// A shortcut on the desktop, or on the other side.
    Shortcut,
    /// A window for typing commands, in the folder on the screen.
    Terminal,
    /// Another window like this one, with the same folder.
    NewWindow,
    /// Everything on the page that is not picked now.
    PickRest,
    /// One more of it, right next to it.
    Twin,
    /// Marks things so that they do not show, or ends that.
    Veil(bool),
    /// By a quarter, or as in a mirror. And the menu of the mirrors.
    Turn(Way),
    Flips,
    /// Puts a frame over a photo, gives it another shape, and saves what is in it: as a new one, or over the old one.
    Crop,
    CropAs(usize),
    CropTurn,
    CropSave(bool),
    CropEnd,
    Print,
    /// The picture behind everything on the desktop.
    OnDesktop,
    /// The number that belongs to exactly this file, and its copy.
    Number,
    CopyNumber,
    /// Where one thing is from, and the address of the website.
    Origin,
    CopyOrigin,
    /// The line or the button with this number, in a dialog that knows itself what it does.
    Tick(usize),
    /// What pictures can become, and one of them.
    Becomes,
    Become(crate::turn::Into),
    /// Files that are too big for something, and a piece of a film.
    Fit,
    CutFilm,
    Trim(crate::trim::Step),
    /// The pages of a PDF, one of them, and what can be done with them. And several PDFs as one.
    Pages,
    Leaf(usize),
    Book(crate::book::Step),
    Join,
    /// A folder that sorts its files by itself.
    Tidy,
    /// What happens by itself from now on, as somebody says it in plain English.
    Automate,
    /// What happens when a drive is plugged in.
    Plugged,
    /// Whether there are viruses in it, what a website says, and away with what was found.
    Viruses,
    AskWebsite,
    AskSecond,
    BinBad,
    /// What was copied in another app becomes a file here.
    PutPicture,
    PutWords,
    /// The menu of what is not needed every day.
    Rarely,
    /// With a password: one new file, into a vault, a new vault here, and opening and closing what has one.
    Lock,
    Vault,
    NewVault,
    Unlock,
    LockUp,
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
    /// Files that are there twice, in the same way, and picking all but one of each.
    Twice,
    /// Which of the photos and documents that are alike is the best, and how that is found out.
    Best,
    Why,
    PickExtra,
    /// What grew in the last days.
    Grown,
    /// What can go.
    Clean,
    ToPhone,
    /// Folders with nothing in them, in the same way.
    Hollow,
    /// What went away, in the same way, or from the whole PC.
    Gone,
    AllGone,
    /// Everything that happened in it, and how that is known.
    Happened,
    AboutHappened,
    /// About one thing that went: out of the recycle bin with it, and yes to that. To where it is now, to where it was,
    /// and its old address.
    PutBack,
    DoPutBack,
    ShowGone,
    WasIn,
    CopyWas,
    /// What is remembered about such things: says it, forgets it, or turns it on and off.
    Memory,
    /// The safety net: says what it does, turns it on or off, or lets go of what was deleted.
    Net,
    Hold(bool),
    LetGo,
    /// Asks whether to look further back, and does it.
    Further,
    LookFurther,
    Forget,
    Remember(bool),
    /// The colours to choose from, and the one that was chosen.
    Labels,
    Label(Option<u8>),
    /// What is looked for now goes on the side, or off it. Or the one on this place there goes.
    KeepSearch,
    DropSearch(usize),
    /// What is different in two folders, whether every byte is compared, and what to do about it.
    Compare,
    Every,
    Same(Wish),
    /// Yes to that.
    DoSame,
    /// Folders that other apps open: asks whether they are to open here, does it, or puts it back.
    Folders,
    FoldersOn,
    FoldersOff,
    /// Picks what the other side does not have.
    PickMissing,
    /// All versions of a document, and what can be done with one of them: it takes the place of the document, or goes next
    /// to it, or goes for good.
    Older,
    GoBackTo,
    CopyOut,
    DropVersion,
    /// Keeping versions, on or off.
    AboutVersions,
    NewTab,
    /// The tab that was closed last.
    Reopen,
    /// Put what is being carried into the folder on the screen.
    Put,
    Undo,
    Redo,
    PickAll,
    Clear,
    Cancel,
    Stop,
    /// Holds a job, or lets it go on.
    Pause,
    ForGood,
    Keep,
    StopAndClose,
    /// Dialogs: what is being done, what did not work, what is known about the drives, and why a search is slow.
    Work,
    Bad,
    Known,
    Slow,
    /// Closes them.
    Hide,
    /// Does what did not work once more, and reads all drives once more.
    Again,
    ReadAgain,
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
    /// How wide the words about it were at most, so that the buttons next to them stand still.
    pub wide: Cell<f32>,
    pace: RefCell<Pace>,
    /// What the drives and we do meanwhile.
    pub watching: Watching,
}

impl Busy {
    /// How much is done, from 0 to 1. None as long as nobody knows how much it is.
    pub fn part(&self) -> Option<f32> {
        let of = |done: &std::sync::atomic::AtomicU64, total: &std::sync::atomic::AtomicU64| (done.load(Relaxed), total.load(Relaxed));
        let (bytes, files) = (of(&self.progress.done, &self.progress.total), of(&self.progress.files, &self.progress.all));
        let (done, total) = if bytes.1 > 0 { bytes } else { files };
        (total > 0).then(|| (done as f64 / total as f64).min(1.0) as f32)
    }

    /// In seconds, as far as that can be said.
    pub fn left(&self) -> Option<f64> {
        let (done, total) = (self.progress.done.load(Relaxed), self.progress.total.load(Relaxed));
        let mut pace = self.pace.borrow_mut();
        pace.mark(self.since.elapsed(), done);
        pace.left(total).filter(|_| done < total)
    }

    pub fn is_paused(&self) -> bool {
        self.progress.pause.load(Relaxed) && !self.progress.stop.load(Relaxed)
    }

    /// Only a job that says how far it is can wait in the middle.
    pub fn can_pause(&self) -> bool {
        let (done, total) = (self.progress.done.load(Relaxed), self.progress.total.load(Relaxed));
        self.is_paused() || done < total
    }

    /// "Copying plan.txt to Old. 1.2 GB of 4 GB, about 2 minutes left."
    fn says(&self) -> String {
        let (done, total) = (self.progress.done.load(Relaxed), self.progress.total.load(Relaxed));
        if self.progress.stop.load(Relaxed) {
            return "Stopping.".into();
        }
        if total == 0 {
            return format!("{}{}.", if self.is_paused() { "Paused. " } else { "" }, self.words);
        }
        let far = format!("{}. {} of {}", self.words, say::size(done.clamp(1, total)), say::size(total));
        if self.is_paused() {
            return format!("Paused. {far}.");
        }
        let mut pace = self.pace.borrow_mut();
        pace.mark(self.since.elapsed(), done);
        match pace.left(total) {
            Some(left) if done < total => format!("{far}, {}.", say::left(left)),
            _ => format!("{far}."),
        }
    }
}

/// How fast a job is, to say how long it still takes. Time in which it was paused does not count.
#[derive(Default)]
struct Pace {
    /// How far it was, by the time it had worked until then. Only the last few seconds are kept.
    marks: VecDeque<(f64, u64)>,
    rested: Duration,
    resting: Option<Instant>,
}

impl Pace {
    fn mark(&mut self, since: Duration, done: u64) {
        let at = since.saturating_sub(self.rested).as_secs_f64();
        if done > 0 && self.marks.back().is_none_or(|m| at - m.0 >= 0.2) {
            self.marks.push_back((at, done));
            while self.marks.get(1).is_some_and(|m| at - m.0 >= 10.0) {
                self.marks.pop_front();
            }
        }
    }

    /// In seconds. None as long as it would be a wild guess.
    fn left(&self, total: u64) -> Option<f64> {
        let (from, to) = (*self.marks.front()?, *self.marks.back()?);
        (to.0 - from.0 >= 2.5 && to.1 > from.1).then(|| total.saturating_sub(to.1) as f64 * (to.0 - from.0) / (to.1 - from.1) as f64)
    }

    fn rest(&mut self, on: bool) {
        if on {
            self.resting.get_or_insert_with(Instant::now);
        } else if let Some(since) = self.resting.take() {
            self.rested += since.elapsed();
        }
    }
}

/// Something only the person can decide.
pub enum Ask {
    /// What it is, why the bin cannot take it, and how big it is.
    ForGood(Vec<Path>, String, Counted),
    /// Making two folders the same.
    Same(Box<Same>),
    /// Whether something is to come back out of the recycle bin.
    PutBack(Box<Gone>),
    /// What to do with what is remembered of so many things.
    Memory(usize),
    Net,
    Further,
    /// Whether folders from other apps are to open here.
    Folders,
    Close,
}

/// What would be done, and what goes away by it.
pub struct Same {
    pub job: Job,
    pub title: String,
    pub words: String,
    pub goes: Counted,
    pub button: &'static str,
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
    /// What did not work in the last job, and why.
    pub bad: Option<Bad>,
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

    /// So many jobs wait for the one that is being done.
    pub fn waits(&self) -> usize {
        self.line.len()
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

const TIDY: &str = "Tidy this folder";
const KEPT_TIDY: &str = "It keeps itself tidy";
const UNPIN: &str = "Take it off the side";
const TO_COPIED: &str = "Go to the copied address";

/// The words that open the dialog about the drives.
const KNOWS: &str = "What Speed Files knows";

/// The files in these, or enough of them to find out who is in the way.
fn files_in(mut line: Vec<Path>) -> Vec<Path> {
    const ENOUGH: usize = 1000;
    let mut files = Vec::new();
    while let Some(path) = line.pop().filter(|_| files.len() < ENOUGH) {
        let at = std::path::PathBuf::from(OsString::from_wide(&path));
        match std::fs::symlink_metadata(&at) {
            Ok(about) if about.is_symlink() => {}
            Ok(about) if about.is_dir() => line.extend(std::fs::read_dir(&at).into_iter().flatten().flatten().take(ENOUGH).map(|f| f.path().as_os_str().encode_wide().collect::<Path>())),
            _ => files.push(path),
        }
    }
    files
}

pub fn text(path: &[u16]) -> String {
    String::from_utf16_lossy(path)
}

/// "plan.txt", or "3 things".
fn called(what: &[Path]) -> String {
    if let [one] = what { text(name_of(one)) } else { say::many(what.len(), "thing") }
}

/// These words get the name of the app as soon as it is known.
const IN_USE: &str = "it is open in another app";

pub fn reason(why: Why) -> String {
    match why {
        Why::NotHere => "it is not there any more".into(),
        Why::NoPlace => "the folder it should go to is not there any more".into(),
        Why::AlreadyThere => "it is already here".into(),
        Why::InsideItself => "a folder cannot go inside itself".into(),
        Why::Needed => "Windows needs it where it is".into(),
        Why::Taken => "something else here has that name".into(),
        Why::BadName => "Windows cannot use that name".into(),
        Why::InUse => IN_USE.into(),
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
        Why::Damaged => "it is damaged".into(),
        Why::Locked => "it needs a password".into(),
        Why::WrongPassword => "that is not its password".into(),
        Why::OnlyItsApp => "it has a password, and only the app that made it can open it then".into(),
        Why::NoLock => "the encryption in Windows does not work here".into(),
        Why::OtherZip => "it is packed in a way that Speed Files does not know".into(),
        Why::CannotTurn => "that cannot be done with it without making it worse. It works with most JPG and PNG photos".into(),
        Why::CannotRead => "this kind of picture cannot be read here, or it is broken".into(),
        Why::FromShop(what) => format!("Windows cannot open this kind of photo here. For most it needs {what} from the Microsoft Store"),
        Why::Protected => "it needs a password, or whoever made it wants it to stay as it is".into(),
        Why::CannotPlay => "Windows cannot read this film or song here, or it is broken".into(),
        Why::CannotShrink => "it cannot get that small and still be of use".into(),
        Why::TooBig => "it is bigger than 1 GB".into(),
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

/// What Windows opens folders with, and this app as it is running now.
fn folders() -> Option<Folders> {
    Some(Folders::of_windows(std::env::current_exe().ok()?.to_str()?))
}

/// The line in a menu that turns it on, or off again.
fn folders_line() -> Option<(String, &'static str, Do)> {
    let folders = folders()?;
    Some(if folders.is_on() { ("Folders from other apps open here".into(), "✓", Do::FoldersOff) } else { ("Open folders from other apps here".into(), "", Do::Folders) })
}

/// What was moved or renamed keeps its colour label, also if the folder around it was. Says whether any did.
/// There can be very many of both, so every step is only looked up.
fn labels_go_along(labels: &mut [(Path, u8)], steps: &[Step]) -> bool {
    let mut moves: HashMap<&[u16], Vec<(usize, &Path)>> = HashMap::new();
    if !labels.is_empty() {
        for (n, step) in steps.iter().enumerate() {
            if let Step::Moved { from, to } = step {
                moves.entry(from).or_default().push((n, to));
            }
        }
    }
    let mut any = false;
    for (path, _) in labels.iter_mut().filter(|_| !moves.is_empty()) {
        // One after the other, as it happened. A thing can have been moved more than once.
        let mut next = 0;
        loop {
            let ways = std::iter::successors(Some(&path[..]), |p| parent(p));
            let first = ways.filter_map(|way| Some((moves.get(way)?.iter().find(|m| m.0 >= next)?, way.len()))).min_by_key(|m| m.0.0);
            let Some((&(n, to), len)) = first else { break };
            *path = [&to[..], &path[len..]].concat();
            (next, any) = (n + 1, true);
        }
    }
    any
}

/// Two folders on the drives, and not one in the other.
fn can_compare(a: &[u16], b: &[u16]) -> bool {
    !is_far(a) && !is_far(b) && !is_in(a, b) && !is_in(b, a)
}

pub fn place_name(path: &[u16]) -> String {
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
        Job::Unpack { zip, .. } => format!("{} {}", if is_vault_here(zip) { "Taking things out of" } else { "Unpacking" }, place_name(zip)),
        Job::Lock { what, .. } => format!("Locking {}", called(what)),
        Job::Keep { what, vault, .. } if what.is_empty() => format!("Making {}", place_name(vault)),
        Job::Keep { what, vault, .. } => format!("Locking {} in {}", called(what), place_name(vault)),
        Job::Fetch { what, into } => format!("Copying {} from the phone to {}", say::many(what.len(), "thing"), place_name(into)),
        Job::Send { what, .. } => format!("Copying {} to the phone", called(what)),
        Job::Move { what, into } => format!("Moving {} to {}", called(what), place_name(into)),
        Job::Copy { what, into } => format!("Copying {} to {}", called(what), place_name(into)),
        Job::Delete { what } => format!("Putting {} in the recycle bin", called(what)),
        Job::DeleteForGood { what } => format!("Deleting {}", called(what)),
        Job::Rename { .. } => "Changing the name".into(),
        Job::NewFolder { .. } => "Making a folder".into(),
        Job::Gather { what, .. } => format!("Putting {} in a new folder", called(what)),
        Job::Shortcut { what, .. } => format!("Making {}", say::many(what.len(), "shortcut")),
        Job::ReadOnly { .. } | Job::Hide { .. } => "Changing it".into(),
        Job::Cut { what, .. } => format!("Cropping {}", called(std::slice::from_ref(what))),
        Job::Turn { what, way } if way.is_flip() => format!("Flipping {}", if what.len() == 1 { called(what) } else { say::many(what.len(), "photo") }),
        Job::Turn { what, .. } => format!("Turning {}", if what.len() == 1 { called(what) } else { say::many(what.len(), "photo") }),
        Job::Match { .. } => "Making them the same".into(),
        Job::Sort { into, .. } => format!("Tidying {}", place_name(into)),
        Job::Flow { way, what, .. } => {
            let what: Vec<&(Path, Path)> = what.iter().collect();
            let it = if let [one] = what[..] { place_name(&one.0) } else { say::many(what.len(), "thing") };
            let into = what.first().and_then(|w| parent(&w.1)).map(place_name).unwrap_or_default();
            match way {
                Flow::Move => format!("Moving {it} to {into}"),
                Flow::Copy => format!("Copying {it} to {into}"),
                Flow::Bin => format!("Putting {it} in the recycle bin"),
            }
        }
        Job::Bring { from, into } => format!("Copying what is new from {} to {}", place_name(from), place_name(into)),
        Job::Make { what, .. } => format!("Making {}", if let [one] = &what[..] { text(&one.name) } else { say::many(what.len(), "file") }),
        Job::GoBack { what, .. } => format!("Bringing back a version of {}", place_name(what)),
        Job::PutBack { .. } | Job::Undo { .. } => "Putting it back".into(),
        Job::Redo { .. } => "Doing it again".into(),
    }
}

/// "2 things copied, 1 replaced". What is 0 is left out.
fn numbers(all: &[(usize, &str)]) -> String {
    let some: Vec<String> = all.iter().filter(|a| a.0 > 0).enumerate().map(|(n, (many, what))| if n == 0 { format!("{} {what}", say::many(*many, "thing")) } else { format!("{} {what}", say::count(*many)) }).collect();
    some.join(", ")
}

/// What can be run as an administrator.
fn is_program(name: &[u16]) -> bool {
    let name = text(name).to_lowercase();
    [".exe", ".bat", ".cmd", ".com", ".msc", ".lnk"].iter().any(|end| name.ends_with(end))
}

/// Photos that can be turned, flipped and cropped without making them worse.
pub fn turns(name: &[u16]) -> bool {
    kinds::ending(&text(name)).is_some_and(|end| ["jpg", "jpeg", "jfif", "png"].iter().any(|e| end.eq_ignore_ascii_case(e)))
}

/// What apps can print without being asked anything.
fn prints(name: &[u16]) -> bool {
    matches!(kinds::kind(&text(name)), Kind::Photo | Kind::Pdf | Kind::Document | Kind::Text | Kind::Sheet | Kind::Slides)
}

/// What Windows takes as the picture on the desktop.
fn hangs(name: &[u16]) -> bool {
    kinds::ending(&text(name)).is_some_and(|end| ["jpg", "jpeg", "jfif", "png", "bmp"].iter().any(|e| end.eq_ignore_ascii_case(e)))
}

/// More than this at once is hardly ever meant, and every one of them opens an app.
const PRINTS: usize = 15;

/// A window that is only being tried out never changes anything outside of it.
pub fn is_trying() -> bool {
    cfg!(debug_assertions) && std::env::var_os("SPEED_TEST_DRIVES").is_some()
}

/// A copy right next to what it was made of.
fn is_twin(job: &Job) -> bool {
    matches!(job, Job::Copy { what, into } if what.iter().all(|p| parent(p).is_some_and(|up| up == *into)))
}

/// Where the ones without a lock are now that they are locked too.
fn old_ones(old: Old, many: usize, done: &Done) -> &'static str {
    if done.troubles.iter().any(|t| t.why == Why::OldOneStays) {
        return ""; // that is said at the end
    }
    match (old, many == 1) {
        (Old::Stay, true) => " The one without a lock is still where it was.",
        (Old::Stay, _) => " The ones without a lock are still where they were.",
        (Old::Bin, true) => " The one without a lock is in the recycle bin.",
        (Old::Bin, _) => " The ones without a lock are in the recycle bin.",
        (Old::Gone, true) => " The one without a lock is deleted.",
        (Old::Gone, _) => " The ones without a lock are deleted.",
    }
}

/// What came of it, in words. Empty if the page itself shows it well enough.
fn outcome(job: &Job, done: &Done) -> String {
    let news: Vec<&Path> = done.steps.iter().map(|s| match s { Step::Moved { to, .. } | Step::Copied { to } => to, Step::Binned { from, .. } => from, Step::Made { at } | Step::Removed { at } | Step::ReadOnly { at, .. } | Step::Hidden { at, .. } | Step::Turned { at, .. } => at }).collect();
    let (n, are) = (news.len(), if news.len() == 1 { "is" } else { "are" });
    let names = match news[..] {
        [one] => text(name_of(one)),
        _ => say::many(n, "thing"),
    };
    let mut words: Vec<String> = Vec::new();
    match job {
        Job::Move { into, .. } if n > 0 => words.push(format!("{names} {are} now in {}.", place_name(into))),
        Job::Copy { .. } if n > 0 && is_twin(job) => words.push(if n == 1 { format!("The copy is called {names}.") } else { format!("{} are here now, with a number behind the name.", say::many(n, "copy").replace("copys", "copies")) }),
        Job::Copy { into, .. } if n > 0 => words.push(if n == 1 { format!("A copy of {names} is now in {}.", place_name(into)) } else { format!("Copies of {names} are now in {}.", place_name(into)) }),
        Job::Gather { .. } if n > 1 => {
            let (n, folder) = (n - 1, text(name_of(news[0])));
            words.push(format!("{} {} now in {folder}.", if n == 1 { text(name_of(news[1])) } else { say::many(n, "thing") }, if n == 1 { "is" } else { "are" }));
        }
        Job::Shortcut { what, into } if n > 0 => {
            let desktop = known_folder(Known::Desktop).is_some_and(|d| d == *into);
            let place = if desktop { "on the desktop".into() } else { format!("in {}", place_name(into)) };
            words.push(if what.len() == 1 { format!("A shortcut to {} is now {place}.", called(what)) } else { format!("{} {are} now {place}.", say::many(n, "shortcut")) });
        }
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
        Job::Lock { what, name, old, .. } if done.troubles.iter().all(|t| t.why == Why::OldOneStays) && !done.stopped => {
            let made = done.steps.iter().find_map(|s| if let Step::Copied { to } = s { Some(text(name_of(to))) } else { None }).unwrap_or_else(|| text(name));
            words.push(format!("{made} is ready, and locked.{}", old_ones(*old, what.len(), done)));
        }
        Job::Keep { what, .. } if what.is_empty() => words.extend(done.vault.as_ref().map(|v| format!("{} is ready. Drop things in, and they get locked.", place_name(v)))),
        Job::Keep { vault, over: true, .. } if !done.kept.is_empty() => words.push(format!(
            "What you changed in {} is in {} now.{}",
            called(&done.kept),
            place_name(vault),
            if done.over > 0 { " The old one is in the recycle bin, still locked." } else { "" }
        )),
        Job::Keep { vault, old, .. } if !done.kept.is_empty() => {
            let k = done.kept.len();
            words.push(format!("{} {} now in {}.{}", called(&done.kept), if k == 1 { "is" } else { "are" }, place_name(done.vault.as_ref().unwrap_or(vault)), old_ones(*old, k, done)));
        }
        Job::Unpack { into, .. } | Job::Fetch { into, .. } if n > 0 => words.push(format!("{names} {are} now in {}.", place_name(into))),
        Job::Send { .. } if done.count > 0 => words.push(format!("{} copied to the phone. What is here stays here.", say::many(done.count, "thing"))),
        Job::Rename { what, .. } if n > 0 => words.push(format!("{} is now called {names}.", text(name_of(what)))),
        Job::ReadOnly { on: true, .. } if n > 0 => words.push(format!("{names} {are} read only now, so nobody changes {} by mistake.", if n == 1 { "it" } else { "them" })),
        Job::ReadOnly { .. } if n > 0 => words.push(format!("{names} can be changed again.")),
        Job::PutBack { what } if n > 0 => {
            // The folders that had to be made again are not what was asked for.
            let back: Vec<&Path> = done.steps.iter().filter_map(|s| if let Step::Copied { to } = s { Some(to) } else { None }).collect();
            words.push(match (&back[..], &what[..]) {
                ([one], [(home, _)]) if name_of(one) != name_of(home) => format!("{} is back in {}, as {}.", text(name_of(home)), place_name(parent(home).unwrap_or_default()), text(name_of(one))),
                ([one], _) => format!("{} is back in {}.", text(name_of(one)), place_name(parent(one).unwrap_or_default())),
                (all, _) => format!("{} are back.", say::many(all.len(), "thing")),
            });
        }
        Job::Hide { on: true, .. } if n > 0 => words.push(format!("{names} {are} hidden now. Ctrl H shows hidden things.")),
        Job::Hide { .. } if n > 0 => words.push(format!("{names} {} again.", if n == 1 { "shows" } else { "show" })),
        Job::Cut { over: false, .. } if n > 0 => words.push(format!("The new photo is called {names}. The old one is as it was.")),
        Job::Cut { what, .. } if n > 0 => words.push(format!("{} is cropped. The old one is in the recycle bin.", text(name_of(what)))),
        Job::Turn { way, .. } if n > 1 => words.push(format!("{} are {}.", say::many(n, "photo"), if way.is_flip() { "flipped" } else { "turned" })),
        Job::Match { away, for_good, .. } => {
            let count = |fits: &dyn Fn(&Step) -> bool| done.steps.iter().filter(|s| fits(s)).count();
            // What replaces something is copied first and then gets the name, so it is there as both.
            let moved = count(&|s| matches!(s, Step::Moved { .. }));
            let copied = count(&|s| matches!(s, Step::Copied { .. })).saturating_sub(moved);
            let replaced = moved + done.replaced.len();
            let binned: HashSet<&Path> = away.iter().map(|a| &a.0).collect();
            let deleted = count(&|s| matches!(s, Step::Binned { from, .. } if binned.contains(from))) + done.count;
            let parts = numbers(&[(copied, "copied"), (replaced, "replaced"), (deleted, "deleted")]);
            if !parts.is_empty() {
                let lost = done.replaced.len() + done.count > 0;
                words.push(format!("{parts}.{}", if replaced + deleted > 0 && for_good.is_empty() { " The old ones are in the recycle bin." } else if lost && !done.steps.is_empty() { " Undo cannot bring back the old ones." } else { "" }));
            }
        }
        Job::Sort { into, .. } => {
            let moved: Vec<(&Path, &Path)> = done.steps.iter().filter_map(|s| if let Step::Moved { from, to } = s { Some((from, to)) } else { None }).collect();
            match moved[..] {
                [] => {}
                [(_, to)] => words.push(format!("{} is tidy: {} is now in {}.", place_name(into), text(name_of(to)), place_name(parent(to).unwrap_or_default()))),
                _ => {
                    let mut folders: Vec<&[u16]> = moved.iter().filter_map(|m| parent(m.1)).collect();
                    folders.dedup();
                    words.push(format!("{} is tidy: {} are now in {}.", place_name(into), say::many(moved.len(), "file"), if let [one] = folders[..] { place_name(one) } else { format!("{} folders", folders.len()) }));
                }
            }
        }
        Job::Flow { way, what, by_itself, .. } => {
            let n = crate::auto::count(*way, done);
            // Where the first one went says enough. With subfolders there can be many places.
            let first = done.steps.iter().find_map(|s| match s { Step::Moved { to, .. } | Step::Copied { to } => Some(to), Step::Binned { from, .. } => Some(from), _ => None });
            let first = first.or(done.replaced.first()).or(what.first().map(|w| &w.0));
            let it = if n == 1 { first.map(|p| place_name(p)).unwrap_or_default() } else { say::many(n, "thing") };
            let into = first.and_then(|p| parent(p)).map(place_name).unwrap_or_default();
            let many = if n == 1 { "is" } else { "are" };
            words.extend((n > 0).then(|| match way {
                Flow::Move => format!("{it} {many} now in {into}."),
                Flow::Copy if n == 1 => format!("A copy of {it} is now in {into}."),
                Flow::Copy => format!("{it} copied to {into}."),
                Flow::Bin => format!("{it} {many} in the recycle bin."),
            }));
            if *by_itself && done.stopped {
                words.push("That automation is stopped now. You find it under Automations, where you can start it again.".into());
                return words.join(" ");
            }
            if n == 0 && done.troubles.is_empty() {
                words.push("There was nothing to do.".into());
            }
        }
        Job::Bring { from, into } => {
            let count = |fits: &dyn Fn(&Step) -> bool| done.steps.iter().filter(|s| fits(s)).count();
            let moved = count(&|s| matches!(s, Step::Moved { .. }));
            let copied = count(&|s| matches!(s, Step::Copied { .. })).saturating_sub(moved);
            let replaced = moved + done.replaced.len();
            let parts = numbers(&[(copied, "copied"), (replaced, "replaced by newer")]);
            if !parts.is_empty() {
                let there = if name_of(from) == name_of(into) { parent(into).unwrap_or(into) } else { into };
                words.push(format!("{} to {}: {parts}.{}", place_name(from), place_name(there), if moved > 0 { " The old ones are in the recycle bin." } else { "" }));
            } else if done.troubles.is_empty() && !done.stopped {
                words.push(format!("{} has everything from {} already.", place_name(into), place_name(from)));
            }
        }
        Job::Make { what, folder, .. } if n > 0 => {
            let files = done.steps.iter().filter(|s| matches!(s, Step::Copied { .. })).count();
            let place = if folder.is_some() { text(name_of(news[0])) } else { place_name(&what[0].into) };
            words.push(if files == 1 && folder.is_none() { format!("{names} is ready. {} as it was.", if what[0].from.is_empty() { "The rest is" } else { "What it was made of is" }) } else { format!("{} are now in {place}. The old ones are as they were.", say::many(files, "new file")).replace("1 new file are", "1 new file is") });
        }
        Job::GoBack { beside: Some(_), .. } if n > 0 => words.push(format!("That version is next to the document now. It is called {names}.")),
        Job::GoBack { what, .. } if n > 0 || !done.replaced.is_empty() => {
            let binned = done.steps.iter().any(|s| matches!(s, Step::Binned { .. }));
            let then = if binned { " How it was until now is in the recycle bin, and kept as a version." } else if !done.replaced.is_empty() { " How it was until now is kept as a version." } else { "" };
            words.push(format!("{} is back as it was then.{then}", text(name_of(what))));
        }
        Job::Undo { .. } if done.count > 0 => words.push("Back as it was.".into()),
        Job::Redo { .. } if done.count > 0 => words.push("Done again.".into()),
        _ => {}
    }
    if done.numbered > 0 && !matches!(job, Job::NewFolder { .. } | Job::NewFile { .. }) && !is_twin(job) {
        words.push(if done.numbered == 1 { "One name was taken, so it got a number.".into() } else { format!("{} names were taken, so they got numbers.", say::count(done.numbered)) });
    }
    if done.stopped {
        words.push(match job {
            Job::Pack { .. } => "Stopped. No zip was made.".into(),
            Job::Lock { .. } => "Stopped. No locked file was made.".into(),
            Job::Unpack { .. } | Job::Fetch { .. } | Job::Send { .. } => "Stopped. The rest was left out.".into(),
            _ if n == 0 && done.count == 0 && done.replaced.is_empty() => "Stopped. Everything is where it was.".into(),
            _ => "Stopped. The rest is where it was.".into(),
        });
    }
    if !done.troubles.is_empty() {
        words.push(match job {
            Job::Rename { .. } if done.troubles[0].why == Why::Taken => "Something else here has that name already.".into(),
            Job::NewFolder { .. } => format!("No folder was made: {}.", reason(done.troubles[0].why)),
            Job::Gather { into, .. } if done.troubles[0].path == *into => format!("No folder was made: {}.", reason(done.troubles[0].why)),
            Job::Shortcut { .. } if done.troubles.len() == 1 => format!("{} got no shortcut: {}.", text(name_of(&done.troubles[0].path)), reason(done.troubles[0].why)),
            Job::Shortcut { .. } => format!("{} got no shortcut. The first is {}: {}.", say::many(done.troubles.len(), "thing"), text(name_of(&done.troubles[0].path)), reason(done.troubles[0].why)),
            Job::NewFile { .. } => format!("No file was made: {}.", reason(done.troubles[0].why)),
            Job::RenameMany { .. } => not_done(&done.troubles, "renamed"),
            Job::Replace { .. } => not_done(&done.troubles, "replaced"),
            Job::Pack { .. } => format!("No zip was made: {}.", reason(done.troubles[0].why)),
            Job::Lock { .. } if done.troubles[0].why != Why::OldOneStays => format!("No locked file was made, because of {}: {}.", text(name_of(&done.troubles[0].path)), reason(done.troubles[0].why)),
            Job::Keep { .. } if done.troubles.iter().all(|t| t.why != Why::OldOneStays) => not_done(&done.troubles, "put in the vault"),
            Job::Unpack { .. } => not_done(&done.troubles, "unpacked"),
            Job::Fetch { .. } | Job::Send { .. } => not_done(&done.troubles, "copied"),
            Job::DeleteForGood { .. } => not_done(&done.troubles, "deleted"),
            Job::Hide { .. } => not_done(&done.troubles, "changed"),
            Job::PutBack { .. } => not_done(&done.troubles, "put back"),
            Job::Turn { way, .. } => not_done(&done.troubles, if way.is_flip() { "flipped" } else { "turned" }),
            Job::Match { away, .. } => {
                let why = match done.troubles[0].why {
                    Why::Changed => "it is not as it was when they were compared".into(),
                    why => reason(why),
                };
                let first = text(name_of(&done.troubles[0].path));
                let all = if done.troubles.len() == 1 { format!("{first} stayed as it was: {why}.") } else { format!("{} stayed as they were. The first is {first}: {why}.", say::many(done.troubles.len(), "thing")) };
                // It may be that they got as far as deleting, and only something there did not work.
                if done.troubles.iter().all(|t| away.iter().any(|a| a.0 == t.path)) || away.is_empty() { all } else { all + " So nothing was deleted." }
            }
            Job::Make { .. } => not_done(&done.troubles, "done"),
            Job::GoBack { .. } => not_done(&done.troubles, "changed"),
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
            Step::Copied { to: at } | Step::Binned { from: at, .. } | Step::Made { at } | Step::Removed { at } | Step::ReadOnly { at, .. } | Step::Hidden { at, .. } | Step::Turned { at, .. } => add(at),
        }
    }
    done.troubles.iter().for_each(|t| add(&t.path));
    match job {
        Job::DeleteForGood { what } => what.iter().for_each(|p| add(p)),
        Job::Match { away, .. } => away.iter().map(|a| &a.0).chain(&done.replaced).for_each(|p| add(p)),
        Job::PutBack { what } => what.iter().for_each(|(_, bin)| add(bin)),
        Job::Sort { what, .. } => what.iter().flat_map(|w| w.1.first()).for_each(|p| add(p)),
        Job::Bring { .. } | Job::Flow { .. } => done.replaced.iter().for_each(|p| add(p)),
        Job::GoBack { what, .. } => add(what),
        _ => {}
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

    /// What is known about something that went away: the one with this path, or the one in the hand.
    pub fn gone(&self, what: &[Path]) -> Option<&Gone> {
        match what {
            [] if self.holds() && self.picked.is_empty() => self.page.extra(self.held)?.gone.as_deref(),
            [path] => self.page.extras.iter().filter_map(|e| e.gone.as_deref()).find(|g| g.path == *path),
            _ => None,
        }
    }

    /// The version of a document that is in the hand.
    pub fn version(&self) -> Option<&Older> {
        self.page.extra(self.held).filter(|_| self.holds() && self.picked.is_empty())?.version.as_deref()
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

    /// The same, or a place in a vault that is open.
    pub fn target(&self) -> Option<Path> {
        let open = self.page.own.as_ref().is_some_and(|o| o.vault && o.trouble.is_none());
        self.folder().or_else(|| self.address().filter(|_| open))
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
    pub fn pane(&self) -> &Pane {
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
            Some(_) if pane.gone(&[]).is_some() || pane.version().is_some() => Vec::new(), // there is nothing to take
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

    /// The folder on the other side, when both are on the screen. It may be an open vault.
    fn other_target_of(&self, pane: usize) -> Option<Path> {
        let tab = &self.tabs[self.tab];
        (tab.panes.len() == 2).then(|| tab.panes[1 - pane].target()).flatten()
    }

    fn other_folder_of(&self, pane: usize) -> Option<Path> {
        let tab = &self.tabs[self.tab];
        (tab.panes.len() == 2).then(|| tab.panes[1 - pane].folder()).flatten()
    }

    pub fn tell(&mut self, words: impl Into<String>) {
        self.said = words.into();
        self.hands.offer = None;
        self.hands.bad = None;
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

    /// What was picked is not any more, and everything else is.
    fn pick_rest(&mut self) {
        let shelf = self.shelf.clone();
        let index = shelf.index.read().unwrap();
        let me = self.me();
        if me.page.own.is_none() && me.page.age != shelf.age() {
            return;
        }
        let was = std::mem::take(&mut me.picked);
        me.picked = (0..me.page.rows.len()).filter(|&n| me.can_pick(n)).filter_map(|n| me.row_path(&index, n)).filter(|p| !was.contains(p)).collect();
        (me.anchor, me.picked_size) = (None, 0);
        me.recount(&index);
        self.said.clear();
        self.window.redraw();
    }

    /// Picks what is here and not on the other side, going by the names.
    fn pick_missing(&mut self) {
        let shelf = self.shelf.clone();
        let index = shelf.index.read().unwrap();
        let (tab, age) = (&self.tabs[self.tab], shelf.age());
        let (me, Some(other)) = (&tab.panes[tab.active], tab.panes.get(1 - tab.active)) else { return };
        // The page is about to be worked out again, or the other folder was never read. Then nobody can say.
        let fits = |pane: &Pane| pane.page.own.is_some() || pane.page.age == age;
        let its = other.page.index(&index);
        let there = other.folder().and_then(|at| its.lookup(&at)).filter(|&id| other.page.own.is_some() || its.get(id).is(READ));
        let Some(there) = there.filter(|_| fits(me) && fits(other)) else {
            drop(index);
            return self.tell("The other side is still being read. Try again in a moment.");
        };
        let name = place_name(&other.folder().unwrap_or_default());
        let have: HashMap<&[u8], Id> = its.inside(there).map(|id| (its.plain(id), id)).collect();
        let mine = me.page.index(&index);
        let (mut missing, mut differ) = (BTreeSet::new(), 0);
        for n in (0..me.page.rows.len()).filter(|&n| me.can_pick(n)) {
            let id = me.page.rows[n].id;
            match have.get(mine.plain(id)) {
                None => missing.extend(me.row_path(&index, n)),
                Some(&twin) => {
                    let (a, b) = (mine.get(id), its.get(twin));
                    differ += (!a.is(FOLDER) && !b.is(FOLDER) && a.size != b.size) as usize;
                }
            }
        }
        let also = match differ {
            0 => String::new(),
            1 => format!(" One file with the same name has another size in {name}."),
            n => format!(" {} files with the same name have another size in {name}.", say::count(n)),
        };
        let words = if missing.is_empty() { format!("{name} has everything that is here, by name.{also}") } else { format!("{} missing in {name}.{also}", if missing.len() == 1 { "1 thing is".into() } else { format!("{} things are", say::count(missing.len())) }) };
        let me = self.me();
        me.picked = missing;
        me.anchor = None;
        me.recount(&index);
        drop(index);
        self.tell(words);
    }

    /// Of everything that is there twice: all but the first one.
    fn pick_extra(&mut self) {
        let shelf = self.shelf.clone();
        let index = shelf.index.read().unwrap();
        if self.me().page.age != shelf.age() || !matches!(self.me().place, Place::Twice(_) | Place::Best(_)) || self.me().finding() {
            return;
        }
        let me = self.me();
        let first: HashSet<usize> = me.page.groups.iter().map(|g| g.from).collect();
        let best = matches!(me.place, Place::Best(_));
        let stays = |n: &usize| if best { me.page.why.get(&me.page.rows[*n].id).is_none_or(|w| !w.extra) } else { first.contains(n) };
        me.picked = (0..me.page.rows.len()).filter(|n| !stays(n) && me.can_pick(*n)).filter_map(|n| me.row_path(&index, n)).collect();
        me.anchor = None;
        me.recount(&index);
        let (many, size) = (me.picked.len(), me.picked_size);
        drop(index);
        if best && many == 0 {
            return self.tell("None of them are extra: each of these documents has words that the best one does not have.");
        }
        self.tell(format!("The {} of each stays{}. The other {} {} picked, {} together.", if best { "best" } else { "first" }, if best { ", and so do documents with words of their own" } else { "" }, if many == 1 { "one".into() } else { say::count(many) }, if many == 1 { "is" } else { "are" }, say::size(size)));
    }

    /// These two, or the folders on the two sides.
    fn compare(&mut self, what: &[Path]) {
        let at = self.at();
        let both = match what {
            [a, b] => Some((a.clone(), b.clone())),
            _ => self.pane().folder().zip(self.other_folder_of(at)).map(|(here, there)| if at == 0 { (here, there) } else { (there, here) }),
        };
        match both.filter(|(a, b)| can_compare(a, b)) {
            Some((a, b)) => self.go(Place::Compare(a, b, false)),
            None => {
                if self.tabs[self.tab].panes.len() == 1 {
                    self.sides();
                }
                self.tell("Open the other folder on the other side. Then right-click an empty spot and choose Compare.");
            }
        }
    }

    /// Says what would be done, and asks.
    fn ask_same(&mut self, wish: Wish) {
        let Some(look) = self.pane().page.compared.clone().filter(|l| l.is_over()) else {
            return self.tell("They are still being compared. Try again in a moment.");
        };
        let picked: Vec<Path> = self.pane().picked.iter().cloned().collect();
        let plan = Plan::new(&look.asked, &look.found(), wish, &picked);
        if plan.is_empty() {
            return self.tell(if plan.left > 0 { "These have the same date on both sides, so nobody can say which one is newer. Make one folder like the other." } else { "There is nothing to do for that." });
        }
        let names = names_of(&look.asked.sides);
        // What it does, in the order in which it is done.
        let mut does: Vec<String> = Vec::new();
        for (many, verb) in [(plan.copied, "copies"), (plan.replaced, "replaces"), (plan.deleted, "deletes")].into_iter().filter(|d| d.0 > 0) {
            does.push(format!("{verb} {}", if does.is_empty() { say::many(many, "thing") } else { say::count(many) }));
        }
        let last = does.pop().unwrap_or_default();
        let does = if does.is_empty() { last } else { format!("{} and {last}", does.join(", ")) };
        let mut words = match wish {
            Wish::Like(side) => format!("In {}, this {does}.", names[side]),
            Wish::Both => format!("This {does}, so that both have the newest of everything."),
        };
        if plan.newer > 0 {
            words += &format!(" {} newer than what comes in {} place.", if plan.newer == 1 { "One of the replaced ones is".into() } else { format!("{} of the replaced ones are", say::count(plan.newer)) }, if plan.newer == 1 { "its" } else { "their" });
        }
        if plan.left > 0 {
            words += &format!(" {} the same date on both sides and {}.", if plan.left == 1 { "1 has".into() } else { format!("{} have", say::count(plan.left)) }, if plan.left == 1 { "stays as it is" } else { "stay as they are" });
        }
        // Only the sides where something has to go.
        let goes = |side: &Path| plan.away.iter().map(|a| &a.0).chain(plan.take.iter().filter(|p| p.had != Had::Nothing).map(|p| &p.to)).any(|p| is_in(p, side));
        let some: Vec<usize> = [0, 1].into_iter().filter(|&n| goes(&look.asked.sides[n])).collect();
        let for_good: Vec<Path> = some.iter().map(|&n| look.asked.sides[n].clone()).filter(|side| !has_bin(side)).collect();
        let button = if for_good.is_empty() { "Do it" } else { "Do it for good" };
        words += match (some.len(), for_good.len()) {
            (0, _) => "",
            (_, 0) => " The old ones go to the recycle bin.",
            (a, b) if a == b => " There is no recycle bin there, so the old ones are gone for good.",
            _ => " One of the two has no recycle bin, so the old ones there are gone for good.",
        };
        self.said.clear();
        let title = match wish {
            Wish::Like(side) => format!("Make {} like {}?", names[side], names[1 - side]),
            Wish::Both => "Give both folders everything?".into(),
        };
        let old = plan.away.iter().map(|a| a.0.clone()).chain(plan.take.iter().filter(|p| p.had != Had::Nothing).map(|p| p.to.clone()));
        let goes = Counted::new(&self.shelf.index.read().unwrap(), old);
        self.hands.ask = Some(Ask::Same(Box::new(Same { job: plan.job(for_good), title, words, goes, button })));
        self.window.redraw();
    }

    /// Where a shortcut goes: to the other side if there is one, or else on the desktop.
    fn shortcuts_into(&self, pane: usize) -> Option<Path> {
        match self.other_folder_of(pane) {
            Some(other) => Some(other).filter(|o| !is_phone(o)),
            None => known_folder(Known::Desktop),
        }
    }

    // ---------- The menu ----------

    /// Everything that can be done with these things. Without any, it is about the page.
    pub fn items(&self, index: &Index, i: usize, what: &[Path], on_row: bool) -> Vec<(String, &'static str, Do)> {
        let pane = &self.tabs[self.tab].panes[i];
        if let Some(gone) = pane.gone(what).filter(|_| on_row) {
            let first = match &gone.fate {
                Now::Here(_) => Some(("Show where it is".to_string(), "Enter", Do::ShowGone)),
                Now::Bin(_) => Some((if gone.along { "Put its folder back" } else { "Put it back" }.into(), "Enter", Do::PutBack)),
                Now::Net(_) => Some(("Put it back".into(), "Enter", Do::PutBack)),
                Now::Lost => None,
            };
            let older = (!gone.folder && !self.view.versions.of(&gone.path).is_empty()).then(|| (OLDER.to_string(), "", Do::Older));
            return first.into_iter().chain(older).chain([("Go to where it was".into(), "", Do::WasIn), ("Copy its old address".into(), "", Do::CopyWas)]).collect();
        }
        if let Some(older) = pane.version().filter(|_| on_row) {
            let mut items = vec![(if older.now { "Open" } else { "Open a copy" }.to_string(), "Enter", Do::Open), ("Show it big".into(), "Space", Do::Big)];
            if older.now {
                items.push(("Show its folder".into(), "", Do::Show));
            } else {
                items.extend([("Go back to this one".into(), "", Do::GoBackTo), ("Save it as a new file".into(), "", Do::CopyOut), ("Delete this version".into(), "Del", Do::DropVersion)]);
            }
            return items;
        }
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
                if from.is_none() {
                    add("New vault", "", Do::NewVault);
                }
            }
            let shut = pane.page.own.as_ref().filter(|_| matches!(pane.place, Place::Zip(..)));
            if shut.is_some_and(|o| o.asks) {
                add("Type the password", "", Do::Unlock);
            }
            if pane.target().is_some() && (self.hands.carry.is_some() || has_files()) {
                add("Put it here", "Ctrl V", Do::Put);
            } else if pane.made_in().is_some() && has_picture() {
                add("Put the copied picture here", "Ctrl V", Do::PutPicture);
            } else if pane.made_in().is_some() && has_text() && self.copied_address().is_none() {
                add("Make a file of the copied text", "", Do::PutWords);
            }
            if matches!(pane.place, Place::Zip(..)) {
                add(if shut.is_some_and(|o| o.vault) { "Take all of it out" } else { "Unpack all of it" }, "", Do::Unpack);
                if shut.is_some_and(|o| o.unlocked) {
                    add("Lock it now", "", Do::LockUp);
                }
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
            if !pane.picked.is_empty() {
                add("Pick the others instead", "Ctrl Shift A", Do::PickRest);
            }
            if let Some(other) = self.other_folder_of(i).filter(|o| pane.folder().is_some_and(|f| f != *o)) {
                add(&format!("Pick what {} does not have", place_name(&other)), "", Do::PickMissing);
            }
            if from.is_none() && !pane.finding() && let Place::At(at) = &pane.place && parent(at).is_some() {
                match self.other_folder_of(i).filter(|o| can_compare(at, o)) {
                    Some(other) => add(&format!("Compare with {}", place_name(&other)), "", Do::Compare),
                    None => add("Compare with another folder", "", Do::Compare),
                }
            }
            if matches!(pane.place, Place::Twice(_) | Place::Best(_)) && !pane.finding() && !pane.page.rows.is_empty() {
                add("Pick the extra ones", "", Do::PickExtra);
            }
            if from.is_none() && !pane.finding() && matches!(pane.place, Place::Home | Place::At(_)) {
                add(if let Place::At(at) = &pane.place { filled(at) } else { FILLED }, "", Do::Grown);
                if !matches!(&pane.place, Place::At(at) if at.len() > 2) {
                    add(CLEAN, "", Do::Clean);
                }
                add("Biggest files", "", Do::Biggest);
                add("Files you have twice", "", Do::Twice);
                add(WHICH, "", Do::Best);
                add("Empty folders", "", Do::Hollow);
                if let Place::At(at) = &pane.place && can_be_tidy(self, at) {
                    add(if self.is_tidy(at) { KEPT_TIDY } else { TIDY }, "", Do::Tidy);
                }
                match &pane.place {
                    Place::At(at) if can_start_from(at) => add(AUTOMATE, "", Do::Automate),
                    Place::Home => add(AUTOMATIONS, "", Do::Automate),
                    _ => {}
                }
                if matches!(pane.place, Place::At(_)) {
                    add(HAPPENED, "", Do::Happened);
                }
                add(WENT, "", Do::Gone);
            }
            if matches!(pane.place, Place::Happened(_)) && !pane.finding() {
                add(crate::happened::HOW, "", Do::AboutHappened);
                if self.view.diary.is_on() {
                    add("Look further back", "", Do::Further);
                }
            }
            if matches!(pane.place, Place::Gone(_)) {
                add("What this page remembers", "", Do::Memory);
                add("The safety net", "", Do::Net);
                if self.view.diary.is_on() {
                    add("Look further back", "", Do::Further);
                }
            }
            if matches!(pane.place, Place::Versions(_) | Place::Home) && !pane.finding() {
                add(ABOUT, "", Do::AboutVersions);
            }
            if from.is_none() && pane.folder().is_some() {
                add("Open a terminal here", "", Do::Terminal);
            }
            if matches!(pane.place, Place::At(_) | Place::Zip(..)) {
                add("Copy the address", "Ctrl Shift C", Do::CopyPath);
            }
            add(if self.view.hidden { "Leave hidden things out" } else { "Show hidden things" }, "Ctrl H", Do::Hidden(!self.view.hidden));
            if pane.place == Place::Home && !pane.finding() {
                items.extend(folders_line());
            }
            return items;
        }
        let rules = Rules::of_this_pc();
        let may = what.iter().all(|p| rules.allow(p).is_ok()) && matches!(from, None | Some(From::Net));
        let one = if let [one] = what { Some(one) } else { None };
        let folder = one.is_some_and(|one| self.is_folder_in(index, i, one));
        let zip = one.is_some_and(|one| !folder && is_zip(name_of(one)) && matches!(from, None | Some(From::Net)));
        if one.is_some_and(|p| speed_base::lock::password_of(&real_path(p)).is_some()) {
            add("Lock it now", "", Do::LockUp);
        }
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
            if let Some(one) = one.filter(|p| p.len() < 3) {
                add(filled(one), "", Do::Grown);
            }
            add("Biggest files", "", Do::Biggest);
            if one.is_some() {
                add(HAPPENED, "", Do::Happened);
            }
        }
        if let Some(one) = one.filter(|p| folder && from.is_none() && can_be_tidy(self, p)) {
            add(if self.is_tidy(one) { KEPT_TIDY } else { TIDY }, "", Do::Tidy);
        }
        if one.is_some_and(|p| folder && from.is_none() && can_start_from(p)) {
            add(AUTOMATE, "", Do::Automate);
        }
        if let [a, b] = what
            && from.is_none()
            && can_compare(a, b)
            && [a, b].iter().all(|p| self.is_folder_in(index, i, p))
        {
            add("Compare these two", "", Do::Compare);
        }
        if one.is_some() && !folder && may {
            add("Open with", "", Do::OpenWith);
        }
        let ours = matches!(from, None | Some(From::Net));
        if one.is_some_and(|p| !folder && ours && is_program(name_of(p))) {
            add("Run as administrator", "", Do::Admin);
        }
        let to = self.other_target_of(i).map(|f| format!(" to {}", place_name(&f))).unwrap_or_default();
        if may {
            add(&format!("Move{to}"), "Ctrl X", Do::Move);
        }
        if what.iter().all(|p| parent(p).is_some()) {
            add(&format!("Copy{to}"), "Ctrl C", Do::Copy);
        }
        if pane.page.own.as_ref().is_some_and(|o| o.vault) {
            add("Delete", "Del", Do::Delete);
        }
        if may {
            add("Rename", "F2", Do::Rename);
            add("Delete", "Del", Do::Delete);
            if !zip {
                add("Make a zip", "", Do::Pack);
            }
            if self.can_lock(what, &rules) {
                add("Lock with a password", "", Do::Lock);
                if from.is_none() {
                    add("Put in the vault", "", Do::Vault);
                }
            }
            add(SEND, "", Do::ToPhone);
            if pane.made_in().is_some() {
                add("Put in a new folder", "", Do::Gather);
            }
        }
        if may && !folder && what.len() <= 500 && what.iter().all(|p| turns(name_of(p))) {
            add("Turn or flip", "more", Do::Flips);
            if one.is_some() {
                add("Crop", "", Do::Crop);
            }
        }
        if !folder && from.is_none() && what.len() <= crate::turn::MANY && what.iter().all(|p| crate::turn::is_picture(name_of(p))) {
            add(if what.len() == 1 { "Turn it into" } else { "Turn them into" }, "more", Do::Becomes);
        }
        if !folder && from.is_none() {
            if one.is_some_and(|p| crate::kinds::kind(&text(name_of(p))) == crate::kinds::Kind::Video && !is_far(p)) {
                add("Cut a piece out", "", Do::CutFilm);
            }
            if what.len() <= crate::turn::MANY && what.iter().all(|p| crate::turn::can_be_mp3(name_of(p))) {
                add(if what.len() == 1 { "Turn it into" } else { "Turn them into" }, "more", Do::Becomes);
            }
            if what.len() <= crate::fit::MANY && what.iter().any(|p| crate::fit::may_shrink(name_of(p))) && what.iter().all(|p| !is_far(p) && !self.is_folder_in(index, i, p)) {
                add(if what.len() == 1 { "Make it fit" } else { "Make them fit" }, "", Do::Fit);
            }
        }
        if !folder && ours && what.iter().all(|p| crate::book::is_pdf(p)) {
            match what.len() {
                1 => add("Turn, take out or sign pages", "", Do::Pages),
                n => add(&format!("Join these {}", say::many(n, "PDF")), "", Do::Join),
            }
        }
        if ours && !folder && what.len() <= PRINTS && what.iter().all(|p| prints(name_of(p)) && !self.is_folder_in(index, i, p)) {
            add("Print", "Ctrl P", Do::Print);
        }
        let is_shortcut = |p: &Path| text(name_of(p)).to_lowercase().ends_with(".lnk");
        if matches!(from, None | Some(From::Net))
            && what.iter().all(|p| parent(p).is_some() && !is_shortcut(p))
            && self.shortcuts_into(i).is_some()
        {
            add(&match self.other_folder_of(i) {
                Some(other) => format!("Shortcut in {}", place_name(&other)),
                None => "Shortcut on the desktop".into(),
            }, "", Do::Shortcut);
        }
        if from.is_none() && what.iter().all(|p| parent(p).is_some()) {
            add("Colour label", "more", Do::Labels);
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
            add("When this is plugged in", "", Do::Plugged);
        }
        if on_row && one.is_some() && pane.page.rows.get(pane.held).is_some_and(|r| r.extra.is_none() && pane.page.why.contains_key(&r.id)) {
            add("Why this one?", "", Do::Why);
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
        if one.is_some_and(|p| !folder && from.is_none() && !is_far(p) && is_kept(&text(name_of(p)))) {
            add(OLDER, "", Do::Older);
        }
        if one.is_some_and(|p| parent(p).is_some()) && ours {
            add("Where is this from?", "", Do::Origin);
        }
        if ours {
            add("Check for viruses", "", Do::Viruses);
        }
        if !self.rarely(index, i, what).is_empty() {
            add("Not every day", "more", Do::Rarely);
        }
        if ours && what.iter().all(|p| parent(p).is_some()) {
            add("Other apps", "", Do::Others);
        }
        if on_row && pane.can_pick(pane.held) {
            add(if pane.picking { "Stop picking" } else { "Pick more" }, "", Do::PickMore);
        }
        items
    }

    /// What is good to have, but would only be in the way each time.
    fn rarely(&self, index: &Index, i: usize, what: &[Path]) -> Vec<(String, &'static str, Do)> {
        let page = &self.tabs[self.tab].panes[i].page;
        let rules = Rules::of_this_pc();
        if what.is_empty() || !matches!(page.from(), None | Some(From::Net)) || !what.iter().all(|p| rules.allow(p).is_ok()) {
            return Vec::new();
        }
        let its = page.index(index);
        let mut items: Vec<(String, &'static str, Do)> = Vec::new();
        let mut add = |text: &str, act: Do| items.push((text.into(), "", act));
        let it = if what.len() == 1 { "it" } else { "them" };
        if what.iter().all(|p| parent(p) == parent(&what[0])) {
            add(if what.len() == 1 { "Make a copy right here" } else { "Make copies right here" }, Do::Twin);
        }
        let hidden = |p: &Path| its.lookup(p).is_some_and(|id| its.get(id).is(HIDDEN));
        if what.iter().all(hidden) {
            add(&format!("Let {it} show again"), Do::Veil(false));
        } else {
            add(&format!("Hide {it}"), Do::Veil(true));
        }
        if let [one] = what && !self.is_folder_in(index, i, one) {
            if page.from().is_none() && hangs(name_of(one)) {
                add("Make it the desktop picture", Do::OnDesktop);
            }
            add("Check its number (SHA-256)", Do::Number);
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
        // Hundreds of lines fit in no menu. Then it is those around this one.
        const MOST: usize = 20;
        let first = now.saturating_sub(MOST / 2).min(groups.len().saturating_sub(MOST));
        let items = groups.iter().enumerate().skip(first).take(MOST).map(|(n, g)| (g.name.clone(), if n == now { "✓" } else { "" }, Do::Jump(g.from))).collect();
        self.open_list(items, at);
    }

    /// The menu of the tabs.
    pub fn open_tab_menu(&mut self, at: (f32, f32)) {
        let mut items = vec![("Open another tab".to_string(), "Ctrl T", Do::NewTab), ("Open another window".into(), "Ctrl N", Do::NewWindow)];
        if !self.shut.is_empty() {
            items.push(("Open the closed tab again".into(), "Ctrl Shift T", Do::Reopen));
        }
        self.hands.menu = Some(Menu { what: Vec::new(), items, at, on: self.by_keys.then_some(0), since: Instant::now() });
        self.window.redraw();
    }

    /// How the window looks, and whether hidden things show.
    pub fn open_looks(&mut self, at: (f32, f32)) {
        let mut items: Vec<(String, &'static str, Do)> = [("Same as Windows", Look::Windows), ("Blue sky", Look::Sky), ("Green field", Look::Field), ("Red evening", Look::Evening), ("Night", Look::Night)].map(|(text, look)| (text.to_string(), if look == self.look { "✓" } else { "" }, Do::Look(look))).into();
        items.push((if self.view.hidden { "Leave hidden things out" } else { "Show hidden things" }.into(), "", Do::Hidden(!self.view.hidden)));
        items.extend(folders_line());
        items.push((ABOUT.into(), "", Do::AboutVersions));
        items.push((KNOWS.into(), "", Do::Known));
        self.open_list(items, at);
    }

    /// The menu of a place in the side panel.
    pub fn open_place_menu(&mut self, pane: usize, n: usize, at: (f32, f32)) {
        self.keep_name();
        self.turn_to(pane);
        let Some(spot) = self.pane().page.spots.get(n) else { return };
        if let Some(search) = &spot.search {
            if let Some(n) = self.view.searches.iter().position(|s| s == search) {
                let items = vec![(UNPIN.to_string(), "", Do::DropSearch(n))];
                self.hands.menu = Some(Menu { what: Vec::new(), items, at, on: self.by_keys.then_some(0), since: Instant::now() });
            }
            return self.window.redraw();
        }
        let path = match spot.place.clone() {
            Place::At(path) => path,
            Place::Home => {
                // An empty address is the whole PC.
                let items = vec![(FILLED.to_string(), "", Do::Grown), (CLEAN.into(), "", Do::Clean), ("Biggest files".into(), "", Do::Biggest), ("Files you have twice".into(), "", Do::Twice), (WHICH.into(), "", Do::Best), ("Empty folders".into(), "", Do::Hollow), (WENT.into(), "", Do::Gone), (AUTOMATIONS.into(), "", Do::Automate), (KNOWS.into(), "", Do::Known)];
                self.hands.menu = Some(Menu { what: vec![Vec::new()], items, at, on: self.by_keys.then_some(0), since: Instant::now() });
                return self.window.redraw();
            }
            _ => return,
        };
        let mut items = vec![("Open".to_string(), "", Do::Open), ("Open in a tab".into(), "", Do::InTab)];
        if self.shelf.index.read().unwrap().lookup(&path).is_some() {
            items.push((filled(&path).into(), "", Do::Grown));
            if path.len() < 3 {
                items.push((CLEAN.into(), "", Do::Clean));
            }
            items.push(("Biggest files".into(), "", Do::Biggest));
            items.push(("Files you have twice".into(), "", Do::Twice));
            items.push((WHICH.into(), "", Do::Best));
            items.push(("Empty folders".into(), "", Do::Hollow));
            items.push((HAPPENED.into(), "", Do::Happened));
            items.push((WENT.into(), "", Do::Gone));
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

    /// What can be done with the words where one types: a name, an address, or what is looked for.
    pub fn open_words_menu(&mut self, at: (f32, f32)) {
        let naming = self.hands.naming.as_ref();
        let field = naming.map_or(&self.pane().field, |n| &n.field);
        let mut items: Vec<(String, &'static str, Do)> = Vec::new();
        let mut add = |text: &str, keys: &'static str, act: Do| items.push((text.into(), keys, act));
        if !field.marked().is_empty() {
            add("Cut", "Ctrl X", Do::CutWords);
            add("Copy", "Ctrl C", Do::CopyWords);
        }
        if has_text() {
            add("Paste", "Ctrl V", Do::PasteWords);
        }
        if naming.is_none() && self.copied_address().is_some() {
            add(TO_COPIED, "", Do::ToCopied);
        }
        if field.marked().len() < field.text().len() {
            add("Mark all", "Ctrl A", Do::MarkWords);
        }
        if naming.is_none() && !self.pane().addressing {
            add("Type an address", "Ctrl L", Do::ToAddress);
        }
        if !items.is_empty() {
            self.hands.menu = Some(Menu { what: Vec::new(), items, at, on: self.by_keys.then_some(0), since: Instant::now() });
        }
        self.window.redraw();
    }

    /// The menu of the way to this place, or of one step on it.
    pub fn open_way_menu(&mut self, pane: usize, step: Option<usize>, at: (f32, f32)) {
        self.keep_name();
        self.turn_to(pane);
        let pane = self.pane();
        let mut items: Vec<(String, &'static str, Do)> = Vec::new();
        let step = step.and_then(|n| match &pane.page.way.get(n)?.1 {
            Place::At(at) => Some(at.clone()),
            _ => None,
        });
        if step.is_some() {
            items.push(("Open".into(), "", Do::Open));
            items.push(("Open in a tab".into(), "", Do::InTab));
        }
        if step.as_ref().map_or(pane.address().is_some(), |at| !is_phone(at)) {
            items.push(("Copy the address".into(), if step.is_none() { "Ctrl Shift C" } else { "" }, Do::CopyPath));
        }
        if self.copied_address().is_some() {
            items.push((TO_COPIED.into(), "", Do::ToCopied));
        }
        items.push(("Type an address".into(), "Ctrl L", Do::ToAddress));
        self.hands.menu = Some(Menu { what: step.into_iter().collect(), items, at, on: self.by_keys.then_some(0), since: Instant::now() });
        self.window.redraw();
    }

    /// The places before this one, or those one came back from. The nearest first.
    pub fn open_been(&mut self, back: bool, at: (f32, f32)) {
        const MOST: usize = 12;
        self.keep_name();
        let pane = self.pane();
        let items: Vec<(String, &'static str, Do)> = {
            let index = self.shelf.index.read().unwrap();
            let name = |stay: &crate::Stay| match stay.search.0.is_blank() {
                true => crate::draw::plain(&crate::page::title(&self.shelf, &index, &mut stay.place.clone())),
                false => format!("\u{201c}{}\u{201d}", text(stay.search.0.text()).trim()),
            };
            (if back { &pane.back } else { &pane.ahead }).iter().rev().take(MOST).enumerate().map(|(n, stay)| (name(stay), "", Do::Been(back, n + 1))).collect()
        };
        if !items.is_empty() {
            self.hands.menu = Some(Menu { what: Vec::new(), items, at, on: self.by_keys.then_some(0), since: Instant::now() });
        }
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
                match self.pane().gone(&[]) {
                    Some(gone) => vec![gone.path.clone()],
                    None => self.in_hand(),
                }
            }
            Some(row) => {
                let Some((path, _)) = self.path_of_row(pane, row) else { return };
                let picked = &self.pane().picked;
                if picked.contains(&path) { tops(picked.iter().cloned().collect()) } else { vec![path] }
            }
        };
        let mut items = self.items(&self.shelf.index.read().unwrap(), pane, &what, row.is_some());
        if row.is_none() && self.copied_address().is_some() {
            // Above what is only about how the page looks.
            items.insert(items.iter().position(|i| matches!(i.2, Do::CopyPath | Do::Hidden(_))).unwrap_or(items.len()), (TO_COPIED.into(), "", Do::ToCopied));
        }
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
        let corner_of = |act: Act| self.spots.iter().find(|s| s.1 == act).map(|s| (s.0.x + 20.0, s.0.bottom()));
        match self.focus {
            Act::Field(_) if !self.pane().field.is_empty() || self.pane().addressing => {
                if let Some(corner) = corner_of(self.focus) {
                    self.open_words_menu(corner);
                }
                return;
            }
            Act::Address(p) | Act::Way(p, _) => {
                if let Some(corner) = corner_of(self.focus) {
                    self.open_way_menu(p, if let Act::Way(_, n) = self.focus { Some(n) } else { None }, corner);
                }
                return;
            }
            Act::Back | Act::Forward => {
                if let Some(corner) = corner_of(self.focus) {
                    self.open_been(self.focus == Act::Back, corner);
                }
                return;
            }
            Act::Tab(_) | Act::NewTab => {
                if let Some(corner) = corner_of(self.focus) {
                    self.open_tab_menu(corner);
                }
                return;
            }
            _ => {}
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
            key::HOME => menu.on = Some(0),
            key::END => menu.on = Some(n - 1),
            // Some lines open more lines.
            key::RIGHT => {
                if let Some(i) = menu.on.filter(|&i| menu.items[i].1 == "more") {
                    self.menu_item(i);
                }
            }
            // A letter goes to the next line that starts with it.
            0x30..=0x5A => {
                let from = menu.on.map_or(0, |i| i + 1);
                let starts = |i: &usize| menu.items[*i].0.encode_utf16().next().is_some_and(|c| c == k || (65..=90).contains(&k) && c == k + 32);
                menu.on = (from..n).chain(0..from.min(n)).find(starts).or(menu.on);
            }
            key::ESCAPE | key::TAB | key::MENU | key::F10 | key::LEFT => self.hands.menu = None,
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
                Do::Labels => {
                    let have: Vec<Option<u8>> = menu.what.iter().map(|p| self.view.labels.iter().find(|l| l.0 == *p).map(|l| l.1)).collect();
                    let on = |label: Option<u8>| if have.iter().all(|h| *h == label) { "✓" } else { "" };
                    let mut items: Vec<_> = (0..kinds::LABELS.len() as u8).map(|n| (kinds::label(n).name.to_string(), on(Some(n)), Do::Label(Some(n)))).collect();
                    items.push(("No label".into(), on(None), Do::Label(None)));
                    self.hands.menu = Some(Menu { items, on: self.by_keys.then_some(0), since: Instant::now(), ..menu });
                    self.window.redraw();
                }
                Do::Rarely => {
                    let items = self.rarely(&self.shelf.index.read().unwrap(), self.at(), &menu.what);
                    if !items.is_empty() {
                        self.hands.menu = Some(Menu { items, on: self.by_keys.then_some(0), since: Instant::now(), ..menu });
                        self.window.redraw();
                    }
                }
                Do::Becomes => {
                    use crate::turn::{Into, ways};
                    let many = menu.what.len() > 1;
                    let name = |w| match w { Into::Jpg => "JPG", Into::Png => "PNG", Into::Pdf if many => "One PDF", Into::Pdf => "PDF", Into::Mp3 => "MP3, only the sound" };
                    let items = ways(&menu.what).into_iter().map(|w| (name(w).to_string(), "", Do::Become(w))).collect();
                    self.hands.menu = Some(Menu { items, on: self.by_keys.then_some(0), since: Instant::now(), ..menu });
                    self.window.redraw();
                }
                Do::Flips => {
                    let items = vec![("Turn to the right".to_string(), "Ctrl R", Do::Turn(Way::Right)), ("Turn to the left".into(), "Ctrl Shift R", Do::Turn(Way::Left)), ("Flip left to right".into(), "", Do::Turn(Way::Across)), ("Flip top to bottom".into(), "", Do::Turn(Way::Over))];
                    self.hands.menu = Some(Menu { items, on: self.by_keys.then_some(0), since: Instant::now(), ..menu });
                    self.window.redraw();
                }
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

    pub fn do_to(&mut self, act: Do, what: Vec<Path>) {
        match act {
            Do::Big => {
                let at = self.at();
                self.act(Act::Big(at), Held::default());
            }
            Do::Open if what.is_empty() && let Some(older) = self.pane().version().cloned() => self.open_version(older),
            Do::Open | Do::InTab => {
                if let Some(path) = what.into_iter().next() {
                    self.open_path(path, act == Do::InTab);
                }
            }
            Do::Move | Do::Copy if what.is_empty() => {}
            Do::Move | Do::Copy => match self.other_target_of(self.at()) {
                Some(into) => self.bring(what, into, act == Do::Copy),
                None => {
                    self.me().let_go();
                    self.said.clear();
                    let copy = act == Do::Copy || self.only_copies();
                    self.hands.carry = Some(Carry { what, copy });
                }
            },
            Do::Delete if what.is_empty() && self.pane().version().is_some() => self.do_to(Do::DropVersion, what),
            Do::Delete if !what.is_empty() && self.pane().page.own.as_ref().is_some_and(|o| o.vault) => self.delete_in_vault(&what),
            Do::Rename | Do::Delete if !what.is_empty() && self.only_copies() => {
                self.tell(if self.pane().page.from() == Some(From::Zip) { "What is packed in there stays as it is. Copy it out first, then change it." } else { "Speed Files only looks and copies on a phone. It changes nothing there." });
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
            Do::Folders => {
                self.said.clear();
                self.hands.ask = Some(Ask::Folders);
                self.window.redraw();
            }
            Do::FoldersOn => {
                self.hands.ask = None;
                // A window that is only being tried out never changes what Windows does.
                let done = !is_trying() && folders().is_some_and(|f| f.put_on());
                self.tell(if done { "Folders from other apps open here now. You can turn it off in the same menu." } else { "Windows did not let us change that. Everything is as it was." });
            }
            Do::FoldersOff => {
                let done = folders().is_some_and(|f| f.put_off());
                self.tell(if done { "Folders from other apps open as they did before." } else { "Windows did not let us put all of it back. Try it once more." });
            }
            Do::Others | Do::Wait | Do::Labels | Do::Rarely | Do::Flips | Do::Becomes => {}
            Do::PickRest => self.pick_rest(),
            Do::Twin => {
                if let Some(into) = what.first().and_then(|p| parent(p)).map(<[u16]>::to_vec) {
                    self.order(Job::Copy { what, into });
                }
            }
            Do::Veil(on) => {
                if !what.is_empty() {
                    self.order(Job::Hide { what, on });
                }
            }
            Do::Crop => {
                let from = self.pane().page.from();
                match what.into_iter().next() {
                    Some(path) if turns(name_of(&path)) && (from.is_none() && !is_far(&path) || matches!(from, Some(From::Net))) => self.open_crop(path),
                    _ => self.tell("Choose a JPG or PNG photo on this PC, then crop it."),
                }
            }
            Do::CropAs(shape) => {
                // The one it has already stays as it is.
                if self.crop.as_ref().is_some_and(|c| c.shape() != shape) {
                    self.shape_crop(Some(shape));
                }
            }
            Do::Fit => self.make_it_fit(what),
            Do::CutFilm => {
                if let Some(path) = what.into_iter().next() {
                    self.open_trim(path);
                }
            }
            Do::Trim(step) => self.trim_step(step),
            Do::CropTurn => self.shape_crop(None),
            Do::CropEnd => self.end_crop(),
            Do::CropSave(over) => {
                if let Some(job) = self.save_crop(over) {
                    self.order(job);
                }
            }
            Do::Turn(way) => {
                let what: Vec<Path> = if self.only_copies() || is_far(what.first().map_or(&[], |p| p)) && !matches!(self.pane().page.from(), Some(From::Net)) { Vec::new() } else { what.into_iter().filter(|p| turns(name_of(p))).collect() };
                if what.is_empty() {
                    self.tell("Only JPG and PNG photos can be turned and flipped, because that does not make them worse.");
                } else {
                    self.order(Job::Turn { what, way });
                }
            }
            Do::Print => {
                let some: Vec<&Path> = what.iter().filter(|p| prints(name_of(p)) && !self.is_folder(p)).collect();
                if some.is_empty() || self.only_copies() {
                    self.tell(if self.only_copies() && !what.is_empty() { "Copy it to this PC first, then print it." } else { "Choose a photo, a PDF or a document, then print it." });
                } else if some.len() > PRINTS {
                    self.tell(format!("That are {} files. Print {} at most at once.", say::count(some.len()), PRINTS));
                } else {
                    let words = format!("Printing {}. The app that does it may ask how.", if let [one] = some[..] { text(name_of(one)) } else { say::many(some.len(), "file") });
                    for path in some.into_iter().filter(|_| !is_trying()) {
                        let (heard, bell, name) = (self.heard.clone(), self.window.bell(), text(name_of(path)));
                        print_file(path, move |worked| {
                            if !worked {
                                *heard.lock().unwrap() = Some(format!("No app here prints {name} from outside. Open it, and print it there."));
                                bell.ring();
                            }
                        });
                    }
                    self.tell(words);
                }
            }
            Do::OnDesktop => {
                if let Some(path) = what.into_iter().next() {
                    let (heard, bell) = (self.heard.clone(), self.window.bell());
                    std::thread::spawn(move || {
                        let name = text(name_of(&path));
                        *heard.lock().unwrap() = Some(if is_trying() || put_on_desktop(&path) { format!("{name} is the picture on your desktop now.") } else { format!("Windows did not take {name} for the desktop.") });
                        bell.ring();
                    });
                }
            }
            Do::Number => {
                if let Some(path) = what.into_iter().next() {
                    let copied = String::from_utf16_lossy(&start_of_text(self.window));
                    self.open_talk(Talk::Number(Number::start(path, &copied, self.window.bell())));
                }
            }
            Do::Tick(n) => self.press_talk(n),
            Do::Become(into) => self.turn_into(what, into),
            Do::Pages => {
                if let Some(path) = what.into_iter().next() {
                    self.open_book(path);
                }
            }
            Do::Join => self.join_pdfs(what),
            Do::Leaf(n) => self.leaf(n, false),
            Do::Book(step) => self.book_step(step),
            Do::Plugged => {
                let letter = self.drive_of(&what);
                match self.shelf.drives().into_iter().find(|d| Some(d.letter) == letter && can_have_rule(d)) {
                    Some(drive) => self.open_plugged(&drive),
                    None => self.tell("This drive has no number of its own, so Speed Files would not know it again."),
                }
            }
            Do::Tidy => {
                if let Some(at) = what.into_iter().next().or_else(|| self.pane().folder()) {
                    self.open_tidy(at);
                }
            }
            Do::Automate => {
                // The whole PC has no address, and shows all of them. So does a place where nothing can begin.
                let here = what.into_iter().next().or_else(|| self.pane().folder().filter(can_start_from)).filter(|at| !at.is_empty());
                self.open_automations(here);
            }
            Do::Origin => {
                if let Some(path) = what.into_iter().next() {
                    self.open_talk(Talk::Origin(Origin::start(path, self.shelf.clone(), self.view.origins.clone(), self.window.bell())));
                }
            }
            Do::CopyOrigin => {
                if let Some(Talk::Origin(origin)) = &self.talk && let Some(address) = origin.found().and_then(|r| r.address) {
                    let done = copy_text(self.window, &wide(&address));
                    self.end_talk();
                    self.tell(if done { "The address is copied." } else { "Another app is using the clipboard right now. Try it once more." });
                }
            }
            Do::Viruses => {
                if what.len() > virus::MOST {
                    return self.tell(format!("Pick up to {} things, or check the folder they are in.", virus::MOST));
                }
                if !what.is_empty() {
                    let folder = what.iter().any(|p| self.is_folder(p) || parent(p).is_none());
                    self.open_talk(Talk::Check(Check::start(what, folder, self.window.bell())));
                }
            }
            Do::AskWebsite => {
                if let Some(Talk::Check(check)) = &self.talk {
                    check.ask_website(self.window.bell());
                    self.window.redraw();
                }
            }
            Do::AskSecond => {
                if let Some(Talk::Check(check)) = &self.talk {
                    check.second(self.window.bell());
                }
            }
            Do::BinBad => {
                if let Some(Talk::Check(check)) = &self.talk {
                    let bad = check.bad();
                    self.end_talk();
                    if !bad.is_empty() {
                        self.order(Job::Delete { what: bad });
                    }
                }
            }
            Do::CopyNumber => {
                if let Some(Talk::Number(number)) = &self.talk && let Some(Some(found)) = number.far().found {
                    let done = copy_text(self.window, &wide(&found));
                    self.end_talk();
                    self.tell(if done { "The number is copied." } else { "Another app is using the clipboard right now. Try it once more." });
                }
            }
            Do::PutPicture => self.put_picture(),
            Do::PutWords => {
                let words = String::from_utf16_lossy(&paste_text(self.window));
                match self.pane().made_in() {
                    Some(into) if !words.is_empty() => self.order(Job::NewFile { into, name: wide("Copied text.txt"), with: With::Words(words.into_bytes()) }),
                    _ => self.tell("There is no text on the clipboard any more."),
                }
            }
            Do::NewWindow => {
                let at = self.pane().address().unwrap_or_default();
                let mut command = std::env::current_exe().map(std::process::Command::new);
                let done = command.as_mut().is_ok_and(|c| c.arg(crate::NEW_WINDOW).args((!at.is_empty()).then(|| OsString::from_wide(&at))).spawn().is_ok());
                if !done {
                    self.tell("Another window did not open.");
                }
            }
            Do::Label(label) => {
                let some: HashSet<&Path> = what.iter().collect();
                self.view.labels.retain(|l| !some.contains(&l.0));
                if let Some(n) = label {
                    self.view.labels.extend(what.iter().map(|p| (p.clone(), n)));
                }
                let over = self.view.labels.len().saturating_sub(crate::kept::MOST_LABELS);
                self.view.labels.drain(..over);
                self.keep_wishes();
                self.stale = true;
                self.tell(match label {
                    _ if over > 0 => format!("Only {} things can have a label, so the oldest lost theirs.", say::count(crate::kept::MOST_LABELS)),
                    Some(n) => format!("{} {} the {} label now. All of them are under {} on the side.", called(&what), if what.len() == 1 { "has" } else { "have" }, kinds::label(n).name.to_lowercase(), kinds::label(n).name),
                    None => format!("{} {} no label any more.", called(&what), if what.len() == 1 { "has" } else { "have" }),
                });
            }
            Do::KeepSearch => {
                if let Some(asked) = self.pane().asked() {
                    let had = self.view.searches.len();
                    self.view.searches.retain(|s| !s.is_like(&asked));
                    let new = self.view.searches.len() == had;
                    if new {
                        self.view.searches.push(asked);
                    }
                    self.keep_wishes();
                    self.stale = true;
                    self.tell(if new { "This search is on the side now." } else { "This search is off the side." });
                }
            }
            Do::DropSearch(n) => {
                if n < self.view.searches.len() {
                    self.view.searches.remove(n);
                    self.keep_wishes();
                    self.stale = true;
                    self.tell("This search is off the side.");
                }
            }
            Do::NewFolder | Do::NewFile => match self.pane().made_in() {
                Some(into) if act == Do::NewFile => self.order(Job::NewFile { into, name: wide("New file.txt"), with: With::Nothing }),
                Some(into) => self.order(Job::NewFolder { into, name: wide("New folder") }),
                None => self.tell("Open a folder first. The new one goes in there."),
            },
            Do::ToAddress => self.act(Act::Address(self.at()), Held::default()),
            Do::ToCopied => self.go_to_copied(),
            Do::CutWords | Do::CopyWords | Do::PasteWords | Do::MarkWords => {
                let k = match act {
                    Do::CutWords => 0x58,
                    Do::CopyWords => 0x43,
                    Do::PasteWords => 0x56,
                    _ => 0x41,
                };
                // The same as with the keys, so that both always do the same.
                let held = Held { ctrl: true, ..Held::default() };
                if self.hands.naming.is_some() { self.name_key(k, held) } else { self.edit(k, held) }
            }
            Do::Been(back, n) => {
                // A search ends first, and is no place of its own.
                let n = n + (back && self.pane().finding()) as usize;
                (0..n).for_each(|_| self.step(back));
            }
            Do::CopyPath => {
                let what = if what.is_empty() { self.pane().address().into_iter().collect() } else { what };
                if !what.is_empty() {
                    let done = copy_text(self.window, &what.join(&[13, 10][..]));
                    self.tell(if !done { "Another app is using the clipboard right now. Try it once more.".to_string() } else if what.len() == 1 { "The address is copied.".to_string() } else { format!("{} are copied.", say::many(what.len(), "address").replace("addresss", "addresses")) });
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
                let name = self.packed_name(&what, &into);
                self.me().let_go();
                self.order(Job::Pack { what, into, name: [name, wide(".zip")].concat() });
            }
            Do::Lock => {
                let Some(into) = what.first().and_then(|p| parent(p)).map(<[u16]>::to_vec) else { return };
                let name = self.packed_name(&what, &into);
                self.ask_lock(what, into, [name, wide(".7z")].concat());
            }
            Do::Vault => self.ask_vault(what),
            Do::NewVault => {
                if let Some(into) = self.pane().made_in() {
                    self.new_vault_in(Vec::new(), into);
                }
            }
            Do::Unlock => {
                if let Place::Zip(at, _) = &self.pane().place {
                    self.ask_password(at.clone(), Then::Nothing);
                }
            }
            Do::LockUp => {
                let at = match (&self.pane().place, what.into_iter().next()) {
                    (Place::Zip(at, _), _) => Some(at.clone()),
                    (_, one) => one,
                };
                if let Some(at) = at {
                    self.lock_up(Some(&at));
                    self.tell(format!("{} is locked.", place_name(&at)));
                }
            }
            Do::Gather => {
                if let Some(into) = self.pane().made_in().filter(|_| !what.is_empty()) {
                    self.me().let_go();
                    self.order(Job::Gather { what, into, name: wide("New folder") });
                }
            }
            Do::Shortcut => {
                if let Some(into) = self.shortcuts_into(self.at()).filter(|_| !what.is_empty()) {
                    self.order(Job::Shortcut { what, into });
                }
            }
            Do::Terminal => {
                if let Some(at) = self.pane().folder()
                    && !open_terminal(&at)
                {
                    self.tell("Windows could not open a terminal here.");
                }
            }
            Do::Unpack => {
                let zip = match &self.pane().place {
                    Place::Zip(zip, _) => Some(zip.clone()),
                    _ => what.into_iter().next(),
                };
                if let Some(zip) = zip
                    && let Some(into) = parent(&zip).map(<[u16]>::to_vec)
                {
                    self.unpack(Job::Unpack { zip, what: Vec::new(), into });
                }
            }
            Do::Show => {
                let of = self.pane().version().map(|v| v.of.clone());
                if let Some(path) = what.into_iter().next().or(of) {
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
            Do::Clean => self.open_cleaner(),
            Do::ToPhone => self.send_to_phone(what),
            Do::Grown => {
                let at = match (&what[..], &self.pane().place) {
                    ([one], _) => one.clone(),
                    (_, Place::At(at)) => at.clone(),
                    _ => Vec::new(),
                };
                self.go(Place::Grown(at));
            }
            Do::Twice => {
                let at = match (&what[..], &self.pane().place) {
                    ([one], _) => one.clone(),
                    (_, Place::At(at)) => at.clone(),
                    _ => Vec::new(),
                };
                self.go(Place::Twice(at));
            }
            Do::Best => {
                let at = match (&what[..], &self.pane().place) {
                    ([one], _) => one.clone(),
                    (_, Place::At(at)) => at.clone(),
                    _ => Vec::new(),
                };
                self.go(Place::Best(at));
            }
            Do::Why => {
                let set = self.pane().page.best.as_ref().zip(what.first()).and_then(|(look, one)| look.set_of(one));
                self.open_talk(Talk::Own(Box::new(crate::best::How { set, shut: self.pane().page.best.as_ref().map_or(0, |b| b.shut()) })));
            }
            Do::Hollow => {
                let at = match (&what[..], &self.pane().place) {
                    ([one], _) => one.clone(),
                    (_, Place::At(at)) => at.clone(),
                    _ => Vec::new(),
                };
                self.go(Place::Hollow(at));
            }
            Do::Gone => {
                let at = match (&what[..], &self.pane().place) {
                    ([one], _) => one.clone(),
                    (_, Place::At(at)) => at.clone(),
                    _ => Vec::new(),
                };
                self.go(Place::Gone(at));
            }
            Do::AllGone => self.go(Place::Gone(Vec::new())),
            Do::Happened => {
                let at = match (&what[..], &self.pane().place) {
                    ([one], _) => one.clone(),
                    (_, Place::At(at)) => at.clone(),
                    _ => return,
                };
                self.go(Place::Happened(at));
            }
            Do::AboutHappened => self.open_talk(Talk::Own(Box::new(crate::happened::Known))),
            Do::Older => {
                let gone = self.pane().gone(&what).map(|g| g.path.clone());
                if let Some(at) = gone.or(what.into_iter().next()) {
                    self.show_older(at);
                }
            }
            Do::GoBackTo | Do::CopyOut | Do::DropVersion => {
                if let Some(older) = self.pane().version().filter(|v| !v.now).cloned() {
                    if act == Do::DropVersion { self.ask_drop(older) } else { self.bring_back(older, act == Do::CopyOut) }
                }
            }
            Do::AboutVersions => self.ask_versions(None),
            Do::PutBack => {
                if let Some(gone) = self.pane().gone(&what).cloned() {
                    // With it comes more than was asked for.
                    if gone.along { self.ask_put_back(gone) } else { self.put_back(&gone) }
                }
            }
            Do::DoPutBack => {
                if let Some(Ask::PutBack(gone)) = self.hands.ask.take() {
                    self.put_back(&gone);
                }
            }
            Do::ShowGone => {
                if let Some(Now::Here(at)) = self.pane().gone(&what).map(|g| g.fate.clone()) {
                    self.show_folder(at, false);
                }
            }
            Do::WasIn => {
                if let Some(gone) = self.pane().gone(&what).cloned() {
                    self.show_folder(gone.path.clone(), false);
                    let there = matches!(&self.pane().place, Place::At(at) if self.shelf.index.read().unwrap().lookup(at).is_some());
                    self.tell(if there { format!("{} was in here.", text(name_of(&gone.path))) } else { format!("{} was in {}. That folder is gone too, so this is as near as it gets.", text(name_of(&gone.path)), text(parent(&gone.path).unwrap_or_default())) });
                }
            }
            Do::CopyWas => {
                if let Some(path) = self.pane().gone(&what).map(|g| g.path.clone()) {
                    self.do_to(Do::CopyPath, vec![path]);
                }
            }
            Do::Memory => {
                let known = self.view.diary.seen().map_or(0, |s| s.gone.len());
                self.hands.ask = Some(Ask::Memory(known));
            }
            Do::Net => {
                self.view.net.look();
                self.hands.ask = Some(Ask::Net);
            }
            Do::Further => self.hands.ask = Some(Ask::Further),
            Do::LookFurther => {
                self.hands.ask = None;
                let (heard, bell, diary, shelf) = (self.heard.clone(), self.window.bell(), self.view.diary.clone(), self.shelf.clone());
                ask_admin(crate::past::WORD, crate::past::PIPE, move |sent| {
                    let words = match sent.map(|bytes| diary.further(&bytes, &shelf)) {
                        Ok(Some((0, _))) => "Windows knows of nothing more that went.".into(),
                        Ok(Some((new, first))) => {
                            let d = speed_base::windows::local(first);
                            format!("Found {} more that went. Windows' list begins on {} {} {}.", say::many(new, "thing"), d.day, say::month(d.month), d.year)
                        }
                        Err(true) => "Windows was told no, so nothing was looked at.".into(),
                        _ => "Windows did not let us look at its list.".into(),
                    };
                    *heard.lock().unwrap() = Some(words);
                    bell.ring();
                });
                self.tell("Windows asks you first. Then it takes a moment.");
            }
            Do::Hold(on) => {
                self.hands.ask = None;
                self.view.net.turn(on);
                self.keep_wishes();
                self.tell(if on { "The safety net is on. The first time it needs a moment to take hold of your files." } else { "The safety net is off, and holds nothing any more." });
            }
            Do::LetGo => {
                self.hands.ask = None;
                self.view.net.empty();
                self.tell("What was deleted is gone for good now. Your other files are still held.");
            }
            Do::Forget | Do::Remember(_) => {
                let on = act != Do::Remember(false);
                self.hands.ask = None;
                self.view.diary.turn(on, &self.shelf);
                self.view.origins.turn(on);
                self.view.growth.turn(on);
                self.keep_wishes();
                self.stale = true;
                self.tell(match act {
                    Do::Forget => "Forgotten. What is in the recycle bin or the safety net still shows.",
                    _ if on => "From now on it remembers what moves or goes away.",
                    _ => "Forgotten, and nothing is remembered from now on.",
                });
            }
            Do::Compare => self.compare(&what),
            Do::Every => {
                if let Place::Compare(_, _, every) = &mut self.me().place {
                    *every = !*every;
                    self.sifted();
                }
            }
            Do::Same(wish) => self.ask_same(wish),
            Do::DoSame => {
                if let Some(Ask::Same(same)) = self.hands.ask.take() {
                    self.order(same.job);
                }
            }
            Do::PickExtra => self.pick_extra(),
            Do::PickMissing => self.pick_missing(),
            Do::NewTab => self.open_tab(Place::Home),
            Do::Reopen => self.reopen_tab(),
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
            Do::Pause => {
                if let Some(busy) = &self.hands.busy {
                    let on = !busy.progress.pause.load(Relaxed);
                    busy.pace.borrow_mut().rest(on);
                    busy.progress.pause.store(on, Relaxed);
                }
            }
            Do::ForGood => {
                if let Some(Ask::ForGood(what, ..)) = self.hands.ask.take() {
                    self.order(Job::DeleteForGood { what });
                }
            }
            Do::Keep => self.hands.ask = None,
            Do::Work => self.open_talk(Talk::Work),
            Do::Bad => self.open_talk(Talk::Troubles),
            Do::Known => self.open_known(),
            Do::Slow => self.open_slow(),
            Do::Hide => self.end_talk(),
            Do::Again => {
                self.talk = None;
                if let Some(job) = self.hands.bad.take().and_then(|b| b.again) {
                    self.order(job);
                }
            }
            Do::ReadAgain => self.read_again(),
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

    /// One thing gives the zip its name, several get the name of their folder.
    fn packed_name(&self, what: &[Path], into: &[u16]) -> Path {
        match what {
            [one] => name_of(one)[..ending_at(name_of(one), self.is_folder(one))].to_vec(),
            _ if parent(into).is_none() => wide("Packed"),
            _ => name_of(into).to_vec(),
        }
    }

    /// If it is known already that a password is needed, that is asked first.
    fn unpack(&mut self, job: Job) {
        let asks = self.pane().page.own.as_ref().is_some_and(|o| o.asks);
        match (&job, &self.pane().place) {
            (Job::Unpack { zip, .. }, Place::Zip(at, _)) if asks && zip == at => self.ask_password(zip.clone(), Then::Do(job)),
            _ => self.order(job),
        }
    }

    /// From here things only come as copies: out of a zip, or from a phone.
    fn only_copies(&self) -> bool {
        matches!(self.pane().page.from(), Some(From::Zip | From::Phone))
    }

    pub fn keep_wishes(&self) {
        crate::kept::Wishes { hidden: self.view.hidden, pins: self.view.pins.clone(), shapes: self.view.shapes.clone(), labels: self.view.labels.clone(), searches: self.view.searches.clone(), folded: self.folded, forgets: !self.view.diary.is_on(), net: self.view.net.is_on() }.keep();
        self.view.net.pins(&self.view.pins);
        self.view.versions.pins(&self.view.pins);
    }

    pub fn ask_put_back(&mut self, gone: Gone) {
        self.hands.ask = Some(Ask::PutBack(Box::new(gone)));
        self.window.redraw();
    }

    fn put_back(&mut self, gone: &Gone) {
        if let Now::Bin(Step::Binned { from, bin }) = &gone.fate {
            self.order(Job::PutBack { what: vec![(from.clone(), bin.clone())] });
        } else if let Now::Net(all) = &gone.fate {
            self.order(Job::PutBack { what: all.clone() });
        }
    }

    fn take_out(&mut self, letter: char) {
        if self.hands.busy.is_some() {
            return self.tell("Something is still being done. Wait for it, then try again.");
        }
        // Nobody may be in there, and least of all we.
        let on_it = |at: &Path| at.starts_with(&[letter as u16, 58]);
        let there = |place: &Place| match place {
            Place::At(at) | Place::Biggest(at) | Place::Twice(at) | Place::Best(at) | Place::Hollow(at) | Place::Gone(at) | Place::Happened(at) | Place::Grown(at) | Place::Zip(at, _) => on_it(at),
            Place::Compare(a, b, _) => on_it(a) || on_it(b),
            Place::Versions(at) => on_it(at),
            Place::Home | Place::JustUsed | Place::Label(_) => false,
        };
        for pane in self.tabs.iter_mut().flat_map(|t| t.panes.iter_mut().chain(t.spare.iter_mut())) {
            if there(&pane.place) {
                pane.place = Place::Home;
                pane.page.compared = None;
                pane.let_go();
            }
        }
        // A search may be reading files on it.
        self.view.twice.forget();
        self.view.best.forget();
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
        // Whatever goes into a vault gets locked. In its folder it would lie open.
        if let Some((vault, inside)) = in_vault(&into) {
            return self.put_in_vault(what, vault, inside, copy);
        }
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
            self.unpack(Job::Unpack { zip, what, into });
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
        let Some(into) = self.pane().target() else {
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
        } else {
            self.put_picture();
        }
    }

    /// What was copied as a picture, such as a part of the screen, becomes a file here and gets a name.
    fn put_picture(&mut self) {
        let Some(into) = self.pane().made_in() else {
            return self.tell("Open a folder on this PC first, then put it there.");
        };
        let with = match paste_picture(self.window) {
            Some(Copied::Png(bytes)) => Some(With::Picture(bytes)),
            Some(Copied::Dots(data)) => crate::pasted::dots(&data).map(With::Dots),
            None => None,
        };
        match with {
            Some(with) => self.order(Job::NewFile { into, name: wide("Copied picture.png"), with }),
            None => self.tell("There is no picture on the clipboard that Speed Files can read."),
        }
    }

    pub fn has_something_to_put(&self) -> bool {
        self.hands.carry.is_some() || has_files() || has_picture()
    }

    /// One thing after the other, never two at once.
    pub fn order(&mut self, job: Job) {
        self.begin(Next::Do(job));
    }

    /// Something that nobody pressed for. What stands at the bottom stays there until it is done.
    pub fn order_quietly(&mut self, job: Job) {
        let was = (self.said.clone(), self.hands.offer, self.hands.bad.take(), std::mem::take(&mut self.hands.taken));
        self.begin(Next::Do(job));
        (self.said, self.hands.offer, self.hands.bad, self.hands.taken) = was;
    }

    fn begin(&mut self, next: Next) {
        self.said.clear();
        self.hands.ask = None;
        self.hands.taken.clear();
        self.hands.bad = None;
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
        let of = progress.clone();
        let watching = Watching::start(self.goes_through(&job), move || Far { bytes: of.done.load(Relaxed), files: of.files.load(Relaxed), paused: of.pause.load(Relaxed) });
        self.hands.busy = Some(Busy { progress: progress.clone(), words: doing(&job), since: Instant::now(), wide: Cell::new(0.0), pace: RefCell::default(), watching });
        let (shelf, results, bell): (Arc<Shelf>, _, _) = (self.shelf.clone(), self.hands.results.clone(), self.window.bell());
        let (net, versions) = (self.view.net.clone(), self.view.versions.clone());
        std::thread::spawn(move || {
            // Whoever wants the old ones gone for good means the safety net too.
            let gone = match &job {
                Job::Lock { what, old: Old::Gone, .. } | Job::Keep { what, old: Old::Gone, .. } if net.is_on() => crate::secret::numbers(what),
                _ => Vec::new(),
            };
            let done = run(&job, &Rules::of_this_pc(), &progress);
            if !gone.is_empty() {
                net.let_go_of(&gone);
            }
            // The older versions of what is locked now would still lie open.
            if let Job::Lock { what, old: Old::Gone, .. } | Job::Keep { what, old: Old::Gone, .. } = &job {
                versions.forget(&what.iter().filter(|p| !crate::versions::is_there(p)).cloned().collect::<Vec<_>>());
            }
            // The list knows before the person is told, so both change in the same moment.
            shelf.look_now(&touched(&job, &done));
            results.lock().unwrap().push((job, done));
            bell.ring();
        });
        self.window.redraw();
    }

    /// The drives a job has to do with.
    fn goes_through(&self, job: &Job) -> Vec<Through> {
        let mut places: Vec<&[u16]> = Vec::new();
        let mut phone = false;
        match job {
            Job::Move { what, into } | Job::Copy { what, into } | Job::Gather { what, into, .. } | Job::Pack { what, into, .. } | Job::Lock { what, into, .. } | Job::Keep { what, vault: into, .. } | Job::Shortcut { what, into } => places.extend(what.iter().chain([into]).map(|p| &p[..])),
            Job::Unpack { zip, into, .. } => places.extend([&zip[..], into]),
            Job::Fetch { into, .. } => (places, phone) = (vec![&into[..]], true),
            Job::Send { what, .. } => (places, phone) = (what.iter().map(|p| &p[..]).collect(), true),
            Job::Delete { what } | Job::DeleteForGood { what } => places.extend(what.iter().map(|p| &p[..])),
            Job::Match { away, take, .. } => places.extend(away.iter().map(|a| &a.0[..]).chain(take.iter().flat_map(|p| [&p.from[..], &p.to]))),
            Job::Undo { steps } | Job::Redo { steps } => {
                for step in steps {
                    match step {
                        Step::Moved { from, to } => places.extend([&from[..], to]),
                        Step::Copied { to: at } | Step::Binned { from: at, .. } | Step::Made { at } | Step::Removed { at } | Step::ReadOnly { at, .. } | Step::Hidden { at, .. } | Step::Turned { at, .. } => places.push(at),
                    }
                }
            }
            Job::Turn { what, .. } => places.extend(what.iter().map(|p| &p[..])),
            Job::Cut { what, .. } => places.push(what),
            Job::Sort { into, .. } => places.push(into),
            Job::Bring { from, into } => places.extend([&from[..], into]),
            Job::Flow { what, .. } => places.extend(what.iter().flat_map(|w| [&w.0[..], &w.1]).filter(|p| !p.is_empty())),
            Job::Make { what, .. } => places.extend(what.iter().flat_map(|n| [&n.from[..], &n.into])),
            Job::PutBack { what } => places.extend(what.iter().map(|p| &p.0[..])),
            Job::GoBack { what, from, .. } => places.extend([&from[..], what]),
            Job::NewFolder { .. } | Job::NewFile { .. } | Job::Rename { .. } | Job::RenameMany { .. } | Job::Replace { .. } | Job::ReadOnly { .. } | Job::Hide { .. } => {}
        }
        // There can be very many, and mostly they are all in one place.
        places.dedup_by_key(|p| p.first().copied());
        let drives = self.shelf.drives();
        let mut through: Vec<Through> = Vec::new();
        for one in phone.then_some(Through::Phone).into_iter().chain(places.into_iter().filter_map(|p| Through::of(p, &drives, page::drive_name))) {
            if !through.contains(&one) {
                through.push(one);
            }
        }
        through
    }

    /// Puts together what did not work, and finds out in the background which app is in the way.
    fn remember(&mut self, job: &Job, done: &Done, stuck: Vec<(Path, Path)>) {
        self.hands.bad = None;
        let all = &done.troubles;
        // One thing with nothing to add to it is all said at the bottom.
        if all.is_empty() || all.len() == 1 && why_and_help(all[0].why, &[]).1.is_empty() || matches!(job, Job::NewFolder { .. } | Job::NewFile { .. } | Job::Rename { .. }) {
            return;
        }
        let what: Vec<Path> = all.iter().filter(|t| may_work_later(t.why)).map(|t| t.path.clone()).collect();
        let again = match job {
            _ if what.is_empty() => None,
            Job::Move { into, .. } => Some(Job::Move { what, into: into.clone() }),
            Job::Copy { into, .. } => Some(Job::Copy { what, into: into.clone() }),
            Job::Delete { .. } => Some(Job::Delete { what }),
            Job::DeleteForGood { .. } => Some(Job::DeleteForGood { what }),
            Job::Pack { .. } => Some(job.clone()),
            Job::Turn { way, .. } => Some(Job::Turn { what, way: *way }),
            Job::GoBack { .. } => Some(job.clone()),
            _ => None,
        };
        let who: Arc<Mutex<Vec<String>>> = Arc::default();
        let held: Vec<Path> = all.iter().filter(|t| t.why == Why::InUse || t.why == Why::OldOneStays).map(|t| stuck.iter().find(|s| s.0 == t.path).map_or(&t.path, |s| &s.1).clone()).collect();
        if !held.is_empty() {
            let (to, bell) = (who.clone(), self.window.bell());
            std::thread::spawn(move || {
                let names = who_has_open(&files_in(held));
                if !names.is_empty() {
                    *to.lock().unwrap() = names;
                    bell.ring();
                }
            });
        }
        let what = match job {
            Job::Move { .. } | Job::Gather { .. } | Job::Sort { .. } => "moved",
            Job::Flow { way: Flow::Move, .. } => "moved",
            Job::Flow { way: Flow::Bin, .. } => "deleted",
            Job::Copy { .. } | Job::Fetch { .. } | Job::Send { .. } | Job::Bring { .. } | Job::Flow { .. } => "copied",
            Job::Delete { .. } | Job::DeleteForGood { .. } => "deleted",
            Job::Pack { .. } => "packed",
            Job::Lock { .. } => "locked",
            Job::Keep { .. } => "put in the vault",
            Job::Unpack { .. } => "unpacked",
            Job::RenameMany { .. } => "renamed",
            Job::Turn { way, .. } => if way.is_flip() { "flipped" } else { "turned" },
            Job::Cut { .. } => "cropped",
            Job::GoBack { .. } => "changed",
            Job::Undo { .. } => "put back",
            _ => "done",
        };
        self.hands.bad = Some(Bad { all: all.clone(), what, stuck, who, again });
    }

    /// As soon as it is known which app has something open, it is said.
    pub fn name_the_app(&mut self) {
        let Some(bad) = &self.hands.bad else { return };
        let who = bad.who.lock().unwrap();
        if !who.is_empty() && self.said.contains(IN_USE) {
            self.said = self.said.replace(IN_USE, &format!("it is open in {}", app_names(&who)));
        }
    }

    /// Looks whether something is done.
    pub fn hear(&mut self) {
        let results = std::mem::take(&mut *self.hands.results.lock().unwrap());
        for (job, done) in results {
            let stuck = self.hands.busy.take().map(|b| std::mem::take(&mut *b.progress.stuck.lock().unwrap())).unwrap_or_default();
            self.hands.ask.take_if(|a| matches!(a, Ask::Close));
            self.finished(&job, done, stuck);
            // Whoever was looking at how it goes wants to know what did not work.
            if matches!(self.talk, Some(Talk::Work)) {
                self.talk = self.hands.bad.is_some().then_some(Talk::Troubles);
            }
            if self.hands.closing {
                self.window.close();
            }
            while !self.hands.closing
                && self.hands.busy.is_none()
                && let Some(next) = self.hands.line.pop_front()
            {
                let (said, offer, bad) = (self.said.clone(), self.hands.offer, self.hands.bad.take());
                self.begin(next);
                (self.said, self.hands.offer, self.hands.bad) = (said, offer, bad);
            }
        }
    }

    /// Writes down where things came from, so that it can be told later.
    fn note_origins(&self, job: &Job, done: &mut Done) {
        let copies = || done.steps.iter().filter_map(|s| if let Step::Copied { to } = s { Some(to.clone()) } else { None });
        let mut via = None;
        let (how, came) = match job {
            Job::Copy { .. } | Job::Match { .. } | Job::Bring { .. } | Job::Flow { way: Flow::Copy, .. } => (How::Copied, std::mem::take(&mut done.came)),
            Job::Move { .. } | Job::Gather { .. } | Job::Sort { .. } | Job::Flow { way: Flow::Move, .. } => (How::Moved, done.steps.iter().filter_map(|s| if let Step::Moved { from, to } = s { Some((from.clone(), to.clone())) } else { None }).collect()),
            Job::Unpack { zip, .. } => (How::Unpacked, copies().map(|to| (zip.clone(), to)).collect()),
            Job::Fetch { what, .. } => {
                // The first folder on the way there is the phone itself.
                let first = what.first().and_then(|w| self.view.elsewhere.shown(&w.0));
                via = Some(first.as_ref().and_then(|p| p.split(|&c| c == 92).nth(1)).map_or(String::new(), text));
                (How::Fetched, copies().map(|to| (first.clone().unwrap_or_else(|| wide("phone")), to)).collect())
            }
            _ => return,
        };
        self.view.origins.note(how, came, via, self.shelf.drives());
    }

    fn finished(&mut self, job: &Job, mut done: Done, stuck: Vec<(Path, Path)>) {
        self.stale = true;
        let by_itself = matches!(job, Job::Sort { by_itself: true, .. } | Job::Flow { by_itself: true, .. });
        if !self.flowed(job, &done) || by_itself && done.steps.is_empty() && done.replaced.is_empty() && !done.stopped {
            return; // nobody asked, and nothing happened
        }
        if matches!(job, Job::Flow { by_itself: true, .. }) {
            done.troubles.clear(); // they stand by the automation
        }
        self.mind_the_rules(job, &done);
        // Tabs that were somewhere in what moved go along with it.
        let moved = done.steps.iter().filter_map(|s| if let Step::Moved { from, to } = s { Some((from, to)) } else { None });
        for (from, to) in moved.take(200) {
            for pane in self.tabs.iter_mut().chain(self.shut.iter_mut().map(|s| &mut s.1)).flat_map(|t| t.panes.iter_mut().chain(t.spare.iter_mut())) {
                for place in [&mut pane.place].into_iter().chain(pane.back.iter_mut().chain(pane.ahead.iter_mut()).map(|s| &mut s.place)) {
                    let ways = match place {
                        Place::At(at) | Place::Biggest(at) | Place::Twice(at) | Place::Best(at) | Place::Hollow(at) | Place::Gone(at) | Place::Happened(at) | Place::Grown(at) | Place::Versions(at) | Place::Zip(at, _) => vec![at],
                        Place::Compare(a, b, _) => vec![a, b],
                        Place::Home | Place::JustUsed | Place::Label(_) => vec![],
                    };
                    for at in ways {
                        if is_in(at, from) {
                            *at = [&to[..], &at[from.len()..]].concat();
                        }
                    }
                }
            }
            // And so do the folders on This PC.
            let mut any = false;
            for pin in self.view.pins.iter_mut().chain(self.view.shapes.iter_mut().map(|t| &mut t.0)).chain(self.view.searches.iter_mut().map(|s| &mut s.at)).filter(|p| is_in(p, from)) {
                *pin = [&to[..], &pin[from.len()..]].concat();
                any = true;
            }
            if any {
                self.keep_wishes();
            }
        }
        self.note_origins(job, &mut done);
        if labels_go_along(&mut self.view.labels, &done.steps) {
            self.keep_wishes();
        }
        self.view.elsewhere.refresh();
        self.view.versions.look();
        // What the bin cannot take is asked about, never just deleted.
        let no_bin = |t: &Trouble| matches!(t.why, Why::NoBin | Why::TooBigForBin | Why::BinCannot);
        if matches!(job, Job::Delete { .. }) && done.troubles.iter().any(no_bin) {
            let (ask, other): (Vec<Trouble>, Vec<Trouble>) = done.troubles.drain(..).partition(no_bin);
            done.troubles = other;
            let what: Vec<Path> = ask.iter().map(|t| t.path.clone()).collect();
            let why = if ask.iter().all(|t| t.why == ask[0].why) { reason(ask[0].why) } else { "the recycle bin cannot take them".into() };
            let words = match (what.len(), what.iter().all(|w| self.view.net.has(w))) {
                (1, true) => format!("It is still here: {why}. Deleted for good, only the safety net can bring it back, for {} days.", crate::net::DAYS),
                (1, _) => format!("It is still here: {why}. Deleted for good, nothing can bring it back."),
                (_, true) => format!("They are still here: {why}. Deleted for good, only the safety net can bring them back, for {} days.", crate::net::DAYS),
                _ => format!("They are still here: {why}. Deleted for good, nothing can bring them back."),
            };
            let words = if what.iter().any(|w| !self.view.versions.of(w).is_empty()) { format!("{words} Its older versions stay for {} days.", crate::net::DAYS).replace("Its", if what.len() == 1 { "Its" } else { "Their" }) } else { words };
            let mut counted = Counted::new(&self.shelf.index.read().unwrap(), what.iter().cloned());
            if let Some(names) = self.names_in_vault(&what) {
                counted.call(|file| names.iter().find(|n| n.0 == file).map(|n| n.1.clone()));
            }
            self.hands.ask = Some(Ask::ForGood(what, words, counted));
        }
        let arrived: Vec<Path> = done.steps.iter().filter_map(|s| match s { Step::Moved { to: at, .. } | Step::Copied { to: at } | Step::Made { at } => Some(at.clone()), Step::Binned { .. } | Step::Removed { .. } | Step::ReadOnly { .. } | Step::Hidden { .. } | Step::Turned { .. } => None }).collect();
        if let Some(first) = arrived.first().filter(|_| !by_itself) {
            let name_it = matches!(job, Job::NewFolder { .. } | Job::NewFile { .. }) || matches!(job, Job::Gather { .. }) && done.troubles.is_empty() && !done.stopped;
            self.hands.wish = Some((first.clone(), name_it && self.hands.naming.is_none()));
            self.hands.fresh = arrived.into_iter().collect();
            self.hands.fresh_since = Some(Instant::now());
        }
        self.glance.forget();
        self.said = outcome(job, &done);
        if let Job::Delete { what } | Job::DeleteForGood { what } = job
            && !self.said.is_empty()
            && done.troubles.is_empty()
            && let Some(names) = self.names_in_vault(what)
        {
            let (it, is) = if let [(_, one)] = &names[..] { (one.clone(), "is") } else { (say::many(names.len(), "thing"), "are") };
            let bin = matches!(job, Job::Delete { .. });
            self.said = if bin { format!("{it} {is} out of the vault and in the recycle bin, still locked.") } else { format!("{it} {is} gone for good.") };
        }
        self.remember(job, &done, stuck);
        self.hands.taken = if is_twin(job) { Vec::new() } else { done.taken.clone() };
        // Undone can be done again, and the other way round. What did not work can be tried once more.
        self.hands.offer = match job {
            Job::Undo { .. } if !done.steps.is_empty() => Some(Do::Redo),
            Job::Redo { .. } if done.steps.is_empty() => (!done.left.is_empty()).then_some(Do::Redo),
            _ => (!done.steps.is_empty() || !done.left.is_empty()).then_some(Do::Undo),
        };
        // A copy that is made again and again is not what somebody wants to take back.
        if matches!(job, Job::Flow { way: Flow::Copy, by_itself: true, .. }) {
            self.hands.offer = None;
        } else {
            self.hands.history.keep(job, &done);
        }
        self.after_locking(job, &done);
        if matches!(job, Job::Copy { .. } | Job::Unpack { .. } | Job::Fetch { .. } | Job::Send { .. } | Job::Match { .. }) {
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
        if self.is_talking() {
            self.hands.drag = None;
            return Fate::Nothing;
        }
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
        let whole = |pane: usize| panes.get(pane).and_then(Pane::target).map(|f| (f, Act::Pane(pane)));
        let to = match spot {
            Some(Act::Place(pane, n)) => match panes[pane].page.spots.get(n).filter(|s| s.search.is_none()).map(|s| &s.place) {
                Some(Place::At(at)) if !(is_far(at) && !at[2..].contains(&92)) && !drag.what.contains(at) => Some((at.clone(), Act::Place(pane, n))),
                _ => None,
            },
            Some(Act::Row(pane, row)) => match self.path_of_row(pane, row) {
                Some((path, true)) if !drag.what.contains(&path) && (panes[pane].page.from() != Some(From::Zip) || panes[pane].target().is_some()) => Some((path, Act::Row(pane, row))),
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
            // What another app changed goes back into the vault first.
            if self.mind_lent(true) {
                self.hands.closing = true;
                return false;
            }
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
        if let Some(busy) = &hands.busy
            && busy.since.elapsed().as_millis() > 400
        {
            let (done, total) = (busy.progress.done.load(Relaxed), busy.progress.total.load(Relaxed));
            let stopping = busy.progress.stop.load(Relaxed);
            let mut words = busy.says();
            if !stopping && !hands.line.is_empty() {
                words += &format!(" {} after it.", if hands.line.len() == 1 { "1 more thing waits".into() } else { format!("{} more things wait", say::count(hands.line.len())) });
            }
            let part = (total > 0).then(|| (done as f64 / total as f64).min(1.0) as f32);
            let mut buttons = vec![("Stop", act(Do::Stop))];
            if busy.can_pause() {
                buttons.push((if busy.is_paused() { "Go on" } else { "Pause" }, act(Do::Pause)));
            }
            // Only what takes a while makes anybody ask.
            if busy.since.elapsed().as_secs() >= 3 {
                buttons.push((SLOW, act(Do::Work)));
            }
            return Some(Strip { part, ..strip(words, if stopping { &[] } else { &buttons })? });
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
            let more;
            if let Some(bad) = &hands.bad {
                more = if bad.all.len() == 1 { "What helps?".into() } else { format!("See all {}", say::count(bad.all.len())) };
                buttons.push((&more, act(Do::Bad)));
            }
            buttons.push(("Close", Act::Quiet));
            return strip(self.said.clone(), &buttons);
        }
        let pane = self.pane();
        if let Some(carry) = &hands.carry {
            let words = format!("{} {}. Go to where it belongs.", if carry.copy { "Copying" } else { "Moving" }, called(&carry.what));
            let here = pane.target().map(|f| format!("{} to {}", if carry.copy { "Copy" } else { "Move" }, place_name(&f)));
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

/// A window for typing commands, in this folder. False if Windows has none for us.
fn open_terminal(at: &[u16]) -> bool {
    let mut at = at.to_vec();
    if at.last() == Some(&58) {
        at.push(92);
    }
    let at = OsString::from_wide(&at);
    let from = |variable: &str, way: &str| std::env::var_os(variable).map(|v| std::path::PathBuf::from(v).join(way));
    // It is told to start where it is, because a name with a semicolon in it would mean something else to it.
    let new = from("LOCALAPPDATA", r"Microsoft\WindowsApps\wt.exe").is_some_and(|app| std::process::Command::new(app).args(["-d", "."]).current_dir(&at).spawn().is_ok());
    const WINDOW_OF_ITS_OWN: u32 = 0x10;
    new || from("SystemRoot", r"System32\WindowsPowerShell\v1.0\powershell.exe").is_some_and(|app| std::process::Command::new(app).creation_flags(WINDOW_OF_ITS_OWN).current_dir(&at).spawn().is_ok())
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
    fn labels_follow() {
        let step = |from: &str, to: &str| Step::Moved { from: wide(from), to: wide(to) };
        let after = |path: &str, steps: &[Step]| {
            let mut labels = [(wide(path), 1)];
            let any = labels_go_along(&mut labels, steps);
            (String::from_utf16_lossy(&labels[0].0), any)
        };
        let same = |path: &str, any: bool| (path.to_string(), any);
        assert_eq!(after(r"C:\a\b.txt", &[step(r"C:\a", r"C:\z")]), same(r"C:\z\b.txt", true));
        assert_eq!(after(r"C:\ab.txt", &[step(r"C:\a", r"C:\z")]), same(r"C:\ab.txt", false));
        // Two that change names with each other, by way of a third.
        let swap = [step(r"C:\a", r"C:\t"), step(r"C:\b", r"C:\a"), step(r"C:\t", r"C:\b")];
        assert_eq!((after(r"C:\a", &swap), after(r"C:\b", &swap)), (same(r"C:\b", true), same(r"C:\a", true)));
        assert_eq!(after(r"C:\a\x", &[step(r"C:\a\x", r"C:\a\y"), step(r"C:\a", r"D:\a")]), same(r"D:\a\y", true));
        // There and back again.
        assert_eq!(after(r"C:\a", &[step(r"C:\a", r"C:\b"), step(r"C:\b", r"C:\a")]), same(r"C:\a", true));
    }

    #[test]
    fn how_long_it_still_takes() {
        let at = |s: f64| Duration::from_secs_f64(s);
        let mut pace = Pace::default();
        (0..=4).for_each(|n| pace.mark(at(n as f64 / 2.0), 1 + n * 50));
        assert_eq!(pace.left(1000), None); // too early to say
        (5..=8).for_each(|n| pace.mark(at(n as f64 / 2.0), 1 + n * 50));
        assert_eq!(pace.left(1001).map(f64::round), Some(6.0));
        // Only the last seconds count: now it is ten times as slow.
        (9..=60).for_each(|n| pace.mark(at(n as f64 / 2.0), 401 + (n - 8) * 5));
        assert_eq!(pace.left(1661).map(f64::round), Some(100.0));
        // It stands still, so nobody knows.
        (61..=90).for_each(|n| pace.mark(at(n as f64 / 2.0), 661));
        assert_eq!(pace.left(1661), None);
        // A rest is not slowness.
        pace.rested = at(1000.0);
        (91..=120).for_each(|n| pace.mark(at(1000.0 + n as f64 / 2.0), 661 + (n - 90) * 5));
        assert_eq!(pace.left(1811).map(f64::round), Some(100.0));
        assert_eq!([3.0, 8.0, 21.0, 56.0, 89.0, 100.0, 1500.0, 5400.0, 7300.0].map(say::left), ["a few seconds left", "about 10 seconds left", "about 25 seconds left", "about 1 minute left", "about 1 minute left", "about 2 minutes left", "about 25 minutes left", "about 2 hours left", "about 2 hours left"]);
    }

    #[test]
    fn a_job_says_how_far_it_is() {
        let busy = Busy { progress: Arc::default(), words: "Copying plan.txt to Old".into(), since: Instant::now(), wide: Cell::new(0.0), pace: RefCell::default(), watching: Watching::start(Vec::new(), Far::default) };
        assert_eq!((busy.says(), busy.can_pause()), ("Copying plan.txt to Old.".into(), false));
        busy.progress.total.store(4_000_000_000, Relaxed);
        busy.progress.done.store(1_200_000_000, Relaxed);
        assert_eq!((busy.says(), busy.can_pause()), ("Copying plan.txt to Old. 1.2 GB of 4.0 GB.".into(), true));
        busy.progress.pause.store(true, Relaxed);
        assert_eq!(busy.says(), "Paused. Copying plan.txt to Old. 1.2 GB of 4.0 GB.");
        busy.progress.stop.store(true, Relaxed);
        assert_eq!((busy.says(), busy.is_paused()), ("Stopping.".into(), false));
    }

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
        let same = |for_good| Job::Match { take: Vec::new(), away: Vec::new(), for_good };
        let copy = Step::Copied { to: wide(r"C:\Old\new.txt") };
        let both = vec![copy.clone(), copy.clone(), Step::Binned { from: to.clone(), bin: from.clone() }, Step::Moved { from: from.clone(), to: to.clone() }];
        assert_eq!(outcome(&same(Vec::new()), &Done { steps: both, ..Done::default() }), "1 thing copied, 1 replaced. The old ones are in the recycle bin.");
        assert_eq!(outcome(&same(vec![wide(r"C:\Old")]), &Done { steps: vec![copy], replaced: vec![to.clone()], ..Done::default() }), "1 thing copied, 1 replaced. Undo cannot bring back the old ones.");
        assert_eq!(outcome(&same(vec![wide(r"C:\Old")]), &Done { replaced: vec![to.clone()], ..Done::default() }), "1 thing replaced.");
        assert_eq!(outcome(&Job::Redo { steps: Vec::new() }, &Done { troubles: one(Why::NotHere), ..Done::default() }), "It did not work again for plan.txt: it is not there any more.");
        assert_eq!(touched(&job, &done), [wide(r"C:\Work"), into.clone()]);
        assert_eq!(join(&wide("C:"), &wide("a")), wide(r"C:\a"));
        let zip = Job::Pack { what: vec![from.clone()], into: wide(r"C:\Work"), name: wide("plan.zip") };
        assert_eq!(outcome(&zip, &Done { steps: vec![Step::Copied { to: wide(r"C:\Work\plan.zip") }], ..Done::default() }), "plan.zip is ready.");
        assert_eq!(outcome(&zip, &Done { stopped: true, ..Done::default() }), "Stopped. No zip was made.");
        let swap = Job::Replace { what: Vec::new() };
        assert_eq!(outcome(&swap, &Done { steps: vec![Step::Binned { from: to.clone(), bin: from.clone() }, Step::Moved { from: from.clone(), to: to.clone() }], ..Done::default() }), "The new plan.txt has the name now. The old one is in the recycle bin.");
        let gather = Job::Gather { what: vec![from.clone()], into: into.clone(), name: wide("New folder") };
        let made = Step::Made { at: wide(r"D:\Old\New folder") };
        let went = Step::Moved { from: from.clone(), to: wide(r"D:\Old\New folder\plan.txt") };
        assert_eq!(outcome(&gather, &Done { steps: vec![made.clone(), went.clone()], ..Done::default() }), "plan.txt is now in New folder.");
        assert_eq!(outcome(&gather, &Done { steps: vec![made, went.clone(), went], troubles: one(Why::InUse), ..Done::default() }), "2 things are now in New folder. plan.txt stayed where it was: it is open in another app.");
        assert_eq!(outcome(&gather, &Done { troubles: vec![Trouble { path: into.clone(), why: Why::NotAllowed }], ..Done::default() }), "No folder was made: Windows does not allow it.");
        let link = Job::Shortcut { what: vec![from.clone()], into: into.clone() };
        assert_eq!(outcome(&link, &Done { steps: vec![Step::Copied { to: wide(r"D:\Old\plan.lnk") }], ..Done::default() }), "A shortcut to plan.txt is now in Old.");
        assert_eq!(outcome(&link, &Done { troubles: one(Why::NotHere), ..Done::default() }), "plan.txt got no shortcut: it is not there any more.");
        assert_eq!(outcome(&Job::DeleteForGood { what: Vec::new() }, &Done { troubles: one(Why::InUse), ..Done::default() }), "plan.txt was not deleted: it is open in another app.");
    }
}
