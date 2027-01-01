//! Your things: the name of the place, how they are sorted and shown, and the things themselves as tiles, as a list or big.

use crate::compare::{Wish, names_of};
use crate::card::{icon_of, icon_of_place, row_name};
use crate::draw::{ARROW, EDGE, NEW, PLAIN, SMALL, Scene, TALL, can_turn, ease, fills, label, mix, number, plain, scroll_bar, used};
use crate::glance::Glance;
use crate::hands::Do;
use crate::kinds::{self, Kind};
use crate::page::{self, Body, HOW_FAR, Place, SINCE, SIZES, SOUGHT, Sort, WHERE};
use crate::shape::{INSET, Lay, Shape};
use crate::{Act, Pane, one, say};
use speed_base::index::{FOLDER, HIDDEN};
use speed_change::Path;
use speed_window::{Cast, Colour, Font, Pictures, Rect, Role, Thing, Words, rect, wide};
use std::ops::Range;

type Buttons = Vec<(String, Act, bool)>;

const WAYS: f32 = 18.0;

/// The words that open the dialog about what is slow.
pub const SLOW: &str = "What takes so long?";

/// The ways to sort, the ways to see it, and what else belongs to the whole page.
fn ways(pane: &Pane, i: usize) -> [Buttons; 3] {
    let page = &pane.page;
    let (mut sorts, mut shapes, mut more) = (Vec::new(), Vec::new(), Vec::new());
    // What starts like a typed address stands by its name.
    let gone = matches!(pane.place, Place::Gone(_)) || matches!(pane.place, Place::Versions(_) | Place::Happened(_)) && !pane.finding();
    if page.body == Body::List && !gone && (!matches!(pane.place, Place::Grown(_)) || pane.finding()) && (page.sifts || !pane.finding()) {
        let now = pane.sorted_by();
        if pane.finding() {
            sorts.push((Sort::Best.says().into(), Act::Sort(i, Sort::Best), now == Sort::Best));
        }
        // The biggest files stand by their size, or it would be another page. Files that are the same stand together.
        // The one it is sorted by says which way round, and pressed once more it turns.
        let button = |by: Sort| if now.base() == by { (now.says().into(), Act::Sort(i, by), true) } else { (by.says().into(), Act::Sort(i, by), false) };
        if matches!(pane.place, Place::Hollow(_)) && !pane.finding() {
            sorts.extend([Sort::Newest, Sort::Name].map(button));
        } else if !matches!(pane.place, Place::Biggest(_) | Place::Twice(_) | Place::Best(_) | Place::Compare(..)) || pane.finding() {
            sorts.extend([Sort::Newest, Sort::Name, Sort::Biggest, Sort::Kind].map(button));
        }
    }
    if !matches!(page.body, Body::Empty(_)) {
        shapes = Shape::ALL.into_iter().filter(|&s| s != Shape::One || (page.body == Body::List && !gone)).map(|s| (s.name().into(), Act::Shape(i, s), pane.lay.shape == s)).collect();
    }
    if matches!(pane.place, Place::Versions(_)) && !pane.finding() {
        more.push((crate::older::ABOUT.into(), Act::For(i, Do::AboutVersions), false));
    }
    if matches!(pane.place, Place::Gone(_)) {
        more.push(("What this page remembers".into(), Act::For(i, Do::Memory), false));
        more.push(("The safety net".into(), Act::For(i, Do::Net), false));
        more.push(("Look further back".into(), Act::For(i, Do::Further), false));
    }
    if matches!(pane.place, Place::Happened(_)) && !pane.finding() {
        let filter = pane.filter;
        more.push((SOUGHT.iter().find(|k| k.0 == filter.kind).map_or("", |k| k.1).into(), Act::Sift(i, 0), filter.kind.is_some()));
        more.push((SINCE.iter().find(|t| t.0 == filter.time).map_or("", |t| t.1).into(), Act::Sift(i, 1), filter.time.is_some()));
        more.push((crate::happened::HOW.into(), Act::For(i, Do::AboutHappened), false));
    }
    if matches!(pane.place, Place::Grown(_)) && !pane.finding() {
        let time = pane.filter.time;
        more.push((SINCE.iter().find(|t| t.0 == time).map_or("", |t| t.1).into(), Act::Sift(i, 1), time.is_some()));
        more.push((crate::clean::CLEAN.into(), Act::For(i, Do::Clean), false));
    }
    if page.sifts {
        let filter = pane.filter;
        let kind = SOUGHT.iter().find(|k| k.0 == filter.kind).map_or("", |k| k.1);
        let time = SINCE.iter().find(|t| t.0 == filter.time).map_or("", |t| t.1);
        if matches!(pane.place, Place::Twice(_) | Place::Best(_)) && !pane.finding() {
            if matches!(pane.place, Place::Best(_)) {
                more.push((crate::best::HOW.into(), Act::For(i, Do::Why), false));
            }
            if page.body == Body::List {
                more.push(("Pick the extra ones".into(), Act::For(i, Do::PickExtra), false));
            }
            more.push((kind.into(), Act::Sift(i, 0), filter.kind.is_some()));
            if page.is_looking() && pane.came.elapsed().as_secs() >= 2 {
                more.push((SLOW.into(), Act::For(i, Do::Slow), false));
            }
            return [sorts, shapes, more];
        }
        more.push((kind.into(), Act::Sift(i, 0), filter.kind.is_some()));
        more.push((time.into(), Act::Sift(i, 1), filter.time.is_some()));
        // Among the biggest ones nobody needs to ask for big ones, and very few files that can be read are big.
        if !matches!(pane.place, Place::Biggest(_)) && !filter.inside {
            more.push((SIZES.iter().find(|s| s.0 == filter.size).map_or("", |s| s.1).into(), Act::Sift(i, 4), filter.size > 0));
        }
        if pane.finding() {
            more.push((WHERE[filter.inside as usize].1.into(), Act::Sift(i, 2), filter.inside));
            if matches!(pane.place, Place::At(_)) && page.from().is_none() && crate::elsewhere::key(&pane.place).is_none() {
                more.push((HOW_FAR[filter.here as usize].1.into(), Act::Sift(i, 3), filter.here));
            }
            if let Some(asked) = pane.asked() {
                let kept = page.spots.iter().any(|s| s.search.as_ref().is_some_and(|s| s.is_like(&asked)));
                more.push((if kept { "Kept on the side" } else { "Keep this search" }.into(), Act::For(i, Do::KeepSearch), kept));
            }
        }
    }
    if let Some(look) = &page.compared {
        // Before everything was compared nobody can say what is to be done.
        if look.is_over() && page.body == Body::List {
            let [a, b] = names_of(&look.asked.sides).map(|name| say::cut(&name, 24));
            more.push((format!("Make {b} like {a}"), Act::For(i, Do::Same(Wish::Like(1))), false));
            more.push((format!("Make {a} like {b}"), Act::For(i, Do::Same(Wish::Like(0))), false));
            more.push(("Give both everything".into(), Act::For(i, Do::Same(Wish::Both)), false));
        }
        if !look.found().gone {
            more.push(("Compare every byte".into(), Act::For(i, Do::Every), look.asked.every));
        }
    } else if matches!(pane.place, Place::Hollow(_)) && !pane.finding() && page.body == Body::List {
        more.push(("Pick all of them".into(), Act::For(i, Do::PickAll), false));
    }
    if page.is_looking() && pane.came.elapsed().as_secs() >= 2 {
        more.push((SLOW.into(), Act::For(i, Do::Slow), false));
    }
    if page.unseen > 0 {
        more.push((format!("Show {} hidden", say::count(page.unseen)), Act::For(i, Do::Hidden(true)), false));
    } else if page.hidden && !pane.finding() && matches!(pane.place, Place::At(_)) {
        more.push(("Leave hidden things out".into(), Act::For(i, Do::Hidden(false)), false));
    }
    [sorts, shapes, more]
}

