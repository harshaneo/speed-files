//! Reads folders into an index, several at a time.

use crate::index::{self, Change, Id, Index, Listing, TOP};
use crate::windows::{self as win, Found, Reader};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Condvar, Mutex, RwLock};

/// A folder we could not look inside, and why.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Closed {
    pub folder: Id,
    /// The Windows error number. 5 is "not allowed".
    pub error: u32,
}

pub const NOT_ALLOWED: u32 = 5;
const NO_ROOM: u32 = 8;

struct Work {
    todo: Vec<Id>,
    busy: usize,
    closed: Vec<Closed>,
}

/// Reads everything in `places` with `threads` helpers. Set `stop` to end early; what was read so far is still right.
pub fn scan(places: &[&str], threads: usize, stop: &AtomicBool) -> (Index, Vec<Closed>) {
    let index = RwLock::new(Index::new(places));
    let start = index.read().unwrap().inside(TOP).collect();
    let closed = read_all(&index, start, threads, stop);
    let mut index = index.into_inner().unwrap();
    index.add_up();
    (index, closed)
}

/// Reads these folders and everything in them. The index can be looked at all the while.
/// Folders that were read before are gone through, but not read again.
pub fn read_all(index: &RwLock<Index>, start: Vec<Id>, threads: usize, stop: &AtomicBool) -> Vec<Closed> {
    go_through(index, start, threads, stop, None)
}

/// Goes through these folders and everything in them, and puts right what is different by now. `changed` is set
/// whenever something was. Sizes are only sure after `add_up`.
pub fn check_all(index: &RwLock<Index>, start: Vec<Id>, threads: usize, changed: &AtomicBool) {
    go_through(index, start, threads, &AtomicBool::new(false), Some(changed));
}

fn go_through(index: &RwLock<Index>, start: Vec<Id>, threads: usize, stop: &AtomicBool, check: Option<&AtomicBool>) -> Vec<Closed> {
    let todo = start.into_iter().rev().collect();
    let work = Mutex::new(Work { todo, busy: 0, closed: Vec::new() });
    let more = Condvar::new();
    std::thread::scope(|s| {
        for _ in 0..threads.max(1) {
            s.spawn(|| help(index, &work, &more, stop, check));
        }
    });
    let work = work.into_inner().expect("a helper stopped half way");
    // Folders nobody got to are marked, so that a scan that was stopped does not pass for a whole one.
    for id in work.todo {
        index.write().unwrap().mark(id, index::CLOSED);
    }
    work.closed
}

fn help(index: &RwLock<Index>, work: &Mutex<Work>, more: &Condvar, stop: &AtomicBool, check: Option<&AtomicBool>) {
    win::let_others_first();
    let mut reader = Reader::default();
    let mut listing = Listing::default();
    let mut now = work.lock().unwrap();
    loop {
        if stop.load(Relaxed) {
            more.notify_all();
            return;
        }
        let Some(folder) = now.todo.pop() else {
            if now.busy == 0 {
                more.notify_all();
                return;
            }
            now = more.wait(now).unwrap();
            continue;
        };
        now.busy += 1;
        drop(now);

        // The slow part, done without holding the others up.
        let (inside, error) = match check {
            None => read_one(index, folder, &mut reader, &mut listing),
            Some(changed) => check_one(index, folder, &mut reader, &mut listing, changed),
        };
        let deeper: Vec<Id> = {
            let index = index.read().unwrap();
            inside.into_iter().filter(|&id| index.get(id).flags & (index::FOLDER | index::LINK) == index::FOLDER).collect()
        };

        now = work.lock().unwrap();
        now.busy -= 1;
        if deeper.len() > 1 || (deeper.is_empty() && now.busy == 0) {
            more.notify_all();
        }
        now.todo.extend(deeper);
        now.closed.extend(error.map(|error| Closed { folder, error }));
    }
}

