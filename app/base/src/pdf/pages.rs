//! New PDFs out of the pages of others: joined, taken apart, turned, and signed. Everything a page needs is copied as it
//! is, and only that: what belonged to a page that is left out is not in the new file any more.

use super::{DEEP, Pdf, Reader, Thing, find_last, is_space, with};
use std::collections::{HashMap, HashSet};
use std::io::Write;

/// No PDF has more pages than this, or more bookmarks.
const MOST: usize = 100_000;
/// So many small things are packed together.
const TOGETHER: usize = 200;

/// Why it cannot be done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum No {
    /// It needs a password, or whoever made it wants it to stay as it is.
    Locked,
    Broken,
    Stopped,
}

/// A line drawn by hand on a page. Places go from the upper left corner of the page as it is seen, from 0 to 1.
#[derive(Clone, Debug, PartialEq)]
pub struct Ink {
    pub lines: Vec<Vec<[f32; 2]>>,
    /// How thick, in points. 72 of them are an inch.
    pub thick: f32,
    pub colour: [f32; 3],
}

/// One page of the new file.
#[derive(Clone, Debug, PartialEq)]
pub struct Take {
    /// Which one it is in the old file. 0 is the first.
    pub page: usize,
    /// Turned to the right by so many quarters more.
    pub turns: u8,
    pub ink: Option<Ink>,
}

/// What a PDF is like from the outside.
#[derive(Clone, Debug, PartialEq)]
pub struct Book {
    /// How wide and how high each page is as it is seen, in points.
    pub pages: Vec<(f32, f32)>,
    /// Somebody signed it with a certificate, which only counts for the file as it is.
    pub sealed: bool,
}

pub fn look(data: &[u8]) -> Result<Book, No> {
    open(data, |pdf| {
        let pages: Vec<(f32, f32)> = leaves(pdf).iter().map(|leaf| {
            let (b, turn) = (leaf.seen(pdf), leaf.turn(pdf));
            let (w, h) = ((b[2] - b[0]) as f32, (b[3] - b[1]) as f32);
            if turn % 2 == 1 { (h, w) } else { (w, h) }
        }).collect();
        if pages.is_empty() { Err(No::Broken) } else { Ok(Book { pages, sealed: find_last(data, b"/ByteRange").is_some() }) }
    })?
}

fn open<T>(data: &[u8], see: impl FnOnce(&Pdf) -> T) -> Result<T, No> {
    if let Some(at) = find_last(data, b"/Encrypt")
        && matches!(Reader::new(data, at).next(DEEP), Some(Thing::Ref(_) | Thing::Dict(_)))
    {
        return Err(No::Locked);
    }
    with(data, see).ok_or(No::Broken)
}

/// A page, with what it has from the group it is in.
struct Leaf<'a> {
    id: u32,
    all: Vec<(&'a [u8], Thing<'a>)>,
}

/// What a page can have from its group.
const FROM_ABOVE: [&str; 4] = ["Resources", "MediaBox", "CropBox", "Rotate"];

impl<'a> Leaf<'a> {
    fn get(&self, name: &str) -> Option<&Thing<'a>> {
        self.all.iter().find(|a| a.0 == name.as_bytes()).map(|a| &a.1)
    }

    /// How often it is turned by a quarter.
    fn turn(&self, pdf: &Pdf<'a>) -> u8 {
        self.get("Rotate").and_then(|t| pdf.get(t).number()).map_or(0, |n| (n as i64 / 90).rem_euclid(4) as u8)
    }

    /// The part of the page that is seen: left, low, right and high.
    fn seen(&self, pdf: &Pdf<'a>) -> [f64; 4] {
        let of = |name: &str| {
            let list = pdf.get(self.get(name)?);
            let n: Vec<f64> = list.list().iter().filter_map(|n| pdf.get(n).number()).collect();
            let &[a, b, c, d] = &n[..] else { return None };
            Some([a.min(c), b.min(d), a.max(c), b.max(d)]).filter(|b| b[2] - b[0] > 0.0 && b[3] - b[1] > 0.0)
        };
        let whole = of("MediaBox").unwrap_or([0.0, 0.0, 612.0, 792.0]);
        let Some(cut) = of("CropBox") else { return whole };
        let both = [cut[0].max(whole[0]), cut[1].max(whole[1]), cut[2].min(whole[2]), cut[3].min(whole[3])];
        if both[2] > both[0] && both[3] > both[1] { both } else { whole }
    }
}

fn root<'a>(pdf: &Pdf<'a>) -> Option<Thing<'a>> {
    let top = find_last(pdf.data, b"/Root").and_then(|at| Reader::new(pdf.data, at).next(DEEP)).map(|t| pdf.get(&t));
    top.filter(|t| t.get("Pages").is_some()).or_else(|| {
        let mut all: Vec<u32> = pdf.at.keys().copied().collect();
        all.sort_unstable();
        all.into_iter().rev().filter_map(|id| pdf.at(id)).map(|t| t.0).find(|t| t.get("Type").is_some_and(|t| t.is("Catalog")))
    })
}

