//! "Check for viruses": lets the antivirus that is on this PC look at what was picked, whichever it is. The one of Windows and
//! the one of ESET come with a checker that can be asked about a whole folder. Every other one is shown the files one by one,
//! through Windows. We only look and take nothing away. If there is none, that is said, so that nobody takes silence for
//! safety. On a press of its own button, the number of a file (never the file) is shown to a website that knows what about
//! 70 checkers say about it, or the page of a checker opens that can be used once.

use crate::number::sum_of;
use crate::origin::{seal_words, signs};
use crate::talk::Part;
use crate::{details, say};
use speed_base::windows::{NOT_ON_THIS_PC, POINTS_ELSEWHERE, let_others_first, now};
use speed_change::{Path, is_in, name_of};
use speed_window::{Bell, Guard, Shield, facts_of, guards, unlisted_guard, run_file, seal_of, virus_list_date, wide};
use std::ffi::OsString;
use std::io::Read;
use std::os::windows::{ffi::{OsStrExt, OsStringExt}, fs::MetadataExt, process::CommandExt};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// More than this are not started one by one. Their folder can be checked instead.
pub const MOST: usize = 50;
/// So many finds are shown.
const SHOWN: usize = 12;
/// A list of viruses that is older knows nothing of the new ones, in tenths of a microsecond.
const OLD: u64 = 14 * 864_000_000_000;
/// Files that are bigger are not shown one by one, because each has to fit into memory.
const BIG: u64 = 256 << 20;
/// Where anybody can get a checker that looks once and does not stay.
pub const SECOND: &str = "https://www.eset.com/us/home/online-scanner/";

#[derive(Clone, Debug, PartialEq)]
pub struct Threat {
    /// What the checker calls it.
    pub name: String,
    pub files: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
enum Said {
    Clean,
    Found(Vec<Threat>),
    /// It found these, or nothing, but could not look at all of it.
    Partly(Vec<Threat>),
    /// It did not work, and the number for it if there is one.
    Failed(String),
}

#[derive(Clone, Default)]
struct Far {
    /// The name of the antivirus that is asked. Without one, nobody is.
    by: String,
    way: How,
    /// The one that is there, but off.
    off: Option<String>,
    /// So many files were shown to it one by one, and so many could not be.
    shown: usize,
    left: usize,
    /// Windows does not say whether it is on. So what it says about good files is not certain.
    unsure: bool,
    /// It could not look at all of it, and does not say at how many.
    partly: bool,
    /// The page with the other checker did not open.
    no_page: bool,
    /// How many of them were looked at, and the results that matter.
    done: usize,
    found: Vec<Threat>,
    failed: Vec<(Path, String)>,
    over: bool,
    /// Who signed it, if it is one program.
    seal: Option<String>,
    /// When the list of viruses is from.
    list: Option<u64>,
    /// The antivirus says itself that its list is too old.
    old: bool,
    /// The website is being asked: true until its page opens.
    asking: Option<bool>,
}

/// How the antivirus is asked.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum How {
    #[default]
    Windows,
    Eset,
    /// Through Windows, file by file.
    OneByOne,
}

pub struct Check {
    pub what: Vec<Path>,
    /// It is one file, so it has one number.
    file: bool,
    since: Instant,
    far: Arc<Mutex<Far>>,
    stop: Arc<AtomicBool>,
}

/// Nobody waits for it any more once the dialog is closed.
impl Drop for Check {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
    }
}

/// Who is asked, and how. The one that is on comes first, because it turns off the one of Windows.
#[derive(Debug, PartialEq)]
enum Who {
    Ask { by: String, how: How, checker: Option<PathBuf>, old: bool },
    /// Windows does not list it, but it lets files be shown to it.
    Maybe(String),
    Off(String),
    None,
}

fn who(all: Option<Vec<Guard>>, windows: Option<PathBuf>, eset: Option<PathBuf>, unlisted: impl FnOnce() -> Option<String>) -> Who {
    let all = all.unwrap_or_default();
    let own = |g: &&Guard| g.name.contains("Defender");
    if let Some(on) = all.iter().find(|g| g.on && !own(g)) {
        let checker = eset.filter(|_| on.name.to_uppercase().contains("ESET"));
        return Who::Ask { by: on.name.clone(), how: if checker.is_some() { How::Eset } else { How::OneByOne }, checker, old: !on.fresh };
    }
    // The one of Windows can look when it is asked, even if it does not keep watch all the time.
    let known = all.iter().find(own);
    if windows.is_some() && (known.is_some() || all.is_empty()) {
        return Who::Ask { by: "Windows Defender".into(), how: How::Windows, checker: windows, old: false };
    }
    match all.into_iter().next() {
        Some(g) if g.on => Who::Ask { by: g.name, how: How::OneByOne, checker: None, old: !g.fresh },
        Some(g) => Who::Off(g.name),
        None => unlisted().map_or(Who::None, Who::Maybe),
    }
}

