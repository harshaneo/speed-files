//! The few calls that change files and that Rust itself does not offer in a safe enough form.
//!
//! None of them can replace a file that is already there: `rename` and `copy_file` answer "taken" instead, and
//! Windows makes sure of that itself, so nobody can slip in between. `to_bin` never deletes for good.
#![allow(unsafe_code)]

use std::ffi::c_void;
use std::mem::transmute;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};

type Object = *mut c_void;

type OnProgress = unsafe extern "system" fn(i64, i64, i64, i64, u32, u32, Object, Object, *const c_void) -> u32;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn MoveFileExW(from: *const u16, to: *const u16, flags: u32) -> i32;
    fn CopyFileExW(from: *const u16, to: *const u16, progress: Option<OnProgress>, data: *const c_void, cancel: *mut i32, flags: u32) -> i32;
    fn CreateHardLinkW(new: *const u16, old: *const u16, security: *const c_void) -> i32;
    fn CreateDirectoryExW(like: *const u16, new: *const u16, security: *const c_void) -> i32;
    fn SetFileAttributesW(path: *const u16, attributes: u32) -> i32;
    fn ReplaceFileW(old: *const u16, new: *const u16, keep: *const u16, flags: u32, one: *const c_void, two: *const c_void) -> i32;
    fn GetLastError() -> u32;
    fn LoadLibraryExW(name: *const u16, reserved: *mut c_void, flags: u32) -> *mut c_void;
    fn GetProcAddress(library: *mut c_void, name: *const u8) -> *const c_void;
    fn DeviceIoControl(device: *mut c_void, what: u32, given: *const c_void, given_bytes: u32, into: *mut c_void, bytes: u32, used: *mut u32, later: *mut c_void) -> i32;
    fn GetVolumePathNameW(path: *const u16, volume: *mut u16, len: u32) -> i32;
    fn GetVolumeNameForVolumeMountPointW(place: *const u16, name: *mut u16, len: u32) -> i32;
    fn GetDriveTypeW(root: *const u16) -> u32;
    fn GetDiskFreeSpaceExW(root: *const u16, free_to_me: *mut u64, total: *mut u64, free: *mut u64) -> i32;
}

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoInitializeEx(reserved: *mut c_void, how: u32) -> i32;
    fn CoUninitialize();
    fn CoCreateInstance(class: *const Guid, outer: Object, context: u32, kind: *const Guid, object: *mut Object) -> i32;
    fn CoTaskMemFree(memory: *mut c_void);
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn SHCreateItemFromParsingName(path: *const u16, bind: Object, kind: *const Guid, item: *mut Object) -> i32;
    fn SHChangeNotify(what: i32, flags: u32, one: *const c_void, two: *const c_void);
    fn SHQueryRecycleBinW(path: *const u16, info: *mut BinInfo) -> i32;
    fn SHEmptyRecycleBinW(window: Object, path: *const u16, flags: u32) -> i32;
}

/// The functions for devices. They are only fetched when somebody takes a drive out, so the start stays quick.
macro_rules! devices {
    ($($name:ident($($kind:ty),*);)*) => {
        #[allow(non_snake_case)]
        struct Devices { $($name: unsafe extern "system" fn($($kind),*) -> u32),* }

        impl Devices {
            fn load() -> Option<Devices> {
                let library: Vec<u16> = "cfgmgr32.dll\0".encode_utf16().collect();
                // SAFETY: all names end in 0. The flag means: only from the Windows folder. The forms are the documented
                // ones, and the library stays loaded.
                unsafe {
                    let library = LoadLibraryExW(library.as_ptr(), null_mut(), 0x800);
                    if library.is_null() {
                        return None;
                    }
                    Some(Devices { $($name: {
                        let f = GetProcAddress(library, concat!(stringify!($name), "\0").as_ptr());
                        if f.is_null() {
                            return None;
                        }
                        transmute::<*const c_void, unsafe extern "system" fn($($kind),*) -> u32>(f)
                    }),* })
                }
            }
        }
    };
}

devices! {
    CM_Get_Device_Interface_List_SizeW(*mut u32, *const Guid, *const u16, u32);
    CM_Get_Device_Interface_ListW(*const Guid, *const u16, *mut u16, u32, u32);
    CM_Get_Device_Interface_PropertyW(*const u16, *const PropertyKey, *mut u32, *mut c_void, *mut u32, u32);
    CM_Locate_DevNodeW(*mut u32, *const u16, u32);
    CM_Get_Parent(*mut u32, u32, u32);
    CM_Get_Device_IDW(u32, *mut u16, u32, u32);
    CM_Get_DevNode_Registry_PropertyW(u32, u32, *mut u32, *mut c_void, *mut u32, u32);
    CM_Request_Device_EjectW(u32, *mut u32, *mut u16, u32, u32);
}
#[repr(C)]
struct PropertyKey(Guid, u32);

const DISKS: Guid = Guid(0x53F56307, 0xB6BF, 0x11D0, [0x94, 0xF2, 0x00, 0xA0, 0xC9, 0x1E, 0xFB, 0x8B]);
const DEVICE_NAME: PropertyKey = PropertyKey(Guid(0x78C34FC8, 0x104A, 0x4ACA, [0x9E, 0xA4, 0x52, 0x4D, 0x52, 0x99, 0x6E, 0x57]), 256);

