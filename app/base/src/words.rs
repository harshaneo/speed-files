//! Finds words inside files: plain text, and every kind of document that we can read.

use crate::{office, pdf};
use crate::names;
use crate::zip::Zip;
use std::fs;
use std::io::Read;
use std::ops::Range;
use std::path::Path;

/// Bigger ones are left out, so one of them cannot hold up all the others. Of some documents only the small part with
/// the words is read, so those may be bigger.
const LARGEST: u64 = 20 << 20;
const LARGEST_DOCUMENT: u64 = 150 << 20;
const LARGEST_ZIPPED: u64 = 1 << 30;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum How {
    Text,
    /// PDFs, documents of all office apps, old and new, books and mails. What it really is, it says at its start.
    Document,
}

/// Documents that are a zip full of text.
const ZIPPED: &str = " docx docm dotx dotm xlsx xlsm xltx xltm xlsb pptx pptm ppsx ppsm potx potm odt ods odp odg ott ots otp epub vsdx vsdm vstx xps oxps hwpx pages numbers key ";
const DOCUMENTS: &str = " pdf doc dot wbk xls xlt xlm ppt pps pot rtf wps wri msg eml mht mhtml mobi azw azw3 prc one pub fb2 ";
const TEXTS: &str = " txt md log ini json xml html htm css js ts rs py c h cpp cs java toml yaml yml srt csv sql sh bat cmd ps1 tex vcf ics tsv rst adoc org go rb php swift kt kts scala lua pl pm r m mm hpp hh cc cxx vb vbs psm1 psd1 jsx tsx mjs cjs vue svelte scss sass less svg xsl xsd xhtml rss atom opml gpx kml cfg conf config properties env reg inf nfo diff patch bib sty cls ipynb jsonl ndjson geojson asm s dart ex exs erl hs clj jl groovy gradle cmake mk sln csproj vcxproj resx xaml url vtt ass sub lrc m3u m3u8 cue fodt fods fodp ldif po pot lisp el pas f90 proto graphql tf tfvars lock text markdown asc ";

fn stands_in(list: &str, end: &str) -> bool {
    let mut rest = list;
    while let Some(at) = rest.find(end) {
        if rest[..at].ends_with(' ') && rest[at + end.len()..].starts_with(' ') {
            return true;
        }
        rest = &rest[at + end.len()..];
    }
    false
}

/// How to read a file with this name, or None if we cannot.
pub fn how(name: &str) -> Option<How> {
    let end = name.rsplit_once('.')?.1;
    if end.is_empty() || end.len() > 10 || !end.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return None;
    }
    let end = end.to_ascii_lowercase();
    match () {
        _ if stands_in(DOCUMENTS, &end) || stands_in(ZIPPED, &end) => Some(How::Document),
        _ if stands_in(TEXTS, &end) => Some(How::Text),
        _ => None,
    }
}