/// The top of a page. It scrolls away with the list.
struct Title {
    name: Words,
    about: Words,
    pic: f32,
    above: f32,
    /// Where the name starts, from the top.
    at: f32,
    ways: Vec<(f32, f32, (String, Act, bool))>,
    tall: f32,
}

impl Title {
    fn new(s: &Scene, pane: &Pane, i: usize, w: f32, small: bool) -> Title {
        let (pic, above, big) = if small { (44.0, 8.0, 26.0) } else { (52.0, 12.0, 31.0) };
        let most = (w - EDGE * 2.0 - pic - 16.0).max(80.0);
        let font = Font { size: big, spacing: -0.02, line: 1.0 };
        let text = &pane.page.title;
        // A long name gets smaller letters before it goes on in the next line.
        let mut name = s.p.words(text, font, Some((most, 1)));
        for size in [big, big * 0.84, big * 0.7] {
            let one = s.p.words(text, Font { size, ..font }, None);
            if one.w <= most {
                name = one;
                break;
            }
            name = s.p.words(text, Font { size, line: 1.1, ..font }, Some((most, 2)));
        }
        let about = s.p.words(&wide(&pane.page.about), PLAIN, Some((most, 2)));
        let words = name.h + if pane.page.about.is_empty() { 0.0 } else { 3.0 + about.h };
        let tall = words.max(pic);
        let at = above + (tall - words) / 2.0;

        // On the left how it is sorted, on the right how it is shown. If they do not fit side by side, they go on below.
        let [sorts, shapes, more] = ways(pane, i);
        let (left, right) = (EDGE, w - EDGE);
        let room = |b: &(String, Act, bool)| match b.1 {
            // What does something is a button. What only sorts or sifts stays a word.
            Act::For(..) => s.plate_width(&b.0, s.sign_on(b.1)),
            _ => s.width(&b.0).max(24.0) + if can_turn(b.1, b.2) { ARROW } else { 0.0 },
        };
        let wide_as = |all: &Buttons| all.iter().map(|b| room(b) + WAYS).sum::<f32>() - WAYS;
        let mut y = above + tall + 4.0;
        let mut ways = Vec::new();
        let mut line = |buttons: Buttons, mut x: f32, y: &mut f32| {
            for button in buttons {
                let w = room(&button);
                if x > left && x + w > right {
                    (x, *y) = (left, *y + TALL);
                }
                ways.push((x, *y, button));
                x += w + WAYS;
            }
            x
        };
        let (a, b) = (wide_as(&sorts), wide_as(&shapes));
        let any = !sorts.is_empty() || !shapes.is_empty();
        if shapes.is_empty() || a.max(0.0) + 28.0 + b <= right - left {
            line(sorts, left, &mut y);
            line(shapes, right - b, &mut y);
        } else {
            let x = line(sorts, left, &mut y);
            line(shapes, if x + 10.0 + b > right { right + 1.0 } else { x + 10.0 }, &mut y);
        }
        if any {
            y += TALL;
        }
        if !more.is_empty() {
            line(more, left, &mut y);
            y += TALL;
        }
        Title { name, about, pic, above, at, ways, tall: y + 8.0 }
    }

