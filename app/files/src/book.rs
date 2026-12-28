//! The pages of a PDF next to each other: turn some, take some out, make a file of some or of each, and sign one. The
//! PDF itself is never changed, what is made is always a new file next to it. And joining several to one.

use crate::draw::{EDGE, PLAIN, SMALL, Scene, TALL, number, scroll_bar};
use crate::hands::{Do, text};
use crate::talk::{Dialog, Part, Sheet, Talk};
use crate::{Act, Files, about, kept, say};
use speed_base::pdf::pages::{Book as Known, Builder, Ink, No, Take, look};
use speed_change::{Job, Maker, New, Path, Progress, Why, name_of, names, parent, png, read_whole};
use speed_window::{Bell, Held, Pictures, Pointer, Rect, Role, Thing, Want, key, rect, wide};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

/// How a page is shown: so wide with its room, and so high.
const CELL: (f32, f32) = (176.0, 236.0);
/// The number under a page.
const FOOT: f32 = 30.0;
/// A folder with more files than this helps nobody.
const EACH: usize = 2000;
/// So many files are joined at once, and so much of them.
const JOINS: usize = 200;
const MOST: u64 = 1 << 30;

const BLACK: [f32; 3] = [0.0, 0.0, 0.0];
const BLUE: [f32; 3] = [0.04, 0.13, 0.55];

/// What the buttons over the pages do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Step {
    Turn,
    Out,
    /// The last change is taken back.
    Back,
    All,
    Nothing,
    Save,
    /// Only what is picked, as a file of its own.
    Only,
    Each,
    Sign,
    /// The signature is as it should be, or it is drawn once more.
    Drawn,
    Again,
    /// It lies where it should.
    Put,
    Blue(bool),
    Bigger(bool),
    Forget,
    End,
}

/// A name written by hand. All of it is measured in how wide it is.
#[derive(Clone, Debug, Default, PartialEq)]
struct Name {
    lines: Vec<Vec<[f32; 2]>>,
    high: f32,
    thick: f32,
}

const NAME: &str = "Speed Files signature.txt";
const HEAD: &str = "Speed Files signature 1";

impl Name {
    /// From lines as they were drawn on the screen.
    fn of(drawn: &[Vec<[f32; 2]>], thick: f32) -> Option<Name> {
        let all = || drawn.iter().flatten();
        let least = |n: usize| all().map(|p| p[n]).fold(f32::MAX, f32::min);
        let most = |n: usize| all().map(|p| p[n]).fold(f32::MIN, f32::max);
        let (x, y, w, h) = (least(0), least(1), most(0) - least(0), most(1) - least(1));
        if drawn.is_empty() || w < 12.0 && h < 12.0 {
            return None;
        }
        // One that is only a line down still needs a width.
        let w = w.max(h / 4.0);
        Some(Name { lines: drawn.iter().map(|l| l.iter().map(|p| [(p[0] - x) / w, (p[1] - y) / w]).collect()).collect(), high: h / w, thick: thick / w })
    }

    fn pack(&self) -> String {
        let mut out = format!("{HEAD}\n{} {}\n", self.high, self.thick);
        for line in &self.lines {
            out += &line.iter().map(|p| format!("{:.4},{:.4}", p[0], p[1])).collect::<Vec<_>>().join(" ");
            out.push('\n');
        }
        out
    }

    fn unpack(text: &str) -> Option<Name> {
        let mut lines = text.lines();
        if lines.next()? != HEAD {
            return None;
        }
        let good = |t: &str| t.parse::<f32>().ok().filter(|n| (0.0..=20.0).contains(n));
        let (high, thick) = lines.next()?.split_once(' ')?;
        let point = |p: &str| p.split_once(',').and_then(|(x, y)| Some([good(x)?, good(y)?]));
        let lines: Vec<Vec<[f32; 2]>> = lines.map(|l| l.split(' ').map(point).collect::<Option<_>>()).collect::<Option<_>>()?;
        (!lines.is_empty()).then_some(Name { lines, high: good(high)?, thick: good(thick)? })
    }

    fn kept() -> Option<Name> {
        Name::unpack(&String::from_utf8(kept::read(NAME)?).ok()?)
    }
}

