//! Finds words inside files: plain text, and the documents that are really a zip full of text.

use crate::names;
use crate::zip::Zip;
use std::fs;
use std::io::Read;
use std::ops::Range;
use std::path::Path;

/// Bigger files are left out, so one of them cannot hold up all the others.
pub const LARGEST: u64 = 20 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    Text,
    /// Newer documents of Word, Excel, PowerPoint and LibreOffice, and books.
    Document,
}

/// How to read a file with this name, or None if we cannot.
pub fn how(name: &str) -> Option<How> {
    let end = name.rsplit_once('.')?.1;
    if end.len() > 5 {
        return None;
    }
    match end.to_ascii_lowercase().as_str() {
        "txt" | "md" | "log" | "ini" | "json" | "xml" | "html" | "htm" | "css" | "js" | "ts" | "rs" | "py" | "c" | "h" | "cpp" | "cs" | "java" | "toml" | "yaml" | "yml" | "srt" | "csv" | "sql" | "sh" | "bat" | "cmd" | "ps1" | "tex" | "vcf" | "ics" | "eml" => Some(How::Text),
        "docx" | "docm" | "dotx" | "xlsx" | "xlsm" | "pptx" | "ppsx" | "odt" | "ods" | "odp" | "epub" => Some(How::Document),
        _ => None,
    }
}

/// What was typed, cut into words and made plain, as `holds` wants it.
pub fn plain(typed: &str) -> Vec<Vec<u8>> {
    typed.split_whitespace().map(simple).collect()
}

fn simple(text: &str) -> Vec<u8> {
    let mut plain = Vec::with_capacity(text.len());
    names::push_plain(&text.encode_utf16().collect::<Vec<_>>(), &mut plain);
    plain
}

fn has(text: &[u8], word: &[u8]) -> bool {
    let Some(&first) = word.first() else { return true };
    let mut from = 0;
    while let Some(at) = text[from..].iter().position(|&b| b == first) {
        if text[from + at..].starts_with(word) {
            return true;
        }
        from += at + 1;
    }
    false
}

/// Whether every one of the words is somewhere in the file. None if it could not be read.
pub fn holds(file: &Path, how: How, words: &[Vec<u8>]) -> Option<bool> {
    let text = match how {
        How::Text => decode(&fs::read(file).ok()?),
        How::Document => {
            let zip = Zip::open(file).ok()?;
            let mut all = String::new();
            for part in zip.all.iter().filter(|p| !p.folder && is_text_part(&p.path)) {
                let (mut bytes, mut far) = (Vec::new(), 0);
                let more = &mut |n: u64| {
                    far += n;
                    far < LARGEST * 4
                };
                if zip.unpack(part, &mut bytes, more).is_ok() {
                    strip(&String::from_utf8_lossy(&bytes), &mut all);
                    all.push('\n');
                }
            }
            all
        }
    };
    let text = simple(&text);
    Some(words.iter().all(|word| has(&text, word)))
}

/// How a file starts, for people who want to know what it is.
#[derive(Debug, Default, PartialEq)]
pub struct Start {
    /// An empty one stands between two parts.
    pub lines: Vec<String>,
    /// The file goes on after them.
    pub cut: bool,
}

/// So much is read of a file for people. It is more than anybody reads in a preview.
const ENOUGH: usize = 256 << 10;
/// A line that is longer than this ends in dots.
const LONGEST: usize = 2000;
/// Stands between two slides, until the lines are made.
const BREAK: char = '\u{1}';

