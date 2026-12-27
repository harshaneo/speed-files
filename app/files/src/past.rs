//! Looks further back than this app can remember. Windows keeps a journal of each drive, with everything that was moved,
//! renamed or deleted there, but it only tells the names to an administrator. So this program is started once more, Windows
//! asks the person, and that helper reads the journals, sends what went away, and is gone. It changes nothing.

use crate::diary::{Event, is_passing, pack_events};
use speed_base::lost::{Inner, Lost};
use speed_base::windows::{ARRIVED, DELETED, DriveKind, LEFT, Line, Numbered, Numbers, drives, journal};
use speed_change::{Path, join, name_of, parent};
use std::collections::HashMap;
use std::io::Write;

/// The first word for the helper. No path looks like this.
pub const WORD: &str = "--look-further-back";
/// The helper sends to a pipe that is called like this, and to nothing else.
pub const PIPE: &str = r"\\.\pipe\SpeedFiles-back-";
/// So many of the newest are told, and so many files that went along in one folder, and in all of them.
const MOST: usize = 10_000;
const MOST_IN_ONE: usize = 2_000;
const MOST_INSIDE: usize = 20_000;
/// What was in a place for less than this was only passing through.
const PASSING: u64 = 6_000_000_000; // ten minutes
/// A folder that is deleted loses what is in it first, and that is not long before.
const TOGETHER: u64 = 36_000_000_000;
const MADE: u32 = 0x100;

/// The helper: reads, sends, and is gone.
pub fn help(pipe: &str) {
    use std::os::windows::fs::OpenOptionsExt;
    const ONLY_WHO: u32 = 0x0001_0000; // whoever is at the other end cannot act in our name
    if !pipe.strip_prefix(PIPE).is_some_and(|rest| rest.len() == 32 && rest.bytes().all(|c| c.is_ascii_hexdigit())) {
        return;
    }
    let Ok(mut out) = std::fs::OpenOptions::new().write(true).security_qos_flags(ONLY_WHO).open(pipe) else { return };
    let mut all: Vec<Event> = drives().into_iter().filter(|d| d.system == "NTFS" && matches!(d.kind, DriveKind::Fixed | DriveKind::Removable)).flat_map(|d| {
        let mut lines = Vec::new();
        let numbers = Numbers::new(d.letter);
        journal(d.letter, Default::default(), true, |line| {
            if line.why & (LEFT | DELETED | MADE) != 0 {
                lines.push(line);
            }
        });
        past(&lines, d.letter, &|number| numbers.as_ref().map_or(Numbered::Silent, |n| n.ask(number)), if d.can_leave { d.serial } else { 0 })
    }).collect();
    all.sort_by_key(|e| std::cmp::Reverse(e.lost.seen));
    all.truncate(MOST);
    let _ = out.write_all(&pack_events(all));
}

/// Whether nobody would miss what is in a place: it belongs to Windows, to an app or to a tool.
fn is_noise(path: &[u16]) -> bool {
    let text = String::from_utf16_lossy(path).to_lowercase();
    let mut parts = text.split('\\').skip(1);
    let last = path.iter().filter(|&&c| c == 92).count();
    parts.clone().next().is_none_or(|top| matches!(top, "windows" | "windows.old" | "program files" | "program files (x86)" | "programdata" | "system volume information" | "recovery" | "perflogs" | "msocache" | "config.msi"))
        || parts.clone().take(last.saturating_sub(1)).any(|part| part.starts_with(['.', '$', '~']) || matches!(part, "appdata" | "node_modules" | "target" | "__pycache__" | "application data" | "temp" | "tmp" | "cache" | "speed files net"))
        || parts.any(|part| part.starts_with('$') || matches!(part, "node_modules" | "__pycache__" | "speed files net" | "desktop.ini" | "thumbs.db"))
        || is_passing(name_of(path))
}

