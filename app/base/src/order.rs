//! Puts a folder in order: A to Z, newest or biggest.

use crate::index::{Id, Index};
use crate::{names, windows};
use std::cmp::{Ordering, Reverse};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum By {
    Name,
    Newest,
    Biggest,
}

/// Everything directly in the folder, in order. Things that are equal go by name, so the order is always the same.
pub fn sorted(index: &Index, folder: Id, by: By) -> Vec<Id> {
    sort(index, index.inside(folder).collect(), by)
}

/// The same for any things, wherever they are.
pub fn sort(index: &Index, mut ids: Vec<Id>, by: By) -> Vec<Id> {
    if by == By::Name {
        return by_name(index, ids);
    }
    // The numbers are kept at hand, so that most of the time nothing has to be looked up.
    let mut all: Vec<(Reverse<u64>, Id)> = ids.iter().map(|&id| (Reverse(number(index, id, by)), id)).collect();
    all.sort_unstable_by(|a, b| a.0.cmp(&b.0).then_with(|| by_plain(index, a.1, b.1)));
    ids.clear();
    ids.extend(all.into_iter().map(|one| one.1));
    ids
}

fn by_plain(index: &Index, a: Id, b: Id) -> std::cmp::Ordering {
    index.plain(a).cmp(index.plain(b)).then_with(|| index.name(a).cmp(index.name(b)))
}

/// The other way round, and the same once more is as it was. Things that are equal still go by name.
pub fn turn<T>(all: &mut [T], by: By, number: impl Fn(&T) -> u64) {
    all.reverse();
    if by != By::Name {
        all.chunk_by_mut(|a, b| number(a) == number(b)).for_each(<[T]>::reverse);
    }
}

/// What a thing is sorted by, if that is not its name.
pub fn number(index: &Index, id: Id, by: By) -> u64 {
    match by {
        By::Name => 0,
        By::Newest => index.get(id).time,
        By::Biggest => index.get(id).size,
    }
}

/// Something small about each of many things that stand close together in the index. It is worked out in the order
/// they stand there, and asked for in any other: jumping around in the whole index takes many times as long.
pub struct Near<T> {
    low: Id,
    all: Vec<T>,
}

impl<T: Copy> Near<T> {
    /// None if they are too far apart, or if there are none. `of` is asked about what is between them too.
    pub fn new(ids: impl Iterator<Item = Id>, of: impl Fn(Id) -> T) -> Option<Near<T>> {
        let (mut low, mut high, mut many) = (Id::MAX, 0, 0);
        ids.for_each(|id| (low, high, many) = (low.min(id), high.max(id), many + 1));
        (many > 0 && (high - low) as usize <= many * 4 + 1000).then(|| Near { low, all: (low..=high).map(of).collect() })
    }

    /// None for what is not near the others.
    pub fn get(&self, id: Id) -> Option<T> {
        self.all.get(id.checked_sub(self.low)? as usize).copied()
    }
}

/// What `number` says about each of them.
pub fn numbers(index: &Index, ids: &[Id], by: By) -> Vec<u64> {
    if by == By::Name {
        return vec![0; ids.len()];
    }
    match Near::new(ids.iter().copied(), |id| number(index, id, by)) {
        Some(near) => ids.iter().map(|&id| near.get(id).unwrap_or_default()).collect(),
        None => ids.iter().map(|&id| number(index, id, by)).collect(),
    }
}

