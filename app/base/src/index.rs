//! Everything on the drives, as one list in memory.
//!
//! The things inside one folder always sit next to each other in the list, so opening a folder is only looking
//! up where its part starts. A folder also always comes before what is in it, so one walk from the end to the
//! start adds up the size of every folder.

use crate::lost::Heard;
use crate::names;
use std::collections::HashMap;
use std::ops::Range;

pub type Id = u32;
/// "This PC": the place the drives are in.
pub const TOP: Id = 0;

pub const FOLDER: u16 = 1;
pub const HIDDEN: u16 = 2;
pub const SYSTEM: u16 = 4;
/// Only another name for a place elsewhere. Never gone into, so nothing is counted twice.
pub const LINK: u16 = 8;
/// Kept online; its size is what it would take up here.
pub const ONLINE: u16 = 16;
/// We could not look inside, or not at all of it, so its size is not the whole story.
pub const CLOSED: u16 = 32;
/// Hidden, or somewhere inside a hidden folder. Counted in sizes, but not shown.
pub const BURIED: u16 = 64;
/// Not there any more. Its number may lead on to where the same thing is now; see `now`.
pub const GONE: u16 = 128;
/// Something deeper inside is closed to us, so the size is "at least".
pub const PARTIAL: u16 = 256;
/// We have looked inside.
pub const READ: u16 = 512;
/// Part of Windows or of an installed app, or made by a tool for itself, so found after the person's own things.
pub const QUIET: u16 = 1024;

const PASSED_DOWN: u16 = BURIED | QUIET;
/// These make a thing a different thing, even under the same name.
const NATURE: u16 = FOLDER | LINK | HIDDEN;
/// These can change while it stays the same thing.
const MOOD: u16 = SYSTEM | ONLINE;
/// In `count` of a thing that is gone: `first` is its new number.
const LEADS_ON: u32 = u32::MAX;

#[derive(Clone, Copy, Debug)]
pub struct Entry {
    /// Bytes in the file. For a folder: everything in it, once `add_up` has run.
    pub size: u64,
    /// When it was last changed, in tenths of a microsecond since 1601. For a folder: when the newest thing in it was.
    pub time: u64,
    pub(crate) name_at: u32,
    pub(crate) plain_at: u32,
    pub parent: Id,
    pub(crate) first: Id,
    pub(crate) count: u32,
    pub(crate) name_len: u16,
    pub(crate) plain_len: u16,
    pub flags: u16,
    /// Which letters are in the plain name; see `names::letters`.
    pub(crate) letters: u32,
}

impl Entry {
    pub fn is(&self, flag: u16) -> bool {
        self.flags & flag != 0
    }
}

/// What was found in one folder, before it joins the index.
#[derive(Default)]
pub struct Listing {
    entries: Vec<Entry>,
    names: Vec<u8>,
    plain: Vec<u8>,
    /// The date of the folder itself, or 0. It only counts when there is nothing in it to show.
    pub time: u64,
}

impl Listing {
    pub fn clear(&mut self) {
        self.time = 0;
        self.entries.clear();
        self.names.clear();
        self.plain.clear();
    }

    fn name_of(&self, e: &Entry) -> &[u8] {
        &self.names[e.name_at as usize..][..e.name_len as usize]
    }

    fn plain_of(&self, e: &Entry) -> &[u8] {
        &self.plain[e.plain_at as usize..][..e.plain_len as usize]
    }

    pub fn push(&mut self, name: &[u16], size: u64, time: u64, flags: u16) {
        let (name_at, plain_at) = (self.names.len(), self.plain.len());
        names::push(name, &mut self.names);
        names::push_plain(name, &mut self.plain);
        self.entries.push(Entry {
            size,
            time,
            name_at: name_at as u32,
            plain_at: plain_at as u32,
            parent: TOP,
            first: 0,
            count: 0,
            // Windows names have at most 255 units, so these are always far below the limit.
            name_len: (self.names.len() - name_at) as u16,
            plain_len: (self.plain.len() - plain_at) as u16,
            flags,
            letters: names::letters(&self.plain[plain_at..]),
        });
    }
}

