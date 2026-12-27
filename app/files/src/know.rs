//! What Speed Files knows about each drive, counted in the background while somebody looks at it.

use crate::page::drive_name;
use speed_base::index::{CLOSED, FOLDER, GONE, Index, READ, TOP};
use speed_base::shelf::Shelf;
use speed_base::windows::{self as win, Asked, Built, DriveKind};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum State {
    Reading,
    Checking,
    Known,
    /// Nothing on it can be read.
    Shut,
}

#[derive(Clone, Debug)]
pub struct Drive {
    pub name: String,
    /// How it is made, as far as it says so.
    pub kind: &'static str,
    pub things: usize,
    /// Folders nobody may look into.
    pub closed: usize,
    /// All files on it that we know, and all that is in use.
    pub size: u64,
    pub used: u64,
    pub state: State,
    pub leaves: bool,
}

#[derive(Clone, Debug)]
pub struct Known {
    pub drives: Vec<Drive>,
    pub things: usize,
    pub memory: u64,
    /// How big the kept list is.
    pub kept: u64,
}

fn made(kind: DriveKind, built: Built) -> &'static str {
    match kind {
        DriveKind::Network => "On another PC",
        DriveKind::Disc => "Disc",
        _ if built.card => "Memory card",
        _ if built.usb => "Plugged in with USB",
        DriveKind::Removable => "Plugged in",
        _ if built.turns == Some(true) => "Hard disk with parts that turn",
        _ if built.turns == Some(false) => "Fast drive with no moving parts",
        _ => "",
    }
}

/// Things and closed folders, for each drive by its place in the list.
fn count(index: &Index) -> Vec<(u32, usize, usize)> {
    let mut all: Vec<(u32, usize, usize)> = index.inside(TOP).map(|id| (id, 0, 0)).collect();
    // Which drive everything is on. A folder mostly has a lower number than what is in it, and then this is one step.
    let mut on: Vec<u8> = vec![u8::MAX; index.len()];
    for (n, one) in all.iter().enumerate() {
        on[one.0 as usize] = n as u8;
    }
    let mut way = Vec::new();
    for id in 1..index.len() as u32 {
        let entry = index.get(id);
        if entry.is(GONE) {
            continue;
        }
        let mut at = id;
        while on[at as usize] == u8::MAX && at != TOP {
            way.push(at);
            at = index.get(at).parent;
        }
        let drive = on[at as usize];
        way.drain(..).for_each(|one| on[one as usize] = drive);
        if let Some(drive) = all.get_mut(drive as usize).filter(|d| d.0 != id) {
            drive.1 += 1;
            drive.2 += (entry.flags & (FOLDER | CLOSED) == FOLDER | CLOSED) as usize;
        }
    }
    all
}

fn look(shelf: &Shelf, built: &mut Vec<(char, Built)>) -> Known {
    let drives = shelf.drives();
    for d in &drives {
        if !built.iter().any(|b| b.0 == d.letter) {
            built.push((d.letter, Asked::new(d.letter).filter(|_| d.kind != DriveKind::Network).map(|a| a.built()).unwrap_or_default()));
        }
    }
    let (reading, checking) = (shelf.is_counting(), shelf.is_checking());
    let index = shelf.index.read().unwrap();
    let all = count(&index);
    let known = drives.iter().filter_map(|d| {
        let id = index.lookup(&[d.letter as u16, 58])?;
        let entry = index.get(id);
        let (_, things, closed) = *all.iter().find(|a| a.0 == id)?;
        Some(Drive {
            name: drive_name(d),
            kind: made(d.kind, built.iter().find(|b| b.0 == d.letter).map(|b| b.1).unwrap_or_default()),
            things,
            closed,
            size: entry.size,
            used: d.total.saturating_sub(d.free),
            state: match () {
                _ if entry.is(CLOSED) && things == 0 => State::Shut,
                _ if reading || !entry.is(READ) => State::Reading,
                _ if checking => State::Checking,
                _ => State::Known,
            },
            leaves: d.can_leave,
        })
    }).collect();
    let kept = crate::kept::list_file().and_then(|f| f.metadata().ok()).map_or(0, |m| m.len());
    Known { drives: known, things: all.iter().map(|a| a.1).sum(), memory: index.memory() as u64, kept }
}

/// Counts again and again, for as long as somebody holds the answer.
pub fn start(shelf: &Arc<Shelf>) -> Arc<Mutex<Option<Known>>> {
    let known: Arc<Mutex<Option<Known>>> = Arc::default();
    let (to, shelf) = (Arc::downgrade(&known), shelf.clone());
    std::thread::spawn(move || {
        win::let_others_first();
        let mut built = Vec::new();
        while to.strong_count() > 0 {
            let now = look(&shelf, &mut built);
            let Some(known) = to.upgrade() else { return };
            *known.lock().unwrap() = Some(now);
            drop(known);
            std::thread::sleep(Duration::from_millis(if shelf.is_counting() || shelf.is_checking() { 1000 } else { 3000 }));
        }
    });
    known
}

#[cfg(test)]
mod tests {
    use super::*;
    use speed_base::index::Listing;

    #[test]
    fn everything_is_counted_on_its_own_drive() {
        let mut index = Index::new(&["C:", "D:"]);
        let tops: Vec<u32> = index.inside(TOP).collect();
        let mut listing = Listing::default();
        let name = |n: &str| n.encode_utf16().collect::<Vec<u16>>();
        listing.push(&name("folder"), 0, 1, FOLDER);
        listing.push(&name("a.txt"), 5, 1, 0);
        let inside = index.add(tops[1], &listing).unwrap();
        listing.clear();
        listing.push(&name("b.txt"), 5, 1, 0);
        let folder = inside.into_iter().find(|&id| index.get(id).is(FOLDER)).unwrap();
        index.add(folder, &listing).unwrap();
        index.mark(folder, CLOSED);
        assert_eq!(count(&index), [(tops[0], 0, 0), (tops[1], 3, 1)]);
    }
}
