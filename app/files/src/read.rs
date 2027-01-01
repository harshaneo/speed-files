//! What the thing in your hand says inside: its text, or the names of what is in it. It stands in a frame, scrolls by
//! itself, and is still where you were when you come back to it.

use crate::draw::{PLAIN, Scene, number, scroll_bar};
use crate::{Act, Files, Held};
use speed_base::words::{first, places};
use speed_change::Path;
use speed_window::{Font, Rect, Role, Thing, Words, key, rect, wide};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// In a small frame the letters are smaller too, so that a line holds enough of them.
fn font(w: f32) -> Font {
    Font { size: if w < 400.0 { 16.0 } else { 20.0 }, spacing: 0.0, line: if w < 400.0 { 1.4 } else { 1.65 } }
}
/// About how tall one line is, for scrolling.
const LINE: f32 = 33.0;
/// The air inside the frame. On the right there is room for the scroll bar.
const LEFT: f32 = 14.0;
const RIGHT: f32 = 22.0;
const WIDEST: f32 = 860.0;
const ABOVE: f32 = 8.0;
const BELOW: f32 = 10.0;
/// Lines are measured for so long in one frame. The rest is guessed until the next one.
const PATIENCE: Duration = Duration::from_millis(3);
/// Of so many things it is remembered where you were.
const KEPT: usize = 12;

/// The frame around every preview, so nobody takes what is in it for the page itself. It is always there and always the
/// same, whatever it holds. Gives the room inside, which is like paper.
pub fn frame(s: &mut Scene, r: Rect, keys: bool) -> Rect {
    if s.framed {
        s.p.fill(r, s.c.paper);
        if keys {
            s.p.ring(rect(r.x + 3.0, r.y + 3.0, r.w - 6.0, r.h - 6.0), 14.0, 3.0, s.c.paper_ink);
        }
        return r;
    }
    let thick = if r.w < 200.0 { 8.0 } else { 11.0 };
    let inner = rect(r.x + thick, r.y + thick, r.w - thick * 2.0, r.h - thick * 2.0);
    s.p.fill(inner, s.c.paper);
    edge(s, r, thick);
    if keys {
        s.p.ring(inner, FRAME - thick, 3.0, s.c.paper_ink);
    }
    inner
}

/// How round the frame is.
pub const FRAME: f32 = 27.0;

/// The frame alone, over what it holds.
pub fn edge(s: &mut Scene, r: Rect, thick: f32) {
    if s.c.edges {
        s.p.ring(r, FRAME, thick, s.c.ink);
        s.p.ring(rect(r.x + 4.0, r.y + 4.0, r.w - 8.0, r.h - 8.0), FRAME - 4.0, thick - 4.0, s.c.ground);
    } else {
        s.p.ring(r, FRAME, thick, s.c.sign);
    }
}

/// The frame with a few words, for what cannot be shown.
pub fn only_say(s: &mut Scene, r: Rect, say: &str) {
    let inner = frame(s, r, false);
    let words = s.p.words(&wide(say), PLAIN, Some((inner.w - LEFT * 2.0, 0)));
    s.p.write(&words, inner.x + LEFT, inner.y + ABOVE + 4.0, s.c.paper_ink);
    s.hear_words(rect(inner.x + LEFT, inner.y + ABOVE + 4.0, words.w, words.h), say);
}

/// What there is to read.
pub struct Text<'a> {
    pub path: &'a [u16],
    /// When it was changed.
    pub time: u64,
    pub name: &'a str,
    pub lines: &'a [String],
    /// Said after the last line, if that is not the end.
    pub end: Option<String>,
    /// Sentences go on in the next line, names end in dots.
    pub sentences: bool,
    /// What was looked for in it.
    pub words: &'a [Vec<u8>],
}

fn lengths(lines: &[String]) -> usize {
    lines.iter().fold(0, |all, line| all.wrapping_mul(1_000_003).wrapping_add(line.len() + 1))
}

/// One thing, and how far you are in it.
#[derive(Default)]
struct Reading {
    path: Path,
    time: u64,
    count: usize,
    /// How long all the lines are, one by one. The same thing can say something else later.
    lengths: usize,
    w: f32,
    /// The top of every line that was measured, and of the one after them.
    tops: Vec<f32>,
    scroll: f32,
    goal: f32,
    /// What was looked for when it last went there by itself.
    sought: u64,
}

#[derive(Default)]
pub struct Reader {
    /// The first one is on the screen.
    all: VecDeque<Reading>,
    /// There is more than fits.
    on: bool,
    framed: bool,
    area: Rect,
    tall: f32,
    /// Where the handle of the scroll bar is held.
    grip: f32,
}

impl Reading {
    fn line(&self, s: &Scene, text: &Text, n: usize) -> Option<Words> {
        let most = if text.sentences { 0 } else { 1 };
        let line = text.lines.get(n).or(text.end.as_ref()).filter(|l| !l.is_empty())?;
        Some(s.p.words(&wide(line), font(self.w), Some((self.w, most))))
    }

