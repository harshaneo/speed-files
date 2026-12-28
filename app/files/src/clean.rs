//! "Clean up": what programs only needed for a moment, and what is left of programs that are gone. It first shows all of
//! it with its size, and only what is ticked goes. `speed_change::clean` has the rules for what may be on the list.

use crate::hands::{Do, is_trying};
use crate::talk::{Dialog, Part, Sheet, Talk};
use crate::{Act, Files, say};
use speed_base::index::FOLDER;
use speed_base::shelf::Shelf;
use speed_base::windows::local;
use speed_change::Job;
use speed_change::clean::{Heap, Here, Program, Root, Swept, bin_empty, bin_holds, browsers, drop_program, is_temp, left_behind, old_in, programs, sweep};
use speed_window::{Bell, run_with_right};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

pub const CLEAN: &str = "Clean up";

const DAY: Duration = Duration::from_secs(24 * 3600);
/// Temporary files with nothing new for so long are over. Folders of programs that are gone get much longer.
const OVER: u32 = 7;
const LONG_OVER: u32 = 90;
const MOST_FOLDERS: usize = 8;
pub const GO: usize = 1000;
pub const STOP: usize = 1001;

/// The folders this is about.
#[derive(Clone)]
struct Places {
    temp: PathBuf,
    local: PathBuf,
    roaming: PathBuf,
    lists: Vec<Root>,
    /// Not while only trying out.
    real: bool,
}

impl Places {
    fn here() -> Option<Places> {
        if is_trying() {
            let at = PathBuf::from(std::env::var_os("SPEED_TEST_CLEAN")?);
            return Some(Places { temp: at.join("Temp"), local: at.join("Local"), roaming: at.join("Roaming"), lists: vec![Root::Test], real: false });
        }
        let of = |name: &str| std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute());
        Some(Places { temp: std::env::temp_dir(), local: of("LOCALAPPDATA")?, roaming: of("APPDATA")?, lists: vec![Root::Person, Root::Pc, Root::OldPc], real: true })
    }
}

#[derive(Clone)]
enum What {
    /// They go for good, as long as nothing in them is newer than this.
    Heaps(Vec<Heap>, SystemTime),
    Bin,
    /// To the recycle bin.
    Folder(PathBuf),
    /// Out of Windows' list of programs, or back in from what was saved.
    Line(Program),
    Back(PathBuf),
}

#[derive(Clone)]
struct Item {
    on: bool,
    name: String,
    note: String,
    amount: String,
    size: u64,
    what: What,
    /// Why it cannot be ticked right now.
    not_now: Option<String>,
}

enum Stage {
    Looking,
    Ready(Vec<Item>),
    Working { all: u64, done: Arc<AtomicU64> },
    Over(Vec<String>),
}

struct Cleaner {
    stage: Arc<Mutex<Stage>>,
    stop: Arc<AtomicBool>,
}

fn day_of(time: SystemTime) -> String {
    let since = time.duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default();
    let d = local(since.as_nanos() as u64 / 100 + 116_444_736_000_000_000);
    format!("{} {} {}", d.day, say::month(d.month), d.year)
}

