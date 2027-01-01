//! What there is to know about the thing in your hand, or about the page itself if nothing is, and the eight things that
//! can be done then. It is worked out only when something about it changed.

use crate::auto::can_start_from;
use crate::automate::{AUTOMATE, AUTOMATIONS};
use crate::diary::{Gone, Now};
use crate::draw::{Photos, number, plain};
use crate::drawings::{Drawing, sign};
use crate::elsewhere::{self, From};
use crate::hands::Do;
use crate::kinds::{self, Icon, Kind};
use crate::older::{Older, moment};
use crate::page::{self, Body, Page, Place, Row};
use crate::{Act, Files, Pane, say};
use speed_base::index::{CLOSED, FOLDER, HIDDEN, Id, Index, LINK, ONLINE, READ, TOP};
use speed_base::names;
use speed_base::windows::{local, now};
use speed_change::{Path, Rules, join, name_of, parent};
use speed_window::wide;

/// So many names are looked up of what is in a folder.
const NAMES: usize = 200;
/// So many of them are shown with their pictures.
const FEW: usize = 9;
/// A folder with more than this in it is not counted to the end.
const DEEP: usize = 20_000;
/// More picked things than this are not looked into.
const PICKED: usize = 200;

/// One line of what can be done. Without an act it cannot be done now, but it keeps its place.
#[derive(Clone)]
pub struct Job {
    pub sign: Drawing,
    pub words: String,
    pub act: Option<Act>,
}

