//! The list packed into bytes, so that an app can keep it between starts.
//!
//! Nothing here touches a disk: the app that has the bytes decides where they are kept. Whatever comes back is
//! looked at with care. If one bit of it is wrong, it is not used at all, and the drives are read as on the first day.

use crate::index::{Entry, FOLDER, GONE, Id, Index, LINK, READ, TOP};
use crate::names;
use crate::windows::Reached;

/// Has the number of this way of packing in it. It must go up when anything here changes, and also when `index`
/// marks things in another way than before.
const HEAD: &[u8; 16] = b"speed.exe list 2";
const ENTRY: usize = 30;
/// In place of a length: the plain form is only the name in small letters.
const SMALL: u16 = u16::MAX;

/// A place at the top, such as `C:`, and the serial number of the drive.
pub type Mark = (String, u32);

pub struct Kept {
    pub index: Index,
    pub places: Vec<Mark>,
    /// For each of the places, up to where its journal is in the list already.
    pub reached: Vec<Reached>,
    /// When it was packed.
    pub time: u64,
}

/// Packs these places, as far as they were read. Leftovers stay behind, so it comes back tidy.
/// `reached` belongs to the places one by one, and may be shorter.
pub fn pack(index: &Index, places: &[Mark], reached: &[Reached], time: u64) -> Vec<u8> {
    let kept: Vec<(Id, &Mark, Reached)> = index
        .inside(TOP)
        .filter(|&id| index.get(id).is(READ))
        .filter_map(|id| {
            let at = places.iter().position(|p| p.0 == names::text(index.name(id)))?;
            Some((id, &places[at], reached.get(at).copied().unwrap_or_default()))
        })
        .collect();
    let mut out = HEAD.to_vec();
    out.reserve(index.len() * 64);
    out.extend(time.to_le_bytes());
    out.extend((kept.len() as u32).to_le_bytes());
    for (_, (name, serial), reached) in &kept {
        out.extend(serial.to_le_bytes());
        out.extend(reached.journal.to_le_bytes());
        out.extend(reached.next.to_le_bytes());
        out.extend((name.len() as u32).to_le_bytes());
        out.extend(name.as_bytes());
    }
    // The same order as in the index: a folder before what is in it, and that side by side. So it is enough to
    // say how many things each folder has.
    let mut line = vec![TOP];
    let sizes_at = out.len();
    out.extend([0; 12]);
    let (mut all_names, mut odd) = (Vec::with_capacity(index.names.len()), Vec::new());
    let mut at = 0;
    while at < line.len() {
        let id = line[at];
        let from = line.len();
        if id == TOP {
            line.extend(kept.iter().map(|k| k.0));
        } else {
            line.extend(index.inside(id));
        }
        let (e, name, plain) = (index.get(id), index.name(id), index.plain(id));
        let small = name.len() == plain.len() && name.iter().zip(plain).all(|(n, p)| n.to_ascii_lowercase() == *p);
        out.extend(e.size.to_le_bytes());
        out.extend(e.time.to_le_bytes());
        out.extend(((line.len() - from) as u32).to_le_bytes());
        out.extend(e.name_len.to_le_bytes());
        out.extend(if small { SMALL } else { e.plain_len }.to_le_bytes());
        out.extend(e.flags.to_le_bytes());
        out.extend(e.letters.to_le_bytes());
        all_names.extend_from_slice(name);
        if !small {
            odd.extend_from_slice(plain);
        }
        at += 1;
    }
    for (i, n) in [line.len(), all_names.len(), odd.len()].into_iter().enumerate() {
        out[sizes_at + i * 4..][..4].copy_from_slice(&(n as u32).to_le_bytes()); // the index has no room for more either
    }
    out.append(&mut all_names);
    out.append(&mut odd);
    let sum = sum(&out);
    out.extend(sum.to_le_bytes());
    out
}