/// Every name on this PC that a folder could belong to.
fn who_is_here(places: &Places, shelf: &Shelf) -> Here {
    let mut here = Here::default();
    let parts = |here: &mut Here, line: &str| line.split(['\\', '"', '/']).skip(1).for_each(|p| here.add(p));
    for p in places.lists.iter().flat_map(|&r| programs(r)).filter(|p| !p.is_dead()) {
        [&p.name, &p.maker, &p.key].into_iter().for_each(|n| here.add(n));
        [&p.place, &p.remover, &p.icon].into_iter().for_each(|l| parts(&mut here, l));
    }
    let inside = |here: &mut Here, at: PathBuf| {
        let mut ways = vec![(at, 0)];
        while let Some((at, deep)) = ways.pop() {
            for e in std::fs::read_dir(at).into_iter().flatten().flatten() {
                here.add(&e.file_name().to_string_lossy().trim_end_matches(".lnk"));
                if deep < 2 && e.file_type().is_ok_and(|t| t.is_dir()) {
                    ways.push((e.path(), deep + 1));
                }
            }
        }
    };
    if places.real {
        let of = |name: &str| std::env::var_os(name).map(PathBuf::from).unwrap_or_default();
        for name in ["ProgramFiles", "ProgramFiles(x86)"] {
            for e in std::fs::read_dir(of(name)).into_iter().flatten().flatten() {
                here.add(&e.file_name().to_string_lossy());
            }
        }
        inside(&mut here, of("ProgramData").join(r"Microsoft\Windows\Start Menu"));
        inside(&mut here, places.roaming.join(r"Microsoft\Windows\Start Menu"));
        std::env::var("PATH").unwrap_or_default().split(';').for_each(|p| parts(&mut here, p));
    }
    for folder in ["Programs", "Packages"] {
        for e in std::fs::read_dir(places.local.join(folder)).into_iter().flatten().flatten() {
            here.add(&e.file_name().to_string_lossy());
        }
    }
    let index = shelf.index.read().unwrap();
    for (id, _) in index.entries().iter().enumerate().skip(1).filter(|(_, e)| e.flags & FOLDER == 0) {
        let name = index.name(id as u32);
        if name.len() > 4 && name[name.len() - 4..].eq_ignore_ascii_case(b".exe") {
            here.add_file(&String::from_utf8_lossy(&name[..name.len() - 4]));
        }
    }
    drop(index);
    here.tidy();
    here
}

/// The lines taken out of Windows' list of programs, to put them back.
fn saved() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("speed.exe").join("Taken out of the list of programs"))
}

fn heaps(name: &str, note: &str, heaps: Vec<Heap>, before: SystemTime, on: bool) -> Option<Item> {
    let (size, files) = heaps.iter().fold((0, 0), |sum, h| (sum.0 + h.size, sum.1 + h.files));
    // The last bytes are not worth reading a line.
    (size >= 100_000).then(|| Item { on, name: name.into(), note: note.into(), amount: format!("{}, {}", say::many(files, "file"), say::size(size)), size, what: What::Heaps(heaps, before), not_now: None })
}

/// Everything that could go. This takes a moment.
fn look(places: &Places, shelf: &Shelf) -> Vec<Item> {
    let now = SystemTime::now();
    let old = now - DAY * OVER;
    let mut items = Vec::new();
    if is_temp(&places.temp) {
        items.extend(heaps("Temporary files", "Programs made them for a moment. Nothing in them was new in the last 7 days.", old_in(&places.temp, old), old, true));
    }
    let reports = ["CrashDumps", r"Microsoft\Windows\WER\ReportArchive", r"Microsoft\Windows\WER\ReportQueue"].iter().flat_map(|r| old_in(&places.local.join(r), old)).collect();
    items.extend(heaps("Reports of programs that broke", "Windows keeps them for those who made the program.", reports, old, true));
    for b in browsers(&places.local, &places.roaming) {
        let item = heaps(&format!("What {} keeps of pages", b.name), "Passwords, history and open tabs stay. Pages load slower the first time after it.", b.heaps, now, false);
        items.extend(item.map(|i| Item { not_now: b.open.then(|| format!("{} is open. Close it first, then look again.", b.name)), ..i }));
    }
    if places.real && let Some((size, many)) = bin_holds().filter(|b| b.1 > 0) {
        items.push(Item { on: false, name: "The recycle bin".into(), note: "On all drives. Afterwards nothing in it can come back.".into(), amount: format!("{}, {}", say::many(many as usize, "thing"), say::size(size)), size, what: What::Bin, not_now: None });
    }
    let here = who_is_here(places, shelf);
    let long_ago = now - DAY * LONG_OVER;
    let mut left: Vec<(Heap, &str)> = [(&places.roaming, "Roaming"), (&places.local, "Local")].iter().flat_map(|(at, called)| left_behind(at, &here, long_ago).into_iter().map(|h| (h, *called))).filter(|h| h.0.size >= 1_000_000).collect();
    left.sort_by_key(|h| std::cmp::Reverse(h.0.size));
    for (heap, called) in left.into_iter().take(MOST_FOLDERS) {
        let name = heap.path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        items.push(Item { on: false, name: format!("The folder {}", say::cut(&name, 40)), note: format!(r"In AppData\{called}. Nothing new since {}, and no program here has this name.", day_of(heap.newest)), amount: say::size(heap.size), size: heap.size, what: What::Folder(heap.path), not_now: None });
    }
    for p in places.lists.iter().flat_map(|&r| programs(r)).filter(|p| p.is_dead() && !p.key.contains('"')) {
        let note = if p.root.is_guarded() { "It is still in Windows' list of programs, but gone. Windows asks you first." } else { "It is still in Windows' list of programs, but gone." };
        items.push(Item { on: false, name: say::cut(&p.name, 50), note: note.into(), amount: "a line in a list".into(), size: 0, what: What::Line(p), not_now: None });
    }
    if let Some(all) = saved().and_then(|at| std::fs::read_dir(at).ok()) {
        for e in all.flatten().filter(|e| e.path().extension().is_some_and(|x| x == "reg")) {
            let name = e.path().file_stem().unwrap_or_default().to_string_lossy().into_owned();
            items.push(Item { on: false, name: format!("Put {} back in the list", say::cut(&name, 40)), note: "You took it out of Windows' list of programs here.".into(), amount: String::new(), size: 0, what: What::Back(e.path()), not_now: None });
        }
    }
    items
}

