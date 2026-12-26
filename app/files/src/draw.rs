//! Draws the window: the bar at the top, what is said at the bottom, the menu, and what is dragged.
//! The big dial and everything on it is in `dial.rs`.
//!
//! One colour is only for what is in your hand (blue in the light look). Words, icons and marks are ink, and photos are themselves.

use crate::Look;
use crate::dial::{Lay, draw_pane};
use crate::elsewhere::From;
use crate::field::Field;
use crate::hands::{Do, Flight, Hands, Menu, Strip};
use crate::kinds::{self, Icon, Kind};
use crate::page::{self, Page, Place, Row};
use crate::{Act, Files};
use speed_base::index::{CLOSED, FOLDER, Index, LINK, ONLINE};
use speed_base::names;
use speed_base::windows::{Local, local, now};
use speed_window::{Colour, Contrast, Font, Paint, Rect, Role, Thing, Want, Words, rect, wide};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;
use std::time::Instant;

const KEY: &str = "M84 32L428 32A52 52 0 0 1 480 84L480 428A52 52 0 0 1 428 480L180 480A52 52 0 0 1 128 428L128 288A32 32 0 0 0 96 256L84 256A52 52 0 0 1 32 204L32 84A52 52 0 0 1 84 32Z";
const KEY_ARROW: &str = "M352 128L416 128L416 352L256 352L256 408L168 320L256 232L256 288L352 288Z";
const CROSS: &str = "M4.85 3.15L10 8.3L15.15 3.15L16.85 4.85L11.7 10L16.85 15.15L15.15 16.85L10 11.7L4.85 16.85L3.15 15.15L8.3 10L3.15 4.85z";

pub const EDGE: f32 = 24.0;
/// How tall a line of buttons is.
pub const TALL: f32 = 44.0;
/// After this many milliseconds the typing mark stops blinking, so a window at rest does nothing at all.
const CALM: u128 = 530 * 10;
/// How long the line of something new stays, in seconds.
pub const NEW: f32 = 2.2;

pub const PLAIN: Font = Font { size: 17.0, spacing: 0.0, line: 1.3 };
pub const SMALL: Font = Font { size: 15.0, spacing: 0.0, line: 1.3 };

/// Buttons that stand up: a round face of one solid colour, the words on it, and its side in another solid colour.
#[derive(Clone, Copy)]
pub struct Keys {
    face: Colour,
    word: Colour,
    side: Colour,
    /// The same with the mouse on it, or while it is on.
    on: Colour,
    on_word: Colour,
    on_side: Colour,
}

#[derive(Clone, Copy)]
pub struct Colours {
    pub ground: Colour,
    pub ink: Colour,
    pub dial: Colour,
    /// The words and signs on the dial, and what lies behind marked words.
    pub word: Colour,
    pub mark: Colour,
    /// What is in your hand, and the words on it.
    pub hand: Colour,
    pub on: Colour,
    /// Only one look has buttons that stand up. In all others they are plain words.
    pub keys: Option<Keys>,
    /// A contrast theme has too few colours to show the dial by its colour, so it gets an edge.
    pub edges: bool,
}

const LIGHT: Colours = Colours { ground: 0xFFFFFF, ink: 0x0E1B33, dial: 0xF2B69A, word: 0x0E1B33, mark: 0xF2B69A, hand: 0x1E3FE0, on: 0xFFFFFF, keys: None, edges: false };
/// Red and white. The dial is so strong that the words on it are white, and only there.
const RED: Colours = Colours { ground: 0xFFFFFF, ink: 0x000000, dial: 0xE0001B, word: 0xFFFFFF, mark: 0xFFC9C4, hand: 0x000000, on: 0xFFFFFF, keys: None, edges: false };
/// For the dark, also when Windows is dark: nothing but black, the same red, white words and a white hand.
const RED_BLACK: Colours = Colours { ground: 0x000000, ink: 0xFFFFFF, dial: 0xE0001B, word: 0xFFFFFF, mark: 0xE0001B, hand: 0xFFFFFF, on: 0x000000, keys: None, edges: false };
/// And with buttons that stand up.
const RED_BLACK_3D: Colours = Colours { keys: Some(Keys { face: 0xFFFFFF, word: 0x000000, side: 0xE0001B, on: 0xE0001B, on_word: 0xFFFFFF, on_side: 0xFFFFFF }), ..RED_BLACK };

impl Colours {
    /// The colours the person chose for everything on their PC, and nothing else.
    fn of(theme: Contrast) -> Colours {
        let Contrast { ground, ink, chosen, chosen_ink } = theme;
        Colours { ground, ink, dial: ground, word: ink, mark: ground, hand: chosen, on: chosen_ink, keys: None, edges: true }
    }

    /// The same, for what stands on the dial.
    pub fn on_dial(self) -> Colours {
        Colours { ground: self.dial, ink: self.word, mark: self.dial, ..self }
    }
}

/// A number for a thing on the screen that stays the same while other things come and go.
pub fn number(of: impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    of.hash(&mut hasher);
    hasher.finish().max(1)
}

pub fn plain(text: &[u16]) -> String {
    String::from_utf16_lossy(text)
}

/// `part` of the first colour over the second.
pub fn mix(over: Colour, under: Colour, part: f32) -> Colour {
    let one = |shift: u32| {
        let (a, b) = (((over >> shift) & 255) as f32, ((under >> shift) & 255) as f32);
        ((a * part + b * (1.0 - part)).round() as u32) << shift
    };
    one(16) | one(8) | one(0)
}

/// Fast at first, then it settles.
pub fn ease(since: Instant, takes: f32, motion: bool) -> f32 {
    if !motion {
        return 1.0;
    }
    let t = (since.elapsed().as_secs_f32() / takes).min(1.0);
    1.0 - (1.0 - t).powi(3)
}

