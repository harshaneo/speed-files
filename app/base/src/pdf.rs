//! Reads the words of a PDF. A PDF only says which drawing of a letter goes where, so the letters behind the drawings
//! are looked up, and where they stand decides what is one word and what is a new line.
//!
//! PDFs come from everywhere, and many are a little broken. So the list of what is where is never trusted: everything
//! is found by looking through the whole file.

pub mod pages;

use crate::windows;
use crate::zip::{Trouble, inflate};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

/// No part of a PDF unpacks to more than this.
const MOST: usize = 64 << 20;
/// Lists in lists in lists go no deeper than this, and so do drawings in drawings.
const DEEP: usize = 24;
/// So many steps are taken for one PDF, so that a nasty one has an end.
const STEPS: usize = 30_000_000;

#[derive(Clone, Debug, PartialEq)]
enum Thing<'a> {
    Number(f64),
    Name(&'a [u8]),
    Text(Vec<u8>),
    List(Vec<Thing<'a>>),
    Dict(Vec<(&'a [u8], Thing<'a>)>),
    /// It stands somewhere else, under this number.
    Ref(u32),
    /// Anything else, such as what to do in a drawing.
    Word(&'a [u8]),
}

impl<'a> Thing<'a> {
    fn get(&self, name: &str) -> Option<&Thing<'a>> {
        let Thing::Dict(all) = self else { return None };
        all.iter().find(|one| one.0 == name.as_bytes()).map(|one| &one.1)
    }

    fn number(&self) -> Option<f64> {
        if let Thing::Number(n) = self { Some(*n) } else { None }
    }

    fn list(&self) -> &[Thing<'a>] {
        if let Thing::List(list) = self { list } else { &[] }
    }

    fn is(&self, name: &str) -> bool {
        matches!(self, Thing::Name(n) if *n == name.as_bytes())
    }
}

fn is_space(b: u8) -> bool {
    matches!(b, 0 | 9 | 10 | 12 | 13 | 32)
}

fn ends_word(b: u8) -> bool {
    is_space(b) || b"()<>[]{}/%".contains(&b)
}

/// Goes through the text a PDF is written in, thing by thing.
struct Reader<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8], at: usize) -> Reader<'a> {
        Reader { data, at }
    }

    fn skip(&mut self) {
        while let Some(&b) = self.data.get(self.at) {
            if b == b'%' {
                while self.data.get(self.at).is_some_and(|b| !matches!(b, 10 | 13)) {
                    self.at += 1;
                }
            } else if is_space(b) {
                self.at += 1;
            } else {
                return;
            }
        }
    }

    fn word(&mut self) -> &'a [u8] {
        let from = self.at;
        while self.data.get(self.at).is_some_and(|&b| !ends_word(b)) {
            self.at += 1;
        }
        &self.data[from..self.at]
    }

    fn next(&mut self, deep: usize) -> Option<Thing<'a>> {
        self.skip();
        let from = self.at;
        let mark = |r: &mut Reader<'a>, long: usize| {
            r.at = from + long;
            Some(Thing::Word(&r.data[from..from + long]))
        };
        match *self.data.get(from)? {
            b'/' => {
                self.at += 1;
                Some(Thing::Name(self.word()))
            }
            b'(' => Some(Thing::Text(self.text())),
            b'<' if self.data.get(from + 1) == Some(&b'<') => {
                self.at += 2;
                let mut all = Vec::new();
                if deep == 0 {
                    return None;
                }
                loop {
                    match self.next(deep - 1) {
                        Some(Thing::Name(name)) => match self.next(deep - 1) {
                            Some(Thing::Word(b">>")) | None => break,
                            Some(what) => all.push((name, what)),
                        },
                        Some(Thing::Word(b">>")) | None => break,
                        Some(_) => {}
                    }
                }
                Some(Thing::Dict(all))
            }
            b'<' => Some(Thing::Text(self.pairs())),
            b'>' if self.data.get(from + 1) == Some(&b'>') => mark(self, 2),
            b'[' => {
                self.at += 1;
                let mut all = Vec::new();
                if deep == 0 {
                    return None;
                }
                while let Some(one) = self.next(deep - 1) {
                    if one == Thing::Word(b"]") {
                        break;
                    }
                    all.push(one);
                }
                Some(Thing::List(all))
            }
            b')' | b'>' | b']' | b'{' | b'}' => mark(self, 1),
            b'0'..=b'9' | b'+' | b'-' | b'.' => {
                let word = self.word();
                let Some(n) = number(word) else { return Some(Thing::Word(word)) };
                // "12 0 R" stands for thing 12.
                if n >= 0.0 && word.len() < 10 && word.iter().all(u8::is_ascii_digit) && self.data.get(self.at).is_some_and(|&b| is_space(b)) {
                    let mut r = Reader::new(self.data, self.at);
                    r.skip();
                    let turn = r.word();
                    if !turn.is_empty() && turn.len() < 6 && turn.iter().all(u8::is_ascii_digit) {
                        r.skip();
                        if r.word() == b"R" {
                            self.at = r.at;
                            return Some(Thing::Ref(n as u32));
                        }
                    }
                }
                Some(Thing::Number(n))
            }
            _ => Some(Thing::Word(self.word())),
        }
    }

    /// (letters), with \ in front of special ones.
    fn text(&mut self) -> Vec<u8> {
        let (mut out, mut open) = (Vec::new(), 0);
        while let Some(&b) = self.data.get(self.at) {
            self.at += 1;
            match b {
                b'(' => {
                    open += 1;
                    if open > 1 {
                        out.push(b);
                    }
                }
                b')' => {
                    open -= 1;
                    if open == 0 {
                        break;
                    }
                    out.push(b);
                }
                b'\\' => {
                    let Some(&b) = self.data.get(self.at) else { break };
                    self.at += 1;
                    match b {
                        b'n' => out.push(10),
                        b'r' => out.push(13),
                        b't' => out.push(9),
                        b'b' => out.push(8),
                        b'f' => out.push(12),
                        b'0'..=b'7' => {
                            let mut n = (b - b'0') as u32;
                            for _ in 0..2 {
                                match self.data.get(self.at) {
                                    Some(&d @ b'0'..=b'7') => n = n * 8 + (d - b'0') as u32,
                                    _ => break,
                                }
                                self.at += 1;
                            }
                            out.push(n as u8);
                        }
                        13 => self.at += (self.data.get(self.at) == Some(&10)) as usize,
                        10 => {}
                        b => out.push(b),
                    }
                }
                b => out.push(b),
            }
        }
        out
    }

    /// <two signs for each letter>
    fn pairs(&mut self) -> Vec<u8> {
        self.at += 1;
        let from = self.at;
        while self.data.get(self.at).is_some_and(|&b| b != b'>') {
            self.at += 1;
        }
        let inside = &self.data[from..self.at];
        self.at = (self.at + 1).min(self.data.len());
        unpair(inside)
    }
}

