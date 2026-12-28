//! The page with all versions of one document, and the dialogs that belong to it. How they come about is in
//! `versions.rs`.

use crate::hands::Do;
use crate::page::{Body, Extra, Group, Page, Place};
use crate::talk::{Dialog, Part, Sheet, Talk};
use crate::versions::{BIGGEST, MOST, ROOMS, Versions};
use crate::{Act, Files, kinds, say};
use speed_change::names::ending_at;
use speed_base::windows::{Local, local, now};
use speed_change::versions::{Kept, let_go};
use speed_change::{Job, Path, name_of, parent};

/// What it is called in every menu.
pub const OLDER: &str = "Older versions";
pub const ABOUT: &str = "Older versions of documents";
/// The numbers of the buttons. Those before them are for how much room there is.
pub const GO: usize = 10;
pub const OFF: usize = 11;
pub const DROP: usize = 12;

/// One row of the page: a version, or the document as it is now.
#[derive(Clone, Debug, PartialEq)]
pub struct Older {
    pub kept: Kept,
    /// The document it is of.
    pub of: Path,
    pub now: bool,
}

/// "Today 14:32", "24 Dec 09:05", "24 Dec 2025 09:05"
pub fn moment(time: u64, today: Local) -> String {
    let d = local(time);
    let day = match say::day(today) - say::day(d) {
        0 => "Today".into(),
        1 => "Yesterday".into(),
        _ => format!("{} {}{}", d.day, say::month(d.month), if d.year == today.year { String::new() } else { format!(" {}", d.year) }),
    };
    format!("{day} {:02}:{:02}", d.hour, d.minute)
}

/// The name of a version outside of here: "Letter (24 Dec 2026 14.32).docx". Word opens no two documents that are called
/// the same, so a copy never has the name of its document.
pub fn dated(name: &[u16], time: u64) -> Vec<u16> {
    const MOST: usize = 200;
    let (d, end) = (local(time), ending_at(name, false));
    let mut stem = &name[..end.min(MOST)];
    if stem.last().is_some_and(|c| (0xD800..0xDC00).contains(c)) {
        stem = &stem[..stem.len() - 1];
    }
    let date = format!(" ({} {} {} {:02}.{:02})", d.day, say::month(d.month), d.year, d.hour, d.minute);
    [stem, &date.encode_utf16().collect::<Vec<_>>(), &name[end..]].concat()
}

/// How much was written or taken away since the one before.
fn change(size: u64, before: Option<u64>) -> String {
    match before {
        None => "The first one kept".into(),
        Some(before) if size != before && size.abs_diff(before) < 1000 => format!("A little {} than before", if size > before { "more" } else { "less" }),
        Some(before) if size > before => format!("{} more than before", say::size(size - before)),
        Some(before) if size < before => format!("{} less than before", say::size(before - size)),
        Some(_) => "As big as before".into(),
    }
}

fn whole(room: u64) -> String {
    format!("{} GB", room / 1_000_000_000)
}

/// Fills the page. `is` is how big the document is now and when it was changed, and `safe` whether this is a place where
/// documents are looked after.
pub fn fill(page: &mut Page, at: &[u16], all: Vec<Kept>, is: Option<(u64, u64)>, (on, safe): (bool, bool)) {
    page.spread = true;
    let today = local(now());
    let same = |k: &Kept| is == Some((k.size, k.time));
    // The newest one mostly is the document as it is now, and that stands on top already.
    let shown = &all[all.first().is_some_and(same) as usize..];
    if shown.is_empty() {
        page.body = Body::Empty(match () {
            _ if !on => "Older versions are turned off.",
            _ if !safe => "Versions are kept of what is in Desktop, Documents, Downloads, Pictures, Music and Videos, and in folders you pinned. This one is somewhere else.",
            _ if is.is_none() => "There are no versions of this one, and it is not there any more.",
            _ if is.is_some_and(|(size, _)| size > BIGGEST) => "This one is over 100 MB, so no versions of it are kept.",
            _ => "No older versions yet. Each time you save it, a copy is kept here.",
        });
        return;
    }
    page.body = Body::List;
    let room: u64 = all.iter().map(|k| k.size).sum();
    page.about = format!("{}, {} together.{}", say::many(shown.len(), "older version"), say::size(room), if is.is_none() { " The document itself is not there any more." } else { "" });
    let name = String::from_utf16_lossy(name_of(at));
    let icon = kinds::file(kinds::kind(&name));
    let place = Place::At(parent(at).unwrap_or_default().to_vec());
    let mut put = |group: String, title: String, what: String, size: u64, older: Older| {
        if page.groups.last().is_none_or(|last| last.name != group) {
            page.groups.push(Group { name: group, from: page.rows.len() });
        }
        page.put(Extra { name: title.encode_utf16().collect(), place: place.clone(), what, size: say::size(size), icon, gone: None, version: Some(Box::new(older)) });
    };
    if let Some((size, time)) = is {
        let kept = Kept { at: at.to_vec(), id: 0, saved: time, size, time };
        put("Now".into(), "As it is now".into(), format!("Changed {}", say::when(time, today)), size, Older { kept, of: at.to_vec(), now: true });
    }
    for (n, k) in shown.iter().enumerate() {
        let what = if same(k) { "The same as it is now".into() } else { change(k.size, shown.get(n + 1).map(|b| b.size)) };
        put(say::age(k.saved, today), moment(k.saved, today), what, k.size, Older { kept: k.clone(), of: at.to_vec(), now: false });
    }
}

