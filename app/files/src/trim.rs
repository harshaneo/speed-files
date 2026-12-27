//! Cutting a piece out of a film. Small pictures of it stand in a row, with an end to pull at on both sides. The piece
//! goes into a new file with its pictures untouched, or is written anew so that it starts exactly there.

use crate::draw::{EDGE, NAMED, SMALL, Scene, TALL};
use crate::fit::film_why;
use crate::hands::{Do, reason, text};
use crate::turn::with_end;
use crate::{Act, Files, Pane, about};
use speed_change::{Job, Maker, New, Path, Progress, Why, name_of, parent};
use speed_window::{Bell, Film, Held, Picture, Pictures, Pointer, Recipe, Rect, Shots, Sound, Want, film_about, film_make, film_start, key, rect, wide};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Arc, Mutex};

const SECOND: u64 = 10_000_000;
/// No piece is shorter than this.
const LEAST: u64 = SECOND / 5;
/// How high the row of small pictures is, and how wide its two ends are.
const ROW: f32 = 62.0;
const END: f32 = 12.0;

/// What can be pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Step {
    /// The picture that is seen becomes the first one, or the last one.
    First,
    Last,
    /// Untouched, or exactly there.
    Same,
    Exact,
    Save,
    /// Only its sound.
    Song,
    End,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Grab {
    First,
    Last,
    At,
}

/// Where a piece that is not written anew really starts, for the start that was asked for last.
#[derive(Default)]
struct Start {
    ask: Option<u64>,
    busy: bool,
    known: Option<(u64, u64)>,
}

pub struct Trim {
    pub path: Path,
    pub time: u64,
    pub was_big: bool,
    known: Arc<Mutex<Option<Result<Film, Why>>>>,
    start: Arc<Mutex<Start>>,
    bell: Bell,
    /// The piece, and the picture that is seen. In tenths of a microsecond.
    first: u64,
    last: u64,
    at: u64,
    exact: bool,
    hold: Option<Grab>,
    /// The row of small pictures. Set by drawing.
    row: Option<Rect>,
    /// What was seen last, for as long as the next picture is not there yet.
    seen: Option<Arc<Picture>>,
}

/// 0:12.4, or 1:02:03.0
fn clock(time: u64) -> String {
    let tenths = (time + SECOND / 20) / (SECOND / 10);
    let s = tenths / 10;
    if s >= 3600 { format!("{}:{:02}:{:02}.{}", s / 3600, s / 60 % 60, s % 60, tenths % 10) } else { format!("{}:{:02}.{}", s / 60, s % 60, tenths % 10) }
}

/// "12.4 seconds", or "3:24.0"
fn length(time: u64) -> String {
    if time < 60 * SECOND { format!("{:.1} seconds", time as f64 / SECOND as f64) } else { clock(time) }
}

impl Trim {
    pub fn start(path: Path, time: u64, was_big: bool, bell: Bell) -> Trim {
        let known: Arc<Mutex<Option<Result<Film, Why>>>> = Arc::default();
        let (from, to, ring) = (path.clone(), known.clone(), bell.clone());
        std::thread::spawn(move || {
            let film = film_about(&from).map_err(film_why);
            *to.lock().unwrap() = Some(film.and_then(|f| if f.wide > 0 && f.long > LEAST && (f.keeps || f.reads) { Ok(f) } else { Err(Why::CannotPlay) }));
            ring.ring();
        });
        Trim { path, time, was_big, known, start: Arc::default(), bell, first: 0, last: u64::MAX, at: 0, exact: false, hold: None, row: None, seen: None }
    }

    /// Why nothing can be done with this one.
    pub fn hopeless(&self) -> Option<Why> {
        if let Some(Err(why)) = *self.known.lock().unwrap() { Some(why) } else { None }
    }

    fn film(&self) -> Option<Film> {
        self.known.lock().unwrap().and_then(Result::ok)
    }

    fn piece(&self, film: &Film) -> (u64, u64) {
        let last = self.last.min(film.long);
        (self.first.min(last.saturating_sub(LEAST)), last)
    }

    fn is_whole(&self, film: &Film) -> bool {
        self.piece(film) == (0, film.long)
    }

    fn is_exact(&self, film: &Film) -> bool {
        film.reads && (self.exact || !film.keeps)
    }

