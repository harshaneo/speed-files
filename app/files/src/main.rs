//! Speed Files: see everything on your PC, and find any of it.
//!
//! Moving, copying, renaming and deleting are asked for in `hands.rs`, and done by the part called `change`, by its rules.
#![windows_subsystem = "windows"]

mod alike;
mod best;
mod about;
mod auto;
mod automate;
mod big;
mod card;
mod clean;
mod book;
mod crop;
mod cause;
mod compare;
mod crash;
mod details;
mod diary;
mod net;
mod older;
mod draw;
mod drawings;
mod elsewhere;
mod field;
mod fit;
mod glance;
mod grow;
mod hands;
mod happened;
mod inside;
mod kept;
mod kinds;
mod know;
mod items;
mod more;
mod number;
mod one;
mod origin;
mod page;
mod past;
mod panel;
mod phone;
mod pasted;
mod read;
mod reel;
mod rules;
mod say;
mod secret;
mod sentence;
mod signs;
mod shape;
mod squares;
mod stick;
mod tabs;
mod talk;
mod tidy;
mod trim;
mod turn;
mod tools;
mod twice;
mod versions;
mod virus;

use field::Field;
use hands::{Do, Hands};
use page::{Filter, Page, Place, Search, Sort, View};
use speed_change::{Job, Progress, Rules, Step, Way, is_in, join, name_of, parent};
use speed_base::index::{FOLDER, Id, Index, LINK, TOP};
use speed_base::shelf::{Keeping, Sticks, Shelf};
use speed_base::windows::leads_to;
use speed_window::wide;
use speed_window::{App, Bell, Button, Contrast, Event, Fate, Heard, Held, Load, Paint, Part, Pictures, Pointer, Rect, Role, Thing, Touch, Window, Words, contrast_wanted, copy_text, dark_wanted, key, motion_wanted, open_window, paste_text, run_file, start_of_text};
use std::cell::Cell;
use std::collections::{BTreeSet, HashMap};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use page::Row;
use shape::{Lay, Shape};
use tabs::Keeper;

/// Everything that can be pressed. The first number is the pane it is in.
#[derive(Clone, Copy, Debug, PartialEq, Hash)]
enum Act {
    Field(usize),
    Way(usize, usize),
    Sort(usize, Sort),
    Shape(usize, Shape),
    /// The kind, the time, or where to look, for found things. Opens a menu.
    Sift(usize, usize),
    Row(usize, usize),
    /// Shows what is in the hand as big as the window, or goes back.
    Big(usize),
    /// The next thing, or the one before it, while one is that big.
    Next(usize, bool),
    /// Opens what is in the hand.
    Open(usize),
    /// Picks a row besides what is picked already, or lets go of it.
    Check(usize, usize),
    /// A place in the side panel.
    Place(usize, usize),
    /// The name of a group, to jump to another one.
    Day(usize, usize),
    Back,
    Forward,
    Up,
    /// To where a name is typed to find it.
    Find(usize),
    /// Turns the way to this place into its address, to type another one.
    Address(usize),
    /// One of the two parts of the side panel opens or closes.
    Fold(usize),
    /// The empty part of the side panel.
    Panel,
    /// The scroll bar.
    Bar(usize),
    /// What is read of the thing in the hand, and the scroll bar of that.
    Look(usize),
    Slide(usize),
    /// The empty part of a pane.
    Pane(usize),
    /// A photo that is being cut, with the frame over it.
    Frame,
    NewTab,
    Tab(usize),
    Shut(usize),
    Sides,
    Other,
    JustUsed,
    Looks,
    /// Ends the search.
    EndFind,
    Quiet,
    /// What is said at the bottom.
    Said,
    Do(Do),
    /// The same, for the pane the button is in.
    For(usize, Do),
    /// The same, for what is in the hand there.
    To(usize, Do),
    /// A line of the menu, and everything around the menu.
    Item(usize),
    Menu,
    /// A dialog, everything around it, and its scroll bar.
    Sheet,
    Around,
    Rail,
    /// The name that is being changed.
    Name,
    /// Where a password is typed.
    Secret(usize),
    Minimise,
    Maximise,
    Close,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Look {
    Windows,
    Sky,
    Field,
    Evening,
    Night,
    /// The same four again, only lighter.
    LightSky,
    LightField,
    LightEvening,
    Dusk,
}

/// A place you were at, as you left it.
struct Stay {
    place: Place,
    sort: Sort,
    scroll: f32,
    /// What was in the hand.
    held: Option<Vec<u16>>,
    /// What was being looked for here.
    search: (Field, Filter, Sort),
}

struct Pane {
    place: Place,
    sort: Sort,
    /// How found things are sorted. Starts at the best ones for every new search.
    found_sort: Sort,
    filter: Filter,
    field: Field,
    page: Page,
    back: Vec<Stay>,
    ahead: Vec<Stay>,
    scroll: f32,
    /// Where the scrolling is going.
    goal: f32,
    /// How tall everything is, and how much of it fits.
    tall: f32,
    view: f32,
    /// Where everything stands. Set by drawing.
    lay: Lay,
    /// Where the list is on the screen. Set by drawing.
    area: Rect,
    /// The row the hand is on. There always is one, if there is any row.
    held: usize,
    /// What the hand should hold as soon as the page has it.
    wish: Option<Vec<u16>>,
    /// The person chose what is in the hand. Until then it is only a guess.
    touched: bool,
    /// Bring the held row into view with the next drawing.
    show: bool,
    /// Every press on a row picks it.
    picking: bool,
    /// Goes up whenever the page was worked out again.
    stamp: u32,
    /// What there is to know about the thing in the hand.
    card: card::Card,
    /// How far that was read.
    read: read::Reader,
    /// When this page came up.
    came: Instant,
    /// What is typed is an address, so it stands where the way was.
    addressing: bool,
    /// It is still the address of this place, as it was put there. Then the page stays as it is.
    calm: bool,
    /// The files, without the folders, for looking at them one by one. The first number is the `stamp` they are from.
    films: (u32, Vec<usize>),
    /// How far the small ones below the big one have moved.
    film_scroll: f32,
    /// What is typed as it was drawn, to know which letter was clicked.
    title: Cell<Option<(Words, f32, f32)>>,
    /// By path, so they stay picked when the page is sorted another way.
    picked: BTreeSet<Vec<u16>>,
    picked_size: u64,
    /// Where a range of picked rows starts.
    anchor: Option<usize>,
    /// When the hand last went a step.
    stepped: Option<Instant>,
    /// How this page was sorted and what was looked for.
    asked: (Sort, Filter, Vec<u16>),
}

impl Pane {
    fn new(place: Place) -> Pane {
        Pane {
            place,
            sort: Sort::Newest,
            found_sort: Sort::Best,
            filter: Filter::default(),
            field: Field::default(),
            page: Page::default(),
            back: Vec::new(),
            ahead: Vec::new(),
            scroll: 0.0,
            goal: 0.0,
            tall: 0.0,
            view: 0.0,
            lay: Lay::default(),
            area: Rect::default(),
            held: 0,
            wish: None,
            touched: false,
            show: true,
            picking: false,
            stamp: 0,
            card: card::Card::default(),
            read: read::Reader::default(),
            came: Instant::now(),
            addressing: false,
            calm: false,
            films: (0, Vec::new()),
            film_scroll: 0.0,
            title: Cell::new(None),
            picked: BTreeSet::new(),
            picked_size: 0,
            anchor: None,
            stepped: None,
            asked: (Sort::Newest, Filter::default(), Vec::new()),
        }
    }

    fn asleep(self) -> Pane {
        let (scroll, held) = (self.goal, self.card.path.filter(|_| self.touched));
        Pane { sort: self.sort, back: self.back, ahead: self.ahead, scroll, goal: scroll, wish: held, ..Pane::new(self.place) }
    }

    fn finding(&self) -> bool {
        !self.field.is_blank() && !self.is_calm()
    }

    /// The address of this place stands there, and nobody has changed it yet.
    fn is_calm(&self) -> bool {
        self.addressing && self.calm
    }

    /// The way to this place is back where its address was. Nothing else changes.
    fn end_calm(&mut self) {
        if self.is_calm() {
            (self.field, self.addressing) = (Field::default(), false);
        }
    }

    /// What is looked for here, to keep it on the side. Only on the drives.
    fn asked(&self) -> Option<Search> {
        if !self.finding() || !self.page.sifts || self.page.from().is_some() {
            return None;
        }
        let at = match &self.place {
            Place::At(at) if self.filter.here => at.clone(),
            _ => Vec::new(),
        };
        let filter = page::Filter { here: !at.is_empty(), ..self.filter };
        Some(Search { at, typed: wide(String::from_utf16_lossy(self.field.text()).trim()), filter, sort: self.found_sort })
    }

    fn sorted_by(&self) -> Sort {
        if self.finding() { self.found_sort } else { self.sort }
    }

    /// Works the page out again.
    fn refresh(&mut self, shelf: &Arc<Shelf>, index: &Index, view: &View) {
        let by = self.sorted_by();
        let typed = self.finding().then(|| self.field.text());
        let known = self.page.age == shelf.age();
        let own = self.page.own.clone();
        let now = |row: &Row| if row.extra.is_some() { None } else if own.is_some() { Some(row.id) } else { index.now(row.id) };
        let mut anchor = self.anchor.filter(|_| known).and_then(|n| now(self.page.rows.get(n)?));
        // The hand stays on its thing, wherever that is now. Until the person chose one, it stays on the first.
        let sure = self.wish.clone().or_else(|| if known && self.touched { self.held_path(index) } else { None });
        // What was last drawn is all that is known then. The hand may have gone on since.
        let on = if sure.is_none() { self.held as isize - self.card.row as isize } else { 0 };
        let keep = sure.or_else(|| self.card.path.clone().filter(|_| self.touched));
        // On its way along the list, it also remembers what is around it.
        let asked = (by, self.filter, self.field.text().to_vec());
        let walks = known && self.asked == asked && self.wish.is_none() && self.stepped.is_some_and(|t| t.elapsed() < WALKS);
        let around: Vec<(usize, Id)> = if walks { (self.held.saturating_sub(8)..self.page.rows.len().min(self.held + 9)).filter(|&n| n != self.held).filter_map(|n| Some((n, now(&self.page.rows[n])?))).collect() } else { Vec::new() };
        self.asked = asked;
        let was = self.held;
        // Something that is gone is in no list, so it is known by where it was.
        let gone = self.gone(&[]).filter(|_| self.wish.is_none()).map(|g| (g.path.clone(), g.seen));
        // A version is known by when it was kept.
        let version = self.version().filter(|_| self.wish.is_none()).map(|v| (v.now, v.kept.saved));
        let before_this = std::mem::take(&mut self.page);
        self.page = page::make(shelf, index, view, &mut self.place, typed, by, self.filter, Some(&before_this));
        self.page.put_labels(index, view, &self.place, typed.is_some());
        self.stamp = self.stamp.wrapping_add(1).max(1);
        let shape = shape::of(self, &view.shapes);
        if shape != self.lay.shape {
            // Where the scrolling was means nothing any more. What is in the hand stays in sight.
            (self.lay.shape, self.show) = (shape, true);
        }
        self.films = Default::default();
        if shape == Shape::One {
            let list = self.page.index(index);
            self.films = (self.stamp, (0..self.page.rows.len()).filter(|&n| self.page.rows[n].extra.is_none() && !list.get(self.page.rows[n].id).is(FOLDER)).collect());
        }
        // The numbers only mean the same in the same list.
        let same = match (&own, &self.page.own) {
            (None, None) => true,
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            _ => false,
        };
        if !same {
            anchor = None;
        }
        self.anchor = anchor.and_then(|id| self.page.rows.iter().position(|r| r.id == id));
        self.recount(index);
        self.hold_again(index, keep, on);
        if let Some((path, seen)) = gone {
            let all = || self.page.rows.iter().enumerate().filter_map(|(n, r)| Some((n, self.page.extras[r.extra?].gone.as_deref()?))).filter(|(_, g)| g.path == path);
            // The same path may have gone more than once.
            if let Some(row) = all().find(|(_, g)| g.seen == seen).or_else(|| all().next()).map(|(n, _)| n) {
                self.held = row;
            }
        }
        if let Some(was) = version
            && let Some(row) = self.page.rows.iter().position(|r| r.extra.and_then(|n| self.page.extras[n].version.as_ref()).is_some_and(|v| (v.now, v.kept.saved) == was || v.now && was.0))
        {
            self.held = row;
        }
        if same && self.wish.is_none() && !around.is_empty() {
            let places: HashMap<Id, usize> = self.page.rows.iter().enumerate().map(|(n, r)| (r.id, n)).collect();
            let moved = around.iter().filter_map(|(n, id)| Some(*places.get(id)? as isize - *n as isize)).collect();
            self.held = walks_on(was, self.held, moved).min(self.page.rows.len().saturating_sub(1));
        }
        // One by one, what is shown is what is in the hand.
        if let Some(&film) = self.films.1.get(self.films.1.partition_point(|&n| n < self.held)).or(self.films.1.last()) {
            (self.held, self.touched) = (film, true);
        }
    }

    /// Puts the hand on what it should hold, if that is on the page, or so many rows further on.
    fn hold_again(&mut self, index: &Index, keep: Option<Vec<u16>>, on: isize) {
        if let Some(file) = self.page.hold.take() {
            self.wish = Some(file);
            self.touched = true;
        }
        let rows = &self.page.rows;
        let find = |path: &Vec<u16>| {
            let id = self.page.index(index).lookup(path)?;
            rows.iter().position(|r| r.id == id && r.extra.is_none())
        };
        if let Some(row) = self.wish.as_ref().and_then(find) {
            (self.held, self.wish, self.touched, self.show) = (row, None, true, true);
        } else if let Some(row) = keep.as_ref().and_then(find) {
            self.held = row.saturating_add_signed(on);
        } else if !self.touched {
            self.held = 0;
        }
        self.held = self.held.min(rows.len().saturating_sub(1));
    }

    /// Only for a page whose numbers still count.
    fn held_path(&self, index: &Index) -> Option<Vec<u16>> {
        if self.page.rows.get(self.held)?.id == TOP && self.page.extra(self.held).is_none() {
            return None;
        }
        self.row_path(index, self.held)
    }

    /// The thing in the hand as it was last drawn.
    fn card_path(&self) -> Option<Vec<u16>> {
        self.card.path.clone()
    }

    /// Where back leads to. First a search ends. Where nothing was before, it is the folder around this one.
    fn before(&mut self) -> Option<Stay> {
        let nothing = (Field::default(), Filter::default(), Sort::Best);
        if self.finding() {
            return Some(Stay { place: self.place.clone(), sort: self.sort, scroll: 0.0, held: None, search: nothing });
        }
        if let Some(stay) = self.back.pop() {
            return Some(stay);
        }
        let place = self.page.way.last()?.1.clone();
        let held = came_from(&self.place, &place);
        (place != self.place).then_some(Stay { place, sort: self.sort, scroll: 0.0, held, search: nothing })
    }

