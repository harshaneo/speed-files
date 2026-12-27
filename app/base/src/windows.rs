//! The only file that talks to Windows, and the only one with `unsafe` in it. On our own OS this file is
//! replaced and the rest stays.
//!
//! Every call declared here only asks for information. Folders are opened with the right to list them, drives with
//! the right to pass through, and nothing with any other right, so Windows itself refuses any change made through
//! this file. Only when the person asks to look further back, and says yes to Windows, is a drive opened to be read.
#![allow(unsafe_code)]

use std::ffi::c_void;
use std::ptr::{null, null_mut};

type Handle = *mut c_void;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn FindFirstFileNameW(path: *const u16, flags: u32, len: *mut u32, name: *mut u16) -> Handle;
    fn FindNextFileNameW(find: Handle, len: *mut u32, name: *mut u16) -> i32;
    fn FindClose(find: Handle) -> i32;
    fn CreateFileW(name: *const u16, access: u32, share: u32, security: *const c_void, how: u32, flags: u32, template: Handle) -> Handle;
    fn CloseHandle(handle: Handle) -> i32;
    fn GetFileInformationByHandle(handle: Handle, about: *mut AboutFile) -> i32;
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
    fn GetCurrentProcess() -> Handle;
    fn GetCurrentProcessId() -> u32;
    fn GetProcessTimes(process: Handle, made: *mut u64, ended: *mut u64, windows: *mut u64, own: *mut u64) -> i32;
    fn GetProcessIoCounters(process: Handle, counts: *mut [u64; 6]) -> i32;
    fn GetCurrentThread() -> Handle;
    fn SetThreadPriority(thread: Handle, how: i32) -> i32;
    fn FileTimeToSystemTime(time: *const u64, parts: *mut [u16; 8]) -> i32;
    fn SystemTimeToTzSpecificLocalTime(zone: *const c_void, utc: *const [u16; 8], local: *mut [u16; 8]) -> i32;
    fn TzSpecificLocalTimeToSystemTime(zone: *const c_void, local: *const [u16; 8], utc: *mut [u16; 8]) -> i32;
    fn SystemTimeToFileTime(parts: *const [u16; 8], time: *mut u64) -> i32;
    fn MultiByteToWideChar(page: u32, flags: u32, from: *const u8, from_len: i32, to: *mut u16, to_len: i32) -> i32;
    fn LoadLibraryExW(name: *const u16, reserved: Handle, how: u32) -> Handle;
    fn GetProcAddress(library: Handle, name: *const u8) -> *mut c_void;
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

/// BY_HANDLE_FILE_INFORMATION
#[repr(C)]
#[derive(Default)]
struct AboutFile {
    attributes: u32,
    times: [u32; 6],
    drive: u32,
    size: [u32; 2],
    names: u32,
    number: [u32; 2],
}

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
    let mut found: Vec<Drive> = ('A'..='Z').enumerate().filter(|&(i, letter)| there >> i & 1 == 1 && may(letter)).filter_map(|(_, letter)| drive(letter)).collect();
    // A made-up drive does not say that it stays. With a "!" the test says it.
    if only.is_some_and(|only| only.contains('!')) {
        found.iter_mut().for_each(|d| d.can_leave = false);
    }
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

/// How much is free on a drive, and how much it holds.
pub fn room_on(letter: char) -> Option<(u64, u64)> {
    let root = [letter as u16, 58, 92, 0];
    let (mut free, mut total) = (0, 0);
    // SAFETY: `root` ends in 0, and both numbers are ours.
    let ok = unsafe { GetDiskFreeSpaceExW(root.as_ptr(), &mut free, &mut total, null_mut()) };
    (ok != 0).then_some((free, total))
}

/// Changes whenever something was written to a drive, or almost always. Asking does not wake it up.
pub fn pulse(letter: char) -> Option<(Reached, u64)> {
    let root = [letter as u16, 58, 92, 0];
    let mut free = 0;
    // SAFETY: `root` ends in 0, and `free` is ours.
    let ok = unsafe { GetDiskFreeSpaceExW(root.as_ptr(), null_mut(), null_mut(), &mut free) };
    (ok != 0).then(|| (reached(letter).unwrap_or_default(), free))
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

/// How a drive is made, as far as it says so itself.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Built {
    /// It has a disk that turns, and an arm that has to go from file to file.
    pub turns: Option<bool>,
    pub usb: bool,
    pub card: bool,
}

/// What a drive has done since the PC was started, for all apps together. Only the difference of two of these says anything.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Worked {
    /// Which drive it really is. Two letters can be on one.
    pub which: u32,
    pub read: u64,
    pub written: u64,
    /// In tenths of a microsecond: how long it had nothing to do, and the time at which it said so.
    pub idle: u64,
    pub at: u64,
}

/// A drive to ask about itself. It is opened with no rights at all, which is enough for questions, and for nothing else.
pub struct Asked(Open);

// SAFETY: a drive that is only asked may be asked from any thread.
unsafe impl Send for Asked {}

impl Asked {
    pub fn new(letter: char) -> Option<Asked> {
        Asked::open(&format!("{letter}:"))
    }

    /// The whole drive, however many letters it has.
    pub fn whole(self) -> Asked {
        self.number().and_then(|n| Asked::open(&format!("PhysicalDrive{n}"))).unwrap_or(self)
    }

    fn open(name: &str) -> Option<Asked> {
        let path: Vec<u16> = format!(r"\\.\{name}").encode_utf16().chain([0]).collect();
        // SAFETY: `path` ends in 0.
        let handle = unsafe { CreateFileW(path.as_ptr(), 0, SHARE_ALL, null(), OPEN_EXISTING, 0, null_mut()) };
        (handle != INVALID).then(|| Asked(Open(handle)))
    }