/// Turns it on or off, and says what it does.
pub struct Keeping {
    room: usize,
    /// The document whose versions were asked for.
    then: Option<Path>,
}

impl Keeping {
    fn new(versions: &Versions, then: Option<Path>) -> Keeping {
        Keeping { room: ROOMS.iter().position(|&r| r == versions.limit()).unwrap_or(1), then }
    }
}

impl Dialog for Keeping {
    fn sheet(&self, files: &Files) -> Option<Sheet> {
        let versions = &files.view.versions;
        let (on, holds) = (versions.is_on(), versions.holds());
        let act = |text: &str, n: usize| (text.to_string(), Act::Do(Do::Tick(n)));
        let mut parts = vec![
            Part::Words("Each time you save a document, a copy of it is kept. So you can look at how it was yesterday or last week, and go back to it.".into()),
            Part::Words("This is for written documents, spreadsheets, slides, PDFs and notes in Desktop, Documents, Downloads, Pictures, Music and Videos, and in the folders you pinned.".into()),
            Part::Words(format!("The copies stay on this PC, and each one needs as much room as the document. When the room is full the oldest go first, and one document has {MOST} at most. Files over {} MB, files that are kept online and drives you pull out are left out.", BIGGEST / 1_000_000)),
            Part::Head("So much room they may take".into()),
        ];
        parts.extend(ROOMS.iter().enumerate().map(|(n, &room)| Part::one_of(n == self.room, format!("Up to {}", whole(room)), "", n)));
        if on {
            parts.push(Part::Words(match holds.versions {
                0 => "Now there are none yet.".into(),
                n => format!("Now there are {} of {}. They take {}.", say::many(n, "version"), say::many(holds.documents, "document"), say::size(holds.room)),
            }));
        }
        if holds.versions > 0 {
            parts.push(Part::Words("If you turn it off, all versions are deleted for good. Your documents stay as they are.".into()));
        }
        let mut buttons = vec![(if on { "Close" } else { "Leave it off" }.to_string(), Act::Do(Do::Hide))];
        if !on {
            buttons.push(act("Turn it on", GO));
        } else {
            if ROOMS[self.room] != versions.limit() {
                buttons.push(act(&format!("Give them {}", whole(ROOMS[self.room])), GO));
            }
            buttons.push(act("Turn it off", OFF));
        }
        Some(Sheet { which: 16, title: ABOUT.into(), parts, buttons })
    }

    fn press(&mut self, n: usize, files: &mut Files) -> bool {
        let was = files.view.versions.is_on();
        match n {
            GO => {
                files.view.versions.turn(true, ROOMS[self.room]);
                files.tell(if was { format!("Versions may take up to {} now.", whole(ROOMS[self.room])) } else { "Older versions are kept from now on. The first time it takes a while to go through your documents.".into() });
                if let Some(at) = self.then.take() {
                    files.go(Place::Versions(at));
                }
            }
            OFF => {
                files.view.versions.turn(false, ROOMS[self.room]);
                files.tell("No versions are kept any more, and those there were are being deleted.");
            }
            n if n < ROOMS.len() => {
                self.room = n;
                return false;
            }
            _ => return false,
        }
        files.stale = true;
        true
    }
}

/// Asks before a version goes.
struct Dropping(Older);

impl Dialog for Dropping {
    fn sheet(&self, _: &Files) -> Option<Sheet> {
        let Older { kept, of, .. } = &self.0;
        let words = format!("This is how {} was: {}, {}. Deleted, nothing can bring this version back. The document and its other versions stay as they are.", say::cut(&String::from_utf16_lossy(name_of(of)), 60), moment(kept.saved, local(now())), say::size(kept.size));
        Some(Sheet { which: 17, title: "Delete this version for good?".into(), parts: vec![Part::Words(words)], buttons: vec![("Keep it".into(), Act::Do(Do::Hide)), ("Delete it for good".into(), Act::Do(Do::Tick(DROP)))] })
    }

    fn press(&mut self, n: usize, files: &mut Files) -> bool {
        if n == DROP {
            let gone = let_go(&self.0.kept.at);
            files.tell(if gone { "That version is gone." } else { "That version could not be deleted. Another app may have it open." });
            files.view.versions.look();
            files.stale = true;
        }
        n == DROP
    }
}

