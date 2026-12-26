//! Finds names anywhere on the PC.

use crate::index::{BURIED, Entry, FOLDER, GONE, Id, Index, LINK, QUIET, TOP};
use crate::names;
use std::cmp::Reverse;

pub struct Hits {
    /// How many there are in all, also when only the best are given.
    pub total: usize,
    /// The best ones, best first.
    pub best: Vec<Id>,
    /// Nothing had just that name, so these are only close to it.
    pub close: bool,
}

/// Best first: the whole name, with or without its ending, then names that start with it, then those where every word
/// typed starts a word, then the rest. Those that need the name of a folder they are in come last.
/// Newer things win within each of those. What belongs to Windows and to apps comes after the person's own things.
type Rank = (bool, u8, Reverse<u64>, Id);

/// What else has to be true for a thing to count.
#[derive(Clone, Copy, Default)]
pub struct Sift<'a> {
    /// Hidden things count too, and what is inside them.
    pub hidden: bool,
    pub only: Option<&'a Only<'a>>,
    /// The folder that is open. Of two that fit as well, the one in there comes first.
    pub near: Option<Id>,
}

/// Asked for things whose name fits already.
pub type Only<'a> = dyn Fn(Id, &Entry) -> bool + Sync + 'a;

impl Sift<'_> {
    /// What never counts, whatever its name is.
    fn never(&self) -> u16 {
        if self.hidden { GONE } else { BURIED | GONE }
    }
}

/// What was typed, taken apart.
struct Asked {
    /// All of it, without what must not be there.
    whole: Vec<u8>,
    words: Vec<Vec<u8>>,
    not: Vec<Vec<u8>>,
}

impl Asked {
    /// Words in quotes stay together: `"old plans"`. A minus says what must not be in the name: `plans -old`.
    fn new(typed: &str) -> Asked {
        let mut plain = Vec::new();
        names::push_plain(&typed.trim().encode_utf16().collect::<Vec<_>>(), &mut plain);
        let (mut words, mut not) = (Vec::new(), Vec::new());
        let mut rest = &plain[..];
        while let Some(from) = rest.iter().position(|b| !b.is_ascii_whitespace()) {
            rest = &rest[from..];
            let minus = rest[0] == b'-' && rest.get(1).is_some_and(|b| !b.is_ascii_whitespace());
            rest = &rest[minus as usize..];
            let quoted = rest.first() == Some(&34);
            rest = &rest[quoted as usize..];
            let end = rest.iter().position(|&b| if quoted { b == 34 } else { b.is_ascii_whitespace() || b == 34 }).unwrap_or(rest.len());
            let word = rest[..end].trim_ascii().to_vec();
            rest = &rest[(end + quoted as usize).min(rest.len())..];
            if !word.is_empty() {
                if minus { not.push(word) } else { words.push(word) }
            }
        }
        // The same word twice asks for nothing more.
        let mut n = 0;
        while n < words.len() {
            if words[..n].contains(&words[n]) { drop(words.remove(n)) } else { n += 1 }
        }
        // Alone it leaves nothing to look for, so then it is a name that starts with a minus.
        if words.is_empty() {
            words = not.drain(..).map(|word| [b"-", &word[..]].concat()).collect();
        }
        let whole = if not.is_empty() && !plain.contains(&34) { plain } else { words.join(&b' ') };
        words.truncate(MOST_WORDS);
        Asked { whole, words, not }
    }
}

impl Asked {
    /// The letters of each word; see `names::letters`.
    fn letters(&self) -> Vec<u32> {
        self.words.iter().map(|w| names::letters(&w.iter().copied().filter(|&b| b != b'*').collect::<Vec<_>>())).collect()
    }
}

#[derive(Clone, Copy, PartialEq)]
enum How {
    /// Every word is in the name.
    Name,
    /// At least one is in the name, and the others in names of folders it is in.
    Folders,
    /// One mistake in each longer word is forgiven.
    Close,
}

/// Each word is one bit of a number, and one bit is needed for something else.
const MOST_WORDS: usize = 63;

/// With fewer than this, the names of folders are looked at as well.
const FEW: usize = 30;

