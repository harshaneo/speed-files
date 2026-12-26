//! One side of the window: a big dial with places on it, a list that stands still, and a hand that points at one thing.
//! What the hand holds is on the right, with everything that can be done with it.
//!
//! The rim of the dial is part of a very large circle. Everything on it is turned to face its middle.

pub mod big;
pub mod tiles;

use crate::draw::{Colours, NEW, PLAIN, SMALL, Scene, TALL, ease, mix, number, plain, refused};
use crate::glance::Glance;
use crate::hands::Do;
use crate::kinds::{self, Kind};
use crate::page::{self, Body, HOW_FAR, Page, Place, Row, SINCE, SIZES, SOUGHT, Sort, WHERE};
use crate::read::{self, Reader, Text};
use crate::{Act, Files, Pane, elsewhere, say, stick};
use speed_base::index::{FOLDER, HIDDEN, Id, Index, LINK, READ, ONLINE};
use speed_base::names;
use speed_base::windows::{local, now};
use speed_change::Path;
use speed_window::{Colour, Font, Paint, Pictures, Rect, Role, Thing, Words, rect, wide};
use std::collections::HashSet;

/// How tall a row is. It never changes, so the hand always knows where to go.
pub const GAP: f32 = 48.0;
/// The air above the first row and below the last.
pub const PAD: f32 = 12.0;
/// A little point at the end of the hand.
const POINT: f32 = 24.0;

const NAME: Font = Font { size: 19.0, spacing: 0.0, line: 1.14 };
const PLACE: Font = Font { size: 18.0, spacing: 0.0, line: 1.2 };
/// Which choice `Act::Sift` opens for new things.
const NEW_ONE: usize = 5;
/// So many names of what is in the hand are shown.
const NAMES: usize = 200;

/// One line with what can be done, under the list in a low window.
const STRIP: f32 = 48.0;

/// How a side is divided. All of it follows from how big the side is.
pub struct Lay {
    /// There is room for places on the dial.
    wide: bool,
    /// What the hand holds is under the list instead of next to it.
    narrow: bool,
    /// How far the dial reaches to the right, at its middle.
    rim: f32,
    held_x: f32,
    held_w: f32,
    /// Where the hand ends.
    tip: f32,
}

impl Lay {
    pub fn wide(w: f32, h: f32) -> bool {
        w >= 980.0 && h >= 520.0
    }

    fn of(w: f32, h: f32) -> Lay {
        let wide = Lay::wide(w, h);
        let narrow = w < 600.0;
        let rim = if wide { (w * 0.28).clamp(344.0, 470.0) } else if narrow { 88.0 } else { (w * 0.17).clamp(104.0, 150.0) };
        let held_w = if wide { (w * 0.27).clamp(270.0, 520.0) } else if narrow { w } else { (w * 0.33).clamp(220.0, 330.0) };
        let held_x = w - held_w;
        Lay { wide, narrow, rim, held_x, held_w, tip: if narrow { w - 14.0 } else { held_x - 34.0 } }
    }

    /// How long the part of the hand on the dial is.
    fn blade(&self, w: f32) -> f32 {
        if !self.wide { 110.0 } else if w < 1350.0 { 164.0 } else { 194.0 }
    }

    /// How much room the names of the places have. They end before the hand begins.
    fn names(&self, w: f32) -> f32 {
        self.rim - 24.0 - self.blade(w) - if w < 1350.0 { 22.0 } else { 10.0 }
    }

    /// How far the names of the groups stay away from the rim.
    fn day(&self) -> f32 {
        if self.wide { 58.0 } else { 16.0 }
    }
}

/// The rim of the dial.
#[derive(Clone, Copy)]
pub struct Curve {
    rim: f32,
    radius: f32,
    /// How high its middle is.
    middle: f32,
}

impl Curve {
    /// How much things at this height are turned.
    fn lean(&self, y: f32) -> f32 {
        ((y - self.middle) / self.radius).clamp(-0.6, 0.6).asin()
    }

    pub fn x(&self, y: f32) -> f32 {
        self.rim - self.radius + self.radius * self.lean(y).cos()
    }
}

/// What there is to say about the thing in your hand. It is only worked out again when something changed.
#[derive(Default)]
pub struct Card {
    key: u64,
    /// The row it was in.
    pub row: usize,
    /// The only one in your hand, if it has a path.
    pub path: Option<Path>,
    title: String,
    fact: String,
    /// "Open", or another word if it opens in another way. None if there are several.
    open: Option<&'static str>,
    can: Vec<(String, Do, bool)>,
    photo: Option<Id>,
    /// Names of what is in it, or of all that are picked.
    lines: Vec<String>,
    /// What is said after them, if those are not all.
    rest: Option<String>,
    /// When the thing was changed.
    time: u64,
    /// Said instead of a preview, if there is none.
    none: &'static str,
    /// What was looked for inside of files.
    words: Vec<Vec<u8>>,
    /// Its first words can be read: where it is, and when it was changed.
    read: Option<(Path, u64)>,
    /// All there is to know about it is shown in the frame, instead of what is in it.
    about: bool,
}

/// Counting what is in a folder stops here, so that no one waits for it.
const DEEP: usize = 50_000;
/// With more picked things than this, nobody counts what is in each of them.
const PICKED: usize = 200;

/// What is done most stands first, always in the same order.
fn order(act: Do) -> Option<usize> {
    let all = [Do::Move, Do::Copy, Do::Rename, Do::Delete, Do::OpenWith, Do::Admin, Do::Unpack, Do::Pack, Do::InTab, Do::Biggest, Do::Show, Do::CopyPath, Do::Pin, Do::Unpin, Do::TakeOut, Do::Details, Do::ReadOnly(true), Do::ReadOnly(false), Do::Others];
    all.iter().position(|&a| a == act)
}

impl Files {
    /// Works out what the panels on the right say.
    pub fn prepare(&mut self, index: &Index) {
        self.others_left();
        for i in 0..self.tabs[self.tab].panes.len() {
            let pane = &self.tabs[self.tab].panes[i];
            let to = self.tabs[self.tab].panes.get(1 - i.min(1)).and_then(Pane::folder);
            let minute = if pane.touched { 0 } else { now() / 600_000_000 };
            let key = number((pane.stamp, pane.held, pane.picked.len(), pane.picked_size, pane.picking, pane.touched, to, (minute, self.view.pins.len(), self.shelf.is_counting(), self.details, self.glance.turn())));
            if pane.card.key != key {
                let card = Card { key, row: pane.held, ..self.card(index, i) };
                self.tabs[self.tab].panes[i].card = card;
            }
        }
    }