    fn draw(&self, s: &mut Scene, pane: &Pane, area: Rect, y: f32, aside: bool) {
        let icon = icon_of_place(pane, s.index);
        let left = area.x + EDGE;
        s.icon(icon, left, y + self.above, self.pic);
        let (x, top) = (left + self.pic + 16.0, y + self.at);
        s.p.write(&self.name, x - self.name.air().clamp(-4.0, 4.0), top, if aside { s.c.soft } else { s.c.ink });
        s.hear_words(rect(x, top, self.name.w, self.name.h), &plain(&pane.page.title));
        if !pane.page.about.is_empty() {
            let top = top + self.name.h + 3.0;
            s.p.write(&self.about, x, top, s.c.ink);
            s.hear_words(rect(x, top, self.about.w, self.about.h), &pane.page.about);
        }
        s.pen = s.c.ink;
        for (x, at, (text, act, on)) in &self.ways {
            if let Act::For(..) = act {
                s.plate(area.x + x, y + at, TALL, text, s.sign_on(*act), *act, *on, area.w - EDGE * 2.0, s.c.panel);
                continue;
            }
            let w = s.button(area.x + x, y + at, TALL, &wide(text), *act, *on, area.w - EDGE * 2.0);
            if can_turn(*act, *on) {
                // A small arrow in the air behind the word: down is as always, up is the other way round.
                let (x, y) = (area.x + x + w + 5.0, y + at + TALL / 2.0 - 2.0);
                let (from, to) = if pane.sorted_by().is_turned() { (y + 5.0, y) } else { (y, y + 5.0) };
                s.p.patch(&[[x, from], [x + 10.0, from], [x + 5.0, to]], s.pen);
            }
        }
    }
}