#[link(name = "advapi32")]
unsafe extern "system" {
    fn RegGetValueW(root: Object, key: *const u16, value: *const u16, flags: u32, kind: *mut u32, into: *mut c_void, bytes: *mut u32) -> i32;
    fn RegSetKeyValueW(root: Object, key: *const u16, value: *const u16, kind: u32, from: *const c_void, bytes: u32) -> i32;
    fn RegDeleteKeyValueW(root: Object, key: *const u16, value: *const u16) -> i32;
    fn RegOpenKeyExW(root: Object, key: *const u16, options: u32, access: u32, into: *mut Object) -> i32;
    fn RegQueryInfoKeyW(key: Object, class: *mut u16, class_len: *mut u32, reserved: *mut u32, keys: *mut u32, key_len: *mut u32, class_most: *mut u32, values: *mut u32, name_len: *mut u32, value_len: *mut u32, security: *mut u32, time: *mut u64) -> i32;
    fn RegDeleteKeyW(root: Object, key: *const u16) -> i32;
    fn RegDeleteTreeW(root: Object, key: *const u16) -> i32;
    fn RegEnumKeyExW(key: Object, n: u32, name: *mut u16, long: *mut u32, reserved: *mut u32, class: *mut u16, class_len: *mut u32, time: *mut u64) -> i32;
    fn RegCloseKey(key: Object) -> i32;
}

#[repr(C)]
#[derive(PartialEq)]
struct Guid(u32, u16, u16, [u8; 8]);

