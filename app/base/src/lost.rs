//! What was in a folder when it was looked at last, and is not there any more. An app can ask to hear of it. Nothing
//! about it is written anywhere by this part.

use crate::index::{BURIED, CLOSED, Entry, FOLDER, GONE, HIDDEN, Id, Index, LINK, QUIET, READ, TOP};
use crate::names;
use crate::windows::now;
use std::collections::HashMap;

/// So much of what was in one folder is told, and so much waits at most until somebody asks.
const INSIDE: usize = 1000;
const WAITING: usize = 5000;

/// A file that was in a folder which is gone.
#[derive(Clone, Debug, PartialEq)]
pub struct Inner {
    /// The way to it from that folder on, such as `Photos\1.jpg`.
    pub way: Vec<u16>,
    pub size: u64,
    pub time: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Lost {
    /// Where it was, such as `C:\Users\Me\plan.txt`.
    pub path: Vec<u16>,
    pub folder: bool,
    pub size: u64,
    pub time: u64,
    /// When that was seen. It went some time after `since`, or just then if that is 0.
    pub seen: u64,
    pub since: u64,
    /// For a folder: how many files were in it, and the first of them.
    pub files: u32,
    pub inside: Vec<Inner>,
    /// The serial number of the drive if it can be pulled out. The next time it may have another letter. Otherwise 0.
    pub drive: u32,
}

/// What waits until somebody asks for it.
#[derive(Default)]
pub struct Heard {
    pub(crate) lost: Vec<Lost>,
    pub(crate) since: u64,
}

impl Heard {
    /// These are about to be taken out of a folder. Hidden things and those that belong to Windows, to an app or to a tool
    /// come and go all the time, and nobody misses them.
    pub(crate) fn note(&mut self, index: &Index, folder: Id, old: impl Iterator<Item = Id>) {
        if folder == TOP || index.get(folder).is(BURIED | QUIET) {
            return;
        }
        let tells = |e: &Entry| !e.is(GONE | BURIED | HIDDEN | QUIET | LINK);
        for id in old.filter(|&id| tells(index.get(id))) {
            if self.lost.len() >= WAITING {
                return;
            }
            let e = index.get(id);
            let (files, inside) = inside(index, id);
            self.lost.push(Lost { path: known_path(index, id), folder: e.is(FOLDER), size: e.size, time: e.time, seen: now(), since: self.since, files, inside, drive: 0 });
        }
    }
}

/// What was on a drive when it was here last, at `since`, and is not there now. The letter may have changed. A folder that
/// could not be read tells nothing.
pub fn missing(old: &Index, was: Id, new: &Index, is: Id, since: u64) -> Vec<Lost> {
    let mut heard = Heard { since, ..Heard::default() };
    let mut line = vec![(was, is)];
    while let Some((was, is)) = line.pop() {
        if !new.get(is).is(READ) || new.get(is).is(CLOSED) || !old.get(was).is(READ) {
            continue;
        }
        let there: HashMap<&[u8], Id> = new.inside(is).map(|id| (new.plain(id), id)).collect();
        let (still, gone): (Vec<Id>, Vec<Id>) = old.inside(was).partition(|&id| there.contains_key(old.plain(id)));
        heard.note(old, was, gone.into_iter());
        line.extend(still.into_iter().map(|id| (id, there[old.plain(id)])).filter(|&(a, b)| old.get(a).is(FOLDER) && new.get(b).is(FOLDER) && !old.get(a).is(LINK)));
    }
    let letter = known_path(new, is).first().copied().unwrap_or_default();
    heard.lost.iter_mut().for_each(|l| l.path[0] = letter);
    heard.lost
}

/// How many files are in a folder all the way down, and the first of them. What lies nearest comes first. Hidden ones and
/// those of tools do not count.
pub fn inside(index: &Index, folder: Id) -> (u32, Vec<Inner>) {
    let (mut files, mut inside) = (0, Vec::new());
    let mut line = vec![(folder, Vec::new())];
    let mut at = 0;
    while let Some((up, start)) = line.get_mut(at).map(|l| (l.0, std::mem::take(&mut l.1))) {
        at += 1;
        for id in index.inside(up) {
            let e = index.get(id);
            if e.is(HIDDEN | QUIET | LINK) {
                continue;
            }
            files += !e.is(FOLDER) as u32;
            if e.is(FOLDER) || inside.len() < INSIDE {
                let mut way: Vec<u16> = start.clone();
                names::wide(index.name(id), &mut way);
                if e.is(FOLDER) {
                    way.push(92);
                    line.push((id, way));
                } else {
                    inside.push(Inner { way, size: e.size, time: e.time });
                }
            }
        }
    }
    (files, inside)
}

/// The path as people know it.
fn known_path(index: &Index, id: Id) -> Vec<u16> {
    let mut path = index.path(id);
    path.pop_if(|c| *c == 92);
    path.drain(..4.min(path.len()));
    path
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::Listing;

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    /// A drive with one folder in it, and what is in that.
    fn drive(letter: &str, top: &[(&str, u64, u16)], work: &[(&str, u64, u16)]) -> Index {
        let mut index = Index::new(&[letter]);
        let list = |all: &[(&str, u64, u16)]| {
            let mut found = Listing::default();
            all.iter().for_each(|(name, size, flags)| found.push(&wide(name), *size, 7, *flags));
            found
        };
        let ids = index.add(1, &list(top)).unwrap();
        let folder = ids.clone().find(|&id| index.get(id).is(FOLDER)).unwrap();
        index.add(folder, &list(work)).unwrap();
        index
    }

    #[test]
    fn a_stick_that_was_away() {
        let old = drive("E:", &[("Work", 0, FOLDER), ("a.txt", 5, 0), ("same.txt", 6, 0)], &[("plan.txt", 8, 0), ("stays.txt", 9, 0), ("secret.txt", 9, HIDDEN)]);
        let new = drive("F:", &[("work", 0, FOLDER), ("same.txt", 60, 0)], &[("STAYS.txt", 9, 0), ("new.txt", 1, 0)]);
        // The letter is the one it has now, and hidden things are nobody's loss.
        let lost = missing(&old, 1, &new, 1, 500);
        let mut told: Vec<(String, u64, u64)> = lost.iter().map(|l| (String::from_utf16_lossy(&l.path), l.size, l.since)).collect();
        told.sort();
        assert_eq!(told, [(r"F:\Work\plan.txt".into(), 8, 500), (r"F:\a.txt".into(), 5, 500)]);
        // Nothing went if a folder could not be read.
        let mut shut = drive("F:", &[("Work", 0, FOLDER)], &[]);
        shut.mark(1, CLOSED);
        assert!(missing(&old, 1, &shut, 1, 500).is_empty());
        // And a whole folder is told once, with what was in it.
        let less = drive("F:", &[("Other", 0, FOLDER), ("a.txt", 5, 0), ("same.txt", 6, 0)], &[]);
        let lost = missing(&old, 1, &less, 1, 500);
        assert_eq!((lost.len(), lost[0].files, lost[0].inside.len()), (1, 2, 2));
    }
}
