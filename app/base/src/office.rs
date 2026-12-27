//! Reads the words of older documents: those of Word, Excel, PowerPoint and Outlook before they became zips full of
//! text, and a few others from that time. Nothing in them is trusted: what does not fit is left out.

use crate::pdf::windows_letter;
use crate::windows::old_letters;
use std::collections::HashMap;

fn n2(b: &[u8], at: usize) -> Option<usize> {
    Some(u16::from_le_bytes(*b.get(at..)?.first_chunk()?) as usize)
}

fn n4(b: &[u8], at: usize) -> Option<usize> {
    Some(u32::from_le_bytes(*b.get(at..)?.first_chunk()?) as usize)
}

fn wide(b: &[u8]) -> String {
    String::from_utf16_lossy(&b.as_chunks::<2>().0.iter().map(|&c| u16::from_le_bytes(c)).collect::<Vec<_>>())
}

fn narrow(b: &[u8]) -> String {
    b.iter().map(|&b| windows_letter(b)).collect()
}

pub const START: [u8; 8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];

// ---------- The files in the file ----------

/// Such a document is a small drive of its own, with files in it.
struct Drive<'a> {
    data: &'a [u8],
    /// The size of a block, and of a small one.
    block: usize,
    small: usize,
    /// Where each block goes on.
    next: Vec<u32>,
    small_next: Vec<u32>,
    /// What the small blocks are in.
    holds_small: Vec<u8>,
    /// From so many bytes on, a file is in the big blocks.
    big: usize,
    /// The name, the first block and the size of those at the top.
    files: Vec<(String, usize, usize)>,
}

impl<'a> Drive<'a> {
    fn open(data: &'a [u8]) -> Option<Drive<'a>> {
        let (block, small) = (1usize << n2(data, 30).filter(|b| (7..=16).contains(b))?, 1usize << n2(data, 32).filter(|b| (4..=12).contains(b))?);
        let mut drive = Drive { data, block, small, next: Vec::new(), small_next: Vec::new(), holds_small: Vec::new(), big: n4(data, 56)?, files: Vec::new() };
        // Where the list of blocks is: the first 109 parts stand here, and the rest in a chain of its own.
        let mut parts: Vec<usize> = (0..109).filter_map(|n| n4(data, 76 + n * 4)).collect();
        let mut more = n4(data, 68)?;
        for _ in 0..data.len() / block {
            let Some(one) = drive.at(more) else { break };
            parts.extend((0..block / 4 - 1).filter_map(|n| n4(one, n * 4)));
            more = n4(one, block - 4)?;
        }
        let numbers = |bytes: &[u8]| bytes.as_chunks::<4>().0.iter().map(|&n| u32::from_le_bytes(n)).collect::<Vec<u32>>();
        for part in parts {
            if let Some(one) = drive.at(part) {
                drive.next.extend(numbers(one));
            } else if part < 0xFFFF_FFFA {
                break;
            }
            if drive.next.len() > data.len() / block + block {
                break;
            }
        }
        drive.small_next = numbers(&drive.chain(n4(data, 60)?, usize::MAX));
        let list = drive.chain(n4(data, 48)?, usize::MAX);
        let line = |n: usize| list.get(n * 128..n * 128 + 128);
        let top = line(0)?;
        drive.holds_small = drive.chain(n4(top, 116)?, n4(top, 120)?);
        // The names stand in a tree. Only those at the top count, because the others belong to things put into it.
        let (mut todo, mut seen) = (vec![n4(top, 76)?], std::collections::HashSet::new());
        while let Some(n) = todo.pop() {
            let Some(one) = line(n).filter(|_| seen.insert(n)) else { continue };
            todo.extend([n4(one, 68)?, n4(one, 72)?]);
            let name = wide(&one[..n2(one, 64)?.saturating_sub(2).min(64)]);
            if one[66] == 2 {
                drive.files.push((name, n4(one, 116)?, n4(one, 120)?));
            } else if name == "Quill" || name == "QuillSub" {
                todo.push(n4(one, 76)?); // what Publisher writes is in here
            }
        }
        Some(drive)
    }

    fn at(&self, n: usize) -> Option<&'a [u8]> {
        let from = n.checked_add(1)?.checked_mul(self.block)?;
        self.data.get(from..from + self.block)
    }