pub struct Index {
    pub(crate) entries: Vec<Entry>,
    pub(crate) names: Vec<u8>,
    pub(crate) plain: Vec<u8>,
    /// How many entries are only leftovers.
    pub(crate) gone: usize,
    /// Every folder still comes before what is in it.
    pub(crate) ordered: bool,
    /// Goes up when a folder is looked at again out of turn. Whoever was looking at the same time may have seen
    /// something older, and has to look once more.
    pub(crate) turns: u64,
    /// Goes up whenever anything is different from before.
    pub(crate) changes: u64,
    /// What went away, if anybody wants to hear of it.
    pub(crate) heard: Option<Heard>,
}

/// What reading a folder again brought.
pub struct Change {
    pub any: bool,
    /// New folders that nobody has looked into yet.
    pub unread: Vec<Id>,
}

impl Index {
    /// Starts with the places to look in: drives such as `C:`, or any full folder path.
    pub fn new(places: &[&str]) -> Index {
        let mut index = Index { entries: Vec::new(), names: Vec::new(), plain: Vec::new(), gone: 0, ordered: true, turns: 0, changes: 0, heard: None };
        let mut listing = Listing::default();
        listing.push(&[], 0, 0, FOLDER);
        index.entries.append(&mut listing.entries);
        for place in places {
            listing.push(&place.trim_end_matches('\\').encode_utf16().collect::<Vec<_>>(), 0, 0, FOLDER);
        }
        index.add(TOP, &listing);
        index
    }

    /// Puts what was found into the folder it was found in. None if there is no room for it (over 4 billion bytes of names).
    pub fn add(&mut self, folder: Id, found: &Listing) -> Option<Range<Id>> {
        self.changes += 1;
        self.put(folder, found, &[])
    }

    /// As long as this stays the same, everything on the drives does, as far as anybody knows.
    pub fn changes(&self) -> u64 {
        self.changes
    }

    /// The same. `stayed` gives the old numbers of what was there before: its name is kept already.
    fn put(&mut self, folder: Id, found: &Listing, stayed: &[Option<Id>]) -> Option<Range<Id>> {
        let first = Id::try_from(self.entries.len()).ok()?;
        let end = Id::try_from(self.entries.len() + found.entries.len()).ok()?;
        let (names, plain) = (u32::try_from(self.names.len()).ok()?, u32::try_from(self.plain.len()).ok()?);
        u32::try_from(self.names.len() + found.names.len()).ok()?;
        u32::try_from(self.plain.len() + found.plain.len()).ok()?;
        if stayed.is_empty() {
            self.names.extend_from_slice(&found.names);
            self.plain.extend_from_slice(&found.plain);
        }
        let name_of = |e: &Entry| &found.names[e.name_at as usize..][..e.name_len as usize];
        // Tools put a file with this name in folders they can make again at any time.
        if found.entries.iter().any(|e| name_of(e) == b"CACHEDIR.TAG") {
            self.mark(folder, QUIET);
        }
        let from_above = self.get(folder).flags & PASSED_DOWN;
        let flags = |e: &Entry| {
            let name = name_of(e);
            // What is in a vault has names that say nothing, so nobody wants to find it.
            let of_a_tool = e.is(FOLDER) && (name.starts_with(b".") || name == b"node_modules" || name.ends_with(crate::lock::VAULT.as_bytes()));
            e.flags | from_above | if e.is(HIDDEN) { BURIED } else { 0 } | if of_a_tool { QUIET } else { 0 }
        };
        if stayed.is_empty() {
            self.entries.extend(found.entries.iter().map(|e| Entry { name_at: names + e.name_at, plain_at: plain + e.plain_at, parent: folder, flags: flags(e), ..*e }));
        } else {
            self.entries.reserve(found.entries.len());
            for (e, before) in found.entries.iter().zip(stayed) {
                let (name_at, plain_at) = match before {
                    Some(id) => (self.get(*id).name_at, self.get(*id).plain_at),
                    None => {
                        let at = (self.names.len() as u32, self.plain.len() as u32); // there is room, see above
                        self.names.extend_from_slice(name_of(e));
                        self.plain.extend_from_slice(found.plain_of(e));
                        at
                    }
                };
                self.entries.push(Entry { name_at, plain_at, parent: folder, flags: flags(e), ..*e });
            }
        }
        let into = &mut self.entries[folder as usize];
        (into.first, into.count) = (first, end - first);
        into.flags |= READ;
        if found.time > 0 {
            into.time = found.time; // until it is added up
        }
        Some(first..end)
    }

    pub fn mark(&mut self, id: Id, flag: u16) {
        self.entries[id as usize].flags |= flag;
    }

