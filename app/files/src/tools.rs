//! The top of the window: the band with the tabs, and below it the three signposts, the address, and where a name is typed
//! to find it.

use crate::card::icon_of_place;
use crate::drawings::sign;
use crate::draw::{AIR, CROSS, NARROW, PLAIN, Scene, number, plain};
use crate::{Act, Pane, Tab};
use speed_window::{Outline, Rect, Role, Thing, rect, wide};

const KEY: &str = "M84 32L428 32A52 52 0 0 1 480 84L480 428A52 52 0 0 1 428 480L180 480A52 52 0 0 1 128 428L128 288A32 32 0 0 0 96 256L84 256A52 52 0 0 1 32 204L32 84A52 52 0 0 1 84 32Z";
const KEY_ARROW: &str = "M352 128L416 128L416 352L256 352L256 408L168 320L256 232L256 288L352 288Z";
const PLUS: &str = "M8.7 3H11.3V8.7H17V11.3H11.3V17H8.7V11.3H3V8.7H8.7z";
const GLASS: &str = "M1 9.5a8.5 8.5 0 1 1 17 0a8.5 8.5 0 1 1-17 0zM4.6 9.5a4.9 4.9 0 1 0 9.8 0a4.9 4.9 0 1 0-9.8 0zM14 16.6L16.6 14L23.2 20.6L20.6 23.2z";

pub const BAND: f32 = 42.0;
const SIDE: f32 = 16.0;
/// How tall an open tab is, and how round it and its feet are.
const TAB: f32 = 34.0;
const ROUND: f32 = 16.0;
const FOOT: f32 = 14.0;
/// The bar below the tabs, how round it is, and how tall everything on it.
const BAR: f32 = 55.0;
const BAR_ROUND: f32 = 20.0;
const TALL: f32 = 36.0;
const LOW: f32 = 10.0;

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
    let bar = BAR + if narrow { TALL + 8.0 } else { 0.0 };
    s.pen = s.c.on_band;
    s.on_sky = true;
    band(s, tabs, now, w, narrow, hides_one, bar);

    let (tab, y) = (&tabs[now], BAND + (BAR - TALL) / 2.0);
    let (i, pane) = (tab.active, &tab.panes[tab.active]);
    let ways = [(Act::Back, "Back", if narrow { 66.0 } else { 74.0 }, !pane.back.is_empty()), (Act::Forward, "Forward", 94.0, !pane.ahead.is_empty()), (Act::Up, "Up", if narrow { 50.0 } else { 58.0 }, !pane.page.way.is_empty())];
    let mut x = AIR + LOW;
    for (act, name, wide, on) in ways {
        if narrow && act == Act::Forward {
            continue;
        }
        signpost(s, rect(x, y, wide, TALL), act, name, on);
        x += wide + 8.0;
    }
    let right = w - AIR - LOW;
    if narrow {
        find(s, pane, i, rect(x, y, (right - x).max(80.0), TALL));
        address(s, pane, i, rect(AIR + LOW, y + TALL + 8.0, right - AIR - LOW, TALL));
    } else {
        let wide = 250f32.min((right - x) * 0.4);
        address(s, pane, i, rect(x, y, right - wide - 8.0 - x, TALL));
        find(s, pane, i, rect(right - wide, y, wide, TALL));
    }
    s.on_sky = false;
    BAND + bar + AIR
}