    fn chain(&self, first: usize, size: usize) -> Vec<u8> {
        let (mut out, mut n) = (Vec::new(), first);
        while out.len() < size.min(self.data.len()) {
            let Some(from) = n.checked_add(1).and_then(|n| n.checked_mul(self.block)).filter(|&from| from < self.data.len()) else { break };
            out.extend_from_slice(&self.data[from..(from + self.block).min(self.data.len())]);
            let Some(&next) = self.next.get(n) else { break };
            n = next as usize;
        }
        out.truncate(size);
        out
    }

    fn file(&self, name: &str) -> Option<Vec<u8>> {
        let one = self.files.iter().find(|f| f.0 == name)?;
        Some(self.bytes(one.1, one.2))
    }

    fn bytes(&self, first: usize, size: usize) -> Vec<u8> {
        if size >= self.big {
            return self.chain(first, size);
        }
        let (mut out, mut n) = (Vec::new(), first);
        while out.len() < size {
            let Some(one) = n.checked_mul(self.small).and_then(|from| self.holds_small.get(from..(from + self.small).min(self.holds_small.len()))) else { break };
            out.extend_from_slice(one);
            let Some(&next) = self.small_next.get(n) else { break };
            n = next as usize;
        }
        out.truncate(size);
        out
    }
}

/// All the files in the file, whatever they hold.
pub(crate) fn parts(data: &[u8]) -> Vec<Vec<u8>> {
    Drive::open(data).map(|drive| drive.files.iter().map(|f| drive.bytes(f.1, f.2)).collect()).unwrap_or_default()
}

/// The words of any of them. None if it is locked, or none that we know.
pub fn read(data: &[u8], out: &mut String) -> Option<()> {
    let drive = Drive::open(data)?;
    if let Some(text) = drive.file("WordDocument") {
        return word(&drive, &text, out);
    }
    if let Some(book) = drive.file("Workbook").or_else(|| drive.file("Book")) {
        return sheets(&book, out);
    }
    if let Some(show) = drive.file("PowerPoint Document") {
        slides(&show, 0, out);
        return Some(());
    }
    if drive.files.iter().any(|f| f.0.starts_with("__substg1.0_")) {
        letter(&drive, out);
        return Some(());
    }
    if let Some(text) = drive.file("CONTENTS") {
        loose(&text, out);
        return Some(());
    }
    None
}

// ---------- Word ----------

fn word(drive: &Drive, main: &[u8], out: &mut String) -> Option<()> {
    let (version, flags) = (n2(main, 2)?, n2(main, 10)?);
    if n2(main, 0)? != 0xA5EC && version >= 0xC1 || flags & 0x100 != 0 {
        return None;
    }
    let mut text = String::new();
    if version < 0xC1 {
        text = narrow(main.get(n4(main, 24)?..n4(main, 28)?.min(main.len()))?);
    } else {
        let table = drive.file(if flags & 0x200 != 0 { "1Table" } else { "0Table" })?;
        let from = n4(main, 0x1A2)?;
        let list = table.get(from..from.checked_add(n4(main, 0x1A6)?)?)?;
        // Styles first, then the list of pieces the text is in.
        let mut at = 0;
        while list.get(at) == Some(&1) {
            at += 3 + n2(list, at + 1)?;
        }
        if list.get(at) != Some(&2) {
            return None;
        }
        let list = list.get(at + 5..at + 5 + n4(list, at + 1)?)?;
        let count = list.len().checked_sub(4)? / 12;
        for n in 0..count {
            let letters = n4(list, n * 4 + 4)?.saturating_sub(n4(list, n * 4)?);
            let place = n4(list, (count + 1) * 4 + n * 8 + 2)?;
            let bytes = |from: usize, long: usize| main.get(from..from.saturating_add(long).min(main.len())).unwrap_or(&[]);
            if place & 0x4000_0000 != 0 {
                text += &narrow(bytes((place & 0x3FFF_FFFF) / 2, letters));
            } else {
                text += &wide(bytes(place, letters.saturating_mul(2)));
            }
        }
    }
    // Between 19 and 20 stands what a field does, and only then what it says.
    let mut fields: Vec<bool> = Vec::new();
    for c in text.chars() {
        match c {
            '\u{13}' => fields.push(true),
            '\u{14}' => {
                if let Some(does) = fields.last_mut() {
                    *does = false;
                }
            }
            '\u{15}' => drop(fields.pop()),
            _ if fields.contains(&true) => {}
            '\r' | '\u{B}' | '\u{C}' => out.push('\n'),
            '\u{7}' => out.push('\t'),
            '\u{1E}' => out.push('-'),
            '\u{1F}' => {}
            c if (c as u32) < 32 && c != '\t' => {}
            c => out.push(c),
        }
    }
    Some(())
}