    /// Asks one question, and gives as much of the answer as there is.
    fn ask(&self, question: u32, words: &[u32], answer: &mut [u8]) -> Option<usize> {
        let mut wrote = 0;
        // SAFETY: both are ours and passed with their true length.
        let ok = unsafe { DeviceIoControl(self.0.0, question, words.as_ptr().cast(), size_of_val(words) as u32, answer.as_mut_ptr().cast(), answer.len() as u32, &mut wrote, null_mut()) };
        (ok != 0).then_some((wrote as usize).min(answer.len()))
    }

    pub fn built(&self) -> Built {
        const QUERY_PROPERTY: u32 = 0x002D_1400; // IOCTL_STORAGE_QUERY_PROPERTY, a question
        let mut answer = [0u8; 1024];
        let bus = self.ask(QUERY_PROPERTY, &[0, 0, 0], &mut answer).filter(|&n| n >= 32).map_or(0, |_| answer[28]);
        let turns = self.ask(QUERY_PROPERTY, &[7, 0, 0], &mut answer).filter(|&n| n >= 9).map(|_| answer[8] != 0);
        Built { turns, usb: bus == 7, card: matches!(bus, 12 | 13) }
    }

    fn number(&self) -> Option<u32> {
        const NUMBER: u32 = 0x002D_1080; // IOCTL_STORAGE_GET_DEVICE_NUMBER, a question
        let mut number = [0u8; 12];
        self.ask(NUMBER, &[], &mut number).filter(|&n| n >= 8)?;
        Some(u32::from_le_bytes([number[4], number[5], number[6], number[7]]))
    }

    pub fn worked(&self) -> Option<Worked> {
        const PERFORMANCE: u32 = 0x0007_0020; // IOCTL_DISK_PERFORMANCE, a question
        let mut answer = [0u8; 88];
        self.ask(PERFORMANCE, &[], &mut answer).filter(|&n| n >= 64)?;
        let n8 = |at: usize| u64::from_le_bytes(answer[at..at + 8].try_into().unwrap_or_default());
        let (read, written, idle, at) = (n8(0), n8(8), n8(32), n8(56));
        Some(Worked { which: self.number().unwrap_or(u32::MAX), read, written, idle, at })
    }
}

/// What this app itself has done since it was started.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Own {
    /// Bytes read and written, in all files.
    pub bytes: u64,
    /// How long the processor worked for it, in tenths of a microsecond.
    pub worked: u64,
}

pub fn own() -> Own {
    let (mut counts, mut times) = ([0u64; 6], [0u64; 4]);
    let [made, ended, windows, own] = &mut times;
    // SAFETY: every part is ours and has the size Windows expects. This process is always there.
    unsafe {
        GetProcessIoCounters(GetCurrentProcess(), &mut counts);
        GetProcessTimes(GetCurrentProcess(), made, ended, windows, own);
    }
    Own { bytes: counts[3] + counts[4], worked: times[2] + times[3] }
}

/// Which apps have one of these files open, by the names people know. It can take a moment.
/// Windows keeps this so that an installer can ask for apps to be closed. Here it is only asked who it is.
pub fn who_has_open(files: &[Vec<u16>]) -> Vec<String> {
    const ONE: usize = 668; // RM_PROCESS_INFO: its number and start in 12 bytes, 256 letters of name, 64 of a service, 4 numbers
    type Start = unsafe extern "system" fn(*mut u32, u32, *mut u16) -> u32;
    type Register = unsafe extern "system" fn(u32, u32, *const *const u16, u32, *const c_void, u32, *const c_void) -> u32;
    type GetList = unsafe extern "system" fn(u32, *mut u32, *mut u32, *mut u8, *mut u32) -> u32;
    type End = unsafe extern "system" fn(u32) -> u32;
    static MANAGER: std::sync::OnceLock<Library> = std::sync::OnceLock::new();
    let manager = MANAGER.get_or_init(|| Library::open("rstrtmgr.dll"));
    let (Some(start), Some(register), Some(list), Some(end)) = (manager.find(b"RmStartSession\0"), manager.find(b"RmRegisterResources\0"), manager.find(b"RmGetList\0"), manager.find(b"RmEndSession\0")) else { return Vec::new() };
    // SAFETY: these are the shapes that Windows gives for these functions.
    let (start, register, list, end) = unsafe { (std::mem::transmute::<*mut c_void, Start>(start), std::mem::transmute::<*mut c_void, Register>(register), std::mem::transmute::<*mut c_void, GetList>(list), std::mem::transmute::<*mut c_void, End>(end)) };
    let files: Vec<Vec<u16>> = files.iter().map(|f| f.iter().copied().chain([0]).collect()).collect();
    let files: Vec<*const u16> = files.iter().map(|f| f.as_ptr()).collect();
    let (mut session, mut key) = (0, [0u16; 33]);
    // SAFETY: the key has room for its 32 letters and a zero.
    if unsafe { start(&mut session, 0, key.as_mut_ptr()) } != 0 {
        return Vec::new();
    }
    let (mut needed, mut many, mut reasons, mut all) = (0u32, 32u32, 0u32, vec![0u32; ONE / 4 * 32]);
    // SAFETY: every name ends with a zero and lives until after the calls, and there is room for as many answers as we say.
    // The numbers in an answer are of 4 bytes, and so is the room for them.
    let ok = unsafe {
        let ok = register(session, files.len() as u32, files.as_ptr(), 0, null(), 0, null()) == 0 && list(session, &mut needed, &mut many, all.as_mut_ptr().cast(), &mut reasons) == 0;
        end(session);
        ok
    };
    let mut names: Vec<String> = Vec::new();
    for app in all.chunks_exact(ONE / 4).take(if ok { many as usize } else { 0 }) {
        // SAFETY: takes nothing and cannot fail.
        if app[0] == unsafe { GetCurrentProcessId() } {
            continue;
        }
        let name: Vec<u16> = app[3..131].iter().flat_map(|&two| [two as u16, (two >> 16) as u16]).take_while(|&c| c != 0).collect();
        let name = String::from_utf16_lossy(&name);
        if !name.is_empty() && !names.contains(&name) {
            names.push(name);
        }
    }
    names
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
    let mut folders = std::collections::HashSet::new();
    let whole = read_journal(&drive, READ, now, since.next, |data| {
        let next = take_journal_apart(data, |line| {
            folders.insert(line.parent);
            // A folder that came from somewhere else, or that was opened up to us, has to be looked into as well.
            if line.attributes & FOLDER != 0 {
                folders.insert(line.number);
            }
        })?;
        (folders.len() <= most).then_some(next)
    });
    whole?;
    folders.into_iter().filter_map(|number| path_of(&drive, number).transpose()).collect::<Result<_, _>>().ok()
}

