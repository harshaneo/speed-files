//! Keeps the list of real folders, changes things while "the app is closed", and checks that the next start puts
//! everything right.

use speed_base::index::{Id, Index, TOP};
use speed_base::scan;
use speed_base::shelf::{Keeping, Shelf};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// A folder of our own in the temp folder, removed at the end.
struct Place(PathBuf);
impl Place {
    fn new(name: &str) -> Place {
        let at = std::env::temp_dir().join(format!("speed-files-test-{name}-{}", std::process::id()));
        fs::create_dir(&at).unwrap();
        Place(at)
    }
    fn put(&self, name: &str, bytes: usize) {
        let at = self.0.join(name);
        fs::create_dir_all(at.parent().unwrap()).unwrap();
        fs::write(at, vec![0; bytes]).unwrap();
    }
    fn open(&self, keeping: Keeping) -> Arc<Shelf> {
        Shelf::open(Some(vec![self.0.to_str().unwrap().into()]), Some(keeping), || {})
    }
    fn fresh(&self) -> BTreeMap<Vec<u16>, (u64, u64, u16)> {
        whole(&scan::scan(&[self.0.to_str().unwrap()], 4, &AtomicBool::new(false)).0)
    }
    fn wide(&self, name: &str) -> Vec<u16> {
        self.0.join(name).to_str().unwrap().trim_end_matches('\\').encode_utf16().collect()
    }
}
impl Drop for Place {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn whole(index: &Index) -> BTreeMap<Vec<u16>, (u64, u64, u16)> {
    let mut line: Vec<Id> = index.inside(TOP).collect();
    let mut all = BTreeMap::new();
    while let Some(id) = line.pop() {
        line.extend(index.inside(id));
        let e = index.get(id);
        assert!(all.insert(index.path(id), (e.size, e.time, e.flags)).is_none());
    }
    all
}

fn wait(shelf: &Shelf) {
    let from = Instant::now();
    while shelf.is_counting() || shelf.is_checking() {
        assert!(from.elapsed() < Duration::from_secs(60), "never done");
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn wait_for_a_list(kept: &Mutex<Option<Vec<u8>>>) {
    let from = Instant::now();
    while kept.lock().unwrap().is_none() {
        assert!(from.elapsed() < Duration::from_secs(20), "never kept");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Each test has a shelf of its own to keep its list on.
macro_rules! keeping {
    ($name:ident) => {
        static $name: Mutex<Option<Vec<u8>>> = Mutex::new(None);
        fn load() -> Option<Vec<u8>> {
            $name.lock().unwrap().clone()
        }
        fn save(list: &[u8]) -> bool {
            *$name.lock().unwrap() = Some(list.to_vec());
            true
        }
        const KEEPING: Keeping = Keeping { load, save, first: Vec::new() };
    };
}

/// The same list, as if the drive had no journal. Then every folder is looked at again.
fn without_journals(kept: &Mutex<Option<Vec<u8>>>) {
    let mut bytes = kept.lock().unwrap();
    let list = speed_base::kept::unpack(bytes.as_ref().unwrap()).unwrap();
    *bytes = Some(speed_base::kept::pack(&list.index, &list.places, &[], list.time));
}

#[test]
fn what_changed_while_closed_is_put_right() {
    keeping!(KEPT);
    closed_and_opened(Place::new("kept"), &KEPT, || KEEPING, true);
}

#[test]
fn what_changed_while_closed_is_put_right_without_a_journal() {
    keeping!(KEPT);
    closed_and_opened(Place::new("kept-without"), &KEPT, || KEEPING, false);
}

fn closed_and_opened(place: Place, kept: &Mutex<Option<Vec<u8>>>, keeping: fn() -> Keeping, journals: bool) {
    for a in 0..20 {
        for b in 0..10 {
            place.put(&format!(r"folder {a}\sub {b}\file {b}.txt"), a + b);
            place.put(&format!(r"folder {a}\Résumé {b}.txt"), b);
        }
    }
    let shut = place.0.join("folder 9");
    let me = std::env::var("USERNAME").unwrap();
    let rule = |args: &[&str]| assert!(Command::new("icacls").arg(&shut).args(args).output().unwrap().status.success());

    let shelf = place.open(keeping());
    wait(&shelf);
    let before = place.fresh();
    assert!(whole(&shelf.index.read().unwrap()) == before);
    wait_for_a_list(kept);
    assert!(whole(&speed_base::kept::unpack(kept.lock().unwrap().as_ref().unwrap()).unwrap().index) == before);
    drop(shelf);
    if !journals {
        without_journals(kept);
    }

    // All kinds of changes, while nobody is looking.
    let at = |name: &str| place.0.join(name);
    fs::remove_dir_all(at("folder 0")).unwrap();
    fs::remove_file(at(r"folder 1\sub 1\file 1.txt")).unwrap();
    place.put(r"folder 1\sub 2\file 2.txt", 5000); // bigger
    fs::rename(at("folder 2"), at("another name")).unwrap();
    fs::rename(at(r"folder 3\sub 3"), at(r"folder 4\moved here")).unwrap();
    place.put(r"new\deep\deeper\deepest\new.txt", 77);
    fs::remove_dir_all(at("folder 5")).unwrap(); // the same name, but something else
    place.put("folder 5", 12);
    fs::remove_dir_all(at("folder 6")).unwrap();
    place.put(r"folder 6\only this.txt", 13);
    assert!(Command::new("attrib").arg("+h").arg(at("folder 7")).status().unwrap().success());
    assert!(Command::new("attrib").arg("+s").arg(at(r"folder 8\sub 1\file 1.txt")).status().unwrap().success());
    rule(&["/deny", &format!("{me}:(RD)")]);

    let shelf = place.open(keeping());
    // The folder on the screen is right long before the rest.
    shelf.look_at(vec![place.wide(r"new\deep")]);
    wait(&shelf);
    let (ours, fresh) = (whole(&shelf.index.read().unwrap()), place.fresh());
    rule(&["/remove:d", &me]);
    for (path, about) in &fresh {
        assert_eq!(ours.get(path), Some(about), "{}", String::from_utf16_lossy(path));
    }
    assert_eq!(ours.len(), fresh.len());
    assert!(ours != before);
}

/// Windows says which folders changed, so a start does not have to look at the others.
#[test]
fn the_journal_says_what_changed() {
    use speed_base::windows::{changed_since, reached};
    let place = Place::new("journal");
    (0..30).for_each(|n| place.put(&format!(r"{n}\a.txt"), n));
    let letter = place.wide("")[0] as u8 as char;
    let Some(from) = reached(letter) else { return println!("no journal on this drive") };
    place.put(r"3\a.txt", 99);
    place.put(r"4\new\b.txt", 1);
    fs::remove_file(place.0.join(r"5\a.txt")).unwrap();
    fs::rename(place.0.join("6"), place.0.join("60")).unwrap();
    fs::remove_dir_all(place.0.join("7")).unwrap();
    let changed = changed_since(letter, from, usize::MAX).expect("it should all be there");
    let is_in = |name: &str| changed.contains(&place.wide(name));
    for name in ["", "3", "4", r"4\new", "5", "60"] {
        assert!(is_in(name), "{name}");
    }
    assert!(!["1", "2", "6", "7", "20"].iter().any(|n| is_in(n)));
    // Nothing is said for sure about another journal, or about what it does not have.
    assert!(changed_since(letter, speed_base::windows::Reached { journal: from.journal ^ 1, ..from }, usize::MAX).is_none());
    assert!(changed_since(letter, speed_base::windows::Reached { next: u64::MAX, ..from }, usize::MAX).is_none());
    assert!(changed_since(letter, from, 1).is_none());
}

#[test]
fn a_file_with_holes_counts_for_the_room_it_takes() {
    let place = Place::new("holes");
    place.put("full.bin", 300_000);
    let at = place.0.join("holes.bin");
    fs::write(&at, [1; 1000]).unwrap();
    assert!(Command::new("fsutil").args(["sparse", "setflag"]).arg(&at).status().unwrap().success());
    fs::OpenOptions::new().write(true).open(&at).unwrap().set_len(1 << 33).unwrap();
    // Nothing but a hole. It is not empty for that.
    let hole = place.0.join("hole.bin");
    fs::write(&hole, "").unwrap();
    assert!(Command::new("fsutil").args(["sparse", "setflag"]).arg(&hole).status().unwrap().success());
    fs::OpenOptions::new().write(true).open(&hole).unwrap().set_len(1 << 33).unwrap();
    let all = place.fresh();
    let size = |name: &str| all.iter().find(|(path, _)| path.ends_with(&name.encode_utf16().chain([92]).collect::<Vec<_>>()) || path.ends_with(&name.encode_utf16().collect::<Vec<_>>())).unwrap().1.0;
    assert_eq!(size("full.bin"), 300_000);
    assert!((1..1 << 20).contains(&size("holes.bin")), "{}", size("holes.bin"));
    assert_eq!(size("hole.bin"), 1);
}

#[test]
fn the_list_from_last_time_is_there_at_once_and_a_bad_one_is_not_used() {
    keeping!(KEPT);
    let place = Place::new("at-once");
    for a in 0..60 {
        (0..60).for_each(|b| place.put(&format!(r"{a}\{b}.txt"), b));
    }
    wait(&place.open(KEEPING));
    wait_for_a_list(&KEPT);
    let shelf = place.open(KEEPING);
    while shelf.index.read().unwrap().is_empty() || shelf.age() == 0 {
        std::thread::yield_now();
    }
    assert_eq!(shelf.index.read().unwrap().len(), 2 + 60 + 3600);
    wait(&shelf);

    KEPT.lock().unwrap().as_mut().unwrap()[1000] ^= 1;
    let shelf = place.open(KEEPING);
    wait(&shelf);
    assert_eq!(shelf.age(), 0); // read from the start
    assert!(whole(&shelf.index.read().unwrap()) == place.fresh());

    // A list of other places is of no use here.
    let other = Place::new("at-once-other");
    other.put("a.txt", 1);
    let shelf = other.open(KEEPING);
    wait(&shelf);
    assert!(whole(&shelf.index.read().unwrap()) == other.fresh());
}

/// Someone renames, makes and removes things while the list is still being checked. What they did must show at once,
/// must not be undone by the check, and in the end everything must be right.
#[test]
fn changes_during_the_check_are_not_lost() {
    keeping!(KEPT);
    let place = Place::new("during");
    for a in 0..150 {
        (0..12).for_each(|b| place.put(&format!(r"{a}\{b}\file.txt"), b));
    }
    wait(&place.open(KEEPING));
    wait_for_a_list(&KEPT);
    let mut together = 0;
    for round in 0..12 {
        // So that the check has something to do as well.
        place.put(&format!(r"{}\while closed {round}\x.txt", round * 3), round);
        if round % 2 == 0 {
            without_journals(&KEPT);
        }
        let shelf = place.open(KEEPING);
        while shelf.age() == 0 {
            std::thread::yield_now();
        }
        for n in 0..200 {
            if !shelf.is_checking() {
                break;
            }
            together += 1;
            let folder = format!("{}", (n * 37 + round) % 150);
            let name = format!(r"{folder}\made {round} {n}");
            fs::create_dir(place.0.join(&name)).unwrap();
            place.put(&format!(r"{name}\inside.txt"), n);
            // Something changed in both. The check may have seen the new one while it was still empty.
            shelf.look_now(&[place.wide(&folder), place.wide(&name)]);
            assert!(shelf.index.read().unwrap().lookup(&place.wide(&format!(r"{name}\inside.txt"))).is_some(), "{name}");
            fs::rename(place.0.join(&name), place.0.join(format!("{name} again"))).unwrap();
            shelf.look_now(&[place.wide(&folder)]);
            let index = shelf.index.read().unwrap();
            assert!(index.lookup(&place.wide(&name)).is_none() && index.lookup(&place.wide(&format!(r"{name} again\inside.txt"))).is_some(), "{name}");
        }
        wait(&shelf);
        // The watcher may still have something to look at.
        let from = Instant::now();
        while whole(&shelf.index.read().unwrap()) != place.fresh() {
            assert!(from.elapsed() < Duration::from_secs(15), "round {round} stays wrong");
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    println!("{together} changes made during a check");
    assert!(together > 20);
}

#[test]
fn what_is_shown_first_is_there_before_the_list() {
    static KEPT: Mutex<Option<Vec<u8>>> = Mutex::new(None);
    static HOLD: AtomicBool = AtomicBool::new(false);
    fn load() -> Option<Vec<u8>> {
        while HOLD.load(SeqCst) {
            std::thread::sleep(Duration::from_millis(1));
        }
        KEPT.lock().unwrap().clone()
    }
    fn save(list: &[u8]) -> bool {
        *KEPT.lock().unwrap() = Some(list.to_vec());
        true
    }
    let place = Place::new("kept-first");
    place.put(r"mine\deep\one.txt", 5);
    place.put(r"mine\two.txt", 7);
    place.put(r"other\three.txt", 9);
    let keeping = || Keeping { load, save, first: vec![place.wide("mine"), place.wide("not there")] };
    let shelf = place.open(keeping());
    wait(&shelf);
    wait_for_a_list(&KEPT);
    drop(shelf);

    fs::remove_file(place.0.join(r"mine\two.txt")).unwrap();
    place.put(r"mine\new.txt", 11);
    HOLD.store(true, SeqCst);
    let shelf = place.open(keeping());
    let from = Instant::now();
    while shelf.index.read().unwrap().lookup(&place.wide(r"mine\new.txt")).is_none() {
        assert!(from.elapsed() < Duration::from_secs(20), "never read");
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(shelf.is_opening());
    assert!(shelf.index.read().unwrap().lookup(&place.wide(r"other\three.txt")).is_none());
    HOLD.store(false, SeqCst);
    wait(&shelf);
    assert!(!shelf.is_opening());
    assert!(whole(&shelf.index.read().unwrap()) == place.fresh());
}