// ---------- Excel ----------

/// Text that may go on in the next record. There it says again how its letters are written.
struct Long<'a> {
    parts: Vec<&'a [u8]>,
    part: usize,
    at: usize,
}

impl Long<'_> {
    fn byte(&mut self) -> Option<u8> {
        while self.at >= self.parts.get(self.part)?.len() {
            (self.part, self.at) = (self.part + 1, 0);
        }
        self.at += 1;
        Some(self.parts[self.part][self.at - 1])
    }

    fn number(&mut self, bytes: u32) -> Option<usize> {
        (0..bytes).try_fold(0, |n, i| Some(n | (self.byte()? as usize) << (8 * i)))
    }

    fn text(&mut self) -> Option<String> {
        let letters = self.number(2)?;
        let how = self.byte()?;
        let runs = if how & 8 != 0 { self.number(2)? } else { 0 };
        let more = if how & 4 != 0 { self.number(4)? } else { 0 };
        let mut double = how & 1 != 0;
        let mut units: Vec<u16> = Vec::new();
        for _ in 0..letters {
            if self.at >= self.parts.get(self.part)?.len() {
                (self.part, self.at) = (self.part + 1, 0);
                double = self.byte()? & 1 != 0;
            }
            units.push(self.number(if double { 2 } else { 1 })? as u16);
        }
        let mut skip = runs * 4 + more;
        while skip > 0 {
            let here = self.parts.get(self.part).map_or(0, |p| p.len() - self.at);
            if here >= skip {
                self.at += skip;
                break;
            }
            skip -= here;
            (self.part, self.at) = (self.part + 1, 0);
            if self.part >= self.parts.len() {
                break;
            }
        }
        Some(String::from_utf16_lossy(&units))
    }
}

/// How Excel writes most numbers: in four bytes, some as whole ones, some a hundred times too big.
fn short_number(n: u32) -> f64 {
    let v = if n & 2 != 0 { (n as i32 >> 2) as f64 } else { f64::from_bits((n as u64 & 0xFFFF_FFFC) << 32) };
    if n & 1 != 0 { v / 100.0 } else { v }
}

