//! "Where is this from?" for one file or folder. Windows writes down the website of a download, a document knows who wrote
//! it, a program who signed it, and the lists of pull-out drives know what is on those. What Speed Files copies or moves
//! itself, it notes here: only places, names and dates, next to the list of the drives, and only while it may remember.

use crate::details::at;
use crate::elsewhere::is_phone;
use crate::page::drive_name;
use crate::talk::Part;
use crate::{kept, say};
use speed_base::index::{FOLDER, ONLINE, TOP};
use speed_base::shelf::Shelf;
use speed_base::windows::{Drive, DriveKind, now, number_of};
use speed_base::{names, pdf};
use speed_change::{Path, is_in, name_of, parent};
use speed_window::{Bell, Seal, facts_of, seal_of, wide};
use std::collections::HashMap;
use std::ffi::OsString;
use std::fs;
use std::io::Read;
use std::os::windows::{ffi::OsStringExt, fs::MetadataExt};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

const FILE: &str = "Speed Files origins.txt";
/// The first line. The number goes up when the lines below it change.
const HEAD: &str = "Speed Files origins 1";
/// So many are kept, and so many of what is done at once. The oldest are forgotten first.
const MOST: usize = 6000;
const MOST_AT_ONCE: usize = 1000;
/// So many files of a folder are asked where they are from.
const ASKED: usize = 500;
/// Dates on a stick are only good to two seconds, in tenths of a microsecond.
const CLOSE: u64 = 20_000_000;
const MINUTE: u64 = 600_000_000;
/// A PDF bigger than this is not read for the name of who wrote it.
const BIG: u64 = 64_000_000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum How {
    Copied,
    Moved,
    Unpacked,
    Fetched,
}

const HOW: [(How, &str); 4] = [(How::Copied, "copied"), (How::Moved, "moved"), (How::Unpacked, "unpacked"), (How::Fetched, "fetched")];

/// Something that came from one place to another.
#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    time: u64,
    how: How,
    /// The number its drive gave it, or 0, and which drive that is.
    number: u64,
    home: u32,
    /// What the drive or phone is called that it came from, if that can go away.
    via: String,
    from: Path,
    to: Path,
}

#[derive(Debug, Default, PartialEq)]
struct Book {
    /// What the drives that can be pulled out are called.
    drives: Vec<(u32, String)>,
    notes: Vec<Note>,
}

impl Book {
    fn pack(&self) -> Vec<u16> {
        let mut text = wide(HEAD);
        let clean = |name: &str| name.replace(|c: char| c.is_control(), " ");
        for (serial, name) in &self.drives {
            text.extend(wide(&format!("\r\ndrive\t{serial:x}\t{}", clean(name))));
        }
        for n in &self.notes[self.notes.len().saturating_sub(MOST)..] {
            let how = HOW.iter().find(|h| h.0 == n.how).map_or("", |h| h.1);
            text.extend(wide(&format!("\r\n{how}\t{}\t{:x}\t{:x}\t{}\t", n.time, n.number, n.home, clean(&n.via))));
            text.extend(&n.from);
            text.push(9); // no name can have this in it
            text.extend(&n.to);
        }
        text
    }

    /// Lines that are not whole are left out.
    fn unpack(text: &[u16]) -> Option<Book> {
        let mut lines = text.split(|&c| c == 10).map(|l| l.strip_suffix(&[13]).unwrap_or(l));
        if lines.next()? != wide(HEAD) {
            return None;
        }
        let mut book = Book::default();
        for line in lines {
            let words: Vec<&[u16]> = line.split(|&c| c == 9).collect();
            let said = |n: usize| String::from_utf16_lossy(words[n]);
            match words.len() {
                3 if said(0) == "drive" => book.drives.extend(u32::from_str_radix(&said(1), 16).ok().map(|s| (s, said(2)))),
                7 => {
                    let how = HOW.iter().find(|h| h.1 == said(0)).map(|h| h.0);
                    let (time, number, home) = (said(1).parse().ok(), u64::from_str_radix(&said(2), 16).ok(), u32::from_str_radix(&said(3), 16).ok());
                    if let (Some(how), Some(time), Some(number), Some(home)) = (how, time, number, home) && !words[5].is_empty() && !words[6].is_empty() {
                        book.notes.push(Note { time, how, number, home, via: said(4), from: words[5].to_vec(), to: words[6].to_vec() });
                    }
                }
                _ => {}
            }
        }
        Some(book)
    }

