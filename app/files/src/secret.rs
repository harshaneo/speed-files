//! Passwords: the dialog that asks for one, files and vaults that lock themselves again, and the copies that other apps
//! were given of what is in there.
//!
//! A password is only ever in memory. It is wiped as soon as nothing needs it any more, and nothing of it is written down.

use crate::elsewhere::{in_vault, is_far, is_phone, is_vault_here, real_path};
use crate::field::Field;
use crate::hands::{Do, text};
use crate::page::{Place, is_vault_name};
use crate::talk::{Dialog, Part, Sheet, Talk};
use crate::{Act, Files, say};
use speed_base::index::FOLDER;
use speed_base::lock::{self, Password};
use speed_base::packs::Pack;
use speed_base::windows::{Known, known_folder};
use speed_base::zip::Trouble;
use speed_change::{Done, Job, Old, Path, Rules, join, name_of, parent};
use speed_window::wide;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

/// Nobody used it for so long, so it locks itself.
const LONG: Duration = Duration::from_secs(600);
/// So often it is looked at whether that is so.
const OFTEN: Duration = Duration::from_secs(15);
/// Shorter ones can be found by trying.
const SHORT: usize = 10;
/// More letters than this are no password.
const TOO_LONG: usize = 256;
/// The folder names of the copies that other apps get end with this, so that the next start knows them.
const PLAIN: &str = " locked";

pub const GO: usize = 1000;
const SHOW: usize = 1001;
const OLD: usize = 1010;

/// What to do as soon as something is open.
pub enum Then {
    Nothing,
    Do(Job),
    /// Opens this file in it.
    Open(Path),
}

enum For {
    /// A file or a vault that is there already.
    Open { at: Path, then: Then },
    /// Into one new locked file.
    Lock { what: Vec<Path>, into: Path, name: Vec<u16> },
    /// Into a new vault, which may also stay empty.
    New { what: Vec<Path>, vault: Path },
    /// Into one of the vaults that are there, at this place in it.
    Put { what: Vec<Path>, vaults: Vec<Path>, which: usize, inside: Vec<u16> },
}

type Said = Arc<Mutex<Option<Result<(), Trouble>>>>;

pub struct Secret {
    what_for: For,
    fields: [Field; 2],
    show: bool,
    old: Old,
    /// What is wrong with what was typed.
    wrong: Option<&'static str>,
    /// It is being tried.
    trying: Option<(Arc<Password>, Said)>,
}

impl Drop for Secret {
    fn drop(&mut self) {
        self.fields.iter_mut().for_each(Field::wipe);
    }
}

/// "plan.txt", or "3 things".
fn called(what: &[Path]) -> String {
    if let [one] = what { say::cut(&text(name_of(one)), 60) } else { say::many(what.len(), "thing") }
}

fn is_open(path: &[u16]) -> bool {
    lock::password_of(&real_path(path)).is_some()
}

impl Secret {
    fn new(what_for: For, old: Old) -> Secret {
        Secret { what_for, fields: [Field::secret(), Field::secret()], show: false, old, wrong: None, trying: None }
    }

    /// How many passwords have to be typed: two for something new, so that a slip does not lock anybody out.
    fn asks(&self) -> usize {
        match &self.what_for {
            For::Open { .. } => 1,
            For::Put { vaults, which, .. } => !is_open(&vaults[*which]) as usize,
            For::Lock { .. } | For::New { .. } => 2,
        }
    }

    /// The file or vault that is there already.
    fn at(&self) -> Option<&Path> {
        match &self.what_for {
            For::Open { at, .. } => Some(at),
            For::Put { vaults, which, .. } => vaults.get(*which),
            For::Lock { .. } | For::New { .. } => None,
        }
    }