fn sheets(book: &[u8], out: &mut String) -> Option<()> {
    let mut records = Vec::new();
    let mut at = 0;
    while let (Some(kind), Some(long)) = (n2(book, at), n2(book, at + 2)) {
        let Some(data) = book.get(at + 4..at + 4 + long) else { break };
        records.push((kind, data));
        at += 4 + long;
    }
    let new = records.first().is_some_and(|r| r.0 == 0x809 && n2(r.1, 0) == Some(0x600));
    let mut words: Vec<String> = Vec::new();
    let mut last = None;
    let mut cell = |data: &[u8], text: &str, out: &mut String| {
        let row = n2(data, 0);
        if last != Some(row) {
            out.push('\n');
        } else {
            out.push('\t');
        }
        last = Some(row);
        out.push_str(text);
    };
    let plain = |data: &[u8], at: usize| -> Option<String> {
        if new { Long { parts: vec![data.get(at..)?], part: 0, at: 0 }.text() } else { Some(narrow(data.get(at + 2..at + 2 + n2(data, at)?)?)) }
    };
    for (n, &(kind, data)) in records.iter().enumerate() {
        match kind {
            0x2F => return None, // it needs a password
            0x85 => {
                // The name of a sheet, with its length in one byte.
                if let Some(name) = n2(data, 6).and_then(|n| data.get(if new { 8 } else { 7 }..).map(|d| (n, d))) {
                    let (long, double) = (name.0 & 255, new && name.0 & 0x100 != 0);
                    out.push('\n');
                    out.push_str(&if double { wide(&name.1[..(long * 2).min(name.1.len())]) } else { narrow(&name.1[..long.min(name.1.len())]) });
                }
            }
            0xFC => {
                let more = records[n + 1..].iter().take_while(|r| r.0 == 0x3C).map(|r| r.1);
                let mut long = Long { parts: std::iter::once(data).chain(more).collect(), part: 0, at: 8 };
                while let Some(text) = long.text() {
                    words.push(text);
                }
            }
            0xFD => {
                if let Some(text) = n4(data, 6).and_then(|n| words.get(n)) {
                    cell(data, text, out);
                }
            }
            0x204 | 0xD6 => {
                if let Some(text) = plain(data, 6) {
                    cell(data, &text, out);
                }
            }
            0x207 => {
                if let Some(text) = plain(data, 0) {
                    out.push('\t');
                    out.push_str(&text);
                }
            }
            0x203 => {
                if let Some(n) = data.get(6..14).and_then(|n| n.first_chunk()) {
                    cell(data, &f64::from_le_bytes(*n).to_string(), out);
                }
            }
            0x6 => {
                // What comes out of a sum, unless it is text, which stands in the next record.
                if let Some(n) = data.get(6..14).and_then(|n| n.first_chunk()).filter(|n| n[6..] != [0xFF, 0xFF]) {
                    cell(data, &f64::from_le_bytes(*n).to_string(), out);
                }
            }
            0x27E => {
                if let Some(n) = n4(data, 6) {
                    cell(data, &short_number(n as u32).to_string(), out);
                }
            }
            0xBD => {
                for n in (0..data.len().saturating_sub(6) / 6).filter_map(|i| n4(data, 6 + i * 6)) {
                    cell(data, &short_number(n as u32).to_string(), out);
                }
            }
            _ => {}
        }
    }
    Some(())
}

// ---------- PowerPoint ----------

fn slides(data: &[u8], deep: usize, out: &mut String) {
    let mut at = 0;
    while let (Some(about), Some(kind), Some(long)) = (n2(data, at), n2(data, at + 2), n4(data, at + 4)) {
        let inside = &data[at + 8..(at + 8).saturating_add(long).min(data.len())];
        match kind {
            1016 => {} // what stands on an empty slide, such as "Click to add title"
            4000 | 4008 => {
                let text = if kind == 4000 { wide(inside) } else { inside.iter().map(|&b| b as char).collect() };
                out.extend(text.chars().map(|c| if matches!(c, '\r' | '\u{B}') { '\n' } else { c }));
                out.push('\n');
            }
            _ if about & 15 == 15 && deep < 24 => slides(inside, deep + 1, out),
            _ => {}
        }
        at = (at + 8).saturating_add(long);
    }
}

// ---------- Outlook ----------

fn letter(drive: &Drive, out: &mut String) {
    // Who, to whom, about what, and then what it says. 001F is written with two bytes for each letter.
    for what in ["0C1A", "0C1F", "0E04", "0E03", "0037", "1000"] {
        for (how, double) in [("001F", true), ("001E", false)] {
            if let Some(bytes) = drive.file(&format!("__substg1.0_{what}{how}")) {
                out.push_str(&if double { wide(&bytes) } else { narrow(&bytes) });
                out.push('\n');
                break;
            }
        }
    }
    if let Some(page) = drive.file("__substg1.0_10130102") {
        crate::words::strip(&String::from_utf8_lossy(&page), out);
    }
}

// ---------- RTF ----------