/// Every word typed must be somewhere in the name. Big and small letters and accents make no difference.
/// A word with a `*` in it is what the whole name looks like: `*.jpg` ends with .jpg, and `IMG*` starts with IMG.
/// If hardly anything fits, the folders something is in count too, and in the end what is only close.
pub fn find(index: &Index, typed: &str, most: usize) -> Hits {
    find_only(index, typed, most, Sift::default())
}

pub fn find_only(index: &Index, typed: &str, most: usize, sift: Sift) -> Hits {
    let asked = Asked::new(typed);
    if asked.words.is_empty() {
        return Hits { total: 0, best: Vec::new(), close: false };
    }
    let mut hits = look(index, &asked, most, sift, How::Name);
    if hits.total < FEW && asked.words.len() > 1 {
        hits = look(index, &asked, most, sift, How::Folders);
    }
    if hits.total == 0 && asked.words.iter().any(|w| forgives(w)) {
        hits = look(index, &asked, most, sift, How::Close);
    }
    hits
}

fn look(index: &Index, asked: &Asked, most: usize, sift: Sift, how: How) -> Hits {
    let entries = index.entries();
    let threads = if entries.len() < 20_000 { 1 } else { std::thread::available_parallelism().map_or(1, |n| n.get()) };
    let size = entries.len().div_ceil(threads);
    let above = if how == How::Folders { words_above(index, asked) } else { Vec::new() };
    let above = &above[..];
    let parts: Vec<(usize, Vec<Rank>)> = std::thread::scope(|s| {
        let jobs: Vec<_> = entries.chunks(size).enumerate().map(|(i, part)| s.spawn(move || look_at(index, part, (i * size) as Id, asked, most, sift, how, above))).collect();
        jobs.into_iter().map(|j| j.join().expect("finding stopped half way")).collect()
    });
    let total = parts.iter().map(|p| p.0).sum();
    let mut best: Vec<Rank> = parts.into_iter().flat_map(|p| p.1).collect();
    best.sort_unstable();
    best.truncate(most);
    if let Some(near) = sift.near.filter(|&near| near != TOP) {
        best.sort_by_cached_key(|r| (r.0, r.1, !index.is_within(r.3, near)));
    }
    Hits { total, best: best.into_iter().map(|r| r.3).collect(), close: how == How::Close && total > 0 }
}

fn look_at(index: &Index, part: &[Entry], from: Id, asked: &Asked, most: usize, sift: Sift, how: How, above: &[u64]) -> (usize, Vec<Rank>) {
    let Asked { whole, words, not } = asked;
    let (mut total, mut best, never) = (0, Vec::new(), sift.never());
    let own = asked.letters();
    // Once there are more than enough, nothing worse than this has to be kept.
    let mut worst: Option<Rank> = None;
    let letters = own.iter().fold(0, |all, l| all | l);
    // The name has no such letter at all: then it cannot be in there, and nobody has to look.
    let word_in = |e: &Entry, name: &[u8], n: usize| e.letters & own[n] == own[n] && has(name, &words[n]);
    for (i, e) in part.iter().enumerate() {
        if e.is(never) || (how == How::Name && e.letters & letters != letters) {
            continue;
        }
        let (id, name) = (from + i as Id, index.plain_of(e));
        let fits = match how {
            How::Name => words.iter().all(|w| has(name, w)),
            How::Folders => {
                let missing = !above[e.parent as usize] & ((1 << words.len()) - 1);
                match missing {
                    0 => (0..words.len()).any(|n| word_in(e, name, n)),
                    _ => (0..words.len()).filter(|n| missing >> n & 1 == 1).all(|n| word_in(e, name, n)),
                }
            }
            How::Close => own.iter().all(|own| (own & !e.letters).count_ones() <= 1) && words.iter().enumerate().all(|(n, w)| word_in(e, name, n) || (forgives(w) && is_close(name, w))),
        };
        if !fits || id == TOP || not.iter().any(|w| has(name, w)) || sift.only.is_some_and(|only| !only(id, e)) {
            continue;
        }
        total += 1;
        if worst.is_some_and(|worst| (e.is(QUIET), if name.starts_with(whole) { 0 } else { 3 }) > (worst.0, worst.1) && how != How::Close) {
            continue;
        }
        let rank = match () {
            _ if how == How::Close => 0,
            _ if name == whole => 0,
            _ if !e.is(FOLDER) && name.starts_with(whole) && name[whole.len()] == b'.' && !name[whole.len() + 1..].contains(&b'.') => 1,
            _ if name.starts_with(whole) => 2,
            _ if words.iter().all(|w| starts_a_word(name, w)) => 3,
            _ if how == How::Name || words.iter().all(|w| has(name, w)) => 4,
            _ => 5,
        };
        let rank = (e.is(QUIET), rank, Reverse(e.time), id);
        if worst.is_some_and(|worst| rank > worst) {
            continue;
        }
        best.push(rank);
        // Never keep more than we can show, however many match.
        if best.len() >= most.max(1024) * 2 {
            worst = Some(*best.select_nth_unstable(most).1);
            best.truncate(most);
        }
    }
    (total, best)
}