    fn olds(&self) -> Vec<Part> {
        let (one, folder) = match &self.what_for {
            For::Lock { what, .. } | For::New { what, .. } | For::Put { what, .. } => (what.len() == 1, what),
            For::Open { .. } => return Vec::new(),
        };
        let Some(first) = folder.first() else { return Vec::new() };
        let (it, them) = if one { ("The one without a lock", "it") } else { ("The ones without a lock", "them") };
        let mut parts = vec![Part::Head(it.into()), Part::one_of(self.old == Old::Stay, if one { "Leave it where it is" } else { "Leave them where they are" }, "", OLD)];
        if speed_change::has_bin(first) {
            parts.push(Part::one_of(self.old == Old::Bin, format!("Put {them} in the recycle bin"), "Until the bin is emptied, anybody at this PC can still open it there.".replace("open it", &format!("open {them}")), OLD + 1));
        }
        parts.push(Part::one_of(self.old == Old::Gone, format!("Delete {them} for good"), "Then only the password brings it back, and Undo cannot. Special programs may still find traces on the drive for a while.".replace("brings it", &format!("brings {them}")), OLD + 2));
        parts
    }

    fn job(&self, password: Arc<Password>) -> Option<Job> {
        let old = self.old;
        Some(match &self.what_for {
            For::Open { .. } => return None,
            For::Lock { what, into, name } => Job::Lock { what: what.clone(), into: into.clone(), name: name.clone(), password, old },
            For::New { what, vault } => Job::Keep { what: what.clone(), vault: vault.clone(), at: Vec::new(), password, old, over: false },
            For::Put { what, vaults, which, inside } => Job::Keep { what: what.clone(), vault: vaults[*which].clone(), at: steps(inside), password, old, over: false },
        })
    }

    fn sheet_now(&self) -> Sheet {
        let act = |text: &str, what: Do| (text.to_string(), Act::Do(what));
        let mut parts = Vec::new();
        let (title, button) = match &self.what_for {
            For::Open { at, .. } => {
                parts.push(Part::Words("Type its password. It is forgotten again when you close Speed Files, lock it, or leave it alone for 10 minutes.".into()));
                (format!("{} is locked", say::cut(&text(name_of(at)), 60)), "Open it")
            }
            For::Lock { what, name, .. } => {
                parts.push(Part::Words(format!("A locked copy is made, {}. Without the password nobody sees what is in it, not even the names.", text(name))));
                (format!("Lock {} with a password", called(what)), "Lock it")
            }
            For::New { what, vault } => {
                let into = text(name_of(parent(vault).unwrap_or_default()));
                parts.push(Part::Words(format!("A vault is a folder that needs a password. It is made in {into}, stands on the side, and locks itself after 10 minutes without you.")));
                (if what.is_empty() { "A new vault".into() } else { format!("Put {} in a vault", called(what)) }, "Make the vault")
            }
            For::Put { what, vaults, which, inside } => {
                if vaults.len() > 1 {
                    parts.push(Part::Head("Which vault?".into()));
                    parts.extend(vaults.iter().enumerate().map(|(n, v)| Part::one_of(n == *which, text(name_of(v)), if is_open(v) { "It is open" } else { "It is locked" }, n)));
                }
                (format!("Put {} in {}", called(what), if vaults.len() > 1 { "a vault".into() } else { say::cut(&text(name_of(if inside.is_empty() { &vaults[0] } else { inside })), 40) }), "Put it in")
            }
        };
        let asks = self.asks();
        if asks == 2 {
            parts.push(Part::Head("A forgotten password means it is lost for good".into()));
            parts.push(Part::Words("Nobody can open it then, not Speed Files, not Windows and not a repair shop. Write the password down and keep it somewhere safe.".into()));
        }
        for n in 0..asks {
            let field = if self.show { self.fields[n].clone() } else { self.fields[n].dots() };
            parts.push(Part::Secret { n, called: if n == 0 { "Password" } else { "The same password again" }, field });
        }
        if asks > 0 {
            let typed = self.fields[0].text().len();
            let hint = match () {
                _ if self.trying.is_some() => "Trying it.",
                _ if let Some(wrong) = self.wrong => wrong,
                _ if asks == 1 => "",
                _ if typed == 0 => "Four words that do not belong together are easy to remember and hard to find out.",
                _ if typed < SHORT => "This one is short, so a program could find it by trying. Longer is better.",
                _ => "A good length.",
            };
            if self.wrong.is_some() { parts.push(Part::Words(hint.into())) } else if !hint.is_empty() { parts.push(Part::Soft(hint.into())) }
            parts.push(Part::choice(self.show, "Show what I type", "", "", SHOW));
        }
        parts.extend(self.olds());
        Sheet { which: 27, title, parts, buttons: vec![act("Cancel", Do::Hide), act(button, Do::Tick(GO))] }
    }