/// A page of the new file.
#[derive(Clone, Debug, PartialEq)]
struct Leaf {
    take: Take,
    picked: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Grab {
    Move,
    Size,
}

enum Signing {
    /// The lines as they are drawn, from the upper left corner of the field.
    Draw(Vec<Vec<[f32; 2]>>),
    /// Where its middle is on the page, from 0 to 1, and how wide it is.
    Place { name: Name, at: [f32; 2], wide: f32, blue: bool, hold: Option<(Grab, (f32, f32), [f32; 2], f32)> },
}

type Found = Arc<Mutex<Option<Result<(Known, Option<SystemTime>), No>>>>;

pub struct Book {
    path: Path,
    found: Found,
    known: Option<Known>,
    changed: Option<SystemTime>,
    leaves: Vec<Leaf>,
    /// How it was before each change.
    before: Vec<Vec<Leaf>>,
    signing: Option<(usize, Signing)>,
    scroll: f32,
    far: f32,
    /// The part that scrolls, its handle, and how many pages stand side by side. Set by drawing.
    view: Rect,
    handle: (f32, f32),
    cols: usize,
    tall: f32,
    /// Where the mouse holds the scroll bar.
    grip: Option<f32>,
    /// The page that is signed, or the field to sign in.
    place: Rect,
    /// The last one that was pressed, for picking all up to another one.
    last: usize,
    /// It was said that something is not saved. The next time it closes.
    warned: bool,
}

fn time_of(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(text(path)).ok()?.modified().ok()
}

fn why(no: No) -> Why {
    match no {
        No::Locked => Why::Protected,
        No::Broken => Why::Damaged,
        No::Stopped => Why::Stopped,
    }
}

/// These pages of a PDF as a new one.
fn made(file: &[u8], takes: &[Take], progress: &Progress) -> Result<Vec<u8>, Why> {
    let mut new = Builder::new();
    new.add(file, None, takes, &|| !progress.stop.load(Relaxed)).map_err(why)?;
    checked(new.end(&png::zlib), takes.len())
}

/// What was made is read once more before it is called done.
fn checked(new: Vec<u8>, pages: usize) -> Result<Vec<u8>, Why> {
    if look(&new).is_ok_and(|b| b.pages.len() == pages) { Ok(new) } else { Err(Why::Damaged) }
}

/// The name without its ending.
fn stem(path: &[u16]) -> String {
    let name = name_of(path);
    text(&name[..names::ending_at(name, false)]).trim_end_matches(['.', ' ']).to_string()
}

impl Book {
    fn start(path: Path, bell: Bell) -> Book {
        let found = Found::default();
        let (to, from) = (found.clone(), path.clone());
        std::thread::spawn(move || {
            let time = time_of(&from);
            let seen = read_whole(&from).map_err(|_| No::Broken).and_then(|file| look(&file)).map(|book| (book, time));
            *to.lock().unwrap() = Some(seen);
            bell.ring();
        });
        Book { path, found, known: None, changed: None, leaves: Vec::new(), before: Vec::new(), signing: None, scroll: 0.0, far: 0.0, view: Rect::default(), handle: (0.0, 0.0), cols: 1, tall: CELL.1, grip: None, place: Rect::default(), last: 0, warned: false }
    }

    fn picked(&self) -> usize {
        self.leaves.iter().filter(|l| l.picked).count()
    }

    /// Whether something would be lost if it closes now.
    fn is_changed(&self) -> bool {
        !self.before.is_empty()
    }

    fn change(&mut self, how: impl FnOnce(&mut Vec<Leaf>)) {
        self.before.push(self.leaves.clone());
        how(&mut self.leaves);
    }

    fn takes(&self, only: bool) -> Vec<Take> {
        self.leaves.iter().filter(|l| l.picked || !only).map(|l| l.take.clone()).collect()
    }

    /// How wide and high this page is as it is seen now, in points.
    fn size(&self, n: usize) -> (f32, f32) {
        let take = &self.leaves[n].take;
        let (w, h) = self.known.as_ref().map_or((3.0, 4.0), |k| k.pages[take.page]);
        if take.turns % 2 == 1 { (h, w) } else { (w, h) }
    }

    fn want(&self, n: usize, dots: f32) -> Want {
        let take = &self.leaves[n].take;
        let size = [256, 1024].into_iter().find(|&s| dots <= s as f32 * 1.1).unwrap_or(2048);
        let time = self.changed.and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos() as u64);
        Want { path: self.path.clone(), time, size, page: Some((take.page as u32, take.turns % 4)) }
    }

    /// The keys are on this one now, so it has to be in view.
    fn show(&mut self, n: usize) {
        let top = (n / self.cols.max(1)) as f32 * self.tall;
        self.scroll = self.scroll.min(top).max(top + self.tall - self.view.h).clamp(0.0, self.far.max(0.0));
    }

    fn scroll_to_mouse(&mut self, y: f32) {
        if let Some(grip) = self.grip {
            let room = (self.view.h - self.handle.1).max(1.0);
            self.scroll = ((y - grip - self.view.y) / room * self.far).clamp(0.0, self.far);
        }
    }

    pub fn wheel(&mut self, by: f32) {
        if self.signing.is_none() {
            self.scroll = (self.scroll + by * self.tall * 0.6).clamp(0.0, self.far);
        }
    }

    /// Where the signature is on the screen.
    fn on_screen(&self) -> Option<Rect> {
        let Some((_, Signing::Place { name, at, wide, .. })) = &self.signing else { return None };
        let (w, h) = (wide * self.place.w, wide * self.place.w * name.high);
        Some(rect(self.place.x + at[0] * self.place.w - w / 2.0, self.place.y + at[1] * self.place.h - h / 2.0, w, h))
    }

