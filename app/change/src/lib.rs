//! Moves, copies, renames and deletes. The only part of our apps that changes a person's files.
//!
//! The rules, in order:
//! 1. Nothing is ever replaced. A name that is taken gets a number. Only if the person then asks for it does the new
//!    one take the name, and the old one goes to the recycle bin first.
//! 2. On the same drive a move is one step of Windows: fully done or not at all.
//! 3. To another drive a thing is copied first, under a name that says it is not finished. Only when all of it is
//!    there, written down and checked does it get its real name. Only then the old one goes, file by file, and only
//!    if it did not change in the meantime.
//! 4. Deleting means the recycle bin. Where there is none, nothing happens until the person says "for good".
//! 5. Links are taken as links. Nobody ever goes through one to what is on the other side.
//! 6. Whatever was done can be undone, and done again, by the same rules.
//! 7. If something does not work, what was there stays there, and the answer says why.
//! 8. Only turning a photo writes into a file that is there: which side is up, and never the photo itself. Where that
//!    cannot be said in the file, a whole new one takes its place in one step, with every dot it had.

mod bring;
pub mod clean;
mod deflate;
mod flow;
mod folders;
mod history;
mod jpeg;
mod locks;
pub mod names;
pub mod net;
pub mod notes;
pub mod paper;
pub mod photos;
pub mod png;
pub mod versions;
mod windows;
mod zips;

pub use bring::{News, are_same, whats_new};
pub use flow::Flow;
pub use folders::Folders;
pub use history::History;
pub use locks::Old;
pub use windows::take_out_drive;
pub use names::{MARK, NameTrouble, ending_at, numbered, trouble_with_name};
pub use photos::{Cut, Way};
pub use png::Dots;

use speed_base::lock::Password;
use speed_base::windows::{Known, known_folder, leads_to};
use std::collections::VecDeque;
use std::ffi::OsString;
use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::windows::ffi::OsStringExt;
use std::os::windows::fs::{FileTimesExt, FileTypeExt, MetadataExt, OpenOptionsExt};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering::Relaxed};
use std::time::Duration;
use windows as win;

/// A path as people know it, such as `C:\Users\Me\plan.txt`.
pub type Path = Vec<u16>;

/// Something to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Job {
    Move { what: Vec<Path>, into: Path },
    Copy { what: Vec<Path>, into: Path },
    /// To the recycle bin.
    Delete { what: Vec<Path> },
    /// Only after the person was asked, and only for drives without a recycle bin.
    DeleteForGood { what: Vec<Path> },
    Rename { what: Path, name: Vec<u16> },
    /// One name for all of them, with a number behind it. Endings stay.
    RenameMany { what: Vec<Path>, name: Vec<u16> },
    NewFolder { into: Path, name: Vec<u16> },
    /// A new folder, with these things in it.
    Gather { what: Vec<Path>, into: Path, name: Vec<u16> },
    /// A shortcut to each of them.
    Shortcut { what: Vec<Path>, into: Path },
    /// An empty one.
    NewFile { into: Path, name: Vec<u16>, with: With },
    /// Things that got a number take the name they wanted. What has that name goes to the recycle bin.
    Replace { what: Vec<Taken> },
    /// Into a new zip.
    Pack { what: Vec<Path>, into: Path, name: Vec<u16> },
    /// Out of a zip. `what` are the ways to them in it, and none means all of it.
    Unpack { zip: Path, what: Vec<Path>, into: Path },
    /// An older version of a document, `from`, takes its place. With a name it goes next to it instead. `own` is where
    /// this app keeps its things.
    GoBack { what: Path, from: Path, beside: Option<Vec<u16>>, own: Path },
    /// Into a new file that only opens with the password.
    Lock { what: Vec<Path>, into: Path, name: Vec<u16>, password: Arc<Password>, old: Old },
    /// Into a vault, at this place in it. If there is none yet, it is made first. `over`: a file with the same name in
    /// it goes to the recycle bin, still locked. Where there is no bin, both stay.
    Keep { what: Vec<Path>, vault: Path, at: Vec<String>, password: Arc<Password>, old: Old, over: bool },
    /// From a phone: how Windows knows each, and its name.
    Fetch { what: Vec<(Path, Vec<u16>)>, into: Path },
    /// To a phone, or a folder in one. Phones have no recycle bin, so this cannot be undone.
    Send { what: Vec<Path>, into: Path },
    /// So that nobody changes files by mistake, or the end of that.
    ReadOnly { what: Vec<Path>, on: bool },
    /// Out of the recycle bin or the safety net: where each was, and where it lies now. Folders on the way that are gone are made again.
    PutBack { what: Vec<(Path, Path)> },
    /// Marks things so that they do not show, or ends that.
    Hide { what: Vec<Path>, on: bool },
    /// Turns photos by a quarter, or flips them.
    Turn { what: Vec<Path>, way: Way },
    /// Only this part of a photo, as a new one next to it, or in its place. Then the old one goes to the recycle bin.
    Cut { what: Path, part: Cut, over: bool },
    /// Into folders in `into`, each with these. A folder that is not there yet is made. `by_itself` if nobody pressed for it.
    Sort { into: Path, what: Vec<(Vec<u16>, Vec<Path>)>, by_itself: bool },
    /// Copies what is new in one folder to another one: what that does not have, and what is newer. Nothing is deleted.
    Bring { from: Path, into: Path },
    /// What an automation found: from where to where each goes. Folders that are not there yet are made. `who` says
    /// which automation it was. With `by_itself` nobody pressed for it, and what is open waits.
    Flow { way: Flow, what: Vec<(Path, Path)>, who: u32, by_itself: bool },
    /// New files, made out of others that stay as they are. With a folder, that one is made for them first.
    Make { what: Vec<New>, folder: Option<(Path, Vec<u16>)>, by: Maker },
    /// Makes one folder like another: these are copied over, and take the place of what had their name.
    /// Then these go away, if all went well. In the folders of `for_good` there is no recycle bin, and the person said
    /// that what is there may be gone for good.
    Match { take: Vec<Pair>, away: Vec<(Path, Had)>, for_good: Vec<Path> },
    Undo { steps: Vec<Step> },
    /// The same for the steps that an `Undo` left, so everything is done again.
    Redo { steps: Vec<Step> },
}

/// A file that is to be made.
#[derive(Clone, Debug, PartialEq)]
pub struct New {
    /// What it is made of. If it does not work, this is what is named.
    pub from: Path,
    pub into: Path,
    pub name: Vec<u16>,
    /// It keeps the date of what it is made of, so that it stands next to it in a list by date.
    pub dated: bool,
}

/// Makes the file with this number.
#[derive(Clone)]
pub enum Maker {
    /// Its bytes.
    Bytes(Arc<dyn Fn(usize, &Progress) -> Result<Vec<u8>, Why> + Send + Sync>),
    /// Those that can be too big for the memory are written where it says, under a name that nothing has yet. What it
    /// gives back is written there for it.
    File(Arc<dyn Fn(usize, &Path, &Progress) -> Result<Option<Vec<u8>>, Why> + Send + Sync>),
}

impl std::fmt::Debug for Maker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Maker")
    }
}

impl PartialEq for Maker {
    fn eq(&self, other: &Maker) -> bool {
        match (self, other) {
            (Maker::Bytes(a), Maker::Bytes(b)) => Arc::ptr_eq(a, b),
            (Maker::File(a), Maker::File(b)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }
}

/// What is in a new file from the start.
#[derive(Clone, Debug, PartialEq)]
pub enum With {
    Nothing,
    Words(Vec<u8>),
    /// These bytes are a picture already.
    Picture(Vec<u8>),
    Dots(Dots),
}

/// What was there when somebody decided what to do with it. If it is something else by now, it is left alone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Had {
    Nothing,
    /// How much is in it.
    Folder(u64),
    /// Its size, and when it was changed.
    File(u64, u64),
}

/// Something that is copied to a place of its own. Both have the same name.
#[derive(Clone, Debug, PartialEq)]
pub struct Pair {
    pub from: Path,
    pub to: Path,
    pub size: u64,
    pub had: Had,
}

/// Something that got a number because its name was taken.
#[derive(Clone, Debug, PartialEq)]
pub struct Taken {
    pub now: Path,
    pub wanted: Path,
}

/// Something that was done, with all that is needed to undo it.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Moved { from: Path, to: Path },
    Copied { to: Path },
    Binned { from: Path, bin: Path },
    Made { at: Path },
    /// An empty folder that was made and taken away again.
    Removed { at: Path },
    /// A file became read only, or stopped being it.
    ReadOnly { at: Path, on: bool },
    /// The same for not showing.
    Hidden { at: Path, on: bool },
    Turned { at: Path, way: Way },
}

/// Why something was not done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// It is gone.
    NotHere,
    /// The place it should go to is gone.
    NoPlace,
    AlreadyThere,
    InsideItself,
    /// Windows or the apps on this PC need it where it is.
    Needed,
    Taken,
    BadName,
    InUse,
    NotAllowed,
    ReadOnlyDrive,
    /// So many bytes are needed, so many are free.
    NoRoom(u64, u64),
    /// Some older kinds of drive take no file over 4 GB.
    TooBigForDrive,
    NoBin,
    TooBigForBin,
    /// The way to it is too long, or its name too odd, for the recycle bin.
    BinCannot,
    /// It changed while it was being copied.
    Changed,
    /// It is safe in the new place, but the old one could not be taken away, or not all of it.
    OldOneStays,
    NotEmpty,
    Drive,
    Stopped,
    /// A zip that is not whole, or no zip at all.
    Damaged,
    /// Needs a password.
    Locked,
    /// This is not its password.
    WrongPassword,
    /// It has a password, and is of a kind that only its own app opens then.
    OnlyItsApp,
    /// Windows' own encryption does not work here.
    NoLock,
    /// Packed in a way we do not know.
    OtherZip,
    /// Only JPEG and PNG can be turned, flipped and cut without getting worse.
    CannotTurn,
    /// A picture that is broken, or of a kind that Windows cannot read here.
    CannotRead,
    /// It needs a password, or whoever made it wants it to stay as it is.
    Protected,
    /// A film or a song that is broken, or of a kind that Windows cannot read here.
    CannotPlay,
    /// It cannot get as small as it should without getting useless.
    CannotShrink,
    /// More than fits into memory.
    TooBig,
    /// Windows needs this from Microsoft's shop first.
    FromShop(&'static str),
    /// Windows' own number for it.
    Other(u32),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Trouble {
    pub path: Path,
    pub why: Why,
}

/// What came of a job.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Done {
    /// In the order they were done. Undoing goes backwards.
    pub steps: Vec<Step>,
    pub troubles: Vec<Trouble>,
    /// How many got a number because their name was taken.
    pub numbered: usize,
    /// Those of them that could take the old one's place.
    pub taken: Vec<Taken>,
    /// For `DeleteForGood`, `Undo` and `Redo`: how many things it worked for.
    pub count: usize,
    /// For `Match` where there is no recycle bin: what has a new one in its place. The old ones are gone, so there is
    /// no step for these. Undoing one would only take the new one away too.
    pub replaced: Vec<Path>,
    pub stopped: bool,
    /// For `Undo` and `Redo`: the steps that did not work now, but may the next time.
    pub left: Vec<Step>,
    /// For `Undo` and `Redo`: where something should have gone, and where it is because that name was taken.
    pub elsewhere: Vec<(Path, Path)>,
    /// For `Keep`: what is in the vault now.
    pub kept: Vec<Path>,
    /// How many took the place of an old one there.
    pub over: usize,
    /// A vault that was made, under the name it really got.
    pub vault: Option<Path>,
    /// What each copy was made of, and where the copy is.
    pub came: Vec<(Path, Path)>,
}