    /// What is being looked for, to find it again after coming back. An address that was typed is not a search.
    fn search(&self) -> (Field, Filter, Sort) {
        if self.finding() && page::address(self.field.text()).is_none() { (self.field.clone(), self.filter, self.found_sort) } else { (Field::default(), Filter::default(), Sort::Best) }
    }

    /// A page that was not here before starts at its top, with its first thing in the hand.
    fn start(&mut self) {
        (self.scroll, self.goal, self.held, self.wish) = (0.0, 0.0, 0, None);
        (self.touched, self.show, self.came, self.stepped, self.film_scroll) = (false, true, Instant::now(), None, 0.0);
    }

    /// Top of a row, from the top of the page.
    fn row_top(&self, row: usize) -> f32 {
        self.lay.spot(row).1
    }

    /// The person chose what is in the hand, or it is the best of what was found. Until then all that can be done is about
    /// the page itself.
    fn holds(&self) -> bool {
        (self.touched || self.finding()) && !self.page.rows.is_empty()
    }

    /// Top and height of the scroll bar's handle, on the screen.
    fn handle(&self) -> (f32, f32) {
        let tall = (self.view * self.view / self.tall.max(1.0)).max(52.0).min(self.view);
        let way = (self.tall - self.view).max(1.0);
        (self.area.y + (self.view - tall) * (self.scroll / way).clamp(0.0, 1.0), tall)
    }

    fn scroll_to(&mut self, goal: f32) {
        self.goal = goal.clamp(0.0, (self.tall - self.view).max(0.0));
    }

    /// Scrolls just far enough to see the row, and nothing at all if it is in sight.
    fn show_row(&mut self, row: usize) {
        self.show_near(row, 8.0);
    }

    /// The same for the keys: some of the next line is in sight as well, so nobody walks in the dark.
    fn show_more(&mut self, row: usize) {
        self.show_near(row, 48.0);
    }

    fn show_near(&mut self, row: usize, air: f32) {
        if self.lay.shape == Shape::One {
            return;
        }
        let (top, tall) = (self.row_top(row), self.lay.h);
        let air = air.min((self.view - tall).max(0.0) / 2.0);
        // Above the first line stand the name of the group and the title.
        let up = if self.lay.blocks.first().is_some_and(|b| b.first >= top) { 0.0 } else { top - air };
        if top - air < self.goal {
            self.scroll_to(up);
        } else if top + tall + air > self.goal + self.view {
            self.scroll_to(top + tall + air - self.view);
        }
    }
}

/// So long after its last step, the hand is still on its way along the list.
const WALKS: std::time::Duration = std::time::Duration::from_millis(500);

/// Where the hand goes on. Usually with the thing it is on. But if that was just saved and jumped to the top of the
/// list, the hand stays with the things around it, which moved by this many rows.
fn walks_on(was: usize, now: usize, mut moved: Vec<isize>) -> usize {
    if moved.is_empty() {
        return now;
    }
    moved.sort_unstable();
    let stays = was.saturating_add_signed(moved[(moved.len() - 1) / 2]);
    if now.abs_diff(stays) > 2 { stays } else { now }
}

struct Tab {
    panes: Vec<Pane>,
    active: usize,
    /// The other side, remembered while only one is shown.
    spare: Option<Pane>,
}

impl Tab {
    fn new(place: Place) -> Tab {
        Tab { panes: vec![Pane::new(place)], active: 0, spare: None }
    }

    /// Only what it takes to open it again. Its pages are gone, and every search with them.
    fn asleep(self) -> Tab {
        Tab { panes: self.panes.into_iter().map(Pane::asleep).collect(), active: self.active, spare: self.spare.map(Pane::asleep) }
    }
}

/// So many closed tabs can come back.
const SHUT: usize = 10;

struct Files {
    window: Window,
    shelf: Arc<Shelf>,
    view: View,
    pictures: Pictures,
    /// The first words of files.
    glance: glance::Glance,
    tabs: Vec<Tab>,
    tab: usize,
    /// Tabs that were closed, the last one at the end, and where each of them was.
    shut: Vec<(usize, Tab)>,
    keeper: Arc<Keeper>,
    /// Opened from another window with one thing in it. The tabs of the first one are kept, not these.
    guest: bool,
    /// How far the wheel was turned with Ctrl, for the next shape.
    pinch: f32,
    /// The other tabs are from last time, and it is not known yet whether their folders are still there.
    unsure: bool,
    look: Look,
    dark: bool,
    /// The colours of a contrast theme. They go before any look.
    contrast: Option<Contrast>,
    motion: bool,
    /// The frame shows all there is to know about a thing, instead of what is in it.
    details: bool,
    /// What is in the hand fills the window. The wheel has gone so far towards the next one.
    big: Option<f32>,
    /// What turns beside the page, and what flows on it.
    reel: reel::Reel,
    flows: speed_window::Flows,
    /// The space bar was pressed with Ctrl, so the space that comes after it is none.
    spaced: bool,
    /// The drives or the pages changed, so the pages have to be worked out again.
    stale: bool,
    /// There was a first picture.
    drawn: bool,
    /// What can be pressed, as it was drawn last. Later ones lie on top.
    spots: Vec<(Rect, Act)>,
    /// What there is to hear, and what each of it stands for.
    aloud: Heard,
    aloud_acts: Vec<Option<Act>>,
    header: f32,
    /// Which parts of the side panel are closed, how far it is scrolled, and how far it can be.
    folded: [bool; 2],
    panel: (f32, f32),
    /// What the mouse is on.
    over: Option<Act>,
    mouse: (f32, f32),
    pressed: Option<Act>,
    /// How far down in the scroll bar's handle the mouse holds it.
    grip: f32,
    /// Where the keys go.
    focus: Act,
    /// The keyboard was used last, so show where it is.
    by_keys: bool,
    active: bool,
    caret_since: Instant,
    /// The row the last click took, in case it turns out to be a double click.
    opened: Option<(usize, usize)>,
    /// Backspace or Delete is held down.
    wiping: bool,
    /// A message at the bottom.
    said: String,
    /// The same, from another thread.
    heard: Arc<Mutex<Option<String>>>,
    last_frame: Instant,
    title: Vec<u16>,
    hands: Hands,
    /// The dialog that is open, and how it stands on the screen.
    talk: Option<talk::Talk>,
    /// A photo that is being cut.
    crop: Option<crop::Crop>,
    /// The film a piece is cut out of.
    trim: Option<trim::Trim>,
    /// The pages of a PDF, instead of the list.
    book: Option<book::Book>,
    /// What it does by itself, because the person said so once.
    tidying: tidy::Tidying,
    sticks: stick::Sticks,
    autos: auto::Autos,
    secrets: secret::Secrets,
    shown: Option<talk::Shown>,
}

impl Files {
    /// Starts with the tabs from last time, and with `place` in front if there is one.
    fn new(window: Window, place: Option<Place>, guest: bool) -> Files {
        let bell: Bell = window.bell();
        let (tabs, tab) = first_tabs(tabs::load().filter(|_| !guest), place);
        let look = kept_look();
        let wishes = kept::Wishes::load();
        let (folded, heed) = (wishes.folded, !wishes.forgets);
        let first = wishes.pins.iter().filter(|p| !elsewhere::is_far(p)).cloned().collect();
        let view = View::new(wishes, move || bell.ring());
        let reach = view.elsewhere.reach();
        let mut files = Files {
            window,
            view,
            shelf: Shelf::open(None, Some(Keeping { load: kept::load, save: kept::save, first, heed, sticks: Some(Sticks { load: kept::load_stick, save: kept::save_stick }) }), move || bell.ring()),
            glance: glance::Glance::new(move || bell.ring()),
            pictures: Pictures::new(bell, reach),
            tabs,
            tab,
            shut: Vec::new(),
            keeper: Arc::new(Keeper::start()),
            guest,
            pinch: 0.0,
            unsure: true,
            look,
            dark: dark_wanted(),
            contrast: contrast_wanted(),
            motion: motion_wanted(),
            details: false,
            big: None,
            reel: reel::Reel::default(),
            flows: speed_window::Flows::default(),
            spaced: false,
            stale: true,
            drawn: false,
            spots: Vec::new(),
            aloud: Heard::default(),
            aloud_acts: Vec::new(),
            header: 112.0,
            folded,
            panel: (0.0, 0.0),
            over: None,
            mouse: (-1.0, -1.0),
            pressed: None,
            grip: 0.0,
            focus: Act::Field(0),
            by_keys: false,
            active: true,
            caret_since: Instant::now(),
            opened: None,
            wiping: false,
            said: String::new(),
            heard: Arc::default(),
            last_frame: Instant::now(),
            title: Vec::new(),
            hands: Hands::default(),
            talk: None,
            crop: None,
            trim: None,
            book: None,
            tidying: tidy::Tidying::new(),
            sticks: stick::Sticks::default(),
            autos: auto::Autos::default(),
            secrets: secret::Secrets::default(),
            shown: None,
        };
        files.view.diary.open(files.shelf.clone(), files.view.net.clone(), move || bell.ring());
        let bell = files.window.bell();
        files.view.net.open(files.shelf.clone(), move || bell.ring());
        let bell = files.window.bell();
        files.view.versions.open(files.shelf.clone(), move || bell.ring());
        if !guest {
            secret::tidy_lent();
            files.view.growth.open(files.shelf.clone());
        }
        files.arrived();
        files
    }

    fn me(&mut self) -> &mut Pane {
        let tab = &mut self.tabs[self.tab];
        &mut tab.panes[tab.active]
    }

    fn at(&self) -> usize {
        self.tabs[self.tab].active
    }

    // ---------- Going places ----------

    /// After any change of place: tell the shelf what is on the screen, so it keeps that right first.
    fn arrived(&mut self) {
        self.stale = true;
        (self.big, self.crop, self.trim, self.book) = (None, None, None, None);
        self.opened = None;
        self.said.clear();
        (self.hands.menu, self.hands.naming) = (None, None);
        self.focus = Act::Field(self.at());
        self.caret_since = Instant::now();
        self.look_again();
        self.window.redraw();
    }

    fn look_again(&mut self) {
        let index = self.shelf.index.read().unwrap();
        let mut folders = Vec::new();
        for pane in &self.tabs[self.tab].panes {
            let Place::At(at) = &pane.place else { continue };
            if elsewhere::is_far(at) {
                continue;
            }
            let folder = match index.lookup(at) {
                Some(id) if index.get(id).is(FOLDER) => at.clone(),
                Some(id) => page::path(&index, index.get(id).parent),
                None => at.clone(),
            };
            if self.shelf.is_counting() || self.shelf.is_checking() {
                let bell = self.window.bell();
                self.shelf.hurry(folder.clone(), move || bell.ring());
            }
            folders.push(folder);
        }
        drop(index);
        self.view.elsewhere.refresh();
        // Zips, phones and places far away are only read again when their page is made.
        self.stale |= self.tabs[self.tab].panes.iter().any(|p| p.place == Place::Home || elsewhere::key(&p.place).is_some());
        self.shelf.look_at(folders);
        if self.tabs[self.tab].panes.iter().any(|p| p.place == Place::Home) {
            self.shelf.look_at_drives(); // how much is free
        }
    }

    /// Remembers the tabs for the next start.
    fn keep_tabs(&self, anyway: bool) {
        if self.guest {
            return;
        }
        let drives = self.shelf.drives();
        let stays = |path: &[u16]| drives.iter().any(|d| !d.can_leave && path.starts_with(&[d.letter as u16, 58]));
        self.keeper.keep(tabs::pack(&self.tabs, self.tab, stays), anyway);
    }

    fn go(&mut self, place: Place) {
        let place = place.as_vault();
        let held = self.path_in_hand();
        let pane = self.me();
        if place == pane.place && !pane.finding() {
            (pane.field, pane.addressing) = (Field::default(), false);
            self.window.redraw();
            return;
        }
        let mut wish = None;
        if place != pane.place {
            // On the way up, the hand holds where you came from.
            wish = came_from(&pane.place, &place);
            let search = pane.search();
            let stay = Stay { place: std::mem::replace(&mut pane.place, place), sort: pane.sort, scroll: pane.goal, held, search };
            pane.back.push(stay);
            pane.ahead.clear();
            pane.filter = Filter::default();
        }
        pane.let_go();
        if pane.place == Place::JustUsed {
            pane.sort = Sort::Newest;
        }
        if let Place::Biggest(_) | Place::Twice(_) | Place::Best(_) = pane.place {
            pane.sort = Sort::Biggest;
        }
        if let Place::Hollow(_) = pane.place {
            pane.sort = Sort::Name;
        }
        if let Place::Grown(_) = pane.place {
            pane.filter.time = Some(page::Since::Week);
        }
        (pane.field, pane.addressing) = (Field::default(), false);
        pane.start();
        pane.wish = wish;
        self.arrived();
        self.knock();
    }

    /// Back to where you were, or forward again.
    fn step(&mut self, back: bool) {
        let held = self.path_in_hand();
        let pane = self.me();
        let Some(stay) = (if back { pane.before() } else { pane.ahead.pop() }) else { return };
        let search = pane.search();
        let left = Stay { place: std::mem::replace(&mut pane.place, stay.place), sort: std::mem::replace(&mut pane.sort, stay.sort), scroll: pane.goal, held, search };
        if back { pane.ahead.push(left) } else { pane.back.push(left) }
        pane.let_go();
        (pane.field, pane.filter, pane.found_sort) = stay.search;
        pane.addressing = false;
        pane.start();
        (pane.scroll, pane.goal, pane.wish) = (stay.scroll, stay.scroll, stay.held);
        self.arrived();
    }

    /// What the person chose here, to have it in the hand again after coming back.
    fn path_in_hand(&self) -> Option<Vec<u16>> {
        let pane = &self.tabs[self.tab].panes[self.at()];
        self.path_of_row(self.at(), pane.held).map(|p| p.0).filter(|_| pane.touched)
    }

    fn up(&mut self) {
        let way = &self.me().page.way;
        if let Some((_, place)) = way.last().cloned() {
            self.go(place);
        }
    }

    /// The wheel with Ctrl makes things bigger or smaller, as it does in every other app.
    fn pinch(&mut self, pane: usize, by: f32) {
        const ORDER: [Shape; 4] = [Shape::List, Shape::Tiles, Shape::Big, Shape::One];
        self.pinch = if self.pinch * by < 0.0 { by } else { self.pinch + by };
        if self.pinch.abs() < 1.0 {
            return;
        }
        let bigger = self.pinch < 0.0;
        self.pinch = 0.0;
        self.turn_to(pane);
        let now = ORDER.iter().position(|s| *s == self.me().lay.shape).unwrap_or(0);
        let next = if bigger { now + 1 } else { now.wrapping_sub(1) };
        if let Some(shape) = ORDER.get(next).filter(|s| **s != Shape::One || (self.me().page.body == page::Body::List && !matches!(self.me().place, Place::Gone(_) | Place::Happened(_) | Place::Versions(_)))) {
            self.act(Act::Shape(pane, *shape), Held::default());
        }
        self.window.redraw();
    }