/// The start of a file. None if it could not be read.
pub fn start(file: &Path, how: How) -> Option<Start> {
    let mut cut = false;
    let text = match how {
        How::Text => {
            let mut bytes = Vec::new();
            fs::File::open(file).ok()?.take(ENOUGH as u64 + 1).read_to_end(&mut bytes).ok()?;
            cut = bytes.len() > ENOUGH;
            bytes.truncate(ENOUGH);
            // The last letter may be cut in half.
            if let Err(half) = std::str::from_utf8(&bytes)
                && half.error_len().is_none()
            {
                bytes.truncate(half.valid_up_to());
            }
            decode(&bytes)
        }
        How::Document => {
            let zip = Zip::open(file).ok()?;
            let slide = |p: &crate::zip::Packed| match &p.path[..] {
                [a, b, name] if a == "ppt" && b == "slides" => name.strip_prefix("slide")?.strip_suffix(".xml")?.parse::<u32>().ok(),
                _ => None,
            };
            let mut parts: Vec<_> = zip.all.iter().filter(|p| !p.folder && (matches!(&p.path.join("/")[..], "word/document.xml" | "content.xml") || slide(p).is_some())).collect();
            parts.sort_unstable_by_key(|p| slide(p));
            let mut all = String::new();
            for part in parts {
                if all.len() > ENOUGH {
                    cut = true;
                    break;
                }
                let (mut bytes, mut far) = (Vec::new(), 0);
                let more = &mut |n: u64| {
                    far += n;
                    far < 4 << 20
                };
                // The start is enough, so it does not matter if the rest was left out.
                cut |= zip.unpack(part, &mut bytes, more).is_err();
                let mut marked = String::from_utf8_lossy(&bytes).into_owned();
                for end in ["</w:p>", "</a:p>", "</text:p>", "</text:h>"] {
                    marked = marked.replace(end, &format!("\n{end}"));
                }
                strip(&marked, &mut all);
                all.extend(['\n', BREAK, '\n']);
            }
            all
        }
    };
    let mut lines: Vec<String> = Vec::new();
    for line in text.trim_start_matches('\u{FEFF}').lines() {
        // Documents are full of empty lines that nobody sees there.
        let gap = how == How::Text || line.contains(BREAK);
        // How far a line is moved in says what belongs together, in code and in lists.
        let deep: usize = line.chars().take_while(|c| c.is_whitespace()).map(|c| if c == '\t' { 4 } else { 1 }).sum();
        let mut words = line.split_whitespace().collect::<Vec<_>>().join(" ").chars().filter(|c| !c.is_control()).take(LONGEST + 1).collect::<String>();
        if words.is_empty() {
            if gap && lines.last().is_some_and(|l| !l.is_empty()) {
                lines.push(String::new());
            }
            continue;
        }
        if words.chars().count() > LONGEST {
            words.pop();
            words.push('…');
        }
        lines.push(if how == How::Text { " ".repeat(deep.min(24)) + &words } else { words });
    }
    if cut && lines.len() > 1 {
        lines.pop(); // it may only be half of one
    }
    while lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    Some(Start { lines, cut })
}

/// The first line that has all of these words, or else the first one that has any of them.
pub fn first(lines: &[String], words: &[Vec<u8>]) -> Option<usize> {
    let mut any = None;
    for (n, line) in lines.iter().enumerate() {
        let line = simple(line);
        let there = words.iter().filter(|word| has(&line, word)).count();
        if there > 0 && there == words.len() {
            return Some(n);
        }
        if there > 0 && any.is_none() {
            any = Some(n);
        }
    }
    any
}

/// Where these words are in a line, from the first to the last. They never overlap.
pub fn places(line: &[u16], words: &[Vec<u8>]) -> Vec<Range<usize>> {
    // The plain form, and which letter each byte of it came from.
    let (mut plain, mut from) = (Vec::new(), Vec::new());
    let mut at = 0;
    while at < line.len() {
        let long = if (0xD800..0xDC00).contains(&line[at]) && at + 1 < line.len() { 2 } else { 1 };
        names::push_plain(&line[at..at + long], &mut plain);
        from.resize(plain.len(), at);
        at += long;
    }
    let mut all: Vec<Range<usize>> = Vec::new();
    for word in words.iter().filter(|w| !w.is_empty()) {
        for n in 0..(plain.len() + 1).saturating_sub(word.len()) {
            if plain[n..].starts_with(word) {
                let last = from[n + word.len() - 1];
                all.push(from[n]..from[n + word.len()..].iter().copied().find(|&f| f > last).unwrap_or(line.len()));
            }
        }
    }
    all.sort_unstable_by_key(|r| r.start);
    all.dedup_by(|next, one| {
        let joined = next.start <= one.end;
        if joined {
            one.end = one.end.max(next.end);
        }
        joined
    });
    all
}

/// The parts of a document that hold what people wrote in it.
fn is_text_part(path: &[String]) -> bool {
    let name = path.last().map_or("", String::as_str);
    match path.first().map_or("", String::as_str) {
        "word" => path.len() == 2 && ["document", "header", "footer", "footnotes", "endnotes", "comments"].iter().any(|n| name.starts_with(n)) && name.ends_with(".xml"),
        "xl" => name == "sharedStrings.xml" || (path.len() == 3 && path[1] == "worksheets" && name.ends_with(".xml")),
        "ppt" => path.len() == 3 && (path[1] == "slides" || path[1] == "notesSlides") && name.ends_with(".xml"),
        "content.xml" => true,
        _ => name.ends_with(".xhtml") || name.ends_with(".html"),
    }
}

