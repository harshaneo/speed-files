//! What is kept between starts, next to the chosen look: the list of the drives, and the tabs. It only holds what this
//! person can see on this PC anyway, in a folder that is theirs, and it can be thrown away at any time.

use std::fs;
use std::path::PathBuf;

use crate::kinds::LABELS;
use crate::page::{Filter, SINCE, SIZES, SOUGHT, Search, Sort};
use crate::shape::Shape;
use speed_window::wide;

const LIST: &str = "Speed Files list.bin";
const WISHES: &str = "Speed Files places.txt";
/// The first line. The number goes up when the lines below it change.
const HEAD: &str = "Speed Files places 1";

/// What the person set up: whether hidden things show, and the folders kept on This PC.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wishes {
    pub hidden: bool,
    pub pins: Vec<Vec<u16>>,
    /// The folders with a shape of their own, and those in them that have another one again.
    pub shapes: Vec<(Vec<u16>, Shape)>,
    /// The things with a colour label, and searches to use again.
    pub labels: Vec<(Vec<u16>, u8)>,
    pub searches: Vec<Search>,
    /// The parts of the side panel that are closed.
    pub folded: [bool; 2],
    /// Nothing is remembered about what goes away. See `diary.rs`.
    pub forgets: bool,
    /// The safety net is on.
    pub net: bool,
}

/// More folders than this are not remembered. The oldest go first.
const SHAPES: usize = 300;

/// More labels than this are not remembered.
pub const MOST_LABELS: usize = 5000;

fn sorts() -> impl Iterator<Item = (Sort, &'static str)> {
    std::iter::once((Sort::Best, "best")).chain(Sort::WORDS)
}

/// Everything about a search in one line. What was typed comes last.
fn pack_search(s: &Search) -> Vec<u16> {
    let f = s.filter;
    let kind = SOUGHT.iter().find(|k| k.0 == f.kind).map_or("", |k| k.1);
    let time = SINCE.iter().find(|t| t.0 == f.time).map_or("", |t| t.1);
    let sort = sorts().find(|k| k.0 == s.sort).map_or("", |k| k.1);
    let head = format!("search\t{sort}\t{kind}\t{time}\t{}\t{}\t", f.size, if f.inside { "inside" } else { "names" });
    [&wide(&head)[..], &s.at, &[9], &s.typed].concat()
}

/// None if it is not whole. Then nothing is better than a search for something else.
fn unpack_search(line: &[u16]) -> Option<Search> {
    let words: Vec<&[u16]> = line.splitn(8, |&c| c == 9).collect();
    let [_, sort, kind, time, size, inside, at, typed] = words[..] else { return None };
    let is = |word: &[u16], text: &str| *word == wide(text);
    let size = String::from_utf16(size).ok()?.parse().ok().filter(|n| SIZES.iter().any(|s| s.0 == *n))?;
    if typed.is_empty() || typed.contains(&0) || !(at.is_empty() || matches!(at, [_, 58, ..]) && !at.contains(&0)) {
        return None;
    }
    let filter = Filter { kind: SOUGHT.iter().find(|k| is(kind, k.1))?.0, time: SINCE.iter().find(|t| is(time, t.1))?.0, size, inside: is(inside, "inside"), here: !at.is_empty() };
    Some(Search { at: at.to_vec(), typed: typed.to_vec(), filter, sort: sorts().find(|s| is(sort, s.1))?.0 })
}

const FORGETS: &str = "forget what is gone";
const NET: &str = "safety net";
const FOLDED: [&str; 2] = ["closed do", "closed go"];

fn word(shape: Shape) -> &'static str {
    match shape {
        Shape::Tiles => "tiles",
        Shape::List => "list",
        Shape::Big => "big",
        Shape::One => "one",
    }
}