const FILE_OPERATION: Guid = Guid(0x3AD05575, 0x8857, 0x4850, [0x92, 0x77, 0x11, 0xB8, 0x5B, 0xDB, 0x8E, 0x09]);
const I_FILE_OPERATION: Guid = Guid(0x947AAB5F, 0x0A5C, 0x4C13, [0xB4, 0xD6, 0x4B, 0xF7, 0x83, 0x6F, 0xC9, 0xF8]);
const I_SHELL_ITEM: Guid = Guid(0x43826D1E, 0xE718, 0x42EE, [0xBC, 0x55, 0xA1, 0xE2, 0x61, 0xC3, 0x7B, 0xFE]);
const I_UNKNOWN: Guid = Guid(0, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
const SHELL_LINK: Guid = Guid(0x00021401, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
const I_SHELL_LINK: Guid = Guid(0x000214F9, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
const I_PERSIST_FILE: Guid = Guid(0x0000010B, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
const I_SINK: Guid = Guid(0x04B0F1A7, 0x9490, 0x44BC, [0x96, 0xE1, 0x42, 0x96, 0xA3, 0x12, 0x52, 0xE2]);

/// Calls number `$slot` in the list of functions of a Windows object.
macro_rules! call {
    ($object:expr, $slot:literal, ($($kind:ty),*) $(-> $answer:ty)?, $($value:expr),* $(,)?) => {{
        let object: Object = $object;
        let table = *object.cast::<*const *const c_void>();
        let f: unsafe extern "system" fn(Object $(, $kind)*) $(-> $answer)? = transmute(*table.add($slot));
        f(object $(, $value)*)
    }};
}

/// A Windows object that we hold one share of.
struct Shared(Object);

impl Drop for Shared {
    fn drop(&mut self) {
        // SAFETY: we own one share, and give it back once. Slot 2 is Release in every Windows object.
        unsafe { call!(self.0, 2, () -> u32,) };
    }
}

fn ended(path: &[u16]) -> Vec<u16> {
    path.iter().copied().chain([0]).collect()
}

fn answer(ok: i32) -> Result<(), u32> {
    // SAFETY: takes nothing and cannot fail.
    if ok != 0 { Ok(()) } else { Err(unsafe { GetLastError() }) }
}

/// Which disk something is on: its kind and its number. Only asks, so it needs no rights and disturbs nobody.
fn disk_of(place: &str) -> Option<(u32, u32)> {
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    const GET_NUMBER: u32 = 0x002D_1080;
    let device = std::fs::OpenOptions::new().access_mode(0).share_mode(3).open(place).ok()?;
    let (mut number, mut used) = ([0u32; 3], 0);
    // SAFETY: the device stays open through the call, and Windows writes at most the 12 bytes we say.
    let ok = unsafe { DeviceIoControl(device.as_raw_handle(), GET_NUMBER, null(), 0, number.as_mut_ptr().cast(), 12, &mut used, null_mut()) };
    (ok != 0 && used == 12).then_some((number[0], number[1]))
}

/// The device a disk is, for Windows' device calls.
fn device_of(devices: &Devices, disk: (u32, u32)) -> Option<u32> {
    let mut len = 0;
    // SAFETY: only writes the length.
    if unsafe { (devices.CM_Get_Device_Interface_List_SizeW)(&mut len, &DISKS, null(), 0) } != 0 {
        return None;
    }
    let mut list = vec![0u16; len as usize + 1];
    // SAFETY: the list has the room we say.
    if unsafe { (devices.CM_Get_Device_Interface_ListW)(&DISKS, null(), list.as_mut_ptr(), len, 0) } != 0 {
        return None;
    }
    let place = list.split(|&c| c == 0).filter(|p| !p.is_empty()).find(|p| disk_of(&String::from_utf16_lossy(p)) == Some(disk))?;
    let (mut name, mut kind, mut bytes, mut device) = ([0u16; 401], 0, 800, 0);
    // SAFETY: the place ends in 0, and the name has the 800 bytes we say, with a 0 behind them.
    unsafe {
        if (devices.CM_Get_Device_Interface_PropertyW)(ended(place).as_ptr(), &DEVICE_NAME, &mut kind, name.as_mut_ptr().cast(), &mut bytes, 0) != 0 {
            return None;
        }
        ((devices.CM_Locate_DevNodeW)(&mut device, name.as_ptr(), 0) == 0).then_some(device)
    }
}

/// Whether a device hangs on USB. Some disks inside a PC call themselves removable too, and those stay where they are.
fn is_usb(devices: &Devices, device: u32) -> bool {
    let mut name = [0u16; 201];
    // SAFETY: the name has room for the 200 letters we say, and a 0 behind them.
    let ok = unsafe { (devices.CM_Get_Device_IDW)(device, name.as_mut_ptr(), 200, 0) } == 0;
    ok && String::from_utf16_lossy(&name).to_ascii_uppercase().starts_with(r"USB\")
}

/// Asks Windows to let go of a USB drive, so it can be pulled out. Windows writes down everything that is still on
/// its way first, and says no while somebody uses the drive. Then we get the name of who does, if it is known.
/// A drive that is built in is never touched.
pub fn take_out_drive(letter: char) -> Result<(), Option<String>> {
    const CAPABILITIES: u32 = 0x10;
    const REMOVABLE: u32 = 4;
    let devices = Devices::load().ok_or(None)?;
    let mut device = disk_of(&format!(r"\\.\{letter}:")).and_then(|disk| device_of(&devices, disk)).ok_or(None)?;
    // The disk itself is only a part of the stick. What comes out is the first thing above it that can.
    for _ in 0..4 {
        let (mut parent, mut can, mut kind, mut bytes) = (0, 0u32, 0, 4);
        // SAFETY: all of these are ours, and `can` has the 4 bytes we say.
        unsafe {
            if (devices.CM_Get_Parent)(&mut parent, device, 0) != 0 {
                return Err(None);
            }
            if (devices.CM_Get_DevNode_Registry_PropertyW)(parent, CAPABILITIES, &mut kind, (&raw mut can).cast(), &mut bytes, 0) != 0 {
                can = 0;
            }
        }
        device = parent;
        if can & REMOVABLE == 0 || !is_usb(&devices, device) {
            continue;
        }
        let (mut veto, mut who) = (0, [0u16; 260]);
        // SAFETY: the name has the room we say. With somewhere to write the reason, Windows shows no window of its own.
        let result = unsafe { (devices.CM_Request_Device_EjectW)(device, &mut veto, who.as_mut_ptr(), 260, 0) };
        if result == 0 && veto == 0 {
            return Ok(());
        }
        let who = String::from_utf16_lossy(who.split(|&c| c == 0).next().unwrap_or_default());
        // Only for apps and services this is a name that says something.
        return Err(Some(who).filter(|w| matches!(veto, 3 | 4) && !w.is_empty()));
    }
    Err(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_device_of_a_disk() {
        // Only looks. Nothing here may ever ask for a real drive to be let go.
        let system = std::env::var("SystemDrive").unwrap();
        let disk = disk_of(&format!(r"\\.\{system}")).unwrap();
        let devices = Devices::load().unwrap();
        let device = device_of(&devices, disk).unwrap();
        assert!(!is_usb(&devices, device));
        assert_eq!(disk_of(r"\\.\nothing like this:"), None);
    }
}

/// Gives a thing another name or folder on the same drive. In one step: it is either fully done or not at all.
/// Gives a file one more name on the same drive. It is there until the last of its names is taken away.
pub fn second_name(file: &[u16], name: &[u16]) -> Result<(), u32> {
    let (file, name) = (ended(file), ended(name));
    // SAFETY: both texts end in 0, and the last has to be null.
    answer(unsafe { CreateHardLinkW(name.as_ptr(), file.as_ptr(), null()) })
}

/// Fails if the new name is taken, or if it would have to go to another drive.
pub fn rename(from: &[u16], to: &[u16]) -> Result<(), u32> {
    let (from, to) = (ended(from), ended(to));
    // SAFETY: both texts end in 0. No flags: do not replace, do not copy to another drive.
    answer(unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), 0) })
}

/// The new writing of a file takes the place of the old one, with its name, its rights and the day it was made. This is
/// only for a file that was written once more by ourselves, with everything in it that was in the old one.
pub fn take_over(old: &[u16], new: &[u16]) -> Result<(), u32> {
    const RIGHTS_IF_POSSIBLE: u32 = 2;
    let (old, new) = (ended(old), ended(new));
    // SAFETY: both texts end in 0, and nothing else is passed.
    answer(unsafe { ReplaceFileW(old.as_ptr(), new.as_ptr(), null(), RIGHTS_IF_POSSIBLE, null(), null()) })
}

/// Copies one file with everything that belongs to it. Fails if the new name is taken.
/// `done` grows while it runs. `goes_on` is asked again and again, and may take its time to pause the copy.
/// When it says no, the copy ends early and leaves nothing.
pub fn copy_file(from: &[u16], to: &[u16], done: &AtomicU64, goes_on: &dyn Fn() -> bool) -> Result<(), u32> {
    struct Told<'a> {
        done: &'a AtomicU64,
        goes_on: &'a dyn Fn() -> bool,
        before: AtomicU64,
    }
    unsafe extern "system" fn on_progress(_: i64, copied: i64, _: i64, _: i64, _: u32, _: u32, _: Object, _: Object, told: *const c_void) -> u32 {
        // SAFETY: this is the `Told` below, which lives as long as the call that calls us.
        let told = unsafe { &*told.cast::<Told>() };
        let before = told.before.swap(copied as u64, Relaxed);
        told.done.fetch_add((copied as u64).saturating_sub(before), Relaxed);
        !(told.goes_on)() as u32 // 1: stop, and take away what was written
    }
    let (from, to) = (ended(from), ended(to));
    let told = Told { done, goes_on, before: AtomicU64::new(0) };
    // SAFETY: both texts end in 0, and `told` outlives the call. Flags: fail if it exists, copy links as links.
    answer(unsafe { CopyFileExW(from.as_ptr(), to.as_ptr(), Some(on_progress), (&raw const told).cast(), null_mut(), 0x1 | 0x800) })
}

#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtFlushBuffersFileEx(file: *mut c_void, flags: u32, more: *const c_void, bytes: u32, result: *mut [usize; 2]) -> i32;
}

/// Hands a file over to the drive, without waiting until the drive has really put it down.
/// After many of these, one full wait counts for all of them. False if the drive does not know this way.
pub fn hand_over(file: &std::fs::File) -> bool {
    use std::os::windows::io::AsRawHandle;
    const NO_WAIT: u32 = 2;
    let mut result = [0usize; 2];
    // SAFETY: the file is open while we borrow it, there is nothing more to say, and the space for the result is ours.
    unsafe { NtFlushBuffersFileEx(file.as_raw_handle().cast(), NO_WAIT, null(), 0, &mut result) >= 0 }
}

/// Makes another link that leads to the same folder.
pub fn copy_folder_link(from: &[u16], to: &[u16]) -> Result<(), u32> {
    let (from, to) = (ended(from), ended(to));
    // SAFETY: both texts end in 0. Fails if the new name is taken.
    answer(unsafe { CreateDirectoryExW(from.as_ptr(), to.as_ptr(), null()) })
}

pub fn set_attributes(path: &[u16], attributes: u32) -> Result<(), u32> {
    let path = ended(path);
    // SAFETY: the text ends in 0. 0x80 is how Windows says "none".
    answer(unsafe { SetFileAttributesW(path.as_ptr(), if attributes == 0 { 0x80 } else { attributes }) })
}

/// The drive a thing is on, such as `C:\`, or the folder where another drive was hung in.
fn volume(path: &[u16]) -> Option<Vec<u16>> {
    let path = ended(path);
    let mut found = vec![0u16; path.len() + 8];
    // SAFETY: the text ends in 0, and the space is ours and passed with its true length.
    answer(unsafe { GetVolumePathNameW(path.as_ptr(), found.as_mut_ptr(), found.len() as u32) }).ok()?;
    found.truncate(found.iter().position(|&c| c == 0)?);
    Some(found)
}

/// How many bytes this person may still write there.
pub fn room(path: &[u16]) -> Option<u64> {
    let volume = ended(&volume(path)?);
    let mut free = 0;
    // SAFETY: the text ends in 0, the number is ours, the others may be null.
    answer(unsafe { GetDiskFreeSpaceExW(volume.as_ptr(), &mut free, null_mut(), null_mut()) }).ok()?;
    Some(free)
}

/// What the recycle bin of a drive takes. None if the drive has none, otherwise the most bytes one thing may have.
pub fn bin_room(path: &[u16]) -> Option<u64> {
    let volume = ended(&volume(path)?);
    // SAFETY: the text ends in 0.
    if unsafe { GetDriveTypeW(volume.as_ptr()) } != 3 {
        return None; // only drives that are built in have one
    }
    let mut name = [0u16; 64];
    // SAFETY: the text ends in 0, and the space is ours and passed with its true length.
    if unsafe { GetVolumeNameForVolumeMountPointW(volume.as_ptr(), name.as_mut_ptr(), 64) } == 0 {
        return None;
    }
    // From \\?\Volume{...}\ only the part in braces.
    let text = String::from_utf16_lossy(&name);
    let id = &text[text.find('{')?..=text.find('}')?];
    let key = format!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\BitBucket\Volume\{id}");
    if bin_setting(&key, "NukeOnDelete") == Some(1) {
        return None;
    }
    // Not written down until the bin is used for the first time. Windows then takes 5 % of the drive or more.
    Some(bin_setting(&key, "MaxCapacity").map_or(1 << 30, |mb| mb as u64 * (1 << 20)))
}

fn bin_setting(key: &str, value: &str) -> Option<u32> {
    let wide = |t: &str| t.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (key, value, mut found, mut bytes) = (wide(key), wide(value), 0u32, 4u32);
    // SAFETY: only reads one number (0x10) into four bytes that are ours. The handle means "this person's settings".
    let result = unsafe { RegGetValueW(0xFFFF_FFFF_8000_0001usize as Object, key.as_ptr(), value.as_ptr(), 0x10, null_mut(), (&raw mut found).cast(), &mut bytes) };
    (result == 0).then_some(found)
}

// ---------- What opens folders ----------

/// "This person's settings", for the functions about them.
const PERSON: Object = 0xFFFF_FFFF_8000_0001usize as Object;

/// A text in the settings of Windows. The kind says whether names like %SystemRoot% in it stand for something.
#[derive(Clone, Debug, PartialEq)]
pub struct Setting {
    kind: u32,
    text: Vec<u16>,
}

impl Setting {
    pub fn text(text: &str) -> Setting {
        Setting::with_kind(1, text)
    }

    pub fn with_kind(kind: u32, text: &str) -> Setting {
        Setting { kind, text: with_end(text) }
    }

    pub fn is(&self, text: &str) -> bool {
        self.text == with_end(text)
    }
}

fn with_end(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// A text among this person's settings. An empty name is the value of the key itself.
pub fn setting(key: &str, name: &str) -> Option<Setting> {
    let (key, name) = (with_end(key), with_end(name));
    let (mut kind, mut bytes) = (0u32, 0u32);
    // Only texts, and as they are written (0x10000000).
    let read = |into: *mut c_void, kind: &mut u32, bytes: &mut u32| unsafe {
        // SAFETY: both texts end with a 0, and never more than `bytes` is written.
        RegGetValueW(PERSON, key.as_ptr(), name.as_ptr(), 0x1000_0006, kind, into, bytes)
    };
    if read(null_mut(), &mut kind, &mut bytes) != 0 {
        return None;
    }
    let mut text = vec![0u16; bytes as usize / 2 + 1];
    bytes = text.len() as u32 * 2;
    if read(text.as_mut_ptr().cast(), &mut kind, &mut bytes) != 0 {
        return None;
    }
    text.truncate(bytes as usize / 2);
    Some(Setting { kind, text })
}

/// Writes it, and makes the key if there is none.
pub fn put_setting(key: &str, name: &str, to: &Setting) -> bool {
    let (key, name) = (with_end(key), with_end(name));
    // SAFETY: all three texts end with a 0, and the length is the real one.
    unsafe { RegSetKeyValueW(PERSON, key.as_ptr(), name.as_ptr(), to.kind, to.text.as_ptr().cast(), to.text.len() as u32 * 2) == 0 }
}

/// Afterwards it is not there. That is also right if it never was.
pub fn drop_setting(key: &str, name: &str) -> bool {
    let (key, name) = (with_end(key), with_end(name));
    // SAFETY: both texts end with a 0. 2 and 3 mean that there is no such value or key.
    matches!(unsafe { RegDeleteKeyValueW(PERSON, key.as_ptr(), name.as_ptr()) }, 0 | 2 | 3)
}

/// Removes a key, but only if there is nothing in it.
pub fn drop_key(key: &str) -> bool {
    let key = with_end(key);
    let mut open: Object = null_mut();
    let (mut keys, mut values) = (1u32, 1u32);
    // SAFETY: the text ends with a 0, everything that is not asked for is null, and what was opened is closed.
    unsafe {
        if RegOpenKeyExW(PERSON, key.as_ptr(), 0, 1, &mut open) != 0 {
            return false;
        }
        let known = RegQueryInfoKeyW(open, null_mut(), null_mut(), null_mut(), &mut keys, null_mut(), null_mut(), &mut values, null_mut(), null_mut(), null_mut(), null_mut());
        RegCloseKey(open);
        known == 0 && keys == 0 && values == 0 && RegDeleteKeyW(PERSON, key.as_ptr()) == 0
    }
}

// ---------- The list of programs, and the recycle bin ----------

/// Windows keeps three lists: of this person, of the PC, and of the PC for older programs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Root {
    #[default]
    Person,
    Pc,
    OldPc,
    /// A made-up one, for tests.
    Test,
}

const PROGRAMS: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";

impl Root {
    pub const TEST: &str = r"Software\Speed Files Test\Uninstall";

    fn path(self) -> &'static str {
        match self {
            Root::OldPc => r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall",
            Root::Test => Root::TEST,
            _ => PROGRAMS,
        }
    }

    /// Changing it takes Windows' permission.
    pub fn is_guarded(self) -> bool {
        matches!(self, Root::Pc | Root::OldPc)
    }

    pub fn whole(self, key: &str) -> String {
        format!(r"{}\{}\{key}", if self.is_guarded() { "HKLM" } else { "HKCU" }, self.path())
    }

    fn handle(self) -> Object {
        if self.is_guarded() { 0xFFFF_FFFF_8000_0002usize as Object } else { PERSON }
    }
}

