//! What can go: files that programs only needed for a moment, and what programs left behind that are gone.
//!
//! Every rule here is on the careful side. What Windows does not let us look at, what somebody has open, what holds a
//! link to somewhere else and whatever has something new in it stays as it is.

use std::fs::{self, OpenOptions};
use std::io::ErrorKind;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::time::SystemTime;

pub use crate::windows::{Root, bin_empty, bin_holds, drop_program, programs};

/// A thing that lies directly in a folder, with everything in it.
#[derive(Clone, Debug, PartialEq)]
pub struct Heap {
    pub path: PathBuf,
    pub size: u64,
    pub files: usize,
    /// The last time something in it was made or changed.
    pub newest: SystemTime,
}

const READ_ONLY: u32 = 1;
const LINK: u32 = 0x400;

/// None if not all of it can be seen, or if a link in it leads elsewhere.
pub fn weigh(path: &Path) -> Option<Heap> {
    let about = fs::symlink_metadata(path).ok()?;
    let newest = |m: &fs::Metadata| m.modified().ok().max(m.created().ok()).unwrap_or(SystemTime::now());
    if about.file_attributes() & LINK != 0 {
        return None;
    }
    if !about.is_dir() {
        return Some(Heap { path: path.into(), size: about.len(), files: 1, newest: newest(&about) });
    }
    let mut heap = Heap { path: path.into(), size: 0, files: 0, newest: about.created().unwrap_or(SystemTime::now()) };
    let mut some = false;
    for kid in fs::read_dir(path).ok()? {
        let kid = weigh(&kid.ok()?.path())?;
        some = true;
        (heap.size, heap.files, heap.newest) = (heap.size + kid.size, heap.files + kid.files, heap.newest.max(kid.newest));
    }
    if !some {
        heap.newest = heap.newest.max(newest(&about));
    }
    Some(heap)
}

/// What lies in this folder and has had nothing new in it since `before`.
pub fn old_in(folder: &Path, before: SystemTime) -> Vec<Heap> {
    let Ok(all) = fs::read_dir(folder) else { return Vec::new() };
    all.flatten().filter_map(|e| weigh(&e.path())).filter(|h| h.newest < before).collect()
}

/// Whether somebody has a file in it open, or a program from it is running. Also if that cannot be told.
fn in_use(path: &Path) -> bool {
    const WRITE: u32 = 0x4000_0000;
    const DELETE: u32 = 0x1_0000;
    const FOLDERS_TOO: u32 = 0x0200_0000;
    let Ok(about) = fs::symlink_metadata(path) else { return true };
    let way = if about.is_dir() || about.file_attributes() & READ_ONLY != 0 { DELETE } else { DELETE | WRITE };
    // It only opens if nobody else has it. Nothing is written, and it is closed right away.
    if OpenOptions::new().access_mode(way).share_mode(0).custom_flags(FOLDERS_TOO).open(path).is_err() {
        return true;
    }
    about.is_dir() && fs::read_dir(path).map_or(true, |kids| kids.into_iter().any(|kid| kid.map_or(true, |kid| in_use(&kid.path()))))
}

/// What came of it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Swept {
    pub size: u64,
    pub files: usize,
    /// Things that stay, because somebody uses them.
    pub busy: usize,
}

/// Deletes these for good. Each is looked at once more right before: it goes as a whole or stays as a whole.
pub fn sweep(heaps: &[Heap], before: SystemTime, done: &AtomicU64, stop: &AtomicBool) -> Swept {
    let mut swept = Swept::default();
    for heap in heaps {
        if stop.load(Relaxed) {
            break;
        }
        done.fetch_add(heap.size, Relaxed);
        if !heap.path.try_exists().unwrap_or(true) {
            continue; // gone by itself
        }
        let Some(now) = weigh(&heap.path).filter(|now| now.newest < before && !in_use(&now.path)) else {
            swept.busy += 1;
            continue;
        };
        let gone = if fs::symlink_metadata(&now.path).is_ok_and(|m| m.is_dir()) { fs::remove_dir_all(&now.path) } else { fs::remove_file(&now.path) };
        if gone.is_ok() {
            (swept.size, swept.files) = (swept.size + now.size, swept.files + now.files);
        } else {
            swept.busy += 1;
        }
    }
    swept
}