/// Windows' own tool for its settings. True if it says that it worked.
fn tool(words: &[&std::ffi::OsStr]) -> bool {
    const NO_WINDOW: u32 = 0x0800_0000;
    Command::new(tool_at()).args(words).creation_flags(NO_WINDOW).output().is_ok_and(|o| o.status.success())
}

fn tool_at() -> String {
    format!(r"{}\System32\reg.exe", std::env::var("SystemRoot").unwrap_or(r"C:\Windows".into()))
}

/// Asks Windows' permission for the same, and waits until it can be seen that it worked.
fn guarded(words: String, worked: impl Fn() -> bool) -> bool {
    let (to, came) = std::sync::mpsc::channel();
    run_with_right(&tool_at(), &words, move |ok| {
        let _ = to.send(ok);
    });
    came.recv().unwrap_or(false) && (0..40).any(|_| {
        std::thread::sleep(Duration::from_millis(150));
        worked()
    })
}

/// Saves the line first. If that does not work, it stays.
fn take_out(p: &Program) -> bool {
    let Some(folder) = saved() else { return false };
    let name: String = p.name.chars().map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { ' ' } else { c }).take(80).collect();
    let name = name.trim().trim_end_matches('.');
    if std::fs::create_dir_all(&folder).is_err() {
        return false;
    }
    let Some(file) = (1..100).map(|n| folder.join(if n == 1 { format!("{name}.reg") } else { format!("{name} {n}.reg") })).find(|f| !f.exists()) else { return false };
    let key = p.whole_key();
    let kept = tool(&["export".as_ref(), key.as_ref(), file.as_os_str(), "/y".as_ref()]) && std::fs::metadata(&file).is_ok_and(|m| m.len() > 50);
    let is_out = || !programs(p.root).iter().any(|o| o.key == p.key);
    let out = kept && if p.root.is_guarded() { guarded(format!("delete \"{key}\" /f"), is_out) } else { drop_program(p) };
    if !out {
        let _ = std::fs::remove_file(&file);
    }
    out
}

fn put_back(file: &Path) -> bool {
    let bytes = std::fs::read(file).unwrap_or_default();
    let text = String::from_utf16_lossy(&bytes.as_chunks::<2>().0.iter().map(|&c| u16::from_le_bytes(c)).collect::<Vec<_>>());
    let done = if let Some(at) = text.find(r"[HKEY_LOCAL_MACHINE\") {
        let key = text[at..].split([']', '\r']).next().unwrap_or_default().rsplit('\\').next().unwrap_or_default().to_string();
        guarded(format!("import \"{}\"", file.display()), || [Root::Pc, Root::OldPc].iter().any(|&r| programs(r).iter().any(|p| p.key == key)))
    } else {
        tool(&["import".as_ref(), file.as_os_str()])
    };
    done && std::fs::remove_file(file).is_ok()
}

