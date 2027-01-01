//! What is in your hand: a look into it, its name, and what there is to know. With nothing in the hand it is about the place.

use crate::card::Card;
use crate::draw::{GAP, NAMED, PLAIN, SMALL, Scene, TALL};
use crate::glance::Glance;
use crate::hands::Do;
use crate::items::name_field;
use crate::read::{self, Reader, Text};
use crate::shape::Shape;
use crate::{Act, Pane, say};
use speed_window::{Font, Pictures, Rect, Want, rect, wide};

/// How wide the reel is, and the air between it and the page.
pub const WIDE: f32 = 250.0;
pub const BESIDE: f32 = 22.0;
/// The air inside the plate with what is known, and how round that is.
const SIDE: f32 = 16.0;
const ROUND: f32 = 20.0;

/// What is known of it, on a plate of thin glass: how tall that is, or drawn with its top at `y`.
fn plate(s: &mut Scene, pane: &Pane, i: usize, (x, y, w): (f32, f32, f32), most: f32, draw: bool) -> f32 {
    let card = &pane.card;
    let (left, inner) = (x + SIDE, w - SIDE * 2.0);
    let mut at = y + 14.0;
    let title = s.p.words(&wide(&card.title), Font { size: 20.0, spacing: -0.01, line: 1.18 }, Some((inner, 3)));
    if draw {
        s.p.write(&title, left, at, s.c.ink);
        s.hear_words(rect(left, at, inner, title.h), &card.title);
    }
    at += title.h + 8.0;
    for (what, fact) in &card.facts {
        let a = s.p.words(&wide(what), PLAIN, None);
        let b = s.p.words(&wide(fact), PLAIN, Some((inner - a.w - 14.0, 3)));
        if at + b.h > y + most - 8.0 {
            break;
        }
        if draw {
            s.p.write(&a, left, at, s.c.soft);
            // What it is stands at the other side. More than one line starts where the first one does.
            let to = if b.lines > 1 { left + a.w + 14.0 } else { left + inner - b.w };
            s.p.write(&b, to, at, s.c.ink);
            s.hear_words(rect(left, at, inner, b.h), &format!("{what}: {fact}"));
        }
        at += b.h + 5.0;
    }
    if card.held {
        // Everything else that can be done with it.
        let mut buttons: Vec<(&str, Act, bool)> = Vec::new();
        if card.path.is_some() {
            buttons.push(("See it big", Act::Big(i), false));
        }
        if card.can_tell {
            buttons.push(("Details", Act::To(i, Do::Details), card.about));
        }
        buttons.push(("More", Act::To(i, Do::More), false));
        let (mut to, mut line) = (left, at + 4.0);
        s.pen = s.c.ink;
        for (text, act, on) in buttons {
            let sign = s.sign_on(act);
            let wide_as = s.plate_width(text, sign);
            if to > left && to + wide_as > left + inner {
                (to, line) = (left, line + TALL);
            }
            if line + TALL > y + most {
                break;
            }
            if draw {
                s.plate(to, line, TALL, text, sign, act, on, inner, s.c.panel);
            }
            to += wide_as + GAP;
            at = line + TALL;
        }
    }
    (at + 10.0 - y).min(most)
}

/// How tall the reel is, and what stands below it, in this much room.
pub fn split(s: &mut Scene, pane: &Pane, i: usize, area: Rect) -> (Rect, Rect) {
    let facts = plate(s, pane, i, (area.x, 0.0, area.w), (area.h - 15.0 - 240.0).max(80.0), false);
    let reel = (area.h - facts - 15.0).clamp(160.0, 460.0);
    (rect(area.x, area.y, area.w, reel), rect(area.x, area.y + reel + 15.0, area.w, facts))
}