/// Something that happened to one file or folder, as Windows wrote it into the journal of its drive.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    /// The number the drive gave it. It keeps it when it moves or gets another name, and no other thing ever has it.
    pub number: u64,
    /// The same for the folder it is in, or was in until then.
    pub parent: u64,
    pub time: u64,
    pub why: u32,
    pub attributes: u32,
    /// Empty, unless it was read with the rights of an administrator.
    pub name: Vec<u16>,
}

/// Reasons in the journal.
pub const DELETED: u32 = 0x200;
pub const LEFT: u32 = 0x1000; // it had this name and this folder until now
pub const ARRIVED: u32 = 0x2000;

/// Everything in the journal of a drive from there on, or all there is if that is not in it any more. Says how far the
/// journal is. With `whole` the names are told as well, and Windows only allows that to an administrator.
pub fn journal(letter: char, from: Reached, whole: bool, mut each: impl FnMut(Line)) -> Option<Reached> {
    const PLAIN: u32 = 0x0009_03AB; // FSCTL_READ_UNPRIVILEGED_USN_JOURNAL
    const WHOLE: u32 = 0x0009_00BB; // FSCTL_READ_USN_JOURNAL
    let drive = if whole { open_whole_drive(letter)? } else { open_drive(letter)? };
    let (first, now) = journal_of(&drive)?;
    let from = if from.journal == now.journal && from.next >= first && from.next <= now.next { from.next } else { first };
    read_journal(&drive, if whole { WHOLE } else { PLAIN }, now, from, |data| take_journal_apart(data, &mut each))?;
    Some(now)
}

/// Opened to be read, which only an administrator may. It is used for the journal, and for nothing else.
fn open_whole_drive(letter: char) -> Option<Open> {
    const TO_READ: u32 = 0x8000_0000; // GENERIC_READ
    let path = [92, 92, 46, 92, letter as u16, 58, 0]; // \\.\C:
    // SAFETY: `path` ends in 0.
    let handle = unsafe { CreateFileW(path.as_ptr(), TO_READ, SHARE_ALL, null(), OPEN_EXISTING, 0, null_mut()) };
    (handle != INVALID).then(|| Open(handle))
}

/// Reads up to where the journal was when it was asked. `each` gets piece after piece and says where the next one starts.
fn read_journal(drive: &Open, how: u32, now: Reached, from: u64, mut each: impl FnMut(&[u8]) -> Option<u64>) -> Option<()> {
    let (mut at, mut space) = (from, vec![0u64; 32768]);
    while at < now.next {
        let mut ask = [0u8; 48];
        ask[..8].copy_from_slice(&at.to_le_bytes());
        ask[8..12].copy_from_slice(&u32::MAX.to_le_bytes()); // every kind of change
        ask[32..40].copy_from_slice(&now.journal.to_le_bytes());
        ask[40..42].copy_from_slice(&2u16.to_le_bytes());
        ask[42..44].copy_from_slice(&2u16.to_le_bytes());
        let mut wrote = 0;
        // SAFETY: both are ours and passed with their true lengths.
        let ok = unsafe { DeviceIoControl(drive.0, how, ask.as_ptr().cast(), 48, space.as_mut_ptr().cast(), size_of_val(&*space) as u32, &mut wrote, null_mut()) };
        if ok == 0 {
            return None;
        }
        // SAFETY: any u64 is eight valid bytes, and the slice covers memory of ours.
        let data = unsafe { std::slice::from_raw_parts(space.as_ptr().cast::<u8>(), size_of_val(&*space).min(wrote as usize)) };
        let next = each(data)?;
        if next <= at {
            break;
        }
        at = next;
    }
    Some(())
}

/// Gives where to read on, and tells every line that is in this piece.
fn take_journal_apart(data: &[u8], mut each: impl FnMut(Line)) -> Option<u64> {
    let n4 = |at: usize| Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?));
    let n8 = |at: usize| Some(u64::from_le_bytes(data.get(at..at + 8)?.try_into().ok()?));
    let next = n8(0)?;
    let mut at = 8;
    while at < data.len() {
        let len = n4(at)? as usize;
        if len < 60 || n4(at + 4)? & 0xFFFF != 2 {
            return None;
        }
        let (long, start) = (n4(at + 56)? as usize & 0xFFFF, n4(at + 56)? as usize >> 16);
        let name = data.get(at + start..at + start + long).filter(|_| start + long <= len)?;
        let name = name.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
        each(Line { number: n8(at + 8)?, parent: n8(at + 16)?, time: n8(at + 32)?, why: n4(at + 40)?, attributes: n4(at + 52)?, name });
        at += len;
    }
    Some(next)
}

/// What a drive says about a file or folder by its number.
#[derive(Clone, Debug, PartialEq)]
pub enum Numbered {
    /// Here it is now, with its size and date.
    At { path: Vec<u16>, folder: bool, size: u64, time: u64 },
    /// Nothing has this number any more.
    Gone,
    /// It is not for us to see, or the drive does not answer.
    Silent,
}

