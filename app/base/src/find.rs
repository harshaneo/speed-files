//! Finds names anywhere on the PC.

use crate::index::{BURIED, Entry, FOLDER, GONE, Id, Index, LINK, QUIET, TOP};
use crate::names;
use std::cmp::Reverse;

pub struct Hits {
    /// How many there are in all, also when only the best are given.
    pub total: usize,
    /// The best ones, best first.
    pub best: Vec<Id>,
}

/// Best first: the whole name, then names that start with it, then a word that starts with it, then the rest.
/// Newer things win within each of those. What belongs to Windows and to apps comes after the person's own things.
type Rank = (bool, u8, Reverse<u64>, Id);

/// What else has to be true for a thing to count.
#[derive(Clone, Copy, Default)]
pub struct Sift<'a> {
    /// Hidden things count too, and what is inside them.
    pub hidden: bool,
    pub only: Option<&'a Only<'a>>,
}

/// Asked for things whose name fits already.
pub type Only<'a> = dyn Fn(Id, &Entry) -> bool + Sync + 'a;

impl Sift<'_> {
    /// What never counts, whatever its name is.
    fn never(&self) -> u16 {
        if self.hidden { GONE } else { BURIED | GONE }
    }
}

/// Every word typed must be somewhere in the name. Big and small letters and accents make no difference.
/// A word with a `*` in it is what the whole name looks like: `*.jpg` ends with .jpg, and `IMG*` starts with IMG.
pub fn find(index: &Index, typed: &str, most: usize) -> Hits {
    find_only(index, typed, most, Sift::default())
}

pub fn find_only(index: &Index, typed: &str, most: usize, sift: Sift) -> Hits {
    let mut plain = Vec::new();
    names::push_plain(&typed.trim().encode_utf16().collect::<Vec<_>>(), &mut plain);
    let words: Vec<&[u8]> = plain.split(|b| b.is_ascii_whitespace()).filter(|w| !w.is_empty()).collect();
    if words.is_empty() {
        return Hits { total: 0, best: Vec::new() };
    }
    let entries = index.entries();
    let threads = if entries.len() < 20_000 { 1 } else { std::thread::available_parallelism().map_or(1, |n| n.get()) };
    let size = entries.len().div_ceil(threads);
    let parts: Vec<(usize, Vec<Rank>)> = std::thread::scope(|s| {
        let (plain, words) = (&plain[..], &words[..]);
        let jobs: Vec<_> = entries.chunks(size).enumerate().map(|(i, part)| s.spawn(move || look(index, part, (i * size) as Id, plain, words, most, sift))).collect();
        jobs.into_iter().map(|j| j.join().expect("finding stopped half way")).collect()
    });
    let total = parts.iter().map(|p| p.0).sum();
    let mut best: Vec<Rank> = parts.into_iter().flat_map(|p| p.1).collect();
    best.sort_unstable();
    best.truncate(most);
    Hits { total, best: best.into_iter().map(|r| r.3).collect() }
}

fn look(index: &Index, part: &[Entry], from: Id, whole: &[u8], words: &[&[u8]], most: usize, sift: Sift) -> (usize, Vec<Rank>) {
    let (mut total, mut best, never) = (0, Vec::new(), sift.never());
    let looks = words.iter().any(|w| w.contains(&b'*'));
    let letters = names::letters(&words.concat().into_iter().filter(|&b| b != b'*').collect::<Vec<_>>());
    let place = |name: &[u8], word: &[u8]| if looks && word.contains(&b'*') { looks_like(name, word).then_some(0) } else { place(name, word) };
    for (i, e) in part.iter().enumerate() {
        if e.letters & letters != letters || e.is(never) {
            continue;
        }
        let (id, name) = (from + i as Id, index.plain_of(e));
        let Some(at) = place(name, words[0]) else { continue };
        if id == TOP || !words[1..].iter().all(|w| place(name, w).is_some()) || sift.only.is_some_and(|only| !only(id, e)) {
            continue;
        }
        total += 1;
        let rank = if name == whole { 0 } else if name.starts_with(whole) { 1 } else if at == 0 || !name[at - 1].is_ascii_alphanumeric() { 2 } else { 3 };
        best.push((e.is(QUIET), rank, Reverse(e.time), id));
        // Never keep more than we can show, however many match.
        if best.len() >= most.max(1024) * 2 {
            best.select_nth_unstable(most);
            best.truncate(most);
        }
    }
    (total, best)
}

/// The files that changed last, newest first. Without what belongs to Windows and to apps, and without files that say
/// they are from after `until`: those were made while the clock was wrong, so nobody knows when that was.
pub fn newest(index: &Index, most: usize, until: u64) -> Vec<Id> {
    newest_only(index, most, until, Sift::default())
}

pub fn newest_only(index: &Index, most: usize, until: u64, sift: Sift) -> Vec<Id> {
    files_with_most(index, most, sift, QUIET, |e| if e.time > until { None } else { Some(e.time) })
}

/// The biggest files, biggest first. What belongs to Windows and to apps counts too, because it takes room as well.
pub fn biggest_only(index: &Index, most: usize, sift: Sift) -> Vec<Id> {
    files_with_most(index, most, sift, 0, |e| if e.size == 0 { None } else { Some(e.size) })
}

