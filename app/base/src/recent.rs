//! What Windows itself noted about the files that were opened lately: where each was, how big, and which number the
//! drive gave it. It is only read. So something is known even about files that went before anybody watched.

use crate::office;
use crate::pdf::windows_letter;
use std::collections::HashMap;
use std::path::Path;

/// A file or folder that was opened once.
#[derive(Clone, Debug, PartialEq)]
pub struct Used {
    /// Where it was, such as `C:\Users\Me\plan.txt`.
    pub path: Vec<u16>,
    pub folder: bool,
    /// As they were when it was opened.
    pub size: u64,
    pub time: u64,
    /// The number its drive gave it, or 0.
    pub number: u64,
    /// When it was opened last, as far as it is known.
    pub used: u64,
}

/// All that Windows noted for this person, each place once.
pub fn recent() -> Vec<Used> {
    std::env::var_os("APPDATA").map(|at| recent_in(&Path::new(&at).join(r"Microsoft\Windows\Recent"))).unwrap_or_default()
}

pub fn recent_in(folder: &Path) -> Vec<Used> {
    let mut found: HashMap<Vec<u16>, Used> = HashMap::new();
    for at in [folder.to_path_buf(), folder.join("AutomaticDestinations"), folder.join("CustomDestinations")] {
        for file in std::fs::read_dir(at).into_iter().flatten().flatten() {
            let Ok(about) = file.metadata() else { continue };
            if !about.is_file() || about.len() > 16 << 20 {
                continue;
            }
            use std::os::windows::fs::MetadataExt;
            let Ok(bytes) = std::fs::read(file.path()) else { continue };
            // One alone was written when the file was opened. The lists of the apps hold many, each with a date of its own.
            let own = file.path().extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")).then(|| about.last_write_time());
            for one in pointers(&bytes) {
                let used = own.unwrap_or(one.used);
                let key = one.path.iter().map(|&c| if c < 128 { (c as u8).to_ascii_lowercase() as u16 } else { c }).collect();
                let one = Used { used, ..one };
                let old = found.entry(key).or_insert_with(|| one.clone());
                if one.used > old.used {
                    *old = one;
                }
            }
        }
    }
    found.into_values().collect()
}

/// Every pointer to a file in here, whatever they are packed in.
fn pointers(bytes: &[u8]) -> Vec<Used> {
    if bytes.starts_with(&office::START) {
        return office::parts(bytes).iter().filter_map(|part| pointer(part)).collect();
    }
    let starts = bytes.windows(20).enumerate().filter(|(_, w)| *w == START).map(|(at, _)| at);
    starts.filter_map(|at| pointer(&bytes[at..])).collect()
}

const START: [u8; 20] = [0x4C, 0, 0, 0, 1, 0x14, 2, 0, 0, 0, 0, 0, 0xC0, 0, 0, 0, 0, 0, 0, 0x46];