fn number(word: &[u8]) -> Option<f64> {
    // Most are short and whole, and there are very many of them.
    let (minus, digits) = match word {
        [b'-', rest @ ..] => (true, rest),
        [b'+', rest @ ..] => (false, rest),
        _ => (false, word),
    };
    let (mut n, mut part, mut any) = (0.0, 0.0, false);
    for &b in digits {
        match b {
            b'0'..=b'9' if part == 0.0 => n = n * 10.0 + (b - b'0') as f64,
            b'0'..=b'9' => {
                n += (b - b'0') as f64 * part;
                part /= 10.0;
            }
            b'.' if part == 0.0 => part = 0.1,
            b'-' if any => break, // some write 12-3 for nothing at all
            _ => return None,
        }
        any |= b != b'.';
    }
    any.then_some(if minus { -n } else { n })
}

fn unpair(signs: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(signs.len() / 2);
    let mut half = None;
    for v in signs.iter().filter_map(|&b| (b as char).to_digit(16)) {
        half = match half {
            None => Some(v as u8),
            Some(high) => {
                out.push(high << 4 | v as u8);
                None
            }
        };
    }
    out.extend(half.map(|high| high << 4));
    out
}

#[derive(Clone, Copy)]
enum Place {
    /// Here in the file.
    File(usize),
    /// In this one of the packed lists, there.
    Packed(usize, usize),
}

/// How the inside is locked, for those that open without a password.
enum Lock {
    Rc4(Vec<u8>),
    Aes(Vec<u8>),
    Aes256(Vec<u8>),
}

struct Pdf<'a> {
    data: &'a [u8],
    packed: &'a [Vec<u8>],
    at: HashMap<u32, Place>,
    lock: Option<Lock>,
}

/// Whether the words of a PDF could be read. None is for one that needs a password, or that is none at all. It stops
/// when `out` holds `enough`, and says whether it did.
pub fn read(data: &[u8], enough: usize, out: &mut String) -> Option<bool> {
    with(data, |pdf| {
        let mut writer = Writer { pdf, out, enough, steps: 0, fonts: HashMap::new(), end: None, size: 1.0 };
        let pages = pdf.pages();
        let mut cut = false;
        for (n, (page, resources)) in pages.iter().enumerate() {
            writer.page(page, resources);
            if writer.full() {
                cut = n + 1 < pages.len() || writer.out.len() > enough;
                break;
            }
        }
        cut
    })
}

/// Who wrote a PDF and with which apps, as it says itself.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Made {
    pub author: Option<String>,
    /// The app it was written in, and the one that made a PDF of it.
    pub app: Option<String>,
    pub maker: Option<String>,
}