    /// Where it really starts if its pictures stay as they are. None as long as nobody knows.
    fn real_start(&self, film: &Film) -> Option<u64> {
        let first = self.piece(film).0;
        if first == 0 {
            return Some(0);
        }
        let mut start = self.start.lock().unwrap();
        if let Some((_, real)) = start.known.filter(|k| k.0 == first) {
            return Some(real);
        }
        start.ask = Some(first);
        if !std::mem::replace(&mut start.busy, true) {
            let (all, path, bell) = (self.start.clone(), self.path.clone(), self.bell.clone());
            std::thread::spawn(move || {
                loop {
                    let Some(ask) = ({
                        let mut start = all.lock().unwrap();
                        let ask = start.ask.take();
                        start.busy = ask.is_some();
                        ask
                    }) else {
                        return;
                    };
                    let real = film_start(&path, ask).unwrap_or(ask).min(ask);
                    all.lock().unwrap().known = Some((ask, real));
                    bell.ring();
                }
            });
        }
        None
    }

    fn time_at(&self, x: f32, film: &Film) -> u64 {
        let Some(row) = self.row else { return 0 };
        (f64::from(((x - row.x) / row.w).clamp(0.0, 1.0)) * film.long as f64) as u64
    }

    fn x_of(&self, time: u64, film: &Film) -> f32 {
        self.row.map_or(0.0, |row| row.x + (time as f64 / film.long as f64) as f32 * row.w)
    }

    fn grab(&self, x: f32, y: f32) -> Option<Grab> {
        let (film, row) = (self.film()?, self.row?);
        if !(row.y - 8.0..=row.bottom() + 8.0).contains(&y) || !(row.x - END * 2.0..=row.right() + END * 2.0).contains(&x) {
            return None;
        }
        // The ends lie outside of the piece, so both can be reached however short it is.
        let (first, last) = self.piece(&film);
        let (a, b) = (self.x_of(first, &film), self.x_of(last, &film));
        Some(if (a - END - 6.0..=a + 3.0).contains(&x) { Grab::First } else if (b - 3.0..=b + END + 6.0).contains(&x) { Grab::Last } else { Grab::At })
    }

    pub fn pointer(&self, x: f32, y: f32) -> Pointer {
        match self.hold.or_else(|| self.grab(x, y)) {
            Some(Grab::First | Grab::Last) => Pointer::Across,
            Some(Grab::At) => Pointer::Hand,
            None => Pointer::Arrow,
        }
    }

    pub fn down(&mut self, x: f32, y: f32) {
        self.hold = self.grab(x, y);
        if self.hold == Some(Grab::At) {
            self.drag(x, y);
        }
    }

    pub fn drag(&mut self, x: f32, _: f32) {
        let (Some(film), Some(hold)) = (self.film(), self.hold) else { return };
        let time = self.time_at(x, &film);
        self.set(hold, time, &film);
    }

    pub fn up(&mut self) {
        self.hold = None;
    }

    fn set(&mut self, what: Grab, time: u64, film: &Film) {
        let (first, last) = self.piece(film);
        match what {
            Grab::First => {
                self.first = time.min(last.saturating_sub(LEAST));
                self.at = self.first;
            }
            Grab::Last => {
                self.last = time.clamp(first + LEAST, film.long);
                // The last picture is the one just before the end.
                self.at = self.last.saturating_sub(SECOND / 100);
            }
            Grab::At => self.at = time.min(film.long.saturating_sub(SECOND / 100)),
        }
    }

    fn step(&mut self, by: i64) {
        let Some(film) = self.film() else { return };
        self.set(Grab::At, self.at.saturating_add_signed(by), &film);
    }

    /// The job, or why there is none.
    fn job(&self, song: bool) -> Result<Job, &'static str> {
        let film = self.film().ok_or("It is still being read. Try again in a moment.")?;
        if song && !film.sound {
            return Err("This film has no sound.");
        }
        let whole = self.is_whole(&film);
        if whole && !song {
            return Err("It is still the whole film. Pull at one of its ends first.");
        }
        let (from, part) = (self.path.clone(), (!whole).then(|| self.piece(&film)));
        let recipe = if song {
            Recipe { part, seen: Shots::Gone, heard: Sound::Mp3(crate::turn::MP3) }
        } else if self.is_exact(&film) {
            Recipe { part, seen: Shots::New { wide: film.wide, high: film.high, bits: like(&film, std::fs::metadata(text(&from)).map_or(0, |m| m.len())) }, heard: Sound::Same }
        } else {
            Recipe { part, seen: Shots::Same, heard: Sound::Same }
        };
        let name = with_end(name_of(&from), if song && whole { ".mp3" } else if song { " cut.mp3" } else { " cut.mp4" });
        Ok(film_job(vec![New { into: parent(&from).unwrap_or(&from).to_vec(), from, name, dated: true }], recipe))
    }
}