    /// Takes a row in the hand. Nothing else changes.
    fn hold(&mut self, pane: usize, row: usize) {
        self.turn_to(pane);
        let me = &mut self.tabs[self.tab].panes[pane];
        if row < me.page.rows.len() {
            (me.held, me.touched, me.wish) = (row, true, None);
            me.show_row(row);
            self.focus = Act::Row(pane, row);
        }
        self.window.redraw();
    }

    /// The number a row stands for, if the page is still right about it.
    fn row_id(&self, index: &Index, pane: usize, row: usize) -> Option<Id> {
        let page = &self.tabs[self.tab].panes.get(pane)?.page;
        let row = page.rows.get(row).filter(|row| row.extra.is_none())?;
        if page.own.is_some() {
            return Some(row.id); // a list of its own never changes, there only comes a new one
        }
        (page.age == self.shelf.age()).then(|| index.now(row.id)).flatten()
    }

    fn open_row(&mut self, pane: usize, row: usize, new_tab: bool) {
        let page = &self.tabs[self.tab].panes[pane].page;
        if let Some(gone) = page.extra(row).and_then(|extra| extra.gone.as_deref()).cloned() {
            return match &gone.fate {
                diary::Now::Here(at) => self.show_folder(at.clone(), new_tab),
                diary::Now::Bin(_) | diary::Now::Net(_) => self.ask_put_back(gone),
                diary::Now::Lost => self.do_to(Do::WasIn, vec![gone.path]),
            };
        }
        if let Some(older) = page.extra(row).and_then(|extra| extra.version.as_deref()).cloned() {
            return self.open_version(older);
        }
        if let Some(extra) = page.extra(row) {
            let place = extra.place.clone();
            return if new_tab { self.open_tab(place) } else { self.go(place) };
        }
        let path = self.path_of_row(pane, row).map(|p| p.0);
        self.open_path(path.unwrap_or_default(), new_tab);
    }

    /// Goes into a folder or a zip, and opens a file in its app.
    fn open_path(&mut self, path: Vec<u16>, new_tab: bool) {
        // In a zip, on another PC or on a phone, the page knows what it is.
        if let Some(own) = self.me().page.own.clone()
            && let Some(id) = own.index.lookup(&path)
        {
            let folder = own.index.get(id).is(FOLDER);
            let zip = !folder && own.from == elsewhere::From::Net && elsewhere::is_zip(name_of(&path));
            let place = match &self.me().place {
                Place::Zip(zip, _) => Place::Zip(zip.clone(), path[(zip.len() + 1).min(path.len())..].to_vec()),
                _ if zip => Place::Zip(path.clone(), Vec::new()),
                _ => Place::At(path.clone()),
            };
            return match new_tab {
                true if folder || zip => self.open_tab(place),
                false if folder || zip => self.go(place),
                true => {}
                false => self.run(path),
            };
        }
        if elsewhere::is_far(&path) {
            return if new_tab { self.open_tab(Place::At(path)) } else { self.go(Place::At(path)) };
        }
        let shelf = self.shelf.clone();
        let (path, folder) = {
            let index = shelf.index.read().unwrap();
            let Some(id) = index.lookup(&path).filter(|_| !path.is_empty()) else {
                // It went away a moment ago. Show how it is now.
                self.stale = true;
                self.window.redraw();
                return;
            };
            let e = index.get(id);
            let mut path = page::path(&index, id);
            if e.is(FOLDER) && e.is(LINK) {
                // Go to the real place it leads to.
                match leads_to(&index.path(id)).filter(|to| index.lookup(to).is_some()) {
                    Some(to) => path = to,
                    None => {
                        return self.tell("This leads to a place that is not on your drives.");
                    }
                }
            }
            (path, e.is(FOLDER))
        };
        let place = if folder {
            Place::At(path)
        } else if elsewhere::is_zip(name_of(&path)) {
            Place::Zip(path, Vec::new())
        } else {
            return if new_tab { self.show_folder(path, true) } else { self.run(path) };
        };
        if new_tab { self.open_tab(place) } else { self.go(place) }
    }

    /// Goes to the folder something is in, with that thing in the hand.
    fn show_folder(&mut self, path: Vec<u16>, new_tab: bool) {
        let Some(up) = parent(&path) else { return };
        let place = Place::At(up.to_vec());
        if new_tab { self.open_tab(place) } else { self.go(place) }
        self.me().wish = Some(path);
        self.stale = true;
    }

    /// Opens a file in the app that belongs to it.
    fn run(&mut self, mut path: Vec<u16>) {
        if self.run_copy(&path) {
            return;
        }
        if path.last() == Some(&58) {
            path.push(92);
        }
        let (heard, bell) = (self.heard.clone(), self.window.bell());
        let name = String::from_utf16_lossy(path.rsplit(|&c| c == 92).next().unwrap_or_default());
        run_file(&path, move |worked| {
            if !worked {
                *heard.lock().unwrap() = Some(format!("Windows could not open {name}. There may be no app for it yet."));
                bell.ring();
            }
        });
    }

    /// Other apps cannot look into a zip or a phone, so they get a copy of the file. True if it is such a file.
    fn run_copy(&mut self, path: &[u16]) -> bool {
        let own = matches!(&self.me().place, Place::Zip(zip, _) if is_in(path, zip));
        let mut lent = None;
        if let Place::Zip(zip, _) = &self.pane().place
            && own
        {
            let asks = self.pane().page.own.as_ref().is_some_and(|o| o.asks);
            if asks {
                let at = zip.clone();
                self.ask_password(at, secret::Then::Open(path.to_vec()));
                return true;
            }
            lent = secret::Lent::new(secret::new_lent(true), zip.clone(), path.get(zip.len() + 1..).unwrap_or_default());
        }
        let into = lent.as_ref().map_or_else(|| secret::new_lent(false), |l| l.dir().to_path_buf());
        let to = wide(&into.to_string_lossy());
        let job = if elsewhere::is_phone(path) {
            let Some(real) = self.view.elsewhere.real(path) else { return false };
            Job::Fetch { what: vec![(real, name_of(path).to_vec())], into: to }
        } else if let Place::Zip(zip, _) = &self.me().place
            && own
            && path.len() > zip.len() + 1
        {
            Job::Unpack { zip: zip.clone(), what: vec![path[zip.len() + 1..].to_vec()], into: to }
        } else {
            return false;
        };
        let name = String::from_utf16_lossy(name_of(path));
        self.tell(match &lent {
            Some(lent) if lent.is_vault() => format!("Opening a copy of {name}. If you change it, it goes back into the vault when that is locked."),
            Some(_) => format!("Opening a copy of {name}. It goes away when this is locked again."),
            None => format!("Opening a copy of {name}. What you change in it stays in the copy."),
        });
        let mine = self.secrets.lent.clone();
        self.vault_used();
        let (heard, bell) = (self.heard.clone(), self.window.bell());
        std::thread::spawn(move || {
            let _ = std::fs::create_dir_all(&into);
            let done = speed_change::run(&job, &Rules::of_this_pc(), &Progress::default());
            let sorry = move |words: String| {
                *heard.lock().unwrap() = Some(words);
                bell.ring();
            };
            match done.steps.first() {
                Some(Step::Copied { to }) => {
                    mine.lock().unwrap().extend(lent);
                    run_file(to, move |worked| {
                        if !worked {
                            sorry(format!("Windows could not open {name}. There may be no app for it yet."));
                        }
                    })
                }
                _ => sorry(hands::trouble_with(&job, &done)),
            }
        });
        true
    }

    /// Opens a copy of this file under this name.
    fn run_from(&mut self, from: Vec<u16>, name: Vec<u16>) {
        let (heard, bell) = (self.heard.clone(), self.window.bell());
        std::thread::spawn(move || {
            let sorry = move |words: String| {
                *heard.lock().unwrap() = Some(words);
                bell.ring();
            };
            let into = secret::new_lent(false);
            let to = join(&wide(&into.to_string_lossy()), &name);
            let from = <std::ffi::OsString as std::os::windows::ffi::OsStringExt>::from_wide(&from);
            if std::fs::create_dir_all(&into).and_then(|()| std::fs::copy(from, <std::ffi::OsString as std::os::windows::ffi::OsStringExt>::from_wide(&to))).is_err() {
                return sorry("That version could not be copied, so nothing was opened.".into());
            }
            let name = String::from_utf16_lossy(&name);
            run_file(&to, move |worked| {
                if !worked {
                    sorry(format!("Windows could not open {name}. There may be no app for it yet."));
                }
            });
        });
    }

    fn open_tab(&mut self, place: Place) {
        self.tab += 1;
        self.tabs.insert(self.tab, Tab::new(place.as_vault()));
        self.arrived();
        self.knock();
    }

    fn show_tab(&mut self, tab: usize) {
        self.tab = tab.min(self.tabs.len() - 1);
        self.arrived();
    }

    fn shut_tab(&mut self, tab: usize) {
        if self.tabs.len() > 1 {
            let shut = self.tabs.remove(tab);
            self.shut.push((tab, shut.asleep()));
            if self.shut.len() > SHUT {
                self.shut.remove(0);
            }
            self.show_tab(if tab < self.tab { self.tab - 1 } else { self.tab });
        }
    }

    /// The tab that was closed last comes back, to where it was.
    fn reopen_tab(&mut self) {
        match self.shut.pop() {
            Some((at, tab)) => {
                self.tab = at.min(self.tabs.len());
                self.tabs.insert(self.tab, tab);
                self.arrived();
            }
            None => self.tell("No tab was closed since Speed Files was opened."),
        }
    }

    /// One side or two. The side you work in stays, the other one is remembered.
    pub fn sides(&mut self) {
        let tab = &mut self.tabs[self.tab];
        if tab.panes.len() == 2 {
            tab.spare = Some(tab.panes.remove(1 - tab.active));
            tab.active = 0;
        } else {
            tab.panes.push(tab.spare.take().unwrap_or_else(|| Pane::new(Place::Home)));
        }
        self.arrived();
    }

    fn turn_to(&mut self, pane: usize) {
        let tab = &mut self.tabs[self.tab];
        if pane < tab.panes.len() && pane != tab.active {
            tab.panes[tab.active].let_go();
            tab.active = pane;
            self.focus = Act::Field(pane);
            self.keep_tabs(false);
            self.window.redraw();
        }
    }

    // ---------- Pressing ----------

    fn spot(&self, x: f32, y: f32) -> Option<Act> {
        // Of a menu that was just closed nothing is left to press.
        let there = |act: &Act| self.hands.menu.is_some() || !matches!(act, Act::Menu | Act::Item(_));
        self.spots.iter().rev().find(|(r, act)| r.has(x, y) && there(act)).map(|s| s.1)
    }

    /// Which pane something belongs to.
    fn pane_of(act: Act) -> Option<usize> {
        match act {
            Act::Field(p) | Act::Way(p, _) | Act::Sort(p, _) | Act::Shape(p, _) | Act::Check(p, _) | Act::Find(p) | Act::Address(p) | Act::Sift(p, _) | Act::Row(p, _) | Act::Open(p) | Act::Place(p, _) | Act::Day(p, _) | Act::For(p, _) | Act::To(p, _) | Act::Bar(p) | Act::Look(p) | Act::Slide(p) | Act::Pane(p) | Act::Big(p) | Act::Next(p, _) => Some(p),
            _ => None,
        }
    }

    fn act(&mut self, act: Act, held: Held) {
        if let Some(pane) = Files::pane_of(act) {
            self.turn_to(pane);
        }
        match act {
            Act::Field(_) | Act::Bar(_) | Act::Slide(_) | Act::Panel | Act::Said | Act::Name | Act::Sheet | Act::Rail | Act::Frame => {}
            Act::Secret(_) => (self.focus, self.caret_since) = (act, Instant::now()),
            // A press beside it closes what only tells something. A question wants an answer.
            Act::Around if self.hands.ask.is_some() => {}
            Act::Around => self.end_talk(),
            Act::Pane(_) if self.big.is_some() => {}
            Act::Pane(_) => {
                let me = self.me();
                me.let_go();
                me.touched = false;
                me.end_calm();
            }
            Act::Back => self.step(true),
            Act::Forward => self.step(false),
            Act::Up => self.up(),
            Act::Fold(n) => {
                self.folded[n] = !self.folded[n];
                self.keep_wishes();
            }
            Act::Find(at) => {
                let me = self.me();
                me.end_calm();
                if std::mem::take(&mut me.addressing) {
                    me.field = Field::default();
                    self.typed_over();
                }
                self.focus = Act::Field(at);
                self.caret_since = Instant::now();
            }
            Act::Address(at) => {
                // From a search it goes back to the place first.
                if self.me().finding() {
                    self.end_find();
                }
                let me = self.me();
                me.end_calm();
                let address = me.address().unwrap_or_default();
                me.field.put(&address);
                me.field.mark_all();
                (me.addressing, me.calm) = (true, true);
                (self.focus, self.caret_since) = (Act::Field(at), Instant::now());
                self.said.clear();
            }
            Act::Check(pane, row) => self.click_row(pane, row, Held { ctrl: true, ..held }),
            Act::Look(_) if self.big.is_some() => {}
            Act::Look(at) | Act::Big(at) if self.big.is_none() && self.can_be_big() && !self.me().holds() => {
                // The place itself is in the frame. Its first thing comes in while it grows.
                let held = self.me().held;
                self.hold(at, held);
                self.big = Some(0.0);
            }
            Act::Look(_) | Act::Big(_) => self.big = if self.big.is_some() { None } else { self.can_be_big().then_some(0.0) },
            Act::Next(_, on) => self.big_step(if on { 1 } else { -1 }),
            Act::Sift(pane, which) => {
                if let Some(at) = self.under(act) {
                    self.open_choice(pane, which, at);
                }
            }
            Act::Day(pane, _) => {
                if let Some(at) = self.under(act) {
                    self.open_days(pane, at);
                }
            }
            Act::Looks => {
                if let Some(at) = self.under(act) {
                    self.open_looks(at);
                }
            }
            Act::Open(pane) => self.open_row(pane, self.tabs[self.tab].panes[pane].held, held.ctrl),
            Act::Place(_, n) => {
                if let Some(spot) = self.me().page.spots.get(n).cloned() {
                    if held.ctrl { self.open_tab(spot.place) } else { self.go(spot.place) }
                    if let Some(search) = spot.search {
                        self.look_for(&search);
                    }
                }
            }
            Act::To(pane, Do::More) => {
                let row = self.tabs[self.tab].panes[pane].held;
                if let Some(at) = self.under(act) {
                    self.open_menu(pane, Some(row), at);
                }
            }
            Act::To(pane, Do::Others) => {
                self.focus = Act::Row(pane, self.tabs[self.tab].panes[pane].held);
                if let Some(at) = self.under(act) {
                    let what = self.in_hand();
                    self.open_others(what, at);
                }
            }
            Act::To(pane, what) => {
                self.focus = Act::Row(pane, self.tabs[self.tab].panes[pane].held);
                // While one thing fills the window it is about that one, whatever is picked behind it.
                let shown = self.me().card.path.clone();
                match shown.filter(|_| self.big.is_some()) {
                    Some(path) => self.do_to(what, vec![path]),
                    None => self.do_in_hand(what),
                }
            }
            Act::EndFind => {
                self.end_find();
            }
            Act::Do(what) | Act::For(_, what) => self.do_it(what),
            Act::Item(i) => self.menu_item(i),
            Act::Menu => self.hands.menu = None,
            Act::Way(_, step) => {
                if let Some((_, place)) = self.me().page.way.get(step).cloned() {
                    if held.ctrl { self.open_tab(place) } else { self.go(place) }
                }
            }
            Act::Sort(_, by) => {
                let pane = self.me();
                // The one it is sorted by already turns round.
                let now = pane.sorted_by();
                let by = if now.base() == by { now.turned() } else { by };
                if pane.finding() { pane.found_sort = by } else { pane.sort = by }
                pane.start();
                pane.anchor = None;
                self.stale = true;
            }
            Act::Shape(_, shape) if shape == self.me().lay.shape => {}
            Act::Shape(_, shape) => {
                let key = shape::key(self.me());
                shape::choose(&mut self.view.shapes, key, shape);
                self.keep_wishes();
                self.me().show = true;
                self.stale = true;
            }
            Act::Row(pane, row) => self.open_row(pane, row, held.ctrl),
            Act::NewTab => self.open_tab(Place::Home),
            Act::Tab(tab) => self.show_tab(tab),
            Act::Shut(tab) => self.shut_tab(tab),
            Act::Sides => self.sides(),
            Act::Other => self.turn_to(1 - self.at()),
            Act::JustUsed => self.go(Place::JustUsed),
            Act::Quiet => self.said.clear(),
            Act::Minimise => self.window.minimise(),
            Act::Maximise => self.window.maximise(),
            Act::Close => self.window.close(),
        }
        self.window.redraw();
    }

