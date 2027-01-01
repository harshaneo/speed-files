//! Draws the window: the parts it has and where they go, what is said at the bottom, the menu, and what is dragged.
//!
//! At the top the band with the tabs and the ways to go (`tools.rs`), on the left the panel that talks (`panel.rs`), in the
//! middle your things (`items.rs`, `one.rs`), on the right what is in your hand (`about.rs`). They never change places.

use crate::Look;
use crate::crop::{self, Crop};
use crate::drawings::Drawing;
use crate::elsewhere::{From, MOST_HELD, Own};
use crate::field::Field;
use crate::hands::{Do, Flight, Hands, Menu, Strip};
use crate::kinds::{self, Icon, Kind};
use crate::page::{self, Place, Sort};
use crate::talk::{self, Talk};
use crate::{Act, Files, Pane, about, big, items, panel, say, tools};
use speed_base::index::{FOLDER, Index, ONLINE};
use speed_base::names;
use speed_base::windows::{Drive, Local, local, now};
use speed_window::{Cast, Colour, Contrast, Flows, Font, Paint, Rect, Role, Thing, Want, Words, rect, sky, wide};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;
use std::time::Instant;

pub const CROSS: &str = "M4.85 3.15L10 8.3L15.15 3.15L16.85 4.85L11.7 10L16.85 15.15L15.15 16.85L10 11.7L4.85 16.85L3.15 15.15L8.3 10L3.15 4.85z";

pub const EDGE: f32 = 24.0;
/// How tall a line of buttons is.
pub const TALL: f32 = 44.0;
/// Room for the arrow behind the way of sorting that is on.
pub const ARROW: f32 = 15.0;

/// Whether a press on this button turns the sorting round.
pub fn can_turn(act: Act, on: bool) -> bool {
    on && matches!(act, Act::Sort(_, by) if by != Sort::Best)
}
/// After this many milliseconds the typing mark stops blinking, so a window at rest does nothing at all.
const CALM: u128 = 530 * 10;
/// How long the line of something new stays, in seconds.
pub const NEW: f32 = 2.2;

pub const PLAIN: Font = Font { size: 17.0, spacing: 0.0, line: 1.3 };
pub const SMALL: Font = Font { size: 15.0, spacing: 0.0, line: 1.3 };
/// For names that lead.
pub const NAMED: Font = Font { size: 20.0, spacing: 0.0, line: 1.3 };

#[derive(Clone, Copy)]
pub struct Colours {
    pub ground: Colour,
    pub ink: Colour,
    /// Words that only add something.
    pub soft: Colour,
    /// The top of the window, the words on it, and the row below it.
    pub band: Colour,
    pub on_band: Colour,
    /// The panel on the left and the line at the bottom.
    pub panel: Colour,
    /// What the mouse is on, and what is not filled of a bar.
    pub hover: Colour,
    pub rest: Colour,
    /// What is in your hand, and the words on it.
    pub hand: Colour,
    pub on: Colour,
    /// The signposts and the frame around every preview.
    pub sign: Colour,
    pub sign_ink: Colour,
    /// A thin line at the top that has to be seen, such as below the field for finding.
    pub glow: Colour,
    /// What lies behind marked words.
    pub mark: Colour,
    /// A drive with hardly any room left.
    pub full: Colour,
    /// Where something is typed, and inside the frame, it is white like paper in every look.
    pub paper: Colour,
    pub paper_ink: Colour,
    pub paper_soft: Colour,
    /// What lies behind the whole window, from the back to the front. Words on it are `on_band`.
    pub sky: [Colour; 5],
    /// Glass over it, and how much of it there is: for the panel, for the bar at the top and what is known of a thing, and
    /// for the buttons on those.
    pub glass: (Colour, f32),
    pub thin: (Colour, f32),
    pub cap: (Colour, f32),
    /// The light on the upper edge of glass, and the dark below what floats.
    pub shine: f32,
    pub cast: Colour,
    /// A contrast theme has too few colours to show the parts of the window by them, so they get lines.
    pub edges: bool,
}

const SKY: Colours = Colours {
    ground: 0xFFFFFF, ink: 0x0B1F44, soft: 0x44587F, band: 0x1466F0, on_band: 0xFFFFFF, panel: 0xD3E6FF, hover: 0xE8F1FF, rest: 0xC3D6F2,
    hand: 0x1466F0, on: 0xFFFFFF, sign: 0xFFC61A, sign_ink: 0x0B1F44, glow: 0xFFC61A, mark: 0xFFC61A, full: 0xE5261F, paper: 0xFFFFFF, paper_ink: 0x0B1F44, paper_soft: 0x44587F, edges: false,
    sky: [0x0A44C4, 0x0D50D4, 0x0B3AA8, 0x12A5F5, 0x082C86], glass: (0xEAF2FF, 0.84), thin: (0xFFFFFF, 0.18), cap: (0x051F6B, 0.62), shine: 0.55, cast: 0x04184A,
};
const FIELD: Colours = Colours { ink: 0x08301A, soft: 0x37604A, band: 0x0B7A3B, panel: 0xD2F3D3, hover: 0xE6F8E6, rest: 0xB7DDBC, hand: 0x0B7A3B, sign_ink: 0x08301A, sky: [0x0A6B34, 0x0A6F36, 0x085628, 0x3CC46A, 0x063F1D], glass: (0xEAF8EA, 0.84), cap: (0x04361A, 0.62), cast: 0x04260F, ..SKY };
const EVENING: Colours = Colours { ink: 0x33070E, soft: 0x744048, band: 0xC8102E, panel: 0xFFDDD3, hover: 0xFFF0EB, rest: 0xEDC3B8, hand: 0xC8102E, sign_ink: 0x33070E, sky: [0xB00D28, 0xBC0F2B, 0x8E0A20, 0xFF7A3D, 0x6B0617], glass: (0xFFF0EB, 0.84), cap: (0x4F0511, 0.62), cast: 0x3A040C, ..SKY };
/// For the dark, also when Windows is dark.
const NIGHT: Colours = Colours { ground: 0x000000, ink: 0xFFFFFF, soft: 0xB4C7EC, panel: 0x0A2560, hover: 0x14264A, rest: 0x33507F, mark: 0x0D4FC4, sky: [0x071A4D, 0x0B2A78, 0x05123A, 0x1466F0, 0x030B24], glass: (0x0A1C47, 0.84), cap: (0x020B2A, 0.62), shine: 0.22, cast: 0x000000, ..SKY };
/// The lighter ones: pale at the top with dark words on it. What is in your hand stays strong, so it is still seen at once.
const LIGHT_SKY: Colours = Colours { band: 0xC2DDFF, on_band: 0x0B1F44, panel: 0xECF4FF, hover: 0xF2F7FF, rest: 0xD3E4FB, glow: 0x0D4FC4, sky: [0xC2DDFF, 0xD3E6FF, 0xA4CBFF, 0x7CC4FF, 0x94BFF8], glass: (0xFFFFFF, 0.72), thin: (0xFFFFFF, 0.42), cap: (0xFFFFFF, 0.62), cast: 0x1F4C8F, ..SKY };
const LIGHT_FIELD: Colours = Colours { band: 0xC2EDC5, on_band: 0x08301A, panel: 0xEEFAEE, hover: 0xF3FCF3, rest: 0xCFECD2, glow: 0x0B7A3B, sky: [0xC2EDC5, 0xD6F5D6, 0xA0DEA8, 0x7FD98F, 0x92D49C], glass: (0xFFFFFF, 0.72), thin: (0xFFFFFF, 0.42), cap: (0xFFFFFF, 0.62), cast: 0x1E5A31, ..FIELD };
const LIGHT_EVENING: Colours = Colours { band: 0xFFD2CA, on_band: 0x33070E, panel: 0xFFF2EE, hover: 0xFFF7F5, rest: 0xF8DAD2, glow: 0xC8102E, sky: [0xFFD2CA, 0xFFE0D8, 0xFFB5AA, 0xFFC46B, 0xFFA89B], glass: (0xFFFFFF, 0.72), thin: (0xFFFFFF, 0.42), cap: (0xFFFFFF, 0.62), cast: 0x8A2B33, ..EVENING };
/// Dark, but not black.
const DUSK: Colours = Colours { ground: 0x17335F, soft: 0xC6D6F5, band: 0x2F6FD0, panel: 0x23488A, hover: 0x234577, rest: 0x5478B4, sky: [0x1F4E9C, 0x2557A8, 0x1B4488, 0x4A9BF0, 0x163A75], glass: (0x1D3F78, 0.84), cap: (0x0A1F47, 0.62), cast: 0x081630, ..NIGHT };