/// Reads one folder, unless that was done before. Gives what is in it, and the Windows error number if it did not all work.
fn read_one(index: &RwLock<Index>, folder: Id, reader: &mut Reader, listing: &mut Listing) -> (std::ops::Range<Id>, Option<u32>) {
    let path = {
        let index = index.read().unwrap();
        // The folder it is in may have been looked at again since. Then this one has a new number, or is gone.
        let Some(folder) = index.now(folder) else { return (0..0, None) };
        if index.get(folder).is(index::READ) {
            return (index.inside(folder), None);
        }
        index.path(folder)
    };
    let result = list(&path, reader, listing);
    let mut index = index.write().unwrap();
    let Some(folder) = index.now(folder) else { return (0..0, None) };
    if index.get(folder).is(index::READ) {
        return (index.inside(folder), None); // someone else read it in the meantime
    }
    let added = index.add(folder, listing);
    let error = result.err().or(added.is_none().then_some(NO_ROOM));
    if error.is_some() {
        index.mark(folder, index::CLOSED);
    }
    (added.unwrap_or(0..0), error)
}

/// Looks at a folder that was read before, maybe days ago. One that is new is simply read.
fn check_one(index: &RwLock<Index>, folder: Id, reader: &mut Reader, listing: &mut Listing, changed: &AtomicBool) -> (std::ops::Range<Id>, Option<u32>) {
    loop {
        let (path, turns) = {
            let index = index.read().unwrap();
            let Some(folder) = index.now(folder) else { return (0..0, None) };
            (index.get(folder).is(index::READ).then(|| index.path(folder)), index.turns)
        };
        let Some(path) = path else {
            changed.store(true, Relaxed);
            return read_one(index, folder, reader, listing);
        };
        let result = list(&path, reader, listing);
        // Nearly always everything is as it was. Then nobody has to wait for us.
        if result.is_ok() {
            let index = index.read().unwrap();
            if index.turns == turns
                && let Some(folder) = index.now(folder)
                && index.is_as_before(folder, listing)
            {
                return (index.inside(folder), None);
            }
        }
        let mut index = index.write().unwrap();
        if index.turns != turns {
            continue; // someone put something newer in while we were looking
        }
        let Some(folder) = index.now(folder) else { return (0..0, None) };
        if settle(&mut index, folder, result, listing).any {
            changed.store(true, Relaxed);
        }
        return (index.inside(folder), result.err());
    }
}

/// Puts what was seen on a second look in the index.
fn settle(index: &mut Index, folder: Id, result: Result<(), u32>, listing: &mut Listing) -> Change {
    let was_closed = index.get(folder).is(index::CLOSED);
    let mut change = Change { any: false, unread: Vec::new() };
    match result {
        Ok(()) => {
            index.unmark(folder, index::CLOSED);
            if let Some(got) = index.replace(folder, listing) {
                change = got;
            }
            if was_closed && !change.any {
                index.add_up_from(folder);
                change.any = true;
            }
        }
        // It went away in the meantime. The folder it was in changed too, and will be looked at.
        Err(2 | 3) if index.get(folder).parent != TOP => {}
        Err(_) if was_closed => {}
        Err(error) => {
            index.mark(folder, index::CLOSED);
            // What is in there is not ours to show any more.
            if error == NOT_ALLOWED {
                listing.clear();
                listing.time = win::date_of(&index.path(folder));
                // They are still there, so nothing went away.
                let heard = index.heard.take();
                index.replace(folder, listing);
                index.heard = heard;
            }
            index.add_up_from(folder);
            change.any = true;
        }
    }
    change
}

pub fn list(path: &[u16], reader: &mut Reader, listing: &mut Listing) -> Result<(), u32> {
    listing.clear();
    listing.time = reader.read(path, |found| listing.push(found.name, size(&found), found.time, flags(&found)))?;
    Ok(())
}