    /// Where a menu opens that belongs to this button.
    fn under(&self, act: Act) -> Option<(f32, f32)> {
        self.spots.iter().find(|s| s.1 == act).map(|(r, _)| (r.x - 12.0, r.bottom() - 6.0))
    }

    fn set_look(&mut self, look: Look) {
        self.look = look;
        keep_look(look);
        self.window.redraw();
    }

    /// What is under the mouse now. Also asked after scrolling, when the page moved and the mouse did not.
    fn hover(&mut self) {
        let over = self.spot(self.mouse.0, self.mouse.1);
        if over != self.over {
            self.over = over;
            self.window.redraw();
        }
        if let (Some(menu), Some(Act::Item(i))) = (&mut self.hands.menu, over) {
            menu.on = Some(i);
        }
        self.window.point(match over {
            _ if self.hands.drag.is_some() => Pointer::Arrow,
            Some(Act::Frame) => match (&self.crop, &self.trim, &self.book) {
                (Some(crop), ..) => crop.pointer(self.mouse.0, self.mouse.1),
                (_, Some(trim), _) => trim.pointer(self.mouse.0, self.mouse.1),
                (.., Some(book)) => book.pointer(self.mouse.0, self.mouse.1),
                _ => Pointer::Arrow,
            },
            Some(Act::Field(_) | Act::Address(_) | Act::Find(_) | Act::Name | Act::Secret(_)) => Pointer::Text,
            Some(Act::Pane(_) | Act::Panel | Act::Row(..) | Act::Said | Act::Menu | Act::Bar(_) | Act::Look(_) | Act::Slide(_) | Act::Sheet | Act::Around | Act::Rail | Act::Minimise | Act::Maximise | Act::Close) | None => Pointer::Arrow,
            _ => Pointer::Hand,
        });
    }

    fn down(&mut self, x: f32, y: f32, button: Button, twice: bool, held: Held) {
        self.by_keys = false;
        let mut spot = self.spot(x, y);
        if self.is_talking() {
            if button == Button::Left {
                self.window.hold_mouse();
                self.pressed = spot;
                if spot == Some(Act::Rail) {
                    self.grip = self.talk_grip(y);
                    self.talk_drag(y);
                }
                if let Some(act @ Act::Secret(_)) = spot {
                    (self.focus, self.grip) = (act, if twice { f32::NAN } else { x });
                    self.talk_mark(x, y, held.shift, twice);
                }
                self.window.redraw();
            }
            return;
        }
        if self.hands.menu.is_some() {
            if button == Button::Left && matches!(spot, Some(Act::Item(_))) {
                self.window.hold_mouse();
                self.pressed = spot;
                return;
            }
            if button == Button::Right && matches!(spot, Some(Act::Item(_))) {
                return; // a line of the menu is not what is under it
            }
            // A click next to the menu only closes it.
            self.hands.menu = None;
            self.window.redraw();
            if button != Button::Right {
                return;
            }
            spot = self.spot(x, y);
        }
        if button == Button::Right && spot == Some(Act::Name) {
            return self.open_words_menu((x, y));
        }
        if let Some(naming) = &mut self.hands.naming {
            if button == Button::Left
                && spot == Some(Act::Name)
                && let Some((words, left, top)) = &naming.words
            {
                naming.field.go_to(words.nearest(x - left, y - top), held.shift);
                if twice {
                    naming.field.mark_all();
                }
                self.grip = if twice { f32::NAN } else { x };
                self.window.hold_mouse();
                self.pressed = spot;
                self.caret_since = Instant::now();
                self.window.redraw();
                return;
            }
            self.keep_name();
            if self.hands.naming.is_some() {
                return; // it cannot be called that, and the bar at the bottom says why
            }
        }
        match button {
            Button::Right => {
                match spot {
                    Some(Act::Row(pane, row) | Act::Check(pane, row)) => self.open_menu(pane, Some(row), (x, y)),
                    Some(Act::Open(pane) | Act::Look(pane) | Act::Big(pane)) => self.open_menu(pane, Some(self.tabs[self.tab].panes[pane].held), (x, y)),
                    Some(Act::Pane(pane)) if self.big.is_some() => self.open_menu(pane, Some(self.tabs[self.tab].panes[pane].held), (x, y)),
                    Some(Act::Place(pane, n)) => self.open_place_menu(pane, n, (x, y)),
                    Some(Act::Tab(_) | Act::Shut(_) | Act::NewTab) => self.open_tab_menu((x, y)),
                    Some(Act::Pane(pane) | Act::Day(pane, _)) => self.open_menu(pane, None, (x, y)),
                    Some(Act::Field(pane) | Act::Find(pane)) => {
                        self.turn_to(pane);
                        if spot == Some(Act::Find(pane)) {
                            self.act(Act::Find(pane), held);
                        }
                        self.focus = Act::Field(pane);
                        self.open_words_menu((x, y));
                    }
                    Some(Act::Address(pane)) => self.open_way_menu(pane, None, (x, y)),
                    Some(Act::Way(pane, step)) => self.open_way_menu(pane, Some(step), (x, y)),
                    Some(Act::Back | Act::Forward) => self.open_been(spot == Some(Act::Back), (x, y)),
                    _ => {}
                }
                return;
            }
            Button::Back => return self.step(true),
            Button::Forward => return self.step(false),
            Button::Middle => {
                match spot {
                    Some(Act::Row(pane, row)) => {
                        self.turn_to(pane);
                        self.open_row(pane, row, true);
                    }
                    Some(act @ (Act::Place(..) | Act::Way(..))) => self.act(act, Held { ctrl: true, ..held }),
                    Some(Act::Tab(tab)) => self.shut_tab(tab),
                    _ => {}
                }
                return;
            }
            Button::Left => {}
        }
        if twice {
            // The first click took a row in the hand, the second one means: open it. The list may have moved a little
            // since then, so it is the row of the first click, not the one that is under the mouse now.
            if let Some((pane, row)) = self.opened.take() {
                self.open_row(pane, row, held.ctrl);
                return;
            }
            // After any other first click, the second must not press what came up under the mouse.
            if matches!(spot, Some(Act::Open(_))) || (!matches!(spot, Some(Act::Field(_) | Act::Back | Act::Forward | Act::Up)) && self.me().came.elapsed().as_millis() < 700) {
                return;
            }
        }
        self.window.hold_mouse();
        self.pressed = spot;
        self.window.redraw();
        match spot {
            Some(Act::Row(..)) => self.may_drag((x, y)),
            Some(Act::Frame) => {
                if let Some(crop) = &mut self.crop {
                    crop.down(x, y);
                } else if let Some(trim) = &mut self.trim {
                    trim.down(x, y);
                } else if let Some(book) = &mut self.book {
                    book.down(x, y);
                }
            }
            Some(Act::Bar(pane)) => {
                self.turn_to(pane);
                let (top, tall) = self.me().handle();
                self.grip = if y >= top && y < top + tall { y - top } else { tall / 2.0 };
                self.drag_bar(pane, y);
            }
            Some(Act::Slide(pane)) => self.slide_down(pane, y),
            Some(Act::Field(pane)) => {
                self.turn_to(pane);
                self.focus = Act::Field(pane);
                self.caret_since = Instant::now();
                self.grip = if twice { f32::NAN } else { x };
                let me = self.me();
                if let Some((words, left, top)) = me.title.take() {
                    let at = if me.field.is_empty() { 0 } else { words.nearest(x - left, y - top) };
                    me.field.go_to(at, held.shift);
                    if twice {
                        me.field.mark_all();
                    }
                }
                self.window.redraw();
            }
            _ => {}
        }
    }

    fn drag_bar(&mut self, pane: usize, y: f32) {
        let grip = self.grip;
        let pane = &mut self.tabs[self.tab].panes[pane];
        let (_, tall) = pane.handle();
        let part = (y - grip - pane.area.y) / (pane.view - tall).max(1.0);
        pane.scroll_to(part * (pane.tall - pane.view));
        pane.scroll = pane.goal; // it stays under the hand
        self.window.redraw();
    }

    /// The mouse goes over words while its button is down, so they are marked from where it went down.
    fn mark_to(&mut self, x: f32, y: f32) {
        // A hand that shakes a little marks nothing, and two clicks have marked everything already.
        let far = (x - self.grip).abs() > 3.0;
        if !far {
            return;
        }
        self.grip = f32::INFINITY;
        if self.pressed == Some(Act::Name) {
            if let Some(naming) = &mut self.hands.naming
                && let Some((words, left, top)) = &naming.words
            {
                naming.field.go_to(words.nearest(x - left, y - top), true);
            }
        } else {
            let me = self.me();
            if let Some((words, left, top)) = me.title.take() {
                if !me.field.is_empty() {
                    me.field.go_to(words.nearest(x - left, y - top), true);
                }
                me.title.set(Some((words, left, top)));
            }
        }
        self.caret_since = Instant::now();
        self.window.redraw();
    }

    // ---------- Keys ----------

    fn typed_over(&mut self) {
        let pane = self.me();
        pane.calm = false;
        pane.start();
        pane.found_sort = Sort::Best;
        self.focus = Act::Field(self.at());
        self.caret_since = Instant::now();
        self.said.clear();
        self.stale = true;
        self.window.redraw();
    }

    /// Looks for the same as when it was kept.
    fn look_for(&mut self, search: &Search) {
        let pane = self.me();
        pane.addressing = false;
        pane.field.put(&search.typed);
        pane.filter = search.filter;
        self.typed_over();
        self.me().found_sort = search.sort;
    }

    /// Ends the search, or the typing of an address.
    fn end_find(&mut self) {
        if self.me().is_calm() {
            self.me().end_calm();
            self.focus = Act::Field(self.at());
            return self.window.redraw();
        }
        let me = self.me();
        (me.field, me.addressing) = (Field::default(), false);
        self.typed_over();
    }

    /// Moves the hand by so many things, or by so many lines. Above the first line is the place to type.
    fn row_step(&mut self, by: isize, lines: bool) {
        let at = self.at();
        let me = self.me();
        let rows = me.page.rows.len();
        if rows == 0 {
            return;
        }
        let on = me.held.min(rows - 1);
        let to = if me.lay.shape == Shape::One {
            let films = &me.films.1;
            let n = films.partition_point(|&f| f < on);
            films.get(if me.touched { n.saturating_add_signed(by) } else { n }.min(films.len().saturating_sub(1))).copied()
        } else if !me.touched && by > 0 && !matches!(by, 1_000_000_000) {
            Some(on) // nothing was in the hand yet, so the first step takes the first thing
        } else if lines {
            me.lay.line_step(on, by).filter(|_| me.touched)
        } else if by < 0 && (on == 0 || !me.touched) {
            None
        } else {
            Some(on.saturating_add_signed(by).min(rows - 1))
        };
        let Some(to) = to else {
            me.scroll_to(0.0);
            self.focus = Act::Field(at);
            return self.window.redraw();
        };
        (me.held, me.touched, me.wish) = (to, true, None);
        me.stepped = Some(Instant::now());
        me.show_more(to);
        self.focus = Act::Row(at, to);
        self.window.redraw();
    }

    fn tab_step(&mut self, back: bool) {
        // Every button on the screen, in the order it is drawn. Rows belong to the arrow keys, and count as one.
        let mut stops: Vec<Act> = Vec::new();
        for &(_, act) in &self.spots {
            // Enter opens what is in the hand, so its own button is no stop.
            let skip = matches!(act, Act::Open(_) | Act::Check(..) | Act::Panel | Act::Said | Act::Bar(_) | Act::Slide(_) | Act::Pane(_) | Act::Minimise | Act::Maximise | Act::Close) || (matches!(act, Act::Row(..)) && stops.last().is_some_and(|a| matches!(a, Act::Row(..))));
            if !skip && !stops.contains(&act) {
                stops.push(act);
            }
        }
        if stops.is_empty() {
            return;
        }
        let same = |a: &Act| *a == self.focus || matches!((a, self.focus), (Act::Row(p, _), Act::Row(q, _)) if *p == q);
        let to = match stops.iter().position(same) {
            Some(i) => (i + if back { stops.len() - 1 } else { 1 }) % stops.len(),
            None => 0,
        };
        self.focus = stops[to];
        if let Some(pane) = Files::pane_of(self.focus) {
            self.tabs[self.tab].active = pane;
            if matches!(self.focus, Act::Row(..)) {
                let me = &mut self.tabs[self.tab].panes[pane];
                me.show_row(me.held);
                self.focus = Act::Row(pane, me.held);
            }
        }
        self.window.redraw();
    }

    /// A click takes a row in the hand, and a double click opens it. With Ctrl or Shift, or while picking, it picks.
    fn click_row(&mut self, pane: usize, row: usize, held: Held) {
        let me = &mut self.tabs[self.tab].panes[pane];
        if me.can_pick(row) && (held.shift || held.ctrl || me.picking) {
            // What was in the hand counts as the first one, as people are used to.
            if me.picked.is_empty() && me.touched && !me.picking && me.can_pick(me.held) && me.held != row {
                if held.shift {
                    me.anchor = Some(me.held);
                } else {
                    let first = me.held;
                    self.pick(pane, first, false);
                }
            }
            self.pick(pane, row, held.shift);
            self.hold(pane, row);
        } else {
            me.let_go();
            self.hold(pane, row);
            self.opened = Some((pane, row));
        }
    }