/// Everything one frame needs while it is drawn.
pub struct Scene<'a, 'p> {
    pub p: &'a mut Paint<'p>,
    pub c: Colours,
    /// Here buttons are plain words in every look.
    pub flat: bool,
    /// So wide is a key at least.
    pub least: f32,
    /// What words and lines are drawn with right now.
    pub pen: Colour,
    /// The list that the rows of this side are from.
    pub index: &'a Index,
    /// What is in it are files that small pictures can be made of.
    pub photos: bool,
    pub today: Local,
    spots: Vec<(Rect, Act)>,
    /// The same for people who hear the screen, and the words between.
    heard: Vec<(Option<Act>, Thing)>,
    /// What everything heard from here on is in, or 0.
    pub inside: u64,
    /// What the mouse is on, and what the keys are on if it should be shown.
    pub over: Option<Act>,
    pub focus: Option<Act>,
    /// Where the keys go, shown or not.
    pub keys: Act,
    pub motion: bool,
    caret: bool,
    pub wants: Vec<Want>,
    pub more: bool,
    pub hands: &'a mut Hands,
    /// What the mouse holds down, and what the dragged things would land on.
    pressed: Option<Act>,
    pub target: Option<Act>,
    /// Presses only count inside this.
    pub room: Rect,
}

impl Scene<'_, '_> {
    pub fn spot(&mut self, r: Rect, act: Act) {
        let r = r.within(self.room);
        if r.w > 0.0 && r.h > 0.0 {
            self.spots.push((r, act));
        }
    }

    /// Puts something in the list of what there is to hear.
    pub fn hear(&mut self, r: Rect, act: Option<Act>, mut id: u64, thing: Thing) -> u64 {
        let place = r.within(self.room);
        // Two things may be called the same.
        while self.heard.iter().any(|h| h.1.id == id) {
            id = id.wrapping_add(1).max(1);
        }
        if place.w > 0.0 && place.h > 0.0 {
            self.heard.push((act, Thing { id, inside: self.inside, place, ..thing }));
        }
        id
    }


    /// Something that can be pressed.
    pub fn hear_button(&mut self, r: Rect, act: Act, name: String, on: bool) {
        let (role, on, name) = match act {
            Act::Sort(..) | Act::Tiles(..) | Act::Do(Do::Hidden(_)) | Act::For(_, Do::Kind(_) | Do::Time(_) | Do::Inside(_)) => (Role::Choice, Some(on), name),
            Act::Tab(_) => (Role::Tab, Some(on), name),
            _ if on => (Role::Button, None, format!("{name}, on")),
            _ => (Role::Button, None, name),
        };
        self.hear(r, Some(act), number((act, &name)), Thing { role, name, on, ..Thing::default() });
    }

    pub fn hear_words(&mut self, r: Rect, name: &str) {
        self.hear(r, None, number(name), Thing { name: name.into(), ..Thing::default() });
    }

    pub fn underline(&mut self, x: f32, baseline: f32, w: f32, thick: f32) {
        self.p.line(x, baseline + 5.0 + thick, w, thick, self.pen);
    }

    /// Words that can be pressed, in the middle of a row of height `h`. Gives how wide they are.
    #[expect(clippy::too_many_arguments)]
    pub fn button(&mut self, x: f32, y: f32, h: f32, text: &[u16], act: Act, on: bool, most: f32) -> f32 {
        if let Some(keys) = self.c.keys.filter(|_| !self.flat) {
            return self.key(keys, x, y, h, text, act, on, most);
        }
        let words = self.p.words(text, PLAIN, Some((most, 1)));
        // It gives a little under the finger.
        let down = if self.pressed == Some(act) && self.over == Some(act) { 1.5 } else { 0.0 };
        let top = y + (h - words.h) / 2.0 + down;
        self.p.write(&words, x, top, self.pen);
        if on || self.over == Some(act) {
            self.underline(x, top + words.baseline, words.w, if on { 3.0 } else { 2.0 });
        }
        let wide = words.w.max(44.0);
        let r = rect(x - (wide - words.w) / 2.0, y, wide, h);
        if self.focus == Some(act) {
            self.p.frame(rect(x - 7.0, y + 4.0, words.w + 14.0, h - 8.0), 3.0, self.pen);
        }
        self.spot(r, act);
        self.hear_button(r, act, plain(text), on);
        words.w
    }

    /// The same as a key with a thickness. It goes down under the finger, and stays down while it is on.
    #[expect(clippy::too_many_arguments)]
    fn key(&mut self, keys: Keys, x: f32, y: f32, h: f32, text: &[u16], act: Act, on: bool, most: f32) -> f32 {
        let words = self.p.words(text, PLAIN, Some((most - self.air(), 1)));
        let r = rect(x, y + (h - 38.0) / 2.0, (words.w + self.air()).max(self.least), 38.0);
        let over = self.over == Some(act);
        let (colour, pen) = if on || over { (keys.on, keys.on_word) } else { (keys.face, keys.word) };
        let face = self.block(r, colour, on || (over && self.pressed == Some(act)));
        let left = (r.w - words.w) / 2.0;
        let at = (x + left, face.y + (face.h - words.h) / 2.0);
        self.p.write(&words, at.0, at.1, pen);
        if on {
            self.p.line(at.0, at.1 + words.baseline + 6.0, words.w, 2.0, pen);
        }
        if self.focus == Some(act) {
            self.show_focus(rect(face.x + 2.0, face.y + 2.0, face.w - 4.0, face.h - 4.0), pen);
        }
        let spot = rect(r.x, y, r.w, h);
        self.spot(spot, act);
        self.hear_button(spot, act, plain(text), on);
        r.w
    }

    /// A round piece that stands up, all inside `r`. Pressed, its side is gone. Gives its face.
    pub fn block(&mut self, r: Rect, c: Colour, down: bool) -> Rect {
        const THICK: f32 = 4.0;
        let face = rect(r.x, r.y + if down { THICK } else { 0.0 }, r.w, r.h - THICK);
        if let Some(keys) = self.c.keys.filter(|_| !down) {
            self.p.round(rect(face.x, face.y + THICK, face.w, face.h), face.h, if c == keys.on { keys.on_side } else { keys.side });
        }
        self.p.round(face, face.h, c);
        face
    }