fn band(s: &mut Scene, tabs: &[Tab], now: usize, w: f32, narrow: bool, hides_one: bool, bar: f32) {
    let (key, view) = (rect(SIDE, (BAND - 26.0) / 2.0, 26.0, 26.0), rect(0.0, 0.0, 512.0, 512.0));
    s.p.shape(KEY, view, key, false, if s.c.edges { s.c.ink } else { s.c.sign });
    s.p.shape(KEY_ARROW, view, key, false, if s.c.edges { s.c.band } else { s.c.hand });

    for (i, act) in [Act::Close, Act::Maximise, Act::Minimise].into_iter().enumerate() {
        let spot = rect(w - 6.0 - 40.0 * (i + 1) as f32, 0.0, 40.0, BAND);
        let (x, y) = (spot.x + 11.0, (BAND - 18.0) / 2.0);
        let ink = if s.over == Some(act) {
            // The one pointed at turns around: the ground becomes the ink.
            s.p.round(rect(spot.x + 2.0, (BAND - 32.0) / 2.0, 36.0, 32.0), 16.0, s.c.on_band);
            if s.c.edges { s.c.ground } else { s.c.sky[1] }
        } else {
            s.c.on_band
        };
        match act {
            Act::Close => s.p.shape(CROSS, rect(0.0, 0.0, 20.0, 20.0), rect(x, y, 18.0, 18.0), false, ink),
            Act::Maximise => s.p.ring(rect(x + 2.5, y + 2.5, 13.0, 13.0), 4.0, 2.0, ink),
            _ => s.stripe(rect(x + 2.5, y + 8.0, 13.0, 2.0), ink),
        }
        let r = if act == Act::Close { Rect { w: 46.0, ..spot } } else { spot };
        s.spot(r, act);
        s.hear_button(r, act, match act { Act::Close => "Close", Act::Maximise => "Maximise", _ => "Minimise" }.into(), false);
    }
    let mut right = w - 6.0 - 40.0 * 3.0 - 12.0;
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

    // The tabs stand on the bar, and the one that is open is one piece with it.
    let from = SIDE + 26.0 + 24.0;
    let several = tabs.len() > 1;
    let names: Vec<Vec<u16>> = tabs.iter().map(|tab| tab.panes.iter().map(|p| if p.page.title.is_empty() { wide("New") } else { p.page.title.clone() }).collect::<Vec<_>>().join(&wide(" + ")[..])).collect();
    // Picture, air and the cross.
    let around = 12.0 + 24.0 + 9.0 + 14.0 + if several { 34.0 } else { 0.0 };
    let widths: Vec<f32> = names.iter().map(|n| (s.p.words(n, PLAIN, None).w + 1.0 + around).min(250.0)).collect();
    let room = (right - from - TAB).max(60.0) - 4.0 * tabs.len() as f32;
    let most = most_each(&widths, room).unwrap_or(250.0).max(48.0);
    // If even the smallest do not fit, the open one is still there.
    let fit = ((room / (most + 4.0)) as usize).max(1);
    let skip = if most > 48.0 { 0 } else { (now + 1).saturating_sub(fit) };
    // Where the open one is, before anything stands on it.
    let (mut x, mut open) = (from, None);
    for (i, wide) in widths.iter().enumerate().skip(skip) {
        let r = rect(x, BAND - TAB, wide.min(most), TAB);
        if r.right() > right - TAB + 4.0 && x > from {
            break;
        }
        if i == now {
            open = Some(r);
        }
        x = r.right() + 4.0;
    }
    let tab = open.map(|r| s.glide("tab", 0, r));
    if s.c.edges {
        s.slab(rect(AIR, BAND, w - AIR * 2.0, bar), BAR_ROUND, s.c.ground);
        if let Some(r) = tab {
            s.slab(r, ROUND, s.c.ground);
        }
    } else {
        let was = s.fade(s.c.thin.1);
        s.p.outline(&piece(rect(AIR, BAND, w - AIR * 2.0, bar), tab), s.c.thin.0);
        s.p.faint(was);
    }
    let mut x = from;
    let r = rect(from, 0.0, right - from, BAND);
    s.inside = s.hear(r, None, number("tabs"), Thing { role: Role::Tabs, name: "Tabs".into(), ..Thing::default() });
    for (i, (tab, name)) in tabs.iter().zip(&names).enumerate().skip(skip) {
        let r = rect(x, BAND - TAB, widths[i].min(most), TAB);
        if r.right() > right - TAB + 4.0 && x > from {
            break;
        }
        let act = Act::Tab(i);
        let on = i == now;
        let icon = icon_of_place(&tab.panes[tab.active], s.index);
        s.icon(icon, x + 14.0, r.y + (TAB - 20.0) / 2.0, 20.0);
        let shuts = several && (on || r.w >= 110.0) && r.w >= 82.0;
        let room = r.w - 45.0 - if shuts { 36.0 } else { 10.0 };
        if room >= 12.0 {
            let words = s.p.words(name, PLAIN, Some((room, 1)));
            let top = r.y + (TAB - words.h) / 2.0;
            s.p.write(&words, x + 42.0, top, s.c.on_band);
            if s.over == Some(act) {
                s.underline(x + 42.0, top + words.baseline, words.w, 2.0);
            }
        }
        s.show_focus(r, act, s.c.on_band);
        s.show_target(r, act);
        s.spot(r, act);
        s.hear_button(r, act, plain(name), on);
        if shuts {
            cross(s, rect(r.right() - 36.0, r.y, 36.0, TAB), CROSS, Act::Shut(i), format!("Close tab {}", plain(name)));
        }
        x = r.right() + 4.0;
    }
    s.inside = 0;
    cross(s, rect(x + 6.0, BAND - TAB, TAB, TAB), PLUS, Act::NewTab, "New tab".into());
}