/// Whether a word is in a name. One with a `*` has to look like all of it.
fn has(name: &[u8], word: &[u8]) -> bool {
    if word.contains(&b'*') { looks_like(name, word) } else { place(name, word).is_some() }
}

/// For every folder, which words are in its name or in one of those it is in, as one bit for each word.
fn words_above(index: &Index, asked: &Asked) -> Vec<u64> {
    const KNOWN: u64 = 1 << MOST_WORDS;
    let (mut above, own, mut line) = (vec![0u64; index.len()], asked.letters(), Vec::new());
    above[TOP as usize] = KNOWN;
    for (id, _) in index.entries().iter().enumerate().filter(|(_, e)| e.is(FOLDER)) {
        let mut at = id as Id;
        // Nearly always the one it is in is known already.
        while above[at as usize] & KNOWN == 0 {
            line.push(at);
            at = index.get(at).parent;
        }
        while let Some(at) = line.pop() {
            let e = index.get(at);
            let name = index.plain_of(e);
            let here = own.iter().zip(&asked.words).enumerate().filter(|(_, (own, word))| e.letters & **own == **own && has(name, word)).fold(0, |all, (n, _)| all | 1u64 << n);
            above[at as usize] = above[e.parent as usize] | here | KNOWN;
        }
    }
    above
}

/// Whether a word can begin here.
fn begins(name: &[u8], at: usize) -> bool {
    at == 0 || (name[at - 1] < 0x80 && !name[at - 1].is_ascii_alphanumeric())
}

fn starts_a_word(name: &[u8], word: &[u8]) -> bool {
    let mut from = 0;
    while let Some(at) = place(&name[from..], word) {
        if begins(name, from + at) {
            return true;
        }
        from += at + 1;
    }
    false
}

/// In short words, one mistake makes another word, and too much would fit. An ending such as .jpg does not make a word long.
/// And with one digit changed, a number is another number.
fn forgives(word: &[u8]) -> bool {
    let end = word.iter().rposition(|&b| b == b'.').unwrap_or(word.len());
    !word.iter().any(|&b| b == b'*' || b.is_ascii_digit()) && word[..end].iter().filter(|&&b| b & 0xC0 != 0x80).count() >= 4
}