    /// Shows that the keys are on something.
    pub fn show_focus(&mut self, r: Rect, ink: Colour) {
        if self.stands() {
            self.p.ring(r, r.h, 3.0, ink);
        } else {
            self.p.frame(r, 3.0, ink);
        }
    }

    /// Buttons stand up.
    pub fn stands(&self) -> bool {
        self.c.keys.is_some()
    }

    pub fn is_pressed(&self, act: Act) -> bool {
        self.pressed == Some(act) && self.over == Some(act)
    }

    /// What a key is wider than its words, and what is between two buttons.
    pub fn air(&self) -> f32 {
        // A round key has more room around its words, except where all are equally wide.
        if !self.stands() || self.flat { 0.0 } else if self.least == 0.0 { 28.0 } else { 16.0 }
    }

    pub fn gap(&self) -> f32 {
        if self.stands() { 8.0 } else { 20.0 }
    }

    /// Buttons next to each other, on as many lines as they need. Gives where the next one would be.
    pub fn flow(&mut self, buttons: &[(String, Act, bool)], from: (f32, f32), at: (f32, f32), right: f32) -> (f32, f32) {
        let (mut x, mut y) = at;
        for (text, act, on) in buttons {
            let text = wide(text);
            let most = right - from.0;
            let w = self.p.words(&text, PLAIN, Some((most - self.air(), 1))).w + self.air();
            if x > from.0 && x + w > right {
                (x, y) = (from.0, y + TALL);
            }
            x += self.button(x, y, TALL, &text, *act, *on, most).max(24.0) + self.gap();
        }
        (x, y)
    }

    /// A colour behind some of these words, or a line under them.
    pub fn marked(&mut self, words: &Words, part: Range<usize>, x: f32, y: f32, colour: Colour, under: bool) {
        let (mut from, end) = (part.start, part.end);
        // One piece for every line they are on.
        while from < end {
            let (left, top, tall) = words.caret(from);
            let to = (from + 1..=end).take_while(|&n| words.caret(n).1 == top).last().unwrap_or(from + 1);
            let (right, same, _) = words.caret(to);
            let wide = if same == top { right - left } else { words.w - left };
            // As tall as the mark for typing, so it covers nothing above or below.
            let (off, h) = if under { (tall * 0.92, 2.0) } else { (tall * 0.08, tall * 0.84) };
            self.p.fill(rect(x + left, y + top + off, wide, h), colour);
            from = to.max(from + 1);
        }
    }

    /// The marked part of words being typed, the words, and the mark where the next letter goes.
    #[expect(clippy::too_many_arguments)]
    pub fn typing(&mut self, words: &Words, field: &Field, x: f32, y: f32, size: f32, ground: Colour, marks: bool, least: f32) {
        let marked = field.marked();
        if marks && !marked.is_empty() {
            self.marked(words, marked, x, y, mix(self.pen, ground, 0.25), false);
        }
        self.p.write(words, x, y, self.pen);
        if marks && self.caret {
            let at = field.caret();
            let (left, top, tall) = words.caret(at);
            // The letters are set tight, so the mark needs a little air behind the one before it.
            let left = left + if at == 0 { 0.0 } else { size * 0.04 };
            let wide = if size > 26.0 { 3.0 } else { 2.0 };
            self.p.fill(rect((x + left - wide / 2.0).max(least), y + top + tall * 0.08, wide, tall * 0.84), self.pen);
        }
    }

    /// The sign that something is picked. It is drawn as a hand would: down first, then up.
    pub fn check(&mut self, x: f32, y: f32, tick: f32, ink: Colour) {
        let (a, b, c) = ([x - 7.0, y + 0.6], [x - 2.2, y + 5.4], [x + 7.0, y - 5.0]);
        let along = |from: [f32; 2], to: [f32; 2], t: f32| [from[0] + (to[0] - from[0]) * t, from[1] + (to[1] - from[1]) * t];
        self.p.stroke(a, along(a, b, (tick / 0.35).min(1.0)), 2.8, ink);
        if tick > 0.35 {
            self.p.stroke(along(b, a, 0.2), along(b, c, (tick - 0.35) / 0.65), 2.8, ink);
        }
    }

    pub fn width(&self, text: &str) -> f32 {
        self.p.words(&wide(text), PLAIN, None).w + self.air()
    }

    /// An icon that stands on `bottom`, in one colour, with its details cut out.
    pub fn icon(&mut self, icon: Icon, x: f32, bottom: f32, art: f32, ink: Colour, ground: Colour) {
        let to = rect(x, bottom - art, art * icon.view.w / icon.view.h, art);
        self.p.shape(icon.shape, icon.view, to, true, ink);
        for (part, colour) in [(icon.cut, ground), (icon.over, ink)] {
            if !part.is_empty() {
                self.p.shape(part, icon.view, to, !part.contains('a'), colour);
            }
        }
    }

    pub fn icon_of(&self, page: &Page, row: Row) -> Icon {
        if let Some(extra) = row.extra {
            return page.extras[extra].icon;
        }
        let e = self.index.get(row.id);
        if let Some(drive) = row.drive {
            return kinds::drive(page.drives[drive].can_leave);
        }
        if e.is(FOLDER) {
            return kinds::folder(row.known, e.is(LINK), e.is(CLOSED));
        }
        kinds::file(kinds::kind(&names::text(self.index.name(row.id))))
    }

    /// What a photo, a video or a PDF needs to be shown. What is only kept online is left there.
    pub fn photo(&self, id: speed_base::index::Id, size: f32) -> Option<Want> {
        let e = self.index.get(id);
        let is = self.photos && !e.is(FOLDER | ONLINE) && e.size > 0 && matches!(kinds::kind(&names::text(self.index.name(id))), Kind::Photo | Kind::Video | Kind::Pdf);
        is.then(|| Want { path: page::path(self.index, id), time: e.time, size: if size * self.p.scale() <= 96.0 { 96 } else if size * self.p.scale() <= 256.0 { 256 } else if size * self.p.scale() <= 1100.0 { 1024 } else { 2048 } })
    }
}