/// Whether this really is a folder for temporary files. The setting for it could name anything.
pub fn is_temp(folder: &Path) -> bool {
    let name = |p: &Path| p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    let own = name(folder);
    let good = |n: &str| n == "temp" || n == "tmp";
    // With several people on one Windows each gets a numbered one.
    folder.is_absolute() && (good(&own) || !own.is_empty() && own.bytes().all(|b| b.is_ascii_digit()) && folder.parent().is_some_and(|up| good(&name(up))))
}

/// A browser and the folders where it keeps parts of pages, only to have them faster the next time.
#[derive(Clone, Debug)]
pub struct Browser {
    pub name: &'static str,
    pub heaps: Vec<Heap>,
    pub open: bool,
}

/// The browsers of this person that hold something. `local` and `roaming` are their two folders for programs.
pub fn browsers(local: &Path, roaming: &Path) -> Vec<Browser> {
    const LIKE_CHROME: [(&str, &str, bool); 7] = [
        ("Chrome", r"Google\Chrome\User Data", false),
        ("Edge", r"Microsoft\Edge\User Data", false),
        ("Brave", r"BraveSoftware\Brave-Browser\User Data", false),
        ("Vivaldi", r"Vivaldi\User Data", false),
        ("Chromium", r"Chromium\User Data", false),
        ("Opera", r"Opera Software\Opera Stable", true),
        ("Opera GX", r"Opera Software\Opera GX Stable", true),
    ];
    let folders = |at: &Path| -> Vec<PathBuf> { fs::read_dir(at).map(|all| all.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect()).unwrap_or_default() };
    let mut all = Vec::new();
    for (name, at, apart) in LIKE_CHROME {
        let root = local.join(at);
        let mut places = vec![root.clone()];
        places.extend(folders(&root).into_iter().filter(|p| p.file_name().is_some_and(|n| n == "Default" || n.to_string_lossy().starts_with("Profile "))));
        let heaps = places.iter().flat_map(|p| ["Cache", "Code Cache", "GPUCache", "ShaderCache", "GrShaderCache"].map(|c| p.join(c))).flat_map(|c| old_in(&c, SystemTime::now())).collect();
        // Opera keeps this one with its settings.
        let open = [&root, &roaming.join(at)].iter().take(1 + apart as usize).any(|r| held(&r.join("lockfile")));
        all.push(Browser { name, heaps, open });
    }
    let profiles = r"Mozilla\Firefox\Profiles";
    let heaps = folders(&local.join(profiles)).iter().flat_map(|p| old_in(&p.join("cache2"), SystemTime::now())).collect();
    all.push(Browser { name: "Firefox", heaps, open: folders(&roaming.join(profiles)).iter().any(|p| held(&p.join("parent.lock"))) });
    all.retain(|b| !b.heaps.is_empty());
    all
}

/// Whether somebody has this file open. A file that is not there is not.
fn held(file: &Path) -> bool {
    match OpenOptions::new().read(true).share_mode(0).open(file) {
        Ok(_) => false,
        Err(e) => e.kind() != ErrorKind::NotFound,
    }
}

// ---------- Programs that are gone ----------

/// A line in Windows' list of programs.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Program {
    pub root: Root,
    /// Its name in the list, under which Windows keeps the rest.
    pub key: String,
    pub name: String,
    pub maker: String,
    /// What removes it, where it lies, and where its picture is.
    pub remover: String,
    pub place: String,
    pub icon: String,
    /// Windows itself looks after it.
    pub by_windows: bool,
}

/// The program in a line like `"C:\A b\c.exe" /x`.
fn program_in(line: &str) -> Option<PathBuf> {
    let line = line.trim();
    let path = match line.strip_prefix('"') {
        Some(rest) => rest.split('"').next()?,
        None => match line.to_ascii_lowercase().find(".exe") {
            Some(end) => &line[..end + 4],
            None => line.split(',').next()?,
        },
    };
    let path = PathBuf::from(path.trim());
    (path.is_absolute() && path.components().count() > 2).then_some(path)
}

/// Only if Windows says clearly that it is not there, on a drive that is.
fn is_gone(path: &Path) -> bool {
    let drive: PathBuf = path.components().take(2).collect();
    fs::metadata(drive).is_ok() && matches!(path.try_exists(), Ok(false))
}

