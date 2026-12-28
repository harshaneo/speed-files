//! What a page shows: This PC, a folder, found things, or what was just used.

use crate::compare::{self, Compare, Which};
use crate::diary::{Diary, Gone, Seen};
use crate::happened::{self, Happened};
use crate::net::{Net, homes};
use crate::older::{self, Older};
use crate::versions::Versions;
use crate::origin::Origins;
use crate::elsewhere::{self, Elsewhere, From, Key, Own};
use crate::inside::{Asked, Inside, Look};
use crate::kinds::Kind;
use crate::{kinds, say};
use crate::shape::Shape;
use crate::best::{self, Finder};
use crate::twice::{self, Twice};
use speed_base::find::{Sift, biggest_only, find_only, newest_only};
use speed_base::index::{BURIED, CLOSED, Entry, FOLDER, GONE, HIDDEN, Id, Index, LINK, PARTIAL, QUIET, READ, TOP};
use speed_base::order::{By, Near, number, numbers, sort, sort_again, turn};
use speed_base::shelf::Shelf;
use speed_base::windows::{Drive, DriveKind, Known, local, now};
use speed_base::names;
use speed_change::{Path, Rules, join, name_of, parent};
use crate::grow::{self, Growth};
use speed_window::wide;
use std::collections::HashMap;
use std::sync::Arc;

/// Fewer things than this stand in one group, whatever they are sorted by.
const FEW: usize = 13;
/// What a photo from a phone needs, to say how many more fit.
const A_PHOTO: u64 = 5_600_000;
const JUST_USED: usize = 200;
const BIGGEST: usize = 200;
/// As Windows counts time.
const DAY: u64 = 24 * 3600 * 10_000_000;
const MOST_FOUND: usize = 1000;
/// So many things that are gone stand below what was found.
const FEW_GONE: usize = 5;
pub const WENT: &str = "Where did it go?";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    Home,
    JustUsed,
    /// The biggest files in a drive or folder, however deep. With no path, those of the whole PC.
    Biggest(Vec<u16>),
    /// Files that are there twice or more, in the same way.
    Twice(Vec<u16>),
    /// Photos of the same scene and versions of the same document, and which one is the best.
    Best(Vec<u16>),
    /// Folders with nothing in them, in the same way.
    Hollow(Vec<u16>),
    /// What went away from a drive or folder, and where it is now, in the same way.
    Gone(Vec<u16>),
    /// What came, was changed and left in this drive or folder.
    Happened(Vec<u16>),
    /// What grew in the last days, in the same way.
    Grown(Vec<u16>),
    /// All versions of the document at this path.
    Versions(Vec<u16>),
    /// Everything with this colour label. The number is its place in `kinds::LABELS`.
    Label(u8),
    /// What is different in two folders, and whether every byte is compared.
    Compare(Vec<u16>, Vec<u16>, bool),
    /// A drive or folder, by its path. Paths stay right when everything else moves. A file becomes the folder it is in.
    /// Those that `elsewhere` calls far are on another PC or on a phone.
    At(Vec<u16>),
    /// Inside a zip: where it is, and the way in it.
    Zip(Vec<u16>, Vec<u16>),
}

impl Place {
    /// A vault is a folder, but what lies in it means nothing to anybody. So it is always looked into like a zip.
    pub fn as_vault(self) -> Place {
        match self {
            Place::At(at) if elsewhere::is_vault_here(&at) => Place::Zip(at, Vec::new()),
            place => place,
        }
    }
}

/// The kinds of things people look for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Sought {
    Folder,
    Photo,
    Video,
    Music,
    Paper,
    App,
    Zip,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Since {
    Today,
    Week,
    Month,
    Year,
}

pub const SOUGHT: [(Option<Sought>, &str); 8] = [(None, "Any kind"), (Some(Sought::Folder), "Folders"), (Some(Sought::Photo), "Photos"), (Some(Sought::Video), "Videos"), (Some(Sought::Music), "Music"), (Some(Sought::Paper), "Documents"), (Some(Sought::App), "Apps"), (Some(Sought::Zip), "Zips")];
pub const SINCE: [(Option<Since>, &str); 5] = [(None, "Any time"), (Some(Since::Today), "Today"), (Some(Since::Week), "Last 7 days"), (Some(Since::Month), "Last 30 days"), (Some(Since::Year), "Last 12 months")];
/// How big a thing has to be, in bytes.
pub const SIZES: [(u64, &str); 5] = [(0, "Any size"), (1_000_000, "Over 1 MB"), (10_000_000, "Over 10 MB"), (100_000_000, "Over 100 MB"), (1_000_000_000, "Over 1 GB")];
pub const WHERE: [(bool, &str); 2] = [(false, "In names"), (true, "Inside files")];
pub const HOW_FAR: [(bool, &str); 2] = [(false, "Whole PC"), (true, "Only in here")];

/// What else has to be true for a found thing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Filter {
    pub kind: Option<Sought>,
    pub time: Option<Since>,
    /// Smaller things do not count.
    pub size: u64,
    /// Look for the words inside files, not in their names.
    pub inside: bool,
    /// Only what is somewhere in the folder that was open.
    pub here: bool,
}

impl Filter {
    /// Whether only some kinds, times or sizes count.
    pub fn is_picky(&self) -> bool {
        self.kind.is_some() || self.time.is_some() || self.size > 0
    }

    pub fn fits_kind(&self, name: &str, folder: bool) -> bool {
        let Some(kind) = self.kind else { return true };
        if folder || kind == Sought::Folder {
            return folder && kind == Sought::Folder;
        }
        kind == match kinds::kind(name) {
            Kind::Photo => Sought::Photo,
            Kind::Video => Sought::Video,
            Kind::Music => Sought::Music,
            Kind::Pdf | Kind::Document | Kind::Text | Kind::Sheet | Kind::Slides => Sought::Paper,
            Kind::App => Sought::App,
            Kind::Zip => Sought::Zip,
            Kind::Other => return false,
        }
    }

    /// Older things do not count. As Windows counts time, or 0.
    pub fn since(&self) -> u64 {
        let days = match self.time {
            None => return 0,
            Some(Since::Today) => {
                // From midnight on, by the clock on the wall.
                let today = local(now());
                return speed_base::windows::from_local([today.year, today.month, today.day, 0, 0, 0]);
            }
            Some(Since::Week) => 7,
            Some(Since::Month) => 30,
            Some(Since::Year) => 365,
        };
        now().saturating_sub(days * DAY)
    }
}

/// Something that is looked for again and again, kept on the side.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Search {
    /// Only in this folder. If it is empty, on the whole PC.
    pub at: Path,
    pub typed: Vec<u16>,
    pub filter: Filter,
    pub sort: Sort,
}

impl Search {
    /// Whether it finds the same things, in whatever order.
    pub fn is_like(&self, other: &Search) -> bool {
        (&self.at, &self.typed, self.filter) == (&other.at, &other.typed, other.filter)
    }

    pub fn place(&self) -> Place {
        if self.at.is_empty() { Place::Home } else { Place::At(self.at.clone()) }
    }

    /// The words that were typed, and what else has to be true.
    pub fn name(&self) -> Vec<u16> {
        let f = self.filter;
        let mut words = vec![format!("\u{201c}{}\u{201d}", String::from_utf16_lossy(&self.typed))];
        words.extend(SOUGHT.iter().filter(|s| s.0.is_some() && s.0 == f.kind).map(|s| s.1.to_lowercase()));
        words.extend(SINCE.iter().filter(|s| s.0.is_some() && s.0 == f.time).map(|s| s.1.to_lowercase()));
        words.extend(SIZES.iter().filter(|s| s.0 > 0 && s.0 == f.size).map(|s| s.1.replace("Over", "over")));
        words.extend(f.inside.then(|| "inside files".to_string()));
        words.extend((!self.at.is_empty()).then(|| format!("in {}", String::from_utf16_lossy(speed_change::name_of(&self.at)))));
        wide(&words.join(", "))
    }
}

/// What the person set up, and the places outside of the list.
pub struct View {
    pub hidden: bool,
    /// Folders the person keeps on This PC.
    pub pins: Vec<Path>,
    /// How the person wants to see folders. See `shape.rs`.
    pub shapes: Vec<(Path, Shape)>,
    /// The things with a colour label. The one that got it last comes last.
    pub labels: Vec<(Path, u8)>,
    pub searches: Vec<Search>,
    pub elsewhere: Elsewhere,
    pub inside: Inside,
    pub twice: Twice,
    pub best: Finder,
    pub compare: Compare,
    pub happened: Happened,
    pub diary: Diary,
    pub net: Net,
    pub versions: Versions,
    pub origins: Origins,
    pub growth: Growth,
}