pub fn rich(data: &[u8], out: &mut String) {
    /// What is only for the app: fonts, colours, pictures.
    const NOT_SHOWN: [&[u8]; 22] = [b"fonttbl", b"colortbl", b"stylesheet", b"pict", b"info", b"themedata", b"colorschememapping", b"latentstyles", b"datastore", b"listtable", b"listoverridetable", b"rsidtbl", b"generator", b"xmlnstbl", b"objdata", b"fldinst", b"filetbl", b"revtbl", b"template", b"datafield", b"blipuid", b"mmathPr"];
    // The way letters are written, in the whole of it and with each font.
    let (mut usual, mut last_font) = (1252, 0);
    let mut fonts: HashMap<i64, u32> = HashMap::new();
    // The way now, whether this group is left out, and how many letters after a number stand for it in old apps.
    let (mut page, mut hidden, mut spare) = (1252, false, 1usize);
    let mut groups: Vec<(u32, bool, usize)> = Vec::new();
    // Letters written as bytes. In some ways of writing, two of them make one letter.
    let mut bytes: Vec<u8> = Vec::new();
    let mut units: Vec<u16> = Vec::new();
    let mut left_out = 0;
    let mut at = 0;
    fn give(page: u32, bytes: &mut Vec<u8>, units: &mut Vec<u16>, out: &mut String) {
        if !bytes.is_empty() {
            if bytes.is_ascii() {
                out.extend(bytes.iter().map(|&b| b as char));
            } else {
                out.push_str(&old_letters(page, bytes));
            }
            bytes.clear();
        }
        if !units.is_empty() {
            out.push_str(&String::from_utf16_lossy(units));
            units.clear();
        }
    }
    while let Some(&b) = data.get(at) {
        at += 1;
        let one = match b {
            b'{' => {
                groups.push((page, hidden, spare));
                left_out = 0;
                None
            }
            b'}' => {
                let before = groups.pop().unwrap_or((usual, false, 1));
                if before.0 != page {
                    give(page, &mut bytes, &mut units, out);
                }
                (page, hidden, spare) = before;
                left_out = 0;
                None
            }
            b'\r' | b'\n' | 0 => None,
            b'\\' => {
                let Some(&next) = data.get(at) else { break };
                if !next.is_ascii_alphabetic() {
                    at += 1;
                    match next {
                        b'\'' => {
                            let hex = data.get(at..at + 2).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok());
                            at += 2;
                            hex
                        }
                        b'*' => {
                            hidden = true;
                            None
                        }
                        b'~' => Some(b' '),
                        b'_' => Some(b'-'),
                        b'\\' | b'{' | b'}' => Some(next),
                        b'\r' | b'\n' => {
                            if !hidden {
                                give(page, &mut bytes, &mut units, out);
                                out.push('\n');
                            }
                            None
                        }
                        _ => None,
                    }
                } else {
                    let from = at;
                    while data.get(at).is_some_and(u8::is_ascii_alphabetic) {
                        at += 1;
                    }
                    let word = &data[from..at];
                    let minus = data.get(at) == Some(&b'-') && data.get(at + 1).is_some_and(u8::is_ascii_digit);
                    at += minus as usize;
                    let (mut n, mut any) = (0i64, false);
                    while let Some(d) = data.get(at).filter(|d| d.is_ascii_digit()) {
                        n = (n * 10 + (d - b'0') as i64).min(1 << 40);
                        any = true;
                        at += 1;
                    }
                    if minus {
                        n = -n;
                    }
                    at += (data.get(at) == Some(&b' ')) as usize;
                    match word {
                        b"u" if any => {
                            if !hidden {
                                if !bytes.is_empty() {
                                    give(page, &mut bytes, &mut units, out);
                                }
                                units.push(n as u16);
                            }
                            left_out = spare;
                            continue;
                        }
                        b"uc" => spare = n.clamp(0, 16) as usize,
                        b"ansicpg" => (usual, page) = (n as u32, n as u32),
                        b"f" => {
                            last_font = n;
                            let its = fonts.get(&n).copied().unwrap_or(usual);
                            if its != page {
                                give(page, &mut bytes, &mut units, out);
                                page = its;
                            }
                        }
                        b"fcharset" => {
                            // Windows' numbers for alphabets, and what it calls the ways to write them.
                            const PAGES: [(i64, u32); 14] = [(77, 10000), (128, 932), (129, 949), (134, 936), (136, 950), (161, 1253), (162, 1254), (163, 1258), (177, 1255), (178, 1256), (186, 1257), (204, 1251), (222, 874), (238, 1250)];
                            if let Some(page) = PAGES.iter().find(|p| p.0 == n) {
                                fonts.insert(last_font, page.1);
                            }
                        }
                        b"bin" => at = at.saturating_add(n.max(0) as usize),
                        _ if NOT_SHOWN.contains(&word) => hidden = true,
                        _ => {}
                    }
                    let sign = match word {
                        b"par" | b"line" | b"row" | b"sect" | b"page" => Some('\n'),
                        b"tab" | b"cell" | b"nestcell" => Some('\t'),
                        b"emdash" => Some('—'),
                        b"endash" => Some('–'),
                        b"lquote" => Some('‘'),
                        b"rquote" => Some('’'),
                        b"ldblquote" => Some('“'),
                        b"rdblquote" => Some('”'),
                        b"bullet" => Some('•'),
                        _ => None,
                    };
                    if let Some(sign) = sign.filter(|_| !hidden) {
                        give(page, &mut bytes, &mut units, out);
                        out.push(sign);
                    }
                    None
                }
            }
            b => Some(b),
        };
        let Some(one) = one else { continue };
        if left_out > 0 {
            left_out -= 1;
        } else if !hidden {
            if !units.is_empty() {
                give(page, &mut bytes, &mut units, out);
            }
            bytes.push(one);
        }
    }
    give(page, &mut bytes, &mut units, out);
}