    fn load() -> Book {
        let text = kept::read(FILE).map(|bytes| bytes.as_chunks::<2>().0.iter().map(|&c| u16::from_le_bytes(c)).collect::<Vec<u16>>());
        text.and_then(|t| Book::unpack(t.strip_prefix(&[0xFEFF])?)).unwrap_or_default()
    }

    fn save(&self) {
        kept::write(FILE, &std::iter::once(0xFEFF).chain(self.pack()).flat_map(u16::to_le_bytes).collect::<Vec<u8>>());
    }

    /// Learns what the drives are called that can be pulled out. Says whether anything was new.
    fn meet(&mut self, drives: &[Drive]) -> bool {
        let mut any = false;
        for d in drives.iter().filter(|d| d.can_leave && d.serial != 0) {
            let name = drive_name(d);
            match self.drives.iter_mut().find(|k| k.0 == d.serial) {
                Some(known) if known.1 == name => continue,
                Some(known) => known.1 = name,
                None => self.drives.push((d.serial, name)),
            }
            any = true;
        }
        any
    }

    /// How something came to where it is, the last step first. `home` tells which drive a place is on, and `about` the
    /// number of a thing and when it appeared there.
    fn trail(&self, path: &[u16], home: u32, about: &dyn Fn(&[u16]) -> (u64, u64)) -> Vec<&Note> {
        let same = |a: &[u16], b: &[u16]| a.len() == b.len() && is_in(a, b);
        let made = about(path).1;
        let mut trail: Vec<&Note> = Vec::new();
        // It may have come by itself, or with a folder that it is in.
        for (deep, way) in std::iter::successors(Some(path), |p| parent(p)).enumerate() {
            let (number, born) = if deep == 0 { about(path) } else { about(way) };
            trail.extend(self.notes.iter().filter(|n| {
                n.home == home
                    && (n.number != 0 && n.number == number || same(&n.to, way) && born <= n.time + CLOSE)
                    // It is there again where it was before.
                    && !(n.how == How::Moved && same(&n.from, way))
                    // What was made in the folder later did not come with it.
                    && (deep == 0 || made <= n.time + CLOSE)
            }));
        }
        trail.sort_by_key(|n| std::cmp::Reverse(n.time));
        // And how it came to where it was before that.
        while let Some(last) = trail.last().filter(|_| trail.len() < 6) {
            let before = self.notes.iter().filter(|n| n.time < last.time && is_in(&last.from, &n.to)).max_by_key(|n| n.time);
            let Some(before) = before else { break };
            trail.push(before);
        }
        trail
    }
}

/// Something that we brought to where it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Came {
    pub to: Path,
    pub how: How,
    pub from: Path,
    pub time: u64,
}

/// What we brought into this folder on the drive `home`, the oldest first.
pub fn came_into(folder: &[u16], home: u32) -> Vec<Came> {
    Book::load().notes.into_iter().filter(|n| n.home == home && n.to.len() > folder.len() && is_in(&n.to, folder)).map(|n| Came { to: n.to, how: n.how, from: n.from, time: n.time }).collect()
}

/// The website a download is from. It opens the file for that, but reads nothing of what is in it.
pub fn website(path: &[u16]) -> Option<String> {
    Web::of(path)?.site()
}

/// Only one of us writes at a time.
static WRITING: Mutex<()> = Mutex::new(());

/// Writes down what comes from where, in the background.
#[derive(Clone, Default)]
pub struct Origins(Arc<(AtomicBool, Mutex<Option<JoinHandle<()>>>)>);

impl Origins {
    pub fn new(on: bool) -> Origins {
        let origins = Origins::default();
        origins.0.0.store(on, Relaxed);
        origins
    }

    /// Starts to note, or forgets everything. Turning it on also forgets, like the diary does.
    pub fn turn(&self, on: bool) {
        self.put_away();
        self.0.0.store(on, Relaxed);
        let _one = WRITING.lock().unwrap();
        Book::default().save();
    }