/// Reads the folders along a path, so that the place it leads to is known before anything else.
/// With `check`, what we have may be old: where the path seems to end, that folder is looked at again.
pub fn read_way(index: &RwLock<Index>, path: &[u16], check: bool) -> Option<Id> {
    let (mut reader, mut listing) = (Reader::default(), Listing::default());
    let split = path.iter().position(|&c| c == 92).unwrap_or(path.len());
    let (mut at, rest) = {
        let index = index.read().unwrap();
        // A drive may also be written with a small letter.
        index.place_of(path).or_else(|| Some((index.child(TOP, &path[..split])?, &path[split..])))?
    };
    for part in rest.split(|&c| c == 92).filter(|p| !p.is_empty()) {
        read_one(index, at, &mut reader, &mut listing);
        let next = |at: Id| {
            let index = index.read().unwrap();
            index.child(index.now(at)?, part)
        };
        at = match next(at) {
            None if check => {
                look_once(index, at, &mut reader, &mut listing);
                next(at)?
            }
            found => found?,
        };
    }
    Some(at)
}

/// The same, and also reads what is in the place itself. For a folder someone wants to see before we got to it.
pub fn read_up_to(index: &RwLock<Index>, path: &[u16], check: bool) {
    if let Some(id) = read_way(index, path, check)
        && index.read().unwrap().get(id).flags & (index::FOLDER | index::LINK) == index::FOLDER
    {
        let (mut reader, mut listing) = (Reader::default(), Listing::default());
        if check {
            look_once(index, id, &mut reader, &mut listing);
        } else {
            read_one(index, id, &mut reader, &mut listing);
        }
    }
}

/// Looks at one folder again and puts the differences in the index. New folders in it are read too, all the way down.
/// True if anything was different.
pub fn read_again(index: &RwLock<Index>, path: &[u16], reader: &mut Reader, listing: &mut Listing) -> bool {
    // Windows tells of every change on a drive, also of those in the safety net. But that is not gone into.
    if win::is_in_net(path) {
        return false;
    }
    let Some(folder) = index.read().unwrap().lookup(path) else { return false };
    let mut any = false;
    let mut todo = vec![folder];
    while let Some(folder) = todo.pop() {
        let change = look_once(index, folder, reader, listing);
        any |= change.any;
        todo.extend(change.unread);
    }
    any
}

/// Looks at one folder again, and does not go into what is new in it.
fn look_once(index: &RwLock<Index>, folder: Id, reader: &mut Reader, listing: &mut Listing) -> Change {
    let nothing = Change { any: false, unread: Vec::new() };
    let path = {
        let index = index.read().unwrap();
        let Some(folder) = index.now(folder) else { return nothing };
        index.path(folder)
    };
    let result = list(&path, reader, listing);
    let mut index = index.write().unwrap();
    index.turns += 1;
    // The drives may be gone through at the same time, and then things get new numbers.
    let Some(folder) = index.now(folder) else { return nothing };
    settle(&mut index, folder, result, listing)
}

fn is_link(found: &Found) -> bool {
    found.attributes & win::POINTS_ELSEWHERE != 0 && found.tag & win::ANOTHER_NAME != 0
}

fn size(found: &Found) -> u64 {
    match () {
        _ if found.attributes & win::FOLDER != 0 || is_link(found) => 0,
        // What is kept online and fetched when opened has holes too, but it is as big as it says.
        _ if found.attributes & win::NOT_ON_THIS_PC != 0 => found.size,
        // It can say it is far bigger than the whole drive, while there is next to nothing in it. Never 0, or it
        // would be called empty.
        _ if found.attributes & win::HAS_HOLES != 0 => found.size.min(found.room.max(1)),
        _ => found.size,
    }
}

/// The folder in which the safety net gives files a second name. It is not gone into, so nothing counts twice.
pub const NET: &str = "Speed Files net";

fn flags(found: &Found) -> u16 {
    let has = |bit: u32, flag: u16| if found.attributes & bit != 0 { flag } else { 0 };
    has(win::FOLDER, index::FOLDER) | has(win::HIDDEN, index::HIDDEN) | has(win::SYSTEM, index::SYSTEM) | has(win::NOT_ON_THIS_PC, index::ONLINE) | if is_link(found) || (found.attributes & win::FOLDER != 0 && found.name.iter().copied().eq(NET.encode_utf16())) { index::LINK } else { 0 }
}