pub fn made(data: &[u8]) -> Option<Made> {
    with(data, |pdf| {
        let Some(Thing::Ref(id)) = find_last(data, b"/Info").and_then(|at| Reader::new(data, at).next(DEEP)) else { return Made::default() };
        let Some((about, _)) = pdf.at(id) else { return Made::default() };
        // What is packed together with others was unlocked with them.
        let lock = pdf.lock.as_ref().filter(|_| matches!(pdf.at.get(&id), Some(Place::File(_))));
        let text = |name: &str| {
            let Some(Thing::Text(mut text)) = pdf.within(&about, name) else { return None };
            if let Some(lock) = lock {
                text = pdf.unlock(lock, id, text)?;
                if !matches!(lock, Lock::Rc4(_)) {
                    let more = *text.last()? as usize; // it was filled up with so many
                    text.truncate(text.len().saturating_sub(more.min(16)));
                }
            }
            let words = match &text[..] {
                [0xFE, 0xFF, rest @ ..] => String::from_utf16_lossy(&rest.as_chunks::<2>().0.iter().map(|&c| u16::from_be_bytes(c)).collect::<Vec<_>>()),
                [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
                plain => plain.iter().map(|&b| windows_letter(b)).collect(),
            };
            let words: String = words.chars().filter(|c| !c.is_control()).take(200).collect();
            Some(words.trim().to_string()).filter(|w| !w.is_empty())
        };
        Made { author: text("Author"), app: text("Creator"), maker: text("Producer") }
    })
}

/// Opens it, with all that is packed in it.
fn with<T>(data: &[u8], see: impl FnOnce(&Pdf) -> T) -> Option<T> {
    data.windows(5).take(1024).position(|w| w == b"%PDF-")?;
    let (at, lists) = places(data);
    let mut first = Pdf { data, packed: &[], at, lock: None };
    first.lock = first.find_lock()?;
    // Many things may be packed together in lists of their own. The later ones count.
    let mut packed = Vec::new();
    let mut inside = Vec::new();
    for (from, id) in lists {
        let Some((about, bytes)) = first.stream(id) else { continue };
        let (Some(count), Some(start)) = (about.get("N").and_then(|n| first.get(n).number()), about.get("First").and_then(|n| first.get(n).number())) else { continue };
        let mut r = Reader::new(&bytes, 0);
        for _ in 0..(count.max(0.0) as usize).min(bytes.len()) {
            let (Some(Thing::Number(id)), Some(Thing::Number(at))) = (r.next(1), r.next(1)) else { break };
            inside.push((id as u32, from, Place::Packed(packed.len(), start as usize + at as usize)));
        }
        packed.push(bytes);
    }
    let Pdf { mut at, lock, .. } = first;
    let mut newest: HashMap<u32, usize> = HashMap::new();
    for (id, from, place) in inside {
        let known = newest.get(&id).copied().or_else(|| if let Some(Place::File(there)) = at.get(&id) { Some(*there) } else { None });
        if known.is_none_or(|known| from > known) {
            newest.insert(id, from);
            at.insert(id, place);
        }
    }
    Some(see(&Pdf { data, packed: &packed, at, lock }))
}

/// Where each thing starts, and which of them are lists of things.
fn places(data: &[u8]) -> (HashMap<u32, Place>, Vec<(usize, u32)>) {
    let mut at = HashMap::new();
    let mut all: Vec<(usize, u32)> = Vec::new();
    let mut lists: Vec<usize> = Vec::new();
    let mut n = 0;
    while let Some(next) = data[n..].iter().position(|&b| b == b'j' || b == b'S') {
        let i = n + next;
        n = i + 1;
        if data[i] == b'j' {
            // 12 0 obj
            if i < 6 || &data[i - 2..=i] != b"obj" {
                continue;
            }
            let digits = |mut to: usize| {
                while to > 0 && is_space(data[to - 1]) {
                    to -= 1;
                }
                let mut from = to;
                while from > 0 && data[from - 1].is_ascii_digit() && to - from < 9 {
                    from -= 1;
                }
                (from < to).then(|| (from, data[from..to].iter().fold(0u32, |n, b| n * 10 + (b - b'0') as u32)))
            };
            if let Some((from, _)) = digits(i - 2)
                && from > 0
                && is_space(data[from - 1])
                && let Some((from, id)) = digits(from)
            {
                at.insert(id, Place::File(n));
                all.push((from, id));
            }
        } else if data[i..].starts_with(b"Stm") && i >= 4 && data[..i].ends_with(b"/Obj") {
            lists.push(i);
        }
    }
    let lists = lists.into_iter().filter_map(|i| all[..all.partition_point(|a| a.0 < i)].last().copied()).collect();
    (at, lists)
}

fn find_last(data: &[u8], what: &[u8]) -> Option<usize> {
    let (&first, mut to) = (what.first()?, data.len());
    while let Some(i) = data[..to].iter().rposition(|&b| b == first) {
        if data[i..].starts_with(what) && data.get(i + what.len()).is_none_or(|&b| ends_word(b)) {
            return Some(i + what.len());
        }
        to = i;
    }
    None
}

/// What stands in for a password that is not there.
const NO_PASSWORD: [u8; 32] = *b"\x28\xBF\x4E\x5E\x4E\x75\x8A\x41\x64\x00\x4E\x56\xFF\xFA\x01\x08\x2E\x2E\x00\xB6\xD0\x68\x3E\x80\x2F\x0C\xA9\xFE\x64\x53\x69\x7A";

fn rc4(key: &[u8], data: &mut [u8]) {
    if key.is_empty() {
        return;
    }
    let mut s: [u8; 256] = std::array::from_fn(|i| i as u8);
    let mut j = 0u8;
    for i in 0..256 {
        j = j.wrapping_add(s[i]).wrapping_add(key[i % key.len()]);
        s.swap(i, j as usize);
    }
    let (mut i, mut j) = (0u8, 0u8);
    for b in data {
        i = i.wrapping_add(1);
        j = j.wrapping_add(s[i as usize]);
        s.swap(i as usize, j as usize);
        *b ^= s[s[i as usize].wrapping_add(s[j as usize]) as usize];
    }
}

impl<'a> Pdf<'a> {
    /// The thing itself, wherever it stands.
    fn get(&self, thing: &Thing<'a>) -> Thing<'a> {
        let mut thing = thing.clone();
        for _ in 0..8 {
            let Thing::Ref(id) = thing else { break };
            thing = self.at(id).map_or(Thing::Word(b"null"), |(thing, _)| thing);
        }
        thing
    }

    /// A thing by its number, and where it ends.
    fn at(&self, id: u32) -> Option<(Thing<'a>, Option<usize>)> {
        match *self.at.get(&id)? {
            Place::File(at) => {
                let mut r = Reader::new(self.data, at);
                let thing = r.next(DEEP)?;
                Some((thing, Some(r.at)))
            }
            Place::Packed(list, at) => Some((Reader::new(self.packed.get(list)?, at).next(DEEP)?, None)),
        }
    }

    fn within(&self, thing: &Thing<'a>, name: &str) -> Option<Thing<'a>> {
        thing.get(name).map(|t| self.get(t))
    }

    /// What a thing says about itself, and its bytes as they stand in the file.
    fn raw(&self, id: u32) -> Option<(Thing<'a>, &'a [u8])> {
        let (about, Some(end)) = self.at(id)? else { return None };
        let mut r = Reader::new(self.data, end);
        r.skip();
        if !self.data[r.at..].starts_with(b"stream") {
            return None;
        }
        let mut from = r.at + 6;
        from += (self.data.get(from) == Some(&13)) as usize;
        from += (self.data.get(from) == Some(&10)) as usize;
        // It says how long it is. If that is wrong, the end is looked for.
        let said = self.within(&about, "Length").and_then(|n| n.number()).map(|n| from.saturating_add(n.max(0.0) as usize)).filter(|&to| {
            self.data.get(to..).is_some_and(|rest| rest[..rest.len().min(20)].windows(9).any(|w| w == b"endstream"))
        });
        let to = said.or_else(|| self.data[from..].windows(9).position(|w| w == b"endstream").map(|n| from + n)).unwrap_or(self.data.len());
        Some((about, &self.data[from..to]))
    }

    /// The same, with its bytes unpacked.
    fn stream(&self, id: u32) -> Option<(Thing<'a>, Vec<u8>)> {
        let (about, bytes) = self.raw(id)?;
        let mut bytes = bytes.to_vec();
        if let Some(lock) = &self.lock
            && !about.get("Type").is_some_and(|t| t.is("XRef"))
        {
            bytes = self.unlock(lock, id, bytes)?;
        }
        let filters = about.get("Filter").or(about.get("F")).map(|f| self.get(f));
        let filters = match filters {
            Some(Thing::List(list)) => list.iter().map(|f| self.get(f)).collect(),
            Some(one @ Thing::Name(_)) => vec![one],
            _ => vec![],
        };
        let how = about.get("DecodeParms").or(about.get("DP")).map(|f| self.get(f));
        for (n, filter) in filters.iter().enumerate() {
            let how = match &how {
                Some(Thing::List(list)) => list.get(n).map(|h| self.get(h)),
                Some(one) if n == 0 => Some(one.clone()),
                _ => None,
            };
            let how = |name: &str, usual: usize| how.as_ref().and_then(|h| self.within(h, name)?.number()).map_or(usual, |n| n.clamp(0.0, 65535.0) as usize);
            let Thing::Name(name) = filter else { return None };
            bytes = match *name {
                b"FlateDecode" | b"Fl" => undo_guess(unflate(&bytes), &how),
                b"LZWDecode" | b"LZW" => undo_guess(unlzw(&bytes, how("EarlyChange", 1) != 0), &how),
                b"ASCIIHexDecode" | b"AHx" => unpair(bytes.split(|&b| b == b'>').next()?),
                b"ASCII85Decode" | b"A85" => un85(&bytes),
                b"RunLengthDecode" | b"RL" => unrun(&bytes),
                b"Crypt" => bytes,
                _ => return None, // a picture
            };
        }
        Some((about, bytes))
    }

    /// None if it needs a password.
    fn find_lock(&self) -> Option<Option<Lock>> {
        let Some(at) = find_last(self.data, b"/Encrypt") else { return Some(None) };
        let how = self.get(&Reader::new(self.data, at).next(DEEP)?);
        let Thing::Dict(_) = how else { return Some(None) };
        let number = |name: &str| self.within(&how, name).and_then(|n| n.number()).map(|n| n as i64);
        let text = |name: &str| if let Some(Thing::Text(t)) = self.within(&how, name) { Some(t) } else { None };
        let (kind, turn) = (number("V")?, number("R")?);
        let (owner, user) = (text("O")?, text("U")?);
        let filter = self.within(&how, "CF").and_then(|all| self.within(&all, "StdCF")).and_then(|f| self.within(&f, "CFM"));
        if self.within(&how, "StmF").is_some_and(|f| f.is("Identity")) {
            return Some(None);
        }
        if turn >= 5 {
            let (salt, secret) = (user.get(40..48)?, text("UE")?);
            let key = if turn == 5 { windows::hash(256, &[salt])? } else { long_hash(salt)? };
            return Some(Some(Lock::Aes256(windows::aes(&key, &[0; 16], secret.get(..32)?, false)?)));
        }
        let long = if kind == 1 { 5 } else { (number("Length").unwrap_or(if kind >= 4 { 128 } else { 40 }) / 8).clamp(5, 16) as usize };
        let id = {
            // The first "/ID [" there is.
            let mut n = 0;
            loop {
                let Some(next) = self.data[n..].windows(3).position(|w| w == b"/ID") else { break Vec::new() };
                n += next + 3;
                if let Some(Thing::List(list)) = Reader::new(self.data, n).next(2)
                    && let Some(Thing::Text(id)) = list.first()
                {
                    break id.clone();
                }
            }
        };
        let may = (number("P")? as u32).to_le_bytes();
        let open = matches!(self.within(&how, "EncryptMetadata"), Some(Thing::Word(b"false"))) && turn >= 4;
        let mut key = windows::hash(5, &[&NO_PASSWORD, owner.get(..32)?, &may, &id, if open { &[0xFF; 4] } else { &[] }])?;
        if turn >= 3 {
            for _ in 0..50 {
                key = windows::hash(5, &[&key[..long]])?;
            }
        }
        key.truncate(long);
        // Whether it opens without a password.
        let mut proof = if turn == 2 { NO_PASSWORD.to_vec() } else { windows::hash(5, &[&NO_PASSWORD, &id])? };
        rc4(&key, &mut proof);
        if turn >= 3 {
            (1..20u8).for_each(|n| rc4(&key.iter().map(|b| b ^ n).collect::<Vec<_>>(), &mut proof));
        }
        if !user.starts_with(&proof[..16]) {
            return None;
        }
        Some(Some(if filter.is_some_and(|f| f.is("AESV2")) { Lock::Aes(key) } else { Lock::Rc4(key) }))
    }

    fn unlock(&self, lock: &Lock, id: u32, mut bytes: Vec<u8>) -> Option<Vec<u8>> {
        let own = |key: &[u8], more: &[u8]| {
            let mut own = windows::hash(5, &[key, &id.to_le_bytes()[..3], &[0, 0], more])?;
            own.truncate((key.len() + 5).min(16));
            Some(own)
        };
        let key = match lock {
            Lock::Rc4(key) => {
                rc4(&own(key, &[])?, &mut bytes);
                return Some(bytes);
            }
            Lock::Aes(key) => own(key, b"sAlT")?,
            Lock::Aes256(key) => key.clone(),
        };
        let whole = bytes.len() / 16 * 16;
        let (start, rest) = bytes.get(..whole)?.split_at_checked(16)?;
        windows::aes(&key, start.first_chunk::<16>()?, rest, false)
    }

    /// Every page, and what it uses. Pages take what they need from the group they are in.
    fn pages(&self) -> Vec<(Thing<'a>, Thing<'a>)> {
        let mut pages = Vec::new();
        let top = find_last(self.data, b"/Root").and_then(|at| Reader::new(self.data, at).next(DEEP)).map(|t| self.get(&t));
        let nothing = Thing::Dict(Vec::new());
        if let Some(Thing::Ref(top)) = top.as_ref().and_then(|t| t.get("Pages")) {
            let mut seen = HashSet::new();
            let mut line = vec![(*top, nothing.clone())];
            while let Some((id, resources)) = line.pop() {
                let Some((page, _)) = self.at(id).filter(|_| seen.insert(id)) else { continue };
                let resources = self.within(&page, "Resources").unwrap_or(resources);
                match self.within(&page, "Kids") {
                    Some(Thing::List(kids)) => line.extend(kids.iter().rev().filter_map(|k| if let Thing::Ref(k) = k { Some((*k, resources.clone())) } else { None })),
                    _ => pages.push((page, resources)),
                }
            }
        }
        if pages.is_empty() {
            let mut all: Vec<_> = self.at.keys().copied().collect();
            all.sort_unstable();
            for (page, _) in all.into_iter().filter_map(|id| self.at(id)) {
                if page.get("Type").is_some_and(|t| t.is("Page")) {
                    let resources = self.within(&page, "Resources").unwrap_or(nothing.clone());
                    pages.push((page, resources));
                }
            }
        }
        pages
    }
}

/// How the newest PDFs make a key: 64 rounds or more, each of them leading to the next.
fn long_hash(salt: &[u8]) -> Option<Vec<u8>> {
    let mut k = windows::hash(256, &[salt])?;
    let mut round = 0;
    loop {
        let one = k.repeat(64);
        let e = windows::aes(&k[..16], k[16..32].first_chunk::<16>()?, &one, true)?;
        let rest = e[..16].iter().map(|&b| b as u32).sum::<u32>() % 3;
        k = windows::hash([256, 384, 512][rest as usize], &[&e])?;
        round += 1;
        if round >= 64 && *e.last()? as usize + 32 <= round {
            k.truncate(32);
            return Some(k);
        }
    }
}

// ---------- Unpacking ----------

/// As much of it as there is, even if the end is broken.
fn unflate(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let from = if bytes.len() > 2 && bytes[0] & 15 == 8 && (bytes[0] as usize * 256 + bytes[1] as usize).is_multiple_of(31) { &bytes[2..] } else { bytes };
    let _ = inflate(from, &mut |more| {
        out.extend_from_slice(more);
        if out.len() > MOST { Err(Trouble::Stopped) } else { Ok(()) }
    });
    out
}

fn unlzw(bytes: &[u8], early: bool) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    // Where each word starts in what is out already, and how long it is.
    let mut words: Vec<(usize, usize)> = Vec::new();
    let (mut held, mut count, mut long) = (0u32, 0, 9);
    for &b in bytes {
        held = held << 8 | b as u32;
        count += 8;
        if count < long {
            continue;
        }
        count -= long;
        let code = (held >> count) as usize & ((1 << long) - 1);
        match code {
            256 => {
                words.clear();
                long = 9;
                continue;
            }
            257 => break,
            _ => {}
        }
        let from = out.len();
        if code < 256 {
            out.push(code as u8);
        } else if let Some(&(at, len)) = words.get(code - 258) {
            (at..at + len).for_each(|i| out.push(out[i]));
        } else {
            break;
        }
        // This word and the first letter of the next one make a new word. They will stand next to each other.
        if words.len() < 4096 - 258 {
            words.push((from, out.len() - from + 1));
        }
        let next = words.len() + 257 + early as usize;
        long = if next >= 2048 { 12 } else if next >= 1024 { 11 } else if next >= 512 { 10 } else { 9 };
        if out.len() > MOST {
            break;
        }
    }
    out
}

fn un85(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut five = Vec::with_capacity(5);
    let mut give = |five: &mut Vec<u8>| {
        let n = five.len();
        if n > 1 {
            five.resize(5, 84);
            let v = five.iter().fold(0u32, |v, &d| v.wrapping_mul(85).wrapping_add(d as u32));
            out.extend_from_slice(&v.to_be_bytes()[..n - 1]);
        }
        five.clear();
    };
    for &b in bytes {
        match b {
            b'z' if five.is_empty() => {
                five.resize(5, 0);
                give(&mut five);
            }
            b'!'..=b'u' => {
                five.push(b - b'!');
                if five.len() == 5 {
                    give(&mut five);
                }
            }
            b'~' => break,
            _ => {}
        }
    }
    give(&mut five);
    out
}

fn unrun(bytes: &[u8]) -> Vec<u8> {
    let (mut out, mut at) = (Vec::new(), 0);
    while let Some(&n) = bytes.get(at) {
        match n {
            128 => break,
            0..128 => {
                let to = (at + 2 + n as usize).min(bytes.len());
                out.extend_from_slice(&bytes[at + 1..to]);
                at = to;
            }
            _ => {
                let Some(&b) = bytes.get(at + 1) else { break };
                out.extend(std::iter::repeat_n(b, 257 - n as usize));
                at += 2;
            }
        }
        if out.len() > MOST {
            break;
        }
    }
    out
}

/// Some are packed as the difference to the line above.
fn undo_guess(bytes: Vec<u8>, how: &dyn Fn(&str, usize) -> usize) -> Vec<u8> {
    if how("Predictor", 1) < 10 {
        return bytes;
    }
    let deep = (how("Colors", 1) * how("BitsPerComponent", 8)).div_ceil(8).max(1);
    let line = (how("Columns", 1) * how("Colors", 1) * how("BitsPerComponent", 8)).div_ceil(8).max(1);
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    for row in bytes.chunks(line + 1) {
        let start = out.len();
        for (i, &b) in row[1..].iter().enumerate() {
            let left = if i >= deep { out[start + i - deep] } else { 0 };
            let up = if start >= line { out[start + i - line] } else { 0 };
            let both = if i >= deep && start >= line { out[start + i - line - deep] } else { 0 };
            let guess = match row[0] {
                1 => left,
                2 => up,
                3 => ((left as u16 + up as u16) / 2) as u8,
                4 => {
                    let p = left as i32 + up as i32 - both as i32;
                    let (a, b, c) = ((p - left as i32).abs(), (p - up as i32).abs(), (p - both as i32).abs());
                    if a <= b && a <= c { left } else if b <= c { up } else { both }
                }
                _ => 0,
            };
            out.push(b.wrapping_add(guess));
        }
        if row.len() <= line {
            break;
        }
    }
    out
}

// ---------- Letters ----------

/// What the drawings of a font stand for, and how wide they are.
struct Font {
    /// Two bytes for each letter instead of one.
    double: bool,
    /// The codes are letters already.
    letters: bool,
    means: HashMap<u32, String>,
    /// For fonts with one byte: the usual meaning.
    table: Option<Box<[char; 256]>>,
    widths: HashMap<u32, f32>,
    /// How wide the others are. None if nobody says.
    usual: Option<f32>,
    /// From the font's own measure to the size of the letters.
    scale: f32,
}

impl Font {
    fn new<'a>(pdf: &Pdf<'a>, font: &Thing<'a>) -> Font {
        let double = font.get("Subtype").is_some_and(|t| t.is("Type0"));
        let mut new = Font { double, letters: false, means: HashMap::new(), table: None, widths: HashMap::new(), usual: None, scale: 0.001 };
        if let Some(Thing::Ref(id)) = font.get("ToUnicode")
            && let Some((_, map)) = pdf.stream(*id)
        {
            read_map(&map, &mut new.means);
        }
        let number = |t: &Thing<'a>| if let Thing::Number(n) = pdf.get(t) { Some(n as f32) } else { None };
        if double {
            new.letters = matches!(font.get("Encoding"), Some(Thing::Name(name)) if name.windows(4).any(|w| w == b"UCS2") || name.windows(5).any(|w| w == b"UTF16"));
            let inner = pdf.within(font, "DescendantFonts").and_then(|f| f.list().first().map(|f| pdf.get(f)));
            let Some(inner) = inner else { return new };
            new.usual = Some(inner.get("DW").and_then(number).unwrap_or(1000.0));
            // Either a first one and the width of each, or a first and a last one and the same width for all.
            let widths = pdf.within(&inner, "W");
            let widths = widths.as_ref().map_or(&[][..], |w| w.list());
            let mut n = 0;
            while let Some(first) = widths.get(n).and_then(number) {
                match widths.get(n + 1).map(|w| pdf.get(w)) {
                    Some(Thing::List(list)) => {
                        new.widths.extend(list.iter().enumerate().filter_map(|(i, w)| Some((first as u32 + i as u32, number(w)?))));
                        n += 2;
                    }
                    Some(Thing::Number(last)) => {
                        let Some(w) = widths.get(n + 2).and_then(number) else { break };
                        if last as u32 >= first as u32 && last < 65536.0 {
                            new.widths.extend((first as u32..=last as u32).map(|c| (c, w)));
                        }
                        n += 3;
                    }
                    _ => break,
                }
            }
            return new;
        }
        if let Some(widths) = pdf.within(font, "Widths") {
            let first = font.get("FirstChar").and_then(number).unwrap_or(0.0) as u32;
            new.widths = widths.list().iter().enumerate().filter_map(|(i, w)| Some((first + i as u32, number(w)?))).collect();
            new.usual = Some(0.0);
        }
        if font.get("Subtype").is_some_and(|t| t.is("Type3")) {
            new.scale = pdf.within(font, "FontMatrix").and_then(|m| m.list().first().and_then(number)).unwrap_or(0.001).abs();
        }
        let encoding = pdf.within(font, "Encoding");
        let base = match &encoding {
            Some(name @ Thing::Name(_)) => Some(name.clone()),
            Some(about) => pdf.within(about, "BaseEncoding"),
            None => None,
        };
        let mac = base.is_some_and(|b| b.is("MacRomanEncoding"));
        let mut table: [char; 256] = std::array::from_fn(|b| match b {
            // Old scientific papers have joined letters here.
            11..=15 => ['ﬀ', 'ﬁ', 'ﬂ', 'ﬃ', 'ﬄ'][b - 11],
            0..32 => ' ',
            128.. if mac => MAC.chars().nth(b - 128).unwrap_or(' '),
            _ => windows_letter(b as u8),
        });
        if let Some(Thing::List(list)) = encoding.as_ref().and_then(|e| pdf.within(e, "Differences")) {
            let mut code = 0;
            for one in &list {
                match pdf.get(one) {
                    Thing::Number(n) => code = n.clamp(0.0, 255.0) as usize,
                    Thing::Name(name) => {
                        let letters = named(name);
                        let mut each = letters.chars();
                        if let (Some(letter), None) = (each.next(), each.next()) {
                            table[code.min(255)] = letter;
                        } else if !letters.is_empty() {
                            new.means.entry(code as u32).or_insert(letters);
                        }
                        code += 1;
                    }
                    _ => {}
                }
            }
        }
        new.table = Some(Box::new(table));
        new
    }

    /// The letters of a code, and how wide it is drawn.
    fn letter(&self, code: u32, out: &mut String) -> f32 {
        let from = out.len();
        let mut push = |c: char| match c {
            'ﬀ' => out.push_str("ff"),
            'ﬁ' => out.push_str("fi"),
            'ﬂ' => out.push_str("fl"),
            'ﬃ' => out.push_str("ffi"),
            'ﬄ' => out.push_str("ffl"),
            'ﬅ' | 'ﬆ' => out.push_str("st"),
            '\u{AD}' => {}
            c if (c as u32) < 32 || c == '\u{A0}' => out.push(' '),
            c => out.push(c),
        };
        if let Some(means) = self.means.get(&code) {
            means.chars().for_each(push);
        } else if let Some(table) = &self.table {
            push(table[(code & 255) as usize]);
        } else if self.letters {
            push(char::from_u32(code).unwrap_or(' '));
        }
        let guess = || match out[from..].chars().next() {
            Some('i' | 'j' | 'l' | 't' | 'f' | 'r' | 'I' | ' ' | '.' | ',' | ':' | ';' | '\'' | '!' | '|' | '(' | ')' | '-') => 290.0,
            Some('m' | 'M' | 'W' | 'w' | '@') => 830.0,
            Some(c) if c.is_uppercase() => 680.0,
            _ => 540.0,
        };
        self.widths.get(&code).copied().or(self.usual).unwrap_or_else(guess) * self.scale
    }
}

/// The list that says which letters the codes stand for.
fn read_map(map: &[u8], means: &mut HashMap<u32, String>) {
    let code = |t: &[u8]| t.iter().take(4).fold(0u32, |n, &b| n << 8 | b as u32);
    let letters = |t: &[u8]| match t {
        [one] => (*one as char).to_string(),
        _ => String::from_utf16_lossy(&t.as_chunks::<2>().0.iter().map(|&c| u16::from_be_bytes(c)).collect::<Vec<_>>()),
    };
    let mut r = Reader::new(map, 0);
    let mut held: Vec<Thing> = Vec::new();
    while let Some(thing) = r.next(4) {
        let Thing::Word(word) = &thing else {
            held.push(thing);
            continue;
        };
        match *word {
            b"endbfchar" => {
                for pair in held.as_chunks::<2>().0 {
                    if let [Thing::Text(from), Thing::Text(to)] = pair {
                        means.insert(code(from), letters(to));
                    }
                }
            }
            b"endbfrange" => {
                for three in held.as_chunks::<3>().0 {
                    let [Thing::Text(from), Thing::Text(to), means_what] = three else { continue };
                    let (from, to) = (code(from), code(to));
                    if to < from || to - from > 65535 {
                        continue;
                    }
                    match means_what {
                        Thing::Text(first) => {
                            let mut first = first.clone();
                            for c in from..=to {
                                means.insert(c, letters(&first));
                                for b in first.iter_mut().rev() {
                                    *b = b.wrapping_add(1);
                                    if *b != 0 {
                                        break;
                                    }
                                }
                            }
                        }
                        Thing::List(list) => means.extend(list.iter().zip(from..=to).filter_map(|(t, c)| if let Thing::Text(t) = t { Some((c, letters(t))) } else { None })),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
        held.clear();
    }
}

/// One byte for each letter, the way Windows does it in the west.
pub(crate) fn windows_letter(b: u8) -> char {
    const ODD: [char; 32] = ['€', '•', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '•', 'Ž', '•', '•', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '•', 'ž', 'Ÿ'];
    if (0x80..0xA0).contains(&b) { ODD[b as usize - 0x80] } else { b as char }
}

/// And the way the Mac did it.
const MAC: &str = "ÄÅÇÉÑÖÜáàâäãåçéèêëíìîïñóòôöõúùûü†°¢£§•¶ß®©™´¨≠ÆØ∞±≤≥¥µ∂∑∏π∫ªºΩæø¿¡¬√ƒ≈∆«»…\u{A0}ÀÃÕŒœ–—“”‘’÷◊ÿŸ⁄€‹›ﬁﬂ‡·‚„‰ÂÊÁËÈÍÎÏÌÓÔ\u{F8FF}ÒÚÛÙıˆ˜¯˘˙˚¸˝˛ˇ";

/// The letter behind a name such as "eacute". Nothing if the name says nothing.
fn named(name: &[u8]) -> String {
    const SIGNS: &str = "space  exclam ! quotedbl \" numbersign # dollar $ percent % ampersand & quotesingle ' parenleft ( parenright ) asterisk * plus + comma , hyphen - period . slash / colon : semicolon ; less < equal = greater > question ? at @ bracketleft [ backslash \\ bracketright ] asciicircum ^ underscore _ grave ` braceleft { bar | braceright } asciitilde ~ zero 0 one 1 two 2 three 3 four 4 five 5 six 6 seven 7 eight 8 nine 9 fi ﬁ fl ﬂ ff ﬀ ffi ﬃ ffl ﬄ quoteleft ‘ quoteright ’ quotedblleft “ quotedblright ” quotesinglbase ‚ quotedblbase „ guillemotleft « guillemotright » guilsinglleft ‹ guilsinglright › endash – emdash — bullet • ellipsis … dagger † daggerdbl ‡ section § paragraph ¶ germandbls ß ae æ AE Æ oe œ OE Œ oslash ø Oslash Ø lslash ł Lslash Ł eth ð Eth Ð thorn þ Thorn Þ dcroat đ Dcroat Đ dotlessi ı Euro € sterling £ yen ¥ cent ¢ florin ƒ degree ° plusminus ± multiply × divide ÷ minus − mu µ copyright © registered ® trademark ™ exclamdown ¡ questiondown ¿ ordfeminine ª ordmasculine º onehalf ½ onequarter ¼ threequarters ¾ periodcentered · nbspace  sfthyphen - alpha α beta β gamma γ delta δ epsilon ε theta θ lambda λ pi π sigma σ tau τ phi φ omega ω Delta Δ Sigma Σ Omega Ω";
    const MARKS: [(&str, char); 14] = [("grave", '\u{300}'), ("acute", '\u{301}'), ("circumflex", '\u{302}'), ("tilde", '\u{303}'), ("macron", '\u{304}'), ("breve", '\u{306}'), ("dotaccent", '\u{307}'), ("dieresis", '\u{308}'), ("ring", '\u{30A}'), ("hungarumlaut", '\u{30B}'), ("caron", '\u{30C}'), ("cedilla", '\u{327}'), ("commaaccent", '\u{326}'), ("ogonek", '\u{328}')];
    let Ok(name) = std::str::from_utf8(name) else { return String::new() };
    let name = name.split('.').next().unwrap_or(name);
    if name.len() == 1 {
        return name.into();
    }
    let mut words = SIGNS.split(' ');
    while let (Some(word), Some(letter)) = (words.next(), words.next()) {
        if word == name {
            return if letter.is_empty() { " ".into() } else { letter.into() };
        }
    }
    let number = |hex: &str| (hex.len() >= 4 && hex.len().is_multiple_of(2)).then(|| u32::from_str_radix(hex, 16).ok().and_then(char::from_u32)).flatten();
    if let Some(letter) = name.strip_prefix("uni").and_then(|hex| number(hex.get(..4)?)).or_else(|| number(name.strip_prefix('u')?)) {
        return letter.into();
    }
    let Some(first) = name.chars().next().filter(char::is_ascii_alphabetic) else { return String::new() };
    MARKS.iter().find(|m| m.0 == &name[1..]).map_or(String::new(), |m| [first, m.1].iter().collect())
}

// ---------- Drawing ----------

/// Six numbers that say how something is moved, turned and scaled.
type Turn = [f64; 6];
const STAYS: Turn = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

fn both(a: Turn, b: Turn) -> Turn {
    [a[0] * b[0] + a[1] * b[2], a[0] * b[1] + a[1] * b[3], a[2] * b[0] + a[3] * b[2], a[2] * b[1] + a[3] * b[3], a[4] * b[0] + a[5] * b[2] + b[4], a[4] * b[1] + a[5] * b[3] + b[5]]
}

struct Writer<'p, 'a> {
    pdf: &'p Pdf<'a>,
    out: &'p mut String,
    enough: usize,
    steps: usize,
    /// By the number of the font.
    fonts: HashMap<u32, Rc<Font>>,
    /// Where the last letter ended.
    end: Option<(f64, f64)>,
    size: f64,
}

/// How letters are drawn from here on.
#[derive(Clone)]
struct State {
    turn: Turn,
    font: Option<Rc<Font>>,
    size: f64,
    letter_gap: f64,
    word_gap: f64,
    wide: f64,
    lead: f64,
    rise: f64,
}

impl<'p, 'a> Writer<'p, 'a> {
    fn full(&self) -> bool {
        self.out.len() > self.enough || self.steps > STEPS
    }

    fn page(&mut self, page: &Thing<'a>, resources: &Thing<'a>) {
        let pdf = self.pdf;
        let mut drawing = Vec::new();
        match page.get("Contents") {
            Some(one @ Thing::Ref(id)) => match pdf.get(one) {
                Thing::List(list) => list.iter().for_each(|part| self.part(part, &mut drawing)),
                _ => drawing = pdf.stream(*id).map(|s| s.1).unwrap_or_default(),
            },
            Some(Thing::List(list)) => list.iter().for_each(|part| self.part(part, &mut drawing)),
            _ => {}
        }
        self.end = None;
        self.draw(&drawing, resources, STAYS, 8);
        // What somebody wrote into a form, or on a note.
        if let Some(Thing::List(notes)) = pdf.within(page, "Annots") {
            for note in notes.iter().map(|n| pdf.get(n)) {
                if let Some(Thing::Ref(id)) = pdf.within(&note, "AP").and_then(|looks| looks.get("N").cloned())
                    && let Some((about, bytes)) = pdf.stream(id)
                {
                    self.new_line();
                    let resources = pdf.within(&about, "Resources").unwrap_or(resources.clone());
                    self.draw(&bytes, &resources, STAYS, 6);
                }
                if self.full() {
                    break;
                }
            }
        }
        self.new_line();
    }

    fn part(&self, part: &Thing<'a>, drawing: &mut Vec<u8>) {
        if let Thing::Ref(id) = part
            && let Some((_, bytes)) = self.pdf.stream(*id)
        {
            drawing.extend(bytes);
            drawing.push(b'\n');
        }
    }

    fn new_line(&mut self) {
        if !self.out.is_empty() && !self.out.ends_with('\n') {
            self.out.push('\n');
        }
        self.end = None;
    }

    fn font(&mut self, resources: &Thing<'a>, name: &[u8]) -> Option<Rc<Font>> {
        let all = self.pdf.within(resources, "Font")?;
        let one = all.get(std::str::from_utf8(name).ok()?)?;
        let Thing::Ref(id) = one else { return Some(Rc::new(Font::new(self.pdf, one))) };
        if let Some(font) = self.fonts.get(id) {
            return Some(font.clone());
        }
        let font = Rc::new(Font::new(self.pdf, &self.pdf.get(one)));
        self.fonts.insert(*id, font.clone());
        Some(font)
    }

    fn draw(&mut self, drawing: &[u8], resources: &Thing<'a>, turn: Turn, deep: usize) {
        let mut now = State { turn, font: None, size: 1.0, letter_gap: 0.0, word_gap: 0.0, wide: 1.0, lead: 0.0, rise: 0.0 };
        let mut kept: Vec<State> = Vec::new();
        let (mut line, mut at) = (STAYS, STAYS);
        let mut r = Reader::new(drawing, 0);
        let mut held: Vec<Thing> = Vec::new();
        while let Some(thing) = r.next(4) {
            self.steps += 1;
            let Thing::Word(word) = thing else {
                if held.len() < 64 {
                    held.push(thing);
                }
                continue;
            };
            let n = |back: usize| held.len().checked_sub(back).and_then(|i| held[i].number()).unwrap_or(0.0);
            let six = || [n(6), n(5), n(4), n(3), n(2), n(1)];
            let mut next_line = |x: f64, y: f64, at: &mut Turn| {
                line = both([1.0, 0.0, 0.0, 1.0, x, y], line);
                *at = line;
            };
            match word {
                b"q" if kept.len() < 256 => kept.push(now.clone()),
                b"Q" => now = kept.pop().unwrap_or(now),
                b"cm" => now.turn = both(six(), now.turn),
                b"BT" => (line, at) = (STAYS, STAYS),
                b"Tf" => {
                    now.size = n(1);
                    if let Some(Thing::Name(name)) = held.len().checked_sub(2).map(|i| &held[i]) {
                        now.font = self.font(resources, name);
                    }
                }
                b"Tc" => now.letter_gap = n(1),
                b"Tw" => now.word_gap = n(1),
                b"Tz" => now.wide = n(1) / 100.0,
                b"TL" => now.lead = n(1),
                b"Ts" => now.rise = n(1),
                b"Tm" => (line, at) = (six(), six()),
                b"Td" => next_line(n(2), n(1), &mut at),
                b"TD" => {
                    now.lead = -n(1);
                    next_line(n(2), n(1), &mut at);
                }
                b"T*" => next_line(0.0, -now.lead, &mut at),
                b"Tj" | b"'" | b"\"" => {
                    if word == b"\"" {
                        (now.word_gap, now.letter_gap) = (n(3), n(2));
                    }
                    if word != b"Tj" {
                        next_line(0.0, -now.lead, &mut at);
                    }
                    if let Some(Thing::Text(text)) = held.last() {
                        self.show(&now, &mut at, text);
                    }
                }
                b"TJ" => {
                    for one in held.last().map_or(&[][..], |l| l.list()) {
                        match one {
                            Thing::Text(text) => self.show(&now, &mut at, text),
                            Thing::Number(back) => at = both([1.0, 0.0, 0.0, 1.0, -back / 1000.0 * now.size * now.wide, 0.0], at),
                            _ => {}
                        }
                    }
                }
                b"Do" if deep > 0 => {
                    let drawn = held.last().and_then(|name| if let Thing::Name(name) = name { std::str::from_utf8(name).ok() } else { None });
                    let all = self.pdf.within(resources, "XObject");
                    if let Some(Thing::Ref(id)) = drawn.and_then(|name| all.as_ref()?.get(name))
                        && self.pdf.at(*id).is_some_and(|(about, _)| about.get("Subtype").is_some_and(|t| t.is("Form")))
                        && let Some((about, bytes)) = self.pdf.stream(*id)
                    {
                        let own = self.pdf.within(&about, "Resources").unwrap_or(resources.clone());
                        let moved: Vec<f64> = self.pdf.within(&about, "Matrix").map_or(Vec::new(), |m| m.list().iter().filter_map(Thing::number).collect());
                        let turn = moved.first_chunk::<6>().map_or(now.turn, |m| both(*m, now.turn));
                        self.steps += bytes.len() / 64;
                        self.draw(&bytes, &own, turn, deep - 1);
                    }
                }
                b"ID" => {
                    // A small picture in between. It ends with EI.
                    let from = r.at;
                    let end = drawing[from..].windows(4).position(|w| is_space(w[0]) && &w[1..3] == b"EI" && is_space(w[3]));
                    r.at = end.map_or(drawing.len(), |n| from + n + 3);
                }
                _ => {}
            }
            held.clear();
            if self.full() {
                return;
            }
        }
    }

    fn show(&mut self, now: &State, at: &mut Turn, text: &[u8]) {
        let Some(font) = &now.font else { return };
        let mut letters = String::new();
        let from = both(*at, now.turn);
        let mut across = 0.0;
        let mut code = |code: u32, single: bool| {
            across += (font.letter(code, &mut letters) as f64 * now.size + now.letter_gap + if single && code == 32 { now.word_gap } else { 0.0 }) * now.wide;
        };
        if font.double {
            text.chunks(2).for_each(|two| code(two.iter().fold(0, |n, &b| n << 8 | b as u32), false));
        } else {
            text.iter().for_each(|&b| code(b as u32, true));
        }
        *at = both([1.0, 0.0, 0.0, 1.0, across, 0.0], *at);
        let to = both(*at, now.turn);
        // How big the letters are on the page, and which way they run.
        let (dx, dy) = (from[0], from[1]);
        let long = dx.hypot(dy);
        let size = (long * now.size * now.wide.abs().max(0.01)).abs();
        if size.is_nan() || size <= 0.0 || letters.is_empty() {
            return;
        }
        if let Some((x, y)) = self.end {
            let (x, y) = (from[4] - x, from[5] - y);
            let along = (x * dx + y * dy) / long;
            let aside = (x * dy - y * dx).abs() / long;
            let big = size.max(self.size);
            if aside > big * 0.6 || along < -big * 2.0 {
                if !self.out.ends_with('\n') {
                    self.out.push('\n');
                }
            } else if (along > size * 0.15 || along < -size * 0.6) && !self.out.ends_with([' ', '\n']) && !letters.starts_with(' ') {
                self.out.push(' ');
            }
        }
        self.out.push_str(&letters);
        self.end = Some((to[4], to[5]));
        self.size = size;
    }
}