    /// These came from one place to another just now.
    pub fn note(&self, how: How, came: Vec<(Path, Path)>, via: Option<String>, drives: Vec<Drive>) {
        if came.is_empty() || !self.0.0.load(Relaxed) {
            return;
        }
        let time = now();
        let mut last = self.0.1.lock().unwrap();
        let before = last.take();
        *last = Some(std::thread::spawn(move || {
            let _ = before.map(JoinHandle::join); // one after the other
            let on = |path: &[u16]| drives.iter().find(|d| matches!(path, [letter, 58, ..] if *letter == d.letter as u16));
            let notes: Vec<Note> = came.into_iter().take(MOST_AT_ONCE).map(|(from, to)| {
                let via = via.clone().unwrap_or_else(|| on(&from).filter(|d| goes(d)).map_or(String::new(), drive_name));
                Note { time, how, number: number_of(&to), home: on(&to).map_or(0, |d| d.serial), via, from, to }
            }).collect();
            let _one = WRITING.lock().unwrap();
            let mut book = Book::load();
            book.meet(&drives);
            book.notes.extend(notes);
            book.save();
        }));
    }

    /// Waits until all is written, and learns the names of the drives. For when the app closes.
    pub fn close(&self, drives: &[Drive]) {
        self.put_away();
        if self.0.0.load(Relaxed) && drives.iter().any(|d| d.can_leave) {
            let _one = WRITING.lock().unwrap();
            let mut book = Book::load();
            if book.meet(drives) {
                book.save();
            }
        }
    }

    fn put_away(&self) {
        let last = self.0.1.lock().unwrap().take();
        if let Some(last) = last {
            let _ = last.join();
        }
    }
}

fn goes(d: &Drive) -> bool {
    d.can_leave || matches!(d.kind, DriveKind::Network | DriveKind::Removable)
}

/// What Windows or the browser wrote down about a download.
#[derive(Debug, Default, PartialEq)]
struct Web {
    /// The file itself, and the page it was on.
    file: Option<String>,
    page: Option<String>,
    /// It was in this zip, and that came from the internet.
    zip: Option<String>,
}

impl Web {
    /// None if it did not come from the internet, or if nobody said so.
    fn unpack(text: &str) -> Option<Web> {
        let said = |name: &str| text.lines().find_map(|l| l.trim().strip_prefix(name)?.strip_prefix('=')).map(|v| v.trim().to_string()).filter(|v| !v.is_empty());
        if !matches!(said("ZoneId")?.as_str(), "3" | "4") {
            return None;
        }
        let page = said("ReferrerUrl");
        let zip = page.clone().filter(|p| matches!(p.as_bytes(), [_, b':', b'\\', ..]) || p.starts_with(r"\\"));
        let real = |a: &String| host(a).is_some();
        Some(Web { file: said("HostUrl").filter(real), page: page.filter(real), zip })
    }

    fn of(path: &[u16]) -> Option<Web> {
        let mut bytes = Vec::new();
        fs::File::open(real(&[path, &wide(":Zone.Identifier")].concat())).ok()?.take(20_000).read_to_end(&mut bytes).ok()?;
        Web::unpack(&String::from_utf8_lossy(&bytes))
    }

    /// The website people know. Files often lie on another one that only sends them.
    fn site(&self) -> Option<String> {
        self.page.as_deref().or(self.file.as_deref()).and_then(host)
    }
}

/// "github.com" of "https://www.github.com/some/thing"
fn host(address: &str) -> Option<String> {
    let rest = address.strip_prefix("https://").or_else(|| address.strip_prefix("http://")).or_else(|| address.strip_prefix("ftp://"))?;
    let host = rest.split(['/', '?', '#', '\\']).next()?.rsplit('@').next()?;
    let host = host.split(':').next()?.to_lowercase();
    let host = host.strip_prefix("www.").unwrap_or(&host);
    (host.contains('.') && !host.chars().any(|c| c.is_whitespace() || c.is_control())).then(|| host.to_string())
}

fn real(path: &[u16]) -> PathBuf {
    PathBuf::from(OsString::from_wide(path))
}

/// A file as it is looked for on the lists of the pull-out drives.
struct Known {
    name: String,
    size: u64,
    time: u64,
}

/// A drive that was here, and what of it is there too.
#[derive(Debug, PartialEq)]
struct There {
    serial: u32,
    /// Its letter, in case nobody knows its name.
    place: String,
    /// When its list was written.
    time: u64,
    count: usize,
    first: Path,
}

