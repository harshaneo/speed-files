//! The reel: the frame for what is in the hand stands still, and the things of the list travel through it, on a drum. It
//! can be turned with the wheel and by hand, and pulled open until it is as big as the page.

use crate::about::{Look, look_inside};
use crate::card::Card;
use crate::draw::Scene;
use crate::glance::Glance;
use crate::read::{FRAME, Reader, edge};
use crate::{Act, Files, Pane};
use speed_window::{Cast, Colour, Drum, Pictures, Rect, Spring, rect};
use std::collections::HashMap;
use std::time::Instant;

/// How thick the frame is.
const THICK: f32 = 11.0;
/// From one thing to the next, when it is turned by hand.
const AIR: f32 = 11.0;
/// The names of the small screens the things are drawn on.
const ASIDE: u32 = 10;
/// What folders and the like shine with.
const PLAIN_LIGHT: Colour = 0x5CC8FF;

/// The mouse holds it.
pub struct Grip {
    x: f32,
    y: f32,
    /// How it stood then.
    turned: f32,
    open: f32,
    /// It turns, or it opens. Nothing yet while the mouse has hardly moved.
    way: Option<Way>,
    /// Where it was last, when, and how fast.
    last: (f32, Instant),
    speed: f32,
}

#[derive(Clone, Copy, PartialEq)]
enum Way {
    Turn,
    Open,
}

#[derive(Default)]
pub struct Reel {
    /// Where it stands. 0 is the first thing in the list, and -1 the place itself, with nothing in the hand.
    pub turned: Spring,
    /// How big it is: 0 at the side, 1 as big as the page.
    pub open: Spring,
    pub grip: Option<Grip>,
    /// The page it is about, and the thing that was in the frame.
    page: u64,
    thing: Option<Vec<u16>>,
    /// What is known of the things beside the one in the hand.
    faces: HashMap<isize, (u64, Card)>,
    /// The mouse looks at it from a side.
    lean: (Spring, Spring),
    /// Where it is on the screen, and where it grows from if there is no room for it at the side.
    pub area: Rect,
    pub from: Option<Rect>,
    frame: Rect,
    /// How far what it holds has scrolled is only kept for the thing in the hand.
    reader: Reader,
    wheel: f32,
}

/// Which thing should be in the frame.
fn goal(pane: &Pane) -> f32 {
    if pane.holds() && !pane.page.rows.is_empty() { pane.held as f32 } else { -1.0 }
}

/// Light that is added to what it falls on, so it never gets muddy.
fn added(light: Colour, under: Colour) -> Colour {
    [16, 8, 0].into_iter().fold(0, |all, shift| {
        let (light, under) = (((light >> shift) & 255) as f32 / 255.0, ((under >> shift) & 255) as f32);
        all | ((255.0 - (255.0 - under) * (1.0 - light * 0.76)).round() as u32) << shift
    })
}

/// The colour a thing shines with.
fn light(s: &Scene, card: &Card, pictures: &Pictures) -> Colour {
    if let Some(want) = card.photo.and_then(|id| s.photo(id, 200.0)) {
        for size in [want.size, 1024, 256, 96] {
            if let Some(Some(picture)) = pictures.get(&speed_window::Want { size, ..want.clone() }) {
                return picture.glow();
            }
        }
    }
    if card.tank.is_some() || card.zip || !card.few.is_empty() {
        return PLAIN_LIGHT;
    }
    // The strongest colour in its drawing.
    let strong = |c: Colour| { let [r, g, b] = [c >> 16 & 255, c >> 8 & 255, c & 255]; r.max(g).max(b) - r.min(g).min(b) };
    card.icon.and_then(|icon| icon.base.iter().map(|part| part.0).max_by_key(|&c| strong(c))).filter(|&c| strong(c) > 60).unwrap_or(PLAIN_LIGHT)
}

impl Reel {
    /// The mouse turns or opens it.
    pub fn is_held(&self) -> bool {
        self.grip.as_ref().is_some_and(|g| g.way.is_some())
    }

