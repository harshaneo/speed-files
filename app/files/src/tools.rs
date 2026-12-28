//! The top of the window: the band with the tabs, and below it the three signposts, the address, and where a name is typed
//! to find it.

use crate::card::icon_of_place;
use crate::drawings::sign;
use crate::draw::{CROSS, NARROW, PLAIN, Scene, TALL, number, plain};
use crate::{Act, Pane, Tab};
use speed_window::{Rect, Role, Thing, rect, wide};

const KEY: &str = "M84 32L428 32A52 52 0 0 1 480 84L480 428A52 52 0 0 1 428 480L180 480A52 52 0 0 1 128 428L128 288A32 32 0 0 0 96 256L84 256A52 52 0 0 1 32 204L32 84A52 52 0 0 1 84 32Z";
const KEY_ARROW: &str = "M352 128L416 128L416 352L256 352L256 408L168 320L256 232L256 288L352 288Z";
const PLUS: &str = "M8.7 3H11.3V8.7H17V11.3H11.3V17H8.7V11.3H3V8.7H8.7z";
const GLASS: &str = "M1 9.5a8.5 8.5 0 1 1 17 0a8.5 8.5 0 1 1-17 0zM4.6 9.5a4.9 4.9 0 1 0 9.8 0a4.9 4.9 0 1 0-9.8 0zM14 16.6L16.6 14L23.2 20.6L20.6 23.2z";

pub const BAND: f32 = 48.0;
/// Around the tools.
const AIR: f32 = 10.0;
const SIDE: f32 = 16.0;

/// How wide each may be at most, so that all of them fit. Nothing when they fit as they are.
fn most_each(widths: &[f32], mut free: f32) -> Option<f32> {
    let mut widths = widths.to_vec();
    widths.sort_by(f32::total_cmp);
    for (n, w) in widths.iter().enumerate() {
        let share = free / (widths.len() - n) as f32;
        if *w > share {
            return Some(share);
        }
        free -= w;
    }
    None
}

/// Draws all of it, and gives how tall it is.
pub fn draw(s: &mut Scene, tabs: &[Tab], now: usize, w: f32, hides_one: bool) -> f32 {
    let narrow = w <= NARROW;
    let tall = BAND + AIR * 2.0 + TALL + if narrow { TALL + 8.0 } else { 0.0 };
    s.p.fill(rect(0.0, 0.0, w, BAND), s.c.band);
    s.p.fill(rect(0.0, BAND, w, tall - BAND), s.c.dim);
    s.pen = s.c.on_band;
    band(s, tabs, now, w, narrow, hides_one);

    let (tab, y) = (&tabs[now], BAND + AIR);
    let (i, pane) = (tab.active, &tab.panes[tab.active]);
    let ways = [(Act::Back, "Back", if narrow { 78.0 } else { 100.0 }, !pane.back.is_empty()), (Act::Forward, "Forward", 112.0, !pane.ahead.is_empty()), (Act::Up, "Up", if narrow { 50.0 } else { 64.0 }, !pane.page.way.is_empty())];
    let mut x = SIDE;
    for (act, name, wide, on) in ways {
        if narrow && act == Act::Forward {
            continue;
        }
        signpost(s, rect(x, y, wide, TALL), act, name, on);
        x += wide + 8.0;
    }
    let right = w - SIDE;
    if narrow {
        find(s, pane, i, rect(x, y, (right - x).max(80.0), TALL));
        address(s, pane, i, rect(SIDE, y + TALL + 8.0, right - SIDE, TALL));
    } else {
        x += 12.0;
        let wide = 280f32.min((right - x) * 0.4);
        address(s, pane, i, rect(x, y, right - wide - 12.0 - x, TALL));
        find(s, pane, i, rect(right - wide, y, wide, TALL));
    }
    tall
}