/// One of Windows' lists of programs, as it is.
pub fn programs(root: Root) -> Vec<crate::clean::Program> {
    const LOOK: u32 = 0x2_0019;
    let mut all = Vec::new();
    let path = with_end(root.path());
    let mut list: Object = null_mut();
    // SAFETY: the text ends with a 0, and the key is closed below.
    if unsafe { RegOpenKeyExW(root.handle(), path.as_ptr(), 0, LOOK, &mut list) } != 0 {
        return all;
    }
    for n in 0.. {
        let (mut name, mut long) = ([0u16; 256], 256u32);
        // SAFETY: the name of a key has at most 255 letters, and the length is the real one.
        if unsafe { RegEnumKeyExW(list, n, name.as_mut_ptr(), &mut long, null_mut(), null_mut(), null_mut(), null_mut()) } != 0 {
            break;
        }
        let key = name[..long as usize + 1].to_vec();
        let text = |value: &str| {
            let (value, mut text) = (with_end(value), vec![0u16; 4096]);
            let mut bytes = text.len() as u32 * 2;
            // SAFETY: only texts (2), with names like %AppData% put in, and never more than there is room for.
            let found = unsafe { RegGetValueW(list, key.as_ptr(), value.as_ptr(), 2, null_mut(), text.as_mut_ptr().cast(), &mut bytes) } == 0;
            if found { String::from_utf16_lossy(text.split(|&c| c == 0).next().unwrap_or_default()) } else { String::new() }
        };
        let is_one = |value: &str| {
            let (value, mut number, mut bytes) = (with_end(value), 0u32, 4u32);
            // SAFETY: only reads one number (0x10) into four bytes that are ours.
            unsafe { RegGetValueW(list, key.as_ptr(), value.as_ptr(), 0x10, null_mut(), (&raw mut number).cast(), &mut bytes) == 0 && number == 1 }
        };
        all.push(crate::clean::Program {
            root,
            key: String::from_utf16_lossy(&key[..long as usize]),
            name: text("DisplayName"),
            maker: text("Publisher"),
            remover: text("UninstallString"),
            place: text("InstallLocation"),
            icon: text("DisplayIcon"),
            by_windows: is_one("WindowsInstaller") || is_one("SystemComponent") || !text("ParentKeyName").is_empty(),
        });
    }
    // SAFETY: opened above, and closed once.
    unsafe { RegCloseKey(list) };
    all
}