/// The checker of ESET, which is in the folder of whichever of its programs is there.
fn eset() -> Option<PathBuf> {
    if cfg!(debug_assertions) && std::env::var_os("SPEED_TEST_GUARD").is_some() {
        return checker();
    }
    let all = std::fs::read_dir(PathBuf::from(std::env::var_os("ProgramFiles")?).join("ESET")).ok()?;
    all.flatten().map(|f| f.path().join("ecls.exe")).find(|p| p.is_file())
}

/// The checker of Windows. It brings itself up to date into folders with a number, and the highest is the newest.
fn checker() -> Option<PathBuf> {
    if cfg!(debug_assertions) && let Some(test) = std::env::var_os("SPEED_TEST_CHECKER") {
        return Some(PathBuf::from(test)).filter(|p| p.is_file());
    }
    let number = |name: &str| name.split(['.', '-']).map(|n| n.parse().unwrap_or(0)).collect::<Vec<u32>>();
    let newer = std::env::var_os("ProgramData").and_then(|data| {
        let all = std::fs::read_dir(PathBuf::from(data).join(r"Microsoft\Windows Defender\Platform")).ok()?;
        let all = all.flatten().map(|f| (number(&f.file_name().to_string_lossy()), f.path().join("MpCmdRun.exe")));
        Some(all.filter(|f| f.1.is_file()).max()?.1)
    });
    newer.or_else(|| Some(PathBuf::from(std::env::var_os("ProgramFiles")?).join(r"Windows Defender\MpCmdRun.exe")).filter(|p| p.is_file()))
}

/// What the checker wrote, and the number it ended with: 0 if it found nothing, 2 if it found something or did not work.
fn understand(code: Option<i32>, text: &str) -> Said {
    let mut threats: Vec<Threat> = Vec::new();
    for line in text.lines() {
        let Some((word, rest)) = line.split_once(':') else { continue };
        let (word, rest) = (word.trim(), rest.trim());
        if word == "Threat" && !rest.is_empty() {
            threats.push(Threat { name: rest.into(), files: Vec::new() });
        } else if matches!(word, "file" | "containerfile")
            && let Some(last) = threats.last_mut()
        {
            // What is in a zip comes after an arrow. The zip is what is on the drive.
            let file = rest.split("->").next().unwrap_or(rest).trim().to_string();
            if !last.files.contains(&file) {
                last.files.push(file);
            }
        }
    }
    if !threats.is_empty() {
        return Said::Found(threats);
    }
    let number = text.split(|c: char| !c.is_ascii_alphanumeric()).find(|w| w.len() == 10 && w.starts_with("0x8")).unwrap_or_default().to_string();
    match code {
        Some(0) if number.is_empty() => Said::Clean,
        // It says how many it found, but not in words that we know.
        _ if text.contains(" threats.") && !text.contains("found no threats") => Said::Found(vec![Threat { name: "Something without a name".into(), files: Vec::new() }]),
        _ => Said::Failed(number),
    }
}

/// The same for the checker of ESET. What its numbers mean stands in its help.
fn understand_eset(code: Option<i32>, text: &str) -> Said {
    let mut threats: Vec<Threat> = Vec::new();
    for line in text.lines() {
        // name="C:\a.zip » ZIP » b.exe", threat="What it is", action="", info=""
        let part = |word: &str| Some(line.split_once(&format!("{word}=\""))?.1.split_once('"')?.0.trim().to_string());
        // Older ones call it a threat, and the newest a result.
        let (Some(file), Some(name)) = (part("name"), part("threat").or_else(|| part("result"))) else { continue };
        if name.is_empty() {
            continue;
        }
        // The arrow comes in the old letters of the PC, so it may be one that we cannot read.
        let file = file.split(['\u{BB}', '\u{FFFD}']).next().unwrap_or_default().trim().to_string();
        match threats.iter_mut().find(|t| t.name == name) {
            Some(t) if t.files.contains(&file) => {}
            Some(t) => t.files.push(file),
            None => threats.push(Threat { name, files: vec![file] }),
        }
    }
    let without_name = || vec![Threat { name: "Something without a name".into(), files: Vec::new() }];
    match code {
        Some(1 | 50) => Said::Found(if threats.is_empty() { without_name() } else { threats }),
        Some(0) if threats.is_empty() => Said::Clean,
        Some(0) => Said::Found(threats),
        Some(10) => Said::Partly(threats),
        _ if !threats.is_empty() => Said::Partly(threats),
        code => Said::Failed(code.map(|c| c.to_string()).unwrap_or_default()),
    }
}

