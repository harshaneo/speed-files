//! Plain English for what should happen by itself: "copy photos from Downloads to Pictures every day at 18:00".
//!
//! There is nothing clever in here and nobody else is asked: it looks for the words people use for this, forgives slips
//! of the finger, and says which words it does not know. What it understood is always said back in the same plain
//! English, by `Auto::say`, and that is also how it is kept. So `hear` has to understand everything that `say` says.

use crate::kinds::{Kind, ending, kind};
use speed_change::{Path, name_of};
use speed_window::wide;
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verb {
    Move,
    Copy,
    /// Into the recycle bin. Nothing is ever deleted for good without a person.
    Bin,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    /// As soon as there is something.
    Comes,
    /// Every so many minutes.
    Every(u32),
    /// At this time on these days. The lowest bit is Monday.
    At { days: u8, hour: u8, minute: u8 },
}

/// Which files. Nothing in it means all of them, and one that fits any of these is one of them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pick {
    /// One bit for each of `KINDS`.
    pub kinds: u16,
    /// Endings in small letters, without the dot.
    pub ends: Vec<String>,
    /// Words in the name in small letters, and whether it has to start with them.
    pub names: Vec<(String, bool)>,
}

/// Something that happens by itself.
#[derive(Clone, Debug, PartialEq)]
pub struct Auto {
    pub verb: Verb,
    pub which: Pick,
    pub not: Pick,
    /// Bytes.
    pub over: Option<u64>,
    pub under: Option<u64>,
    /// Days.
    pub older: Option<u32>,
    pub newer: Option<u32>,
    /// Only files. Without this, and with nothing else said about which ones, folders go too.
    pub files: bool,
    /// Also what is in the folders in it.
    pub deep: bool,
    pub from: Path,
    /// Empty for the recycle bin.
    pub into: Path,
    pub when: When,
}

pub const ALL_DAYS: u8 = 0b111_1111;
const WORK: u8 = 0b001_1111;
const WEEKEND: u8 = 0b110_0000;
const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

/// The kinds of files, as they are said. "Documents" are four of them together.
const KINDS: [&str; 9] = ["photos", "videos", "music", "PDFs", "written documents", "spreadsheets", "slides", "zips", "programs"];
const DOCUMENTS: u16 = 0b0_0111_1000;

/// What people call them.
const CALLED: [(&str, u16); 47] = [
    ("photos", 1), ("photo", 1), ("pictures", 1), ("picture", 1), ("images", 1), ("image", 1), ("pics", 1), ("pic", 1),
    ("videos", 2), ("video", 2), ("films", 2), ("film", 2), ("movies", 2), ("movie", 2), ("clips", 2), ("clip", 2),
    ("music", 4), ("songs", 4), ("song", 4), ("audio", 4), ("sounds", 4), ("recordings", 4), ("tracks", 4),
    ("pdfs", 8), ("pdf", 8), ("documents", DOCUMENTS), ("document", DOCUMENTS), ("docs", DOCUMENTS), ("doc", DOCUMENTS), ("papers", DOCUMENTS),
    ("spreadsheets", 32), ("spreadsheet", 32), ("sheets", 32), ("slides", 64), ("presentations", 64), ("presentation", 64),
    ("zips", 128), ("zip", 128), ("archives", 128), ("archive", 128),
    ("programs", 256), ("program", 256), ("apps", 256), ("installers", 256), ("installer", 256), ("setups", 256), ("setup", 256),
];

/// Endings that people say without a dot.
const ENDS: [&str; 45] = [
    "jpg", "jpeg", "png", "gif", "bmp", "webp", "heic", "tif", "tiff", "psd", "svg", "raw", "mp3", "wav", "flac", "m4a", "ogg", "aac", "wma", "mp4", "mkv", "avi", "mov", "webm", "wmv", "txt", "csv", "json", "xml", "html", "docx", "xls", "xlsx", "ppt", "pptx", "odt", "rtf", "epub", "rar", "7z", "iso", "exe", "msi", "torrent",
    "srt",
];

/// Half-finished files of browsers. They are never touched.
const UNFINISHED: [&str; 7] = ["crdownload", "part", "partial", "download", "opdownload", "tmp", "!ut"];

fn bit(name: &str) -> u16 {
    match kind(name) {
        Kind::Photo => 1,
        Kind::Video => 2,
        Kind::Music => 4,
        Kind::Pdf => 8,
        Kind::Document => 16,
        Kind::Text if ending(name).is_some_and(|e| e.eq_ignore_ascii_case("txt")) => 16,
        Kind::Sheet => 32,
        Kind::Slides => 64,
        Kind::Zip => 128,
        Kind::App if ending(name).is_some_and(|e| ["exe", "msi", "msix", "appx"].iter().any(|a| e.eq_ignore_ascii_case(a))) => 256,
        _ => 0,
    }
}

impl Pick {
    pub fn is_empty(&self) -> bool {
        *self == Pick::default()
    }

    /// Kinds and endings are one question, words in the name another. With both, both have to fit.
    fn fits(&self, name: &str) -> bool {
        let low = name.to_lowercase();
        let sort = self.kinds == 0 && self.ends.is_empty() || self.kinds & bit(name) != 0 || ending(&low).is_some_and(|e| self.ends.iter().any(|own| own == e));
        let named = self.names.is_empty() || self.names.iter().any(|(word, start)| if *start { low.starts_with(word) } else { low.contains(word) });
        sort && named
    }

    fn say(&self, bare: &str) -> String {
        let mut left = self.kinds;
        let mut all: Vec<String> = Vec::new();
        if left & DOCUMENTS == DOCUMENTS {
            left &= !DOCUMENTS;
            all.push("documents".into());
        }
        all.extend(KINDS.iter().enumerate().filter(|k| left & 1 << k.0 != 0).map(|k| k.1.to_string()));
        all.extend(self.ends.iter().map(|e| format!(".{e} files")));
        let mut text = if all.is_empty() { bare.to_string() } else { list(&all, "and") };
        if !self.names.is_empty() {
            let starts = self.names[0].1;
            let names: Vec<String> = self.names.iter().map(|n| format!("\"{}\"", n.0)).collect();
            text += &if starts { format!(" whose name starts with {}", list(&names, "or")) } else { format!(" with {} in the name", list(&names, "or")) };
        }
        text
    }
}

fn list(all: &[String], last: &str) -> String {
    match all {
        [] => String::new(),
        [one] => one.clone(),
        [most @ .., end] => format!("{} {last} {end}", most.join(", ")),
    }
}

fn days(n: u32) -> String {
    if n == 1 { "1 day".into() } else { format!("{n} days") }
}

/// Bytes the way they can be typed again, without rounding.
fn bytes(n: u64) -> String {
    match n {
        _ if n >= 1_000_000_000 && n.is_multiple_of(1_000_000_000) => format!("{} GB", n / 1_000_000_000),
        _ if n >= 1_000_000 && n.is_multiple_of(1_000_000) => format!("{} MB", n / 1_000_000),
        _ if n.is_multiple_of(1000) => format!("{} KB", n / 1000),
        _ => format!("{n} bytes"),
    }
}

impl When {
    pub fn say(self) -> String {
        match self {
            When::Comes => "as soon as they come".into(),
            When::Every(1) => "every minute".into(),
            When::Every(n) if n % 1440 == 0 => if n == 1440 { "once a day".into() } else { format!("every {} days", n / 1440) },
            When::Every(60) => "every hour".into(),
            When::Every(n) if n % 60 == 0 => format!("every {} hours", n / 60),
            When::Every(n) => format!("every {n} minutes"),
            When::At { days, hour, minute } => {
                let which = match days {
                    ALL_DAYS => "every day".into(),
                    WORK => "every weekday".into(),
                    WEEKEND => "every weekend day".into(),
                    _ => format!("every {}", list(&DAYS.iter().enumerate().filter(|d| days & 1 << d.0 != 0).map(|d| d.1.to_string()).collect::<Vec<_>>(), "and")),
                };
                format!("{which} at {hour:02}:{minute:02}")
            }
        }
    }
}

impl Auto {
    /// Everything that is directly in the folder goes, folders too.
    pub fn is_whole(&self) -> bool {
        !self.files && self.has_no_choice()
    }

    /// Nothing was said about which files.
    pub fn has_no_choice(&self) -> bool {
        self.which.is_empty() && self.not.is_empty() && self.over.is_none() && self.under.is_none() && self.older.is_none() && self.newer.is_none()
    }