    fn grab(&self, x: f32, y: f32) -> Option<Grab> {
        let r = self.on_screen()?;
        let near = 16.0;
        if (x - r.right()).abs() < near && (y - r.bottom()).abs() < near {
            return Some(Grab::Size);
        }
        rect(r.x - 10.0, r.y - 10.0, r.w + 20.0, r.h + 20.0).has(x, y).then_some(Grab::Move)
    }

    pub fn pointer(&self, x: f32, y: f32) -> Pointer {
        match &self.signing {
            Some((_, Signing::Draw(_))) if self.place.has(x, y) => Pointer::Cross,
            Some((_, Signing::Place { hold, .. })) => match hold.map(|h| h.0).or_else(|| self.grab(x, y)) {
                Some(Grab::Size) => Pointer::Slant,
                Some(Grab::Move) => Pointer::Around,
                None => Pointer::Arrow,
            },
            _ => Pointer::Arrow,
        }
    }

    pub fn down(&mut self, x: f32, y: f32) {
        let (place, grab) = (self.place, self.grab(x, y));
        match &mut self.signing {
            Some((_, Signing::Draw(lines))) if place.has(x, y) => lines.push(vec![[x - place.x, y - place.y]]),
            Some((_, Signing::Place { at, wide, hold, .. })) => {
                // A press somewhere else on the page brings it there.
                if grab.is_none() && place.has(x, y) {
                    *at = [(x - place.x) / place.w, (y - place.y) / place.h];
                }
                if grab.is_some() || place.has(x, y) {
                    *hold = Some((grab.unwrap_or(Grab::Move), (x, y), *at, *wide));
                }
            }
            None if self.far > 0.0 && x >= self.view.right() => {
                let (top, tall) = self.handle;
                self.grip = Some(if y >= top && y < top + tall { y - top } else { tall / 2.0 });
                self.scroll_to_mouse(y);
            }
            _ => {}
        }
    }

    pub fn drag(&mut self, x: f32, y: f32) {
        let place = self.place;
        match &mut self.signing {
            Some((_, Signing::Draw(lines))) => {
                let to = [(x - place.x).clamp(0.0, place.w), (y - place.y).clamp(0.0, place.h)];
                if let Some(line) = lines.last_mut()
                    && line.last().is_none_or(|l| (l[0] - to[0]).hypot(l[1] - to[1]) >= 1.5)
                {
                    line.push(to);
                }
            }
            Some((_, Signing::Place { at, wide, hold: Some((grab, from, was, was_wide)), .. })) => {
                let (dx, dy) = ((x - from.0) / place.w, (y - from.1) / place.h);
                match grab {
                    Grab::Move => *at = [(was[0] + dx).clamp(0.0, 1.0), (was[1] + dy).clamp(0.0, 1.0)],
                    // Its middle stays, so both sides go along.
                    Grab::Size => *wide = (*was_wide + dx * 2.0).clamp(0.05, 1.0),
                }
            }
            _ => self.scroll_to_mouse(y),
        }
    }

    pub fn up(&mut self) {
        self.grip = None;
        if let Some((_, Signing::Place { hold, .. })) = &mut self.signing {
            *hold = None;
        }
    }
}

/// How thick the pen is on the screen while signing.
const PEN: f32 = 3.4;

fn write_name(s: &mut Scene, lines: &[Vec<[f32; 2]>], to: impl Fn([f32; 2]) -> [f32; 2], thick: f32, colour: u32) {
    for line in lines {
        let points: Vec<[f32; 2]> = line.iter().map(|&p| to(p)).collect();
        for pair in points.windows(2) {
            s.p.stroke(pair[0], pair[1], thick, colour);
        }
        // Round where one line leads to the next.
        points.iter().for_each(|p| s.p.disc(p[0], p[1], thick / 2.0, colour));
    }
}

fn dots(colour: [f32; 3]) -> u32 {
    colour.iter().fold(0, |all, c| all << 8 | (c * 255.0).round() as u32)
}

