//! The panel on the left that talks: what you can do now, and where you can go. It is always there, and everything on it
//! keeps its place, whatever is in your hand.

use crate::card::Job;
use crate::draw::{PLAIN, Scene, mix, plain};
use crate::page::{Place, Spot};
use crate::{Act, Pane};
use speed_window::{Font, Rect, rect, wide};

pub const WIDE: f32 = 284.0;
const HEAD: f32 = 48.0;
const LINE: f32 = 38.0;
const FOLD: &str = "M10 5.2L17.6 12.8L15.2 15.2L10 10L4.8 15.2L2.4 12.8z";
const UNFOLD: &str = "M10 14.8L2.4 7.2L4.8 4.8L10 10L15.2 4.8L17.6 7.2z";
const NAMES: [&str; 2] = ["What do you want to do?", "Where to?"];

/// The place you are in, or the nearest one on the way to it.
fn here(pane: &Pane) -> Option<usize> {
    if pane.finding() {
        let asked = pane.asked()?;
        return pane.page.spots.iter().position(|spot| spot.search.as_ref().is_some_and(|s| s.is_like(&asked)));
    }
    let is = |place: &Place| pane.page.spots.iter().position(|spot| spot.search.is_none() && spot.place == *place);
    // A vault stands there as the folder it is.
    let vault = if let Place::Zip(at, _) = &pane.place { is(&Place::At(at.clone())) } else { None };
    is(&pane.place).or(vault).or_else(|| pane.page.way.iter().rev().filter(|w| w.1 != Place::Home).find_map(|w| is(&w.1)))
}

pub fn draw(s: &mut Scene, pane: &Pane, i: usize, r: Rect, folded: [bool; 2], (scroll, most): &mut (f32, f32)) {
    s.p.fill(r, s.c.panel);
    s.spot(r, Act::Panel);
    let (jobs, spots) = (&pane.card.jobs, &pane.page.spots);
    let tall = HEAD * 2.0 + if folded[0] { 0.0 } else { jobs.len() as f32 * LINE + 16.0 } + if folded[1] { 0.0 } else { spots.len() as f32 * LINE + 10.0 };
    *most = (tall - r.h).max(0.0);
    *scroll = scroll.clamp(0.0, *most);
    let mut y = r.y - *scroll;
    head(s, rect(r.x, y, r.w, HEAD), 0, folded[0]);
    y += HEAD;
    if !folded[0] {
        y += 6.0;
        for job in jobs {
            line(s, rect(r.x, y, r.w, LINE), job, false);
            y += LINE;
        }
        y += 10.0;
    }
    head(s, rect(r.x, y, r.w, HEAD), 1, folded[1]);
    y += HEAD;
    if !folded[1] {
        let now = here(pane);
        for (n, spot) in spots.iter().enumerate() {
            place(s, rect(r.x, y, r.w, LINE), spot, Act::Place(i, n), now == Some(n), false);
            y += LINE;
        }
    }
    if *most > 0.0 {
        // More is below, so a thin mark says how far it goes.
        let part = r.h / tall;
        s.p.fill(rect(r.right() - 5.0, r.y + *scroll * part, 5.0, r.h * part), if s.c.edges { s.c.ink } else { s.c.rest });
    }
}

fn head(s: &mut Scene, r: Rect, n: usize, folded: bool) {
    let act = Act::Fold(n);
    // The first one belongs to the top of the window.
    let (ground, on) = if s.c.edges { (s.c.hand, s.c.on) } else { (s.c.band, s.c.on_band) };
    let ink = if n == 0 { on } else { s.c.ink };
    if n == 0 {
        s.p.fill(r, ground);
    }
    let words = s.p.words(&wide(NAMES[n]), Font { size: 19.0, ..PLAIN }, Some((r.w - 54.0, 1)));
    s.p.write(&words, r.x + 20.0, r.y + (r.h - words.h) / 2.0, ink);
    let over = s.over == Some(act);
    s.p.shape(if folded { UNFOLD } else { FOLD }, rect(0.0, 0.0, 20.0, 20.0), rect(r.right() - 34.0, r.y + (r.h - 18.0) / 2.0, 18.0, 18.0), false, ink);
    if over {
        s.p.line(r.x + 20.0, r.y + (r.h - words.h) / 2.0 + words.baseline + 7.0, words.w, 2.0, ink);
    }
    s.show_focus(r, act, ink);
    s.spot(r, act);
    s.hear_button(r, act, format!("{}, {}", NAMES[n], if folded { "closed" } else { "open" }), false);
}