#[expect(clippy::too_many_arguments)]
pub fn draw_pane(s: &mut Scene, pane: &mut Pane, i: usize, area: Rect, step: f32, aside: bool, small: bool, pictures: &Pictures, glance: &Glance) {
    s.spot(area, Act::Pane(i));
    let rows = pane.page.rows.len();
    let title = Title::new(s, pane, i, area.w, small || area.w < 440.0);
    let was = (pane.lay.cols, pane.lay.w);
    pane.lay = Lay::new(pane.lay.shape, &pane.page.groups, rows, area.w, title.tall + 4.0);
    // When the window gets another size, what is in the hand stays in view.
    let at = pane.row_top(pane.held) - pane.scroll;
    pane.show |= rows > 0 && pane.touched && (was != (pane.lay.cols, pane.lay.w) || pane.view > area.h + 1.0) && at + pane.lay.h > 0.0 && at < pane.view;
    (pane.area, pane.view, pane.tall) = (area, area.h, pane.lay.tall);
    pane.held = pane.held.min(rows.saturating_sub(1));

    if pane.lay.shape == Shape::One {
        (pane.scroll, pane.goal, pane.tall) = (0.0, 0.0, 0.0);
        title.draw(s, pane, area, area.y, aside);
        let top = area.y + title.tall;
        return one::draw(s, pane, i, rect(area.x, top, area.w, area.bottom() - top), step, pictures, glance);
    }
    if std::mem::take(&mut pane.show) && rows > 0 {
        if pane.touched {
            pane.show_row(pane.held);
        }
        if pane.came.elapsed().as_millis() < 100 {
            pane.scroll = pane.goal;
        }
    }
    pane.scroll = pane.scroll.min((pane.tall - pane.view).max(0.0));

    let base = area.y - pane.scroll;
    if title.tall > pane.scroll {
        title.draw(s, pane, area, base, aside);
    }
    if let Body::Empty(words) = pane.page.body
        && !words.is_empty()
    {
        let words_at = s.p.words(&wide(words), Font { size: 22.0, spacing: -0.005, line: 1.25 }, Some((area.w - EDGE * 2.0, 0)));
        s.p.write(&words_at, area.x + EDGE, base + title.tall + 14.0, s.c.ink);
        s.hear_words(rect(area.x + EDGE, base + title.tall + 14.0, words_at.w, words_at.h), words);
    }
    if rows == 0 {
        return;
    }

    let page = &pane.page;
    s.inside = s.hear(area, None, number((i, "list", &page.title)), Thing { role: Role::List, name: plain(&page.title), ..Thing::default() });
    let (from, to) = (pane.scroll, pane.scroll + area.h);
    let lay = &pane.lay;
    let first = lay.blocks.partition_point(|b| b.top <= from).saturating_sub(1);
    // On this page, as it stands now. When it is sorted another way, the things go to their new places.
    let place = number((pane.came, lay.shape, lay.cols, lay.w.to_bits(), i));
    // A page that comes up moves in a little.
    let t = pane.came.elapsed().as_secs_f32();
    let come = if s.motion && t < 0.6 { 30.0 * (1.0 + t * 11.0) * (-t * 11.0).exp() } else { 0.0 };
    s.more |= come > 0.0;
    let base = base + come;
    let held = if pane.holds() && !pane.picking && pane.picked.len() < 2 { Some(pane.held) } else { None };
    let at_home = |n: usize| { let (x, y) = lay.spot(n); rect(x, y, lay.w, lay.h) };
    // What is under the mouse, and under what is in the hand.
    if let Some(Act::Row(p, n) | Act::Check(p, n)) = s.over
        && p == i
        && n < rows
        && Some(n) != held
    {
        let to = s.glide(("over", i), place, at_home(n));
        let r = rect(area.x + to.x, base + to.y, to.w, to.h);
        s.p.round(r, round_of(r), s.c.hover);
        if s.c.edges {
            s.p.ring(r, round_of(r), 2.0, s.c.ink);
        }
    }
    let mut seen: Vec<(usize, Rect)> = Vec::new();
    for (g, block) in lay.blocks.iter().enumerate().skip(first).take_while(|b| b.1.top < to) {
        if block.first > block.top && block.top + 40.0 > from {
            heading(s, pane, i, g, block.to - block.from, area, base + block.top);
        }
        for n in lay.seen(block, from, to) {
            // By its name, so it is the same thing in every order.
            let row = page.rows[n];
            let to = at_home(n);
            let now = s.glide(("row", i, row.id, row.extra), place, to);
            seen.push((n, rect(area.x + now.x, base + now.y, to.w, to.h)));
        }
    }
    for &(n, r) in &seen {
        item(s, pane, i, n, r, aside, pictures, held == Some(n), false);
    }
    // The one shape for what is in the hand. It goes over to the next thing, and words are light exactly where it is.
    if let Some(held) = held {
        let goal = seen.iter().find(|r| r.0 == held).map_or_else(|| { let to = at_home(held); rect(area.x + to.x, base + to.y, to.w, to.h) }, |r| r.1);
        let to = s.glide(("held", i), place, rect(goal.x - area.x, goal.y - base, goal.w, goal.h));
        let r = rect(area.x + to.x, base + to.y, to.w, to.h);
        if r.bottom() > area.y - 40.0 && r.y < area.bottom() + 40.0 {
            let ground = if aside { s.c.rest } else { s.c.hand };
            if !aside && !s.c.edges {
                s.p.cast(r, round_of(r), Cast { blur: 20.0, down: 8.0, colour: s.c.hand, part: 0.42, inside: false });
                s.p.cast(r, round_of(r), Cast { blur: 5.0, down: 2.5, colour: s.c.paper_ink, part: 0.25, inside: false });
            }
            s.p.round(r, round_of(r), ground);
            if aside && s.c.edges {
                s.p.ring(r, round_of(r), 2.0, s.c.ink);
            }
            s.p.clip(r);
            let mute = std::mem::replace(&mut s.mute, true);
            for &(n, at) in seen.iter().filter(|(_, at)| at.y < r.bottom() && at.bottom() > r.y && at.x < r.right() && at.right() > r.x) {
                item(s, pane, i, n, at, aside, pictures, held == n, true);
            }
            s.mute = mute;
            s.p.unclip();
        }
    }
    s.inside = 0;
    if pane.tall > pane.view + 1.0 {
        let (top, tall) = pane.handle();
        scroll_bar(s, Act::Bar(i), area.right() - 12.0, top, tall, rect(area.right() - 18.0, area.y, 18.0, area.h));
    }
}

/// The name of a group, how much is in it, and its line.
fn heading(s: &mut Scene, pane: &Pane, i: usize, g: usize, count: usize, area: Rect, y: f32) {
    let act = Act::Day(i, g);
    let group = &pane.page.groups[g];
    let (x, w) = (area.x + INSET, area.w - INSET * 2.0);
    let words = s.p.words(&wide(&group.name), Font { size: 18.5, ..PLAIN }, Some((w - 80.0, 1)));
    let top = y + 5.0;
    s.p.write(&words, x, top, s.c.ink);
    let many = s.p.words(&wide(&say::count(count)), SMALL, None);
    s.p.write(&many, x + words.w + 10.0, top + words.baseline - many.baseline, s.c.soft);
    s.stripe(rect(x, y + 37.5, w, 2.5), if s.c.edges { s.c.ink } else { s.c.hand });
    if pane.page.groups.len() > 1 {
        let r = rect(x - 4.0, y, words.w + many.w + 18.0, 37.0);
        if s.over == Some(act) {
            s.stripe(rect(x, top + words.baseline + 5.0, words.w, 2.0), s.c.ink);
        }
        s.show_focus(r, act, s.c.ink);
        s.spot(r, act);
        s.hear_button(r, act, group.name.clone(), false);
    } else {
        s.hear_words(rect(x, y, words.w, 37.0), &group.name);
    }
}

/// How round the shape behind a thing is.
fn round_of(r: Rect) -> f32 {
    17f32.min(r.h / 2.0).min(r.w / 2.0)
}

