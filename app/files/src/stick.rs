//! "When this is plugged in": a USB drive, a card or a camera that is copied as soon as it is there, or that gets what
//! is new on this PC. Windows' number for the drive says which one it is, whatever letter it gets.
//!
//! It only ever copies. What is the same stays, what is newer takes the place of what is older, and nothing is deleted.

use crate::hands::{Do, place_name, text};
use crate::page::drive_name;
use crate::rules::Stick;
use crate::talk::{Dialog, Part, Sheet, Talk};
use crate::{Act, Files, say};
use speed_base::windows::Drive;
use speed_change::{Job, News, Path, Progress, Why, has_bin, is_in, join, name_of, parent, whats_new};
use std::collections::HashSet;
use std::sync::{Arc, Mutex};

/// What was found on a drive that was just plugged in.
struct Came {
    stick: Stick,
    from: Path,
    into: Path,
    news: Result<News, Why>,
}

/// The drives that are here, and what one of them brought.
#[derive(Default)]
pub struct Sticks {
    here: HashSet<u32>,
    came: Arc<Mutex<Vec<Came>>>,
}

/// From where to where, now that the drive has this letter.
fn way(stick: &Stick, letter: char) -> (Path, Path) {
    let drive = vec![letter as u16, 58];
    if stick.to_pc { (drive, stick.here.clone()) } else { (stick.here.clone(), join(&drive, name_of(&stick.here))) }
}

fn what_is_new(news: &News) -> String {
    let parts: Vec<String> = [(news.new, "new file"), (news.changed, "newer file")].into_iter().filter(|p| p.0 > 0).map(|(n, what)| say::many(n, what)).collect();
    format!("{} ({})", parts.join(" and "), say::size(news.size))
}

/// The dialog about one drive.
struct Plugged {
    letter: char,
    stick: Stick,
    /// The folder may still be chosen in Windows' own window.
    here: Arc<Mutex<Option<Path>>>,
}

pub const NOW: usize = 100;
pub const KEEP: usize = 101;
pub const STOP: usize = 102;
const FOLDER: usize = 2;
const ASKS: usize = 3;

impl Plugged {
    fn stick(&self) -> Option<Stick> {
        self.here.lock().unwrap().clone().map(|here| Stick { here, ..self.stick.clone() })
    }
}

impl Dialog for Plugged {
    fn sheet(&self, files: &Files) -> Option<Sheet> {
        let drive = files.shelf.drives().into_iter().find(|d| d.serial == self.stick.serial)?;
        let name = say::cut(&drive_name(&drive), 40);
        let rule = files.tidying.rules.sticks.iter().find(|s| s.serial == self.stick.serial);
        let stick = self.stick();
        let folder = stick.as_ref().map(|s| if name_of(&s.here).is_empty() { text(&s.here) } else { place_name(&s.here) });
        let mut parts = vec![
            Part::Words("What should happen each time this drive is plugged in?".into()),
            Part::one_of(self.stick.to_pc, "Copy what is new on it to this PC", "", 0),
            Part::one_of(!self.stick.to_pc, "Copy what is new on this PC to it", "", 1),
            Part::line(folder.clone().unwrap_or("Choose the folder on this PC".into()), match (&stick, self.stick.to_pc) {
                (None, true) => "Where it should go.".to_string(),
                (None, false) => "What should go on the drive.".into(),
                (Some(s), true) => format!("In {}. Everything new goes there. Press to choose another folder.", text(parent(&s.here).unwrap_or(&s.here))),
                (Some(s), false) => format!("In {}. It gets a folder {} on the drive. Press to choose another one.", text(parent(&s.here).unwrap_or(&s.here)), text(name_of(&s.here))),
            }, "", FOLDER),
            Part::choice(self.stick.asks, "Ask me first, each time", "It says how much is new before it copies.", "", ASKS),
        ];
        parts.push(Part::Words("It only copies. Nothing is ever deleted, and where both have a file, the newer one counts.".into()));
        if let Some(stick) = &stick {
            let into = way(stick, self.letter).1;
            parts.push(Part::Soft(if has_bin(&into) { "An older file that gets replaced goes to the recycle bin.".into() } else { "This drive has no recycle bin, so an older file on it is gone for good when the newer one takes its place.".into() }));
        }
        parts.push(Part::Soft("This works while Speed Files is open. If the drive is plugged in already when you open it, that counts too.".into()));
        let act = |text: &str, n: usize| (text.to_string(), Act::Do(Do::Tick(n)));
        let mut buttons = vec![("Close".to_string(), Act::Do(Do::Hide))];
        if stick.is_some() {
            if rule != stick.as_ref() {
                buttons.push(act("Do this each time", KEEP));
            }
            buttons.push(act("Do it once now", NOW));
        }
        if rule.is_some() {
            buttons.push(act("Stop doing it", STOP));
        }
        Some(Sheet { which: 21, title: format!("When {name} is plugged in"), parts, buttons })
    }

