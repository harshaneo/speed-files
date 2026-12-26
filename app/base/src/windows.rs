//! The only file that talks to Windows, and the only one with `unsafe` in it. On our own OS this file is
//! replaced and the rest stays.
//!
//! Every call declared here only asks for information. Folders are opened with the right to list them, drives with
//! the right to pass through, and nothing with any other right, so Windows itself refuses any change made through
//! this file.
#![allow(unsafe_code)]

use std::ffi::c_void;
use std::ptr::{null, null_mut};

type Handle = *mut c_void;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateFileW(name: *const u16, access: u32, share: u32, security: *const c_void, how: u32, flags: u32, template: Handle) -> Handle;
    fn CloseHandle(handle: Handle) -> i32;
    fn GetFileInformationByHandleEx(handle: Handle, class: i32, buffer: *mut c_void, bytes: u32) -> i32;
    fn GetLastError() -> u32;
    fn SetThreadErrorMode(mode: u32, old: *mut u32) -> i32;
    fn GetLogicalDrives() -> u32;
    fn GetDriveTypeW(root: *const u16) -> u32;
    fn GetVolumeInformationW(root: *const u16, label: *mut u16, label_len: u32, serial: *mut u32, longest: *mut u32, flags: *mut u32, system: *mut u16, system_len: u32) -> i32;
    fn GetDiskFreeSpaceExW(root: *const u16, free_to_me: *mut u64, total: *mut u64, free: *mut u64) -> i32;
    fn LCMapStringEx(locale: *const u16, flags: u32, from: *const u16, from_len: i32, to: *mut u16, to_len: i32, version: *const c_void, reserved: *const c_void, sort: isize) -> i32;
    fn FoldStringW(flags: u32, from: *const u16, from_len: i32, to: *mut u16, to_len: i32) -> i32;
    fn ReadDirectoryChangesW(folder: Handle, buffer: *mut c_void, bytes: u32, deep: i32, what: u32, wrote: *mut u32, overlapped: *mut c_void, done: *const c_void) -> i32;
    fn DeviceIoControl(device: Handle, question: u32, input: *const c_void, input_len: u32, output: *mut c_void, output_len: u32, wrote: *mut u32, overlapped: *mut c_void) -> i32;
    fn OpenFileById(drive: Handle, which: *const c_void, access: u32, share: u32, security: *const c_void, flags: u32) -> Handle;
    fn GetFinalPathNameByHandleW(file: Handle, path: *mut u16, len: u32, how: u32) -> u32;
    fn GetSystemTimeAsFileTime(time: *mut u64);
    fn GetCurrentThread() -> Handle;
    fn SetThreadPriority(thread: Handle, how: i32) -> i32;
    fn FileTimeToSystemTime(time: *const u64, parts: *mut [u16; 8]) -> i32;
    fn SystemTimeToTzSpecificLocalTime(zone: *const c_void, utc: *const [u16; 8], local: *mut [u16; 8]) -> i32;
    fn TzSpecificLocalTimeToSystemTime(zone: *const c_void, local: *const [u16; 8], utc: *mut [u16; 8]) -> i32;
    fn SystemTimeToFileTime(parts: *const [u16; 8], time: *mut u64) -> i32;
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn SHGetKnownFolderPath(which: *const Guid, flags: u32, token: Handle, path: *mut *mut u16) -> i32;
}

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoTaskMemFree(memory: *mut c_void);
}

#[repr(C)]
struct Guid(u32, u16, u16, [u8; 8]);

const LIST_FOLDER: u32 = 0x1; // FILE_LIST_DIRECTORY, and nothing else
const SHARE_ALL: u32 = 0x7; // others may read, write and delete while we look
const OPEN_EXISTING: u32 = 3;
const FOLDERS_TOO: u32 = 0x0200_0000; // FILE_FLAG_BACKUP_SEMANTICS, needed to open a folder
const INVALID: Handle = -1isize as Handle;
const FULL_DIRECTORY_INFO: i32 = 14;
const NOT_FOUND: u32 = 2;
const NO_MORE_FILES: u32 = 18;
/// What Windows says when it sends something that makes no sense.
const BAD_DATA: u32 = 13;

