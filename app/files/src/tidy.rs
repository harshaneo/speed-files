//! Folders that tidy themselves: videos in Downloads go to Downloads\Videos, and so on. It works while Speed Files is
//! open, and catches up when it opens. Only files that lie directly in the folder are moved, and only when they have
//! been left in peace for a while: a browser may still be loading them.

use crate::elsewhere::is_far;
use crate::hands::{Do, text};
use crate::kinds::{Kind, ending, kind};
use crate::page::path;
use crate::rules::{Rules, Tidy};
use crate::talk::{Dialog, Part, Sheet, Talk};
use crate::{Act, Files, say};
use speed_base::index::{FOLDER, HIDDEN, Index, LINK, ONLINE, SYSTEM};
use speed_change::{Done, Job, Path, Step, is_in, join, name_of, parent, same_name};
use speed_window::wide;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant, SystemTime};

/// The folders that files are sorted into. The numbers are kept, so a new one goes to the end, and there can be 8.
pub const GROUPS: [(&str, &str); 6] = [("Videos", ""), ("Photos", ""), ("Music", ""), ("Documents", "PDFs, texts, sheets and slides"), ("Zips", ""), ("Programs", "Installers and other programs. Leave this out if a program runs from this folder.")];

/// All but programs: one that runs from there may need the files next to it.
const FIRST: u8 = 0b01_1111;

pub fn group(name: &str) -> Option<usize> {
    Some(match kind(name) {
        Kind::Video => 0,
        Kind::Photo => 1,
        Kind::Music => 2,
        Kind::Pdf | Kind::Document | Kind::Sheet | Kind::Slides => 3,
        // Most other texts belong to a program or a website.
        Kind::Text if ending(name).is_some_and(|end| end.eq_ignore_ascii_case("txt")) => 3,
        Kind::Zip => 4,
        Kind::App if ending(name).is_some_and(|end| ["exe", "msi", "msix", "appx"].iter().any(|e| end.eq_ignore_ascii_case(e))) => 5,
        _ => return None,
    })
}

/// So long a file has to stay just as it is before it is moved without a press.
const SETTLED: Duration = Duration::from_secs(10);
/// What did not work is tried again after this long.
const AGAIN: Duration = Duration::from_secs(120);

/// What the app knows about its rules, and what waits.
pub struct Tidying {
    pub rules: Rules,
    /// When the file they are in was changed last.
    read: Option<SystemTime>,
    /// The list was this old when it was looked through last.
    age: Option<u64>,
    /// Something waits until then.
    due: Option<Instant>,
    seen: HashMap<Path, (u64, u64, Instant)>,
    tried: HashMap<Path, Instant>,
    /// When it was looked last whether what stays by itself is still there.
    pruned: Option<Instant>,
    looked: Option<Instant>,
    /// Somebody already sleeps until it is time to look again.
    waking: Arc<AtomicBool>,
}

impl Tidying {
    pub fn new() -> Tidying {
        Tidying { rules: Rules::load(), read: Rules::kept_at(), age: None, due: None, seen: HashMap::new(), tried: HashMap::new(), pruned: None, looked: None, waking: Arc::default() }
    }

    pub fn keep(&mut self) {
        self.rules.keep();
        self.read = Rules::kept_at();
        self.age = None;
    }

    /// Another window may have changed them.
    pub fn fresh(&mut self) {
        let now = Rules::kept_at();
        if now != self.read {
            (self.rules, self.read, self.age) = (Rules::load(), now, None);
        }
    }
}

/// The files directly in this folder that belong into one of these groups, with their size and date.
fn loose(index: &Index, at: &Path, groups: u8, alone: &[Path]) -> Vec<(usize, Path, u64, u64)> {
    let Some(id) = index.lookup(at).filter(|&id| index.get(id).is(FOLDER)) else { return Vec::new() };
    let mut found: Vec<(usize, Path, u64, u64)> = Vec::new();
    for id in index.inside(id) {
        let e = index.get(id);
        // An empty one is only a place that a browser keeps for what it is loading.
        if e.is(FOLDER) || e.is(HIDDEN) || e.is(SYSTEM) || e.is(LINK) || e.is(ONLINE) || e.size == 0 {
            continue;
        }
        let path = path(index, id);
        if let Some(group) = group(&text(name_of(&path))).filter(|g| groups & 1 << g != 0)
            && !alone.contains(&path)
        {
            found.push((group, path, e.size, e.time));
        }
    }
    found
}