    /// While a name is being changed, all keys belong to it.
    fn name_key(&mut self, k: u16, held: Held) {
        let window = self.window;
        if k == key::MENU {
            if let Some((r, _)) = self.spots.iter().find(|s| s.1 == Act::Name) {
                self.open_words_menu((r.x, r.bottom()));
            }
            return;
        }
        self.caret_since = Instant::now();
        self.window.redraw();
        let Some(naming) = &mut self.hands.naming else { return };
        match (k, held.ctrl) {
            (key::ENTER | key::TAB, _) => self.keep_name(),
            (key::ESCAPE, _) => {
                self.hands.naming = None;
                self.said.clear();
            }
            (key::F2, _) => {
                // Between the name without its ending, and all of it.
                let end = naming.stem();
                if naming.field.marked() == (0..end) {
                    naming.field.mark_all();
                } else {
                    naming.field.go_to(0, false);
                    naming.field.go_to(end, true);
                }
            }
            (0x56, true) => self.name_typed(page::first_line(&paste_text(window))),
            _ => {
                if edit_words(window, &mut naming.field, k, held) {
                    self.said.clear();
                }
            }
        }
    }

    /// Moves the hand, and with Shift picks everything on the way.
    fn move_light(&mut self, by: isize, lines: bool, held: Held) {
        let from = self.me().held;
        if !held.shift {
            self.me().anchor = None;
        }
        self.row_step(by, lines);
        if held.shift {
            self.stretch(Some(from));
        }
    }

    fn can_be_big(&self) -> bool {
        !self.tabs[self.tab].panes[self.at()].page.rows.is_empty()
    }

    /// The next thing while one fills the window. At both ends it stays.
    fn big_step(&mut self, by: isize) {
        let me = self.me();
        // With nothing in the hand, the first step takes the first thing.
        let by = if me.holds() { by } else { 0 };
        let to = me.held.saturating_add_signed(by).min(me.page.rows.len().saturating_sub(1));
        me.let_go();
        self.hold(self.at(), to);
        self.me().show = true;
        self.window.redraw();
    }

    /// The keys while one thing fills the window. False if this key does what it always does.
    fn big_key(&mut self, k: u16, held: Held) -> bool {
        if held.alt || held.ctrl {
            return false;
        }
        let at = self.at();
        let reads = self.me().read.is_on();
        match k {
            key::ESCAPE | key::BACKSPACE => self.big = None,
            key::UP | key::DOWN | key::PAGE_UP | key::PAGE_DOWN | key::HOME | key::END if reads => return self.read_key(at, k, held),
            key::LEFT | key::UP | key::PAGE_UP => self.big_step(-1),
            key::RIGHT | key::DOWN | key::PAGE_DOWN => self.big_step(1),
            key::HOME => self.big_step(isize::MIN),
            key::END => self.big_step(isize::MAX),
            key::ENTER if !matches!(self.focus, Act::Next(..) | Act::Big(_) | Act::To(..)) => {
                self.act(Act::Open(at), held);
            }
            key::F2 | key::MENU | key::F6 => {
                self.big = None;
                return false;
            }
            _ => return false,
        }
        true
    }

    fn key(&mut self, k: u16, held: Held) {
        if held.ctrl && held.alt && matches!(k, 0x30..=0x5A) {
            return; // with AltGr it is a letter that is being typed, such as ł
        }
        // The old keys for copying and pasting.
        let (k, held) = match (k, held.ctrl, held.shift) {
            (key::INSERT, false, true) => (0x56, Held { ctrl: true, shift: false, ..held }),
            (key::INSERT, true, false) => (0x43, held),
            _ => (k, held),
        };
        // Held down, these clear the words and stop there. Only the next press goes back or deletes a file.
        let again = matches!(k, key::BACKSPACE | key::DELETE) && std::mem::replace(&mut self.wiping, true);
        if self.is_talking() {
            return self.talk_key(k, held);
        }
        if self.hands.menu.is_some() {
            self.by_keys = true;
            return self.menu_key(k);
        }
        if self.hands.naming.is_some() {
            return self.name_key(k, held);
        }
        let typing = matches!(self.focus, Act::Field(_));
        let empty = self.me().field.is_empty();
        let lay = &self.me().lay;
        // Where things stand next to each other, the arrows go to all four sides.
        let aside = (lay.cols > 1 || lay.shape == Shape::One) && (!typing || empty) && !held.ctrl;
        let page = ((self.me().view / self.me().lay.gap.max(1.0)) as isize - 1).max(1);
        if !matches!(k, 0x10..=0x12) {
            self.by_keys = true;
        }
        self.caret_since = Instant::now();
        self.window.redraw();
        self.spaced = false;
        if self.crop.is_some() && self.crop_key(k, held) || self.trim.is_some() && self.trim_key(k, held) || self.book.is_some() && self.book_key(k, held) {
            return;
        }
        if self.big.is_some() && self.hands.ask.is_none() && self.big_key(k, held) {
            return;
        }
        if let Act::Look(pane) = self.focus && self.read_key(pane, k, held) {
            return;
        }
        match (k, held.ctrl) {
            (key::PAGE_UP | key::PAGE_DOWN, _) if held.alt => {
                self.read_page(self.at(), k == key::PAGE_UP);
            }
            (key::ESCAPE, _) => {
                if self.let_go_of_one() {
                } else if !empty || self.me().addressing {
                    self.end_find();
                } else if !self.said.is_empty() {
                    self.said.clear();
                } else if self.hands.carry.take().is_some() {
                } else if self.window.covers_all() {
                    self.window.cover_all();
                } else if !self.me().back.is_empty() {
                    self.step(true);
                }
            }
            (key::LEFT, _) if held.alt => self.step(true),
            (key::RIGHT, _) if held.alt => self.step(false),
            (key::UP, _) if held.alt => self.up(),
            (key::TAB, false) => self.tab_step(held.shift),
            (key::TAB, true) => {
                let n = self.tabs.len();
                self.show_tab((self.tab + if held.shift { n - 1 } else { 1 }) % n);
            }
            (key::ENTER, false) if held.alt => self.do_it(Do::Details),
            (key::ENTER, _) => match self.focus {
                Act::Field(_) if self.tabs[self.tab].panes[self.at()].is_calm() => self.end_find(), // it is this place already
                Act::Field(_) if empty && self.pane().page.own.as_ref().is_some_and(|o| o.asks && o.trouble.is_some()) => self.do_it(Do::Unlock),
                Act::Field(pane) => {
                    if !empty {
                        // What was typed last may not have been drawn yet.
                        let shelf = self.shelf.clone();
                        let tab = &mut self.tabs[self.tab];
                        let me = &mut tab.panes[tab.active];
                        me.refresh(&shelf, &shelf.index.read().unwrap(), &self.view);
                        match me.page.address.clone() {
                            Some(place) => return self.go(place),
                            None => self.stale = true,
                        }
                    }
                    let me = self.me();
                    if !me.page.rows.is_empty() {
                        let row = me.held;
                        self.act(Act::Row(pane, row), held);
                    }
                }
                focus => self.act(focus, held),
            },
            (0x4C, true) | (key::F4, false) => self.act(Act::Address(self.at()), held), // L
            (0x44, false) if held.alt => self.act(Act::Address(self.at()), held), // D
            (0x46 | 0x45, true) | (key::F3, _) => {
                // F and E
                self.act(Act::Find(self.at()), held);
                self.me().field.mark_all();
            }
            (0x31..=0x39, true) => {
                // The tabs by their number, and 9 is always the last one.
                let n = (k - 0x31) as usize;
                let last = self.tabs.len() - 1;
                if n == 8 || n <= last {
                    self.show_tab(n.min(last));
                }
            }
            (key::UP, _) => self.move_light(-1, true, held),
            (key::DOWN, _) => self.move_light(1, true, held),
            (key::LEFT, _) if aside => self.move_light(-1, false, held),
            (key::RIGHT, _) if aside => self.move_light(1, false, held),
            (key::PAGE_UP, _) => self.move_light(-page, true, held),
            (key::PAGE_DOWN, _) => self.move_light(page, true, held),
            (key::HOME, _) if !typing || empty => self.move_light(-1_000_000_000, false, held),
            (key::END, _) if !typing || empty => self.move_light(1_000_000_000, false, held),
            (key::MENU, _) => self.menu_by_key(),
            (key::F10, _) if held.shift => self.menu_by_key(),
            (key::F2, _) => self.do_it(Do::Rename),
            // While there are words to delete, or an address is typed, this key never touches a file.
            (key::DELETE, _) if again && !typing => {}
            (key::DELETE, _) if !again && (!typing || !self.me().picked.is_empty() && !self.me().addressing && !self.me().field.has_after()) => self.do_it(Do::Delete),
            (0x41, true) if held.shift && !(typing && self.me().addressing) => self.do_it(Do::PickRest), // A
            (0x41, true) if !typing || empty && !self.me().addressing => self.do_it(Do::PickAll), // A
            (0x43, true) if held.shift => self.do_it(Do::CopyPath), // C
            (0x43 | 0x58, true) if self.me().field.marked().is_empty() && !(typing && self.me().addressing) => self.take(k == 0x43), // C and X
            (0x48, true) => self.do_it(Do::Hidden(!self.view.hidden)), // H
            (0x56, true) if (!typing || empty && !self.me().addressing) && self.has_something_to_put() => self.put(), // V
            (0x5A | 0x59, true) if typing && self.me().addressing => {} // nobody means a file with it there
            (0x5A, true) => self.do_it(if held.shift { Do::Redo } else { Do::Undo }), // Z
            (0x59, true) => self.do_it(Do::Redo), // Y
            (0x4E, true) => self.do_it(if held.shift { Do::NewFolder } else { Do::NewWindow }), // N
            (key::F11, _) => self.window.cover_all(),
            (0x50, true) => self.do_it(Do::Print), // P
            (0x52, true) => self.do_it(Do::Turn(if held.shift { Way::Left } else { Way::Right })), // R
            (key::BACKSPACE, _) if empty => {
                if !again && !self.me().addressing {
                    self.step(true);
                }
            }
            (key::F6, _) if self.tabs[self.tab].panes.len() == 2 => self.turn_to(1 - self.at()),
            (key::F5, _) => {
                self.view.elsewhere.refresh();
                self.view.twice.forget();
                self.view.best.forget();
                self.look_again();
                self.stale = true;
            }
            (0x20, true) => {
                // Space with Ctrl picks, as people are used to.
                self.spaced = true;
                if let Act::Row(pane, row) = self.focus && self.me().can_pick(row) {
                    self.pick(pane, row, false);
                }
            }
            (0x54, true) if held.shift => self.reopen_tab(), // T
            (0x54, true) => self.open_tab(Place::Home), // T
            (0x57, true) => {
                // W
                if self.tabs.len() > 1 { self.shut_tab(self.tab) } else { self.window.close() }
            }
            _ => self.edit(k, held),
        }
    }

    /// Keys that belong to the words being typed.
    fn edit(&mut self, k: u16, held: Held) {
        let window = self.window;
        if (k, held.ctrl) == (0x56, true) {
            return self.paste();
        }
        if edit_words(window, &mut self.me().field, k, held) {
            self.typed_over();
        }
    }

    /// Puts the words from the clipboard where they are typed. An address goes to where addresses are.
    fn paste(&mut self) {
        let text = paste_text(self.window);
        let me = self.me();
        let whole = me.field.marked().len() == me.field.text().len();
        if whole && page::address(page::first_line(&text)).is_some() {
            me.addressing = true;
        }
        me.field.put(if me.addressing { page::first_line(&text) } else { &text });
        self.typed_over();
    }

    /// The address on the clipboard, if there is one.
    fn copied_address(&self) -> Option<Vec<u16>> {
        page::address(page::first_line(&start_of_text(self.window))).map(|a| a.0)
    }

    /// Goes there. If it is a file, to the folder it is in, with the file in the hand.
    fn go_to_copied(&mut self) {
        let Some(at) = self.copied_address() else { return self.tell("There is no address on the clipboard any more.") };
        let there = {
            let index = self.shelf.index.read().unwrap();
            index.lookup(&at).map(|id| page::path(&index, id)) // as it is really written
        };
        if let Some(at) = there.or_else(|| (elsewhere::is_far(&at) || self.shelf.is_counting() || self.shelf.is_checking()).then(|| at.clone())) {
            if self.me().finding() {
                self.end_find();
            }
            if self.me().place == Place::At(at.clone()) {
                self.me().end_calm();
                return self.tell("This is the place already.");
            }
            return self.go(Place::At(at));
        }
        // It stands there with the words that say so, and can be put right.
        let me = self.me();
        me.field = Field::default();
        me.field.put(&at);
        me.addressing = true;
        self.typed_over();
    }

    fn typed(&mut self, c: u16) {
        if c < 32 || c == 127 || self.hands.menu.is_some() {
            return;
        }
        if self.is_talking() {
            if self.talk_typed(&[c]) {
                return;
            }
            // Only the space bar means something here: it presses the button.
            if c == 32 && self.shown.is_some() {
                self.act(self.focus, Held::default());
            }
            return;
        }
        if self.hands.naming.is_some() {
            return self.name_typed(&[c]);
        }
        if self.crop.is_some() || self.trim.is_some() || self.book.is_some() {
            if c == 32 && matches!(self.focus, Act::Do(_)) {
                self.act(self.focus, Held::default());
            }
            return;
        }
        // On a row, the space bar shows it big, or picks it while you are picking. On a button, it presses it.
        if c == 32 && std::mem::take(&mut self.spaced) {
            return;
        }
        if c == 32 && !matches!(self.focus, Act::Field(_)) {
            if let Act::Row(pane, row) = self.focus {
                let me = &self.tabs[self.tab].panes[pane];
                if self.big.is_none() && me.can_pick(row) && (me.picking || !me.picked.is_empty()) {
                    return self.pick(pane, row, false);
                }
                return self.act(Act::Big(pane), Held::default());
            }
            if let Act::Look(pane) = self.focus && self.big.is_none() {
                self.read_page(pane, false);
                return;
            }
            return self.act(self.focus, Held::default());
        }
        if c == 32 && self.me().field.is_empty() {
            return self.act(Act::Big(self.at()), Held::default());
        }
        self.big = None;
        self.me().field.put(&[c]);
        self.typed_over();
    }
}

// ---------- For people who hear the screen ----------

impl Files {
    /// Keeps what was just drawn, for as long as nothing else is.
    fn keep_heard(&mut self, drawn: Vec<(Option<Act>, Thing)>) {
        let things: Vec<Thing>;
        (self.aloud_acts, things) = drawn.into_iter().unzip();
        let of = |act: Act| self.aloud_acts.iter().position(|a| *a == Some(act)).map(|n| things[n].id);
        let focus = match (&self.hands.menu, &self.hands.naming) {
            _ if !self.active => None,
            (Some(menu), _) => of(menu.on.map_or(Act::Menu, Act::Item)),
            (_, Some(_)) => of(Act::Name),
            _ => of(self.focus),
        };
        // How far a job is changes all the time, and only its start is news.
        let talk = self.shown.as_ref().and_then(|_| things.iter().find(|t| t.role == Role::Dialog).map(|d| (d, self.hands.ask.is_some())));
        let news = match self.strip_says() {
            // A question is read out whole. What only tells something is read by whoever wants to.
            _ if let Some((sheet, asks)) = talk => {
                let words = things.iter().filter(|t| asks && t.inside == sheet.id && t.role == Role::Words).map(|t| &t.name[..]);
                std::iter::once(&sheet.name[..]).chain(words).collect::<Vec<_>>().join(". ")
            }
            Some(says) if says.part.is_some() => self.hands.busy.as_ref().map(|b| if b.is_paused() { format!("Paused. {}", b.words) } else { b.words.clone() }).unwrap_or_default(),
            Some(says) => says.words,
            None if self.tabs[self.tab].panes[self.at()].finding() => self.tabs[self.tab].panes[self.at()].page.about.clone(),
            None => String::new(),
        };
        self.aloud = Heard { things, focus, news };
    }