/// How one thing looks right now.
#[derive(Clone, Copy)]
struct Look {
    ink: Colour,
    soft: Colour,
    /// What is under it.
    under: Colour,
    held: bool,
}

/// Where the typed words are in a name.
fn hits(name: &[u16], typed: &[u16]) -> Vec<Range<usize>> {
    let low = |text: &[u16]| -> Vec<u16> {
        let one = |&c: &u16| char::from_u32(c as u32).and_then(|c| c.to_lowercase().next()).map_or(c, |c| u16::try_from(c as u32).unwrap_or(32));
        text.iter().map(one).collect()
    };
    let (name, typed) = (low(name), low(typed));
    let words = typed.split(|&c| c == 32).filter(|w| !w.is_empty());
    words.filter_map(|word| name.windows(word.len()).position(|part| part == word).map(|at| at..at + word.len())).collect()
}

#[expect(clippy::too_many_arguments)]
fn write_name(s: &mut Scene, pane: &Pane, name: &[u16], font: Font, (x, y): (f32, f32), (most, lines): (f32, u32), look: Look, middle: Option<f32>) -> (Words, f32) {
    let words = s.p.words(name, font, Some((most.max(24.0), lines)));
    let y = middle.map_or(y, |h| y + (h - words.h) / 2.0);
    if pane.finding() && !pane.filter.inside && !look.held {
        for part in hits(name, pane.field.text()) {
            s.marked(&words, part.clone(), x, y, s.c.mark, false);
            if s.c.edges {
                s.marked(&words, part, x, y, s.c.ink, true);
            }
        }
    }
    s.p.write(&words, x, y, look.ink);
    (words, y)
}

/// The picture of a photo, or the drawing of what it is.
pub fn picture(s: &mut Scene, pane: &Pane, n: usize, place: Rect, art: f32, pictures: &Pictures) {
    let row = pane.page.rows[n];
    let photo = s.photo(row.id, place.w).filter(|_| row.extra.is_none());
    match photo.as_ref().and_then(|want| pictures.get(want)) {
        Some(Some(picture)) => {
            // As big as the place for it, cut at two sides. A small one is not blown up.
            let (pw, ph) = (picture.width as f32 / s.p.scale() * 1.5, picture.height as f32 / s.p.scale() * 1.5);
            let to = if pw < place.w && ph < place.h { rect(place.x + (place.w - pw) / 2.0, place.y + (place.h - ph) / 2.0, pw, ph) } else { place };
            let round = if to.h < 30.0 { 7.0 } else { 14.0 };
            if to.h > 40.0 && !s.c.edges {
                s.p.cast(to, round, Cast { blur: 8.0, down: 3.5, colour: s.c.paper_ink, part: 0.34, inside: false });
            }
            s.p.picture_round(&picture, to, round);
            if place.h > 50.0 && kinds::kind(&speed_base::names::text(s.index.name(row.id))) == Kind::Video {
                // The sign that it plays.
                let (x, y) = (place.x + 17.0, place.bottom() - 17.0);
                s.p.disc(x, y, 12.0, 0xFFFFFF);
                s.p.patch(&[[x - 4.0, y - 6.0], [x + 7.0, y], [x - 4.0, y + 6.0]], 0x0B1F44);
            }
        }
        other => {
            if let (None, Some(want)) = (other, photo) {
                s.wants.push(want);
            }
            let icon = icon_of(&pane.page, s.index, row);
            s.icon(icon, place.x + (place.w - art) / 2.0, place.y + (place.h - art) / 2.0, art);
        }
    }
}