/// One of them. The form is public: MS-SHLLINK.
fn pointer(data: &[u8]) -> Option<Used> {
    let n2 = |at: usize| Some(u16::from_le_bytes(*data.get(at..)?.first_chunk()?) as usize);
    let n4 = |at: usize| Some(u32::from_le_bytes(*data.get(at..)?.first_chunk()?) as usize);
    let n8 = |at: usize| Some(u64::from_le_bytes(*data.get(at..)?.first_chunk()?));
    if !data.starts_with(&START) {
        return None;
    }
    let (flags, attributes) = (n4(20)?, n4(24)?);
    let (mut at, mut number) = (76, 0);
    if flags & 1 != 0 {
        let end = at + 2 + n2(at)?;
        at += 2;
        // The way there, folder by folder. Each may have a note at its end that says which number it has.
        while at + 2 < end {
            let long = n2(at)?;
            if long < 2 {
                break;
            }
            let one = data.get(at..at + long)?;
            number = one.len().checked_sub(2).and_then(|last| {
                let from = u16::from_le_bytes(*one[last..].first_chunk()?) as usize;
                let note = one.get(from..).filter(|n| n.len() > 28 && n[4..8] == [4, 0, 0xEF, 0xBE])?;
                (u16::from_le_bytes([note[2], note[3]]) >= 7).then(|| u64::from_le_bytes(*note[20..].first_chunk().unwrap()))
            }).unwrap_or(0);
            at += long;
        }
        at = end;
    }
    if flags & 2 == 0 {
        return None;
    }
    // Where it is on a drive of this PC. Places on another PC are not of interest here.
    let info = data.get(at..at.checked_add(n4(at)?)?)?;
    let i4 = |at: usize| Some(u32::from_le_bytes(*info.get(at..)?.first_chunk()?) as usize);
    if i4(8)? & 1 == 0 {
        return None;
    }
    let wide = |from: usize| Some(info.get(from..)?.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).take_while(|&c| c != 0).collect::<Vec<u16>>());
    let narrow = |from: usize| Some(info.get(from..)?.iter().take_while(|&&c| c != 0).map(|&c| windows_letter(c)).collect::<String>().encode_utf16().collect::<Vec<u16>>());
    let path = if i4(4)? >= 0x24 { [wide(i4(28)?)?, wide(i4(32)?)?].concat() } else { [narrow(i4(16)?)?, narrow(i4(24)?)?].concat() };
    let good = matches!(&path[..], [_, 58, 92, _, ..]) && path.last() != Some(&92);
    let folder = attributes & 0x10 != 0;
    good.then_some(Used { path, folder, size: if folder { 0 } else { n4(52)? as u64 }, time: n8(44)?, number, used: n8(36)?.max(n8(44)?) })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Made by hand after the public form, with a note on the last part of the way.
    fn made(path: &str, number: u64) -> Vec<u8> {
        let mut out = START.to_vec();
        out.extend([3u32, 0x20].iter().flat_map(|n| n.to_le_bytes())); // it has a way and a place
        out.extend([5u64, 6, 7].iter().flat_map(|n| n.to_le_bytes())); // made, opened, written
        out.extend(1234u32.to_le_bytes());
        out.resize(76, 0);
        let mut note = vec![40u8, 0, 9, 0, 4, 0, 0xEF, 0xBE];
        note.resize(20, 0);
        note.extend(number.to_le_bytes());
        note.resize(38, 0);
        note.extend([10, 0]);
        let mut item = vec![50u8, 0];
        item.resize(10, 1);
        item.extend(&note);
        out.extend((item.len() as u16 + 2).to_le_bytes());
        out.extend(item);
        out.extend([0, 0]);
        let mut place: Vec<u8> = [0u32, 0x24, 1, 0, 0, 0, 0, 36, 0].iter().flat_map(|n| n.to_le_bytes()).collect();
        place.extend(path.encode_utf16().chain([0]).flat_map(|c| c.to_le_bytes()));
        let end = place.len() as u32;
        place.extend([0, 0]);
        place[32..36].copy_from_slice(&end.to_le_bytes());
        let long = place.len() as u32;
        place[..4].copy_from_slice(&long.to_le_bytes());
        out.extend(place);
        out
    }

    #[test]
    fn what_windows_noted() {
        let one = made(r"D:\Work\plan æ.txt", 77);
        let want = Used { path: r"D:\Work\plan æ.txt".encode_utf16().collect(), folder: false, size: 1234, time: 7, number: 77, used: 7 };
        assert_eq!(pointer(&one), Some(want.clone()));
        // Some apps keep many behind each other.
        assert_eq!(pointers(&[&b"head"[..], &one, b"..", &one].concat()), [want.clone(), want]);
        // Whatever is cut off or damaged is left out, and never does harm.
        for cut in 0..one.len() {
            let _ = pointer(&one[..cut]);
            let mut bad = one.clone();
            bad[cut] ^= 0xFF;
            let _ = pointer(&bad);
        }
        assert!(pointer(&made(r"\\pc\share\a.txt", 1)).is_none());
    }
}