    /// What was pressed or filled in through a program that reads the screen. It does the same as the mouse and the keys.
    fn touched(&mut self, act: Act, how: Touch) {
        if !matches!(act, Act::Item(_) | Act::Menu) {
            self.hands.menu = None;
        }
        if self.hands.naming.is_some() && act != Act::Name {
            self.keep_name();
            if self.hands.naming.is_some() {
                return; // it cannot be called that
            }
        }
        self.by_keys = true;
        self.window.redraw();
        match (act, how) {
            (Act::Field(pane), Touch::Fill(words)) => {
                self.turn_to(pane);
                let me = self.me();
                me.field = Field::default();
                me.field.put(&words);
                self.typed_over();
            }
            (Act::Name, Touch::Fill(words)) => {
                if let Some(naming) = &mut self.hands.naming {
                    naming.field.mark_all();
                }
                self.name_typed(&words);
            }
            (Act::Secret(n), Touch::Fill(words)) => self.talk_filled(n, &words),
            (Act::Row(pane, row), Touch::Pick { on, only }) => {
                let Some((path, _)) = self.path_of_row(pane, row) else { return };
                if only && on {
                    self.tabs[self.tab].panes[pane].let_go();
                    return self.hold(pane, row);
                }
                if self.tabs[self.tab].panes[pane].picked.contains(&path) != on {
                    self.pick(pane, row, false);
                }
            }
            (Act::Field(_) | Act::Row(..), Touch::Focus) | (Act::Field(_), _) => {
                if let Some(pane) = Files::pane_of(act) {
                    self.turn_to(pane);
                }
                self.focus = act;
                self.caret_since = Instant::now();
                if let Act::Row(pane, row) = act {
                    self.hold(pane, row);
                }
            }
            (Act::Item(i), Touch::Focus) => {
                if let Some(menu) = &mut self.hands.menu {
                    menu.on = Some(i);
                }
            }
            (Act::Name | Act::Menu, _) => {}
            (_, Touch::Focus) => self.focus = act,
            (_, Touch::Pick { on: false, .. } | Touch::Fill(_)) => {}
            _ => self.act(act, Held::default()),
        }
    }
}

/// On the way up from `from` to `to`: the thing there that you came out of.
fn came_from(from: &Place, to: &Place) -> Option<Vec<u16>> {
    match (from, to) {
        (Place::At(from) | Place::Zip(from, _), Place::At(to)) if from.len() > to.len() && is_in(from, to) => {
            let end = from[to.len() + 1..].iter().position(|&c| c == 92).map_or(from.len(), |n| to.len() + 1 + n);
            Some(from[..end].to_vec())
        }
        (Place::Zip(zip, inside), Place::Zip(to, up)) if zip == to && inside.len() > up.len() => {
            let skip = if up.is_empty() { 0 } else { up.len() + 1 };
            let end = inside[skip..].iter().position(|&c| c == 92).map_or(inside.len(), |n| skip + n);
            Some(join(zip, &inside[..end]))
        }
        _ => None,
    }
}

/// The keys that work wherever words are typed. True if the words changed.
fn edit_words(window: Window, field: &mut Field, k: u16, held: Held) -> bool {
    match (k, held.ctrl) {
        (key::LEFT, _) => field.go(false, held.ctrl, held.shift),
        (key::RIGHT, _) => field.go(true, held.ctrl, held.shift),
        (key::HOME, _) => field.go_to(0, held.shift),
        (key::END, _) => field.go_to(usize::MAX, held.shift),
        (key::BACKSPACE, _) => {
            field.delete(false, held.ctrl);
            return true;
        }
        (key::DELETE, _) if !field.is_empty() => {
            field.delete(true, held.ctrl);
            return true;
        }
        (0x41, true) => field.mark_all(),
        (0x43 | 0x58, true) if !field.marked().is_empty() => {
            // What did not get to the clipboard must not go away here.
            if copy_text(window, &field.text()[field.marked()]) && k == 0x58 {
                field.delete(true, false);
                return true;
            }
        }
        _ => {}
    }
    false
}

impl App for Files {
    fn draw(&mut self, paint: &mut Paint) -> bool {
        if !std::mem::replace(&mut self.drawn, true) {
            // The folders are nearly there, and would push everything down if they came after the first picture.
            self.shelf.wait_for_first(Duration::from_millis(40));
        }
        let more = self.paint(paint);
        // The page may have moved under a mouse that is resting.
        if !self.by_keys && self.pressed.is_none() && self.hands.drag.is_none() && self.mouse.0 >= 0.0 {
            self.hover();
        }
        more
    }

    fn may_close(&mut self) -> bool {
        let may = self.may_close_now();
        if may {
            self.keep_tabs(true);
        }
        may
    }

    fn load_over(&mut self, load: &Load, x: f32, y: f32, held: Held) -> Fate {
        self.load_over(load, x, y, held)
    }

    fn load_gone(&mut self) {
        self.load_gone();
    }

    fn load_dropped(&mut self, load: &Load, x: f32, y: f32, held: Held) -> Fate {
        self.load_dropped(load, x, y, held)
    }

    fn taken_out(&mut self, dropped: bool) {
        self.taken_out(dropped);
    }

    fn is_busy(&self) -> bool {
        self.hands.busy.is_some()
    }

    fn heard(&self) -> Option<&Heard> {
        Some(&self.aloud)
    }

    fn touch(&mut self, thing: u64, how: Touch) -> bool {
        let act = self.aloud.things.iter().position(|t| t.id == thing).and_then(|n| self.aloud_acts[n]);
        if let Some(act) = act {
            self.touched(act, how);
        }
        act.is_some()
    }

    fn event(&mut self, event: Event) {
        if matches!(event, Event::Move { .. } | Event::Down { .. } | Event::Key { .. } | Event::Wheel { .. }) {
            self.vault_used();
        }
        self.drag_key(event);
        match event {
            Event::Move { x, y, held } => {
                if (x, y) == self.mouse {
                    return; // a mouse that rests on the page never takes the light from the keys
                }
                self.mouse = (x, y);
                if self.reel_move(x, y) {
                    return;
                }
                if self.pressed == Some(Act::Rail) {
                    self.talk_drag(y);
                } else if let Some(Act::Secret(_)) = self.pressed {
                    if (x - self.grip).abs() > 3.0 {
                        self.grip = f32::INFINITY;
                        self.talk_mark(x, y, true, false);
                    }
                } else if self.is_talking() {
                    self.by_keys = false;
                    self.hover();
                } else if let Some(Act::Bar(pane)) = self.pressed {
                    self.drag_bar(pane, y);
                } else if let (Some(Act::Frame), Some(crop)) = (self.pressed, &mut self.crop) {
                    crop.drag(x, y);
                    self.window.redraw();
                } else if let (Some(Act::Frame), Some(trim)) = (self.pressed, &mut self.trim) {
                    trim.drag(x, y);
                    self.window.redraw();
                } else if let (Some(Act::Frame), Some(book)) = (self.pressed, &mut self.book) {
                    book.drag(x, y);
                    self.window.redraw();
                } else if let Some(Act::Slide(pane)) = self.pressed {
                    self.slide(pane, y);
                } else if let Some(Act::Field(_) | Act::Name) = self.pressed {
                    self.mark_to(x, y);
                } else if !self.drag(x, y, held) {
                    self.by_keys = false;
                    self.hover();
                }
            }
            Event::Leave => {
                self.mouse = (-1.0, -1.0);
                if !self.by_keys {
                    self.over = None;
                }
                self.window.redraw();
            }
            Event::Down { x, y, button, twice, held } => {
                self.down(x, y, button, twice, held);
                self.reel_down(x, y);
            }
            Event::Up { x, y, held } => {
                let pressed = self.pressed.take();
                self.window.redraw();
                if self.reel_up() {
                    return self.hover();
                }
                if let Some(trim) = &mut self.trim {
                    trim.up();
                }
                if let Some(crop) = &mut self.crop {
                    crop.up();
                }
                if let Some(book) = &mut self.book {
                    book.up();
                }
                if self.drop_it() {
                    return;
                }
                if let Some(act) = pressed
                    && self.spot(x, y) == pressed
                {
                    self.opened = None;
                    match act {
                        Act::Row(pane, row) => self.click_row(pane, row, held),
                        Act::Do(Do::Leaf(n)) => self.leaf(n, held.shift),
                        Act::Place(..) | Act::Open(_) | Act::Way(..) => self.act(act, held),
                        act => self.act(act, Held::default()),
                    }
                }
            }
            Event::Lost => {
                self.pressed = None;
                self.reel_up();
                if let Some(trim) = &mut self.trim {
                    trim.up();
                }
                if let Some(crop) = &mut self.crop {
                    crop.up();
                }
                if let Some(book) = &mut self.book {
                    book.up();
                }
                self.drag_lost();
            }
            Event::Wheel { x, y, by, held } => {
                self.by_keys = false;
                if self.is_talking() {
                    return self.talk_wheel(by);
                }
                if self.hands.menu.is_none() && self.wheel_reads(x, y, by) {
                    return;
                }
                if self.crop.is_some() || self.trim.is_some() {
                    return;
                }
                if self.book.is_none() && self.hands.menu.is_none() && self.reel_wheel(x, y, by) {
                    return;
                }
                if let Some(book) = &mut self.book {
                    book.wheel(by);
                    return self.window.redraw();
                }
                if let Some(gone) = self.big {
                    // One click of the wheel is one thing further.
                    let gone = if gone * by < 0.0 { by } else { gone + by };
                    self.big = Some(gone.fract());
                    if gone.abs() >= 1.0 {
                        self.big_step(gone.trunc() as isize);
                    }
                    return;
                }
                if self.spots.iter().any(|(r, act)| *act == Act::Panel && r.has(x, y)) {
                    self.panel.0 = (self.panel.0 + by * 76.0).clamp(0.0, self.panel.1);
                    return self.window.redraw();
                }
                let pane = self.spots.iter().find(|(r, act)| matches!(act, Act::Pane(_)) && r.has(x, y)).and_then(|s| Files::pane_of(s.1)).unwrap_or(self.at());
                if held.ctrl {
                    return self.pinch(pane, by);
                }
                let motion = self.motion;
                if self.tabs[self.tab].panes.get(pane).is_some_and(|p| p.lay.shape == Shape::One) {
                    self.turn_to(pane);
                    return self.move_light(if by > 0.0 { 1 } else { -1 }, false, Held::default());
                }
                if let Some(pane) = self.tabs[self.tab].panes.get_mut(pane) {
                    pane.scroll_to(pane.goal + by * pane.lay.gap.max(132.0));
                    if !motion {
                        pane.scroll = pane.goal;
                    }
                }
                self.hands.menu = None;
                self.window.redraw();
            }
            Event::KeyUp { key, .. } => {
                if matches!(key, key::BACKSPACE | key::DELETE) {
                    self.wiping = false;
                }
            }
            Event::Key { key, held } => {
                self.key(key, held);
                // Whoever goes on to the list is done with the address.
                if !matches!(self.focus, Act::Field(_)) {
                    self.me().end_calm();
                }
            }
            Event::Typed(c) => self.typed(c),
            Event::Active(on) => {
                self.active = on;
                self.caret_since = Instant::now();
                if on {
                    self.look_again();
                } else {
                    (self.hands.menu, self.wiping) = (None, false);
                }
                self.window.redraw();
            }
            Event::Rang => {
                let heard = self.heard.lock().unwrap().take();
                if let Some(words) = heard {
                    self.tell(words);
                }
                self.hear();
                self.crop_heard();
                self.trim_heard();
                self.book_heard();
                self.others_heard();
                self.talk_heard();
                self.mind_vaults();
                self.name_the_app();
                self.tidy_up();
                self.meet_sticks();
                self.run_autos();
                self.stale = true;
                self.window.redraw();
            }
            Event::Woke => self.window.redraw(),
            Event::Drives => {
                self.shelf.look_at_drives();
                // It may have been a phone.
                self.view.elsewhere.refresh();
                self.stale = true;
                self.window.redraw();
            }
            Event::Settings => {
                (self.dark, self.contrast, self.motion) = (dark_wanted(), contrast_wanted(), motion_wanted());
                self.window.redraw();
            }
        }
    }

    fn part(&self, x: f32, y: f32) -> Part {
        match self.spot(x, y) {
            Some(Act::Maximise) => Part::Maximise,
            // Beside a dialog the band still moves the window. Beside a menu every click only closes it.
            None if y < self.header => Part::Bar,
            Some(Act::Around) if y < tools::BAND => Part::Bar,
            _ => Part::Inside,
        }
    }
}

// ---------- The look, kept between starts ----------

fn look_file() -> Option<std::path::PathBuf> {
    Some(std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("speed.exe").join("Speed Files look.txt"))
}

fn kept_look() -> Look {
    look_of(&look_file().and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default())
}

/// The word a look is kept by, and what it is called in the menu.
pub const LOOKS: [(&str, &str, Look); 9] = [
    ("windows", "Same as Windows", Look::Windows),
    ("sky", "Blue sky", Look::Sky),
    ("sky-light", "Light sky", Look::LightSky),
    ("field", "Green field", Look::Field),
    ("field-light", "Light field", Look::LightField),
    ("evening", "Red evening", Look::Evening),
    ("evening-light", "Light evening", Look::LightEvening),
    ("night", "Night", Look::Night),
    ("dusk", "Dusk", Look::Dusk),
];

fn look_of(text: &str) -> Look {
    if text.starts_with("light") {
        return Look::Sky; // what it was called before 0.1.7. The other looks from then are gone.
    }
    LOOKS.iter().find(|l| Some(l.0) == text.split_whitespace().next()).map_or(Look::Windows, |l| l.2)
}

fn keep_look(look: Look) {
    let Some(file) = look_file() else { return };
    // If it cannot be kept, the look still changes now.
    let _ = file.parent().map(std::fs::create_dir_all);
    let _ = std::fs::write(file, word_of(look));
}

fn word_of(look: Look) -> &'static str {
    LOOKS.iter().find(|l| l.2 == look).map_or("windows", |l| l.0)
}

#[cfg(test)]
mod look_tests {
    use super::*;

    #[test]
    fn a_look_is_kept() {
        for (_, _, look) in LOOKS {
            assert_eq!(look_of(word_of(look)), look);
        }
        assert_eq!(look_of(""), Look::Windows);
        assert_eq!(look_of("something newer"), Look::Windows);
        for gone in ["dark", "red", "red-black-3d", "red raised"] {
            assert_eq!(look_of(gone), Look::Windows);
        }
    }
}

