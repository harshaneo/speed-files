//! Cutting a photo down to the part that matters: a frame over it, and what is outside of the frame goes. The part that
//! stays is not touched, so it does not get worse, and for that the edges of a JPEG can only be at every few dots. The
//! frame on the screen jumps to them, so that what you see is what you get.

use crate::draw::{EDGE, NAMED, SMALL, Scene, TALL};
use crate::hands::Do;
use crate::{Act, Files, Pane, about, say};
use speed_change::photos::Head;
use speed_change::{Cut, Job, Path, has_bin};
use speed_window::{Bell, Held, Pictures, Pointer, Rect, key, rect, wide};
use std::ffi::OsString;
use std::io::Read;
use std::os::windows::ffi::OsStringExt;
use std::sync::{Arc, Mutex};

/// The shapes the frame can have, across and down.
const SHAPES: [(&str, f32, f32); 6] = [("Free", 0.0, 0.0), ("Same shape", 0.0, 0.0), ("Square", 1.0, 1.0), ("4:3", 4.0, 3.0), ("3:2", 3.0, 2.0), ("16:9", 16.0, 9.0)];
/// How near the mouse has to be to an edge.
const NEAR: f32 = 14.0;
/// No smaller than this, or nobody finds the frame again.
const LEAST: f32 = 16.0;

/// Left, top, how wide and how high, in dots of the photo.
type Frame = [f32; 4];

/// What the mouse has hold of.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Grab {
    All,
    /// -1 is the left or the upper edge, 1 the other one, and 0 neither.
    Edge(i8, i8),
    /// A new frame from here on.
    New,
}

/// What the file itself says: how big it is, or that it cannot be cut. And whether the old one could go to the bin.
type Known = Option<(Option<Head>, bool)>;

pub struct Crop {
    pub path: Path,
    pub time: u64,
    /// It filled the window already before.
    pub was_big: bool,
    head: Arc<Mutex<Known>>,
    frame: Option<Frame>,
    shape: usize,
    /// Taller than wide.
    upright: bool,
    /// Where the photo is on the screen. Set by drawing.
    place: Option<Rect>,
    hold: Option<(Grab, (f32, f32), Frame)>,
}

/// The frame after something was pulled so far. `ratio` is how wide it is for its height, if that has to stay.
fn pulled(from: Frame, grab: Grab, start: (f32, f32), by: (f32, f32), ratio: Option<f32>, (all_w, all_h): (f32, f32)) -> Frame {
    let [x, y, w, h] = from;
    let (least_w, least_h) = (LEAST.min(all_w), LEAST.min(all_h));
    let (gx, gy, fixed_x, fixed_y, to_x, to_y) = match grab {
        Grab::All => return [(x + by.0).clamp(0.0, all_w - w), (y + by.1).clamp(0.0, all_h - h), w, h],
        Grab::Edge(gx, gy) => (gx, gy, if gx < 0 { x + w } else { x }, if gy < 0 { y + h } else { y }, if gx < 0 { x } else { x + w } + by.0, if gy < 0 { y } else { y + h } + by.1),
        Grab::New => (if by.0 < 0.0 { -1 } else { 1 }, if by.1 < 0.0 { -1 } else { 1 }, start.0, start.1, start.0 + by.0, start.1 + by.1),
    };
    // How much room there is on that side, and how much of it is wanted.
    let (room_x, room_y) = (if gx < 0 { fixed_x } else { all_w - fixed_x }, if gy < 0 { fixed_y } else { all_h - fixed_y });
    let (want_x, want_y) = (if gx < 0 { fixed_x - to_x } else { to_x - fixed_x }, if gy < 0 { fixed_y - to_y } else { to_y - fixed_y });
    let place = |g: i8, fixed: f32, long: f32| if g < 0 { fixed - long } else { fixed };
    let Some(k) = ratio else {
        let nw = if gx == 0 { w } else { want_x.clamp(least_w.min(room_x), room_x) };
        let nh = if gy == 0 { h } else { want_y.clamp(least_h.min(room_y), room_y) };
        return [if gx == 0 { x } else { place(gx, fixed_x, nw) }, if gy == 0 { y } else { place(gy, fixed_y, nh) }, nw, nh];
    };
    // An edge alone takes the other side along, to both ends the same.
    let (most, want) = match (gx, gy) {
        (_, 0) => (room_x.min(all_h * k), want_x),
        (0, _) => (all_w.min(room_y * k), want_y * k),
        _ => (room_x.min(room_y * k), want_x.max(want_y * k)),
    };
    let nw = want.clamp(least_w.max(least_h * k).min(most), most);
    let nh = nw / k;
    [if gx == 0 { (x + (w - nw) / 2.0).clamp(0.0, all_w - nw) } else { place(gx, fixed_x, nw) }, if gy == 0 { (y + (h - nh) / 2.0).clamp(0.0, all_h - nh) } else { place(gy, fixed_y, nh) }, nw, nh]
}