fn job(at: &Path, files: Vec<(usize, Path)>, by_itself: bool) -> Option<Job> {
    let what: Vec<(Vec<u16>, Vec<Path>)> = GROUPS.iter().enumerate().map(|(n, g)| (wide(g.0), files.iter().filter(|f| f.0 == n).map(|f| f.1.clone()).collect::<Vec<_>>())).filter(|g| !g.1.is_empty()).collect();
    (!what.is_empty()).then(|| Job::Sort { into: at.clone(), what, by_itself })
}

/// Folders of the person on a drive that stays. Not those of Windows and of apps, which find nothing any more if it moves.
pub fn can_be_tidy(files: &Files, at: &Path) -> bool {
    let under = |name: &str| std::env::var(name).is_ok_and(|v| is_in(at, &wide(&v)));
    let is = |name: &str| std::env::var(name).is_ok_and(|v| same_name(at, &wide(&v)));
    let stays = files.shelf.drives().iter().any(|d| !d.can_leave && at.first() == Some(&(d.letter as u16)));
    parent(at).is_some() && !is_far(at) && stays && !["SystemRoot", "ProgramFiles", "ProgramFiles(x86)", "ProgramData", "APPDATA", "LOCALAPPDATA"].iter().any(|n| under(n)) && !["USERPROFILE", "PUBLIC"].iter().any(|n| is(n)) && speed_change::Rules::of_this_pc().allow(&join(at, &wide("x"))).is_ok()
}

/// The dialog about one folder.
struct Tidier {
    at: Path,
    groups: u8,
}

pub const NOW: usize = 100;
pub const KEEP: usize = 101;
pub const STOP: usize = 102;

impl Tidier {
    fn rule(&self, files: &Files) -> Option<u8> {
        files.tidying.rules.tidy.iter().find(|t| same_name(&t.at, &self.at)).map(|t| t.groups)
    }
}

impl Dialog for Tidier {
    fn sheet(&self, files: &Files) -> Option<Sheet> {
        let name = say::cut(&text(name_of(&self.at)), 40);
        let rule = self.rule(files);
        let index = files.shelf.index.read().unwrap();
        let there = loose(&index, &self.at, u8::MAX, &[]);
        let mut parts = vec![Part::Words(format!("Files that lie directly in {name} go into folders in it. Choose for which:"))];
        for (n, (group, note)) in GROUPS.iter().enumerate() {
            let (many, size) = there.iter().filter(|f| f.0 == n).fold((0, 0), |sum, f| (sum.0 + 1, sum.1 + f.2));
            let amount = if many == 0 { "none now".into() } else { format!("{}, {}", say::many(many, "file"), say::size(size)) };
            parts.push(Part::choice(self.groups & 1 << n != 0, *group, *note, amount, n));
        }
        parts.push(Part::Words("Kept tidy, it does this for every new file, also for those a browser loads. It waits until a file is whole and no app has it open.".into()));
        parts.push(Part::Soft("That works while Speed Files is open. When you open it, it catches up. Folders are never moved, Undo puts everything back, and what you put here yourself with Speed Files stays.".into()));
        let some = there.iter().any(|f| self.groups & 1 << f.0 != 0);
        let act = |text: &str, n: usize| (text.to_string(), Act::Do(Do::Tick(n)));
        let mut buttons = vec![("Close".to_string(), Act::Do(Do::Hide))];
        if some && rule != Some(self.groups) {
            buttons.push(act("Tidy it once", NOW));
        }
        if self.groups != 0 && rule != Some(self.groups) {
            buttons.push(act(if rule.is_some() { "Keep it like this" } else { "Keep it tidy" }, KEEP));
        }
        if rule.is_some() {
            buttons.push(act("Stop keeping it tidy", STOP));
        }
        Some(Sheet { which: 20, title: if rule.is_some() { format!("{name} keeps itself tidy") } else { format!("Tidy {name}?") }, parts, buttons })
    }