impl Files {
    /// All versions of a document. If none are kept, it says first what that would mean.
    pub fn show_older(&mut self, at: Path) {
        if self.view.versions.is_on() || !self.view.versions.of(&at).is_empty() {
            self.view.versions.look();
            self.go(Place::Versions(at));
        } else {
            self.ask_versions(Some(at));
        }
    }

    pub fn ask_versions(&mut self, then: Option<Path>) {
        self.view.versions.look();
        let keeping = Keeping::new(&self.view.versions, then);
        self.open_talk(Talk::Own(Box::new(keeping)));
    }

    pub fn ask_drop(&mut self, older: Older) {
        self.open_talk(Talk::Own(Box::new(Dropping(older))));
    }

    /// The document gets this version back, or it goes next to it under a name with its date.
    pub fn bring_back(&mut self, older: Older, beside: bool) {
        let Some(own) = crate::net::own() else { return };
        let name = beside.then(|| dated(name_of(&older.of), older.kept.saved));
        self.order(Job::GoBack { what: older.of, from: older.kept.at, beside: name, own });
    }

    /// A version is never opened itself, or it would be changed. Other apps get a copy of it.
    pub fn open_version(&mut self, older: Older) {
        if older.now {
            return self.run(older.of);
        }
        let name = dated(name_of(&older.of), older.kept.saved);
        self.tell(format!("Opening a copy of this version. What you change in it stays in the copy, called {}.", String::from_utf16_lossy(&name)));
        self.run_from(older.kept.at, name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: u64 = 3600 * 10_000_000;

    fn version(saved: u64, size: u64) -> Kept {
        Kept { at: format!(r"C:\v\{saved}").encode_utf16().collect(), id: 1, saved, size, time: saved }
    }

    #[test]
    fn the_page_says_what_each_version_is() {
        let (at, now) = (speed_window::wide(r"C:\Docs\Letter.docx"), now());
        let all = vec![version(now - HOUR, 9000), version(now - 100 * HOUR, 5000), version(now - 101 * HOUR, 7000), version(now - 9000 * HOUR, 7000)];
        // The newest is the document as it is now, so it is there once.
        let mut page = Page::default();
        fill(&mut page, &at, all.clone(), Some((9000, now - HOUR)), (true, true));
        let what: Vec<&str> = page.extras.iter().map(|e| &e.what[..]).collect();
        assert_eq!(page.rows.len(), 4);
        assert!(page.extras[0].version.as_ref().unwrap().now && what[0].starts_with("Changed "));
        assert_eq!(what[1..], ["2 KB less than before".replace("2 KB", &say::size(2000)), "As big as before".into(), "The first one kept".into()]);
        assert_eq!(page.about, format!("3 older versions, {} together.", say::size(28000)));
        assert_eq!(page.groups[0].name, "Now");
        // Gone back to an older one: that one is the same as now, and what was there before is a version too.
        let mut page = Page::default();
        fill(&mut page, &at, all.clone(), Some((5000, now - 100 * HOUR)), (true, true));
        assert_eq!((page.rows.len(), &page.extras[2].what[..]), (5, "The same as it is now"));
        // It is gone, but all of its versions are there.
        let mut page = Page::default();
        fill(&mut page, &at, all, None, (true, true));
        assert_eq!(page.rows.len(), 4);
        assert!(!page.extras[0].version.as_ref().unwrap().now && page.about.contains("not there any more"));
    }

    #[test]
    fn without_older_versions_it_says_why() {
        let says = |all: Vec<Kept>, is, how| {
            let mut page = Page::default();
            fill(&mut page, &speed_window::wide(r"C:\a.txt"), all, is, how);
            if let Body::Empty(words) = page.body { words } else { "" }
        };
        assert!(says(vec![], Some((5, 5)), (true, true)).starts_with("No older versions yet"));
        assert!(says(vec![version(5, 5)], Some((5, 5)), (true, true)).starts_with("No older versions yet"));
        assert!(says(vec![], Some((5, 5)), (true, false)).contains("somewhere else"));
        assert!(says(vec![], Some((BIGGEST + 1, 5)), (true, true)).contains("over 100 MB"));
        assert!(says(vec![], None, (true, true)).contains("not there any more"));
        assert!(says(vec![], Some((5, 5)), (false, true)).contains("turned off"));
    }

    #[test]
    fn a_copy_never_has_the_name_of_its_document() {
        let name = String::from_utf16(&dated(&speed_window::wide("My letter.v2.docx"), now())).unwrap();
        assert!(name.starts_with("My letter.v2 (") && name.ends_with(").docx") && !name.contains(':'), "{name}");
        assert!(dated(&vec![97; 250], now()).len() < 255);
        let d = local(now());
        assert_eq!(moment(now(), d), format!("Today {:02}:{:02}", d.hour, d.minute));
    }
}
