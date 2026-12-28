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

pub const WIDE: f32 = 276.0;
const SIDE: f32 = 20.0;

pub fn draw(s: &mut Scene, pane: &mut Pane, i: usize, area: Rect, pictures: &Pictures, glance: &Glance, step: f32) {
    s.p.fill(area, s.c.ground);
    if s.c.edges {
        s.p.fill(rect(area.x, area.y, 2.0, area.h), s.c.ink);
    }
    let (x, w) = (area.x + SIDE, area.w - SIDE * 2.0);
    let frame = rect(x, area.y + 18.0, w, (area.h * 0.46).clamp(120.0, 300.0));
    let mut read = std::mem::take(&mut pane.read);
    look_inside(s, pane, i, frame, (pictures, glance), &mut read, step, false);
    pane.read = read;

    let card = &pane.card;
    let mut y = frame.bottom() + 16.0;
    let title = s.p.words(&wide(&card.title), Font { size: 24.0, spacing: -0.01, line: 1.15 }, Some((w, 3)));
    s.p.write(&title, x, y, s.c.ink);
    s.hear_words(rect(x, y, w, title.h), &card.title);
    y += title.h + 12.0;
    let first = card.facts.iter().map(|f| s.p.words(&wide(f.0), PLAIN, None).w).fold(0.0, f32::max) + 16.0;
    for (what, fact) in &card.facts {
        let (a, b) = (s.p.words(&wide(what), PLAIN, None), s.p.words(&wide(fact), PLAIN, Some((w - first, 3))));
        if y + b.h > area.bottom() - 6.0 {
            return;
        }
        s.p.write(&a, x, y, s.c.soft);
        s.p.write(&b, x + first, y, s.c.ink);
        s.hear_words(rect(x, y, w, b.h), &format!("{what}: {fact}"));
        y += b.h + 7.0;
    }
    if !card.held {
        return;
    }
    // Everything else that can be done with it.
    y += 4.0;
    s.pen = s.c.ink;
    let mut buttons: Vec<(&str, Act, bool)> = Vec::new();
    if card.path.is_some() {
        buttons.push(("Show it big", Act::Big(i), false));
    }
    if card.can_tell {
        buttons.push(("Details", Act::To(i, Do::Details), card.about));
    }
    buttons.push(("More", Act::To(i, Do::More), false));
    let mut at = x;
    for (text, act, on) in buttons {
        let sign = s.sign_on(act);
        if at > x && at + s.plate_width(text, sign) > x + w {
            (at, y) = (x, y + TALL);
        }
        if y + TALL > area.bottom() {
            return;
        }
        at += s.plate(at, y, TALL, text, sign, act, on, w, s.c.panel) + GAP;
    }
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

/// A photo as it is, or its text, or the names of what is in it, always in the same frame.
#[expect(clippy::too_many_arguments)]
pub fn look_inside(s: &mut Scene, pane: &Pane, i: usize, r: Rect, (pictures, glance): (&Pictures, &Glance), read: &mut Reader, step: f32, big: bool) {
    if r.h < 60.0 || r.w < 60.0 {
        return;
    }
    read.has_frame();
    let card = &pane.card;
    // One by one shows it in the middle and at the side. The words are only in one of them, and a photo stays the big one.
    let twice = s.beside && pane.lay.shape == Shape::One;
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
        photo(s, r, want, pictures);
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
            let h = w * ph / pw;
            let to = rect(inner.x + (inner.w - w) / 2.0, inner.y + (inner.h - h) / 2.0, w, h);
            s.p.fill(inner, s.c.panel);
            s.p.picture(&picture, to);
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
    let figure = s.p.words(&wide(free), Font { size: 40.0, spacing: -0.02, line: 1.05 }, Some((inner.w - 12.0, 1)));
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
    const GAP: f32 = 6.0;
    let inner = read::frame(s, r, false);
    let (w, h) = ((inner.w - GAP) / 2.0, (inner.h - GAP) / 2.0);
    for (n, &id) in card.four.iter().enumerate() {
        let to = rect(inner.x + (n % 2) as f32 * (w + GAP), inner.y + (n / 2) as f32 * (h + GAP), w, h);
        let Some(want) = s.photo(id, w) else { continue };
        match pictures.get(&want) {
            Some(Some(picture)) => s.p.picture(&picture, to),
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