impl Done {
    fn note(&mut self, numbered: bool, now: &Path, wanted: Path) {
        if numbered {
            self.numbered += 1;
            self.taken.push(Taken { now: now.clone(), wanted });
        }
    }
}

/// How far a job is. Shared with whoever shows it, who may also stop it.
#[derive(Default)]
pub struct Progress {
    pub stop: AtomicBool,
    /// As long as this is set, nothing more is copied. What was copied so far waits under its unfinished name.
    pub pause: AtomicBool,
    /// In bytes, for what has to be copied. Zero if nothing has.
    pub done: AtomicU64,
    pub total: AtomicU64,
    /// The same in files. How many there are is only known once all folders were looked into.
    pub files: AtomicU64,
    pub all: AtomicU64,
    /// Things found so far, while folders are looked into.
    pub found: AtomicU64,
    /// The file that was begun last.
    pub now: Mutex<Path>,
    /// Picked folders that did not work, and which file in them was in the way.
    pub stuck: Mutex<Vec<(Path, Path)>>,
}

impl Progress {
    /// This file is next.
    fn begin(&self, path: &[u16]) {
        let mut now = self.now.lock().unwrap();
        now.clear();
        now.extend_from_slice(path);
    }

    /// Something in a picked folder did not work. Only the first one is kept, because that ends it.
    fn stuck_at(&self, picked: &[u16], at: Path) {
        let mut stuck = self.stuck.lock().unwrap();
        if at != picked && !stuck.iter().any(|s| s.0 == picked) {
            stuck.push((picked.to_vec(), at));
        }
    }

    /// Waits here for as long as the job is paused. False if it was stopped, which also ends a pause.
    pub fn goes_on(&self) -> bool {
        while self.pause.load(Relaxed) && !self.stop.load(Relaxed) {
            std::thread::sleep(Duration::from_millis(30));
        }
        !self.stop.load(Relaxed)
    }
}

/// Places that must stay where they are, or Windows and the apps on it stop working.
pub struct Rules {
    keep: Vec<Path>,
    windows: Option<Path>,
    /// For testing: every move is done as if it went to another drive.
    pub far: bool,
}

impl Rules {
    pub fn of_this_pc() -> Rules {
        let value = |name: &str| std::env::var_os(name).map(|v| wide_of(&v));
        let profile = value("USERPROFILE");
        let under = |parent: &Option<Path>, name: &str| parent.as_ref().map(|p| join(p, &name.encode_utf16().collect::<Vec<_>>()));
        let drive = value("SystemDrive");
        let mut keep: Vec<Path> = [value("SystemRoot"), value("ProgramFiles"), value("ProgramFiles(x86)"), value("ProgramData"), under(&drive, "Users"), value("PUBLIC"), value("APPDATA"), value("LOCALAPPDATA"), under(&profile, "AppData")].into_iter().flatten().collect();
        keep.extend(profile);
        keep.extend([Known::Desktop, Known::Documents, Known::Downloads, Known::Pictures, Known::Music, Known::Videos].into_iter().filter_map(known_folder));
        Rules { keep, windows: value("SystemRoot"), far: false }
    }

    /// Whether a thing may be moved, renamed or deleted.
    pub fn allow(&self, path: &[u16]) -> Result<(), Why> {
        // A shared folder on another PC is like a drive: the name of the PC, then the name of the folder.
        let shared = path.starts_with(&[SLASH, SLASH]) && path[2..].iter().filter(|&&c| c == SLASH).count() < 2;
        if parent(path).is_none() || shared {
            return Err(Why::Drive);
        }
        let needed = self.keep.iter().any(|k| is_in(k, path)) || self.windows.as_ref().is_some_and(|w| is_in(path, w));
        if needed { Err(Why::Needed) } else { Ok(()) }
    }
}

// ---------- Paths ----------

const SLASH: u16 = 92;

fn wide_of(text: &std::ffi::OsStr) -> Path {
    use std::os::windows::ffi::OsStrExt;
    text.encode_wide().collect()
}

pub fn join(folder: &[u16], name: &[u16]) -> Path {
    let mut path = folder.to_vec();
    if path.last() != Some(&SLASH) {
        path.push(SLASH);
    }
    path.extend_from_slice(name);
    path
}

/// The folder a thing is in. None for a drive.
pub fn parent(path: &[u16]) -> Option<&[u16]> {
    path.iter().rposition(|&c| c == SLASH).filter(|&i| i + 1 < path.len()).map(|i| &path[..i])
}

pub fn name_of(path: &[u16]) -> &[u16] {
    path.iter().rposition(|&c| c == SLASH).map_or(path, |i| &path[i + 1..])
}

/// All that is in a file, as long as it fits into memory.
pub fn read_whole(path: &[u16]) -> Result<Vec<u8>, Why> {
    let wrong = |e: std::io::Error| why(number(&e));
    if fs::metadata(file(path)).map_err(wrong)?.len() > 1 << 30 {
        return Err(Why::TooBig);
    }
    fs::read(file(path)).map_err(wrong)
}

/// Whether `path` is `folder` or somewhere in it.
pub fn is_in(path: &[u16], folder: &[u16]) -> bool {
    let folder = folder.strip_suffix(&[SLASH]).unwrap_or(folder);
    path.len() >= folder.len() && matches!(path.get(folder.len()), None | Some(&SLASH)) && win::same(&path[..folder.len()], folder)
}

/// Whether Windows takes these for the same name.
pub fn same_name(a: &[u16], b: &[u16]) -> bool {
    win::same(a, b)
}

/// Leaves out what is inside another one of them already.
pub fn tops(mut paths: Vec<Path>) -> Vec<Path> {
    let all: std::collections::HashSet<Path> = paths.iter().cloned().collect();
    let mut seen = std::collections::HashSet::new();
    paths.retain(|path| {
        let mut up = parent(path);
        while let Some(at) = up {
            if all.contains(at) {
                return false;
            }
            up = parent(at);
        }
        seen.insert(path.clone())
    });
    paths
}