    fn go(&mut self, files: &mut Files) -> bool {
        if self.trying.is_some() {
            return false;
        }
        let asks = self.asks();
        let typed = self.fields[0].text();
        self.wrong = match () {
            _ if asks == 0 => None,
            _ if typed.is_empty() => Some("Type a password first."),
            _ if typed.len() >= TOO_LONG => Some("This is too long. Take fewer than 256 letters."),
            _ if asks == 2 && self.fields[1].is_empty() => Some("Type it a second time, so that no slip locks you out."),
            _ if asks == 2 && typed != self.fields[1].text() => Some("The two are not the same. Show them to see where."),
            _ => None,
        };
        if self.wrong.is_some() {
            files.focus = Act::Secret((asks == 2 && !typed.is_empty() && typed.len() < TOO_LONG) as usize);
            return false;
        }
        if asks == 0 {
            let password = self.at().and_then(|at| lock::password_of(&real_path(at)));
            if let Some(job) = password.and_then(|p| self.job(p)) {
                files.order(job);
            }
            return true;
        }
        let password = Password::new(typed);
        let Some(at) = self.at() else {
            if let Some(job) = self.job(password) {
                files.order(job);
            }
            return true;
        };
        let (at, said, bell, with) = (real_path(at), Said::default(), files.window.bell(), password.clone());
        self.trying = Some((password, said.clone()));
        std::thread::spawn(move || {
            let is = Pack::check(&at, &with);
            *said.lock().unwrap() = Some(is);
            bell.ring();
        });
        false
    }
}

impl Dialog for Secret {
    fn sheet(&self, _: &Files) -> Option<Sheet> {
        Some(self.sheet_now())
    }

    fn press(&mut self, n: usize, files: &mut Files) -> bool {
        match n {
            GO => return self.go(files),
            SHOW => self.show = !self.show,
            OLD.. => self.old = [Old::Stay, Old::Bin, Old::Gone][(n - OLD).min(2)],
            n => {
                if let For::Put { which, vaults, .. } = &mut self.what_for {
                    *which = n.min(vaults.len() - 1);
                    self.trying = None;
                    self.wrong = None;
                    files.focus = Act::Do(Do::Tick(n));
                }
            }
        }
        false
    }

    fn field(&mut self, n: usize) -> Option<&mut Field> {
        // While one is being tried, it stays as it is.
        self.wrong = self.wrong.filter(|_| self.trying.is_some());
        self.fields.get_mut(n).filter(|_| self.trying.is_none())
    }

    fn heard(&mut self, files: &mut Files) -> bool {
        let Some(said) = self.trying.as_ref().and_then(|t| t.1.lock().unwrap().take()) else { return false };
        let Some((password, _)) = self.trying.take() else { return false };
        self.wrong = Some(match said {
            Ok(()) => {
                if let Some(at) = self.at() {
                    files.open_up(&at.clone(), password.clone());
                }
                if let Some(job) = self.job(password) {
                    files.order(job);
                }
                if let For::Open { then, .. } = &mut self.what_for {
                    match std::mem::replace(then, Then::Nothing) {
                        Then::Nothing => {}
                        Then::Do(job) => files.order(job),
                        Then::Open(path) => files.run(path),
                    }
                }
                return true;
            }
            Err(Trouble::Wrong | Trouble::Locked) => "That is not the password. Is Caps Lock on, or another keyboard language?",
            Err(Trouble::OnlyItsApp) => "Only the app that made it can open it with a password.",
            Err(Trouble::Drive(_)) => "It cannot be read right now. It may be open in another app, or not be there any more.",
            Err(_) => "It is damaged, so no password opens it.",
        });
        self.fields[0].mark_all();
        files.focus = Act::Secret(0);
        false
    }
}