/// The biggest frame of this shape around the middle of the one there is.
fn shaped([x, y, w, h]: Frame, k: f32, (all_w, all_h): (f32, f32)) -> Frame {
    // About as much of the photo as before, but whole.
    let area = w * h;
    let nw = (area * k).sqrt().min(all_w).min(all_h * k);
    let nh = nw / k;
    [(x + (w - nw) / 2.0).clamp(0.0, all_w - nw), (y + (h - nh) / 2.0).clamp(0.0, all_h - nh), nw, nh]
}

impl Crop {
    pub fn start(path: Path, time: u64, was_big: bool, bell: Bell) -> Crop {
        let crop = Crop { path, time, was_big, head: Arc::default(), frame: None, shape: 0, upright: false, place: None, hold: None };
        let (path, to) = (crop.path.clone(), crop.head.clone());
        std::thread::spawn(move || {
            // Everything that matters stands before the photo itself. Notes of a camera can be long.
            let mut start = Vec::new();
            let read = std::fs::File::open(std::path::PathBuf::from(OsString::from_wide(&path))).and_then(|f| f.take(8 << 20).read_to_end(&mut start));
            let head = read.ok().and_then(|_| Head::of(&start));
            *to.lock().unwrap() = Some((head, has_bin(&path)));
            bell.ring();
        });
        crop
    }

    /// Nothing can be done with this one.
    pub fn is_hopeless(&self) -> bool {
        matches!(*self.head.lock().unwrap(), Some((None, _)))
    }

    pub fn shape(&self) -> usize {
        self.shape
    }

    fn head(&self) -> Option<Head> {
        self.head.lock().unwrap().and_then(|h| h.0)
    }

    fn ratio(&self, head: &Head) -> Option<f32> {
        let (_, a, b) = SHAPES[self.shape];
        let k = match self.shape {
            0 => return None,
            1 => head.wide as f32 / head.high as f32,
            _ => a / b,
        };
        Some(if self.upright { 1.0 / k } else { k })
    }

    /// What the frame shows, and what is cut out.
    fn part(&self, head: &Head) -> Cut {
        let Some([x, y, w, h]) = self.frame else { return Cut { x: 0, y: 0, wide: head.wide, high: head.high } };
        let cut = Cut { x: x.round().max(0.0) as u32, y: y.round().max(0.0) as u32, wide: w.round() as u32, high: h.round() as u32 };
        // A frame that is only moved, or has a shape, keeps its size. Otherwise the edge that is not held stays.
        let moves = matches!(self.hold, Some((Grab::All, ..)));
        if moves || self.shape > 0 { head.place(cut) } else { head.fit(cut) }
    }

    fn as_frame(cut: Cut) -> Frame {
        [cut.x as f32, cut.y as f32, cut.wide as f32, cut.high as f32]
    }

    /// The frame as it is on the screen.
    fn on_screen(&self, head: &Head) -> Option<Rect> {
        let (p, c) = (self.place?, self.part(head));
        let k = p.w / head.wide as f32;
        let j = p.h / head.high as f32;
        Some(rect(p.x + c.x as f32 * k, p.y + c.y as f32 * j, c.wide as f32 * k, c.high as f32 * j))
    }