impl Files {
    /// Draws everything. True if something is still moving.
    pub fn paint(&mut self, p: &mut Paint) -> bool {
        let step = self.last_frame.elapsed().as_secs_f32().min(0.05);
        self.last_frame = Instant::now();
        let pulling = self.drag_on(step) | self.stick_on();
        let shelf = self.shelf.clone();
        // Held to the end, so everything on the page belongs together.
        let index = shelf.index.read().unwrap();
        let (w, h) = (p.width(), p.height());

        let settle = std::mem::take(&mut self.hands.settle) && self.motion;
        let mut tabs = std::mem::take(&mut self.tabs);
        for pane in &mut tabs[self.tab].panes {
            if self.stale || pane.page.age != shelf.age() {
                pane.refresh(&shelf, &index, &self.view, settle);
                self.drawn_wrong = false;
            }
        }
        if self.unsure {
            // Tabs from last time that nobody opened yet. They get their real names, and the folders that are left.
            self.unsure = shelf.is_counting() || shelf.is_checking();
            for (_, tab) in tabs.iter_mut().enumerate().filter(|t| t.0 != self.tab) {
                tab.panes.iter_mut().for_each(|p| p.page.title = page::title(&shelf, &index, &mut p.place));
            }
        }
        self.tabs = tabs;
        if std::mem::take(&mut self.stale) {
            self.keep_tabs(false);
        }
        self.grant(&index);
        if self.hands.naming.as_ref().is_some_and(|n| !self.tabs[self.tab].panes.iter().any(|p| p.page.index(&index).lookup(&n.path).is_some())) {
            self.hands.naming = None;
        }
        if self.hands.fresh_since.is_some_and(|t| t.elapsed().as_secs_f32() > NEW) {
            self.hands.fresh.clear();
            self.hands.fresh_since = None;
        }
        if self.hands.ticked.as_ref().is_some_and(|t| t.1.elapsed().as_secs_f32() > 0.5) {
            self.hands.ticked = None;
        }
        let (says, ghost) = (self.strip_says(), self.ghost());
        self.prepare(&index);
        let mut tabs = std::mem::take(&mut self.tabs);
        let mut hands = std::mem::take(&mut self.hands);
        // Rows may have gone from under the keys.
        if let Act::Row(pane, row) = self.focus
            && tabs[self.tab].panes.get(pane).is_none_or(|p| row >= p.page.rows.len())
        {
            self.focus = Act::Field(tabs[self.tab].active);
        }

        let owns: Vec<_> = tabs[self.tab].panes.iter().map(|p| p.page.own.clone()).collect();
        let c = self.contrast.map_or(match self.look {
            Look::Red => RED,
            Look::RedBlack => RED_BLACK,
            Look::RedBlack3d => RED_BLACK_3D,
            Look::Windows if self.dark => RED_BLACK,
            _ => LIGHT,
        }, Colours::of);
        let caret_time = self.caret_since.elapsed().as_millis();
        let mut s = Scene {
            c,
            flat: false,
            least: 0.0,
            pen: c.ink,
            index: &index,
            photos: true,
            today: local(now()),
            spots: Vec::new(),
            heard: Vec::new(),
            inside: 0,
            over: self.over,
            focus: (self.by_keys && self.active).then_some(self.focus),
            keys: self.focus,
            motion: self.motion,
            caret: self.active && (caret_time >= CALM || (caret_time / 530).is_multiple_of(2)),
            wants: Vec::new(),
            more: pulling || hands.fresh_since.is_some() || hands.ticked.is_some(),
            pressed: self.pressed,
            target: hands.drag.as_ref().and_then(|d| d.to.as_ref()).map(|t| t.1),
            hands: &mut hands,
            room: rect(0.0, 0.0, w, h),
            p,
        };
        s.p.fill(rect(0.0, 0.0, w, h), c.ground);

        let two = tabs[self.tab].panes.len() == 2;
        let split = two && w >= 680.0;
        let head = head(&mut s, &tabs, self.tab, w, split);
        self.header = head.tall;
        if tabs[self.tab].panes[tabs[self.tab].active].page.rows.is_empty() {
            self.big = None; // nothing is left to look at
        }
        let pane_w = if split { (w - 28.0) / 2.0 } else { w };
        // What is said lies over the dial. Where there is no room for that, the page makes way.
        let wide_enough = Lay::wide(pane_w, h);
        let strip = strip_plan(&mut s, says, w, h, step);
        let view = h - if wide_enough { 0.0 } else { s.hands.strip };

        crate::stick::move_on(&mut s, step);
        let tab = &mut tabs[self.tab];
        let active = tab.active;
        let cover = if wide_enough { s.hands.strip } else { 0.0 };
        for (i, pane) in tab.panes.iter_mut().enumerate() {
            if self.big.is_some() || (two && !split && i != active) {
                pane.dial = pane.dial.filter(|_| self.big.is_none());
                continue;
            }
            let area = rect(if split { i as f32 * (pane_w + 28.0) } else { 0.0 }, 0.0, pane_w, view);
            s.room = area.within(rect(0.0, self.header, w, h));
            (s.index, s.photos) = owns[i].as_ref().map_or((&*index, true), |own| (&own.index, own.from == From::Net));
            s.p.clip(area);
            // Beside the place to type and the buttons, the page can begin at the very top.
            let free = (head.tabs.is_empty() && !two).then(|| (head.field.right(), head.buttons.first().map_or(w, |b| b.0)));
            draw_pane(&mut s, pane, i, area, (self.header, free), cover, step, i != active && split, &self.pictures, &self.glance);
            if s.target == Some(Act::Pane(i)) {
                s.p.frame(s.room, 4.0, s.c.ink);
            }
            s.p.unclip();
            // The dial has more or less room for places than the page thought.
            if pane.short != pane.made_short && !self.drawn_wrong {
                (self.stale, self.drawn_wrong, s.more) = (true, true, true);
            }
            // Glide to where the scrolling is going.
            pane.scroll_to(pane.goal);
            let left = pane.goal - pane.scroll;
            if left.abs() < 0.5 || !self.motion {
                pane.scroll = pane.goal;
            } else {
                pane.scroll += left * (1.0 - (-step.max(0.004) * 22.0).exp());
                s.more = true;
            }
        }
        if self.big.is_some() {
            let area = rect(0.0, 0.0, w, h - s.hands.strip);
            s.room = area.within(rect(0.0, self.header, w, h));
            (s.index, s.photos) = owns[active].as_ref().map_or((&*index, true), |own| (&own.index, own.from == From::Net));
            crate::dial::big::draw(&mut s, &mut tab.panes[active], active, area, self.header, &self.pictures, &self.glance, step);
        }
        // The name of this window, for the taskbar and for switching between windows.
        let title = &tab.panes[active].page.title;
        if *title != self.title {
            self.title = title.clone();
            self.window.set_title(&[&self.title[..], &wide(" - Speed Files")].concat());
        }

        // The bar at the top lies over the dials, but it is the first thing to be heard and to come to with the keys.
        s.room = rect(0.0, 0.0, w, h);
        let before = (s.spots.len(), s.heard.len());
        if c.word == c.ink {
            header(&mut s, &head, &tab.panes[active], active, w);
        } else {
            two_colours(&mut s, &head, tab, active, w);
        }
        s.spots.rotate_left(before.0);
        s.heard.rotate_left(before.1);
        if let Some(strip) = strip {
            draw_strip(&mut s, strip, h);
        }

        // On top of everything: what is being dragged, and the menu.
        if let Some(words) = ghost {
            plate(&mut s, &words, (self.mouse.0 + 16.0, self.mouse.1 + 14.0), 1.0, w, h);
        }
        if let Some(flight) = s.hands.flight.take() {
            let part = ease(flight.since, 0.24, s.motion);
            if part < 1.0 {
                let Flight { from, to, landed, .. } = flight;
                let at = (from.0 + (to.0 - from.0) * part + 16.0 * (1.0 - part), from.1 + (to.1 - from.1) * part + 14.0 * (1.0 - part));
                plate(&mut s, &flight.words, at, if landed { 1.0 - part } else { 1.0 }, w, h);
                s.more = true;
                s.hands.flight = Some(flight);
            }
        }
        if let Some(menu) = s.hands.menu.take() {
            draw_menu(&mut s, &menu, w, h);
            s.hands.menu = Some(menu);
        }

        let Scene { spots, heard, wants, more, .. } = s;
        self.spots = spots;
        self.tabs = tabs;
        self.pictures.want(wants);
        // A button that is gone cannot hold the keys.
        if matches!(self.focus, Act::Do(_) | Act::For(..) | Act::Sift(..) | Act::Quiet | Act::To(..) | Act::Open(_) | Act::Day(..) | Act::Place(..) | Act::Stick(..) | Act::Look(_) | Act::EndFind | Act::Big(_) | Act::Next(..)) && !self.spots.iter().any(|s| s.1 == self.focus) {
            self.focus = Act::Field(self.at());
        }
        let typing = hands.naming.is_some() || matches!(self.focus, Act::Field(_));
        let blink = (self.active && caret_time < CALM && typing).then(|| 530 - (caret_time % 530) as u32 + 1);
        // A job says how far it is, but only if it takes a while.
        let news = hands.busy.as_ref().map(|b| 401u32.saturating_sub(b.since.elapsed().as_millis() as u32).max(120));
        let tab = hands.drag.is_some().then_some(120);
        self.hands = hands;
        self.keep_heard(heard);
        if !more && let Some(soon) = [blink, news, tab].into_iter().flatten().min() {
            self.window.wake_in(soon);
        }
        more
    }
}