/// Takes one line out of this person's list of programs. Those of the PC need Windows' own tool and its permission.
pub fn drop_program(program: &crate::clean::Program) -> bool {
    if program.root.is_guarded() || program.key.is_empty() || program.key.contains(['\\', '\0']) {
        return false;
    }
    let path = with_end(&format!(r"{}\{}", program.root.path(), program.key));
    // SAFETY: the text ends with a 0 and names one key in the list, never the list.
    unsafe { RegDeleteTreeW(PERSON, path.as_ptr()) == 0 }
}

#[repr(C)]
struct BinInfo {
    bytes: u32,
    size: i64,
    things: i64,
}

/// How much is in the recycle bin of all drives, and how many things.
pub fn bin_holds() -> Option<(u64, u64)> {
    let mut info = BinInfo { bytes: size_of::<BinInfo>() as u32, size: 0, things: 0 };
    // SAFETY: the size is the real one. No path means all drives.
    (unsafe { SHQueryRecycleBinW(null(), &mut info) } >= 0).then_some((info.size as u64, info.things as u64))
}

/// Empties the recycle bin of all drives for good, without asking once more.
pub fn bin_empty() -> bool {
    // SAFETY: no window, no path. 7: no question, no progress, no sound.
    unsafe { SHEmptyRecycleBinW(null_mut(), null(), 7) >= 0 }
}