/// Looks up very many numbers on one drive.
pub struct Numbers {
    drive: Open,
    /// It cannot give anything by its number.
    cannot: bool,
}

impl Numbers {
    pub fn new(letter: char) -> Option<Numbers> {
        let open = open_drive(letter)?;
        let cannot = drive(letter).is_none_or(|d| d.system != "NTFS");
        Some(Numbers { drive: open, cannot })
    }

    pub fn ask(&self, number: u64) -> Numbered {
        if self.cannot || number == 0 {
            return Numbered::Silent;
        }
        let which = [24u64, number, 0];
        // SAFETY: `which` has the size Windows expects. No rights are asked for: we only want to know where it is.
        let handle = unsafe { OpenFileById(self.drive.0, which.as_ptr().cast(), 0, SHARE_ALL, null(), FOLDERS_TOO) };
        if handle == INVALID {
            return if matches!(last_error(), 2 | 3 | 87) { Numbered::Gone } else { Numbered::Silent };
        }
        let (file, mut about) = (Open(handle), AboutFile::default());
        // SAFETY: the file is open for as long as we hold it, and the answer has the documented form.
        let ok = unsafe { GetFileInformationByHandle(file.0, &mut about) };
        let Some(path) = final_path(&file).filter(|p| ok != 0 && p.get(5) == Some(&58)) else { return Numbered::Silent };
        let mut path = path[4..].strip_suffix(&[92]).unwrap_or(&path[4..]).to_vec();
        // The second name in our safety net is not a place where anybody would look for it.
        if is_in_net(&path) {
            let Some(other) = names_on_drive(&path).into_iter().find(|name| !is_in_net(name)) else { return Numbered::Gone };
            path = [&path[..2], &other].concat();
        }
        let folder = about.attributes & FOLDER != 0;
        let size = if folder { 0 } else { (about.size[0] as u64) << 32 | about.size[1] as u64 };
        Numbered::At { path, folder, size, time: about.times[4] as u64 | (about.times[5] as u64) << 32 }
    }
}

/// Whether a place is the safety net, or in it.
pub fn is_in_net(path: &[u16]) -> bool {
    path.split(|&c| c == 92).any(|part| part.iter().copied().eq(crate::scan::NET.encode_utf16()))
}

/// Every name that a file has on its drive, as whole paths without the letter.
fn names_on_drive(path: &[u16]) -> Vec<Vec<u16>> {
    let path: Vec<u16> = r"\\?\".encode_utf16().chain(path.iter().copied()).chain([0]).collect();
    let mut name = vec![0u16; 32768];
    let mut len = name.len() as u32;
    let mut all = Vec::new();
    // SAFETY: `path` ends in 0, and `len` always says how much room `name` has. What was found is closed once.
    unsafe {
        let find = FindFirstFileNameW(path.as_ptr(), 0, &mut len, name.as_mut_ptr());
        let mut more = find != INVALID;
        while more {
            all.push(name[..(len as usize).min(name.len())].split(|&c| c == 0).next().unwrap_or_default().to_vec());
            len = name.len() as u32;
            more = FindNextFileNameW(find, &mut len, name.as_mut_ptr()) != 0;
        }
        if find != INVALID {
            FindClose(find);
        }
    }
    all
}

/// The number a drive gave to a file or folder. 0 if it does not say.
pub fn number_of(path: &[u16]) -> u64 {
    let path: Vec<u16> = r"\\?\".encode_utf16().chain(path.iter().copied()).chain([0]).collect();
    // SAFETY: `path` ends in 0. No rights are asked for.
    let handle = unsafe { CreateFileW(path.as_ptr(), 0, SHARE_ALL, null(), OPEN_EXISTING, FOLDERS_TOO | 0x0020_0000, null_mut()) }; // and the thing itself, not where it points
    if handle == INVALID {
        return 0;
    }
    let (file, mut about) = (Open(handle), AboutFile::default());
    // SAFETY: the file is open for as long as we hold it, and the answer has the documented form.
    let ok = unsafe { GetFileInformationByHandle(file.0, &mut about) };
    if ok != 0 { (about.number[0] as u64) << 32 | about.number[1] as u64 } else { 0 }
}