/// `turn` is how far the reel still has to go: the words come from where the thing comes from.
pub fn draw(s: &mut Scene, pane: &Pane, i: usize, r: Rect, turn: f32) {
    let page = s.c;
    s.pane(r, ROUND, page.thin);
    s.c = page.on_sky();
    s.on_sky = true;
    let turn = turn.clamp(-1.0, 1.0);
    s.p.clip(r);
    let was = s.fade(1.0 - turn.abs() * 0.85);
    plate(s, pane, i, (r.x, r.y + turn * 22.0, r.w), r.h + 1.0, true);
    s.p.faint(was);
    s.p.unclip();
    (s.c, s.on_sky) = (page, false);
}

/// So big a picture is asked for, and shown as soon as it is there.
pub fn fetch(s: &mut Scene, pane: &Pane, n: usize, w: f32, pictures: &Pictures) {
    if let Some(row) = pane.page.rows.get(n).filter(|r| r.extra.is_none())
        && let Some(want) = s.photo(row.id, w)
        && pictures.get(&want).is_none()
    {
        s.wants.push(want);
    }
}

/// What is to be seen, and how.
pub struct Look<'a> {
    pub card: &'a Card,
    /// How the list beside it looks.
    pub shape: Shape,
    /// The side it is on.
    pub i: usize,
    pub big: bool,
    /// How much of a photo has to be there: 0 fills the frame with it, 1 shows all of it.
    pub whole: f32,
}

/// A photo as it is, or its text, or the names of what is in it, always in the same frame.
pub fn look_inside(s: &mut Scene, look: &Look, r: Rect, (pictures, glance): (&Pictures, &Glance), read: &mut Reader, step: f32) {
    if r.h < 24.0 || r.w < 24.0 {
        return;
    }
    if !s.framed {
        // The frame lies over what it holds, so that its corners are round inside as well.
        s.framed = true;
        let thick = if r.w < 200.0 { 8.0 } else { 11.0 };
        look_inside(s, look, rect(r.x + thick, r.y + thick, r.w - thick * 2.0, r.h - thick * 2.0), (pictures, glance), read, step);
        s.framed = false;
        return read::edge(s, r, thick);
    }
    let Look { card, shape, i, big, whole } = look;
    let (i, big) = (*i, *big);
    read.has_frame();
    // One by one shows it in the middle and at the side. The words are only in one of them, and a photo stays the big one.
    let twice = s.beside && *shape == Shape::One;
    if let Some(path) = card.path.as_ref().filter(|_| card.about && (!twice || big != card.photo.is_some())) {
        match glance.details(path, card.time) {
            None => _ = read::frame(s, r, false),
            Some(details) => read.draw(s, i, r, &Text { path, time: card.time ^ 1, name: &card.title, lines: &details.lines, end: None, sentences: true, words: &[] }, step),
        }
        return;
    }
    // A press on it shows it as big as the window.
    if !big && card.held {
        s.spot(r, Act::Big(i));
    }
    if let Some(want) = card.photo.and_then(|id| s.photo(id, r.w)).or_else(|| card.picture.clone().map(|(path, time)| s.picture(path, time, r.w))) {
        show(s, r, want, pictures, if card.full { 1.0 } else { *whole });
        return;
    }
    if let Some(icon) = card.icon.filter(|_| twice && !big) {
        let inner = read::frame(s, r, false);
        let art = (inner.w * 0.7).min(inner.h - 24.0).max(24.0);
        return s.icon(icon, inner.x + (inner.w - art) / 2.0, inner.y + (inner.h - art) / 2.0, art);
    }
    if let Some((part, free)) = &card.tank {
        return tank(s, r, *part, free);
    }
    let known = card.read.as_ref().map(|(path, time)| glance.get(path, *time));
    if let Some(Some(start)) = &known
        && !start.lines.is_empty()
    {
        let end = start.cut.then(|| "This is only the start. Open it to read on.".into());
        let path = card.path.as_deref().unwrap_or_default();
        return read.draw(s, i, r, &Text { path, time: card.time, name: &card.title, lines: &start.lines, end, sentences: true, words: &card.words }, step);
    }
    if known.as_ref().is_some_and(|k| k.is_none()) {
        read::frame(s, r, false); // it is being read
    } else if big && !card.lines.is_empty() {
        let path = card.path.as_deref().unwrap_or_default();
        read.draw(s, i, r, &Text { path, time: card.time, name: &card.title, lines: &card.lines, end: card.rest.clone(), sentences: false, words: &[] }, step);
    } else if !card.four.is_empty() {
        four(s, r, card, pictures);
    } else if !card.few.is_empty() {
        few(s, r, card);
    } else if let Some(icon) = card.icon {
        // Nothing to see inside, so it is the drawing of what it is, and why.
        let inner = read::frame(s, r, false);
        let words = s.p.words(&wide(if known.is_some() { "Nothing to read in it." } else { card.none }), SMALL, Some((inner.w - 24.0, 3)));
        let art = (inner.h - words.h - 40.0).min(inner.w * 0.7).min(200.0);
        let top = inner.y + (inner.h - words.h - 10.0 - art.max(0.0)) / 2.0;
        if art > 30.0 {
            s.icon(icon, inner.x + (inner.w - art) / 2.0, top, art);
        }
        s.p.write(&words, inner.x + (inner.w - words.w) / 2.0, top + art.max(0.0) + 10.0, s.c.paper_soft);
    } else {
        read::only_say(s, r, card.none);
    }
}