    fn press(&mut self, n: usize, files: &mut Files) -> bool {
        match n {
            0 | 1 => self.stick.to_pc = n == 0,
            ASKS => self.stick.asks = !self.stick.asks,
            FOLDER => {
                let (here, bell) = (self.here.clone(), files.window.bell());
                let start = here.lock().unwrap().clone().or_else(|| speed_base::windows::known_folder(speed_base::windows::Known::Documents)).unwrap_or_default();
                files.window.pick_folder(if self.stick.to_pc { "Where should it go?" } else { "What should go on the drive?" }, &start, move |picked| {
                    if picked.is_some() {
                        *here.lock().unwrap() = picked;
                    }
                    bell.ring();
                });
            }
            STOP => {
                files.tidying.rules.sticks.retain(|s| s.serial != self.stick.serial);
                files.tidying.keep();
                files.tell(format!("Nothing happens by itself any more when {} is plugged in.", self.stick.name));
                return true;
            }
            _ => {
                let Some(stick) = self.stick() else { return false };
                let (from, into) = way(&stick, self.letter);
                if is_in(&stick.here, &[self.letter as u16, 58]) {
                    files.tell("That folder is on the drive itself. Choose one on this PC.");
                    return false;
                }
                if n == KEEP {
                    files.tidying.rules.sticks.retain(|s| s.serial != stick.serial);
                    files.tidying.rules.sticks.push(stick);
                    files.tidying.keep();
                }
                files.order(Job::Bring { from, into });
                return true;
            }
        }
        false
    }
}

/// The question when a drive with a rule was plugged in.
struct Arrived(Came);

impl Dialog for Arrived {
    fn sheet(&self, files: &Files) -> Option<Sheet> {
        // Pulled out again: then there is nothing to ask any more.
        files.shelf.drives().iter().find(|d| d.serial == self.0.stick.serial)?;
        let news = self.0.news.as_ref().ok()?;
        let mut parts = vec![Part::Words(if self.0.stick.to_pc { format!("{} would be copied to {}.", what_is_new(news), text(&self.0.into)) } else { format!("{} from {} would be copied to the folder {} on it.", what_is_new(news), text(&self.0.from), place_name(&self.0.into)) })];
        if news.left > 0 {
            parts.push(Part::Words(format!("{} there, so {} as {}.", if news.left == 1 { "1 file is newer".into() } else { format!("{} files are newer", say::count(news.left)) }, if news.left == 1 { "it stays" } else { "they stay" }, if news.left == 1 { "it is" } else { "they are" })));
        }
        if news.changed > 0 {
            parts.push(Part::Soft(if has_bin(&self.0.into) { "The older ones they replace go to the recycle bin.".into() } else { "The older ones they replace are gone for good. That drive has no recycle bin.".into() }));
        }
        let act = |text: &str, n: usize| (text.to_string(), Act::Do(Do::Tick(n)));
        Some(Sheet { which: 22, title: format!("{} is here. Copy what is new?", say::cut(&self.0.stick.name, 40)), parts, buttons: vec![("Not now".into(), Act::Do(Do::Hide)), act("Copy", 0), act("Change what happens", 1)] })
    }