/// How many names a file has on its drive. None if it is not there.
pub fn names_of(path: &[u16]) -> Option<u32> {
    let path: Vec<u16> = r"\\?\".encode_utf16().chain(path.iter().copied()).chain([0]).collect();
    // SAFETY: `path` ends in 0. No rights are asked for.
    let handle = unsafe { CreateFileW(path.as_ptr(), 0, SHARE_ALL, null(), OPEN_EXISTING, FOLDERS_TOO | 0x0020_0000, null_mut()) };
    let file = (handle != INVALID).then(|| Open(handle))?;
    let mut about = AboutFile::default();
    // SAFETY: the file is open for as long as we hold it, and the answer has the documented form.
    (unsafe { GetFileInformationByHandle(file.0, &mut about) } != 0).then_some(about.names)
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

/// The drive a file is on and its number there. Two names with the same answer are one file.
pub fn which_file(file: &std::fs::File) -> Option<(u32, u64)> {
    use std::os::windows::io::AsRawHandle;
    let mut about = AboutFile::default();
    // SAFETY: the file is open for as long as we hold it, and the answer has the documented form.
    let ok = unsafe { GetFileInformationByHandle(file.as_raw_handle().cast(), &mut about) };
    (ok != 0).then(|| (about.drive, (about.number[0] as u64) << 32 | about.number[1] as u64))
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

/// This thread goes before others while somebody is waiting for it. Only for short work, and to be ended with `false`.
pub fn go_first(yes: bool) {
    // SAFETY: this only concerns the thread that asks. If Windows says no, it runs like the others.
    unsafe { SetThreadPriority(GetCurrentThread(), yes as i32) };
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

/// Text in one of the older ways to write letters, by its number. As it is, where Windows does not know the way.
pub fn old_letters(page: u32, bytes: &[u8]) -> String {
    let mut out = vec![0u16; bytes.len()];
    let len = i32::try_from(bytes.len()).unwrap_or(0);
    // SAFETY: both have the length that is given, and no way needs more signs than there are bytes.
    let wrote = unsafe { MultiByteToWideChar(page, 0, bytes.as_ptr(), len, out.as_mut_ptr(), len) };
    if wrote <= 0 {
        return bytes.iter().map(|&b| crate::pdf::windows_letter(b)).collect();
    }
    String::from_utf16_lossy(&out[..wrote as usize])
}

// ---------- Parts of Windows that are only fetched when they are needed ----------

/// A library in Windows' own folder. It stays for as long as the app runs.
struct Library(Handle);
// SAFETY: it is only a number, and Windows lets every thread use it.
unsafe impl Send for Library {}
unsafe impl Sync for Library {}

impl Library {
    fn open(name: &str) -> Library {
        let name: Vec<u16> = name.encode_utf16().chain([0]).collect();
        // SAFETY: the name ends with a zero. 0x800 looks in Windows' own folder and nowhere else.
        Library(unsafe { LoadLibraryExW(name.as_ptr(), null_mut(), 0x800) })
    }

    /// One of its functions. The name ends with a zero.
    fn find(&self, name: &'static [u8]) -> Option<*mut c_void> {
        assert_eq!(name.last(), Some(&0));
        // SAFETY: the library is open and the name ends with a zero.
        let it = if self.0.is_null() { null_mut() } else { unsafe { GetProcAddress(self.0, name.as_ptr()) } };
        (!it.is_null()).then_some(it)
    }
}

type OpenWay = unsafe extern "system" fn(*mut Handle, *const u16, *const u16, u32) -> i32;
type HashAll = unsafe extern "system" fn(Handle, *const u8, u32, *const u8, u32, *mut u8, u32) -> i32;
type SetValue = unsafe extern "system" fn(Handle, *const u16, *const u8, u32, u32) -> i32;
type MakeKey = unsafe extern "system" fn(Handle, *mut Handle, *mut u8, u32, *const u8, u32, u32) -> i32;
type Turn = unsafe extern "system" fn(Handle, *const u8, u32, *const c_void, *mut u8, u32, *mut u8, u32, *mut u32, u32) -> i32;
type CloseKey = unsafe extern "system" fn(Handle) -> i32;

/// What Windows can do with secrets.
struct Secrets {
    ways: [Handle; 7],
    hash: HashAll,
    key: MakeKey,
    lock: Turn,
    unlock: Turn,
    close: CloseKey,
}
// SAFETY: the ways are never changed after they were made, and Windows lets every thread use them.
unsafe impl Send for Secrets {}
unsafe impl Sync for Secrets {}

fn secrets() -> Option<&'static Secrets> {
    static ALL: std::sync::OnceLock<Option<Secrets>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| {
        let library = Library::open("bcrypt.dll");
        // SAFETY: these are the shapes that Windows gives for these functions.
        let (open, set, all) = unsafe {
            let open: OpenWay = std::mem::transmute(library.find(b"BCryptOpenAlgorithmProvider\0")?);
            let set: SetValue = std::mem::transmute(library.find(b"BCryptSetProperty\0")?);
            let all = Secrets {
                ways: [null_mut(); 7],
                hash: std::mem::transmute::<*mut c_void, HashAll>(library.find(b"BCryptHash\0")?),
                key: std::mem::transmute::<*mut c_void, MakeKey>(library.find(b"BCryptGenerateSymmetricKey\0")?),
                lock: std::mem::transmute::<*mut c_void, Turn>(library.find(b"BCryptEncrypt\0")?),
                unlock: std::mem::transmute::<*mut c_void, Turn>(library.find(b"BCryptDecrypt\0")?),
                close: std::mem::transmute::<*mut c_void, CloseKey>(library.find(b"BCryptDestroyKey\0")?),
            };
            (open, set, all)
        };
        let mut all = all;
        let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
        // The number is 8 for a hash that takes a key.
        for (way, (name, how)) in all.ways.iter_mut().zip([("MD5", 0), ("SHA256", 0), ("SHA384", 0), ("SHA512", 0), ("AES", 0), ("AES", 0), ("SHA1", 8)]) {
            // SAFETY: there is room for the handle, and the name ends with a zero.
            if unsafe { open(way, wide(name).as_ptr(), null(), how) } != 0 {
                return None;
            }
        }
        let what = wide("ChainingMode");
        let good = [(4, "ChainingModeCBC"), (5, "ChainingModeECB")].iter().all(|(way, how)| {
            let how = wide(how);
            // SAFETY: both texts end with a zero, and the length is that of the second one in bytes.
            unsafe { set(all.ways[*way], what.as_ptr(), how.as_ptr().cast(), how.len() as u32 * 2, 0) == 0 }
        });
        good.then_some(all)
    })
    .as_ref()
}

/// A fingerprint of all the parts, one after the other. 5 is MD5, the others are SHA with so many bits.
pub fn hash(kind: u32, parts: &[&[u8]]) -> Option<Vec<u8>> {
    let all = secrets()?;
    let (way, long) = match kind {
        5 => (0, 16),
        256 => (1, 32),
        384 => (2, 48),
        _ => (3, 64),
    };
    let (from, mut out) = (parts.concat(), vec![0; long]);
    // SAFETY: both have the lengths that are given, and no key is used.
    (unsafe { (all.hash)(all.ways[way], null(), 0, from.as_ptr(), u32::try_from(from.len()).ok()?, out.as_mut_ptr(), long as u32) } == 0).then_some(out)
}

type OpenHash = unsafe extern "system" fn(Handle, *mut Handle, *mut u8, u32, *const u8, u32, u32) -> i32;
type AddToHash = unsafe extern "system" fn(Handle, *const u8, u32, u32) -> i32;
type EndHash = unsafe extern "system" fn(Handle, *mut u8, u32, u32) -> i32;
type CloseHash = unsafe extern "system" fn(Handle) -> i32;

/// The same for something that comes piece by piece, because it is too big to have at once.
pub struct Hasher {
    own: Handle,
    long: usize,
    add: AddToHash,
    end: EndHash,
    close: CloseHash,
    _library: Library,
}

impl Hasher {
    pub fn new(kind: u32) -> Option<Hasher> {
        let (way, long) = match kind {
            5 => (0, 16),
            256 => (1, 32),
            384 => (2, 48),
            _ => (3, 64),
        };
        Hasher::open(way, long, &[])
    }

    /// Only who has the key gets the same number. It is SHA with 160 bits, as zips have it.
    pub fn signed(key: &[u8]) -> Option<Hasher> {
        Hasher::open(6, 20, key)
    }

    fn open(way: usize, long: usize, key: &[u8]) -> Option<Hasher> {
        let all = secrets()?;
        let library = Library::open("bcrypt.dll");
        let mut own = null_mut();
        // SAFETY: these are the shapes that Windows gives for these functions. It makes the room for the work itself, and
        // the way is never closed.
        unsafe {
            let open: OpenHash = std::mem::transmute(library.find(b"BCryptCreateHash\0")?);
            let add: AddToHash = std::mem::transmute(library.find(b"BCryptHashData\0")?);
            let end: EndHash = std::mem::transmute(library.find(b"BCryptFinishHash\0")?);
            let close: CloseHash = std::mem::transmute(library.find(b"BCryptDestroyHash\0")?);
            (open(all.ways[way], &mut own, null_mut(), 0, if key.is_empty() { null() } else { key.as_ptr() }, key.len() as u32, 0) == 0).then_some(Hasher { own, long, add, end, close, _library: library })
        }
    }

    pub fn add(&mut self, bytes: &[u8]) -> bool {
        // SAFETY: it is open, and the length is that of the bytes.
        bytes.chunks(1 << 30).all(|some| unsafe { (self.add)(self.own, some.as_ptr(), some.len() as u32, 0) } == 0)
    }

    pub fn end(self) -> Option<Vec<u8>> {
        let mut out = vec![0; self.long];
        // SAFETY: it is open, and there is just as much room as this kind needs.
        (unsafe { (self.end)(self.own, out.as_mut_ptr(), out.len() as u32, 0) } == 0).then_some(out)
    }
}

impl Drop for Hasher {
    fn drop(&mut self) {
        // SAFETY: it was opened by us, and is closed once.
        unsafe { (self.close)(self.own) };
    }
}

/// AES in blocks that lead to each other. What comes in has to be a number of whole blocks.
pub fn aes(key: &[u8], start: &[u8; 16], data: &[u8], lock: bool) -> Option<Vec<u8>> {
    let all = secrets()?;
    let len = u32::try_from(data.len()).ok().filter(|len| len.is_multiple_of(16))?;
    let (mut start, mut out, mut own, mut wrote) = (*start, vec![0; data.len()], null_mut(), 0);
    if data.is_empty() {
        return Some(out);
    }
    // SAFETY: Windows makes the room for the key itself, everything has the lengths that are given, and the key is
    // closed once.
    unsafe {
        if (all.key)(all.ways[4], &mut own, null_mut(), 0, key.as_ptr(), key.len() as u32, 0) != 0 {
            return None;
        }
        let turn = if lock { all.lock } else { all.unlock };
        let done = turn(own, data.as_ptr(), len, null(), start.as_mut_ptr(), 16, out.as_mut_ptr(), len, &mut wrote, 0);
        (all.close)(own);
        (done == 0 && wrote == len).then_some(out)
    }
}

/// The same for something that comes piece by piece.
pub struct Aes {
    own: Handle,
    /// What the next block starts with. None if every block stands for itself.
    start: Option<[u8; 16]>,
}
// SAFETY: Windows lets any thread use a key, and this one is only used by whoever has it.
unsafe impl Send for Aes {}

impl Aes {
    pub fn new(key: &[u8], start: &[u8; 16]) -> Option<Aes> {
        Aes::open(4, key, Some(*start))
    }

    pub fn each(key: &[u8]) -> Option<Aes> {
        Aes::open(5, key, None)
    }

    fn open(way: usize, key: &[u8], start: Option<[u8; 16]>) -> Option<Aes> {
        let (all, mut own) = (secrets()?, null_mut());
        // SAFETY: Windows makes the room for the key itself, and the length is that of the key.
        (unsafe { (all.key)(all.ways[way], &mut own, null_mut(), 0, key.as_ptr(), key.len() as u32, 0) } == 0).then_some(Aes { own, start })
    }

    /// Turns whole blocks, where they are. The next ones go on from there.
    pub fn turn(&mut self, data: &mut [u8], lock: bool) -> bool {
        let Some(all) = secrets() else { return false };
        let turn = if lock { all.lock } else { all.unlock };
        data.len().is_multiple_of(16)
            && data.chunks_mut(1 << 28).all(|some| {
                let (at, long, mut wrote) = (some.as_mut_ptr(), some.len() as u32, 0);
                let (start, room) = self.start.as_mut().map_or((null_mut(), 0), |s| (s.as_mut_ptr(), 16));
                // SAFETY: the key is open. What goes in and what comes out may be the same place, and both are as long as
                // it is said. Windows writes into the start what the next block goes on from.
                unsafe { turn(self.own, at, long, null(), start, room, at, long, &mut wrote, 0) == 0 && wrote == long }
            })
    }
}

impl Drop for Aes {
    fn drop(&mut self) {
        if let Some(all) = secrets() {
            // SAFETY: it was opened by us, and is closed once.
            unsafe { (all.close)(self.own) };
        }
    }
}

type Stretch = unsafe extern "system" fn(Handle, *const u8, u32, *const u8, u32, u64, *mut u8, u32, u32) -> i32;
type Random = unsafe extern "system" fn(Handle, *mut u8, u32, u32) -> i32;

/// Makes a key out of a password, the way zips have it.
pub fn stretch(password: &[u8], salt: &[u8], times: u64, long: usize) -> Option<Vec<u8>> {
    let (all, library, mut out) = (secrets()?, Library::open("bcrypt.dll"), vec![0; long]);
    // SAFETY: this is the shape that Windows gives for it, and all lengths are those of what they belong to.
    unsafe {
        let make: Stretch = std::mem::transmute(library.find(b"BCryptDeriveKeyPBKDF2\0")?);
        (make(all.ways[6], password.as_ptr(), password.len() as u32, salt.as_ptr(), salt.len() as u32, times, out.as_mut_ptr(), long as u32, 0) == 0).then_some(out)
    }
}

/// Numbers that nobody can guess. None if Windows has none, and then nothing may be locked.
pub fn random<const N: usize>() -> Option<[u8; N]> {
    let (library, mut out) = (Library::open("bcrypt.dll"), [0; N]);
    // SAFETY: this is the shape that Windows gives for it. With a 2 at the end it takes its own source, and no handle.
    unsafe {
        let make: Random = std::mem::transmute(library.find(b"BCryptGenRandom\0")?);
        (make(null_mut(), out.as_mut_ptr(), N as u32, 2) == 0).then_some(out)
    }
}

// ---------- Files with others in them, that Windows can read ----------

type Make = unsafe extern "C" fn() -> Handle;
type Tell = unsafe extern "C" fn(Handle) -> i32;
type OpenFile = unsafe extern "C" fn(Handle, *const u16, usize) -> i32;
type NextOne = unsafe extern "C" fn(Handle, *mut Handle) -> i32;
type NextBytes = unsafe extern "C" fn(Handle, *mut *const u8, *mut usize, *mut i64) -> i32;
type SayNumber = unsafe extern "C" fn(Handle) -> i64;
type SayWide = unsafe extern "C" fn(Handle) -> *const u16;
type SayBytes = unsafe extern "C" fn(Handle) -> *const u8;

/// The part of Windows that its own "tar" uses. It came with Windows 10.
struct Opener {
    make: Make,
    kinds: Vec<Tell>,
    open: OpenFile,
    next: NextOne,
    bytes: NextBytes,
    free: Tell,
    kind: Tell,
    size: SayNumber,
    time: SayNumber,
    wide: SayWide,
    plain: SayBytes,
    link: SayBytes,
    locked: Tell,
    any_locked: Tell,
    error: Tell,
}

fn opener() -> Option<&'static Opener> {
    static ALL: std::sync::OnceLock<Option<Opener>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| {
        let library = Library::open("archiveint.dll");
        let tell = |name: &'static [u8]| {
            // SAFETY: all functions that are looked up with this take one handle and give one number.
            library.find(name).map(|it| unsafe { std::mem::transmute::<*mut c_void, Tell>(it) })
        };
        // Only these are switched on. The library knows many more that nobody here asked for.
        let kinds: [&'static [u8]; 8] = [b"archive_read_support_format_rar\0", b"archive_read_support_format_rar5\0", b"archive_read_support_format_tar\0", b"archive_read_support_format_cab\0", b"archive_read_support_filter_gzip\0", b"archive_read_support_filter_bzip2\0", b"archive_read_support_filter_none\0", b"archive_read_support_format_gnutar\0"];
        // SAFETY: these are the shapes that the library gives for these functions.
        unsafe {
            Some(Opener {
                make: std::mem::transmute::<*mut c_void, Make>(library.find(b"archive_read_new\0")?),
                kinds: kinds.into_iter().filter_map(tell).collect(),
                open: std::mem::transmute::<*mut c_void, OpenFile>(library.find(b"archive_read_open_filename_w\0")?),
                next: std::mem::transmute::<*mut c_void, NextOne>(library.find(b"archive_read_next_header\0")?),
                bytes: std::mem::transmute::<*mut c_void, NextBytes>(library.find(b"archive_read_data_block\0")?),
                free: tell(b"archive_read_free\0")?,
                kind: tell(b"archive_entry_filetype\0")?,
                size: std::mem::transmute::<*mut c_void, SayNumber>(library.find(b"archive_entry_size\0")?),
                time: std::mem::transmute::<*mut c_void, SayNumber>(library.find(b"archive_entry_mtime\0")?),
                wide: std::mem::transmute::<*mut c_void, SayWide>(library.find(b"archive_entry_pathname_w\0")?),
                plain: std::mem::transmute::<*mut c_void, SayBytes>(library.find(b"archive_entry_pathname\0")?),
                link: std::mem::transmute::<*mut c_void, SayBytes>(library.find(b"archive_entry_hardlink\0")?),
                locked: tell(b"archive_entry_is_encrypted\0")?,
                any_locked: tell(b"archive_read_has_encrypted_entries\0")?,
                error: tell(b"archive_errno\0")?,
            })
        }
    })
    .as_ref()
}

