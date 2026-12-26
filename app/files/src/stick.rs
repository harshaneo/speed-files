//! The little joystick right above the list: left is back, right is forward, and up and down move the hand along the
//! files for as long as it is pushed. A press on the knob opens what the hand holds. A press on an arrow does the same as pushing the stick there.

use crate::dial::row_name;
use crate::draw::{PLAIN, Scene, TALL};
use crate::page::Place;
use crate::{Act, Files, Pane};
use speed_change::name_of;
use speed_window::{Thing, rect, wide};
use std::time::{Duration, Instant};

pub const BACK: usize = 0;
pub const FORWARD: usize = 1;
pub const UP: usize = 2;
pub const DOWN: usize = 3;

const TO: [(f32, f32); 4] = [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)];
const ARROWS: [&str; 4] = ["M16 1L16 19L4 10z", "M4 1L4 19L16 10z", "M1 16L19 16L10 4z", "M1 4L19 4L10 16z"];

/// How far the knob can lean.
const LEAN: f32 = 12.0;
/// So far from the middle it counts, and only when it was nearer than the second one it can count again.
const FIRES: f32 = 14.0;
const RESTS: f32 = 9.0;
/// Held up or down, the hand waits a moment and then goes on, file by file.
const WAITS: Duration = Duration::from_millis(380);
const GOES: u64 = 75;

/// The longer it is held, the faster it goes, so the end of a long list is not far away.
fn waits(times: u32) -> Duration {
    Duration::from_millis(GOES * 12 / (12 + u64::from(times.saturating_sub(14).min(24))))
}

/// Where the knob is, from its middle, and where it wants to go.
#[derive(Default)]
pub struct Stick {
    pane: usize,
    at: (f32, f32),
    speed: (f32, f32),
    goal: (f32, f32),
    pub held: bool,
    /// Its middle on the screen, and where on the knob the finger is. None if an arrow was pressed.
    middle: (f32, f32),
    grip: Option<(f32, f32)>,
    /// It already did what it is pushed to.
    out: Option<usize>,
    /// When it does that again.
    again: Option<Instant>,
    /// How often it already did it again.
    times: u32,
    /// The knob was pressed and not pushed anywhere, so letting go opens.
    press: bool,
}

/// How big it is. In a small side it lies flat, on the line of the buttons.
fn size(big: bool) -> (f32, f32, f32) {
    if big { (88.0, 88.0, 18.0) } else { (104.0, TALL, 12.0) }
}

/// How much room it takes from the buttons next to it.
pub fn room(big: bool) -> f32 {
    size(big).0 + if big { 22.0 } else { 14.0 }
}

/// Pulled by hand, it has to go clearly sideways to leave the page: a slanted pull still means up or down.
fn toward(x: f32, y: f32, pulled: bool) -> usize {
    let aside = x.abs() >= y.abs() * if pulled { 1.6 } else { 1.0 };
    match () {
        _ if aside && x < 0.0 => BACK,
        _ if aside => FORWARD,
        _ if y < 0.0 => UP,
        _ => DOWN,
    }
}

/// Whether it is now on the other side of where it was pushed to. A quick hand is never seen in the middle.
fn turned(out: usize, x: f32, y: f32) -> bool {
    x * TO[out].0 + y * TO[out].1 <= -RESTS
}

impl Files {
    pub fn stick_down(&mut self, act: Act, x: f32, y: f32, twice: bool) {
        let Some(pane) = Files::pane_of(act) else { return };
        let Some(r) = self.spots.iter().find(|s| s.1 == Act::Knob(pane)).map(|s| s.0) else { return };
        self.turn_to(pane);
        let middle = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        let from = (x - middle.0, y - middle.1);
        let grip = (from.0.hypot(from.1) <= FIRES).then_some(from);
        // The second press of two would open the first thing of what the first one opened.
        self.hands.stick = Stick { pane, middle, grip, held: true, press: grip.is_some() && !twice, ..Stick::default() };
        self.stick_move(x, y);
    }