impl Program {
    /// It is only a line in the list any more: what would remove it is gone, and so is everything else it names.
    pub fn is_dead(&self) -> bool {
        if self.by_windows || self.name.is_empty() || self.remover.to_ascii_lowercase().contains("msiexec") {
            return false;
        }
        let place = self.place.trim().trim_matches('"');
        program_in(&self.remover).is_some_and(|p| is_gone(&p)) && (place.is_empty() || Path::new(place).is_absolute() && is_gone(Path::new(place))) && (self.icon.trim().is_empty() || program_in(&self.icon).is_some_and(|p| is_gone(&p)))
    }

    /// The whole name for Windows' own tool.
    pub fn whole_key(&self) -> String {
        self.root.whole(&self.key)
    }
}

/// The words in a name that say whose it is.
fn words(name: &str) -> impl Iterator<Item = String> + '_ {
    const ANY: [&str; 32] = ["the", "and", "for", "inc", "ltd", "llc", "gmbh", "corp", "corporation", "software", "technologies", "technology", "systems", "studio", "studios", "games", "game", "app", "apps", "program", "programs", "files", "windows", "setup", "installer", "update", "updater", "data", "common", "x64", "x86", "version"];
    name.split(|c: char| !c.is_alphanumeric()).map(str::to_lowercase).filter(|w| w.chars().count() >= 3 && !w.chars().all(|c| c.is_ascii_digit()) && !ANY.contains(&w.as_str()))
}

/// Everything that is on this PC, by the words in its names.
#[derive(Default)]
pub struct Here(Vec<String>, std::collections::HashSet<String>);

impl Here {
    pub fn add(&mut self, name: &str) {
        self.0.extend(words(name));
        // "JDownloader 2" is also "jdownloader2".
        self.0.push(name.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect());
    }

    /// A program file somewhere on the drives. There are thousands, so only the whole name counts.
    pub fn add_file(&mut self, stem: &str) {
        self.1.insert(stem.to_lowercase());
    }

    pub fn tidy(&mut self) {
        self.0.retain(|w| w.chars().count() >= 3);
        self.0.sort_unstable();
        self.0.dedup();
    }

    /// Whether something on this PC could own a folder with this name. Rather once too often.
    pub fn owns(&self, folder: &str) -> bool {
        let mut mine: Vec<String> = words(folder).collect();
        mine.push(folder.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect());
        mine.iter().filter(|w| w.chars().count() >= 3).any(|w| self.1.contains(w) || self.0.iter().any(|h| h == w || w.len() >= 4 && h.contains(w.as_str()) || h.len() >= 4 && w.contains(h.as_str())))
    }
}

/// Folders Windows, its drivers and tools for building programs use without being on any list.
const NEVER: [&str; 31] = [
    "microsoft", "packages", "temp", "programs", "comms", "connecteddevicesplatform", "crashdumps", "d3dscache", "diagnostics", "elevateddiagnostics", "history", "peerdistrepub", "placeholdertilelogofolder", "publishers", "temporary internet files", "virtualstore", "application data", "package cache", "speed.exe",
    "identities", "amd", "nvidia", "nvidia corporation", "intel", "realtek", "ati", "ssh", "gnupg", "cache", "gse saves", "renpy",
];