fn leaves<'a>(pdf: &Pdf<'a>) -> Vec<Leaf<'a>> {
    let mut pages = Vec::new();
    let mut groups = HashSet::new();
    if let Some(&Thing::Ref(top)) = root(pdf).as_ref().and_then(|t| t.get("Pages")) {
        let mut line = vec![(top, Vec::new())];
        while let Some((id, above)) = line.pop() {
            let Some((Thing::Dict(mut all), _)) = pdf.at(id) else { continue };
            for (name, what) in above {
                if !all.iter().any(|a| a.0 == name) {
                    all.push((name, what));
                }
            }
            let kids = all.iter().find(|a| a.0 == b"Kids").map(|k| pdf.get(&k.1));
            if let Some(Thing::List(kids)) = kids {
                if groups.insert(id) {
                    let above: Vec<_> = all.into_iter().filter(|a| FROM_ABOVE.iter().any(|f| f.as_bytes() == a.0)).collect();
                    line.extend(kids.iter().rev().filter_map(|k| if let Thing::Ref(k) = k { Some((*k, above.clone())) } else { None }));
                }
            } else if pages.len() < MOST {
                pages.push(Leaf { id, all });
            }
        }
    }
    if pages.is_empty() {
        let mut all: Vec<u32> = pdf.at.keys().copied().collect();
        all.sort_unstable();
        for id in all {
            if let Some((page @ Thing::Dict(_), _)) = pdf.at(id)
                && page.get("Type").is_some_and(|t| t.is("Page"))
                && let Thing::Dict(all) = page
            {
                pages.push(Leaf { id, all });
            }
        }
    }
    pages
}

/// A bookmark, and those under it.
struct Mark {
    /// All it says about itself, as it is written.
    says: Vec<u8>,
    kids: Vec<Mark>,
}

/// Something of the new file, as it is written, and whether it has bytes behind it.
#[derive(Default)]
struct Done {
    bytes: Vec<u8>,
    stream: bool,
}

/// Layers that can be shown and hidden: all it says about them, their numbers, and those that are hidden.
struct Layers {
    whole: Vec<u8>,
    all: Vec<usize>,
    off: Vec<usize>,
}

/// Another JPEG for this one, with how wide and high it is. None leaves it as it is.
pub type Swap = Box<dyn Fn(&[u8]) -> Option<(Vec<u8>, u32, u32)>>;

/// Puts a new PDF together, one old one after the other.
#[derive(Default)]
pub struct Builder {
    /// Every photo in it goes through this, if it is there.
    pub swap: Option<Swap>,
    all: Vec<Done>,
    pages: Vec<usize>,
    marks: Vec<Mark>,
    fields: Vec<usize>,
    /// The names of the fields that are in it already.
    names: HashSet<Vec<u8>>,
    /// What else the form says, from the first file that has one.
    form: Vec<u8>,
    layers: Vec<Layers>,
    /// What else the file says about itself.
    more: Vec<u8>,
    about: Option<usize>,
}

/// A number as short as it can be.
fn number(out: &mut Vec<u8>, n: f64) {
    if n.fract() == 0.0 && n.abs() < 9e15 {
        let _ = write!(out, "{}", n as i64);
    } else {
        let text = format!("{n:.10}");
        out.extend(text.trim_end_matches('0').trim_end_matches('.').as_bytes());
    }
}

fn text(out: &mut Vec<u8>, text: &[u8]) {
    out.push(b'(');
    for &b in text {
        match b {
            b'(' | b')' | b'\\' => out.extend([b'\\', b]),
            13 => out.extend(b"\\r"),
            b => out.push(b),
        }
    }
    out.push(b')');
}

/// Copies from one old file.
struct Copier<'x, 'a> {
    pdf: &'x Pdf<'a>,
    to: &'x mut Builder,
    /// The new number of everything that was named so far.
    map: HashMap<u32, usize>,
    /// Pages that are left out, and what lies on them.
    gone: HashSet<u32>,
    /// What still has to be copied.
    line: Vec<u32>,
    /// All of the file is taken, in the same order.
    whole: bool,
    /// Places in the file that have a name.
    places: HashMap<Vec<u8>, Thing<'a>>,
    /// Fields that need another name.
    renamed: HashMap<u32, Vec<u8>>,
}