/// Whether some word in the name starts like this, with one letter wrong, missing, too many, or two the wrong way round.
fn is_close(name: &[u8], word: &[u8]) -> bool {
    // How many bytes the letter here has.
    let len = |text: &[u8], at: usize| 1 + text[at + 1..].iter().take_while(|&&b| b & 0xC0 == 0x80).count();
    (0..name.len()).filter(|&at| begins(name, at)).any(|at| {
        let name = &name[at..];
        // Nearly every word is ruled out by its first two letters.
        if let ([a, b, ..], [x, y, ..]) = (name, word)
            && (a | b | x | y) < 0x80
            && a != x
            && a != y
            && b != x
            && b != y
        {
            return false;
        }
        let mut same = name.iter().zip(word).take_while(|(a, b)| a == b).count();
        while same > 0 && ((same < name.len() && name[same] & 0xC0 == 0x80) || (same < word.len() && word[same] & 0xC0 == 0x80)) {
            same -= 1;
        }
        let (name, word) = (&name[same..], &word[same..]);
        if word.is_empty() || name.is_empty() {
            return word.is_empty() || word.len() == len(word, 0);
        }
        let (a, b) = (len(name, 0), len(word, 0));
        let swapped = || {
            let (Some(name_2), Some(word_2)) = (name.get(a..).filter(|n| !n.is_empty()), word.get(b..).filter(|w| !w.is_empty())) else { return false };
            let (a_2, b_2) = (len(name_2, 0), len(word_2, 0));
            name[..a] == word_2[..b_2] && word[..b] == name_2[..a_2] && name_2[a_2..].starts_with(&word_2[b_2..])
        };
        name[a..].starts_with(&word[b..]) || name.starts_with(&word[b..]) || name[a..].starts_with(word) || swapped()
    })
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
        let sifted = |hidden, only| find_only(&index, "plan", 9, Sift { hidden, only, near: None }).total;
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
        assert_eq!((find(&index, "plan", 9).total, find_only(&index, "plan", 9, Sift { hidden: true, ..Sift::default() }).total), (5, 6));
        let last = |most, until| newest(&index, most, until).into_iter().map(|id| names::text(index.name(id))).collect::<Vec<_>>();
        assert_eq!(last(2, 100), ["my replan.txt", "other"]);
        assert_eq!(last(2, 8), ["PLÁN 2026.xlsx", "plan 2025.xlsx"]);
        assert_eq!(find(&index, "a name longer than any of them, by far", 9).total, 0);
    }

    #[test]
    fn more_ways_to_ask() {
        let (mut index, mut found) = (Index::new(&["C:"]), Listing::default());
        let put = |found: &mut Listing, name: &str, time, flags| found.push(&name.encode_utf16().collect::<Vec<_>>(), 0, time, flags);
        [("Trip 2026", 1, FOLDER), ("Other", 1, FOLDER), ("old plans.txt", 5, 0), ("plans old.txt", 6, 0), ("plans.docx", 2, 0), ("plans for later.docx", 9, 0), ("replans plans.txt", 9, 0)].iter().for_each(|n| put(&mut found, n.0, n.1, n.2));
        index.add(1, &found);
        let at = |index: &Index, name: &str| (0..index.len() as Id).find(|&id| index.name(id) == name.as_bytes()).unwrap();
        for (folder, time) in [("Trip 2026", 3), ("Other", 8)] {
            let mut found = Listing::default();
            ["boat.jpg", "lighthouse.jpg", "මුහුද.jpg"].iter().for_each(|name| put(&mut found, name, time, 0));
            index.add(at(&index, folder), &found);
        }
        let names = |typed: &str| find(&index, typed, 9).best.into_iter().map(|id| names::text(index.name(id))).collect::<Vec<_>>();
        // A name without its ending is as good as the whole name.
        assert_eq!(names("plans")[..2], ["plans.docx", "plans for later.docx"]);
        assert_eq!(names("\"old plans\""), ["old plans.txt"]);
        assert_eq!(names("\"old pl"), ["old plans.txt"]);
        assert_eq!(names("plans -old -for -re"), ["plans.docx"]);
        assert_eq!(names("-").len(), 0);
        assert_eq!(names("plans -").len(), 0);
        // One word is the folder.
        let boats = find(&index, "trip boat", 9);
        assert_eq!((boats.total, boats.close, index.get(boats.best[0]).parent), (1, false, at(&index, "Trip 2026")));
        assert_eq!(names("trip 2026"), ["Trip 2026"]);
        // Near ones first, if they fit as well.
        let near = |folder| index.get(find_only(&index, "boat", 9, Sift { near: Some(at(&index, folder)), ..Sift::default() }).best[0]).parent;
        assert_eq!((near("Trip 2026"), near("Other")), (at(&index, "Trip 2026"), at(&index, "Other")));
        // One wrong, one missing, one too many, two the wrong way round, and the first one wrong.
        for typed in ["lighthousa", "lighthose", "lighthoouse", "lighthuose", "kighthouse", "lighthouseX", "ilghthouse"] {
            let hits = find(&index, typed, 9);
            assert_eq!((hits.total, hits.close), (2, true), "{typed}");
        }
        assert_eq!((names("lighthuose.jpg"), names("boat.txt").len(), names("trip 2027").len()), (vec!["lighthouse.jpg".to_string(); 2], 0, 0));
        assert_eq!((names("lgthouse").len(), names("bxat").len(), names("bot").len()), (0, 2, 0));
        assert_eq!((names("මුහඳද").len(), names("මඅහඳද").len(), names("මුහු").len(), names("මහුද").len()), (2, 0, 2, 2));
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