/// `held` is what is in the hand, and `lit` the same things once more where its shape lies over them.
#[expect(clippy::too_many_arguments)]
fn item(s: &mut Scene, pane: &Pane, i: usize, n: usize, r: Rect, aside: bool, pictures: &Pictures, held: bool, lit: bool) {
    let page = &pane.page;
    let row = page.rows[n];
    let act = Act::Row(i, n);
    let e = *s.index.get(row.id);
    let cares = s.hands.cares() || !pane.picked.is_empty();
    let path: Option<Path> = (cares && row.extra.is_none()).then(|| page::path(s.index, row.id));
    let picked = path.as_ref().is_some_and(|p| pane.picked.contains(p));
    let over = s.over == Some(act) || s.over == Some(Act::Check(i, n));

    let (ground, ink, soft) = match () {
        _ if lit && !aside => (s.c.hand, s.c.on, s.c.on),
        _ if lit => (s.c.rest, s.c.ink, s.c.ink),
        _ if over && !held => (s.c.hover, s.c.ink, s.c.soft),
        _ => (s.c.ground, s.c.ink, s.c.soft),
    };
    if picked && !lit && !held && !over {
        s.p.round(r, round_of(r), s.c.hover);
    }
    // On its way somewhere else, or hidden: paler.
    let hidden = row.extra.is_none() && e.is(HIDDEN);
    let away = path.as_ref().is_some_and(|p| s.hands.is_away(p));
    let pale = |c: Colour| if s.c.edges { c } else if away { mix(c, ground, 0.4) } else if hidden { mix(c, ground, 0.65) } else { c };
    let look = Look { ink: pale(ink), soft: pale(soft), under: ground, held: lit && !aside };

    let name = row_name(page, s.index, n);
    // It is typed on the shape of what is in the hand, and not below it.
    let naming = !aside && (lit || !held) && path.as_ref().is_some_and(|p| s.hands.naming.as_ref().is_some_and(|n| n.is_for(p)));
    let words = match pane.lay.shape {
        Shape::List => as_line(s, pane, n, r, &name, look, naming, pictures),
        Shape::Big => as_big(s, pane, n, r, &name, look, naming, pictures),
        _ => as_tile(s, pane, n, r, &name, look, naming, pictures),
    };
    // The line of something new draws itself.
    if let Some((x, under, w)) = words
        && let Some(t) = s.hands.fresh_since.map(|t| t.elapsed().as_secs_f32()).filter(|t| *t < NEW - 0.1)
        && path.as_ref().is_some_and(|p| s.hands.fresh.contains(p))
    {
        let part = if s.motion { 1.0 - (1.0 - (t / 0.5).min(1.0)).powi(3) } else { 1.0 };
        s.stripe(rect(x, under + 4.0, w * part, 3.0), if lit { ink } else { s.c.hand });
    }
    // The best one of each has the cup on its picture.
    if row.extra.is_none() && page.why.get(&row.id).is_some_and(|w| w.best) {
        let (x, y, size) = match pane.lay.shape {
            Shape::List => (r.x + 3.0, r.y + 1.0, 18.0),
            Shape::Big => (r.x + 6.0, r.y + 6.0, 36.0),
            _ => (r.x + 3.0, r.y + r.h / 2.0 - 34.0, 26.0),
        };
        s.p.round(rect(x, y, size, size), size * 0.35, ground);
        s.sign(crate::drawings::sign::BEST, x + size / 8.0, y + size / 8.0, size * 0.75, false);
    }
    if let Some(&n) = page.labels.get(&row.id).filter(|_| row.extra.is_none()) {
        let (x, y, size) = match pane.lay.shape {
            Shape::List => (r.x + 4.0, r.y + 19.0, 16.0),
            Shape::Big => (r.x + 10.0, r.y + 108.0, 30.0),
            _ => (r.x + 5.0, r.y + r.h / 2.0 + 8.0, 22.0),
        };
        label(s, n, x, y, size, ground);
    }
    if naming {
        s.on_top(Act::Name);
    }
    if s.mute {
        if (held || picked) && !naming && pane.can_pick(n) {
            check(s, pane, i, n, r, path.as_ref(), ink, true);
        }
        return;
    }
    s.show_target(r, act);
    if !held {
        s.show_focus(r, act, s.c.ink);
    }
    s.spot(r, act);
    if naming {
        s.on_top(Act::Name); // a press in the name means the words and not the row
    }
    let (what, size) = (page::what(page, s.index, row), page::size(page, s.index, row));
    let when = match page.extra(n) {
        Some(extra) => extra.gone.as_ref().map_or(String::new(), |g| say::when(g.seen, s.today)),
        None if row.drive.is_some() => String::new(),
        None => say::when(pane.page.news.get(&row.id).map_or(e.time, |new| new.time), s.today),
    };
    let label = page.labels.get(&row.id).map_or(String::new(), |&n| format!("{} label", kinds::label(n).name.to_lowercase()));
    let facts = [&what[..], &size, &when, &label, if hidden { "hidden" } else { "" }].into_iter().filter(|f| !f.is_empty()).fold(plain(&name), |all, fact| format!("{all}, {fact}"));
    let on = if pane.picked.is_empty() && !pane.picking { Some(held) } else { pane.can_pick(n).then_some(picked) };
    s.hear(r, Some(act), number((i, "row", &page.title, &name)), Thing { role: Role::Row, name: facts, on, count: Some((n + 1, page.rows.len())), ..Thing::default() });

    let renaming = held && path.as_ref().is_some_and(|p| s.hands.naming.as_ref().is_some_and(|n| n.is_for(p)));
    if (picked || held || over) && !naming && !renaming && pane.can_pick(n) {
        let c = &s.c;
        let strong = picked || s.over == Some(Act::Check(i, n)) || c.edges;
        let ink = if strong && c.edges { c.ink } else if strong { c.hand } else { c.rest };
        check(s, pane, i, n, r, path.as_ref(), ink, !held);
    }
}

/// The sign that picks it, at its end.
#[expect(clippy::too_many_arguments)]
fn check(s: &mut Scene, pane: &Pane, i: usize, n: usize, r: Rect, path: Option<&Path>, ink: Colour, draw: bool) {
    let spot = if pane.lay.shape == Shape::List { rect(r.right() - 38.0, r.y + (r.h - 34.0) / 2.0, 34.0, 34.0) } else { rect(r.right() - 34.0, r.bottom() - 32.0, 34.0, 32.0) };
    let tick = match &s.hands.ticked {
        Some((p, since)) if path == Some(p) => ease(*since, 0.22, s.motion),
        _ => 1.0,
    };
    if draw {
        s.check(spot.x + 17.0, spot.y + 16.0, tick, ink);
    }
    s.spot(spot, Act::Check(i, n));
}