/// Folders of programs in which nothing was new since `before`, and whose name nothing on this PC has.
pub fn left_behind(folder: &Path, here: &Here, before: SystemTime) -> Vec<Heap> {
    let Ok(all) = fs::read_dir(folder) else { return Vec::new() };
    let strange = all.flatten().filter(|e| {
        let name = e.file_name().to_string_lossy().to_lowercase();
        e.file_type().is_ok_and(|t| t.is_dir()) && !name.starts_with('.') && !NEVER.contains(&name.as_str()) && !here.owns(&name)
    });
    strange.filter_map(|e| weigh(&e.path())).filter(|h| h.newest < before && h.files > 0).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    struct Room(PathBuf);

    impl Room {
        fn new(name: &str) -> Room {
            let at = std::env::temp_dir().join(format!("speed-clean-{name}-{}", std::process::id()));
            fs::create_dir_all(&at).unwrap();
            Room(at)
        }

        fn file(&self, name: &str, bytes: usize) -> PathBuf {
            let path = self.0.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, vec![7; bytes]).unwrap();
            path
        }
    }

    impl Drop for Room {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn only_what_is_old_and_free_goes() {
        let room = Room::new("sweep");
        room.file(r"Temp\old\deep\a.tmp", 100);
        room.file(r"Temp\b.tmp", 50);
        let open = room.file(r"Temp\used\c.tmp", 10);
        room.file(r"Temp\used\d.tmp", 10);
        let sealed = room.file(r"Temp\sealed.tmp", 5);
        let mut rights = fs::metadata(&sealed).unwrap().permissions();
        rights.set_readonly(true);
        fs::set_permissions(&sealed, rights).unwrap();
        let keep = room.file(r"mine\photo.jpg", 9);
        let temp = room.0.join("Temp");
        let linked = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(temp.join("link")).arg(keep.parent().unwrap()).output().unwrap();
        assert!(linked.status.success());

        assert!(old_in(&temp, SystemTime::now() - Duration::from_secs(3600)).is_empty(), "all of it is new");
        let soon = SystemTime::now() + Duration::from_secs(60);
        let heaps = old_in(&temp, soon);
        assert_eq!((heaps.len(), heaps.iter().map(|h| h.size).sum::<u64>()), (4, 175), "the link is not among them");

        let holds = fs::File::open(&open).unwrap();
        let none = sweep(&heaps, soon, &AtomicU64::new(0), &AtomicBool::new(true));
        assert_eq!(none, Swept::default());
        assert_eq!(sweep(&heaps, SystemTime::now() - Duration::from_secs(3600), &AtomicU64::new(0), &AtomicBool::new(false)).busy, 4, "something in them is new by now");
        let done = AtomicU64::new(0);
        assert_eq!(sweep(&heaps, soon, &done, &AtomicBool::new(false)), Swept { size: 155, files: 3, busy: 1 });
        assert_eq!(done.load(Relaxed), 175);
        assert!(open.exists() && temp.join(r"used\d.tmp").exists() && keep.exists() && temp.join("link").exists());
        drop(holds);
        assert_eq!(sweep(&heaps, soon, &done, &AtomicBool::new(false)), Swept { size: 20, files: 2, busy: 0 });
        fs::remove_dir(temp.join("link")).unwrap();
        assert!(keep.exists());
    }

    #[test]
    fn a_running_program_stays() {
        let room = Room::new("runs");
        let program = room.0.join(r"Temp\tool\wait.exe");
        room.file(r"Temp\tool\data.bin", 10);
        fs::copy(r"C:\Windows\System32\PING.EXE", &program).unwrap();
        let mut runs = std::process::Command::new(&program).args(["-n", "30", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn().unwrap();
        let soon = SystemTime::now() + Duration::from_secs(60);
        let swept = sweep(&old_in(&room.0.join("Temp"), soon), soon, &AtomicU64::new(0), &AtomicBool::new(false));
        runs.kill().unwrap();
        runs.wait().unwrap();
        assert_eq!(swept, Swept { size: 0, files: 0, busy: 1 });
        assert!(room.0.join(r"Temp\tool\data.bin").exists());
    }

    #[test]
    fn which_folder_is_for_temporary_files() {
        for good in [r"C:\Users\Me\AppData\Local\Temp", r"D:\tmp", r"C:\Users\Me\AppData\Local\Temp\2"] {
            assert!(is_temp(Path::new(good)), "{good}");
        }
        for bad in [r"C:\", r"C:\Users\Me", "Temp", "", r"C:\Work\2", r"C:\Temporary"] {
            assert!(!is_temp(Path::new(bad)), "{bad}");
        }
    }

    #[test]
    fn caches_of_browsers() {
        let room = Room::new("web");
        room.file(r"L\Google\Chrome\User Data\Default\Cache\Cache_Data\f_1", 100);
        room.file(r"L\Google\Chrome\User Data\Profile 2\Code Cache\js\x", 10);
        room.file(r"L\Google\Chrome\User Data\Default\History", 1000);
        let lock = room.file(r"L\Google\Chrome\User Data\lockfile", 0);
        room.file(r"L\Mozilla\Firefox\Profiles\a.default\cache2\entries\1", 30);
        room.file(r"R\Mozilla\Firefox\Profiles\a.default\parent.lock", 0);
        let holds = OpenOptions::new().write(true).share_mode(0).open(lock).unwrap();
        let all = browsers(&room.0.join("L"), &room.0.join("R"));
        let seen: Vec<_> = all.iter().map(|b| (b.name, b.heaps.iter().map(|h| h.size).sum::<u64>(), b.open)).collect();
        assert_eq!(seen, [("Chrome", 110, true), ("Firefox", 30, false)]);
        drop(holds);
    }

    #[test]
    fn which_programs_are_gone() {
        let room = Room::new("programs");
        let there = room.file(r"Tool\uninstall.exe", 1).to_string_lossy().into_owned();
        let gone = room.0.join(r"Gone\un install.exe").to_string_lossy().into_owned();
        let one = |remover: String, place: &str| Program { name: "Tool".into(), remover, place: place.into(), ..Program::default() };
        assert!(one(format!("\"{gone}\" /S"), "").is_dead());
        assert!(one(format!("{gone} /S"), &room.0.join("Gone").to_string_lossy()).is_dead());
        assert!(!one(format!("\"{there}\" /S"), "").is_dead());
        assert!(!one(format!("\"{gone}\""), &room.0.join("Tool").to_string_lossy()).is_dead(), "its folder is still there");
        assert!(!one("MsiExec.exe /X{1D8E6291}".into(), "").is_dead());
        assert!(!one(String::new(), "").is_dead());
        assert!(!Program { icon: format!("{there},0"), ..one(format!("\"{gone}\""), "") }.is_dead());
        assert!(!Program { by_windows: true, ..one(format!("\"{gone}\""), "") }.is_dead());
        // On a drive that is not plugged in nothing can be told.
        let free = (b'D'..=b'Z').rev().map(|c| format!("{}:\\", c as char)).find(|d| fs::metadata(d).is_err()).unwrap();
        assert!(!one(format!("\"{free}SHAREit\\unins000.exe\""), "").is_dead());
    }

    #[test]
    fn whose_folder_it_is() {
        let mut here = Here::default();
        ["JDownloader 2", "Opera Stable 142.0.6098.63", "COD Mobile Smart Tool 2.1.2", "SHAREit", "GitHub CLI", "Node.js", "Git"].iter().for_each(|n| here.add(n));
        here.add_file("Stacher7");
        here.tidy();
        for known in ["Stacher7", "JDownloader 2", "Opera Software", "cod-mobile-smart-tool-updater", "SHAREit Technologies", "GitHub CLI", "jdownloader2"] {
            assert!(here.owns(known), "{known}");
        }
        for strange in ["IObit", "Tencent", "Old Game Studio"] {
            assert!(!here.owns(strange), "{strange}");
        }
        let room = Room::new("left");
        for name in ["IObit", "Opera Software", "Microsoft", "GSE Saves", "NVIDIA", ".config"] {
            room.file(&format!(r"{name}\a.txt"), 10);
        }
        let soon = SystemTime::now() + Duration::from_secs(60);
        let left = left_behind(&room.0, &here, soon);
        assert_eq!(left.iter().map(|h| h.path.file_name().unwrap().to_string_lossy().into_owned()).collect::<Vec<_>>(), ["IObit"]);
        assert!(left_behind(&room.0, &here, SystemTime::now() - Duration::from_secs(60)).is_empty());
    }

    /// Only with a list of its own, never the real one.
    #[test]
    fn a_line_out_of_the_list() {
        let root = Root::Test;
        let program = Program { root, key: format!("Speed Test {}", std::process::id()), name: "Old Tool".into(), ..Program::default() };
        let at = format!(r"{}\{}", Root::TEST, program.key);
        assert!(crate::windows::put_setting(&at, "DisplayName", &crate::windows::Setting::text("Old Tool")));
        assert!(crate::windows::put_setting(&at, "UninstallString", &crate::windows::Setting::text(r"C:\Nothing here\un.exe")));
        assert!(programs(root).iter().any(|p| p.key == program.key && p.name == "Old Tool" && p.is_dead()));
        assert!(drop_program(&program));
        assert!(!programs(root).iter().any(|p| p.key == program.key));
        assert!(!drop_program(&Program { key: String::new(), ..program.clone() }), "never the whole list");
        assert!(!drop_program(&Program { key: r"a\b".into(), ..program }), "nor anything else");
    }
}