/// The list again, or None if this is not exactly what `pack` made.
pub fn unpack(bytes: &[u8]) -> Option<Kept> {
    let (body, end) = bytes.split_last_chunk::<8>()?;
    if !body.starts_with(HEAD) || u64::from_le_bytes(*end) != sum(body) {
        return None;
    }
    let mut rest = Rest(&body[HEAD.len()..]);
    let time = u64::from_le_bytes(rest.some()?);
    let (mut places, mut reached) = (Vec::new(), Vec::new());
    for _ in 0..rest.number()? {
        let serial = rest.number()?;
        reached.push(Reached { journal: u64::from_le_bytes(rest.some()?), next: u64::from_le_bytes(rest.some()?) });
        let len = rest.number()?;
        places.push((std::str::from_utf8(rest.take(len as usize)?).ok()?.to_owned(), serial));
    }
    let (count, names_len, odd_len) = (rest.number()? as usize, rest.number()? as usize, rest.number()? as usize);
    let table = rest.take(count.checked_mul(ENTRY)?)?;
    let names = rest.take(names_len)?.to_vec();
    let mut odd = Rest(rest.take(odd_len)?);
    if !rest.0.is_empty() || count == 0 {
        return None;
    }

    let mut entries: Vec<Entry> = Vec::with_capacity(count);
    let mut plain = Vec::with_capacity(names_len + odd_len);
    let (mut name_at, mut next, mut parent) = (0usize, 1usize, 0usize);
    for (id, one) in table.as_chunks::<ENTRY>().0.iter().enumerate() {
        let mut one = Rest(one);
        let (size, time) = (u64::from_le_bytes(one.some()?), u64::from_le_bytes(one.some()?));
        let inside = one.number()?;
        let (name_len, plain_len, flags) = (u16::from_le_bytes(one.some()?), u16::from_le_bytes(one.some()?), u16::from_le_bytes(one.some()?));
        let letters = one.number()?;
        let name = names.get(name_at..name_at + usize::from(name_len))?;
        // Every thing is in a folder that came before it.
        if id >= next || flags & GONE != 0 || (inside > 0 && flags & (FOLDER | LINK) != FOLDER) {
            return None;
        }
        if id > 0 {
            while (entries[parent].first + entries[parent].count) as usize <= id {
                parent += 1;
            }
        }
        let good = match id {
            0 => name.is_empty() && inside as usize == places.len(),
            _ if parent == 0 => name == places[id - 1].0.as_bytes(),
            // A name can never lead somewhere else.
            _ => !matches!(name, b"" | b"." | b"..") && !name.iter().any(|c| matches!(c, 0 | b'/' | b'\\')),
        };
        if !good {
            return None;
        }
        let plain_at = plain.len();
        if plain_len == SMALL {
            plain.extend(name.iter().map(u8::to_ascii_lowercase));
        } else {
            plain.extend_from_slice(odd.take(usize::from(plain_len))?);
        }
        let plain_len = u16::try_from(plain.len() - plain_at).ok()?;
        entries.push(Entry { size, time, name_at: name_at as u32, plain_at: u32::try_from(plain_at).ok()?, parent: parent as Id, first: next as Id, count: inside, name_len, plain_len, flags, letters });
        name_at += usize::from(name_len);
        next += inside as usize;
        if next > count {
            return None;
        }
    }
    (entries.len() == count && next == count && name_at == names.len() && odd.0.is_empty()).then_some(Kept { index: Index { entries, names, plain, gone: 0, ordered: true, turns: 0, changes: 0, heard: None }, places, reached, time })
}

struct Rest<'a>(&'a [u8]);
impl<'a> Rest<'a> {
    fn take(&mut self, len: usize) -> Option<&'a [u8]> {
        let (one, rest) = self.0.split_at_checked(len)?;
        self.0 = rest;
        Some(one)
    }
    fn some<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.take(N)?.try_into().ok()
    }
    fn number(&mut self) -> Option<u32> {
        self.some().map(u32::from_le_bytes)
    }
}