/// The form Windows takes for names of any length, and takes exactly as they are.
fn long(path: &[u16]) -> Path {
    // Files on another PC have paths that start with \\ and the name of that PC.
    let (start, rest) = match path.strip_prefix(&[SLASH, SLASH]) {
        Some(far) if far.first() != Some(&63) => (r"\\?\UNC\", far),
        _ => (r"\\?\", path),
    };
    let mut long: Path = start.encode_utf16().collect();
    long.extend_from_slice(rest);
    if path.last() == Some(&58) {
        long.push(SLASH); // C: alone would mean something else
    }
    long
}

fn file(path: &[u16]) -> PathBuf {
    PathBuf::from(OsString::from_wide(&long(path)))
}

fn number(error: &std::io::Error) -> u32 {
    error.raw_os_error().unwrap_or(0) as u32
}

fn why(error: u32) -> Why {
    // The shell packs Windows' numbers into its own.
    let error = if error & 0xFFFF_0000 == 0x8007_0000 { error & 0xFFFF } else { error };
    match error {
        2 | 3 | 67 => Why::NotHere,
        5 | 1314 | 0x8027_0008 | 0x8027_0021 | 0x8027_0022 => Why::NotAllowed,
        19 => Why::ReadOnlyDrive,
        32 | 33 | 1224 | 0x8027_0024 | 0x8027_0025 | 0x8027_0027 | 0x8027_0028 => Why::InUse,
        80 | 183 => Why::Taken,
        112 | 39 => Why::NoRoom(0, 0),
        123 | 161 | 206 | 267 => Why::BadName,
        145 => Why::NotEmpty,
        223 => Why::TooBigForDrive,
        1235 | win::HELD_BACK => Why::Stopped,
        error => Why::Other(error),
    }
}

// ---------- Doing it ----------

/// Does a job from start to end, on the thread that calls it.
pub fn run(job: &Job, rules: &Rules, progress: &Progress) -> Done {
    let mut done = Done::default();
    match job {
        Job::Move { what, into } => place_all(what, into, true, rules, progress, &mut done),
        Job::Copy { what, into } => place_all(what, into, false, rules, progress, &mut done),
        Job::Delete { what } => delete(what, rules, progress, &mut done),
        Job::DeleteForGood { what } => {
            // All of it first, or nobody could say how much is left.
            let all = what.iter().filter(|path| rules.allow(path).is_ok()).map(|path| list(path, progress).map_or(0, |things| things.len() as u64)).sum();
            progress.all.store(all, Relaxed);
            for path in what {
                if progress.stop.load(Relaxed) {
                    done.stopped = true;
                    break;
                }
                match rules.allow(path).and_then(|()| delete_for_good(path, progress)) {
                    Ok(()) => done.count += 1,
                    Err(Why::Stopped) if progress.stop.load(Relaxed) => done.stopped = true,
                    Err(why) => done.troubles.push(Trouble { path: path.clone(), why }),
                }
            }
        }
        Job::Rename { what, name } => {
            if let Err(why) = give_name(what, name, rules, &mut done) {
                done.troubles.push(Trouble { path: what.clone(), why });
            }
        }
        Job::NewFolder { into, name } => match new_folder(into, name) {
            Ok((at, numbered)) => {
                done.numbered = numbered as usize;
                done.steps.push(Step::Made { at });
            }
            Err(why) => done.troubles.push(Trouble { path: into.clone(), why }),
        },
        Job::Gather { what, into, name } => gather(what, into, name, rules, progress, &mut done),
        Job::Sort { into, what, by_itself } => sort(into, what, *by_itself, rules, progress, &mut done),
        Job::Flow { way, what, by_itself, .. } => flow::flow(*way, what, *by_itself, rules, progress, &mut done),
        Job::Bring { from, into } => bring::bring(from, into, rules, progress, &mut done),
        Job::Make { what, folder, by } => make(what, folder.as_ref(), by, progress, &mut done),
        Job::Shortcut { what, into } => {
            for path in what {
                if progress.stop.load(Relaxed) {
                    done.stopped = true;
                    break;
                }
                match shortcut(path, into) {
                    Ok((to, numbered)) => {
                        done.numbered += numbered as usize;
                        done.steps.push(Step::Copied { to });
                    }
                    Err(why) => done.troubles.push(Trouble { path: path.clone(), why }),
                }
            }
        }
        Job::NewFile { into, name, with } => {
            let made;
            let bytes: &[u8] = match with {
                With::Nothing => &[],
                With::Words(bytes) | With::Picture(bytes) => bytes,
                With::Dots(dots) => {
                    made = png::png(dots).unwrap_or_default();
                    &made
                }
            };
            let make = |to: &Path| {
                let mut new = fs::File::options().write(true).create_new(true).open(file(to)).map_err(|e| number(&e))?;
                new.write_all(bytes).and_then(|()| if bytes.is_empty() { Ok(()) } else { new.sync_all() }).map_err(|e| {
                    // It is ours, and not whole.
                    let _ = fs::remove_file(file(to));
                    number(&e)
                })
            };
            let made = if names::trouble_with_name(name).is_some() { Err(Why::BadName) } else { with_free_name(into, name, false, make) };
            match made {
                Ok((to, numbered)) => {
                    done.numbered = numbered as usize;
                    done.steps.push(Step::Copied { to });
                }
                Err(why) => done.troubles.push(Trouble { path: into.clone(), why: if why == Why::NotHere { Why::NoPlace } else { why } }),
            }
        }
        Job::RenameMany { what, name } => rename_many(what, name, rules, &mut done),
        Job::Replace { what } => what.iter().for_each(|t| {
            if let Err(why) = replace(t, rules, progress, &mut done) {
                done.troubles.push(Trouble { path: t.wanted.clone(), why });
            }
        }),
        Job::ReadOnly { what, on } => {
            for path in what {
                match rules.allow(path).and_then(|()| read_only(path, *on)) {
                    Ok(true) => done.steps.push(Step::ReadOnly { at: path.clone(), on: *on }),
                    Ok(false) => {}
                    Err(why) => done.troubles.push(Trouble { path: path.clone(), why }),
                }
            }
        }
        Job::PutBack { what } => {
            for (home, bin) in what {
                if progress.stop.load(Relaxed) {
                    done.stopped = true;
                    break;
                }
                match out_of_the_bin(home, bin, rules, progress, &mut done) {
                    Ok(to) => {
                        done.numbered += (to != *home) as usize;
                        done.steps.push(Step::Copied { to }); // undoing a copy puts it in the bin
                    }
                    Err(Why::Stopped) => done.stopped = true,
                    Err(why) => done.troubles.push(Trouble { path: home.clone(), why }),
                }
            }
        }
        Job::Hide { what, on } => {
            for path in what {
                match rules.allow(path).and_then(|()| hide(path, *on)) {
                    Ok(true) => done.steps.push(Step::Hidden { at: path.clone(), on: *on }),
                    Ok(false) => {}
                    Err(why) => done.troubles.push(Trouble { path: path.clone(), why }),
                }
            }
        }
        Job::Cut { what, part, over } => {
            if let Err(why) = cut_photo(what, *part, *over, rules, progress, &mut done) {
                done.troubles.push(Trouble { path: what.clone(), why });
            }
        }
        Job::Turn { what, way } => {
            progress.all.store(what.len() as u64, Relaxed);
            for path in what {
                if progress.stop.load(Relaxed) {
                    done.stopped = true;
                    break;
                }
                match rules.allow(path).and_then(|()| turn(path, *way)) {
                    Ok(()) => done.steps.push(Step::Turned { at: path.clone(), way: *way }),
                    Err(why) => done.troubles.push(Trouble { path: path.clone(), why }),
                }
                progress.files.fetch_add(1, Relaxed);
            }
        }
        Job::Pack { what, into, name } => match zips::pack(what, into, name, progress, &mut done) {
            Ok(()) => {}
            Err(Why::Stopped) => done.stopped = true,
            Err(why) => done.troubles.push(Trouble { path: join(into, name), why }),
        },
        Job::Lock { what, into, name, password, old } => locks::lock(what, into, name, password, *old, rules, progress, &mut done),
        Job::Keep { what, vault, at, password, old, over } => {
            let there = fs::symlink_metadata(file(vault)).is_ok();
            match if there { Ok(vault.clone()) } else { locks::new_vault(&parent(vault).unwrap_or_default().to_vec(), name_of(vault), password, &mut done) } {
                Ok(vault) => {
                    if !what.is_empty() {
                        locks::keep(what, &vault, at, password, *old, *over, rules, progress, &mut done);
                    }
                    done.vault = Some(vault).filter(|_| !there);
                }
                Err(why) => done.troubles.push(Trouble { path: vault.clone(), why }),
            }
        }
        Job::Unpack { zip, what, into } => zips::unpack(zip, what, into, progress, &mut done),
        Job::Fetch { what, into } => fetch(what, into, progress, &mut done),
        Job::Send { what, into } => {
            for (path, result) in what.iter().zip(win::shell_copy(what, into, &progress.stop)) {
                match result {
                    Ok(()) => done.count += 1,
                    Err(_) if progress.stop.load(Relaxed) => done.stopped = true,
                    Err(error) => done.troubles.push(Trouble { path: path.clone(), why: why(error) }),
                }
            }
        }
        Job::GoBack { what, from, beside, own } => versions::go_back(what, from, beside.as_deref(), own, rules, progress, &mut done),
        Job::Match { take, away, for_good } => make_same(take, away, for_good, rules, progress, &mut done),
        Job::Undo { steps } | Job::Redo { steps } => undo(steps, rules, progress, &mut done),
    }
    done
}

/// Only for files: Windows gives it another meaning on folders. Says whether anything changed.
fn read_only(path: &[u16], on: bool) -> Result<bool, Why> {
    let about = fs::symlink_metadata(file(path)).map_err(|e| why(number(&e)))?;
    if !about.is_file() {
        return Err(Why::NotAllowed);
    }
    let mut may = about.permissions();
    if may.readonly() == on {
        return Ok(false);
    }
    may.set_readonly(on);
    fs::set_permissions(file(path), may).map_err(|e| why(number(&e)))?;
    Ok(true)
}

/// Says whether anything changed.
fn hide(path: &[u16], on: bool) -> Result<bool, Why> {
    const HIDDEN: u32 = 2;
    let now = fs::symlink_metadata(file(path)).map_err(|e| why(number(&e)))?.file_attributes();
    if (now & HIDDEN != 0) == on {
        return Ok(false);
    }
    win::set_attributes(&long(path), if on { now | HIDDEN } else { now & !HIDDEN }).map_err(why)?;
    Ok(true)
}

/// No photo is as big as this.
const BIGGEST_PHOTO: u64 = 1 << 30;

/// Writes a whole file next to this one, under a name that says it is not finished, and reads it again to be sure.
fn put_beside(path: &Path, bytes: &[u8], date: std::time::SystemTime) -> Result<Path, Why> {
    put_at(half_name(&parent(path).ok_or(Why::Drive)?.to_vec(), name_of(path)), bytes, date)
}

fn put_at(half: Path, bytes: &[u8], date: std::time::SystemTime) -> Result<Path, Why> {
    let wrong = |e: std::io::Error| why(number(&e));
    let mut to = fs::File::options().write(true).create_new(true).open(file(&half)).map_err(wrong)?;
    let written = to.write_all(bytes).and_then(|()| to.sync_all()).and_then(|()| to.set_modified(date)).and_then(|()| fs::read(file(&half)));
    drop(to);
    match written {
        Ok(there) if there == bytes => Ok(half),
        other => {
            let _ = fs::remove_file(file(&half));
            Err(other.map_or_else(wrong, |_| Why::Changed))
        }
    }
}

/// Only this part of a photo, as a new one next to it or in its place.
fn cut_photo(path: &Path, part: Cut, over: bool, rules: &Rules, progress: &Progress, done: &mut Done) -> Result<(), Why> {
    let wrong = |e: std::io::Error| why(number(&e));
    if over {
        rules.allow(path)?;
    }
    let about = fs::symlink_metadata(file(path)).map_err(wrong)?;
    if !about.is_file() || about.file_size() > BIGGEST_PHOTO {
        return Err(Why::CannotTurn);
    }
    let new = photos::cut(&fs::read(file(path)).map_err(wrong)?, part).ok_or(Why::CannotTurn)?;
    // The date of the photo stays, so that it is where it was between the others.
    let half = put_beside(path, &new, about.modified().map_err(wrong)? + Duration::from_secs(2))?;
    let result = if over {
        let now = fs::symlink_metadata(file(path)).map_err(wrong);
        if now.is_ok_and(|now| (now.file_size(), now.last_write_time()) == (about.file_size(), about.last_write_time())) {
            replace(&Taken { now: half.clone(), wanted: path.clone() }, rules, progress, done).map(|()| {
                // Nobody ever saw the other name. Undoing puts the new one in the bin, and the old one back.
                if let Some(Step::Moved { to, .. }) = done.steps.pop() {
                    done.steps.push(Step::Copied { to });
                }
            })
        } else {
            Err(Why::Changed)
        }
    } else {
        let name = name_of(path);
        let end = names::ending_at(name, false);
        let name = [&name[..end], &" cropped".encode_utf16().collect::<Vec<_>>(), &name[end..]].concat();
        with_free_name(parent(path).unwrap_or_default(), &name, false, |to| win::rename(&long(&half), &long(to))).map(|(to, _)| done.steps.push(Step::Copied { to }))
    };
    if result.is_err() {
        let _ = fs::remove_file(file(&half));
    }
    result
}

/// Turns or flips one photo. Its dots stay just as they are.
fn turn(path: &Path, way: Way) -> Result<(), Why> {
    let at = file(path);
    let wrong = |e: std::io::Error| why(number(&e));
    let about = fs::symlink_metadata(&at).map_err(wrong)?;
    if !about.is_file() || about.file_size() > BIGGEST_PHOTO {
        return Err(Why::CannotTurn);
    }
    let before = fs::read(&at).map_err(wrong)?;
    let turned = photos::turned(&before, way).ok_or(Why::CannotTurn)?;
    // For many photos this is the only date they have, so it stays. Only by two seconds is it another one, which is what
    // every app looks at to see that something changed.
    let date = about.modified().map_err(wrong)? + Duration::from_secs(2);
    match turned {
        photos::Turned::Note { at: place, was, now, .. } => {
            let mut photo = fs::File::options().read(true).write(true).open(&at).map_err(wrong)?;
            let mut there = [0; 2];
            photo.seek(SeekFrom::Start(place as u64)).and_then(|_| photo.read_exact(&mut there)).map_err(wrong)?;
            if there != was {
                return Err(Why::Changed);
            }
            photo.seek(SeekFrom::Start(place as u64)).and_then(|_| photo.write_all(&now)).and_then(|()| photo.sync_all()).map_err(wrong)?;
            let _ = photo.set_modified(date);
        }
        photos::Turned::Whole(new) => {
            // Whole and safe next to the old one first. Then the two change places in one step.
            let half = put_beside(path, &new, date)?;
            let result = fs::symlink_metadata(&at).map_err(wrong).and_then(|now| {
                if (now.file_size(), now.last_write_time()) != (about.file_size(), about.last_write_time()) {
                    return Err(Why::Changed);
                }
                patiently(|| win::take_over(&long(path), &long(&half))).map_err(why)
            });
            if let Err(why) = result {
                // If Windows had taken the old one away already, the new one is all there is.
                if fs::symlink_metadata(&at).is_ok() {
                    let _ = fs::remove_file(file(&half));
                } else {
                    let _ = win::rename(&long(&half), &long(path));
                }
                return Err(why);
            }
        }
    }
    Ok(())
}

/// "Trip" for three photos makes Trip 1.jpg, Trip 2.jpg and Trip 3.jpg.
fn rename_many(what: &[Path], name: &[u16], rules: &Rules, done: &mut Done) {
    let mut left: Vec<(Path, Path, bool)> = Vec::new();
    for (n, path) in what.iter().enumerate() {
        let checked = rules.allow(path).and_then(|()| {
            let folder = fs::symlink_metadata(file(path)).map_err(|e| why(number(&e)))?.is_dir();
            let old = name_of(path);
            let new = [name, &format!(" {}", n + 1).encode_utf16().collect::<Vec<_>>(), &old[names::ending_at(old, folder)..]].concat();
            if names::trouble_with_name(&new).is_some() { Err(Why::BadName) } else { Ok((new, folder)) }
        });
        match checked {
            Ok((new, folder)) => left.push((path.clone(), join(parent(path).unwrap_or_default(), &new), folder)),
            Err(why) => done.troubles.push(Trouble { path: path.clone(), why }),
        }
    }
    left.retain(|l| l.0 != l.1);
    while !left.is_empty() {
        let before = left.len();
        let mut waiting = Vec::new();
        for i in 0..left.len() {
            let (from, to, folder) = &left[i];
            // One that is still to be renamed may have the name now. Then that one goes first.
            let blocked = |other: &(Path, Path, bool)| win::same(&other.0, to);
            if waiting.iter().any(blocked) || left[i + 1..].iter().any(blocked) {
                waiting.push(left[i].clone());
                continue;
            }
            match with_free_name(parent(to).unwrap_or_default(), name_of(to), *folder, |to| win::rename(&long(from), &long(to))) {
                Ok((to, numbered)) => {
                    done.numbered += numbered as usize;
                    done.steps.push(Step::Moved { from: from.clone(), to });
                }
                Err(why) => done.troubles.push(Trouble { path: from.clone(), why }),
            }
        }
        // They wait for each other in a ring, so one of them steps aside.
        if waiting.len() == before {
            let (from, _, folder) = &waiting[0];
            match with_free_name(parent(from).unwrap_or_default(), &names::unfinished(name_of(from), 1), *folder, |to| win::rename(&long(from), &long(to))) {
                Ok((to, _)) => {
                    done.steps.push(Step::Moved { from: from.clone(), to: to.clone() });
                    waiting[0].0 = to;
                }
                Err(why) => {
                    done.troubles.push(Trouble { path: from.clone(), why });
                    waiting.remove(0);
                }
            }
        }
        left = waiting;
    }
}

fn replace(t: &Taken, rules: &Rules, progress: &Progress, done: &mut Done) -> Result<(), Why> {
    fs::symlink_metadata(file(&t.now)).map_err(|e| why(number(&e)))?;
    let mut old = Done::default();
    delete(std::slice::from_ref(&t.wanted), rules, progress, &mut old);
    if let Some(trouble) = old.troubles.first().filter(|t| t.why != Why::NotHere) {
        return Err(trouble.why);
    }
    if old.stopped {
        return Err(Why::Stopped);
    }
    match patiently(|| win::rename(&long(&t.now), &long(&t.wanted))) {
        Ok(()) => {
            done.steps.append(&mut old.steps);
            done.steps.push(Step::Moved { from: t.now.clone(), to: t.wanted.clone() });
            Ok(())
        }
        Err(error) => {
            // Then the old one comes back, and all is as it was.
            let mut back = Done::default();
            undo(&old.steps, rules, &Progress::default(), &mut back);
            if !back.left.is_empty() || !back.troubles.is_empty() {
                done.steps.append(&mut old.steps);
            }
            Err(why(error))
        }
    }
}

/// Whether what is deleted there can be brought back.
pub fn has_bin(path: &[u16]) -> bool {
    win::bin_room(&long(path)).is_some_and(|room| room > 0)
}

fn still(at: &Path, had: Had) -> bool {
    match (fs::symlink_metadata(file(at)), had) {
        (Err(e), Had::Nothing) => matches!(why(number(&e)), Why::NotHere),
        (Ok(m), Had::Folder(_)) => m.is_dir(),
        (Ok(m), Had::File(size, time)) => m.is_file() && (m.file_size(), m.last_write_time()) == (size, time),
        _ => false,
    }
}

/// What is deleted for good must hold just what it held when the person said yes.
fn still_all(at: &Path, had: Had) -> bool {
    match had {
        Had::Folder(size) => list(at, &Progress::default()).is_ok_and(|things| things.iter().map(|t| t.size).sum::<u64>() == size),
        _ => still(at, had),
    }
}

fn make_same(take: &[Pair], away: &[(Path, Had)], for_good: &[Path], rules: &Rules, progress: &Progress, done: &mut Done) {
    progress.total.store(take.iter().map(|p| p.size).sum(), Relaxed);
    progress.all.store(take.len() as u64, Relaxed);
    let folder_of = |p: &Pair| parent(&p.to).unwrap_or_default().to_vec();
    // All that goes into the same folder goes together.
    for group in take.chunk_by(|a, b| folder_of(a) == folder_of(b)) {
        if progress.stop.load(Relaxed) {
            break;
        }
        let into = folder_of(&group[0]);
        let gone_for_good = for_good.iter().any(|f| is_in(&into, f));
        let mut good: Vec<&Pair> = Vec::new();
        for pair in group {
            let fine = match rules.allow(&pair.to) {
                Err(why) => Err(why),
                Ok(()) if !win::same(name_of(&pair.from), name_of(&pair.to)) => Err(Why::BadName),
                Ok(()) if !still(&pair.to, pair.had) || gone_for_good && !still_all(&pair.to, pair.had) => Err(Why::Changed),
                Ok(()) => Ok(()),
            };
            match fine {
                Ok(()) => good.push(pair),
                Err(why) => done.troubles.push(Trouble { path: pair.to.clone(), why }),
            }
        }
        // The new ones come first, next to the old ones and with a number, so at no time is there none of them.
        let what: Vec<Path> = good.iter().map(|p| p.from.clone()).collect();
        let mut copied = Done::default();
        place_all(&what, &into, false, rules, progress, &mut copied);
        done.stopped |= copied.stopped;
        done.troubles.append(&mut copied.troubles);
        // Someone took a name just now, so nobody has decided about that one.
        let (taken, late): (Vec<Taken>, Vec<Taken>) = copied.taken.drain(..).partition(|t| good.iter().any(|p| p.had != Had::Nothing && win::same(&p.to, &t.wanted) && still(&p.to, p.had)));
        let ours = |at: &Path| {
            let _ = remove_tree(at);
        };
        for t in late {
            ours(&t.now);
            copied.steps.retain(|s| !matches!(s, Step::Copied { to } if *to == t.now));
            done.troubles.push(Trouble { path: t.wanted, why: Why::Changed });
        }
        done.steps.append(&mut copied.steps);
        let mut old = Done::default();
        if !gone_for_good && !taken.is_empty() {
            // What is still to be done here is short, and half of it would be worse than all of it.
            delete(&taken.iter().map(|t| t.wanted.clone()).collect::<Vec<_>>(), rules, &Progress::default(), &mut old);
        }
        for t in taken {
            let binned = old.steps.iter().position(|s| matches!(s, Step::Binned { from, .. } if *from == t.wanted)).map(|n| old.steps.remove(n));
            let result = if gone_for_good {
                // The old one steps aside, and only goes when the new one has its place.
                let aside = half_name(&into, name_of(&t.wanted));
                patiently(|| win::rename(&long(&t.wanted), &long(&aside))).map_err(why).and_then(|()| {
                    patiently(|| win::rename(&long(&t.now), &long(&t.wanted))).map_err(|e| {
                        let _ = patiently(|| win::rename(&long(&aside), &long(&t.wanted)));
                        why(e)
                    })?;
                    let _ = remove_tree(&aside);
                    Ok(())
                })
            } else if let Some(step) = binned {
                match patiently(|| win::rename(&long(&t.now), &long(&t.wanted))) {
                    Ok(()) => {
                        done.steps.push(step);
                        Ok(())
                    }
                    Err(error) => {
                        let mut back = Done::default();
                        undo(std::slice::from_ref(&step), rules, &Progress::default(), &mut back);
                        if !back.left.is_empty() || !back.troubles.is_empty() {
                            done.steps.push(step);
                        }
                        Err(why(error))
                    }
                }
            } else {
                Err(old.troubles.iter().find(|o| o.path == t.wanted).map_or(Why::InUse, |o| o.why))
            };
            match result {
                Ok(()) if gone_for_good => {
                    done.steps.retain(|s| !matches!(s, Step::Copied { to } if *to == t.now));
                    done.replaced.push(t.wanted);
                }
                Ok(()) => done.steps.push(Step::Moved { from: t.now, to: t.wanted }),
                Err(why) => {
                    ours(&t.now);
                    done.steps.retain(|s| !matches!(s, Step::Copied { to } if *to == t.now));
                    done.troubles.push(Trouble { path: t.wanted, why });
                }
            }
        }
    }
    // If something was not copied, then nothing goes either: it may be the only one there is.
    if progress.stop.load(Relaxed) || !done.troubles.is_empty() {
        done.stopped |= progress.stop.load(Relaxed);
        return;
    }
    let (mut to_bin, mut gone) = (Vec::new(), Vec::new());
    for (path, had) in away {
        let bin = !for_good.iter().any(|f| is_in(path, f));
        if *had == Had::Nothing || !still(path, *had) || !bin && !still_all(path, *had) {
            done.troubles.push(Trouble { path: path.clone(), why: Why::Changed });
        } else if bin {
            to_bin.push(path.clone());
        } else {
            gone.push(path.clone());
        }
    }
    if !to_bin.is_empty() {
        delete(&to_bin, rules, progress, done);
    }
    for path in gone {
        if progress.stop.load(Relaxed) {
            done.stopped = true;
            break;
        }
        match rules.allow(&path).and_then(|()| remove_tree(&path)) {
            Ok(()) => done.count += 1,
            Err(why) => done.troubles.push(Trouble { path, why }),
        }
    }
}

/// Phones can only be read through the shell, which asks nobody and replaces what it likes. So it copies into a new
/// folder of ours, and from there the things get their names by our own rules.
fn fetch(what: &[(Path, Vec<u16>)], into: &Path, progress: &Progress, done: &mut Done) {
    let own = match with_free_name(into, &names::unfinished(&"From phone".encode_utf16().collect::<Vec<_>>(), 1), true, |to| fs::create_dir(file(to)).map_err(|e| number(&e))) {
        Ok((own, _)) => own,
        Err(why) => return done.troubles.push(Trouble { path: into.clone(), why }),
    };
    for (real, name) in what {
        if progress.stop.load(Relaxed) {
            done.stopped = true;
            break;
        }
        // One folder for each, so what comes in it is that thing, whatever the phone calls it.
        let result = with_free_name(&own, &[49], true, |to| fs::create_dir(file(to)).map_err(|e| number(&e))).and_then(|(place, _)| {
            win::shell_copy(std::slice::from_ref(real), &place, &progress.stop).pop().unwrap_or(Err(0)).map_err(why)?;
            let come = fs::read_dir(file(&place)).ok().and_then(|mut all| all.next()?.ok()).ok_or(Why::NotHere)?;
            let folder = come.file_type().is_ok_and(|t| t.is_dir());
            let at = join(&place, &wide_of(&come.file_name()));
            let name = if names::trouble_with_name(name).is_some() { name_of(&at).to_vec() } else { name.clone() };
            let (to, numbered) = with_free_name(into, &name, folder, |to| patiently(|| win::rename(&long(&at), &long(to))))?;
            Ok((to, numbered, name))
        });
        match result {
            Ok((to, numbered, name)) => {
                done.note(numbered, &to, join(into, &name));
                done.steps.push(Step::Copied { to });
            }
            Err(Why::Stopped) if progress.stop.load(Relaxed) => done.stopped = true,
            Err(why) => done.troubles.push(Trouble { path: join(into, name), why }),
        }
    }
    let _ = remove_tree(&own);
}

fn give_name(what: &Path, name: &[u16], rules: &Rules, done: &mut Done) -> Result<(), Why> {
    rules.allow(what)?;
    if names::trouble_with_name(name).is_some() {
        return Err(Why::BadName);
    }
    let to = join(parent(what).ok_or(Why::Drive)?, name);
    if to != *what {
        win::rename(&long(what), &long(&to)).map_err(why)?;
        done.steps.push(Step::Moved { from: what.clone(), to });
    }
    Ok(())
}

fn new_folder(into: &[u16], name: &[u16]) -> Result<(Path, bool), Why> {
    if names::trouble_with_name(name).is_some() {
        return Err(Why::BadName);
    }
    with_free_name(into, name, true, |to| fs::create_dir(file(to)).map_err(|e| number(&e))).map_err(|w| if w == Why::NotHere { Why::NoPlace } else { w })
}

/// Makes a folder and moves things into it. If none of them can go, there is no folder either.
fn gather(what: &[Path], into: &Path, name: &[u16], rules: &Rules, progress: &Progress, done: &mut Done) {
    let (at, _) = match new_folder(into, name) {
        Ok(made) => made,
        Err(why) => return done.troubles.push(Trouble { path: into.clone(), why }),
    };
    place_all(what, &at, true, rules, progress, done);
    // Windows itself only takes away a folder that is empty.
    if done.steps.is_empty() && fs::remove_dir(file(&at)).is_ok() {
        return;
    }
    done.steps.insert(0, Step::Made { at });
}

/// Puts each group into the folder with this name. A folder that is made for nothing goes again.
/// If nobody pressed for it, what is open waits, and nobody is bothered with what did not work.
fn sort(into: &Path, what: &[(Vec<u16>, Vec<Path>)], by_itself: bool, rules: &Rules, progress: &Progress, done: &mut Done) {
    for (name, paths) in what {
        if progress.stop.load(Relaxed) {
            break;
        }
        let paths: Vec<Path> = paths.iter().filter(|p| !by_itself || is_free(p)).cloned().collect();
        if paths.is_empty() {
            continue;
        }
        let at = join(into, name);
        let made = match fs::metadata(file(&at)) {
            Ok(m) if m.is_dir() => false,
            Ok(_) => {
                done.troubles.push(Trouble { path: at, why: Why::Taken });
                continue;
            }
            Err(_) => match new_folder(into, name) {
                Ok(_) => true,
                Err(why) => {
                    done.troubles.push(Trouble { path: at, why });
                    continue;
                }
            },
        };
        let before = done.steps.len();
        if made {
            done.steps.push(Step::Made { at: at.clone() });
        }
        place_all(&paths, &at, true, rules, progress, done);
        if made && done.steps.len() == before + 1 && fs::remove_dir(file(&at)).is_ok() {
            done.steps.pop();
        }
    }
    done.stopped = progress.stop.load(Relaxed);
    if by_itself {
        done.troubles.clear();
    }
}

/// Whether nobody has it open right now, such as a browser that is still loading it.
fn is_free(path: &Path) -> bool {
    fs::File::options().read(true).share_mode(0).open(file(path)).is_ok()
}

/// So many are made at the same time. Each may need a lot of memory.
const MAKERS: usize = 3;

/// Makes new files. Each is whole and checked before it gets its name.
fn make(what: &[New], folder: Option<&(Path, Vec<u16>)>, by: &Maker, progress: &Progress, done: &mut Done) {
    let own = match folder.map(|(into, name)| new_folder(into, name).map(|m| m.0).map_err(|why| (into, why))) {
        None => None,
        Some(Ok(at)) => Some(at),
        Some(Err((into, why))) => return done.troubles.push(Trouble { path: into.clone(), why }),
    };
    progress.all.store(what.len() as u64, Relaxed);
    let next = AtomicUsize::new(0);
    let results: Mutex<Vec<(usize, Result<Path, Why>)>> = Mutex::default();
    let help = || {
        while progress.goes_on() {
            let n = next.fetch_add(1, Relaxed);
            let Some(one) = what.get(n) else { break };
            progress.begin(&one.from);
            let date = || fs::metadata(file(&one.from)).ok().filter(|_| one.dated).and_then(|m| m.modified().ok()).unwrap_or_else(std::time::SystemTime::now);
            let into = own.as_ref().unwrap_or(&one.into);
            let made = match by {
                Maker::Bytes(by) => by(n, progress).and_then(|bytes| if progress.stop.load(Relaxed) { Err(Why::Stopped) } else { put_beside(&join(into, &one.name), &bytes, date()) }),
                Maker::File(by) => {
                    // Two of them can have the same name, and are made at the same time. So each has a number of its own.
                    let half = (n as u32 + 1..).map(|n| join(into, &names::unfinished(&one.name, n))).find(|half| fs::symlink_metadata(file(half)).is_err());
                    let half = half.unwrap_or_else(|| half_name(into, &one.name));
                    let made = by(n, &half, progress).and_then(|bytes| match bytes {
                        _ if progress.stop.load(Relaxed) => Err(Why::Stopped),
                        Some(bytes) => put_at(half.clone(), &bytes, date()),
                        None => fs::File::options().write(true).open(file(&half)).and_then(|f| f.sync_all().and_then(|()| f.set_modified(date()))).map_err(|e| why(number(&e))).map(|()| half.clone()),
                    });
                    if made.is_err() {
                        let _ = patiently(|| fs::remove_file(file(&half)).map_err(|e| number(&e)));
                    }
                    made
                }
            };
            results.lock().unwrap().push((n, made));
            progress.files.fetch_add(1, Relaxed);
        }
    };
    let helpers = MAKERS.min(what.len()).min(std::thread::available_parallelism().map_or(1, |n| n.get().div_ceil(2)));
    if helpers > 1 {
        std::thread::scope(|s| (0..helpers).for_each(|_| drop(s.spawn(help))));
    } else {
        help();
    }
    // They get their names in the order in which they were asked for, or the numbers would be mixed up.
    let mut results = results.into_inner().unwrap();
    results.sort_by_key(|r| r.0);
    if let Some(at) = &own {
        done.steps.push(Step::Made { at: at.clone() });
    }
    for (n, made) in results {
        let one = &what[n];
        let named = made.and_then(|half| {
            let into = own.as_ref().unwrap_or(&one.into);
            let named = if names::trouble_with_name(&one.name).is_some() { Err(Why::BadName) } else { with_free_name(into, &one.name, false, |to| win::rename(&long(&half), &long(to))) };
            if named.is_err() {
                let _ = fs::remove_file(file(&half));
            }
            named
        });
        match named {
            Ok((to, numbered)) => {
                done.numbered += numbered as usize;
                done.steps.push(Step::Copied { to });
            }
            Err(Why::Stopped) => {}
            Err(why) => done.troubles.push(Trouble { path: one.from.clone(), why }),
        }
    }
    done.stopped = progress.stop.load(Relaxed);
    if let Some(at) = own
        && done.steps.len() == 1
        && fs::remove_dir(file(&at)).is_ok()
    {
        done.steps.clear();
    }
}

/// "plan.lnk" for "plan.txt". It leads to the thing, which stays where it is.
fn shortcut(path: &Path, into: &Path) -> Result<(Path, bool), Why> {
    let folder = fs::symlink_metadata(file(path)).map_err(|e| why(number(&e)))?.is_dir();
    if !fs::metadata(file(into)).is_ok_and(|m| m.is_dir()) {
        return Err(Why::NoPlace);
    }
    let old = name_of(path);
    // A drive is called C:, and no name can have that.
    let stem: Vec<u16> = if parent(path).is_none() { [&"Drive ".encode_utf16().collect::<Vec<_>>()[..], &path[..1]].concat() } else { old[..names::ending_at(old, folder)].to_vec() };
    let name = [&stem[..], &".lnk".encode_utf16().collect::<Vec<_>>()].concat();
    // Windows would write over whatever has the name. So it writes under one that is free, and the real name comes after.
    let half = half_name(into, &name);
    let made = win::make_shortcut(path, if folder { None } else { parent(path) }, &half).map_err(why);
    let named = made.and_then(|()| with_free_name(into, &name, false, |to| patiently(|| win::rename(&long(&half), &long(to)))));
    if named.is_err() {
        let _ = fs::remove_file(file(&half));
    }
    named
}

/// Tries the name, then the name with 2, 3 and so on behind it, until one is free.
/// It never asks first whether a name is free: between asking and doing, someone else could take it.
fn with_free_name(into: &[u16], name: &[u16], folder: bool, mut put: impl FnMut(&Path) -> Result<(), u32>) -> Result<(Path, bool), Why> {
    let mut n = 1;
    loop {
        let to = join(into, &numbered(name, folder, n));
        match put(&to) {
            Ok(()) => return Ok((to, n > 1)),
            Err(80 | 183) if n < 100_000 => n += 1,
            // A folder may not be made or put where one is that we may not look into. Windows then says "not allowed".
            Err(5) if n < 100_000 && fs::symlink_metadata(file(&to)).is_ok() => n += 1,
            Err(error) => return Err(why(error)),
        }
    }
}

fn place_all(what: &[Path], into: &Path, moving: bool, rules: &Rules, progress: &Progress, done: &mut Done) {
    let blame_all = |done: &mut Done, why: Why| done.troubles.extend(what.iter().map(|p| Trouble { path: p.clone(), why }));
    match fs::metadata(file(into)) {
        Ok(m) if m.is_dir() => {}
        _ => return blame_all(done, Why::NoPlace),
    }
    // Where it really is, also when the way there goes through a link.
    let real_into = leads_to(&long(into)).unwrap_or_else(|| into.clone());

    // First everything that is a single step. What has to be copied is measured before the first byte is written.
    let mut far: Vec<(&Path, Vec<Thing>)> = Vec::new();
    // Things picked together are nearly always in the same folder, and where that really is only has to be asked once.
    let mut ups: (&[u16], Path) = (&[], Path::new());
    for path in what {
        if progress.stop.load(Relaxed) {
            break;
        }
        if let Some(up) = parent(path).filter(|&up| up != ups.0) {
            ups = (up, leads_to(&long(up)).unwrap_or_else(|| up.to_vec()));
        }
        let checked = check(path, &ups.1, &real_into, moving, rules).and_then(|folder| {
            if moving && !rules.far {
                match with_free_name(into, name_of(path), folder, |to| win::rename(&long(path), &long(to))) {
                    Ok((to, numbered)) => {
                        done.note(numbered, &to, join(into, name_of(path)));
                        done.steps.push(Step::Moved { from: path.clone(), to });
                        return Ok(None);
                    }
                    Err(Why::Other(17)) => {} // another drive
                    Err(why) => return Err(why),
                }
            }
            list(path, progress).map(Some)
        });
        match checked {
            Ok(None) => {}
            Ok(Some(things)) => far.push((path, things)),
            Err(Why::Stopped) => {}
            Err(why) => done.troubles.push(Trouble { path: path.clone(), why }),
        }
    }
    let total: u64 = far.iter().flat_map(|f| &f.1).map(|t| t.size).sum();
    // Who has many groups to copy has said how much it is in all.
    let _ = progress.total.compare_exchange(0, total, Relaxed, Relaxed);
    let _ = progress.all.compare_exchange(0, far.iter().map(|f| files_in(&f.1)).sum(), Relaxed, Relaxed);
    if let Some(free) = win::room(&long(into)).filter(|&free| free < total) {
        done.troubles.extend(far.iter().map(|f| Trouble { path: f.0.clone(), why: Why::NoRoom(total, free) }));
        return;
    }
    // Files picked one by one go together, a few at a time. A folder goes alone, because its files go together already.
    let alone = |f: &(&Path, Vec<Thing>)| matches!(f.1[0].kind, Kind::Folder | Kind::FolderLink);
    let mut from = 0;
    while from < far.len() && progress.goes_on() {
        let mut to = from + 1;
        // Of two with the same name, the first one has to be done before the second one gets its number.
        while !alone(&far[from]) && to < far.len() && to - from < TOGETHER && !alone(&far[to]) && !far[from..to].iter().any(|f| win::same(name_of(f.0), name_of(far[to].0))) {
            to += 1;
        }
        carry_over(&far[from..to], into, moving, progress, done);
        from = to;
    }
    done.stopped = progress.stop.load(Relaxed) && done.steps.len() + done.troubles.len() < what.len();
}

/// Whether a thing may go there at all. Says whether it is a folder.
/// `real_up` is where the folder it is in really is.
fn check(path: &Path, real_up: &Path, real_into: &Path, moving: bool, rules: &Rules) -> Result<bool, Why> {
    let about = fs::symlink_metadata(file(path)).map_err(|e| why(number(&e)))?;
    parent(path).ok_or(Why::Drive)?;
    if moving {
        rules.allow(path)?;
    }
    if moving && win::same(real_up, real_into) {
        return Err(Why::AlreadyThere);
    }
    // A link may go into what it leads to: only the link moves.
    if about.is_dir() && is_in(real_into, &join(real_up, name_of(path))) {
        return Err(Why::InsideItself);
    }
    Ok(about.is_dir())
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Folder,
    File,
    FolderLink,
    FileLink,
}

/// One thing in what is to be copied. A folder always comes before what is in it.
struct Thing {
    /// From the thing that was picked. Empty for that thing itself.
    way: Path,
    kind: Kind,
    size: u64,
    attributes: u32,
}

fn kind(of: fs::FileType) -> Kind {
    match () {
        _ if of.is_symlink_dir() => Kind::FolderLink,
        _ if of.is_symlink() => Kind::FileLink,
        _ if of.is_dir() => Kind::Folder,
        _ => Kind::File,
    }
}

/// Everything in a folder, written down before anything is made, so that a copy never finds itself.
fn files_in<'a>(things: impl IntoIterator<Item = &'a Thing>) -> u64 {
    things.into_iter().filter(|t| matches!(t.kind, Kind::File | Kind::FileLink)).count() as u64
}

fn list(path: &Path, progress: &Progress) -> Result<Vec<Thing>, Why> {
    let thing = |way: Path, about: &fs::Metadata| {
        let kind = kind(about.file_type());
        Thing { way, kind, size: if kind == Kind::File { about.file_size() } else { 0 }, attributes: about.file_attributes() }
    };
    let about = fs::symlink_metadata(file(path)).map_err(|e| why(number(&e)))?;
    let mut things = vec![thing(Path::new(), &about)];
    let mut at = 0;
    while at < things.len() {
        if progress.stop.load(Relaxed) {
            return Err(Why::Stopped);
        }
        if things[at].kind == Kind::Folder {
            let way = things[at].way.clone();
            // If one folder in it cannot be read, the copy would not be whole. Then there is none.
            let inside = fs::read_dir(file(&beside(path, &way))).map_err(|e| {
                progress.stuck_at(path, beside(path, &way));
                why(number(&e))
            })?;
            for found in inside {
                let found = found.map_err(|e| why(number(&e)))?;
                let about = found.metadata().map_err(|e| why(number(&e)))?;
                let name = wide_of(&found.file_name());
                things.push(thing(if way.is_empty() { name } else { join(&way, &name) }, &about));
                progress.found.fetch_add(1, Relaxed);
            }
        }
        at += 1;
    }
    Ok(things)
}

fn beside(path: &[u16], way: &[u16]) -> Path {
    if way.is_empty() { path.to_vec() } else { join(path, way) }
}

/// What a file was like when it was copied. If it is still like that, the copy is right.
type Seen = (u64, u64);

fn seen(path: &[u16]) -> Result<(Seen, u64), Why> {
    let about = fs::symlink_metadata(file(path)).map_err(|e| why(number(&e)))?;
    Ok(((about.file_size(), about.last_write_time()), about.creation_time()))
}

/// Copies picked things, gives them their names, and takes the old ones away if it is a move.
/// It is one folder, or some files that all have different names.
fn carry_over(picked: &[(&Path, Vec<Thing>)], into: &Path, moving: bool, progress: &Progress, done: &mut Done) {
    let halves: Vec<Path> = picked.iter().map(|(path, _)| half_name(into, name_of(path))).collect();
    let results: Vec<Mutex<Option<Result<Placed, Why>>>> = picked.iter().map(|_| Mutex::new(None)).collect();
    let named = Mutex::new(Vec::new());
    let one = |i: usize| {
        let (path, things) = &picked[i];
        let result = give_place(path, things, &halves[i], copy_all(path, things, &halves[i], moving, progress), into);
        if result.is_ok() {
            named.lock().unwrap().push(i);
        }
        *results[i].lock().unwrap() = Some(result);
        !progress.stop.load(Relaxed)
    };
    side_by_side((0..picked.len()).map(|i| (i, picked[i].1[0].size)), one);

    // Told in the order they were picked, whichever was ready first. Without a result it was never begun.
    let results: Vec<_> = results.into_iter().map(|r| r.into_inner().unwrap()).collect();
    for ((path, _), result) in picked.iter().zip(&results) {
        match result {
            Some(Ok(Placed { to, numbered, .. })) => {
                // A second copy next to the first is meant to have a number.
                if parent(path).is_some_and(|up| win::same(up, into.strip_suffix(&[SLASH]).unwrap_or(into))) {
                    done.numbered += *numbered as usize;
                } else {
                    done.note(*numbered, to, join(into, name_of(path)));
                }
                if !moving {
                    done.came.push((path.to_vec(), to.clone()));
                }
                done.steps.push(if moving { Step::Moved { from: path.to_vec(), to: to.clone() } } else { Step::Copied { to: to.clone() } });
            }
            Some(Err(Why::Stopped)) | None => {}
            Some(Err(why)) => done.troubles.push(Trouble { path: path.to_vec(), why: *why }),
        }
    }
    if !moving {
        return;
    }
    // A full wait for the drive counts for everything before it, names too. The one that got its name last must be waited
    // for, and with several helpers it can be any of the last few. Only then may the old ones go.
    let one_in = |i: usize| match (&results[i], picked[i].1.iter().find(|t| t.kind == Kind::File)) {
        (Some(Ok(placed)), Some(thing)) => Some(beside(&placed.to, &thing.way)),
        _ => None,
    };
    let named = named.into_inner().unwrap();
    let safe = named.iter().filter_map(|&i| one_in(i)).rev().take(HELPERS).all(|last| put_down(&last, true).is_ok());
    for ((path, things), result) in picked.iter().zip(&results) {
        if let Some(Ok(placed)) = result
            && (!safe || remove_copied(path, things, &placed.copied).is_err())
        {
            done.troubles.push(Trouble { path: path.to_vec(), why: Why::OldOneStays });
        }
    }
}

/// A copy that has its real name.
struct Placed {
    to: Path,
    /// The name was taken, so it got a number.
    numbered: bool,
    copied: Vec<Option<Seen>>,
}

/// How many files picked one by one are under way before they get their names.
const TOGETHER: usize = 64;
/// From here on a file goes alone: a disk that turns would only run to and fro between two of them.
const BIG: u64 = 32 << 20;

/// Does something for each of these files, by number and size. The small ones go several at a time, as they mostly wait
/// for the drive, and it can do more than one thing at once. Ends early when one of them says false.
fn side_by_side(files: impl Iterator<Item = (usize, u64)>, one: impl Fn(usize) -> bool + Sync) {
    let (big, small): (Vec<_>, Vec<_>) = files.partition(|f| f.1 >= BIG);
    let helpers = HELPERS.min(small.len() + !big.is_empty() as usize);
    let [big, small] = [big, small].map(|files| Mutex::new(files.into_iter().map(|f| f.0).collect::<VecDeque<usize>>()));
    let over = AtomicBool::new(false);
    let help = |first: bool| {
        while !over.load(Relaxed) {
            let next = if first { big.lock().unwrap().pop_front() } else { None };
            let Some(i) = next.or_else(|| small.lock().unwrap().pop_front()) else { break };
            if !one(i) {
                over.store(true, Relaxed);
            }
        }
    };
    if helpers > 1 {
        std::thread::scope(|s| (0..helpers).for_each(|n| drop(s.spawn(move || help(n == 0)))));
    } else {
        help(true);
    }
}

/// Until a copy is whole, its name says that it is not. If the power fails now, nobody takes it for the real thing.
fn half_name(into: &Path, name: &[u16]) -> Path {
    let mut n = 0;
    loop {
        n += 1;
        let half = join(into, &names::unfinished(name, n));
        if fs::symlink_metadata(file(&half)).is_err() {
            return half;
        }
    }
}

/// Gives a finished copy its real name. An unfinished one is taken away again.
fn give_place(path: &Path, things: &[Thing], half: &Path, result: Result<Vec<Option<Seen>>, Made>, into: &Path) -> Result<Placed, Why> {
    let folder = matches!(things[0].kind, Kind::Folder | Kind::FolderLink);
    let name = name_of(path);
    let result = result.and_then(|copied| {
        let (to, numbered) = with_free_name(into, name, folder, |to| patiently(|| win::rename(&long(half), &long(to))))?;
        Ok(Placed { to, numbered, copied })
    });
    result.map_err(|Made { why, ours }| {
        // Only what we made ourselves is taken away again. The original was never touched.
        if ours {
            let _ = remove_tree(half);
        }
        // A drive that was pulled out. Nobody should think that it is the original that is gone.
        let gone = why != Why::Stopped && !fs::metadata(file(into)).is_ok_and(|m| m.is_dir());
        if gone { Why::NoPlace } else { why }
    })
}

/// Why making a copy failed, and whether something of ours is there now.
struct Made {
    why: Why,
    ours: bool,
}
impl From<Why> for Made {
    fn from(why: Why) -> Made {
        Made { why, ours: true }
    }
}

/// Other programs look at new files for a moment, and Windows then refuses to rename them.
fn patiently(once: impl FnMut() -> Result<(), u32>) -> Result<(), u32> {
    // Six seconds in all.
    patiently_for(&mut 6000, once)
}

/// The number Windows refuses with, while somebody has to wait for it longer than they would not notice.
static HELD: AtomicU32 = AtomicU32::new(0);

/// Why the thing that is being worked on does not let go right now, although it is still being tried.
pub fn held() -> Option<Why> {
    Some(HELD.load(Relaxed)).filter(|&e| e != 0).map(why)
}

/// Waits for so many thousandths of a second at most, and takes off what it used.
fn patiently_for(left: &mut u64, mut once: impl FnMut() -> Result<(), u32>) -> Result<(), u32> {
    let (mut waited, mut wait) = (0, 2);
    loop {
        match once() {
            // Short waits, so that it goes on as soon as they are done.
            Err(e @ (5 | 32)) if *left > 0 => {
                if waited > 400 {
                    HELD.store(e, Relaxed);
                }
                std::thread::sleep(Duration::from_millis(wait));
                waited += wait;
                *left = left.saturating_sub(wait);
                wait = (wait * 2).min(20);
            }
            result => {
                if waited > 400 {
                    HELD.store(0, Relaxed);
                }
                return result;
            }
        }
    }
}

const READ_ONLY: u32 = 0x1;
/// Read only, hidden, system, and "do not list for finding".
const CARRIED: u32 = 0x1 | 0x2 | 0x4 | 0x2000;
const HELPERS: usize = 4;

fn copy_all(path: &Path, things: &[Thing], half: &Path, moving: bool, progress: &Progress) -> Result<Vec<Option<Seen>>, Made> {
    let mut any = false;
    for thing in things.iter().filter(|t| matches!(t.kind, Kind::Folder | Kind::FolderLink)) {
        let (from, to) = (beside(path, &thing.way), beside(half, &thing.way));
        let made = if thing.kind == Kind::Folder { fs::create_dir(file(&to)).map_err(|e| number(&e)) } else { win::copy_folder_link(&long(&from), &long(&to)) };
        made.map_err(|e| Made { why: if why(e) == Why::Taken { Why::Other(e) } else { why(e) }, ours: any || !matches!(e, 80 | 183) })?;
        any = true;
    }
    let copied: Mutex<Vec<Option<Seen>>> = Mutex::new(vec![None; things.len()]);
    let trouble: Mutex<Option<Why>> = Mutex::new(None);
    let begun = AtomicUsize::new(0);
    let one = |i: usize| -> Result<(), Why> {
        let thing = &things[i];
        let (from, to) = (beside(path, &thing.way), beside(half, &thing.way));
        let (before, made) = seen(&from)?;
        win::copy_file(&long(&from), &long(&to), &progress.done, &|| progress.goes_on()).map_err(|e| match why(e) {
            Why::Taken => Why::Other(e), // our own unfinished folder is ours alone, so something is odd here
            why => why,
        })?;
        begun.fetch_add(1, Relaxed);
        if thing.kind == Kind::File {
            // The copy must be as big as the file, and nobody may have written to the file meanwhile.
            if fs::symlink_metadata(file(&to)).map_err(|e| why(number(&e)))?.file_size() != before.0 || seen(&from)?.0 != before {
                return Err(Why::Changed);
            }
            if moving {
                put_down(&to, false)?;
                let _ = set_dates(&to, before.1, Some(made));
            }
        }
        copied.lock().unwrap()[i] = Some(before);
        Ok(())
    };
    let files = things.iter().enumerate().filter(|(_, t)| matches!(t.kind, Kind::File | Kind::FileLink)).map(|(i, t)| (i, t.size));
    side_by_side(files, |i| {
        let from = beside(path, &things[i].way);
        let result = if progress.goes_on() {
            progress.begin(&from);
            one(i)
        } else {
            Err(Why::Stopped)
        };
        if let Err(why) = result {
            let mut trouble = trouble.lock().unwrap();
            if trouble.is_none() && why != Why::Stopped {
                progress.stuck_at(path, from);
            }
            trouble.get_or_insert(why);
            return false;
        }
        progress.files.fetch_add(1, Relaxed);
        true
    });
    if let Some(why) = trouble.into_inner().unwrap() {
        // Only if the very first thing found its name taken is what is there now not ours.
        let taken = matches!(why, Why::Other(80 | 183)) && !any && begun.load(Relaxed) == 0;
        return Err(Made { why, ours: !taken });
    }
    // Folders last, because everything put into one gives it a new date.
    for thing in things.iter().rev().filter(|t| t.kind == Kind::Folder) {
        let (from, to) = (beside(path, &thing.way), beside(half, &thing.way));
        if let Ok(about) = fs::metadata(file(&from)) {
            let _ = set_dates(&to, about.last_write_time(), if moving { Some(about.creation_time()) } else { None });
        }
        if thing.attributes & CARRIED != 0 {
            let _ = win::set_attributes(&long(&to), thing.attributes & CARRIED);
        }
    }
    Ok(copied.into_inner().unwrap())
}

/// Dates are nice to have, so if a drive cannot keep them the copy is still good.
fn set_dates(path: &[u16], changed: u64, made: Option<u64>) -> std::io::Result<()> {
    // Rust counts from 1970, Windows from 1601, in tenths of a microsecond.
    let time = |t: u64| std::time::UNIX_EPOCH + Duration::from_nanos(t.saturating_sub(116_444_736_000_000_000).saturating_mul(100));
    let mut times = fs::FileTimes::new().set_modified(time(changed));
    if let Some(made) = made {
        times = times.set_created(time(made));
    }
    const FOLDERS_TOO: u32 = 0x0200_0000;
    const WRITE_ATTRIBUTES: u32 = 0x100;
    fs::OpenOptions::new().access_mode(WRITE_ATTRIBUTES).custom_flags(FOLDERS_TOO).open(file(path))?.set_times(times)
}

/// Sends a file on its way to the drive. With `wait`, comes back only when it is really there, and all those sent before it.
fn put_down(path: &[u16], wait: bool) -> Result<(), Why> {
    let name = file(path);
    let about = fs::symlink_metadata(&name).map_err(|e| why(number(&e)))?.file_attributes();
    if about & READ_ONLY != 0 {
        win::set_attributes(&long(path), about & !READ_ONLY & CARRIED).map_err(why)?;
    }
    let result = fs::OpenOptions::new().write(true).open(&name).and_then(|f| if !wait && win::hand_over(&f) { Ok(()) } else { f.sync_all() });
    if about & READ_ONLY != 0 {
        let _ = win::set_attributes(&long(path), about & CARRIED);
    }
    result.map_err(|e| why(number(&e)))
}

/// Takes away the old ones after a move to another drive: only what was copied, and only if it is still the same.
fn remove_copied(path: &Path, things: &[Thing], copied: &[Option<Seen>]) -> Result<(), Why> {
    let (mut all, mut patience) = (true, 6000);
    for (thing, copied) in things.iter().zip(copied).rev() {
        let at = beside(path, &thing.way);
        all &= match (thing.kind, copied) {
            (Kind::File | Kind::FileLink, Some(before)) => seen(&at).is_ok_and(|now| now.0 == *before) && remove(&at, thing.kind, thing.attributes, &mut patience).is_ok(),
            (Kind::File | Kind::FileLink, None) => false,
            // Windows itself refuses if something new came into the folder.
            _ => remove(&at, thing.kind, thing.attributes, &mut patience).is_ok(),
        };
    }
    if all { Ok(()) } else { Err(Why::OldOneStays) }
}

/// One single thing. A folder only goes if it is empty, and of a link only the link.
fn remove(path: &[u16], kind: Kind, attributes: u32, patience: &mut u64) -> Result<(), Why> {
    if attributes & READ_ONLY != 0 && matches!(kind, Kind::Folder | Kind::File) {
        win::set_attributes(&long(path), attributes & CARRIED & !READ_ONLY).map_err(why)?;
    }
    let at = file(path);
    let result = patiently_for(patience, || if matches!(kind, Kind::Folder | Kind::FolderLink) { fs::remove_dir(&at) } else { fs::remove_file(&at) }.map_err(|e| number(&e)));
    if result.is_err() && attributes & READ_ONLY != 0 {
        let _ = win::set_attributes(&long(path), attributes & CARRIED);
    }
    result.map_err(why)
}

/// A thing and everything in it, without going through links. Goes on if one of them does not work.
fn remove_tree(path: &Path) -> Result<(), Why> {
    delete_for_good(path, &Progress::default())
}

/// It can be stopped before the first thing in it is gone, and not halfway.
fn delete_for_good(path: &Path, progress: &Progress) -> Result<(), Why> {
    // Six seconds for all of it together, or a folder with a hundred open files would take ten minutes to say no.
    let (mut first, mut patience) = (Ok(()), 6000);
    let things = list(path, progress)?;
    for thing in things.iter().rev() {
        let at = beside(path, &thing.way);
        progress.begin(&at);
        let gone = remove(&at, thing.kind, thing.attributes, &mut patience);
        if gone.is_err() && first.is_ok() {
            progress.stuck_at(path, at);
        }
        first = first.and(gone);
        progress.files.fetch_add(1, Relaxed);
    }
    first
}

/// Puts things in the recycle bin.
fn delete(what: &[Path], rules: &Rules, progress: &Progress, done: &mut Done) {
    let mut ready = Vec::new();
    for path in what {
        if progress.stop.load(Relaxed) {
            break;
        }
        let checked = rules.allow(path).and_then(|()| {
            fs::symlink_metadata(file(path)).map_err(|e| why(number(&e)))?;
            let room = win::bin_room(&long(path)).ok_or(Why::NoBin)?;
            // The shell does not take long ways, and it changes names that end with a space or a dot.
            if path.len() >= 259 || path.split(|&c| c == SLASH).any(|part| matches!(part.last(), Some(32 | 46))) {
                return Err(Why::BinCannot);
            }
            let size: u64 = list(path, progress).map_or(0, |things| things.iter().map(|t| t.size).sum());
            if size > room { Err(Why::TooBigForBin) } else { Ok(()) }
        });
        match checked {
            Ok(()) => ready.push(path.clone()),
            Err(why) => done.troubles.push(Trouble { path: path.clone(), why }),
        }
    }
    if ready.is_empty() {
        done.stopped = progress.stop.load(Relaxed);
        return;
    }
    for binned in win::to_bin(&ready, &progress.stop) {
        match binned.result {
            Ok(bin) => done.steps.push(Step::Binned { from: binned.from, bin }),
            Err(_) if progress.stop.load(Relaxed) => done.stopped = true,
            // Windows was about to delete it for good, and was held back.
            Err(win::HELD_BACK) => done.troubles.push(Trouble { path: binned.from, why: Why::NoBin }),
            Err(error) => done.troubles.push(Trouble { path: binned.from, why: why(error) }),
        }
    }
}

/// Goes through the steps backwards. By the same rules: nothing is replaced, and nothing is deleted for good.
/// It leaves steps of its own. Undoing those does everything again.
fn undo(steps: &[Step], rules: &Rules, progress: &Progress, done: &mut Done) {
    let mut copies: Vec<Path> = Vec::new();
    for step in steps.iter().rev() {
        if progress.stop.load(Relaxed) {
            done.stopped = true;
            done.left.push(step.clone());
            continue;
        }
        // If a copy has the name that something gets back now, it has to go first.
        if let Step::Moved { from: home, .. } | Step::Binned { from: home, .. } = step
            && copies.iter().any(|c| win::same(c, home))
        {
            bin_copies(std::mem::take(&mut copies), progress, done);
        }
        // A folder that was made for them can only go when they are out of it.
        if let Step::Made { at } = step
            && copies.iter().any(|c| is_in(c, at))
        {
            bin_copies(std::mem::take(&mut copies), progress, done);
        }
        // Each gives the step it was, where the thing should be now, and where it is.
        let (path, result) = match step {
            Step::Moved { from, to } => (to, put_back(to, from, rules, progress).map(|at| (Step::Moved { from: to.clone(), to: at.clone() }, from, at))),
            Step::Binned { from, bin } => {
                let result = put_back(bin, from, rules, progress);
                if result.is_ok()
                    && let Some(note) = note_of(bin)
                {
                    let _ = fs::remove_file(file(&note)); // only says where the thing came from
                }
                // Undoing a copy puts it in the bin, and that is just what has to happen to this one.
                (from, result.map(|at| (Step::Copied { to: at.clone() }, from, at)))
            }
            // A copy may have been worked on since, so it goes to the bin like anything else.
            Step::Copied { to } => {
                copies.push(to.clone());
                continue;
            }
            Step::ReadOnly { at, on } => (at, rules.allow(at).and_then(|()| read_only(at, !on)).map(|_| (Step::ReadOnly { at: at.clone(), on: !on }, at, at.clone()))),
            Step::Hidden { at, on } => (at, rules.allow(at).and_then(|()| hide(at, !on)).map(|_| (Step::Hidden { at: at.clone(), on: !on }, at, at.clone()))),
            Step::Turned { at, way } => (at, rules.allow(at).and_then(|()| turn(at, way.back())).map(|()| (Step::Turned { at: at.clone(), way: way.back() }, at, at.clone()))),
            Step::Made { at } => (at, fs::remove_dir(file(at)).map(|()| (Step::Removed { at: at.clone() }, at, at.clone())).map_err(|e| why(number(&e)))),
            Step::Removed { at } => (at, parent(at).ok_or(Why::Drive).and_then(|into| new_folder(into, name_of(at))).map(|(new, _)| (Step::Made { at: new.clone() }, at, new))),
        };
        match result {
            Ok((step, wanted, at)) => {
                done.count += 1;
                done.steps.push(step);
                if at != *wanted {
                    done.numbered += 1;
                    done.elsewhere.push((wanted.clone(), at));
                }
            }
            Err(Why::Stopped) => {
                done.stopped = true;
                done.left.push(step.clone());
            }
            Err(why) => {
                done.troubles.push(Trouble { path: path.clone(), why });
                if may_work_later(why) {
                    done.left.push(step.clone());
                }
            }
        }
    }
    bin_copies(copies, progress, done);
    done.left.reverse(); // in the order they were done, as always
}

fn bin_copies(copies: Vec<Path>, progress: &Progress, done: &mut Done) {
    if copies.is_empty() {
        return;
    }
    let mut binned = Done::default();
    delete(&copies, &Rules { keep: Vec::new(), windows: None, far: false }, progress, &mut binned);
    for to in copies {
        let gone = binned.steps.iter().any(|s| matches!(s, Step::Binned { from, .. } if *from == to));
        if !gone && binned.troubles.iter().find(|t| t.path == to).is_none_or(|t| may_work_later(t.why)) {
            done.left.push(Step::Copied { to });
        }
    }
    done.stopped |= binned.stopped;
    done.count += binned.steps.len();
    done.steps.append(&mut binned.steps);
    done.troubles.append(&mut binned.troubles);
}

/// Puts something back where it was. If that cannot be done, no folder is left behind that was made for it.
fn out_of_the_bin(home: &Path, bin: &Path, rules: &Rules, progress: &Progress, done: &mut Done) -> Result<Path, Why> {
    // What is in the safety net has no note, and must not be somewhere else as well.
    let note = if net::is_held(bin) { None } else { Some(note_of(bin).ok_or(Why::NotHere)?) };
    if note.is_none() && net::names(bin) != Some(1) {
        return Err(Why::NotHere);
    }
    fs::symlink_metadata(file(bin)).map_err(|e| why(number(&e)))?;
    let mut missing: Vec<&[u16]> = Vec::new();
    let mut up = parent(home).ok_or(Why::Drive)?;
    while !fs::metadata(file(up)).is_ok_and(|m| m.is_dir()) {
        missing.push(up);
        up = parent(up).ok_or(Why::NoPlace)?;
    }
    let before = done.steps.len();
    let made = missing.iter().rev().try_for_each(|at| {
        fs::create_dir(file(at)).map_err(|e| why(number(&e)))?;
        done.steps.push(Step::Made { at: at.to_vec() });
        Ok(())
    });
    let to = made.and_then(|()| put_back(bin, home, rules, progress));
    match &to {
        Ok(_) => {
            if let Some(note) = note {
                let _ = fs::remove_file(file(&note)); // only says where the thing came from
            }
        }
        Err(_) => {
            for step in done.steps.drain(before..).rev() {
                if let Step::Made { at } = step {
                    let _ = fs::remove_dir(file(&at)); // only an empty one goes
                }
            }
        }
    }
    to
}

/// What is gone cannot be put back however often one asks, and it must not stand in the way of what was done before it.
fn may_work_later(why: Why) -> bool {
    !matches!(why, Why::NotHere | Why::OldOneStays)
}

/// Back to the very name it had, or with a number if someone took that name since. Says where it is now.
fn put_back(at: &Path, home: &Path, rules: &Rules, progress: &Progress) -> Result<Path, Why> {
    let about = fs::symlink_metadata(file(at)).map_err(|e| why(number(&e)))?;
    let into = parent(home).ok_or(Why::Drive)?.to_vec();
    if !fs::metadata(file(&into)).is_ok_and(|m| m.is_dir()) {
        return Err(Why::NoPlace);
    }
    // A name that only differs in big and small letters is taken by the thing itself, and Windows knows that.
    let once = |to: &Path| if rules.far { Err(17) } else { win::rename(&long(at), &long(to)) };
    match with_free_name(&into, name_of(home), about.is_dir(), once) {
        Ok((to, _)) => Ok(to),
        Err(Why::Other(17)) => {
            let things = list(at, progress)?;
            let total = things.iter().map(|t| t.size).sum();
            progress.total.fetch_add(total, Relaxed);
            progress.all.fetch_add(files_in(&things), Relaxed);
            if let Some(free) = win::room(&long(&into)).filter(|&free| free < total) {
                return Err(Why::NoRoom(total, free));
            }
            let mut moved = Done::default();
            carry_over(&[(at, things)], &into, true, progress, &mut moved);
            if let Some(trouble) = moved.troubles.pop() {
                return Err(trouble.why);
            }
            if moved.steps.is_empty() {
                return Err(Why::Stopped);
            }
            let Some(Step::Moved { to, .. }) = moved.steps.pop() else { return Ok(home.clone()) };
            // It may have got another name on the way there, so it gets its old one back. If not, it is there all the same.
            if name_of(&to) != name_of(home)
                && let Ok((better, _)) = with_free_name(&into, name_of(home), about.is_dir(), |name| win::rename(&long(&to), &long(name)))
            {
                return Ok(better);
            }
            Ok(to)
        }
        Err(why) => Err(why),
    }
}
/// Next to `$RABC123.txt` in the bin, Windows keeps `$IABC123.txt`, which says where it came from.
fn note_of(bin: &[u16]) -> Option<Path> {
    let name = name_of(bin);
    let is_bin = String::from_utf16_lossy(bin).to_lowercase().contains(r"\$recycle.bin\");
    (is_bin && name.starts_with(&[36, 82])).then(|| {
        let mut note = bin.to_vec();
        note[bin.len() - name.len() + 1] = 73;
        note
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wide(text: &str) -> Path {
        text.encode_utf16().collect()
    }

    #[test]
    fn paths() {
        assert_eq!((parent(&wide("C:")), parent(&wide(r"C:\")), parent(&wide(r"C:\a"))), (None, None, Some(&wide("C:")[..])));
        assert!(is_in(&wide(r"C:\Work\a"), &wide(r"c:\work")) && is_in(&wide(r"C:\Work"), &wide(r"C:\Work\")));
        assert!(!is_in(&wide(r"C:\Workshop"), &wide(r"C:\Work")) && !is_in(&wide(r"C:\"), &wide(r"C:\Work")));
        let paths = [r"C:\a\b", r"C:\a", r"C:\ab", r"C:\a\b\c", r"C:\ab"].map(wide).to_vec();
        assert_eq!(tops(paths), [r"C:\a", r"C:\ab"].map(wide));
        assert_eq!(note_of(&wide(r"C:\$Recycle.Bin\S-1\$RX.txt")), Some(wide(r"C:\$Recycle.Bin\S-1\$IX.txt")));
        assert_eq!(note_of(&wide(r"C:\Work\$RX.txt")), None);
    }

    #[test]
    fn what_windows_needs_stays() {
        let rules = Rules::of_this_pc();
        let at = |name: &str| wide(&std::env::var(name).unwrap());
        for path in [wide("C:"), at("SystemRoot"), join(&at("SystemRoot"), &wide("System32")), at("USERPROFILE"), join(&at("SystemDrive"), &wide("Users")), at("ProgramFiles"), known_folder(Known::Documents).unwrap()] {
            assert!(rules.allow(&path).is_err(), "{}", String::from_utf16_lossy(&path));
        }
        assert_eq!(rules.allow(&join(&known_folder(Known::Documents).unwrap(), &wide("letter.txt"))), Ok(()));
        assert_eq!(rules.allow(&join(&at("USERPROFILE"), &wide("things"))), Ok(()));
    }
}