    fn card(&self, index: &Index, i: usize) -> Card {
        let pane = &self.tabs[self.tab].panes[i];
        let page = &pane.page;
        let its = page.index(index);
        let today = local(now());
        let several = !pane.picked.is_empty();
        let what = self.in_hand_of(index, i);
        let mut card = Card::default();
        if pane.picking && !several {
            card.title = "Nothing picked".into();
            card.fact = "Press the ones you want.".into();
            card.can = vec![("Pick all".into(), Do::PickAll, false), ("Stop picking".into(), Do::PickMore, true)];
            return card;
        }
        let Some(&row) = page.rows.get(pane.held) else {
            return card;
        };
        let mut items = self.items(index, i, &what, true);
        items.retain(|item| order(item.2).is_some());
        if several {
            items.iter_mut().filter(|i| i.2 == Do::Rename && pane.picked.len() > 1).for_each(|i| i.0 = "Rename all".into());
        }
        // There is less room beside the hand than in a menu.
        items.iter_mut().filter(|i| i.2 == Do::Admin).for_each(|i| i.0 = "As administrator".into());
        items.sort_by_key(|item| order(item.2));
        card.can = items.into_iter().map(|(text, _, act)| (text, act, act == Do::Details && self.details)).collect();
        let can_pick = (0..page.rows.len()).filter(|&n| pane.can_pick(n)).take(pane.picked.len() + 2).count();
        if several && can_pick > pane.picked.len() {
            card.can.push(("Pick all".into(), Do::PickAll, false));
        }
        if several && !pane.picking {
            card.can.push(("Pick none".into(), Do::Clear, false));
        }
        if pane.picking {
            card.can.push(("Stop picking".into(), Do::PickMore, true));
        } else if can_pick > 1 {
            card.can.push(("Pick more".into(), Do::PickMore, false));
        }
        if several {
            card.title = say::many(pane.picked.len(), "thing");
            card.fact = if pane.picked_size > 0 { format!("{} together.", say::size(pane.picked_size)) } else { String::new() };
            // With folders among them, it helps to know how much that really is.
            if (2..=PICKED).contains(&pane.picked.len()) {
                let ids: Vec<Id> = pane.picked.iter().filter_map(|p| its.lookup(p)).collect();
                let (mut files, mut deep, mut cut) = (0, false, false);
                for &id in &ids {
                    if its.get(id).flags & (FOLDER | LINK) == FOLDER && its.get(id).is(READ) {
                        let all = its.deep(id, page.hidden, DEEP);
                        (files, deep, cut) = (files + all.0, true, cut || all.2);
                    } else {
                        files += 1;
                    }
                }
                if deep && !cut && files > 0 && page.from().is_none() {
                    card.fact = format!("{} in all. {}", say::many(files, "file"), card.fact).trim_end().into();
                }
            }
            card.lines = pane.picked.iter().take(NAMES).map(|p| plain(speed_change::name_of(p))).collect();
            card.rest = pane.picked.len().checked_sub(NAMES + 1).map(|n| format!("And {} more.", n + 1));
            if let [one] = &pane.picked.iter().take(2).collect::<Vec<_>>()[..] {
                card.title = plain(speed_change::name_of(one));
                card.fact = "Picked. Press others to pick them too.".into();
                card.lines.clear();
            }
            return card;
        }
        card.title = plain(&row_name(page, its, pane.held));
        card.open = Some("Open");
        card.none = "Open it to see what is in it.";
        if let Some(extra) = page.extra(pane.held) {
            card.fact = format!("{}.", upper(&extra.what));
            return card;
        }
        let e = *its.get(row.id);
        let path = page::path(its, row.id);
        if let Some(drive) = row.drive {
            let d = &page.drives[drive];
            card.fact = format!("{} free of {}.", say::size(d.free), say::size(d.total));
        } else {
            let name = names::text(its.name(row.id));
            let mut facts = Vec::new();
            if row.recent || page.spread {
                facts.push(upper(&page::what(page, its, row)));
            }
            let size = page::size(page, its, row);
            let kind = if e.is(FOLDER) { page::inside(page, its, row) } else { kinds::called(&name) };
            facts.push(if size.is_empty() { upper(&kind) } else { format!("{}, {size}", upper(&kind)) });
            // How much is in it all the way down, if that is more than what one sees first.
            if e.flags & (FOLDER | LINK) == FOLDER && page.from().is_none() {
                let (files, folders, cut) = its.deep(row.id, page.hidden, DEEP);
                if folders > 0 && files > 0 {
                    facts.push(if cut { "Very many files in all".into() } else { format!("{} in all", say::many(files, "file")) });
                }
            }
            let when = say::when(e.time, today);
            if !when.is_empty() {
                facts.push(format!("Changed {when}"));
            }
            if e.is(ONLINE) {
                facts.push("Kept online".into());
            }
            if e.is(HIDDEN) {
                facts.push("Hidden".into());
            }
            card.fact = facts.join(". ") + ".";
            card.none = match () {
                _ if e.is(FOLDER) => "Nothing in this folder.",
                _ if e.is(ONLINE) => "Kept online, so there is no preview.",
                _ if e.size == 0 => "This file is empty.",
                _ => "No preview for this one.",
            };
            if e.is(FOLDER) || page.from().is_some_and(|f| f == elsewhere::From::Phone) {
            } else if elsewhere::is_zip(&wide(&name)) && page.from() != Some(elsewhere::From::Zip) {
                card.open = Some("Look in");
            } else if page.from() != Some(elsewhere::From::Zip) && !e.is(ONLINE) && e.size > 0 {
                let sheet = kinds::kind(&name) == Kind::Sheet;
                card.photo = matches!(kinds::kind(&name), Kind::Photo | Kind::Video | Kind::Pdf).then_some(row.id);
                if pane.finding() && pane.filter.inside {
                    card.words = speed_base::words::plain(&plain(pane.field.text()));
                }
                card.read = (!sheet && speed_base::words::how(&name).is_some()).then(|| (path.clone(), e.time));
            }
            if row.recent && !pane.touched && pane.held == 0 {
                let bare = name.rsplit_once('.').map_or(&name[..], |n| if n.0.is_empty() { &name } else { n.0 });
                card.title = format!("{bare}, just as you left it {}.", say::ago(e.time, now()));
            }
        }
        if e.is(FOLDER) && !e.is(LINK) {
            // The newest things in it. A folder with very many is not sorted for this.
            let mut ids: Vec<Id> = if page.hidden { its.inside(row.id).take(5000).collect() } else { its.shown(row.id).take(5000).collect() };
            ids.sort_unstable_by_key(|&id| std::cmp::Reverse(its.get(id).time));
            card.rest = (ids.len() > NAMES).then(|| if ids.len() < 5000 { format!("And {} more.", ids.len() - NAMES) } else { "And many more.".into() });
            card.lines = ids.into_iter().take(NAMES).map(|id| names::text(its.name(id))).collect();
        }
        // Only what is on a drive has more to tell.
        card.about = self.details && card.can.iter().any(|c| c.1 == Do::Details);
        (card.path, card.time) = (Some(path), e.time);
        card
    }
}

fn upper(text: &str) -> String {
    let mut letters = text.chars();
    letters.next().map_or(String::new(), |first| first.to_uppercase().collect::<String>() + letters.as_str())
}

/// What a row is called on the screen.
pub fn row_name(page: &Page, index: &Index, n: usize) -> Vec<u16> {
    let row = page.rows[n];
    match (row.known, row.drive) {
        (Some(known), _) if page.body == Body::Home => wide(kinds::known_name(known)),
        (_, Some(drive)) => wide(&page::drive_name(&page.drives[drive])),
        _ => page.extra(n).map_or_else(|| page::name(index, row.id), |extra| extra.name.clone()),
    }
}

/// Words as big as there is room for: whole words, and no taller than `tall`.
fn fit(p: &Paint, text: &[u16], font: Font, least: f32, w: f32, tall: f32) -> Words {
    let mut size = font.size;
    loop {
        let font = Font { size, ..font };
        let last = size <= least;
        let longest = if last { 0.0 } else { text.split(|&c| c == 32).map(|word| p.words(word, font, None).w).fold(0.0, f32::max) };
        if longest <= w {
            let words = p.words(text, font, Some((w, if last { ((tall / size / font.line) as u32).max(1) } else { 0 })));
            if last || words.h <= tall {
                return words;
            }
        }
        size = (size - if size > 40.0 { 3.0 } else { 2.0 }).max(least);
    }
}

/// How the inside of a side is seen by the parts that draw it.
pub struct Here<'a> {
    i: usize,
    area: Rect,
    lay: Lay,
    curve: Curve,
    list: Rect,
    /// Where the hand is now.
    hand: f32,
    tip: f32,
    /// "Open" stands in the hand.
    opens: bool,
    pictures: &'a Pictures,
}