pub fn draw(s: &mut Scene, book: &mut Book, area: Rect, pictures: &Pictures) {
    s.spot(area, Act::Frame);
    s.pen = s.c.ink;
    if book.known.is_none()
        && let Some(Ok((known, time))) = book.found.lock().unwrap().clone()
    {
        book.leaves = (0..known.pages.len()).map(|page| Leaf { take: Take { page, turns: 0, ink: None }, picked: false }).collect();
        (book.known, book.changed) = (Some(known), time);
    }
    let (all, picked) = (book.leaves.len(), book.picked());
    let act = |text: &str, step| (text.to_string(), Act::Do(Do::Book(step)), false);
    let buttons = match &book.signing {
        Some((_, Signing::Draw(lines))) if lines.is_empty() => vec![act("Cancel", Step::End)],
        Some((_, Signing::Draw(_))) => vec![act("Use it", Step::Drawn), act("Start again", Step::Again), act("Cancel", Step::End)],
        Some((_, Signing::Place { blue, .. })) => vec![act("Put it there", Step::Put), act("Bigger", Step::Bigger(true)), act("Smaller", Step::Bigger(false)), if *blue { act("In black", Step::Blue(false)) } else { act("In blue", Step::Blue(true)) }, act("Sign anew", Step::Again), act("Forget it", Step::Forget), act("Cancel", Step::End)],
        None => {
            let mut buttons = Vec::new();
            if book.is_changed() {
                buttons.extend([act("Save as a new PDF", Step::Save), act("Undo", Step::Back)]);
            }
            match picked {
                0 if all > 1 => buttons.push(act("Pick all", Step::All)),
                0 => {}
                _ => {
                    if picked < all {
                        buttons.extend([act("Take out", Step::Out), act(if picked == 1 { "Only this as a new PDF" } else { "Only these as a new PDF" }, Step::Only)]);
                    }
                    buttons.push(act("Turn", Step::Turn));
                    if picked == 1 {
                        buttons.push(act("Sign", Step::Sign));
                    }
                    buttons.push(act("Pick nothing", Step::Nothing));
                }
            }
            if picked == 0 && (2..=EACH).contains(&all) && !book.is_changed() {
                buttons.push(act("Each page as its own PDF", Step::Each));
            }
            buttons.push(act("Close", Step::End));
            buttons
        }
    };
    let (x, right, mut y) = (area.x + EDGE, area.right() - EDGE, area.y + 10.0);
    let name = text(name_of(&book.path));
    let title = match &book.signing {
        Some((_, Signing::Draw(_))) => "Your signature".to_string(),
        Some((n, _)) => format!("Sign page {} of {name}", n + 1),
        None => name,
    };
    let count = if book.signing.is_some() || book.known.is_none() { String::new() } else if picked > 0 { format!("{} of {} picked", say::count(picked), say::many(all, "page")) } else { say::many(all, "page") };
    let words = s.p.words(&wide(&count), SMALL, None);
    let used = about::name(s, &wide(&title), crate::big::TITLE, rect(x, y, right - x - words.w - 18.0, TALL));
    s.hear_words(rect(x, y, used, TALL), &format!("{title}. {count}"));
    s.p.write(&words, x + used + 18.0, y + (TALL - words.h) / 2.0 + 3.0, s.c.soft);
    y += TALL;
    y = s.flow(&buttons, (x, y), (x, y), right + 1.0).1 + TALL + 6.0;

    let sealed = book.known.as_ref().is_some_and(|k| k.sealed);
    let say = match &book.signing {
        Some((_, Signing::Draw(_))) => "Write your name in the white field, with the mouse, a pen or a finger. It is kept only on this PC, for the next time.",
        Some(_) => "Drag it to where it belongs. This looks like a signature on paper. It is not a digital certificate, which some offices ask for.",
        None if sealed => "Somebody signed this PDF with a certificate. That only counts for the file as it is, and not for what you make of it.",
        None => "Press the pages you want. The PDF itself stays as it is, and what you make is a new file next to it.",
    };
    let note = s.p.words(&wide(say), SMALL, Some((right - x, 2)));
    let low = area.bottom() - 16.0 - note.h;
    s.p.write(&note, x, low, s.c.soft);
    s.hear_words(rect(x, low, note.w, note.h), say);
    let room = rect(x, y, right - x, (low - 10.0 - y).max(0.0));
    if room.h < 40.0 {
        return;
    }
    if book.known.is_none() {
        let words = s.p.words(&wide("Reading the pages."), PLAIN, None);
        s.p.write(&words, x, y + 8.0, s.c.ink);
        return;
    }
    if book.signing.is_some() { sign(s, book, room, pictures) } else { pages(s, book, area, room, pictures) }
}

fn sign(s: &mut Scene, book: &mut Book, room: Rect, pictures: &Pictures) {
    let page = book.signing.as_ref().map_or(0, |s| s.0);
    if matches!(book.signing, Some((_, Signing::Draw(_)))) {
        let w = room.w.min(760.0);
        let field = rect(room.x, room.y, w, (w * 0.42).min(room.h));
        s.p.fill(field, 0xFFFFFF);
        s.p.frame(field, 2.0, s.c.hand);
        s.p.fill(rect(field.x + 30.0, field.y + field.h * 0.76, field.w - 60.0, 1.5), 0xB8BDC9);
        s.hear_words(field, "The field to sign in");
        book.place = field;
        if let Some((_, Signing::Draw(lines))) = &book.signing {
            s.p.clip(field);
            write_name(s, lines, |p| [field.x + p[0], field.y + p[1]], PEN, 0x000000);
            s.p.unclip();
        }
        return;
    }
    let (pw, ph) = book.size(page);
    let w = room.w.min(room.h * pw / ph);
    let paper = rect(room.x + (room.w - w) / 2.0, room.y, w, w * ph / pw);
    book.place = paper;
    draw_page(s, book, page, paper, pictures);
    let Some(r) = book.on_screen() else { return };
    if let Some((_, Signing::Place { name, blue, hold, .. })) = &book.signing {
        s.p.clip(paper);
        write_name(s, &name.lines, |p| [r.x + p[0] * r.w, r.y + p[1] * r.w], (name.thick * r.w).max(0.8), dots(if *blue { BLUE } else { BLACK }));
        s.p.unclip();
        let around = rect(r.x - 6.0, r.y - 6.0, r.w + 12.0, r.h + 12.0);
        s.p.frame(around, if hold.is_some() { 2.0 } else { 1.5 }, s.c.hand);
        s.p.fill(rect(around.right() - 6.0, around.bottom() - 6.0, 12.0, 12.0), s.c.hand);
        s.hear_words(around, "Your signature");
    }
}