/// Does all that is ticked, apart from the folders, and says what came of it.
fn clean(items: Vec<Item>, done: &AtomicU64, stop: &AtomicBool) -> Vec<String> {
    let mut sum = Swept::default();
    let (mut says, mut bad) = (Vec::new(), Vec::new());
    let (mut out, mut back) = (0, 0);
    for item in items {
        if stop.load(Relaxed) {
            says.push("Stopped. The rest is still there.".into());
            break;
        }
        match item.what {
            What::Heaps(heaps, before) => {
                let one = sweep(&heaps, before, done, stop);
                sum = Swept { size: sum.size + one.size, files: sum.files + one.files, busy: sum.busy + one.busy };
            }
            What::Bin => {
                if bin_empty() {
                    says.push(format!("The recycle bin is empty, {} less.", say::size(item.size)));
                } else {
                    bad.push("the recycle bin".to_string());
                }
                done.fetch_add(item.size, Relaxed);
            }
            What::Line(p) => if take_out(&p) { out += 1 } else { bad.push(item.name) },
            What::Back(file) => if put_back(&file) { back += 1 } else { bad.push(item.name) },
            What::Folder(_) => {}
        }
    }
    if sum.files > 0 {
        says.insert(0, format!("{} deleted, {} free again.", say::many(sum.files, "file"), say::size(sum.size)));
    }
    if sum.busy > 0 {
        says.push(format!("{} because a program uses {} or because {} changed just now.", if sum.busy == 1 { "1 thing stays,".into() } else { format!("{} things stay,", say::count(sum.busy)) }, if sum.busy == 1 { "it" } else { "them" }, if sum.busy == 1 { "it" } else { "they" }));
    }
    if out > 0 {
        says.push(format!("{} out of the list of programs. To put {} back, open this again.", say::many(out, "line"), if out == 1 { "it" } else { "them" }));
    }
    if back > 0 {
        says.push(format!("{} back in the list of programs.", say::many(back, "line")));
    }
    if !bad.is_empty() {
        says.push(format!("Did not work: {}.", bad.join(", ")));
    }
    says
}

impl Dialog for Cleaner {
    fn sheet(&self, _: &Files) -> Option<Sheet> {
        let act = |text: String, n: usize| (text, Act::Do(Do::Tick(n)));
        let mut buttons = vec![("Close".to_string(), Act::Do(Do::Hide))];
        let (title, parts) = match &*self.stage.lock().unwrap() {
            Stage::Looking => ("Clean up", vec![Part::Words("Looking for what can go.".into())]),
            Stage::Ready(items) if items.is_empty() => ("Clean up", vec![Part::Words("There is nothing to clean up. All that is there was used lately, or belongs to a program you have.".into())]),
            Stage::Ready(items) => {
                let mut parts = Vec::new();
                let group = |what: &What| match what {
                    What::Heaps(..) | What::Bin => "This goes for good",
                    What::Folder(_) => "Maybe left by programs that are gone",
                    What::Line(_) | What::Back(_) => "Windows' list of programs",
                };
                let mut last = "";
                for (n, i) in items.iter().enumerate() {
                    if group(&i.what) != last {
                        last = group(&i.what);
                        parts.push(Part::Head(last.into()));
                        if let What::Folder(_) = i.what {
                            parts.push(Part::Soft("A program that needs no installing can have one too, and some hold saved games. They go to the recycle bin, and Undo brings them back.".into()));
                        }
                    }
                    parts.push(Part::choice(i.on, i.name.clone(), i.not_now.clone().unwrap_or(i.note.clone()), i.amount.clone(), n));
                }
                let on: Vec<&Item> = items.iter().filter(|i| i.on).collect();
                let size: u64 = on.iter().map(|i| i.size).sum();
                if !on.is_empty() {
                    buttons.push(act(if size > 0 { format!("Clean up {}", say::size(size)) } else { "Do it".into() }, GO));
                }
                ("What can go?", parts)
            }
            Stage::Working { all, done } => {
                buttons = vec![act("Stop".into(), STOP)];
                ("Cleaning up", vec![Part::Words("What is in use stays where it is.".into()), Part::Bar((done.load(Relaxed) as f32 / (*all).max(1) as f32).min(1.0))])
            }
            Stage::Over(says) => ("Cleaned up", says.iter().cloned().map(Part::Words).collect()),
        };
        Some(Sheet { which: 24, title: title.into(), parts, buttons })
    }