    /// Whether a file with this name, size and date is meant. `now` is in Windows' own time, like the date.
    pub fn takes(&self, name: &str, size: u64, date: u64, now: u64) -> bool {
        const DAY: u64 = 864_000_000_000;
        let ago = |days: u32| now.saturating_sub(days as u64 * DAY);
        !ending(name).is_some_and(|e| UNFINISHED.iter().any(|u| e.eq_ignore_ascii_case(u)))
            && self.over.is_none_or(|n| size > n)
            && self.under.is_none_or(|n| size < n)
            && self.older.is_none_or(|n| date < ago(n))
            && self.newer.is_none_or(|n| date >= ago(n))
            && self.which.fits(name)
            && (self.not.is_empty() || !self.not.fits(name))
    }

    /// Which files, in words.
    fn what(&self) -> String {
        let mut text = self.which.say(if self.files || !self.has_no_choice() { "files" } else { "everything" });
        if !self.not.is_empty() {
            text += &format!(" except {}", self.not.say("files"));
        }
        for (n, says) in [(self.over, "over"), (self.under, "under")] {
            if let Some(n) = n {
                text += &format!(" {says} {}", bytes(n));
            }
        }
        for (n, says) in [(self.older, "older"), (self.newer, "newer")] {
            if let Some(n) = n {
                text += &format!(" {says} than {}", days(n));
            }
        }
        text
    }

    /// "Everything" is one thing, and all others are many.
    pub fn say_when(&self) -> String {
        if self.when == When::Comes && self.which.is_empty() && !self.files && self.has_no_choice() { "as soon as it comes".into() } else { self.when.say() }
    }

    /// The whole of it in plain English. `short` is for reading: only the names of the folders, and no word about what
    /// is as usual.
    pub fn say(&self, short: bool) -> String {
        let place = |path: &Path| {
            let whole = String::from_utf16_lossy(path);
            if !short { format!("\"{whole}\"") } else if path.len() < 3 { format!("drive {}", whole.trim_end_matches(':')) } else { String::from_utf16_lossy(name_of(path)) }
        };
        let deep = match (self.deep, self.verb == Verb::Copy) {
            (true, false) => " including subfolders",
            (false, true) => " without subfolders",
            _ => "",
        };
        let (what, from, when) = (self.what(), place(&self.from), self.say_when());
        match self.verb {
            Verb::Bin => format!("Delete {what} from {from}{deep} {when}"),
            verb => format!("{} {what} from {from} to {}{deep} {when}", if verb == Verb::Move { "Move" } else { "Copy" }, place(&self.into)),
        }
    }
}

// ---------- Understanding ----------

/// A folder, as far as it is known which one is meant.
#[derive(Clone, Debug, PartialEq)]
pub enum Spot {
    /// This one. It may not be there yet.
    Is(Path),
    /// There are several with this name.
    Which(String, Vec<Path>),
    /// There is none with this name.
    New(String),
    /// Nothing was said about it.
    Unsaid,
}

/// What a piece of the sentence is about. Each has its own colour where it is typed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mark {
    Does,
    Which,
    Place,
    When,
    /// Nobody knows.
    Odd,
}

/// What was understood so far.
#[derive(Clone, Debug, PartialEq)]
pub struct Heard {
    pub verb: Option<Verb>,
    pub from: Spot,
    pub into: Spot,
    /// Words that mean nothing to us. As long as there are any, nothing starts.
    pub odd: Vec<String>,
    /// Where all of it stands in the text, counted as Windows counts letters.
    pub marks: Vec<(Range<usize>, Mark)>,
    /// Everything else. The verb and the folders in it only count once they are known.
    pub auto: Auto,
}

/// Knows the folders of this PC.
pub trait Folders {
    /// "Downloads" and its kind, by what people call them.
    fn known(&self, name: &str) -> Option<Path>;
    /// All with this name, in small letters. The likeliest first.
    fn named(&self, name: &str) -> Vec<Path>;
    fn is_there(&self, path: &Path) -> bool;
    /// The folder the person is in.
    fn here(&self) -> Option<Path>;
    /// A drive by its name, such as "kingston", or "usb" if there is only one.
    fn drive(&self, name: &str) -> Option<Path>;
}

/// For sentences that name every folder in full.
pub struct Nobody;

impl Folders for Nobody {
    fn known(&self, _: &str) -> Option<Path> {
        None
    }
    fn named(&self, _: &str) -> Vec<Path> {
        Vec::new()
    }
    fn is_there(&self, _: &Path) -> bool {
        false
    }
    fn here(&self) -> Option<Path> {
        None
    }
    fn drive(&self, _: &str) -> Option<Path> {
        None
    }
}

#[derive(Clone, Debug)]
struct Word {
    text: String,
    low: String,
    quoted: bool,
    used: bool,
    /// Where it stands in the text, in bytes.
    at: Range<usize>,
    /// What it is about, and which words were understood together with it.
    mark: Option<(Mark, usize)>,
}

const MOVES: [&str; 17] = ["move", "moved", "moves", "moving", "transfer", "transferred", "shift", "shifted", "relocate", "cut", "sort", "sorted", "file", "filed", "drop", "dropped", "archive"];
const COPIES: [&str; 14] = ["copy", "copied", "copies", "copying", "duplicate", "duplicated", "backup", "backups", "backed", "back", "save", "saved", "clone", "cloned"];
const BINS: [&str; 17] = ["delete", "deleted", "deletes", "deleting", "remove", "removed", "erase", "erased", "bin", "binned", "trash", "trashed", "discard", "throw", "thrown", "clean", "clear"];
/// These only say that something goes somewhere.
const PUTS: [&str; 17] = ["put", "send", "sent", "bring", "brought", "take", "taken", "go", "goes", "keep", "kept", "store", "stored", "place", "placed", "gather", "collect"];

/// Words that change nothing.
const FILLERS: [&str; 106] = [
    "a", "an", "the", "my", "our", "your", "all", "any", "everything", "anything", "things", "thing", "stuff", "contents", "content", "items", "item", "folder", "folders", "directory", "that", "which", "there", "they", "them", "it", "its", "their", "these", "those", "this", "is", "are", "be", "been", "being", "was", "were", "has", "have", "had", "should", "must", "shall", "will", "would", "can", "could", "may", "need", "needs", "want", "wants", "like", "please", "i", "you", "we", "me", "so", "then", "also", "too", "and", "or", "of", "off", "out", "up", "away", "always", "automatically", "automatic", "auto", "constantly", "continuously", "instantly", "immediately", "straight", "right", "once", "new", "come", "comes", "arrive", "arrives", "land", "lands", "appear", "appears", "downloaded", "added", "something", "whenever", "soon", "as", "when", "if", "moment", "time", "do", "just", "gets", "get", "some", "lying",
];

/// Where a piece of the sentence begins, so the name of a folder ends before it.
const STARTS: [&str; 52] = [
    "unless", "until", "it", "they", "them", "from", "to", "into", "onto", "in", "inside", "within", "on", "at", "every", "each", "daily", "hourly", "weekly", "monthly", "nightly", "always", "automatically", "automatic", "whenever", "when", "if", "as", "once", "older", "newer", "bigger", "larger", "smaller", "over", "under", "above", "below", "except", "without", "but", "including", "with", "whose", "called", "named", "should", "must", "that", "which", "and", "or",
];

const PLACES: [&str; 9] = ["from", "in", "inside", "within", "to", "into", "onto", "on", "of"];
const EXCEPTS: [&str; 5] = ["except", "without", "excluding", "not", "but"];

/// Other words the patterns below look for.
const OTHERS: [&str; 43] = [
    "here", "files", "minute", "minutes", "hour", "hours", "day", "days", "week", "weeks", "month", "months", "year", "years", "morning", "evening", "night", "noon", "midnight", "weekday", "weekdays", "weekend", "weekends", "than", "last", "least", "most", "more", "less", "name", "names", "title", "containing", "contains", "contain", "starting", "starts", "start", "subfolders", "subfolder", "directly", "only", "screenshots",
];

/// These turn a sentence round. They are not understood, and must never be taken for a slip of the finger.
const TURNS: [&str; 12] = ["never", "unless", "until", "don't", "dont", "doesn't", "except", "stop", "avoid", "nothing", "none", "first"];

const KNOWN: [&str; 6] = ["downloads", "documents", "desktop", "pictures", "music", "videos"];

fn number(word: &str) -> Option<f64> {
    const WORDS: [&str; 13] = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve"];
    match word {
        "a" | "an" => Some(1.0),
        "thirty" => Some(30.0),
        "couple" => Some(2.0),
        _ => WORDS.iter().position(|w| *w == word).map(|n| n as f64).or_else(|| word.replace(',', ".").parse().ok().filter(|n: &f64| n.is_finite() && *n >= 0.0 && *n < 1e9)),
    }
}