/// Windows is told that something else opens some things now.
pub fn tell_about_kinds() {
    // SAFETY: this one takes nothing but its number.
    unsafe { SHChangeNotify(0x0800_0000, 0, null(), null()) }
}

// ---------- The recycle bin ----------

/// Someone set `stop`, or Windows was about to delete for good.
pub const HELD_BACK: u32 = 0x8000_4004;

/// What happened to one thing on its way to the bin.
pub struct Binned {
    pub from: Vec<u16>,
    /// Where it is in the bin now, or why it is still where it was.
    pub result: Result<Vec<u16>, u32>,
}

/// Listens while Windows works, and holds it back if it wants to delete for good.
#[repr(C)]
struct Sink {
    table: *const [*const c_void; 19],
    stop: *const AtomicBool,
    binned: Vec<Binned>,
}

unsafe extern "system" fn ask(sink: *mut Sink, kind: *const Guid, into: *mut *mut Sink) -> i32 {
    // SAFETY: Windows passes a place to write to, as documented.
    unsafe {
        let ours = *kind == I_UNKNOWN || *kind == I_SINK;
        *into = if ours { sink } else { null_mut() };
        if ours { 0 } else { 0x8000_4002u32 as i32 }
    }
}
/// The sink lives on the stack of `to_bin` and longer than everything that uses it, so shares are not counted.
unsafe extern "system" fn share(_: *mut Sink) -> u32 {
    1
}
unsafe extern "system" fn fine(_: *mut Sink) -> i32 {
    0
}
unsafe extern "system" fn finished(_: *mut Sink, _: i32) -> i32 {
    0
}
unsafe extern "system" fn updated(_: *mut Sink, _: u32, _: u32) -> i32 {
    0
}
// We never ask for these. Should Windows try one of them all the same, it is told no.
unsafe extern "system" fn no_rename(_: *mut Sink, _: u32, _: Object, _: *const u16) -> i32 {
    HELD_BACK as i32
}
unsafe extern "system" fn renamed(_: *mut Sink, _: u32, _: Object, _: *const u16, _: i32, _: Object) -> i32 {
    0
}
unsafe extern "system" fn no_place(_: *mut Sink, _: u32, _: Object, _: Object, _: *const u16) -> i32 {
    HELD_BACK as i32
}
unsafe extern "system" fn placed(_: *mut Sink, _: u32, _: Object, _: Object, _: *const u16, _: i32, _: Object) -> i32 {
    0
}
unsafe extern "system" fn no_new(_: *mut Sink, _: u32, _: Object, _: *const u16) -> i32 {
    HELD_BACK as i32
}
unsafe extern "system" fn made(_: *mut Sink, _: u32, _: Object, _: *const u16, _: *const u16, _: u32, _: i32, _: Object) -> i32 {
    0
}
unsafe extern "system" fn before_delete(sink: *mut Sink, flags: u32, _: Object) -> i32 {
    const TO_THE_BIN: u32 = 0x80;
    // SAFETY: the sink and the switch it points to outlive the whole operation.
    let stop = unsafe { (*(*sink).stop).load(Relaxed) };
    if stop || flags & TO_THE_BIN == 0 { HELD_BACK as i32 } else { 0 }
}
unsafe extern "system" fn after_delete(sink: *mut Sink, _: u32, item: Object, result: i32, new: Object) -> i32 {
    // SAFETY: both items are alive during the call, and nobody else uses the sink meanwhile.
    unsafe {
        if let Some(from) = path_of(item) {
            let result = if result < 0 { Err(result as u32) } else { path_of(new).ok_or(0) };
            (*sink).binned.push(Binned { from, result });
        }
    }
    0
}