    fn press(&mut self, n: usize, files: &mut Files) -> bool {
        if n == 0 {
            files.order(Job::Bring { from: self.0.from.clone(), into: self.0.into.clone() });
        } else if let Some(drive) = files.shelf.drives().into_iter().find(|d| d.serial == self.0.stick.serial) {
            files.open_plugged(&drive);
        }
        true
    }
}

/// Only what has a number of its own is known again.
pub fn can_have_rule(d: &Drive) -> bool {
    d.can_leave && d.serial != 0
}

impl Files {
    pub fn open_plugged(&mut self, drive: &Drive) {
        self.tidying.fresh();
        let rule = self.tidying.rules.sticks.iter().find(|s| s.serial == drive.serial).cloned();
        let here = Arc::new(Mutex::new(rule.as_ref().map(|r| r.here.clone())));
        let stick = rule.unwrap_or(Stick { serial: drive.serial, name: drive_name(drive), to_pc: true, here: Path::new(), asks: true });
        self.open_talk(Talk::Own(Box::new(Plugged { letter: drive.letter, stick: Stick { name: drive_name(drive), ..stick }, here })));
    }

    /// Looks whether a drive with a rule was plugged in just now, and does or asks what the rule says.
    pub fn meet_sticks(&mut self) {
        if self.guest {
            return;
        }
        let drives = self.shelf.drives();
        let now: HashSet<u32> = drives.iter().filter(|d| can_have_rule(d)).map(|d| d.serial).collect();
        if now != self.sticks.here {
            self.tidying.fresh();
            for d in drives.iter().filter(|d| now.contains(&d.serial) && !self.sticks.here.contains(&d.serial)) {
                let Some(stick) = self.tidying.rules.sticks.iter().find(|s| s.serial == d.serial).cloned() else { continue };
                let (from, into) = way(&stick, d.letter);
                let (came, bell) = (self.sticks.came.clone(), self.window.bell());
                std::thread::spawn(move || {
                    let news = whats_new(&from, &into, &Progress::default());
                    came.lock().unwrap().push(Came { stick, from, into, news });
                    bell.ring();
                });
            }
            self.sticks.here = now;
        }
        if self.sticks.came.lock().unwrap().is_empty() {
            return;
        }
        if !self.is_calm() {
            return self.wake_after(std::time::Duration::from_secs(3));
        }
        let came = self.sticks.came.lock().unwrap().remove(0);
        if !self.sticks.here.contains(&came.stick.serial) {
            return; // pulled out again already
        }
        match &came.news {
            Ok(news) if news.take.is_empty() => self.tell(if came.stick.to_pc { format!("{} is here. There is nothing new on it.", came.stick.name) } else { format!("{} is here, and it has everything from {} already.", came.stick.name, place_name(&came.from)) }),
            Ok(_) if came.stick.asks => self.open_talk(Talk::Own(Box::new(Arrived(came)))),
            Ok(_) => self.order_quietly(Job::Bring { from: came.from, into: came.into }),
            Err(Why::NotHere) => self.tell(format!("{} is here, but {} is not there any more. Right-click the drive to choose another folder.", came.stick.name, text(&came.stick.here))),
            Err(why) => self.tell(format!("{} is here, but nothing was copied: {}.", came.stick.name, crate::hands::reason(*why))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use speed_window::wide;

    #[test]
    fn the_way_goes_by_the_letter_it_has_now() {
        let mut stick = Stick { serial: 1, name: "KEY".into(), to_pc: true, here: wide(r"C:\Me\Pictures"), asks: false };
        assert_eq!(way(&stick, 'F'), (wide("F:"), wide(r"C:\Me\Pictures")));
        stick.to_pc = false;
        assert_eq!(way(&stick, 'G'), (wide(r"C:\Me\Pictures"), wide(r"G:\Pictures")));
        assert_eq!(what_is_new(&News { new: 1, changed: 12, size: 5_000_000, ..News::default() }), "1 new file and 12 newer files (5.0 MB)");
    }
}