/// How many days are in one of these.
fn span(word: &str) -> Option<u32> {
    Some(match word {
        "day" | "days" => 1,
        "week" | "weeks" => 7,
        "month" | "months" => 30,
        "year" | "years" => 365,
        _ => return None,
    })
}

fn unit(word: &str) -> Option<f64> {
    Some(match word {
        "b" | "byte" | "bytes" => 1.0,
        "kb" | "kilobyte" | "kilobytes" => 1e3,
        "mb" | "megabyte" | "megabytes" | "meg" | "megs" => 1e6,
        "gb" | "gigabyte" | "gigabytes" | "gig" | "gigs" => 1e9,
        "tb" | "terabyte" | "terabytes" => 1e12,
        _ => return None,
    })
}

fn weekday(word: &str) -> Option<u8> {
    match word {
        "weekday" | "weekdays" | "workday" | "workdays" => Some(WORK),
        "weekend" | "weekends" => Some(WEEKEND),
        _ => DAYS.iter().position(|d| {
            let d = d.to_lowercase();
            word == d || word.strip_suffix('s') == Some(&d) || word.len() == 3 && d.starts_with(word)
        }).map(|n| 1 << n),
    }
}

/// "18:00", "6pm", "6", with what may stand behind it.
fn clock(word: &str, next: &str) -> Option<(u8, u8, usize)> {
    match word {
        "noon" | "midday" => return Some((12, 0, 1)),
        "midnight" => return Some((0, 0, 1)),
        "night" => return Some((21, 0, 1)),
        _ => {}
    }
    let (digits, half, long) = match (word.strip_suffix("pm"), word.strip_suffix("am"), next) {
        (Some(d), ..) => (d, Some(12), 1),
        (_, Some(d), _) => (d, Some(0), 1),
        (.., "pm") => (word, Some(12), 2),
        (.., "am") => (word, Some(0), 2),
        (.., "o'clock") => (word, None, 2),
        _ => (word, None, 1),
    };
    let (h, m) = digits.split_once([':', '.']).unwrap_or((digits, "0"));
    let (mut h, m): (u8, u8) = (h.parse().ok()?, m.parse().ok()?);
    if let Some(add) = half {
        if !(1..=12).contains(&h) {
            return None;
        }
        h = h % 12 + add;
    }
    (h < 24 && m < 60).then_some((h, m, long))
}

/// How many slips of the finger are between two words: a letter too many, too few, wrong, or two the wrong way round.
fn slips(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut rows = vec![vec![0; b.len() + 1]; a.len() + 1];
    for i in 0..=a.len() {
        for j in 0..=b.len() {
            rows[i][j] = if i == 0 || j == 0 { i + j } else {
                let mut best = (rows[i - 1][j] + 1).min(rows[i][j - 1] + 1).min(rows[i - 1][j - 1] + (a[i - 1] != b[j - 1]) as usize);
                if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                    best = best.min(rows[i - 2][j - 2] + 1);
                }
                best
            };
        }
    }
    rows[a.len()][b.len()]
}

fn vocabulary() -> impl Iterator<Item = &'static str> {
    MOVES.into_iter().chain(COPIES).chain(BINS).chain(PUTS).chain(FILLERS).chain(STARTS).chain(PLACES).chain(EXCEPTS).chain(OTHERS).chain(TURNS).chain(KNOWN).chain(CALLED.into_iter().map(|c| c.0))
}

/// The word somebody meant to type, if there is no doubt.
fn meant(word: &str) -> Option<&'static str> {
    let long = word.chars().count();
    if long < 4 || !word.chars().all(char::is_alphabetic) || vocabulary().any(|v| v == word) || weekday(word).is_some() || number(word).is_some() {
        return None;
    }
    let most = if long >= 8 { 2 } else { 1 };
    let mut best: Option<(usize, &str)> = None;
    for v in vocabulary().filter(|v| v.len() >= 4 && v.len().abs_diff(long) <= most) {
        let n = slips(word, v);
        if n <= most && best.is_none_or(|b| n < b.0) {
            best = Some((n, v));
        }
    }
    best.map(|b| b.1)
}

fn is_path(text: &str) -> bool {
    let b = text.as_bytes();
    b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b.len() == 2 || matches!(b[2], b'\\' | b'/')) || text.starts_with("\\\\")
}

fn split(text: &str) -> Vec<Word> {
    let mut words: Vec<Word> = Vec::new();
    let mut add = |piece: Range<usize>, quoted: bool| {
        let whole = &text[piece.clone()];
        let text = whole;
        let text = if quoted { text.trim() } else { text.trim_matches(|c: char| matches!(c, ',' | ';' | '(' | ')' | '!' | '?')).trim_end_matches('.') };
        let text = if quoted || is_path(text) { text } else { text.trim_end_matches(':').trim_start_matches('*') };
        if !text.is_empty() {
            let from = piece.start + (text.as_ptr() as usize - whole.as_ptr() as usize);
            words.push(Word { at: from..from + text.len(), mark: None, text: text.into(), low: text.to_lowercase().replace('\u{2019}', "'"), quoted, used: false });
        }
    };
    let (mut open, mut from) = (false, 0);
    for (i, c) in text.char_indices() {
        let quote = matches!(c, '"' | '\u{201c}' | '\u{201d}' | '\u{201e}');
        if quote || !open && c.is_whitespace() {
            add(from..i, open);
            from = i + c.len_utf8();
            open ^= quote;
        }
    }
    // A quotation that is still being typed counts as far as it goes.
    add(from..text.len(), open);
    words
}

struct Hearing<'a> {
    words: Vec<Word>,
    folders: &'a dyn Folders,
    /// What is being looked for now, and how many times something was found.
    about: Mark,
    found: usize,
}