    fn press(&mut self, n: usize, files: &mut Files) -> bool {
        match n {
            NOW | KEEP => {
                if n == KEEP {
                    let rules = &mut files.tidying.rules;
                    rules.tidy.retain(|t| !same_name(&t.at, &self.at));
                    rules.tidy.push(Tidy { at: self.at.clone(), groups: self.groups });
                    // The person asks for all of them now.
                    rules.alone.retain(|p| parent(p).is_none_or(|up| !same_name(up, &self.at)));
                    files.tidying.keep();
                }
                let there = loose(&files.shelf.index.read().unwrap(), &self.at, self.groups, &[]);
                match job(&self.at, there.into_iter().map(|f| (f.0, f.1)).collect(), false) {
                    Some(job) => files.order(job),
                    None => files.tell(format!("{} keeps itself tidy from now on.", text(name_of(&self.at)))),
                }
                true
            }
            STOP => {
                files.tidying.rules.tidy.retain(|t| !same_name(&t.at, &self.at));
                files.tidying.keep();
                files.tell(format!("{} stays as it is from now on.", text(name_of(&self.at))));
                true
            }
            n => {
                self.groups ^= 1 << n;
                false
            }
        }
    }
}

impl Files {
    pub fn open_tidy(&mut self, at: Path) {
        self.tidying.fresh();
        if !can_be_tidy(self, &at) {
            return self.tell("This only works for your own folders on this PC. Windows and apps need theirs just as they are.");
        }
        let mut tidier = Tidier { at, groups: FIRST };
        tidier.groups = tidier.rule(self).unwrap_or(FIRST);
        self.open_talk(Talk::Own(Box::new(tidier)));
    }

    pub fn is_tidy(&self, at: &[u16]) -> bool {
        self.tidying.rules.tidy.iter().any(|t| same_name(&t.at, at))
    }

    /// Whether something may happen now without the person: never while they are in the middle of something.
    pub fn is_calm(&self) -> bool {
        self.hands.busy.is_none() && self.hands.waits() == 0 && !self.is_talking() && self.hands.menu.is_none() && self.hands.naming.is_none() && self.hands.drag.is_none() && self.crop.is_none() && self.book.is_none()
    }

    /// Rings once more after a while.
    pub fn wake_after(&self, time: Duration) {
        if !self.tidying.waking.swap(true, Relaxed) {
            let (waking, bell) = (self.tidying.waking.clone(), self.window.bell());
            std::thread::spawn(move || {
                std::thread::sleep(time);
                waking.store(false, Relaxed);
                bell.ring();
            });
        }
    }

    /// Looks for new files in the folders that keep themselves tidy. This is asked very often, so mostly it does nothing.
    pub fn tidy_up(&mut self) {
        // The age of the list only says whether things have other numbers now. A new file does not change that.
        let age = self.shelf.index.read().unwrap().changes();
        let is_due = self.tidying.due.is_some_and(|due| Instant::now() >= due);
        if self.guest || self.tidying.age == Some(age) && !is_due {
            return;
        }
        // Something on the drives changes all the time, and mostly it is nothing for a tidy folder.
        if self.tidying.age.is_some() && !is_due && self.tidying.looked.is_some_and(|l| l.elapsed() < Duration::from_secs(2)) {
            return self.wake_after(Duration::from_secs(2));
        }
        self.tidying.looked = Some(Instant::now());
        self.tidying.fresh();
        if !self.tidying.rules.alone.is_empty() && self.tidying.pruned.is_none_or(|t| t.elapsed() >= AGAIN) && !self.shelf.is_checking() && !self.shelf.is_opening() && !self.shelf.is_counting() && crate::auto::prune(&mut self.tidying.rules, &self.shelf.index.read().unwrap()) {
            self.tidying.keep();
        }
        self.tidying.pruned = self.tidying.pruned.filter(|t| t.elapsed() < AGAIN).or_else(|| Some(Instant::now()));
        if self.tidying.rules.tidy.is_empty() {
            (self.tidying.age, self.tidying.due) = (Some(age), None);
            return;
        }
        if !self.is_calm() {
            self.tidying.due = Some(Instant::now() + SETTLED);
            return self.wake_after(SETTLED);
        }
        self.tidying.age = Some(age);
        let mut next: Option<Job> = None;
        let mut waits = false;
        let mut seen = HashMap::new();
        {
            let index = self.shelf.index.read().unwrap();
            let Tidying { rules, seen: before, tried, .. } = &mut self.tidying;
            for rule in &rules.tidy {
                let mut ready = Vec::new();
                for (group, path, size, time) in loose(&index, &rule.at, rule.groups, &rules.alone) {
                    let since = before.get(&path).filter(|s| (s.0, s.1) == (size, time)).map_or_else(Instant::now, |s| s.2);
                    seen.insert(path.clone(), (size, time, since));
                    waits = true;
                    if since.elapsed() >= SETTLED && tried.get(&path).is_none_or(|t| t.elapsed() >= AGAIN) {
                        ready.push((group, path));
                    }
                }
                if next.is_none() && !ready.is_empty() {
                    tried.extend(ready.iter().map(|r| (r.1.clone(), Instant::now())));
                    next = job(&rule.at, ready, true);
                }
            }
            tried.retain(|path, _| seen.contains_key(path));
            *before = seen;
        }
        self.tidying.due = waits.then(|| Instant::now() + SETTLED);
        if let Some(job) = next {
            self.order_quietly(job);
        }
        if waits {
            self.wake_after(SETTLED + Duration::from_millis(100));
        }
    }