fn draw_page(s: &mut Scene, book: &Book, n: usize, paper: Rect, pictures: &Pictures) {
    s.p.fill(paper, 0xFFFFFF);
    let want = book.want(n, paper.w.max(paper.h) * s.p.scale());
    let got = pictures.get(&want);
    if got.is_none() {
        s.wants.push(want.clone());
    }
    let smaller = || pictures.get(&Want { size: 256, ..want.clone() }).flatten();
    if let Some(picture) = got.flatten().or_else(smaller) {
        s.p.picture(&picture, paper);
    }
    if let Some(ink) = &book.leaves[n].take.ink {
        let (pw, _) = book.size(n);
        s.p.clip(paper);
        write_name(s, &ink.lines, |p| [paper.x + p[0] * paper.w, paper.y + p[1] * paper.h], (ink.thick * paper.w / pw).max(0.6), dots(ink.colour));
        s.p.unclip();
    }
}

fn pages(s: &mut Scene, book: &mut Book, area: Rect, room: Rect, pictures: &Pictures) {
    let cols = (room.w / CELL.0).floor().max(1.0) as usize;
    let wide_one = (room.w / cols as f32).min(CELL.0 * 1.25);
    let tall = (wide_one * CELL.1 / CELL.0).round();
    let rows = book.leaves.len().div_ceil(cols);
    (book.cols, book.tall, book.view) = (cols, tall, room);
    book.far = (rows as f32 * tall - room.h).max(0.0);
    book.scroll = book.scroll.clamp(0.0, book.far);
    let whole = std::mem::replace(&mut s.room, rect(area.x, room.y, area.w, room.h));
    s.p.clip(rect(area.x, room.y, area.w, room.h));
    let first = (book.scroll / tall) as usize * cols;
    for n in first..book.leaves.len() {
        let (col, row) = (n % cols, n / cols);
        let cell = rect(room.x + col as f32 * wide_one, (room.y + row as f32 * tall - book.scroll).round(), wide_one, tall);
        if cell.y > room.bottom() {
            break;
        }
        let act = Act::Do(Do::Leaf(n));
        let picked = book.leaves[n].picked;
        let r = rect(cell.x, cell.y, cell.w - 10.0, cell.h - 10.0);
        if s.over == Some(act) {
            s.p.fill(r, s.c.hover);
        }
        let (pw, ph) = book.size(n);
        let (most_w, most_h) = (r.w - 20.0, r.h - FOOT - 12.0);
        let w = most_w.min(most_h * pw / ph);
        let h = w * ph / pw;
        let paper = rect((r.x + (r.w - w) / 2.0).round(), (r.y + 10.0 + (most_h - h) / 2.0).round(), w, h);
        draw_page(s, book, n, paper, pictures);
        if picked {
            s.p.frame(rect(paper.x - 4.0, paper.y - 4.0, paper.w + 8.0, paper.h + 8.0), 4.0, s.c.hand);
        }
        let words = s.p.words(&wide(&say::count(n + 1)), PLAIN, None);
        let low = r.bottom() - FOOT + 4.0;
        s.p.write(&words, r.x + (r.w - words.w) / 2.0, low, s.c.ink);
        if picked {
            s.check(r.x + (r.w + words.w) / 2.0 + 18.0, low + words.h / 2.0, 1.0, s.c.hand);
        }
        s.show_focus(r, act, s.c.ink);
        s.spot(r, act);
        s.hear(r, Some(act), number(act), Thing { role: Role::Tick, name: format!("Page {}", n + 1), on: Some(picked), ..Thing::default() });
    }
    s.p.unclip();
    s.room = whole;
    if book.far > 0.0 {
        let handle = (room.h * room.h / (room.h + book.far)).max(36.0).min(room.h);
        let top = room.y + (room.h - handle) * book.scroll / book.far;
        book.handle = (top, handle);
        book.view.w = area.right() - 24.0 - room.x;
        scroll_bar(s, Act::Frame, area.right() - 14.0, top, handle, rect(area.right() - 24.0, room.y, 24.0, room.h));
    }
}

pub fn is_pdf(path: &[u16]) -> bool {
    text(name_of(path)).to_lowercase().ends_with(".pdf")
}

impl Files {
    pub fn open_book(&mut self, path: Path) {
        self.me().let_go();
        self.said.clear();
        (self.big, self.crop) = (None, None);
        self.book = Some(Book::start(path, self.window.bell()));
        self.focus = Act::Do(Do::Leaf(0));
        self.window.redraw();
    }