/// Files say with their first letters how they are written, or not at all.
fn decode(bytes: &[u8]) -> String {
    let wide = |bytes: &[u8], from: fn([u8; 2]) -> u16| String::from_utf16_lossy(&bytes.as_chunks::<2>().0.iter().map(|&c| from(c)).collect::<Vec<_>>());
    match bytes {
        [0xFF, 0xFE, rest @ ..] => wide(rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => wide(rest, u16::from_be_bytes),
        _ => match std::str::from_utf8(bytes) {
            Ok(text) => text.into(),
            // The way of older Western files: every byte is a letter.
            Err(_) => bytes.iter().map(|&b| b as char).collect(),
        },
    }
}

/// Takes the marks out and leaves the words. Only the end of a line or a cell counts as a space, because one word may
/// be written in several pieces.
fn strip(marked: &str, out: &mut String) {
    let mut rest = marked;
    while let Some(at) = rest.find('<') {
        letters(&rest[..at], out);
        let Some(end) = rest[at..].find('>') else { return };
        let mark = rest[at + 1..at + end].trim_end_matches('/');
        let name = mark.trim_start_matches('/').split([' ', '\t', '\n', '\r']).next().unwrap_or("");
        let short = name.rsplit(':').next().unwrap_or(name);
        if matches!(short, "p" | "h" | "br" | "tab" | "line-break" | "s" | "si" | "c" | "v" | "li" | "td" | "tr" | "div" | "table-cell" | "h1" | "h2" | "h3" | "h4" | "title") {
            out.push(' ');
        }
        rest = &rest[at + end + 1..];
    }
    letters(rest, out);
}

/// Some letters are written with a name or a number.
fn letters(text: &str, out: &mut String) {
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let end = rest.bytes().take(12).position(|b| b == b';');
        let letter = end.and_then(|end| match &rest[1..end] {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            other => {
                let number = other.strip_prefix('#')?;
                let number = number.strip_prefix(['x', 'X']).map_or_else(|| number.parse().ok(), |hex| u32::from_str_radix(hex, 16).ok())?;
                char::from_u32(number)
            }
        });
        match (letter, end) {
            (Some(letter), Some(end)) => {
                out.push(letter);
                rest = &rest[end + 1..];
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_and_letters() {
        let mut out = String::new();
        strip(r#"<w:p><w:r><w:t>Gar</w:t></w:r><w:r><w:t xml:space="preserve">den &amp; caf&#233;</w:t></w:r></w:p><w:p/><b>& so</b> <broken"#, &mut out);
        assert_eq!(out.split_whitespace().collect::<Vec<_>>(), ["Garden", "&", "café", "&", "so"]);
    }

    #[test]
    fn where_words_are() {
        let find = |line: &str, typed: &str| -> Vec<String> {
            let line: Vec<u16> = line.encode_utf16().collect();
            places(&line, &plain(typed)).into_iter().map(|r| String::from_utf16_lossy(&line[r])).collect()
        };
        assert_eq!(find("The Café, the CAFE and 😀 cafés", "cafe"), ["Café", "CAFE", "café"]);
        assert_eq!(find("garden", "gard den"), ["garden"]);
        assert_eq!(find("garden", "tree"), [""; 0]);
        assert_eq!(find("ab", "abc"), [""; 0]);
        assert_eq!(find("", "a"), [""; 0]);
        let lines = ["one", "", "two one", "two"].map(String::from);
        assert_eq!((first(&lines, &plain("two one")), first(&lines, &plain("two six")), first(&lines, &plain("six"))), (Some(2), Some(2), None));
    }

    #[test]
    fn how_files_start() {
        let file = std::env::temp_dir().join(format!("speed start {}.txt", std::process::id()));
        let read = |text: &str| {
            fs::write(&file, text).unwrap();
            start(&file, How::Text).unwrap()
        };
        let all = read("\u{FEFF}\r\nOne  two\r\n\r\n\r\n\tin\r\nlast\r\n\r\n");
        assert_eq!((all.lines, all.cut), (["One two", "", "    in", "last"].map(String::from).to_vec(), false));
        assert_eq!(read(""), Start::default());
        let long = read(&"x".repeat(3000));
        assert!(!long.cut && long.lines[0].chars().count() == LONGEST + 1 && long.lines[0].ends_with('…'));
        let many = read(&"é line\n".repeat(60_000));
        assert!(many.cut && many.lines.len() > 20_000 && many.lines.iter().all(|l| l == "é line"));
        fs::remove_file(&file).unwrap();
        assert_eq!(start(&file, How::Text), None);
    }

    #[test]
    fn words_in_files() {
        assert_eq!((how("a.TXT"), how("b.docx"), how("c.pdf"), how("none")), (Some(How::Text), Some(How::Document), None, None));
        let file = std::env::temp_dir().join(format!("speed words {}.txt", std::process::id()));
        let find = |bytes: &[u8], typed: &str| {
            fs::write(&file, bytes).unwrap();
            holds(&file, How::Text, &plain(typed)).unwrap()
        };
        assert!(find("The Café in the garden".as_bytes(), "GARDEN cafe"));
        assert!(!find("The Café in the garden".as_bytes(), "garden tree"));
        let wide: Vec<u8> = [0xFF, 0xFE].into_iter().chain("Übung macht".encode_utf16().flat_map(u16::to_le_bytes)).collect();
        assert!(find(&wide, "ubung"));
        assert!(find(b"caf\xE9 old", "cafe old"));
        assert!(find(b"aab", "ab") && !find(b"", "a"));
        fs::remove_file(&file).unwrap();
        assert_eq!(holds(&file, How::Text, &plain("a")), None);
    }
}