// ---------- Mail ----------

/// A mail as it is sent, or a whole web page in one file: parts in parts, each with a few lines about itself first.
pub fn mail(data: &[u8], deep: usize, out: &mut String) {
    let mut about: Vec<(String, String)> = Vec::new();
    let mut at = 0;
    while at < data.len() {
        let end = data[at..].iter().position(|&b| b == b'\n').map_or(data.len(), |n| at + n + 1);
        let line = String::from_utf8_lossy(&data[at..end]).trim_end().to_string();
        at = end;
        if line.is_empty() {
            break;
        }
        if line.starts_with([' ', '\t'])
            && let Some(last) = about.last_mut()
        {
            last.1.push(' ');
            last.1.push_str(line.trim());
        } else if let Some((name, value)) = line.split_once(':') {
            about.push((name.to_ascii_lowercase(), value.trim().to_string()));
        }
    }
    let said = |name: &str| about.iter().find(|a| a.0 == name).map_or("", |a| a.1.as_str());
    for name in ["from", "to", "cc", "date", "subject"] {
        if !said(name).is_empty() {
            unfold(said(name), out);
            out.push('\n');
        }
    }
    let kind = said("content-type");
    let low = kind.to_ascii_lowercase();
    let value = |name: &str| {
        let rest = kind.get(low.find(name)? + name.len()..)?;
        Some(if let Some(quoted) = rest.strip_prefix('"') { quoted.split('"').next()? } else { rest.split([';', ' ']).next()? })
    };
    let body = &data[at..];
    if low.starts_with("multipart/")
        && deep > 0
        && let Some(edge) = value("boundary=").filter(|e| !e.is_empty())
    {
        let edge = format!("--{edge}").into_bytes();
        let mut from = None;
        let mut line = 0;
        while line < body.len() {
            let end = body[line..].iter().position(|&b| b == b'\n').map_or(body.len(), |n| line + n + 1);
            if body[line..end].starts_with(&edge) {
                if let Some(from) = from {
                    mail(&body[from..line], deep - 1, out);
                }
                from = Some(end);
            }
            line = end;
        }
        return;
    }
    if low.starts_with("message/rfc822") && deep > 0 {
        return mail(body, deep - 1, out);
    }
    if !(low.is_empty() || low.starts_with("text/")) {
        return;
    }
    let plain = match said("content-transfer-encoding").to_ascii_lowercase().as_str() {
        "base64" => unbase(body),
        "quoted-printable" => unquote(body, false),
        _ => body.to_vec(),
    };
    let text = letters_of(value("charset=").unwrap_or(""), &plain);
    if low.starts_with("text/html") { crate::words::strip(&text, out) } else { out.push_str(&text) }
    out.push('\n');
}