    pub fn unmark(&mut self, id: Id, flag: u16) {
        self.entries[id as usize].flags &= !flag;
    }

    /// Works out the size and date of every folder from what is in it. Can be run again at any time.
    pub fn add_up(&mut self) {
        // Newest dates are gathered apart first, so that an empty folder keeps its own.
        let mut newest = vec![0u64; self.entries.len()];
        for e in self.entries.iter_mut().filter(|e| e.is(FOLDER) && !e.is(GONE)) {
            e.size = 0;
            e.flags &= !PARTIAL;
        }
        let mut one = |entries: &mut Vec<Entry>, id: usize| {
            if newest[id] > 0 {
                entries[id].time = newest[id];
            }
            let Entry { size, parent, time, flags, .. } = entries[id];
            let up = parent as usize;
            entries[up].size += size;
            if flags & HIDDEN == 0 {
                newest[up] = newest[up].max(time);
            }
            if flags & (CLOSED | PARTIAL) != 0 {
                entries[up].flags |= PARTIAL;
            }
        };
        if self.ordered {
            (1..self.entries.len()).rev().for_each(|id| one(&mut self.entries, id));
        } else {
            let mut line = vec![TOP];
            let mut at = 0;
            while at < line.len() {
                line.extend(self.inside(line[at]));
                at += 1;
            }
            line[1..].iter().rev().for_each(|&id| one(&mut self.entries, id as usize));
        }
    }

    /// `replace` would have nothing to do.
    pub fn is_as_before(&self, folder: Id, found: &Listing) -> bool {
        let old = self.inside(folder);
        let e = self.get(folder);
        e.is(READ)
            && !e.is(CLOSED)
            && old.len() == found.entries.len()
            && old.zip(&found.entries).all(|(id, e)| {
                let ours = self.get(id);
                let theirs = &found.names[e.name_at as usize..][..e.name_len as usize];
                ours.flags & (NATURE | MOOD) == e.flags & (NATURE | MOOD) && (e.is(FOLDER) || (ours.size, ours.time) == (e.size, e.time)) && self.name(id) == theirs
            })
            && (found.time == 0 || e.time == found.time || self.shown(folder).next().is_some())
    }

    /// Puts what a folder holds now in place of what it held. Things that stayed keep their contents, so only
    /// new folders have to be read. None if there is no room for it.
    pub fn replace(&mut self, folder: Id, found: &Listing) -> Option<Change> {
        let old = self.inside(folder);
        let name_of = |e: &Entry| &found.names[e.name_at as usize..][..e.name_len as usize];
        let same = |id: Id, e: &Entry| self.get(id).flags & NATURE == e.flags & NATURE;
        let mut change = Change { any: false, unread: Vec::new() };

        // Mostly nothing came or went, and only sizes and dates are different.
        if self.get(folder).is(READ) && old.len() == found.entries.len() && old.clone().zip(&found.entries).all(|(id, e)| self.name(id) == name_of(e) && same(id, e)) {
            for (id, e) in old.zip(&found.entries) {
                let ours = &mut self.entries[id as usize];
                if ours.flags & MOOD != e.flags & MOOD {
                    ours.flags = ours.flags & !MOOD | e.flags & MOOD;
                    change.any = true;
                }
                // It was seen before, but whoever saw it did not go in.
                if ours.flags & (FOLDER | LINK | READ | CLOSED) == FOLDER {
                    change.unread.push(id);
                }
                if !e.is(FOLDER) && (ours.size, ours.time) != (e.size, e.time) {
                    (ours.size, ours.time) = (e.size, e.time);
                    change.any = true;
                }
            }
            if found.time > 0 && self.get(folder).time != found.time && self.shown(folder).next().is_none() {
                self.entries[folder as usize].time = found.time;
                change.any = true;
            }
            if change.any {
                self.changes += 1;
                self.add_up_from(folder);
            }
            return Some(change);
        }

        let mut stayed = self.stayed(old.clone(), found);
        stayed.iter_mut().zip(&found.entries).for_each(|(before, e)| *before = before.filter(|&id| same(id, e)));
        let new = self.put(folder, found, &stayed)?;
        self.ordered &= old.is_empty();
        for (id, before) in new.zip(stayed) {
            let goes_deeper = self.get(id).flags & (FOLDER | LINK) == FOLDER;
            let Some(before) = before else {
                if goes_deeper {
                    change.unread.push(id);
                }
                continue;
            };
            if goes_deeper {
                let Entry { size, time, first, count, flags, .. } = *self.get(before);
                for kid in self.inside(before) {
                    self.entries[kid as usize].parent = id;
                }
                let into = &mut self.entries[id as usize];
                (into.size, into.first, into.count) = (size, first, count);
                into.flags |= flags & (CLOSED | PARTIAL | READ | QUIET);
                if count > 0 {
                    into.time = time;
                }
                if flags & (READ | CLOSED) == 0 {
                    change.unread.push(id);
                }
            }
            let e = &mut self.entries[before as usize];
            (e.first, e.count) = (id, LEADS_ON);
            e.flags |= GONE;
            self.gone += 1;
        }
        let mut lost: Vec<Id> = old.filter(|&id| !self.get(id).is(GONE)).collect();
        if let Some(mut heard) = self.heard.take() {
            heard.note(self, folder, lost.iter().copied());
            self.heard = Some(heard);
        }
        while let Some(id) = lost.pop() {
            lost.extend(self.inside(id));
            let e = &mut self.entries[id as usize];
            e.count = 0;
            e.flags |= GONE;
            self.gone += 1;
        }
        change.any = true;
        self.changes += 1;
        self.add_up_from(folder);
        Some(change)
    }