pub const FOLDER: u32 = 0x10;
pub const HIDDEN: u32 = 0x2;
pub const SYSTEM: u32 = 0x4;
/// A file with holes in it. It says how long it is, not how much room it takes.
pub const HAS_HOLES: u32 = 0x200; // FILE_ATTRIBUTE_SPARSE_FILE
pub const POINTS_ELSEWHERE: u32 = 0x400; // FILE_ATTRIBUTE_REPARSE_POINT
pub const NOT_ON_THIS_PC: u32 = 0x1000 | 0x0004_0000 | 0x0040_0000; // offline, or fetched when opened
/// Set in the tag of anything that is only another name for a place elsewhere: junctions and links.
pub const ANOTHER_NAME: u32 = 0x2000_0000;

/// One thing in a folder, as Windows describes it.
pub struct Found<'a> {
    pub name: &'a [u16],
    pub size: u64,
    /// The room it takes on the drive.
    pub room: u64,
    /// When it was last changed, in tenths of a microsecond since 1601.
    pub time: u64,
    pub attributes: u32,
    /// Says what kind of pointer it is, when `attributes` has `POINTS_ELSEWHERE`.
    pub tag: u32,
}

struct Open(Handle);
impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: the handle came from CreateFileW and is closed once, here.
        unsafe { CloseHandle(self.0) };
    }
}

/// The space Windows writes its answers in. Reused from folder to folder.
pub struct Reader {
    space: Box<[u64]>,
    name: Vec<u16>,
}

impl Default for Reader {
    fn default() -> Self {
        // A drive with no disk in it must answer with an error, not with a pop-up window.
        // SAFETY: a null "old" pointer is allowed.
        unsafe { SetThreadErrorMode(0x1, null_mut()) };
        Reader { space: vec![0; 8192].into(), name: Vec::with_capacity(256) }
    }
}

impl Reader {
    /// Calls `each` for everything in the folder and gives the date of the folder itself (0 if Windows does not say),
    /// or returns the Windows error number.
    /// If it fails half way, `each` has already seen the first part.
    pub fn read(&mut self, folder: &[u16], mut each: impl FnMut(Found)) -> Result<u64, u32> {
        let mut own = 0;
        let path: Vec<u16> = folder.iter().copied().chain([0]).collect();
        // SAFETY: `path` ends in 0 and outlives the call; the other pointers may be null.
        let handle = unsafe { CreateFileW(path.as_ptr(), LIST_FOLDER, SHARE_ALL, null(), OPEN_EXISTING, FOLDERS_TOO, null_mut()) };
        if handle == INVALID {
            return Err(last_error());
        }
        let open = Open(handle);
        loop {
            let bytes = size_of_val(&*self.space);
            // SAFETY: the space is ours, aligned to 8 as Windows asks, and `bytes` long.
            let ok = unsafe { GetFileInformationByHandleEx(open.0, FULL_DIRECTORY_INFO, self.space.as_mut_ptr().cast(), bytes as u32) };
            if ok == 0 {
                // A drive with nothing on it answers "not found" where a folder answers "no more".
                return match last_error() {
                    NO_MORE_FILES | NOT_FOUND => Ok(own),
                    error => Err(error),
                };
            }
            // SAFETY: any u64 is eight valid bytes, and the slice covers exactly the same memory.
            let data = unsafe { std::slice::from_raw_parts(self.space.as_ptr().cast::<u8>(), bytes) };
            take_apart(data, &mut self.name, &mut own, &mut each).ok_or(BAD_DATA)?;
        }
    }
}

/// Walks the FILE_FULL_DIR_INFO records. Every step is checked, so a broken driver cannot make us read past the end.
fn take_apart(data: &[u8], name: &mut Vec<u16>, own: &mut u64, each: &mut impl FnMut(Found)) -> Option<()> {
    let mut at = 0usize;
    loop {
        let one = data.get(at..)?;
        let n4 = |from: usize| Some(u32::from_le_bytes(one.get(from..from + 4)?.try_into().ok()?));
        let n8 = |from: usize| Some(u64::from_le_bytes(one.get(from..from + 8)?.try_into().ok()?));
        let next = n4(0)? as usize;
        name.clear();
        name.extend(one.get(68..68 + n4(60)? as usize)?.as_chunks().0.iter().map(|&b| u16::from_le_bytes(b)));
        if name[..] == [46] {
            *own = n8(24)?; // the folder itself comes first, as "."
        } else if name[..] != [46, 46] {
            each(Found { name, size: n8(40)?, room: n8(48)?, time: n8(24)?, attributes: n4(56)?, tag: n4(64)? });
        }
        if next == 0 {
            return Some(());
        }
        at += next;
    }
}