/// Looks for these files on a list.
fn there(serial: u32, list: &[u8], files: &[Known]) -> Option<There> {
    let kept = speed_base::kept::unpack(list)?;
    let mut by_size: HashMap<u64, Vec<usize>> = HashMap::new();
    files.iter().enumerate().filter(|f| f.1.size > 0).for_each(|(n, f)| by_size.entry(f.size).or_default().push(n));
    let (mut found, mut first) = (vec![false; files.len()], None);
    for (id, e) in kept.index.entries().iter().enumerate().skip(1).filter(|e| !e.1.is(FOLDER)) {
        for &n in by_size.get(&e.size).into_iter().flatten() {
            if !found[n] && files[n].time.abs_diff(e.time) <= CLOSE && names::text(kept.index.name(id as u32)).to_lowercase() == files[n].name {
                found[n] = true;
                first.get_or_insert(id as u32);
            }
        }
    }
    Some(There { serial, place: kept.places.first()?.0.clone(), time: kept.time, count: found.iter().filter(|f| **f).count(), first: crate::page::path(&kept.index, first?) })
}

/// The answer, ready to be shown.
#[derive(Clone, Default)]
pub struct Report {
    pub parts: Vec<Part>,
    /// The address of the page or the file, if it was a download.
    pub address: Option<String>,
}

pub struct Origin {
    pub path: Path,
    found: Arc<Mutex<Option<Report>>>,
}

impl Origin {
    pub fn start(path: Path, shelf: Arc<Shelf>, origins: Origins, bell: Bell) -> Origin {
        let origin = Origin { path, found: Arc::default() };
        let (path, found) = (origin.path.clone(), origin.found.clone());
        std::thread::spawn(move || {
            origins.close(&shelf.drives());
            let report = look_up(&path, &shelf);
            *found.lock().unwrap() = Some(report);
            bell.ring();
        });
        origin
    }

    pub fn found(&self) -> Option<Report> {
        self.found.lock().unwrap().clone()
    }
}

/// "KINGSTON, which was E: then"
fn called(name: &str) -> String {
    match name.split_once(": ") {
        Some((letter, own)) if letter.len() == 1 => format!("{own} ({letter}:)"),
        _ => name.to_string(),
    }
}

fn plain(path: &[u16]) -> String {
    String::from_utf16_lossy(path)
}

/// One step on its way here, as a sentence. `then` is where it was right after that.
fn step(n: &Note, then: &[u16]) -> String {
    let place = if is_phone(&n.from) || n.how == How::Unpacked { plain(&n.from) } else { plain(parent(&n.from).unwrap_or(&n.from)) };
    let via = if n.via.is_empty() { String::new() } else { format!(", on {}", called(&n.via)) };
    let was = if name_of(&n.from) != name_of(&n.to) && n.how != How::Unpacked && n.how != How::Fetched { format!(" Its name there was {}.", plain(name_of(&n.from))) } else { String::new() };
    // It was in the folder that was copied.
    let with = if is_in(then, &n.to) && then.len() > n.to.len() { format!(" with the folder {}", plain(name_of(&n.to))) } else { String::new() };
    match n.how {
        How::Copied => format!("{}: copied{with} from {place}{via}.{was}", at(n.time)),
        How::Moved => format!("{}: moved here{with} from {place}{via}.{was}", at(n.time)),
        How::Unpacked => format!("{}: taken out of {place}{via}.", at(n.time)),
        How::Fetched if n.via.is_empty() => format!("{}: copied from a phone.", at(n.time)),
        How::Fetched => format!("{}: copied from the phone {}.", at(n.time), n.via),
    }
}