impl Wishes {
    fn pack(&self) -> Vec<u16> {
        let mut text = wide(HEAD);
        if self.hidden {
            text.extend(wide("\r\nhidden"));
        }
        if self.forgets {
            text.extend(wide(&format!("\r\n{FORGETS}")));
        }
        if self.net {
            text.extend(wide(&format!("\r\n{NET}")));
        }
        for (folded, word) in self.folded.iter().zip(FOLDED) {
            if *folded {
                text.extend(wide(&format!("\r\n{word}")));
            }
        }
        for pin in &self.pins {
            text.extend(wide("\r\nfolder\t"));
            text.extend(pin);
        }
        for search in &self.searches {
            text.extend(wide("\r\n"));
            text.extend(pack_search(search));
        }
        for (path, label) in &self.labels[self.labels.len().saturating_sub(MOST_LABELS)..] {
            text.extend(wide(&format!("\r\nlabel {}\t", LABELS[*label as usize].name.to_lowercase())));
            text.extend(path);
        }
        for (path, shape) in &self.shapes[self.shapes.len().saturating_sub(SHAPES)..] {
            text.extend(wide(&format!("\r\n{}\t", word(*shape))));
            text.extend(path);
        }
        text
    }

    fn unpack(text: &[u16]) -> Option<Wishes> {
        let mut lines = text.split(|&c| c == 10).map(|l| l.strip_suffix(&[13]).unwrap_or(l));
        if lines.next()? != wide(HEAD) {
            return None;
        }
        let mut wishes = Wishes::default();
        for line in lines {
            wishes.hidden |= line == wide("hidden");
            wishes.forgets |= line == wide(FORGETS);
            wishes.net |= line == wide(NET);
            for (folded, word) in wishes.folded.iter_mut().zip(FOLDED) {
                *folded |= line == wide(word);
            }
            if let Some(pin) = line.strip_prefix(&wide("folder\t")[..])
                && matches!(pin, [_, 58, 92, _, ..] | [92, 92, _, ..])
                && !pin.contains(&0)
            {
                wishes.pins.push(pin.to_vec());
            }
            if line.starts_with(&wide("search\t")) {
                wishes.searches.extend(unpack_search(line));
            }
            if line.starts_with(&wide("label ")) {
                for (n, label) in LABELS.iter().enumerate() {
                    if let Some(path) = line.strip_prefix(&wide(&format!("label {}\t", label.name.to_lowercase()))[..])
                        && matches!(path, [_, 58, 92, _, ..])
                        && !path.contains(&0)
                    {
                        wishes.labels.push((path.to_vec(), n as u8));
                    }
                }
            }
            for shape in Shape::ALL {
                if let Some(path) = line.strip_prefix(&wide(&format!("{}\t", word(shape)))[..])
                    && matches!(path, [_, 58, ..] | [92, 92, _, ..] | [42, _, ..])
                    && !path.contains(&0)
                {
                    wishes.shapes.push((path.to_vec(), shape));
                }
            }
        }
        Some(wishes)
    }

    pub fn load() -> Wishes {
        let text = read(WISHES).map(|bytes| bytes.as_chunks::<2>().0.iter().map(|&c| u16::from_le_bytes(c)).collect::<Vec<u16>>());
        text.and_then(|t| Wishes::unpack(t.strip_prefix(&[0xFEFF])?)).unwrap_or_default()
    }

    pub fn keep(&self) -> bool {
        write(WISHES, &std::iter::once(0xFEFF).chain(self.pack()).flat_map(u16::to_le_bytes).collect::<Vec<u8>>())
    }
}

fn file(name: &str) -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("speed.exe").join(name))
}

/// Where one of our files is, in a folder that is there.
pub fn place(name: &str) -> Option<PathBuf> {
    let at = file(name)?;
    fs::create_dir_all(at.parent()?).ok()?;
    Some(at)
}

pub fn read(name: &str) -> Option<Vec<u8>> {
    fs::read(file(name)?).ok()
}

/// When one of our files was written last.
pub fn changed(name: &str) -> Option<std::time::SystemTime> {
    fs::metadata(file(name)?).ok()?.modified().ok()
}

/// The old one stays until the new one is whole, whatever happens in between.
pub fn write(name: &str, bytes: &[u8]) -> bool {
    let Some(file) = file(name) else { return false };
    let new = file.with_extension(format!("{}.new", std::process::id()));
    let _ = file.parent().map(fs::create_dir_all);
    let done = fs::write(&new, bytes).and_then(|()| fs::rename(&new, &file));
    if done.is_err() {
        let _ = fs::remove_file(&new);
    }
    done.is_ok()
}