    /// What was read of the file is here.
    pub fn book_heard(&mut self) {
        let no = self.book.as_ref().and_then(|b| b.found.lock().unwrap().as_ref().and_then(|f| f.as_ref().err().copied()));
        if let Some(no) = no {
            self.book = None;
            self.tell(match no {
                No::Locked => "This PDF needs a password, or whoever made it wants it to stay as it is. So its pages cannot be changed.",
                _ => "Speed Files cannot read the pages of this one. Maybe it is damaged.",
            });
            self.window.redraw();
        }
    }

    pub fn leaf(&mut self, n: usize, to: bool) {
        if let Some(book) = &mut self.book
            && n < book.leaves.len()
        {
            if to {
                let (a, b) = (book.last.min(n), book.last.max(n));
                book.leaves.iter_mut().take(b + 1).skip(a).for_each(|l| l.picked = true);
            } else {
                book.leaves[n].picked = !book.leaves[n].picked;
            }
            book.last = n;
        }
        self.window.redraw();
    }

    pub fn book_step(&mut self, step: Step) {
        self.window.redraw();
        let Some(book) = &mut self.book else { return };
        let warned = std::mem::take(&mut book.warned);
        match step {
            Step::Turn => book.change(|l| {
                for one in l.iter_mut().filter(|l| l.picked) {
                    one.take.turns = (one.take.turns + 1) % 4;
                    if let Some(ink) = &mut one.take.ink {
                        // What was signed turns along with the page.
                        ink.lines.iter_mut().flatten().for_each(|p| *p = [1.0 - p[1], p[0]]);
                    }
                }
            }),
            Step::Out => {
                book.change(|l| l.retain(|l| !l.picked));
                book.last = 0;
            }
            Step::Back => {
                if let Some(before) = book.before.pop() {
                    book.leaves = before;
                }
            }
            Step::All => book.leaves.iter_mut().for_each(|l| l.picked = true),
            Step::Nothing => book.leaves.iter_mut().for_each(|l| l.picked = false),
            Step::Sign => {
                let Some(page) = book.leaves.iter().position(|l| l.picked) else { return };
                let how = Name::kept().map_or(Signing::Draw(Vec::new()), |name| place(name, false));
                book.signing = Some((page, how));
            }
            Step::Drawn => {
                if let Some((page, Signing::Draw(lines))) = &book.signing {
                    let page = *page;
                    let Some(name) = Name::of(lines, PEN) else { return self.tell("Write a little bigger, please.") };
                    kept::write(NAME, name.pack().as_bytes());
                    book.signing = Some((page, place(name, false)));
                }
            }
            Step::Again => {
                if let Some((_, how)) = &mut book.signing {
                    *how = Signing::Draw(Vec::new());
                }
            }
            Step::Forget => {
                kept::remove(NAME);
                book.signing = None;
                self.tell("Your signature is forgotten.");
            }
            Step::Blue(on) => {
                if let Some((_, Signing::Place { blue, .. })) = &mut book.signing {
                    *blue = on;
                }
            }
            Step::Bigger(more) => {
                if let Some((_, Signing::Place { wide, .. })) = &mut book.signing {
                    *wide = (*wide * if more { 1.15 } else { 1.0 / 1.15 }).clamp(0.05, 1.0);
                }
            }
            Step::Put => {
                let Some((n, Signing::Place { name, at, wide, blue, .. })) = book.signing.take() else { return };
                let (pw, ph) = book.size(n);
                let (left, top) = (at[0] - wide / 2.0, at[1] - wide * name.high * pw / ph / 2.0);
                let lines: Vec<Vec<[f32; 2]>> = name.lines.iter().map(|l| l.iter().map(|p| [left + p[0] * wide, top + p[1] * wide * pw / ph]).collect()).collect();
                book.change(|l| {
                    // A page can be signed twice. Both are drawn in the colour of the last one.
                    let ink = l[n].take.ink.get_or_insert(Ink { lines: Vec::new(), thick: 0.0, colour: BLACK });
                    ink.lines.extend(lines);
                    (ink.thick, ink.colour) = ((name.thick * wide * pw).max(0.6), if blue { BLUE } else { BLACK });
                    l[n].picked = false;
                });
            }
            Step::Save | Step::Only | Step::Each => self.save_book(step),
            Step::End => {
                if book.signing.take().is_none() {
                    if book.is_changed() && !warned {
                        book.warned = true;
                        return self.tell("This is not saved yet. Close it once more to leave it as it was.");
                    }
                    self.end_book();
                }
            }
        }
        // A button that is gone gives the keys back to the pages.
        if let Some(book) = self.book.as_ref().filter(|b| b.signing.is_none()) {
            self.focus = Act::Do(Do::Leaf(book.last.min(book.leaves.len().saturating_sub(1))));
        }
    }