    /// What the person puts into a tidy folder by hand stays there, also when they undo the tidying.
    pub fn mind_the_rules(&mut self, job: &Job, done: &Done) {
        if self.tidying.rules == Rules::default() {
            return;
        }
        if matches!(job, Job::Undo { .. }) {
            self.leave_what_came_back(done);
        }
        let rules = &mut self.tidying.rules;
        let mut any = false;
        for step in &done.steps {
            if let Step::Moved { from, to } = step {
                any |= rules.follow(from, to);
            }
            if let Step::Moved { to, .. } | Step::Copied { to } = step
                && !matches!(job, Job::Sort { .. } | Job::Flow { .. })
                && parent(to).is_some_and(|up| rules.tidy.iter().any(|t| same_name(&t.at, up)))
                && !rules.alone.contains(to)
            {
                rules.alone.push(to.clone());
                any = true;
            }
        }
        if any {
            self.tidying.keep();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use speed_base::index::{Listing, TOP};

    #[test]
    fn only_loose_files_of_the_right_kind_are_sorted() {
        let mut index = Index::new(&["C:"]);
        let mut listing = Listing::default();
        for (name, size, flags) in [("film.MP4", 9, 0), ("empty.mp4", 0, 0), ("film.mp4.part", 5, 0), ("photo.heic", 3, 0), ("hidden.jpg", 3, HIDDEN), ("Films.mp4", 1, FOLDER), ("page.pdf", 4, 0), ("notes.txt", 4, 0), ("site.html", 4, 0), ("setup.exe", 4, 0), ("mine.mp4", 7, 0), ("link.mp4", 7, LINK), ("away.mp4", 7, ONLINE)] {
            listing.push(&wide(name), size, 1, flags);
        }
        let top = index.inside(TOP).next().unwrap();
        index.add(top, &listing).unwrap();
        let at = wide("C:");
        let mut names: Vec<(usize, String)> = loose(&index, &at, FIRST, &[wide(r"C:\mine.mp4")]).into_iter().map(|f| (f.0, text(name_of(&f.1)))).collect();
        names.sort();
        assert_eq!(names, [(0, "film.MP4".into()), (1, "photo.heic".into()), (3, "notes.txt".into()), (3, "page.pdf".into())]);
        let Some(Job::Sort { what, by_itself: true, .. }) = job(&at, vec![(3, wide(r"C:\page.pdf")), (0, wide(r"C:\film.MP4"))], true) else { panic!() };
        assert_eq!(what, [(wide("Videos"), vec![wide(r"C:\film.MP4")]), (wide("Documents"), vec![wide(r"C:\page.pdf")])]);
        assert_eq!(job(&at, Vec::new(), true), None);
    }
}