impl<'a> Copier<'_, 'a> {
    fn new_number(&mut self) -> usize {
        self.to.all.push(Done::default());
        self.to.all.len()
    }

    fn number_of(&mut self, id: u32) -> usize {
        if let Some(&n) = self.map.get(&id) {
            return n;
        }
        let n = self.new_number();
        self.map.insert(id, n);
        self.line.push(id);
        n
    }

    fn is_gone(&self, thing: &Thing) -> bool {
        matches!(thing, Thing::Ref(id) if self.gone.contains(id))
    }

    /// Where a link goes, if that is still there.
    fn place(&self, to: &Thing<'a>) -> Option<Thing<'a>> {
        let mut to = self.pdf.get(to);
        for _ in 0..4 {
            to = match &to {
                Thing::Name(name) => self.pdf.get(self.places.get(*name)?),
                Thing::Text(name) => self.pdf.get(self.places.get(name)?),
                Thing::Dict(_) => self.pdf.within(&to, "D")?,
                _ => break,
            };
        }
        let there = |t: &Thing| if let Thing::Ref(id) = t { self.map.contains_key(id) && !self.gone.contains(id) } else { true };
        to.list().first().is_some_and(there).then_some(to)
    }

    fn put(&mut self, thing: &Thing<'a>, out: &mut Vec<u8>) {
        match thing {
            Thing::Number(n) => number(out, *n),
            Thing::Name(name) => {
                out.push(b'/');
                out.extend(*name);
            }
            Thing::Text(t) => text(out, t),
            Thing::List(list) => {
                out.push(b'[');
                for one in list {
                    self.put(one, out);
                    out.push(b' ');
                }
                out.push(b']');
            }
            Thing::Dict(all) => {
                out.extend(b"<<");
                self.inside(all, &[], out);
                out.extend(b">>");
            }
            Thing::Ref(id) => {
                if self.gone.contains(id) || !self.pdf.at.contains_key(id) {
                    out.extend(b"null");
                } else {
                    let n = self.number_of(*id);
                    let _ = write!(out, "{n} 0 R");
                }
            }
            Thing::Word(word @ (b"true" | b"false")) => out.extend(*word),
            Thing::Word(_) => out.extend(b"null"),
        }
    }

    /// All that a thing says about itself, without these.
    fn inside(&mut self, all: &[(&'a [u8], Thing<'a>)], without: &[&str], out: &mut Vec<u8>) {
        let is = |name: &str, what: &str| all.iter().any(|a| a.0 == name.as_bytes() && a.1.is(what));
        let (jumps, seal) = (is("S", "GoTo"), is("FT", "Sig"));
        for (name, what) in all {
            if without.iter().any(|w| w.as_bytes() == *name) || seal && *name == b"V" || !self.whole && matches!(*name, b"StructParent" | b"StructParents") {
                continue;
            }
            let own;
            let what = match *name {
                b"Dest" | b"D" if *name == b"Dest" || jumps => {
                    let Some(place) = self.place(what) else { continue };
                    own = place;
                    &own
                }
                b"Kids" | b"Annots" | b"Fields" if !self.gone.is_empty() => {
                    let Thing::List(list) = self.pdf.get(what) else { continue };
                    own = Thing::List(list.into_iter().filter(|t| !self.is_gone(t)).collect());
                    &own
                }
                _ => what,
            };
            out.push(b'/');
            out.extend(*name);
            out.push(b' ');
            self.put(what, out);
        }
    }

    /// Copies everything that was named and is not there yet.
    fn rest(&mut self, go_on: &dyn Fn() -> bool) -> Result<(), No> {
        while let Some(id) = self.line.pop() {
            if !go_on() {
                return Err(No::Stopped);
            }
            let n = self.map[&id];
            let mut out = Vec::new();
            let mut stream = false;
            if let Some((Thing::Dict(all), bytes)) = self.pdf.raw(id) {
                out.extend(b"<<");
                // Photos lie in it as whole JPEG files. Not those with inks for printing, and not those that are masks.
                let says = |name: &str, what: &str| all.iter().any(|a| a.0 == name.as_bytes() && matches!(self.pdf.get(&a.1), ref t if t.is(what) || matches!(t, Thing::List(l) if l.len() == 1 && self.pdf.get(&l[0]).is(what))));
                // And none whose colours are numbers of a list, or are written in a way of their own.
                let get = |name: &str| all.iter().find(|a| a.0 == name.as_bytes()).map(|a| self.pdf.get(&a.1));
                let own = |t: &Thing| matches!(self.pdf.get(t), Thing::Dict(d) if d.iter().any(|a| a.0 == b"ColorTransform"));
                let odd = matches!(get("ColorSpace"), Some(Thing::List(l)) if l.first().is_some_and(|f| self.pdf.get(f).is("Indexed")))
                    || matches!(get("Mask"), Some(Thing::List(_)))
                    || get("DecodeParms").is_some_and(|p| own(&p) || matches!(&p, Thing::List(l) if l.iter().any(own)));
                let new = self.to.swap.as_ref().filter(|_| !odd && says("Subtype", "Image") && says("Filter", "DCTDecode")).and_then(|swap| swap(bytes)).filter(|new| new.0.len() < bytes.len());
                if let Some((_, wide, high)) = &new {
                    self.inside(&all, &["Length", "Width", "Height"], &mut out);
                    let _ = write!(out, "/Width {wide} /Height {high}");
                } else {
                    self.inside(&all, &["Length"], &mut out);
                }
                let bytes = new.as_ref().map_or(bytes, |new| &new.0);
                let _ = write!(out, "/Length {}>>\nstream\n", bytes.len());
                out.extend(bytes);
                out.extend(b"\nendstream");
                stream = true;
            } else if let (Some(name), Some((Thing::Dict(mut all), _))) = (self.renamed.get(&id).cloned(), self.pdf.at(id)) {
                all.retain(|a| a.0 != b"T");
                all.push((b"T", Thing::Text(name)));
                self.put(&Thing::Dict(all), &mut out);
            } else if let Some((thing, _)) = self.pdf.at(id) {
                self.put(&thing, &mut out);
            }
            self.to.all[n - 1] = Done { bytes: out, stream };
        }
        Ok(())
    }

    /// The names of places: in one list, or in a tree of them.
    fn find_places(&mut self, root: &Thing<'a>) {
        if let Some(Thing::Dict(all)) = self.pdf.within(root, "Dests") {
            self.places.extend(all.into_iter().map(|(name, to)| (name.to_vec(), to)));
        }
        let Some(top) = self.pdf.within(root, "Names").and_then(|n| n.get("Dests").cloned()) else { return };
        let (mut line, mut seen) = (vec![top], HashSet::new());
        while let Some(one) = line.pop() {
            if let Thing::Ref(id) = one
                && !seen.insert(id)
            {
                continue;
            }
            let one = self.pdf.get(&one);
            if let Some(Thing::List(names)) = self.pdf.within(&one, "Names") {
                for pair in names.chunks_exact(2) {
                    if let Thing::Text(name) = self.pdf.get(&pair[0]) {
                        self.places.insert(name, pair[1].clone());
                    }
                }
            }
            if let Some(Thing::List(kids)) = self.pdf.within(&one, "Kids") {
                line.extend(kids);
            }
        }
    }

    /// The bookmarks of the file, without those that lead to a page that is gone.
    fn marks(&mut self, first: Option<&Thing<'a>>, seen: &mut HashSet<u32>, deep: usize) -> Vec<Mark> {
        let (mut marks, mut next) = (Vec::new(), first.cloned());
        while let Some(Thing::Ref(id)) = next {
            if deep == 0 || seen.len() > MOST || !seen.insert(id) {
                break;
            }
            let Some((one @ Thing::Dict(_), _)) = self.pdf.at(id) else { break };
            let kids = self.marks(one.get("First"), seen, deep - 1);
            let act = self.pdf.within(&one, "A");
            let jumps = act.as_ref().is_some_and(|a| a.get("S").is_some_and(|s| s.is("GoTo")));
            let to = one.get("Dest").or(act.as_ref().filter(|_| jumps).and_then(|a| a.get("D"))).map(|t| self.place(t));
            if !(matches!(to, Some(None)) && kids.is_empty()) {
                let mut says = Vec::new();
                for name in ["Title", "C", "F"] {
                    if let Some(what) = self.pdf.within(&one, name) {
                        let _ = write!(says, "/{name} ");
                        self.put(&what, &mut says);
                    }
                }
                match (to, act) {
                    (Some(Some(place)), _) => {
                        says.extend(b"/Dest ");
                        self.put(&place, &mut says);
                    }
                    (None, Some(act)) => {
                        says.extend(b"/A ");
                        self.put(&act, &mut says);
                    }
                    _ => {}
                }
                marks.push(Mark { says, kids });
            }
            next = one.get("Next").cloned();
        }
        marks
    }

    /// The fields of a form that are on the pages that were taken.
    fn form(&mut self, root: &Thing<'a>, taken: &[&Leaf<'a>]) {
        let mut tops: Vec<u32> = Vec::new();
        let form = self.pdf.within(root, "AcroForm");
        if self.whole
            && let Some(all) = form.as_ref().and_then(|f| self.pdf.within(f, "Fields"))
        {
            tops.extend(all.list().iter().filter_map(|t| if let Thing::Ref(id) = t { Some(*id) } else { None }));
        }
        for leaf in taken {
            let Some(marks) = leaf.get("Annots").map(|a| self.pdf.get(a)) else { continue };
            for one in marks.list() {
                let &Thing::Ref(mut id) = one else { continue };
                if !self.pdf.within(&self.pdf.get(one), "Subtype").is_some_and(|s| s.is("Widget")) {
                    continue;
                }
                for _ in 0..32 {
                    let Some(Thing::Ref(up)) = self.pdf.at(id).and_then(|t| t.0.get("Parent").cloned()) else { break };
                    id = up;
                }
                if !tops.contains(&id) {
                    tops.push(id);
                }
            }
        }
        if tops.is_empty() {
            return;
        }
        for id in tops {
            // Two fields with one name would always say the same.
            if let Some(Thing::Text(name)) = self.pdf.at(id).and_then(|t| self.pdf.within(&t.0, "T")) {
                let mut new = name.clone();
                for n in 2.. {
                    if self.to.names.insert(new.clone()) {
                        break;
                    }
                    let more = format!(" {n}");
                    new = if name.starts_with(&[0xFE, 0xFF]) { name.iter().copied().chain(more.encode_utf16().flat_map(u16::to_be_bytes)).collect() } else { [&name[..], more.as_bytes()].concat() };
                }
                if new != name {
                    self.renamed.insert(id, new);
                }
            }
            let n = self.number_of(id);
            self.to.fields.push(n);
        }
        if let Some(Thing::Dict(all)) = form.filter(|_| self.to.form.is_empty()) {
            let mut out = Vec::new();
            self.inside(&all, &["Fields", "XFA", "SigFlags", "CO"], &mut out);
            self.to.form = out;
        }
    }

    fn layers(&mut self, root: &Thing<'a>) {
        let Some(layers) = self.pdf.within(root, "OCProperties") else { return };
        let mut whole = Vec::new();
        self.put(&layers, &mut whole);
        let ids = |t: Option<Thing<'a>>| -> Vec<u32> { t.map_or(Vec::new(), |t| t.list().iter().filter_map(|t| if let Thing::Ref(id) = t { Some(*id) } else { None }).collect()) };
        let all = ids(self.pdf.within(&layers, "OCGs"));
        let how = self.pdf.within(&layers, "D").unwrap_or(Thing::Dict(Vec::new()));
        let off = if self.pdf.within(&how, "BaseState").is_some_and(|b| b.is("OFF")) {
            let on = ids(self.pdf.within(&how, "ON"));
            all.iter().copied().filter(|id| !on.contains(id)).collect()
        } else {
            ids(self.pdf.within(&how, "OFF"))
        };
        let (all, off) = (all.into_iter().map(|id| self.number_of(id)).collect(), off.into_iter().map(|id| self.number_of(id)).collect());
        self.to.layers.push(Layers { whole, all, off });
    }

    /// How deep the drawing of a page is in what it opened: at the lowest, and at its end.
    fn balance(&self, contents: &Thing<'a>) -> (i32, i32) {
        let parts = match contents {
            Thing::Ref(id) if self.pdf.raw(*id).is_some() => vec![contents.clone()],
            other => self.pdf.get(other).list().to_vec(),
        };
        let mut drawing = Vec::new();
        for part in parts {
            if let Thing::Ref(id) = part
                && let Some((_, bytes)) = self.pdf.stream(id)
            {
                drawing.extend(bytes);
                drawing.push(b'\n');
            }
        }
        let (mut deep, mut low) = (0, 0);
        let mut r = Reader::new(&drawing, 0);
        while let Some(thing) = r.next(4) {
            match thing {
                Thing::Word(b"q") => deep += 1,
                Thing::Word(b"Q") => deep -= 1,
                // A picture in between, which can hold anything.
                Thing::Word(b"ID") => {
                    let ends = |w: &[u8]| is_space(w[0]) && &w[1..3] == b"EI" && is_space(w[3]);
                    let Some(n) = drawing[r.at..].windows(4).position(ends) else { break };
                    r.at += n + 3;
                }
                Thing::Word(b"") => break,
                _ => {}
            }
            low = low.min(deep);
        }
        (low, deep)
    }

    /// The page with its new number.
    fn page(&mut self, leaf: &Leaf<'a>, take: &Take, n: usize, tree: usize) {
        let mut out = Vec::new();
        let _ = write!(out, "<</Type /Page /Parent {tree} 0 R");
        let turn = (leaf.turn(self.pdf) + take.turns) % 4;
        if turn > 0 {
            let _ = write!(out, "/Rotate {}", u32::from(turn) * 90);
        }
        if leaf.get("Resources").is_none() {
            out.extend(b"/Resources <<>>");
        }
        if leaf.get("MediaBox").is_none() {
            out.extend(b"/MediaBox [0 0 612 792]");
        }
        let contents = leaf.get("Contents").cloned();
        let mut without = vec!["Type", "Parent", "B", "Rotate"];
        if let Some(ink) = &take.ink {
            without.push("Contents");
            let (low, end) = contents.as_ref().map_or((0, 0), |c| self.balance(c));
            let opens = 1 - low;
            let (before, after) = (self.new_number(), self.new_number());
            self.stream(before, "q ".repeat(opens as usize).as_bytes());
            let mut drawing = format!("\n{}", "Q ".repeat((opens + end).max(0) as usize)).into_bytes();
            draw(ink, leaf.seen(self.pdf), turn, &mut drawing);
            self.stream(after, &drawing);
            let _ = write!(out, "/Contents [{before} 0 R ");
            match contents {
                Some(Thing::Ref(id)) if self.pdf.raw(id).is_some() => self.put(&Thing::Ref(id), &mut out),
                Some(other) => self.pdf.get(&other).list().iter().for_each(|part| {
                    self.put(part, &mut out);
                    out.push(b' ');
                }),
                None => {}
            }
            let _ = write!(out, " {after} 0 R]");
        }
        self.inside(&leaf.all, &without, &mut out);
        out.extend(b">>");
        self.to.all[n - 1].bytes = out;
    }

    fn stream(&mut self, n: usize, bytes: &[u8]) {
        let mut out = format!("<</Length {}>>\nstream\n", bytes.len()).into_bytes();
        out.extend(bytes);
        out.extend(b"\nendstream");
        self.to.all[n - 1] = Done { bytes: out, stream: true };
    }
}