/// The same answer as `sort`, but sooner if most of them were in this order before. `was` is that order: the numbers
/// things had in the index then, and what `number` said about them. It may have other things in it too.
pub fn sort_again(index: &Index, ids: Vec<Id>, by: By, was: impl Iterator<Item = (Id, u64)> + Clone) -> Vec<Id> {
    let Some(now) = Near::new(was.clone().map(|w| w.0), |id| index.now(id)) else { return sort(index, ids, by) };
    let Some(numbers) = Near::new(ids.iter().copied(), |id| number(index, id, by)) else { return sort(index, ids, by) };
    let low = numbers.low;
    let mut left = vec![false; numbers.all.len()];
    ids.iter().for_each(|&id| left[(id - low) as usize] = true);
    let mut old = Vec::with_capacity(ids.len());
    // Names do not change. So whatever still has the same size or date is in the right order already, and only the
    // rest needs a place.
    old.extend(was.filter_map(|(id, was)| {
        let id = now.get(id).flatten()?;
        (numbers.get(id) == Some(was) && std::mem::take(&mut left[(id - low) as usize])).then_some(id)
    }));
    let new: Vec<Id> = ids.iter().copied().filter(|&id| left[(id - low) as usize]).collect();
    if new.len() * 32 > ids.len() {
        return sort(index, ids, by);
    }
    let (mut mine, mut theirs, mut wide, mut works) = (Vec::new(), Vec::new(), Vec::new(), true);
    let mut key = |id: Id, into: &mut Vec<u8>| {
        (into.clear(), wide.clear());
        names::wide(index.name(id), &mut wide);
        works &= windows::sort_key(&wide, into);
    };
    let places: Vec<(usize, Id)> = sort(index, new, by)
        .into_iter()
        .map(|id| {
            if by != By::Name {
                let mine = number(index, id, by);
                let place = old.partition_point(|&other| Reverse(number(index, other, by)).cmp(&Reverse(mine)).then_with(|| by_plain(index, other, id)).is_lt());
                return (place, id);
            }
            key(id, &mut mine);
            let place = old.partition_point(|&other| {
                key(other, &mut theirs);
                theirs.cmp(&mine).then_with(|| index.name(other).cmp(index.name(id))).is_lt()
            });
            (place, id)
        })
        .collect();
    if !works {
        return sort(index, ids, by);
    }
    let (mut all, mut from) = (Vec::with_capacity(ids.len()), 0);
    for (place, id) in places {
        all.extend_from_slice(&old[from..place]);
        all.push(id);
        from = place;
    }
    all.extend_from_slice(&old[from..]);
    all
}

/// One name's sort key. The first eight bytes are kept at hand, because they settle most comparisons.
struct Keyed {
    start: u64,
    id: Id,
    at: u32,
    len: u32,
    part: u32,
}

fn by_name(index: &Index, ids: Vec<Id>) -> Vec<Id> {
    let threads = if ids.len() < 1000 { 1 } else { std::thread::available_parallelism().map_or(1, |n| n.get()) };
    // Asking Windows for the keys is the slow part, so the names are shared out.
    let parts: Vec<Option<(Vec<Keyed>, Vec<u8>)>> = if threads == 1 {
        vec![keys(index, &ids, 0)]
    } else {
        std::thread::scope(|s| {
            let jobs: Vec<_> = ids.chunks(ids.len().div_ceil(threads)).enumerate().map(|(part, ids)| s.spawn(move || keys(index, ids, part as u32))).collect();
            jobs.into_iter().map(|j| j.join().ok().flatten()).collect()
        })
    };
    let Some(parts) = parts.into_iter().collect::<Option<Vec<_>>>() else {
        // Windows would not give the keys. The plain names still give a sensible order.
        let mut ids = ids;
        ids.sort_unstable_by(|a, b| index.plain(*a).cmp(index.plain(*b)).then_with(|| index.name(*a).cmp(index.name(*b))));
        return ids;
    };
    let (mut all, bytes): (Vec<Keyed>, Vec<Vec<u8>>) = parts.into_iter().fold((Vec::new(), Vec::new()), |(mut all, mut bytes), (k, b)| {
        all.extend(k);
        bytes.push(b);
        (all, bytes)
    });
    let key = |k: &Keyed| &bytes[k.part as usize][k.at as usize..][..k.len as usize];
    let compare = |a: &Keyed, b: &Keyed| -> Ordering { a.start.cmp(&b.start).then_with(|| key(a).cmp(key(b))).then_with(|| index.name(a.id).cmp(index.name(b.id))) };
    all.sort_unstable_by(compare);
    all.into_iter().map(|k| k.id).collect()
}