/// Takes a moment, so it is done in the background.
fn look_up(path: &Path, shelf: &Shelf) -> Report {
    let Ok(about) = fs::symlink_metadata(real(path)) else {
        return Report { parts: vec![Part::Words("It is not there any more, or Windows does not let you look.".into())], address: None };
    };
    const ONLINE_ONLY: u32 = 0x1000 | 0x4_0000 | 0x40_0000;
    let (folder, here) = (about.is_dir(), about.file_attributes() & ONLINE_ONLY == 0);
    let (made, changed) = (about.creation_time(), about.last_write_time());
    let book = Book::load();
    let home = shelf.drives().iter().find(|d| path.first() == Some(&(d.letter as u16)) && path.get(1) == Some(&58)).map_or(0, |d| d.serial);
    let trail = book.trail(path, home, &|p| (number_of(p), fs::symlink_metadata(real(p)).map_or(u64::MAX, |m| m.creation_time())));

    // The files to ask, which for a folder are those in it.
    let (mut asked, mut some): (Vec<Known>, Vec<Path>) = (Vec::new(), Vec::new());
    let mut more = false;
    if folder {
        let index = shelf.index.read().unwrap();
        let mut line: Vec<u32> = index.lookup(path).filter(|&id| id != TOP).into_iter().collect();
        let mut n = 0;
        while n < line.len() && !more {
            for id in index.inside(line[n]) {
                let e = index.get(id);
                if e.is(FOLDER) {
                    line.push(id);
                } else if some.len() < ASKED {
                    asked.push(Known { name: names::text(index.name(id)).to_lowercase(), size: e.size, time: e.time });
                    if !e.is(ONLINE) {
                        some.push(crate::page::path(&index, id));
                    }
                } else {
                    more = true;
                }
            }
            n += 1;
        }
    } else {
        asked.push(Known { name: plain(name_of(path)).to_lowercase(), size: about.file_size(), time: changed });
    }
    let sticks: Vec<There> = kept::all_sticks().into_iter().filter(|s| s.0 != home).filter_map(|(serial, list)| there(serial, &list, &asked)).collect();

    let mut found = Found { path: path.clone(), folder, asked: asked.len(), more, made, changed, trail: trail.into_iter().cloned().collect(), sticks, names: book.drives, ..Found::default() };
    if folder {
        for web in some.iter().filter_map(|p| Web::of(p)) {
            let site = web.site().unwrap_or_default();
            match found.sites.iter_mut().find(|s| s.0 == site) {
                Some(known) => known.1 += 1,
                None => found.sites.push((site, 1)),
            }
        }
        found.sites.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        found.who.extend(facts_of(path, false).owner.map(|o| ("Account here", o)));
    } else {
        found.web = Web::of(path);
        found.who = who(path, here, about.file_size());
    }
    found.report()
}