static SINK: SinkTable = SinkTable([
    ask as *const c_void,
    share as *const c_void,
    share as *const c_void,
    fine as *const c_void,     // start
    finished as *const c_void, // finish
    no_rename as *const c_void,
    renamed as *const c_void,
    no_place as *const c_void, // move
    placed as *const c_void,
    no_place as *const c_void, // copy
    placed as *const c_void,
    before_delete as *const c_void,
    after_delete as *const c_void,
    no_new as *const c_void,
    made as *const c_void,
    updated as *const c_void,
    fine as *const c_void,
    fine as *const c_void,
    fine as *const c_void,
]);

struct SinkTable([*const c_void; 19]);
// SAFETY: only the addresses of functions, which never change.
unsafe impl Sync for SinkTable {}

/// The path of a thing as the shell sees it. None for null.
///
/// # Safety
/// `item` is null or a living IShellItem.
unsafe fn path_of(item: Object) -> Option<Vec<u16>> {
    if item.is_null() {
        return None;
    }
    let mut text: *mut u16 = null_mut();
    // SAFETY: slot and form as documented. The text ends in 0 and is freed once.
    unsafe {
        if call!(item, 5, (u32, *mut *mut u16) -> i32, 0x8005_8000, &mut text) < 0 || text.is_null() {
            return None;
        }
        let len = (0..).take_while(|&i| *text.add(i) != 0).count();
        let path = std::slice::from_raw_parts(text, len).to_vec();
        CoTaskMemFree(text.cast());
        Some(path)
    }
}

/// Copies through the shell, for phones, which have no paths. Gives one answer for each, in the same order.
/// Where a name is taken, Windows gives the new one a number.
pub fn shell_copy(what: &[Vec<u16>], into: &[u16], stop: &AtomicBool) -> Vec<Result<(), u32>> {
    std::thread::scope(|s| {
        s.spawn(|| {
            // SAFETY: once for this thread, and given back at its end if it worked.
            let ready = unsafe { CoInitializeEx(null_mut(), 0x2 | 0x4) };
            let result = what.iter().map(|one| if stop.load(Relaxed) { Err(HELD_BACK) } else { copy_one(one, into) }).collect();
            if ready >= 0 {
                // SAFETY: belongs to the call above, and every object is gone by now.
                unsafe { CoUninitialize() };
            }
            result
        })
        .join()
        .unwrap_or_else(|_| what.iter().map(|_| Err(HELD_BACK)).collect())
    })
}

fn copy_one(what: &[u16], into: &[u16]) -> Result<(), u32> {
    let said = |answer: i32| if answer < 0 { Err(answer as u32) } else { Ok(()) };
    let item = |path: &[u16]| -> Result<Shared, u32> {
        let (text, mut item) = (ended(path), null_mut());
        // SAFETY: the text ends in 0, and the answer is written to our own place.
        said(unsafe { SHCreateItemFromParsingName(text.as_ptr(), null_mut(), &I_SHELL_ITEM, &mut item) })?;
        if item.is_null() { Err(2) } else { Ok(Shared(item)) }
    };
    let (from, to) = (item(what)?, item(into)?);
    // SAFETY: slots and forms as documented, and everything lives until the operation is over.
    unsafe {
        let mut object = null_mut();
        said(CoCreateInstance(&FILE_OPERATION, null_mut(), 0x17, &I_FILE_OPERATION, &mut object))?;
        let operation = Shared(object);
        // No windows of its own, yes to a new folder, and a number for a name that is taken.
        const FLAGS: u32 = 0x4 | 0x10 | 0x400 | 0x200 | 0x8;
        said(call!(operation.0, 5, (u32) -> i32, FLAGS))?;
        said(call!(operation.0, 16, (Object, Object, *const u16, Object) -> i32, from.0, to.0, null(), null_mut()))?;
        said(call!(operation.0, 21, () -> i32,))?;
        let mut not_all = 0i32;
        said(call!(operation.0, 22, (*mut i32) -> i32, &mut not_all))?;
        if not_all != 0 { Err(HELD_BACK) } else { Ok(()) }
    }
}

