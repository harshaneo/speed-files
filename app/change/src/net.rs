//! The safety net: files that can come back even after they were deleted for good.
//!
//! A file can have two names on one drive, and it is there as long as one of them is. So each file that is held gets a
//! second name in a hidden folder. That takes no room, and nothing is copied. What was in a file before it was changed is
//! not held: both names lead to the same file.
//!
//! Nothing is ever deleted here but such second names, and only by `let_go`, which looks twice whether it is one.

use crate::{Path, file, long, name_of, parent};
use crate::windows as win;
use std::fs;
use std::os::windows::ffi::OsStrExt;

/// The folder with the second names. The list of the drives does not go into it, or everything would be there twice.
pub const NET: &str = speed_base::scan::NET;

/// Where the second name of a file goes. It has to be on the same drive. `own` is the folder where this app keeps its
/// things: nobody else can look into that, so it is taken for all that is on its drive.
fn home(path: &[u16], own: &[u16]) -> Path {
    let net = NET.encode_utf16();
    let same = path.first().map(|&c| c | 32) == own.first().map(|&c| c | 32);
    let top = if same { own } else { &path[..2.min(path.len())] };
    top.iter().copied().chain([92]).chain(net).collect()
}

/// Whether this is a second name that was made here, going by where it is and what it is called.
pub fn is_held(link: &[u16]) -> bool {
    let hex = |text: &[u16], long: usize| text.len() == long && text.iter().all(|&c| matches!(c, 48..=57 | 97..=102));
    let name = name_of(link);
    name.len() > 17
        && hex(&name[..16], 16)
        && name[16] == 32
        && parent(link).is_some_and(|up| hex(name_of(up), 2) && parent(up).is_some_and(|net| name_of(net).iter().copied().eq(NET.encode_utf16())))
}

/// Holds a file, and gives its second name. `number` is the one it has on its drive.
pub fn hold(path: &[u16], number: u64, own: &[u16]) -> Result<Path, u32> {
    let net = home(path, own);
    let folder: Path = net.iter().copied().chain([92]).chain(format!("{:02x}", number as u8).encode_utf16()).collect();
    if !fs::metadata(file(&folder)).is_ok_and(|m| m.is_dir()) {
        let new = fs::metadata(file(&net)).is_err();
        fs::create_dir_all(file(&folder)).map_err(|e| e.raw_os_error().unwrap_or_default() as u32)?;
        if new {
            let _ = win::set_attributes(&long(&net), 0x2 | 0x10); // it does not show
        }
    }
    // With its old name behind the number, it can still be told what it is if everything else is lost.
    let name = name_of(path);
    let link: Path = folder.iter().copied().chain([92]).chain(format!("{number:016x} ").encode_utf16()).chain(name[name.len().saturating_sub(200)..].iter().copied()).collect();
    match win::second_name(&long(path), &long(&link)) {
        Ok(()) | Err(183) if speed_base::windows::number_of(&link) == number => Ok(link),
        Ok(()) => {
            let_go(&link); // it was another file by then
            Err(2)
        }
        Err(error) => Err(error),
    }
}

/// Takes a second name away. If the file has no other name any more, it is gone now.
pub fn let_go(link: &[u16]) -> bool {
    is_held(link) && fs::symlink_metadata(file(link)).is_ok_and(|m| m.is_file()) && fs::remove_file(file(link)).is_ok()
}

/// How many names a file has. None if it is not there.
pub fn names(path: &[u16]) -> Option<u32> {
    speed_base::windows::names_of(path)
}

/// Every second name on the drive that `path` is on.
pub fn all(path: &[u16], own: &[u16]) -> Vec<Path> {
    let net = home(path, own);
    let mut found = Vec::new();
    for folder in fs::read_dir(file(&net)).into_iter().flatten().flatten() {
        for one in fs::read_dir(folder.path()).into_iter().flatten().flatten() {
            let link: Path = net.iter().copied().chain([92]).chain(folder.file_name().encode_wide()).chain([92]).chain(one.file_name().encode_wide()).collect();
            if is_held(&link) {
                found.push(link);
            }
        }
    }
    found
}

/// Takes the empty folders away after everything was let go.
pub fn tidy(path: &[u16], own: &[u16]) {
    let net = home(path, own);
    for folder in fs::read_dir(file(&net)).into_iter().flatten().flatten() {
        let _ = fs::remove_dir(folder.path()); // only an empty one goes
    }
    let _ = fs::remove_dir(file(&net));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_our_own_names() {
        let wide = |text: &str| text.encode_utf16().collect::<Path>();
        assert!(is_held(&wide(r"D:\Speed Files net\3f\000000000001b33f plan.txt")));
        for no in [r"D:\Work\plan.txt", r"D:\Work\3f\000000000001b33f plan.txt", r"D:\Speed Files net\000000000001b33f plan.txt", r"D:\Speed Files net\3f\plan.txt", r"D:\Speed Files net\3f\000000000001b33f ", r"D:\Speed Files net\3f\deep\000000000001b33f plan.txt", r"D:\", ""] {
            assert!(!is_held(&wide(no)), "{no}");
            assert!(!let_go(&wide(no)), "{no}");
        }
        assert_eq!(home(&wide(r"c:\Me\a.txt"), &wide(r"C:\Own")), wide(r"C:\Own\Speed Files net"));
        assert_eq!(home(&wide(r"D:\Me\a.txt"), &wide(r"C:\Own")), wide(r"D:\Speed Files net"));
    }
}