    /// The knob stays under the finger, and does what it is pushed to at once.
    pub fn stick_move(&mut self, x: f32, y: f32) {
        let stick = &mut self.hands.stick;
        let grip = stick.grip.unwrap_or_default();
        let (dx, dy) = (x - stick.middle.0 - grip.0, y - stick.middle.1 - grip.1);
        let far = dx.hypot(dy);
        let part = if far > LEAN { LEAN / far } else { 1.0 };
        stick.goal = (dx * part, dy * part);
        if stick.grip.is_some() {
            (stick.at, stick.speed) = (stick.goal, (0.0, 0.0));
        }
        let to = toward(dx, dy, stick.grip.is_some());
        if far < RESTS || stick.out.is_some_and(|out| turned(out, dx, dy)) {
            stick.out = None;
        }
        if far >= FIRES && stick.out.is_none() {
            (stick.out, stick.press) = (Some(to), false);
            stick.times = 0;
            stick.again = matches!(to, UP | DOWN).then(|| Instant::now() + WAITS);
            let pane = stick.pane;
            self.act(Act::Stick(pane, to), crate::Held::default());
        }
        self.window.redraw();
    }

    /// Goes on while it is held up or down. True if it is.
    pub fn stick_on(&mut self) -> bool {
        let stick = &mut self.hands.stick;
        let (true, Some(to), Some(again)) = (stick.held, stick.out, stick.again) else { return false };
        let now = Instant::now();
        if now >= again {
            stick.times += 1;
            stick.again = Some(now + waits(stick.times));
            let pane = stick.pane;
            self.act(Act::Stick(pane, to), crate::Held::default());
        }
        true
    }

    /// Let go, it springs back to its middle. If it was only pressed, it opens what is in the hand.
    pub fn stick_up(&mut self, meant: bool) {
        let stick = &mut self.hands.stick;
        (stick.held, stick.goal, stick.out) = (false, (0.0, 0.0), None);
        let (press, pane) = (std::mem::take(&mut stick.press), stick.pane);
        if press && meant && self.tabs[self.tab].panes.get(pane).is_some_and(opens) {
            self.act(Act::Open(pane), crate::Held::default());
        }
        self.window.redraw();
    }

    /// The same was done with the keys, so the stick shows where that was.
    pub fn stick_kick(&mut self, to: usize) {
        if !self.hands.stick.held {
            let at = (TO[to].0 * LEAN, TO[to].1 * LEAN);
            self.hands.stick = Stick { pane: self.at(), at, ..Stick::default() };
        }
    }
}

/// Moves the knob a little further to where it wants to go.
pub fn move_on(s: &mut Scene, step: f32) {
    let motion = s.motion;
    let stick = &mut s.hands.stick;
    let mut left = if motion { step.max(0.004) } else { 0.0 };
    while left > 0.0 {
        let dt = left.min(0.004);
        for (at, speed, goal) in [(&mut stick.at.0, &mut stick.speed.0, stick.goal.0), (&mut stick.at.1, &mut stick.speed.1, stick.goal.1)] {
            *speed += (900.0 * (goal - *at) - 34.0 * *speed) * dt;
            *at += *speed * dt;
        }
        left -= dt;
    }
    let off = (stick.goal.0 - stick.at.0).abs() + (stick.goal.1 - stick.at.1).abs();
    if !motion || off + (stick.speed.0.abs() + stick.speed.1.abs()) * 0.02 < 0.3 {
        (stick.at, stick.speed) = (stick.goal, (0.0, 0.0));
    } else {
        s.more = true;
    }
}

fn called(place: &Place, pane: &Pane) -> String {
    let known = pane.page.way.iter().find(|w| w.1 == *place).map(|w| &w.0).or_else(|| pane.page.spots.iter().find(|p| p.place == *place).map(|p| &p.name));
    let text = |name: &[u16]| String::from_utf16_lossy(name);
    match place {
        _ if known.is_some() => text(known.map_or(&[], |k| &k[..])),
        Place::Home => "This PC".into(),
        Place::JustUsed => "Just used".into(),
        Place::Biggest(_) => "Biggest files".into(),
        Place::At(path) => text(name_of(path)),
        Place::Zip(zip, inside) => text(name_of(if inside.is_empty() { zip } else { inside })),
    }
}