/// The tabs from last time, if there are any. A folder that was asked for goes in front, in the tab it is in already
/// or in one of its own.
fn first_tabs(last: Option<(Vec<Tab>, usize)>, place: Option<Place>) -> (Vec<Tab>, usize) {
    let Some((mut tabs, now)) = last else { return (vec![Tab::new(place.unwrap_or(Place::Home))], 0) };
    let Some(place) = place.map(Place::as_vault) else { return (tabs, now) };
    let here = |pane: &Pane| match (&pane.place, &place) {
        (Place::At(a), Place::At(b)) => is_in(a, b) && is_in(b, a),
        // Nobody asks for these from outside, and they are never kept.
        (Place::Zip(..), _) => false,
        (a, b) => a == b,
    };
    for (n, tab) in tabs.iter_mut().enumerate() {
        if let Some(pane) = tab.panes.iter().position(here) {
            tab.active = pane;
            return (tabs, n);
        }
    }
    if let [Tab { panes, spare: None, .. }] = &tabs[..]
        && let [Pane { place: Place::Home, .. }] = &panes[..]
    {
        tabs.clear(); // an empty start, nothing worth a tab
    }
    tabs.push(Tab::new(place));
    let last = tabs.len() - 1;
    (tabs, last)
}

/// No path can start like this.
pub const NEW_WINDOW: &str = "*new";