impl Colours {
    pub fn look(look: Look, dark: bool) -> Colours {
        match look {
            Look::Field => FIELD,
            Look::Evening => EVENING,
            Look::Night => NIGHT,
            Look::LightSky => LIGHT_SKY,
            Look::LightField => LIGHT_FIELD,
            Look::LightEvening => LIGHT_EVENING,
            Look::Dusk => DUSK,
            Look::Windows if dark => NIGHT,
            Look::Windows | Look::Sky => SKY,
        }
    }

    /// The colours the person chose for everything on their PC, and nothing else.
    fn of(theme: Contrast) -> Colours {
        let Contrast { ground, ink, chosen, chosen_ink } = theme;
        Colours {
            ground, ink, soft: ink, band: ground, on_band: ink, panel: ground, hover: ground, rest: ground, hand: chosen, on: chosen_ink,
            sign: chosen, sign_ink: chosen_ink, glow: chosen, mark: ground, full: chosen, paper: ground, paper_ink: ink, paper_soft: ink, edges: true,
            sky: [ground; 5], glass: (ground, 1.0), thin: (ground, 1.0), cap: (ground, 1.0), shine: 0.0, cast: ground,
        }
    }

    /// The same, for words that stand on the sky, or on thin glass over it.
    pub fn on_sky(self) -> Colours {
        if self.edges { self } else { Colours { ink: self.on_band, soft: mix(self.on_band, self.sky[1], 0.86), ..self } }
    }

    /// The same, for what stands on paper.
    pub fn on_paper(self) -> Colours {
        Colours { ground: self.paper, ink: self.paper_ink, soft: self.paper_soft, mark: if self.edges { self.mark } else { self.sign }, ..self }
    }
}

/// A number for a thing on the screen that stays the same while other things come and go.
pub fn number(of: impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    of.hash(&mut hasher);
    hasher.finish().max(1)
}

pub fn plain(text: &[u16]) -> String {
    String::from_utf16_lossy(text)
}

/// `part` of the first colour over the second.
pub fn mix(over: Colour, under: Colour, part: f32) -> Colour {
    let one = |shift: u32| {
        let (a, b) = (((over >> shift) & 255) as f32, ((under >> shift) & 255) as f32);
        ((a * part + b * (1.0 - part)).round() as u32) << shift
    };
    one(16) | one(8) | one(0)
}

/// Fast at first, then it settles.
pub fn ease(since: Instant, takes: f32, motion: bool) -> f32 {
    if !motion {
        return 1.0;
    }
    let t = (since.elapsed().as_secs_f32() / takes).min(1.0);
    1.0 - (1.0 - t).powi(3)
}

/// Everything one frame needs while it is drawn.
pub struct Scene<'a, 'p> {
    /// Whether one thing is shown as big as the window.
    pub big: bool,
    pub p: &'a mut Paint<'p>,
    pub c: Colours,
    /// What words and lines are drawn with right now.
    pub pen: Colour,
    /// The list that the rows of this side are from.
    pub index: &'a Index,
    /// What is in it are files that small pictures can be made of.
    pub photos: Photos,
    pub today: Local,
    spots: Vec<(Rect, Act)>,
    /// The same for people who hear the screen, and the words between.
    heard: Vec<(Option<Act>, Thing)>,
    /// What everything heard from here on is in, or 0.
    pub inside: u64,
    /// What the mouse is on, and what the keys are on if it should be shown.
    pub over: Option<Act>,
    pub focus: Option<Act>,
    /// Where the keys go, shown or not.
    pub keys: Act,
    pub motion: bool,
    caret: bool,
    pub wants: Vec<Want>,
    pub more: bool,
    pub hands: &'a mut Hands,
    /// What is in the hand is shown at the side as well.
    pub beside: bool,
    /// What the mouse holds down, and what the dragged things would land on.
    pressed: Option<Act>,
    pub target: Option<Act>,
    /// Presses only count inside this.
    pub room: Rect,
    /// The sentence that is typed in a dialog, and where it stands.
    pub typed: Option<(Words, f32, f32)>,
    /// What flows from one place to the next.
    pub flows: &'a mut Flows,
    /// Only to be looked at: nothing drawn now can be pressed or heard.
    pub mute: bool,
    /// What is drawn now stands in the frame of the reel, so it needs none of its own.
    pub framed: bool,
    /// Buttons stand on the sky now, and not on a page.
    pub on_sky: bool,
}

impl Scene<'_, '_> {
    pub fn spot(&mut self, r: Rect, act: Act) {
        let r = r.within(self.room);
        if r.w > 0.0 && r.h > 0.0 && !self.mute {
            self.spots.push((r, act));
        }
    }

    /// A press there means this from now on, and not what was put on it later.
    pub fn on_top(&mut self, act: Act) {
        if let Some(at) = self.spots.iter().rposition(|spot| spot.1 == act) {
            let spot = self.spots.remove(at);
            self.spots.push(spot);
        }
    }

    /// Puts something in the list of what there is to hear.
    pub fn hear(&mut self, r: Rect, act: Option<Act>, mut id: u64, thing: Thing) -> u64 {
        if self.mute {
            return 0;
        }
        let place = r.within(self.room);
        // Two things may be called the same.
        while self.heard.iter().any(|h| h.1.id == id) {
            id = id.wrapping_add(1).max(1);
        }
        if place.w > 0.0 && place.h > 0.0 {
            self.heard.push((act, Thing { id, inside: self.inside, place, ..thing }));
        }
        id
    }

    /// Something that can be pressed.
    pub fn hear_button(&mut self, r: Rect, act: Act, name: String, on: bool) {
        let (role, on, name) = match act {
            Act::Sort(..) | Act::Shape(..) | Act::Do(Do::Hidden(_) | Do::CropAs(_) | Do::Trim(crate::trim::Step::Same | crate::trim::Step::Exact)) | Act::For(_, Do::Kind(_) | Do::Time(_) | Do::Inside(_)) => (Role::Choice, Some(on), name),
            Act::Tab(_) => (Role::Tab, Some(on), name),
            _ if on => (Role::Button, None, format!("{name}, on")),
            _ => (Role::Button, None, name),
        };
        self.hear(r, Some(act), number((act, &name)), Thing { role, name, on, ..Thing::default() });
    }

    pub fn hear_words(&mut self, r: Rect, name: &str) {
        self.hear(r, None, number(name), Thing { name: name.into(), ..Thing::default() });
    }

    pub fn underline(&mut self, x: f32, baseline: f32, w: f32, thick: f32) {
        self.stripe(rect(x, baseline + 5.0, w, thick), self.pen);
    }

    /// A level line with round ends.
    pub fn stripe(&mut self, r: Rect, c: Colour) {
        self.p.round(r, r.h / 2.0, c);
    }

    /// What is drawn from here on is so much paler. Gives what `faint` needs to end that.
    pub fn fade(&mut self, part: f32) -> f32 {
        let was = self.p.faint(1.0);
        self.p.faint(was * part);
        was
    }

    /// The same, standing.
    pub fn stripe_up(&mut self, r: Rect, c: Colour) {
        self.p.round(r, r.w / 2.0, c);
    }

    /// Where something is on its way to here. What belongs to another `place` does not come from there.
    pub fn glide(&mut self, what: impl Hash, place: u64, to: Rect) -> Rect {
        self.flows.go(number(what), place, to)
    }

    /// A solid place with round corners. Where colours cannot show it, it gets a line around it.
    pub fn slab(&mut self, r: Rect, round: f32, c: Colour) {
        self.p.round(r, round, c);
        if self.c.edges {
            self.p.ring(r, round, 2.0, self.c.ink);
        }
    }