fn keys(index: &Index, ids: &[Id], part: u32) -> Option<(Vec<Keyed>, Vec<u8>)> {
    let (mut keyed, mut bytes, mut wide) = (Vec::with_capacity(ids.len()), Vec::with_capacity(ids.len() * 64), Vec::new());
    for &id in ids {
        let at = bytes.len();
        wide.clear();
        names::wide(index.name(id), &mut wide);
        if !windows::sort_key(&wide, &mut bytes) {
            return None;
        }
        let key = &bytes[at..];
        let mut start = [0; 8];
        let n = key.len().min(8);
        start[..n].copy_from_slice(&key[..n]);
        keyed.push(Keyed { start: u64::from_be_bytes(start), id, at: u32::try_from(at).ok()?, len: key.len() as u32, part });
    }
    Some((keyed, bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::Listing;

    fn folder(things: &[(&str, u64, u64)]) -> Index {
        let (mut index, mut found) = (Index::new(&["C:"]), Listing::default());
        things.iter().for_each(|(name, size, time)| found.push(&name.encode_utf16().collect::<Vec<_>>(), *size, *time, 0));
        index.add(1, &found);
        index
    }
    fn shown(index: &Index, by: By) -> Vec<String> {
        sorted(index, 1, by).into_iter().map(|id| names::text(index.name(id))).collect()
    }

    #[test]
    fn names_go_the_way_people_expect() {
        let index = folder(&[("file 10", 0, 0), ("File 2", 0, 0), ("file 1", 0, 0), ("zebra", 0, 0), ("Édith", 0, 0), ("eel", 0, 0), ("Eagle", 0, 0)]);
        assert_eq!(shown(&index, By::Name), ["Eagle", "Édith", "eel", "file 1", "File 2", "file 10", "zebra"]);
    }

    #[test]
    fn newest_and_biggest() {
        let index = folder(&[("b", 5, 1), ("a", 5, 9), ("c", 8, 9)]);
        assert_eq!(shown(&index, By::Newest), ["a", "c", "b"]);
        assert_eq!(shown(&index, By::Biggest), ["c", "a", "b"]);
    }

    #[test]
    fn the_other_way_round() {
        let index = folder(&[("b", 5, 1), ("a", 5, 9), ("c", 8, 9), ("d", 5, 3)]);
        let turned = |by: By| {
            let mut ids = sorted(&index, 1, by);
            turn(&mut ids, by, |&id| number(&index, id, by));
            let names: String = ids.iter().map(|&id| names::text(index.name(id))).collect();
            turn(&mut ids, by, |&id| number(&index, id, by));
            assert_eq!(ids, sorted(&index, 1, by));
            names
        };
        // Those as big or as old as each other stay from A to Z.
        assert_eq!([By::Name, By::Newest, By::Biggest].map(turned), ["dcba", "bdac", "abdc"]);
    }

    #[test]
    fn sorting_again_gives_the_same() {
        let name = |i: u64| format!("{} {}", ["Photo", "É", "file", "e"][i as usize % 4], i * 7919 % 997);
        let made = |from: u64, to: u64| (from..to).map(|i| (name(i), i * 31 % 50, i * 17 % 40)).collect::<Vec<_>>();
        let listing = |things: &[(String, u64, u64)]| {
            let mut found = Listing::default();
            things.iter().for_each(|(n, s, t)| found.push(&n.encode_utf16().collect::<Vec<_>>(), *s, *t, 0));
            found
        };
        // Some left, some came, and one got another size and date.
        for (from, to) in [(0, 900), (3, 900), (0, 915), (10, 910), (0, 1), (700, 990)] {
            let mut index = Index::new(&["C:"]);
            index.add(1, &listing(&made(0, 900)));
            let orders = [By::Name, By::Newest, By::Biggest].map(|by| (by, sorted(&index, 1, by).into_iter().map(|id| (id, number(&index, id, by))).collect::<Vec<_>>()));
            let mut after = made(from, to);
            let last = after.len() - 1;
            (after[last].1, after[last].2) = (77, 77);
            index.replace(1, &listing(&after)).unwrap();
            for (by, was) in orders {
                let again = sort_again(&index, index.inside(1).collect(), by, was.iter().copied());
                assert_eq!(again, sorted(&index, 1, by), "{by:?} {from} {to}");
            }
        }
    }

    #[test]
    fn many_threads_give_the_same_order_as_one() {
        let made: Vec<(String, u64, u64)> = (0..5000u64).map(|i| (format!("Photo {} {}", i * 7919 % 5000, ["é", "e", "E"][i as usize % 3]), i, i)).collect();
        let index = folder(&made.iter().map(|(n, s, t)| (n.as_str(), *s, *t)).collect::<Vec<_>>());
        let many = sorted(&index, 1, By::Name);
        let (mut all, bytes) = keys(&index, &index.inside(1).collect::<Vec<_>>(), 0).unwrap();
        let key = |k: &Keyed| &bytes[k.at as usize..][..k.len as usize];
        all.sort_by(|a, b| key(a).cmp(key(b)).then_with(|| index.name(a.id).cmp(index.name(b.id))));
        assert_eq!(many, all.iter().map(|k| k.id).collect::<Vec<_>>());
        let mut once = many.clone();
        once.sort_unstable();
        once.dedup();
        assert_eq!(once.len(), 5000);
    }
}
