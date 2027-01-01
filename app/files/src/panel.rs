//! The panel on the left that talks: what you can do now, and where you can go. It is always there, and everything on it
//! keeps its place, whatever is in your hand.

use crate::card::Job;
use crate::draw::{AIR, PLAIN, Scene, mix, plain};
use crate::page::{Place, Spot};
use crate::{Act, Pane};
use speed_window::{Font, Outline, Rect, rect, wide};

/// How wide it is, up to the page. Its glass goes on a little under that.
pub const WIDE: f32 = 266.0;
pub const UNDER: f32 = 30.0;
const HEAD: f32 = 40.0;
const LINE: f32 = 33.0;
/// How round the place is that one is in, and the corners where it goes over into the page.
const ROUND: f32 = 16.5;
const FOOT: f32 = 15.0;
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

/// `page` is how much of the page beside it is there: 0 while something is as big as the window.
pub fn draw(s: &mut Scene, pane: &Pane, i: usize, r: Rect, folded: [bool; 2], (scroll, most): &mut (f32, f32), page: f32) {
    s.spot(r, Act::Panel);
    let (jobs, spots) = (&pane.card.jobs, &pane.page.spots);
    let tall = 6.0 + HEAD * 2.0 + if folded[0] { 0.0 } else { jobs.len() as f32 * LINE + 8.0 } + if folded[1] { 0.0 } else { spots.len() as f32 * LINE + 18.0 };
    *most = (tall - r.h).max(0.0);
    *scroll = scroll.clamp(0.0, *most);
    let mut y = r.y + 6.0 - *scroll;
    head(s, rect(r.x, y, r.w, HEAD), 0, folded[0]);
    y += HEAD;
    if !folded[0] {
        for job in jobs {
            line(s, rect(r.x, y, r.w, LINE), job, false);
            y += LINE;
        }
        y += 8.0;
    }
    head(s, rect(r.x, y, r.w, HEAD), 1, folded[1]);
    y += HEAD;
    if !folded[1] {
        let now = here(pane);
        if let Some(n) = now {
            // It is one piece with the page, and goes over to where one is now.
            let to = s.glide("place", folded[0] as u64, rect(r.x + 8.0, y - r.y + *scroll + n as f32 * LINE, r.w - 8.0, LINE));
            here_is(s, rect(to.x, to.y + r.y - *scroll, to.w, to.h), page);
        }
        for (n, spot) in spots.iter().enumerate() {
            place(s, rect(r.x, y, r.w, LINE), spot, Act::Place(i, n), now == Some(n), false);
            y += LINE;
        }
    }
    if *most > 0.0 {
        // More is below, so a thin mark says how far it goes.
        let part = r.h / tall;
        let (top, end) = (r.y + 20.0, r.h - 40.0);
        s.stripe_up(rect(r.right() - 7.0, top + *scroll / tall * end, 4.0, end * part), if s.c.edges { s.c.ink } else { mix(s.c.hand, s.c.glass.0, 0.45) });
    }
}

/// The white shape behind the place one is in.
fn here_is(s: &mut Scene, r: Rect, page: f32) {
    let round = ROUND.min(r.h / 2.0);
    if s.c.edges {
        s.slab(r, round, s.c.ground);
        return s.p.ring(r, round, 3.0, s.c.hand);
    }
    let (right, bottom) = (r.right(), r.bottom());
    if page > 0.0 {
        let was = s.fade(page);
        let line = Outline::at(right, r.y - FOOT).round(right - FOOT, r.y, false).line(r.x + round, r.y).round(r.x, r.y + round, true);
        let line = line.line(r.x, bottom - round).round(r.x + round, bottom, false).line(right - FOOT, bottom).round(right, bottom + FOOT, true);
        // A little of it lies on the page, so there is never a line between them.
        s.p.outline(&line.line(right + 2.0, bottom + FOOT).line(right + 2.0, r.y - FOOT), s.c.ground);
        s.p.faint(was);
    }
    if page < 1.0 {
        let was = s.fade((1.0 - page) * 0.6);
        s.p.round(rect(r.x, r.y, r.w - 8.0, r.h), round, s.c.ground);
        s.p.faint(was);
    }
}