fn last_error() -> u32 {
    // SAFETY: takes nothing and cannot fail.
    unsafe { GetLastError() }
}

/// From a date on the clock on the wall, as year, month, day, hour, minute and second. 0 if there is no such date.
pub fn from_local(date: [u16; 6]) -> u64 {
    let [year, month, day, hour, minute, second] = date;
    let (local, mut utc, mut time) = ([year, month, 0, day, hour, minute, second, 0], [0u16; 8], 0);
    // SAFETY: every part is ours and has the size Windows expects. No zone means the one of this PC.
    let ok = unsafe { TzSpecificLocalTimeToSystemTime(null(), &local, &mut utc) != 0 && SystemTimeToFileTime(&utc, &mut time) != 0 };
    if ok { time } else { 0 }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DriveKind {
    Fixed,
    Removable,
    Network,
    Disc,
    Other,
}

#[derive(Clone, Debug)]
pub struct Drive {
    pub letter: char,
    /// The name the person gave it. Often empty.
    pub label: String,
    pub kind: DriveKind,
    /// NTFS, exFAT and so on.
    pub system: String,
    pub total: u64,
    pub free: u64,
    /// The number the drive got when it was made ready for use. Another drive under the same letter has another one.
    pub serial: u32,
    /// It can be pulled out, so nothing of ours may keep it busy.
    pub can_leave: bool,
}

/// Every drive that can be read now. A card reader with no card in it is left out.
pub fn drives() -> Vec<Drive> {
    let mut old = 0;
    // SAFETY: `old` is ours. Stops the "insert a disk" pop-up; put back below.
    unsafe { SetThreadErrorMode(0x1, &mut old) };
    // SAFETY: takes nothing.
    let there = unsafe { GetLogicalDrives() };
    // While testing, only the made-up drives may be seen.
    let only = if cfg!(debug_assertions) { std::env::var("SPEED_TEST_DRIVES").ok() } else { None };
    let may = |letter: char| only.as_ref().is_none_or(|only| only.contains(letter));
    let found = ('A'..='Z').enumerate().filter(|&(i, letter)| there >> i & 1 == 1 && may(letter)).filter_map(|(_, letter)| drive(letter)).collect();
    // SAFETY: gives back the mode we were given.
    unsafe { SetThreadErrorMode(old, null_mut()) };
    found
}

fn drive(letter: char) -> Option<Drive> {
    let root = [letter as u16, 58, 92, 0]; // C:\
    let (mut label, mut system) = ([0u16; 261], [0u16; 261]);
    let (mut free, mut total, mut serial) = (0u64, 0u64, 0u32);
    // SAFETY: `root` ends in 0, every buffer is ours and passed with its true length, the rest may be null.
    let (kind, ok) = unsafe {
        let named = GetVolumeInformationW(root.as_ptr(), label.as_mut_ptr(), 261, &mut serial, null_mut(), null_mut(), system.as_mut_ptr(), 261);
        (GetDriveTypeW(root.as_ptr()), named != 0 && GetDiskFreeSpaceExW(root.as_ptr(), &mut free, &mut total, null_mut()) != 0)
    };
    let kind = match kind {
        2 => DriveKind::Removable,
        3 => DriveKind::Fixed,
        4 => DriveKind::Network,
        5 => DriveKind::Disc,
        _ => DriveKind::Other,
    };
    let text = |s: &[u16]| String::from_utf16_lossy(s.split(|&c| c == 0).next().unwrap_or(&[]));
    ok.then(|| Drive { letter, label: text(&label), kind, system: text(&system), total, free, serial, can_leave: kind != DriveKind::Fixed || is_hotplug(letter) })
}

/// Asks the drive whether it can be pulled out while the PC is on. If it will not say, we take it that it can.
fn is_hotplug(letter: char) -> bool {
    const HOTPLUG_INFO: u32 = 0x002D_0C14; // IOCTL_STORAGE_GET_HOTPLUG_INFO, a question
    let path = [92, 92, 46, 92, letter as u16, 58, 0]; // \\.\C:
    // SAFETY: `path` ends in 0. No rights at all are asked for: that is enough for questions, and for nothing else.
    let handle = unsafe { CreateFileW(path.as_ptr(), 0, SHARE_ALL, null(), OPEN_EXISTING, 0, null_mut()) };
    if handle == INVALID {
        return true;
    }
    let device = Open(handle);
    let (mut answer, mut wrote) = ([0u8; 8], 0); // its size in 4 bytes, then: medium removable, medium hotplug, device hotplug, one more
    // SAFETY: `answer` is ours and passed with its true length.
    let ok = unsafe { DeviceIoControl(device.0, HOTPLUG_INFO, null(), 0, answer.as_mut_ptr().cast(), 8, &mut wrote, null_mut()) };
    ok == 0 || answer[4] != 0 || answer[6] != 0
}

/// Tells which things changed on a drive, as they change.
pub struct Watch {
    folder: Open,
    space: Box<[u32]>,
}

// SAFETY: a folder handle may be used from any thread, and only one uses it at a time.
unsafe impl Send for Watch {}

impl Watch {
    pub fn new(folder: &[u16]) -> Option<Watch> {
        let path: Vec<u16> = folder.iter().copied().chain([0]).collect();
        // SAFETY: `path` ends in 0. Only the right to list is asked for, as everywhere here.
        let handle = unsafe { CreateFileW(path.as_ptr(), LIST_FOLDER, SHARE_ALL, null(), OPEN_EXISTING, FOLDERS_TOO, null_mut()) };
        (handle != INVALID).then(|| Watch { folder: Open(handle), space: vec![0; 16384].into() })
    }

    /// Waits until something changes, then calls `each` with every path, seen from the watched folder.
    /// Some(false) if so much changed that Windows lost count. None if the drive is not there any more.
    pub fn wait(&mut self, mut each: impl FnMut(&[u16])) -> Option<bool> {
        const WHAT: u32 = 0x1 | 0x2 | 0x4 | 0x8 | 0x10; // names of files and folders, attributes, size, last change
        let (bytes, mut wrote) = (size_of_val(&*self.space), 0);
        // SAFETY: the space is ours, aligned to 4 as Windows asks, and `bytes` long. The call returns when it is filled.
        let ok = unsafe { ReadDirectoryChangesW(self.folder.0, self.space.as_mut_ptr().cast(), bytes as u32, 1, WHAT, &mut wrote, null_mut(), null()) };
        if ok == 0 {
            return if last_error() == 1022 { Some(false) } else { None }; // 1022: too much to list
        }
        // SAFETY: any u32 is four valid bytes, and the slice covers the same memory.
        let data = unsafe { std::slice::from_raw_parts(self.space.as_ptr().cast::<u8>(), bytes.min(wrote as usize)) };
        let (mut at, mut name) = (0usize, Vec::new());
        loop {
            let n4 = |from: usize| data.get(at + from..at + from + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
            let Some((next, len)) = n4(0).zip(n4(8)) else { return Some(false) };
            let Some(bytes) = data.get(at + 12..at + 12 + len) else { return Some(false) };
            name.clear();
            name.extend(bytes.as_chunks().0.iter().map(|&b| u16::from_le_bytes(b)));
            each(&name);
            if next == 0 {
                return Some(true);
            }
            at += next;
        }
    }
}

/// How far the change journal of a drive has come. Windows writes down there what changed on the drive, also while no
/// app of ours is open.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reached {
    /// The number of the journal. Another one means that it was started afresh. 0 if there is none.
    pub journal: u64,
    pub next: u64,
}

/// Opened with the right to pass through and nothing else. That is enough to ask for the journal, for anybody.
fn open_drive(letter: char) -> Option<Open> {
    const PASS_THROUGH: u32 = 0x20; // FILE_TRAVERSE
    let path = [92, 92, 46, 92, letter as u16, 58, 0]; // \\.\C:
    // SAFETY: `path` ends in 0.
    let handle = unsafe { CreateFileW(path.as_ptr(), PASS_THROUGH, SHARE_ALL, null(), OPEN_EXISTING, 0, null_mut()) };
    (handle != INVALID).then(|| Open(handle))
}

/// Where the journal of a drive starts, and how far it is. None if the drive has none.
fn journal_of(drive: &Open) -> Option<(u64, Reached)> {
    const QUERY: u32 = 0x0009_00F4; // FSCTL_QUERY_USN_JOURNAL
    let (mut answer, mut wrote) = ([0u64; 10], 0);
    // SAFETY: `answer` is ours and passed with its true length.
    let ok = unsafe { DeviceIoControl(drive.0, QUERY, null(), 0, answer.as_mut_ptr().cast(), 80, &mut wrote, null_mut()) };
    (ok != 0 && wrote >= 24).then_some((answer[1], Reached { journal: answer[0], next: answer[2] }))
}

pub fn reached(letter: char) -> Option<Reached> {
    Some(journal_of(&open_drive(letter)?)?.1)
}

/// The folders of a drive in which anything changed since then, as plain paths. None if the journal cannot say it for
/// sure, or if there are more than `most`.
pub fn changed_since(letter: char, since: Reached, most: usize) -> Option<Vec<Vec<u16>>> {
    const READ: u32 = 0x0009_03AB; // FSCTL_READ_UNPRIVILEGED_USN_JOURNAL
    let drive = open_drive(letter)?;
    let (first, now) = journal_of(&drive)?;
    // Old pages are thrown away when it gets full.
    if since.journal == 0 || now.journal != since.journal || since.next < first || since.next > now.next {
        return None;
    }
    let (mut folders, mut at) = (std::collections::HashSet::new(), since.next);
    let mut space = vec![0u64; 32768];
    while at < now.next {
        let mut ask = [0u8; 48];
        ask[..8].copy_from_slice(&at.to_le_bytes());
        ask[8..12].copy_from_slice(&u32::MAX.to_le_bytes()); // every kind of change
        ask[32..40].copy_from_slice(&now.journal.to_le_bytes());
        ask[40..42].copy_from_slice(&2u16.to_le_bytes());
        ask[42..44].copy_from_slice(&2u16.to_le_bytes());
        let mut wrote = 0;
        // SAFETY: both are ours and passed with their true lengths.
        let ok = unsafe { DeviceIoControl(drive.0, READ, ask.as_ptr().cast(), 48, space.as_mut_ptr().cast(), size_of_val(&*space) as u32, &mut wrote, null_mut()) };
        if ok == 0 {
            return None;
        }
        // SAFETY: any u64 is eight valid bytes, and the slice covers memory of ours.
        let data = unsafe { std::slice::from_raw_parts(space.as_ptr().cast::<u8>(), size_of_val(&*space).min(wrote as usize)) };
        let next = take_journal_apart(data, &mut folders)?;
        if folders.len() > most {
            return None;
        }
        if next <= at {
            break;
        }
        at = next;
    }
    folders.into_iter().filter_map(|number| path_of(&drive, number).transpose()).collect::<Result<_, _>>().ok()
}

/// Gives where to read on, and adds the numbers of the folders in which something changed.
fn take_journal_apart(data: &[u8], folders: &mut std::collections::HashSet<u64>) -> Option<u64> {
    let n4 = |at: usize| Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?));
    let n8 = |at: usize| Some(u64::from_le_bytes(data.get(at..at + 8)?.try_into().ok()?));
    let next = n8(0)?;
    let mut at = 8;
    while at < data.len() {
        let len = n4(at)? as usize;
        if len < 60 || n4(at + 4)? & 0xFFFF != 2 {
            return None;
        }
        folders.insert(n8(at + 16)?);
        // A folder that came from somewhere else, or that was opened up to us, has to be looked into as well.
        if n4(at + 52)? & FOLDER != 0 {
            folders.insert(n8(at + 8)?);
        }
        at += len;
    }
    Some(next)
}