/// Lets it look at one file or folder. None if somebody stopped it.
fn ask(checker: &PathBuf, how: How, path: &[u16], stop: &AtomicBool) -> Option<Said> {
    const NO_WINDOW: u32 = 0x0800_0000;
    // A drive without its line would be the folder that the checker itself is in.
    let path = if path.last() == Some(&58) { [path, &[92]].concat() } else { path.to_vec() };
    let mut all = Command::new(checker);
    match how {
        How::Eset => all.args(["/clean-mode=none", "/no-quarantine", "/no-symlink"]).arg(OsString::from_wide(&path)),
        _ => all.args(["-Scan", "-ScanType", "3", "-File"]).arg(OsString::from_wide(&path)).arg("-DisableRemediation"),
    };
    let Ok(mut child) = all.creation_flags(NO_WINDOW).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn() else { return Some(Said::Failed(String::new())) };
    let mut out = child.stdout.take();
    // It is read while it is written, because it stops when nobody takes what it says.
    let read = std::thread::spawn(move || {
        let mut said = Vec::new();
        out.as_mut().map(|o| o.read_to_end(&mut said));
        String::from_utf8_lossy(&said).into_owned()
    });
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let text = read.join().unwrap_or_default();
                return Some(if how == How::Eset { understand_eset(status.code(), &text) } else { understand(status.code(), &text) });
            }
            Ok(None) if !stop.load(Relaxed) => std::thread::sleep(Duration::from_millis(60)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

/// What came of showing one file.
#[derive(Clone, Copy, Debug, PartialEq)]
enum One {
    Fine,
    Bad,
    /// It could not be shown, or nobody answered.
    Left,
}

/// Shows one file to the antivirus.
fn show(path: &std::path::Path, size: u64, attributes: u32, is_bad: &dyn Fn(&[u8], &[u16]) -> Option<bool>) -> One {
    // What is only online would have to be fetched first, and nobody asked for that.
    if size > BIG || attributes & NOT_ON_THIS_PC != 0 {
        return One::Left;
    }
    match std::fs::read(path) {
        Ok(bytes) => match is_bad(&bytes, &path.as_os_str().encode_wide().collect::<Vec<_>>()) {
            Some(true) => One::Bad,
            Some(false) => One::Fine,
            None => One::Left,
        },
        // The antivirus did not even let us open it, because there is a virus in it.
        Err(e) if matches!(e.raw_os_error(), Some(225 | 226)) => One::Bad,
        Err(_) => One::Left,
    }
}

/// Shows it every file in a folder, or the one file. False if somebody stopped it.
fn show_all(top: &[u16], is_bad: &dyn Fn(&[u8], &[u16]) -> Option<bool>, stop: &AtomicBool, mut each: impl FnMut(PathBuf, One)) -> bool {
    let top = PathBuf::from(OsString::from_wide(&if top.last() == Some(&58) { [top, &[92]].concat() } else { top.to_vec() }));
    let Ok(about) = std::fs::metadata(&top) else {
        each(top, One::Left);
        return true;
    };
    if !about.is_dir() {
        let one = show(&top, about.len(), about.file_attributes(), is_bad);
        each(top, one);
        return !stop.load(Relaxed);
    }
    let mut folders = vec![top];
    while let Some(folder) = folders.pop() {
        let Ok(inside) = std::fs::read_dir(&folder) else {
            each(folder, One::Left);
            continue;
        };
        for one in inside {
            if stop.load(Relaxed) {
                return false;
            }
            let Some((one, about)) = one.ok().and_then(|o| Some((o.path(), o.metadata().ok()?))) else {
                each(folder.clone(), One::Left);
                continue;
            };
            // Another name for a place somewhere else is not in here, and could lead round in circles.
            if about.file_attributes() & POINTS_ELSEWHERE != 0 && about.file_type().is_symlink() {
                continue;
            }
            if about.is_dir() {
                folders.push(one);
            } else {
                let what = show(&one, about.len(), about.file_attributes(), is_bad);
                each(one, what);
            }
        }
    }
    true
}

impl Check {
    pub fn start(what: Vec<Path>, folder: bool, bell: Bell) -> Check {
        let check = Check { file: what.len() == 1 && !folder, what, since: Instant::now(), far: Arc::default(), stop: Arc::default() };
        let (what, file, far, stop) = (check.what.clone(), check.file, check.far.clone(), check.stop.clone());
        std::thread::spawn(move || {
            if file && signs(&what[0]) {
                let seal = seal_words(seal_of(&what[0]), facts_of(&what[0], false).owner.as_deref());
                far.lock().unwrap().seal = Some(seal);
            }
            let (found, unsure) = match who(guards(), checker(), eset(), unlisted_guard) {
                Who::Maybe(by) => (Who::Ask { by, how: How::OneByOne, checker: None, old: false }, true),
                sure => (sure, false),
            };
            match found {
                Who::None | Who::Maybe(_) => {}
                Who::Off(name) => far.lock().unwrap().off = Some(name),
                Who::Ask { by, how, mut checker, old } => {
                    {
                        let mut far = far.lock().unwrap();
                        (far.by, far.way, far.old, far.unsure) = (by, how, old, unsure);
                        far.list = if how == How::Windows { virus_list_date() } else { None };
                    }
                    bell.ring();
                    let_others_first();
                    let mut shield = if checker.is_none() { Shield::new() } else { None };
                    for path in &what {
                        let mut asked = None;
                        if let Some(one) = &checker {
                            let Some(said) = ask(one, how, path, &stop) else { return };
                            // Some come without their list of viruses, or are only half set up. Then it is shown the files.
                            if matches!(said, Said::Failed(_)) && how == How::Eset {
                                shield = Shield::new();
                                if shield.is_some() {
                                    checker = None;
                                    far.lock().unwrap().way = How::OneByOne;
                                }
                            }
                            if checker.is_some() {
                                asked = Some(said);
                            }
                        }
                        let said = match (asked, &shield) {
                            (Some(said), _) => said,
                            (_, None) => Said::Failed(String::new()),
                            (_, Some(shield)) => {
                                let mut told = Instant::now();
                                let (before, mut answered) = (far.lock().unwrap().left, false);
                                let whole = show_all(path, &|bytes, name| shield.is_bad(bytes, name), &stop, |file, one| {
                                    let mut far = far.lock().unwrap();
                                    match one {
                                        One::Left => far.left += 1,
                                        One::Fine => (far.shown, answered) = (far.shown + 1, true),
                                        One::Bad => {
                                            (far.shown, answered) = (far.shown + 1, true);
                                            let file: Path = file.as_os_str().encode_wide().collect();
                                            let text = String::from_utf16_lossy(&file);
                                            far.found.push(Threat { name: String::from_utf16_lossy(name_of(&file)), files: vec![text] });
                                        }
                                    }
                                    drop(far);
                                    if told.elapsed() > Duration::from_millis(100) {
                                        told = Instant::now();
                                        bell.ring();
                                    }
                                });
                                if !whole {
                                    return;
                                }
                                let mut far = far.lock().unwrap();
                                if !answered && far.left > before { far.left = before; Said::Failed(String::new()) } else { Said::Clean }
                            }
                        };
                        let mut far = far.lock().unwrap();
                        match said {
                            Said::Clean => {}
                            Said::Found(threats) => far.found.extend(named(threats, path, file)),
                            Said::Partly(threats) => {
                                far.partly = true;
                                far.found.extend(named(threats, path, file));
                            }
                            Said::Failed(number) => far.failed.push((path.clone(), number)),
                        }
                        far.done += 1;
                        drop(far);
                        bell.ring();
                    }
                }
            }
            far.lock().unwrap().over = true;
            bell.ring();
        });
        check
    }

    /// Works out the number of the file, and opens the page of the website about it.
    pub fn ask_website(&self, bell: Bell) {
        let mut far = self.far.lock().unwrap();
        if !self.file || far.asking == Some(true) {
            return;
        }
        far.asking = Some(true);
        drop(far);
        let (path, far, stop) = (self.what[0].clone(), self.far.clone(), self.stop.clone());
        std::thread::spawn(move || {
            let sum = sum_of(&path, &stop);
            if stop.load(Relaxed) {
                return;
            }
            let shared = far.clone();
            match sum {
                // The number is made of letters and digits only, so nothing else can get into the address.
                Some(sum) => run_file(&wide(&format!("https://www.virustotal.com/gui/file/{sum}")), move |worked| {
                    shared.lock().unwrap().asking = if worked { None } else { Some(false) };
                    bell.ring();
                }),
                None => {
                    far.lock().unwrap().asking = Some(false);
                    bell.ring();
                }
            }
        });
    }

    /// Opens the page of a checker that can be used once, in the browser.
    pub fn second(&self, bell: Bell) {
        let far = self.far.clone();
        run_file(&wide(SECOND), move |worked| {
            far.lock().unwrap().no_page = !worked;
            bell.ring();
        });
    }

    /// Whether somebody else can be asked who was not asked yet.
    pub fn has_second(&self) -> bool {
        self.far.lock().unwrap().way != How::Eset
    }

    /// The files with something in them that can go to the recycle bin. Only what the person picked, or what is in it.
    pub fn bad(&self) -> Vec<Path> {
        let far = self.far.lock().unwrap();
        let mut bad: Vec<Path> = far.found.iter().flat_map(|t| &t.files).map(|f| wide(f)).filter(|f| self.what.iter().any(|w| is_in(f, w))).collect();
        bad.sort();
        bad.dedup();
        bad.retain(|f| PathBuf::from(OsString::from_wide(f)).is_file());
        bad
    }

    pub fn is_file(&self) -> bool {
        self.file
    }

    pub fn is_over(&self) -> bool {
        self.far.lock().unwrap().over
    }

    pub fn title(&self) -> String {
        match &self.what[..] {
            [one] => format!("Viruses in {}", say::cut(&String::from_utf16_lossy(name_of(one)), 60)),
            all => format!("Viruses in {}", say::many(all.len(), "thing")),
        }
    }

    pub fn parts(&self) -> Vec<Part> {
        parts(&self.far.lock().unwrap(), self.what.len(), self.file, self.since.elapsed().as_secs())
    }
}

/// If one single file was looked at, it is the one that is bad, even if the checker wrote its name in letters we cannot read.
fn named(mut threats: Vec<Threat>, path: &[u16], file: bool) -> Vec<Threat> {
    if file {
        threats.iter_mut().for_each(|t| t.files = vec![String::from_utf16_lossy(path)]);
    }
    threats
}

fn parts(far: &Far, all: usize, file: bool, seconds: u64) -> Vec<Part> {
    let mut parts = Vec::new();
    let text = |p: &Path| String::from_utf16_lossy(p);
    if !far.over {
        parts.push(Part::Words(match &far.by[..] {
            "" => "Looking which antivirus is on this PC.".into(),
            by if far.way == How::OneByOne => format!("{by} looks at it. Speed Files itself changes nothing, but {by} may put away what it finds, if it is set to do that."),
            by => format!("{by} looks at it. Nothing is changed or taken away."),
        }));
        if all > 1 {
            parts.push(Part::Bar(far.done as f32 / all as f32));
            parts.push(Part::Fact("Checked", format!("{} of {}", say::count(far.done), say::count(all))));
        } else if !file && far.way != How::OneByOne {
            parts.push(Part::Soft("A big folder or a whole drive can take many minutes. It does not say how far it is.".into()));
        }
        if far.way == How::OneByOne && !file {
            parts.push(Part::Fact("Files looked at", say::count(far.shown)));
        }
        if seconds >= 3 {
            parts.push(Part::Fact("Time so far", if seconds < 60 { format!("{seconds} seconds") } else { format!("{}:{:02} minutes", seconds / 60, seconds % 60) }));
        }
    } else if far.by.is_empty() {
        parts.push(Part::Head("Nothing was checked".into()));
        parts.push(Part::Words(match &far.off {
            Some(name) => format!("{name} is on this PC, but it is off. Turn it on in its own window, then check again."),
            None => "There is no antivirus on this PC. So nobody can say here whether there is a virus in it.".into(),
        }));
        if !file {
            parts.push(Part::Words("Pick one single file, and you can ask a website about it.".into()));
        }
    } else {
        if !far.found.is_empty() {
            parts.push(Part::Head(if far.found.len() == 1 { "Something bad was found".into() } else { format!("{} bad things were found", say::count(far.found.len())) }));
            parts.push(Part::Words(if far.way == How::OneByOne { format!("Do not open it. Speed Files took nothing away. {} may have, if it is set to do that.", far.by) } else { "Do not open it. Nothing was taken away yet.".into() }));
            for t in far.found.iter().take(SHOWN) {
                parts.push(Part::Thing { name: t.name.clone(), note: t.files.first().cloned().unwrap_or_default(), amount: if t.files.len() > 1 { say::many(t.files.len(), "file") } else { String::new() }, bar: None });
            }
            if far.found.len() > SHOWN {
                parts.push(Part::Soft(format!("And {} more.", say::count(far.found.len() - SHOWN))));
            }
        } else if far.failed.is_empty() {
            let whole = far.left == 0 && !far.partly;
            parts.push(Part::Head(if far.unsure { "Nothing was found, but that is not certain" } else if whole { "Nothing bad was found" } else { "Nothing bad was found in what could be checked" }.into()));
            if far.unsure {
                parts.push(Part::Words(format!("Windows does not say whether {} is on and up to date. It may still be setting itself up. Look in its own window.", far.by)));
            }
            parts.push(Part::Words(format!("That is what {} says. No antivirus knows every virus, so with a file from somebody you do not know, stay careful.", far.by)));
        }
        if far.way == How::OneByOne && far.shown > 0 {
            if !file {
                parts.push(Part::Fact("Files looked at", say::count(far.shown)));
            }
            parts.push(Part::Soft(format!("It was shown the files one by one. A full scan in the window of {} looks deeper.", far.by)));
        }
        if far.left > 0 {
            parts.push(Part::Words(format!("{} could not be checked: too big, only online, open in an app, or not for you to read.", say::many(far.left, "file"))));
        } else if far.partly {
            parts.push(Part::Words("Some of it could not be checked, for example files that are open in an app or locked with a password.".into()));
        }
        if !far.failed.is_empty() {
            parts.push(Part::Head(if far.failed.len() == all { "It could not be checked".into() } else { format!("{} could not be checked", say::many(far.failed.len(), "thing")) }));
            parts.push(Part::Words(format!("So this says nothing about whether it is safe. {} may be off, or the file is open in an app or too big.", far.by)));
            for (path, number) in far.failed.iter().take(SHOWN).filter(|f| all > 1 || !f.1.is_empty()) {
                parts.push(Part::Thing { name: text(&name_of(path).to_vec()), note: if number.is_empty() { String::new() } else { format!("The number for why is {number}") }, amount: String::new(), bar: None });
            }
        }
        if let Some(list) = far.list {
            parts.push(Part::Fact("Its list is from", details::at(list)));
            if now().saturating_sub(list) > OLD {
                parts.push(Part::Words("That is long ago, so it does not know the newest viruses. Windows Update brings a new list.".into()));
            }
        } else if far.old {
            parts.push(Part::Words(format!("{} says that its list of viruses is old. Let it bring a new one, then check again.", far.by)));
        }
    }
    parts.extend(far.seal.as_ref().map(|seal| Part::Fact("Signed by", seal.clone())));
    if file && far.over {
        parts.push(Part::Head("Ask about 70 checkers at once".into()));
        parts.push(Part::Words(match far.asking {
            Some(true) => "The number of the file is being worked out. Then the page opens in your browser.",
            Some(false) => "That did not work. The file could not be read, or no browser opened.",
            None => "The website VirusTotal shows what they say about a file. Only the number that belongs to it (SHA-256) goes there, never the file or its name. If nobody ever showed it that file, it says so.",
        }.into()));
    }
    if far.over && far.way != How::Eset {
        parts.push(Part::Head("Get a second opinion".into()));
        parts.push(Part::Words(if far.no_page { "That did not work. No browser opened." } else { "ESET has a free scanner that looks through a PC once and does not keep watch. The button opens its page in your browser. It is made by ESET, not by us." }.into()));
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    const FOUND: &str = "Scan starting...\r\nScan finished.\r\nScanning C:\\Made up found 2 threats.\r\n\r\n<===========================LIST OF DETECTED THREATS==========================>\r\n----------------------------- Threat information ------------------------------\r\nThreat                  : Made:Up/One\r\nResources               : 2 total\r\n    file                : C:\\Made up\\a.exe\r\n    file                : C:\\Made up\\b.exe\r\n-------------------------------------------------------------------------------\r\nThreat                  : Made:Up/Two\r\nResources               : 2 total\r\n    containerfile       : C:\\Made up\\c.zip\r\n    file                : C:\\Made up\\c.zip->d/e.exe\r\n";

    #[test]
    fn what_the_checker_says() {
        let threat = |name: &str, files: &[&str]| Threat { name: name.into(), files: files.iter().map(|f| f.to_string()).collect() };
        let two = Said::Found(vec![threat("Made:Up/One", &[r"C:\Made up\a.exe", r"C:\Made up\b.exe"]), threat("Made:Up/Two", &[r"C:\Made up\c.zip"])]);
        // What it found counts, whatever number it ends with.
        assert_eq!((understand(Some(2), FOUND), understand(Some(0), FOUND)), (two.clone(), two));
        assert_eq!(understand(Some(0), "Scan starting...\nScan finished.\nScanning C:\\a.txt found no threats.\n"), Said::Clean);
        assert_eq!(understand(Some(2), "Scan starting...\nCmdTool: Failed with hr = 0x80508023. Check C:\\MpCmdRun.log for more information\n"), Said::Failed("0x80508023".into()));
        assert_eq!(understand(Some(0), "Failed with hr = 0x800106ba."), Said::Failed("0x800106ba".into()));
        assert_eq!((understand(Some(2), ""), understand(None, "found no threats")), (Said::Failed(String::new()), Said::Failed(String::new())));
        assert!(matches!(understand(Some(2), "Scanning C:\\a found 1 threats."), Said::Found(_)));
    }

    #[test]
    fn never_safe_by_mistake() {
        let head = |far: &Far, all, file| match parts(far, all, file, 0).into_iter().find(|p| matches!(p, Part::Head(_))) { Some(Part::Head(t)) => t, _ => String::new() };
        let over = Far { by: "Made Up".into(), over: true, done: 1, ..Far::default() };
        assert_eq!(head(&over, 1, true), "Nothing bad was found");
        assert_eq!(head(&Far { by: String::new(), done: 0, ..over.clone() }, 1, true), "Nothing was checked");
        assert_eq!(head(&Far { by: String::new(), off: Some("Made Up".into()), ..over.clone() }, 1, true), "Nothing was checked");
        assert_eq!(head(&Far { unsure: true, ..over.clone() }, 1, true), "Nothing was found, but that is not certain");
        for some in [Far { left: 1, ..over.clone() }, Far { partly: true, ..over.clone() }] {
            assert_eq!(head(&some, 1, false), "Nothing bad was found in what could be checked");
        }
        let failed = Far { failed: vec![(wide(r"C:\a"), String::new())], ..over.clone() };
        assert_eq!((head(&failed, 1, true), head(&failed, 3, false)), ("It could not be checked".into(), "1 thing could not be checked".into()));
        assert_eq!(head(&Far { found: vec![Threat { name: "x".into(), files: Vec::new() }], ..failed }, 3, false), "Something bad was found");
        assert_eq!(head(&Far::default(), 1, true), "");
    }

    #[test]
    fn what_eset_says() {
        let threat = |name: &str, files: &[&str]| Threat { name: name.into(), files: files.iter().map(|f| f.to_string()).collect() };
        let text = "ECLS Command-line scanner\r\nname=\"C:\\Made up\\a.exe\", threat=\"Made/Up.One\", action=\"\", info=\"\"\r\nname=\"C:\\Made up\\c.zip \u{FFFD} ZIP \u{FFFD} d.exe\", threat=\"Made/Up.One\", action=\"\", info=\"\"\r\nname=\"C:\\Made up\\open.db\", threat=\"\", action=\"\", info=\"error opening\"\r\n";
        let one = vec![threat("Made/Up.One", &[r"C:\Made up\a.exe", r"C:\Made up\c.zip"])];
        assert_eq!((understand_eset(Some(50), text), understand_eset(Some(10), text)), (Said::Found(one.clone()), Said::Partly(one.clone())));
        // What it found counts, whatever number it ends with.
        assert_eq!((understand_eset(Some(0), text), understand_eset(Some(100), text)), (Said::Found(one.clone()), Said::Partly(one)));
        assert_eq!((understand_eset(Some(0), "nothing"), understand_eset(Some(10), "")), (Said::Clean, Said::Partly(Vec::new())));
        assert_eq!((understand_eset(Some(103), ""), understand_eset(None, "")), (Said::Failed("103".into()), Said::Failed(String::new())));
        // As ESET 18 really writes it.
        let new = "name=\"C:\\a b\\sample.zip\", result=\"Eicar test file\", action=\"retained\", info=\"\"\nname=\"C:\\a b\\sample.zip \u{FFFD} ZIP \u{FFFD} test.com\", result=\"Eicar test file\", action=\"retained\", info=\"\"\nname=\"C:\\x\", result=\"\", action=\"\", info=\"unable to open\"\n";
        assert_eq!(understand_eset(Some(50), new), Said::Found(vec![threat("Eicar test file", &[r"C:\a b\sample.zip"])]));
        assert!(matches!((understand_eset(Some(50), ""), understand_eset(Some(1), "")), (Said::Found(a), Said::Found(b)) if a.len() == 1 && b.len() == 1));
    }

    #[test]
    fn who_is_asked() {
        let guard = |name: &str, on| Guard { name: name.into(), on, fresh: true };
        let (win, eset) = (Some(PathBuf::from("w")), Some(PathBuf::from("e")));
        let how = |all: Vec<Guard>, w: &Option<PathBuf>, e: &Option<PathBuf>| match who(Some(all), w.clone(), e.clone(), || None) { Who::Ask { by, how, checker, .. } => Some((by, how, checker.is_some())), _ => None };
        let own = || guard("Microsoft Defender Antivirus", true);
        assert_eq!(how(vec![own()], &win, &None), Some(("Windows Defender".into(), How::Windows, true)));
        // Another one that is on is the one that keeps watch.
        assert_eq!(how(vec![guard("Windows Defender", false), guard("ESET Security", true)], &win, &eset), Some(("ESET Security".into(), How::Eset, true)));
        assert_eq!(how(vec![guard("ESET Security", true)], &win, &None), Some(("ESET Security".into(), How::OneByOne, false)));
        assert_eq!(how(vec![guard("Made Up", true)], &win, &eset), Some(("Made Up".into(), How::OneByOne, false)));
        assert_eq!(how(vec![own()], &None, &None), Some(("Microsoft Defender Antivirus".into(), How::OneByOne, false)));
        assert_eq!(how(vec![guard("Made Up", false), guard("Windows Defender", false)], &win, &None), Some(("Windows Defender".into(), How::Windows, true)));
        // Windows does not say who there is, as on a server.
        assert!(matches!(who(None, win.clone(), None, || None), Who::Ask { how: How::Windows, .. }));
        assert_eq!((who(None, None, None, || None), who(Some(Vec::new()), None, eset, || Some("Made Up".into()))), (Who::None, Who::Maybe("Made Up".into())));
        assert_eq!((who(Some(vec![guard("Made Up", false)]), None, None, || Some("Other".into())), who(Some(vec![guard("Made Up", false)]), win, None, || None)), (Who::Off("Made Up".into()), Who::Off("Made Up".into())));
    }

    #[test]
    fn file_by_file() {
        let folder = std::env::temp_dir().join(format!("speed-files-test-shown-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("in/deep")).unwrap();
        for (name, text) in [("a.txt", "good"), ("in/b.txt", "BAD"), ("in/deep/c.txt", "who knows"), ("empty", "")] {
            std::fs::write(folder.join(name), text).unwrap();
        }
        let is_bad = |bytes: &[u8], _: &[u16]| if bytes == b"who knows" { None } else { Some(bytes == b"BAD") };
        let go = |at: &std::path::Path, stop| {
            let mut all = Vec::new();
            let whole = show_all(&at.as_os_str().encode_wide().collect::<Vec<_>>(), &is_bad, &AtomicBool::new(stop), |p, one| all.push((p.file_name().unwrap().to_string_lossy().into_owned(), one)));
            all.sort_by(|a, b| a.0.cmp(&b.0));
            (whole, all)
        };
        let (all, one, gone, stopped) = (go(&folder, false), go(&folder.join("in/b.txt"), false), go(&folder.join("no"), false), go(&folder, true));
        let big = show(&folder.join("a.txt"), BIG + 1, 0, &is_bad);
        let online = show(&folder.join("a.txt"), 4, 0x40_0000, &is_bad);
        std::fs::remove_dir_all(&folder).unwrap();
        let s = |name: &str, one| (name.to_string(), one);
        assert_eq!(all, (true, vec![s("a.txt", One::Fine), s("b.txt", One::Bad), s("c.txt", One::Left), s("empty", One::Fine)]));
        assert_eq!((one, gone, stopped.0), ((true, vec![s("b.txt", One::Bad)]), (true, vec![s("no", One::Left)]), false));
        assert_eq!((big, online), (One::Left, One::Left));
    }

    /// With a made-up checker, because the real one is not on every PC and should never see a real virus for a test.
    #[test]
    fn asking_a_checker() {
        let folder = std::env::temp_dir().join(format!("speed-files-test-virus-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let made = |name: &str, text: &str| { let at = folder.join(name); std::fs::write(&at, text).unwrap(); at };
        let clean = made("clean.cmd", "@echo off\r\necho Scanning %5 found no threats.\r\nexit /b 0\r\n");
        let bad = made("bad.cmd", "@echo off\r\necho Threat                  : Made:Up/One\r\necho     file                : %~5\r\nexit /b 2\r\n");
        let slow = made("slow.cmd", "@echo off\r\nping -n 20 127.0.0.1 >nul\r\n");
        let what = wide(folder.join("a b.txt").to_str().unwrap());
        let go = AtomicBool::new(false);
        let said = (ask(&clean, How::Windows, &what, &go), ask(&bad, How::Windows, &what, &go), ask(&folder.join("none.exe"), How::Windows, &what, &go));
        let since = Instant::now();
        let stopped = ask(&slow, How::Windows, &what, &AtomicBool::new(true));
        let _ = std::fs::remove_dir_all(&folder);
        assert_eq!(said, (Some(Said::Clean), Some(Said::Found(vec![Threat { name: "Made:Up/One".into(), files: vec![String::from_utf16_lossy(&what)] }])), Some(Said::Failed(String::new()))));
        assert!(stopped.is_none() && since.elapsed() < Duration::from_secs(5));
    }
}