fn steps(inside: &[u16]) -> Vec<String> {
    if inside.is_empty() { Vec::new() } else { text(inside).split('\\').map(String::from).collect() }
}

/// A copy of something locked that another app was given.
pub struct Lent {
    dir: PathBuf,
    /// The file or vault it is from, and the folder in it.
    from: Path,
    inside: Vec<u16>,
    /// So that what was changed can go back, also when the vault is locked by then.
    password: Arc<Password>,
}

#[derive(Default)]
pub struct Secrets {
    /// When the person last did something while something locked was open.
    used: Option<Instant>,
    watching: Arc<AtomicBool>,
    pub lent: Arc<Mutex<Vec<Lent>>>,
    /// Going there asks for the password, once.
    knock: Option<Path>,
}

fn long() -> Duration {
    let test = std::env::var("SPEED_TEST_LOCK").ok().filter(|_| cfg!(debug_assertions)).and_then(|s| s.parse().ok());
    test.map_or(LONG, Duration::from_secs)
}

/// Where the copies for other apps are made.
fn lent_folder() -> PathBuf {
    std::env::temp_dir().join("Speed Files opened")
}

/// A new folder for a copy that another app gets.
pub fn new_lent(locked: bool) -> PathBuf {
    lent_folder().join(format!("{:x}{}", speed_base::windows::now(), if locked { PLAIN } else { "" }))
}

/// The file in it, and whether somebody changed it after it was made. None if it is still open, or cannot be read now.
fn state_of(dir: &std::path::Path) -> Option<(PathBuf, bool)> {
    use std::os::windows::fs::OpenOptionsExt;
    let made = dir.metadata().ok()?.created().ok()?;
    let all: Vec<PathBuf> = std::fs::read_dir(dir).ok()?.flatten().map(|f| f.path()).collect();
    // Apps like Word lay a second file next to the one they have open.
    let [one] = &all[..] else { return None };
    std::fs::OpenOptions::new().read(true).write(true).share_mode(0).open(one).ok().or_else(|| std::fs::OpenOptions::new().read(true).share_mode(0).open(one).ok())?;
    let time = one.metadata().ok()?.modified().unwrap_or(SystemTime::now());
    Some((one.clone(), time > made + Duration::from_secs(1)))
}

/// The folder and the one file in it, which is as it came out. Never anything else.
fn away(dir: &std::path::Path, file: &std::path::Path) {
    if std::fs::remove_file(file).is_ok() {
        let _ = std::fs::remove_dir(dir);
    }
}

/// Copies from last time that nobody changed. If the PC went off in the middle, they are still there.
pub fn tidy_lent() {
    std::thread::spawn(|| {
        for dir in std::fs::read_dir(lent_folder()).into_iter().flatten().flatten().map(|d| d.path()) {
            let ours = dir.file_name().is_some_and(|n| n.to_string_lossy().ends_with(PLAIN));
            let old = dir.metadata().ok().and_then(|m| m.created().ok()).and_then(|c| c.elapsed().ok()).is_some_and(|e| e > Duration::from_secs(12 * 3600));
            if ours && old {
                match state_of(&dir) {
                    Some((file, false)) => away(&dir, &file),
                    _ => drop(std::fs::remove_dir(&dir)), // only if there is nothing in it
                }
            }
        }
    });
}

impl Files {
    /// Whether this place shows something that was opened with a password.
    fn shows_open(&self) -> bool {
        self.tabs[self.tab].panes.iter().any(|p| matches!(&p.place, Place::Zip(at, _) if is_open(at)))
    }

    /// The person did something.
    pub fn vault_used(&mut self) {
        if self.secrets.used.is_some() && self.shows_open() {
            self.secrets.used = Some(Instant::now());
        }
    }