/// Lines drawn by hand, round where one point leads to the next.
fn draw(ink: &Ink, [x0, y0, x1, y1]: [f64; 4], turn: u8, out: &mut Vec<u8>) {
    let (w, h) = (x1 - x0, y1 - y0);
    let at = |p: [f32; 2]| {
        let (u, v) = (f64::from(p[0]), f64::from(p[1]));
        match turn {
            1 => (x0 + v * w, y0 + u * h),
            2 => (x1 - u * w, y0 + v * h),
            3 => (x1 - v * w, y1 - u * h),
            _ => (x0 + u * w, y1 - v * h),
        }
    };
    let [r, g, b] = ink.colour;
    let _ = write!(out, "q 1 J 1 j {:.2} w {r:.3} {g:.3} {b:.3} RG\n", ink.thick);
    for line in &ink.lines {
        let points: Vec<(f64, f64)> = line.iter().map(|&p| at(p)).collect();
        let Some(&first) = points.first() else { continue };
        let _ = write!(out, "{:.2} {:.2} m ", first.0, first.1);
        let mut from = first;
        for pair in points[1..].windows(2) {
            // Through the middle between two points, with the first of them as what bends it.
            let (bend, to) = (pair[0], ((pair[0].0 + pair[1].0) / 2.0, (pair[0].1 + pair[1].1) / 2.0));
            let near = |a: (f64, f64)| (a.0 + (bend.0 - a.0) * 2.0 / 3.0, a.1 + (bend.1 - a.1) * 2.0 / 3.0);
            let (a, b) = (near(from), near(to));
            let _ = write!(out, "{:.2} {:.2} {:.2} {:.2} {:.2} {:.2} c ", a.0, a.1, b.0, b.1, to.0, to.1);
            from = to;
        }
        let last = points[points.len() - 1];
        let _ = write!(out, "{:.2} {:.2} l S\n", last.0, last.1);
    }
    out.extend(b"Q");
}