fn main() {
    if std::env::args_os().nth(1).is_some_and(|word| word == more::WORD) {
        use std::os::windows::ffi::OsStrExt;
        return more::help(std::env::args_os().skip(2).map(|p| p.encode_wide().collect()).collect());
    }
    if std::env::args_os().nth(1).is_some_and(|word| word == past::WORD) {
        return past::help(&std::env::args_os().nth(2).unwrap_or_default().to_string_lossy());
    }
    crash::watch();
    // `speed-files C:\Some folder` starts there, and with this word before it, with nothing but that.
    let guest = std::env::args_os().nth(1).is_some_and(|word| word == NEW_WINDOW);
    let place = std::env::args_os().nth(1 + guest as usize).map(|at| {
        use std::os::windows::ffi::OsStrExt;
        let mut at: Vec<u16> = at.encode_wide().collect();
        while at.last().is_some_and(|c| [92, 47, 34].contains(c)) {
            at.pop();
        }
        Place::At(at)
    });
    let mut ours = None;
    open_window("Speed Files", [1600.0, 1000.0], [480.0, 420.0], |window| {
        let files = Files::new(window, place, guest);
        ours = Some((files.shelf.clone(), files.keeper.clone(), files.view.diary.clone(), files.view.origins.clone(), files.view.growth.clone()));
        Box::new(files)
    });
    // The window is gone by now, so nobody waits for this.
    if let Some((shelf, keeper, diary, origins, growth)) = ours {
        keeper.finish();
        origins.close(&shelf.drives());
        diary.put_away(&shelf);
        growth.note(&shelf);
        shelf.put_away();
    }
    speed_window::leave()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hand_walks_on() {
        // Nothing moved, or new things came above.
        assert_eq!((walks_on(24, 24, vec![0; 16]), walks_on(24, 29, vec![5; 16])), (24, 29));
        // The thing in the hand jumped to the top, and the ones above it moved down by one.
        assert_eq!(walks_on(24, 3, [vec![1; 8], vec![0; 8]].concat()), 24);
        // A neighbour jumped: the hand has nothing to do with that.
        assert_eq!(walks_on(24, 25, [vec![1; 8], vec![-25], vec![0; 7]].concat()), 25);
        assert_eq!(walks_on(4, 4, Vec::new()), 4);
    }

    /// A big folder that keeps changing: the list is tidied again and again, and every thing in it gets a new number.
    #[test]
    fn a_page_outlives_its_numbers() {
        struct Room(std::path::PathBuf);
        impl Drop for Room {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let room = Room(std::env::temp_dir().join(format!("speed-files-test-numbers-{}", std::process::id())));
        std::fs::create_dir(&room.0).unwrap();
        let put = |n: usize| std::fs::write(room.0.join(format!("{n}.txt")), "made up").unwrap();
        (0..1200).for_each(put);
        let at = wide(room.0.to_str().unwrap());
        let shelf = Shelf::open(Some(vec![room.0.to_str().unwrap().into()]), None, || {});
        let since = Instant::now();
        while shelf.is_counting() {
            assert!(since.elapsed().as_secs() < 60, "never done");
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let view = View::new(kept::Wishes::default(), || {});
        let mut pane = Pane::new(Place::At(at.clone()));
        shelf.look_at(vec![at.clone()]);
        pane.refresh(&shelf, &shelf.index.read().unwrap(), &view);
        let (mut times, mut n) = (0, 1200);
        while times < 3 {
            assert!(since.elapsed().as_secs() < 60, "never tidied");
            {
                let index = shelf.index.read().unwrap();
                times += (pane.page.age != shelf.age()) as usize;
                pane.refresh(&shelf, &index, &view);
                // It was made from the page before. One that knows nothing of that must be the same.
                let mut fresh = Pane::new(Place::At(at.clone()));
                fresh.sort = pane.sort;
                fresh.refresh(&shelf, &index, &view);
                let order = |pane: &Pane| pane.page.rows.iter().map(|r| r.id).collect::<Vec<_>>();
                assert!(order(&pane) == order(&fresh), "{:?}", pane.sort);
                if n % 5 == 0 {
                    pane.sort = [Sort::Name, Sort::NameBack, Sort::Newest, Sort::Oldest, Sort::Biggest, Sort::Smallest, Sort::Kind, Sort::KindBack][n / 5 % 8];
                }
                // In the hand is always the thing with the highest number, which is the first to be past the end.
                let rows = &pane.page.rows;
                (pane.held, pane.touched) = ((0..rows.len()).max_by_key(|&r| rows[r].id).unwrap(), true);
                assert!(rows.len() >= 1200 && pane.held_path(&index).unwrap().starts_with(&at));
            }
            put(n);
            n += 1;
            shelf.look_now(std::slice::from_ref(&at));
        }
    }

    #[test]
    fn only_in_here_and_the_biggest() {
        let room = std::env::temp_dir().join(format!("speed-files-test-here-{}", std::process::id()));
        for (name, bytes) in [("Big/a.jpg", 3000), ("Big/deep/b.jpg", 9000), ("Big/deep/b.txt", 10), ("Else/c.jpg", 5000), ("Else/empty.jpg", 0)] {
            std::fs::create_dir_all(room.join(name).parent().unwrap()).unwrap();
            std::fs::write(room.join(name), vec![0; bytes]).unwrap();
        }
        let shelf = Shelf::open(Some(vec![room.to_str().unwrap().into()]), None, || {});
        while shelf.is_counting() {
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let index = shelf.index.read().unwrap();
        let view = View::new(kept::Wishes::default(), || {});
        let big = wide(room.join("Big").to_str().unwrap());
        let show = |place: Place, typed: &str, filter: Filter| {
            let mut pane = Pane::new(place);
            (pane.filter, pane.sort) = (filter, Sort::Biggest);
            pane.field.put(&wide(typed));
            pane.refresh(&shelf, &index, &view);
            let mut names: Vec<String> = pane.page.rows.iter().map(|r| String::from_utf16_lossy(&page::name(&index, r.id))).collect();
            if !typed.is_empty() {
                names.sort();
            }
            (names, pane.page)
        };
        let here = Filter { here: true, ..Filter::default() };
        assert_eq!(show(Place::At(big.clone()), "*.jpg", Filter::default()).0, ["a.jpg", "b.jpg", "c.jpg", "empty.jpg"]);
        assert_eq!(show(Place::At(big.clone()), "*.jpg", here).0, ["a.jpg", "b.jpg"]);
        assert_eq!(show(Place::At(big.clone()), "c.jpg", here).0, [""; 0]);
        assert_eq!(show(Place::Biggest(Vec::new()), "", Filter::default()).0, ["b.jpg", "c.jpg", "a.jpg", "b.txt"]);
        let (names, page) = show(Place::Biggest(big.clone()), "", Filter::default());
        assert_eq!(names, ["b.jpg", "a.jpg", "b.txt"]);
        assert!(page.way.last().unwrap().1 == Place::At(big.clone()) && page.about.starts_with("The 3 files that take the most room in Big"), "{}", page.about);
        assert_eq!(show(Place::Biggest(big.clone()), "", Filter { kind: Some(page::Sought::Paper), ..Filter::default() }).0, ["b.txt"]);
        assert!(matches!(show(Place::Biggest(wide(r"Q:\gone")), "", Filter::default()).1.body, page::Body::Empty("This folder is not there any more.")));
        assert_eq!(index.deep(index.lookup(&big).unwrap(), false, 100), (3, 1, false));
        drop(index);
        std::fs::remove_dir_all(&room).unwrap();
    }

    #[test]
    fn the_other_way_round_and_addresses() {
        let room = std::env::temp_dir().join(format!("speed-files-test-turned-{}", std::process::id()));
        std::fs::create_dir_all(room.join("My folder")).unwrap();
        for (name, bytes) in [("a.txt", 3000), ("b.txt", 9000), ("c.jpg", 10), ("d.jpg", 10)] {
            std::fs::write(room.join(name), vec![0; bytes]).unwrap();
        }
        let shelf = Shelf::open(Some(vec![room.to_str().unwrap().into()]), None, || {});
        while shelf.is_counting() || shelf.is_checking() {
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let index = shelf.index.read().unwrap();
        let view = View::new(kept::Wishes::default(), || {});
        let at = wide(room.to_str().unwrap());
        let names = |pane: &Pane| pane.page.rows.iter().map(|r| String::from_utf16_lossy(&page::name(&index, r.id))).collect::<Vec<_>>();
        let mut pane = Pane::new(Place::At(at.clone()));
        let mut by = |sort: Sort| {
            pane.sort = sort;
            pane.refresh(&shelf, &index, &view);
            names(&pane)
        };
        for sort in [Sort::Name, Sort::Newest, Sort::Biggest, Sort::Kind] {
            assert!(sort.turned().turned() == sort && sort.turned().base() == sort && sort.turned().is_turned());
        }
        // Folders come first either way.
        let mut back = by(Sort::Name);
        back[1..].reverse();
        assert_eq!((by(Sort::NameBack), &back[0][..]), (back.clone(), "My folder"));
        assert_eq!(by(Sort::Biggest)[..3], ["My folder", "b.txt", "a.txt"]);
        // The same size stays in the order of the names, whichever way round.
        let small = by(Sort::Smallest);
        let place = |name: &str| small.iter().position(|n| n == name).unwrap();
        assert!(place("c.jpg") < place("d.jpg") && place("d.jpg") < place("a.txt") && place("a.txt") < place("b.txt"), "{small:?}");
        assert_eq!((&by(Sort::Kind)[0], &by(Sort::KindBack)[0]), (&"My folder".to_string(), &"My folder".to_string()));

        // The address of a place stands there, and its files stay until it is changed.
        let all = by(Sort::Name);
        pane.field.put(&at);
        (pane.addressing, pane.calm) = (true, true);
        pane.refresh(&shelf, &index, &view);
        assert!(!pane.finding() && names(&pane) == all);
        pane.calm = false;
        pane.field.put(&wide(r"\MY"));
        pane.refresh(&shelf, &index, &view);
        assert!(pane.finding() && names(&pane) == ["My folder"], "{:?}", names(&pane));

        // As other apps give it.
        let read = |text: &str| page::address(page::first_line(&wide(text))).map(|a| String::from_utf16_lossy(&a.0));
        for text in [r"C:\My folder", "\"C:\\My folder\"\r\n", "  C:/My folder  ", "file:///C:/My%20folder", "\r\nC:\\My folder\r\nD:\\more"] {
            assert_eq!(read(text).as_deref(), Some(r"C:\My folder"), "{text:?}");
        }
        assert_eq!(read(r"%SystemDrive%\My folder").map(|a| a.len()), Some(12));
        for text in ["", "plan", "https://example.com/a", "%NOBODY_HAS_THIS%\\a", "100% sure"] {
            assert_eq!(read(text), None, "{text:?}");
        }
        drop(index);
        std::fs::remove_dir_all(&room).unwrap();
    }

    #[test]
    fn files_you_have_twice() {
        let room = std::env::temp_dir().join(format!("speed-files-test-twice-{}", std::process::id()));
        for (name, says) in [("a/plan.txt", "the same plan"), ("b/plan old.txt", "the same plan"), ("b/other.txt", "another plan!"), ("a/pic.jpg", "a picture"), ("b/pic.jpg", "a picture"), ("b/pic 2.jpg", "a picture")] {
            std::fs::create_dir_all(room.join(name).parent().unwrap()).unwrap();
            std::fs::write(room.join(name), says).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let shelf = Shelf::open(Some(vec![room.to_str().unwrap().into()]), None, || {});
        let view = View::new(kept::Wishes::default(), || {});
        let mut pane = Pane::new(Place::Twice(Vec::new()));
        let show = |pane: &mut Pane| {
            let index = shelf.index.read().unwrap();
            pane.refresh(&shelf, &index, &view);
            let names: Vec<String> = pane.page.rows.iter().map(|r| String::from_utf16_lossy(&page::name(&index, r.id))).collect();
            (names, pane.page.groups.iter().map(|g| (g.name.clone(), g.from)).collect::<Vec<_>>())
        };
        let since = Instant::now();
        while !pane.page.about.ends_with("free.") {
            assert!(since.elapsed().as_secs() < 60, "never done: {}", pane.page.about);
            std::thread::sleep(std::time::Duration::from_millis(5));
            show(&mut pane);
        }
        let (names, groups) = show(&mut pane);
        assert_eq!(names, ["pic.jpg", "pic.jpg", "pic 2.jpg", "plan.txt", "plan old.txt"]);
        assert_eq!(groups, [("pic.jpg, 1 KB each".to_string(), 0), ("plan.txt, 1 KB each".to_string(), 3)]);
        assert_eq!(pane.page.about, "2 files are there more than once. With one of each, 1 KB would be free.");
        pane.filter.kind = Some(page::Sought::Photo);
        assert_eq!(show(&mut pane).0.len(), 3);
        pane.filter = Filter::default();
        // One is changed and one is gone, so nothing is there twice but the two pictures that are left.
        std::fs::write(room.join("b/plan old.txt"), "a newer  plan").unwrap();
        std::fs::remove_file(room.join("a/pic.jpg")).unwrap();
        shelf.look_now(&[wide(room.join("a").to_str().unwrap()), wide(room.join("b").to_str().unwrap())]);
        assert_eq!(show(&mut pane).0, ["pic.jpg", "pic 2.jpg"]);
        drop(shelf);
        std::fs::remove_dir_all(&room).unwrap();
    }

    #[test]
    fn which_is_the_best_one() {
        use best::tests::{rich, scene};
        let room = std::env::temp_dir().join(format!("speed-files-test-best-{}", std::process::id()));
        std::fs::create_dir_all(room.join("b")).unwrap();
        let story = "The old boat lay on the sand all winter and nobody came to look at it until the first warm day when two children found a letter under the seat and ran home with it as fast as they could";
        for (name, bytes) in [
            ("b/sea shaken.bmp", scene(1, 9, 0, 1.0)),
            ("sea.bmp", scene(1, 0, 0, 1.0)),
            ("garden.bmp", scene(2, 0, 0, 1.0)),
            ("b/story draft.rtf", rich(story)),
            ("story.rtf", rich(&format!("{story}. Their mother read it twice and then she put on her coat and went down to the harbour without a word"))),
        ] {
            std::fs::write(room.join(name), bytes).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let shelf = Shelf::open(Some(vec![room.to_str().unwrap().into()]), None, || {});
        let view = View::new(kept::Wishes::default(), || {});
        let mut pane = Pane::new(Place::Best(Vec::new()));
        let show = |pane: &mut Pane| {
            let index = shelf.index.read().unwrap();
            pane.refresh(&shelf, &index, &view);
            pane.page.rows.iter().map(|r| (String::from_utf16_lossy(&page::name(&index, r.id)), page::what(&pane.page, &index, *r), pane.page.why[&r.id].extra)).collect::<Vec<_>>()
        };
        let since = Instant::now();
        while !pane.page.about.ends_with("comes first.") {
            assert!(since.elapsed().as_secs() < 60, "never done: {}", pane.page.about);
            std::thread::sleep(std::time::Duration::from_millis(5));
            show(&mut pane);
        }
        let is = |all: &[(&str, &str, bool)]| all.iter().map(|a| (a.0.to_string(), a.1.to_string(), a.2)).collect::<Vec<_>>();
        let sea = [("sea.bmp", "Best: the sharpest", false), ("sea shaken.bmp", "Blurred", true)];
        let mut all = show(&mut pane);
        all.sort_by_key(|a| !a.0.starts_with("sea"));
        assert_eq!(all, is(&[sea[0], sea[1], ("story.rtf", "Best: newest, has it all", false), ("story draft.rtf", "The best one has it all", true)]));
        assert_eq!(pane.page.about, "There is more than one version of 1 photo and 1 document. The best one comes first.");
        let mut groups: Vec<_> = pane.page.groups.iter().map(|g| g.name.clone()).collect();
        groups.sort();
        assert_eq!(groups, ["sea.bmp, 2 photos", "story.rtf, 2 versions"]);
        pane.filter.kind = Some(page::Sought::Photo);
        assert_eq!(show(&mut pane), is(&sea));
        // The best one is gone, so there is nothing left to compare the other one with.
        std::fs::remove_file(room.join("sea.bmp")).unwrap();
        shelf.look_now(&[wide(room.to_str().unwrap())]);
        view.best.forget();
        assert!(show(&mut pane).iter().all(|a| !a.0.starts_with("sea")));
        drop(shelf);
        std::fs::remove_dir_all(&room).unwrap();
    }

    #[test]
    fn labels_and_kept_searches() {
        let room = std::env::temp_dir().join(format!("speed-files-test-labels-{}", std::process::id()));
        std::fs::create_dir_all(room.join("Work")).unwrap();
        for file in ["Work/plan.txt", "Work/other.txt", "plan b.txt"] {
            std::fs::write(room.join(file), "x").unwrap();
        }
        let at = |file: &str| wide(room.join(file).to_str().unwrap());
        let shelf = Shelf::open(Some(vec![room.to_str().unwrap().into()]), None, || {});
        while shelf.is_counting() || shelf.is_checking() {
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let index = shelf.index.read().unwrap();
        // One of them is not there any more.
        let labels = vec![(at("Work\\plan.txt"), 3), (at("Work"), 0), (at("lost.txt"), 3), (at("plan b.txt"), 3)];
        let view = View::new(kept::Wishes { labels, ..kept::Wishes::default() }, || {});
        let labels = |pane: &Pane| pane.page.rows.iter().map(|r| (String::from_utf16_lossy(&page::name(&index, r.id)), pane.page.labels.get(&r.id).copied())).collect::<Vec<_>>();
        let some = |name: &str, label: Option<u8>| (name.to_string(), label);

        let mut pane = Pane::new(Place::At(at("Work")));
        pane.sort = Sort::Name;
        pane.refresh(&shelf, &index, &view);
        assert_eq!(labels(&pane), [some("other.txt", None), some("plan.txt", Some(3))]);
        assert!(pane.asked().is_none());
        // Only the colours that are used are on the side, after everything else.
        let names: Vec<String> = pane.page.spots.iter().map(|s| String::from_utf16_lossy(&s.name)).collect();
        assert_eq!(names[names.len() - 2..], ["Red", "Green"]);

        // Found things have theirs too, and what is looked for can be kept.
        pane.field.put(&wide(" plan "));
        pane.filter.here = true;
        pane.refresh(&shelf, &index, &view);
        assert_eq!(labels(&pane), [some("plan.txt", Some(3))]);
        let asked = pane.asked().unwrap();
        assert_eq!((asked.at.clone(), asked.typed.clone(), asked.place()), (at("Work"), wide("plan"), Place::At(at("Work"))));

        let mut pane = Pane::new(Place::Label(3));
        pane.sort = Sort::Name;
        pane.refresh(&shelf, &index, &view);
        assert_eq!(labels(&pane), [some("plan b.txt", Some(3)), some("plan.txt", Some(3))]);
        drop(index);
        std::fs::remove_dir_all(&room).unwrap();
    }

    #[test]
    fn folders_with_nothing_in_them() {
        let room = std::env::temp_dir().join(format!("speed-files-test-hollow-{}", std::process::id()));
        for folder in ["Old/empty/in it/deeper", "Old/full", "Old/hides", "alone", "node_modules/none"] {
            std::fs::create_dir_all(room.join(folder)).unwrap();
        }
        std::fs::write(room.join("Old/full/a.txt"), "").unwrap();
        std::fs::write(room.join("Old/hides/secret.txt"), "x").unwrap();
        assert!(std::process::Command::new("attrib").arg("+h").arg(room.join("Old/hides/secret.txt")).status().unwrap().success());
        let shelf = Shelf::open(Some(vec![room.to_str().unwrap().into()]), None, || {});
        while shelf.is_counting() || shelf.is_checking() {
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let index = shelf.index.read().unwrap();
        for hidden in [false, true] {
            let view = View::new(kept::Wishes { hidden, ..kept::Wishes::default() }, || {});
            let show = |place: Place| {
                let mut pane = Pane::new(place);
                pane.sort = Sort::Name;
                pane.refresh(&shelf, &index, &view);
                pane.page.rows.iter().map(|r| String::from_utf16_lossy(&page::name(&index, r.id))).collect::<Vec<_>>()
            };
            assert_eq!(show(Place::Hollow(Vec::new())), ["alone", "empty"]);
            assert_eq!(show(Place::Hollow(wide(room.join("Old").to_str().unwrap()))), ["empty"]);
            // Nothing is said about the folder that was asked about itself.
            assert_eq!(show(Place::Hollow(wide(room.join("Old").join("empty").to_str().unwrap()))), ["in it"]);
        }
        drop(index);
        std::fs::remove_dir_all(&room).unwrap();
    }

    #[test]
    fn what_is_gone_is_shown() {
        use diary::{Gone, Now, Seen};
        let room = std::env::temp_dir().join(format!("speed-files-test-gone-{}", std::process::id()));
        std::fs::create_dir_all(room.join("Work")).unwrap();
        std::fs::write(room.join("Work/plan.txt"), "x").unwrap();
        let shelf = Shelf::open(Some(vec![room.to_str().unwrap().into()]), None, || {});
        while shelf.is_counting() || shelf.is_checking() {
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let at = |way: &str| wide(room.join(way).to_str().unwrap());
        let view = View::new(kept::Wishes::default(), || {});
        let index = shelf.index.read().unwrap();
        let mut pane = Pane::new(Place::Gone(Vec::new()));
        pane.refresh(&shelf, &index, &view);
        assert_eq!(pane.page.body, page::Body::Empty("Looking for what went away."));

        let bin = |way: &str| Now::Bin(speed_change::Step::Binned { from: at(way), bin: at(r"$Recycle.Bin\S\$R1.txt") });
        let day = 24 * 3600 * 10_000_000;
        let today = speed_base::windows::now();
        let gone = vec![Gone::made_up(at(r"Work\plan old.txt"), bin(r"Work\plan old.txt"), today), Gone::made_up(at(r"Else\plan.txt"), Now::Here(at(r"Work\plan.txt")), today - 40 * day), Gone::made_up(at(r"Work\draft plan.txt"), Now::Here(at(r"Work\plan.txt")), today - 40 * day), Gone::made_up(at(r"Else\list.txt"), Now::Lost, today - 41 * day)];
        view.diary.show(Seen { start: today - 50 * day, gone, along: Vec::new() });
        let rows = |pane: &Pane| pane.page.extras.iter().map(|e| format!("{}: {}", String::from_utf16_lossy(&e.name), e.what)).collect::<Vec<_>>();
        pane.refresh(&shelf, &index, &view);
        assert_eq!(rows(&pane), ["plan old.txt: in the bin", "plan.txt: now in Work", "draft plan.txt: now called plan.txt", "list.txt: not found"]);
        assert!(pane.page.groups.len() >= 2 && pane.page.groups[0].name == "Today" && pane.page.about.starts_with("4 things moved or went. Remembered since "));

        // The hand stays on its thing when something else goes.
        (pane.held, pane.touched) = (3, true);
        let mut more = (*view.diary.seen().unwrap()).gone.clone();
        more.insert(0, Gone::made_up(at("new.txt"), Now::Lost, today));
        view.diary.show(Seen { start: today, gone: more, along: Vec::new() });
        pane.refresh(&shelf, &index, &view);
        assert_eq!((pane.held, pane.gone(&[]).unwrap().path.clone()), (4, at(r"Else\list.txt")));
        assert_eq!((pane.gone(&[at("new.txt")]).is_some(), pane.gone(&[at("other.txt")]).is_none()), (true, true));

        // Only from one folder, and only with that name.
        let mut pane = Pane::new(Place::Gone(at("Else")));
        pane.refresh(&shelf, &index, &view);
        assert_eq!(rows(&pane), ["plan.txt: now in Work", "list.txt: not found"]);
        pane.field.put(&wide("LIS"));
        pane.refresh(&shelf, &index, &view);
        assert_eq!((rows(&pane), &pane.page.about[..]), (vec!["list.txt: not found".to_string()], "1 thing by that name"));

        // When anything is looked for, what has another name now or is gone stands below what was found.
        let mut pane = Pane::new(Place::Home);
        pane.field.put(&wide("plan"));
        pane.refresh(&shelf, &index, &view);
        assert_eq!((pane.page.rows.len(), rows(&pane)), (3, vec!["plan old.txt: in the bin".to_string(), "draft plan.txt: now called plan.txt".into()]));
        assert_eq!(pane.page.groups.iter().map(|g| (&g.name[..], g.from)).collect::<Vec<_>>(), [("Best first", 0), ("Not there any more", 1)]);
        let mut pane = Pane::new(Place::Home);
        pane.field.put(&wide("list"));
        pane.refresh(&shelf, &index, &view);
        assert_eq!((rows(&pane), &pane.page.body), (vec!["list.txt: not found".to_string()], &page::Body::List));
        assert_eq!(pane.page.groups.iter().map(|g| (&g.name[..], g.from)).collect::<Vec<_>>(), [("Not there any more", 0)]);
        drop(index);
        std::fs::remove_dir_all(&room).unwrap();
    }

    #[test]
    fn a_closed_tab_remembers_its_place() {
        let mut tab = Tab::new(Place::At(wide(r"C:\a")));
        let pane = &mut tab.panes[0];
        (pane.sort, pane.goal, pane.touched, pane.card.path) = (Sort::Name, 300.0, true, Some(wide(r"C:\a\b")));
        pane.back.push(Stay { place: Place::JustUsed, sort: Sort::Newest, scroll: 0.0, held: None, search: pane.search() });
        pane.picked.insert(wide(r"C:\a\b"));
        tab.spare = Some(Pane::new(Place::Home));
        let mut tab = tab.asleep();
        let pane = tab.panes.remove(0);
        assert!(pane.place == Place::At(wide(r"C:\a")) && pane.sort == Sort::Name && pane.scroll == 300.0 && pane.wish == Some(wide(r"C:\a\b")) && pane.back.len() == 1);
        assert!(pane.picked.is_empty() && pane.page.rows.is_empty() && tab.spare.is_some());
    }

    #[test]
    fn back_leads_somewhere() {
        let at = |path: &str| Place::At(wide(path));
        assert_eq!(came_from(&at(r"C:\a\b\c"), &at(r"C:\a")), Some(wide(r"C:\a\b")));
        assert_eq!(came_from(&at(r"C:\a"), &at(r"C:\b")), None);
        assert_eq!(came_from(&Place::Zip(wide(r"C:\z.zip"), wide(r"x\y")), &Place::Zip(wide(r"C:\z.zip"), Vec::new())), Some(wide(r"C:\z.zip\x")));

        // Nothing was before: the folder around this one, with this one in the hand.
        let mut pane = Pane::new(at(r"C:\a\b"));
        pane.page.way = vec![(wide("This PC"), Place::Home), (wide("a"), at(r"C:\a"))];
        let stay = pane.before().unwrap();
        assert!(stay.place == at(r"C:\a") && stay.held == Some(wide(r"C:\a\b")));
        // Where you were goes before that, and a search ends before anything else.
        pane.back.push(Stay { place: Place::JustUsed, sort: Sort::Newest, scroll: 0.0, held: None, search: pane.search() });
        pane.field.put(&wide("plan"));
        let stay = pane.before().unwrap();
        assert!(stay.place == pane.place && stay.search.0.is_blank() && pane.back.len() == 1);
        pane.field = Field::default();
        assert!(pane.before().unwrap().place == Place::JustUsed);
        assert!(Pane::new(Place::Home).before().is_none());
    }

    #[test]
    fn the_first_tabs() {
        let at = |path: &str| Place::At(wide(path));
        let last = || Some((vec![Tab::new(at(r"C:\a")), Tab::new(Place::Home), Tab::new(at(r"C:\b"))], 1));
        let open = |last, place| {
            let (tabs, now) = first_tabs(last, place);
            (tabs.len(), now, tabs[now].panes[tabs[now].active].place.clone())
        };
        assert_eq!(open(None, None), (1, 0, Place::Home));
        assert_eq!(open(None, Some(at(r"C:\x"))), (1, 0, at(r"C:\x")));
        assert_eq!(open(last(), None), (3, 1, Place::Home));
        assert_eq!(open(last(), Some(at(r"C:\x"))), (4, 3, at(r"C:\x")));
        assert_eq!(open(last(), Some(at(r"c:\B"))), (3, 2, at(r"C:\b")));
        assert_eq!(open(Some((vec![Tab::new(Place::Home)], 0)), Some(at(r"C:\x"))), (1, 0, at(r"C:\x")));
    }
}