    /// For everything that was found, the thing that had the same name in the folder before.
    fn stayed(&self, old: Range<Id>, found: &Listing) -> Vec<Option<Id>> {
        // A drive gives a folder in nearly the same order every time. So walking along both finds almost all, and only
        // the rest has to be looked up. No two things in a folder have the same name, so both ways find the same.
        const AHEAD: u32 = 8;
        let (mut stayed, mut new, mut passed) = (Vec::with_capacity(found.entries.len()), Vec::new(), Vec::new());
        let mut at = old.start;
        for (n, e) in found.entries.iter().enumerate() {
            let name = found.name_of(e);
            let before = (at..old.end.min(at + AHEAD)).find(|&id| self.name(id) == name);
            match before {
                Some(id) => {
                    passed.extend(at..id);
                    at = id + 1;
                }
                None => new.push(n),
            }
            stayed.push(before);
        }
        passed.extend(at..old.end);
        if !new.is_empty() && !passed.is_empty() {
            let was: HashMap<&[u8], Id> = passed.into_iter().map(|id| (self.name(id), id)).collect();
            for n in new {
                stayed[n] = was.get(found.name_of(&found.entries[n])).copied();
            }
        }
        stayed
    }

    /// Adds up one folder again, and every folder it is in.
    pub fn add_up_from(&mut self, folder: Id) {
        let mut id = folder;
        loop {
            let (mut size, mut newest, mut partial) = (0, 0, 0);
            for e in self.inside(id).map(|kid| self.get(kid)) {
                size += e.size;
                if !e.is(HIDDEN) {
                    newest = newest.max(e.time);
                }
                if e.is(CLOSED | PARTIAL) {
                    partial = PARTIAL;
                }
            }
            let e = &mut self.entries[id as usize];
            e.size = size;
            e.flags = e.flags & !PARTIAL | partial;
            if newest > 0 {
                e.time = newest;
            }
            if id == TOP {
                return;
            }
            id = e.parent;
        }
    }

    /// The number a thing has now. None if it is not there any more.
    pub fn now(&self, id: Id) -> Option<Id> {
        let mut id = id;
        loop {
            let e = self.entries.get(id as usize)?;
            if !e.is(GONE) {
                return Some(id);
            }
            if e.count != LEADS_ON {
                return None;
            }
            id = e.first;
        }
    }

    /// Worth cleaning up: more than a third is leftovers.
    pub fn is_messy(&self) -> bool {
        self.gone * 3 > self.entries.len() && self.gone > 1000
    }

    /// Throws the leftovers out. Every thing gets a new number: the answer gives, for each old number, the new one.
    pub fn tidy(&mut self) -> Vec<Option<Id>> {
        let (fresh, to) = self.tidied();
        *self = Index { heard: self.heard.take(), ..fresh };
        to
    }