fn letters_of(way: &str, bytes: &[u8]) -> String {
    let way = way.trim_matches(['"', '\'']).to_ascii_lowercase();
    let page = match way.as_str() {
        _ if way.starts_with("windows-") => way[8..].parse().unwrap_or(1252),
        _ if way.starts_with("iso-8859-") => way[9..].parse::<u32>().map_or(1252, |n| if n == 1 { 1252 } else { 28590 + n }),
        "koi8-r" => 20866,
        "shift_jis" => 932,
        "gb2312" | "gbk" => 936,
        "gb18030" => 54936,
        "big5" => 950,
        "euc-kr" => 949,
        "euc-jp" => 51932,
        "iso-2022-jp" => 50220,
        _ => return crate::words::decode(bytes),
    };
    old_letters(page, bytes)
}

/// =?utf-8?B?...?= stands for letters that do not fit in the first lines of a mail.
fn unfold(text: &str, out: &mut String) {
    let mut rest = text;
    while let Some(at) = rest.find("=?") {
        let mut parts = rest[at + 2..].splitn(4, '?');
        let (Some(way), Some(how), Some(inside), Some(after)) = (parts.next(), parts.next(), parts.next(), parts.next()) else { break };
        let Some(after) = after.strip_prefix('=') else { break };
        if !rest[..at].trim().is_empty() {
            out.push_str(&rest[..at]);
        }
        let bytes = if how.eq_ignore_ascii_case("b") { unbase(inside.as_bytes()) } else { unquote(inside.as_bytes(), true) };
        out.push_str(&letters_of(way, &bytes));
        rest = after;
    }
    out.push_str(rest);
}

fn unbase(text: &[u8]) -> Vec<u8> {
    let (mut out, mut held, mut bits) = (Vec::with_capacity(text.len() / 4 * 3), 0u32, 0);
    for &b in text {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' => break,
            _ => continue,
        };
        held = held << 6 | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((held >> bits) as u8);
        }
    }
    out
}

fn unquote(text: &[u8], line: bool) -> Vec<u8> {
    let (mut out, mut at) = (Vec::with_capacity(text.len()), 0);
    while let Some(&b) = text.get(at) {
        at += 1;
        match b {
            b'=' => match text.get(at..at + 2) {
                Some(b"\r\n") => at += 2,
                _ if text.get(at) == Some(&b'\n') => at += 1,
                Some(hex) => match std::str::from_utf8(hex).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) {
                    Some(b) => {
                        out.push(b);
                        at += 2;
                    }
                    None => out.push(b'='),
                },
                None => {}
            },
            b'_' if line => out.push(b' '),
            b => out.push(b),
        }
    }
    out
}

// ---------- Books, and the rest ----------

/// A book for the Kindle. None if it is locked, or packed in the way that nobody else can read.
pub fn book(data: &[u8], out: &mut String) -> Option<()> {
    let big = |b: &[u8], at: usize, long: usize| Some(b.get(at..at + long)?.iter().fold(0usize, |n, &b| n << 8 | b as usize));
    let count = big(data, 76, 2)?;
    let part = |n: usize| {
        let from = big(data, 78 + n * 8, 4)?;
        let to = if n + 1 < count { big(data, 78 + n * 8 + 8, 4)? } else { data.len() };
        data.get(from..to)
    };
    let first = part(0)?;
    let (packed, parts, locked) = (big(first, 0, 2)?, big(first, 8, 2)?, big(first, 12, 2)?);
    if locked != 0 || !matches!(packed, 1 | 2) {
        return None;
    }
    let utf8 = big(first, 28, 4) == Some(65001);
    let flags = if big(first, 20, 4).is_some_and(|long| long >= 0xE4) { big(first, 242, 2).unwrap_or(0) } else { 0 };
    let mut all = Vec::new();
    for n in 1..=parts {
        let Some(mut one) = part(n) else { break };
        // Behind the text may stand a few things for the reader. Each says at its end how long it is.
        for _ in 0..(flags >> 1).count_ones() {
            let (mut long, mut shift) = (0usize, 0);
            for &b in one.iter().rev().take(4) {
                long |= (b as usize & 127) << shift;
                shift += 7;
                if b & 128 != 0 {
                    break;
                }
            }
            one = &one[..one.len().saturating_sub(long)];
        }
        if flags & 1 != 0 {
            one = &one[..one.len().saturating_sub(one.last().map_or(0, |b| (b & 3) as usize + 1))];
        }
        if packed == 1 {
            all.extend_from_slice(one);
            continue;
        }
        let mut at = 0;
        while let Some(&b) = one.get(at) {
            at += 1;
            match b {
                1..=8 => {
                    all.extend_from_slice(one.get(at..at + b as usize).unwrap_or(&[]));
                    at += b as usize;
                }
                0 | 9..=0x7F => all.push(b),
                0xC0.. => all.extend([b' ', b ^ 0x80]),
                _ => {
                    let Some(&next) = one.get(at) else { break };
                    at += 1;
                    let both = (b as usize & 0x3F) << 8 | next as usize;
                    let Some(from) = all.len().checked_sub(both >> 3).filter(|_| both >> 3 > 0) else { continue };
                    (0..(both & 7) + 3).for_each(|i| all.push(all[from + i]));
                }
            }
        }
    }
    let text = if utf8 { String::from_utf8_lossy(&all).into_owned() } else { narrow(&all) };
    crate::words::strip(&text, out);
    Some(())
}