/// How full the drive is that this row stands for.
fn drive_bar(s: &mut Scene, pane: &Pane, n: usize, r: Rect, look: Look) {
    let Some(drive) = pane.page.rows[n].drive else { return };
    let part = used(&pane.page.drives[drive]);
    let colours = if look.held && !s.c.edges { (mix(s.c.on, s.c.hand, 0.34), s.c.on) } else { (if look.under == s.c.rest { s.c.ground } else { s.c.rest }, fills(&s.c, part)) };
    s.bar(r, part, colours);
}

const NAME: Font = Font { line: 1.2, ..PLAIN };

/// These give where a line under the name would start, how low, and how long.
type Under = Option<(f32, f32, f32)>;

#[expect(clippy::too_many_arguments)]
fn as_tile(s: &mut Scene, pane: &Pane, n: usize, r: Rect, name: &[u16], look: Look, naming: bool, pictures: &Pictures) -> Under {
    let row = pane.page.rows[n];
    picture(s, pane, n, rect(r.x + 11.0, r.y + (r.h - 55.0) / 2.0, 55.0, 55.0), 52.0, pictures);
    let x = r.x + 79.0;
    let most = r.right() - 8.0 - x;
    let drive = row.drive.is_some();
    let small = Font { line: 1.35, ..SMALL };
    let what = page::what(&pane.page, s.index, row);
    // Where something is now may take both lines.
    let why = row.extra.is_none() && pane.page.why.contains_key(&row.id);
    let long = (why || pane.page.extra(n).is_some_and(|e| e.gone.is_some() || e.version.is_some())) && s.p.words(&wide(&what), small, Some((most - 28.0, 2))).lines > 1;
    let size = if drive || long { String::new() } else { page::size(&pane.page, s.index, row) };
    // What it is and how big it is stand on one line.
    let (what, size) = if what.is_empty() || size.is_empty() || drive || long { (what, size) } else { (format!("{what}, {size}"), String::new()) };
    let words = s.p.words(name, NAME, Some((most, if long { 1 } else { 2 })));
    // What is not known yet keeps its room, so that nothing moves when it comes.
    let later = pane.page.opening && row.extra.is_none() && s.index.get(row.id).is(FOLDER);
    let below = if drive { 21.0 + 20.0 } else if later { 21.0 } else { (long as usize + [&what, &size].iter().filter(|t| !t.is_empty()).count()) as f32 * 21.0 };
    let name_h = if naming { 30.0 } else { words.h };
    // Where the tile is too low for all of it, the size stands beside the kind.
    let mut y = r.y + ((r.h - name_h - below) / 2.0).max(3.0);
    let under = if naming {
        name_field(s, PLAIN, rect(x, y, most, 30.0));
        None
    } else {
        let (words, top) = write_name(s, pane, name, NAME, (x, y), (most, if long { 1 } else { 2 }), look, None);
        (words.lines == 1).then_some((x, top + words.baseline, words.w))
    };
    y += name_h + 1.0;
    if drive {
        drive_bar(s, pane, n, rect(x, y + 6.0, most - 8.0, 8.0), look);
        y += 21.0;
    }
    for text in [what, size].iter().filter(|t| !t.is_empty()) {
        // The check stands at the end of the last line.
        let words = s.p.words(&wide(text), small, Some((most - 28.0, 1 + long as u32)));
        s.p.write(&words, x, y, look.soft);
        y += 20.0;
    }
    under
}

#[expect(clippy::too_many_arguments)]
fn as_line(s: &mut Scene, pane: &Pane, n: usize, r: Rect, name: &[u16], look: Look, naming: bool, pictures: &Pictures) -> Under {
    const BETWEEN: f32 = 12.0;
    let row = pane.page.rows[n];
    picture(s, pane, n, rect(r.x + 12.0, r.y + (r.h - 24.0) / 2.0, 24.0, 24.0), 24.0, pictures);
    let x = r.x + 48.0;
    let right = r.right() - 44.0;
    let room = right - x;
    // The columns stand under each other, and leave when the names need the room.
    // For what is gone the kind is where it is now, and matters most.
    let news = matches!(pane.place, Place::Happened(_)) && !pane.finding();
    let gone = news || matches!(pane.place, Place::Gone(_)) || row.extra.is_none() && pane.page.why.contains_key(&row.id);
    let older = pane.page.extra(n).is_some_and(|e| e.version.is_some());
    let (kind, date, size) = if gone { ((room * 0.42).min(420.0), 96.0, 76.0) } else if older { (190.0, 0.0, 76.0) } else { (if pane.page.spread { 130.0 } else { 100.0 }, 134.0, 76.0) };
    let shows = |least: f32| room - least >= if gone { 130.0 } else { 170.0 };
    let all = shows(size + date + kind + BETWEEN * 2.0);
    let (has_size, has_date, has_kind) = if gone { (all, shows(kind + date + BETWEEN), shows(kind)) } else { (shows(size), shows(size + date + BETWEEN), all) };
    let middle = r.y + r.h / 2.0;
    let mut end = right;
    let write = |s: &mut Scene, text: &str, x: f32, most: f32, to_right: bool| {
        let words = s.p.words(&wide(text), SMALL, Some((most, 1)));
        s.p.write(&words, if to_right { x + most - words.w } else { x }, middle - words.h / 2.0, look.soft);
    };
    if let Some(drive) = row.drive {
        let d = &pane.page.drives[drive];
        if has_date {
            let text = format!("{} free of {}", say::size(d.free), say::size(d.total));
            write(s, &text, right - size - date - BETWEEN, size + date + BETWEEN, true);
            end -= size + date + BETWEEN * 2.0;
        }
        if has_kind {
            drive_bar(s, pane, n, rect(end - kind, middle - 4.0, kind, 8.0), look);
            end -= kind + BETWEEN;
        }
    } else {
        if has_size {
            write(s, &page::size(&pane.page, s.index, row), end - size, size, true);
            end -= size + BETWEEN;
        }
        if has_date && !older {
            let time = match pane.page.extra(n) {
                Some(extra) => extra.gone.as_ref().map_or(0, |g| g.seen),
                None => pane.page.news.get(&row.id).map_or(s.index.get(row.id).time, |new| new.time),
            };
            write(s, &if news { say::clock(time, s.today) } else { say::short(time, s.today) }, end - date, date, false);
            end -= date + BETWEEN;
        }
        if has_kind {
            write(s, &page::what(&pane.page, s.index, row), end - kind, kind, false);
            end -= kind + BETWEEN;
        }
    }
    if naming {
        name_field(s, PLAIN, rect(x, r.y + 4.0, end - x, 30.0));
        return None;
    }
    let (words, top) = write_name(s, pane, name, PLAIN, (x, r.y), (end - x, 1), look, Some(r.h));
    Some((x, top + words.baseline, words.w))
}