/// One number for all the bytes. Any single damaged place always gives another number.
fn sum(bytes: &[u8]) -> u64 {
    let (words, last) = bytes.as_chunks::<8>();
    let mut end = [0; 8];
    end[..last.len()].copy_from_slice(last);
    words.iter().chain([&end]).fold(bytes.len() as u64, |sum, word| (sum.rotate_left(5) ^ u64::from_le_bytes(*word)).wrapping_mul(0x517C_C1B7_2722_0A95))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::{HIDDEN, Listing};

    fn made_up() -> Index {
        let mut index = Index::new(&["C:", "E:", "D:"]);
        let mut found = Listing::default();
        let push = |found: &mut Listing, name: &str, size, flags| found.push(&name.encode_utf16().collect::<Vec<_>>(), size, size + 5, flags);
        [("Photos", 0, FOLDER), ("Résumé.PDF", 7, 0), ("මගේ ගොනුව 😀.txt", 9, HIDDEN), ("empty", 0, FOLDER)].iter().for_each(|&(n, s, f)| push(&mut found, n, s, f));
        found.push(&[0x61, 0xD800, 0x62], 3, 3, 0);
        index.add(1, &found);
        found.clear();
        push(&mut found, "on the stick", 1, 0);
        index.add(2, &found);
        found.clear();
        (0..50).for_each(|n| push(&mut found, &format!("IMG {n}.jpg"), n, 0));
        index.add(4, &found);
        index.add(7, &Listing::default());
        index.add(3, &found);
        index.replace(3, &{
            let mut fewer = Listing::default();
            push(&mut fewer, "IMG 7.jpg", 70, 0);
            fewer
        });
        index.add_up();
        index
    }

    type Seen = (Vec<u16>, u64, u64, u16, Vec<u8>);
    fn whole(index: &Index, from: Id) -> Vec<Seen> {
        let mut line = vec![from];
        let mut all = Vec::new();
        while let Some(id) = line.pop() {
            line.extend(index.inside(id));
            let e = index.get(id);
            assert!(index.inside(id).all(|kid| index.get(kid).parent == id));
            all.push((index.path(id), e.size, e.time, e.flags, index.plain(id).to_vec()));
        }
        all
    }

    fn places() -> Vec<Mark> {
        vec![("C:".into(), 11), ("D:".into(), u32::MAX)]
    }

    #[test]
    fn it_comes_back_the_same() {
        let index = made_up();
        let far = Reached { journal: 5, next: 1 << 40 };
        let kept = unpack(&pack(&index, &places(), &[far], 99)).unwrap();
        assert_eq!((kept.time, &kept.places, &kept.reached[..]), (99, &places(), &[far, Reached::default()][..]));
        assert_eq!(whole(&kept.index, 1), whole(&index, 1));
        assert_eq!(whole(&kept.index, 2), whole(&index, 3)); // the stick between them was not to be kept
        assert_eq!(kept.index.len(), 1 + 2 + 5 + 50 + 1); // and no leftovers
        let nothing = unpack(&pack(&index, &[], &[], 1)).unwrap();
        assert_eq!((nothing.index.len(), nothing.places.len()), (1, 0));
    }

    #[test]
    fn any_damage_is_noticed() {
        let good = pack(&made_up(), &places(), &[], 99);
        assert!((0..good.len()).all(|end| unpack(&good[..end]).is_none()));
        assert!(unpack(&[&good[..], &[0]].concat()).is_none());
        for at in 0..good.len() {
            for bit in 0..8 {
                let mut bad = good.clone();
                bad[at] ^= 1 << bit;
                assert!(unpack(&bad).is_none(), "byte {at}, bit {bit}");
            }
        }
    }

    /// Even when the sum is right, wrong numbers are refused or at least harmless: every thing is reached exactly once.
    #[test]
    fn nonsense_with_a_right_sum_does_no_harm() {
        let good = pack(&made_up(), &places(), &[], 99);
        let mut seed = 7u64;
        let mut used = 0;
        for at in 0..good.len() - 8 {
            for _ in 0..6 {
                seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                let mut bad = good[..good.len() - 8].to_vec();
                bad[at] = (seed >> 40) as u8;
                bad.extend(sum(&bad).to_le_bytes());
                let Some(kept) = unpack(&bad) else { continue };
                used += 1;
                assert_eq!(whole(&kept.index, TOP).len(), kept.index.len());
            }
        }
        assert!(used > 100); // sizes and dates can be anything
    }
}