/// What Apple's apps write: pieces that are packed on their own, with text somewhere in them.
pub fn apple(data: &[u8], out: &mut String) {
    let mut at = 0;
    while let Some(&[kind, a, b, c]) = data.get(at..).and_then(|d| d.first_chunk::<4>()) {
        let long = a as usize | (b as usize) << 8 | (c as usize) << 16;
        let piece = &data[at + 4..(at + 4 + long).min(data.len())];
        at += 4 + long;
        if kind == 0 {
            loose(&unsnap(piece), out);
        }
    }
}

fn unsnap(piece: &[u8]) -> Vec<u8> {
    let mut at = piece.iter().position(|b| b & 128 == 0).map_or(piece.len(), |n| n + 1);
    let mut out: Vec<u8> = Vec::new();
    while let Some(&b) = piece.get(at) {
        at += 1;
        let little = |from: usize, bytes: usize| piece.get(from..from + bytes).map(|b| b.iter().rev().fold(0usize, |n, &b| n << 8 | b as usize));
        let (long, back) = match b & 3 {
            0 => {
                let mut long = (b >> 2) as usize;
                if long >= 60 {
                    let bytes = long - 59;
                    let Some(n) = little(at, bytes) else { break };
                    (long, at) = (n, at + bytes);
                }
                let end = at.saturating_add(long + 1).min(piece.len());
                out.extend_from_slice(&piece[at..end]);
                at = end;
                continue;
            }
            1 => {
                let Some(n) = little(at, 1) else { break };
                at += 1;
                ((b as usize >> 2 & 7) + 4, (b as usize >> 5) << 8 | n)
            }
            kind => {
                let bytes = if kind == 2 { 2 } else { 4 };
                let Some(n) = little(at, bytes) else { break };
                at += bytes;
                ((b >> 2) as usize + 1, n)
            }
        };
        let Some(from) = out.len().checked_sub(back).filter(|_| back > 0) else { break };
        (0..long).for_each(|i| out.push(out[from + i]));
        if out.len() > 64 << 20 {
            break;
        }
    }
    out
}

/// All that looks like text in a file nobody described: rows of letters with one byte each, or with two.
pub fn loose(data: &[u8], out: &mut String) {
    const LEAST: usize = 4;
    let mut row = Vec::new();
    for part in String::from_utf8_lossy(data).split(|c: char| c.is_control() && c != '\t' || c == '\u{FFFD}') {
        if part.chars().count() >= LEAST {
            out.push_str(part);
            out.push('\n');
        }
    }
    for start in 0..2.min(data.len()) {
        for unit in data[start..].as_chunks::<2>().0.iter().map(|&c| u16::from_le_bytes(c)).chain([0]) {
            // Letters of one alphabet stand together. Random bytes look like Chinese more often than not.
            if matches!(unit, 9 | 0x20..=0x7E | 0xA0..=0x24F | 0x370..=0x6FF | 0x900..=0xDFF | 0x2010..=0x2026) {
                row.push(unit);
                continue;
            }
            if row.len() >= LEAST {
                out.push_str(&String::from_utf16_lossy(&row));
                out.push('\n');
            }
            row.clear();
        }
    }
}
