//! What Windows knows about one file: how big a photo is, which camera took it, whose it is, and who may change it.

use super::*;
use crate::Facts;

const ITEM_2: Guid = Guid(0x7E9FB0D3, 0x919F, 0x4307, [0xAB, 0x2E, 0x9B, 0x18, 0x60, 0x31, 0x0C, 0x93]);

/// The name of one fact: a group and a number.
#[repr(C)]
struct Key(Guid, u32);

const IMAGE: Guid = Guid(0x6444048F, 0x4C8B, 0x11D1, [0x8B, 0x70, 0x08, 0x00, 0x36, 0xB1, 0x1A, 0x03]);
const VIDEO: Guid = Guid(0x64440491, 0x4C8B, 0x11D1, [0x8B, 0x70, 0x08, 0x00, 0x36, 0xB1, 0x1A, 0x03]);
const SOUND: Guid = Guid(0x64440490, 0x4C8B, 0x11D1, [0x8B, 0x70, 0x08, 0x00, 0x36, 0xB1, 0x1A, 0x03]);
const PHOTO: Guid = Guid(0x14B81DA1, 0x0135, 0x4D31, [0x96, 0xD9, 0x6C, 0xBF, 0xC9, 0x67, 0x1A, 0x99]);
const SUMMARY: Guid = Guid(0xF29F85E0, 0x4FF9, 0x1068, [0xAB, 0x91, 0x08, 0x00, 0x2B, 0x27, 0xB3, 0xD9]);

#[link(name = "advapi32")]
unsafe extern "system" {
    fn GetNamedSecurityInfoW(name: *const u16, kind: u32, which: u32, owner: *mut *const c_void, group: *mut *const c_void, list: *mut *const Rules, audit: *mut *const c_void, all: *mut Handle) -> u32;
    fn GetAce(list: *const Rules, n: u32, rule: *mut *const Rule) -> i32;
    fn LookupAccountSidW(computer: *const u16, who: *const c_void, name: *mut u16, name_len: *mut u32, domain: *mut u16, domain_len: *mut u32, kind: *mut u32) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LocalFree(memory: Handle) -> Handle;
}

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoTaskMemFree(memory: *mut c_void);
}

#[repr(C)]
struct Rules {
    version: u8,
    zero: u8,
    bytes: u16,
    count: u16,
    zero_too: u16,
}

/// Behind it comes who it is about.
#[repr(C)]
struct Rule {
    kind: u8,
    flags: u8,
    bytes: u16,
    may: u32,
}

/// Asks Windows. With `inside`, the file itself is read a little. Takes a moment, so never on the thread of a window.
pub fn facts_of(path: &[u16], inside: bool) -> Facts {
    let mut facts = Facts::default();
    let file: Vec<u16> = path.iter().copied().chain([0]).collect();
    // SAFETY: the text ends in 0, slots and forms are as documented, and every object is checked and given back.
    unsafe {
        who(&file, &mut facts);
        if !inside {
            return facts;
        }
        CoInitializeEx(null_mut(), 6);
        let mut item = null_mut();
        let Some(item) = Shared::take(SHCreateItemFromParsingName(file.as_ptr(), null_mut(), &ITEM_2, &mut item), item) else { return facts };
        // Slots of IShellItem2: 15 for a time, 17 for text, 18 for a number, 19 for a long one.
        let number = |key: Key| {
            let mut n = 0u32;
            (call!(item.0, 18, (*const Key, *mut u32) -> i32, &key, &mut n) >= 0).then_some(n).filter(|&n| n > 0)
        };
        let long = |key: Key| {
            let mut n = 0u64;
            (call!(item.0, 19, (*const Key, *mut u64) -> i32, &key, &mut n) >= 0).then_some(n).filter(|&n| n > 0)
        };
        let text = |key: Key| {
            let mut words: *mut u16 = null_mut();
            if call!(item.0, 17, (*const Key, *mut *mut u16) -> i32, &key, &mut words) < 0 || words.is_null() {
                return None;
            }
            let len = (0..1000).position(|i| *words.add(i) == 0).unwrap_or(1000);
            let got = String::from_utf16_lossy(std::slice::from_raw_parts(words, len)).trim().to_string();
            CoTaskMemFree(words.cast());
            Some(got).filter(|t| !t.is_empty())
        };
        facts.wide_high = number(Key(IMAGE, 3)).zip(number(Key(IMAGE, 4))).or_else(|| number(Key(VIDEO, 3)).zip(number(Key(VIDEO, 4))));
        facts.long = long(Key(SOUND, 3));
        facts.maker = text(Key(PHOTO, 271));
        facts.camera = text(Key(PHOTO, 272));
        let mut taken = 0u64;
        if call!(item.0, 15, (*const Key, *mut u64) -> i32, &Key(PHOTO, 36867), &mut taken) >= 0 && taken > 0 {
            facts.taken = Some(taken);
        }
        facts.author = text(Key(SUMMARY, 4));
        facts.title = text(Key(SUMMARY, 2));
    }
    facts
}