    /// Moves it on. `big` is whether it should fill the page.
    pub fn step(&mut self, s: &mut Scene, pane: &Pane, page: u64, big: bool, mouse: (f32, f32)) {
        let to = goal(pane);
        if self.page != page {
            // The things of another place roll in. The very first ones are simply there.
            let first = self.page == 0;
            self.page = page;
            self.turned = Spring { at: if first || !s.motion { to } else { to + 0.9 }, speed: 0.0 };
            self.faces.clear();
        } else if self.thing != pane.card.path || to < 0.0 {
            // A long way is not shown thing by thing.
            let away = to - self.turned.at;
            if away.abs() > 2.6 && !self.is_held() {
                self.turned.at = to - away.signum() * 1.6;
            }
        } else if !self.is_held() && (to - self.turned.at).abs() > 1.5 {
            self.turned = Spring { at: to, speed: 0.0 }; // the same thing stands elsewhere in the list now
        }
        self.thing = pane.card.path.clone();
        if self.grip.as_ref().is_none_or(|g| g.way != Some(Way::Turn)) {
            s.flows.turn(&mut self.turned, to, 0.0008);
        }
        if self.grip.as_ref().is_none_or(|g| g.way != Some(Way::Open)) {
            s.flows.turn(&mut self.open, big as u8 as f32, 0.001);
        }
        let f = self.frame;
        if f.w > 0.0 && !self.is_held() {
            let near = |v: f32, from: f32, long: f32| ((v - from - long / 2.0) / long).clamp(-1.0, 1.0);
            let lean = if mouse.0 < 0.0 || !s.motion { (0.0, 0.0) } else { (near(mouse.0, f.x, f.w) * 0.38, near(mouse.1, f.y, f.h) * 0.16) };
            s.flows.turn(&mut self.lean.0, lean.0, 0.002);
            s.flows.turn(&mut self.lean.1, lean.1, 0.002);
        }
    }

    fn rests(&self) -> bool {
        self.turned.speed == 0.0 && self.turned.at == self.turned.at.round()
    }

    /// The things that can be seen, by their places on the reel.
    fn seen(&self, count: usize) -> std::ops::RangeInclusive<isize> {
        let near = self.turned.at.round() as isize;
        (near - 2).max(-1)..=(near + 2).min(count as isize - 1)
    }

    /// Where it is now: at the side, as big as `large`, or on its way.
    pub fn place(&mut self, small: Option<Rect>, large: Rect) {
        let m = self.open.at.clamp(0.0, 1.0);
        let a = small.or(self.from).unwrap_or(large);
        let on = |a: f32, b: f32| a + (b - a) * m;
        self.area = rect(on(a.x, large.x), on(a.y, large.y), on(a.w, large.w), on(a.h, large.h));
        let least = (self.area.h / 2.02).clamp(120.0, 222.0);
        let tall = (least + (self.area.h - 150.0 - least) * m).min(self.area.h);
        self.frame = rect(self.area.x, self.area.y + (self.area.h - tall) / 2.0, self.area.w, tall);
    }

    fn card<'a>(&'a self, pane: &'a Pane, n: isize) -> Option<&'a Card> {
        if goal(pane) == n as f32 { Some(&pane.card) } else { self.faces.get(&n).map(|f| &f.1) }
    }

    /// The light of the things, on what is behind everything.
    pub fn shine(&self, s: &mut Scene, pane: &Pane, pictures: &Pictures, part: f32) {
        if s.c.edges {
            return;
        }
        let (f, m) = (self.frame, self.open.at.clamp(0.0, 1.0));
        let (w, h) = (f.w * (2.1 - 0.75 * m), f.h * (2.5 - 1.1 * m));
        for n in self.seen(pane.page.rows.len()) {
            let strong = 1.0 - (n as f32 - self.turned.at).abs();
            if strong > 0.0
                && let Some(card) = self.card(pane, n)
            {
                let colour = added(light(s, card, pictures), s.c.sky[1]);
                s.p.light(rect(f.x + (f.w - w) / 2.0, f.y + (f.h - h) / 2.0, w, h), colour, strong * part);
            }
        }
    }