#[derive(Default)]
pub struct Card {
    key: u64,
    /// The row it is about.
    pub row: usize,
    pub path: Option<Path>,
    /// The person has this in the hand. Otherwise it is about the page.
    pub held: bool,
    pub title: String,
    pub facts: Vec<(&'static str, String)>,
    pub icon: Option<Icon>,
    /// How full a drive is, and how much is free.
    pub tank: Option<(f32, String)>,
    /// All of its picture has to be seen, also in a small frame.
    pub full: bool,
    pub zip: bool,
    /// Photos, films and PDFs have a picture.
    pub photo: Option<Id>,
    /// The same for a file that is in no list, by its place and its date.
    pub picture: Option<(Path, u64)>,
    /// The names of what is in it.
    pub lines: Vec<String>,
    pub rest: Option<String>,
    /// The first of these with their drawings, and four photos if there are so many.
    pub few: Vec<(Icon, String)>,
    pub four: Vec<Id>,
    /// Why there is nothing to see.
    pub none: &'static str,
    pub time: u64,
    /// Text can be read from here.
    pub read: Option<(Path, u64)>,
    /// What was looked for in it.
    pub words: Vec<Vec<u8>>,
    /// Everything there is to know was asked for.
    pub about: bool,
    pub can_tell: bool,
    pub jobs: Vec<Job>,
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

/// The drawing of anything in a list.
pub fn icon_of_id(index: &Index, id: Id) -> Icon {
    let e = index.get(id);
    if e.is(FOLDER) {
        return kinds::folder(None, e.is(LINK), e.is(CLOSED) || page::is_vault_name(index.name(id)), !e.is(READ) || index.inside(id).len() > 0);
    }
    kinds::file(kinds::kind(std::str::from_utf8(index.name(id)).unwrap_or("")))
}

pub fn icon_of(page: &Page, index: &Index, row: Row) -> Icon {
    if let Some(extra) = row.extra {
        return page.extras[extra].icon;
    }
    if let Some(drive) = row.drive {
        return kinds::drive(page.drives[drive].kind, page.drives[drive].can_leave);
    }
    if row.known.is_some() {
        return kinds::folder(row.known, false, false, index.inside(row.id).len() > 0);
    }
    icon_of_id(index, row.id)
}

/// The drawing of the place a side shows, for its title and its tab.
pub fn icon_of_place(pane: &Pane, index: &Index) -> Icon {
    match &pane.place {
        _ if pane.finding() => kinds::FOUND,
        Place::Home => kinds::THIS_PC,
        Place::JustUsed => kinds::USED,
        Place::Biggest(_) => kinds::BIGGEST,
        Place::Twice(_) => kinds::TWICE,
        Place::Best(_) => kinds::BEST,
        Place::Hollow(_) => kinds::HOLLOW,
        Place::Gone(_) => kinds::GONE,
        Place::Happened(_) => kinds::HAPPENED,
        Place::Grown(_) => kinds::BIGGEST,
        Place::Versions(_) => kinds::OLDER,
        Place::Label(n) => kinds::label(*n).icon,
        Place::Compare(..) => kinds::COMPARE,
        Place::Zip(at, inside) if inside.is_empty() && speed_base::lock::is_vault(std::ffi::OsStr::new(&plain(name_of(at)))) => kinds::folder(None, false, true, true),
        Place::Zip(_, inside) if inside.is_empty() => kinds::file(Kind::Zip),
        Place::Zip(..) => kinds::folder(None, false, false, true),
        place => pane.page.spots.iter().find(|s| s.search.is_none() && s.place == *place).map_or_else(|| kinds::folder(None, false, false, pane.page.own.is_some() || matches!(place, Place::At(at) if index.lookup(at).is_some_and(|id| index.inside(id).len() > 0))), |s| s.icon),
    }
}

fn is_photo(index: &Index, id: Id) -> bool {
    let e = index.get(id);
    !e.is(FOLDER | ONLINE) && e.size > 0 && kinds::kind(std::str::from_utf8(index.name(id)).unwrap_or("")) == Kind::Photo
}

impl Card {
    /// The names of these things, with the drawings of the first ones.
    fn show(&mut self, index: &Index, ids: &[Id], all: usize, photos: bool) {
        self.lines = ids.iter().take(NAMES).map(|&id| names::text(index.name(id))).collect();
        self.rest = (all > NAMES).then(|| format!("And {} more.", say::count(all - NAMES)));
        self.few = ids.iter().take(FEW).map(|&id| (icon_of_id(index, id), names::text(index.name(id)))).collect();
        if photos {
            self.four = ids.iter().take(NAMES).copied().filter(|&id| is_photo(index, id)).take(4).collect();
            if self.four.len() < 4 {
                self.four.clear();
            }
        }
    }

    /// What is in a folder: the newest first. One with very many is not sorted for this.
    fn look_in(&mut self, index: &Index, id: Id, hidden: bool, photos: bool) {
        const MOST: usize = 5000;
        let mut ids: Vec<Id> = if hidden { index.inside(id).take(MOST).collect() } else { index.shown(id).take(MOST).collect() };
        let all = if ids.len() < MOST { ids.len() } else { index.inside(id).len() };
        let first = NAMES.min(ids.len());
        if first < ids.len() {
            ids.select_nth_unstable_by_key(first, |&id| std::cmp::Reverse(index.get(id).time));
            ids.truncate(first);
        }
        ids.sort_unstable_by_key(|&id| std::cmp::Reverse(index.get(id).time));
        self.show(index, &ids, all, photos);
    }
}

impl Files {
    /// Brings what is said about every side up to date.
    pub fn prepare(&mut self, index: &Index) {
        self.others_left();
        self.prepare_reel(index);
        for i in 0..self.tabs[self.tab].panes.len() {
            let pane = &self.tabs[self.tab].panes[i];
            let key = number((pane.stamp, pane.held, pane.picked.len(), pane.picked_size, pane.picking, pane.touched, self.tabs[self.tab].panes.len(), (now() / 600_000_000, self.view.pins.len(), self.shelf.is_counting(), self.details, self.glance.turn(), self.hands.history.can_undo())));
            if pane.card.key != key {
                let what = if pane.holds() || !pane.picked.is_empty() { self.in_hand_of(index, i) } else { Vec::new() };
                let jobs = self.jobs(index, i, &what);
                let card = Card { key, row: pane.held, jobs, ..self.card(index, i, &what) };
                self.tabs[self.tab].panes[i].card = card;
            }
        }
    }

    fn card(&self, index: &Index, i: usize, what: &[Path]) -> Card {
        let pane = &self.tabs[self.tab].panes[i];
        let page = &pane.page;
        let its = page.index(index);
        let photos = page.own.as_ref().is_none_or(|own| Photos::of(own) != Photos::None);
        let mut card = Card { none: "Nothing to look at yet.", ..Card::default() };
        if pane.picked.len() > 1 {
            let ids: Vec<Id> = pane.picked.iter().take(PICKED).filter_map(|p| its.lookup(p)).collect();
            card.held = true;
            card.title = format!("{} picked", say::many(pane.picked.len(), "thing"));
            card.show(its, &ids, pane.picked.len(), photos);
            if pane.picked_size > 0 {
                card.facts.push(("Together", say::size(pane.picked_size)));
            }
            // With folders among them, it helps to know how much that really is.
            if pane.picked.len() <= PICKED && page.from().is_none() {
                let (mut files, mut deep, mut cut) = (0, false, false);
                for &id in &ids {
                    if its.get(id).flags & (FOLDER | LINK) == FOLDER && its.get(id).is(READ) {
                        let all = its.deep(id, page.hidden, DEEP);
                        (files, deep, cut) = (files + all.0, true, cut || all.2);
                    } else {
                        files += 1;
                    }
                }
                if deep && !cut && files > 0 {
                    card.facts.push(("In all", say::many(files, "file")));
                }
            }
            return card;
        }
        // One thing: what is picked, or what is in the hand.
        let picked = pane.picked.first().and_then(|p| its.lookup(p)).and_then(|id| page.rows.iter().position(|r| r.id == id && r.extra.is_none()));
        let Some(n) = picked.or((!what.is_empty() || (pane.holds() && page.extra(pane.held).is_some())).then_some(pane.held)).filter(|&n| n < page.rows.len()) else {
            return self.card_of_page(index, i, card);
        };
        self.card_of_row(index, i, n, card, true)
    }

    /// What is seen of the thing at this place on the reel. The one in the hand has more to tell.
    pub fn face(&self, index: &Index, i: usize, n: isize) -> Card {
        let pane = &self.tabs[self.tab].panes[i];
        let card = Card { none: "Nothing to look at yet.", ..Card::default() };
        match usize::try_from(n) {
            Ok(n) if n < pane.page.rows.len() => self.card_of_row(index, i, n, card, false),
            _ => self.card_of_page(index, i, card),
        }
    }

    /// One thing. `full` counts all that is in it, which takes a moment.
    fn card_of_row(&self, index: &Index, i: usize, n: usize, mut card: Card, full: bool) -> Card {
        let pane = &self.tabs[self.tab].panes[i];
        let page = &pane.page;
        let its = page.index(index);
        let today = local(now());
        let may = page.own.as_ref().map_or(Photos::All, |own| Photos::of(own));
        let photos = may != Photos::None;
        let row = page.rows[n];
        card.held = true;
        card.title = plain(&row_name(page, its, n));
        card.icon = Some(icon_of(page, its, row));
        if let Some(gone) = page.extra(n).and_then(|extra| extra.gone.as_ref()) {
            card.gone(gone);
            return card;
        }
        if let Some(older) = page.extra(n).and_then(|extra| extra.version.as_ref()) {
            card.version(older);
            return card;
        }
        if let Some(extra) = page.extra(n) {
            card.facts.push(("Kind", upper(&extra.what)));
            card.none = "Open it to see what is in it.";
            return card;
        }
        let e = *its.get(row.id);
        let path = page::path(its, row.id);
        if let Some(drive) = row.drive {
            card.drive(&page.drives[drive..=drive]);
        } else {
            let name = names::text(its.name(row.id));
            let folder = e.is(FOLDER);
            card.facts.push(("Kind", if folder { "Folder".into() } else { kinds::called(&name) }));
            if folder {
                let mut holds = upper(&page::inside(page, its, row));
                // How much is in it all the way down, if that is more than what one sees first.
                if full && !e.is(LINK) && page.from().is_none() {
                    let (files, folders, cut) = its.deep(row.id, page.hidden, DEEP);
                    if folders > 0 && files > 0 {
                        holds += &if cut { ", very many files in all".into() } else { format!(", {} in all", say::many(files, "file")) };
                    }
                }
                card.facts.push(("Holds", holds));
            }
            if let Some(news) = page.news.get(&row.id) {
                card.facts.push(("Happened", upper(&news.says)));
                card.facts.push(("When", upper(&say::when(news.time, today))));
                card.facts.extend(news.made.iter().map(|made| ("Made here", upper(made))));
            }
            if let Some(why) = page.why.get(&row.id) {
                card.facts.push((if why.best { "The best" } else { "Next to the best" }, why.says.strip_prefix("Best: ").map_or_else(|| why.says.clone(), upper)));
                card.facts.push(("Measured", why.more.clone()));
            }
            let size = page::size(page, its, row);
            if !size.is_empty() {
                card.facts.push(("Size", upper(&size)));
            }
            let when = say::when(e.time, today);
            if !when.is_empty() {
                card.facts.push(("Changed", upper(&when)));
            }
            if row.known.is_none() && e.parent != TOP {
                card.facts.push(("In", self.called_place(page, its, e.parent)));
            }
            let label = page.labels.get(&row.id).map(|&n| format!("{} label", kinds::label(n).name));
            let also = [(ONLINE, "Kept online"), (HIDDEN, "Hidden")].iter().filter(|a| e.is(a.0)).map(|a| a.1.to_string()).chain(label).collect::<Vec<_>>().join(", ");
            if !also.is_empty() {
                card.facts.push(("Also", also));
            }
            card.none = match () {
                _ if folder => "Nothing in this folder.",
                _ if e.is(ONLINE) => "Kept online, so there is no preview.",
                _ if e.size == 0 => "This file is empty.",
                _ => "No preview for this one.",
            };
            if may == Photos::Held && !folder && e.size > 0 {
                card.photo = may.may(kinds::kind(&name), e.size).then_some(row.id);
            } else if !folder && photos && !elsewhere::is_zip(&wide(&name)) && !e.is(ONLINE) && e.size > 0 {
                let sheet = kinds::kind(&name) == Kind::Sheet;
                card.photo = matches!(kinds::kind(&name), Kind::Photo | Kind::Video | Kind::Pdf).then_some(row.id);
                if pane.finding() && pane.filter.inside {
                    card.words = speed_base::words::plain(&plain(pane.field.text()));
                }
                card.read = (!sheet && card.photo.is_none() && speed_base::words::how(&name).is_some()).then(|| (path.clone(), e.time));
            }
        }
        if e.is(FOLDER) && !e.is(LINK) {
            card.look_in(its, row.id, page.hidden, photos);
        }
        // Only what is on a drive has more to tell.
        card.can_tell = !matches!(page.from(), Some(From::Zip | From::Phone));
        card.about = full && self.details && card.can_tell;
        let kind = kinds::kind(&names::text(its.name(row.id)));
        (card.full, card.zip) = (kind == Kind::Pdf, kind == Kind::Zip);
        (card.path, card.time) = (Some(path), e.time);
        card
    }

    fn called_place(&self, page: &Page, index: &Index, id: Id) -> String {
        let e = index.get(id);
        let drive = page.drives.iter().find(|d| e.parent == TOP && index.name(id) == [d.letter as u8, b':']);
        drive.map_or_else(|| names::text(index.name(id)), page::drive_name)
    }

    /// Nothing is in the hand, so it is about the page.
    fn card_of_page(&self, index: &Index, i: usize, mut card: Card) -> Card {
        let pane = &self.tabs[self.tab].panes[i];
        let page = &pane.page;
        let its = page.index(index);
        card.title = plain(&page.title);
        card.icon = Some(icon_of_place(pane, index));
        if pane.finding() {
            card.title = "Found".into();
            card.facts.push(("Files", say::count(page.rows.len())));
            return card;
        }
        let at = match &pane.place {
            Place::Home => {
                let stay: Vec<_> = page.drives.iter().filter(|d| !d.can_leave && d.kind == speed_base::windows::DriveKind::Fixed).cloned().collect();
                card.drive(&stay);
                return card;
            }
            Place::At(at) => its.lookup(at),
            Place::Zip(zip, inside) => its.lookup(&if inside.is_empty() { zip.clone() } else { join(zip, inside) }),
            Place::Gone(_) => {
                card.facts.push(("Things", say::count(page.rows.len())));
                let binned = page.extras.iter().filter(|e| e.gone.as_ref().is_some_and(|g| matches!(g.fate, Now::Bin(_)))).count();
                card.facts.push(("In the bin", say::count(binned)));
                return card;
            }
            Place::Versions(at) => {
                card.facts.push(("Versions", say::count(page.extras.iter().filter(|e| e.version.as_ref().is_some_and(|v| !v.now)).count())));
                card.facts.push(("Of", plain(name_of(at))));
                if page.body == Body::List {
                    card.none = "Choose one to see how it was.";
                }
                return card;
            }
            Place::Hollow(_) | Place::Label(_) | Place::Grown(_) | Place::Happened(_) => {
                card.facts.push((if let Place::Label(_) | Place::Grown(_) | Place::Happened(_) = pane.place { "Things" } else { "Folders" }, say::count(page.rows.len())));
                return card;
            }
            Place::Compare(..) => {
                if let Some(look) = &page.compared {
                    card.facts.extend([("Different", say::count(look.found().diffs.len())), ("The same", say::count(look.found().same))]);
                }
                return card;
            }
            Place::JustUsed | Place::Biggest(_) | Place::Twice(_) | Place::Best(_) => {
                card.facts.push(("Files", say::count(page.rows.len())));
                let all: u64 = page.rows.iter().filter(|r| r.extra.is_none()).map(|r| its.get(r.id).size).sum();
                card.facts.push(("Together", say::size(all)));
                return card;
            }
        };
        let Some(id) = at else { return card };
        let e = *its.get(id);
        if let Some(drive) = page.drives.iter().position(|d| page.own.is_none() && e.parent == TOP && its.name(id) == [d.letter as u8, b':']) {
            card.drive(&page.drives[drive..=drive]);
            return card;
        }
        card.facts.push(("Kind", match &pane.place {
            Place::Zip(_, inside) if inside.is_empty() && page.own.as_ref().is_some_and(|o| o.vault) => "Vault".into(),
            Place::Zip(zip, inside) if inside.is_empty() => kinds::called(&plain(name_of(zip))),
            _ => "Folder".into(),
        }));
        card.facts.push(("Holds", say::many(page.rows.len(), "thing")));
        if e.size > 0 {
            card.facts.push(("Size", say::size(e.size)));
        }
        let when = say::when(e.time, local(now()));
        if !when.is_empty() {
            card.facts.push(("Changed", upper(&when)));
        }
        if let Some((up, _)) = page.way.last().filter(|_| page.way.len() > 1) {
            card.facts.push(("In", plain(up)));
        }
        card.look_in(its, id, page.hidden, !matches!(page.from(), Some(From::Zip | From::Phone)));
        card
    }

    /// Always eight, so what stands below them never moves.
    fn jobs(&self, index: &Index, i: usize, what: &[Path]) -> Vec<Job> {
        let pane = &self.tabs[self.tab].panes[i];
        let page = &pane.page;
        let job = |sign: Drawing, words: &str, act: Act| Job { sign, words: words.into(), act: Some(act) };
        let only = |on: bool, job: Job| Job { act: job.act.filter(|_| on), ..job };
        let (here, to) = (|act: Do| Act::For(i, act), |act: Do| Act::To(i, act));
        let find = job(sign::FIND, "Find a file", Act::Find(i));
        let undo = only(self.hands.history.can_undo(), job(sign::UNDO, "Take the last thing back", here(Do::Undo)));
        // Where nothing can begin, this shows all there are.
        let own_folder = pane.folder().filter(can_start_from);
        let automate = job(sign::AUTOMATE, match &own_folder { Some(at) if at.len() < 3 => "Automate this drive", Some(_) => AUTOMATE, None => AUTOMATIONS }, here(Do::Automate));
        let own = page.from();
        if let Some(gone) = pane.gone(&[]) {
            return vec![
                match &gone.fate {
                    Now::Here(_) => job(sign::OPEN, "Show where it is", here(Do::ShowGone)),
                    Now::Bin(_) => job(sign::BACK, if gone.along { "Put its folder back" } else { "Put it back" }, here(Do::PutBack)),
                    Now::Net(_) => job(sign::BACK, "Put it back", here(Do::PutBack)),
                    Now::Lost => only(false, job(sign::BACK, "Put it back", here(Do::PutBack))),
                },
                job(sign::MOVE, "Go to where it was", here(Do::WasIn)),
                job(sign::ADDRESS, "Copy its old address", here(Do::CopyWas)),
                find,
                only(pane.place != Place::Gone(Vec::new()), job(sign::USED, "See all that is gone", here(Do::AllGone))),
                job(sign::TAB, "Open another tab", Act::NewTab),
                automate,
                undo,
            ];
        }
        if let Some(older) = pane.version() {
            return vec![
                job(sign::OPEN, if older.now { "Open it" } else { "Open a copy of it" }, Act::Open(i)),
                only(!older.now, job(sign::BACK, "Go back to this one", here(Do::GoBackTo))),
                only(!older.now, job(sign::SAVE, "Save it as a new file", here(Do::CopyOut))),
                job(sign::FOLDER, "Show its folder", here(Do::Show)),
                find,
                only(!older.now, job(sign::DELETE, "Delete this version", here(Do::DropVersion))),
                automate,
                undo,
            ];
        }
        if what.is_empty() {
            if pane.made_in().is_some() {
                let some = (0..page.rows.len()).any(|n| pane.can_pick(n));
                return vec![
                    job(sign::FOLDER, "Make a new folder", here(Do::NewFolder)),
                    job(sign::NOTE, "Write a new note", here(Do::NewFile)),
                    find,
                    only(some, job(sign::PICK, "Pick everything", here(Do::PickAll))),
                    only(some && own.is_none(), job(sign::BIG, "See the biggest in here", here(Do::Biggest))),
                    job(sign::ADDRESS, "Copy this address", here(Do::CopyPath)),
                    automate,
                    undo,
                ];
            }
            let two = self.tabs[self.tab].panes.len() == 2;
            let shut = page.own.as_ref().filter(|o| matches!(pane.place, Place::Zip(..)) && (o.asks || o.unlocked));
            return vec![
                find,
                match shut {
                    Some(own) if own.asks => job(sign::LOCK, "Type the password", here(Do::Unlock)),
                    Some(_) => job(sign::LOCK, "Lock it now", here(Do::LockUp)),
                    None => only(pane.place != Place::JustUsed, job(sign::USED, "See what you just used", Act::JustUsed)),
                },
                if matches!(pane.place, Place::Zip(..)) { job(sign::UNZIP, if page.own.as_ref().is_some_and(|o| o.vault) { "Take all of it out" } else { "Unpack all of it" }, here(Do::Unpack)) } else { only(pane.place != Place::Biggest(Vec::new()), job(sign::BIG, "See the biggest files", here(Do::Biggest))) },
                job(sign::ADDRESS, "Go to an address", Act::Address(i)),
                if matches!(pane.place, Place::Zip(..) | Place::Best(_)) { job(sign::TAB, "Open another tab", Act::NewTab) } else { job(sign::BEST, "See which is the best", here(Do::Best)) },
                job(sign::SIDE, if two { "See one place only" } else { "See two places at once" }, Act::Sides),
                automate,
                undo,
            ];
        }
        let one = if let [one] = what { Some(one) } else { None };
        let its = page.index(index);
        let e = one.and_then(|one| its.lookup(one)).map(|id| *its.get(id));
        let folder = e.is_none_or(|e| e.is(FOLDER));
        let ours = matches!(own, None | Some(From::Net));
        if let Some(one) = one.filter(|one| page.body == Body::Home || parent(one).is_none()) {
            let leaves = one.len() == 2 && page.drives.iter().any(|d| d.can_leave && one[0] == d.letter as u16);
            return vec![
                job(sign::OPEN, "Open it", Act::Open(i)),
                job(sign::TAB, "Open it in a new tab", to(Do::InTab)),
                only(e.is_some() && own.is_none(), job(sign::BIG, "See the biggest in it", to(Do::Biggest))),
                job(sign::ADDRESS, "Copy its address", to(Do::CopyPath)),
                find,
                if leaves { job(sign::EJECT, "Take it out safely", to(Do::TakeOut)) } else { job(sign::USED, "See what you just used", Act::JustUsed) },
                only(e.is_some() && own.is_none() && can_start_from(one), job(sign::AUTOMATE, "Automate this drive", to(Do::Automate))),
                undo,
            ];
        }
        let rules = Rules::of_this_pc();
        let may = ours && what.iter().all(|p| rules.allow(p).is_ok());
        let zip = one.is_some_and(|one| !folder && ours && elsewhere::is_zip(name_of(one)));
        let it = if one.is_some() { "it".into() } else { format!("all {}", say::count(what.len())) };
        vec![
            if one.is_some() { job(sign::OPEN, if zip { "Look inside" } else { "Open it" }, Act::Open(i)) } else { job(sign::PICK, "Pick nothing", here(Do::Clear)) },
            only(may, job(sign::RENAME, &format!("Rename {it}"), to(Do::Rename))),
            only(may, job(sign::MOVE, &format!("Move {it}"), to(Do::Move))),
            job(sign::COPY, &format!("Copy {it}"), to(Do::Copy)),
            if zip { job(sign::UNZIP, "Unpack it", to(Do::Unpack)) } else { only(may, job(sign::ZIP, &format!("Make a zip of {it}"), to(Do::Pack))) },
            match one {
                None => job(sign::ADDRESS, "Copy their addresses", to(Do::CopyPath)),
                Some(_) if page.spread => job(sign::FOLDER, "Show its folder", to(Do::Show)),
                Some(_) => job(sign::ADDRESS, "Copy its address", to(Do::CopyPath)),
            },
            only(may || page.own.as_ref().is_some_and(|o| o.vault), job(sign::DELETE, &format!("Delete {it}"), to(Do::Delete))),
            match one {
                Some(one) if folder && e.is_some() && ours && can_start_from(one) => job(sign::AUTOMATE, AUTOMATE, to(Do::Automate)),
                _ => undo,
            },
        ]
    }
}

impl Card {
    /// What is known about something that is not where it was.
    fn gone(&mut self, gone: &Gone) {
        let today = local(now());
        let text = |path: &[u16]| String::from_utf16_lossy(path);
        self.facts.push(("Kind", if gone.folder { "Folder".into() } else { kinds::called(&text(name_of(&gone.path))) }));
        self.facts.push(("Was in", text(parent(&gone.path).unwrap_or_default())));
        self.facts.push(match gone.since {
            0 => ("Went", upper(&say::when(gone.seen, today))),
            since if since == gone.seen => ("Last opened", format!("{}. It went after that", upper(&say::when(since, today)))),
            since => ("Went", format!("After {}, {}", say::when(since, today), "while this was closed")),
        });
        self.facts.push(("Now", match &gone.fate {
            Now::Here(at) => text(at),
            Now::Bin(_) if !gone.along => "In the recycle bin".into(),
            _ => upper(&gone.says()),
        }));
        if gone.size > 0 {
            self.facts.push(("Size", say::size(gone.size)));
        }
        self.none = match &gone.fate {
            Now::Here(_) => "It is still there, in another place or under another name.",
            Now::Bin(_) if gone.along => "It went to the recycle bin with the folder it was in.",
            Now::Bin(_) => "It is in the recycle bin and can come back.",
            Now::Net(_) if gone.folder => "It was deleted for good. What the safety net holds of it can come back.",
            Now::Net(_) => "It was deleted for good. The safety net holds it, so it can come back.",
            Now::Lost if gone.deleted => "It was deleted for good. With the safety net on, the next one can come back.",
            Now::Lost if gone.away => "It was on a drive that is not plugged in now.",
            Now::Lost => "It was not found on your drives or in the recycle bin.",
        };
    }

    /// How a document was at some time, or how it is now.
    fn version(&mut self, older: &Older) {
        let (name, today) = (plain(name_of(&older.of)), local(now()));
        self.facts.push(("Kind", kinds::called(&name)));
        self.facts.push((if older.now { "Changed" } else { "Saved" }, moment(older.kept.saved, today)));
        self.facts.push(("Size", upper(&say::size(older.kept.size))));
        self.facts.push(("Of", name.clone()));
        self.none = if older.kept.size == 0 { "This file is empty." } else { "No preview for this one." };
        let at = (older.kept.at.clone(), older.kept.time);
        match kinds::kind(&name) {
            Kind::Pdf => self.picture = Some(at.clone()),
            Kind::Sheet => {}
            _ => self.read = (older.kept.size > 0 && speed_base::words::how(&name).is_some()).then(|| at.clone()),
        }
        (self.path, self.time) = (Some(at.0), at.1);
    }

    /// How full these drives are together.
    fn drive(&mut self, drives: &[speed_base::windows::Drive]) {
        let (total, free) = drives.iter().fold((0, 0), |all, d| (all.0 + d.total, all.1 + d.free.min(d.total)));
        if total == 0 {
            return;
        }
        let used = ((total - free) as f64 / total as f64) as f32;
        self.tank = Some((used.clamp(0.01, 1.0), say::size(free)));
        self.facts.extend([("Free", say::size(free)), ("In use", say::size(total - free)), ("Room in all", say::size(total))]);
    }
}