/// Gives where the photo itself is, if there is one already.
pub fn photo(s: &mut Scene, r: Rect, want: Want, pictures: &Pictures) -> Option<Rect> {
    s.framed = true;
    let to = show(s, rect(r.x + 11.0, r.y + 11.0, r.w - 22.0, r.h - 22.0), want, pictures, 1.0);
    s.framed = false;
    read::edge(s, r, 11.0);
    to
}

fn show(s: &mut Scene, r: Rect, want: Want, pictures: &Pictures, whole: f32) -> Option<Rect> {
    let mut got = pictures.get(&want);
    let mut stretch = 1.5;
    if got.is_none() {
        // Until it is there, a smaller one takes its place.
        got = [1024, 256, 96].into_iter().filter(|&size| size < want.size).find_map(|size| pictures.get(&Want { size, ..want.clone() }).filter(Option::is_some).map(|p| (size, p))).map(|(size, p)| {
            if p.as_ref().is_some_and(|p| p.width.max(p.height) >= size) {
                stretch = f32::MAX; // it was made smaller, so there is more to come
            }
            p
        });
        s.wants.push(want);
    }
    match got {
        None => _ = read::frame(s, r, false),
        Some(None) => read::only_say(s, r, "No preview for this one."),
        Some(Some(picture)) => {
            let (pw, ph) = (picture.width as f32, picture.height as f32);
            // As wide as there is room, always whole, and never blown up beyond what it has.
            let inner = read::frame(s, r, false);
            let w = inner.w.min(inner.h * pw / ph).min(pw / s.p.scale() * stretch);
            // In the small frame it fills all of it, and a little of it stays outside. On the way both are mixed.
            let full = inner.w.max(inner.h * pw / ph);
            let w = if full < pw / s.p.scale() * 2.0 { full + (w - full) * whole } else { w };
            let h = w * ph / pw;
            let to = rect(inner.x + (inner.w - w) / 2.0, inner.y + (inner.h - h) / 2.0, w, h);
            s.p.fill(inner, s.c.panel);
            s.p.clip(inner);
            s.p.picture(&picture, to);
            s.p.unclip();
            s.hear_words(to, "A look at it");
            return Some(to);
        }
    }
    None
}