fn band(s: &mut Scene, tabs: &[Tab], now: usize, w: f32, narrow: bool, hides_one: bool) {
    let (key, view) = (rect(SIDE, (BAND - 26.0) / 2.0, 26.0, 26.0), rect(0.0, 0.0, 512.0, 512.0));
    s.p.shape(KEY, view, key, false, if s.c.edges { s.c.ink } else { s.c.sign });
    s.p.shape(KEY_ARROW, view, key, false, s.c.band);

    for (i, act) in [Act::Close, Act::Maximise, Act::Minimise].into_iter().enumerate() {
        let spot = rect(w - 6.0 - 44.0 * (i + 1) as f32, 0.0, 44.0, BAND);
        let (x, y) = (spot.x + 13.0, (BAND - 18.0) / 2.0);
        let ink = if s.over == Some(act) {
            // The one pointed at turns around: the ground becomes the ink.
            s.p.fill(rect(spot.x, 0.0, 44.0, BAND), s.c.on_band);
            s.c.band
        } else {
            s.c.on_band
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
    let mut right = w - 6.0 - 44.0 * 3.0 - 12.0;
    let mut words = Vec::new();
    if !s.c.edges {
        words.push(("Look", sign::LOOKS, Act::Looks, false)); // a contrast theme leaves no choice of colours
    }
    if hides_one {
        words.push(("Other side", sign::SIDES, Act::Other, false));
    } else if !narrow {
        words.push(("Side by side", sign::SIDES, Act::Sides, tabs[now].panes.len() == 2));
    }
    for (text, sign, act, on) in words {
        let wide_as = s.width(text);
        right -= wide_as;
        s.button(right, 0.0, BAND, &wide(text), act, on, 200.0);
        // Its sign can be pressed as well.
        right -= 27.0;
        s.sign(sign, right, (BAND - 20.0) / 2.0, 20.0, false);
        s.spot(rect(right, 0.0, 27.0, BAND), act);
        right -= 20.0;
    }

    // The tabs stand on the row below, and the one that is open has its colour.
    let from = SIDE + 26.0 + 20.0;
    let several = tabs.len() > 1;
    let names: Vec<Vec<u16>> = tabs.iter().map(|tab| tab.panes.iter().map(|p| if p.page.title.is_empty() { wide("New") } else { p.page.title.clone() }).collect::<Vec<_>>().join(&wide(" + ")[..])).collect();
    // Picture, air and the cross.
    let around = 12.0 + 24.0 + 9.0 + 14.0 + if several { 34.0 } else { 0.0 };
    let widths: Vec<f32> = names.iter().map(|n| (s.p.words(n, PLAIN, None).w + 1.0 + around).min(250.0)).collect();
    let room = (right - from - TALL).max(60.0) - 4.0 * tabs.len() as f32;
    let most = most_each(&widths, room).unwrap_or(250.0).max(48.0);
    // If even the smallest do not fit, the open one is still there.
    let fit = ((room / (most + 4.0)) as usize).max(1);
    let skip = if most > 48.0 { 0 } else { (now + 1).saturating_sub(fit) };
    let mut x = from;
    let r = rect(from, 0.0, right - from, BAND);
    s.inside = s.hear(r, None, number("tabs"), Thing { role: Role::Tabs, name: "Tabs".into(), ..Thing::default() });
    for (i, (tab, name)) in tabs.iter().zip(&names).enumerate().skip(skip) {
        let r = rect(x, BAND - TALL, widths[i].min(most), TALL);
        if r.right() > right - TALL + 4.0 && x > from {
            break;
        }
        let act = Act::Tab(i);
        let on = i == now;
        if on {
            s.p.fill(r, s.c.dim);
            if s.c.edges {
                s.p.frame(r, 2.0, s.c.ink);
            }
        }
        let icon = icon_of_place(&tab.panes[tab.active], s.index);
        s.icon(icon, x + 12.0, r.y + 10.0, 24.0);
        let shuts = several && (on || r.w >= 110.0) && r.w >= 82.0;
        let room = r.w - 45.0 - if shuts { 36.0 } else { 10.0 };
        if room >= 12.0 {
            let words = s.p.words(name, PLAIN, Some((room, 1)));
            let top = r.y + (TALL - words.h) / 2.0;
            s.p.write(&words, x + 45.0, top, s.c.on_band);
            if s.over == Some(act) {
                s.underline(x + 45.0, top + words.baseline, words.w, 2.0);
            }
        }
        s.show_focus(r, act, s.c.on_band);
        s.show_target(r, act);
        s.spot(r, act);
        s.hear_button(r, act, plain(name), on);
        if shuts {
            cross(s, rect(r.right() - 36.0, r.y, 36.0, TALL), CROSS, Act::Shut(i), format!("Close tab {}", plain(name)));
        }
        x = r.right() + 4.0;
    }
    s.inside = 0;
    cross(s, rect(x, BAND - TALL, TALL, TALL), PLUS, Act::NewTab, "New tab".into());
}

/// A small sign that can be pressed.
fn cross(s: &mut Scene, r: Rect, shape: &'static str, act: Act, name: String) {
    let to = rect(r.x + (r.w - 15.0) / 2.0, r.y + (r.h - 15.0) / 2.0, 15.0, 15.0);
    s.p.shape(shape, rect(0.0, 0.0, 20.0, 20.0), to, false, s.pen);
    if s.over == Some(act) {
        s.p.line(to.x, to.bottom() + 6.0, to.w, 2.0, s.pen);
    }
    s.show_focus(rect(r.x + 2.0, r.y + 4.0, r.w - 4.0, r.h - 8.0), act, s.pen);
    s.spot(r, act);
    s.hear_button(r, act, name, false);
}

/// Its shape already says which way it goes. Yellow if it leads anywhere.
fn signpost(s: &mut Scene, r: Rect, act: Act, name: &str, on: bool) {
    const POINT: f32 = 20.0;
    const ROOF: f32 = 14.0;
    let over = on && s.over == Some(act);
    let by = if !over { 0.0 } else if s.is_pressed(act) { 1.0 } else { 3.0 };
    let (x, y) = match act {
        Act::Back => (r.x - by, r.y),
        Act::Forward => (r.x + by, r.y),
        _ => (r.x, r.y - by),
    };
    let (right, bottom, middle) = (x + r.w, y + r.h, y + r.h / 2.0);
    let (points, left, top) = match act {
        Act::Back => (vec![[x, middle], [x + POINT, y], [right, y], [right, bottom], [x + POINT, bottom]], SIDE, 0.0),
        Act::Forward => (vec![[x, y], [right - POINT, y], [right, middle], [right - POINT, bottom], [x, bottom]], -SIDE, 0.0),
        _ => (vec![[x, y + ROOF], [x + r.w / 2.0, y], [right, y + ROOF], [right, bottom], [x, bottom]], 0.0, 10.0),
    };
    let ink = if on { s.c.sign_ink } else { s.c.on_band };
    s.p.patch(&points, if on { s.c.sign } else { s.c.band });
    let words = s.p.words(&wide(name), PLAIN, None);
    let at = (x + (r.w + left - words.w) / 2.0, y + (r.h + top - words.h) / 2.0);
    s.p.write(&words, at.0, at.1, ink);
    if s.focus == Some(act) {
        s.p.line(at.0, at.1 + words.baseline + 7.0, words.w, 3.0, ink);
    }
    s.spot(r, act);
    s.hear_button(r, act, if on { name.into() } else { format!("{name}, nothing there") }, false);
}

/// The way to this place. Every step of it can be pressed, and beside them an address can be typed.
fn address(s: &mut Scene, pane: &Pane, i: usize, r: Rect) {
    s.p.fill(r, s.c.paper);
    let paper = s.c.on_paper();
let page = std::mem::replace(&mut s.c, paper);
    if s.c.edges {
        s.p.frame(r, 2.0, s.c.ink);
    }
    s.p.clip(r);
    if pane.addressing {
        if pane.field.is_empty() {
            hint(s, r.x + SIDE + 4.0, r, "Type or paste an address");
        }
        typed(s, pane, i, rect(r.x + SIDE, r.y, r.w - SIDE, r.h), r, "Type an address here");
    } else {
        s.spot(r, Act::Address(i));
        // A tab nobody opened yet has no name.
        let steps: Vec<&[u16]> = pane.page.way.iter().map(|w| &w.0[..]).chain([&pane.page.title[..]]).collect();
        let last = steps.len() - 1;
        let widths: Vec<f32> = steps.iter().map(|t| s.p.words(t, PLAIN, None).w + 25.0).collect();
        let room = r.w - 4.0 - TALL;
        // Only when they do not all fit, those in the middle leave, and then the long ones get shorter.
        let mut from = 1;
        while from < last && widths[0] + 40.0 + widths[from..].iter().map(|w| w + 9.0).sum::<f32>() > room {
            from += 1;
        }
        let shown: Vec<usize> = (0..steps.len()).filter(|&n| n == 0 || n >= from).collect();
        let free = room - 9.0 * shown.len() as f32 - if from > 1 { 40.0 } else { 0.0 };
        let most = most_each(&shown.iter().map(|&n| widths[n]).collect::<Vec<_>>(), free).unwrap_or(r.w).max(60.0);
        let mut x = r.x + 4.0;
        for (k, n) in shown.into_iter().enumerate() {
            if k > 0 {
                let y = r.y + (r.h - 14.0) / 2.0;
                s.p.patch(&[[x, y], [x + 9.0, y + 7.0], [x, y + 14.0]], if s.c.edges { s.c.ink } else { s.c.band });
                x += 9.0;
            }
            if k == 1 && from > 1 {
                let dots = s.p.words(&wide("…"), PLAIN, None);
                s.p.write(&dots, x + 8.0, r.y + (r.h - dots.h) / 2.0, s.c.ink);
                x += 31.0;
                let y = r.y + (r.h - 14.0) / 2.0;
                s.p.patch(&[[x, y], [x + 9.0, y + 7.0], [x, y + 14.0]], if s.c.edges { s.c.ink } else { s.c.band });
                x += 9.0;
            }
            let words = s.p.words(steps[n], PLAIN, Some((widths[n].min(most) - 24.0, 1)));
            let (top, wide_as) = (r.y + (r.h - words.h) / 2.0, words.w + 24.0);
            s.p.write(&words, x + 12.0, top, s.c.ink);
            let spot = rect(x, r.y, wide_as, r.h);
            if n < last {
                let act = Act::Way(i, n);
                if s.over == Some(act) {
                    s.p.line(x + 12.0, top + words.baseline + 7.0, words.w, 2.0, s.c.ink);
                }
                s.show_focus(spot, act, s.c.ink);
                s.show_target(spot, act);
                s.spot(spot, act);
                s.hear_button(spot, act, plain(steps[n]), false);
            } else {
                s.hear_words(spot, &plain(steps[n]));
            }
            x += wide_as;
        }
        let rest = rect(x, r.y, (r.right() - x).max(1.0), r.h);
        s.show_focus(rest, Act::Address(i), s.c.ink);
        s.hear_button(rest, Act::Address(i), "Go to an address".into(), false);
    }
    s.p.unclip();
    s.c = page;
}

/// Where you type to find anything on the whole PC. Whatever has the keys, typing lands here.
fn find(s: &mut Scene, pane: &Pane, i: usize, r: Rect) {
    s.p.fill(r, s.c.paper);
    let paper = s.c.on_paper();
let page = std::mem::replace(&mut s.c, paper);
    if s.c.edges {
        s.p.frame(r, 2.0, s.c.ink);
    }
    s.p.shape(GLASS, rect(0.0, 0.0, 24.0, 24.0), rect(r.x + 12.0, r.y + 11.0, 22.0, 22.0), false, if s.c.edges { s.c.ink } else { s.c.band });
    let inner = rect(r.x + 40.0, r.y, r.w - 40.0, r.h);
    if pane.addressing || pane.field.is_empty() {
        hint(s, inner.x + 4.0, inner, "Just type to find");
    }
    if pane.addressing {
        s.spot(r, Act::Find(i));
        s.hear_button(r, Act::Find(i), "Find a file".into(), false);
    } else {
        typed(s, pane, i, inner, r, "Type here to find anything on this PC");
    }
    s.c = page;
}

/// Says what goes here while nothing does.
fn hint(s: &mut Scene, x: f32, r: Rect, words: &str) {
    let hint = s.p.words(&wide(words), PLAIN, Some((r.right() - x - 6.0, 1)));
    s.p.write(&hint, x, r.y + (r.h - hint.h) / 2.0, s.c.soft);
}

/// What is typed, in `r`. All of `whole` can be pressed.
fn typed(s: &mut Scene, pane: &Pane, i: usize, r: Rect, whole: Rect, name: &str) {
    let act = Act::Field(i);
    let field = pane.field.clone();
    let own = s.keys == act && s.hands.naming.is_none();
    let words = s.p.words(field.text(), PLAIN, None);
    let y = r.y + (r.h - words.h) / 2.0;
    let room = r.w - if field.is_empty() { 0.0 } else { TALL };
    // Long words move along, so the place where you type is always in view.
    let past = (words.caret(field.caret()).0 - (room - 8.0)).max(0.0);
    s.spot(whole, act);
    s.p.clip(rect(r.x - 3.0, r.y, room + 3.0, r.h));
    let pen = std::mem::replace(&mut s.pen, s.c.ink);
    let ground = s.c.ground;
    s.typing(&words, &field, r.x - past, y, PLAIN.size, ground, own, r.x - 2.0);
    s.p.unclip();
    if own {
        s.p.line(whole.x, whole.bottom(), whole.w, 4.0, if s.c.edges { s.c.hand } else { s.c.sign });
    }
    s.hear(whole, Some(act), number("find"), Thing { role: Role::Field, name: name.into(), value: plain(field.text()), more: pane.page.about.clone(), ..Thing::default() });
    if !field.is_empty() {
        cross(s, rect(r.right() - TALL, r.y, TALL, r.h), CROSS, Act::EndFind, if pane.addressing { "Leave the address".into() } else { "Stop finding".into() });
    }
    s.pen = pen;
    pane.title.set(Some((words, r.x - past, y)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_names_give_way_first() {
        assert_eq!(most_each(&[100.0, 60.0, 80.0], 300.0), None);
        assert_eq!(most_each(&[100.0, 60.0, 300.0], 300.0), Some(140.0));
        assert_eq!(most_each(&[300.0, 200.0, 20.0], 220.0), Some(100.0));
    }
}