impl Builder {
    /// The first numbers are for the file itself and the list of its pages.
    pub fn new() -> Builder {
        Builder { all: vec![Done::default(), Done::default()], ..Builder::default() }
    }

    /// Takes these pages of a file. With `name`, it is one of several, and gets a bookmark with that name.
    pub fn add(&mut self, data: &[u8], name: Option<&str>, takes: &[Take], go_on: &dyn Fn() -> bool) -> Result<(), No> {
        open(data, |pdf| {
            let (leaves, root) = (leaves(pdf), root(pdf).unwrap_or(Thing::Dict(Vec::new())));
            let taken: Vec<&Leaf> = takes.iter().map(|t| leaves.get(t.page)).collect::<Option<_>>().filter(|t: &Vec<_>| !t.is_empty()).ok_or(No::Broken)?;
            let whole = name.is_none() && takes.iter().map(|t| t.page).eq(0..leaves.len());
            let mut c = Copier { pdf, to: self, map: HashMap::new(), gone: HashSet::new(), line: Vec::new(), whole, places: HashMap::new(), renamed: HashMap::new() };
            let mut numbers = Vec::new();
            for leaf in &taken {
                let n = c.new_number();
                c.map.insert(leaf.id, n);
                numbers.push(n);
            }
            // What is on a page that stays is not gone, wherever else it is.
            let on = |leaf: &Leaf| -> Vec<u32> { leaf.get("Annots").map_or(Vec::new(), |a| pdf.get(a).list().iter().filter_map(|t| if let Thing::Ref(id) = t { Some(*id) } else { None }).collect()) };
            let stays: HashSet<u32> = taken.iter().flat_map(|l| on(l)).collect();
            for leaf in &leaves {
                if !c.map.contains_key(&leaf.id) {
                    c.gone.insert(leaf.id);
                    c.gone.extend(on(leaf).into_iter().filter(|id| !stays.contains(id)));
                }
            }
            c.find_places(&root);
            c.form(&root, &taken);
            for ((leaf, take), &n) in taken.iter().zip(takes).zip(&numbers) {
                c.page(leaf, take, n, 2);
            }
            c.layers(&root);
            let top = pdf.within(&root, "Outlines");
            let marks = c.marks(top.as_ref().and_then(|t| t.get("First")), &mut HashSet::new(), DEEP);
            if let Some(name) = name {
                let mut says = b"/Title ".to_vec();
                text(&mut says, &[0xFE, 0xFF].into_iter().chain(name.encode_utf16().flat_map(u16::to_be_bytes)).collect::<Vec<u8>>());
                let _ = write!(says, "/Dest [{} 0 R /Fit]", numbers[0]);
                c.to.marks.push(Mark { says, kids: marks });
            } else {
                c.to.marks.extend(marks);
                if let Thing::Dict(all) = &root {
                    let mut out = Vec::new();
                    if whole {
                        c.inside(all, &["Type", "Pages", "Outlines", "AcroForm", "OCProperties", "Perms", "DSS", "Version"], &mut out);
                    } else {
                        let some: Vec<_> = all.iter().filter(|a| matches!(a.0, b"Lang" | b"ViewerPreferences" | b"PageLayout" | b"OutputIntents")).cloned().collect();
                        c.inside(&some, &[], &mut out);
                    }
                    c.to.more = out;
                }
                if let Some(Thing::Ref(id)) = find_last(data, b"/Info").and_then(|at| Reader::new(data, at).next(DEEP))
                    && let Some((Thing::Dict(_), _)) = pdf.at(id)
                {
                    c.to.about = Some(c.number_of(id));
                }
            }
            c.rest(go_on)?;
            self.pages.extend(numbers);
            Ok(())
        })?
    }