    /// The same of glass, with light on its upper edge.
    pub fn pane(&mut self, r: Rect, round: f32, (c, part): (Colour, f32)) {
        let was = self.fade(part);
        self.p.round(r, round, c);
        self.p.faint(was);
        if self.c.edges {
            self.p.ring(r, round, 2.0, self.c.ink);
        } else if self.c.shine > 0.0 {
            self.p.clip(rect(r.x, r.y, r.w, round * 0.55));
            let was = self.fade(self.c.shine);
            self.p.ring(r, round, 1.25, 0xFFFFFF);
            self.p.faint(was);
            self.p.unclip();
        }
    }

    /// The dark below something that floats: close to it, and far around it.
    pub fn float(&mut self, r: Rect, round: f32) {
        if !self.c.edges {
            for (blur, down, part) in [(6.0, 2.5, 0.22), (42.0, 17.0, 0.42)] {
                self.p.cast(r, round, Cast { blur, down, colour: self.c.cast, part, inside: false });
            }
        }
    }

    /// Such a page, with whatever is on it drawn later.
    pub fn sheet(&mut self, r: Rect) {
        self.float(r, SHEET);
        self.slab(r, SHEET, self.c.ground);
        if !self.c.edges && self.c.ground == NIGHT.ground {
            let was = self.fade(0.15);
            self.p.ring(r, SHEET, 1.25, 0xFFFFFF);
            self.p.faint(was);
        }
    }

    /// Words that can be pressed, in the middle of a row of height `h`. Gives how wide they are.
    #[expect(clippy::too_many_arguments)]
    pub fn button(&mut self, x: f32, y: f32, h: f32, text: &[u16], act: Act, on: bool, most: f32) -> f32 {
        let words = self.p.words(text, PLAIN, Some((most, 1)));
        // It gives a little under the finger.
        let down = if self.pressed == Some(act) && self.over == Some(act) { 1.5 } else { 0.0 };
        let top = y + (h - words.h) / 2.0 + down;
        self.p.write(&words, x, top, self.pen);
        let under = rect(x, top + words.baseline + 5.0, words.w, 3.5);
        // The line below what was chosen goes over to what is chosen now.
        let group = match act {
            Act::Sort(i, _) => Some((0, i)),
            Act::Shape(i, _) => Some((1, i)),
            _ => None,
        };
        if on && let Some(group) = group {
            let to = self.glide(("under", group), 0, rect(under.x, 0.0, under.w, under.h));
            self.stripe(rect(to.x, under.y, to.w, under.h), if self.c.edges { self.pen } else { self.c.hand });
        } else if on || self.over == Some(act) {
            self.stripe(rect(under.x, under.y, under.w, if on { 3.5 } else { 2.0 }), self.pen);
        }
        let turns = can_turn(act, on);
        // The arrow behind it belongs to it.
        let all = words.w + if turns { ARROW } else { 0.0 };
        let wide = all.max(44.0);
        let r = rect(x - (wide - all) / 2.0, y, wide, h);
        if self.focus == Some(act) {
            self.p.ring(rect(x - 9.0, y + 4.0, all + 18.0, h - 8.0), (h - 8.0) / 2.0, 3.0, self.pen);
        }
        self.spot(r, act);
        self.hear_button(r, act, plain(text) + if turns { ", press again to turn it round" } else { "" }, on);
        words.w
    }

    /// The sign of what this does, if it has one.
    pub fn sign_on(&self, act: Act) -> Option<Drawing> {
        // A job that is held goes on with the same button.
        if act == Act::Do(Do::Pause) && self.hands.busy.as_ref().is_some_and(|b| b.is_paused()) {
            return Some(crate::drawings::sign::START);
        }
        // What is as big as the window goes back with the same button that made it so.
        if self.big && matches!(act, Act::Big(_)) {
            return Some(crate::drawings::sign::LEFT);
        }
        crate::signs::on(act)
    }

    /// How wide a button with this on it is.
    pub fn plate_width(&self, text: &str, sign: Option<Drawing>) -> f32 {
        self.width(text) + if sign.is_some() { SIGNED } else { UNSIGNED }
    }

    /// A button that looks like one: words and a sign on a ground of their own, so nobody takes it for a name. It
    /// stands in the middle of a row of height `h`. Gives how wide it is.
    #[expect(clippy::too_many_arguments)]
    pub fn plate(&mut self, x: f32, y: f32, h: f32, text: &str, sign: Option<Drawing>, act: Act, on: bool, most: f32, ground: Colour) -> f32 {
        let around = if sign.is_some() { SIGNED } else { UNSIGNED };
        let words = self.p.words(&wide(text), PLAIN, Some((most - around, 1)));
        let r = rect(x, y + (h - PLATE) / 2.0, words.w + around, PLATE);
        let over = self.over == Some(act);
        // It gives a little under the finger.
        let shown = if self.pressed == Some(act) && over { rect(r.x + 2.0, r.y + 1.5, r.w - 4.0, r.h - 3.0) } else { r };
        let on_sky = self.on_sky && !self.c.edges;
        let ground = if on { self.c.hand } else if on_sky { self.c.cap.0 } else if over { mix(self.c.hand, ground, 0.16) } else { ground };
        let was = self.fade(if on_sky && !on { if over { 0.9 } else { self.c.cap.1 } } else { 1.0 });
        self.p.round(shown, PLATE / 2.0, ground);
        self.p.faint(was);
        if self.c.edges {
            self.p.ring(shown, PLATE / 2.0, if over { 3.0 } else { 2.0 }, self.c.ink);
        }
        let mut left = r.x + 16.0;
        if let Some(sign) = sign {
            let at = rect(r.x + 12.0, r.y + (PLATE - 20.0) / 2.0, 20.0, 20.0);
            // Its colours need a light ground behind them.
            if on || on_sky {
                self.p.round(rect(at.x - 6.0, at.y - 4.0, 30.0, 28.0), 14.0, if on { self.c.ground } else { self.c.glass.0 });
            }
            self.sign(sign, at.x - if on || on_sky { 1.0 } else { 0.0 }, at.y, 20.0, false);
            left = at.right() + 10.0;
        }
        let ink = if on { self.c.on } else if on_sky { self.c.on_band } else { self.c.ink };
        self.p.write(&words, left, r.y + (PLATE - words.h) / 2.0, ink);
        if self.focus == Some(act) {
            self.p.ring(rect(r.x - 4.0, r.y - 4.0, r.w + 8.0, r.h + 8.0), PLATE / 2.0 + 4.0, 3.0, if on_sky { self.c.glow } else { self.pen });
        }
        self.spot(rect(r.x, y, r.w, h), act);
        self.hear_button(r, act, text.into(), on);
        r.w
    }

    /// Shows that the keys are on something.
    pub fn show_focus(&mut self, r: Rect, act: Act, ink: Colour) {
        if self.focus == Some(act) {
            self.p.ring(r, 15f32.min(r.h / 2.0), 3.0, ink);
        }
    }

    /// What is dragged would go in here.
    pub fn show_target(&mut self, r: Rect, act: Act) {
        if self.target == Some(act) {
            self.p.ring(r, 17f32.min(r.h / 2.0), 4.0, self.c.hand);
        }
    }

    pub fn is_pressed(&self, act: Act) -> bool {
        self.pressed == Some(act) && self.over == Some(act)
    }

    /// Buttons next to each other, on as many lines as they need. Gives where the next one would be.
    pub fn flow(&mut self, buttons: &[(String, Act, bool)], from: (f32, f32), at: (f32, f32), right: f32) -> (f32, f32) {
        let (mut x, mut y) = at;
        for (text, act, on) in buttons {
            let sign = self.sign_on(*act);
            if x > from.0 && x + self.plate_width(text, sign) > right {
                (x, y) = (from.0, y + TALL);
            }
            x += self.plate(x, y, TALL, text, sign, *act, *on, right - from.0, self.c.panel) + GAP;
        }
        (x, y)
    }

    /// How wide all of these are beside each other.
    pub fn flow_width(&self, buttons: &[(String, Act, bool)]) -> f32 {
        buttons.iter().map(|b| self.plate_width(&b.0, self.sign_on(b.1)) + GAP).sum::<f32>() - GAP
    }