impl Hearing<'_> {
    /// The word here, if nobody has used it. Nothing for what stands in quotes, because that is a name.
    fn at(&self, i: usize) -> &str {
        self.words.get(i).filter(|w| !w.used && !w.quoted).map_or("", |w| &w.low)
    }

    fn has(&self, i: usize, any: &[&str]) -> bool {
        any.contains(&self.at(i))
    }

    fn take(&mut self, range: Range<usize>) {
        self.found += 1;
        for w in &mut self.words[range] {
            w.used = true;
            w.mark.get_or_insert((self.about, self.found));
        }
    }

    /// Everything that was understood, and where it stands in this text. Words like "from the" before it do not count.
    fn marks(&self, text: &str, odd: &[usize]) -> Vec<(Range<usize>, Mark)> {
        let mut all: Vec<(Range<usize>, Mark)> = Vec::new();
        let mut last = None;
        for (i, w) in self.words.iter().enumerate() {
            let group = if odd.contains(&i) { Some((Mark::Odd, 0)) } else { w.mark };
            let Some((mark, n)) = group else {
                last = None;
                continue;
            };
            // Two folders are two things. All words about which files are one.
            let goes_on = last.is_some_and(|(m, l)| m == mark && mark != Mark::Odd && (l == n || mark != Mark::Place));
            if goes_on {
                all.last_mut().unwrap().0.end = w.at.end;
            } else if mark != Mark::Odd && !w.quoted && (PLACES.contains(&&w.low[..]) || w.low == "the") {
                last = None;
                continue;
            } else {
                all.push((w.at.clone(), mark));
            }
            last = Some((mark, n));
        }
        let place = |byte: usize| text[..byte].encode_utf16().count();
        all.into_iter().map(|(at, mark)| (place(at.start)..place(at.end), mark)).collect()
    }

    fn free(&self, i: usize) -> bool {
        self.words.get(i).is_some_and(|w| !w.used)
    }

    /// "with invoice or bill in the name", "called report", "whose name starts with IMG". Gives where it ended.
    fn names(&mut self, start: usize) -> Option<(Vec<(String, bool)>, usize)> {
        let mut i = start;
        while self.has(i, &["that", "which", "whose", "the", "names", "name", "file", "files", "have", "has"]) && i < start + 4 {
            i += 1;
        }
        let opened = i > start;
        let (begins, ends_with_name) = match self.at(i) {
            "called" | "named" | "containing" | "contains" | "contain" => (false, false),
            "starting" | "starts" | "start" | "begins" | "beginning" if self.has(i + 1, &["with"]) => {
                i += 1;
                (true, false)
            }
            "with" | "having" => (false, true),
            _ if opened && self.has(i - 1, &["have", "has"]) => {
                i -= 1;
                (false, true)
            }
            _ => return None,
        };
        i += 1;
        while self.has(i, &["the", "a", "word", "words", "text", "like"]) {
            i += 1;
        }
        let mut names: Vec<(String, bool)> = Vec::new();
        let mut end = None;
        while self.free(i) {
            if ends_with_name && self.has(i, &["in", "on"]) {
                let mut j = i + 1;
                while self.has(j, &["the", "its", "their", "file"]) {
                    j += 1;
                }
                if self.has(j, &["name", "names", "title", "titles", "filename"]) {
                    end = Some(j + 1);
                    break;
                }
            }
            if self.has(i, &["or", "and"]) {
                if !self.free(i + 1) {
                    break;
                }
            } else if !ends_with_name && !self.words[i].quoted && STARTS.contains(&&self.words[i].low[..]) {
                break;
            } else {
                names.push((self.words[i].text.to_lowercase(), begins));
            }
            i += 1;
        }
        if !ends_with_name {
            end = Some(i);
        }
        let end = end.filter(|_| !names.is_empty())?;
        self.take(start..end);
        Some((names, end))
    }

    /// The folder that is meant by these words.
    fn spot(&self, from: usize, to: usize) -> Spot {
        let words = &self.words[from..to];
        if let [one] = words
            && (one.quoted || is_path(&one.text))
        {
            return self.path(&one.text);
        }
        let mut words: Vec<&Word> = words.iter().collect();
        let low: Vec<&str> = words.iter().map(|w| &w.low[..]).collect();
        if matches!(low[..], ["this" | "that" | "current", "folder" | "place" | "directory"] | ["here" | "this" | "it"]) {
            return self.folders.here().map_or(Spot::Unsaid, Spot::Is);
        }
        // "My old things" may be its whole name.
        if words.len() > 1 {
            let whole = self.path(&words.iter().map(|w| &w.text[..]).collect::<Vec<_>>().join(" "));
            if matches!(&whole, Spot::Is(path) if self.folders.is_there(path)) || matches!(whole, Spot::Which(..)) {
                return whole;
            }
        }
        while words.len() > 1 && matches!(&words[0].low[..], "the" | "my" | "a" | "an" | "our" | "folder" | "directory" | "new" | "called" | "named") {
            words.remove(0);
        }
        while words.len() > 1 && matches!(&words[words.len() - 1].low[..], "folder" | "folders" | "directory") {
            words.pop();
        }
        let text = words.iter().map(|w| &w.text[..]).collect::<Vec<_>>().join(" ");
        if matches!(&text.to_lowercase()[..], "" | "the" | "my" | "a" | "folder" | "another folder" | "other folder" | "another" | "somewhere" | "place") {
            return Spot::Unsaid;
        }
        self.path(&text)
    }

    /// By its name, by its whole address, or by a way that begins with a name, such as "Downloads\Videos".
    fn path(&self, text: &str) -> Spot {
        let text = text.replace('/', "\\");
        let text = text.trim_end_matches('\\');
        if is_path(text) {
            let mut path = wide(text);
            path[0] = if path[0] == 92 { 92 } else { (path[0] as u8 as char).to_ascii_uppercase() as u16 };
            return Spot::Is(path);
        }
        let low = text.to_lowercase();
        let letter = |t: &str| (t.len() == 1 && t.as_bytes()[0].is_ascii_alphabetic()).then(|| wide(&format!("{}:", t.to_uppercase())));
        if let Some(drive) = letter(&low).or_else(|| low.strip_suffix(" drive").or(low.strip_prefix("drive ")).and_then(|t| letter(t.trim_end_matches(':')))).filter(|d| self.folders.is_there(d)) {
            return Spot::Is(drive);
        }
        if let Some((first, rest)) = text.split_once('\\') {
            return match self.path(first) {
                Spot::Is(path) => Spot::Is([&path[..], &wide(&format!("\\{rest}"))].concat()),
                _ => Spot::New(text.into()),
            };
        }
        if let Some(known) = self.folders.known(&low) {
            return Spot::Is(known);
        }
        let mut all = self.folders.named(&low);
        match all.len() {
            0 => self.folders.drive(low.strip_suffix(" drive").unwrap_or(&low)).map_or(Spot::New(text.into()), Spot::Is),
            1 => Spot::Is(all.remove(0)),
            _ => Spot::Which(text.into(), all),
        }
    }

    /// The end of the name of a folder that begins here: as far as there is one with that name, or up to where the
    /// next piece of the sentence begins.
    fn end_of_name(&self, from: usize) -> usize {
        if self.words.get(from).is_some_and(|w| w.quoted) {
            return from + 1;
        }
        let free = (from..self.words.len()).take_while(|&i| !self.words[i].used && !self.words[i].quoted).count().min(8);
        for n in (2..=free).rev() {
            let there = match self.spot(from, from + n) {
                Spot::Is(path) => self.folders.is_there(&path) && !(n > 2 && matches!(self.at(from), "this")),
                Spot::Which(..) => true,
                _ => false,
            };
            // "Downloads folder" is no longer name than "Downloads", but the word belongs to it.
            if there && !(STARTS.contains(&self.at(from + n - 1))) {
                return from + n;
            }
        }
        let mut i = from;
        while i < from + free && (i == from || !STARTS.contains(&self.at(i)) && self.at(i) != "here" && !self.starts_time(i)) {
            i += 1;
        }
        i
    }

    fn starts_time(&self, i: usize) -> bool {
        number(self.at(i)).is_some() && (span(self.at(i + 1)).is_some() || unit(self.at(i + 1)).is_some())
    }

    /// "every day at 6 pm". Gives where it ended.
    fn time(&mut self, i: usize, when: &mut Option<When>) -> Option<usize> {
        let at_clock = |s: &Self, i: usize| if s.has(i, &["at"]) { clock(s.at(i + 1), s.at(i + 2)).map(|c| (c.0, c.1, i + 1 + c.2)) } else { None };
        let mut end = i + 1;
        let word = self.at(i).to_string();
        // Days that were named before only get their time here.
        if let Some((hour, minute, end)) = at_clock(self, i) {
            let days = match when { Some(When::At { days, .. }) => *days, None | Some(When::Every(1440)) => ALL_DAYS, _ => return None };
            *when = Some(When::At { days, hour, minute });
            return Some(end);
        }
        let mut found = match &word[..] {
            "daily" => When::Every(1440),
            "hourly" => When::Every(60),
            "weekly" => When::Every(7 * 1440),
            "monthly" => When::Every(30 * 1440),
            "nightly" => When::At { days: ALL_DAYS, hour: 21, minute: 0 },
            "once" | "every" | "each" | "on" => {
                let mut j = i + 1;
                if word == "once" {
                    if !self.has(j, &["a", "an", "every", "each", "per"]) {
                        return None;
                    }
                    j += 1;
                }
                let mut n = 1.0;
                if word != "on" {
                    if self.has(j, &["single"]) {
                        j += 1;
                    }
                    if self.has(j, &["other", "second"]) {
                        (n, j) = (2.0, j + 1);
                    } else if let Some(many) = number(self.at(j)) {
                        (n, j) = (many, j + 1);
                    }
                }
                end = j + 1;
                let n = n.clamp(1.0, 10_000.0) as u32;
                match self.at(j) {
                    "minute" | "minutes" | "min" | "mins" if word != "on" => When::Every(n),
                    "hour" | "hours" if word != "on" => When::Every(n * 60),
                    "morning" | "mornings" if word != "on" => When::At { days: ALL_DAYS, hour: 8, minute: 0 },
                    "evening" | "evenings" if word != "on" => When::At { days: ALL_DAYS, hour: 18, minute: 0 },
                    "night" | "nights" if word != "on" => When::At { days: ALL_DAYS, hour: 21, minute: 0 },
                    unit if word != "on" && span(unit).is_some() => When::Every(n.saturating_mul(span(unit)?) * 1440),
                    _ => {
                        let mut days = 0;
                        let mut k = j;
                        while let Some(day) = weekday(self.at(k)) {
                            (days, k) = (days | day, k + 1);
                            if day == WEEKEND && self.has(k, &["day", "days"]) {
                                k += 1;
                            }
                            end = k;
                            if self.has(k, &["and", "or"]) {
                                k += 1;
                            }
                        }
                        if days == 0 {
                            return None;
                        }
                        When::At { days, hour: 0, minute: 0 }
                    }
                }
            }
            _ => return None,
        };
        if let Some((hour, minute, to)) = at_clock(self, end) {
            let days = match found { When::At { days, .. } => days, When::Every(1440) => ALL_DAYS, _ => return None };
            (found, end) = (When::At { days, hour, minute }, to);
        } else if let (Some(When::At { hour, minute, .. }), When::At { days, hour: 0, minute: 0 }) = (&when, found) {
            found = When::At { days, hour: *hour, minute: *minute };
        } else if let (Some(When::At { hour, minute, .. }), When::Every(1440)) = (&when, found) {
            found = When::At { days: ALL_DAYS, hour: *hour, minute: *minute };
        }
        *when = Some(found);
        Some(end)
    }

    /// "over 100 MB", "smaller than 5mb".
    fn size(&self, i: usize) -> Option<(bool, u64, usize)> {
        let over = match self.at(i) {
            "bigger" | "larger" | "over" | "above" | "more" | "greater" | "exceeding" => true,
            "smaller" | "under" | "below" | "less" => false,
            _ => return None,
        };
        let mut j = i + 1;
        if self.has(j, &["than"]) {
            j += 1;
        }
        let word = self.at(j);
        let digits = word.find(|c: char| c.is_alphabetic()).filter(|&n| n > 0).unwrap_or(word.len());
        let n = number(&word[..digits])?;
        let (unit, end) = if digits < word.len() { (unit(&word[digits..])?, j + 1) } else { (unit(self.at(j + 1))?, j + 2) };
        Some((over, (n * unit).min(1e18) as u64, end))
    }

    /// "older than 30 days", "30 days old", "after a week", "from the last 7 days".
    fn age(&self, i: usize) -> Option<(bool, u32, usize)> {
        let count = |j: usize| -> Option<(u32, usize)> {
            if let Some(one) = span(self.at(j)) {
                return Some((one, j + 1)); // "the last week"
            }
            let n = number(self.at(j))?;
            let one = span(self.at(j + 1))?;
            Some(((n * one as f64).round().clamp(1.0, 36_500.0) as u32, j + 2))
        };
        match self.at(i) {
            word @ ("older" | "newer" | "younger") => {
                let j = i + 1 + self.has(i + 1, &["than"]) as usize;
                count(j).map(|(n, end)| (word == "older", n, end))
            }
            "after" => count(i + 1).map(|(n, end)| (true, n, end)),
            "from" | "in" | "of" | "the" | "last" | "past" => {
                let mut j = i;
                while self.has(j, &["from", "in", "of", "the"]) {
                    j += 1;
                }
                self.has(j, &["last", "past"]).then(|| count(j + 1)).flatten().map(|(n, end)| (false, n, end))
            }
            _ => count(i).filter(|&(_, end)| self.has(end, &["old"]) && number(self.at(i)).is_some()).map(|(n, end)| (true, n, end + 1)),
        }
    }

    /// The kinds and endings that are named here, one after the other.
    fn kinds(&mut self, mut i: usize, pick: &mut Pick, folders_too: bool) -> usize {
        let start = i;
        let mut last = i;
        while self.free(i) {
            let word = self.at(i).to_string();
            let next = self.has(i + 1, &["file", "files", "document", "documents"]);
            let plain = word.strip_suffix('s').unwrap_or(&word);
            let kinds = CALLED.iter().find(|c| c.0 == word).map(|c| c.1);
            let by_app = match &word[..] {
                "word" if next => &["doc", "docx"][..],
                "excel" if next => &["xls", "xlsx"],
                "powerpoint" if next => &["ppt", "pptx"],
                "text" | "txt" if next => &["txt"],
                _ => &[],
            };
            if let Some(dotted) = word.strip_prefix('.').filter(|e| !e.is_empty() && e.len() <= 10 && e.bytes().all(|b| b.is_ascii_alphanumeric())) {
                pick.ends.push(dotted.into());
            } else if !by_app.is_empty() {
                pick.ends.extend(by_app.iter().map(|e| e.to_string()));
                i += 1;
            } else if word == "written" && next {
                pick.kinds |= 16;
                i += 1;
            } else if word == "screenshots" || word == "screenshot" {
                pick.kinds |= 1;
                pick.names.push(("screenshot".into(), false));
            } else if let Some(kinds) = kinds.filter(|_| !folders_too || i == start || !KNOWN.contains(&&word[..])) {
                pick.kinds |= kinds;
            } else if let Some(end) = ENDS.iter().find(|e| **e == word || **e == plain) {
                pick.ends.push(end.to_string());
            } else if self.has(i + 1, &["files"]) && (2..=5).contains(&word.len()) && word.bytes().all(|b| b.is_ascii_alphanumeric()) && !vocabulary().any(|v| v == word) {
                pick.ends.push(word);
            } else if i > start && matches!(&word[..], "and" | "or" | "the" | "all" | "file" | "files" | "any" | "my") {
                i += 1;
                continue;
            } else {
                break;
            }
            i += 1;
            last = i;
        }
        if last > start && self.has(last, &["file", "files"]) {
            last += 1;
        }
        self.take(start..last);
        last
    }
}

