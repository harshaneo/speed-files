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
    let by_plain = |a: &Id, b: &Id| index.plain(*a).cmp(index.plain(*b)).then_with(|| index.name(*a).cmp(index.name(*b)));
    match by {
        By::Name => return by_name(index, ids),
        By::Newest => ids.sort_unstable_by(|a, b| Reverse(index.get(*a).time).cmp(&Reverse(index.get(*b).time)).then_with(|| by_plain(a, b))),
        By::Biggest => ids.sort_unstable_by(|a, b| Reverse(index.get(*a).size).cmp(&Reverse(index.get(*b).size)).then_with(|| by_plain(a, b))),
    }
    ids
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