    /// A colour behind some of these words, or a line under them.
    pub fn marked(&mut self, words: &Words, part: Range<usize>, x: f32, y: f32, colour: Colour, under: bool) {
        let (mut from, end) = (part.start, part.end);
        // One piece for every line they are on.
        while from < end {
            let (left, top, tall) = words.caret(from);
            let to = (from + 1..=end).take_while(|&n| words.caret(n).1 == top).last().unwrap_or(from + 1);
            let (right, same, _) = words.caret(to);
            let wide = if same == top { right - left } else { words.w - left };
            // As tall as the mark for typing, so it covers nothing above or below.
            let (off, h) = if under { (tall * 0.92, 2.0) } else { (tall * 0.08, tall * 0.84) };
            self.p.fill(rect(x + left, y + top + off, wide, h), colour);
            from = to.max(from + 1);
        }
    }

    /// The marked part of words being typed, the words, and the mark where the next letter goes.
    #[expect(clippy::too_many_arguments)]
    pub fn typing(&mut self, words: &Words, field: &Field, x: f32, y: f32, size: f32, ground: Colour, marks: bool, least: f32) {
        let marked = field.marked();
        if marks && !marked.is_empty() {
            self.marked(words, marked, x, y, mix(self.pen, ground, 0.25), false);
        }
        self.p.write(words, x, y, self.pen);
        if marks && self.caret {
            let at = field.caret();
            let (left, top, tall) = words.caret(at);
            // The letters are set tight, so the mark needs a little air behind the one before it.
            let left = left + if at == 0 { 0.0 } else { size * 0.04 };
            let wide = if size > 26.0 { 3.0 } else { 2.0 };
            self.p.fill(rect((x + left - wide / 2.0).max(least), y + top + tall * 0.08, wide, tall * 0.84), self.pen);
        }
    }

    pub fn width(&self, text: &str) -> f32 {
        self.p.words(&wide(text), PLAIN, None).w
    }

    /// The sign that something is picked, in the middle of `x` and `y`. It is drawn as a hand would: down first, then up.
    pub fn check(&mut self, x: f32, y: f32, tick: f32, ink: Colour) {
        let (a, b, c) = ([x - 8.0, y + 0.5], [x - 2.4, y + 6.2], [x + 8.2, y - 6.0]);
        let along = |from: [f32; 2], to: [f32; 2], t: f32| [from[0] + (to[0] - from[0]) * t, from[1] + (to[1] - from[1]) * t];
        self.p.stroke(a, along(a, b, (tick / 0.35).min(1.0)), 3.8, ink);
        if tick > 0.35 {
            self.p.stroke(along(b, a, 0.2), along(b, c, (tick - 0.35) / 0.65), 3.8, ink);
        }
    }

    pub fn icon(&mut self, icon: Icon, x: f32, y: f32, size: f32) {
        for (colour, path) in icon.base.iter().chain(icon.on) {
            self.p.shape(path, rect(0.0, 0.0, 64.0, 64.0), rect(x, y, size, size), true, *colour);
        }
    }

    /// The small sign beside something that can be done. Paler if it cannot be done now.
    pub fn sign(&mut self, sign: Drawing, x: f32, y: f32, size: f32, pale: bool) {
        // On a dark ground the deeper colours are too close to it.
        let dusk = self.c.ground == DUSK.ground;
        let light = |colour| match colour {
            0x1466F0 if dusk => 0x7DB2FF,
            0x8DB9FF if dusk => 0xE3EEFF,
            0x1466F0 => 0x3F8BFF,
            0x53688F if dusk => 0xA9BDE2,
            0x53688F => 0x7F97C4,
            other => other,
        };
        for (n, (colour, path)) in sign.iter().enumerate() {
            // Where everything has the same colour, a gap around each part keeps it apart from the one below.
            if self.c.edges && n > 0 && *colour != 0xFFFFFF {
                for (a, b) in [(-1.0, -1.0), (0.0, -1.4), (1.0, -1.0), (1.4, 0.0), (1.0, 1.0), (0.0, 1.4), (-1.0, 1.0), (-1.4, 0.0)] {
                    self.p.shape(path, rect(0.0, 0.0, 24.0, 24.0), rect(x + a, y + b, size, size), true, self.c.ground);
                }
            }
            let colour = &if dusk || self.c.ground == NIGHT.ground { light(*colour) } else { *colour };
            // In a contrast theme what is drawn in white stays open, or it could not be told apart.
            let colour = if self.c.edges { if *colour == 0xFFFFFF { self.c.ground } else { self.c.ink } } else if pale { mix(*colour, self.c.panel, 0.4) } else { *colour };
            self.p.shape(path, rect(0.0, 0.0, 24.0, 24.0), rect(x, y, size, size), true, colour);
        }
    }

    /// How full a drive is.
    pub fn bar(&mut self, r: Rect, part: f32, (rest, fill): (Colour, Colour)) {
        let round = r.h / 2.0;
        self.p.round(r, round, rest);
        // Even a little of it is a whole round end.
        self.p.round(rect(r.x, r.y, (r.w * part.min(1.0)).max(r.h), r.h), round, fill);
        if self.c.edges {
            self.p.ring(r, round, 2.0, self.c.ink);
        }
    }

    /// What a photo, a video or a PDF needs to be shown. What is only kept online is left there.
    pub fn photo(&self, id: speed_base::index::Id, size: f32) -> Option<Want> {
        let e = self.index.get(id);
        let is = !e.is(FOLDER | ONLINE) && e.size > 0 && self.photos.may(kinds::kind(&names::text(self.index.name(id))), e.size);
        is.then(|| self.picture(page::path(self.index, id), e.time, size))
    }

    /// The same for a file that is in no list.
    pub fn picture(&self, path: speed_change::Path, time: u64, size: f32) -> Want {
        Want { path, time, page: None, size: if size * self.p.scale() <= 96.0 { 96 } else if size * self.p.scale() <= 256.0 { 256 } else if size * self.p.scale() <= 1100.0 { 1024 } else { 2048 } }
    }
}

/// Which files of a place can get small pictures.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Photos {
    All,
    /// Only what can be made from memory, because it lies in an open vault.
    Held,
    None,
}

impl Photos {
    pub fn of(own: &Own) -> Photos {
        match own.from {
            From::Net => Photos::All,
            From::Zip if own.vault && own.unlocked => Photos::Held,
            _ => Photos::None,
        }
    }

    pub fn may(self, kind: Kind, size: u64) -> bool {
        match self {
            Photos::All => matches!(kind, Kind::Photo | Kind::Video | Kind::Pdf),
            Photos::Held => matches!(kind, Kind::Photo | Kind::Pdf) && size <= MOST_HELD,
            Photos::None => false,
        }
    }
}

/// What is between two buttons, how tall one is, and what is around its words with and without a sign.
pub const GAP: f32 = 8.0;
const PLATE: f32 = 36.0;
const SIGNED: f32 = 58.0;
const UNSIGNED: f32 = 32.0;

/// The air around the parts of the window, and how round the largest of them are.
pub const AIR: f32 = 12.0;
pub const SHEET: f32 = 22.0;

/// How much of a drive is in use, from 0 to 1.
pub fn used(d: &Drive) -> f32 {
    if d.total == 0 { 0.0 } else { ((d.total - d.free.min(d.total)) as f64 / d.total as f64) as f32 }
}

/// The colour that fills the bar of a drive.
pub fn fills(c: &Colours, part: f32) -> Colour {
    if part > 0.9 { c.full } else { c.hand }
}

/// The handle of a scroll bar, and where it can be pressed.
pub fn scroll_bar(s: &mut Scene, act: Act, x: f32, top: f32, tall: f32, press: Rect) {
    let hover = s.over == Some(act) || s.is_pressed(act);
    let colour = if s.c.edges { s.c.ink } else if hover { s.c.hand } else { s.c.rest };
    let thick = if hover { 9.0 } else { 7.0 };
    s.p.round(rect(x + 4.0 - thick / 2.0, top + 3.0, thick, tall - 6.0), thick / 2.0, colour);
    s.spot(press, act);
}