    fn grab(&self, x: f32, y: f32) -> Option<Grab> {
        let head = self.head()?;
        let (photo, f) = (self.place?, self.on_screen(&head)?);
        // Towards the middle it is less, so that a small frame can still be moved.
        let (in_x, in_y) = (NEAR.min(f.w / 4.0), NEAR.min(f.h / 4.0));
        let along = |at: f32, from: f32, to: f32, inner: f32| if (from - NEAR..=from + inner).contains(&at) { -1 } else if (to - inner..=to + NEAR).contains(&at) { 1 } else { 0i8 };
        let (across, down) = ((f.x - NEAR..=f.right() + NEAR).contains(&x), (f.y - NEAR..=f.bottom() + NEAR).contains(&y));
        let (gx, gy) = (if down { along(x, f.x, f.right(), in_x) } else { 0 }, if across { along(y, f.y, f.bottom(), in_y) } else { 0 });
        let c = self.part(&head);
        let whole = (c.wide, c.high) == (head.wide, head.high);
        match () {
            _ if (gx, gy) != (0, 0) => Some(Grab::Edge(gx, gy)),
            _ if f.has(x, y) && !whole => Some(Grab::All),
            _ if photo.has(x, y) => Some(Grab::New),
            _ => None,
        }
    }

    pub fn pointer(&self, x: f32, y: f32) -> Pointer {
        match self.hold.map(|h| h.0).or_else(|| self.grab(x, y)) {
            Some(Grab::All) => Pointer::Around,
            Some(Grab::Edge(_, 0)) => Pointer::Across,
            Some(Grab::Edge(0, _)) => Pointer::Down,
            Some(Grab::Edge(a, b)) if a == b => Pointer::Slant,
            Some(Grab::Edge(..)) => Pointer::Rise,
            Some(Grab::New) => Pointer::Cross,
            None => Pointer::Arrow,
        }
    }

    pub fn down(&mut self, x: f32, y: f32) {
        let Some(head) = self.head() else { return };
        self.hold = self.grab(x, y).map(|grab| (grab, (x, y), Crop::as_frame(self.part(&head))));
    }

    pub fn drag(&mut self, x: f32, y: f32) {
        let (Some((grab, at, from)), Some(p), Some(head)) = (self.hold, self.place, self.head()) else { return };
        let dots = |x: f32, y: f32| (x * head.wide as f32 / p.w, y * head.high as f32 / p.h);
        if grab == Grab::New && (x - at.0).abs().max((y - at.1).abs()) < 5.0 {
            self.frame = Some(from); // a hand that shakes a little makes no new frame
            return;
        }
        self.frame = Some(pulled(from, grab, dots(at.0 - p.x, at.1 - p.y), dots(x - at.0, y - at.1), self.ratio(&head), (head.wide as f32, head.high as f32)));
    }

    pub fn up(&mut self) {
        if let Some(head) = self.head().filter(|_| self.hold.is_some()) {
            self.frame = Some(Crop::as_frame(self.part(&head)));
        }
        self.hold = None;
    }

    /// Another shape. None turns the one it has.
    fn choose(&mut self, shape: Option<usize>) {
        let Some(head) = self.head() else { return };
        let now = Crop::as_frame(self.part(&head));
        let (turned, shape) = (!self.upright, shape.unwrap_or(self.shape));
        self.upright = match shape {
            _ if shape == self.shape => turned,
            0..=2 => false,
            _ => now[3] > now[2],
        };
        self.shape = shape;
        self.frame = Some(match self.ratio(&head) {
            Some(k) => shaped(now, k, (head.wide as f32, head.high as f32)),
            None => now,
        });
        self.frame = Some(Crop::as_frame(self.part(&head)));
    }