/// The lists of drives that can be pulled out, by the serial number of each. Those that were not here for long go.
const MOST_STICKS: usize = 8;

fn stick(serial: u32) -> String {
    format!("Speed Files drive {serial:08x}.bin")
}

/// All of them, the one that was here last first.
fn sticks() -> Vec<PathBuf> {
    let Some(folder) = file(LIST).and_then(|f| Some(f.parent()?.to_path_buf())) else { return Vec::new() };
    let is_one = |name: &str| name.strip_prefix("Speed Files drive ").and_then(|n| n.strip_suffix(".bin")).is_some_and(|n| n.len() == 8 && u32::from_str_radix(n, 16).is_ok());
    let mut all: Vec<_> = fs::read_dir(folder).into_iter().flatten().flatten().filter(|f| f.file_name().to_str().is_some_and(is_one)).map(|f| (f.metadata().and_then(|m| m.modified()).ok(), f.path())).collect();
    all.sort_by(|a, b| b.cmp(a));
    all.into_iter().map(|f| f.1).collect()
}

pub fn load_stick(serial: u32) -> Option<Vec<u8>> {
    read(&stick(serial))
}

/// The lists of all of them, by their serial numbers.
pub fn all_sticks() -> Vec<(u32, Vec<u8>)> {
    let serial = |file: &PathBuf| u32::from_str_radix(file.file_stem()?.to_str()?.rsplit(' ').next()?, 16).ok();
    sticks().into_iter().filter_map(|file| Some((serial(&file)?, fs::read(&file).ok()?))).collect()
}

pub fn save_stick(serial: u32, list: &[u8]) -> bool {
    let done = write(&stick(serial), list);
    sticks().iter().skip(MOST_STICKS).for_each(|old| {
        let _ = fs::remove_file(old);
    });
    done
}

pub fn forget_sticks() {
    sticks().iter().for_each(|old| {
        let _ = fs::remove_file(old);
    });
}

pub fn remove(name: &str) {
    if let Some(file) = file(name) {
        let _ = fs::remove_file(file);
    }
}

/// Where the list of the drives is.
pub fn list_file() -> Option<PathBuf> {
    file(LIST)
}

pub fn load() -> Option<Vec<u8>> {
    read(LIST)
}

pub fn save(list: &[u8]) -> bool {
    write(LIST, list)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wishes() {
        let some = Wishes { hidden: true, pins: vec![wide(r"C:\Work\මගේ 😀"), wide(r"\\server\share")], shapes: vec![(wide("D:"), Shape::Big), (wide(r"D:\Old"), Shape::List), (wide("*found"), Shape::Tiles), (wide(r"D:\Old\Photos"), Shape::One)], folded: [false, true], forgets: true, net: true,
            labels: vec![(wide(r"C:\Work\plan.txt"), 0), (wide(r"D:\Old"), 5)],
            searches: vec![
                Search { at: Vec::new(), typed: wide("tax\t2026"), filter: Filter { kind: Some(crate::page::Sought::Paper), time: Some(crate::page::Since::Year), size: 1_000_000, inside: false, here: false }, sort: Sort::Oldest },
                Search { at: wide(r"C:\Work"), typed: wide("මගේ"), filter: Filter { inside: true, here: true, ..Filter::default() }, sort: Sort::Best },
            ],
        };
        assert_eq!(some.searches[0].name(), wide("\u{201c}tax\t2026\u{201d}, documents, last 12 months, over 1 MB"));
        assert_eq!(some.searches[1].name(), wide("\u{201c}මගේ\u{201d}, inside files, in Work"));
        for odd in ["search\tbest\tAny kind", "search\tbest\tCats\tAny time\t0\tnames\t\tx", "search\tbest\tAny kind\tAny time\t0\tnames\t\t", "label pink\tC:\\a", "label red\ta"] {
            assert_eq!(Wishes::unpack(&wide(&format!("{HEAD}\r\n{odd}"))), Some(Wishes::default()), "{odd}");
        }
        assert_eq!(Wishes::unpack(&some.pack()), Some(some));
        assert_eq!(Wishes::unpack(&wide(&format!("{HEAD}\r\nfolder\tC:relative\r\nfolder\t"))), Some(Wishes::default()));
        assert_eq!(Wishes::unpack(&[]), None);
    }
}