    /// The same as a new list, so that this one can be looked at all the while.
    pub fn tidied(&self) -> (Index, Vec<Option<Id>>) {
        let alive = self.entries.len() - self.gone;
        let mut to: Vec<Option<Id>> = vec![None; self.entries.len()];
        let mut fresh = Index { entries: Vec::with_capacity(alive), names: Vec::new(), plain: Vec::new(), gone: 0, ordered: true, turns: self.turns, changes: self.changes, heard: None };
        let mut from = Vec::with_capacity(alive);
        fresh.entries.push(*self.get(TOP));
        from.push(TOP);
        to[0] = Some(TOP);
        let mut at = 0;
        while at < from.len() {
            let first = from.len() as Id;
            for id in self.inside(from[at]) {
                to[id as usize] = Some(from.len() as Id);
                from.push(id);
                let (name, plain) = (self.name(id), self.plain(id));
                fresh.entries.push(Entry { parent: at as Id, name_at: fresh.names.len() as u32, plain_at: fresh.plain.len() as u32, ..*self.get(id) });
                fresh.names.extend_from_slice(name);
                fresh.plain.extend_from_slice(plain);
            }
            fresh.entries[at].first = first;
            at += 1;
        }
        for id in 0..self.entries.len() as Id {
            if to[id as usize].is_none() {
                to[id as usize] = self.now(id).and_then(|id| to[id as usize]);
            }
        }
        (fresh, to)
    }

    /// The thing with this name in a folder. Big and small letters may differ, as Windows allows.
    pub fn child(&self, folder: Id, name: &[u16]) -> Option<Id> {
        let (mut exact, mut plain) = (Vec::new(), Vec::new());
        names::push(name, &mut exact);
        names::push_plain(name, &mut plain);
        let mut alike = None;
        for id in self.inside(folder) {
            if self.name(id) == exact {
                return Some(id);
            }
            if alike.is_none() && self.plain(id) == plain {
                alike = Some(id);
            }
        }
        alike
    }

    /// The thing at a path such as `C:\Users\Me`, if we have it.
    pub fn lookup(&self, path: &[u16]) -> Option<Id> {
        let (place, rest) = self.place_of(path)?;
        rest.split(|&c| c == 92).filter(|part| !part.is_empty()).try_fold(place, |at, part| self.child(at, part))
    }