    /// The arrows move it, and with Shift they make it bigger or smaller.
    fn step(&mut self, x: f32, y: f32, held: Held) {
        let Some(head) = self.head() else { return };
        let (across, down) = head.steps();
        let far = if held.ctrl { 10.0 } else { 1.0 };
        let by = (x * across as f32 * far, y * down as f32 * far);
        let grab = if held.shift { Grab::Edge((x != 0.0) as i8, (y != 0.0) as i8) } else { Grab::All };
        let from = Crop::as_frame(self.part(&head));
        self.hold = Some((grab, (0.0, 0.0), from));
        self.frame = Some(pulled(from, grab, (0.0, 0.0), by, self.ratio(&head), (head.wide as f32, head.high as f32)));
        self.up();
    }
}

pub fn draw(s: &mut Scene, crop: &mut Crop, pane: &Pane, area: Rect, pictures: &Pictures) {
    s.spot(area, Act::Frame);
    s.pen = s.c.ink;
    let (head, bin) = crop.head.lock().unwrap().unwrap_or((None, false));
    let mut buttons = vec![("Save as a new photo".to_string(), Act::Do(Do::CropSave(false)), false)];
    if bin {
        buttons.push(("Save over it".into(), Act::Do(Do::CropSave(true)), false));
    }
    buttons.push(("Cancel".into(), Act::Do(Do::CropEnd), false));
    let all: f32 = buttons.iter().map(|b| s.width(&b.0) + 20.0).sum::<f32>() - 20.0;
    let (x, right, mut y) = (area.x + EDGE, area.right() - EDGE, area.y + 10.0);
    let beside = right - x - all >= 260.0;
    let room = if beside { right - all - 24.0 - x } else { right - x };
    let title = format!("Crop {}", pane.card.title);
    let used = about::name(s, &wide(&title), crate::big::TITLE, rect(x, y, room, TALL));
    s.hear_words(rect(x, y, used, TALL), &title);
    if !beside {
        y += TALL;
    }
    let from = if beside { right - all } else { x };
    y = s.flow(&buttons, (from, y), (from, y), right + 1.0).1 + TALL;

    // The shapes, and how big it gets.
    let part = head.map(|h| crop.part(&h));
    let size = part.map_or(String::new(), |c| format!("{} by {} dots", say::count(c.wide as usize), say::count(c.high as usize)));
    let words = s.p.words(&wide(&size), NAMED, None);
    let mut shapes: Vec<(String, Act, bool)> = SHAPES.iter().enumerate().map(|(n, &(name, a, b))| {
        let on = n == crop.shape;
        (if on && crop.upright && n > 2 { format!("{b}:{a}") } else { name.into() }, Act::Do(Do::CropAs(n)), on)
    }).collect();
    if !matches!(crop.shape, 0 | 2) {
        shapes.push(("Turn the frame".into(), Act::Do(Do::CropTurn), false));
    }
    let end = s.flow(&shapes, (x, y), (x, y), right);
    // Beside the shapes if there is room for it, or else below them.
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
    let say = "What stays is exactly as it was, so the photo does not get worse.";
    let note = s.p.words(&wide(say), SMALL, Some((right - x, 1)));
    let low = area.bottom() - 20.0 - note.h;
    let r = rect(x, y, right - x, low - 8.0 - y);
    if r.h < 60.0 || r.w < 60.0 {
        crop.place = None;
        return;
    }
    s.p.write(&note, x, low + 6.0, s.c.soft);
    s.hear_words(rect(x, low + 6.0, note.w, note.h), say);
    let Some(want) = pane.card.photo.and_then(|id| s.photo(id, r.w)) else { return };
    crop.place = about::photo(s, r, want, pictures);
    let (Some(photo), Some(f)) = (crop.place, head.and_then(|h| crop.on_screen(&h))) else { return };

    const DARK: u32 = 0x000000;
    const LIGHT: u32 = 0xFFFFFF;
    for out in [rect(photo.x, photo.y, photo.w, f.y - photo.y), rect(photo.x, f.bottom(), photo.w, photo.bottom() - f.bottom()), rect(photo.x, f.y, f.x - photo.x, f.h), rect(f.right(), f.y, photo.right() - f.right(), f.h)] {
        if out.w > 0.0 && out.h > 0.0 {
            s.p.veil(out, DARK, 0.62);
        }
    }
    if crop.hold.is_some() {
        // Thirds help to put things where they look good.
        for n in [1.0, 2.0] {
            for line in [rect(f.x + f.w * n / 3.0, f.y, 1.0, f.h), rect(f.x, f.y + f.h * n / 3.0, f.w, 1.0)] {
                s.p.veil(line, LIGHT, 0.75);
            }
        }
    }
    s.p.frame(rect(f.x - 1.0, f.y - 1.0, f.w + 2.0, f.h + 2.0), 3.0, DARK);
    s.p.frame(f, 1.5, LIGHT);
    // Thick where it can be pulled: at the corners, and in the middle of each side.
    const LONG: f32 = 24.0;
    const THICK: f32 = 5.0;
    let (long_x, long_y) = (LONG.min(f.w / 3.0), LONG.min(f.h / 3.0));
    let mut bars: Vec<Rect> = Vec::new();
    for (at, to_x) in [(f.x - THICK / 2.0, 0.0), (f.right() - THICK / 2.0, 1.0)] {
        bars.push(rect(at, f.y - THICK / 2.0, THICK, long_y));
        bars.push(rect(at, f.bottom() + THICK / 2.0 - long_y, THICK, long_y));
        bars.push(rect(at, f.y + (f.h - long_y) / 2.0, THICK, long_y));
        let left = f.x - THICK / 2.0 + to_x * (f.w + THICK - long_x);
        bars.push(rect(left, f.y - THICK / 2.0, long_x, THICK));
        bars.push(rect(left, f.bottom() - THICK / 2.0, long_x, THICK));
    }
    for at in [f.y - THICK / 2.0, f.bottom() - THICK / 2.0] {
        bars.push(rect(f.x + (f.w - long_x) / 2.0, at, long_x, THICK));
    }
    for b in &bars {
        s.p.fill(rect(b.x - 1.0, b.y - 1.0, b.w + 2.0, b.h + 2.0), DARK);
    }
    for b in bars {
        s.p.fill(b, LIGHT);
    }
}