/// What went away, going by the journal of a drive. It says for each thing only the name and the number of its folder. So
/// this walks backwards from now, where every folder that is still there can be asked for, and keeps in mind what each was
/// called at that time.
fn past(lines: &[Line], letter: char, ask: &dyn Fn(u64) -> Numbered, drive: u32) -> Vec<Event> {
    let mut was: HashMap<u64, (u64, &[u16])> = HashMap::new();
    let mut asked: HashMap<u64, Option<Path>> = HashMap::new();
    let mut place = |was: &HashMap<u64, (u64, &[u16])>, folder: u64| -> Option<Path> {
        let (mut at, mut names) = (folder, Vec::new());
        while let Some(&(up, name)) = was.get(&at) {
            names.push(name);
            at = up;
            if names.len() > 200 {
                return None; // no folder is that deep, so something in it does not fit together
            }
        }
        let top = asked.entry(at).or_insert_with(|| if let Numbered::At { path, folder: true, .. } = ask(at) { Some(path) } else { None }).clone()?;
        Some(names.iter().rev().fold(top, |path, name| join(&path, name)))
    };
    struct Went {
        number: u64,
        path: Path,
        time: u64,
        folder: bool,
        deleted: bool,
    }
    let mut all: Vec<Went> = Vec::new();
    for line in lines.iter().rev().filter(|l| !l.name.is_empty()) {
        let deleted = line.why & DELETED != 0;
        // Windows says both names of a thing one after the other. The new one is where it is anyway.
        if !deleted && (line.why & LEFT == 0 || line.why & ARRIVED != 0) {
            continue;
        }
        let same = was.insert(line.number, (line.parent, &line.name)) == Some((line.parent, &line.name));
        if same && deleted {
            continue; // the same change is written down more than once until the file is closed
        }
        if let Some(up) = place(&was, line.parent) {
            all.push(Went { number: line.number, path: join(&up, &line.name), time: line.time, folder: line.attributes & 0x10 != 0, deleted });
        }
    }
    all.reverse();
    // What was made a moment before, or was only on its way, is left out. The one before then speaks for it.
    let mut since: HashMap<u64, u64> = lines.iter().filter(|l| l.why & MADE != 0).map(|l| (l.number, l.time)).rev().collect();
    let mut stays: Vec<Went> = Vec::new();
    for w in all {
        let from = since.insert(w.number, w.time);
        if from.is_none_or(|from| w.time.saturating_sub(from) >= PASSING) && !is_noise(&w.path) {
            stays.push(w);
        }
    }
    // Only the last thing that went from a place counts, and from the newest on each says where it went.
    let small = |path: &[u16]| String::from_utf16_lossy(path).to_lowercase();
    let mut found: Vec<Event> = Vec::new();
    let mut places: HashMap<String, usize> = HashMap::new();
    let mut folders: HashMap<String, usize> = HashMap::new();
    let mut inside = 0;
    for w in stays.into_iter().rev() {
        let key = small(&w.path);
        if places.contains_key(&key) {
            continue;
        }
        // It went along with a folder that was deleted right after it.
        if w.deleted {
            let mut up = parent(&w.path);
            let mut top = None;
            while let Some(at) = up {
                if let Some(&n) = folders.get(&small(at)).filter(|&&n| found[n].lost.seen.saturating_sub(w.time) < TOGETHER) {
                    top = Some(n);
                }
                up = parent(at);
            }
            if let Some(n) = top {
                let lost = &mut found[n].lost;
                if !w.folder {
                    lost.files += 1;
                    if lost.inside.len() < MOST_IN_ONE && inside < MOST_INSIDE {
                        lost.inside.push(Inner { way: w.path[lost.path.len() + 1..].to_vec(), size: 0, time: 0 });
                        inside += 1;
                    }
                }
                places.insert(key, n);
                continue;
            }
        }
        let is = if w.deleted { Numbered::Gone } else { ask(w.number) };
        let (size, time) = if let Numbered::At { size, time, folder: false, .. } = is { (size, time) } else { (0, 0) };
        let mut path = w.path;
        path[0] = letter as u16;
        if w.folder && w.deleted {
            folders.insert(key.clone(), found.len());
        }
        places.insert(key, found.len());
        found.push(Event::from_before(Lost { path, folder: w.folder, size, time, seen: w.time, since: 0, files: 0, inside: Vec::new(), drive }, w.number, is == Numbered::Gone));
    }
    found.truncate(MOST);
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use speed_window::wide;

    const MINUTE: u64 = 600_000_000;

    fn line(number: u64, parent: u64, minute: u64, why: u32, name: &str) -> Line {
        Line { number, parent, time: minute * MINUTE, why, attributes: if number < 100 { 0x10 } else { 0x20 }, name: wide(name) }
    }

    /// The drive as it is now: 5 is the drive itself, 10 is Work, 11 is what was called Old, and 12 is the recycle bin.
    fn now_at(number: u64) -> Numbered {
        let at = |path: &str, folder: bool, size: u64| Numbered::At { path: wide(path), folder, size, time: size };
        match number {
            5 => at(r"D:", true, 0),
            10 => at(r"D:\Work", true, 0),
            11 => at(r"D:\New", true, 0),
            12 => at(r"D:\$Recycle.Bin", true, 0),
            100 => at(r"D:\New\two.txt", false, 7),
            _ => Numbered::Gone,
        }
    }

    fn says(lines: &[Line]) -> Vec<(String, u64, bool, u32)> {
        past(lines, 'D', &now_at, 0).iter().map(|e| { let (lost, _, deleted) = e.tells(); (String::from_utf16_lossy(&lost.path), lost.seen / MINUTE, deleted, lost.files) }).collect()
    }

    #[test]
    fn old_names_of_old_folders() {
        let lines = [
            // It got another name and another folder, and then its new folder got another name as well.
            line(100, 10, 100, LEFT, "one.txt"),
            line(100, 11, 100, ARRIVED, "two.txt"),
            line(100, 11, 100, ARRIVED | 0x8000_0000, "two.txt"),
            line(101, 11, 200, DELETED, "gone.txt"),
            line(101, 11, 200, DELETED | 0x8000_0000, "gone.txt"),
            line(11, 5, 300, LEFT, "Old"),
            line(11, 5, 300, ARRIVED, "New"),
            // Into the recycle bin, and that was emptied.
            line(102, 10, 400, LEFT, "bin.txt"),
            line(102, 12, 400, ARRIVED, "$R1.txt"),
            line(102, 12, 500, DELETED, "$R1.txt"),
        ];
        assert_eq!(says(&lines), [(r"D:\Work\bin.txt".into(), 400, true, 0), (r"D:\Old".into(), 300, false, 0), (r"D:\Old\gone.txt".into(), 200, true, 0), (r"D:\Work\one.txt".into(), 100, false, 0)]);
        assert_eq!(past(&lines, 'D', &now_at, 0)[3].tells().0.size, 7);
    }

    #[test]
    fn whole_folders_and_what_only_passed() {
        let lines = [
            line(110, 10, 100, MADE, "short.txt"),
            line(110, 10, 101, DELETED, "short.txt"), // made and gone within a minute
            line(111, 10, 200, MADE, "long.txt"),
            line(111, 10, 230, DELETED, "long.txt"),
            // A folder with a folder in it is deleted from the inside out.
            line(112, 21, 300, DELETED, "a.txt"),
            line(21, 20, 300, DELETED, "Deep"),
            line(113, 20, 300, DELETED, "b.txt"),
            line(20, 10, 301, DELETED, "Project"),
            // Saved the way many apps do it: a new file takes the place of the old one, again and again.
            line(114, 10, 400, LEFT, "plan.txt"),
            line(115, 10, 500, LEFT, "plan.txt"),
            // Nobody misses these.
            line(116, 10, 600, DELETED, "~$plan.docx"),
            line(117, 5, 600, DELETED, "$x"),
            line(22, 10, 700, DELETED, "node_modules"),
            // Its folder is gone from before the journal begins, so nobody knows where it was.
            line(118, 999, 800, DELETED, "nowhere.txt"),
        ];
        assert_eq!(says(&lines), [(r"D:\Work\plan.txt".into(), 500, true, 0), (r"D:\Work\Project".into(), 301, true, 2), (r"D:\Work\long.txt".into(), 230, true, 0)]);
        let project = past(&lines, 'D', &now_at, 0).swap_remove(1);
        assert_eq!(project.tells().0.inside.iter().map(|i| String::from_utf16_lossy(&i.way)).collect::<Vec<_>>(), ["b.txt", r"Deep\a.txt"]);
        assert!(is_noise(&wide(r"C:\Users\Me\AppData\Local\x.txt")) && is_noise(&wide(r"C:\Windows\x.dll")) && !is_noise(&wide(r"C:\Users\Me\.notes")) && !is_noise(&wide(r"C:\Users\Me\Target.txt")));
    }

    #[test]
    fn nothing_but_our_own_pipe() {
        let room = std::env::temp_dir().join(format!("speed-files-past-{}.txt", std::process::id()));
        std::fs::write(&room, "mine").unwrap();
        help(room.to_str().unwrap());
        help(&format!("{PIPE}..\\x"));
        assert_eq!(std::fs::read_to_string(&room).unwrap(), "mine");
        std::fs::remove_file(room).unwrap();
    }
}