#[expect(clippy::too_many_arguments)]
pub fn draw_pane(s: &mut Scene, pane: &mut Pane, i: usize, area: Rect, (header, free): (f32, Option<(f32, f32)>), cover: f32, step: f32, aside: bool, pictures: &Pictures, glance: &Glance) {
    let lay = Lay::of(area.w, area.h);
    let whole = s.c;
    if aside {
        // Only the side you work in has a hand in full colour.
        s.c = Colours { hand: if whole.edges { whole.ink } else { mix(whole.ink, whole.ground, 0.65) }, on: whole.ground, ..whole };
    }
    s.spot(area, Act::Pane(i));

    // First the words above the list, because the list starts under them. They are drawn in front of the dial.
    let left = area.x + if lay.narrow { 16.0 } else { lay.rim + 26.0 };
    let right = area.x + if lay.narrow { area.w - 16.0 } else { lay.held_x - 20.0 };
    let title = title(s, pane, right - left);
    let y = header + if lay.wide { 14.0 } else { 4.0 };
    let buttons = if lay.wide { Vec::new() } else { buttons(pane, i, s.hands.history.can_undo()).concat() };
    let head = lay.wide.then(|| Head::of(s, pane, i, left, right, header, free));
    let top = match &head {
        Some(head) => head.end + 4.0,
        None => info(s, pane, i, &title, &buttons, (left, y), right, area.h, false) + 4.0,
    };
    let room = area.h - top;
    let rows = pane.page.rows.len();
    let half = (room * 0.5).clamp(160.0, 480.0);
    let list_h = match () {
        _ if !lay.narrow => room,
        _ if room - half >= 150.0 => half,
        // Too low for all of it. What can be done stays, on one line, and a name is changed there.
        _ if s.hands.naming.is_some() && !aside => room - 120.0,
        _ if room - STRIP >= 110.0 && rows > 0 => room - STRIP,
        _ => room,
    }
    .max(GAP);
    let list = rect(area.x, top, area.w, list_h);
    tiles::measure(pane, area, &lay);
    let span = if lay.narrow { list_h } else { area.h };
    let radius = (span * 1.9).max(420.0).max(list_h * list_h / if area.w < 1350.0 { 170.0 } else { 240.0 });
    let curve = Curve { rim: area.x + lay.rim, radius, middle: top + list_h / 2.0 };

    // The dial itself.
    // With a line around it, it starts below the top, so the line never crosses the words there.
    s.p.clip(if lay.narrow { list } else if s.c.edges { rect(area.x, header, area.w, area.h - header) } else { area });
    s.p.disc(curve.rim - radius, curve.middle, radius, if s.c.edges { s.c.ink } else { s.c.dial });
    if s.c.edges {
        s.p.disc(curve.rim - radius, curve.middle, radius - 3.0, s.c.dial);
    }
    s.p.unclip();
    pane.dial = (!lay.narrow).then_some((area.x, curve));
    if lay.narrow {
        s.spot(rect(area.x, top, lay.rim, list_h), Act::Dial(i));
    } else {
        s.spot(rect(area.x, 0.0, lay.rim, area.h), Act::Dial(i));
    }
    match &head {
        Some(head) => {
            // It reaches into the top of the window.
            let room = std::mem::replace(&mut s.room, rect(area.x, 0.0, area.w, area.h));
            head.draw(s, pane, i);
            s.room = room;
        }
        None => _ = info(s, pane, i, &title, &buttons, (left, y), right, area.h, true),
    }

    // Where the list is. Everything that scrolls or points asks these.
    // When the window gets smaller, what is in the hand stays in view.
    let at = pane.row_top(pane.held) - pane.scroll;
    pane.show |= pane.view > list_h + 1.0 && ((at >= 0.0 && at + pane.gap <= pane.view) || (s.hands.naming.is_some() && !aside));
    (pane.area, pane.view) = (list, list_h);
    pane.tall = if rows == 0 { 0.0 } else { PAD * 2.0 + rows.div_ceil(pane.cols) as f32 * pane.gap + if lay.narrow { 0.0 } else { cover } };
    pane.held = pane.held.min(rows.saturating_sub(1));
    if std::mem::take(&mut pane.show) && rows > 0 {
        pane.show_row(pane.held);
        if pane.came.elapsed().as_millis() < 100 {
            pane.scroll = pane.goal;
        }
    }
    pane.scroll = pane.scroll.min((pane.tall - pane.view).max(0.0));

    match pane.page.body {
        Body::Empty(words) if !words.is_empty() => {
            let font = Font { size: if lay.wide { 30.0 } else { 23.0 }, spacing: -0.015, line: 1.16 };
            let at = s.p.words(&wide(words), font, Some(((right - left).max(120.0), 0)));
            let x = if lay.narrow { area.x + lay.rim + 16.0 } else { left };
            let at = if lay.narrow { s.p.words(&wide(words), font, Some(((area.right() - x - 16.0).max(120.0), 0))) } else { at };
            s.p.write(&at, x, top + 14.0, s.c.ink);
            s.hear_words(rect(x, top + 14.0, at.w, at.h), words);
        }
        _ => {}
    }
    // "Open" stands in the hand, unless the name needs that room. Then it is a big button next to it, or below it.
    // A tile has no room for it.
    let opens = if pane.tiles { false } else if lay.narrow { area.h - list.bottom() < 150.0 } else { lay.tip - lay.rim >= 330.0 };
    let mut here = Here { i, area, lay, curve, list, hand: 0.0, tip: 0.0, opens, pictures };
    here.tip = area.x + here.lay.tip;
    let mut taken = Vec::new();
    if rows > 0 {
        here.hand = move_hand(s, pane, step) + top - pane.scroll;
        taken = draw_list(s, pane, &here);
    }
    if here.lay.wide {
        let page = s.c;
        s.c = page.on_dial();
        pane.short = !places(s, pane, i, area, header, cover, (here.lay.names(area.w), &taken));
        s.c = page;
    } else {
        pane.short = true;
    }
    if (rows > 0 || pane.picking) && (!here.lay.narrow || area.h - list.bottom() >= STRIP) {
        let off = if area.h - list.bottom() > 60.0 { 10.0 } else { 2.0 };
        let held = if here.lay.narrow { rect(area.x + 16.0, list.bottom() + off, area.w - 32.0, area.h - list.bottom() - off) } else { rect(area.x + here.lay.held_x, y, here.lay.held_w - if here.lay.wide { 24.0 } else { 18.0 }, area.h - y) };
        let mut read = std::mem::take(&mut pane.read);
        read.away();
        draw_held(s, pane, &here, held, glance, &mut read, step);
        pane.read = read;
    } else {
        pane.read.away();
        if here.lay.wide {
            // Nothing is in the hand, and the frame still keeps its place.
            let r = rect(area.x + here.lay.held_x, y, here.lay.held_w - 24.0, area.h - y);
            let top = frame_top(r.y, big_name(r.w), area.h);
            read::only_say(s, rect(r.x, top, r.w, area.h - top - 20.0), "Nothing to look at here.");
        }
    }
    s.c = whole;
}

// ---------- The words above the list ----------

type Buttons = Vec<(String, Act, bool)>;

fn title(s: &Scene, pane: &Pane, w: f32) -> Words {
    let text = if pane.finding() { wide("Found") } else { pane.page.title.clone() };
    fit(s.p, &text, Font { size: 32.0, spacing: -0.025, line: 1.04 }, 22.0, w, 76.0)
}

/// What stands above the list in a wide side: the stick with the name and the way beside it, and one line of buttons.
/// Its size never depends on the name, so what was pressed can be pressed again in the next folder.
struct Head {
    top: f32,
    left: f32,
    right: f32,
    title: Words,
    /// Where each button stands.
    places: Vec<(f32, f32, (String, Act, bool))>,
    end: f32,
}

/// The name has to have at least so much room to stand beside the buttons of the window.
const BESIDE: f32 = 220.0;
/// Air between buttons that belong together and the next ones.
const APART: f32 = 16.0;

impl Head {
    fn of(s: &Scene, pane: &Pane, i: usize, left: f32, right: f32, header: f32, free: Option<(f32, f32)>) -> Head {
        let from = left + stick::room(true);
        let high = free.filter(|f| f.0 + 20.0 <= left && f.1 - 24.0 - from >= BESIDE);
        let (top, end) = high.map_or((header - 2.0, right), |f| (0.0, right.min(f.1 - 24.0)));
        let text = if pane.finding() { wide("Found") } else { pane.page.title.clone() };
        let title = fit(s.p, &text, Font { size: 42.0, spacing: -0.025, line: 1.04 }, 22.0, end - from, 50.0);
        let [sorts, more] = buttons(pane, i, s.hands.history.can_undo());
        let (sorts, views): (Buttons, Buttons) = sorts.into_iter().partition(|b| matches!(b.1, Act::Sort(..)));
        let (sifts, more): (Buttons, Buttons) = more.into_iter().partition(|b| matches!(b.1, Act::Sift(_, 0..=4)));
        let mut places: Vec<(f32, f32, (String, Act, bool))> = Vec::new();
        let mut y = top + 100.0;
        let mut line = |all: Vec<Buttons>, y: &mut f32| {
            let mut x = left;
            for group in all.into_iter().filter(|g| !g.is_empty()) {
                let widths: Vec<f32> = group.iter().map(|b| s.width(&b.0).max(24.0) + s.gap()).collect();
                // What belongs together stays together. The hidden things only come along if there is room.
                let needed: f32 = group.iter().zip(&widths).filter(|(b, _)| !matches!(b.1, Act::For(_, Do::Hidden(_)))).map(|(_, w)| w).sum();
                if x > left && needed > 0.0 && x + needed - s.gap() > right {
                    (x, *y) = (left, *y + TALL);
                }
                for (button, w) in group.into_iter().zip(widths) {
                    if x > left && x + w - s.gap() > right {
                        // The hidden things are in the facts and under "Look" as well.
                        if matches!(button.1, Act::For(_, Do::Hidden(_))) {
                            continue;
                        }
                        (x, *y) = (left, *y + TALL);
                    }
                    places.push((x, *y, button));
                    x += w;
                }
                x += APART;
            }
            if x > left {
                *y += TALL;
            }
        };
        line(vec![sorts, views, more], &mut y);
        line(vec![sifts], &mut y);
        Head { top, left, right, title, places, end: y }
    }

    fn draw(&self, s: &mut Scene, pane: &Pane, i: usize) {
        let Head { top, left, right, title, .. } = self;
        let about = pane.page.about.clone();
        stick::draw(s, pane, i, *left, top + 7.0, true);
        let from = left + stick::room(true);
        let y = top + 4.0 + (50.0 - title.h) / 2.0;
        s.p.write(title, from - title.air().clamp(-4.0, 4.0), y, s.c.ink);
        s.hear_words(rect(from, y, title.w, title.h), &plain(&pane.page.title));
        // The way back, and then how much is in it. While you are at the stick, it says there where it leads.
        let says = stick::says(s, pane, i);
        let words = says.as_ref().unwrap_or(&about);
        let least = if words.is_empty() { 0.0 } else { (s.p.words(&wide(words), SMALL, None).w + 8.0).min((right - from) * 0.45) };
        let mut at = from;
        if !pane.page.way.is_empty() {
            at = way(s, &pane.page, i, from, top + 50.0, right - from - least) + 6.0;
        }
        if !words.is_empty() {
            let line = s.p.words(&wide(words), SMALL, Some(((right - at).max(60.0), 1)));
            let y = top + 51.0 + (TALL - line.h) / 2.0;
            s.p.write(&line, at, y, s.c.ink);
            if says.is_none() {
                s.hear_words(rect(at, y, line.w, line.h), words);
            }
        }
        s.pen = s.c.ink;
        for (x, y, (text, act, on)) in &self.places {
            s.button(*x, *y, TALL, &wide(text), *act, *on, right - left);
        }
    }
}