/// Whether a file with this name and this size is looked into when somebody looks for words.
pub fn worth(name: &str, size: u64) -> bool {
    size > 0
        && match how(name) {
            Some(How::Text) => size <= LARGEST,
            Some(How::Document) => size <= if name.rsplit_once('.').is_some_and(|n| stands_in(ZIPPED, &n.1.to_ascii_lowercase())) { LARGEST_ZIPPED } else { LARGEST_DOCUMENT },
            None => false,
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
    let text = simple(&text_of(file, how, false)?);
    Some(words.iter().all(|word| has(&text, word)))
}

/// Every word of a file, to compare it with another one. A sheet is read cell by cell, as people see it.
pub fn whole(file: &Path, how: How) -> Option<String> {
    text_of(file, how, true)
}

/// What stands in the cells of a sheet. Words stand in a list of their own, and the cells only have their numbers.
fn cells(sheet: &str, shared: &[String], out: &mut String) {
    for cell in sheet.split("<c").skip(1).filter(|c| c.starts_with([' ', '>'])) {
        let Some((mark, rest)) = cell.split_once('>') else { continue };
        if mark.ends_with('/') {
            continue; // an empty one
        }
        let inside = rest.split("</c>").next().unwrap_or("");
        let value = inside.split_once("<v>").map_or("", |v| v.1.split("</v>").next().unwrap_or(""));
        if mark.contains("t=\"s\"") {
            out.push_str(value.trim().parse::<usize>().ok().and_then(|n| shared.get(n)).map_or("", String::as_str));
        } else if value.is_empty() {
            strip(inside, out);
        } else {
            letters(value, out);
        }
        out.push(' ');
    }
}

fn text_of(file: &Path, how: How, by_cell: bool) -> Option<String> {
    Some(match how {
        How::Text => decode(&fs::read(file).ok()?),
        How::Document if is_zip(file)? => {
            let zip = Zip::open(file).ok()?;
            let mut all = String::new();
            let mut shared = Vec::new();
            let list = |p: &crate::zip::Packed| matches!(&p.path[..], [a, b] if a == "xl" && b == "sharedStrings.xml");
            let sheet = |p: &crate::zip::Packed| matches!(&p.path[..], [a, b, c] if a == "xl" && b == "worksheets" && c.ends_with(".xml"));
            let mut parts: Vec<_> = zip.all.iter().filter(|p| !p.folder).collect();
            if by_cell {
                // The list of words is needed before the cells.
                parts.sort_by_key(|p| !list(p));
            }
            for part in parts {
                let read = part_of(&part.path);
                if read == Part::Nothing {
                    continue;
                }
                let (mut bytes, mut far) = (Vec::new(), 0);
                let more = &mut |n: u64| {
                    far += n;
                    far < LARGEST * 4
                };
                if zip.unpack(part, &mut bytes, more).is_ok() {
                    match read {
                        _ if by_cell && list(part) => {
                            let text = decode(&bytes);
                            shared = text.split("<si>").skip(1).map(|one| {
                                let mut words = String::new();
                                strip(one.split("</si>").next().unwrap_or(""), &mut words);
                                words
                            }).collect();
                        }
                        _ if by_cell && sheet(part) => cells(&decode(&bytes), &shared, &mut all),
                        Part::Apple => office::apple(&bytes, &mut all),
                        Part::Loose => office::loose(&bytes, &mut all),
                        Part::Page => said(&String::from_utf8_lossy(&bytes), "UnicodeString=\"", &mut all),
                        _ => strip(&decode(&bytes), &mut all),
                    }
                    all.push('\n');
                }
            }
            all
        }
        How::Document => document(&fs::read(file).ok()?, file, usize::MAX)?.0,
    })
}

/// Whether it is a document made of many files. None if it cannot be read at all.
fn is_zip(file: &Path) -> Option<bool> {
    let mut start = Vec::new();
    fs::File::open(file).ok()?.take(4).read_to_end(&mut start).ok()?;
    Some(start == *b"PK\x03\x04")
}

/// The words of a document that is one single file, and whether there are more than `enough`. The ending is not
/// trusted: many a "doc" is something else.
fn document(data: &[u8], file: &Path, enough: usize) -> Option<(String, bool)> {
    let mut out = String::new();
    let end = file.extension().map_or(String::new(), |e| e.to_string_lossy().to_ascii_lowercase());
    let start = data.trim_ascii_start();
    if data[..data.len().min(1029)].windows(5).any(|w| w == b"%PDF-") {
        let cut = pdf::read(data, enough, &mut out)?;
        return Some((out, cut));
    }
    if data.starts_with(&office::START) {
        office::read(data, &mut out)?;
    } else if start.starts_with(b"{\\rtf") {
        office::rich(data, &mut out);
    } else if data.get(60..68).is_some_and(|kind| kind == b"BOOKMOBI" || kind == b"TEXtREAd") {
        office::book(data, &mut out)?;
    } else if matches!(&end[..], "eml" | "mht" | "mhtml") {
        office::mail(data, 8, &mut out);
    } else if matches!(&end[..], "one" | "wri") {
        office::loose(data, &mut out);
    } else if data.iter().take(4096).any(|&b| b == 0) && !data.starts_with(&[0xFF, 0xFE]) && !data.starts_with(&[0xFE, 0xFF]) {
        return None; // nothing that anybody could read
    } else {
        // Many apps write a page for browsers and call it "doc" or "xls".
        let text = decode(data);
        if start.starts_with(b"<") || start.starts_with(b"\xEF\xBB\xBF<") { strip(&lines_marked(&text), &mut out) } else { out = text }
    }
    let cut = out.len() > enough;
    if cut {
        out.truncate(out.floor_char_boundary(enough));
    }
    Some((out, cut))
}

/// Everything that is given as this value, one after the other.
fn said(marked: &str, name: &str, out: &mut String) {
    for part in marked.split(name).skip(1) {
        letters(part.split('"').next().unwrap_or(""), out);
        out.push(' ');
    }
}

/// Puts the end of a line where a paragraph ends.
fn lines_marked(marked: &str) -> String {
    let mut marked = marked.to_string();
    for end in ["</w:p>", "</a:p>", "</text:p>", "</text:h>", "</p>", "</div>", "</li>", "</tr>", "</h1>", "</h2>", "</h3>", "<br>", "<br/>"] {
        marked = marked.replace(end, &format!("\n{end}"));
    }
    marked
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
        How::Document if !is_zip(file)? => {
            let size = fs::metadata(file).ok()?.len();
            let (text, more) = if size <= LARGEST_DOCUMENT { document(&fs::read(file).ok()?, file, ENOUGH)? } else { return None };
            cut = more;
            text
        }
        How::Document => {
            let zip = Zip::open(file).ok()?;
            let slide = |p: &crate::zip::Packed| match &p.path[..] {
                [a, b, name] if a == "ppt" && b == "slides" => name.strip_prefix("slide")?.strip_suffix(".xml")?.parse::<u32>().ok(),
                _ => None,
            };
            let mut parts: Vec<_> = zip.all.iter().filter(|p| !p.folder && (matches!(&p.path.join("/")[..], "word/document.xml" | "content.xml" | "Contents/section0.xml") || slide(p).is_some())).collect();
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
                strip(&lines_marked(&String::from_utf8_lossy(&bytes)), &mut all);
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

#[derive(Clone, Copy, PartialEq)]
enum Part {
    Nothing,
    Marked,
    /// The words are in values and not between the marks.
    Page,
    Loose,
    Apple,
}

/// How to read a part of a document that holds what people wrote in it.
fn part_of(path: &[String]) -> Part {
    let name = path.last().map_or("", String::as_str);
    let xml = name.ends_with(".xml");
    let text = match path.first().map_or("", String::as_str) {
        "word" => path.len() == 2 && xml && ["document", "header", "footer", "footnotes", "endnotes", "comments"].iter().any(|n| name.starts_with(n)),
        "xl" if name == "sharedStrings.bin" => return Part::Loose,
        "xl" => name == "sharedStrings.xml" || name == "workbook.xml" || name.starts_with("comments") && xml || path.len() == 3 && path[1] == "worksheets" && xml,
        "ppt" => path.len() == 3 && matches!(&path[1][..], "slides" | "notesSlides" | "comments" | "diagrams") && xml,
        "visio" => path.len() == 3 && path[1] == "pages" && xml,
        "Contents" => name.starts_with("section") && xml,
        "content.xml" => true,
        _ if name.ends_with(".iwa") => return Part::Apple,
        _ if name.ends_with(".fpage") => return Part::Page,
        _ => name.ends_with(".xhtml") || name.ends_with(".html") || name.ends_with(".htm"),
    };
    if text { Part::Marked } else { Part::Nothing }
}

/// Files say with their first letters how they are written, or not at all.
pub(crate) fn decode(bytes: &[u8]) -> String {
    let wide = |bytes: &[u8], from: fn([u8; 2]) -> u16| String::from_utf16_lossy(&bytes.as_chunks::<2>().0.iter().map(|&c| from(c)).collect::<Vec<_>>());
    match bytes {
        [0xFF, 0xFE, rest @ ..] => wide(rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => wide(rest, u16::from_be_bytes),
        _ => match std::str::from_utf8(bytes) {
            Ok(text) => text.into(),
            // The way of older Western files: every byte is a letter.
            Err(_) => bytes.iter().map(|&b| pdf::windows_letter(b)).collect(),
        },
    }
}

/// Takes the marks out and leaves the words. Only the end of a line or a cell counts as a space, because one word may
/// be written in several pieces.
pub(crate) fn strip(marked: &str, out: &mut String) {
    let mut rest = marked;
    while let Some(at) = rest.find('<') {
        letters(&rest[..at], out);
        let Some(end) = rest[at..].find('>') else { return };
        let whole = &rest[at + 1..at + end];
        let mark = whole.trim_end_matches('/');
        let name = mark.trim_start_matches('/').split([' ', '\t', '\n', '\r']).next().unwrap_or("");
        let short = name.rsplit(':').next().unwrap_or(name);
        if matches!(short, "p" | "h" | "br" | "tab" | "line-break" | "s" | "si" | "c" | "v" | "li" | "td" | "tr" | "div" | "table-cell" | "h1" | "h2" | "h3" | "h4" | "title") {
            out.push(' ');
        }
        rest = &rest[at + end + 1..];
        // What is written for the browser is not for people.
        if (name.eq_ignore_ascii_case("style") || name.eq_ignore_ascii_case("script")) && !mark.starts_with('/') && !whole.ends_with('/') {
            rest = rest.find("</").map_or("", |_| {
                let end = rest.match_indices("</").find(|m| rest.as_bytes()[m.0 + 2..].get(..name.len()).is_some_and(|n| n.eq_ignore_ascii_case(name.as_bytes())));
                end.map_or("", |m| &rest[m.0..])
            });
        }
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
    fn what_stands_in_cells() {
        let mut out = String::new();
        let shared = ["Rent", "Food & drink"].map(String::from);
        cells(r#"<cols><col min="1"/></cols><sheetData><row r="1"><c r="A1" t="s"><v>1</v></c><c r="B1" s="2"/><c r="C1"><f>SUM(A1)</f><v>12.5</v></c></row><row><c r="A2" t="s"><v>0</v></c><c><v>7</v></c><c r="B2" t="inlineStr"><is><t>by hand</t></is></c><c r="C2" t="s"><v>9</v></c></row></sheetData>"#, &shared, &mut out);
        assert_eq!(out.split_whitespace().collect::<Vec<_>>(), ["Food", "&", "drink", "12.5", "Rent", "7", "by", "hand"]);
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
        assert_eq!((how("a.TXT"), how("b.docx"), how("c.pdf"), how("none"), how("d.exe"), how("e.t")), (Some(How::Text), Some(How::Document), Some(How::Document), None, None, None));
        let file = std::env::temp_dir().join(format!("speed words {}.txt", std::process::id()));
        assert!(worth("a.pdf", 100 << 20) && worth("a.docx", 900 << 20) && !worth("a.txt", 21 << 20) && !worth("a.doc", 0) && !worth("a.jpg", 5));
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

#[cfg(test)]
#[path = "words_tests.rs"]
mod more_tests;