/// The bar at the top, worked out before anything is drawn: the pages have to know how tall it is.
struct Head {
    tall: f32,
    /// Where the buttons, the tabs and the place to type go.
    buttons: Vec<(f32, f32, &'static str, Act, bool)>,
    tabs: Vec<(f32, f32, usize, Vec<u16>)>,
    now: usize,
    field: Rect,
}

const TOP: f32 = 6.0;

fn head(s: &mut Scene, tabs: &[crate::Tab], now: usize, w: f32, split: bool) -> Head {
    let tab = &tabs[now];
    let two = tab.panes.len() == 2;
    let used = tab.panes[tab.active].place == Place::JustUsed;
    let mut texts = vec![("New tab", Act::NewTab, false)];
    if two && !split {
        texts.push(("Other side", Act::Other, false));
    } else if w >= 600.0 {
        texts.push(("Side by side", Act::Sides, two));
    }
    texts.push(("Just used", Act::JustUsed, used));
    // A contrast theme leaves no choice of colours.
    if !s.c.edges {
        texts.push(("Look", Act::Looks, false));
    }
    let widths: Vec<f32> = texts.iter().map(|t| s.width(t.0) + s.gap()).collect();
    let all: f32 = widths.iter().sum();
    let left = EDGE + 26.0 + 16.0;
    let right = w - 6.0 - 44.0 * 3.0;
    // They stand next to the place to type, or else under it.
    let beside = right - all - left >= 170.0;
    let mut line = if beside { 0.0 } else { 1.0 };
    let mut x = if beside { right - all } else { EDGE };
    let mut buttons = Vec::new();
    for ((text, act, on), wide) in texts.into_iter().zip(widths) {
        buttons.push((x, line, text, act, on));
        x += wide;
    }
    let end = if beside { right - all } else { right };
    let field = rect(left, TOP, (end - left - 24.0).clamp(100.0, 260.0), TALL);

    // Tabs show up with the second one. Many of them wrap, so none ever hides.
    let from = if beside { field.right() + 36.0 } else { x + 16.0 };
    let mut x = from;
    let mut spread = Vec::new();
    if tabs.len() > 1 {
        for (i, tab) in tabs.iter().enumerate() {
            let name = tab.panes.iter().map(|p| if p.page.title.is_empty() { wide("New") } else { p.page.title.clone() }).collect::<Vec<_>>().join(&wide(" + ")[..]);
            let wide = s.p.words(&name, PLAIN, Some((196.0 - s.air(), 1))).w + s.air();
            let end = if beside && line == 0.0 { right - all - 16.0 } else { w - EDGE };
            if x + wide + 44.0 > end && x > EDGE {
                line += 1.0;
                x = if line == 1.0 && field.right() + 36.0 + wide + 44.0 < w - EDGE { field.right() + 36.0 } else { EDGE };
            }
            spread.push((x, line, i, name));
            x += wide + 44.0 + 14.0;
        }
    }
    Head { tall: TOP + TALL * (line + 1.0), buttons, tabs: spread, now, field }
}

/// The top of the window where words have another colour on the dial. They change it exactly at its edge.
fn two_colours(s: &mut Scene, head: &Head, tab: &crate::Tab, active: usize, w: f32) {
    let (page, dot) = (s.c, 1.0 / s.p.scale());
    let edge = |x: f32| (x / dot).round() * dot;
    // Every part of the top is drawn once, in its own colours.
    let part = |s: &mut Scene, r: Rect, c: Colours| {
        if r.w > 0.0 && r.h > 0.0 {
            // It is pressed and heard only once.
            let before = (s.spots.len(), s.heard.len());
            (s.c, s.pen) = (c, c.ink);
            s.p.clip(r);
            header(s, head, &tab.panes[active], active, w);
            s.p.unclip();
            s.spots.truncate(before.0);
            s.heard.truncate(before.1);
        }
    };
    let tall = head.tall;
    let mut from = 0.0;
    for (left, dial) in tab.panes.iter().filter_map(|p| p.dial) {
        part(s, rect(from, 0.0, left - from, tall), page);
        // As many lines of dots as have their edge at the same dot go together.
        let (near, far) = (edge(dial.x(0.0)).min(edge(dial.x(tall))), edge(dial.x(0.0)).max(edge(dial.x(tall))));
        part(s, rect(left, 0.0, near - left, tall), page.on_dial());
        let mut top = 0.0;
        while top < tall {
            let x = edge(dial.x(top + dot / 2.0));
            let mut end = top + dot;
            while end < tall && edge(dial.x(end + dot / 2.0)) == x {
                end += dot;
            }
            let end = end.min(tall);
            part(s, rect(near, top, x - near, end - top), page.on_dial());
            part(s, rect(x, top, far - x, end - top), page);
            top = end;
        }
        from = far;
    }
    part(s, rect(from, 0.0, w - from, tall), page);
    // Nothing is drawn any more, but this is what can be pressed and heard.
    s.p.clip(rect(0.0, 0.0, 0.0, 0.0));
    (s.c, s.pen) = (page, page.ink);
    header(s, head, &tab.panes[active], active, w);
    s.p.unclip();
}

/// The top of the window. The dials shine through it.
fn header(s: &mut Scene, head: &Head, pane: &crate::Pane, active: usize, w: f32) {
    let key = rect(EDGE, TOP + (TALL - 26.0) / 2.0, 26.0, 26.0);
    let view = rect(0.0, 0.0, 512.0, 512.0);
    s.p.shape(KEY, view, key, false, s.c.ink);
    s.p.shape(KEY_ARROW, view, key, false, s.c.dial);
    find_field(s, pane, active, head.field);
    if !head.tabs.is_empty() {
        let r = rect(head.field.right(), TOP, w, head.tall - TOP);
        s.inside = s.hear(r, None, number("tabs"), Thing { role: Role::Tabs, name: "Tabs".into(), ..Thing::default() });
    }
    for &(x, line, i, ref name) in &head.tabs {
        let y = TOP + line * TALL;
        let wide = s.button(x, y, TALL, name, Act::Tab(i), i == head.now, 196.0);
        let shut = rect(x + wide, y, 44.0, TALL);
        cross(s, shut, Act::Shut(i), format!("Close tab {}", plain(name)));
    }
    s.inside = 0;
    for &(x, line, text, act, on) in &head.buttons {
        s.button(x, TOP + line * TALL, TALL, &wide(text), act, on, 300.0);
    }
    for (i, act) in [Act::Close, Act::Maximise, Act::Minimise].into_iter().enumerate() {
        let spot = rect(w - 6.0 - 44.0 * (i + 1) as f32, 0.0, 44.0, TOP + TALL);
        let (x, y) = (spot.x + 13.0, TOP + 13.0);
        let ink = if s.over == Some(act) {
            // The one pointed at turns around: the ground becomes the ink.
            s.p.fill(rect(spot.x, TOP + 6.0, 44.0, 32.0), s.c.ink);
            s.c.ground
        } else {
            s.c.ink
        };
        match act {
            Act::Close => s.p.shape(CROSS, rect(0.0, 0.0, 20.0, 20.0), rect(x, y, 18.0, 18.0), false, ink),
            Act::Maximise => s.p.frame(rect(x + 3.0, y + 3.0, 12.0, 12.0), 2.0, ink),
            _ => s.p.line(x + 3.0, y + 10.0, 12.0, 2.0, ink),
        }
        let r = if act == Act::Close { Rect { w: 50.0, ..spot } } else { spot };
        s.spot(r, act);
        s.hear_button(r, act, match act { Act::Close => "Close", Act::Maximise => "Maximise", _ => "Minimise" }.into(), false);
    }
}

/// A small cross that takes something away.
fn cross(s: &mut Scene, r: Rect, act: Act, name: String) {
    let (x, y) = (r.x + 15.0, r.y + (r.h - 14.0) / 2.0);
    if s.over == Some(act) {
        s.underline(r.x + 13.0, y + 12.0, 18.0, 2.0);
    }
    s.p.shape(CROSS, rect(0.0, 0.0, 20.0, 20.0), rect(x, y, 14.0, 14.0), false, s.pen);
    if s.focus == Some(act) {
        s.p.frame(rect(r.x + 6.0, r.y + 6.0, 32.0, 32.0), 3.0, s.pen);
    }
    s.spot(r, act);
    s.hear_button(r, act, name, false);
}

/// Where you type to find anything on the whole PC. Whatever has the keys, typing lands here.
fn find_field(s: &mut Scene, pane: &crate::Pane, active: usize, r: Rect) {
    let act = Act::Field(active);
    let field = pane.field.clone();
    let empty = field.is_empty();
    let own = s.keys == act && s.hands.naming.is_none();
    let words = s.p.words(if empty { &[] } else { field.text() }, PLAIN, None);
    let y = r.y + (r.h - words.h) / 2.0;
    let room = r.w - if empty { 0.0 } else { 44.0 };
    // Long words move along, so the place where you type is always in view.
    let past = (words.caret(field.caret()).0 - (room - 8.0)).max(0.0);
    s.spot(r, act);
    if s.stands() {
        s.p.round(rect(r.x - 14.0, r.y + 4.0, r.w + 14.0, r.h - 8.0), r.h, s.c.on);
    }
    s.p.clip(rect(r.x - 3.0, r.y, room + 3.0, r.h));
    if empty {
        let hint = s.p.words(&wide("Just type to find"), PLAIN, None);
        s.p.write(&hint, r.x + if own { 4.0 } else { 0.0 }, y, s.c.ink);
    }
    s.typing(&words, &field, r.x - past, y, PLAIN.size, s.c.mark, own, r.x - 2.0);
    s.p.unclip();
    if own || !empty || s.over == Some(act) {
        if s.stands() {
            s.p.line(r.x + 2.0, r.bottom() - 9.0, r.w - 22.0, if own { 2.0 } else { 1.0 }, s.c.ink);
        } else {
            s.p.line(r.x, r.bottom() - 4.0, r.w, if own { 3.0 } else { 2.0 }, s.c.ink);
        }
    }
    let name = "Type here to find anything on this PC".to_string();
    s.hear(r, Some(act), number("find"), Thing { role: Role::Field, name, value: plain(field.text()), more: pane.page.about.clone(), ..Thing::default() });
    if !empty {
        cross(s, rect(r.right() - 44.0, r.y, 44.0, r.h), Act::EndFind, "Stop finding".into());
    }
    pane.title.set(Some((words, r.x - past, y)));
}

/// What is said at the bottom, worked out before the pages are drawn.
struct Said {
    says: Strip,
    words: Words,
    /// The buttons, by where they are inside the plate.
    places: Vec<(f32, f32)>,
    w: f32,
    tall: f32,
}

/// The plate slides up and down. How far it is out is kept in `hands.strip`.
fn strip_plan(s: &mut Scene, says: Option<Strip>, w: f32, h: f32, step: f32) -> Option<Said> {
    const SPACE: f32 = 24.0;
    let said = says.map(|says| {
        let widths: Vec<f32> = says.buttons.iter().map(|b| (s.p.words(&wide(&b.0), PLAIN, Some((260.0 - s.air(), 1))).w + s.air()).max(24.0)).collect();
        let all: f32 = widths.iter().map(|w| w + SPACE).sum();
        let most = (w - EDGE * 2.0).min(900.0);
        // Next to the words if there is room, or else under them.
        let one = s.p.words(&wide(&says.words), PLAIN, None).w;
        let beside = one + all <= most;
        let words = s.p.words(&wide(&says.words), PLAIN, Some((if beside { one + 1.0 } else { most }, 0)));
        let (mut x, mut y, mut far) = if beside { (EDGE + one + SPACE, 6.0, EDGE + one) } else { (EDGE, words.h + 14.0, EDGE + words.w) };
        let mut places = Vec::new();
        for wide in widths {
            if !beside && x > EDGE && x + wide > EDGE + most {
                (x, y) = (EDGE, y + TALL);
            }
            places.push((x, y));
            far = far.max(x + wide);
            x += wide + SPACE;
        }
        let tall = if beside { 56.0 } else if places.is_empty() { words.h + 28.0 } else { y + TALL + 6.0 };
        Said { says, words, places, w: (far + EDGE).min(w), tall: tall.min(h) }
    });
    let goal = said.as_ref().map_or(0.0, |p| p.tall);
    let left = goal - s.hands.strip;
    if left.abs() < 0.6 || !s.motion {
        s.hands.strip = goal;
    } else {
        s.hands.strip += left * (1.0 - (-step.max(0.004) * 26.0).exp());
        s.more = true;
    }
    said
}

fn draw_strip(s: &mut Scene, said: Said, h: f32) {
    let top = h - s.hands.strip;
    let plate = rect(0.0, top, said.w, said.tall);
    s.p.fill(plate, s.c.ink);
    // Presses do not go through it.
    s.spot(plate, Act::Said);
    s.hear_words(plate, &said.says.words);
    s.pen = s.c.ground;
    let y = if said.places.first().is_some_and(|p| p.0 == EDGE) { 14.0 } else { (said.tall - said.words.h) / 2.0 };
    s.p.write(&said.words, EDGE, top + y, s.pen);
    let page = s.c;
    // Keys on this plate have its colours.
    (s.c.ground, s.c.ink, s.c.keys) = (page.ink, page.ground, page.keys.map(|k| Keys { face: k.word, word: k.face, on_side: k.word, ..k }));
    for ((text, act), (x, y)) in said.says.buttons.into_iter().zip(said.places) {
        let over = s.over == Some(act);
        let text = wide(&text);
        s.button(x, top + y, TALL, &text, act, over && !s.stands(), 260.0);
        if !over && !s.stands() {
            let one = s.p.words(&text, PLAIN, Some((260.0, 1)));
            s.underline(x, top + y + (TALL - one.h) / 2.0 + one.baseline, one.w, 2.0);
        }
    }
    s.c = page;
    s.pen = s.c.ink;
    if let Some(part) = said.says.part {
        s.p.line(0.0, top + 4.0, said.w * part, 4.0, s.c.dial);
        if s.c.edges {
            s.p.line(0.0, top + 4.0, said.w * part, 4.0, s.c.ground);
        }
    }
}

/// Words on a plate that follow the mouse. Smaller than 1 when they go into their new place.
fn plate(s: &mut Scene, text: &str, at: (f32, f32), part: f32, w: f32, h: f32) {
    let words = s.p.words(&wide(text), PLAIN, Some((290.0, 1)));
    let (pw, ph) = ((words.w + 28.0) * part, (words.h + 20.0) * part);
    let r = rect(at.0.min(w - pw - 4.0).max(0.0), at.1.min(h - ph - 4.0).max(0.0), pw, ph);
    s.p.clip(r);
    s.p.fill(r, s.c.ink);
    s.p.write(&words, r.x + 14.0 * part, r.y + 10.0 * part, s.c.ground);
    s.p.unclip();
}

fn draw_menu(s: &mut Scene, menu: &Menu, w: f32, h: f32) {
    // A long one gets lower lines, so that all of it is there.
    let tall = TALL.min((h - 24.0) / menu.items.len().max(1) as f32).floor();
    let texts: Vec<(Words, Words)> = menu.items.iter().map(|i| (s.p.words(&wide(&i.0), PLAIN, Some((320.0, 1))), s.p.words(&wide(if i.1 == "✓" { "" } else { i.1 }), SMALL, None))).collect();
    let (one, two) = texts.iter().fold((0f32, 0f32), |m, t| (m.0.max(t.0.w), m.1.max(t.1.w)));
    let checks = menu.items.iter().any(|i| i.1 == "✓");
    let (mw, mh) = (one + two + 40.0 + if two > 0.0 || checks { 40.0 } else { 0.0 }, tall * texts.len() as f32 + 12.0);
    let up = menu.at.1 + mh > h - 6.0 && menu.at.1 > h / 2.0;
    let y = if up { menu.at.1 - mh } else { menu.at.1 }.min(h - mh - 6.0).max(6.0);
    let r = rect(menu.at.0.min(w - mw - 6.0).max(6.0), y, mw, mh);
    s.spot(rect(0.0, 0.0, w, h), Act::Menu);
    // It opens from the corner that was pressed, and stands still after a tenth of a second.
    let part = ease(menu.since, 0.13, s.motion);
    s.more |= part < 1.0;
    let shown = rect(r.x, if up { r.bottom() - mh * part } else { r.y }, mw, mh * part);
    let soft = s.stands();
    s.p.clip(shown);
    if soft {
        s.p.round(r, 18.0, s.c.ink);
    } else {
        s.p.fill(r, s.c.ink);
    }
    s.inside = s.hear(r, Some(Act::Menu), number("menu"), Thing { role: Role::Menu, name: "Menu".into(), ..Thing::default() });
    for (i, (text, keys)) in texts.iter().enumerate() {
        let line = rect(r.x + 3.0, r.y + 6.0 + tall * i as f32, mw - 6.0, tall);
        let ink = if menu.on == Some(i) {
            if soft {
                s.p.round(rect(line.x + 3.0, line.y + 1.0, line.w - 6.0, line.h - 2.0), line.h, s.c.ground);
            } else {
                s.p.fill(line, s.c.ground);
            }
            s.c.ink
        } else {
            s.c.ground
        };
        let down = if s.pressed == Some(Act::Item(i)) { 1.5 } else { 0.0 };
        s.p.write(text, r.x + 20.0, line.y + (tall - text.h) / 2.0 + down, ink);
        s.p.write(keys, r.right() - 20.0 - keys.w, line.y + (tall - keys.h) / 2.0 + down, ink);
        let (name, keys, _) = &menu.items[i];
        if *keys == "✓" {
            s.check(r.right() - 28.0, line.y + tall / 2.0, 1.0, ink);
        }
        s.spot(line, Act::Item(i));
        let (name, keys) = if *keys == "✓" { (format!("{name}, on"), "") } else { (name.clone(), *keys) };
        s.hear(line, Some(Act::Item(i)), number(("line", &name)), Thing { role: Role::Line, name, keys: keys.into(), count: Some((i + 1, texts.len())), ..Thing::default() });
    }
    s.inside = 0;
    s.p.unclip();
}

/// A name that was refused shakes its head.
pub fn refused(s: &mut Scene) -> f32 {
    let Some(since) = s.hands.naming.as_ref().and_then(|n| n.refused) else { return 0.0 };
    let t = since.elapsed().as_secs_f32() / 0.32;
    if t >= 1.0 || !s.motion {
        return 0.0;
    }
    s.more = true;
    (t * 20.0).sin() * 5.0 * (1.0 - t)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How well one colour can be read on the other. 4.5 is what small words need.
    fn reads(a: Colour, b: Colour) -> f32 {
        let light = |c: Colour| {
            let one = |shift: u32| {
                let v = ((c >> shift) & 255) as f32 / 255.0;
                if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * one(16) + 0.7152 * one(8) + 0.0722 * one(0) + 0.05
        };
        (light(a) / light(b)).max(light(b) / light(a))
    }

    #[test]
    fn all_words_can_be_read() {
        for (name, c) in [("light", LIGHT), ("red and white", RED), ("red and black", RED_BLACK), ("3D buttons", RED_BLACK_3D)] {
            let mut all = vec![("page", c.ink, c.ground), ("dial", c.word, c.dial), ("hand", c.on, c.hand), ("mark", c.ink, c.mark)];
            if let Some(k) = c.keys {
                all.extend([("button", k.word, k.face), ("button that is on", k.on_word, k.on)]);
            }
            for (what, ink, under) in all {
                assert!(reads(ink, under) >= 4.5, "{name}, {what}: {}", reads(ink, under));
            }
        }
    }
}