/// The ways to sort, and what else belongs to the whole page.
fn buttons(pane: &Pane, i: usize, undo: bool) -> [Buttons; 2] {
    let page = &pane.page;
    let (mut sorts, mut more) = (Vec::new(), Vec::new());
    if page.body == Body::List && page.rows.len() > 1 {
        let now = pane.sorted_by();
        if pane.finding() {
            sorts.push(("Best first".into(), Act::Sort(i, Sort::Best), now == Sort::Best));
        }
        sorts.extend([("Newest", Sort::Newest), ("A to Z", Sort::Name), ("Biggest", Sort::Biggest)].map(|(text, by)| (text.into(), Act::Sort(i, by), now == by)));
        sorts.push(("List".into(), Act::Tiles(i, false), !pane.tiles));
        sorts.push(("Tiles".into(), Act::Tiles(i, true), pane.tiles));
    }
    if page.sifts {
        let filter = pane.filter;
        let kind = SOUGHT.iter().find(|k| k.0 == filter.kind).map_or("", |k| k.1);
        let time = SINCE.iter().find(|t| t.0 == filter.time).map_or("", |t| t.1);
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
        }
    }
    if pane.made_in().is_some() {
        more.push(("New".into(), Act::Sift(i, NEW_ONE), false));
    }
    if undo {
        more.push(("Undo".into(), Act::For(i, Do::Undo), false));
    }
    if matches!(pane.place, Place::Zip(..)) && !pane.finding() && page.body == Body::List {
        more.push(("Unpack all of it".into(), Act::For(i, Do::Unpack), false));
    }
    if page.unseen > 0 {
        more.push((format!("Show {} hidden", say::count(page.unseen)), Act::For(i, Do::Hidden(true)), false));
    } else if page.hidden && !pane.finding() && matches!(pane.place, Place::At(_)) {
        more.push(("Leave hidden things out".into(), Act::For(i, Do::Hidden(false)), false));
    }
    [sorts, more]
}

/// The same in a smaller side, where every line counts: drawn, or only how far down it goes.
#[expect(clippy::too_many_arguments)]
fn info(s: &mut Scene, pane: &Pane, i: usize, title: &Words, buttons: &[(String, Act, bool)], from: (f32, f32), right: f32, h: f32, show: bool) -> f32 {
    let (left, mut y) = from;
    let about = pane.page.about.clone();
    // In a low window the list needs the room. New things and hidden ones are in the menu of the right button too.
    let buttons: Buttons = buttons.iter().filter(|b| h >= 560.0 || pane.page.sifts || matches!(b.1, Act::Sort(..) | Act::Tiles(..))).cloned().collect();
    if !pane.page.way.is_empty() {
        if show {
            way(s, &pane.page, i, left, y - 8.0, right - left);
        }
        y += 30.0;
    }
    if show {
        s.p.write(title, left - title.air().clamp(-4.0, 4.0), y, s.c.ink);
        s.hear_words(rect(left, y, title.w, title.h), &plain(&pane.page.title));
    }
    y += title.h + 2.0;
    if pane.finding() {
        let words = s.p.words(&wide(&about), PLAIN, Some((right - left, 2)));
        // While you are at the stick, it says here where it leads.
        let says = if show { stick::says(s, pane, i) } else { None };
        if let Some(says) = says {
            stick::write(s, &says, left, y + 4.0, right - left);
        } else if show && !about.is_empty() {
            s.p.write(&words, left, y + 4.0, s.c.ink);
        }
        y += if about.is_empty() { 0.0 } else { words.h + 6.0 };
    }
    if show && !about.is_empty() {
        s.hear_words(rect(left, from.1, right - left, y - from.1), &about);
    }
    y += 5.0;
    // The stick stands in front of the first line of buttons.
    let from = left + stick::room(false);
    if show {
        stick::draw(s, pane, i, left, y, false);
        s.pen = s.c.ink;
        s.flow(&buttons, (left, y), (from, y), right);
    }
    let mut x = from;
    for button in &buttons {
        let w = s.width(&button.0).min(right - left).max(24.0) + s.gap();
        if x > left && x + w - s.gap() > right {
            (x, y) = (left, y + TALL);
        }
        x += w;
    }
    y + TALL
}