/// So many bits a second that nobody sees a difference to the film it comes from.
fn like(film: &Film, size: u64) -> u32 {
    let was = if film.bits > 0 { f64::from(film.bits) } else { size as f64 * 8.0 / (film.long as f64 / SECOND as f64).max(0.1) };
    let least = f64::from(film.wide) * f64::from(film.high) * film.rate.clamp(24.0, 60.0) * 0.1;
    (was * 1.6).max(least).min(80_000_000.0) as u32
}

/// Makes the same out of each of these films or songs.
pub fn film_job(what: Vec<New>, recipe: Recipe) -> Job {
    let sizes: Vec<u64> = what.iter().map(|n| std::fs::metadata(text(&n.from)).map_or(0, |m| m.len())).collect();
    let from: Vec<Path> = what.iter().map(|n| n.from.clone()).collect();
    let total: u64 = sizes.iter().sum();
    let one = Mutex::new(());
    let by = Maker::File(Arc::new(move |n, to: &Path, progress: &Progress| {
        progress.total.store(total, Relaxed);
        // One at a time, because each of them takes all this PC can do.
        let _one = one.lock().unwrap_or_else(|e| e.into_inner());
        let mut told = 0;
        let told = std::cell::RefCell::new(&mut told);
        film_make(&from[n], to, &recipe, &|part| {
            let now = (sizes[n] as f64 * f64::from(part)) as u64;
            let mut told = told.borrow_mut();
            progress.done.fetch_add(now.saturating_sub(**told), Relaxed);
            **told = now.max(**told);
            progress.goes_on()
        }).map_err(film_why)?;
        Ok(None)
    }));
    Job::Make { what, folder: None, by }
}