/// Whether there is one thing in the hand that can be opened.
fn opens(pane: &Pane) -> bool {
    !pane.page.rows.is_empty() && pane.picked.is_empty() && !pane.picking
}

/// What it does there, in words. None if there is nowhere to go.
fn does(s: &Scene, pane: &Pane, to: usize) -> Option<String> {
    let page = &pane.page;
    let there = |stay: &crate::Stay| if stay.search.0.is_blank() { called(&stay.place, pane) } else { "what you were looking for".into() };
    match to {
        BACK if pane.finding() => Some(format!("Back to {}", called(&pane.place, pane))),
        BACK => pane.back.last().map(there).or_else(|| page.way.last().map(|w| String::from_utf16_lossy(&w.0))).map(|to| format!("Back to {to}")),
        FORWARD => pane.ahead.last().map(|stay| format!("Forward to {}", there(stay))),
        UP => pane.held.checked_sub(1).filter(|&n| n < page.rows.len()).map(|n| format!("Up to {}", String::from_utf16_lossy(&row_name(page, s.index, n)))),
        _ => Some(pane.held + 1).filter(|&n| n < page.rows.len()).map(|n| format!("Down to {}", String::from_utf16_lossy(&row_name(page, s.index, n)))),
    }
}

/// What the stick would do now, if the mouse or the keys are on it.
pub fn says(s: &Scene, pane: &Pane, i: usize) -> Option<String> {
    let stick = &s.hands.stick;
    if stick.held && stick.pane == i && let Some(to) = stick.out {
        // The hand is on its way, so it says how far it is.
        let rows = pane.page.rows.len();
        return Some(if matches!(to, UP | DOWN) && rows > 0 { format!("{} of {rows}", pane.held + 1) } else { leads(s, pane, to) });
    }
    let open = || if opens(pane) { format!("Open {}", String::from_utf16_lossy(&row_name(&pane.page, s.index, pane.held))) } else { "Nothing to open".into() };
    if stick.held && stick.pane == i && stick.press {
        return Some(open());
    }
    let on = s.over.filter(|a| matches!(a, Act::Stick(p, _) | Act::Knob(p) if *p == i)).or(s.focus.filter(|a| matches!(a, Act::Stick(p, _) if *p == i)))?;
    Some(match on {
        Act::Stick(_, to) => leads(s, pane, to),
        _ => open(),
    })
}

fn leads(s: &Scene, pane: &Pane, to: usize) -> String {
    does(s, pane, to).unwrap_or_else(|| ["Nothing to go back to yet", "Nothing to go forward to yet", "This is the first one", "This is the last one"][to].into())
}