/// Understands as much of it as possible.
pub fn hear(text: &str, folders: &dyn Folders) -> Heard {
    let mut words = split(text);
    // Slips of the finger first, but never in what may be the name of a folder that is there, or of a new one.
    for i in 0..words.len() {
        if words[i].quoted || is_path(&words[i].text) || !folders.named(&words[i].low).is_empty() {
            continue;
        }
        let after_place = i > 0 && !words[i - 1].quoted && (PLACES.contains(&&words[i - 1].low[..]) || ["with", "called", "named", "containing", "or", "word"].contains(&&words[i - 1].low[..]));
        if let Some(right) = meant(&words[i].low).filter(|right| !after_place || KNOWN.contains(right) || matches!(*right, "this" | "folder")) {
            words[i].low = right.into();
            // Any other word may still be a piece of a name, and that stays as it was typed.
            if KNOWN.contains(&right) || matches!(right, "this" | "folder") {
                words[i].text = right.into();
            }
        }
    }
    let mut h = Hearing { words, folders, about: Mark::Place, found: 0 };
    let n = h.words.len();
    let nothing = Auto { verb: Verb::Move, which: Pick::default(), not: Pick::default(), over: None, under: None, older: None, newer: None, files: false, deep: false, from: Path::new(), into: Path::new(), when: When::Comes };
    let mut auto = nothing;
    let (mut from, mut into) = (Spot::Unsaid, Spot::Unsaid);

    // The recycle bin is a place and not a folder.
    let mut binned = false;
    for i in 0..n {
        if h.has(i, &["recycle", "recycling"]) && h.has(i + 1, &["bin"]) || h.has(i, &["trash"]) && i > 0 && h.has(i - 1, &["the"]) {
            let mut start = i;
            while start > 0 && h.has(start - 1, &["the", "to", "in", "into"]) {
                start -= 1;
            }
            h.take(start..(i + 1 + h.has(i, &["recycle", "recycling"]) as usize).min(n));
            binned = true;
        }
    }

    h.about = Mark::Which;
    // What is left out, and words in names. Then the folders cannot be mistaken for them.
    let mut i = 0;
    while i < n {
        if h.has(i, &EXCEPTS) || h.has(i, &["apart", "other"]) && h.has(i + 1, &["from", "than"]) {
            let mut j = i + 1;
            while h.has(j, &["not", "for", "from", "than", "the", "all", "any", "files", "file", "ones", "those"]) {
                j += 1;
            }
            if h.has(j, &["subfolders", "subfolder", "folders"]) {
                i = j + 1;
                continue; // that is about how deep it goes
            }
            let end = h.kinds(j, &mut auto.not, true);
            let named = h.names(end);
            if end > j || named.is_some() {
                h.take(i..j);
                auto.not.names.extend(named.map(|n| n.0).unwrap_or_default());
                i = end.max(j);
                continue;
            }
        }
        if h.free(i)
            && !h.has(i, &["the", "file", "files", "have", "has"])
            && let Some((names, end)) = h.names(i)
        {
            auto.which.names.extend(names);
            i = end;
            continue;
        }
        i += 1;
    }

    // How deep.
    let mut deep = None;
    for i in 0..n {
        if h.has(i, &["subfolders", "subfolder", "sub-folders", "sub"]) {
            let mut start = i;
            while start > 0 && h.has(start - 1, &["with", "without", "including", "include", "and", "all", "its", "the", "not", "no", "in", "also", "from", "inside", "their", "any", "but", "excluding", "ignore"]) {
                start -= 1;
            }
            deep = Some(!(start..i).any(|j| h.has(j, &["without", "not", "no", "excluding", "ignore"])));
            h.take(start..(i + 1 + (h.has(i, &["sub"]) && h.has(i + 1, &["folders", "folder"])) as usize).min(n));
        } else if h.has(i, &["directly"]) {
            deep = Some(false);
            h.take(i..i + 1);
        } else if h.has(i, &["including"]) && (h.has(i + 1, &["folders"]) || h.has(i + 1, &["all", "the", "its"]) && h.has(i + 2, &["folders"])) {
            deep = Some(true);
            h.take(i..i + 2);
        }
    }

    // How big, how old and when.
    let mut when = None;
    let mut i = 0;
    while i < n {
        // The name of a folder may hold such words, if there really is one.
        if h.has(i, &PLACES) && h.age(i).is_none() && h.time(i, &mut when.clone()).is_none() {
            let end = h.end_of_name(i + 1);
            if end > i + 1 && matches!(&h.spot(i + 1, end), Spot::Is(p) if folders.is_there(p)) {
                i = end;
                continue;
            }
        }
        if let Some((over, bytes, end)) = h.size(i) {
            *(if over { &mut auto.over } else { &mut auto.under }) = Some(bytes);
            h.take(i..end);
            i = end;
        } else if let Some((older, days, end)) = h.age(i) {
            *(if older { &mut auto.older } else { &mut auto.newer }) = Some(days);
            h.take(i..end);
            i = end;
        } else if let Some(end) = h.time(i, &mut when) {
            h.about = Mark::When;
            h.take(i..end);
            h.about = Mark::Which;
            i = end;
        } else {
            i += 1;
        }
    }
    auto.when = when.unwrap_or(When::Comes);

    // What to do. Known before the folders are, because "in" means where from or where to, and the verb says which.
    let is_name = |h: &Hearing, i: usize| i > 0 && h.has(i - 1, &["to", "into", "onto", "from", "in", "inside", "my", "the"]) && !h.has(i - 1, &["to"]) || i > 0 && h.has(i - 1, &["to"]) && h.has(i, &["backup", "backups", "archive", "bin", "copies", "back", "clear", "store"]);
    let verbs = |h: &Hearing, of: &[&str]| (0..n).filter(|&i| h.has(i, of) && !is_name(h, i)).collect::<Vec<usize>>();
    let (moves, copies, bins, puts) = (verbs(&h, &MOVES), verbs(&h, &COPIES), verbs(&h, &BINS), verbs(&h, &PUTS));
    // "File" and "sort" are mostly not what is to be done, if another word says that.
    let moves: Vec<usize> = moves.into_iter().filter(|&i| !h.has(i, &["file", "archive"]) || copies.is_empty() && bins.is_empty() && i == 0).collect();
    let copies: Vec<usize> = copies.into_iter().filter(|&i| !(h.has(i, &["back"]) && !h.has(i + 1, &["up"])) && !(h.has(i, &["saved", "save"]) && !moves.is_empty())).collect();
    // "Copy it to zoo backup": the last word belongs to the name, as something else says already what is to be done.
    let ends_name = |h: &Hearing, i: usize| {
        h.has(i, &["backup", "backups", "archive", "copies", "bin", "store"])
            && (1..=4).take_while(|&b| b == 1 || i >= b && h.free(i + 1 - b) && !STARTS.contains(&h.at(i + 1 - b))).any(|b| i > b && h.has(i - b, &["to", "into", "onto", "from"]))
    };
    let named: Vec<usize> = moves.iter().chain(&copies).chain(&bins).copied().filter(|&i| ends_name(&h, i)).collect();
    let named = if moves.len() + copies.len() + bins.len() > named.len() || !puts.is_empty() { named } else { Vec::new() };
    let [moves, copies, bins] = [moves, copies, bins].map(|all| all.into_iter().filter(|i| !named.contains(i)).collect::<Vec<usize>>());
    let verb = match (moves.is_empty(), copies.is_empty(), bins.is_empty() && !binned) {
        (true, true, false) => Some(Verb::Bin),
        (false, true, false) if binned => Some(Verb::Bin),
        (false, true, true) => Some(Verb::Move),
        (true, false, true) => Some(Verb::Copy),
        (true, true, true) if !puts.is_empty() => Some(Verb::Move),
        _ => None, // nothing, or several at once
    };
    h.about = Mark::Does;
    for &i in moves.iter().chain(&copies).chain(&bins).chain(&puts) {
        h.take(i..i + 1);
        // "Back up" is one thing to do.
        if matches!(&h.words[i].low[..], "back" | "backed") && h.has(i + 1, &["up"]) {
            h.take(i + 1..i + 2);
        }
    }
    h.about = Mark::Place;
    let first_verb = moves.iter().chain(&copies).chain(&bins).chain(&puts).min().copied().unwrap_or(0);
    let puts_there = !puts.is_empty() && moves.is_empty() && bins.is_empty() || !copies.is_empty() && !puts.is_empty();

    // Where from, and where to.
    let mut into_here = false;
    let mut i = 0;
    while i < n {
        if !h.has(i, &PLACES) || h.words.get(i + 1).is_none_or(|w| w.used) {
            i += 1;
            continue;
        }
        let place = h.at(i).to_string();
        let end = h.end_of_name(i + 1);
        let spot = h.spot(i + 1, end);
        if place == "of" && !matches!(&spot, Spot::Is(p) if folders.is_there(p)) && !matches!(spot, Spot::Which(..)) {
            i += 1; // "contents of the folder"
            continue;
        }
        let to = match &place[..] {
            "to" | "into" | "onto" => true,
            "in" | "inside" | "within" | "on" => {
                // "Backup in Documents": a folder in another one.
                let nest = |inner: &Spot, sure: bool| match (inner, &spot) {
                    (Spot::New(name) | Spot::Which(name, _), Spot::Is(outer)) if !is_path(name) => {
                        let path = [&outer[..], &wide(&format!("\\{name}"))].concat();
                        (sure || folders.is_there(&path)).then_some(Spot::Is(path))
                    }
                    (Spot::Is(inner), Spot::Is(outer)) => {
                        let path = [&outer[..], &[92], name_of(inner)].concat();
                        folders.is_there(&path).then_some(Spot::Is(path))
                    }
                    _ => None,
                };
                // Only what stands right before it can be in it.
                let right_before = i > 0 && h.words[i - 1].used;
                if let Some(both) = (right_before && into != Spot::Unsaid).then(|| nest(&into, true)).flatten() {
                    (into, i) = (both, end);
                    h.take(i.min(end)..end);
                    let place_at = (0..end).rev().find(|&k| !h.words[k].used && h.has(k, &PLACES));
                    place_at.into_iter().for_each(|k| h.take(k..end));
                    continue;
                }
                if let Some(both) = (right_before && into == Spot::Unsaid && from != Spot::Unsaid).then(|| nest(&from, false)).flatten() {
                    h.take(i..end);
                    (from, i) = (both, end);
                    continue;
                }
                into == Spot::Unsaid && i > first_verb && verb != Some(Verb::Bin) && (puts_there || from != Spot::Unsaid)
            }
            _ => false,
        };
        into_here |= to && h.has(i + 1, &["this", "that", "here"]);
        let slot = if to { &mut into } else { &mut from };
        if *slot == Spot::Unsaid {
            *slot = spot;
            h.take(i..end);
        }
        i = end.max(i + 1);
    }

    // A folder without a word in front of it: "copy Downloads to D:\Backup", "this folder's contents".
    if from == Spot::Unsaid {
        for i in 0..n {
            if h.has(i, &["this", "these"]) || h.words[i].low.starts_with("this") && h.free(i) {
                let end = i + 1 + (h.words.get(i + 1).is_some_and(|w| !w.used && (w.low.starts_with("folder")))) as usize;
                if let Some(here) = folders.here().filter(|_| end > i + 1) {
                    from = Spot::Is(here);
                    h.take(i..end);
                    break;
                }
            }
            if !h.free(i) || h.has(i, &["file", "files"]) {
                continue;
            }
            let end = h.end_of_name(i);
            // "My old things" may be a name, "my" is none.
            if end == i + 1 && !h.words[i].quoted && FILLERS.contains(&&h.words[i].low[..]) {
                continue;
            }
            let spot = h.spot(i, end);
            // "Delete music" is about music and not about a folder.
            let kind = CALLED.iter().any(|c| c.0 == h.words[i].low);
            if matches!(&spot, Spot::Is(p) if folders.is_there(p)) && !(kind && verb == Some(Verb::Bin)) || matches!(spot, Spot::Which(..)) && !kind {
                from = spot;
                h.take(i..end);
                break;
            }
        }
    }

    // "Move photos here to Pictures", "copy Downloads here".
    if let Some(at) = folders.here()
        && let Some(i) = (0..n).find(|&i| h.has(i, &["here"]))
    {
        if from == Spot::Unsaid {
            from = Spot::Is(at);
            h.take(i..i + 1);
        } else if into == Spot::Unsaid {
            (into, into_here) = (Spot::Is(at), true);
            h.take(i..i + 1);
        }
    }

    // The second time "this folder" is said, another one is meant, and nobody can know which.
    if into_here && into == from {
        into = Spot::Unsaid;
    }

    // Which files.
    h.about = Mark::Which;
    let mut i = 0;
    while i < n {
        i = h.kinds(i, &mut auto.which, false).max(i + 1);
    }
    for i in 0..n {
        if h.has(i, &["files", "file"]) {
            auto.files = true;
            h.take(i..i + 1);
        }
    }
    // "Everything" chooses nothing, but it says which files, too. "All" only does before something.
    for i in (0..n).rev() {
        if h.has(i, &["everything", "anything", "contents", "content", "things", "stuff", "items"]) || h.has(i, &["all", "any"]) && h.words.get(i + 1).is_some_and(|w| w.mark.is_some_and(|m| m.0 == Mark::Which)) {
            h.take(i..i + 1);
        }
    }
    for pick in [&mut auto.which, &mut auto.not] {
        pick.ends.sort();
        pick.ends.dedup();
        pick.names.dedup();
    }
    // Only one way to look at names can be said again, and mixing them is hardly ever meant.
    if let Some(&(_, start)) = auto.which.names.first() {
        auto.which.names.iter_mut().for_each(|n| n.1 = start);
    }

    let verb_now = verb.unwrap_or(Verb::Move);
    auto.verb = verb_now;
    if !auto.has_no_choice() {
        auto.files = true;
    }
    auto.deep = deep.unwrap_or(verb_now == Verb::Copy) && !(verb_now == Verb::Move && auto.is_whole());
    if verb_now == Verb::Copy && !auto.deep {
        auto.files = true;
    }
    if verb_now == Verb::Bin {
        into = Spot::Unsaid;
    }
    let is_odd = |w: &Word| !w.used && (w.quoted || !FILLERS.contains(&&w.low[..]) && !matches!(&w.low[..], "to" | "at" | "with" | "for" | "by" | "itself" | "only" | "from" | "in" | "on" | "but" | "folder's" | "live" | "real" | "way" | "ones" | "arrived"));
    let odd: Vec<usize> = (0..n).filter(|&i| is_odd(&h.words[i])).collect();
    let marks = h.marks(text, &odd);
    let odd = odd.into_iter().map(|i| h.words[i].text.clone()).collect();
    Heard { verb, from, into, odd, marks, auto }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A made-up PC.
    pub struct Pc;

    const THERE: [&str; 12] = [r"C:\Me\Downloads", r"C:\Me\Documents", r"C:\Me\Pictures", r"C:\Me\Videos", r"C:\Me\Music", r"C:\Me\Desktop", r"D:\Backup", r"D:\Work\Bills", r"C:\Me\Documents\Bills", r"D:\Photos from Anna", r"D:\My Old Things", r"C:\Me\Documents\Taxes"];

    impl Folders for Pc {
        fn known(&self, name: &str) -> Option<Path> {
            KNOWN.contains(&name).then(|| THERE.iter().find(|t| t.to_lowercase().ends_with(&format!("me\\{name}"))).map(|t| wide(t))).flatten()
        }
        fn named(&self, name: &str) -> Vec<Path> {
            THERE.iter().filter(|t| t.rsplit('\\').next().is_some_and(|n| n.to_lowercase() == name)).map(|t| wide(t)).collect()
        }
        fn is_there(&self, path: &Path) -> bool {
            let path = String::from_utf16_lossy(path).to_lowercase();
            ["c:", "d:", "e:"].contains(&&path[..]) || THERE.iter().any(|t| t.to_lowercase() == path)
        }
        fn here(&self) -> Option<Path> {
            Some(wide(r"D:\Work"))
        }
        fn drive(&self, name: &str) -> Option<Path> {
            matches!(name, "usb" | "kingston").then(|| wide("E:"))
        }
    }

    /// What it says it understood, or what is missing.
    fn said(text: &str) -> String {
        let heard = hear(text, &Pc);
        let mut auto = heard.auto.clone();
        let mut open = Vec::new();
        for (spot, slot, name) in [(&heard.from, &mut auto.from, "from"), (&heard.into, &mut auto.into, "to")] {
            match spot {
                Spot::Is(path) => *slot = path.clone(),
                Spot::Which(phrase, all) => open.push(format!("which {phrase} of {} {name}", all.len())),
                Spot::New(phrase) => open.push(format!("new {phrase} {name}")),
                Spot::Unsaid if name == "to" && heard.verb == Some(Verb::Bin) => {}
                Spot::Unsaid => open.push(format!("no {name}")),
            }
        }
        if heard.verb.is_none() {
            open.push("no verb".into());
        }
        if !heard.odd.is_empty() {
            open.push(format!("odd {}", heard.odd.join(" ")));
        }
        if open.is_empty() { auto.say(false).replace(r"C:\Me\", "~") } else { open.join(", ") }
    }

    #[test]
    fn ordinary_sentences() {
        let mut wrong = Vec::new();
        for (text, meant) in [
            (r"Copy everything in Documents to D:\Backup every day", r#"Copy everything from "~Documents" to "D:\Backup" once a day"#),
            ("move photos here to Pictures", r#"Move photos from "D:\Work" to "~Pictures" as soon as they come"#),
            ("copy Downloads here", r#"Copy everything from "~Downloads" to "D:\Work" as soon as it comes"#),
            ("move photos from Downloads to Pictures", r#"Move photos from "~Downloads" to "~Pictures" as soon as they come"#),
            ("Move all the new pictures and videos in my downloads folder into the Pictures folder.", r#"Move photos and videos from "~Downloads" to "~Pictures" as soon as they come"#),
            ("downloads should always be automatically copied to backup", r#"Copy everything from "~Downloads" to "D:\Backup" as soon as it comes"#),
            ("this folder contents should be always atomtically copied to Backup", r#"Copy everything from "D:\Work" to "D:\Backup" as soon as it comes"#),
            ("when a video is downloaded on downloads it should go to (downloads/videos)", r#"Move videos from "~Downloads" to "~Downloads\videos" as soon as they come"#),
            ("whenever a pdf lands in Downloads, move it to Documents", r#"Move PDFs from "~Downloads" to "~Documents" as soon as they come"#),
            ("delete files in Downloads older than 30 days", r#"Delete files older than 30 days from "~Downloads" as soon as they come"#),
            ("Delete zips and installers from downloads after a week", r#"Delete zips and programs older than 7 days from "~Downloads" as soon as they come"#),
            ("throw away anything in downloads over 2 GB that is 3 months old", r#"Delete files over 2 GB older than 90 days from "~Downloads" as soon as they come"#),
            ("every night back up my documents to D:", r#"Copy everything from "~Documents" to "D:" every day at 21:00"#),
            ("back up Documents to the usb drive every friday at 6pm", r#"Copy everything from "~Documents" to "E:" every Friday at 18:00"#),
            ("copy Documents to Kingston on weekdays at 17:30", r#"Copy everything from "~Documents" to "E:" every weekday at 17:30"#),
            ("move PDFs with invoice or bill in the name from Downloads to Taxes", r#"Move PDFs with "invoice" or "bill" in the name from "~Downloads" to "~Documents\Taxes" as soon as they come"#),
            ("move files called report from downloads to documents", r#"Move files with "report" in the name from "~Downloads" to "~Documents" as soon as they come"#),
            (r#"move files whose name starts with "IMG" from Downloads to Pictures"#, r#"Move files whose name starts with "img" from "~Downloads" to "~Pictures" as soon as they come"#),
            ("Put the photos from Downloads in Pictures", r#"Move photos from "~Downloads" to "~Pictures" as soon as they come"#),
            ("keep a copy of Documents in D:\\Safe", r#"Copy everything from "~Documents" to "D:\Safe" as soon as it comes"#),
            ("move screenshots from Desktop to Pictures", r#"Move photos with "screenshot" in the name from "~Desktop" to "~Pictures" as soon as they come"#),
            ("Move everything except pdfs from Downloads to D:\\Backup every 2 hours", r#"Move files except PDFs from "~Downloads" to "D:\Backup" every 2 hours"#),
            ("copy .psd files and jpgs from Pictures to D:\\Backup without subfolders", r#"Copy .jpg files and .psd files from "~Pictures" to "D:\Backup" without subfolders as soon as they come"#),
            ("move word documents from Downloads to Documents", r#"Move .doc files and .docx files from "~Downloads" to "~Documents" as soon as they come"#),
            ("move mp3s in downloads to music including subfolders", r#"Move .mp3 files from "~Downloads" to "~Music" including subfolders as soon as they come"#),
            ("copy everything in Photos from Anna to backup", r#"Copy everything from "D:\Photos from Anna" to "D:\Backup" as soon as it comes"#),
            ("copy My Old Things to C:\\New things every 10 minutes", r#"Copy everything from "D:\My Old Things" to "C:\New things" every 10 minutes"#),
            ("mvoe vidoes form donwloads to videos", r#"Move videos from "~Downloads" to "~Videos" as soon as they come"#),
            ("move files from downloads to the recycle bin after 60 days", r#"Delete files older than 60 days from "~Downloads" as soon as they come"#),
            ("Copy documents from the last 7 days in Documents to Backup", r#"Copy documents newer than 7 days from "~Documents" to "D:\Backup" as soon as they come"#),
            ("move photos from Downloads to Trip in Pictures", r#"Move photos from "~Downloads" to "~Pictures\Trip" as soon as they come"#),
            ("copy pictures to backup", r#"Copy everything from "~Pictures" to "D:\Backup" as soon as it comes"#),
        ] {
            if said(text) != meant {
                wrong.push(format!("{text}\n  is    {}\n  meant {meant}", said(text)));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    #[test]
    fn what_is_not_clear_is_asked() {
        let mut wrong = Vec::new();
        for (text, open) in [
            ("", "no from, no to, no verb"),
            ("move photos to Pictures", "no from"),
            ("move photos from downloads", "no to"),
            ("copy Downloads to Bills", "which Bills of 2 to"),
            ("move zips from Downloads to Old Zips", "new Old Zips to"),
            ("copy everything from Downloads to zoo backup", "new zoo backup to"),
            ("move zips from Downloads to my old zips archive every day", "new old zips archive to"),
            ("copy photos from Downloads to Pictures here", "odd here"),
            ("this folder contents should be always automatically copied or moved to this folder", "no to, no verb"),
            ("rename photos from Downloads to Pictures", "no verb, odd rename"),
            ("never delete files in downloads older than 3 days", "odd never"),
            ("copy photos from Downloads to Pictures unless they are blurry", "odd unless blurry"),
            ("photos from Downloads to Pictures", "no verb"),
        ] {
            if said(text) != open {
                wrong.push(format!("{text}\n  is    {}\n  meant {open}", said(text)));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    #[test]
    fn it_understands_what_it_says() {
        let pick = |kinds, ends: &[&str], names: &[(&str, bool)]| Pick { kinds, ends: ends.iter().map(|e| e.to_string()).collect(), names: names.iter().map(|n| (n.0.into(), n.1)).collect() };
        let picks = [pick(0, &[], &[]), pick(1, &[], &[]), pick(0b1_1111_1111, &[], &[]), pick(DOCUMENTS, &["log", "psd"], &[]), pick(16, &[], &[]), pick(0, &["c"], &[("to do", false), ("every day", false)]), pick(3, &[], &[("img", true)])];
        let whens = [When::Comes, When::Every(1), When::Every(45), When::Every(60), When::Every(180), When::Every(1440), When::Every(10080), When::At { days: ALL_DAYS, hour: 0, minute: 0 }, When::At { days: WORK, hour: 9, minute: 5 }, When::At { days: WEEKEND, hour: 23, minute: 59 }, When::At { days: 0b010_0101, hour: 12, minute: 30 }];
        let places = [r"C:\Me\Downloads", r"D:\from here to there every day", "D:", r"\\SERVER\All of it", r"C:\50 MB, or more (old)", r"D:\Größe 😀"];
        let mut n = 0;
        for verb in [Verb::Move, Verb::Copy, Verb::Bin] {
            for which in &picks {
                for not in [pick(0, &[], &[]), pick(8, &["txt"], &[]), pick(0, &[], &[("secret", false)])] {
                    for (over, under, older, newer) in [(None, None, None, None), (Some(1_500_000), None, Some(30), None), (Some(7), Some(2_000_000_000), Some(1), Some(400))] {
                        for (files, deep) in [(false, true), (true, true), (true, false)] {
                            let (when, from, into) = (whens[n % whens.len()], places[n % places.len()], places[(n / 3 + 1) % places.len()]);
                            n += 1;
                            let mut auto = Auto { verb, which: which.clone(), not: not.clone(), over, under, older, newer, files, deep, from: wide(from), into: if verb == Verb::Bin { Path::new() } else { wide(into) }, when };
                            auto.files |= !auto.has_no_choice();
                            auto.deep &= !(verb == Verb::Move && auto.is_whole());
                            let text = auto.say(false);
                            let heard = hear(&text, &Pc);
                            assert_eq!(heard, hear(&text, &Nobody), "{text}");
                            let mut back = heard.auto.clone();
                            assert_eq!((heard.verb, &heard.odd), (Some(verb), &Vec::new()), "{text}");
                            let place = |spot: &Spot| if let Spot::Is(p) = spot { p.clone() } else { Path::new() };
                            (back.from, back.into) = (place(&heard.from), place(&heard.into));
                            assert_eq!(back, auto, "{text}");
                        }
                    }
                }
            }
        }
        assert!(n > 500);
    }

    /// Every piece that gets a colour, with the sign of what it is about in front.
    fn marked(text: &str) -> String {
        let letters = wide(text);
        let sign = |mark| match mark { Mark::Does => "!", Mark::Which => "#", Mark::Place => "@", Mark::When => "~", Mark::Odd => "?" };
        hear(text, &Pc).marks.into_iter().map(|(at, mark)| format!("{}{}", sign(mark), String::from_utf16_lossy(&letters[at]))).collect::<Vec<_>>().join(" | ")
    }

    #[test]
    fn every_word_that_counts_has_its_colour() {
        for (text, is) in [
            ("Copy everything in this folder to Backup every day at 18:00", "!Copy | #everything | @this folder | @Backup | ~every day at 18:00"),
            ("Move photos from Downloads to Pictures", "!Move | #photos | @Downloads | @Pictures"),
            ("move all pdf files older than 30 days from my downloads to D:\\Backup.", "!move | #all pdf files older than 30 days | @my downloads | @D:\\Backup"),
            ("Delete zips from Downloads", "!Delete | #zips | @Downloads"),
            ("send files with \"invoice\" in the name from downloads to documents", "!send | #files with \"invoice\" in the name | @downloads | @documents"),
            ("this folder contents should always be moved to pictures", "@this folder | #contents | !moved | @pictures"),
            ("back up documents to the usb once a week", "!back up | @documents | @usb | ~once a week"),
            ("move fluffy photos from downloads to pictures", "!move | ?fluffy | #photos | @downloads | @pictures"),
            ("\u{1F600} copy \u{201c}Photos from Anna\u{201d} to backup", "?\u{1F600} | !copy | @Photos from Anna | @backup"),
            ("copy from downloads, to backup", "!copy | @downloads | @backup"),
        ] {
            assert_eq!(marked(text), is, "{text}");
        }
        assert!(marked("").is_empty());
    }

    #[test]
    fn colours_never_lie_outside_the_text_or_over_each_other() {
        let whole: Vec<char> = "  Move  \u{1F4C1} \"Ä b\" (pdfs), from downloads to: “Photos from Anna” every 2 hours! not zips  ".chars().collect();
        for n in 0..=whole.len() {
            let text: String = whole[..n].iter().collect();
            let mut end = 0;
            for (at, _) in hear(&text, &Pc).marks {
                assert!(at.start >= end && at.start < at.end && at.end <= text.encode_utf16().count(), "{text}");
                end = at.end;
            }
        }
    }

    #[test]
    fn the_right_files_are_meant() {
        const DAY: u64 = 864_000_000_000;
        let now = 1000 * DAY;
        let takes = |text: &str, name: &str, size: u64, age: u64| hear(text, &Pc).auto.takes(name, size, now - age * DAY, now);
        assert!(takes("move photos from downloads to pictures", "A.JPG", 5, 0));
        assert!(!takes("move photos from downloads to pictures", "a.mp4", 5, 0));
        assert!(!takes("move everything from downloads to pictures", "film.mp4.crdownload", 5, 0));
        assert!(takes("delete files older than 30 days in downloads", "a.txt", 5, 31));
        assert!(!takes("delete files older than 30 days in downloads", "a.txt", 5, 29));
        assert!(takes("move pdfs with invoice in the name from downloads to taxes", "My INVOICE 3.pdf", 5, 0));
        assert!(!takes("move pdfs with invoice in the name from downloads to taxes", "invoice.docx", 5, 0));
        assert!(!takes("move everything except pdfs from downloads to backup", "a.pdf", 5, 0));
        assert!(!takes("move files over 1 mb from downloads to backup", "a.bin", 1_000_000, 0));
        assert!(takes("move files whose name starts with img from downloads to backup", "IMG_1.jpg", 1, 0));
        assert!(!takes("move files whose name starts with img from downloads to backup", "my img.jpg", 1, 0));
    }
}