    /// Measures as far as this line, and as far down as this. True if that is all there is.
    fn measure(&mut self, s: &Scene, text: &Text, line: usize, down: f32) -> bool {
        let since = Instant::now();
        while self.tops.len() <= self.count {
            let n = self.tops.len() - 1;
            let top = self.tops[n];
            if n > line && top > down && since.elapsed() > PATIENCE {
                return false;
            }
            // An empty line is only a breath.
            let tall = self.line(s, text, n).map_or(LINE / 2.0, |w| w.h) + if n == text.lines.len() { LINE / 2.0 } else { 0.0 };
            self.tops.push(top + tall);
        }
        true
    }

    /// How tall all of it is, as far as that is known.
    fn tall(&self) -> f32 {
        self.tops[self.tops.len() - 1] + (self.count + 1 - self.tops.len()) as f32 * LINE + BELOW
    }

    /// Which line is here.
    fn at(&self, y: f32) -> usize {
        self.tops.partition_point(|&top| top <= y).saturating_sub(1)
    }
}

impl Reader {
    /// Whether there is a frame on the screen that shows what is in the hand.
    pub fn is_framed(&self) -> bool {
        self.framed
    }

    pub fn has_frame(&mut self) {
        self.framed = true;
    }

    /// Whether it is on the screen and there is more of it than fits.
    pub fn is_on(&self) -> bool {
        self.on
    }

    /// Nothing can be scrolled until something is drawn again.
    pub fn away(&mut self) {
        (self.on, self.framed) = (false, false);
    }

    fn handle(&self) -> (f32, f32) {
        let view = self.area.h;
        let tall = (view * view / self.tall.max(1.0)).max(44.0).min(view);
        let scroll = self.all.front().map_or(0.0, |r| r.scroll);
        (self.area.y + (view - tall) * (scroll / (self.tall - view).max(1.0)).clamp(0.0, 1.0), tall)
    }

    fn scroll_to(&mut self, goal: f32, at_once: bool) {
        let most = (self.tall - self.area.h).max(0.0);
        if let Some(me) = self.all.front_mut() {
            me.goal = goal.clamp(0.0, most);
            if at_once {
                me.scroll = me.goal;
            }
        }
    }

    /// Draws it in the frame `r`.
    pub fn draw(&mut self, s: &mut Scene, i: usize, r: Rect, text: &Text, step: f32) {
        let act = Act::Look(i);
        let keys = s.focus == Some(act);
        let inner = frame(s, r, keys);
        let paper = s.c.on_paper();
let page = std::mem::replace(&mut s.c, paper);
        // Lines that go on for too long are hard to follow.
        let w = (inner.w - LEFT - RIGHT).min(WIDEST);
        let count = text.lines.len() + text.end.is_some() as usize;
        let lengths = lengths(text.lines);
        let known = self.all.iter().position(|a| a.path == text.path);
        let mut me = known.and_then(|n| self.all.remove(n)).unwrap_or_default();
        if me.tops.is_empty() || (me.w, me.time, me.count, me.lengths) != (w, text.time, count, lengths) {
            // Lines break in other places now. The one at the top stays at the top.
            let line = me.at(me.scroll).min(count);
            let off = me.tops.get(line).map_or(0.0, |top| me.scroll - top);
            let moved = me.scroll > 0.0;
            me = Reading { path: text.path.to_vec(), time: text.time, count, lengths, w, tops: vec![ABOVE], ..me };
            if moved {
                me.measure(s, text, line, 0.0);
                me.scroll = me.tops[line.min(me.tops.len() - 1)] + off;
                me.goal = me.scroll;
            }
        }
        // What was looked for is why it was found, so it is the first thing to be seen.
        let sought = if text.words.is_empty() { 0 } else { number(text.words) };
        if me.sought != sought {
            me.sought = sought;
            if let Some(line) = first(text.lines, text.words) {
                me.measure(s, text, line, 0.0);
                me.goal = me.tops[line] - (inner.h * 0.3).min(LINE * 3.0);
                me.scroll = me.goal;
            }
        }
        let done = me.measure(s, text, 0, me.goal.max(me.scroll) + inner.h);
        s.more |= !done;
        self.tall = me.tall();
        self.area = inner;
        let most = (self.tall - inner.h).max(0.0);
        self.on = most > 1.0;
        me.goal = me.goal.clamp(0.0, most);
        let left = me.goal - me.scroll;
        if left.abs() < 0.5 || !s.motion {
            me.scroll = me.goal;
        } else {
            me.scroll += left * (1.0 - (-step.max(0.004) * 22.0).exp());
            s.more = true;
        }

        let around = s.inside;
        if self.on {
            s.spot(r, act);
            let thing = Thing { role: Role::List, name: format!("Inside {}", text.name), keys: "Alt+Page Down".into(), ..Thing::default() };
            s.inside = s.hear(r, Some(act), number((act, text.name)), thing);
        }
        let x = inner.x + LEFT + (inner.w - LEFT - RIGHT - w) / 2.0;
        // Where the keys are, a line runs around the inside.
        let line = if keys { 3.0 } else { 0.0 };
        s.p.clip(rect(inner.x + line, inner.y + line, inner.w - line * 2.0, inner.h - line * 2.0));
        for n in me.at(me.scroll)..me.tops.len() - 1 {
            let last = n == text.lines.len();
            let y = inner.y + me.tops[n] - me.scroll + if last { LINE / 2.0 } else { 0.0 };
            if y >= inner.bottom() {
                break;
            }
            let Some(words) = me.line(s, text, n) else { continue };
            if last {
                s.p.line(x, y - LINE / 4.0, w, 2.0, s.c.ink);
            } else if !text.words.is_empty() {
                for place in places(&wide(&text.lines[n]), text.words) {
                    s.marked(&words, place.clone(), x, y, s.c.mark, false);
                    if s.c.edges {
                        s.marked(&words, place, x, y, s.c.ink, true);
                    }
                }
            }
            s.p.write(&words, x, y, s.c.ink);
            s.hear_words(rect(x, y, words.w, words.h).within(inner), text.lines.get(n).or(text.end.as_ref()).map_or("", |l| l));
        }
        s.p.unclip();
        s.inside = around;
        self.all.push_front(me);
        self.all.truncate(KEPT);
        if self.on {
            let (top, tall) = self.handle();
            scroll_bar(s, Act::Slide(i), inner.right() - 12.0, top, tall, rect(inner.right() - 18.0, inner.y, r.right() - inner.right() + 18.0, inner.h));
        }
        s.c = page;
    }
}