    /// The place at the top that a path begins with, and the rest of the path.
    pub(crate) fn place_of<'a>(&self, path: &'a [u16]) -> Option<(Id, &'a [u16])> {
        // The places at the top may be whole paths themselves.
        self.inside(TOP).find_map(|id| {
            let mut name = Vec::new();
            names::wide(self.name(id), &mut name);
            let rest = path.strip_prefix(&name[..])?;
            matches!(rest.first(), None | Some(92)).then_some((id, rest))
        })
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.len() <= 1
    }

    pub fn get(&self, id: Id) -> &Entry {
        &self.entries[id as usize]
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// Everything directly in a folder, in the order the drive gave it.
    pub fn inside(&self, folder: Id) -> Range<Id> {
        let e = self.get(folder);
        if e.count == LEADS_ON { 0..0 } else { e.first..e.first + e.count }
    }

    /// Whether it is somewhere in this folder, however deep.
    pub fn is_within(&self, mut id: Id, folder: Id) -> bool {
        while id != TOP {
            id = self.get(id).parent;
            if id == folder {
                return true;
            }
        }
        false
    }

    /// How many files and how many folders are in a folder, all the way down. It stops at `most`, and then says true.
    /// Hidden ones only count if `hidden` says so.
    pub fn deep(&self, folder: Id, hidden: bool, most: usize) -> (usize, usize, bool) {
        let (mut line, mut files, mut folders) = (vec![folder], 0, 0);
        while let Some(at) = line.pop() {
            for id in self.inside(at) {
                let e = self.get(id);
                if !hidden && e.is(HIDDEN) {
                    continue;
                }
                if e.flags & (FOLDER | LINK) == FOLDER {
                    folders += 1;
                    line.push(id);
                } else {
                    files += 1;
                }
            }
            if files + folders >= most {
                return (files, folders, true);
            }
        }
        (files, folders, false)
    }

    /// The same, without what is hidden.
    pub fn shown(&self, folder: Id) -> impl Iterator<Item = Id> + '_ {
        self.inside(folder).filter(|&id| !self.get(id).is(HIDDEN))
    }

    /// The exact name, as `names` keeps it.
    pub fn name(&self, id: Id) -> &[u8] {
        let e = self.get(id);
        &self.names[e.name_at as usize..][..e.name_len as usize]
    }

    /// The name in small letters without accents, for finding.
    pub fn plain(&self, id: Id) -> &[u8] {
        self.plain_of(self.get(id))
    }

    pub(crate) fn plain_of(&self, e: &Entry) -> &[u8] {
        &self.plain[e.plain_at as usize..][..e.plain_len as usize]
    }

    /// The full path in the form Windows takes for names of any length, such as `\\?\C:\Users\`.
    pub fn path(&self, id: Id) -> Vec<u16> {
        let mut line = Vec::with_capacity(16);
        let mut at = id;
        while at != TOP {
            line.push(at);
            at = self.get(at).parent;
        }
        let mut path: Vec<u16> = r"\\?\".encode_utf16().collect();
        for &id in line.iter().rev() {
            names::wide(self.name(id), &mut path);
            if self.get(id).is(FOLDER) {
                path.push(92);
            }
        }
        path
    }

    /// Bytes of memory the index takes.
    pub fn memory(&self) -> usize {
        self.entries.capacity() * size_of::<Entry>() + self.names.capacity() + self.plain.capacity()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_tools_made_is_quiet() {
        let (mut index, mut found) = (Index::new(&["C:"]), Listing::default());
        let push = |found: &mut Listing, name: &str, flags| found.push(&name.encode_utf16().collect::<Vec<_>>(), 1, 1, flags);
        [(".git", FOLDER), ("node_modules", FOLDER), ("target", FOLDER), ("Photos", FOLDER), (".notes", 0), ("My.vault", FOLDER)].iter().for_each(|(n, f)| push(&mut found, n, *f));
        index.add(1, &found);
        found.clear();
        ["CACHEDIR.TAG", "made.o"].iter().for_each(|n| push(&mut found, n, 0));
        let made = index.add(4, &found).unwrap();
        assert_eq!((2..8).filter(|&id| index.get(id).is(QUIET)).collect::<Vec<_>>(), [2, 3, 4, 7]);
        assert!(made.clone().all(|id| index.get(id).is(QUIET)));
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    #[test]
    fn sizes_and_paths() {
        let mut index = Index::new(&["C:", r"D:\"]);
        assert_eq!(index.inside(TOP), 1..3);
        let mut found = Listing::default();
        found.push(&wide("Work"), 0, 5, FOLDER);
        found.push(&wide("a.txt"), 10, 6, 0);
        assert_eq!(index.add(1, &found), Some(3..5));
        found.clear();
        found.push(&wide("Plan é.docx"), 7, 8, 0);
        found.push(&wide("Old"), 0, 8, FOLDER);
        assert_eq!(index.add(3, &found), Some(5..7));
        for _ in 0..2 {
            index.add_up(); // twice must give the same answer
            assert_eq!([0, 1, 2, 3, 4, 6].map(|id| index.get(id).size), [17, 17, 0, 7, 10, 0]);
        }
        assert_eq!(String::from_utf16(&index.path(5)).unwrap(), r"\\?\C:\Work\Plan é.docx");
        assert_eq!(String::from_utf16(&index.path(2)).unwrap(), r"\\?\D:\");
        assert_eq!(index.plain(5), b"plan e.docx");
        assert_eq!(index.inside(6), 0..0);
        assert_eq!(index.get(3).time, 8); // a folder is as new as the newest thing in it
        assert_eq!(index.lookup(&wide(r"C:\work\plan É.docx")), Some(5));
        assert_eq!((index.lookup(&wide(r"C:\Work\no")), index.lookup(&wide(r"D:\")), index.lookup(&wide("X:"))), (None, Some(2), None));
    }

    /// Changes folders at random many times, and checks after every change that the index says the same as one made fresh.
    #[test]
    fn changes_leave_the_same_as_reading_it_all_again() {
        #[derive(Clone)]
        struct Thing(String, u64, u64, bool, Vec<Thing>); // name, size, time, folder, inside
        fn listing(things: &[Thing]) -> Listing {
            let mut found = Listing::default();
            things.iter().for_each(|t| found.push(&wide(&t.0), if t.3 { 0 } else { t.1 }, t.2, if t.3 { FOLDER } else { 0 }));
            found
        }
        fn fill(index: &mut Index, id: Id, things: &[Thing]) {
            let ids = index.add(id, &listing(things)).unwrap();
            ids.zip(things).filter(|(_, t)| t.3).for_each(|(id, t)| fill(index, id, &t.4));
        }
        fn whole(index: &Index) -> Vec<(Vec<u16>, u64, u16)> {
            let mut line = vec![1];
            let mut all = Vec::new();
            while let Some(id) = line.pop() {
                line.extend(index.inside(id));
                assert!(index.inside(id).all(|kid| index.get(kid).parent == id && !index.get(kid).is(GONE)));
                all.push((index.path(id), index.get(id).size, index.get(id).flags));
            }
            all.sort();
            all
        }
        let mut seed = 12345u64;
        let mut roll = move |most: usize| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as usize % most
        };
        let folder = |n: usize| Thing(format!("folder {n}"), 0, 1, true, Vec::new());
        let mut real = vec![folder(1), Thing("a".into(), 5, 5, false, Vec::new())];
        let mut index = Index::new(&["C:"]);
        fill(&mut index, 1, &real);
        index.add_up();
        for step in 0..3000 {
            // Walk to some folder, change one thing in it, and tell the index about that folder only.
            let (mut here, mut id) = (&mut real, 1);
            while roll(3) > 0 {
                let deeper: Vec<usize> = (0..here.len()).filter(|&i| here[i].3).collect();
                if deeper.is_empty() { break }
                let i = deeper[roll(deeper.len())];
                id = index.child(id, &wide(&here[i].0)).unwrap();
                here = &mut here[i].4;
            }
            let n = here.len();
            match roll(5) {
                0 if n > 0 => { here.remove(roll(n)); }
                1 if n > 0 => { let t = &mut here[roll(n)]; (t.1, t.2) = (roll(99) as u64, roll(99) as u64); }
                2 => { let mut f = folder(1000 + step); f.4.push(Thing("deep".into(), 7, 7, false, Vec::new())); here.insert(roll(n + 1), f); }
                _ => here.insert(roll(n + 1), Thing(format!("file {step}"), roll(99) as u64, roll(99) as u64, false, Vec::new())),
            }
            let here = here.clone();
            let change = index.replace(id, &listing(&here)).unwrap();
            for new in change.unread {
                let i = here.iter().position(|t| wide(&t.0).as_slice() == index.path(new).split(|&c| c == 92).rev().nth(1).unwrap()).unwrap();
                let got = index.replace(new, &listing(&here[i].4)).unwrap();
                assert!(got.unread.is_empty());
            }
            if step % 100 == 0 {
                let mut again = Index::new(&["C:"]);
                fill(&mut again, 1, &real);
                again.add_up();
                assert_eq!(whole(&index), whole(&again), "step {step}");
                if step % 700 == 0 {
                    let marked = (1..index.len() as Id).filter(|&id| !index.get(id).is(GONE)).map(|id| (id, index.path(id))).collect::<Vec<_>>();
                    let to = index.tidy();
                    marked.iter().for_each(|(id, path)| assert_eq!(&index.path(to[*id as usize].unwrap()), path));
                    assert_eq!(index.len(), marked.len() + 1);
                }
                index.add_up(); // the long way round must agree too
                assert_eq!(whole(&index), whole(&again), "step {step}, added up");
            }
        }
    }

    #[test]
    fn old_numbers_lead_on() {
        let mut index = Index::new(&["C:"]);
        let mut found = Listing::default();
        found.push(&wide("a"), 1, 1, 0);
        found.push(&wide("b"), 2, 2, 0);
        index.add(1, &found);
        found.push(&wide("c"), 3, 3, 0);
        index.replace(1, &found).unwrap();
        found.clear();
        found.push(&wide("b"), 2, 2, 0);
        index.replace(1, &found).unwrap();
        assert_eq!(index.now(2), None);
        assert_eq!(index.now(3).map(|id| index.name(id).to_vec()), Some(b"b".to_vec()));
        assert_eq!(index.get(1).size, 2);
    }

    #[test]
    fn hidden_things_are_counted_but_not_shown() {
        let mut index = Index::new(&["C:"]);
        let mut found = Listing::default();
        found.push(&wide("AppData"), 0, 1, FOLDER | HIDDEN);
        found.push(&wide("a"), 1, 5, 0);
        index.add(1, &found);
        found.clear();
        found.push(&wide("inside"), 10, 99, 0);
        index.add(2, &found);
        index.add_up();
        assert!(index.get(4).is(BURIED) && !index.get(4).is(HIDDEN));
        assert_eq!((index.shown(1).collect::<Vec<_>>(), index.get(1).size, index.get(1).time), (vec![3], 11, 5));
    }
}