/// The plain path of a folder by its number. Ok(None) if it is not there any more, or not for us to see.
fn path_of(drive: &Open, number: u64) -> Result<Option<Vec<u16>>, ()> {
    let which = [24u64, number, 0]; // how long this is, and a plain number
    // SAFETY: `which` has the size Windows expects. No rights are asked for: we only want to know where it is.
    let handle = unsafe { OpenFileById(drive.0, which.as_ptr().cast(), 0, SHARE_ALL, null(), FOLDERS_TOO) };
    if handle == INVALID {
        return match last_error() {
            2 | 3 | 5 | 87 => Ok(None), // 87 is what it says about a number that is not in use
            _ => Err(()),
        };
    }
    let path = final_path(&Open(handle)).ok_or(())?;
    // Windows keeps things of its own beside the folders. They have no letter in front.
    Ok((path.get(5) == Some(&58)).then(|| path[4..].strip_suffix(&[92]).unwrap_or(&path[4..]).to_vec()))
}

fn final_path(file: &Open) -> Option<Vec<u16>> {
    let mut path = vec![0u16; 600];
    for _ in 0..2 {
        // SAFETY: the space is ours and passed with its true length.
        let len = unsafe { GetFinalPathNameByHandleW(file.0, path.as_mut_ptr(), path.len() as u32, 0) } as usize;
        if len == 0 {
            return None;
        }
        if len < path.len() {
            path.truncate(len);
            return Some(path);
        }
        path.resize(len + 1, 0);
    }
    None
}

