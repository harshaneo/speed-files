//! Places that have no drive letter: phones and cameras on a cable, and the shared folders of another PC.
//! Windows' own shell knows them, so it is asked. Every call here only asks for information.
#![allow(unsafe_code)]

use std::ffi::c_void;
use std::ptr::{null, null_mut};

type Object = *mut c_void;

#[repr(C)]
struct Guid(u32, u16, u16, [u8; 8]);

#[repr(C)]
struct Key(Guid, u32);

#[link(name = "shell32")]
unsafe extern "system" {
    fn SHGetKnownFolderItem(which: *const Guid, flags: u32, token: *mut c_void, kind: *const Guid, item: *mut Object) -> i32;
    fn SHCreateItemFromParsingName(name: *const u16, context: *mut c_void, kind: *const Guid, item: *mut Object) -> i32;
}

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoInitializeEx(reserved: *mut c_void, how: u32) -> i32;
    fn CoUninitialize();
    fn CoTaskMemFree(memory: *mut c_void);
}

const THIS_PC: Guid = Guid(0x0AC0_837C, 0xBBF8, 0x452A, [0x85, 0x0D, 0x79, 0xD0, 0x8E, 0x66, 0x7C, 0xA7]);
const ITEM: Guid = Guid(0x7E9F_B0D3, 0x919F, 0x4307, [0xAB, 0x2E, 0x9B, 0x18, 0x60, 0x31, 0x0C, 0x93]); // IShellItem2
const ITEMS: Guid = Guid(0x7062_9033, 0xE363, 0x4A28, [0xA5, 0x67, 0x0D, 0xB7, 0x80, 0x06, 0xE6, 0xD7]); // IEnumShellItems
const LIST_THEM: Guid = Guid(0x94F6_0519, 0x2850, 0x4924, [0xAA, 0x5A, 0xD1, 0x5E, 0x84, 0x86, 0x80, 0x39]); // BHID_EnumItems
const ABOUT_FILES: [u8; 8] = [0xA5, 0xF1, 0x02, 0x60, 0x8C, 0x9E, 0xEB, 0xAC];
const SIZE: Key = Key(Guid(0xB725_F130, 0x47EF, 0x101A, ABOUT_FILES), 12);
const CHANGED: Key = Key(Guid(0xB725_F130, 0x47EF, 0x101A, ABOUT_FILES), 14);
const FILE_NAME: Key = Key(Guid(0x41CF_5AE0, 0xF75A, 0x4806, [0xBD, 0x87, 0x59, 0xC7, 0xD9, 0x24, 0x8E, 0xB9]), 100);

const SHOWN_NAME: i32 = 0;
const FULL_NAME: i32 = 0x8002_8000u32 as i32;
const IS_FOLDER: u32 = 0x2000_0000;
const HAS_A_PATH: u32 = 0x4000_0000;
const IS_STREAM: u32 = 0x0040_0000;

/// One thing that Windows' shell shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Seen {
    pub name: Vec<u16>,
    /// What Windows calls it. Only good for giving it back to Windows.
    pub real: Vec<u16>,
    pub folder: bool,
    pub size: u64,
    pub time: u64,
}

/// A thread that is ready for the shell, for as long as this lives.
struct Ready(bool);

impl Ready {
    fn new() -> Ready {
        // SAFETY: may be called on any thread. It is undone below, but only if it worked.
        Ready(unsafe { CoInitializeEx(null_mut(), 0x2 | 0x4) } >= 0)
    }
}

impl Drop for Ready {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: belongs to the call that worked, on the same thread: `Ready` never leaves its function.
            unsafe { CoUninitialize() };
        }
    }
}

struct Com(Object);