/// One thing in such a file.
pub struct Inside {
    pub name: String,
    pub folder: bool,
    pub link: bool,
    pub size: u64,
    pub time: u64,
    pub locked: bool,
}

/// Goes through such a file from its start to its end.
pub struct Archive {
    with: &'static Opener,
    it: Handle,
}

impl Drop for Archive {
    fn drop(&mut self) {
        // SAFETY: it was made by the library and is given back once, here.
        unsafe { (self.with.free)(self.it) };
    }
}

impl Archive {
    pub fn open(path: &std::path::Path) -> Result<Archive, crate::zip::Trouble> {
        use std::os::windows::ffi::OsStrExt;
        let with = opener().ok_or(crate::zip::Trouble::Unknown(0))?;
        let name: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: the library makes the handle, which is checked, and the name ends with a zero.
        unsafe {
            let archive = Archive { with, it: (with.make)() };
            if archive.it.is_null() {
                return Err(crate::zip::Trouble::Drive(8));
            }
            for kind in &with.kinds {
                kind(archive.it);
            }
            if (with.open)(archive.it, name.as_ptr(), 1 << 17) < -20 { Err(archive.trouble(false)) } else { Ok(archive) }
        }
    }

    /// `known` is whether the library found out what kind of file it is. Asking for locked things before that crashes it.
    fn trouble(&self, known: bool) -> crate::zip::Trouble {
        // SAFETY: the handle is open.
        let (locked, error) = unsafe { (if known { (self.with.any_locked)(self.it) } else { 0 }, (self.with.error)(self.it)) };
        match error {
            _ if locked > 0 => crate::zip::Trouble::Locked,
            2 => crate::zip::Trouble::Drive(2),
            13 => crate::zip::Trouble::Drive(5),
            _ => crate::zip::Trouble::Damaged,
        }
    }

