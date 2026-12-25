//! Makes real folders with awkward things in them, reads them, and compares.

use speed_base::index::{CLOSED, FOLDER, HIDDEN, Index, LINK, TOP};
use speed_base::order::{By, sorted};
use speed_base::{find, names, scan};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

/// A folder of our own in the temp folder, removed at the end.
struct Place(PathBuf);
impl Place {
    fn new(name: &str) -> Place {
        let at = std::env::temp_dir().join(format!("speed-files-test-{name}-{}", std::process::id()));
        fs::create_dir(&at).unwrap();
        Place(PathBuf::from(format!(r"\\?\{}", at.display())))
    }
    fn plain(&self) -> &str {
        self.0.to_str().unwrap().trim_start_matches(r"\\?\")
    }
    fn read(&self, threads: usize) -> (Index, Vec<scan::Closed>) {
        scan::scan(&[self.plain()], threads, &AtomicBool::new(false))
    }
}
impl Drop for Place {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn all(index: &Index) -> BTreeMap<Vec<u16>, (u64, u16)> {
    (2..index.len() as u32).map(|id| (index.path(id), (index.get(id).size, index.get(id).flags))).collect()
}
fn at(index: &Index, name: &str) -> u32 {
    (0..index.len() as u32).find(|&id| names::text(index.name(id)) == name).unwrap_or_else(|| panic!("{name} is missing"))
}

#[test]
fn awkward_things() {
    let place = Place::new("awkward");
    let root = &place.0;
    fs::write(root.join("ten.txt"), [0; 10]).unwrap();
    fs::write(root.join("nothing.txt"), []).unwrap();
    fs::create_dir(root.join("empty")).unwrap();
    fs::write(root.join("ends with a dot."), [0; 3]).unwrap();
    fs::write(root.join("ends with a space "), [0; 4]).unwrap();
    fs::write(root.join("මගේ ගොනුව 😀.txt"), [0; 5]).unwrap();
    let half = OsString::from_wide(&[0x61, 0xD800, 0x62]);
    fs::write(root.join(&half), [0; 6]).unwrap();
    fs::write(root.join("x".repeat(255)), [0; 7]).unwrap();
    let mut deep = root.join("deep");
    (0..40).for_each(|_| deep.push("a folder with a longer name"));
    fs::create_dir_all(&deep).unwrap(); // over 1000 letters, far past the old limit of 260
    fs::write(deep.join("bottom.bin"), [0; 1000]).unwrap();
    // A junction that points back up would go round for ever if it were followed.
    let made = Command::new("cmd").args(["/c", "mklink", "/J"]).arg(format!(r"{}\round", place.plain())).arg(place.plain()).output().unwrap();
    assert!(made.status.success());
    let hidden = Command::new("attrib").arg("+h").arg(format!(r"{}\nothing.txt", place.plain())).status().unwrap();
    assert!(hidden.success());

    let (index, closed) = place.read(4);
    assert_eq!(closed, []);
    assert_eq!(index.len(), 2 + 10 + 40 + 1); // the top and this place, ten things in it, 40 deep folders, the file at the bottom
    assert_eq!(index.get(1).size, 10 + 3 + 4 + 5 + 6 + 7 + 1000);
    assert_eq!(index.get(at(&index, "deep")).size, 1000);
    assert!(index.get(at(&index, "round")).is(LINK) && index.inside(at(&index, "round")).is_empty());
    assert!(index.get(at(&index, "nothing.txt")).is(HIDDEN));
    assert!(index.get(at(&index, "empty")).is(FOLDER));
    // Every path we give back opens the very same thing.
    for id in 2..index.len() as u32 {
        let found = fs::symlink_metadata(OsString::from_wide(&index.path(id))).unwrap();
        assert!(found.is_dir() || found.is_symlink() || found.len() == index.get(id).size);
    }
    fs::remove_dir(root.join("round")).unwrap();
}

#[test]
fn closed_folders_are_said_to_be_closed() {
    let place = Place::new("closed");
    let shut = format!(r"{}\shut", place.plain());
    fs::create_dir(&shut).unwrap();
    fs::write(format!(r"{shut}\secret.txt"), [0; 9]).unwrap();
    let me = std::env::var("USERNAME").unwrap();
    let rule = |args: &[&str]| assert!(Command::new("icacls").arg(&shut).args(args).output().unwrap().status.success());
    rule(&["/deny", &format!("{me}:(RD)")]);
    let (index, closed) = place.read(2);
    rule(&["/remove:d", &me]);
    let id = at(&index, "shut");
    assert_eq!(closed, [scan::Closed { folder: id, error: scan::NOT_ALLOWED }]);
    assert!(index.get(id).is(CLOSED));
}

#[test]
fn a_missing_place_is_said_to_be_closed() {
    let (index, closed) = scan::scan(&[r"C:\there is no such folder here"], 2, &AtomicBool::new(false));
    assert_eq!((index.len(), closed.len()), (2, 1));
}

#[test]
fn stopping_early_is_not_hidden() {
    let place = Place::new("stop");
    let (index, _) = scan::scan(&[place.plain()], 2, &AtomicBool::new(true));
    assert!(index.get(1).is(CLOSED));
}

#[test]
fn any_number_of_helpers_finds_the_same() {
    let place = Place::new("helpers");
    for a in 0..12 {
        for b in 0..12 {
            let folder = place.0.join(format!("{a}")).join(format!("{b}"));
            fs::create_dir_all(&folder).unwrap();
            (0..b).for_each(|c| fs::write(folder.join(format!("{c}.txt")), vec![0; c]).unwrap());
        }
    }
    let one = all(&place.read(1).0);
    assert_eq!(one.len(), 12 + 144 + 12 * 66);
    for threads in [2, 4, 16] {
        assert!(one == all(&place.read(threads).0), "{threads} helpers");
    }
}

/// The big one. Makes 100,000 files, so it only runs when asked: cargo test --release -- --ignored --nocapture
#[test]
#[ignore = "makes 100,000 files"]
fn a_hundred_thousand_files_in_one_folder() {
    let place = Place::new("many");
    let made = Instant::now();
    std::thread::scope(|s| {
        for t in 0..8 {
            let root: &Path = &place.0;
            s.spawn(move || (0..12_500).for_each(|i| drop(fs::File::create(root.join(format!("Holiday photo {}.jpg", i * 8 + t))).unwrap())));
        }
    });
    println!("made in {:?}", made.elapsed());
    let mut best = [std::time::Duration::MAX; 5];
    let mut keep = |i: usize, from: Instant| best[i] = best[i].min(from.elapsed());
    for _ in 0..5 {
        let t = Instant::now();
        let (index, _) = place.read(1);
        keep(0, t);
        assert_eq!(index.inside(1).len(), 100_000);
        let t = Instant::now();
        let order = sorted(&index, 1, By::Name);
        keep(1, t);
        for (i, &id) in order.iter().enumerate() {
            assert_eq!(names::text(index.name(id)), format!("Holiday photo {i}.jpg"));
        }
        let t = Instant::now();
        sorted(&index, 1, By::Newest);
        keep(2, t);
        let t = Instant::now();
        sorted(&index, 1, By::Biggest);
        keep(3, t);
        let t = Instant::now();
        assert_eq!(find::find(&index, "photo 9999", 100).total, 19); // 9999, 19999 to 99999, and 99990 to 99998
        keep(4, t);
        assert_eq!(index.get(TOP).size, 0);
    }
    println!("read {:?}, A to Z {:?}, newest {:?}, biggest {:?}, find {:?}", best[0], best[1], best[2], best[3], best[4]);
}