/// A drive fills up like a tank.
fn tank(s: &mut Scene, r: Rect, part: f32, free: &str) {
    let inner = read::frame(s, r, false);
    let level = rect(inner.x, inner.bottom() - inner.h * part, inner.w, inner.h * part);
    let fill = crate::draw::fills(&s.c, part);
    s.p.fill(level, fill);
    let figure = s.p.words(&wide(free), Font { size: if inner.w > 400.0 { 64.0 } else { 36.0 }, spacing: -0.02, line: 1.05 }, Some((inner.w - 12.0, 1)));
    let word = s.p.words(&wide("free"), NAMED, None);
    let top = inner.y + 14.0;
    // The words change colour exactly where the tank begins.
    for (clip, ink) in [(rect(inner.x, inner.y, inner.w, inner.h - level.h), s.c.paper_ink), (level, s.c.on)] {
        s.p.clip(clip);
        s.p.write(&figure, inner.x + (inner.w - figure.w) / 2.0, top, ink);
        s.p.write(&word, inner.x + (inner.w - word.w) / 2.0, top + figure.h, ink);
        s.p.unclip();
    }
    s.hear_words(inner, &format!("{free} free"));
}

/// The names of the first things, with what they are.
fn few(s: &mut Scene, r: Rect, card: &Card) {
    const LINE: f32 = 28.0;
    let inner = read::frame(s, r, false);
    let fits = ((inner.h - 16.0) / LINE).max(1.0) as usize;
    let all = card.lines.len() + if card.rest.is_some() { 1 } else { 0 };
    let shown = if all > fits.min(card.few.len()) { fits.saturating_sub(1).min(card.few.len()) } else { all };
    let mut y = inner.y + 8.0;
    for (icon, name) in &card.few[..shown.min(card.few.len())] {
        s.icon(*icon, inner.x + 10.0, y + 2.0, 24.0);
        let words = s.p.words(&wide(name), PLAIN, Some((inner.w - 52.0, 1)));
        s.p.write(&words, inner.x + 43.0, y + (LINE - words.h) / 2.0, s.c.paper_ink);
        s.hear_words(rect(inner.x, y, inner.w, LINE), name);
        y += LINE;
    }
    if all > shown {
        let more = if card.rest.is_some() { "And many more".to_string() } else { format!("And {} more", say::count(all - shown)) };
        let words = s.p.words(&wide(&more), PLAIN, Some((inner.w - 52.0, 1)));
        s.p.write(&words, inner.x + 43.0, y + (LINE - words.h) / 2.0, s.c.paper_soft);
    }
}

/// Four photos say more than their names.
fn four(s: &mut Scene, r: Rect, card: &Card, pictures: &Pictures) {
    const GAP: f32 = 8.0;
    let inner = read::frame(s, r, false);
    let inner = rect(inner.x + GAP * 1.5, inner.y + GAP * 1.5, inner.w - GAP * 3.0, inner.h - GAP * 3.0);
    let (w, h) = ((inner.w - GAP) / 2.0, (inner.h - GAP) / 2.0);
    for (n, &id) in card.four.iter().enumerate() {
        let to = rect(inner.x + (n % 2) as f32 * (w + GAP), inner.y + (n / 2) as f32 * (h + GAP), w, h);
        let Some(want) = s.photo(id, w) else { continue };
        match pictures.get(&want) {
            Some(Some(picture)) => s.p.picture_round(&picture, to, 12.0),
            Some(None) => s.icon(crate::kinds::file(crate::kinds::Kind::Photo), to.x + (w - 48.0) / 2.0, to.y + (h - 48.0) / 2.0, 48.0),
            None => s.wants.push(want),
        }
    }
    s.hear_words(inner, "Photos in it");
}

/// The name, or the field to change it. Used where there is only one thing on the page.
pub fn name(s: &mut Scene, text: &[u16], font: Font, r: Rect) -> f32 {
    if s.hands.naming.is_some() {
        name_field(s, font, rect(r.x + 6.0, r.y + 3.0, r.w - 12.0, r.h - 6.0));
        return r.w;
    }
    let words = s.p.words(text, font, Some((r.w, 1)));
    s.p.write(&words, r.x, r.y + (r.h - words.h) / 2.0, s.c.ink);
    words.w
}