/// Draws it with its top left corner here.
pub fn draw(s: &mut Scene, pane: &Pane, i: usize, x: f32, y: f32, big: bool) {
    let (w, h, knob) = size(big);
    let middle = (x + w / 2.0, y + h / 2.0);
    let base = |s: &mut Scene, less: f32, colour| {
        let (r, out) = (h / 2.0 - less, (w - h) / 2.0);
        s.p.disc(middle.0 - out, middle.1, r, colour);
        if out > 0.0 {
            s.p.disc(middle.0 + out, middle.1, r, colour);
            s.p.fill(rect(middle.0 - out, middle.1 - r, out * 2.0, r * 2.0), colour);
        }
    };
    let (ink, ground) = (s.c.word, s.c.dial);
    if s.c.edges {
        base(s, 0.0, ink);
        base(s, 3.0, ground);
    } else {
        base(s, 0.0, ground);
    }
    s.spot(rect(x, y, w, h), Act::Knob(i));

    let mine = s.hands.stick.pane == i;
    let out = s.hands.stick.out.filter(|_| mine && s.hands.stick.held);
    for (to, (dx, dy)) in TO.into_iter().enumerate() {
        let act = Act::Stick(i, to);
        let does = does(s, pane, to);
        // Lying flat, there is only a little room above and below the knob.
        let (small, edge) = if big || dy == 0.0 { (13.0, 9.5) } else { (9.0, 5.0) };
        let at = (middle.0 + dx * (w / 2.0 - edge), middle.1 + dy * (h / 2.0 - edge));
        // Where there is nothing to go to, only a dot is left of the arrow.
        if does.is_some() {
            let size = if s.over == Some(act) || out == Some(to) { small * 1.3 } else { small };
            s.p.shape(ARROWS[to], rect(0.0, 0.0, 20.0, 20.0), rect(at.0 - size / 2.0, at.1 - size / 2.0, size, size), false, ink);
        } else {
            s.p.disc(at.0, at.1, 2.0, ink);
        }
        let long = if dy == 0.0 { w } else { h } / 2.0 - knob - 1.0;
        let r = if dy == 0.0 { rect(if dx < 0.0 { x } else { x + w - long }, middle.1 - 22.0, long, 44.0) } else { rect(middle.0 - 22.0, if dy < 0.0 { y } else { y + h - long }, 44.0, long) };
        if s.focus == Some(act) {
            s.p.frame(rect(at.0 - 13.0, at.1 - 13.0, 26.0, 26.0), 3.0, ink);
        }
        s.spot(r, act);
        if let Some(name) = does {
            s.hear_button(r, act, name, false);
        } else {
            s.hear(r, None, crate::draw::number(act), Thing { name: ["No way back yet", "No way forward yet", "Nothing further up", "Nothing further down"][to].into(), ..Thing::default() });
        }
    }

    // The stick itself. It is blue as long as you hold it, as everything in your hand is.
    let lean = if mine { s.hands.stick.at } else { (0.0, 0.0) };
    let colour = if mine && s.hands.stick.held { s.c.hand } else { ink };
    // Lying flat, it has less room to go up and down.
    let at = (middle.0 + lean.0, middle.1 + lean.1 * if big { 1.0 } else { 0.75 });
    if lean != (0.0, 0.0) {
        s.p.stroke([middle.0, middle.1], [at.0, at.1], knob, colour);
    }
    // Pressed, it sinks a little.
    let knob = if mine && s.hands.stick.held && s.hands.stick.press { knob - 2.0 } else { knob };
    if s.stands() {
        // It stands up as well, less when it is pressed.
        let up = if mine && s.hands.stick.held && s.hands.stick.press { 1.0 } else if big { 5.0 } else { 3.0 };
        s.p.disc(at.0, at.1 + up, knob, s.c.on);
    }
    s.p.disc(at.0, at.1, knob, colour);
    s.p.disc(at.0, at.1, knob * 0.34, ground);
}

/// The words of the stick, where the page usually says how much is in it.
pub fn write(s: &mut Scene, words: &str, x: f32, y: f32, room: f32) {
    let words = s.p.words(&wide(words), PLAIN, Some((room, 1)));
    s.p.write(&words, x, y, s.c.ink);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_goes_where_it_is_pushed() {
        assert_eq!([toward(0.0, 20.0, true), toward(0.0, -20.0, true), toward(-20.0, 0.0, true), toward(20.0, 0.0, true)], [DOWN, UP, BACK, FORWARD]);
        // A slanted pull goes along the list. On an arrow, what counts is which one it is.
        assert_eq!([toward(-22.0, 20.0, true), toward(22.0, -20.0, true), toward(-30.0, 12.0, true)], [DOWN, UP, BACK]);
        assert_eq!([toward(-22.0, 20.0, false), toward(22.0, -20.0, false)], [BACK, FORWARD]);
        // From one side to the other in one go, without ever being seen in the middle.
        assert!(turned(DOWN, 0.0, -30.0) && turned(UP, 5.0, 30.0) && turned(BACK, 20.0, 0.0) && turned(FORWARD, -20.0, 3.0));
        // Drifting aside on the way is no turn.
        assert!(!turned(DOWN, 60.0, 30.0) && !turned(DOWN, -70.0, 2.0) && !turned(UP, 40.0, -12.0));
    }
}