impl Files {
    /// Draws everything. True if something is still moving.
    pub fn paint(&mut self, p: &mut Paint) -> bool {
        let step = self.last_frame.elapsed().as_secs_f32().min(0.05);
        self.last_frame = Instant::now();
        let pulling = self.drag_on(step);
        let shelf = self.shelf.clone();
        // Held to the end, so everything on the page belongs together.
        let index = shelf.index.read().unwrap();
        let (w, h) = (p.width(), p.height());

        let mut tabs = std::mem::take(&mut self.tabs);
        for pane in &mut tabs[self.tab].panes {
            if self.stale || pane.page.age != shelf.age() {
                pane.refresh(&shelf, &index, &self.view);
            }
        }
        if self.unsure {
            // Tabs from last time that nobody opened yet. They get their real names, and the folders that are left.
            self.unsure = shelf.is_counting() || shelf.is_checking();
            for (_, tab) in tabs.iter_mut().enumerate().filter(|t| t.0 != self.tab) {
                tab.panes.iter_mut().for_each(|p| p.page.title = page::title(&shelf, &index, &mut p.place));
            }
        }
        self.tabs = tabs;
        self.answer_knock();
        if std::mem::take(&mut self.stale) {
            self.keep_tabs(false);
        }
        self.grant(&index);
        if self.hands.naming.as_ref().is_some_and(|n| !self.tabs[self.tab].panes.iter().any(|p| p.page.index(&index).lookup(&n.path).is_some())) {
            self.hands.naming = None;
        }
        if self.hands.fresh_since.is_some_and(|t| t.elapsed().as_secs_f32() > NEW) {
            self.hands.fresh.clear();
            self.hands.fresh_since = None;
        }
        if self.hands.ticked.as_ref().is_some_and(|t| t.1.elapsed().as_secs_f32() > 0.5) {
            self.hands.ticked = None;
        }
        let (says, ghost, sheet) = (self.strip_says(), self.ghost(), self.sheet());
        self.settle_sheet(sheet.as_ref());
        let mut shown = self.shown.take();
        self.prepare(&index);
        let mut tabs = std::mem::take(&mut self.tabs);
        let mut hands = std::mem::take(&mut self.hands);
        // Rows may have gone from under the keys.
        if let Act::Row(pane, row) = self.focus
            && tabs[self.tab].panes.get(pane).is_none_or(|p| row >= p.page.rows.len())
        {
            self.focus = Act::Field(tabs[self.tab].active);
        }

        let owns: Vec<_> = tabs[self.tab].panes.iter().map(|p| p.page.own.clone()).collect();
        let c = self.contrast.map_or(Colours::look(self.look, self.dark), Colours::of);
        let caret_time = self.caret_since.elapsed().as_millis();
        let (mut flows, mut reel) = (std::mem::take(&mut self.flows), std::mem::take(&mut self.reel));
        flows.begin(step, self.motion);
        let mut s = Scene {
            big: false,
            beside: false,
            c,
            pen: c.ink,
            index: &index,
            photos: Photos::All,
            today: local(now()),
            spots: Vec::new(),
            heard: Vec::new(),
            inside: 0,
            // Behind a dialog nothing answers.
            over: self.over.filter(|_| sheet.is_none()),
            focus: (self.by_keys && self.active && sheet.is_none()).then_some(self.focus),
            keys: self.focus,
            motion: self.motion,
            caret: self.active && (caret_time >= CALM || (caret_time / 530).is_multiple_of(2)),
            wants: Vec::new(),
            more: pulling || hands.fresh_since.is_some() || hands.ticked.is_some(),
            pressed: self.pressed,
            target: hands.drag.as_ref().and_then(|d| d.to.as_ref()).map(|t| t.1),
            hands: &mut hands,
            room: rect(0.0, 0.0, w, h),
            typed: None,
            flows: &mut flows,
            mute: false,
            framed: false,
            on_sky: false,
            p,
        };
        behind(&mut s, rect(0.0, 0.0, w, h), 1.0);

        if tabs[self.tab].panes[tabs[self.tab].active].page.rows.is_empty() {
            self.big = None; // nothing is left to look at
        }
        let two = tabs[self.tab].panes.len() == 2;
        let narrow = w <= NARROW;
        // The panel on the left has always the same width, also while something is as big as the window.
        let (margin, left) = if narrow { (AIR / 2.0, AIR / 2.0) } else { (AIR, AIR + panel::WIDE) };
        let active = tabs[self.tab].active;
        // The two sides may have lists of their own.
        let list = |i: usize| -> (&Index, Photos) { owns.get(i).and_then(|o| o.as_ref()).map_or((&*index, Photos::All), |own| (&own.index, Photos::of(own))) };
        (s.index, s.photos) = list(active);

        // The reel turns. What stands in it throws its light on the sky, before anything is drawn on that.
        let right = if w > if two { 1500.0 } else { 1180.0 } { about::WIDE + about::BESIDE } else { 0.0 };
        {
            let pane = &tabs[self.tab].panes[active];
            // While something is typed, the page is still the same one.
            let page = number((self.tab, active, (!pane.finding()).then_some(pane.came))).max(1);
            reel.step(&mut s, pane, page, self.big.is_some(), self.mouse);
        }
        let m = reel.open.at.clamp(0.0, 1.0);
        let works = self.crop.is_some() || self.trim.is_some() || self.book.is_some();
        // How much of the page is there. It makes room for what is as big as the page.
        let page = if works { 1.0 } else { (1.0 - m * 1.7).clamp(0.0, 1.0) };
        let lit = (right > 0.0 || m > 0.0) && !works;
        let before = reel.area;
        if lit {
            reel.shine(&mut s, &tabs[self.tab].panes[active], &self.pictures, 1.0);
        }

        let strip = strip_plan(&mut s, says, w);
        let end = h - strip.as_ref().map_or(STATUS, |said| said.tall);
        let split = two && w - left >= 640.0;
        self.header = tools::draw(&mut s, &tabs, self.tab, w, two && !split);
        let mut top = self.header;
        let tab = &mut tabs[self.tab];

        if narrow {
            top += panel::rows(&mut s, &tab.panes[active], active, rect(0.0, top, w, end - top));
        }
        let all = rect(left, top, w - margin - left, (end - top).max(0.0));
        if !narrow {
            // The panel that talks. Its glass goes on under the page.
            s.float(rect(AIR, top, panel::WIDE, all.h), SHEET);
            s.pane(rect(AIR, top, panel::WIDE + panel::UNDER * page, all.h), SHEET, c.glass);
        }

        s.beside = right > 0.0 && self.big.is_none();
        for pane in &mut tab.panes {
            pane.read.away();
        }
        let panel_of = |s: &mut Scene, pane: &Pane, folded, scroll: &mut (f32, f32)| {
            if !narrow {
                let r = rect(AIR, top, panel::WIDE, all.h);
                s.room = r;
                s.p.clip(rect(r.x, r.y + 2.0, r.w + 3.0, r.h - 4.0));
                panel::draw(s, pane, active, r, folded, scroll, page);
                s.p.unclip();
            }
        };
        // The photo or film that is being cut is the one in the hand, or it ends.
        let time_of_hand = tab.panes[active].card.time;
        self.trim = self.trim.take().filter(|t| self.big.is_some() && tab.panes[active].card.path.as_ref() == Some(&t.path));
        self.crop = self.crop.take().filter(|c| self.big.is_some() && tab.panes[active].card.path.as_ref() == Some(&c.path));
        if works {
            s.sheet(all);
            panel_of(&mut s, &tab.panes[active], self.folded, &mut self.panel);
        }
        let inside = rect(all.x, all.y + 8.0, all.w, (all.h - 16.0).max(0.0));
        if let Some(crop) = &mut self.crop {
            let time = tab.panes[active].card.time;
            if crop.time == 0 {
                crop.time = time;
            } else if crop.time != time {
                *crop = Crop::start(crop.path.clone(), time, crop.was_big, self.window.bell()); // it changed in the meantime
            }
            s.room = inside;
            s.p.clip(inside);
            crop::draw(&mut s, crop, &tab.panes[active], inside, &self.pictures);
            s.p.unclip();
        } else if let Some(trim) = &mut self.trim {
            trim.time = time_of_hand;
            s.room = inside;
            s.p.clip(inside);
            crate::trim::draw(&mut s, trim, &tab.panes[active], inside, &self.pictures);
            s.p.unclip();
        } else if let Some(book) = &mut self.book {
            s.room = inside;
            s.p.clip(inside);
            crate::book::draw(&mut s, book, inside, &self.pictures);
            s.p.unclip();
        } else if !works {
            let pane_w = if split { (all.w - right - AIR) / 2.0 } else { all.w - right };
            let sheet_of = |i: usize| rect(all.x + if split { i as f32 * (pane_w + AIR) } else { 0.0 }, all.y, pane_w, all.h);
            let shown: Vec<usize> = (0..tab.panes.len()).filter(|&i| !two || split || i == active).collect();
            if page > 0.0 {
                let was = s.fade(page);
                shown.iter().for_each(|&i| s.sheet(sheet_of(i)));
                s.p.faint(was);
            }
            panel_of(&mut s, &tab.panes[active], self.folded, &mut self.panel);
            for i in shown {
                let (pane, sheet) = (&mut tab.panes[i], sheet_of(i));
                if page > 0.0 {
                    let area = rect(sheet.x, sheet.y + 8.0, sheet.w, (sheet.h - 16.0).max(0.0));
                    (s.index, s.photos) = list(i);
                    s.room = area;
                    s.p.clip(area);
                    // Nothing on it answers any more while it goes.
                    s.mute = self.big.is_some();
                    let was = s.fade(page);
                    items::draw_pane(&mut s, pane, i, area, step, i != active && split, narrow, &self.pictures, &self.glance);
                    s.p.faint(was);
                    s.mute = false;
                    s.p.unclip();
                    s.room = sheet;
                    s.show_target(rect(sheet.x + 3.0, sheet.y + 3.0, sheet.w - 6.0, sheet.h - 6.0), Act::Pane(i));
                }
                // Glide to where the scrolling is going.
                pane.scroll_to(pane.goal);
                let left = pane.goal - pane.scroll;
                if left.abs() < 0.5 || !self.motion {
                    pane.scroll = pane.goal;
                } else {
                    pane.scroll += left * (1.0 - (-step.max(0.004) * 22.0).exp());
                    s.more = true;
                }
            }
            (s.index, s.photos) = list(active);
            let pane = &mut tab.panes[active];
            if m == 0.0 {
                // Without room beside the page, it grows out of the thing itself.
                reel.from = s.spots.iter().find(|p| p.1 == Act::Row(active, pane.held)).map(|p| p.0);
            }
            let side = (right > 0.0).then(|| about::split(&mut s, pane, active, rect(w - margin - about::WIDE, all.y, about::WIDE, all.h)));
            let mut large = all;
            if self.big.is_some() || m > 0.0 {
                s.room = all;
                s.mute = self.big.is_none();
                s.big = true;
                let was = s.fade(((m - 0.35) / 0.65).clamp(0.0, 1.0));
                large = big::draw(&mut s, pane, active, all, &self.pictures);
                s.p.faint(was);
                (s.big, s.mute) = (false, false);
            }
            reel.place(side.map(|side| side.0), large);
            s.room = rect(0.0, all.y, w, all.h);
            if let Some((_, facts)) = side
                && page > 0.0
            {
                let was = s.fade(page);
                s.mute = self.big.is_some();
                about::draw(&mut s, pane, active, facts, if pane.holds() { pane.held as f32 } else { -1.0 } - reel.turned.at);
                s.mute = false;
                s.p.faint(was);
            }
            if lit || m > 0.0 {
                // What is above it goes in under the line with its name.
                s.p.clip(rect(0.0, reel.area.y - 6.0, w, all.bottom() - reel.area.y + 6.0));
                reel.draw(&mut s, pane, active, &self.pictures, &self.glance, step);
                s.p.unclip();
            }
            // Its light is drawn first, so it follows one picture later.
            s.more |= before != reel.area;
        }
        s.room = rect(0.0, 0.0, w, h);
        (s.index, s.photos) = list(active);
        match strip {
            Some(said) => draw_strip(&mut s, said, end, w),
            None => status(&mut s, &tab.panes[active], active, end, w, narrow, if shelf.is_opening() { "" } else if shelf.is_counting() { "Reading your drives" } else if shelf.is_checking_long() { "Checking your drives" } else { "" }),
        }
        // The name of this window, for the taskbar and for switching between windows.
        let title = &tab.panes[active].page.title;
        if *title != self.title {
            self.title = title.clone();
            self.window.set_title(&[&self.title[..], &wide(" - Speed Files")].concat());
        }

        // On top of everything: what is being dragged, and the menu.
        if let Some((icon, words)) = ghost {
            plate(&mut s, icon, &words, (self.mouse.0 + 16.0, self.mouse.1 + 14.0), 1.0, w, h);
        }
        if let Some(flight) = s.hands.flight.take() {
            let part = ease(flight.since, 0.24, s.motion);
            if part < 1.0 {
                let Flight { from, to, landed, .. } = flight;
                let at = (from.0 + (to.0 - from.0) * part + 16.0 * (1.0 - part), from.1 + (to.1 - from.1) * part + 14.0 * (1.0 - part));
                plate(&mut s, flight.icon, &flight.words, at, if landed { 1.0 - part } else { 1.0 }, w, h);
                s.more = true;
                s.hands.flight = Some(flight);
            }
        }
        if let Some(menu) = s.hands.menu.take() {
            draw_menu(&mut s, &menu, w, h);
            s.hands.menu = Some(menu);
        }

        if let (Some(sheet), Some(shown)) = (&sheet, &mut shown) {
            // Only the window itself can still be moved and closed.
            let stays = |act: Act| matches!(act, Act::Minimise | Act::Maximise | Act::Close);
            let ways: Vec<(Rect, Act)> = s.spots.drain(..).filter(|p| stays(p.1)).collect();
            s.heard.retain(|h| h.0.is_some_and(stays));
            s.spot(rect(0.0, 0.0, w, h), Act::Around);
            s.spots.extend(ways);
            (s.over, s.focus) = (self.over, (self.by_keys && self.active).then_some(self.focus));
            talk::draw(&mut s, sheet, shown, w, h);
        }

        s.more |= s.flows.end();
        let Scene { spots, heard, wants, more, .. } = s;
        (self.flows, self.reel) = (flows, reel);
        self.spots = spots;
        self.shown = shown;
        self.tabs = tabs;
        self.pictures.want(wants);
        // A button that is gone cannot hold the keys.
        if self.shown.is_none() && matches!(self.focus, Act::Do(_) | Act::Fold(_) | Act::Address(_) | Act::For(..) | Act::Sift(..) | Act::Quiet | Act::To(..) | Act::Open(_) | Act::Day(..) | Act::Place(..) | Act::Look(_) | Act::EndFind | Act::Big(_) | Act::Next(..)) && !self.spots.iter().any(|s| s.1 == self.focus) {
            self.focus = Act::Field(self.at());
        }
        let typing = hands.naming.is_some() || matches!(self.focus, Act::Field(_));
        let blink = (self.active && caret_time < CALM && typing).then(|| 530 - (caret_time % 530) as u32 + 1);
        // A job says how far it is, but only if it takes a while.
        let news = hands.busy.as_ref().filter(|b| !b.is_paused()).map(|b| 401u32.saturating_sub(b.since.elapsed().as_millis() as u32).max(120));
        let tab = hands.drag.is_some().then_some(120);
        self.hands = hands;
        self.keep_heard(heard);
        // What it tells changes all the time.
        let told = self.talk.as_ref().filter(|t| !matches!(t, Talk::Troubles)).map(|_| 250);
        if !more && let Some(soon) = [blink, news, tab, told].into_iter().flatten().min() {
            self.window.wake_in(soon);
        }
        more
    }
}