    fn number(&mut self, bytes: Vec<u8>) -> usize {
        self.all.push(Done { bytes, stream: false });
        self.all.len()
    }

    /// Writes bookmarks and those under them. Gives the first and the last one, and how many there are.
    fn write_marks(&mut self, marks: Vec<Mark>, above: usize) -> Option<(usize, usize, usize)> {
        let count = marks.len();
        let first = self.all.len() + 1;
        marks.iter().for_each(|_| _ = self.number(Vec::new()));
        let last = first + count - 1;
        for (i, mark) in marks.into_iter().enumerate() {
            let n = first + i;
            let mut out = b"<<".to_vec();
            out.extend(mark.says);
            let _ = write!(out, "/Parent {above} 0 R");
            if i > 0 {
                let _ = write!(out, "/Prev {} 0 R", n - 1);
            }
            if n < last {
                let _ = write!(out, "/Next {} 0 R", n + 1);
            }
            if let Some((a, b, many)) = self.write_marks(mark.kids, n) {
                let _ = write!(out, "/First {a} 0 R/Last {b} 0 R/Count -{many}"); // closed
            }
            out.extend(b">>");
            self.all[n - 1].bytes = out;
        }
        (count > 0).then_some((first, last, count))
    }

    /// The whole new file. `pack` makes bytes smaller, in the way that is called zlib.
    pub fn end(mut self, pack: &dyn Fn(&[u8]) -> Vec<u8>) -> Vec<u8> {
        let mut root = b"<</Type /Catalog /Pages 2 0 R".to_vec();
        root.append(&mut self.more);
        let refs = |all: &[usize]| all.iter().map(|n| format!("{n} 0 R")).collect::<Vec<_>>().join(" ");
        if !self.marks.is_empty() {
            let top = self.number(Vec::new());
            let marks = std::mem::take(&mut self.marks);
            if let Some((a, b, many)) = self.write_marks(marks, top) {
                self.all[top - 1].bytes = format!("<</Type /Outlines /First {a} 0 R /Last {b} 0 R /Count {many}>>").into_bytes();
                let _ = write!(root, "/Outlines {top} 0 R");
            }
        }
        if !self.fields.is_empty() {
            let _ = write!(root, "/AcroForm <</Fields [{}]", refs(&self.fields));
            root.append(&mut self.form);
            root.extend(b">>");
        }
        match &self.layers[..] {
            [] => {}
            [one] => {
                root.extend(b"/OCProperties ");
                root.extend(&one.whole);
            }
            more => {
                let of = |which: fn(&Layers) -> &Vec<usize>| refs(&more.iter().flat_map(|l| which(l).iter().copied()).collect::<Vec<_>>());
                let all = of(|l| &l.all);
                let _ = write!(root, "/OCProperties <</OCGs [{all}] /D <</Order [{all}] /OFF [{}]>>>>", of(|l| &l.off));
            }
        }
        root.extend(b">>");
        self.all[0].bytes = root;
        self.all[1].bytes = format!("<</Type /Pages /Count {} /Kids [{}]>>", self.pages.len(), refs(&self.pages)).into_bytes();

        // Where each thing is: here in the file, or in this one of the packed ones, there.
        let mut out = b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n".to_vec();
        let count = self.all.len();
        let mut places: Vec<(u8, usize, usize)> = vec![(0, 0, 65535); count + 1];
        let mut small: Vec<usize> = Vec::new();
        for (i, one) in self.all.iter().enumerate() {
            if one.stream {
                places[i + 1] = (1, out.len(), 0);
                let _ = write!(out, "{} 0 obj\n", i + 1);
                out.extend(&one.bytes);
                out.extend(b"\nendobj\n");
            } else if !one.bytes.is_empty() {
                small.push(i + 1);
            }
        }
        for group in small.chunks(TOGETHER) {
            let (mut list, mut inside) = (String::new(), Vec::new());
            let n = places.len();
            for (i, &id) in group.iter().enumerate() {
                list += &format!("{id} {} ", inside.len());
                inside.extend(&self.all[id - 1].bytes);
                inside.push(b'\n');
                places[id] = (2, n, i);
            }
            let packed = pack(&[list.as_bytes(), &inside].concat());
            places.push((1, out.len(), 0));
            let _ = write!(out, "{n} 0 obj\n<</Type /ObjStm /N {} /First {} /Filter /FlateDecode /Length {}>>\nstream\n", group.len(), list.len(), packed.len());
            out.extend(packed);
            out.extend(b"\nendstream\nendobj\n");
        }
        let (n, start) = (places.len(), out.len());
        places.push((1, start, 0));
        let mut list = Vec::with_capacity(places.len() * 8);
        for (kind, a, b) in &places {
            list.push(*kind);
            list.extend(&(*a as u64).to_be_bytes()[3..]);
            list.extend((*b as u16).to_be_bytes());
        }
        let packed = pack(&list);
        let about = self.about.map_or(String::new(), |n| format!(" /Info {n} 0 R"));
        let _ = write!(out, "{n} 0 obj\n<</Type /XRef /Size {} /W [1 5 2] /Root 1 0 R{about} /Filter /FlateDecode /Length {}>>\nstream\n", places.len(), packed.len());
        out.extend(packed);
        let _ = write!(out, "\nendstream\nendobj\nstartxref\n{start}\n%%EOF\n");
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pdf::read;

    /// Not packed at all, but in the right form.
    fn plain(bytes: &[u8]) -> Vec<u8> {
        let mut out = vec![0x78, 1];
        let parts: Vec<&[u8]> = bytes.chunks(60_000).collect();
        for (i, part) in parts.iter().enumerate() {
            out.push((i + 1 == parts.len()) as u8);
            out.extend((part.len() as u16).to_le_bytes());
            out.extend((!(part.len() as u16)).to_le_bytes());
            out.extend(*part);
        }
        out.extend([0; 4]);
        out
    }

    /// Three pages with one word each, a bookmark and a link from the first to each, and a field on the last.
    fn old() -> Vec<u8> {
        let mut out = b"%PDF-1.4\n".to_vec();
        let mut n = 0;
        let mut add = |what: String| {
            n += 1;
            out.extend(format!("{n} 0 obj\n{what}\nendobj\n").bytes());
        };
        add("<</Type/Catalog/Pages 2 0 R/Outlines 12 0 R/AcroForm<</Fields[16 0 R]/DA(/F 9 Tf)>>/Dests<</there[5 0 R/Fit]>>>>".into());
        add("<</Type/Pages/Count 3/Kids[3 0 R 4 0 R 5 0 R]/MediaBox[0 0 200 400]/Resources<</Font<</F 6 0 R>>>>>>".into());
        add("<</Type/Page/Parent 2 0 R/Contents 7 0 R/Annots[10 0 R 11 0 R]>>".into());
        add("<</Type/Page/Parent 2 0 R/Contents 8 0 R/Rotate 90>>".into());
        add("<</Type/Page/Parent 2 0 R/Contents 9 0 R/Annots[16 0 R]>>".into());
        add("<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>".into());
        for word in ["q BT /F 20 Tf 20 300 Td (First) Tj ET", "BT /F 20 Tf 20 300 Td (Second) Tj ET", "BT /F 20 Tf 20 300 Td (Third) Tj ET"] {
            add(format!("<</Length {}>>\nstream\n{word}\nendstream", word.len()));
        }
        add("<</Type/Annot/Subtype/Link/Rect[0 0 9 9]/Dest/there/P 3 0 R>>".into());
        add("<</Type/Annot/Subtype/Link/Rect[0 0 9 9]/A<</S/GoTo/D[4 0 R/Fit]>>/P 3 0 R>>".into());
        add("<</First 13 0 R/Last 15 0 R/Count 3>>".into());
        add("<</Title(One)/Parent 12 0 R/Next 14 0 R/Dest[3 0 R/Fit]>>".into());
        add("<</Title(Two \\(2\\))/Parent 12 0 R/Next 15 0 R/A<</S/GoTo/D[4 0 R/Fit]>>>>".into());
        add("<</Title(Three)/Parent 12 0 R/Dest/there>>".into());
        add("<</Type/Annot/Subtype/Widget/FT/Tx/T(Name)/V(secret)/Rect[0 0 9 9]/P 5 0 R>>".into());
        out.extend(b"trailer\n<</Root 1 0 R/Size 17>>\n%%EOF");
        out
    }

    fn take(page: usize) -> Take {
        Take { page, turns: 0, ink: None }
    }

    fn build(parts: &[(&[u8], Option<&str>, Vec<Take>)]) -> Vec<u8> {
        let mut new = Builder::new();
        parts.iter().for_each(|(data, name, takes)| new.add(data, *name, takes, &|| true).unwrap());
        new.end(&plain)
    }

    fn words(data: &[u8]) -> String {
        let mut out = String::new();
        read(data, usize::MAX, &mut out).unwrap();
        out.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    /// All that is written in it, unpacked, except for the drawings.
    fn inside(data: &[u8]) -> String {
        with(data, |pdf| pdf.packed.iter().map(|p| String::from_utf8_lossy(p).into_owned()).collect()).unwrap()
    }

    #[test]
    fn all_of_it_again() {
        let new = build(&[(&old(), None, (0..3).map(take).collect())]);
        assert_eq!(words(&new), "First Second Third");
        assert_eq!(look(&new).unwrap(), Book { pages: vec![(200.0, 400.0), (400.0, 200.0), (200.0, 400.0)], sealed: false });
        let text = inside(&new);
        assert!(["(One)", "(Two \\(2\\))", "(Three)", "(secret)", "/DA (/F 9 Tf)"].iter().all(|w| text.contains(w)), "{text}");
        // Once more from what was made, and nothing gets lost or more.
        let again = build(&[(&new, None, (0..3).map(take).collect())]);
        assert_eq!((words(&again), again.len()), (words(&new), new.len()));
    }

    #[test]
    fn what_is_taken_out_is_gone() {
        let new = build(&[(&old(), None, vec![take(1), Take { turns: 1, ..take(0) }])]);
        assert_eq!(words(&new), "Second First");
        assert_eq!(look(&new).unwrap().pages, [(400.0, 200.0), (400.0, 200.0)]);
        let text = inside(&new);
        assert!(["(Three)", "secret", "Third"].iter().all(|w| !text.contains(w)), "{text}");
        assert!(text.contains("(One)") && text.matches("/Dest [").count() == 2 && text.matches("/Annots").count() == 1);
        assert_eq!(Builder::new().add(&old(), None, &[take(3)], &|| true), Err(No::Broken));
        assert_eq!(Builder::new().add(&old(), None, &[take(1)], &|| false), Err(No::Stopped));
    }

    #[test]
    fn two_in_one() {
        let one = old();
        let new = build(&[(&one, Some("a (1).pdf"), (0..3).map(take).collect()), (&one, Some("b.pdf"), vec![take(2)])]);
        assert_eq!(words(&new), "First Second Third Third");
        let text = inside(&new);
        assert!(text.contains("(Name)") && text.contains("(Name 2)"), "two fields, two names");
        assert!(text.contains("/Count -3"), "the bookmarks of the first are under its name");
    }

    #[test]
    fn signed_by_hand() {
        for (page, turns, at) in [(0, 0, "20.00 360.00 m"), (1, 0, "20.00 40.00 m"), (0, 2, "180.00 40.00 m"), (0, 3, "180.00 360.00 m")] {
            let ink = Ink { lines: vec![vec![[0.1, 0.1], [0.2, 0.2], [0.3, 0.1]]], thick: 2.0, colour: [0.0; 3] };
            let new = build(&[(&old(), None, vec![Take { page, turns, ink: Some(ink) }])]);
            let text = String::from_utf8_lossy(&new).into_owned();
            assert!(text.contains(at), "{page} {turns}: {text}");
            // The first page leaves something open, which is closed before the line is drawn.
            assert_eq!(text.contains("\nQ Q q 1 J"), page == 0);
            assert_eq!(words(&new), ["First", "Second"][page]);
        }
    }

    #[test]
    fn those_that_cannot_be() {
        let locked = [&old()[..], b"\ntrailer <</Encrypt 6 0 R/Root 1 0 R>>"].concat();
        assert_eq!(look(&locked), Err(No::Locked));
        assert_eq!(look(b"nothing"), Err(No::Broken));
        let whole = old();
        for end in (0..whole.len()).step_by(7) {
            let _ = look(&whole[..end]).map(|b| Builder::new().add(&whole[..end], None, &(0..b.pages.len()).map(take).collect::<Vec<_>>(), &|| true));
        }
    }
}