    pub fn next(&mut self) -> Result<Option<Inside>, crate::zip::Trouble> {
        let mut one = null_mut();
        // SAFETY: the handle is open, and there is room for the answer. What it points to is good until the next call.
        unsafe {
            match (self.with.next)(self.it, &mut one) {
                1 => return Ok(None),
                n if n < -20 || one.is_null() => return Err(self.trouble(true)),
                _ => {}
            }
            let (wide, plain) = ((self.with.wide)(one), (self.with.plain)(one));
            // Newer programs write UTF-8 without saying so. By chance, other letters hardly ever look like it.
            let bytes = if plain.is_null() { &[][..] } else { std::ffi::CStr::from_ptr(plain.cast()).to_bytes() };
            let name = if let Some(name) = std::str::from_utf8(bytes).ok().filter(|n| !n.is_ascii()) {
                name.to_string()
            } else if !wide.is_null() {
                let long = (0..32_768).take_while(|&n| *wide.add(n) != 0).count();
                String::from_utf16_lossy(std::slice::from_raw_parts(wide, long))
            } else {
                old_letters(1252, bytes)
            };
            let kind = (self.with.kind)(one) & 0xF000;
            let seconds = (self.with.time)(one);
            let time = if seconds > 0 { (seconds.min(1 << 36) as u64 + 11_644_473_600) * 10_000_000 } else { 0 };
            let (link, locked) = (!(self.with.link)(one).is_null(), (self.with.locked)(one) != 0);
            Ok(Some(Inside { name, folder: kind == 0x4000, link: link || !matches!(kind, 0x4000 | 0x8000), size: (self.with.size)(one).max(0) as u64, time, locked }))
        }
    }