    fn watch_vaults(&mut self) {
        self.secrets.used = Some(Instant::now());
        if self.secrets.watching.swap(true, Relaxed) {
            return;
        }
        let (watching, lent, bell) = (self.secrets.watching.clone(), self.secrets.lent.clone(), self.window.bell());
        std::thread::spawn(move || {
            while lock::is_any_open() || !lent.lock().unwrap().is_empty() {
                std::thread::sleep(OFTEN.min(long() / 2));
                bell.ring();
            }
            watching.store(false, Relaxed);
        });
    }

    /// Its password is known from now on.
    pub fn open_up(&mut self, at: &Path, password: Arc<Password>) {
        lock::remember(&real_path(at), password);
        self.view.elsewhere.refresh();
        self.stale = true;
        self.watch_vaults();
    }

    /// Locks this again, or everything. Nothing that was seen in it stays on any page.
    pub fn lock_up(&mut self, which: Option<&[u16]>) {
        let is = |at: &[u16]| which.is_none_or(|w| w == at);
        let mut panes: Vec<Path> = Vec::new();
        for pane in self.tabs.iter_mut().chain(self.shut.iter_mut().map(|s| &mut s.1)).flat_map(|t| t.panes.iter_mut().chain(t.spare.iter_mut())) {
            let mut here = false;
            for (n, place) in [&mut pane.place].into_iter().chain(pane.back.iter_mut().chain(pane.ahead.iter_mut()).map(|s| &mut s.place)).enumerate() {
                if let Place::Zip(at, inside) = place
                    && is(at)
                    && is_open(at)
                {
                    inside.clear();
                    here |= n == 0;
                    panes.push(at.clone());
                }
            }
            if here {
                pane.let_go();
                (pane.held, pane.touched) = (0, false);
                pane.page.own = None;
                pane.page.rows.clear();
            }
        }
        match which {
            Some(at) => drop(lock::forget(&real_path(at))),
            None => lock::forget_all(),
        }
        panes.iter().for_each(|at| self.view.elsewhere.drop(at));
        self.pictures.forget(|path| crate::elsewhere::goes_through(path, which));
        if self.hands.carry.as_ref().is_some_and(|c| c.what.iter().any(|p| panes.iter().any(|at| p.starts_with(at)))) {
            self.hands.carry = None;
        }
        self.big = None;
        self.hands.menu = None;
        self.glance.forget();
        self.stale = true;
        self.mind_lent(false);
        self.window.redraw();
    }

    /// Asked now and then: locks what nobody used for a while, and takes back what other apps are done with.
    pub fn mind_vaults(&mut self) {
        let Some(used) = self.secrets.used else { return };
        if lock::is_any_open() && used.elapsed() >= long() && self.hands.busy.is_none() {
            let shown = self.shows_open();
            self.lock_up(None);
            if shown {
                self.tell("It is locked again, because nobody used it for 10 minutes.");
            }
        }
        self.mind_lent(false);
        if !lock::is_any_open() && self.secrets.lent.lock().unwrap().is_empty() {
            self.secrets.used = None;
        }
    }

    /// Copies that other apps were given go away as soon as what they are from is locked and the app is done with them.
    /// One that was changed takes its place in the vault again. True if a job was started for that.
    pub fn mind_lent(&mut self, closing: bool) -> bool {
        if self.hands.busy.is_some() {
            return false;
        }
        let mut back = None;
        let mut told = None;
        self.secrets.lent.lock().unwrap().retain(|one| {
            if back.is_some() || !closing && is_open(&one.from) {
                return true;
            }
            let Some((file, changed)) = state_of(&one.dir) else { return one.dir.exists() };
            if !changed {
                away(&one.dir, &file);
            } else if is_vault_here(&one.from) {
                let what = vec![wide(&file.to_string_lossy())];
                back = Some(Job::Keep { what, vault: one.from.clone(), at: steps(&one.inside), password: one.password.clone(), old: Old::Gone, over: true });
            } else {
                told = Some(format!("You changed the copy of {}. It is not locked, and it is still here: {}", say::cut(&file.file_name().unwrap_or_default().to_string_lossy(), 60), file.display()));
            }
            false
        });
        if let Some(words) = told {
            self.tell(words);
        }
        match back {
            Some(job) if closing => self.order(job),
            Some(job) => self.order_quietly(job),
            None => return false,
        }
        true
    }