    fn press(&mut self, n: usize, files: &mut Files) -> bool {
        if n == STOP {
            self.stop.store(true, Relaxed);
            return false;
        }
        let mut stage = self.stage.lock().unwrap();
        let Stage::Ready(items) = &mut *stage else { return false };
        if n != GO {
            if let Some(item) = items.get_mut(n) {
                match &item.not_now {
                    Some(why) => files.tell(why.clone()),
                    None => item.on = !item.on,
                }
            }
            return false;
        }
        let picked: Vec<Item> = items.iter().filter(|i| i.on).cloned().collect();
        let folders: Vec<speed_change::Path> = picked.iter().filter_map(|i| if let What::Folder(at) = &i.what { Some(at.as_os_str().encode_wide().collect()) } else { None }).collect();
        let only_folders = folders.len() == picked.len();
        if !folders.is_empty() {
            files.order(Job::Delete { what: folders });
        }
        if only_folders {
            return true;
        }
        let done = Arc::new(AtomicU64::new(0));
        *stage = Stage::Working { all: picked.iter().filter(|i| !matches!(i.what, What::Folder(_))).map(|i| i.size).sum(), done: done.clone() };
        let (stage, stop, bell, heard) = (self.stage.clone(), self.stop.clone(), files.window.bell(), files.heard.clone());
        let over = Arc::new(AtomicBool::new(false));
        keep_ringing(files.window.bell(), over.clone());
        std::thread::spawn(move || {
            let says = clean(picked, &done, &stop);
            over.store(true, Relaxed);
            // Nobody looks at the dialog any more.
            if Arc::strong_count(&stage) == 1 {
                *heard.lock().unwrap() = Some(says.join(" "));
            }
            *stage.lock().unwrap() = Stage::Over(says);
            bell.ring();
        });
        false
    }
}

/// So that the bar moves.
fn keep_ringing(bell: Bell, over: Arc<AtomicBool>) {
    std::thread::spawn(move || {
        while !over.load(Relaxed) {
            std::thread::sleep(Duration::from_millis(120));
            bell.ring();
        }
    });
}

impl Files {
    pub fn open_cleaner(&mut self) {
        let stage = Arc::new(Mutex::new(Stage::Looking));
        let (found, shelf, bell) = (stage.clone(), self.shelf.clone(), self.window.bell());
        std::thread::spawn(move || {
            let items = Places::here().map_or(Vec::new(), |p| look(&p, &shelf));
            *found.lock().unwrap() = Stage::Ready(items);
            bell.ring();
        });
        self.open_talk(Talk::Own(Box::new(Cleaner { stage, stop: Arc::default() })));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only looks, and says what the list would be on this PC. Run it by hand: what is on it has to be right.
    #[test]
    #[ignore]
    fn what_would_be_on_the_list() {
        let of = |name: &str| std::env::var_os(name).map(PathBuf::from).unwrap();
        let places = Places { temp: std::env::temp_dir(), local: of("LOCALAPPDATA"), roaming: of("APPDATA"), lists: vec![Root::Person, Root::Pc, Root::OldPc], real: true };
        let shelf = Shelf::open(Some(Vec::new()), None, || {});
        for i in look(&places, &shelf) {
            println!("[{}] {} | {} | {}", if i.on { "x" } else { " " }, i.name, i.amount, i.not_now.unwrap_or(i.note));
        }
        let mut young: Vec<_> = [&places.roaming, &places.local].iter().flat_map(|p| left_behind(p, &who_is_here(&places, &shelf), SystemTime::now())).collect();
        young.sort_by_key(|h| std::cmp::Reverse(h.size));
        young.iter().take(20).for_each(|h| println!("not known by name: {} {} {}", h.path.display(), say::size(h.size), day_of(h.newest)));
    }
}
