//! Everything there is to know about one thing, in whole sentences.

use crate::say;
use speed_base::windows::local;
use speed_change::Path;
use speed_window::facts_of;
use std::ffi::OsString;
use std::fs;
use std::os::windows::ffi::OsStringExt;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};

#[derive(Default)]
pub struct Details {
    pub lines: Vec<String>,
    /// Whether the file is read only. None for folders, and for what cannot be asked.
    pub locked: Option<bool>,
}

pub fn at(time: u64) -> String {
    let d = local(time);
    format!("{} {} {}, {:02}:{:02}", d.day, say::MONTHS[(d.month as usize).clamp(1, 12) - 1], d.year, d.hour, d.minute)
}

/// 1:02:03, or 3:24
pub fn long(tenths_of_micro: u64) -> String {
    let s = tenths_of_micro.div_ceil(10_000_000);
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) }
}

fn and(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [all @ .., last] => format!("{} and {last}", all.join(", ")),
    }
}

/// Takes a moment, so it is asked for in the background.
pub fn of(path: &Path) -> Details {
    let mut place = path.clone();
    if place.last() == Some(&58) {
        place.push(92); // "C:" alone would mean something else than the drive
    }
    let file = std::path::PathBuf::from(OsString::from_wide(&place));
    let Ok(about) = fs::symlink_metadata(&file) else { return Details { lines: vec!["It is not there any more, or Windows does not let you look.".into()], locked: None } };
    const ONLINE: u32 = 0x1000 | 0x4_0000 | 0x40_0000;
    let (plain, here) = (about.is_file(), about.file_attributes() & ONLINE == 0);
    let facts = facts_of(&place, plain && here);
    let mut lines = Vec::new();
    if let Some((w, h)) = facts.wide_high {
        let dots = w as f64 * h as f64 / 1e6;
        lines.push(format!("{w} by {h} dots{}", if dots >= 0.95 { format!(", {dots:.0} megapixels") } else { String::new() }));
    }
    if let Some(time) = facts.long {
        lines.push(format!("{} long", long(time)));
    }
    if let Some(time) = facts.taken {
        lines.push(format!("Taken {}", at(time)));
    }
    if let Some(camera) = &facts.camera {
        // Many cameras say who made them twice.
        let maker = facts.maker.as_ref().filter(|m| !camera.to_lowercase().starts_with(&m.to_lowercase()));
        lines.push(format!("Camera: {}{camera}", maker.map_or(String::new(), |m| format!("{m} "))));
    }
    if let Some(title) = &facts.title {
        lines.push(format!("Title: {title}"));
    }
    if let Some(author) = &facts.author {
        lines.push(format!("Written by {author}"));
    }
    if !lines.is_empty() {
        lines.push(String::new());
    }
    if plain {
        let n = about.file_size();
        lines.push(if n == 1 { "Exactly 1 byte".into() } else { format!("Exactly {} bytes", say::count(n as usize)) });
    }
    if about.creation_time() > 0 {
        lines.push(format!("Made {}", at(about.creation_time())));
    }
    if about.last_write_time() > 0 {
        lines.push(format!("Changed {}", at(about.last_write_time())));
    }
    lines.push(format!("Address: {}", String::from_utf16_lossy(path)));
    if !here && plain {
        lines.push("It is kept online, and comes here when you open it.".into());
    }
    lines.push(String::new());
    let locked = plain.then(|| about.permissions().readonly());
    lines.push(if locked == Some(true) { "It is read only, so nobody changes it by mistake.".into() } else { you_may(&file, plain) });
    if let Some(owner) = &facts.owner {
        lines.push(format!("It belongs to {owner}."));
    }
    if !facts.may.is_empty() {
        lines.push(format!("Who may change it: {}.", and(&facts.may)));
    }
    Details { lines, locked }
}

/// Only opens it the way somebody would who wants to change it, and closes it again. Nothing is written.
fn you_may(file: &std::path::Path, plain: bool) -> String {
    const WRITE: u32 = 2; // for a folder it means: put something in
    const FOLDERS_TOO_BUT_NOT_THROUGH_LINKS: u32 = 0x0200_0000 | 0x0020_0000;
    match fs::OpenOptions::new().access_mode(WRITE).custom_flags(FOLDERS_TOO_BUT_NOT_THROUGH_LINKS).open(file) {
        Ok(_) if plain => "You may change it.",
        Ok(_) => "You may put things in it.",
        Err(e) if e.raw_os_error() == Some(32) => {
            use std::os::windows::ffi::OsStrExt;
            let who = speed_base::windows::who_has_open(&[file.as_os_str().encode_wide().collect()]);
            return match &who[..] {
                [] => "Another app is using it right now.".into(),
                [one] => format!("{one} is using it right now."),
                some => format!("{} are using it right now.", crate::talk::app_names(some)),
            };
        }
        Err(_) => "Your account may not change it. An administrator may.",
    }
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn of_a_made_up_file() {
        assert_eq!((long(2_040_000_000), long(37_230_000_000)), ("3:24".into(), "1:02:03".into()));
        assert_eq!(and(&["a", "b", "c"].map(String::from)), "a, b and c");
        let file = std::env::temp_dir().join(format!("speed-files-test-details-{}.txt", std::process::id()));
        fs::write(&file, "made up").unwrap();
        let details = of(&crate::wide(file.to_str().unwrap()));
        fs::remove_file(&file).unwrap();
        assert_eq!(details.locked, Some(false));
        assert!(["Exactly 7 bytes", "You may change it."].iter().all(|l| details.lines.iter().any(|d| d == l)), "{:?}", details.lines);
    }
}