/// Whose names are on a file.
fn who(path: &[u16], here: bool, size: u64) -> Vec<(&'static str, String)> {
    let mut who: Vec<(&'static str, String)> = Vec::new();
    let mut facts = facts_of(path, here);
    let end = plain(name_of(path)).rsplit_once('.').map_or(String::new(), |e| e.1.to_lowercase());
    if here && end == "pdf" && size <= BIG && let Some(pdf) = fs::read(real(path)).ok().and_then(|data| pdf::made(&data)) {
        facts.author = pdf.author.or(facts.author);
        facts.app = pdf.app.or(pdf.maker).or(facts.app);
    }
    let maker = facts.maker.filter(|m| !facts.camera.as_ref().is_some_and(|c| c.to_lowercase().starts_with(&m.to_lowercase())));
    let camera = facts.camera.map(|c| maker.map_or(c.clone(), |m| format!("{m} {c}")));
    who.extend([("Written by", facts.author), ("Last saved by", facts.saved_by), ("Company", facts.company), ("Made with", facts.app), ("Camera", camera)].into_iter().filter_map(|(what, name)| Some((what, name?))));
    if here && signs(path) {
        who.push(("Signed by", seal_words(seal_of(path), facts.owner.as_deref())));
    }
    who.extend(facts.owner.map(|o| ("Account here", o)));
    who
}

/// Whether such a file can be signed by whoever made it.
pub fn signs(path: &[u16]) -> bool {
    let end = plain(name_of(path)).rsplit_once('.').map_or(String::new(), |e| e.1.to_lowercase());
    ["exe", "dll", "msi", "msix", "appx", "sys", "scr", "cab", "ps1", "ocx"].contains(&&*end)
}

pub fn seal_words(seal: Seal, owner: Option<&str>) -> String {
    match seal {
        Seal::Good(name) => name,
        Seal::Doubtful(name) => format!("{name}, but Windows does not trust that signature"),
        Seal::Broken => "Somebody, but it was changed after that. Do not open it.".into(),
        Seal::None if owner == Some("TrustedInstaller") => "Nobody by name, but it belongs to Windows".into(),
        Seal::None => "Nobody".into(),
    }
}

/// All that is known, before it is put into words.
#[derive(Default)]
struct Found {
    folder: bool,
    /// How many files were asked, and whether there are more.
    asked: usize,
    more: bool,
    made: u64,
    changed: u64,
    path: Path,
    trail: Vec<Note>,
    web: Option<Web>,
    /// For a folder: websites, and how many files came from each. Without a name if nobody wrote it down.
    sites: Vec<(String, usize)>,
    sticks: Vec<There>,
    names: Vec<(u32, String)>,
    who: Vec<(&'static str, String)>,
}

impl Found {
    fn report(self) -> Report {
        let mut parts = Vec::new();
        let mut address = None;
        let stick = |t: &There| called(self.names.iter().find(|n| n.0 == t.serial).map_or(&format!("the drive that was {}", t.place), |n| &n.1));
        if let Some(web) = &self.web {
            parts.push(Part::Head(web.site().map_or("From the internet".into(), |site| format!("From {site}"))));
            match (&web.zip, web.site()) {
                (Some(zip), _) => parts.push(Part::Words(format!("It was in {zip}, and that came from the internet."))),
                (_, Some(_)) => parts.push(Part::Words(format!("It was downloaded, and is here since {}.", at(self.made)))),
                _ => parts.push(Part::Words(format!("It is here since {}. Which website it was is not written down. So it is with a private window, and with most mail and chat apps.", at(self.made)))),
            }
            address = web.page.clone().or(web.file.clone());
            // What comes after the question mark is often long and never means anything to a person.
            let short = |a: &String| say::cut(a.split('?').next().unwrap_or(a), 120);
            parts.extend(web.page.as_ref().map(|a| Part::Fact("The page", short(a))));
            parts.extend(web.file.as_ref().filter(|a| web.page.as_ref() != Some(a)).map(|a| Part::Fact("The file", short(a))));
        }
        if !self.trail.is_empty() {
            let first = &self.trail[0];
            parts.push(Part::Head(match (first.how, first.via.is_empty()) {
                (How::Fetched, _) => "From a phone".into(),
                (_, false) => format!("From {}", called(&first.via)),
                (How::Unpacked, _) => format!("From {}", plain(name_of(&first.from))),
                _ if self.web.is_some() => "Then on this PC".into(),
                _ => "From another place on this PC".into(),
            }));
            parts.extend(self.trail.iter().enumerate().map(|(i, n)| Part::Words(step(n, if i == 0 { &self.path } else { &self.trail[i - 1].from }))));
        }
        if !self.sites.is_empty() {
            let all: usize = self.sites.iter().map(|s| s.1).sum();
            parts.push(Part::Head(format!("{} in it came from the internet", say::many(all, "file"))));
            const SHOWN: usize = 8;
            for (site, n) in self.sites.iter().take(SHOWN) {
                parts.push(Part::Thing { name: if site.is_empty() { "A website that is not written down".into() } else { site.clone() }, note: String::new(), amount: say::many(*n, "file"), bar: None });
            }
            if self.sites.len() > SHOWN {
                parts.push(Part::Soft(format!("And {} more.", say::many(self.sites.len() - SHOWN, "website"))));
            }
        }
        for t in &self.sticks {
            parts.push(Part::Head(format!("Also on {}", stick(t))));
            let seen = at(t.time);
            parts.push(Part::Words(match self.folder {
                true => format!("{} of the {} in it {} on that drive too, by name, size and date. The list of it is from {seen}.", say::count(t.count), if self.more { format!("first {} files", say::count(self.asked)) } else { say::many(self.asked, "file") }, if t.count == 1 { "is" } else { "are" }),
                false => format!("The same file, by name, size and date, is there as {}. The list of that drive is from {seen}.", plain(&t.first)),
            }));
        }
        let known = self.web.is_some() || !self.trail.is_empty();
        if !self.folder && !known {
            // Copying gives a file a new date of birth, but leaves the day of its last change as it was.
            if self.made > self.changed.saturating_add(MINUTE) && self.changed > 0 {
                if parts.is_empty() {
                    parts.push(Part::Head("It was not made here".into()));
                }
                parts.push(Part::Words(format!("It was last changed {}, but is only here since {}. So it was copied, unpacked or downloaded, and not written here.", at(self.changed), at(self.made))));
            } else if parts.is_empty() {
                parts.push(Part::Head("Nothing is written down".into()));
                parts.push(Part::Words(format!("It was probably made here. It is here since {}.", at(self.made))));
            }
        } else if parts.is_empty() {
            parts.push(Part::Head("Nothing is written down".into()));
            parts.push(Part::Words(format!("This folder is here since {}.", at(self.made))));
        }
        if !self.who.is_empty() {
            parts.push(Part::Head("Whose names are on it".into()));
            parts.extend(self.who.iter().map(|(what, name)| Part::Fact(what, say::cut(name, 90))));
        }
        parts.push(Part::Soft("Windows keeps no list of who had a file before, or which drive another app copied it from. Speed Files notes it for what it copies itself, and knows the drives it has seen.".into()));
        Report { parts, address }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(time: u64, how: How, number: u64, via: &str, from: &str, to: &str) -> Note {
        Note { time, how, number, home: 7, via: via.into(), from: wide(from), to: wide(to) }
    }

    fn words(parts: &[Part]) -> String {
        parts.iter().map(|p| match p {
            Part::Secret { .. } | Part::Typing { .. } => unreachable!(),
            Part::Choice { .. } | Part::Squares { .. } => String::new(),
            Part::Head(t) | Part::Words(t) | Part::Soft(t) => t.clone(),
            Part::Fact(a, b) => format!("{a}: {b}"),
            Part::Thing { name, amount, .. } => format!("{name} = {amount}"),
            Part::Bar(_) => String::new(),
        }).collect::<Vec<_>>().join("\n")
    }

    #[test]
    fn what_is_written_down() {
        let book = Book { drives: vec![(0xABCD1234, "E: මගේ 😀".into())], notes: vec![note(5, How::Copied, 77, "E: STICK", r"E:\a", r"C:\මගේ\a"), note(6, How::Unpacked, 0, "", r"C:\x.zip", r"C:\x")] };
        assert_eq!(Book::unpack(&book.pack()), Some(book));
        // Half a line, a word nobody knows, and something that is no list of ours.
        assert_eq!(Book::unpack(&wide(&format!("{HEAD}\r\ncopied\t5\t1\t7\t\tC:\\a\r\nthrown\t5\t1\t7\t\tC:\\a\tC:\\b\r\ncopied\tx\t1\t7\t\tC:\\a\tC:\\b"))), Some(Book::default()));
        assert_eq!(Book::unpack(&wide("something else")), None);
    }

    #[test]
    fn the_way_here() {
        let s = 10_000_000;
        let book = Book { drives: Vec::new(), notes: vec![
            note(100 * s, How::Copied, 1, "E: STICK", r"E:\Trip", r"C:\Pictures\Trip"),
            note(200 * s, How::Copied, 2, "", r"C:\Pictures\Trip\sea.jpg", r"C:\Work\sea.jpg"),
            note(300 * s, How::Moved, 2, "", r"C:\Work\sea.jpg", r"C:\Old\sea.jpg"),
        ] };
        let of = |path: &str, home: u32, number: u64, made: u64| {
            let path = wide(path);
            let about = |p: &[u16]| if p == path { (number, made * s) } else if p == wide(r"C:\Pictures\Trip") { (1, 100 * s) } else { (0, 0) };
            book.trail(&path, home, &about).iter().map(|n| n.time / s).collect::<Vec<_>>()
        };
        // It has another name now, but its number tells, and then how it came to where it was before.
        assert_eq!(of(r"C:\Old\blue sea.jpg", 7, 2, 200), [300, 200, 100]);
        // With the folder it is in, and something that was made in there later.
        assert_eq!((of(r"C:\Pictures\Trip\sun.jpg", 7, 9, 100), of(r"C:\Pictures\Trip\new.txt", 7, 10, 150)), (vec![100], vec![]));
        // Another file under an old name, the same place on another drive, and something that was moved back.
        assert_eq!((of(r"C:\Old\sea.jpg", 7, 5, 400), of(r"C:\Old\sea.jpg", 8, 2, 200)), (vec![], vec![]));
        assert_eq!(of(r"C:\Work\sea.jpg", 7, 2, 200), [200, 100]);
    }

    #[test]
    fn what_browsers_write() {
        let web = Web::unpack("[ZoneTransfer]\r\nZoneId=3\r\nReferrerUrl=https://www.example.org/photos?id=5\r\nHostUrl=https://files.example-cdn.net:443/a/b.jpg?token=secret\r\n").unwrap();
        assert_eq!(web.site().as_deref(), Some("example.org"));
        let zip = Web::unpack("[ZoneTransfer]\nZoneId=3\nReferrerUrl=C:\\Users\\Me\\Downloads\\trip.zip").unwrap();
        assert_eq!((zip.zip.as_deref(), zip.site()), (Some(r"C:\Users\Me\Downloads\trip.zip"), None));
        assert_eq!(Web::unpack("[ZoneTransfer]\nZoneId=3\nHostUrl=about:internet"), Some(Web::default()));
        assert_eq!((Web::unpack("[ZoneTransfer]\nZoneId=0"), Web::unpack("")), (None, None));
        assert_eq!((host("https://me:pw@Some.Where:81/x"), host("blob:https://a.b/c"), host("https://nowhere")), (Some("some.where".into()), None, None));
    }

    #[test]
    fn what_is_told() {
        let day = 134_000_000_000_000_000;
        let web = Web { page: Some("https://example.org/photos?id=5".into()), file: Some("https://cdn.net/b.jpg?token=secret".into()), zip: None };
        let there = There { serial: 5, place: "E:".into(), time: day, count: 1, first: wide(r"E:\b.jpg") };
        let one = Found { made: day, changed: day, web: Some(web), sticks: vec![there], names: vec![(5, "E: STICK".into())], who: vec![("Written by", "Somebody".into())], ..Found::default() }.report();
        let said = words(&one.parts);
        assert!(said.starts_with("From example.org\n") && said.contains("The file: https://cdn.net/b.jpg\n") && said.contains("Also on STICK (E:)") && said.contains("Written by: Somebody") && !said.contains("secret"), "{said}");
        assert_eq!(one.address.as_deref(), Some("https://example.org/photos?id=5"));
        // Older than its stay here, and really from here.
        let old = words(&Found { made: day, changed: day - 10 * MINUTE, ..Found::default() }.report().parts);
        let own = words(&Found { made: day, changed: day + 10 * MINUTE, ..Found::default() }.report().parts);
        assert!(old.starts_with("It was not made here") && own.starts_with("Nothing is written down\nIt was probably made here."), "{old}\n{own}");
        let stick = words(&Found { trail: vec![note(day, How::Copied, 1, "E: STICK", r"E:\Trip\old.jpg", r"C:\new.jpg")], ..Found::default() }.report().parts);
        assert!(stick.starts_with("From STICK (E:)\n") && stick.contains(r"copied from E:\Trip, on STICK (E:). Its name there was old.jpg."), "{stick}");
        let inside = words(&Found { path: wide(r"C:\Trip\day 1\a.jpg"), trail: vec![note(day, How::Moved, 1, "", r"D:\In\Trip", r"C:\Trip"), note(day - 9, How::Copied, 1, "", r"E:\Trip", r"D:\In\Trip")], ..Found::default() }.report().parts);
        assert!(inside.contains(r"moved here with the folder Trip from D:\In.") && inside.contains("copied from E:."), "{inside}");
        let folder = words(&Found { folder: true, asked: 9, sites: vec![("a.com".into(), 3), (String::new(), 1)], ..Found::default() }.report().parts);
        assert!(folder.starts_with("4 files in it came from the internet\na.com = 3 files\nA website that is not written down = 1 file"), "{folder}");
    }

    /// The real thing, with made-up files in a folder of our own.
    #[test]
    fn a_file_that_says_it_itself() {
        let at = std::env::temp_dir().join(format!("speed-files-test-origin-{}.txt", std::process::id()));
        fs::write(&at, "made up").unwrap();
        let path = wide(at.to_str().unwrap());
        assert_eq!(Web::of(&path), None);
        let noted = fs::write(format!("{}:Zone.Identifier", at.display()), "[ZoneTransfer]\r\nZoneId=3\r\nHostUrl=https://example.org/a.txt\r\n");
        let web = Web::of(&path);
        fs::remove_file(&at).unwrap();
        if noted.is_ok() {
            assert_eq!(web.unwrap().site().as_deref(), Some("example.org"));
        }
    }

    #[test]
    fn on_a_stick() {
        use speed_base::index::{Index, Listing};
        let mut index = Index::new(&["E:"]);
        let drive = index.inside(TOP).start;
        let mut list = Listing::default();
        list.push(&wide("Sea.JPG"), 5000, 1000 * CLOSE, 0);
        list.push(&wide("other.jpg"), 5000, 1000 * CLOSE, 0);
        index.add(drive, &list);
        let list = speed_base::kept::pack(&index, &[("E:".into(), 5)], &[], 42);
        let known = |name: &str, size, time| Known { name: name.into(), size, time };
        let got = there(5, &list, &[known("sea.jpg", 5000, 1000 * CLOSE + CLOSE), known("sea.jpg", 5001, 1000 * CLOSE), known("third.jpg", 5000, 1000 * CLOSE)]);
        assert_eq!(got, Some(There { serial: 5, place: "E:".into(), time: 42, count: 1, first: wide(r"E:\Sea.JPG") }));
        assert_eq!(there(5, &list, &[known("sea.jpg", 5000, 0)]), None);
        assert_eq!(there(5, b"rubbish", &[]), None);
    }
}