/// When a file or folder was last changed, also if we may not look inside. 0 if Windows does not say.
pub fn date_of(path: &[u16]) -> u64 {
    use std::os::windows::{ffi::OsStringExt, fs::MetadataExt};
    std::fs::symlink_metadata(std::ffi::OsString::from_wide(path)).map_or(0, |about| about.last_write_time())
}

/// Where a link leads, as a plain path. None if it leads nowhere.
pub fn leads_to(link: &[u16]) -> Option<Vec<u16>> {
    let path: Vec<u16> = link.iter().copied().chain([0]).collect();
    // SAFETY: `path` ends in 0. No rights are asked for: we only want to know which file or folder it is.
    let handle = unsafe { CreateFileW(path.as_ptr(), 0, SHARE_ALL, null(), OPEN_EXISTING, FOLDERS_TOO, null_mut()) };
    if handle == INVALID {
        return None;
    }
    let found = final_path(&Open(handle))?;
    // Without the \\?\ in front. A place in the network has more there, and is not in our index.
    (found.get(5) == Some(&58)).then(|| found[4..].to_vec())
}

/// A moment on the clock and calendar of the person using the PC.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Local {
    pub year: u16,
    pub month: u16,
    pub day: u16,
    pub hour: u16,
    pub minute: u16,
}