/// How wide each may be at most, so that all of them fit. Nothing when they fit as they are.
fn most_each(widths: &mut [f32], mut free: f32) -> Option<f32> {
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

/// The way back, beside or above the title it leads to, and where it ends. A long one keeps its start and its last two steps.
fn way(s: &mut Scene, page: &Page, pane: usize, x: f32, y: f32, room: f32) -> f32 {
    let steps = &page.way;
    let shown: Vec<usize> = (0..steps.len()).filter(|&i| steps.len() < 4 || i == 0 || i + 3 > steps.len()).collect();
    // Only when they do not all fit, the long ones get shorter. What a short one leaves over is theirs.
    let mut wide_as: Vec<f32> = shown.iter().map(|&i| s.p.words(&steps[i].0, PLAIN, None).w.max(26.0)).collect();
    let free = room - 18.0 * shown.len() as f32 - if steps.len() < 4 { 0.0 } else { 34.0 };
    let most = most_each(&mut wide_as, free).unwrap_or(room).max(50.0);
    let dots = s.p.words(&wide("…"), PLAIN, None);
    let mut at = x;
    let mut last = 0;
    for i in shown {
        if i > last + 1 {
            s.p.write(&dots, at, y + (TALL - dots.h) / 2.0, s.c.ink);
            at += dots.w + 18.0;
        }
        last = i;
        let act = Act::Way(pane, i);
        if s.target == Some(act) {
            // What is dragged would go here, so it turns around, like the window's buttons do.
            let words = s.p.words(&steps[i].0, PLAIN, Some((most, 1)));
            s.p.fill(rect(at - 6.0, y + 7.0, words.w + 12.0, 30.0), s.c.ink);
            s.p.write(&words, at, y + (TALL - words.h) / 2.0, s.c.ground);
            s.spot(rect(at, y, words.w.max(44.0), TALL), act);
            at += words.w + 18.0;
        } else {
            s.flat = true;
            at += s.button(at, y, TALL, &steps[i].0, act, false, most).max(26.0) + 18.0;
            s.flat = false;
        }
    }
    at
}

// ---------- The places on the dial ----------

/// Gives whether all of them fit.
fn places(s: &mut Scene, pane: &Pane, i: usize, area: Rect, header: f32, cover: f32, (room, taken): (f32, &[[f32; 2]])) -> bool {
    let spots = &pane.page.spots;
    let from = header + 22.0;
    let fits = ((area.h - from - 10.0) / TALL).max(0.0) as usize;
    // The place you are in, or the nearest one on the way to it.
    let is = |place: &Place| spots.iter().position(|spot| spot.place == *place);
    let now = is(&pane.place).filter(|_| !pane.finding()).or_else(|| if pane.finding() { None } else { pane.page.way.iter().rev().filter(|w| w.1 != Place::Home).find_map(|w| is(&w.1)) });
    for (n, spot) in spots.iter().enumerate().take(fits) {
        let act = Act::Place(i, n);
        let r = rect(area.x + 16.0, from + TALL * n as f32, room + 8.0, TALL);
        let (mut ink, mut ground) = (s.c.ink, s.c.dial);
        // A long name goes on until something else on the dial is in its way.
        let most = taken.iter().filter(|t| (t[1] - r.y - TALL / 2.0).abs() < 24.0).fold(room + 4.0, |most, t| most.min(t[0] - 10.0 - r.x - 46.0));
        let words = s.p.words(&spot.name, PLACE, Some((most, 1)));
        // What shows that it is chosen always goes around the whole name.
        let around = r.w.max(46.0 + words.w + 14.0);
        if s.target == Some(act) {
            s.p.fill(rect(r.x, r.y + 3.0, around, TALL - 6.0), ink);
            (ink, ground) = (ground, ink);
        }
        let mut floor = r.y + (TALL + 24.0) / 2.0;
        let plate = s.stands() && s.target != Some(act) && now == Some(n);
        let mut sunk = 0.0;
        if plate {
            // The place you are in is a button that stays down, of the same black as the page.
            ground = s.c.on;
            let face = s.block(rect(r.x - 4.0, r.y, around + 4.0, TALL - 2.0), ground, true);
            sunk = face.y + face.h / 2.0 - (r.y + TALL / 2.0);
            floor += sunk;
        }
        s.icon(spot.icon, r.x + 8.0 + if spot.icon.view.x > 8.0 { 3.0 } else { 0.0 }, floor, 24.0, ink, ground);
        let (x, y) = (r.x + 46.0, r.y + (TALL - words.h) / 2.0 + sunk);
        s.p.write(&words, x, y, ink);
        if (now == Some(n) || s.over == Some(act)) && !plate {
            let thick = if now == Some(n) { 3.0 } else { 2.0 };
            s.p.line(x, y + words.baseline + 5.0 + thick, words.w, thick, ink);
        }
        if s.focus == Some(act) {
            s.show_focus(rect(r.x, r.y + 3.0, around, TALL - 6.0), ink);
        }
        let r = rect(r.x, r.y, around, TALL);
        s.spot(r, act);
        s.hear_button(r, act, plain(&spot.name), now == Some(n));
    }
    let end = from + TALL * spots.len().min(fits) as f32;
    if area.h - end >= 150.0 && cover < 1.0 {
        gauge(s, pane, rect(area.x + 24.0, area.h - 26.0 - 44.0 - 70.0 - 8.0, 124.0, 70.0));
    }
    spots.len() <= fits
}

/// How much is free, as a watch shows how long it will still run.
fn gauge(s: &mut Scene, pane: &Pane, r: Rect) {
    let letter = match &pane.place {
        Place::At(at) | Place::Biggest(at) | Place::Zip(at, _) if at.get(1) == Some(&58) => at.first().copied(),
        _ => None,
    };
    let these: Vec<_> = pane.page.drives.iter().filter(|d| letter.is_none_or(|l| (d.letter as u16) == l)).collect();
    let (free, total) = these.iter().fold((0u64, 0u64), |all, d| (all.0 + d.free, all.1 + d.total));
    if total == 0 {
        return;
    }
    let part = (free as f64 / total as f64).min(1.0) as f32;
    let (x, y) = (r.x + 62.0, r.y + 64.0);
    let at = |part: f32, radius: f32| {
        let turn = std::f32::consts::PI * (1.0 - part);
        [x + radius * turn.cos(), y - radius * turn.sin()]
    };
    for k in 0..25 {
        let k = k as f32 / 24.0;
        s.p.stroke(at(k, 44.0), at(k, 58.0), if k <= part { 5.0 } else { 1.5 }, s.c.ink);
    }
    let (tip, side) = (at(part, 52.0), std::f32::consts::PI * (1.0 - part));
    let (dx, dy) = (5.0 * side.sin(), 5.0 * side.cos());
    s.p.patch(&[[x - dx, y - dy], tip, [x + dx, y + dy]], if s.c.edges { s.c.ink } else { s.c.hand });
    let words = [format!("{} free", say::size(free)), format!("of {}", say::size(total))];
    for (n, text) in words.iter().enumerate() {
        let line = s.p.words(&wide(text), Font { size: 16.0, ..PLAIN }, None);
        s.p.write(&line, r.x, r.bottom() + 6.0 + 21.0 * n as f32, s.c.ink);
    }
    s.hear_words(rect(r.x, r.y, 160.0, r.h + 48.0), &words.join(" "));
}

// ---------- The list and the hand ----------

/// The hand swings to its row and settles there. Gives where it is, from the top of the list.
fn move_hand(s: &mut Scene, pane: &mut Pane, step: f32) -> f32 {
    let goal = pane.row_top(pane.held) + pane.gap / 2.0;
    let (mut at, mut speed) = pane.hand;
    if !s.motion || !at.is_finite() {
        (at, speed) = (goal, 0.0);
    }
    // From far away it only comes the last part of the way.
    at = at.clamp(goal - pane.view, goal + pane.view);
    let mut left = step.max(0.004);
    while left > 0.0 {
        let dt = left.min(0.004);
        speed += (420.0 * (goal - at) - 36.0 * speed) * dt;
        at += speed * dt;
        left -= dt;
    }
    if (goal - at).abs() < 0.2 && speed.abs() < 6.0 {
        (at, speed) = (goal, 0.0);
    } else {
        s.more = true;
    }
    pane.hand = (at, speed);
    at
}

/// How a row is drawn: in the list, or in the hand that lies over it.
#[derive(Clone, Copy)]
struct Look {
    ink: Colour,
    ground: Colour,
    held: bool,
}

/// Gives where the words and the hand on the dial begin, because the places are left of them.
fn draw_list(s: &mut Scene, pane: &Pane, here: &Here) -> Vec<[f32; 2]> {
    let Here { i, area, lay, curve, list, hand, tip, .. } = here;
    let page = &pane.page;
    let rows = page.rows.len();
    s.p.clip(*list);
    s.inside = s.hear(*list, None, number((i, "list", &page.title)), Thing { role: Role::List, name: plain(&page.title), ..Thing::default() });

    // A new page rolls in by a part of a row.
    let part = ease(pane.came, 0.32, s.motion);
    s.more |= part < 1.0;
    let roll = (1.0 - part) * GAP * 0.8;
    let glide = 1.0 - ease(pane.glide_since, 0.22, s.motion && !pane.glide.is_empty());
    s.more |= glide > 0.0;
    let base = list.y - pane.scroll + roll;
    let (cols, gap) = (pane.cols, pane.gap);
    let middle = |n: usize| base + pane.row_top(n) + gap / 2.0;
    let from = (((pane.scroll - PAD - roll) / gap).floor().max(1.0) as usize - 1) * cols;
    let to = ((((pane.scroll - roll + list.h) / gap).ceil().max(0.0) as usize + 1) * cols).min(rows);

    let cares = s.hands.cares() || !pane.picked.is_empty();
    let mut last_way = 0.0;
    let mut shown: Vec<(usize, f32, Option<Path>)> = Vec::new();
    for (n, &Row { id, extra, .. }) in page.rows.iter().enumerate().take(to).skip(from) {
        let path = (cares && extra.is_none()).then(|| page::path(s.index, id));
        // What was not in view before comes along with its neighbour. What is new is simply there.
        let is_new = path.as_ref().is_some_and(|p| s.hands.fresh.contains(p));
        let mut y = middle(n);
        if glide > 0.0 && !is_new {
            last_way = pane.glide.get(&id).copied().unwrap_or(last_way);
            y += last_way * glide;
        }
        shown.push((n, y, path));
    }

    // The marks on the rim: one for every thing, longer when it is bigger.
    // A line of tiles has as many small ones as fit, and its biggest thing counts.
    let small = ((gap / 9.6 - 1.0) / 2.0).round();
    for line in shown.chunks(cols) {
        let y = &line[0].1;
        let size = line.iter().map(|(n, ..)| s.index.get(page.rows[*n].id).size).max().unwrap_or(0);
        let long = if lay.wide { 8.0 + ((size as f32 / 1e6 + 0.001).log10() + 3.0).clamp(0.0, 8.0) * 4.0 } else { 8.0 };
        let (x, lean) = (curve.x(*y), curve.lean(*y));
        s.p.turn(x, *y, lean);
        s.p.fill(rect(x - 4.0 - long, y - 2.0, long, 4.0), s.c.word);
        if pane.tiles {
            s.p.level();
        }
        for k in (1..=small as usize).flat_map(|k| [-(k as f32), k as f32]) {
            let off = k * gap / (small * 2.0 + 1.0);
            if pane.tiles {
                // So far from the middle, each has its own place on the rim.
                let (x, y) = (curve.x(y + off), y + off);
                s.p.turn(x, y, curve.lean(y));
                s.p.fill(rect(x - 11.0, y - 1.0, 7.0, 2.0), s.c.word);
                s.p.level();
            } else {
                s.p.fill(rect(x - 11.0, y + off - 1.0, 7.0, 2.0), s.c.word);
            }
        }
        if !pane.tiles {
            s.p.level();
        }
    }

    // The names of the groups, on the dial. The one you are in stays in sight.
    let day = Font { size: if lay.wide { 16.0 } else if lay.narrow { 13.0 } else { 14.0 }, spacing: 0.0, line: 1.15 };
    let most = if lay.wide { 120.0 } else { lay.rim - lay.day() - 6.0 };
    let mut taken = Vec::new();
    let first = page.groups.partition_point(|g| g.from <= from + 1).saturating_sub(1);
    for (g, group) in page.groups.iter().enumerate().skip(first).take_while(|g| g.1.from < to) {
        // In tiles, a group is named next to the first line that starts with it.
        let Some(leads) = tiles::leads(pane, g) else { continue };
        let next = page.groups.get(g + 1).map_or(f32::MAX, |next| middle(next.from.div_ceil(cols) * cols) - GAP);
        let y = middle(leads).max(list.y + GAP / 2.0 + 2.0).min(next);
        if y < list.y - GAP {
            continue;
        }
        let words = s.p.words(&wide(&group.name), day, Some((most, 2)));
        let x = curve.x(y);
        // The hand says it as well, and it lies on top.
        if (y - hand).abs() >= 36.0 {
            s.p.turn(x, y, curve.lean(y));
            s.p.write(&words, x - lay.day() - words.w, y - words.h / 2.0, s.c.word);
            let (far, lean) = (lay.day() + words.w, curve.lean(y));
            taken.push([x - far * lean.cos(), y - far * lean.sin()]);
            if s.over == Some(Act::Day(*i, g)) {
                s.p.line(x - lay.day() - words.w, y + words.h / 2.0 + 3.0, words.w, 2.0, s.c.word);
            }
            s.p.level();
        }
        let r = rect(x - lay.day() - words.w - 6.0, y - 22.0 - (words.w / 2.0 + lay.day()) * curve.lean(y).sin(), words.w + 12.0, TALL);
        s.spot(r, Act::Day(*i, g));
        s.hear_button(r, Act::Day(*i, g), group.name.clone(), false);
    }

    let calm = Look { ink: s.c.ink, ground: s.c.ground, held: false };
    for (n, y, path) in &shown {
        if pane.tiles {
            tiles::draw(s, pane, here, *n, *y, path.as_ref());
        } else {
            draw_row(s, pane, here, *n, *y, path.as_ref(), calm);
        }
    }
    // At tiles it only points, from the rim.
    let (tip, point) = if pane.tiles { (&(area.x + lay.rim + 14.0), 16.0) } else { (tip, POINT) };

    // The hand: a blade on the dial, and a bar over the row.
    let hand = *hand + roll;
    let (x, lean, blade) = (curve.x(hand), curve.lean(hand), lay.blade(area.w));
    taken.push([x - blade * lean.cos(), hand - blade * lean.sin()]);
    let half = GAP / 2.0;
    let (waist, end) = if !lay.wide { (0.0, half) } else if blade > 170.0 { (84.0, half * 0.1) } else { (48.0, half * 0.2) };
    let (sin, cos) = lean.sin_cos();
    let start = x.floor() - 2.0; // on a whole pixel and over the blade, so no seam shows
    if s.stands() {
        // Its ends are round, as those of the buttons are.
        let blade_end = |t: f32| half * (1.0 - (1.0 - t) * (1.0 - t)).sqrt();
        let long = if lay.wide { waist * 1.3 } else { 0.0 };
        let round = |from: f32, by: f32| -> Vec<[f32; 2]> {
            let one = |n: i32, up: f32| {
                let t = (n as f32 / 24.0).powi(2);
                [from + by * t, hand + up * blade_end(t)]
            };
            (0..=24).rev().map(|n| one(n, -1.0)).chain((1..=24).map(|n| one(n, 1.0))).collect()
        };
        let (at, colour) = (hand, s.c.hand);
        s.p.turn(x, at, lean);
        if lay.wide {
            let mut leaf = round(x - blade, long);
            leaf.extend([[x + 1.0, at + half], [x + 1.0, at - half]]);
            s.p.patch(&leaf, colour);
        } else {
            s.p.fill(rect(x - blade, at - half, blade + 1.0, GAP), colour);
        }
        s.p.level();
        for side in [-half, half] {
            s.p.patch(&[[x, at], [x - side * sin, at + side * cos], [x + 0.5, at + side]], colour);
        }
        let mut bar = round(*tip, -point * if pane.tiles { 1.0 } else { 1.4 });
        bar.extend([[start, at + half], [start, at - half]]);
        s.p.patch(&bar, colour);
    } else {
        s.p.turn(x, hand, lean);
        if lay.wide {
            s.p.patch(&[[x - blade, hand - end], [x - blade + waist, hand - half], [x + 1.0, hand - half], [x + 1.0, hand + half], [x - blade + waist, hand + half], [x - blade, hand + end]], s.c.hand);
        } else {
            s.p.fill(rect(x - blade, hand - half, blade + 1.0, GAP), s.c.hand);
        }
        s.p.level();
        // Where they meet, the turn leaves a small gap above or below.
        for side in [-half, half] {
            s.p.patch(&[[x, hand], [x - side * sin, hand + side * cos], [x + 0.5, hand + side]], s.c.hand);
        }
        s.p.patch(&[[start, hand - half], [tip - point, hand - half], [*tip, hand], [tip - point, hand + half], [start, hand + half]], s.c.hand);
    }
    let row = shown.iter().find(|r| r.0 == pane.held).map(|r| r.0).unwrap_or(pane.held);
    let g = page.groups.partition_point(|g| g.from <= row).wrapping_sub(1);
    if let Some(group) = page.groups.get(g) {
        let words = s.p.words(&wide(&group.name), day, Some((most.min(blade - lay.day() - 8.0), 2)));
        s.p.turn(x, hand, lean);
        s.p.write(&words, x - lay.day() - words.w, hand - words.h / 2.0, s.c.on);
        if s.over == Some(Act::Day(*i, g)) {
            s.p.line(x - lay.day() - words.w, hand + words.h / 2.0 + 1.0, words.w, 2.0, s.c.on);
        }
        s.p.level();
        // It opens the list of days here as well, like the same words on the dial.
        s.spot(rect(x - lay.day() - words.w - 6.0, hand - 22.0 - (words.w / 2.0 + lay.day()) * lean.sin(), words.w + 12.0, TALL).within(*list), Act::Day(*i, g));
    }
    s.p.unclip();

    // What lies under it is written again in its own colours, so words change colour exactly at its edge.
    let bar = rect(x, hand - half, tip - x, GAP).within(*list);
    if pane.tiles {
        // The part of the hand on the dial holds it too.
        let r = rect(x - if lay.wide { 100.0 } else { 10.0 }, bar.y, tip - x + 100.0, bar.h).within(rect(area.x, list.y, tip - area.x, list.h));
        s.spot(r, Act::Row(*i, pane.held));
    } else if bar.h > 0.0 {
        s.p.clip(bar);
        let look = Look { ink: s.c.on, ground: s.c.hand, held: true };
        for (n, y, path) in shown.iter().filter(|r| (r.1 - hand).abs() < GAP) {
            draw_row(s, pane, here, *n, *y, path.as_ref(), look);
        }
        s.p.unclip();
        if let Some(open) = pane.card.open.filter(|_| here.opens && !pane.picking) {
            let act = Act::Open(*i);
            let words = s.p.words(&wide(open), PLACE, None);
            let (wx, wy) = (tip - 50.0 - words.w, hand - words.h / 2.0);
            let thick = if s.over == Some(act) || s.focus == Some(act) { 4.0 } else { 2.0 };
            s.p.clip(*list);
            s.p.write(&words, wx, wy, s.c.on);
            s.p.line(wx, wy + words.baseline + 4.0 + thick, words.w, thick, s.c.on);
            s.p.unclip();
            let r = rect(tip - 140.0, hand - half, 126.0, GAP).within(*list);
            s.spot(r, act);
            s.hear_button(r, act, format!("{open} {}", plain(&row_name(page, s.index, pane.held))), false);
        }
    }
    s.inside = 0;

    // The scroll bar stands between the list and what is in your hand.
    if pane.tall > pane.view + 1.0 {
        let act = Act::Bar(*i);
        let (top, tall) = pane.handle();
        let x = if lay.narrow { area.right() - 9.0 } else { area.x + lay.held_x - 18.0 };
        scroll_bar(s, act, x, top, tall, rect(x - 6.0, list.y, 20.0, list.h));
    }
    taken
}

/// The handle of a scroll bar, and where it can be pressed.
pub fn scroll_bar(s: &mut Scene, act: Act, x: f32, top: f32, tall: f32, press: Rect) {
    let hover = s.over == Some(act);
    let colour = if s.c.edges || hover { s.c.ink } else { mix(s.c.ink, s.c.ground, 0.45) };
    let grip = rect(x - if hover { 1.0 } else { 0.0 }, top + 3.0, if hover { 8.0 } else { 6.0 }, tall - 6.0);
    if s.stands() {
        s.p.round(grip, grip.w, colour);
    } else {
        s.p.fill(grip, colour);
    }
    s.spot(press, act);
}

/// One thing on its line. `y` is its middle.
fn draw_row(s: &mut Scene, me: &Pane, here: &Here, n: usize, y: f32, path: Option<&Path>, look: Look) {
    let Here { i, lay, curve, tip, .. } = here;
    let page = &me.page;
    let row = page.rows[n];
    let e = *s.index.get(row.id);
    let x = curve.x(y);
    let Look { mut ink, mut ground, held } = look;
    let act = Act::Row(*i, n);
    let r = rect(x, y - GAP / 2.0, tip - x, GAP);

    // What is dragged would go in here, so it turns around.
    if s.target == Some(act) {
        s.p.fill(rect(x + 16.0, r.y + 2.0, tip - x - 16.0, GAP - 4.0), ink);
        (ink, ground) = (ground, ink);
    }
    let hidden = row.extra.is_none() && e.is(HIDDEN);
    let away = path.is_some_and(|p| s.hands.is_away(p));
    // On its way somewhere else, or hidden: paler, and what is hidden has dots as well.
    let ink = if s.c.edges { ink } else if away { mix(ink, ground, 0.4) } else if hidden { mix(ink, ground, 0.65) } else { ink };

    let left = x + 26.0;
    let photo = s.photo(row.id, 42.0).filter(|_| row.extra.is_none());
    let picture = photo.as_ref().and_then(|want| here.pictures.get(want));
    match picture {
        Some(Some(picture)) => s.p.picture(&picture, rect(left - 2.0, y - 16.0, 32.0, 32.0)),
        other => {
            if let (None, Some(want)) = (other, photo) {
                s.wants.push(want);
            }
            let icon = s.icon_of(page, row);
            s.icon(icon, left + if icon.view.x > 8.0 { 3.0 } else { 0.0 }, y + 13.0, 26.0, ink, ground);
        }
    }

    let name = row_name(page, s.index, n);
    let far = row.recent || page.spread;
    let what = page::what(page, s.index, row);
    let size = page::size(page, s.index, row);
    let picked = path.is_some_and(|p| me.picked.contains(p));
    let marks = me.picked.len() > 1 || me.picking || (picked && !held);
    let at = left + 42.0;
    // The columns stand under each other, and leave when the names need the room.
    let wide_row = tip - lay.rim - here.area.x;
    let drive = row.drive.is_some();
    let mut end = tip - if held { 30.0 } else { 16.0 };
    if held {
        if here.opens && !me.picking && me.card.open.is_some() {
            end = tip - 132.0;
        }
    } else if lay.wide {
        let size = s.p.words(&wide(&if drive { what.clone() } else { size.clone() }), SMALL, None);
        if wide_row >= 430.0 {
            s.p.write(&size, end - size.w, y - size.h / 2.0, ink);
            end -= if drive { size.w + 16.0 } else { 74.0 };
        }
        if !drive {
            let date = s.p.words(&wide(&say::short(e.time, s.today)), SMALL, None);
            if row.extra.is_none() {
                s.p.write(&date, end - 92.0, y - date.h / 2.0, ink);
            }
            end -= 92.0;
        }
        end -= 10.0;
    }
    if marks {
        if picked {
            let tick = match &s.hands.ticked {
                Some((p, since)) if path == Some(p) => ease(*since, 0.22, s.motion),
                _ => 1.0,
            };
            s.check(end - 10.0, y, tick, ink);
        }
        end -= 30.0;
    }
    let room = (end - at).max(40.0);
    let words = s.p.words(&name, NAME, Some((room, if far { 1 } else { 2 })));
    let top = if far {
        let place = s.p.words(&wide(&what), Font { size: 14.0, ..SMALL }, Some((room, 1)));
        let top = y - (words.h + place.h - 2.0) / 2.0;
        s.p.write(&place, at, top + words.h - 2.0, ink);
        top
    } else {
        y - words.h / 2.0
    };
    s.p.write(&words, at, top, ink);
    let under = top + words.baseline + 4.0;
    let new = s.hands.fresh_since.map(|t| t.elapsed().as_secs_f32()).filter(|_| path.is_some_and(|p| s.hands.fresh.contains(p)));
    if s.over == Some(act) && words.lines == 1 && !held {
        s.p.line(at, under + 2.0, words.w, 2.0, ink);
    } else if let Some(t) = new {
        // The line of something new draws itself, and then settles down.
        let part = if s.motion { 1.0 - (1.0 - (t / 0.5).min(1.0)).powi(3) } else { 1.0 };
        if t < NEW - 0.1 {
            s.p.line(at, under + 3.0, words.w * part, 3.0, if held { ink } else { s.c.hand });
        }
    } else if hidden && words.lines == 1 {
        let mut dot = at;
        while dot < at + words.w {
            s.p.fill(rect(dot, under, 2.0, 2.0), ink);
            dot += 6.0;
        }
    }

    if !held {
        s.spot(r, act);
        if n == me.held {
            // The part of the hand on the dial holds it too.
            s.spot(rect(x - if lay.wide { 100.0 } else { 10.0 }, r.y, 100.0, GAP).within(rect(here.area.x, 0.0, tip - here.area.x, 1e5)), act);
        }
        let when = if drive || row.extra.is_some() { String::new() } else { say::when(e.time, s.today) };
        let facts = [&what[..], &size, &when, if hidden { "hidden" } else { "" }].into_iter().filter(|f| !f.is_empty()).fold(plain(&name), |all, fact| format!("{all}, {fact}"));
        let on = if me.picked.is_empty() && !me.picking { Some(n == me.held) } else { me.can_pick(n).then_some(picked) };
        s.hear(r, Some(act), number((i, "row", &page.title, &name)), Thing { role: Role::Row, name: facts, on, count: Some((n + 1, page.rows.len())), ..Thing::default() });
    }
}

// ---------- What is in your hand ----------

/// How big the name of what is in the hand can be.
fn big_name(w: f32) -> f32 {
    (w * 0.135).min(52.0)
}

/// Buttons never make the frame lower than this.
const LEAST_FRAME: f32 = 190.0;

/// Where the preview starts in a wide side: below two lines of a name, one about it, and five with what can be done.
/// Nearly everything needs no more than that, so the frame stays where it is.
fn frame_top(y: f32, big: f32, h: f32) -> f32 {
    let top = y + big * 2.14 + 6.0 + 22.0 + 10.0 + TALL * 5.0 + 12.0;
    if h - top > 320.0 { top } else { y }
}

fn draw_held(s: &mut Scene, pane: &Pane, here: &Here, r: Rect, glance: &Glance, read: &mut Reader, step: f32) {
    let Here { i, lay, .. } = here;
    let card = &pane.card;
    s.p.clip(rect(r.x - 10.0, r.y - 10.0, here.area.right() - r.x + 10.0, r.h + 20.0));
    let mut y = r.y;
    let strip = lay.narrow && r.h < 60.0; // only what can be done
    let own = s.hands.naming.as_ref().is_some_and(|n| card.path.as_ref().is_some_and(|p| n.is_for(p)) || (!n.many.is_empty() && !pane.picked.is_empty()));
    let big = if lay.wide { big_name(r.w) } else { 28.0 };
    let font = Font { size: big, spacing: -0.02, line: 1.07 };
    let tall = if lay.wide { (here.area.h * 0.27).clamp(110.0, 230.0) } else if lay.narrow { 62.0 } else { 100.0 };
    let empty = pane.page.rows.is_empty();
    let text = if card.title.is_empty() { if empty { "Nothing here to pick" } else { "Nothing picked" } } else { &card.title };
    let mut fact = card.fact.clone();
    if own {
        let shake = refused(s);
        let size = big.min(36.0);
        y += name_field(s, Font { size, ..font }, rect(r.x + shake, y, r.w, 0.0)) + 8.0;
        fact = naming_fact(s);
    } else if !strip {
        let words = fit(s.p, &wide(text), font, 20.0, r.w, tall);
        s.p.write(&words, r.x - words.air().clamp(-3.0, 3.0), y, s.c.ink);
        s.hear_words(rect(r.x, y, r.w, words.h), text);
        y += words.h + 6.0;
    }
    if !fact.is_empty() && !strip {
        let words = s.p.words(&wide(&fact), PLAIN, Some((r.w, if lay.narrow { 1 } else { 3 })));
        s.p.write(&words, r.x, y, s.c.ink);
        s.hear_words(rect(r.x, y, r.w, words.h), &fact);
        y += words.h;
    }
    y += if strip { 0.0 } else { 10.0 };
    s.pen = s.c.ink;
    if !here.opens && !(strip && pane.tiles) && let Some(open) = card.open {
        // The biggest button there is, where the thumb is.
        let act = Act::Open(*i);
        let place = rect(r.x, y, r.w, 52.0);
        let face = if s.stands() { s.block(place, s.c.hand, s.is_pressed(act)) } else { place };
        if !s.stands() {
            s.p.fill(place, s.c.hand);
        }
        let words = s.p.words(&wide(open), NAME, None);
        s.p.write(&words, r.x + (r.w - words.w) / 2.0, face.y + (face.h - words.h) / 2.0, s.c.on);
        if s.focus == Some(act) {
            s.show_focus(rect(place.x + 4.0, place.y + 4.0, place.w - 8.0, 44.0), s.c.on);
        }
        s.spot(place, act);
        s.hear_button(place, act, format!("{open} {}", card.title), false);
        y += 56.0;
    }

    // Everything that can be done. What does not fit is behind one more button.
    s.least = 1.0;
    let widths: Vec<f32> = card.can.iter().map(|c| s.width(&c.0)).collect();
    let room = |h: f32| (h / TALL).floor().max(0.0) as usize;
    let mut lines = room(r.bottom() - y);
    if !lay.narrow {
        // The frame always keeps its place, unless there is hardly room for anything.
        lines = lines.min(room(here.area.h - y - 32.0 - LEAST_FRAME).max(3));
    }
    let all = card.can.len();
    // As many next to each other as there is room for, all equally wide. What is too long for that is behind "More" too.
    let fitting = |cols: usize| -> Vec<usize> {
        let col = (r.w + 14.0) / cols as f32;
        let mut shown: Vec<usize> = (0..all).filter(|&n| cols == 1 || widths[n] + if s.stands() { 10.0 } else { 18.0 } <= col).collect();
        if shown.len() < all || all > lines * cols {
            shown.truncate((lines * cols).saturating_sub(1));
        }
        if cols > 1 && col < if shown.len() == all { 118.0 } else { 92.0 } {
            shown.clear();
        }
        shown
    };
    let (cols, shown) = (1..=6).map(|cols| (cols, fitting(cols))).max_by_key(|(cols, shown)| (shown.len(), *cols)).unwrap_or_default();
    let col = (r.w + if s.stands() { 5.0 } else { 0.0 }) / cols as f32;
    let (fits, shown) = (shown.len() == all, shown);
    // Keys fill their column, as on a keypad.
    let most = col - if s.stands() { 5.0 } else { 8.0 };
    s.least = most;
    for (n, (text, act, on)) in shown.iter().map(|&n| &card.can[n]).enumerate() {
        let (x, y) = (r.x + col * (n % cols) as f32, y + TALL * (n / cols) as f32);
        s.button(x, y, TALL, &wide(text), Act::To(*i, *act), *on, most);
    }
    let shown = shown.len();
    if !fits && lines > 0 {
        s.button(r.x + col * (shown % cols) as f32, y + TALL * (shown / cols) as f32, TALL, &wide("More"), Act::To(*i, Do::More), false, most);
    }
    s.least = 0.0;
    y += TALL * (shown + !fits as usize).div_ceil(cols).min(lines) as f32 + 12.0;

    if !lay.narrow {
        if lay.wide {
            y = y.max(frame_top(r.y, big, here.area.h));
        }
        look_inside(s, pane, *i, rect(r.x, y, r.w, here.area.h - y - 20.0), here.pictures, glance, read, step, false);
    }
    s.p.unclip();
}

/// What the thing in your hand looks like inside.
#[expect(clippy::too_many_arguments)]
fn look_inside(s: &mut Scene, pane: &Pane, i: usize, r: Rect, pictures: &Pictures, glance: &Glance, read: &mut Reader, step: f32, big: bool) {
    if r.h < 90.0 {
        return;
    }
    read.has_frame();
    let card = &pane.card;
    if let Some(path) = card.path.as_ref().filter(|_| card.about) {
        match glance.details(path, card.time) {
            None => {
                read::frame(s, r, false);
            }
            Some(details) => read.draw(s, i, r, &Text { path, time: card.time ^ 1, name: &card.title, lines: &details.lines, end: None, sentences: true, words: &[] }, step),
        }
        return;
    }
    if let Some(want) = card.photo.and_then(|id| s.photo(id, r.w)) {
        let mut got = pictures.get(&want);
        // A press on it shows it as big as the window.
        if !big {
            s.spot(r, Act::Big(i));
        }
        let mut stretch = 1.5;
        if got.is_none() {
            // Until it is there, a smaller one takes its place.
            got = [1024, 256, 96].into_iter().filter(|&size| size < want.size).find_map(|size| pictures.get(&speed_window::Want { size, ..want.clone() }).filter(Option::is_some).map(|p| (size, p))).map(|(size, p)| {
                if p.as_ref().is_some_and(|p| p.width.max(p.height) >= size) {
                    stretch = f32::MAX; // it was made smaller, so there is more to come
                }
                p
            });
            s.wants.push(want);
        }
        match got {
            None => {
                read::frame(s, r, false);
            }
            Some(None) => read::only_say(s, r, "No preview for this one."),
            Some(Some(picture)) => {
                let (pw, ph) = (picture.width as f32, picture.height as f32);
                // As wide as there is room, always whole, and never blown up beyond what it has.
                let inner = read::frame(s, r, false);
                let w = (inner.w - 24.0).min((inner.h - 24.0) * pw / ph).min(pw / s.p.scale() * stretch);
                let h = w * ph / pw;
                let to = rect(inner.x + (inner.w - w) / 2.0, inner.y + (inner.h - h) / 2.0, w, h);
                s.p.picture(&picture, to);
                s.hear_words(to, "A look at it");
            }
        }
        return;
    }
    let known = card.read.as_ref().map(|(path, time)| glance.get(path, *time));
    let (lines, end) = match &known {
        Some(Some(start)) => (&start.lines[..], start.cut.then(|| "This is only the start. Open it to read on.".into())),
        Some(None) => {
            read::frame(s, r, false);
            return;
        }
        None => (&card.lines[..], card.rest.clone()),
    };
    if !lines.is_empty() {
        let path = card.path.as_deref().unwrap_or_default();
        read.draw(s, i, r, &Text { path, time: card.time, name: &card.title, lines, end, sentences: known.is_some(), words: &card.words }, step);
    } else {
        let say = if card.none.is_empty() { "Nothing to look at yet." } else if card.read.is_some() { "Nothing to read in it." } else { card.none };
        read::only_say(s, r, say);
    }
}

/// What a new name means, while it is typed.
fn naming_fact(s: &Scene) -> String {
    let Some(naming) = &s.hands.naming else { return String::new() };
    if naming.many.is_empty() {
        return "Enter keeps the name, Esc leaves it as it was.".into();
    }
    let name = plain(naming.field.text());
    let name = if name.trim().is_empty() { "Name" } else { name.trim() };
    let ends: HashSet<String> = naming.many.iter().map(|p| plain(speed_change::name_of(p)).rsplit_once('.').map_or(String::new(), |e| format!(".{}", e.1))).collect();
    let end = if ends.len() == 1 { ends.into_iter().next().unwrap_or_default() } else { String::new() };
    format!("They become {name} 1{end}, {name} 2{end} and so on. Enter keeps it, Esc does not.")
}

/// The name of the thing in your hand while it is being changed. Gives how tall it is.
fn name_field(s: &mut Scene, font: Font, r: Rect) -> f32 {
    let Some(field) = s.hands.naming.as_ref().map(|n| n.field.clone()) else { return 0.0 };
    let words = s.p.words(field.text(), font, None);
    let place = rect(r.x - 4.0, r.y, r.w + 4.0, words.h + 8.0);
    // A long name moves along, so the place where you type is always in view.
    let past = (words.caret(field.caret()).0 - (r.w - 16.0)).max(0.0);
    s.pen = s.c.ink;
    s.p.clip(place);
    let ground = s.c.ground;
    s.typing(&words, &field, r.x - past, r.y, font.size, ground, true, r.x - 2.0);
    s.p.unclip();
    s.p.line(r.x, place.bottom(), r.w, 4.0, s.c.hand);
    s.spot(place, Act::Name);
    let name = s.hands.naming.as_ref().map(|n| format!("New name for {}", plain(speed_change::name_of(&n.path)))).unwrap_or_default();
    s.hear(place, Some(Act::Name), number((Act::Name, &name)), Thing { role: Role::Field, name, value: plain(field.text()), ..Thing::default() });
    let tall = place.h;
    if let Some(naming) = &mut s.hands.naming {
        naming.words = Some((words, r.x - past, r.y));
    }
    tall
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sides_fit() {
        for w in (480..2600).step_by(20) {
            for h in [420.0, 520.0, 700.0, 1000.0, 1440.0] {
                let w = w as f32;
                let lay = Lay::of(w, h);
                assert!(lay.tip - lay.rim > 200.0, "{w} by {h} leaves no room for names");
                assert!(lay.wide || !Lay::wide(w, h));
                // The hand never reaches the names of the places.
                let names = lay.names(w);
                assert!(!lay.wide || (names >= 130.0 && 24.0 + names <= lay.rim - lay.blade(w)), "{w} by {h}");
            }
        }
    }

    #[test]
    fn the_rim_is_round() {
        let curve = Curve { rim: 350.0, radius: 1500.0, middle: 500.0 };
        assert_eq!((curve.x(500.0), curve.lean(500.0)), (350.0, 0.0));
        assert!(curve.x(200.0) < 350.0 && (curve.x(200.0) - curve.x(800.0)).abs() < 0.01);
        assert!(curve.lean(200.0) < 0.0 && curve.lean(800.0) > 0.0);
    }

    #[test]
    fn long_names_give_way_first() {
        assert_eq!(most_each(&mut [60.0, 90.0, 80.0], 230.0), None);
        // The two long ones share what the short one leaves.
        assert_eq!(most_each(&mut [200.0, 60.0, 180.0], 260.0), Some(100.0));
        assert_eq!(most_each(&mut [300.0, 60.0, 70.0], 230.0), Some(100.0));
        assert_eq!(most_each(&mut [], 100.0), None);
    }

    #[test]
    fn the_order_of_what_can_be_done() {
        assert!(order(Do::Move) < order(Do::Copy) && order(Do::Delete) < order(Do::CopyPath));
        assert_eq!((order(Do::Open), upper("in Work"), upper("")), (None, "In Work".into(), String::new()));
    }
}