impl Files {
    /// The photo in the hand fills the window, with a frame over it.
    pub fn open_crop(&mut self, path: Path) {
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
        self.crop = Some(Crop::start(path, 0, self.big.is_some(), self.window.bell()));
        (self.big, self.details) = (Some(0.0), false);
        self.window.redraw();
    }

    pub fn end_crop(&mut self) {
        if let Some(crop) = self.crop.take() {
            self.big = self.big.filter(|_| crop.was_big);
            self.window.redraw();
        }
    }

    pub fn shape_crop(&mut self, shape: Option<usize>) {
        if let Some(crop) = &mut self.crop {
            crop.choose(shape);
        }
    }

    /// The job, unless the frame still goes around the whole photo.
    pub fn save_crop(&mut self, over: bool) -> Option<Job> {
        let crop = self.crop.as_ref()?;
        let head = crop.head()?;
        let part = crop.part(&head);
        if (part.wide, part.high) == (head.wide, head.high) {
            self.tell("The frame is still around the whole photo. Pull at one of its edges first.");
            return None;
        }
        let what = crop.path.clone();
        self.end_crop();
        Some(Job::Cut { what, part, over })
    }

    /// What was read of the file is here.
    pub fn crop_heard(&mut self) {
        if self.crop.as_ref().is_some_and(Crop::is_hopeless) {
            self.end_crop();
            self.tell("This photo cannot be cropped without making it worse, so it stays as it is.");
        }
    }