fn head(s: &mut Scene, r: Rect, n: usize, folded: bool) {
    let act = Act::Fold(n);
    let ink = s.c.ink;
    let words = s.p.words(&wide(NAMES[n]), Font { spacing: -0.01, ..PLAIN }, Some((r.w - 54.0, 1)));
    s.p.write(&words, r.x + 20.0, r.y + (r.h - words.h) / 2.0, ink);
    let over = s.over == Some(act);
    s.p.shape(if folded { UNFOLD } else { FOLD }, rect(0.0, 0.0, 20.0, 20.0), rect(r.right() - 30.0, r.y + (r.h - 14.0) / 2.0, 14.0, 14.0), false, ink);
    if over {
        s.stripe(rect(r.x + 20.0, r.y + (r.h - words.h) / 2.0 + words.baseline + 5.0, words.w, 2.0), ink);
    }
    s.show_focus(rect(r.x + 8.0, r.y, r.w - 16.0, r.h), act, ink);
    s.spot(r, act);
    s.hear_button(r, act, format!("{}, {}", NAMES[n], if folded { "closed" } else { "open" }), false);
}

fn line(s: &mut Scene, r: Rect, job: &Job, narrow: bool) {
    let left = if narrow { 10.0 } else { 18.0 };
    if job.act.is_some() && s.over == job.act {
        let was = s.fade(if s.c.edges { 0.0 } else { 0.14 });
        s.p.round(rect(r.x + if narrow { 2.0 } else { 8.0 }, r.y + (r.h - LINE) / 2.0, r.w - if narrow { 4.0 } else { 16.0 }, LINE), LINE / 2.0, s.c.hand);
        s.p.faint(was);
    }
    let size = if job.act.is_some_and(|act| s.is_pressed(act)) { 17.0 } else { 20.0 };
    s.sign(job.sign, r.x + left + 13.0 - size / 2.0, r.y + (r.h - size) / 2.0, size, job.act.is_none());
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
    if s.over == Some(act) && s.c.edges {
        s.stripe(rect(x, top + words.baseline + 5.0, words.w, 2.0), ink);
    }
    s.show_focus(rect(r.x + 8.0, r.y, r.w - 16.0, r.h), act, ink);
    s.spot(r, act);
    s.hear_button(r, act, job.words.clone(), false);
}

fn place(s: &mut Scene, r: Rect, spot: &Spot, act: Act, on: bool, narrow: bool) {
    let left = if narrow { 10.0 } else { 18.0 };
    if on && narrow {
        s.slab(rect(r.x + 2.0, r.y + 4.0, r.w - 4.0, r.h - 8.0), ROUND, s.c.ground);
    }
    s.icon(spot.icon, r.x + left + 1.0, r.y + (r.h - 24.0) / 2.0, 24.0);
    let x = r.x + left + 26.0 + if narrow { 8.0 } else { 12.0 };
    let words = s.p.words(&spot.name, PLAIN, Some((r.right() - x - 8.0, 1)));
    let top = r.y + (r.h - words.h) / 2.0;
    s.p.write(&words, x, top, s.c.ink);
    if s.over == Some(act) {
        s.stripe(rect(x, top + words.baseline + 5.0, words.w, 2.0), if s.c.edges { s.c.ink } else { s.c.hand });
    }
    s.show_target(rect(r.x + 8.0, r.y, r.w - 16.0, r.h), act);
    s.show_focus(rect(r.x + 8.0, r.y, r.w - 16.0, r.h), act, s.c.ink);
    s.spot(r, act);
    s.hear_button(r, act, plain(&spot.name), on);
}

/// In a narrow window it is two lines above the list: the places, and what can be done. Gives how tall they are.
pub fn rows(s: &mut Scene, pane: &Pane, i: usize, r: Rect) -> f32 {
    const TALL: f32 = 42.0;
    let all = rect(r.x + AIR / 2.0, r.y, r.w - AIR, TALL * 2.0 + 6.0);
    s.pane(all, 20.0, s.c.glass);
    let r = rect(all.x + 6.0, all.y + 3.0, all.w - 12.0, TALL * 2.0);
    s.room = r;
    s.p.clip(r);
    let wide_as = |s: &Scene, text: &[u16]| s.p.words(text, PLAIN, None).w + 10.0 + 26.0 + 8.0 + 11.0;
    // They always stand in the same order. The one you are in takes the last place if there is no room for all before it.
    let now = here(pane);
    let mut x = r.x + 2.0;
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
    let mut x = r.x + 2.0;
    for job in pane.card.jobs.iter().filter(|j| j.act.is_some()) {
        let w = wide_as(s, &wide(&job.words));
        if x + w > r.right() {
            break;
        }
        line(s, rect(x, r.y + TALL, w, TALL), job, true);
        x += w;
    }
    s.p.unclip();
    all.h + 8.0
}