impl View {
    pub fn new(wishes: crate::kept::Wishes, tell: impl Fn() + Copy + Send + Sync + 'static) -> View {
        let crate::kept::Wishes { hidden, pins, shapes, labels, searches, forgets, net, .. } = wishes;
        let (net, versions) = (Net::new(net, pins.clone()), Versions::new(pins.clone()));
        View { hidden, pins, shapes, labels, searches, elsewhere: Elsewhere::new(tell), inside: Inside::new(tell), twice: Twice::new(tell), best: Finder::new(tell), compare: Compare::new(tell), happened: Happened::new(tell), diary: Diary::new(!forgets), net, versions, origins: Origins::new(!forgets), growth: Growth::new(!forgets) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Sort {
    /// Only for found things: the best ones first.
    Best,
    Name,
    Newest,
    Biggest,
    Kind,
    /// The same four the other way round.
    NameBack,
    Oldest,
    Smallest,
    KindBack,
}

impl Sort {
    /// All but the best first, with the word it is kept by. A new one goes to the end.
    pub const WORDS: [(Sort, &str); 8] = [(Sort::Newest, "newest"), (Sort::Name, "name"), (Sort::Biggest, "biggest"), (Sort::Kind, "kind"), (Sort::Oldest, "oldest"), (Sort::NameBack, "name back"), (Sort::Smallest, "smallest"), (Sort::KindBack, "kind back")];

    /// The other way round. The best ones have no other way.
    pub fn turned(self) -> Sort {
        match self {
            Sort::Best => Sort::Best,
            Sort::Name => Sort::NameBack,
            Sort::Newest => Sort::Oldest,
            Sort::Biggest => Sort::Smallest,
            Sort::Kind => Sort::KindBack,
            Sort::NameBack => Sort::Name,
            Sort::Oldest => Sort::Newest,
            Sort::Smallest => Sort::Biggest,
            Sort::KindBack => Sort::Kind,
        }
    }

    pub fn is_turned(self) -> bool {
        matches!(self, Sort::NameBack | Sort::Oldest | Sort::Smallest | Sort::KindBack)
    }

    /// What it is sorted by, whichever way round.
    pub fn base(self) -> Sort {
        if self.is_turned() { self.turned() } else { self }
    }

    pub fn says(self) -> &'static str {
        match self {
            Sort::Best => "Best first",
            Sort::Name => "A to Z",
            Sort::NameBack => "Z to A",
            Sort::Newest => "Newest",
            Sort::Oldest => "Oldest",
            Sort::Biggest => "Biggest",
            Sort::Smallest => "Smallest",
            Sort::Kind | Sort::KindBack => "Kind",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Body {
    Home,
    List,
    /// Nothing to show, and the words that say why.
    Empty(&'static str),
}

#[derive(Clone, Copy)]
pub struct Row {
    pub id: Id,
    pub drive: Option<usize>,
    pub known: Option<Known>,
    /// It is not in any list, so `Page::extras` says everything about it. Then the number is `TOP`.
    pub extra: Option<usize>,
}

/// A row of This PC that leads to a place outside of the list.
pub struct Extra {
    pub name: Vec<u16>,
    pub place: Place,
    pub what: String,
    pub size: String,
    pub icon: kinds::Icon,
    /// It is not where it was, and this is what is known about it. The place is where it was.
    pub gone: Option<Box<Gone>>,
    /// It is a version of a document. The place is the folder of that document.
    pub version: Option<Box<Older>>,
}

impl Extra {
    pub fn gone(gone: &Gone) -> Extra {
        let name = name_of(&gone.path).to_vec();
        let icon = if gone.folder { kinds::folder(None, false, false, true) } else { kinds::file(kinds::kind(&String::from_utf16_lossy(&name))) };
        let size = if gone.size > 0 { say::size(gone.size) } else { String::new() };
        Extra { name, place: Place::At(parent(&gone.path).unwrap_or_default().to_vec()), what: gone.says(), size, icon, gone: Some(Box::new(gone.clone())), version: None }
    }
}

/// A place in the side panel.
#[derive(Clone)]
pub struct Spot {
    pub name: Vec<u16>,
    pub place: Place,
    pub icon: kinds::Icon,
    /// What is looked for there.
    pub search: Option<Search>,
}

pub struct Group {
    pub name: String,
    /// The first row in it.
    pub from: usize,
}

/// What is said of a file next to those that are like it.
#[derive(Clone, Debug, PartialEq)]
pub struct Why {
    pub says: String,
    pub more: String,
    pub best: bool,
    pub extra: bool,
}

pub struct Page {
    pub body: Body,
    /// The list was not there yet, so what is not known is left open.
    pub opening: bool,
    pub title: Vec<u16>,
    /// The way back: This PC first.
    pub way: Vec<(Vec<u16>, Place)>,
    pub about: String,
    pub rows: Vec<Row>,
    pub groups: Vec<Group>,
    /// Where one press goes from anywhere: This PC, the folders people know, pins, drives and phones.
    pub spots: Vec<Spot>,
    /// The place was a file. This is it, to be held in the folder it is in.
    pub hold: Option<Path>,
    /// Things from many folders, so each says where it is.
    pub spread: bool,
    pub drives: Vec<Drive>,
    /// See `Shelf::age`.
    pub age: u64,
    /// The rows are not from the list of the drives, but from this one.
    pub own: Option<Arc<Own>>,
    pub extras: Vec<Extra>,
    /// Hidden things are on it too.
    pub hidden: bool,
    /// How many hidden things were left out.
    pub unseen: usize,
    /// How its rows are sorted, if they are those of a folder.
    by: Option<Sort>,
    /// What each row was sorted by.
    numbers: Vec<u64>,
    /// It has buttons for the kind, the time, and where to look.
    pub sifts: bool,
    /// An address was typed that only Enter goes to.
    pub address: Option<Place>,
    /// Keeps the search inside files going for as long as this page is there.
    pub look: Option<Arc<Look>>,
    /// The same for the search for files that are there twice.
    pub pairs: Option<Arc<twice::Look>>,
    /// The same for photos and documents of which one is the best.
    pub best: Option<Arc<best::Look>>,
    /// The comparison it shows.
    pub compared: Option<Arc<compare::Look>>,
    /// The rows with a colour label.
    pub labels: HashMap<Id, u8>,
    /// By how much a row grew. That is said in place of how big it is.
    pub grown: HashMap<Id, String>,
    /// Why a row is the best one or is not. That is said in place of what kind it is.
    pub why: HashMap<Id, Why>,
    /// What happened to a row last. That is said in the same place.
    pub news: HashMap<Id, happened::News>,
    /// The same as above for what happened in a folder.
    pub events: Option<Arc<happened::Look>>,
}

impl Default for Page {
    fn default() -> Page {
        Page {
            opening: false,
            body: Body::Empty(""),
            title: wide("This PC"),
            way: Vec::new(),
            about: String::new(),
            rows: Vec::new(),
            groups: Vec::new(),
            spots: Vec::new(),
            hold: None,
            spread: false,
            drives: Vec::new(),
            age: 0,
            own: None,
            extras: Vec::new(),
            hidden: false,
            unseen: 0,
            by: None,
            numbers: Vec::new(),
            sifts: false,
            address: None,
            look: None,
            pairs: None,
            best: None,
            compared: None,
            labels: HashMap::new(),
            grown: HashMap::new(),
            why: HashMap::new(),
            news: HashMap::new(),
            events: None,
        }
    }
}

impl Page {
    /// Finds out which of its rows have a colour label.
    pub fn put_labels(&mut self, index: &Index, view: &View, place: &Place, finding: bool) {
        self.labels.clear();
        if view.labels.is_empty() || self.own.is_some() || self.rows.is_empty() {
            return;
        }
        // A folder can hold very many things, and few of them have one. Anywhere else there are few rows.
        if let Place::At(at) = place && !finding {
            self.labels = view.labels.iter().filter(|l| parent(&l.0) == Some(at)).filter_map(|l| Some((index.lookup(&l.0)?, l.1))).collect();
        } else {
            let have: HashMap<&[u16], u8> = view.labels.iter().map(|l| (&l.0[..], l.1)).collect();
            let rows = self.rows.iter().filter(|r| r.extra.is_none());
            self.labels = rows.filter_map(|r| Some((r.id, *have.get(&path(index, r.id)[..])?))).collect();
        }
    }

    /// The list its rows are from.
    pub fn index<'a>(&'a self, main: &'a Index) -> &'a Index {
        self.own.as_ref().map_or(main, |own| &own.index)
    }

    pub fn from(&self) -> Option<From> {
        self.own.as_ref().map(|own| own.from)
    }

    /// A search that has not come to its end.
    pub fn is_looking(&self) -> bool {
        self.look.as_ref().is_some_and(|l| !l.far().2) || self.pairs.as_ref().is_some_and(|p| !matches!(p.far(), twice::Far::Over)) || self.best.as_ref().is_some_and(|b| b.far() != best::Far::Over) || self.compared.as_ref().is_some_and(|c| !c.is_over()) || self.events.as_ref().is_some_and(|e| !e.is_over())
    }

    /// One more row, that is in no list.
    pub fn put(&mut self, extra: Extra) {
        self.rows.push(Row { id: TOP, drive: None, known: None, extra: Some(self.extras.len()) });
        self.extras.push(extra);
    }

    pub fn extra(&self, row: usize) -> Option<&Extra> {
        self.extras.get(self.rows.get(row)?.extra?)
    }
}

pub fn name(index: &Index, id: Id) -> Vec<u16> {
    let mut name = Vec::new();
    names::wide(index.name(id), &mut name);
    name
}

/// The path people know: `C:\Users`, and `C:` for a drive.
pub fn path(index: &Index, id: Id) -> Vec<u16> {
    let mut path = index.path(id);
    if path.last() == Some(&92) {
        path.pop();
    }
    path.drain(..4.min(path.len()));
    path
}

pub fn drive_name(drive: &Drive) -> String {
    let own = match drive.kind {
        _ if !drive.label.is_empty() => &drive.label,
        _ if std::env::var("SystemDrive").is_ok_and(|s| s.starts_with(drive.letter)) => "Windows",
        DriveKind::Removable => "USB",
        _ => "Drive",
    };
    format!("{}: {own}", drive.letter)
}

struct Maker<'a> {
    index: &'a Index,
    drives: Vec<Drive>,
    known: Vec<(Known, Id)>,
}

impl Maker<'_> {
    fn known_as(&self, id: Id) -> Option<Known> {
        self.known.iter().find(|k| k.1 == id).map(|k| k.0)
    }

    fn drive(&self, id: Id) -> Option<usize> {
        let index = self.index;
        (index.get(id).parent == TOP).then(|| self.drives.iter().position(|d| index.name(id) == [d.letter as u8, b':'])).flatten()
    }

    fn title(&self, id: Id) -> Vec<u16> {
        match (self.known_as(id), self.drive(id)) {
            (Some(known), _) => wide(kinds::known_name(known)),
            (_, Some(drive)) => wide(&drive_name(&self.drives[drive])),
            _ => name(self.index, id),
        }
    }

    fn title_of(&self, place: &Place, id: Option<Id>) -> Vec<u16> {
        match (place, id) {
            (Place::Home, _) => wide("This PC"),
            (Place::JustUsed, _) => wide("Just used"),
            (Place::Biggest(_), _) => wide("Biggest files"),
            (Place::Twice(_), _) => wide("Files you have twice"),
            (Place::Best(_), _) => wide(best::WHICH),
            (Place::Hollow(_), _) => wide("Empty folders"),
            (Place::Gone(_), _) => wide(WENT),
            (Place::Happened(_), _) => wide(happened::HAPPENED),
            (Place::Versions(at), _) => [&wide("Versions of ")[..], name_of(at)].concat(),
            (Place::Grown(at), _) => wide(if at.len() > 2 { grow::GREW } else { grow::FILLED }),
            (Place::Label(n), _) => wide(kinds::label(*n).name),
            (Place::Compare(a, b, _), _) => {
                let [a, b] = compare::names_of(&[a.clone(), b.clone()]);
                wide(&format!("{a} and {b}"))
            }
            (Place::At(_), Some(id)) => self.title(id),
            (Place::At(at), None) => name_of(at).to_vec(),
            (Place::Zip(zip, inside), _) => name_of(if inside.is_empty() { zip } else { inside }).to_vec(),
        }
    }

    /// The way to a place outside of the list, without the place itself.
    fn way_far(&self, place: &Place) -> Vec<(Vec<u16>, Place)> {
        let home = (wide("This PC"), Place::Home);
        // Every place on the way ends in front of a `\`.
        let steps = |path: &[u16], from: usize| (from..path.len()).filter(|&i| path[i] == 92).map(|i| path[..i].to_vec()).collect::<Vec<_>>();
        match place {
            Place::At(at) => {
                let from = if elsewhere::is_phone(at) { elsewhere::all_phones().len() + 1 } else { 2 };
                [home].into_iter().chain(steps(at, from).into_iter().map(|p| (name_of(&p).to_vec(), Place::At(p)))).collect()
            }
            Place::Zip(zip, inside) => {
                let mut way = match self.index.lookup(zip) {
                    Some(id) => self.way(id),
                    None => self.way_far(&Place::At(zip.clone())),
                };
                if !inside.is_empty() {
                    way.push((name_of(zip).to_vec(), Place::Zip(zip.clone(), Vec::new())));
                    way.extend(steps(inside, 0).into_iter().map(|p| (name_of(&p).to_vec(), Place::Zip(zip.clone(), p))));
                }
                way
            }
            _ => vec![home],
        }
    }

    /// The way to a thing, without the thing itself. Documents and the like stand right under This PC.
    fn way(&self, id: Id) -> Vec<(Vec<u16>, Place)> {
        let mut way = Vec::new();
        let mut at = id;
        while self.known_as(at).is_none() && self.index.get(at).parent != TOP {
            at = self.index.get(at).parent;
            way.push((self.title(at), Place::At(path(self.index, at))));
        }
        way.push((wide("This PC"), Place::Home));
        way.reverse();
        way
    }

    fn row(&self, id: Id) -> Row {
        Row { id, drive: self.drive(id), known: self.known_as(id), extra: None }
    }

    /// The folders the person keeps at hand. One that is not there now, maybe on a drive that was pulled out, comes back
    /// with it.
    fn pins<'a>(&'a self, view: &'a View) -> impl Iterator<Item = Id> + 'a {
        view.pins.iter().filter_map(|pin| self.index.lookup(pin)).filter(|&id| self.index.get(id).is(FOLDER) && self.known_as(id).is_none())
    }

    /// Every place in the side panel.
    fn spots(&self, view: &View) -> Vec<Spot> {
        let at = |id: Id, icon: kinds::Icon| Spot { name: self.title(id), place: Place::At(path(self.index, id)), icon, search: None };
        let full = |id: Id| self.index.inside(id).len() > 0;
        let mut spots = vec![Spot { name: wide("This PC"), place: Place::Home, icon: kinds::THIS_PC, search: None }];
        spots.extend(self.known.iter().map(|k| at(k.1, kinds::folder(Some(k.0), false, false, full(k.1)))));
        spots.extend(self.pins(view).map(|id| at(id, kinds::folder(None, false, is_vault_name(self.index.name(id)), full(id)))));
        let (far, phones) = extras(view);
        let extra = |e: Extra| Spot { name: e.name, place: e.place, icon: e.icon, search: None };
        spots.extend(far.into_iter().map(extra));
        spots.extend(self.index.inside(TOP).filter_map(|id| {
            let drive = &self.drives[self.drive(id)?];
            Some(at(id, kinds::drive(drive.kind, drive.can_leave)))
        }));
        spots.extend(phones.into_iter().map(extra));
        // What the person made comes last, so that everything else keeps its place.
        spots.extend(view.searches.iter().map(|s| Spot { name: s.name(), place: s.place(), icon: kinds::FOUND, search: Some(s.clone()) }));
        spots.extend((0..kinds::LABELS.len()).filter(|&n| view.labels.iter().any(|l| l.1 as usize == n)).map(|n| Spot { name: wide(kinds::LABELS[n].name), place: Place::Label(n as u8), icon: kinds::LABELS[n].icon, search: None }));
        spots
    }

    /// Everything in a folder, sorted and in groups. `was` is the page before, which often is nearly the same.
    fn fill(&self, page: &mut Page, mut ids: Vec<Id>, by: Sort, was: Option<&Page>) {
        (page.body, page.by) = (Body::List, Some(by));
        let mut first: Vec<Id>;
        (first, ids) = ids.into_iter().partition(|&id| self.index.get(id).is(FOLDER));
        let was = was.filter(|was| was.by.is_some_and(|was| was.base() == by.base()) && by.base() != Sort::Kind && was.own.is_none() && was.age == page.age);
        let order = match by.base() {
            Sort::Name | Sort::Kind => By::Name,
            Sort::Biggest => By::Biggest,
            _ => By::Newest,
        };
        let before = || was.into_iter().flat_map(|was| was.rows.iter().zip(&was.numbers).map(|(r, n)| (r.id, *n)));
        // What was the other way round is turned to this one first.
        let turned: Option<Vec<(Id, u64)>> = was.filter(|was| was.by.is_some_and(Sort::is_turned)).map(|_| {
            let mut all: Vec<_> = before().collect();
            turn(&mut all, order, |one| one.1);
            all
        });
        let sorted = |ids: Vec<Id>| {
            let mut ids = match (&turned, was) {
                (Some(all), _) => sort_again(self.index, ids, order, all.iter().copied()),
                (_, Some(_)) => sort_again(self.index, ids, order, before()),
                _ => sort(self.index, ids, order),
            };
            if by.is_turned() && by != Sort::KindBack {
                turn(&mut ids, order, |&id| number(self.index, id, order));
            }
            ids
        };
        (first, ids) = (sorted(first), sorted(ids));
        if by.base() == Sort::Kind {
            self.by_kind(&mut ids, by.is_turned());
        }
        if !first.is_empty() {
            page.groups.push(Group { name: "Folders".into(), from: 0 });
        }
        self.groups(&ids, by, first.len(), &mut page.groups);
        first.extend(ids);
        page.numbers = numbers(self.index, &first, order);
        // They are all in one folder, so none is a drive or all are.
        let drives = first.first().is_some_and(|&id| self.index.get(id).parent == TOP);
        page.rows = first.into_iter().map(|id| Row { id, drive: if drives { self.drive(id) } else { None }, known: self.known_as(id), extra: None }).collect();
    }

    fn kind(&self, id: Id) -> Kind {
        kinds::kind(std::str::from_utf8(self.index.name(id)).unwrap_or(""))
    }

    /// Those of one kind stand together, and stay in the order they were in. Folders come first either way.
    fn by_kind(&self, ids: &mut [Id], back: bool) {
        let folder = |id: Id| self.index.get(id).is(FOLDER);
        if back {
            ids.sort_by_cached_key(|&id| (!folder(id), std::cmp::Reverse(self.kind(id))));
        } else {
            ids.sort_by_cached_key(|&id| (!folder(id), self.kind(id)));
        }
    }

    /// Cuts sorted things into groups. The names of the groups follow what it is sorted by.
    fn groups(&self, ids: &[Id], by: Sort, from: usize, groups: &mut Vec<Group>) {
        let (today, by) = (local(now()), by.base());
        let index = self.index;
        let folder = |id: Id| index.get(id).is(FOLDER);
        if ids.len() < FEW {
            if !ids.is_empty() {
                groups.push(Group { name: if ids.iter().any(|&id| folder(id)) { "Files and folders" } else { "Files" }.into(), from });
            }
            return;
        }
        if by == Sort::Kind {
            let mut last = None;
            for (i, &id) in ids.iter().enumerate() {
                let kind = if folder(id) { None } else { Some(self.kind(id)) };
                if last != Some(kind) {
                    groups.push(Group { name: kind.map_or("Folders", kinds::group).into(), from: from + i });
                    last = Some(kind);
                }
            }
            return;
        }
        if by == Sort::Name {
            const LIKE_THE_LAST: usize = 6;
            let of = |id: Id| {
                let name = index.plain(id);
                match name.utf8_chunks().next().and_then(|t| t.valid().chars().next()).unwrap_or('0') {
                    'a'..='f' => 1,
                    'g'..='l' => 2,
                    'm'..='r' => 3,
                    's'..='z' => 4,
                    '\0'..='\u{7F}' => 0,
                    // Letters such as ø stand between the others, so they stay in the group they are in.
                    '\u{80}'..='\u{24F}' => LIKE_THE_LAST,
                    _ => 5,
                }
            };
            let near = Near::new(ids.iter().copied(), of);
            let mut last = usize::MAX;
            for (i, &id) in ids.iter().enumerate() {
                let group = match near.as_ref().and_then(|near| near.get(id)).unwrap_or_else(|| of(id)) {
                    LIKE_THE_LAST if last == usize::MAX => 5,
                    LIKE_THE_LAST => last,
                    group => group,
                };
                if group != last {
                    groups.push(Group { name: ["0 to 9", "A to F", "G to L", "M to R", "S to Z", "More letters"][group].into(), from: from + i });
                    last = group;
                }
            }
            return;
        }
        let of = |id: Id| if by == Sort::Biggest { say::bulk(index.get(id).size).into() } else { say::age(index.get(id).time, today) };
        let mut i = 0;
        while i < ids.len() {
            let name = of(ids[i]);
            // They are in order, so the end of a group is found without looking at every one.
            let len = ids[i..].partition_point(|&id| of(id) == name).max(1);
            groups.push(Group { name, from: from + i });
            i += len;
        }
    }

    fn sorted(&self, ids: Vec<Id>, by: Sort) -> Vec<Id> {
        let order = match by.base() {
            Sort::Name => By::Name,
            Sort::Newest => By::Newest,
            Sort::Biggest => By::Biggest,
            Sort::Kind => {
                let mut ids = sort(self.index, ids, By::Name);
                self.by_kind(&mut ids, by.is_turned());
                return ids;
            }
            _ => return ids,
        };
        let mut ids = sort(self.index, ids, order);
        if by.is_turned() {
            turn(&mut ids, order, |&id| number(self.index, id, order));
        }
        ids
    }
}

/// Finds a place on the drives. One that is gone becomes the nearest folder that is still there.
fn find_place(shelf: &Shelf, index: &Index, place: &mut Place) -> Option<Id> {
    let Place::At(at) = place else { return None };
    if elsewhere::is_far(at) {
        return None;
    }
    loop {
        if let Some(id) = index.lookup(at) {
            *at = path(index, id); // as it is really written
            return Some(id);
        }
        if shelf.is_counting() || shelf.is_checking() {
            return None; // not read yet
        }
        match at.iter().rposition(|&c| c == 92) {
            Some(cut) => at.truncate(cut),
            None => {
                *place = Place::Home;
                return None;
            }
        }
    }
}

/// Only the title, for a tab that was not opened yet. Its place is put right as well.
pub fn title(shelf: &Shelf, index: &Index, place: &mut Place) -> Vec<u16> {
    let mut id = find_place(shelf, index, place);
    if let Some(file) = id.filter(|&id| !index.get(id).is(FOLDER)) {
        id = Some(index.get(file).parent); // it opens as the folder it is in
    }
    Maker { index, drives: shelf.drives(), known: shelf.known(index) }.title_of(place, id)
}

/// In an address from a browser a space is `%20`.
fn without_percent(text: &str) -> String {
    let (mut out, mut rest) = (Vec::new(), text.as_bytes());
    while let [one, more @ ..] = rest {
        let code = more.get(..2).filter(|_| *one == b'%').and_then(|two| u8::from_str_radix(std::str::from_utf8(two).ok()?, 16).ok());
        out.push(code.unwrap_or(*one));
        rest = if code.is_some() { &more[2..] } else { more };
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `%TEMP%\x` starts with the name of a folder that Windows keeps. What it does not know stays as it is.
fn with_folders(text: &str) -> String {
    let known = || {
        let (name, rest) = text.strip_prefix('%')?.split_once('%')?;
        let folder = std::env::var(name).ok().filter(|_| !name.is_empty())?;
        Some(folder + rest)
    };
    known().unwrap_or_else(|| text.into())
}

/// The first line that says something. More than one cannot be an address.
pub fn first_line(text: &[u16]) -> &[u16] {
    text.split(|c| matches!(c, 10 | 13)).find(|line| line.iter().any(|&c| c != 32 && c != 9)).unwrap_or_default()
}

/// What was typed, if it is an address and not a name: the path, and whether it ends with a `\`.
pub fn address(typed: &[u16]) -> Option<(Path, bool)> {
    let text = String::from_utf16_lossy(typed);
    if text.contains('\u{FFFD}') {
        return None;
    }
    let text = text.trim().trim_matches('"').trim();
    // From a browser, and from someone who knows how Windows calls its folders.
    let text = match text.get(..8) {
        Some(start) if start.eq_ignore_ascii_case("file:///") => without_percent(&text[8..]),
        _ => with_folders(text),
    };
    let text = text.replace('/', "\\");
    let bytes = text.as_bytes();
    let drive = bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && matches!(bytes.get(2), None | Some(b'\\'));
    let far = bytes.len() > 2 && text.starts_with(r"\\") && bytes[2] != b'\\' && bytes[2] != b'?' && bytes[2] != b'.';
    (drive || far).then(|| (wide(text.trim_end_matches('\\')), text.ends_with('\\')))
}

/// The page for an address while it is being typed: the thing itself, and what else starts like it.
fn address_page(maker: &Maker, page: &mut Page, view: &View, at: Path, ends: bool, early: bool) {
    let index = maker.index;
    page.spread = true;
    if elsewhere::is_far(&at) {
        page.body = Body::Empty("Press Enter to go to this address.");
        page.address = Some(Place::At(at));
        return;
    }
    let exact = index.lookup(&at);
    let folder = if ends { exact } else { parent(&at).and_then(|up| index.lookup(up)) };
    let mut start = Vec::new();
    if !ends {
        names::push_plain(name_of(&at), &mut start);
    }
    let more: Vec<Id> = folder.map(|folder| index.inside(folder).filter(|&id| Some(id) != exact && (view.hidden || !index.get(id).is(HIDDEN)) && index.plain(id).starts_with(&start)).collect()).unwrap_or_default();
    if exact.is_none() && more.is_empty() {
        page.body = Body::Empty(if early { "Nothing at this address so far. Still reading your drives." } else { "There is nothing at this address." });
        return;
    }
    page.body = Body::List;
    page.about = "Enter opens the first one.".into();
    let first = exact.is_some() as usize;
    if first == 1 {
        page.groups.push(Group { name: "This address".into(), from: 0 });
    }
    if !more.is_empty() {
        page.groups.push(Group { name: if ends { "In there" } else { "Starts like it" }.into(), from: first });
    }
    page.rows = exact.into_iter().chain(maker.sorted(more, Sort::Name)).map(|id| maker.row(id)).collect();
}

/// Whether something in the list is called like a vault.
pub fn is_vault_name(name: &[u8]) -> bool {
    name.len() > 6 && name[name.len() - 6..].eq_ignore_ascii_case(b".vault")
}

/// The page of a place outside of the list. None if the place was a file: then it is now the folder that file is in.
fn far_page(shelf: &Shelf, index: &Index, view: &View, place: &mut Place, key: &Key, by: Sort) -> Result<Page, Path> {
    let maker = Maker { index, drives: shelf.drives(), known: shelf.known(index) };
    let mut page = Page { age: shelf.age(), hidden: view.hidden, spots: maker.spots(view), ..Page::default() };
    let own = view.elsewhere.get(key);
    let mut at = TOP;
    if let Some(own) = &own {
        at = own.at;
        if let Place::Zip(zip, inside) = &mut *place {
            // A folder that is not in it any more becomes the zip itself.
            match own.index.lookup(&join(zip, inside)) {
                Some(id) if !inside.is_empty() => at = id,
                _ => inside.clear(),
            }
        }
    }
    page.title = maker.title_of(place, None);
    page.way = maker.way_far(place);
    let Some(own) = own else {
        page.body = Body::Empty(match key {
            Key::Zip(_) => "Reading what is in it.",
            Key::Folder(at) if elsewhere::is_phone(at) => "Reading the phone.",
            Key::Folder(_) => "Asking the other PC. This can take a moment.",
        });
        page.drives = maker.drives;
        return Ok(page);
    };
    if let Some(trouble) = own.trouble {
        page.body = Body::Empty(trouble);
        page.own = Some(own);
        page.drives = maker.drives;
        return Ok(page);
    }
    let its = Maker { index: &own.index, drives: Vec::new(), known: Vec::new() };
    let e = own.index.get(at);
    if !e.is(FOLDER) {
        let file = path(&own.index, at);
        match place {
            Place::Zip(_, inside) => inside.truncate(inside.iter().rposition(|&c| c == 92).unwrap_or(0)),
            Place::At(at) => at.truncate(at.iter().rposition(|&c| c == 92).unwrap_or(0)),
            _ => {}
        }
        return Err(file);
    }
    let mut ids: Vec<Id> = own.index.inside(at).collect();
    let all = ids.len();
    if !view.hidden {
        ids.retain(|&id| !own.index.get(id).is(HIDDEN));
    }
    let hidden = all - ids.len();
    page.unseen = hidden;
    let folders = ids.iter().any(|&id| own.index.get(id).is(FOLDER));
    // Only in a zip did anybody add up what is in the folders.
    page.about = folder_about(ids.len(), hidden, e.size, folders && own.from != From::Zip, false);
    if own.odd > 0 {
        page.about += &format!(". {} left out, because {}", say::count(own.odd), if own.vault { "they have another password, or are damaged" } else { "their names lead out of it" });
    }
    if own.loose > 0 {
        page.about += &format!(". {} in this folder without a lock", if own.loose == 1 { "One file lies".into() } else { format!("{} files lie", say::count(own.loose)) });
    }
    if ids.is_empty() {
        page.body = Body::Empty(match own.from {
            _ if hidden > 0 => "Everything in here is hidden.",
            From::Zip if own.vault => "Nothing in here yet. Drop things here, and they get locked.",
            From::Zip if at == own.at => "There is nothing in it.",
            From::Net if matches!(key, Key::Folder(at) if !at[2..].contains(&92)) => "This PC shares no folders.",
            _ => "Nothing in here yet.",
        });
        page.about = if hidden > 0 { page.about } else { String::new() };
    } else {
        its.fill(&mut page, ids, by, None);
    }
    page.own = Some(own);
    page.drives = maker.drives;
    Ok(page)
}

/// What This PC shows besides drives: folders on other PCs that the person keeps here, and phones.
fn extras(view: &View) -> (Vec<Extra>, Vec<Extra>) {
    let far = view.pins.iter().filter(|p| elsewhere::is_far(p));
    let pins = far.map(|pin| {
        let server = pin[2..].split(|&c| c == 92).next().unwrap_or_default();
        Extra { name: name_of(pin).to_vec(), place: Place::At(pin.clone()), what: format!("on {}", String::from_utf16_lossy(server)), size: String::new(), icon: kinds::folder(None, true, false, true), gone: None, version: None }
    });
    let phones = view.elsewhere.get(&Key::Folder(elsewhere::all_phones())).map(|own| {
        own.index.inside(own.at).map(|id| {
            let name = name(&own.index, id);
            Extra { place: Place::At(join(&elsewhere::all_phones(), &name)), name, what: "Phone".into(), size: String::new(), icon: kinds::PHONE, gone: None, version: None }
        }).collect()
    });
    (pins.collect(), phones.unwrap_or_default())
}

/// Works out the page for a place. A place that is gone becomes the nearest folder that is still there.
/// `typed` is what is being looked for, if anything, and `filter` what else has to be true for it. `was` is the page that
/// was there before.
#[expect(clippy::too_many_arguments)]
pub fn make(shelf: &Arc<Shelf>, index: &Index, view: &View, place: &mut Place, typed: Option<&[u16]>, by: Sort, filter: Filter, was: Option<&Page>) -> Page {
    let list_by = if by == Sort::Best { Sort::Newest } else { by };
    let far = elsewhere::key(place);
    if let (None, Some(key)) = (typed, &far) {
        return far_page(shelf, index, view, place, key, list_by).unwrap_or_else(|file| {
            let page = make(shelf, index, view, place, typed, by, filter, None);
            Page { hold: Some(file), ..page }
        });
    }
    let maker = Maker { index, drives: shelf.drives(), known: shelf.known(index) };
    let (counting, checking) = (shelf.is_counting(), shelf.is_checking_long());
    let mut page = Page { opening: shelf.is_opening(), age: shelf.age(), hidden: view.hidden, spots: maker.spots(view), ..Page::default() };
    let since = filter.since();
    let mut id = find_place(shelf, index, place);
    if let Some(file) = id.filter(|&id| !index.get(id).is(FOLDER)) {
        let up = index.get(file).parent;
        page.hold = Some(path(index, file));
        *place = Place::At(path(index, up));
        id = Some(up);
    }
    // Where to look, if not everywhere.
    let within = match &*place {
        Place::Biggest(at) | Place::Twice(at) | Place::Best(at) | Place::Hollow(at) | Place::Gone(at) | Place::Happened(at) | Place::Grown(at) => index.lookup(at).filter(|_| !at.is_empty()),
        _ => id.filter(|_| filter.here && typed.is_some()),
    };
    let only = |id: Id, e: &Entry| e.time >= since && e.size >= filter.size && within.is_none_or(|folder| index.is_within(id, folder)) && filter.fits_kind(std::str::from_utf8(index.name(id)).unwrap_or(""), e.is(FOLDER));
    let sift = Sift { hidden: view.hidden, only: if filter.is_picky() || within.is_some() { Some(&only) } else { None }, near: id };
    page.title = maker.title_of(place, id);
    let home = (wide("This PC"), Place::Home);
    match (&*place, id) {
        (Place::Home, _) => {}
        _ if far.is_some() => page.way = maker.way_far(place),
        (Place::Zip(..), _) => {}
        (Place::JustUsed | Place::Label(_), _) => {
            page.way = vec![home];
        }
        (Place::Compare(at, ..), _) => {
            page.way = index.lookup(at).map_or_else(|| vec![home], |id| {
                let mut way = maker.way(id);
                way.push((maker.title(id), Place::At(at.clone())));
                way
            });
        }
        (Place::Versions(at), _) => {
            page.way = vec![home];
            if let Some((id, up)) = parent(at).and_then(|up| Some((index.lookup(up)?, up))) {
                page.way = maker.way(id);
                page.way.push((maker.title(id), Place::At(up.to_vec())));
            }
        }
        (Place::Biggest(at) | Place::Twice(at) | Place::Best(at) | Place::Hollow(at) | Place::Gone(at) | Place::Happened(at) | Place::Grown(at), _) => {
            page.way = within.map_or_else(Vec::new, |id| maker.way(id));
            page.way.push(within.map_or(home, |id| (maker.title(id), Place::At(at.clone()))));
        }
        (Place::At(_), Some(id)) => {
            page.way = maker.way(id);
        }
        (Place::At(_), None) => {
            page.way = vec![home];
            page.body = Body::Empty("Reading this folder.");
            page.drives = maker.drives;
            return page;
        }
    }

    if let Some(typed) = typed {
        // What you look for is the name of the page now, and the folder you are in is the last step to it.
        let looked = format!("\u{201c}{}\u{201d}", String::from_utf16_lossy(typed).trim());
        page.way.push((std::mem::replace(&mut page.title, wide(&looked)), place.clone()));
        if let Some((at, ends)) = address(typed) {
            address_page(&maker, &mut page, view, at, ends, counting || shelf.is_checking());
            page.drives = maker.drives;
            return page;
        }
        if let Place::Gone(at) = &*place {
            gone_page(&mut page, view, at, Some(typed));
            page.drives = maker.drives;
            return page;
        }
        (page.spread, page.sifts) = (true, true);
        if filter.inside {
            let look = view.inside.get(shelf, Asked { typed: String::from_utf16_lossy(typed).trim().into(), filter, hidden: view.hidden, within: within.map(|id| path(index, id)) });
            let (read, all, over) = look.far();
            let mut ids: Vec<Id> = look.found().iter().filter_map(|path| index.lookup(path)).collect();
            page.about = format!("{} found. ", say::many(ids.len(), "file")) + &if over { format!("{} read. Locked and very big files are left out.", say::many(all, "file")) } else { format!("Read {} of {}.", say::count(read), say::many(all, "file")) };
            page.look = Some(look);
            if ids.is_empty() {
                page.body = Body::Empty(if over { "No file says that." } else { "Reading files. Nothing so far." });
            } else {
                page.body = Body::List;
                ids.truncate(MOST_FOUND);
                let ids = maker.sorted(ids, by);
                maker.groups(&ids, list_by, 0, &mut page.groups);
                page.rows = ids.into_iter().map(|id| maker.row(id)).collect();
            }
            page.drives = maker.drives;
            return page;
        }
        let hits = find_only(index, &String::from_utf16_lossy(typed), MOST_FOUND, sift);
        page.about = format!("{} found{}", say::many(hits.total, "thing"), if within.is_some() { " in here" } else { "" });
        if hits.close {
            page.about = format!("{} close to that", say::many(hits.total, "thing"));
        }
        if hits.total > hits.best.len() {
            page.about += &format!(". These are the best {}.", say::count(hits.best.len()));
        } else if counting {
            page.about += " so far";
        } else if checking {
            page.about += ". Still checking";
        }
        // What went away under that name is told too, if it is not found anyway. One letter fits too much.
        let seen = view.diary.seen().filter(|_| !filter.is_picky() && typed.len() > 1);
        let at = within.map_or(Vec::new(), |id| path(index, id));
        let (gone, all_gone) = seen.as_ref().map_or((Vec::new(), 0), |seen| seen.find(typed, &at, FEW_GONE, |g| !g.is_easy()));
        if hits.best.is_empty() && !gone.is_empty() {
            page.about = "Nothing by that name is there now, but this was".into();
        }
        if hits.best.is_empty() && gone.is_empty() {
            page.body = Body::Empty(match () {
                _ if counting => "Nothing by that name so far. Still reading your drives.",
                _ if checking => "Nothing by that name so far. Still checking what changed since last time.",
                _ if within.is_some() && !filter.is_picky() => "Nothing by that name in here. Try the whole PC.",
                _ if sift.only.is_some() => "Nothing like that. Try any kind, any time and any size.",
                _ => "Nothing by that name. Try fewer letters.",
            });
        } else {
            page.body = Body::List;
            let ids = maker.sorted(hits.best, by);
            if ids.is_empty() {
                // Only what is gone.
            } else if by == Sort::Best {
                page.groups.push(Group { name: if hits.close { "Close to it" } else { "Best first" }.into(), from: 0 });
            } else {
                maker.groups(&ids, by, 0, &mut page.groups);
            }
            page.rows = ids.into_iter().map(|id| maker.row(id)).collect();
            if !gone.is_empty() {
                let name = if all_gone > gone.len() { format!("Not there any more, the last {}", gone.len()) } else { "Not there any more".into() };
                page.groups.push(Group { name, from: page.rows.len() });
                gone.into_iter().for_each(|g| page.put(Extra::gone(g)));
            }
        }
    } else if *place == Place::Home {
        page.body = Body::Home;
        let (far, phones) = extras(view);
        let begin = |page: &mut Page, name: &str| page.groups.push(Group { name: name.into(), from: page.rows.len() });
        begin(&mut page, "Your folders");
        page.rows.extend(maker.known.iter().map(|k| maker.row(k.1)));
        page.rows.extend(maker.pins(view).map(|id| maker.row(id)));
        far.into_iter().for_each(|extra| page.put(extra));
        let leaves = |row: &Row| row.drive.is_some_and(|d| maker.drives[d].can_leave || maker.drives[d].kind == DriveKind::Removable);
        let (plugged, stay): (Vec<Row>, Vec<Row>) = index.inside(TOP).map(|id| maker.row(id)).partition(leaves);
        begin(&mut page, "Drives");
        page.rows.extend(stay);
        begin(&mut page, "Things you plugged in");
        page.rows.extend(plugged);
        phones.into_iter().for_each(|extra| page.put(extra));
        let all = page.rows.len();
        let ends: Vec<usize> = page.groups.iter().skip(1).map(|g| g.from).chain([all]).collect();
        let mut ends = ends.into_iter();
        page.groups.retain(|g| ends.next().is_some_and(|end| end > g.from));
        // Only what stays in the PC counts, unless there is nothing but what was plugged in.
        let stays = |d: &Drive| d.kind == DriveKind::Fixed && !d.can_leave;
        let any = maker.drives.iter().any(stays);
        let free: u64 = maker.drives.iter().filter(|d| !any || stays(d)).map(|d| d.free).sum();
        page.about = match free / A_PHOTO {
            _ if maker.drives.is_empty() => String::new(),
            _ if counting && !page.opening => "Reading your drives, so sizes still grow.".into(),
            0..100 => format!("{} is free. That is nearly full.", say::size(free)),
            photos => format!("Room for about {} more photos. {} is free.", say::count(round_down(photos as usize)), say::size(free)),
        };
    } else if *place == Place::JustUsed {
        (page.spread, page.sifts) = (true, true);
        let ids = maker.sorted(newest_only(index, JUST_USED, now() + DAY, sift), list_by);
        if ids.is_empty() {
            page.body = Body::Empty(if counting { "Reading your drives." } else if sift.only.is_some() { "No files like that." } else { "No files yet." });
        } else {
            page.body = Body::List;
            page.about = format!("The {} that changed last{}", say::many(ids.len(), "file"), if counting { ", as far as we have read" } else { "" });
            maker.groups(&ids, list_by, 0, &mut page.groups);
            page.rows = ids.into_iter().map(|id| maker.row(id)).collect();
        }
    } else if let Place::Biggest(at) = &*place {
        (page.spread, page.sifts) = (true, true);
        let gone = within.is_none() && !at.is_empty();
        let ids = if gone { Vec::new() } else { maker.sorted(biggest_only(index, BIGGEST, sift), list_by) };
        if ids.is_empty() {
            page.body = Body::Empty(match () {
                _ if counting || shelf.is_checking() => "Reading your drives.",
                _ if gone => "This folder is not there any more.",
                _ if filter.is_picky() => "No files like that.",
                _ => "No files in here.",
            });
        } else {
            page.body = Body::List;
            let all = ids.iter().map(|&id| index.get(id).size).sum();
            page.about = format!("The {} that take the most room{}, {} together{}", say::many(ids.len(), "file"), within.map_or(String::new(), |id| format!(" in {}", String::from_utf16_lossy(&maker.title(id)))), say::size(all), if counting { ", as far as we have read" } else { "" });
            maker.groups(&ids, list_by, 0, &mut page.groups);
            page.rows = ids.into_iter().map(|id| maker.row(id)).collect();
        }
    } else if let Place::Twice(at) = &*place {
        (page.spread, page.sifts) = (true, true);
        if within.is_none() && !at.is_empty() {
            page.body = Body::Empty(if counting || shelf.is_checking() { "Reading your drives." } else { "This folder is not there any more." });
        } else {
            let look = view.twice.get(shelf, twice::Asked { at: at.clone(), hidden: view.hidden });
            twice_page(&maker, &mut page, &look, filter);
            page.pairs = Some(look);
        }
    } else if let Place::Best(at) = &*place {
        (page.spread, page.sifts) = (true, true);
        if within.is_none() && !at.is_empty() {
            page.body = Body::Empty(if counting || shelf.is_checking() { "Reading your drives." } else { "This folder is not there any more." });
        } else {
            let look = view.best.get(shelf, best::Asked { at: at.clone(), hidden: view.hidden });
            best_page(&maker, &mut page, &look, filter);
            page.best = Some(look);
        }
    } else if let Place::Hollow(at) = &*place {
        page.spread = true;
        let gone = within.is_none() && !at.is_empty();
        let early = counting || shelf.is_checking();
        let ids = if gone || early { Vec::new() } else { maker.sorted(hollow(&maker, view, within), list_by) };
        if ids.is_empty() {
            page.body = Body::Empty(match () {
                _ if early => "Reading your drives.",
                _ if gone => "This folder is not there any more.",
                _ => "No empty folders.",
            });
        } else {
            page.body = Body::List;
            page.about = format!("{} with nothing in {}, not even something hidden", say::many(ids.len(), "folder"), if ids.len() == 1 { "it" } else { "them" });
            if ids.len() < FEW {
                page.groups.push(Group { name: "Folders".into(), from: 0 });
            } else {
                maker.groups(&ids, list_by, 0, &mut page.groups);
            }
            page.rows = ids.into_iter().map(|id| maker.row(id)).collect();
        }
    } else if let Place::Grown(at) = &*place {
        page.spread = true;
        let gone = within.is_none() && !at.is_empty();
        if gone || counting || shelf.is_checking() {
            page.body = Body::Empty(if gone && !counting && !shelf.is_checking() { "This folder is not there any more." } else { "Reading your drives." });
        } else {
            let known: Vec<Id> = maker.known.iter().map(|k| k.1).collect();
            let all = grow::grown(index, &maker.drives, &view.growth, within, filter.time, since, &known);
            page.about = all.about;
            page.body = if all.lines.is_empty() { Body::Empty("Nothing that takes much room.") } else { Body::List };
            let plus = if all.sizes { "" } else { "+" };
            for (id, more) in all.lines {
                let bulk = say::bulk(more).to_string();
                if page.groups.last().is_none_or(|last| last.name != bulk) {
                    page.groups.push(Group { name: bulk, from: page.rows.len() });
                }
                page.grown.insert(id, format!("{plus}{}", say::size(more)));
                // How full a drive is would hide by how much it grew.
                page.rows.push(Row { drive: None, ..maker.row(id) });
            }
        }
    } else if let Place::Gone(at) = &*place {
        gone_page(&mut page, view, at, None);
    } else if let Place::Happened(at) = &*place {
        if within.is_none() {
            page.body = Body::Empty(if counting || shelf.is_checking() { "Reading your drives." } else { "This folder is not there any more." });
        } else {
            let look = view.happened.get(shelf, happened::Asked { at: at.clone(), hidden: view.hidden });
            happened::fill(&mut page, index, view, at, &look, filter);
            page.events = Some(look);
        }
    } else if let Place::Versions(at) = &*place {
        let file = index.lookup(at).filter(|&id| !index.get(id).is(FOLDER));
        let safe = file.is_none_or(|id| homes(shelf, index, &view.pins).iter().any(|&home| index.is_within(id, home)));
        let is = file.map(|id| (index.get(id).size, index.get(id).time));
        older::fill(&mut page, at, view.versions.of(at), is, (view.versions.is_on(), safe));
    } else if let Place::Label(n) = &*place {
        page.spread = true;
        let all: Vec<Id> = view.labels.iter().filter(|l| l.1 == *n).filter_map(|l| index.lookup(&l.0)).collect();
        let seen: Vec<Id> = all.iter().copied().filter(|&id| view.hidden || !index.get(id).is(HIDDEN | BURIED)).collect();
        page.unseen = all.len() - seen.len();
        if seen.is_empty() {
            page.body = Body::Empty(match () {
                _ if counting || shelf.is_checking() => "Reading your drives.",
                _ if page.unseen > 0 => "Everything with this colour is hidden.",
                _ => "Nothing has this colour now.",
            });
        } else {
            page.body = Body::List;
            page.about = format!("{} with this colour label", say::many(seen.len(), "thing"));
            let ids = maker.sorted(seen, list_by);
            maker.groups(&ids, list_by, 0, &mut page.groups);
            page.rows = ids.into_iter().map(|id| maker.row(id)).collect();
        }
    } else if let Place::Compare(a, b, every) = &*place {
        page.spread = true;
        let look = view.compare.get(shelf, index.changes(), compare::Asked { sides: [a.clone(), b.clone()], every: *every, hidden: view.hidden });
        compare_page(&maker, &mut page, &look);
        page.compared = Some(look);
    } else if let Some(id) = id {
        let e = index.get(id);
        let ids: Vec<Id> = if view.hidden { index.inside(id).collect() } else { index.shown(id).collect() };
        let hidden = index.inside(id).len() - ids.len();
        page.unseen = hidden;
        page.about = folder_about(ids.len(), hidden, e.size, e.is(PARTIAL | CLOSED), counting);
        if e.time > 0 {
            page.about += &format!(". Last changed {}.", say::when(e.time, local(now())));
        }
        if ids.is_empty() {
            page.body = Body::Empty(match () {
                _ if e.is(CLOSED) => "Windows does not let you look in here.",
                _ if !e.is(READ) && counting => "Reading this folder.",
                _ if hidden > 0 => "Everything in here is hidden.",
                _ => "Nothing in here yet.",
            });
            page.about = if hidden > 0 { page.about } else { String::new() };
        } else {
            maker.fill(&mut page, ids, list_by, was);
        }
    }
    page.drives = maker.drives;
    page
}

/// What went away, the last first, in groups by the day.
fn gone_page(page: &mut Page, view: &View, at: &[u16], typed: Option<&[u16]>) {
    page.spread = true;
    let Some(seen) = view.diary.seen() else {
        page.body = Body::Empty("Looking for what went away.");
        return;
    };
    let today = local(now());
    let (mut gone, all) = match typed {
        Some(typed) => seen.find(typed, at, MOST_FOUND, |_| true),
        None => {
            let here = || seen.gone.iter().filter(|g| at.is_empty() || speed_change::is_in(&g.path, at));
            (here().take(MOST_FOUND).collect(), here().count())
        }
    };
    gone.sort_by_key(|g| std::cmp::Reverse(g.seen));
    page.about = about_gone(&seen, gone.len(), all, typed.is_some());
    if gone.is_empty() {
        page.body = Body::Empty(match () {
            _ if typed.is_some() => "Nothing by that name went away.",
            _ if at.is_empty() => "Nothing went away.",
            _ => "Nothing went away from in here.",
        });
        return;
    }
    page.body = Body::List;
    for g in gone {
        let day = say::age(g.seen, today);
        if page.groups.last().is_none_or(|last| last.name != day) {
            page.groups.push(Group { name: day, from: page.rows.len() });
        }
        page.put(Extra::gone(g));
    }
}

fn about_gone(seen: &Seen, shown: usize, all: usize, typed: bool) -> String {
    let since = match seen.start {
        0 => "Only what is in the recycle bin, because nothing else is remembered.".into(),
        start => {
            let d = local(start);
            format!("Remembered since {} {} {}, before that only in part.", d.day, say::month(d.month), d.year)
        }
    };
    match (shown, typed) {
        (0, _) => since,
        (_, true) if all > shown => format!("{} by that name. These are the last {}.", say::many(all, "thing"), say::count(shown)),
        (_, true) => format!("{} by that name", say::many(all, "thing")),
        _ if all > shown => format!("The last {} of {} that moved or went. {since}", say::count(shown), say::many(all, "thing")),
        _ => format!("{} moved or went. {since}", say::many(all, "thing")),
    }
}

/// Photos of the same scene and versions of the same document, each set in a group of its own with the best one first.
fn best_page(maker: &Maker, page: &mut Page, look: &best::Look, filter: Filter) {
    let index = maker.index;
    let far = look.far();
    let over = far == best::Far::Over;
    let (mut photos, mut papers, mut left_out) = (0, 0, false);
    for set in look.found() {
        // It may be a while since they were read. Of what has changed since nobody knows what it is like.
        let there: Vec<(Id, &best::One)> = set.files.iter().filter_map(|one| index.lookup(&one.path).filter(|&id| (index.get(id).size, index.get(id).time) == (one.size, one.time)).map(|id| (id, one))).collect();
        // Without the best one nothing that is said of the others is true.
        let Some(&(first, _)) = there.first().filter(|f| there.len() > 1 && f.1.path == set.files[0].path) else { continue };
        let name = names::text(index.name(first));
        if !filter.fits_kind(&name, false) {
            continue;
        }
        *if set.photos { &mut photos } else { &mut papers } += 1;
        if page.rows.len() + there.len() > MOST_FOUND && !page.rows.is_empty() {
            left_out = true;
            continue;
        }
        let many = say::many(there.len(), if set.photos { "photo" } else { "version" });
        page.groups.push(Group { name: format!("{name}, {many}"), from: page.rows.len() });
        for (n, (id, one)) in there.into_iter().enumerate() {
            let says = if n == 0 { format!("Best: {}{}", one.says[..1].to_lowercase(), &one.says[1..]) } else { one.says.clone() };
            page.why.insert(id, Why { says, more: one.more.clone(), best: n == 0, extra: one.extra });
            page.rows.push(maker.row(id));
        }
    }
    let far = match far {
        best::Far::Looking(_, 0) | best::Far::Over => "Reading your drives.".into(),
        best::Far::Looking(read, all) => format!("Looked at {} of {}.", say::count(read), say::many(all, "photo and document").replace("photo and documents", "photos and documents")),
        best::Far::Comparing(done, total) => format!("Looked closely at {} of {} that are alike.", say::count(done), say::many(total, "photo")),
    };
    if page.rows.is_empty() {
        page.body = Body::Empty(match () {
            _ if !over => "Comparing your photos and documents. Nothing so far.",
            _ if filter.is_picky() => "None of these are alike.",
            _ => "No photos of the same scene, and no documents in more than one version.",
        });
        page.about = if over { String::new() } else { far };
        return;
    }
    page.body = Body::List;
    let sets = [(photos, "photo"), (papers, "document")].into_iter().filter(|s| s.0 > 0).map(|(n, what)| say::many(n, what)).collect::<Vec<_>>().join(" and ");
    page.about = format!("There is more than one version of {sets}. The best one comes first{}", if over { "." } else { ", so far. " });
    if !over {
        page.about += &far;
    }
    if left_out {
        page.about += " These are the newest.";
    }
}

/// Files that are there twice, each set in a group of its own.
fn twice_page(maker: &Maker, page: &mut Page, look: &twice::Look, filter: Filter) {
    let index = maker.index;
    let far = look.far();
    let over = far == twice::Far::Over;
    let (mut spare, mut sets, mut left_out) = (0, 0, false);
    for set in look.found() {
        // It may be a while since they were read. What has changed since is not the same any more.
        let ids: Vec<Id> = set.files.iter().filter_map(|one| index.lookup(&one.path).filter(|&id| (index.get(id).size, index.get(id).time) == (set.size, one.time))).collect();
        let Some(&first) = ids.first().filter(|_| ids.len() > 1) else { continue };
        let name = names::text(index.name(first));
        if !filter.fits_kind(&name, false) {
            continue;
        }
        spare += set.size * (ids.len() as u64 - 1);
        sets += 1;
        if page.rows.len() + ids.len() > MOST_FOUND && !page.rows.is_empty() {
            left_out = true;
            continue;
        }
        page.groups.push(Group { name: format!("{name}, {} each", say::size(set.size)), from: page.rows.len() });
        page.rows.extend(ids.into_iter().map(|id| maker.row(id)));
    }
    let far = match far {
        twice::Far::Looking(_, 0) | twice::Far::Over => "Reading your drives.".into(),
        twice::Far::Looking(read, all) => format!("Looked at {} of {}.", say::count(read), say::many(all, "file")),
        twice::Far::Comparing(done, total) => format!("Compared {} of {}.", say::size(done), say::size(total)),
    };
    if page.rows.is_empty() {
        page.body = Body::Empty(match () {
            _ if !over => "Comparing files. Nothing so far.",
            _ if filter.is_picky() => "No files like that are there twice.",
            _ => "Nothing is there twice.",
        });
        page.about = if over { String::new() } else { far };
        return;
    }
    page.body = Body::List;
    page.about = format!("{} there more than once. With one of each, {} would be free{}", if sets == 1 { "1 file is".into() } else { format!("{} files are", say::count(sets)) }, say::size(spare), if over { "." } else { ", so far. " });
    if !over {
        page.about += &far;
    }
    if left_out {
        page.about += " These take the most room.";
    }
    if over && look.shut() > 0 {
        page.about += &format!(" {} could not be read.", say::many(look.shut(), "file"));
    }
}

/// Folders that hold no file, however deep. Of empty ones in each other only the outer one counts.
/// What is not sure to be empty, or belongs to Windows, to an app or to a tool, is left out.
fn hollow(maker: &Maker, view: &View, within: Option<Id>) -> Vec<Id> {
    let index = maker.index;
    let mut full = vec![false; index.entries().len()];
    let mut fill = |mut id: Id| {
        while id != TOP && !std::mem::replace(&mut full[id as usize], true) {
            id = index.get(id).parent;
        }
    };
    maker.known.iter().for_each(|k| fill(k.1));
    maker.pins(view).for_each(&mut fill);
    index.inside(TOP).for_each(&mut fill);
    within.into_iter().for_each(&mut fill);
    let kept = LINK | CLOSED | PARTIAL | QUIET | if view.hidden { 0 } else { HIDDEN | BURIED };
    for (id, e) in index.entries().iter().enumerate().skip(1) {
        if !e.is(GONE) && (!e.is(FOLDER) || !e.is(READ) || e.is(kept)) {
            fill(id as Id);
        }
    }
    let rules = Rules::of_this_pc();
    let outer = |e: &Entry| e.parent == TOP || full[e.parent as usize];
    let all = index.entries().iter().enumerate().skip(1).filter(|(id, e)| !e.is(GONE) && !full[*id] && outer(e)).map(|(id, _)| id as Id);
    all.filter(|&id| within.is_none_or(|folder| index.is_within(id, folder)) && rules.allow(&path(index, id)).is_ok()).collect()
}

/// What is different in two folders. What is on both sides is shown from the newer one.
fn compare_page(maker: &Maker, page: &mut Page, look: &compare::Look) {
    let index = maker.index;
    let (found, over) = (look.found(), look.is_over());
    let names = compare::names_of(&look.asked.sides);
    let mut last = None;
    for diff in found.diffs.iter() {
        if page.rows.len() == MOST_FOUND {
            break;
        }
        let Some(id) = index.lookup(&join(&look.asked.sides[diff.side()], &diff.way)) else { continue };
        if last != Some(diff.which) {
            last = Some(diff.which);
            let name = match diff.which {
                Which::Only(side) => format!("Only in {}", names[side]),
                Which::Newer(side) => format!("Newer in {}", names[side]),
                Which::Other => "Different, with the same date".into(),
            };
            page.groups.push(Group { name, from: page.rows.len() });
        }
        page.rows.push(maker.row(id));
    }
    page.unseen = found.unseen;
    let (done, total) = look.far();
    let far = if total > 0 { format!("Compared {} of {}.", say::size(done), say::size(total)) } else { String::new() };
    let shut = match found.shut {
        0 => String::new(),
        1 => " 1 thing is a link or closed to you, so nothing is known about it.".into(),
        n => format!(" {} things are links or closed to you, so nothing is known about them.", say::count(n)),
    };
    if page.rows.is_empty() {
        page.body = Body::Empty(match () {
            _ if !over => "Comparing them.",
            _ if found.gone => "One of the two is not there any more.",
            _ if look.asked.every => "They are the same, to the last byte.",
            _ => "They are the same, going by names, sizes and dates.",
        });
        page.about = match () {
            _ if !over => far,
            _ if found.gone => String::new(),
            _ => format!("{} the same.{shut}", if found.same == 1 { "1 file is".into() } else { format!("{} files are", say::count(found.same)) }),
        };
        return;
    }
    page.body = Body::List;
    let n = found.diffs.len();
    page.about = format!("{} different, {} the same.", if n == 1 { "1 thing is".into() } else { format!("{} things are", say::count(n)) }, if found.same == 1 { "1 file is".into() } else { format!("{} files are", say::count(found.same)) });
    if n > page.rows.len() && page.rows.len() == MOST_FOUND {
        page.about += &format!(" These are the first {}.", say::count(MOST_FOUND));
    }
    page.about += &shut;
}

/// So that a guess does not look like a count: 41,768 becomes 41,000.
fn round_down(n: usize) -> usize {
    let step = 10usize.pow(n.max(1).ilog10().saturating_sub(1));
    n / step * step
}

fn folder_about(things: usize, hidden: usize, size: u64, at_least: bool, counting: bool) -> String {
    let more = if hidden > 0 { format!(" and {} hidden", say::count(hidden)) } else { String::new() };
    let size = match size {
        0 => String::new(),
        _ if at_least => format!(", at least {}", say::size(size)),
        _ => format!(", {}{}", say::size(size), if counting { " so far" } else { "" }),
    };
    format!("{}{more}{size}", say::many(things, "thing"))
}

/// The third column: what it is, or where it is.
pub fn what(page: &Page, index: &Index, row: Row) -> String {
    if let Some(extra) = row.extra {
        return page.extras[extra].what.clone();
    }
    if let Some(says) = page.why.get(&row.id).map(|w| &w.says).or_else(|| page.news.get(&row.id).map(|n| &n.says)) {
        return says.clone();
    }
    let e = index.get(row.id);
    if page.spread {
        if e.parent == TOP {
            // On this page a drive stands for what grew in many small places on it.
            return if page.grown.is_empty() { "in This PC" } else { "all over the drive" }.into();
        }
        let up = page.drives.iter().find(|d| index.get(e.parent).parent == TOP && index.name(e.parent) == [d.letter as u8, b':']);
        return format!("in {}", up.map_or_else(|| names::text(index.name(e.parent)), drive_name));
    }
    if let Some(drive) = row.drive {
        return format!("{} free", say::size(page.drives[drive].free));
    }
    match () {
        _ if e.is(LINK) => "leads elsewhere".into(),
        _ if e.is(CLOSED) => "closed to you".into(),
        _ if !e.is(FOLDER) => kinds::called(&names::text(index.name(row.id))),
        _ => inside(page, index, row),
    }
}

/// How much is in a folder.
pub fn inside(page: &Page, index: &Index, row: Row) -> String {
    let e = index.get(row.id);
    match () {
        _ if e.is(LINK) => "leads elsewhere".into(),
        _ if e.is(CLOSED) => "closed to you".into(),
        // How many files it is made of is not how many things are in it.
        _ if is_vault_name(index.name(row.id)) => "Vault".into(),
        _ if !e.is(READ) && page.own.is_some() => "Folder".into(),
        _ if !e.is(READ) && page.opening => String::new(),
        _ if !e.is(READ) => "not read yet".into(),
        _ if page.hidden => say::many(index.inside(row.id).len(), "thing"),
        _ => match (index.shown(row.id).count(), index.inside(row.id).len()) {
            (0, hidden @ 1..) => format!("{} hidden", say::count(hidden)),
            (shown, _) => say::many(shown, "thing"),
        },
    }
}

/// How big it is. A plus means there is more in it that we may not see.
pub fn size(page: &Page, index: &Index, row: Row) -> String {
    if let Some(more) = page.grown.get(&row.id).filter(|_| row.extra.is_none()) {
        return more.clone();
    }
    if let Some(extra) = row.extra {
        return page.extras[extra].size.clone();
    }
    let e = index.get(row.id);
    if let Some(drive) = row.drive {
        let d = &page.drives[drive];
        return say::size(d.total - d.free.min(d.total));
    }
    if e.is(LINK) || page.opening && e.is(FOLDER) {
        return String::new();
    }
    if e.size == 0 {
        return if e.is(FOLDER) { String::new() } else { "empty".into() };
    }
    say::size(e.size) + if e.is(PARTIAL) { "+" } else { "" }
}