impl Com {
    /// The function in this place of the object's table.
    /// SAFETY: the caller names the true shape of the function there.
    unsafe fn slot<F: Copy>(&self, n: usize) -> F {
        // SAFETY: every COM object starts with a pointer to its table of functions, and `F` is one pointer wide.
        unsafe { *(*self.0.cast::<*const F>()).add(n) }
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: slot 2 of every COM object is Release. We held it once and let go of it once.
        unsafe { self.slot::<unsafe extern "system" fn(Object) -> u32>(2)(self.0) };
    }
}

fn got(error: i32, object: Object) -> Result<Com, u32> {
    if error < 0 || object.is_null() { Err(error as u32) } else { Ok(Com(object)) }
}

/// Takes the words Windows made, and gives their memory back.
fn words(text: *mut u16) -> Vec<u16> {
    if text.is_null() {
        return Vec::new();
    }
    // SAFETY: Windows gives words that end in 0, and we free them once, after copying them.
    unsafe {
        let len = (0..).take_while(|&i| *text.add(i) != 0).count();
        let copy = std::slice::from_raw_parts(text, len).to_vec();
        CoTaskMemFree(text.cast());
        copy
    }
}

fn seen(item: &Com) -> Option<(Seen, u32)> {
    let name = |which: i32| {
        let mut text = null_mut();
        // SAFETY: slot 5 is GetDisplayName. It leaves the pointer empty if it fails.
        unsafe { item.slot::<unsafe extern "system" fn(Object, i32, *mut *mut u16) -> i32>(5)(item.0, which, &mut text) };
        words(text)
    };
    let mut about = 0;
    let (mut size, mut time, mut text) = (0u64, 0u64, null_mut());
    // SAFETY: slot 6 is GetAttributes, and of IShellItem2 15 is GetFileTime, 17 GetString and 19 GetUInt64. What does
    // not exist leaves our own numbers as they were.
    unsafe {
        item.slot::<unsafe extern "system" fn(Object, u32, *mut u32) -> i32>(6)(item.0, IS_FOLDER | HAS_A_PATH | IS_STREAM, &mut about);
        item.slot::<unsafe extern "system" fn(Object, *const Key, *mut u64) -> i32>(15)(item.0, &CHANGED, &mut time);
        item.slot::<unsafe extern "system" fn(Object, *const Key, *mut *mut u16) -> i32>(17)(item.0, &FILE_NAME, &mut text);
        item.slot::<unsafe extern "system" fn(Object, *const Key, *mut u64) -> i32>(19)(item.0, &SIZE, &mut size);
    }
    // The shown name may lack its ending, if Windows is set to leave endings out.
    let shown = Some(words(text)).filter(|t| !t.is_empty()).unwrap_or_else(|| name(SHOWN_NAME));
    let folder = about & IS_FOLDER != 0 && about & IS_STREAM == 0;
    let one = Seen { name: shown, real: name(FULL_NAME), folder, size: if folder { 0 } else { size }, time };
    (!one.name.is_empty() && !one.real.is_empty()).then_some((one, about))
}

fn inside(folder: &Com, mut each: impl FnMut(Seen, u32)) -> Result<(), u32> {
    let mut list = null_mut();
    // SAFETY: slot 3 is BindToHandler, asked for a list of what is inside.
    let error = unsafe { folder.slot::<unsafe extern "system" fn(Object, *mut c_void, *const Guid, *const Guid, *mut Object) -> i32>(3)(folder.0, null_mut(), &LIST_THEM, &ITEMS, &mut list) };
    let list = got(error, list)?;
    loop {
        let (mut one, mut count) = (null_mut(), 0);
        // SAFETY: slot 3 of the list is Next. It is asked for one at a time, so there is room for one.
        let error = unsafe { list.slot::<unsafe extern "system" fn(Object, u32, *mut Object, *mut u32) -> i32>(3)(list.0, 1, &mut one, &mut count) };
        if error != 0 || one.is_null() {
            return if error < 0 { Err(error as u32) } else { Ok(()) };
        }
        let one = Com(one);
        let mut more = null_mut();
        // SAFETY: slot 0 is QueryInterface.
        let error = unsafe { one.slot::<unsafe extern "system" fn(Object, *const Guid, *mut Object) -> i32>(0)(one.0, &ITEM, &mut more) };
        if let Some((seen, about)) = got(error, more).ok().and_then(|item| seen(&item)) {
            each(seen, about);
        }
    }
}