/// Writes a shortcut to a thing. A file with this name would be written over, so `to` has to be one that is free.
/// `start` is the folder a program starts in.
pub fn make_shortcut(what: &[u16], start: Option<&[u16]>, to: &[u16]) -> Result<(), u32> {
    let said = |answer: i32| if answer < 0 { Err(answer as u32) } else { Ok(()) };
    if what.len() >= 260 || to.len() >= 260 {
        return Err(206); // "the name is too long": a shortcut has no room for more
    }
    let write = || -> Result<(), u32> {
        let whole = |path: &[u16]| if path.last() == Some(&58) { ended(&[path, &[92]].concat()) } else { ended(path) };
        let (what, start, to) = (whole(what), start.map(whole), ended(to));
        // SAFETY: slots and forms as documented, all texts end in 0, and both objects are released at the end.
        unsafe {
            let (mut object, mut file) = (null_mut(), null_mut());
            said(CoCreateInstance(&SHELL_LINK, null_mut(), 0x1, &I_SHELL_LINK, &mut object))?;
            let link = Shared(object);
            said(call!(link.0, 20, (*const u16) -> i32, what.as_ptr()))?;
            if let Some(start) = &start {
                said(call!(link.0, 9, (*const u16) -> i32, start.as_ptr()))?;
            }
            said(call!(link.0, 0, (*const Guid, *mut Object) -> i32, &I_PERSIST_FILE, &mut file))?;
            let file = Shared(file);
            said(call!(file.0, 6, (*const u16, i32) -> i32, to.as_ptr(), 0))
        }
    };
    std::thread::scope(|s| {
        s.spawn(|| {
            // SAFETY: once for this thread, and given back at its end if it worked.
            let ready = unsafe { CoInitializeEx(null_mut(), 0x2 | 0x4) };
            let result = write();
            if ready >= 0 {
                // SAFETY: belongs to the call above, and every object is gone by now.
                unsafe { CoUninitialize() };
            }
            result
        })
        .join()
        .unwrap_or(Err(HELD_BACK))
    })
}

/// Puts things in the recycle bin. Gives back one answer for every path, in the same order.
/// Nothing is ever deleted for good: if Windows cannot put a thing in the bin, it stays where it is.
pub fn to_bin(paths: &[Vec<u16>], stop: &AtomicBool) -> Vec<Binned> {
    // The shell wants a thread that is set up in its own way, so it gets a new one.
    std::thread::scope(|s| {
        s.spawn(|| {
            // SAFETY: once for this thread, and given back at its end if it worked.
            let ready = unsafe { CoInitializeEx(null_mut(), 0x2 | 0x4) };
            let result = bin_all(paths, stop);
            if ready >= 0 {
                // SAFETY: belongs to the call above, and every object is gone by now.
                unsafe { CoUninitialize() };
            }
            result
        })
        .join()
        .unwrap_or_else(|_| paths.iter().map(|p| Binned { from: p.clone(), result: Err(HELD_BACK) }).collect())
    })
}

fn bin_all(paths: &[Vec<u16>], stop: &AtomicBool) -> Vec<Binned> {
    let mut answers: Vec<Option<Result<Vec<u16>, u32>>> = paths.iter().map(|_| None).collect();
    let mut sink = Sink { table: &SINK.0, stop, binned: Vec::new() };
    let mut overall = 0i32;
    // SAFETY: slots and forms as documented. The sink outlives the operation, which is released at the end of this block.
    unsafe {
        let mut object = null_mut();
        let made = CoCreateInstance(&FILE_OPERATION, null_mut(), 0x17, &I_FILE_OPERATION, &mut object);
        if made < 0 || object.is_null() {
            return paths.iter().map(|p| Binned { from: p.clone(), result: Err(made as u32) }).collect();
        }
        let operation = Shared(object);
        let sink = &raw mut sink;
        // No windows of its own, undo allowed, and the bin even for things that would otherwise be deleted.
        const FLAGS: u32 = 0x4 | 0x10 | 0x400 | 0x200 | 0x40 | 0x0008_0000;
        call!(operation.0, 5, (u32) -> i32, FLAGS);
        let mut cookie = 0u32;
        overall = overall.min(call!(operation.0, 3, (*mut Sink, *mut u32) -> i32, sink, &mut cookie));
        let mut any = false;
        for (path, answer) in paths.iter().zip(&mut answers) {
            let (text, mut item) = (ended(path), null_mut());
            let found = SHCreateItemFromParsingName(text.as_ptr(), null_mut(), &I_SHELL_ITEM, &mut item);
            if found < 0 || item.is_null() {
                *answer = Some(Err(found as u32));
                continue;
            }
            let item = Shared(item);
            // The shell changes odd names, such as ones that end with a space. Then it would be about another file.
            if path_of(item.0).is_none_or(|seen| !same(&seen, path)) {
                *answer = Some(Err(123)); // "not a name Windows can use"
                continue;
            }
            let added = call!(operation.0, 18, (Object, Object) -> i32, item.0, null_mut());
            if added < 0 {
                *answer = Some(Err(added as u32));
            } else {
                any = true;
            }
        }
        // Without the sink nobody would hold Windows back, so then nothing is done at all.
        if any && overall >= 0 {
            overall = call!(operation.0, 21, () -> i32,);
            call!(operation.0, 4, (u32) -> i32, cookie);
        }
    }
    let mut left: Vec<Option<Binned>> = sink.binned.into_iter().map(Some).collect();
    paths
        .iter()
        .zip(answers)
        .map(|(path, answer)| {
            let told = || left.iter_mut().find(|b| b.as_ref().is_some_and(|b| same(&b.from, path))).and_then(Option::take).map(|b| b.result);
            let result = answer.or_else(told).unwrap_or(Err(if overall < 0 { overall as u32 } else { HELD_BACK }));
            Binned { from: path.clone(), result }
        })
        .collect()
}

/// The same path, if big and small letters do not matter.
pub fn same(a: &[u16], b: &[u16]) -> bool {
    a.len() == b.len() && (a == b || String::from_utf16_lossy(a).to_lowercase() == String::from_utf16_lossy(b).to_lowercase())
}