    /// What is in the thing that came last. Holes in it are filled with nothing.
    pub fn read(&mut self, to: &mut dyn FnMut(&[u8]) -> Result<(), crate::zip::Trouble>) -> Result<(), crate::zip::Trouble> {
        let mut at = 0i64;
        loop {
            let (mut bytes, mut long, mut from) = (null(), 0usize, 0i64);
            // SAFETY: the handle is open, and there is room for the three answers.
            match unsafe { (self.with.bytes)(self.it, &mut bytes, &mut long, &mut from) } {
                1 => return Ok(()),
                n if n < -20 => return Err(self.trouble(true)),
                _ => {}
            }
            while at < from {
                let hole = (from - at).min(1 << 16);
                to(&vec![0; hole as usize])?;
                at += hole;
            }
            if long > 0 && !bytes.is_null() {
                // SAFETY: the library says that so many bytes are there, until the next call.
                to(unsafe { std::slice::from_raw_parts(bytes, long) })?;
                at += long as i64;
            }
        }
    }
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

#[cfg(test)]
mod drives_tell {
    use super::*;

    #[test]
    fn what_a_drive_says_about_itself() {
        for drive in drives() {
            let asked = Asked::new(drive.letter);
            println!("{}: {:?} {:?} {:?}", drive.letter, drive.kind, asked.as_ref().map(Asked::built), asked.map(Asked::whole).and_then(|a| a.worked()));
        }
        println!("{:?}", own());
    }

    #[test]
    fn an_app_that_holds_a_file_is_named() {
        let at = std::env::temp_dir().join(format!("speed-held-{}.txt", std::process::id()));
        std::fs::write(&at, "held").unwrap();
        // Another program that keeps it open for as long as it runs.
        let mut other = std::process::Command::new("powershell").args(["-NoProfile", "-Command", &format!("$f=[IO.File]::Open('{}','Open','Read','None'); 'held'; Start-Sleep 20", at.display())]).stdout(std::process::Stdio::piped()).spawn().unwrap();
        let mut said = [0; 4];
        std::io::Read::read_exact(other.stdout.as_mut().unwrap(), &mut said).unwrap();
        let since = std::time::Instant::now();
        let who = who_has_open(&[at.as_os_str().encode_wide().collect()]);
        println!("{who:?} after {:?}", since.elapsed());
        other.kill().unwrap();
        other.wait().unwrap();
        assert_eq!(who.len(), 1, "{who:?}");
        assert!(who_has_open(&[at.as_os_str().encode_wide().collect()]).is_empty());
        std::fs::remove_file(&at).unwrap();
    }
    use std::os::windows::ffi::OsStrExt;
}
