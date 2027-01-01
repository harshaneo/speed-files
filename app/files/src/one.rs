//! One by one: one of the files as big as there is room, and all of them small below it, like the frames of a film.

use crate::card::row_name;
use crate::draw::{EDGE, NAMED, Scene, number, plain};
use crate::glance::Glance;
use crate::items::picture;
use crate::{Act, Pane, about, say};
use speed_window::{Pictures, Rect, Role, Thing, rect, wide};

/// From one small frame to the next, and how big it is.
const STEP: f32 = 118.0;
const FRAME: (f32, f32) = (110.0, 84.0);
const STRIP: f32 = 104.0;

pub fn draw(s: &mut Scene, pane: &mut Pane, i: usize, r: Rect, step: f32, pictures: &Pictures, glance: &Glance) {
    let films = std::mem::take(&mut pane.films);
    if films.1.is_empty() {
        let say = if pane.page.rows.is_empty() { "" } else { "There is nothing to look at one by one here, only folders." };
        if !say.is_empty() {
            let words = s.p.words(&wide(say), NAMED, Some((r.w - EDGE * 2.0, 0)));
            s.p.write(&words, r.x + EDGE, r.y + 14.0, s.c.ink);
            s.hear_words(rect(r.x + EDGE, r.y + 14.0, words.w, words.h), say);
        }
        pane.films = films;
        return;
    }
    let films_of = &films.1;
    let at = films_of.partition_point(|&n| n < pane.held).min(films_of.len() - 1);
    let n = films_of[at];
    let (x, w) = (r.x + EDGE, r.w - EDGE * 2.0);
    let strip = if r.h < 260.0 { 0.0 } else { STRIP };
    let words_at = r.bottom() - strip - 46.0;

    let mut read = std::mem::take(&mut pane.read);
    about::look_inside(s, &about::Look { card: &pane.card, shape: pane.lay.shape, i, big: true, whole: 1.0 }, rect(x, r.y + 4.0, w, words_at - r.y - 8.0), (pictures, glance), &mut read, step);
    pane.read = read;

    let count = s.p.words(&wide(&format!("{} of {}", say::count(at + 1), say::count(films_of.len()))), NAMED, None);
    s.p.write(&count, x + w - count.w, words_at + 8.0, s.c.soft);
    let room = w - count.w - 24.0;
    let name = row_name(&pane.page, s.index, n);
    about::name(s, &name, NAMED, rect(x, words_at + 1.0, room, 40.0));
    s.hear_words(rect(x, words_at, w, 44.0), &format!("{}, {} of {}", plain(&name), at + 1, films_of.len()));
    if strip == 0.0 {
        pane.films = films;
        return;
    }

    // The small ones move along, so that the big one is in the middle of them.
    let all = films_of.len() as f32 * STEP - (STEP - FRAME.0);
    let goal = (at as f32 * STEP + FRAME.0 / 2.0 - w / 2.0).clamp(0.0, (all - w).max(0.0));
    let left = goal - pane.film_scroll;
    if left.abs() < 0.5 || !s.motion || pane.came.elapsed().as_millis() < 100 {
        pane.film_scroll = goal;
    } else {
        pane.film_scroll += left * (1.0 - (-step.max(0.004) * 18.0).exp());
        s.more = true;
    }
    let line = rect(x, r.bottom() - STRIP, w, FRAME.1);
    s.p.clip(line);
    let room = std::mem::replace(&mut s.room, line);
    s.inside = s.hear(line, None, number((i, "films")), Thing { role: Role::List, name: plain(&pane.page.title), ..Thing::default() });
    let from = (pane.film_scroll / STEP) as usize;
    for (k, &n) in films_of.iter().enumerate().skip(from).take((w / STEP) as usize + 2) {
        let act = Act::Row(i, n);
        let r = rect(x + k as f32 * STEP - pane.film_scroll, line.y, FRAME.0, FRAME.1);
        if k == at {
            s.p.round(r, 17.0, s.c.hand);
        } else if s.over == Some(act) {
            s.p.round(r, 17.0, s.c.hover);
            if s.c.edges {
                s.p.ring(r, 17.0, 2.0, s.c.ink);
            }
        }
        picture(s, pane, n, rect(r.x + 5.0, r.y + 5.0, r.w - 10.0, r.h - 10.0), 60.0, pictures);
        s.spot(r, act);
        let name = plain(&row_name(&pane.page, s.index, n));
        s.hear(r, Some(act), number((i, "film", &name)), Thing { role: Role::Row, name, on: Some(k == at), count: Some((k + 1, films_of.len())), ..Thing::default() });
    }
    s.inside = 0;
    s.room = room;
    s.p.unclip();
    // The ones before and after it are fetched already, so going on takes no time.
    for k in [at + 1, at.wrapping_sub(1)] {
        if let Some(&n) = films_of.get(k) {
            about::fetch(s, pane, n, w, pictures);
        }
    }
    pane.films = films;
}