    fn save_book(&mut self, step: Step) {
        let Some(book) = &self.book else { return };
        let (from, time) = (book.path.clone(), book.changed);
        let into = parent(&from).unwrap_or(&from).to_vec();
        let stem = stem(&from);
        let read = move |from: &Path| if time_of(from) == time { read_whole(from) } else { Err(Why::Changed) };
        let job = if step == Step::Each {
            let digits = book.leaves.len().to_string().len();
            let folder = (into.clone(), wide(&stem));
            let takes = book.takes(false);
            let what = (1..=takes.len()).map(|n| New { from: from.clone(), into: into.clone(), name: wide(&format!("{stem} page {n:0digits$}.pdf")), dated: false }).collect();
            // It is read once, for all of them.
            let file: Mutex<Option<Arc<Vec<u8>>>> = Mutex::default();
            let by = Maker::Bytes(Arc::new(move |n, progress: &Progress| {
                let file = {
                    let mut file = file.lock().unwrap();
                    match &*file {
                        Some(file) => file.clone(),
                        None => file.insert(Arc::new(read(&from)?)).clone(),
                    }
                };
                made(&file, &takes[n..=n], progress)
            }));
            Job::Make { what, folder: Some(folder), by }
        } else {
            let takes = book.takes(step == Step::Only);
            let name = match &takes[..] {
                [one] if step == Step::Only => format!("{stem} page {}.pdf", one.page + 1),
                _ if step == Step::Only => format!("{stem}, {} pages.pdf", takes.len()),
                _ if takes.iter().any(|t| t.ink.is_some()) => format!("{stem} signed.pdf"),
                _ => format!("{stem} new.pdf"),
            };
            let new = New { from: from.clone(), into, name: wide(&name), dated: false };
            Job::Make { what: vec![new], folder: None, by: Maker::Bytes(Arc::new(move |_, progress: &Progress| made(&read(&from)?, &takes, progress))) }
        };
        if step == Step::Only {
            // The others are still there, for the next file.
            self.book.iter_mut().for_each(|b| b.leaves.iter_mut().for_each(|l| l.picked = false));
        } else {
            self.end_book();
        }
        self.order(job);
    }

    pub fn end_book(&mut self) {
        self.book = None;
        self.focus = Act::Field(self.at());
        self.window.redraw();
    }

    /// The keys while the pages are open. False if this key does what it always does.
    pub fn book_key(&mut self, k: u16, held: Held) -> bool {
        let Some(book) = &mut self.book else { return false };
        let signs = book.signing.is_some();
        let on = if let Act::Do(Do::Leaf(n)) = self.focus { Some(n) } else { None };
        let last = book.leaves.len().saturating_sub(1);
        let far = if held.shift { 0.05 } else { 0.01 };
        let to = match k {
            key::ESCAPE | key::BACKSPACE => {
                self.book_step(Step::End);
                return true;
            }
            key::TAB | key::F11 => return false,
            0x54 | 0x57 | 0x4E if held.ctrl => return false,
            _ if held.alt => return false,
            key::LEFT | key::RIGHT | key::UP | key::DOWN if signs => {
                if let Some((_, Signing::Place { at, .. })) = &mut book.signing {
                    let by = [if k == key::LEFT { -far } else if k == key::RIGHT { far } else { 0.0 }, if k == key::UP { -far } else if k == key::DOWN { far } else { 0.0 }];
                    *at = [(at[0] + by[0]).clamp(0.0, 1.0), (at[1] + by[1]).clamp(0.0, 1.0)];
                }
                return true;
            }
            key::ENTER => {
                match on {
                    Some(n) if !signs => self.leaf(n, held.shift),
                    _ if signs && !matches!(self.focus, Act::Do(Do::Book(_))) => self.book_step(if matches!(self.book.as_ref().and_then(|b| b.signing.as_ref()), Some((_, Signing::Draw(_)))) { Step::Drawn } else { Step::Put }),
                    _ => self.act(self.focus, Held::default()),
                }
                return true;
            }
            _ if signs => return true,
            0x41 if held.ctrl => {
                self.book_step(Step::All);
                return true;
            }
            0x5A if held.ctrl => {
                self.book_step(Step::Back);
                return true;
            }
            key::DELETE => {
                if (1..book.leaves.len()).contains(&book.picked()) {
                    self.book_step(Step::Out);
                }
                return true;
            }
            key::LEFT => on.map_or(0, |n| n.saturating_sub(1)),
            key::RIGHT => on.map_or(0, |n| n + 1),
            key::UP => on.map_or(0, |n| if n >= book.cols { n - book.cols } else { n }),
            key::DOWN => on.map_or(0, |n| if n + book.cols <= last { n + book.cols } else { n }),
            key::PAGE_UP | key::PAGE_DOWN => {
                let by = ((book.view.h / book.tall) as usize).max(1) * book.cols;
                on.map_or(0, |n| if k == key::PAGE_UP { n.saturating_sub(by) } else { n + by })
            }
            key::HOME => 0,
            key::END => last,
            _ => return true,
        };
        let to = to.min(last);
        book.show(to);
        self.focus = Act::Do(Do::Leaf(to));
        self.window.redraw();
        true
    }