    /// Asks for the password of something that is there.
    pub fn ask_password(&mut self, at: Path, then: Then) {
        self.open_talk(Talk::Own(Box::new(Secret::new(For::Open { at, then }, Old::Stay))));
    }

    /// The place was only just gone to, so it may ask for its password by itself.
    pub fn knock(&mut self) {
        if let Place::Zip(at, _) = &self.me().place {
            self.secrets.knock = Some(at.clone());
        }
    }

    /// The pages are drawn. If the one in front stays shut without a password, it is asked for.
    pub fn answer_knock(&mut self) {
        let Some(at) = &self.secrets.knock else { return };
        let pane = &self.tabs[self.tab].panes[self.tabs[self.tab].active];
        let same = matches!(&pane.place, Place::Zip(here, _) if here == at);
        let Some(own) = pane.page.own.as_ref().filter(|_| same) else {
            if !same {
                self.secrets.knock = None;
            }
            return;
        };
        let asks = own.asks && own.trouble.is_some();
        let at = self.secrets.knock.take().unwrap_or_default();
        if asks && !self.is_talking() {
            self.ask_password(at, Then::Nothing);
        }
    }

    /// "Lock with a password".
    pub fn ask_lock(&mut self, what: Vec<Path>, into: Path, name: Vec<u16>) {
        self.open_talk(Talk::Own(Box::new(Secret::new(For::Lock { what, into, name }, Old::Stay))));
    }

    /// The vaults the person has at hand: those that are open here, those on the side, and those in the same folder or
    /// where a new one would be made.
    fn vaults(&self, near: &[u16]) -> Vec<Path> {
        let mut all: Vec<Path> = Vec::new();
        let panes = self.tabs[self.tab].panes.iter().filter_map(|p| if let Place::Zip(at, _) = &p.place { Some(at.clone()) } else { None });
        let mut close: Vec<Path> = Vec::new();
        let index = self.shelf.index.read().unwrap();
        for folder in [Some(near.to_vec()), known_folder(Known::Documents)].into_iter().flatten() {
            if let Some(id) = index.lookup(&folder) {
                close.extend(index.inside(id).filter(|&i| index.get(i).is(FOLDER) && is_vault_name(index.name(i))).map(|i| crate::page::path(&index, i)));
            }
        }
        drop(index);
        for at in panes.chain(self.view.pins.iter().filter(|p| !is_far(p)).cloned()).chain(close) {
            if !all.contains(&at) && is_vault_here(&at) {
                all.push(at);
            }
        }
        all
    }

    /// "Put in the vault". Makes one if there is none yet.
    pub fn ask_vault(&mut self, what: Vec<Path>) {
        let Some(near) = what.first().and_then(|w| parent(w)).map(<[u16]>::to_vec) else { return };
        let vaults = self.vaults(&near);
        if vaults.is_empty() {
            return self.ask_new_vault(what, near);
        }
        let old = if what.iter().all(|w| speed_change::has_bin(w)) { Old::Bin } else { Old::Stay };
        self.open_talk(Talk::Own(Box::new(Secret::new(For::Put { what, vaults, which: 0, inside: Vec::new() }, old))));
    }

    /// A vault in Documents, or right here if there is no such folder in the list.
    fn ask_new_vault(&mut self, what: Vec<Path>, near: Path) {
        let into = known_folder(Known::Documents).filter(|d| self.shelf.index.read().unwrap().lookup(d).is_some()).unwrap_or(near);
        self.new_vault_in(what, into);
    }

    pub fn new_vault_in(&mut self, what: Vec<Path>, into: Path) {
        let vault = (1..).map(|n| join(&into, &wide(&if n == 1 { "Private.vault".to_string() } else { format!("Private ({n}).vault") }))).find(|at| !real_path(at).exists()).unwrap_or_default();
        let old = if !what.is_empty() && what.iter().all(|w| speed_change::has_bin(w)) { Old::Bin } else { Old::Stay };
        self.open_talk(Talk::Own(Box::new(Secret::new(For::New { what, vault }, old))));
    }