pub fn draw(s: &mut Scene, trim: &mut Trim, pane: &Pane, area: Rect, pictures: &Pictures) {
    s.spot(area, Act::Frame);
    s.pen = s.c.ink;
    let act = |step| Act::Do(Do::Trim(step));
    let film = trim.film();
    let mut buttons = vec![("Save as a new film".to_string(), act(Step::Save), false)];
    if film.is_none_or(|f| f.sound) {
        buttons.push(("Only its sound, as MP3".into(), act(Step::Song), false));
    }
    buttons.push(("Cancel".into(), act(Step::End), false));
    let all: f32 = buttons.iter().map(|b| s.width(&b.0) + 20.0).sum::<f32>() - 20.0;
    let (x, right, mut y) = (area.x + EDGE, area.right() - EDGE, area.y + 10.0);
    let beside = right - x - all >= 260.0;
    let room = if beside { right - all - 24.0 - x } else { right - x };
    let title = format!("Cut {}", pane.card.title);
    let used = about::name(s, &wide(&title), crate::big::TITLE, rect(x, y, room, TALL));
    s.hear_words(rect(x, y, used, TALL), &title);
    if !beside {
        y += TALL;
    }
    let from = if beside { right - all } else { x };
    y = s.flow(&buttons, (from, y), (from, y), right + 1.0).1 + TALL;
    let Some(film) = film else { return };

    let (first, last) = trim.piece(&film);
    let exact = trim.is_exact(&film);
    let mut ways: Vec<(String, Act, bool)> = vec![("Start here".into(), act(Step::First), false), ("End here".into(), act(Step::Last), false)];
    if film.keeps && film.reads {
        ways.push(("Without loss".into(), act(Step::Same), !exact));
        ways.push(("Exactly there".into(), act(Step::Exact), exact));
    }
    let size = if trim.is_whole(&film) { format!("All of it, {}", length(film.long)) } else { format!("{} to {}, {}", clock(first), clock(last), length(last - first)) };
    let words = s.p.words(&wide(&size), NAMED, None);
    let end = s.flow(&ways, (x, y), (x, y), right);
    if end.0 + words.w + 24.0 > right {
        y = end.1 + TALL;
        s.p.write(&words, x, y + 4.0, s.c.ink);
        s.hear_words(rect(x, y, words.w, 30.0), &size);
        y += 34.0;
    } else {
        s.p.write(&words, right - words.w, end.1 + (TALL - words.h) / 2.0, s.c.ink);
        s.hear_words(rect(right - words.w, end.1, words.w, TALL), &size);
        y = end.1 + TALL;
    }
    y += 6.0;

    let say = if exact {
        "It starts and ends exactly there. For that the pictures are written anew, which takes longer and loses a little that nobody sees.".to_string()
    } else {
        let plain = "Its pictures go along as they are, so nothing gets worse.";
        match if trim.hold.is_none() { trim.real_start(&film) } else { None } {
            Some(real) if first - real >= SECOND / 10 => format!("{plain} Such a piece can only start at some of the pictures, so this one starts {} earlier, at {}.", length(first - real), clock(real)),
            _ => plain.into(),
        }
    };
    let note = s.p.words(&wide(&say), SMALL, Some((right - x, 2)));
    let low = area.bottom() - 16.0 - (note.h * 2.0).min(44.0).max(note.h);
    s.p.write(&note, x, low, s.c.soft);
    s.hear_words(rect(x, low, note.w, note.h), &say);

    // The row of small pictures, with room for the ends beside it.
    let row = rect(x + END, low - 12.0 - ROW, right - x - END * 2.0, ROW);
    let place = rect(x, y, right - x, row.y - 36.0 - y);
    if place.h < 40.0 || row.w < 80.0 {
        trim.row = None;
        return;
    }
    trim.row = Some(row);
    let want = |at: u64, size: u32, near: bool| Want { path: trim.path.clone(), time: trim.time, size, page: Some(((at / 10_000).min(u32::MAX as u64) as u32, near as u8)) };

    let longest = place.w.min(place.h * film.wide as f32 / film.high as f32).max(place.h.min(place.w * film.high as f32 / film.wide as f32)) * s.p.scale();
    let dots = [480, 960, 1600].into_iter().find(|&d| d as f32 >= longest).unwrap_or(2560);
    if film.reads {
        // While something is pulled, one a little before it will do, so that it goes along with the hand.
        let near = want(trim.at, 480, true);
        let sharp = want(trim.at, dots, false);
        let mut got = pictures.get(&sharp).flatten();
        if got.is_none() {
            if trim.hold.is_none() && pictures.get(&sharp).is_none() {
                s.wants.push(sharp);
            }
            got = pictures.get(&near).flatten();
            if got.is_none() && trim.hold.is_some() && pictures.get(&near).is_none() {
                s.wants.push(near);
            }
        }
        if got.is_some() {
            trim.seen = got;
        }
    }
    let k = (place.w / film.wide as f32).min(place.h / film.high as f32);
    let (w, h) = (film.wide as f32 * k, film.high as f32 * k);
    let shown = rect((place.x + (place.w - w) / 2.0).round(), (place.y + (place.h - h) / 2.0).round(), w, h);
    if let Some(picture) = &trim.seen {
        s.p.picture(picture, shown);
    } else if !film.reads {
        let words = "Windows cannot show the pictures of this film here, but it can cut it.";
        let line = s.p.words(&wide(words), NAMED, Some((place.w, 2)));
        s.p.write(&line, place.x, place.y + (place.h - line.h) / 2.0, s.c.ink);
        s.hear_words(place, words);
    }
    let now = clock(trim.at);
    let words = s.p.words(&wide(&now), NAMED, None);
    let at = trim.x_of(trim.at, &film);
    s.p.write(&words, (at - words.w / 2.0).clamp(x, right - words.w), row.y - 31.0, s.c.ink);

    s.p.fill(row, 0x000000);
    if film.reads {
        let each = (ROW * film.wide as f32 / film.high as f32).max(20.0);
        let many = (row.w / each).ceil().clamp(1.0, 40.0) as usize;
        s.p.clip(row);
        for n in 0..many {
            let r = rect(row.x + n as f32 * each, row.y, each, ROW);
            let small = want((((n as f32 + 0.5) * each / row.w * film.long as f32) as u64).min(film.long.saturating_sub(SECOND / 10)), 128, true);
            match pictures.get(&small) {
                Some(Some(picture)) => s.p.picture(&picture, r),
                Some(None) => {}
                None => s.wants.push(small),
            }
        }
        s.p.unclip();
    }
    let (a, b) = (trim.x_of(first, &film), trim.x_of(last, &film));
    for out in [rect(row.x, row.y, a - row.x, ROW), rect(b, row.y, row.right() - b, ROW)] {
        if out.w > 0.0 {
            s.p.veil(out, 0x000000, 0.66);
        }
    }
    let hand = s.c.hand;
    for r in [rect(a - END, row.y - 3.0, b - a + END * 2.0, 3.0), rect(a - END, row.bottom(), b - a + END * 2.0, 3.0), rect(a - END, row.y, END, ROW), rect(b, row.y, END, ROW)] {
        s.p.fill(r, hand);
    }
    for x in [a - END / 2.0, b + END / 2.0] {
        s.p.fill(rect(x - 1.0, row.y + ROW / 2.0 - 9.0, 2.0, 18.0), s.c.paper);
    }
    s.p.fill(rect(at - 2.5, row.y - 5.0, 5.0, ROW + 10.0), 0x000000);
    s.p.fill(rect(at - 1.0, row.y - 5.0, 2.0, ROW + 10.0), 0xFFFFFF);
    s.hear_words(row, &format!("The film, {} long. The piece goes from {} to {}. You are at {now}.", clock(film.long), clock(first), clock(last)));
}