/// A small sign that can be pressed.
fn cross(s: &mut Scene, r: Rect, shape: &'static str, act: Act, name: String) {
    let to = rect(r.x + (r.w - 13.0) / 2.0, r.y + (r.h - 13.0) / 2.0, 13.0, 13.0);
    let round = rect(r.x + (r.w - 26.0) / 2.0, r.y + (r.h - 26.0) / 2.0, 26.0, 26.0);
    if s.over == Some(act) {
        let was = s.fade(0.2);
        s.p.round(round, 13.0, s.pen);
        s.p.faint(was);
    }
    s.p.shape(shape, rect(0.0, 0.0, 20.0, 20.0), to, false, s.pen);
    s.show_focus(round, act, s.pen);
    s.spot(r, act);
    s.hear_button(r, act, name, false);
}

/// The bar and the open tab on it, as one outline: the tab goes over into the bar with round feet.
fn piece(bar: Rect, tab: Option<Rect>) -> Outline {
    let (right, bottom, r) = (bar.right(), bar.bottom(), BAR_ROUND);
    let mut line = Outline::at(bar.x + r, bar.y);
    if let Some(tab) = tab {
        let round = ROUND.min(tab.w / 2.0);
        line = line.line(tab.x - FOOT, bar.y).round(tab.x, bar.y - FOOT, true).line(tab.x, tab.y + round).round(tab.x + round, tab.y, false);
        line = line.line(tab.right() - round, tab.y).round(tab.right(), tab.y + round, true).line(tab.right(), bar.y - FOOT).round(tab.right() + FOOT, bar.y, false);
    }
    line = line.line(right - r, bar.y).round(right, bar.y + r, true).line(right, bottom - r).round(right - r, bottom, false);
    line.line(bar.x + r, bottom).round(bar.x, bottom - r, true).line(bar.x, bar.y + r).round(bar.x + r, bar.y, false)
}

/// The ways to go. The one up is yellow, because it is the one that is always looked for.
fn signpost(s: &mut Scene, r: Rect, act: Act, name: &str, on: bool) {
    let (over, yellow) = (on && s.over == Some(act), act == Act::Up);
    let (ground, part) = match () {
        _ if yellow => (s.c.sign, if on { 1.0 } else { 0.5 }),
        _ if over => (s.c.cap.0, 0.92),
        _ => (s.c.cap.0, if on { s.c.cap.1 } else { s.c.cap.1 * 0.5 }),
    };
    let shown = if over && s.is_pressed(act) { rect(r.x + 2.0, r.y + 1.5, r.w - 4.0, r.h - 3.0) } else { r };
    if s.c.edges {
        s.slab(shown, TALL / 2.0, if on { s.c.sign } else { s.c.ground });
    } else {
        let was = s.fade(part);
        s.p.round(shown, TALL / 2.0, ground);
        s.p.faint(was);
    }
    let words = s.p.words(&wide(name), PLAIN, None);
    let at = (r.x + (r.w - words.w) / 2.0, r.y + (r.h - words.h) / 2.0);
    let ink = if (yellow || s.c.edges) && on { s.c.sign_ink } else if yellow && !s.c.edges { s.c.sign_ink } else { s.c.on_band };
    let was = s.fade(if on || s.c.edges { 1.0 } else { 0.66 });
    s.p.write(&words, at.0, at.1, ink);
    s.p.faint(was);
    if s.focus == Some(act) {
        s.p.ring(rect(r.x - 3.0, r.y - 3.0, r.w + 6.0, r.h + 6.0), TALL / 2.0 + 3.0, 3.0, s.c.on_band);
    }
    s.spot(rect(r.x, r.y - 6.0, r.w, r.h + 12.0), act);
    s.hear_button(r, act, if on { name.into() } else { format!("{name}, nothing there") }, false);
}