fn files_with_most(index: &Index, most: usize, sift: Sift, but: u16, number: impl Fn(&Entry) -> Option<u64>) -> Vec<Id> {
    let (mut best, never): (Vec<(Reverse<u64>, Id)>, u16) = (Vec::new(), sift.never() | but | FOLDER | LINK);
    // Once there are enough, whatever is less than the last of them need not be looked at any further.
    let mut least = 0;
    for (id, e) in index.entries().iter().enumerate() {
        if e.is(never) {
            continue;
        }
        let Some(number) = number(e).filter(|&n| n >= least) else { continue };
        if sift.only.is_some_and(|only| !only(id as Id, e)) {
            continue;
        }
        best.push((Reverse(number), id as Id));
        if best.len() >= most.max(1024) * 2 {
            best.select_nth_unstable(most);
            best.truncate(most);
            least = best.iter().map(|b| b.0.0).min().unwrap_or(0);
        }
    }
    best.sort_unstable();
    best.truncate(most);
    best.into_iter().map(|b| b.1).collect()
}

/// Whether the whole name is like this, where every `*` stands for anything or nothing.
fn looks_like(name: &[u8], word: &[u8]) -> bool {
    let mut parts = word.split(|&b| b == b'*');
    let Some(mut rest) = name.strip_prefix(parts.next().unwrap_or_default()) else { return false };
    let Some(last) = parts.next_back() else { return rest.is_empty() };
    for part in parts.filter(|p| !p.is_empty()) {
        let Some(at) = place(rest, part) else { return false };
        rest = &rest[at + part.len()..];
    }
    rest.ends_with(last)
}

/// Where `word` first is in `name`.
fn place(name: &[u8], word: &[u8]) -> Option<usize> {
    let last = name.len().checked_sub(word.len())?;
    let first = word[0];
    (0..=last).find(|&i| name[i] == first && &name[i..i + word.len()] == word)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::Listing;

    #[test]
    fn best_first() {
        let (mut index, mut found) = (Index::new(&["C:"]), Listing::default());
        let made = [("my replan.txt", 9), ("The Plan.docx", 1), ("Plan", 1), ("plan 2025.xlsx", 2), ("PLÁN 2026.xlsx", 3), ("other", 9)];
        made.iter().for_each(|(name, time)| found.push(&name.encode_utf16().collect::<Vec<_>>(), 0, *time, 0));
        index.add(1, &found);
        let names = |typed: &str, most| find(&index, typed, most).best.into_iter().map(|id| names::text(index.name(id))).collect::<Vec<_>>();
        assert_eq!(names("plan", 9), ["Plan", "PLÁN 2026.xlsx", "plan 2025.xlsx", "The Plan.docx", "my replan.txt"]);
        assert_eq!(names("  2026 plán ", 9), ["PLÁN 2026.xlsx"]);
        assert_eq!(names("plan", 1), ["Plan"]);
        assert_eq!(find(&index, "plan", 1).total, 5);
        assert_eq!(find(&index, "  ", 9).total, 0);
        let only = |id: Id, _: &Entry| index.name(id).ends_with(b".txt");
        let sifted = |hidden, only| find_only(&index, "plan", 9, Sift { hidden, only }).total;
        assert_eq!((sifted(false, Some(&only)), sifted(true, None)), (1, 5));
        let sorted = |typed: &str| {
            let mut all = names(typed, 9);
            all.sort();
            all
        };
        assert_eq!(sorted("*.xlsx"), ["PLÁN 2026.xlsx", "plan 2025.xlsx"]);
        assert_eq!(sorted("plan*"), ["PLÁN 2026.xlsx", "Plan", "plan 2025.xlsx"]);
        assert_eq!(sorted("*plan*.X* 2026"), ["PLÁN 2026.xlsx"]);
        assert_eq!(sorted("plan*plan"), [""; 0]);
        assert_eq!(sorted("*").len(), 7); // the drive as well
        let mut hidden = Listing::default();
        hidden.push(&"plan b.txt".encode_utf16().collect::<Vec<_>>(), 0, 5, crate::index::HIDDEN);
        index.add(2, &hidden);
        assert_eq!((find(&index, "plan", 9).total, find_only(&index, "plan", 9, Sift { hidden: true, only: None }).total), (5, 6));
        let last = |most, until| newest(&index, most, until).into_iter().map(|id| names::text(index.name(id))).collect::<Vec<_>>();
        assert_eq!(last(2, 100), ["my replan.txt", "other"]);
        assert_eq!(last(2, 8), ["PLÁN 2026.xlsx", "plan 2025.xlsx"]);
        assert_eq!(find(&index, "a name longer than any of them, by far", 9).total, 0);
    }

    #[test]
    fn many_threads_miss_nothing() {
        let (mut index, mut found) = (Index::new(&["C:"]), Listing::default());
        (0..50_001u64).for_each(|i| found.push(&format!("{}{i}", if i % 7 == 0 { "photo " } else { "note " }).encode_utf16().collect::<Vec<_>>(), 0, i, 0));
        index.add(1, &found);
        let hits = find(&index, "photo", 100);
        assert_eq!((hits.total, hits.best.len()), (7143, 100));
        assert!(hits.best.windows(2).all(|w| index.get(w[0]).time > index.get(w[1]).time));
        assert_eq!(index.get(hits.best[0]).time, 49_994);
        assert_eq!(newest(&index, 3, u64::MAX).into_iter().map(|id| index.get(id).time).collect::<Vec<_>>(), [50_000, 49_999, 49_998]);
    }
}