#[expect(clippy::too_many_arguments)]
fn as_big(s: &mut Scene, pane: &Pane, n: usize, r: Rect, name: &[u16], look: Look, naming: bool, pictures: &Pictures) -> Under {
    let drive = pane.page.rows[n].drive.is_some();
    let place = rect(r.x + 8.0, r.y + 8.0, r.w - 16.0, 132.0);
    picture(s, pane, n, place, 112.0, pictures);
    let (x, y) = (place.x, place.bottom() + 6.0);
    if naming {
        name_field(s, PLAIN, rect(x, y, place.w, 30.0));
        return None;
    }
    // Why it is the best, or is not, takes the place of the second line.
    let row = pane.page.rows[n];
    let why = row.extra.is_none() && (pane.page.why.contains_key(&row.id) || pane.page.news.contains_key(&row.id));
    let lines = if drive || why { 1 } else { 2 };
    let (words, top) = write_name(s, pane, name, NAME, (x, y), (place.w - 26.0, lines), look, None);
    if why {
        let what = s.p.words(&wide(&page::what(&pane.page, s.index, row)), SMALL, Some((place.w - 26.0, 1)));
        s.p.write(&what, x, y + words.h + 1.0, look.soft);
    }
    if drive {
        drive_bar(s, pane, n, rect(x, y + 24.0, place.w, 8.0), look);
    }
    (words.lines == 1 && !drive).then_some((x, top + words.baseline, words.w))
}

/// The name of the thing in your hand while it is being changed.
pub fn name_field(s: &mut Scene, font: Font, r: Rect) {
    let Some(field) = s.hands.naming.as_ref().map(|n| n.field.clone()) else { return };
    // A name that was refused shakes its head.
    let r = rect(r.x + crate::draw::refused(s), r.y, r.w, r.h);
    let place = rect(r.x - 6.0, r.y, r.w + 6.0, r.h);
    s.p.round(rect(place.x - 3.0, place.y - 3.0, place.w + 6.0, place.h + 6.0), 15.0, if s.c.edges { s.c.ink } else { s.c.sign });
    s.p.round(place, 12.0, s.c.paper);
    let words = s.p.words(field.text(), font, None);
    // A long name moves along, so the place where you type is always in view.
    let past = (words.caret(field.caret()).0 - (r.w - 10.0)).max(0.0);
    let y = r.y + (r.h - words.h) / 2.0;
    s.p.clip(place);
    let pen = std::mem::replace(&mut s.pen, s.c.paper_ink);
    let ground = s.c.paper;
    s.typing(&words, &field, r.x - past, y, font.size, ground, true, r.x - 2.0);
    s.pen = pen;
    s.p.unclip();
    // Also where everything else is only to be looked at.
    let mute = std::mem::replace(&mut s.mute, false);
    s.spot(place, Act::Name);
    let name = s.hands.naming.as_ref().map(|n| format!("New name for {}", plain(speed_change::name_of(&n.path)))).unwrap_or_default();
    s.hear(place, Some(Act::Name), number((Act::Name, &name)), Thing { role: Role::Field, name, value: plain(field.text()), ..Thing::default() });
    s.mute = mute;
    if let Some(naming) = &mut s.hands.naming {
        naming.words = Some((words, r.x - past, y));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_typed_is_found_in_the_name() {
        let of = |name: &str, typed: &str| hits(&wide(name), &wide(typed));
        assert_eq!(of("Holiday Plan.txt", "plan hol"), [8..12, 0..3]);
        assert_eq!((of("a.txt", "zebra").len(), of("a", "long word").len(), of("Ärger", "ÄR")), (0, 0, vec![0..2]));
    }
}