/// The phones, cameras and players that are plugged in now.
pub fn phones() -> Vec<Seen> {
    let _ready = Ready::new();
    let mut item = null_mut();
    // SAFETY: both numbers are what Windows expects, and `item` is ours.
    let error = unsafe { SHGetKnownFolderItem(&THIS_PC, 0, null_mut(), &ITEM, &mut item) };
    let mut all = Vec::new();
    if let Ok(pc) = got(error, item) {
        // What has a path of its own is a drive or a folder, and those are in the list already.
        let _ = inside(&pc, |seen, about| {
            if seen.folder && about & HAS_A_PATH == 0 && is_a_thing_on_a_cable(&seen.real) {
                all.push(seen);
            }
        });
    }
    all
}

/// Windows names what is plugged in after the plug, such as `\\?\usb#vid_...`. Other entries of This PC are apps.
fn is_a_thing_on_a_cable(real: &[u16]) -> bool {
    let real = String::from_utf16_lossy(real).to_ascii_lowercase();
    [r"\\?\usb", r"\\?\swd#wpdbusenum", r"\\?\bth"].iter().any(|start| real.contains(start))
}

/// What is in a place, by the name Windows gave it: a folder on a phone, or a PC such as `\\server`.
pub fn look_in(real: &[u16]) -> Result<Vec<Seen>, u32> {
    let _ready = Ready::new();
    let name: Vec<u16> = real.iter().copied().chain([0]).collect();
    let mut item = null_mut();
    // SAFETY: `name` ends in 0, and `item` is ours.
    let error = unsafe { SHCreateItemFromParsingName(name.as_ptr(), null::<c_void>().cast_mut(), &ITEM, &mut item) };
    let folder = got(error, item)?;
    let mut all = Vec::new();
    inside(&folder, |seen, _| all.push(seen))?;
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// No phone is here to test with, but the shell gives an ordinary folder in just the same way.
    #[test]
    fn looks_through_the_shell() {
        let at = std::env::temp_dir().join(format!("speed look {}", std::process::id()));
        std::fs::create_dir_all(at.join("Trip")).unwrap();
        std::fs::write(at.join("plan.txt"), "12345").unwrap();
        let wide: Vec<u16> = at.to_str().unwrap().encode_utf16().collect();
        let mut all = look_in(&wide).unwrap();
        all.sort_by_key(|s| s.name.clone());
        let named = |s: &Seen| String::from_utf16_lossy(&s.name);
        assert_eq!((all.len(), named(&all[0]), all[0].folder), (2, "Trip".into(), true));
        assert_eq!((named(&all[1]), all[1].size, all[1].folder), ("plan.txt".into(), 5, false));
        assert!(all[1].time > 130_000_000_000_000_000 && all[1].real.starts_with(&wide));
        assert_eq!(look_in(&all[0].real), Ok(Vec::new()));
        std::fs::remove_file(at.join("plan.txt")).unwrap();
        std::fs::remove_dir(at.join("Trip")).unwrap();
        std::fs::remove_dir(&at).unwrap();
        assert!(look_in(&wide).is_err());
        let cable = |s: &str| is_a_thing_on_a_cable(&s.encode_utf16().collect::<Vec<_>>());
        assert!(cable(r"::{20D04FE0-3AEA-1069-A2D8-08002B30309D}\\\?\usb#vid_04e8&pid_6860#r58#{6ac27878}"));
        assert!(!cable(r"::{20D04FE0-3AEA-1069-A2D8-08002B30309D}\::{SOME-APP}") && !cable(r"C:\"));
    }
}