fn line(s: &mut Scene, r: Rect, job: &Job, narrow: bool) {
    let left = if narrow { 10.0 } else { 20.0 };
    s.sign(job.sign, r.x + left + 2.0, r.y + (r.h - 22.0) / 2.0, 22.0, job.act.is_none());
    let x = r.x + left + 26.0 + if narrow { 8.0 } else { 12.0 };
    let words = s.p.words(&wide(&job.words), PLAIN, Some((r.right() - x - 8.0, 1)));
    let down = if job.act.is_some_and(|act| s.is_pressed(act)) { 1.5 } else { 0.0 };
    let top = r.y + (r.h - words.h) / 2.0 + down;
    let ink = match job.act {
        Some(_) => s.c.ink,
        None if s.c.edges => mix(s.c.ink, s.c.ground, 0.6),
        None => s.c.soft,
    };
    s.p.write(&words, x, top, ink);
    let Some(act) = job.act else { return s.hear_words(r, &format!("{}, not now", job.words)) };
    if s.over == Some(act) {
        s.p.line(x, top + words.baseline + 6.0, words.w, 2.0, ink);
    }
    s.show_focus(r, act, ink);
    s.spot(r, act);
    s.hear_button(r, act, job.words.clone(), false);
}

fn place(s: &mut Scene, r: Rect, spot: &Spot, act: Act, on: bool, narrow: bool) {
    let left = if narrow { 10.0 } else { 20.0 };
    if on {
        s.p.fill(r, s.c.ground);
        if s.c.edges {
            s.p.frame(r, 2.0, s.c.hand);
        }
    }
    s.icon(spot.icon, r.x + left, r.y + (r.h - 26.0) / 2.0, 26.0);
    let x = r.x + left + 26.0 + if narrow { 8.0 } else { 12.0 };
    let words = s.p.words(&spot.name, PLAIN, Some((r.right() - x - 8.0, 1)));
    let top = r.y + (r.h - words.h) / 2.0;
    s.p.write(&words, x, top, s.c.ink);
    if s.over == Some(act) {
        s.p.line(x, top + words.baseline + 6.0, words.w, 2.0, s.c.ink);
    }
    s.show_target(r, act);
    s.show_focus(r, act, s.c.ink);
    s.spot(r, act);
    s.hear_button(r, act, plain(&spot.name), on);
}

/// In a narrow window it is two lines above the list: the places, and what can be done. Gives how tall they are.
pub fn rows(s: &mut Scene, pane: &Pane, i: usize, r: Rect) -> f32 {
    const TALL: f32 = 46.0;
    let r = rect(r.x, r.y, r.w, TALL * 2.0 + 3.0);
    s.room = r;
    s.p.clip(r);
    s.p.fill(rect(r.x, r.y, r.w, TALL), s.c.panel);
    s.p.line(r.x, r.bottom(), r.w, 3.0, if s.c.edges { s.c.ink } else { s.c.panel });
    let wide_as = |s: &Scene, text: &[u16]| s.p.words(text, PLAIN, None).w + 10.0 + 26.0 + 8.0 + 11.0;
    // They always stand in the same order. The one you are in takes the last place if there is no room for all before it.
    let now = here(pane);
    let mut x = r.x + 8.0;
    let kept = now.map_or(0.0, |n| wide_as(s, &pane.page.spots[n].name));
    for (n, spot) in pane.page.spots.iter().enumerate() {
        let w = wide_as(s, &spot.name);
        let after = if now.is_some_and(|now| now > n) { kept } else { 0.0 };
        let (n, spot, w, last) = if x + w + after > r.right() { (now.filter(|&now| now >= n), now.map_or(spot, |now| &pane.page.spots[now]), kept, true) } else { (Some(n), spot, w, false) };
        if let Some(n) = n {
            place(s, rect(x, r.y, w, TALL), spot, Act::Place(i, n), now == Some(n), true);
        }
        if last {
            break;
        }
        x += w;
    }
    let mut x = r.x + 8.0;
    for job in pane.card.jobs.iter().filter(|j| j.act.is_some()) {
        let w = wide_as(s, &wide(&job.words));
        if x + w > r.right() {
            break;
        }
        line(s, rect(x, r.y + TALL, w, TALL), job, true);
        x += w;
    }
    s.p.unclip();
    r.h
}