/// What is behind everything. It is drawn once, and then only shown.
fn behind(s: &mut Scene, r: Rect, part: f32) {
    if s.c.edges {
        return s.p.fill(r, s.c.ground);
    }
    if s.p.aside_begin(1, number(s.c.sky), (r.w, r.h)) {
        sky(s.p, r, &s.c.sky);
        s.p.aside_end();
    }
    if s.p.has_aside(1) {
        let was = s.fade(part);
        s.p.show_aside(1, (r.x, r.y), r);
        s.p.faint(was);
    } else {
        sky(s.p, r, &s.c.sky);
    }
}

/// Up to this width, the panel stands above the list instead of beside it.
pub const NARROW: f32 = 760.0;
/// How tall the line at the bottom is.
const STATUS: f32 = 38.0;

/// The line at the bottom: how much is here, or how much of it is picked, and what room is left.
fn status(s: &mut Scene, pane: &Pane, i: usize, y: f32, w: f32, narrow: bool, reading: &str) {
    let page = s.c;
    s.c = page.on_sky();
    s.on_sky = true;
    let all = say::many(pane.page.rows.len(), "thing");
    let picked = pane.picked.len();
    let says = match () {
        _ if picked == 0 && pane.picking => format!("{all}. Press the ones you want."),
        _ if picked == 0 => all,
        _ if pane.picked_size == 0 => format!("{} of {all} picked", say::count(picked)),
        _ => format!("{} of {all} picked, {}", say::count(picked), say::size(pane.picked_size)),
    };
    let mut right = w - AIR - 12.0;
    if let Some(drive) = drive_of(pane).filter(|_| !narrow) {
        let part = used(drive);
        let free = format!("{} free on {}", say::size(drive.free), page::drive_name(drive));
        let words = s.p.words(&wide(&free), PLAIN, Some((420.0, 1)));
        let bar = rect(right - 98.0, y + (STATUS - 10.0) / 2.0, 98.0, 10.0);
        let colours = if s.c.edges { (s.c.ground, s.c.hand) } else { (mix(s.c.on_band, s.c.sky[2], 0.32), if part > 0.9 && page.on_band == 0xFFFFFF { 0xFF8A80 } else if part > 0.9 { s.c.full } else { s.c.on_band }) };
        s.bar(bar, part, colours);
        right = bar.x - 12.0 - words.w;
        s.pen = s.c.ink;
        s.button(right, y, STATUS, &wide(&free), Act::Do(Do::Known), false, 420.0);
        s.spot(rect(bar.x - 12.0, y, w - bar.x + 12.0, STATUS), Act::Do(Do::Known));
    }
    if !reading.is_empty() {
        s.pen = s.c.ink;
        let wide_as = s.width(reading);
        if right - EDGE - wide_as > 140.0 {
            right -= EDGE + wide_as;
            s.button(right, y, STATUS, &wide(reading), Act::Do(Do::Known), false, 420.0);
        }
    }
    let words = s.p.words(&wide(&says), PLAIN, Some(((right - 44.0).max(60.0), 1)));
    let left = AIR + 12.0;
    s.p.write(&words, left, y + (STATUS - words.h) / 2.0, s.c.ink);
    s.hear_words(rect(left, y, words.w, STATUS), &says);
    s.pen = s.c.ink;
    if pane.picking {
        s.plate(left + words.w + EDGE, y, STATUS, "Stop picking", Some(crate::drawings::sign::STOP), Act::For(i, Do::PickMore), false, 240.0, s.c.ground);
    }
    (s.c, s.on_sky) = (page, false);
}