    pub fn draw(&mut self, s: &mut Scene, pane: &mut Pane, i: usize, pictures: &Pictures, glance: &Glance, step: f32) {
        let (f, rests, m) = (self.frame, self.rests(), self.open.at.clamp(0.0, 1.0));
        let inner = rect(f.x + THICK, f.y + THICK, f.w - THICK * 2.0, f.h - THICK * 2.0);
        if inner.w < 20.0 || inner.h < 20.0 {
            return;
        }
        let count = pane.page.rows.len();
        s.spot(f, Act::Big(i));
        let drum = Drum { card: inner, lean: (self.lean.0.at, self.lean.1.at) };
        let (framed, beside, shape) = (std::mem::replace(&mut s.framed, true), s.beside, pane.lay.shape);
        s.beside &= m == 0.0;
        let mut reader = std::mem::take(&mut self.reader);
        for n in self.seen(count) {
            let off = n as f32 - self.turned.at;
            if off.abs() >= 1.57 || (rests && off == 0.0) {
                continue;
            }
            let Some(card) = self.card(pane, n) else { continue };
            let mute = std::mem::replace(&mut s.mute, true);
            let name = ASIDE + n.rem_euclid(5) as u32;
            if s.p.aside_begin(name, 0, (inner.w, inner.h)) {
                look_inside(s, &Look { card, shape, i, big: m > 0.0, whole: m }, rect(0.0, 0.0, inner.w, inner.h), (pictures, glance), &mut reader, 0.0);
                s.p.aside_end();
            }
            s.mute = mute;
            let was = s.fade(Drum::clear(off));
            let scale = s.p.scale();
            s.p.show_rows(name, &drum.rows(off, scale, 17.0));
            s.p.faint(was);
        }
        reader.away();
        self.reader = reader;
        if !s.c.edges {
            let dark = s.c.cast;
            s.p.cast(f, FRAME, Cast { blur: 7.0, down: 3.5, colour: dark, part: 0.45, inside: false });
            s.p.cast(f, FRAME, Cast { blur: 42.0, down: 20.0, colour: dark, part: 0.62, inside: false });
        }
        if rests {
            let mut read = std::mem::take(&mut pane.read);
            s.p.clip(inner);
            look_inside(s, &Look { card: &pane.card, shape, i, big: m > 0.0, whole: m }, inner, (pictures, glance), &mut read, step);
            s.p.unclip();
            pane.read = read;
        }
        if !s.c.edges {
            s.p.cast(inner, FRAME - THICK, Cast { blur: 13.0, down: 6.0, colour: 0x0B1F44, part: 0.4, inside: true });
        }
        edge(s, f, THICK);
        (s.framed, s.beside) = (framed, beside);
        s.show_focus(rect(f.x - 5.0, f.y - 5.0, f.w + 10.0, f.h + 10.0), Act::Big(i), if s.c.edges { s.c.ink } else { s.c.on_band });
        // What stands above and below it comes into the frame when it is pressed.
        let a = self.area;
        if self.turned.at.round() as isize > -1 {
            s.spot(rect(a.x, a.y, a.w, f.y - a.y), Act::Next(i, false));
        }
        if (self.turned.at.round() as isize) < count as isize - 1 {
            s.spot(rect(a.x, f.bottom(), a.w, a.bottom() - f.bottom()), Act::Next(i, true));
        }
    }

    fn has(&self, x: f32, y: f32) -> bool {
        self.area.has(x, y)
    }
}

impl Files {
    /// Brings what is known of the things beside the one in the hand up to date.
    pub fn prepare_reel(&mut self, index: &speed_base::index::Index) {
        let i = self.tabs[self.tab].active;
        let pane = &self.tabs[self.tab].panes[i];
        let (seen, now) = (self.reel.seen(pane.page.rows.len()), goal(pane));
        let around = (now as isize - 1).max(-1)..=(now as isize + 1).min(pane.page.rows.len() as isize - 1);
        let stamp = crate::draw::number((pane.stamp, pane.came));
        self.reel.faces.retain(|n, face| face.0 == stamp && (seen.contains(n) || around.contains(n)));
        for n in seen.chain(around) {
            if !self.reel.faces.contains_key(&n) {
                let card = self.face(index, i, n);
                self.reel.faces.insert(n, (stamp, card));
            }
        }
    }

    /// The mouse takes hold of it. Nothing happens yet, because it may only be a press.
    pub fn reel_down(&mut self, x: f32, y: f32) {
        let on = matches!(self.pressed, Some(Act::Big(_) | Act::Look(_) | Act::Next(..)));
        if on && self.reel.has(x, y) && self.crop.is_none() && self.trim.is_none() && self.book.is_none() {
            self.reel.grip = Some(Grip { x, y, turned: self.reel.turned.at, open: self.reel.open.at, way: None, last: (0.0, Instant::now()), speed: 0.0 });
        }
    }