impl Files {
    /// The film in the hand fills the window, with a row of its pictures below.
    pub fn open_trim(&mut self, path: Path) {
        let at = self.at();
        let row = {
            let index = self.shelf.index.read().unwrap();
            let pane = &self.tabs[self.tab].panes[at];
            let is = |n: usize| pane.row_path(&index, n).as_ref() == Some(&path);
            if is(pane.held) { Some(pane.held) } else { (0..pane.page.rows.len()).find(|&n| is(n)) }
        };
        let Some(row) = row else { return self.tell("It is not on this page any more.") };
        self.me().let_go();
        self.hold(at, row);
        self.said.clear();
        self.trim = Some(Trim::start(path, 0, self.big.is_some(), self.window.bell()));
        (self.big, self.details) = (Some(0.0), false);
        self.window.redraw();
    }

    pub fn end_trim(&mut self) {
        if let Some(trim) = self.trim.take() {
            self.big = self.big.filter(|_| trim.was_big);
            self.window.redraw();
        }
    }

    pub fn trim_step(&mut self, step: Step) {
        let Some(trim) = &mut self.trim else { return };
        match step {
            Step::First | Step::Last => {
                if let Some(film) = trim.film() {
                    // The picture that is seen is still in it.
                    let (what, time) = if step == Step::First { (Grab::First, trim.at) } else { (Grab::Last, trim.at + SECOND / 100) };
                    let (first, last) = trim.piece(&film);
                    // Behind the end, or before the start: then the other one gives way.
                    if step == Step::First && time + LEAST > last {
                        trim.last = film.long;
                    } else if step == Step::Last && time < first + LEAST {
                        trim.first = 0;
                    }
                    trim.set(what, time, &film);
                }
            }
            Step::Same => trim.exact = false,
            Step::Exact => trim.exact = true,
            Step::Save | Step::Song => match trim.job(step == Step::Song) {
                Ok(job) => {
                    self.end_trim();
                    self.order(job);
                }
                Err(words) => self.tell(words),
            },
            Step::End => self.end_trim(),
        }
        self.window.redraw();
    }

    /// What was read of the film is here.
    pub fn trim_heard(&mut self) {
        if let Some(why) = self.trim.as_ref().and_then(Trim::hopeless) {
            self.end_trim();
            self.tell(format!("It cannot be cut: {}.", reason(why)));
        }
    }

    /// The keys while a film is being cut. False if this key does what it always does.
    pub fn trim_key(&mut self, k: u16, held: Held) -> bool {
        let Some(trim) = &mut self.trim else { return false };
        let ours = matches!(self.focus, Act::Do(Do::Trim(_)));
        let step = if held.ctrl { SECOND * 10 } else if held.shift { SECOND / 10 } else { SECOND } as i64;
        match k {
            key::ESCAPE | key::BACKSPACE => self.end_trim(),
            key::ENTER if ours => self.act(self.focus, Held::default()),
            key::ENTER => self.trim_step(Step::Save),
            key::LEFT if !held.alt => trim.step(-step),
            key::RIGHT if !held.alt => trim.step(step),
            key::HOME => trim.step(i64::MIN / 2),
            key::END => trim.step(i64::MAX / 2),
            key::TAB | key::F11 => return false,
            // Another tab or window, or the end of this one.
            0x54 | 0x57 | 0x4E if held.ctrl => return false,
            _ if held.alt => return false,
            0x53 if !held.ctrl => self.trim_step(Step::First), // S, for start
            0x45 if !held.ctrl => self.trim_step(Step::Last),  // E, for end
            // Nothing else, so that no key reaches a file that cannot be seen right now.
            _ => {}
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times() {
        assert_eq!((clock(124 * SECOND / 10), clock(3723 * SECOND)), ("0:12.4".into(), "1:02:03.0".into()));
        assert_eq!((length(SECOND * 5 / 2), length(204 * SECOND)), ("2.5 seconds".into(), "3:24.0".into()));
    }
}