/// The way to this place. Every step of it can be pressed, and beside them an address can be typed.
fn address(s: &mut Scene, pane: &Pane, i: usize, r: Rect) {
    s.slab(r, TALL / 2.0, s.c.paper);
    let paper = s.c.on_paper();
    let page = std::mem::replace(&mut s.c, paper);
    s.p.clip(rect(r.x + 6.0, r.y, r.w - 12.0, r.h));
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
        let room = r.w - 10.0 - TALL;
        // Only when they do not all fit, those in the middle leave, and then the long ones get shorter.
        let mut from = 1;
        while from < last && widths[0] + 40.0 + widths[from..].iter().map(|w| w + 9.0).sum::<f32>() > room {
            from += 1;
        }
        let shown: Vec<usize> = (0..steps.len()).filter(|&n| n == 0 || n >= from).collect();
        let free = room - 9.0 * shown.len() as f32 - if from > 1 { 40.0 } else { 0.0 };
        let most = most_each(&shown.iter().map(|&n| widths[n]).collect::<Vec<_>>(), free).unwrap_or(r.w).max(60.0);
        let mut x = r.x + 5.0;
        for (k, n) in shown.into_iter().enumerate() {
            if k > 0 {
                let y = r.y + (r.h - 14.0) / 2.0;
                s.p.patch(&[[x, y], [x + 9.0, y + 7.0], [x, y + 14.0]], if s.c.edges { s.c.ink } else { s.c.hand });
                x += 9.0;
            }
            if k == 1 && from > 1 {
                let dots = s.p.words(&wide("…"), PLAIN, None);
                s.p.write(&dots, x + 8.0, r.y + (r.h - dots.h) / 2.0, s.c.ink);
                x += 31.0;
                let y = r.y + (r.h - 14.0) / 2.0;
                s.p.patch(&[[x, y], [x + 9.0, y + 7.0], [x, y + 14.0]], if s.c.edges { s.c.ink } else { s.c.hand });
                x += 9.0;
            }
            let words = s.p.words(steps[n], PLAIN, Some((widths[n].min(most) - 24.0, 1)));
            let (top, wide_as) = (r.y + (r.h - words.h) / 2.0, words.w + 24.0);
            s.p.write(&words, x + 12.0, top, s.c.ink);
            let spot = rect(x, r.y, wide_as, r.h);
            if n < last {
                let act = Act::Way(i, n);
                if s.over == Some(act) {
                    s.stripe(rect(x + 12.0, top + words.baseline + 5.0, words.w, 2.0), s.c.ink);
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
    s.slab(r, TALL / 2.0, s.c.paper);
    let paper = s.c.on_paper();
    let page = std::mem::replace(&mut s.c, paper);
    s.p.shape(GLASS, rect(0.0, 0.0, 24.0, 24.0), rect(r.x + 14.0, r.y + 9.0, 18.0, 18.0), false, if s.c.edges { s.c.ink } else { s.c.hand });
    let inner = rect(r.x + 38.0, r.y, r.w - 44.0, r.h);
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
        s.p.ring(rect(whole.x - 2.0, whole.y - 2.0, whole.w + 4.0, whole.h + 4.0), TALL / 2.0 + 2.0, 3.5, s.c.glow);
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