    /// Things were carried or dropped into a vault.
    pub fn put_in_vault(&mut self, what: Vec<Path>, vault: Path, inside: Vec<u16>, copy: bool) {
        if what.iter().any(|p| is_phone(p)) {
            return self.tell("Copy it to this PC first. From here it can go into the vault.");
        }
        if what.iter().any(|p| in_vault(p).is_some()) {
            return self.tell("Inside a vault nothing can be moved around yet. Take it out, and put it in again where you want it.");
        }
        if what.iter().any(|p| crate::elsewhere::in_zip(p).is_some_and(|z| !z.1.is_empty())) {
            return self.tell("Unpack it first. Then it can go into the vault.");
        }
        let old = if copy || !what.iter().all(|w| speed_change::has_bin(w)) { Old::Stay } else { Old::Bin };
        match lock::password_of(&real_path(&vault)) {
            Some(password) => self.order(Job::Keep { what, vault, at: steps(&inside), password, old, over: false }),
            None => self.open_talk(Talk::Own(Box::new(Secret::new(For::Put { what, vaults: vec![vault], which: 0, inside }, old)))),
        }
    }

    /// Takes things out of the vault on the screen: their locked files go to the recycle bin.
    pub fn delete_in_vault(&mut self, what: &[Path]) {
        let (Place::Zip(at, _), Some(own)) = (&self.pane().place, self.pane().page.own.clone()) else { return };
        let ways: Vec<&[u16]> = what.iter().filter_map(|p| p.get(at.len() + 1..)).collect();
        let picked = |way: &[u16]| ways.iter().any(|w| way.starts_with(w) && matches!(way.get(w.len()), None | Some(92)));
        let mut files: Vec<&PathBuf> = own.holds.iter().filter(|h| picked(h.0)).map(|h| h.1).collect();
        files.sort();
        files.dedup();
        // Somebody may have put a locked file with more in it here, with another app.
        if own.holds.iter().any(|h| !picked(h.0) && files.binary_search(&h.1).is_ok()) {
            return self.tell("This is locked together with other things, so it cannot go alone. Take them all out first.");
        }
        let what: Vec<Path> = files.iter().map(|f| wide(&f.to_string_lossy())).map(|f| f.strip_prefix(&wide(r"\\?\")[..]).map_or(f.clone(), <[u16]>::to_vec)).collect();
        if !what.is_empty() {
            self.me().let_go();
            self.order(Job::Delete { what });
        }
    }

    /// If these are locked files in a vault that is on the screen: each with what the person calls it.
    pub fn names_in_vault(&self, files: &[Path]) -> Option<Vec<(String, String)>> {
        let vault = files.first().and_then(|f| parent(f)).filter(|up| is_vault_here(up))?;
        let own = self.tabs[self.tab].panes.iter().find(|p| matches!(&p.place, Place::Zip(at, _) if at == vault)).and_then(|p| p.page.own.clone());
        let real = |file: &[u16]| own.as_ref()?.holds.iter().find(|h| h.1.file_name().is_some_and(|n| wide(&n.to_string_lossy()) == name_of(file))).map(|h| text(name_of(h.0)));
        Some(files.iter().map(|f| (text(name_of(f)), real(f).unwrap_or("A locked file".into()))).collect())
    }

    /// Before a job ends in front of the person: what a new password means for the rest of the app.
    pub fn after_locking(&mut self, job: &Job, done: &Done) {
        match job {
            Job::Keep { vault, password, .. } => {
                if let Some(new) = &done.vault {
                    // It is only at hand if one can see it.
                    if !self.view.pins.contains(new) {
                        self.view.pins.push(new.clone());
                        self.keep_wishes();
                    }
                    self.open_up(&new.clone(), password.clone());
                } else if is_open(vault) {
                    self.watch_vaults();
                }
            }
            // It was not known before that there is a password on it, or not for all of it.
            Job::Unpack { zip, what, into } if self.talk.is_none() => {
                let shut: Vec<&Path> = done.troubles.iter().filter(|t| t.why == speed_change::Why::Locked).map(|t| &t.path).collect();
                if let Some(first) = shut.first() {
                    let some: Vec<Path> = shut.iter().filter_map(|p| p.get(zip.len() + 1..)).map(<[u16]>::to_vec).collect();
                    let what = if *first == zip { what.clone() } else { some };
                    self.ask_password(zip.clone(), Then::Do(Job::Unpack { zip: zip.clone(), what, into: into.clone() }));
                }
            }
            _ => {}
        }
    }

    /// Whether these can be locked: not a drive, not what Windows needs, and not a vault itself.
    pub fn can_lock(&self, what: &[Path], rules: &Rules) -> bool {
        !what.is_empty() && what.iter().all(|p| parent(p).is_some() && !is_phone(p) && rules.allow(p).is_ok() && !is_vault_here(p))
    }
}

impl Lent {
    pub fn dir(&self) -> &std::path::Path {
        &self.dir
    }

    pub fn is_vault(&self) -> bool {
        is_vault_here(&self.from)
    }

    pub fn new(dir: PathBuf, from: Path, way: &[u16]) -> Option<Lent> {
        let password = lock::password_of(&real_path(&from))?;
        Some(Lent { dir, inside: parent(way).unwrap_or_default().to_vec(), from, password })
    }
}

/// So that the net does not hold what was meant to be gone: the files in these, by their numbers.
pub fn numbers(what: &[Path]) -> Vec<(u16, u64)> {
    let mut found = Vec::new();
    let mut line: Vec<Path> = what.to_vec();
    while let Some(path) = line.pop() {
        let Ok(about) = std::fs::symlink_metadata(real_path(&path)) else { continue };
        if about.is_dir() && !about.is_symlink() {
            line.extend(std::fs::read_dir(real_path(&path)).into_iter().flatten().flatten().map(|f| join(&path, &wide(&f.file_name().to_string_lossy()))));
        } else if about.is_file() {
            found.push((path.first().map_or(0, |c| c | 32), speed_base::windows::number_of(&path)));
        }
    }
    found.retain(|f| f.1 != 0);
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copy_that_another_app_got() {
        let dir = std::env::temp_dir().join(format!("speed files lent {}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("plan.txt");
        std::fs::write(&file, "plan").unwrap();
        let time = |t: SystemTime| std::fs::File::options().write(true).open(&file).unwrap().set_modified(t).unwrap();
        // As it comes out, it has the date of the old one.
        time(SystemTime::now() - Duration::from_secs(5000));
        assert_eq!(state_of(&dir), Some((file.clone(), false)));
        time(SystemTime::now() + Duration::from_secs(30));
        assert_eq!(state_of(&dir), Some((file.clone(), true)));
        // An app still has it open.
        let held = std::fs::File::open(&file).unwrap();
        assert_eq!(state_of(&dir), None);
        drop(held);
        std::fs::write(dir.join("~$plan.txt"), "").unwrap();
        assert_eq!(state_of(&dir), None);
        std::fs::remove_file(dir.join("~$plan.txt")).unwrap();
        away(&dir, &file);
        assert!(!dir.exists());
    }

    #[test]
    fn a_password_leaves_nothing_behind() {
        let mut secret = Secret::new(For::Lock { what: vec![wide(r"C:\plan.txt")], into: wide("C:"), name: wide("plan.7z") }, Old::Stay);
        secret.fields[0].put(&wide("four plain words"));
        assert_eq!(secret.asks(), 2);
        assert_eq!(format!("{:?}", secret.fields[0]), "Field");
        assert_eq!(text(secret.fields[0].dots().text()), "●".repeat(16));
        assert!(secret.sheet_now().parts.iter().all(|p| !format!("{p:?}").contains("plain")));
        assert_eq!(steps(&wide(r"a\b c")), ["a", "b c"]);
        assert!(steps(&[]).is_empty());
    }
}