/// Whose it is, and the names of all who may write into it.
unsafe fn who(file: &[u16], facts: &mut Facts) {
    const FILE: u32 = 1;
    const OWNER_AND_LIST: u32 = 1 | 4;
    // To put new things in, or everything.
    const WRITES: u32 = 0x2 | 0x1000_0000 | 0x4000_0000;
    const ONLY_FOR_WHAT_IS_INSIDE: u8 = 8;
    let (mut owner, mut list, mut all) = (null(), null(), null_mut());
    // SAFETY: the text ends in 0, and the places to write to are ours. What Windows gives lives until `all` is freed.
    unsafe {
        if GetNamedSecurityInfoW(file.as_ptr(), FILE, OWNER_AND_LIST, &mut owner, null_mut(), &mut list, null_mut(), &mut all) != 0 {
            return;
        }
        facts.owner = (!owner.is_null()).then(|| name_of(owner)).flatten();
        if !list.is_null() {
            let mut not = Vec::new();
            for n in 0..(*list).count.min(100) as u32 {
                let mut rule = null();
                if GetAce(list, n, &mut rule) == 0 || (*rule).flags & ONLY_FOR_WHAT_IS_INSIDE != 0 || (*rule).may & WRITES == 0 || (*rule).kind > 1 {
                    continue;
                }
                if let Some(name) = name_of(rule.add(1).cast()) {
                    // 0 lets somebody, 1 keeps somebody out, and that counts more.
                    let to = if (*rule).kind == 0 { &mut facts.may } else { &mut not };
                    if !to.contains(&name) {
                        to.push(name);
                    }
                }
            }
            facts.may.retain(|name| !not.contains(name));
        }
        LocalFree(all);
    }
}

/// # Safety
/// `who` is a living number of an account, as Windows keeps them.
unsafe fn name_of(who: *const c_void) -> Option<String> {
    let (mut name, mut domain, mut name_len, mut domain_len, mut kind) = ([0u16; 257], [0u16; 257], 256, 256, 0);
    // SAFETY: the spaces are ours and passed with less than their true length.
    let found = unsafe { LookupAccountSidW(null(), who, name.as_mut_ptr(), &mut name_len, domain.as_mut_ptr(), &mut domain_len, &mut kind) };
    (found != 0 && name_len > 0).then(|| String::from_utf16_lossy(&name[..(name_len as usize).min(256)]))
}

#[cfg(test)]
mod tests {
    #[test]
    fn what_a_photo_tells() {
        let at = std::env::temp_dir().join(format!("speed-files-test-photo-{}.jpg", std::process::id()));
        std::fs::write(&at, include_bytes!("made-up.jpg")).unwrap();
        let facts = super::facts_of(&at.to_str().unwrap().encode_utf16().collect::<Vec<_>>(), true);
        std::fs::remove_file(&at).unwrap();
        assert_eq!((facts.wide_high, facts.maker.as_deref(), facts.camera.as_deref(), facts.long), (Some((24, 16)), Some("Made Up"), Some("Made Up X100"), None));
        // 4 May 2026, in tenths of a microsecond since 1601, and the clock may be up to a day off elsewhere in the world.
        let days = facts.taken.unwrap() / 864_000_000_000;
        assert!((155_350..=155_352).contains(&days), "{days}");
    }

    #[test]
    fn whose_it_is() {
        let at = std::env::temp_dir().join(format!("speed-files-test-facts-{}.txt", std::process::id()));
        std::fs::write(&at, "made up").unwrap();
        let facts = super::facts_of(&at.to_str().unwrap().encode_utf16().collect::<Vec<_>>(), true);
        std::fs::remove_file(&at).unwrap();
        assert!(facts.owner.is_some() && !facts.may.is_empty() && facts.wide_high.is_none(), "{facts:?}");
        let gone: Vec<u16> = r"C:\there is no such file 7c1".encode_utf16().collect();
        assert_eq!(super::facts_of(&gone, true), Default::default());
    }
}