    pub fn join_pdfs(&mut self, mut what: Vec<Path>) {
        what.retain(|p| is_pdf(p));
        if what.len() < 2 {
            return self.tell("Pick two or more PDFs first.");
        }
        if what.len() > JOINS || what.iter().filter_map(|p| std::fs::metadata(text(p)).ok()).map(|m| m.len()).sum::<u64>() > MOST {
            return self.tell("That is too much for one PDF. Pick fewer, up to 200 files and 1 GB together.");
        }
        crate::turn::by_name(&mut what);
        let files: Vec<(Path, Found)> = what.into_iter().map(|p| (p, Found::default())).collect();
        let (work, bell) = (files.clone(), self.window.bell());
        std::thread::spawn(move || {
            for (path, found) in work {
                let time = time_of(&path);
                let seen = read_whole(&path).map_err(|_| No::Broken).and_then(|file| look(&file)).map(|book| (book, time));
                *found.lock().unwrap() = Some(seen);
                bell.ring();
            }
        });
        self.open_talk(Talk::Own(Box::new(Joiner { files })));
    }
}

fn place(name: Name, blue: bool) -> Signing {
    Signing::Place { name, at: [0.7, 0.82], wide: 0.28, blue, hold: None }
}

/// The dialog about joining several to one.
struct Joiner {
    files: Vec<(Path, Found)>,
}

pub const JOIN: usize = 1_000_000;

impl Dialog for Joiner {
    fn sheet(&self, _: &Files) -> Option<Sheet> {
        let mut parts = vec![Part::Words("They come one after the other, in this order. Press one to move it up.".into())];
        let (mut pages, mut good, mut sealed) = (0, true, false);
        for (n, (path, found)) in self.files.iter().enumerate() {
            let note = match &*found.lock().unwrap() {
                None => {
                    good = false;
                    "Reading it".into()
                }
                Some(Ok((book, _))) => {
                    pages += book.pages.len();
                    sealed |= book.sealed;
                    say::many(book.pages.len(), "page")
                }
                Some(Err(No::Locked)) => {
                    good = false;
                    "It needs a password, or whoever made it wants it to stay as it is. Take it out of what you picked.".into()
                }
                Some(Err(_)) => {
                    good = false;
                    "Speed Files cannot read this one. Take it out of what you picked.".into()
                }
            };
            parts.push(Part::line(format!("{}. {}", n + 1, text(name_of(path))), note, "", n));
        }
        if good {
            parts.push(Part::Words(format!("Together that is {}. Each file gets a bookmark with its name.", say::many(pages, "page"))));
        }
        if sealed {
            parts.push(Part::Words("One of them is signed with a certificate. That only counts for the file as it is, and not for the new one.".into()));
        }
        let mut buttons = vec![("Cancel".to_string(), Act::Do(Do::Hide))];
        if good {
            buttons.push(("Join them".into(), Act::Do(Do::Tick(JOIN))));
        }
        Some(Sheet { which: 23, title: format!("Join {}", say::many(self.files.len(), "PDF")), parts, buttons })
    }

    fn press(&mut self, n: usize, files: &mut Files) -> bool {
        if n > 0 && n < self.files.len() {
            self.files.swap(n, n - 1);
            files.focus = Act::Do(Do::Tick(n - 1)); // it goes on moving up
        }
        if n != JOIN {
            return false;
        }
        let what: Vec<(Path, Option<SystemTime>, usize)> = self.files.iter().filter_map(|(p, f)| Some((p.clone(), f.lock().unwrap().clone()?.ok()?))).map(|(p, (book, time))| (p, time, book.pages.len())).collect();
        let Some((first, ..)) = what.first().cloned() else { return true };
        let new = New { from: first.clone(), into: parent(&first).unwrap_or(&first).to_vec(), name: wide("Joined.pdf"), dated: false };
        let by = Maker::Bytes(Arc::new(move |_, progress: &Progress| {
            let mut new = Builder::new();
            for (path, time, pages) in &what {
                if time_of(path) != *time {
                    return Err(Why::Changed);
                }
                let takes: Vec<Take> = (0..*pages).map(|page| Take { page, turns: 0, ink: None }).collect();
                new.add(&read_whole(path)?, Some(&stem(path)), &takes, &|| !progress.stop.load(Relaxed)).map_err(why)?;
            }
            checked(new.end(&png::zlib), what.iter().map(|w| w.2).sum())
        }));
        files.order(Job::Make { what: vec![new], folder: None, by });
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_kept() {
        let drawn = vec![vec![[10.0, 20.0], [110.0, 70.0]], vec![[60.0, 20.0]]];
        let name = Name::of(&drawn, 4.0).unwrap();
        assert_eq!((name.high, name.thick, name.lines[0][1], name.lines[1][0]), (0.5, 0.04, [1.0, 0.5], [0.5, 0.0]));
        assert_eq!(Name::unpack(&name.pack()), Some(name));
        assert_eq!(Name::of(&[vec![[1.0, 1.0], [3.0, 3.0]]], 4.0), None, "only a dot");
        for bad in ["", "x", "Speed Files signature 1\n1 1\n", "Speed Files signature 1\n1 1\nNaN,1", "Speed Files signature 1\n1 1\n1"] {
            assert_eq!(Name::unpack(bad), None, "{bad}");
        }
    }
}