/// The drive this page is on, or else the one Windows is on.
fn drive_of(pane: &Pane) -> Option<&Drive> {
    let at = match &pane.place {
        Place::At(at) | Place::Biggest(at) | Place::Twice(at) | Place::Best(at) | Place::Hollow(at) | Place::Gone(at) | Place::Happened(at) | Place::Grown(at) | Place::Versions(at) | Place::Compare(at, ..) | Place::Zip(at, _) => at.first().copied().filter(|_| at.get(1) == Some(&58)),
        _ => None,
    };
    let own = || std::env::var("SystemDrive").ok().and_then(|d| d.encode_utf16().next());
    let letter = at.or_else(own)?;
    pane.page.drives.iter().find(|d| d.letter as u16 == letter && d.total > 0)
}

/// What is said at the bottom, worked out before the pages are drawn.
struct Said {
    says: Strip,
    words: Words,
    /// The buttons, by where they are on the line.
    places: Vec<(f32, f32)>,
    tall: f32,
}

/// So wide a button in that line can be.
const LONGEST: f32 = 320.0;

fn strip_plan(s: &mut Scene, says: Option<Strip>, w: f32) -> Option<Said> {
    let says = says?;
    let widths: Vec<f32> = says.buttons.iter().map(|b| s.plate_width(&b.0, s.sign_on(b.1)).min(LONGEST)).collect();
    let all: f32 = EDGE + widths.iter().map(|w| w + GAP).sum::<f32>();
    let most = w - 64.0;
    // Next to the words if there is room, or else under them.
    let mut one = s.p.words(&wide(&says.words), PLAIN, None).w;
    // While something is being done the words change all the time, and the buttons stay where they are.
    if let Some(busy) = s.hands.busy.as_ref().filter(|_| says.part.is_some()) {
        one = one.max(busy.wide.get());
        busy.wide.set(one);
    }
    let beside = one + all <= most;
    let words = s.p.words(&wide(&says.words), PLAIN, Some((if beside { one + 1.0 } else { most }, 0)));
    let (mut x, mut y) = if beside { (32.0 + one + EDGE, 0.0) } else { (32.0, words.h + 8.0) };
    let mut places = Vec::new();
    for wide in widths {
        if !beside && x > 32.0 && x + wide > 32.0 + most {
            (x, y) = (32.0, y + TALL);
        }
        places.push((x, y));
        x += wide + GAP;
    }
    let tall = if beside { 52.0 } else if places.is_empty() { words.h + 20.0 } else { y + TALL };
    Some(Said { says, words, places, tall })
}

fn draw_strip(s: &mut Scene, said: Said, top: f32, w: f32) {
    let line = rect(AIR, top + 4.0, w - AIR * 2.0, said.tall - 8.0);
    let round = 22f32.min(line.h / 2.0);
    s.float(line, round);
    s.p.round(line, round, s.c.ink);
    s.spot(line, Act::Said);
    s.hear_words(line, &said.says.words);
    s.pen = s.c.ground;
    let y = if said.tall > 52.0 { 10.0 } else { (said.tall - said.words.h) / 2.0 };
    s.p.write(&said.words, 32.0, top + y, s.pen);
    for ((text, act), (x, y)) in said.says.buttons.into_iter().zip(said.places) {
        s.plate(x, top + y + if said.tall > 52.0 { 0.0 } else { 4.0 }, TALL, &text, s.sign_on(act), act, false, LONGEST, s.c.ground);
    }
    s.pen = s.c.ink;
    if let Some(part) = said.says.part {
        s.stripe(rect(line.x + round, line.y + 2.0, ((line.w - round * 2.0) * part).max(4.0), 4.0), if s.c.edges { s.c.ground } else { s.c.glow });
    }
}

/// What follows the mouse while it is dragged. Smaller than 1 when it goes into its new place.
fn plate(s: &mut Scene, icon: Icon, text: &str, at: (f32, f32), part: f32, w: f32, h: f32) {
    let words = s.p.words(&wide(text), PLAIN, Some((290.0, 1)));
    let (pw, ph) = ((words.w + 72.0) * part, 52.0 * part);
    let r = rect(at.0.min(w - pw - 4.0).max(0.0), at.1.min(h - ph - 4.0).max(0.0), pw, ph);
    s.float(r, 17.0 * part);
    s.p.clip(r);
    s.p.round(r, 17.0 * part, s.c.hand);
    s.icon(icon, r.x + 10.0 * part, r.y + 8.0 * part, 36.0 * part);
    s.p.write(&words, r.x + 56.0 * part, r.y + (ph - words.h) / 2.0, s.c.on);
    s.p.unclip();
}

const MENU: f32 = 18.0;