impl Files {
    /// Scrolls what is read there. False if all of it is in sight.
    pub fn read_on(&mut self, pane: usize, by: f32) -> bool {
        let motion = self.motion;
        let Some(read) = self.tabs[self.tab].panes.get_mut(pane).map(|p| &mut p.read).filter(|r| r.on) else { return false };
        let goal = read.all.front().map_or(0.0, |r| r.goal);
        read.scroll_to(goal + by, !motion);
        self.window.redraw();
        true
    }

    /// Nearly as much as is in sight, so that the last lines are still there and nobody loses the thread.
    pub fn read_page(&mut self, pane: usize, back: bool) -> bool {
        let view = self.tabs[self.tab].panes.get(pane).map_or(0.0, |p| p.read.area.h);
        let by = (view - LINE * 2.0).max(LINE);
        self.read_on(pane, if back { -by } else { by })
    }

    pub fn wheel_reads(&mut self, x: f32, y: f32, by: f32) -> bool {
        matches!(self.spot(x, y), Some(Act::Look(pane) | Act::Slide(pane)) if self.read_on(pane, by * LINE * 3.0))
    }

    /// The keys, while they are on what is read. False if this key means nothing there.
    pub fn read_key(&mut self, pane: usize, k: u16, held: Held) -> bool {
        match k {
            _ if held.alt || held.ctrl => return false,
            key::UP => self.read_on(pane, -LINE * 2.0),
            key::DOWN => self.read_on(pane, LINE * 2.0),
            key::PAGE_UP => self.read_page(pane, true),
            key::PAGE_DOWN => self.read_page(pane, false),
            key::HOME => self.read_on(pane, -1e9),
            key::END => self.read_on(pane, 1e9),
            key::ENTER => {
                self.act(Act::Open(pane), held);
                true
            }
            _ => return false,
        };
        true
    }

    pub fn slide_down(&mut self, pane: usize, y: f32) {
        let read = &mut self.tabs[self.tab].panes[pane].read;
        let (top, tall) = read.handle();
        read.grip = if y >= top && y < top + tall { y - top } else { tall / 2.0 };
        self.slide(pane, y);
    }

    /// The handle stays under the mouse.
    pub fn slide(&mut self, pane: usize, y: f32) {
        let read = &mut self.tabs[self.tab].panes[pane].read;
        let (_, tall) = read.handle();
        let part = (y - read.grip - read.area.y) / (read.area.h - tall).max(1.0);
        read.scroll_to(part * (read.tall - read.area.h), true);
        self.window.redraw();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn another_line_is_noticed() {
        let of = |lines: &[&str]| lengths(&lines.iter().map(|l| l.to_string()).collect::<Vec<_>>());
        assert_ne!(of(&["You may change it.", "It is yours."]), of(&["It is read only, so nobody changes it by mistake.", "It is yours."]));
        assert_ne!(of(&["ab", "c"]), of(&["a", "bc"]));
        assert_ne!(of(&["", "a"]), of(&["a", ""]));
    }
}