pub fn local(time: u64) -> Local {
    let (mut utc, mut here) = ([0u16; 8], [0u16; 8]);
    // SAFETY: all three are ours and have the size Windows expects. No zone means the zone of this PC.
    let ok = unsafe { FileTimeToSystemTime(&time, &mut utc) != 0 && SystemTimeToTzSpecificLocalTime(null(), &utc, &mut here) != 0 };
    let [year, month, _, day, hour, minute, ..] = if ok { here } else { utc };
    Local { year, month, day, hour, minute }
}

/// This thread lets others go first: the window, and every other program. It still gets all the time nobody else wants.
pub fn let_others_first() {
    // SAFETY: this only concerns the thread that asks. If Windows says no, it runs like the others.
    unsafe { SetThreadPriority(GetCurrentThread(), -1) };
}

/// Now, in tenths of a microsecond since 1601.
pub fn now() -> u64 {
    let mut time = 0;
    // SAFETY: `time` is ours.
    unsafe { GetSystemTimeAsFileTime(&mut time) };
    time
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Known {
    Desktop,
    Documents,
    Downloads,
    Pictures,
    Music,
    Videos,
}

/// Where this person keeps their documents, pictures and so on. They may have moved them to another drive.
pub fn known_folder(which: Known) -> Option<Vec<u16>> {
    let id = match which {
        Known::Desktop => Guid(0xB4BFCC3A, 0xDB2C, 0x424C, [0xB0, 0x29, 0x7F, 0xE9, 0x9A, 0x87, 0xC6, 0x41]),
        Known::Documents => Guid(0xFDD39AD0, 0x238F, 0x46AF, [0xAD, 0xB4, 0x6C, 0x85, 0x48, 0x03, 0x69, 0xC7]),
        Known::Downloads => Guid(0x374DE290, 0x123F, 0x4565, [0x91, 0x64, 0x39, 0xC4, 0x92, 0x5E, 0x46, 0x7B]),
        Known::Pictures => Guid(0x33E28130, 0x4E1E, 0x4676, [0x83, 0x5A, 0x98, 0x39, 0x5C, 0x3B, 0xC3, 0xBB]),
        Known::Music => Guid(0x4BD8D571, 0x6D19, 0x48D3, [0xBE, 0x97, 0x42, 0x22, 0x20, 0x08, 0x0E, 0x43]),
        Known::Videos => Guid(0x18989B1D, 0x99B5, 0x455B, [0x84, 0x1C, 0xAB, 0x7C, 0x74, 0xE4, 0xDD, 0xFC]),
    };
    let mut path = null_mut();
    // SAFETY: `id` and `path` are ours. The flag says: do not make it if it is not there.
    let result = unsafe { SHGetKnownFolderPath(&id, 0x4000, null_mut(), &mut path) };
    let found = (result == 0 && !path.is_null()).then(|| {
        // SAFETY: on success `path` is text that ends in 0.
        unsafe {
            let len = (0..).take_while(|&i| *path.add(i) != 0).count();
            std::slice::from_raw_parts(path, len).to_vec()
        }
    });
    // SAFETY: Windows asks for this to be freed whether it worked or not, and null is allowed.
    unsafe { CoTaskMemFree(path.cast()) };
    found
}

/// Bytes that sort the way people expect in their own language: "file 2" before "file 10", and é next to e.
/// Added to the end of `out`. False if Windows could not do it.
pub fn sort_key(name: &[u16], out: &mut Vec<u8>) -> bool {
    const FLAGS: u32 = 0x400 | 0x8 | 0x1 | 0x1000; // sort key, digits as numbers, big and small letters alike, hyphens count
    if name.is_empty() {
        return true;
    }
    let from = out.len();
    let mut room = name.len() * 8 + 64;
    for _ in 0..2 {
        out.resize(from + room, 0);
        // SAFETY: with the sort key flag the length out is in bytes, and that much room is there.
        let wrote = unsafe { LCMapStringEx(null(), FLAGS, name.as_ptr(), name.len() as i32, out[from..].as_mut_ptr().cast(), room as i32, null(), null(), 0) };
        if wrote > 0 {
            out.truncate(from + wrote as usize);
            return true;
        }
        // SAFETY: with no room given, it only answers how much it needs.
        room = unsafe { LCMapStringEx(null(), FLAGS, name.as_ptr(), name.len() as i32, null_mut(), 0, null(), null(), 0) }.max(0) as usize;
    }
    out.truncate(from);
    false
}

/// Splits letters from their accents, so that é becomes e followed by a mark. None if Windows could not do it.
pub fn split_accents(name: &[u16]) -> Option<Vec<u16>> {
    const FLAGS: u32 = 0x40 | 0x10; // split letters and accents, and use the plain form of odd letters
    if name.is_empty() {
        return Some(Vec::new());
    }
    // SAFETY: with no room given, it only answers how much it needs.
    let need = unsafe { FoldStringW(FLAGS, name.as_ptr(), name.len() as i32, null_mut(), 0) };
    let mut out = vec![0; usize::try_from(need).ok()?];
    // SAFETY: `out` has exactly the room it was told.
    let wrote = unsafe { FoldStringW(FLAGS, name.as_ptr(), name.len() as i32, out.as_mut_ptr(), need) };
    out.truncate(usize::try_from(wrote).ok()?);
    (wrote > 0).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn broken_answers_are_refused() {
        let mut seen = 0;
        let mut try_it = |data: &[u8]| take_apart(data, &mut Vec::new(), &mut 0, &mut |_| seen += 1);
        assert_eq!(try_it(&[]), None);
        assert_eq!(try_it(&[0; 60]), None);
        let mut long_name = [0u8; 80];
        long_name[60..64].copy_from_slice(&500u32.to_le_bytes());
        assert_eq!(try_it(&long_name), None);
        let mut far_next = [0u8; 80];
        far_next[0..4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(try_it(&far_next), None);
        assert_eq!(seen, 1); // only the last one had a whole first record
    }

    #[test]
    fn dates() {
        // 1 January 2026, noon in Greenwich. Every zone is within 14 hours of it.
        let noon = local(134_117_640_000_000_000);
        assert!(matches!((noon.year, noon.month, noon.day), (2026, 1, 1) | (2026, 1, 2) | (2025, 12, 31)), "{noon:?}");
        assert!(local(now()).year >= 2026);
        assert!(known_folder(Known::Desktop).is_some());
    }

    #[test]
    fn finds_the_drive_windows_is_on() {
        let letter = std::env::var("SystemDrive").unwrap().chars().next().unwrap();
        let all = drives();
        let ours = all.iter().find(|d| d.letter == letter).unwrap();
        assert!(ours.total > ours.free && ours.kind == DriveKind::Fixed);
    }
}
