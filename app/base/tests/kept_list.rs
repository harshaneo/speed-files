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
        const KEEPING: Keeping = Keeping { load, save, first: Vec::new(), heed: false, sticks: None };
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

/// Windows tells of every change on a drive. The second names in the safety net are not files of the person, so they never
/// come into the list, however often something changes there.
#[test]
fn the_safety_net_is_never_gone_into() {
    let place = Place::new("net");
    place.put(r"mine\letter.txt", 5);
    place.put(r"Speed Files net\b0\0026 letter.txt", 5);
    let shelf = Shelf::open(Some(vec![place.0.to_str().unwrap().into()]), None, || {});
    wait(&shelf);
    let clean = || {
        let index = shelf.index.read().unwrap();
        assert!(index.lookup(&place.wide("Speed Files net")).is_some() && index.lookup(&place.wide(r"mine\letter.txt")).is_some());
        assert!(index.lookup(&place.wide(r"Speed Files net\b0")).is_none(), "it went into the net");
    };
    clean();
    place.put(r"Speed Files net\b1\0027 other.txt", 5);
    shelf.look_now(&["Speed Files net", r"Speed Files net\b0", r"Speed Files net\b1"].map(|n| place.wide(n)));
    clean();
    place.put(r"mine\new.txt", 5);
    let from = Instant::now();
    while shelf.index.read().unwrap().lookup(&place.wide(r"mine\new.txt")).is_none() {
        assert!(from.elapsed() < Duration::from_secs(15), "the watcher never told");
        std::thread::sleep(Duration::from_millis(20));
    }
    clean();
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
    let keeping = || Keeping { load, save, first: vec![place.wide("mine"), place.wide("not there")], heed: true, sticks: None };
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

    // What went away while it was closed is told, once, and that nobody knows just when.
    let lost = shelf.lost();
    assert_eq!(lost.iter().map(|l| (l.path.clone(), l.folder, l.size, l.since > 0 && l.since < l.seen)).collect::<Vec<_>>(), [(place.wide(r"mine\two.txt"), false, 7, true)]);
    assert!(shelf.lost().is_empty());
    // And what goes now, with what was in it.
    fs::remove_dir_all(place.0.join("mine")).unwrap();
    let mut lost = Vec::new();
    let from = Instant::now();
    while !lost.iter().any(|l: &speed_base::lost::Lost| l.path == place.wide("mine")) {
        assert!(from.elapsed() < Duration::from_secs(30), "never told: {lost:?}");
        std::thread::sleep(Duration::from_millis(20));
        lost.extend(shelf.lost());
    }
    assert!(lost.iter().all(|l| l.since == 0));
    // It may have been looked at half way, so each file is told on its own or with its folder.
    let of = |name: &str| lost.iter().any(|l| l.path == place.wide(name) || l.inside.iter().any(|i| [&l.path[..], &[92], &i.way].concat() == place.wide(name)));
    assert!(of(r"mine\new.txt") && of(r"mine\deep\one.txt"), "{lost:?}");
    shelf.heed(false);
    fs::remove_dir_all(place.0.join("other")).unwrap();
    std::thread::sleep(Duration::from_secs(4));
    assert!(shelf.lost().is_empty());
}

/// The drive knows a file by its number, whatever it is called and wherever it lies.
#[test]
fn followed_by_its_number() {
    use speed_base::windows::{ARRIVED, DELETED, LEFT, Line, Numbered, Numbers, journal, number_of, reached};
    let place = Place::new("numbers");
    fs::create_dir(place.0.join("a")).unwrap();
    fs::create_dir(place.0.join("b")).unwrap();
    fs::write(place.0.join(r"a\plan.txt"), "the plan").unwrap();
    fs::write(place.0.join(r"a\junk.txt"), "junk").unwrap();
    let letter = place.wide("a")[0] as u8 as char;
    let Some(from) = reached(letter) else { return }; // this drive has no journal
    let (plan, junk, a, b) = (number_of(&place.wide(r"a\plan.txt")), number_of(&place.wide(r"a\junk.txt")), number_of(&place.wide("a")), number_of(&place.wide("b")));
    fs::rename(place.0.join(r"a\plan.txt"), place.0.join(r"b\other æ.txt")).unwrap();
    fs::write(place.0.join(r"b\other æ.txt"), "worked on since").unwrap();
    fs::remove_file(place.0.join(r"a\junk.txt")).unwrap();

    let mut lines: Vec<Line> = Vec::new();
    journal(letter, from, false, |line| lines.push(line)).unwrap();
    let has = |number: u64, parent: u64, why: u32| lines.iter().any(|l| (l.number, l.parent) == (number, parent) && l.why & why != 0);
    assert!(has(plan, a, LEFT) && has(plan, b, ARRIVED) && has(junk, a, DELETED) && !has(plan, a, DELETED));
    // Without the rights of an administrator no names are told.
    assert!(lines.iter().all(|l| l.name.is_empty()));
    let numbers = Numbers::new(letter).unwrap();
    let Numbered::At { path, folder, size, .. } = numbers.ask(plan) else { panic!() };
    assert_eq!((path.to_ascii_lowercase_wide(), folder, size), (place.wide(r"b\other æ.txt").to_ascii_lowercase_wide(), false, 15));
    assert_eq!(numbers.ask(junk), Numbered::Gone);
    assert_eq!(number_of(&place.wide(r"a\junk.txt")), 0);
}

trait Small {
    fn to_ascii_lowercase_wide(&self) -> Vec<u16>;
}
impl Small for Vec<u16> {
    fn to_ascii_lowercase_wide(&self) -> Vec<u16> {
        self.iter().map(|&c| if c < 128 { (c as u8).to_ascii_lowercase() as u16 } else { c }).collect()
    }
}

/// Only counts, so no name of a real file is shown.
#[test]
#[ignore]
fn what_windows_noted_here() {
    let all = speed_base::recent::recent();
    let gone = all.iter().filter(|u| speed_base::windows::number_of(&u.path) == 0).count();
    let right = all.iter().filter(|u| u.number != 0 && speed_base::windows::number_of(&u.path) == u.number).count();
    println!("{} places, {} with a number, {gone} not there any more, {right} there with that very number", all.len(), all.iter().filter(|u| u.number != 0).count());
    for u in all.iter().filter(|u| u.number != 0 && speed_base::windows::number_of(&u.path) == 0) {
        let now = speed_base::windows::Numbers::new(u.path[0] as u8 as char).map(|n| n.ask(u.number));
        print!("{} ", speed_base::windows::Numbers::new(u.path[0] as u8 as char).is_some());
        println!("{}", match now { Some(speed_base::windows::Numbered::At { .. }) => "is somewhere else", Some(speed_base::windows::Numbered::Gone) => "deleted", _ => ["no answer from C", "no answer from a drive with another letter"][(u.path[0] | 32 != 99) as usize] });
    }
}