    /// True if the mouse moves the reel now.
    pub fn reel_move(&mut self, x: f32, y: f32) -> bool {
        let wide = (self.reel.area.w * 1.6).max(520.0);
        let step = self.reel.frame.h + AIR;
        let (i, most) = (self.at(), self.me().page.rows.len() as f32 - 1.0);
        let motion = self.motion;
        let Some(grip) = &mut self.reel.grip else { return false };
        let (dx, dy) = (x - grip.x, y - grip.y);
        if grip.way.is_none() {
            if dx.abs().max(dy.abs()) < 6.0 {
                return true;
            }
            grip.way = Some(if dx.abs() > dy.abs() { Way::Open } else { Way::Turn });
            self.pressed = None;
        }
        let long = grip.last.1.elapsed().as_secs_f32().max(0.001);
        let now = match grip.way {
            Some(Way::Turn) => {
                // At both ends it gives a little.
                let to = grip.turned - dy / step;
                if to < -1.0 { -1.0 + (to + 1.0) / 3.0 } else if to > most { most + (to - most) / 3.0 } else { to }
            }
            _ => {
                let to = grip.open - dx / wide;
                if to < 0.0 { to / 5.0 } else { to.min(1.0) }
            }
        };
        let before = if grip.last.0 == 0.0 && grip.speed == 0.0 { now } else { grip.last.0 };
        grip.speed = grip.speed * 0.65 + (now - before) / long * 0.35;
        grip.last = (now, Instant::now());
        if grip.way == Some(Way::Turn) {
            self.reel.turned = Spring { at: now, speed: 0.0 };
            self.reel_holds(i, now.round().clamp(-1.0, most) as isize);
        } else if motion {
            self.reel.open = Spring { at: now, speed: 0.0 };
        }
        self.window.redraw();
        true
    }

    /// What stands in the frame is what is in the hand.
    fn reel_holds(&mut self, i: usize, n: isize) {
        let me = self.me();
        if goal(me) == n as f32 {
            return;
        }
        me.let_go();
        if n >= 0 {
            self.hold(i, n as usize);
        } else {
            self.me().touched = false;
        }
    }

    /// The mouse lets go of it. True if it had moved it, so that this was not a press.
    pub fn reel_up(&mut self) -> bool {
        let Some(grip) = self.reel.grip.take() else { return false };
        let speed = if grip.last.1.elapsed().as_millis() > 90 { 0.0 } else { grip.speed };
        let (i, most) = (self.at(), self.me().page.rows.len() as f32 - 1.0);
        match grip.way {
            None => return false,
            Some(Way::Turn) => {
                let speed = speed.clamp(-26.0, 26.0);
                self.reel.turned.speed = speed;
                let to = (self.reel.turned.at + speed * 0.2).round().clamp(-1.0, most);
                self.reel_holds(i, to as isize);
            }
            Some(Way::Open) => {
                let far = self.reel.open.at + speed * 0.18 > if grip.open > 0.5 { 0.72 } else { 0.28 };
                self.big = (far && self.can_be_big()).then_some(0.0);
                if self.big.is_some() && !self.me().holds() {
                    let held = self.me().held;
                    self.hold(i, held);
                }
            }
        }
        self.window.redraw();
        true
    }

    /// One click of the wheel over it is one thing further. False if the mouse is not on it.
    pub fn reel_wheel(&mut self, x: f32, y: f32, by: f32) -> bool {
        if !self.reel.has(x, y) || !matches!(self.spot(x, y), Some(Act::Big(_) | Act::Look(_) | Act::Next(..))) {
            return false;
        }
        let gone = if self.reel.wheel * by < 0.0 { by } else { self.reel.wheel + by };
        self.reel.wheel = gone.fract();
        if gone.abs() >= 1.0 {
            let most = self.me().page.rows.len() as isize - 1;
            let to = (goal(self.me()) as isize + gone.trunc() as isize).clamp(-1, most);
            self.reel_holds(self.at(), to);
            self.window.redraw();
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn light_only_adds() {
        // Yellow on blue must not become grey, and nothing gets darker.
        let lit = added(0xFFC61A, 0x0D50D4);
        assert!(lit >> 16 & 255 > 0xC0 && lit >> 8 & 255 > 0x50 && lit & 255 >= 0xD4);
        assert_eq!(added(0, 0x0D50D4), 0x0D50D4);
    }

    #[test]
    fn it_grows_from_the_side_to_the_page() {
        let mut reel = Reel::default();
        let (small, large) = (rect(900.0, 100.0, 250.0, 460.0), rect(300.0, 160.0, 850.0, 600.0));
        reel.place(Some(small), large);
        assert_eq!((reel.area, reel.frame.w, reel.frame.h), (small, 250.0, 222.0));
        reel.open.at = 1.0;
        reel.place(Some(small), large);
        assert_eq!((reel.area, reel.frame.h), (large, 450.0));
        // It can grow out of a small thing in the list as well.
        (reel.open.at, reel.from) = (0.0, Some(rect(300.0, 200.0, 222.0, 78.0)));
        reel.place(None, large);
        assert_eq!(reel.frame, rect(300.0, 200.0, 222.0, 78.0));
    }
}