    /// The keys while a photo is being cut. False if this key does what it always does.
    pub fn crop_key(&mut self, k: u16, held: Held) -> bool {
        let Some(crop) = &mut self.crop else { return false };
        let ours = matches!(self.focus, Act::Do(Do::CropSave(_) | Do::CropAs(_) | Do::CropTurn | Do::CropEnd));
        match k {
            key::ESCAPE | key::BACKSPACE => self.end_crop(),
            key::ENTER if ours => self.act(self.focus, Held::default()),
            key::ENTER => self.do_it(Do::CropSave(false)),
            key::LEFT if !held.alt => crop.step(-1.0, 0.0, held),
            key::RIGHT if !held.alt => crop.step(1.0, 0.0, held),
            key::UP if !held.alt => crop.step(0.0, -1.0, held),
            key::DOWN if !held.alt => crop.step(0.0, 1.0, held),
            0x41 if held.ctrl => crop.frame = None, // A, for all of it
            key::TAB | key::F11 => return false,
            // Another tab or window, or the end of this one.
            0x54 | 0x57 | 0x4E if held.ctrl => return false,
            _ if held.alt => return false,
            // Nothing else, so that no key reaches a file that cannot be seen right now.
            _ => {}
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: (f32, f32) = (400.0, 300.0);
    const FROM: Frame = [100.0, 100.0, 200.0, 100.0];

    fn pull(grab: Grab, by: (f32, f32), ratio: Option<f32>) -> Frame {
        pulled(FROM, grab, (50.0, 60.0), by, ratio, ALL)
    }

    #[test]
    fn pulling_at_the_frame() {
        assert_eq!(pull(Grab::All, (50.0, -30.0), None), [150.0, 70.0, 200.0, 100.0]);
        assert_eq!(pull(Grab::All, (999.0, -999.0), None), [200.0, 0.0, 200.0, 100.0]);
        assert_eq!(pull(Grab::Edge(-1, 0), (-30.0, 77.0), None), [70.0, 100.0, 230.0, 100.0]);
        assert_eq!(pull(Grab::Edge(1, 1), (999.0, 20.0), None), [100.0, 100.0, 300.0, 120.0]);
        // Never through the other side.
        assert_eq!(pull(Grab::Edge(-1, 0), (999.0, 0.0), None), [284.0, 100.0, 16.0, 100.0]);
        assert_eq!(pull(Grab::New, (-20.0, 30.0), None), [30.0, 60.0, 20.0, 30.0]);
    }

    #[test]
    fn keeping_the_shape() {
        assert_eq!(pull(Grab::Edge(1, 1), (20.0, 0.0), Some(2.0)), [100.0, 100.0, 220.0, 110.0]);
        // The other side goes along, to both ends the same.
        assert_eq!(pull(Grab::Edge(1, 0), (20.0, 0.0), Some(2.0)), [100.0, 95.0, 220.0, 110.0]);
        assert_eq!(pull(Grab::Edge(0, -1), (0.0, -10.0), Some(2.0)), [90.0, 90.0, 220.0, 110.0]);
        assert_eq!(pull(Grab::New, (100.0, 10.0), Some(1.0)), [50.0, 60.0, 100.0, 100.0]);
        // It stays inside and keeps its shape, wherever it is pulled.
        for grab in [Grab::New, Grab::Edge(-1, -1), Grab::Edge(1, 0), Grab::Edge(0, 1), Grab::Edge(1, -1), Grab::Edge(-1, 1), Grab::Edge(-1, 0), Grab::Edge(0, -1)] {
            for k in [1.0, 0.75, 1.777, 0.5625] {
                for by in [(999.0, 999.0), (-999.0, 999.0), (999.0, -999.0), (-999.0, -999.0), (0.0, 0.0), (33.0, -71.0)] {
                    let [x, y, w, h] = pull(grab, by, Some(k));
                    assert!(x >= -0.01 && y >= -0.01 && x + w <= ALL.0 + 0.01 && y + h <= ALL.1 + 0.01 && w > 0.0 && (w / h - k).abs() < 0.01, "{grab:?} {k} {by:?}: {:?}", [x, y, w, h]);
                }
            }
        }
        let [x, y, w, h] = shaped([0.0, 0.0, 400.0, 300.0], 1.0, ALL);
        assert_eq!([x, y, w, h], [50.0, 0.0, 300.0, 300.0]);
    }
}