fn draw_menu(s: &mut Scene, menu: &Menu, w: f32, h: f32) {
    // A long one gets lower lines, so that all of it is there.
    let tall = TALL.min((h - 24.0) / menu.items.len().max(1) as f32).floor();
    let texts: Vec<(Words, Words)> = menu.items.iter().map(|i| (s.p.words(&wide(&i.0), PLAIN, Some((320.0, 1))), s.p.words(&wide(if i.1 == "✓" { "" } else { i.1 }), SMALL, None))).collect();
    let (one, two) = texts.iter().fold((0f32, 0f32), |m, t| (m.0.max(t.0.w), m.1.max(t.1.w)));
    let checks = menu.items.iter().any(|i| i.1 == "✓");
    // The sign of what it does stands in front of it, or the colour it is about.
    let signs: Vec<Option<Drawing>> = menu.items.iter().map(|i| crate::signs::of(i.2)).collect();
    let dab = if signs.iter().any(Option::is_some) || menu.items.iter().any(|i| matches!(i.2, Do::Look(_) | Do::Label(Some(_)))) { 34.0 } else { 0.0 };
    let (mw, mh) = ((one + two + dab + 40.0 + if two > 0.0 || checks { 40.0 } else { 0.0 }).max(220.0), tall * texts.len() as f32 + 8.0);
    let up = menu.at.1 + mh > h - 6.0 && menu.at.1 > h / 2.0;
    let y = if up { menu.at.1 - mh } else { menu.at.1 }.min(h - mh - 6.0).max(6.0);
    let r = rect(menu.at.0.min(w - mw - 6.0).max(6.0), y, mw, mh);
    s.spot(rect(0.0, 0.0, w, h), Act::Menu);
    // It opens from the corner that was pressed, and stands still after a tenth of a second.
    let part = ease(menu.since, 0.13, s.motion);
    s.more |= part < 1.0;
    let shown = rect(r.x, if up { r.bottom() - mh * part } else { r.y }, mw, mh * part);
    s.float(shown, MENU);
    s.p.clip(shown);
    s.slab(shown, MENU, s.c.ground);
    s.inside = s.hear(r, Some(Act::Menu), number("menu"), Thing { role: Role::Menu, name: "Menu".into(), ..Thing::default() });
    for (i, (text, keys)) in texts.iter().enumerate() {
        let line = rect(r.x + 4.0, r.y + 4.0 + tall * i as f32, mw - 8.0, tall);
        let on = menu.on == Some(i);
        if on {
            s.p.round(line, 14f32.min(tall / 2.0), s.c.hand);
        }
        let ink = if on { s.c.on } else { s.c.ink };
        let (name, sign, act) = &menu.items[i];
        if let Do::Look(look) = act {
            let dab = rect(r.x + 16.0, line.y + (tall - 22.0) / 2.0, 22.0, 22.0);
            s.p.round(rect(dab.x - 2.0, dab.y - 2.0, 26.0, 26.0), 9.0, s.c.paper);
            s.p.round(dab, 7.0, match look {
                Look::Night | Look::Dusk => Colours::look(*look, false).ground,
                Look::LightSky | Look::LightField | Look::LightEvening => mix(Colours::look(*look, false).hand, 0xFFFFFF, 0.55),
                look => Colours::look(*look, false).band,
            });
            // On its own colour stands what it is called after.
            use crate::drawings::sign::*;
            let what = match look {
                Look::Windows => AS_WINDOWS,
                Look::Sky | Look::LightSky => SKY_LOOK,
                Look::Field | Look::LightField => FIELD_LOOK,
                Look::Evening | Look::LightEvening => EVENING_LOOK,
                Look::Night | Look::Dusk => NIGHT_LOOK,
            };
            s.sign(what, dab.x + 1.0, dab.y + 1.0, 20.0, false);
        }
        if let Do::Label(Some(n)) = act {
            label(s, *n, r.x + 14.0, line.y + (tall - 26.0) / 2.0, 26.0, if on { s.c.on } else { s.c.ground });
        }
        if let Some(drawing) = signs[i] {
            let size = (tall - 10.0).min(22.0);
            let at = rect(r.x + 16.0 + (22.0 - size) / 2.0, line.y + (tall - size) / 2.0, size, size);
            if on {
                // Its colours need the ground of the menu behind them.
                s.p.round(rect(at.x - 4.0, at.y - 4.0, size + 8.0, size + 8.0), 9.0, s.c.ground);
            }
            s.sign(drawing, at.x, at.y, size, false);
        }
        s.p.write(text, r.x + 20.0 + dab, line.y + (tall - text.h) / 2.0, ink);
        s.p.write(keys, r.right() - 20.0 - keys.w, line.y + (tall - keys.h) / 2.0, if on { ink } else { s.c.soft });
        if *sign == "✓" {
            s.check(r.right() - 28.0, line.y + tall / 2.0, 1.0, if on { ink } else { s.c.hand });
        }
        s.spot(line, Act::Item(i));
        let (name, keys) = if *sign == "✓" { (format!("{name}, on"), "") } else { (name.clone(), *sign) };
        s.hear(line, Some(Act::Item(i)), number(("line", &name)), Thing { role: Role::Line, name, keys: keys.into(), count: Some((i + 1, texts.len())), ..Thing::default() });
    }
    s.inside = 0;
    s.p.unclip();
}

/// A colour label. Something of the ground stays around it, so that it is seen on everything.
pub fn label(s: &mut Scene, n: u8, x: f32, y: f32, size: f32, ground: Colour) {
    let more = 2.0;
    s.p.shape(crate::drawings::TAG, rect(0.0, 0.0, 64.0, 64.0), rect(x - more, y - more, size + more * 2.0, size + more * 2.0), true, ground);
    s.icon(crate::kinds::label(n).icon, x, y, size);
}

/// A name that was refused shakes its head.
pub fn refused(s: &mut Scene) -> f32 {
    let Some(since) = s.hands.naming.as_ref().and_then(|n| n.refused) else { return 0.0 };
    let t = since.elapsed().as_secs_f32() / 0.32;
    if t >= 1.0 || !s.motion {
        return 0.0;
    }
    s.more = true;
    (t * 20.0).sin() * 5.0 * (1.0 - t)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How well one colour can be read on the other. 4.5 is what small words need.
    fn reads(a: Colour, b: Colour) -> f32 {
        let light = |c: Colour| {
            let one = |shift: u32| {
                let v = ((c >> shift) & 255) as f32 / 255.0;
                if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
            };
            0.2126 * one(16) + 0.7152 * one(8) + 0.0722 * one(0) + 0.05
        };
        (light(a) / light(b)).max(light(b) / light(a))
    }

    #[test]
    fn all_words_can_be_read() {
        for (name, _, look) in crate::LOOKS {
            let c = Colours::look(look, false);
            assert!(reads(c.hand, c.on) >= 4.5 && c.hand != c.ground, "{name}, hand");
            let paper = c.on_paper();
            let all = [
                ("page", c.ink, c.ground), ("soft", c.soft, c.ground), ("mouse on it", c.ink, c.hover), ("soft, mouse on it", c.soft, c.hover), ("panel", c.ink, c.panel), ("not now", c.soft, c.panel),
                ("band", c.on_band, c.band), ("hand", c.on, c.hand), ("signpost", c.sign_ink, c.sign), ("mark", c.ink, c.mark),
                ("paper", paper.ink, paper.ground), ("soft on paper", paper.soft, paper.ground), ("mark on paper", paper.ink, paper.mark),
            ];
            // On the sky, and on glass over it, wherever the bright shape is not.
            for (n, sky) in c.sky.into_iter().enumerate().filter(|s| s.0 != 3) {
                let (thin, cap) = (mix(c.thin.0, sky, c.thin.1), mix(c.cap.0, sky, c.cap.1));
                for (what, ink, under) in [("sky", c.on_band, sky), ("thin glass", c.on_band, thin), ("button on the sky", c.on_band, cap), ("soft on the sky", c.on_sky().soft, sky)] {
                    assert!(reads(ink, under) >= 4.5, "{name}, {what} {n}: {}", reads(ink, under));
                }
            }
            for (n, sky) in c.sky.into_iter().enumerate() {
                let glass = mix(c.glass.0, sky, c.glass.1);
                assert!(reads(c.ink, glass) >= 4.5, "{name}, glass {n}: {}", reads(c.ink, glass));
            }
            for (what, ink, under) in all {
                assert!(reads(ink, under) >= 4.5, "{name}, {what}: {}", reads(ink, under));
            }
        }
    }
}
