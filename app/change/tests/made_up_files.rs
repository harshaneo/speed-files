//! Changes real, made-up files in a folder of its own, and counts them before and after. Not one may be missing.

use speed_change::*;
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

/// A folder of our own in the temp folder, removed at the end.
struct Room(PathBuf);
impl Room {
    fn new(name: &str) -> Room {
        let at = std::env::temp_dir().join(format!("speed-change-test-{name}-{}-{}", std::process::id(), std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos()));
        fs::create_dir(&at).unwrap();
        Room(at)
    }
    fn at(&self, way: &str) -> Path {
        self.file(way).as_os_str().encode_wide().collect()
    }
    fn file(&self, way: &str) -> PathBuf {
        // Windows takes / only in short names, and we always use the long form.
        if way.is_empty() { self.0.clone() } else { self.0.join(way.replace('/', "\\")) }
    }
    fn put(&self, way: &str, text: &str) {
        let at = self.file(way);
        fs::create_dir_all(at.parent().unwrap()).unwrap();
        fs::write(at, text).unwrap();
    }
    fn folder(&self, way: &str) {
        fs::create_dir_all(self.file(way)).unwrap();
    }
    fn text(&self, way: &str) -> String {
        fs::read_to_string(self.file(way)).unwrap_or_else(|e| panic!("{way}: {e}"))
    }
    /// Everything there is, with what is in it. Links are named, never gone into.
    fn all(&self) -> BTreeMap<String, String> {
        let mut all = BTreeMap::new();
        let mut line = vec![PathBuf::from(format!(r"\\?\{}", self.0.display()))];
        let root = line[0].clone();
        while let Some(at) = line.pop() {
            for found in fs::read_dir(at).unwrap() {
                let found = found.unwrap();
                let name = found.path().strip_prefix(&root).unwrap().to_string_lossy().into_owned();
                let kind = found.file_type().unwrap();
                let what = if kind.is_symlink() {
                    "a link".into()
                } else if kind.is_dir() {
                    line.push(found.path());
                    "a folder".into()
                } else {
                    let text = fs::read(found.path()).unwrap();
                    if text.len() > 200 { format!("{} bytes, {:x}", text.len(), sum(&text)) } else { String::from_utf8_lossy(&text).into_owned() }
                };
                all.insert(name, what);
            }
        }
        all
    }
}
impl Drop for Room {
    fn drop(&mut self) {
        let long = PathBuf::from(format!(r"\\?\{}", self.0.display()));
        for (name, _) in self.all() {
            let at = long.join(name);
            if let Ok(m) = fs::symlink_metadata(&at)
                && m.permissions().readonly()
            {
                let mut p = m.permissions();
                #[allow(clippy::permissions_set_readonly_false)]
                p.set_readonly(false);
                let _ = fs::set_permissions(&at, p);
            }
        }
        let _ = fs::remove_dir_all(long);
    }
}

fn sum(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xCBF2_9CE4_8422_2325, |h, &b| (h ^ b as u64).wrapping_mul(0x100_0000_01B3))
}
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}
fn say(path: &[u16]) -> String {
    String::from_utf16_lossy(path)
}
fn rules(far: bool) -> Rules {
    let mut rules = Rules::of_this_pc();
    rules.far = far;
    rules
}
fn go(job: &Job, far: bool) -> Done {
    run(job, &rules(far), &Progress::default())
}
/// Runs it, and is not happy with any trouble.
fn well(job: &Job, far: bool) -> Done {
    let done = go(job, far);
    assert_eq!(done.troubles, [], "{job:?}");
    done
}
fn whys(done: &Done) -> Vec<Why> {
    done.troubles.iter().map(|t| t.why).collect()
}

/// Runs it, and does something else as soon as so many bytes are copied. If the job ends before that, so does the waiting.
fn meanwhile(job: &Job, progress: &Progress, after: u64, act: impl FnOnce() + Send) -> Done {
    let over = AtomicBool::new(false);
    std::thread::scope(|s| {
        s.spawn(|| {
            while progress.done.load(Relaxed) < after {
                if over.load(Relaxed) {
                    return;
                }
                std::thread::yield_now();
            }
            act();
        });
        let done = run(job, &rules(true), progress);
        over.store(true, Relaxed);
        done
    })
}

/// Everything awkward we could think of, in one folder.
fn awkward(room: &Room) {
    room.put("from/plan.txt", "the plan");
    room.put("from/empty.txt", "");
    room.put("from/මගේ ගොනුව 😀.txt", "sinhala");
    room.put("from/trip/day 1/notes.txt", "deep");
    room.put("from/trip/day 1/plan.txt", "another plan");
    room.folder("from/trip/nothing in here");
    room.put("elsewhere/precious.txt", "only one of its kind");
    let long = |way: &str| PathBuf::from(format!(r"\\?\{}", room.file("from").join(way).display()));
    fs::write(long("trip").join("ends with a dot."), "dot").unwrap();
    fs::write(long("trip").join("ends with a space "), "space").unwrap();
    fs::write(long("trip").join(OsString::from_wide(&[0x61, 0xD800, 0x62])), "half a letter").unwrap();
    let mut deep = long("trip");
    (0..12).for_each(|_| deep.push("a folder with a rather long name"));
    fs::create_dir_all(&deep).unwrap();
    fs::write(deep.join("bottom.txt"), "bottom").unwrap();
    fs::write(room.file("from/trip/big.bin"), (0..3_000_000u32).map(|n| ((n * 7) >> 3) as u8).collect::<Vec<_>>()).unwrap();
    let locked = room.file("from/trip/read only.txt");
    fs::write(&locked, "do not write").unwrap();
    let mut p = fs::metadata(&locked).unwrap().permissions();
    p.set_readonly(true);
    fs::set_permissions(&locked, p).unwrap();
    let made = Command::new("cmd").args(["/c", "mklink", "/J"]).arg(room.file("from/trip/a link")).arg(room.file("elsewhere")).output().unwrap();
    assert!(made.status.success());
}

fn date(room: &Room, way: &str) -> u64 {
    fs::symlink_metadata(room.file(way)).unwrap().last_write_time()
}

#[test]
fn there_and_back_again() {
    for far in [false, true] {
        let room = Room::new(if far { "far" } else { "near" });
        awkward(&room);
        room.folder("to");
        let (before, dates) = (room.all(), [date(&room, "from/trip/day 1/notes.txt"), date(&room, "from/trip/day 1"), date(&room, "from/trip")]);
        let what = vec![room.at("from/plan.txt"), room.at("from/trip"), room.at("from/empty.txt"), room.at("from/මගේ ගොනුව 😀.txt")];

        let done = well(&Job::Move { what: what.clone(), into: room.at("to") }, far);
        assert_eq!((done.steps.len(), done.numbered), (4, 0));
        // The same things, only somewhere else.
        let moved: BTreeMap<String, String> = before.iter().map(|(k, v)| (k.strip_prefix(r"from\").map_or(k.clone(), |k| format!(r"to\{k}")), v.clone())).collect();
        assert_eq!(room.all(), moved, "far: {far}");
        assert_eq!([date(&room, "to/trip/day 1/notes.txt"), date(&room, "to/trip/day 1"), date(&room, "to/trip")], dates);
        assert!(fs::metadata(room.file("to/trip/read only.txt")).unwrap().permissions().readonly());
        assert_eq!(room.text("to/trip/a link/precious.txt"), "only one of its kind");

        let undone = well(&Job::Undo { steps: done.steps }, far);
        assert_eq!(undone.count, 4);
        assert_eq!(room.all(), before, "far: {far}");
    }
}

#[test]
fn copies_are_whole_and_nothing_is_replaced() {
    let room = Room::new("copy");
    awkward(&room);
    room.put("to/plan.txt", "a different plan");
    room.put("to/trip/day 1/notes.txt", "different notes");
    let before = room.all();
    let copy = Job::Copy { what: vec![room.at("from/plan.txt"), room.at("from/trip")], into: room.at("to") };
    let done = well(&copy, false);
    assert_eq!((done.numbered, done.steps.clone()), (2, vec![Step::Copied { to: room.at("to").into_iter().chain(wide(r"\plan (2).txt")).collect() }, Step::Copied { to: room.at("to").into_iter().chain(wide(r"\trip (2)")).collect() }]));
    let after = room.all();
    // All that was there is still there, and still the same.
    assert!(before.iter().all(|(k, v)| after.get(k) == Some(v)));
    for (k, v) in before.iter().filter_map(|(k, v)| Some((k.strip_prefix(r"from\trip")?, v))) {
        assert_eq!(after.get(&format!(r"to\trip (2){k}")), Some(v), "{k}");
    }
    assert_eq!(date(&room, "to/trip (2)/day 1/notes.txt"), date(&room, "from/trip/day 1/notes.txt"));
    // Again and again: always the next number. Also right next to itself.
    well(&copy, false);
    well(&Job::Copy { what: vec![room.at("from/plan.txt")], into: room.at("from") }, false);
    assert_eq!((room.text("to/plan (3).txt"), room.text("from/plan (2).txt"), room.text("to/plan.txt")), ("the plan".into(), "the plan".into(), "a different plan".into()));
    assert!(!room.all().keys().any(|k| k.contains(MARK)));
}

#[test]
fn moves_that_make_no_sense() {
    let room = Room::new("sense");
    room.put("a/b/c.txt", "c");
    room.put("d.txt", "d");
    assert!(Command::new("cmd").args(["/c", "mklink", "/J"]).arg(room.file("round")).arg(room.file("a/b")).output().unwrap().status.success());
    let before = room.all();
    let into = |what: &str, into: &str, moving: bool, far| {
        let (what, into) = (vec![room.at(what)], room.at(into));
        whys(&go(&if moving { Job::Move { what, into } } else { Job::Copy { what, into } }, far))
    };
    for far in [false, true] {
        assert_eq!(into("a", "a/b", true, far), [Why::InsideItself]);
        assert_eq!(into("a", "a", true, far), [Why::InsideItself]);
        assert_eq!(into("a", "a/b", false, far), [Why::InsideItself]);
        assert_eq!(into("a", "round", true, far), [Why::InsideItself], "through a link");
        assert_eq!(into("a", "round", false, far), [Why::InsideItself]);
        assert_eq!(into("d.txt", "", true, far), [Why::AlreadyThere]);
        assert_eq!(into("a/b/c.txt", "round", true, far), [Why::AlreadyThere], "through a link");
        assert_eq!(into("gone.txt", "a", true, far), [Why::NotHere]);
        assert_eq!(into("d.txt", "gone", true, far), [Why::NoPlace]);
        assert_eq!(into("d.txt", "a/b/c.txt", true, far), [Why::NoPlace]);
    }
    assert_eq!(room.all(), before);
}

#[test]
fn a_file_in_use_stays_whole() {
    for far in [false, true] {
        let room = Room::new(if far { "use-far" } else { "use" });
        (0..20).for_each(|i| room.put(&format!("from/box/{i}.txt"), &format!("number {i}")));
        room.put("from/free.txt", "free");
        room.folder("to");
        let before = room.all();
        // Opened so that nobody else may read, move or delete it.
        let open = fs::OpenOptions::new().read(true).share_mode(0).open(room.file("from/box/7.txt")).unwrap();
        let done = go(&Job::Move { what: vec![room.at("from/box"), room.at("from/box/7.txt"), room.at("from/free.txt")], into: room.at("to") }, far);
        assert_eq!(done.steps.len(), 1, "{:?}", done.troubles);
        assert!(done.troubles.len() == 2 && whys(&done).iter().all(|w| matches!(w, Why::InUse | Why::NotAllowed)), "{:?}", done.troubles);
        drop(open);
        // The box was not taken apart, and nothing half made is left.
        let mut expected = before.clone();
        expected.remove(r"from\free.txt");
        expected.insert(r"to\free.txt".into(), "free".into());
        assert_eq!(room.all(), expected, "far: {far}");
        // One that others may read but not delete: the copy is good, so it stays, and the old one stays too.
        if far {
            let open = fs::OpenOptions::new().read(true).share_mode(1).open(room.file("from/box/7.txt")).unwrap();
            let done = go(&Job::Move { what: vec![room.at("from/box")], into: room.at("to") }, far);
            assert_eq!(whys(&done), [Why::OldOneStays]);
            drop(open);
            assert_eq!(room.text("from/box/7.txt"), "number 7");
            (0..20).for_each(|i| assert_eq!(room.text(&format!("to/box/{i}.txt")), format!("number {i}")));
        }
    }
}

#[test]
fn stopping_half_way_leaves_nothing_behind() {
    let room = Room::new("stop");
    let big: Vec<u8> = (0..60_000_000u32).map(|n| (n >> 5) as u8).collect();
    fs::create_dir(room.file("from")).unwrap();
    for i in 0..6 {
        fs::write(room.file(&format!("from/{i}.bin")), &big).unwrap();
    }
    room.folder("to");
    let before = room.all();
    for (job, after) in [(Job::Move { what: vec![room.at("from")], into: room.at("to") }, 90_000_000), (Job::Copy { what: vec![room.at("from")], into: room.at("to") }, 1), (Job::Copy { what: vec![room.at("from/3.bin")], into: room.at("to") }, 1_000_000)] {
        let progress = Progress::default();
        let done = meanwhile(&job, &progress, after, || progress.stop.store(true, Relaxed));
        assert!(done.stopped && done.steps.is_empty() && done.troubles.is_empty(), "{done:?}");
        assert!(room.all() == before, "something was left or lost");
    }
    // Left alone it counts up to all of it.
    let progress = Progress::default();
    run(&Job::Copy { what: vec![room.at("from/1.bin")], into: room.at("to") }, &rules(true), &progress);
    assert_eq!((progress.done.load(Relaxed), progress.total.load(Relaxed)), (60_000_000, 60_000_000));
}

#[test]
fn a_pause_holds_everything_until_it_ends() {
    let room = Room::new("pause");
    let big: Vec<u8> = (0..60_000_000u32).map(|n| (n >> 5) as u8).collect();
    fs::create_dir(room.file("from")).unwrap();
    for i in 0..4 {
        fs::write(room.file(&format!("from/{i}.bin")), &big).unwrap();
    }
    (0..200).for_each(|i| room.put(&format!("from/{i}.txt"), "small"));
    room.folder("to");
    let before = room.all();
    let still = |progress: &Progress| {
        progress.pause.store(true, Relaxed);
        // What is under way right now may still end, and then nothing moves.
        std::thread::sleep(std::time::Duration::from_millis(400));
        let far = progress.done.load(Relaxed);
        std::thread::sleep(std::time::Duration::from_millis(400));
        assert_eq!(progress.done.load(Relaxed), far);
        assert!(far < progress.total.load(Relaxed), "it was over before the pause");
        assert!(!room.file("to/from").exists(), "it has its real name already");
    };
    // Paused and stopped: as if nothing had been.
    let copy = Job::Copy { what: vec![room.at("from")], into: room.at("to") };
    let progress = Progress::default();
    let done = meanwhile(&copy, &progress, 1, || {
        still(&progress);
        progress.stop.store(true, Relaxed);
    });
    assert!(done.stopped && done.steps.is_empty() && done.troubles.is_empty(), "{done:?}");
    assert!(room.all() == before, "something was left or lost");
    // Paused and gone on: all of it, a move as well.
    for job in [copy, Job::Move { what: vec![room.at("from")], into: room.at("to") }] {
        let progress = Progress::default();
        let done = meanwhile(&job, &progress, 1, || {
            still(&progress);
            progress.pause.store(false, Relaxed);
        });
        assert_eq!((done.troubles.len(), done.steps.len(), done.stopped), (0, 1, false), "{done:?}");
        let now = room.all();
        for (name, text) in before.iter().filter(|b| b.0.contains('.')) {
            assert!(now.get(&format!(r"to\{name}")) == Some(text), "{name}");
        }
        if matches!(job, Job::Copy { .. }) {
            fs::remove_dir_all(room.file("to/from")).unwrap();
        }
    }
    assert!(!room.file("from").exists());
}

#[test]
fn into_a_new_folder_and_out_again() {
    for far in [false, true] {
        let room = Room::new("gather");
        room.put("a.txt", "one");
        room.put("b.txt", "two");
        room.put("New folder/c.txt", "three");
        room.put("stays.txt", "four");
        let before = room.all();
        let mut history = History::default();
        let what = vec![room.at("a.txt"), room.at("b.txt"), room.at("New folder")];
        kept(&mut history, Some(Job::Gather { what, into: room.at(""), name: wide("New folder") }), far);
        let after = room.all();
        assert_eq!(after.keys().map(String::as_str).collect::<Vec<_>>(), ["New folder (2)", r"New folder (2)\New folder", r"New folder (2)\New folder\c.txt", r"New folder (2)\a.txt", r"New folder (2)\b.txt", "stays.txt"]);
        for _ in 0..2 {
            let undo = history.undo();
            kept(&mut history, undo, far);
            assert_eq!(room.all(), before);
            let redo = history.redo();
            kept(&mut history, redo, far);
            assert_eq!(room.all(), after);
        }
        // If nothing can go in, no empty folder is left standing around.
        let done = go(&Job::Gather { what: vec![room.at("nowhere.txt")], into: room.at(""), name: wide("Empty") }, far);
        assert_eq!((whys(&done), done.steps.len()), (vec![Why::NotHere], 0));
        assert_eq!(room.all(), after);
        // One of two is enough for a folder.
        let done = go(&Job::Gather { what: vec![room.at("nowhere.txt"), room.at("stays.txt")], into: room.at(""), name: wide("Some") }, far);
        assert_eq!((whys(&done), done.steps.len(), room.text("Some/stays.txt")), (vec![Why::NotHere], 2, "four".into()));
        assert_eq!(whys(&go(&Job::Gather { what: vec![room.at("Some")], into: room.at(""), name: wide("a?b") }, far)), [Why::BadName]);
    }
}

#[test]
fn shortcuts_replace_nothing() {
    let room = Room::new("shortcut");
    room.put("plan æ.txt", "the plan");
    room.put("Work/in it.txt", "x");
    room.put("desk/plan æ.lnk", "somebody else's");
    let what = vec![room.at("plan æ.txt"), room.at("Work"), room.at("gone.txt")];
    let done = go(&Job::Shortcut { what, into: room.at("desk") }, false);
    assert_eq!(whys(&done), [Why::NotHere]);
    assert_eq!(done.steps, [Step::Copied { to: room.at("desk/plan æ (2).lnk") }, Step::Copied { to: room.at("desk/Work.lnk") }]);
    assert_eq!(room.text("desk/plan æ.lnk"), "somebody else's");
    assert_eq!(room.all().len(), 7, "{:?}", room.all().keys());
    // What Windows wrote starts like every shortcut, and holds the way there.
    for (link, to) in [("desk/plan æ (2).lnk", "plan æ.txt"), ("desk/Work.lnk", "Work")] {
        let bytes = fs::read(room.file(link)).unwrap();
        assert_eq!(bytes[..4], [0x4C, 0, 0, 0]);
        let name: Vec<u8> = wide(to).into_iter().flat_map(u16::to_le_bytes).collect();
        assert!(bytes.windows(name.len()).any(|w| w == name), "{link}");
    }
    assert_eq!(whys(&go(&Job::Shortcut { what: vec![room.at("Work")], into: room.at("nowhere") }, false)), [Why::NoPlace]);
}

#[test]
fn a_place_that_goes_away_half_way() {
    // The way to the new place is a link, so it can be taken away like a drive that is pulled out.
    let room = Room::new("away");
    let big: Vec<u8> = (0..40_000_000u32).map(|n| (n >> 5) as u8).collect();
    room.folder("from");
    for i in 0..6 {
        fs::write(room.file(&format!("from/{i}.bin")), &big).unwrap();
    }
    room.folder("real");
    let made = Command::new("cmd").args(["/c", "mklink", "/J"]).arg(room.file("to")).arg(room.file("real")).output().unwrap();
    assert!(made.status.success());
    let before = |room: &Room| room.all().into_iter().filter(|(name, _)| name.starts_with("from")).collect::<Vec<_>>();
    let all = before(&room);
    let done = meanwhile(&Job::Move { what: vec![room.at("from")], into: room.at("to") }, &Progress::default(), 50_000_000, || fs::remove_dir(room.file("to")).unwrap());
    assert_eq!((whys(&done), done.steps.len()), (vec![Why::NoPlace], 0));
    assert!(before(&room) == all, "something was lost");
}

#[test]
fn something_new_in_the_old_folder_is_not_lost() {
    // Someone saves a file into a folder and changes another while it is on its way to another drive.
    let room = Room::new("new");
    let big: Vec<u8> = vec![7; 80_000_000];
    room.put("from/box/a.txt", "a");
    fs::write(room.file("from/box/big.bin"), &big).unwrap();
    room.folder("to");
    let progress = Progress::default();
    let job = Job::Move { what: vec![room.at("from/box")], into: room.at("to") };
    let done = meanwhile(&job, &progress, 2_000_000, || room.put("from/box/new.txt", "just written"));
    assert_eq!(whys(&done), [Why::OldOneStays]);
    assert_eq!((room.text("from/box/new.txt"), room.text("to/box/a.txt")), ("just written".into(), "a".into()));
}

#[test]
fn names() {
    let room = Room::new("names");
    room.put("a.txt", "a");
    room.put("b.txt", "b");
    let name = |what: &str, name: &str| go(&Job::Rename { what: room.at(what), name: wide(name) }, false);
    let done = name("a.txt", "A.txt"); // only a bigger letter
    assert_eq!(done.steps.len(), 1);
    assert!(room.all().contains_key("A.txt"));
    well(&Job::Undo { steps: done.steps }, false);
    assert!(room.all().contains_key("a.txt"));
    assert_eq!(whys(&name("a.txt", "b.txt")), [Why::Taken]);
    assert_eq!(whys(&name("a.txt", "B.TXT")), [Why::Taken]);
    for bad in ["", "a/b", r"..\up.txt", "a.", "nul", "x:y"] {
        assert_eq!(whys(&name("a.txt", bad)), [Why::BadName], "{bad}");
    }
    assert_eq!(name("a.txt", "a.txt"), Done::default());
    assert_eq!(whys(&name("gone.txt", "c.txt")), [Why::NotHere]);
    let done = name("a.txt", "මගේ.txt");
    assert_eq!((room.text("මගේ.txt"), room.text("b.txt")), ("a".into(), "b".into()));
    // The old name was taken meanwhile. Undoing does not replace it.
    room.put("a.txt", "someone else's");
    let undone = well(&Job::Undo { steps: done.steps }, false);
    assert_eq!((undone.numbered, room.text("a.txt"), room.text("a (2).txt")), (1, "someone else's".into(), "a".into()));

    let new = || well(&Job::NewFolder { into: room.at(""), name: wide("New folder") }, false);
    let (first, second) = (new(), new());
    assert!(room.file("New folder").is_dir() && room.file("New folder (2)").is_dir() && second.numbered == 1);
    room.put("New folder/kept.txt", "kept");
    let undone = go(&Job::Undo { steps: [first.steps, second.steps].concat() }, false);
    assert_eq!((undone.count, whys(&undone)), (1, vec![Why::NotEmpty]));
    assert_eq!(room.text("New folder/kept.txt"), "kept");
}

#[test]
fn to_the_bin_and_back() {
    let room = Room::new("bin");
    awkward(&room);
    room.put("from/trip2/x.txt", "x");
    let before = room.all();
    let what: Vec<Path> = ["from/plan.txt", "from/trip2", "from/මගේ ගොනුව 😀.txt", "from/empty.txt", "from/trip/read only.txt", "from/trip/a link"].map(|w| room.at(w)).to_vec();
    let done = well(&Job::Delete { what: what.clone() }, false);
    assert_eq!(done.steps.len(), what.len());
    for (step, from) in done.steps.iter().zip(&what) {
        let Step::Binned { from: was, bin } = step else { panic!("{step:?}") };
        assert_eq!(was, from);
        assert!(say(bin).to_lowercase().contains("$recycle.bin"), "{}", say(bin));
        assert!(fs::symlink_metadata(PathBuf::from(OsString::from_wide(from))).is_err());
    }
    assert_eq!(room.text("elsewhere/precious.txt"), "only one of its kind");
    // One of the names is taken by the time it comes back.
    room.put("from/plan.txt", "written since");
    let undone = well(&Job::Undo { steps: done.steps.clone() }, false);
    assert_eq!((undone.count, undone.numbered), (what.len(), 1));
    let mut expected = before;
    expected.insert(r"from\plan.txt".into(), "written since".into());
    expected.insert(r"from\plan (2).txt".into(), "the plan".into());
    assert_eq!(room.all(), expected);
    // Nothing of ours is left in the bin, not even its note.
    for step in &done.steps {
        let Step::Binned { bin, .. } = step else { unreachable!() };
        for bin in [say(bin), say(bin).replace(r"\$R", r"\$I")] {
            assert!(fs::symlink_metadata(&bin).is_err(), "{bin}");
        }
    }
    // What is not there, or has a name the shell would change into another one, is left alone.
    let odd: Path = room.at("from/trip/ends with a space ");
    room.put("from/trip/ends with a space", "not this one");
    assert_eq!(whys(&go(&Job::Delete { what: vec![odd, room.at("gone.txt")] }, false)), [Why::BinCannot, Why::NotHere]);
    assert_eq!(room.text("from/trip/ends with a space"), "not this one");
}

#[test]
fn out_of_the_bin_to_where_it_was() {
    let room = Room::new("putback");
    room.put("a/b/plan.txt", "the plan");
    room.put("a/b/deep/one.txt", "one");
    let before = room.all();
    let what: Vec<Path> = ["a/b/plan.txt", "a/b/deep"].map(|w| room.at(w)).to_vec();
    let steps = well(&Job::Delete { what }, false).steps;
    let all: Vec<(Path, Path)> = steps.iter().map(|s| if let Step::Binned { from, bin } = s { (from.clone(), bin.clone()) } else { panic!("{s:?}") }).collect();
    let empty = room.all();
    // The folders they were in are gone too.
    fs::remove_dir(room.file("a/b")).unwrap();
    fs::remove_dir(room.file("a")).unwrap();
    let mut history = History::default();
    let job = Job::PutBack { what: all.clone() };
    let done = well(&job, false);
    history.keep(&job, &done);
    assert_eq!((room.all(), done.numbered), (before.clone(), 0));
    assert!(all.iter().all(|(_, bin)| fs::symlink_metadata(PathBuf::from(OsString::from_wide(bin))).is_err()));
    // It can be undone, and done again.
    let undo = history.undo().unwrap();
    history.keep(&undo, &well(&undo, false));
    assert!(!room.file("a").exists());
    let redo = history.redo().unwrap();
    history.keep(&redo, &well(&redo, false));
    assert_eq!(room.all(), before);
    // What is not in the bin any more makes no folders, and nothing else is ever taken for a thing in the bin.
    fs::remove_dir_all(room.file("a")).unwrap();
    room.put("mine.txt", "mine");
    for bin in [all[0].1.clone(), room.at("mine.txt")] {
        let done = go(&Job::PutBack { what: vec![(all[0].0.clone(), bin)] }, false);
        assert_eq!((whys(&done), done.steps.len()), (vec![Why::NotHere], 0));
    }
    assert!(!room.file("a").exists() && room.text("mine.txt") == "mine" && !empty.is_empty());
}

#[test]
fn undoing_a_copy_goes_to_the_bin() {
    let room = Room::new("uncopy");
    room.put("a.txt", "a");
    room.folder("to");
    let done = well(&Job::Copy { what: vec![room.at("a.txt")], into: room.at("to") }, false);
    fs::write(room.file("to/a.txt"), "worked on").unwrap();
    // Something else goes there and back first, to learn where the bin is.
    let known = well(&Job::Delete { what: vec![room.at("a.txt")] }, false).steps;
    let Step::Binned { bin, .. } = &known[0] else { panic!("{known:?}") };
    let bins = PathBuf::from(OsString::from_wide(parent(bin).unwrap()));
    well(&Job::Undo { steps: known.clone() }, false);

    assert_eq!(well(&Job::Undo { steps: done.steps }, false).count, 1);
    assert!(!room.file("to/a.txt").exists());
    assert_eq!(room.text("a.txt"), "a");
    // Windows wrote down where it came from. By that it is found, and fetched back, so nothing of ours stays in the bin.
    let copy = room.at("to/a.txt");
    let from: Vec<u8> = copy.iter().flat_map(|c| c.to_le_bytes()).collect();
    let note = fs::read_dir(bins).unwrap().map(|f| f.unwrap().path()).find(|f| f.file_name().unwrap().to_string_lossy().starts_with("$I") && fs::read(f).is_ok_and(|text| text.windows(from.len()).any(|w| w == from))).expect("it is in the bin");
    let bin = note.with_file_name(note.file_name().unwrap().to_string_lossy().replacen("$I", "$R", 1));
    well(&Job::Undo { steps: vec![Step::Binned { from: copy, bin: bin.as_os_str().encode_wide().collect() }] }, false);
    assert_eq!(room.text("to/a.txt"), "worked on");
}

#[test]
fn for_good_takes_only_what_was_said() {
    let room = Room::new("good");
    awkward(&room);
    let done = go(&Job::DeleteForGood { what: vec![room.at("from/trip"), room.at("gone.txt")] }, false);
    assert_eq!((done.count, whys(&done)), (1, vec![Why::NotHere]));
    let left = room.all();
    assert!(!left.keys().any(|k| k.starts_with(r"from\trip")), "{:?}", left.keys());
    assert_eq!((left.len(), left[r"elsewhere\precious.txt"].as_str(), left[r"from\plan.txt"].as_str()), (6, "only one of its kind", "the plan"));
    // That Windows itself is refused is tested in lib.rs by asking the rules alone.
    // No test may ever hand a real place to something that deletes: if the rules had a mistake, it would be gone.
}

#[test]
fn read_only_and_back() {
    let room = Room::new("read-only");
    room.put("a.txt", "one");
    room.put("b.txt", "two");
    room.folder("c");
    let locked = |way: &str| fs::metadata(room.file(way)).unwrap().permissions().readonly();
    let (before, date) = (room.all(), date(&room, "a.txt"));
    let mut history = History::default();
    let job = Job::ReadOnly { what: vec![room.at("a.txt"), room.at("b.txt")], on: true };
    let done = well(&job, false);
    history.keep(&job, &done);
    assert!(done.steps.len() == 2 && locked("a.txt") && locked("b.txt"));
    assert!(fs::write(room.file("a.txt"), "by mistake").is_err());
    // Those that are it already are left as they are, and a folder is none of our business.
    assert!(well(&job, false).steps.is_empty());
    assert_eq!(whys(&go(&Job::ReadOnly { what: vec![room.at("c")], on: true }, false)), [Why::NotAllowed]);
    let back = history.undo();
    kept(&mut history, back, false);
    assert!(!locked("a.txt") && !locked("b.txt"));
    let again = history.redo();
    kept(&mut history, again, false);
    assert!(locked("a.txt") && locked("b.txt"));
    assert_eq!((room.all(), self::date(&room, "a.txt")), (before, date));
}

#[test]
fn hidden_and_back() {
    let room = Room::new("hidden");
    room.put("a.txt", "one");
    room.folder("c");
    let hidden = |way: &str| fs::metadata(room.file(way)).unwrap().file_attributes() & 2 != 0;
    let mut history = History::default();
    let job = Job::Hide { what: vec![room.at("a.txt"), room.at("c")], on: true };
    let done = well(&job, false);
    history.keep(&job, &done);
    assert!(done.steps.len() == 2 && hidden("a.txt") && hidden("c") && well(&job, false).steps.is_empty());
    let back = history.undo();
    kept(&mut history, back, false);
    assert!(!hidden("a.txt") && !hidden("c") && room.text("a.txt") == "one" && room.file("c").is_dir());
}

#[test]
fn turned_photos() {
    let room = Room::new("turned");
    // The smallest thing that is built like a JPEG without any notes in it.
    let photo = [0xFF, 0xD8, 0xFF, 0xDB, 0, 4, 9, 9, 0xFF, 0xDA, 0, 2, 1, 2, 3, 0xFF, 0xD9];
    fs::write(room.file("a.jpg"), photo).unwrap();
    room.put("b.jpg", "no photo at all");
    fs::write(room.file("c.jpg"), photo).unwrap();
    let long_ago = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000);
    fs::File::options().write(true).open(room.file("a.jpg")).unwrap().set_modified(long_ago).unwrap();
    let mut read_only = fs::metadata(room.file("c.jpg")).unwrap().permissions();
    read_only.set_readonly(true);
    fs::set_permissions(room.file("c.jpg"), read_only).unwrap();
    let made = fs::metadata(room.file("a.jpg")).unwrap().creation_time();
    let mut history = History::default();
    let job = Job::Turn { what: ["a.jpg", "b.jpg", "c.jpg"].map(|n| room.at(n)).to_vec(), way: Way::Right };
    let done = go(&job, false);
    assert_eq!((whys(&done), done.steps.len()), (vec![Why::CannotTurn, Why::NotAllowed], 1));
    history.keep(&job, &done);
    let turned = fs::read(room.file("a.jpg")).unwrap();
    // The photo itself is all there, and nothing else is left behind.
    assert!(turned.len() == photo.len() + 36 && turned.ends_with(&photo[2..]));
    assert_eq!((room.all().len(), room.text("b.jpg"), fs::read(room.file("c.jpg")).unwrap()), (3, "no photo at all".into(), photo.to_vec()));
    let about = fs::metadata(room.file("a.jpg")).unwrap();
    assert_eq!((about.modified().unwrap().duration_since(long_ago).unwrap().as_secs(), about.creation_time()), (2, made));
    // Back and forth only changes the note.
    let back = history.undo();
    kept(&mut history, back, false);
    let straight = fs::read(room.file("a.jpg")).unwrap();
    assert!(straight.len() == turned.len() && straight.iter().zip(&turned).filter(|(a, b)| a != b).count() == 1);
    let again = history.redo();
    kept(&mut history, again, false);
    assert_eq!(fs::read(room.file("a.jpg")).unwrap(), turned);
}

#[test]
fn cut_photos() {
    let room = Room::new("cut");
    let photo = include_bytes!("../src/made-up/whole.jpg");
    fs::write(room.file("sea.jpg"), photo).unwrap();
    room.put("no.png", "no photo at all");
    let part = Cut { x: 16, y: 32, wide: 80, high: 60 };
    let done = well(&Job::Cut { what: room.at("sea.jpg"), part, over: false }, false);
    assert_eq!(done.steps, [Step::Copied { to: room.at("sea cropped.jpg") }]);
    let new = fs::read(room.file("sea cropped.jpg")).unwrap();
    let head = photos::Head::of(&new).unwrap();
    assert_eq!((head.wide, head.high, fs::read(room.file("sea.jpg")).unwrap() == photo), (80, 60, true));
    // The next one gets a number, as any name that is taken.
    assert_eq!(well(&Job::Cut { what: room.at("sea.jpg"), part, over: false }, false).steps, [Step::Copied { to: room.at("sea cropped (2).jpg") }]);
    // In its place: the old one is in the recycle bin, and both ways back lead there.
    let mut history = History::default();
    let job = Job::Cut { what: room.at("sea.jpg"), part, over: true };
    let done = go(&job, false);
    assert!(done.troubles.is_empty() && matches!(&done.steps[..], [Step::Binned { from, .. }, Step::Copied { to }] if from == to), "{done:?}");
    history.keep(&job, &done);
    assert_eq!(fs::read(room.file("sea.jpg")).unwrap(), new);
    let back = history.undo();
    kept(&mut history, back, false);
    assert!(fs::read(room.file("sea.jpg")).unwrap() == photo);
    let again = history.redo();
    kept(&mut history, again, false);
    assert_eq!(fs::read(room.file("sea.jpg")).unwrap(), new);
    let back = history.undo();
    kept(&mut history, back, false);
    // What cannot be cut stays as it is, and nothing unfinished is left behind.
    for (name, part) in [("no.png", part), ("sea.jpg", Cut { x: 3, ..part }), ("sea.jpg", Cut { wide: 9999, ..part })] {
        assert_eq!(whys(&go(&Job::Cut { what: room.at(name), part, over: true }, false)), [Why::CannotTurn]);
    }
    assert_eq!((room.all().len(), fs::read(room.file("sea.jpg")).unwrap() == photo), (4, true));
}

/// Does a job and keeps it, as the app does.
fn kept(history: &mut History, job: Option<Job>, far: bool) -> Done {
    let job = job.expect("there is something to do");
    let done = go(&job, far);
    history.keep(&job, &done);
    done
}

#[test]
fn everything_can_be_undone_and_done_again() {
    for far in [false, true] {
        let room = Room::new(if far { "again-far" } else { "again" });
        awkward(&room);
        room.put("to/plan.txt", "a different plan");
        let mut history = History::default();
        let mut then = vec![room.all()];
        let jobs = [
            Job::Move { what: vec![room.at("from/plan.txt"), room.at("from/trip")], into: room.at("to") },
            Job::Rename { what: room.at("to/trip"), name: wide("journey") },
            Job::NewFolder { into: room.at("to/journey"), name: wide("New folder") },
            Job::Rename { what: room.at("to/journey/New folder"), name: wide("day 2") },
            Job::Copy { what: vec![room.at("from/empty.txt"), room.at("to/plan (2).txt")], into: room.at("to/journey/day 2") },
            Job::Delete { what: vec![room.at("to/journey/day 2/plan (2).txt"), room.at("from/empty.txt")] },
        ];
        for job in jobs {
            let done = kept(&mut history, Some(job), far);
            assert_eq!((done.troubles, done.left, done.elsewhere), (vec![], vec![], vec![]));
            then.push(room.all());
        }
        assert!(!history.can_redo());
        let dates = |room: &Room| [date(room, "to/journey/day 1/notes.txt"), date(room, "to/journey/day 1")];
        let when = dates(&room);
        for round in 0..2 {
            for before in then.iter().rev().skip(1) {
                let job = history.undo();
                assert_eq!(kept(&mut history, job, far).troubles, []);
                assert_eq!(&room.all(), before, "undo, far: {far}, round {round}");
            }
            assert!(!history.can_undo());
            for after in &then[1..] {
                let job = history.redo();
                assert_eq!(kept(&mut history, job, far).troubles, []);
                assert_eq!(&room.all(), after, "redo, far: {far}, round {round}");
            }
            assert!(!history.can_redo());
            assert_eq!(dates(&room), when);
        }
        // So that nothing of ours stays in the bin.
        let job = history.undo();
        kept(&mut history, job, far);
        assert_eq!(room.all(), then[then.len() - 2]);
    }
}

#[test]
fn a_name_taken_in_between_belongs_to_someone_else() {
    let room = Room::new("theirs");
    room.put("a.txt", "ours");
    room.folder("to");
    let mut history = History::default();
    kept(&mut history, Some(Job::Rename { what: room.at("a.txt"), name: wide("b.txt") }), false);
    kept(&mut history, Some(Job::Move { what: vec![room.at("b.txt")], into: room.at("to") }), false);
    room.put("b.txt", "theirs");
    let job = history.undo();
    let done = kept(&mut history, job, false);
    assert_eq!((done.numbered, done.elsewhere), (1, vec![(room.at("b.txt"), room.at("b (2).txt"))]));
    // The rename before that was about our file, whatever it is called by now.
    let job = history.undo();
    kept(&mut history, job, false);
    assert_eq!((room.text("a.txt"), room.text("b.txt")), ("ours".into(), "theirs".into()));
    for _ in 0..2 {
        let job = history.redo();
        kept(&mut history, job, false);
    }
    assert_eq!((room.text("to/b.txt"), room.text("b.txt")), ("ours".into(), "theirs".into()));

    // The same the other way round: a name is taken when something is done again.
    for _ in 0..2 {
        let job = history.undo();
        kept(&mut history, job, false);
    }
    room.put("b (2).txt", "theirs too");
    for _ in 0..2 {
        let job = history.redo();
        kept(&mut history, job, false);
    }
    assert_eq!((room.text("to/b.txt"), room.text("b.txt"), room.text("b (2).txt")), ("ours".into(), "theirs".into(), "theirs too".into()));
    assert_eq!(room.all().len(), 4);
}

#[test]
fn what_cannot_be_done_again() {
    let room = Room::new("cannot");
    room.put("a.txt", "a");
    room.put("b.txt", "b");
    room.folder("to");
    let mut history = History::default();
    let one = |what: &str| Job::Move { what: vec![room.at(what)], into: room.at("to") };
    kept(&mut history, Some(one("a.txt")), false);
    kept(&mut history, Some(one("b.txt")), false);
    // Someone took b away. That is said once, and then a can still go back.
    fs::remove_file(room.file("to/b.txt")).unwrap();
    let job = history.undo();
    assert_eq!(whys(&kept(&mut history, job, false)), [Why::NotHere]);
    assert!(!history.can_redo());
    // Open in another app: it stays, and works as soon as the app lets go.
    let open = fs::OpenOptions::new().read(true).share_mode(0).open(room.file("to/a.txt")).unwrap();
    let job = history.undo();
    assert_eq!(whys(&kept(&mut history, job, false)), [Why::InUse]);
    drop(open);
    // Stopped before it began: nothing happens, and nothing is forgotten.
    let progress = Progress::default();
    progress.stop.store(true, Relaxed);
    let job = history.undo().unwrap();
    let done = run(&job, &rules(false), &progress);
    history.keep(&job, &done);
    assert!(done.stopped && done.steps.is_empty() && done.troubles.is_empty() && done.left.len() == 1);
    let job = history.undo();
    assert_eq!(kept(&mut history, job, false).count, 1);
    assert_eq!(room.text("a.txt"), "a");
    // Something new is done, so there is nothing to do again any more.
    assert!(history.can_redo());
    kept(&mut history, Some(Job::NewFolder { into: room.at(""), name: wide("new") }), false);
    assert!(!history.can_redo() && history.redo().is_none());
}

/// Moves random things around for a while, with taken names, undoing and doing again, and never loses one.
#[test]
fn nothing_is_ever_lost() {
    let room = Room::new("random");
    let mut seed = 4711u64;
    let mut roll = move |most: usize| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) as usize % most
    };
    (0..4).for_each(|i| room.folder(&format!("{i}")));
    for i in 0..60 {
        room.put(&format!("{}/{}.txt", roll(4), roll(12) + i / 30 * 5), &format!("number {i}"));
        if i % 9 == 0 {
            room.put(&format!("{}/box/{}.txt", roll(4), roll(9)), &format!("boxed {i}"));
        }
    }
    let contents = |room: &Room| {
        let mut all: Vec<String> = room.all().into_values().filter(|v| v != "a folder").collect();
        all.sort();
        all
    };
    let before = contents(&room);
    let mut history = History::default();
    for step in 0..300 {
        let far = roll(3) == 0;
        let back = match roll(8) {
            0..3 => history.undo(),
            3..5 => history.redo(),
            _ => None,
        };
        if let Some(job) = back {
            history.keep(&job, &go(&job, far));
        } else {
            let (from, to) = (roll(4), roll(4));
            let mut what: Vec<Path> = fs::read_dir(room.file(&from.to_string())).unwrap().map(|f| f.unwrap().path().as_os_str().encode_wide().collect()).collect();
            what.sort();
            let keep = roll(5) + 1;
            while what.len() > keep {
                what.remove(roll(what.len()));
            }
            let job = Job::Move { what, into: room.at(&to.to_string()) };
            history.keep(&job, &go(&job, far));
        }
        assert_eq!(contents(&room), before, "step {step}");
    }
}

/// How long it takes. Run by hand: cargo test --release -p speed-change -- --ignored --nocapture how_fast
#[test]
#[ignore = "takes a while"]
fn how_fast() {
    let room = Room::new("fast");
    let place = std::env::var("SPEED_TEST_DRIVE").ok();
    (0..3000).for_each(|i| room.put(&format!("many/{}/{i}.txt", i / 100), &"x".repeat(4000)));
    fs::write(room.file("one.bin"), vec![1u8; 500_000_000]).unwrap();
    room.folder("to");
    room.folder("near");
    let time = |what: &str, job: Job, far| {
        let start = std::time::Instant::now();
        let done = well(&job, far);
        println!("{what}: {} ms", start.elapsed().as_millis());
        done.steps
    };
    let one = |w: &str| vec![room.at(w)];
    time("copy 3,000 small files", Job::Copy { what: one("many"), into: room.at("to") }, false);
    time("copy one of 500 MB", Job::Copy { what: one("one.bin"), into: room.at("to") }, false);
    let steps = time("move 3,000 files, same drive", Job::Move { what: one("many"), into: room.at("near") }, false);
    time("undo that", Job::Undo { steps }, false);
    let steps = time("bin 3,000 files", Job::Delete { what: one("many") }, false);
    time("fetch them back", Job::Undo { steps }, false);
    let hundred = (0..100).map(|i| room.at(&format!("many/0/{i}.txt"))).collect::<Vec<_>>();
    let steps = time("bin 100 single files", Job::Delete { what: hundred }, false);
    time("fetch them back", Job::Undo { steps }, false);
    // To a real other drive, in a folder of our own there.
    if let Some(drive) = place {
        let there = PathBuf::from(format!(r"{drive}\speed-change-test-{}", std::process::id()));
        fs::create_dir(&there).unwrap();
        let before = room.all();
        let steps = time("move 3,000 files to another drive", Job::Move { what: vec![room.at("many"), room.at("one.bin")], into: there.as_os_str().encode_wide().collect() }, false);
        assert!(!room.file("many").exists() && there.join("many/7/777.txt").exists());
        time("undo that", Job::Undo { steps }, false);
        assert!(room.all() == before);
        fs::remove_dir(&there).unwrap(); // only works if nothing was left there
    }
}

/// Many files picked one by one, some with the same name, one in use, and big ones among them.
#[test]
fn many_picked_ones_side_by_side() {
    let room = Room::new("side");
    (0..150).for_each(|i| room.put(&format!("a/{i}.txt"), &format!("a{i}")));
    (0..20).for_each(|i| room.put(&format!("b/{i}.TXT"), &format!("b{i}")));
    ["a/big one.bin", "a/big two.bin"].iter().for_each(|n| fs::write(room.file(n), vec![n.len() as u8; 34 << 20]).unwrap());
    room.put("a/folder/inside.txt", "inside");
    let mut what: Vec<Path> = (0..150).map(|i| room.at(&format!("a/{i}.txt"))).collect();
    what.extend((0..20).map(|i| room.at(&format!("b/{i}.TXT"))));
    what.insert(3, room.at("a/big one.bin"));
    what.insert(90, room.at("a/folder"));
    what.push(room.at("a/big two.bin"));
    let before = room.all();
    ["copies", "moved", "held"].iter().for_each(|n| room.folder(n));

    let done = well(&Job::Copy { what: what.clone(), into: room.at("copies") }, false);
    assert_eq!((done.steps.len(), done.numbered), (173, 20));
    // In the order they were picked, whichever was ready first.
    let made: Vec<Path> = done.steps.iter().map(|s| if let Step::Copied { to } = s { to.clone() } else { panic!("{s:?}") }).collect();
    assert_eq!((made[0].clone(), made[3].clone(), made[91].clone()), (room.at("copies/0.txt"), room.at("copies/big one.bin"), room.at("copies/89.txt").clone()));
    assert_eq!((room.text("copies/7.txt"), room.text("copies/7 (2).TXT"), room.text("copies/folder/inside.txt")), ("a7".into(), "b7".into(), "inside".into()));
    let now = room.all();
    assert!(before.iter().all(|(name, text)| now.get(name) == Some(text)));
    assert_eq!(now.keys().filter(|n| n.starts_with("copies\\")).count(), 174);

    // To another drive and back, and one that is in use stays whole.
    let done = well(&Job::Move { what: what.clone(), into: room.at("moved") }, true);
    assert_eq!(done.steps.len(), 173);
    assert!(room.all().keys().filter(|n| n.starts_with("a\\") || n.starts_with("b\\")).count() == 0);
    well(&Job::Undo { steps: done.steps }, true);
    let held = fs::OpenOptions::new().read(true).write(true).share_mode(0).open(room.file("a/5.txt")).unwrap();
    let done = go(&Job::Move { what, into: room.at("held") }, true);
    assert_eq!((done.steps.len(), whys(&done)), (172, vec![Why::InUse]));
    drop(held);
    well(&Job::Undo { steps: done.steps }, true);
    let after = room.all();
    assert!(before.iter().all(|(name, text)| after.get(name) == Some(text)));
    assert!(!after.keys().any(|n| n.starts_with("held\\") || n.starts_with("moved\\")));
}

/// Copying against what Windows has itself. Every way gets its turn three times, one after the other, and the middle one counts.
/// Run by hand: cargo test --release -p speed-change -- --ignored --nocapture against_windows
#[test]
#[ignore = "takes a while"]
fn against_windows() {
    let room = Room::new("against");
    (0..1500).for_each(|i| room.put(&format!("many/{}/{i}.txt", i / 100), &"x".repeat(4000)));
    (0..200).for_each(|i| room.put(&format!("single/{i}.jpg"), &"x".repeat(300_000)));
    fs::create_dir(room.file("big")).unwrap();
    fs::write(room.file("big/one.bin"), (0..400_000_000u32).map(|i| (i >> 7) as u8).collect::<Vec<_>>()).unwrap();
    let singles: Vec<Path> = (0..200).map(|i| room.at(&format!("single/{i}.jpg"))).collect();
    let mut turn = 0;
    for (what, from, picked) in [("1,500 small files in folders", "many", vec![room.at("many")]), ("200 photos picked one by one", "single", singles), ("one of 400 MB", "big/one.bin", vec![room.at("big/one.bin")])] {
        let mut times = [const { Vec::new() }; 3];
        for round in 0..3 {
            // Each one goes first once, because what was just read is quick to read again.
            for way in [0, 1, 2].map(|w| (w + round) % 3) {
                let times = &mut times[way];
                turn += 1;
                let to = format!("to{turn}");
                room.folder(&to);
                let start = std::time::Instant::now();
                match way {
                    0 => drop(well(&Job::Copy { what: picked.clone(), into: room.at(&to) }, false)),
                    1 => {
                        // One after the other, the way the Windows explorer goes.
                        let mut line = vec![(room.file(from), room.file(&to).join("copy"))];
                        while let Some((from, to)) = line.pop() {
                            if from.is_dir() {
                                fs::create_dir(&to).unwrap();
                                line.extend(fs::read_dir(&from).unwrap().map(|f| f.unwrap()).map(|f| (f.path(), to.join(f.file_name()))));
                            } else {
                                fs::copy(&from, &to).unwrap();
                            }
                        }
                    }
                    _ => {
                        let mut robocopy = Command::new("robocopy");
                        match from {
                            "big/one.bin" => robocopy.arg(room.file("big")).arg(room.file(&to)).arg("one.bin"),
                            _ => robocopy.arg(room.file(from)).arg(room.file(&to)).args(["/E", "/MT:8"]),
                        };
                        assert!(robocopy.args(["/NFL", "/NDL", "/NJH", "/NJS", "/NP"]).output().unwrap().status.code().unwrap() < 8);
                    }
                }
                times.push(start.elapsed().as_millis());
                fs::remove_dir_all(room.file(&to)).unwrap();
            }
        }
        times.iter_mut().for_each(|t| t.sort());
        println!("{what}: Speed Files {} ms, one after the other {} ms, robocopy {} ms   {times:?}", times[0][1], times[1][1], times[2][1]);
    }
}

/// All of these on made-up files, and what goes to the bin comes back from it.
#[test]
fn new_file_and_many_names() {
    let room = Room::new("many");
    let (rules, progress) = (Rules::of_this_pc(), Progress::default());
    let made = run(&Job::NewFile { into: room.at(""), name: wide("New file.txt"), with: With::Nothing }, &rules, &progress);
    let again = run(&Job::NewFile { into: room.at(""), name: wide("New file.txt"), with: With::Words(b"copied".into()) }, &rules, &progress);
    assert_eq!((made.steps.len(), again.numbered), (1, 1));
    assert_eq!((room.text("New file.txt"), room.text("New file (2).txt"), room.all().len()), (String::new(), "copied".into(), 2));

    let room = Room::new("names");
    for (name, text) in [("a.jpg", "a"), ("b.JPG", "b"), ("Trip 1.jpg", "one"), ("Trip 2.jpg", "two"), ("notes", "n"), ("other.txt", "o")] {
        room.put(name, text);
    }
    room.folder("Old.Stuff");
    let before = room.all();
    // Trip 1 wants to be Trip 2, and Trip 2 wants to be Trip 1.
    let what = ["Trip 2.jpg", "Trip 1.jpg", "a.jpg", "b.JPG", "notes", "Old.Stuff"].map(|n| room.at(n)).to_vec();
    let done = run(&Job::RenameMany { what, name: wide("Trip") }, &rules, &progress);
    assert!(done.troubles.is_empty(), "{:?}", done.troubles);
    let now = room.all();
    let text = |name: &str| now[name].clone();
    assert_eq!(now.len(), before.len());
    assert_eq!(["Trip 1.jpg", "Trip 2.jpg", "Trip 3.jpg", "Trip 4.JPG", "Trip 5", "Trip 6"].map(text), ["two", "one", "a", "b", "n", "a folder"]);
    let undone = run(&Job::Undo { steps: done.steps }, &rules, &progress);
    assert!(undone.troubles.is_empty());
    assert_eq!(room.all(), before);
    let bad = run(&Job::RenameMany { what: vec![room.at("a.jpg"), wide(r"C:\Windows")], name: wide("x?") }, &rules, &progress);
    assert_eq!((bad.steps.len(), bad.troubles.len()), (0, 2));
}

#[test]
fn a_new_one_for_an_old_one() {
    let room = Room::new("replace");
    let (rules, progress) = (Rules::of_this_pc(), Progress::default());
    room.put("from/plan.txt", "new");
    room.put("to/plan.txt", "old");
    let copied = run(&Job::Copy { what: vec![room.at("from/plan.txt")], into: room.at("to") }, &rules, &progress);
    assert_eq!(copied.taken, [Taken { now: room.at("to/plan (2).txt"), wanted: room.at("to/plan.txt") }]);
    let before = room.all();
    let done = run(&Job::Replace { what: copied.taken }, &rules, &progress);
    assert_eq!((done.steps.len(), done.troubles.len()), (2, 0), "{done:?}");
    assert_eq!((room.text("to/plan.txt"), room.file("to/plan (2).txt").exists()), ("new".into(), false));
    let undone = run(&Job::Undo { steps: done.steps }, &rules, &progress);
    assert!(undone.troubles.is_empty(), "{undone:?}");
    assert_eq!(room.all(), before);
    // Done again, the new one has the name again, and undone it is as before.
    let again = run(&Job::Redo { steps: undone.steps }, &rules, &progress);
    assert_eq!((room.text("to/plan.txt"), room.file("to/plan (2).txt").exists()), ("new".into(), false), "{again:?}");
    let undone = run(&Job::Undo { steps: again.steps }, &rules, &progress);
    assert!(undone.troubles.is_empty(), "{undone:?}");
    assert_eq!(room.all(), before);
    // While somebody holds the new one, nothing happens to the old one that stays that way.
    let held = fs::File::options().read(true).share_mode(1).open(room.file("to/plan (2).txt")).unwrap();
    let not = run(&Job::Replace { what: vec![Taken { now: room.at("to/plan (2).txt"), wanted: room.at("to/plan.txt") }] }, &rules, &progress);
    assert_eq!((not.steps.len(), not.troubles.len()), (0, 1));
    drop(held);
    assert_eq!(room.all(), before);
    // A copy in its own folder is meant to have a number.
    let twin = run(&Job::Copy { what: vec![room.at("from/plan.txt")], into: room.at("from") }, &rules, &progress);
    assert_eq!((twin.numbered, twin.taken.len()), (1, 0));
}

#[test]
fn into_a_zip_and_out() {
    let room = Room::new("zip");
    let (rules, progress) = (Rules::of_this_pc(), Progress::default());
    let long: String = (0..400_000u64).map(|i| char::from(b'a' + (i * i / 7 % 26) as u8)).collect();
    room.put("stuff/Plan für Zoë.txt", "a plan\r\n");
    room.put("stuff/empty.txt", "");
    room.put("stuff/deep/down/long.txt", &long.repeat(9));
    room.folder("stuff/nothing here");
    for i in 0..40 {
        room.put(&format!("stuff/many/{i}.txt"), &format!("{i} ").repeat(i * 50));
    }
    let before = room.all();
    let packed = run(&Job::Pack { what: vec![room.at("stuff")], into: room.at(""), name: wide("stuff.zip") }, &rules, &progress);
    assert_eq!((packed.steps.len(), packed.troubles.len()), (1, 0), "{packed:?}");
    room.folder("out");
    let zip = room.at("stuff.zip");
    let out = run(&Job::Unpack { zip: zip.clone(), what: Vec::new(), into: room.at("out") }, &rules, &progress);
    assert_eq!((out.steps.len(), out.troubles.len()), (1, 0), "{out:?}");
    let now = room.all();
    for (name, what) in &before {
        assert_eq!(Some(what), now.get(&format!(r"out\{name}")), "{name}");
    }
    let time = |way: &str| fs::metadata(room.file(way)).unwrap().last_write_time() / 10_000_000;
    assert_eq!(time("stuff/many/7.txt"), time("out/stuff/many/7.txt"));
    // Windows' own unpacker reads ours, and we read its zips.
    room.folder("theirs");
    let tar = |args: &[&str]| assert!(Command::new(r"C:\Windows\System32\tar.exe").current_dir(&room.0).args(args).status().unwrap().success());
    tar(&["-xf", "stuff.zip", "-C", "theirs"]);
    tar(&["-a", "-cf", "their.zip", "stuff/many", "stuff/deep"]);
    room.folder("back");
    let back = run(&Job::Unpack { zip: room.at("their.zip"), what: Vec::new(), into: room.at("back") }, &rules, &progress);
    assert_eq!((back.steps.len(), back.troubles.len()), (1, 0), "{back:?}");
    let now = room.all();
    for (name, what) in &before {
        assert_eq!(Some(what), now.get(&format!(r"theirs\{name}")), "{name}");
        if name.starts_with(r"stuff\many") || name.starts_with(r"stuff\deep") {
            assert_eq!(Some(what), now.get(&format!(r"back\{name}")), "{name}");
        }
    }
    // One thing out of it, twice.
    for wanted in ["out/long.txt", "out/long (2).txt"] {
        let one = run(&Job::Unpack { zip: zip.clone(), what: vec![wide(r"stuff\deep\down\long.txt")], into: room.at("out") }, &rules, &progress);
        assert_eq!(one.steps, [Step::Copied { to: room.at(wanted) }]);
    }
    // A damaged one leaves nothing half done.
    let mut bytes = fs::read(room.file("stuff.zip")).unwrap();
    let middle = bytes.len() / 2;
    bytes[middle] ^= 0x55;
    fs::write(room.file("bad.zip"), bytes).unwrap();
    room.folder("bad");
    let bad = run(&Job::Unpack { zip: room.at("bad.zip"), what: Vec::new(), into: room.at("bad") }, &rules, &progress);
    assert_eq!((bad.steps.len(), bad.troubles[0].why), (0, Why::Damaged));
    assert_eq!(fs::read_dir(room.file("bad")).unwrap().count(), 0);
    room.put("no.zip", "just text");
    let no = run(&Job::Unpack { zip: room.at("no.zip"), what: Vec::new(), into: room.at("bad") }, &rules, &progress);
    assert_eq!(no.troubles[0].why, Why::Damaged);
}

/// One folder becomes like another, in one job that can be undone, and nothing is lost on the way.
#[test]
fn one_folder_like_another() {
    let room = Room::new("same");
    let (rules, progress) = (Rules::of_this_pc(), Progress::default());
    room.put("one/new.txt", "only here");
    room.put("one/trip/a.txt", "a");
    room.put("one/deep/plan.txt", "the newer plan");
    room.put("one/deep/kind", "a file");
    room.put("one/late.txt", "one");
    room.put("two/deep/plan.txt", "old plan");
    room.put("two/deep/kind/inside.txt", "a folder");
    room.put("two/extra.txt", "extra");
    room.put("two/more/b.txt", "b");
    let had = |way: &str| {
        let m = fs::metadata(room.file(way)).unwrap();
        if m.is_dir() { Had::Folder(fs::read_dir(room.file(way)).unwrap().map(|e| e.unwrap().metadata().unwrap().len()).sum()) } else { Had::File(m.len(), m.last_write_time()) }
    };
    let pair = |way: &str, had: Had| Pair { from: room.at(&format!("one/{way}")), to: room.at(&format!("two/{way}")), size: 5, had };
    let take = vec![pair("new.txt", Had::Nothing), pair("trip", Had::Nothing), pair("deep/plan.txt", had("two/deep/plan.txt")), pair("deep/kind", had("two/deep/kind"))];
    let away = vec![(room.at("two/extra.txt"), had("two/extra.txt")), (room.at("two/more"), had("two/more"))];
    let before = room.all();
    let side = |all: &std::collections::BTreeMap<String, String>, side: &str| all.iter().filter_map(|(n, t)| Some((n.strip_prefix(side)?.to_string(), t.clone()))).collect::<Vec<_>>();
    let job = Job::Match { take: take.clone(), away: away.clone(), for_good: Vec::new() };
    let done = run(&job, &rules, &progress);
    assert!(done.troubles.is_empty() && !done.stopped, "{done:?}");
    fs::remove_file(room.file("one/late.txt")).unwrap(); // it was not asked for
    let now = room.all();
    assert_eq!(side(&now, r"one\"), side(&now, r"two\"));
    room.put("one/late.txt", "one");
    let undone = run(&Job::Undo { steps: done.steps }, &rules, &Progress::default());
    assert!(undone.troubles.is_empty(), "{undone:?}");
    assert_eq!(room.all(), before);
    let again = run(&Job::Redo { steps: undone.steps }, &rules, &Progress::default());
    assert!(again.troubles.is_empty(), "{again:?}");
    assert_eq!((room.text("two/deep/plan.txt"), room.file("two/extra.txt").exists()), ("the newer plan".into(), false));
    let back = run(&Job::Undo { steps: again.steps }, &rules, &Progress::default());
    assert!(back.troubles.is_empty(), "{back:?}");
    assert_eq!(room.all(), before);
    // What has changed since somebody decided stays, and then nothing goes away either.
    room.put("two/deep/plan.txt", "changed just now");
    room.put("two/new.txt", "came just now");
    let before = room.all();
    let not = run(&Job::Match { take: vec![take[0].clone(), take[2].clone()], away: away.clone(), for_good: Vec::new() }, &rules, &Progress::default());
    assert_eq!((not.steps.len(), not.troubles.iter().map(|t| t.why).collect::<Vec<_>>()), (0, vec![Why::Changed; 2]));
    assert_eq!(room.all(), before);
    // While somebody holds the old one, it stays and no copy is left next to it.
    let held = fs::File::options().read(true).share_mode(1).open(room.file("two/deep/plan.txt")).unwrap();
    let there = vec![room.at("two")];
    for for_good in [Vec::new(), there.clone()] {
        let not = run(&Job::Match { take: vec![pair("deep/plan.txt", had("two/deep/plan.txt"))], away: away.clone(), for_good }, &rules, &Progress::default());
        assert_eq!((not.steps.len(), not.troubles.len()), (0, 1), "{not:?}");
        assert_eq!(room.all(), before);
    }
    drop(held);
    // Where there is no recycle bin.
    let plan = pair("deep/plan.txt", had("two/deep/plan.txt"));
    let mut other = away.clone();
    other[1].1 = Had::Folder(500);
    let not = run(&Job::Match { take: Vec::new(), away: vec![other.remove(1)], for_good: there.clone() }, &rules, &Progress::default());
    assert!(not.troubles[0].why == Why::Changed && room.file("two/more/b.txt").exists());
    room.put("one/deep/fresh.txt", "fresh");
    let fresh = pair("deep/fresh.txt", Had::Nothing);
    let gone = run(&Job::Match { take: vec![plan, fresh], away, for_good: there }, &rules, &Progress::default());
    assert!(gone.troubles.is_empty() && gone.count == 2, "{gone:?}");
    // Undoing takes the copy away again, but never what stands where the old one was: that name would be left with nothing.
    assert_eq!((&gone.replaced, &gone.steps), (&vec![room.at("two/deep/plan.txt")], &vec![Step::Copied { to: room.at("two/deep/fresh.txt") }]));
    let undone = run(&Job::Undo { steps: gone.steps }, &rules, &Progress::default());
    assert!(undone.troubles.is_empty() && !room.file("two/deep/fresh.txt").exists(), "{undone:?}");
    assert_eq!((room.text("two/deep/plan.txt"), room.file("two/extra.txt").exists(), room.file("two/more").exists()), ("the newer plan".into(), false, false));
    assert_eq!(fs::read_dir(room.file("two/deep")).unwrap().count(), 2);
}

/// 7z files and a tar that 7-Zip made, and rar files put together by hand, with nothing squeezed in them.
#[test]
fn out_of_the_others() {
    let room = Room::new("others");
    let (rules, progress) = (Rules::of_this_pc(), Progress::default());
    let samples: [(&str, &[u8]); 5] = [("solid.7z", include_bytes!("samples/solid.7z")), ("loose.7z", include_bytes!("samples/loose.7z")), ("plain.tar.gz", include_bytes!("samples/plain.tar.gz")), ("old.rar", include_bytes!("samples/old.rar")), ("new.rar", include_bytes!("samples/new.rar"))];
    let numbers = (0..300).map(|n| n.to_string()).collect::<Vec<_>>().join(" ");
    let right = [("stuff/Plan für Zoë.txt", "a plan\r\n".to_string()), ("stuff/empty.txt", String::new()), ("stuff/deep/down/long.txt", "speed is a feature. ".repeat(5000)), ("stuff/numbers.txt", numbers)];
    for (name, bytes) in samples {
        fs::write(room.file(name), bytes).unwrap();
        let out = format!("out of {name}");
        room.folder(&out);
        let done = run(&Job::Unpack { zip: room.at(name), what: Vec::new(), into: room.at(&out) }, &rules, &progress);
        assert_eq!((done.steps.len(), done.troubles.len()), (1, 0), "{name} {done:?}");
        for (file, what) in &right {
            assert_eq!(room.text(&format!("{out}/{file}")), *what, "{name} {file}");
        }
        assert!(room.file(&format!("{out}/stuff/nothing here")).is_dir(), "{name}");
        // Nothing got out through a name that leads up.
        assert_eq!(fs::read_dir(room.file(&out)).unwrap().count(), 1, "{name}");
        // Several things in one go, from different folders and in the wrong order.
        room.folder(&format!("{out}/some"));
        let what = vec![wide(r"stuff\numbers.txt"), wide(r"stuff\deep"), wide(r"stuff\gone.txt"), wide(r"stuff\empty.txt")];
        let some = run(&Job::Unpack { zip: room.at(name), what, into: room.at(&format!("{out}/some")) }, &rules, &progress);
        assert_eq!((some.steps.len(), some.troubles.len(), some.troubles[0].why), (3, 1, Why::NotHere), "{name} {some:?}");
        assert_eq!((room.text(&format!("{out}/some/deep/down/long.txt")).len(), room.text(&format!("{out}/some/numbers.txt")).len()), (100_000, right[3].1.len()), "{name}");
        // Damaged or cut off anywhere: it says so or it is right, and nothing half done stays.
        room.folder("bad");
        for n in 0..60 {
            let mut bad = bytes.to_vec();
            if n % 2 == 0 { bad.truncate(bytes.len() * n / 60) } else { bad[bytes.len() * n / 60] ^= 0x41 }
            fs::write(room.file("bad.7z"), bad).unwrap();
            let done = run(&Job::Unpack { zip: room.at("bad.7z"), what: Vec::new(), into: room.at("bad") }, &rules, &progress);
            assert_eq!(fs::read_dir(room.file("bad")).unwrap().count(), done.steps.len(), "{name} {n} {done:?}");
            for step in done.steps {
                if let Step::Copied { to } = step {
                    let at = std::path::PathBuf::from(String::from_utf16_lossy(&to));
                    if at.is_dir() { fs::remove_dir_all(at).unwrap() } else { fs::remove_file(at).unwrap() }
                }
            }
        }
    }
    for (name, bytes, why) in [("locked.7z", &include_bytes!("samples/locked.7z")[..], Why::Locked), ("unknown.7z", &include_bytes!("samples/unknown.7z")[..], Why::OtherZip)] {
        fs::write(room.file(name), bytes).unwrap();
        let no = run(&Job::Unpack { zip: room.at(name), what: Vec::new(), into: room.at("bad") }, &rules, &progress);
        assert_eq!((no.steps.len(), no.troubles[0].why), (0, why), "{name}");
    }
    assert_eq!(fs::read_dir(room.file("bad")).unwrap().count(), 0);
}

/// No phone here, so a made-up folder stands in for one. The way through the shell is the same.
#[test]
fn through_the_shell() {
    let room = Room::new("shell");
    let (rules, progress) = (Rules::of_this_pc(), Progress::default());
    room.put("phone/a.jpg", "new");
    room.put("phone/Camera/b.jpg", "b");
    room.put("here/a.jpg", "old");
    let got = run(&Job::Fetch { what: vec![(room.at("phone/a.jpg"), wide("a.jpg")), (room.at("phone/Camera"), wide("Camera")), (room.at("phone/gone"), wide("gone"))], into: room.at("here") }, &rules, &progress);
    assert_eq!((got.steps.len(), got.troubles.len(), got.taken.len()), (2, 1, 1), "{got:?}");
    assert_eq!([room.text("here/a.jpg"), room.text("here/a (2).jpg"), room.text("here/Camera/b.jpg")], ["old", "new", "b"]);
    assert_eq!(fs::read_dir(room.file("here")).unwrap().count(), 3);
    let sent = run(&Job::Send { what: vec![room.at("here/a.jpg")], into: room.at("phone") }, &rules, &progress);
    assert_eq!((sent.count, sent.troubles.len()), (1, 0));
    // Not even here is an old one lost.
    let all: Vec<String> = room.all().into_iter().filter(|(n, _)| n.starts_with(r"phone\a")).map(|(_, t)| t).collect();
    assert_eq!((all.len(), all.contains(&"new".into()), all.contains(&"old".into())), (2, true, true));
}

/// Whoever waits hears how many files there are, and whoever is told that a folder did not work hears which file it was.
#[test]
fn a_job_says_how_far_it_is_and_what_was_in_the_way() {
    let room = Room::new("far");
    (0..30).for_each(|i| room.put(&format!("from/box/{i}.txt"), &format!("number {i}")));
    room.put("from/free.txt", "free");
    let (what, into) = (vec![room.at("from/box"), room.at("from/free.txt")], room.at("to"));
    room.folder("to");
    let progress = Progress::default();
    let done = run(&Job::Copy { what: what.clone(), into: into.clone() }, &rules(false), &progress);
    assert_eq!((done.troubles.len(), progress.files.load(Relaxed), progress.all.load(Relaxed)), (0, 31, 31));
    assert!(progress.found.load(Relaxed) >= 30 && !progress.now.lock().unwrap().is_empty());

    let open = fs::OpenOptions::new().read(true).share_mode(0).open(room.file("from/box/7.txt")).unwrap();
    let progress = Progress::default();
    let done = run(&Job::Copy { what, into: room.at("to") }, &rules(false), &progress);
    assert_eq!(whys(&done), [Why::InUse]);
    assert_eq!(*progress.stuck.lock().unwrap(), [(room.at("from/box"), room.at("from/box/7.txt"))]);
    drop(open);

    let progress = Progress::default();
    let done = run(&Job::DeleteForGood { what: vec![room.at("to")] }, &rules(false), &progress);
    assert_eq!((done.count, progress.files.load(Relaxed), progress.all.load(Relaxed)), (1, 34, 34));
    assert!(!room.file("to").exists() && room.file("from/box/7.txt").exists());

    let progress = Progress::default();
    let done = run(&Job::Pack { what: vec![room.at("from")], into: room.at(""), name: "all.zip".encode_utf16().collect() }, &rules(false), &progress);
    assert_eq!((done.troubles.len(), progress.files.load(Relaxed), progress.all.load(Relaxed)), (0, 31, 31));
    let progress = Progress::default();
    let done = run(&Job::Unpack { zip: room.at("all.zip"), what: Vec::new(), into: room.at("") }, &rules(false), &progress);
    assert_eq!((done.troubles.len(), progress.files.load(Relaxed), progress.all.load(Relaxed)), (0, 31, 31), "{:?}", done.troubles);
}

/// A file that is in the safety net is still there after it was deleted for good, and can come back with its folder.
#[test]
fn out_of_the_safety_net() {
    use speed_base::windows::number_of;
    use speed_change::net;
    let room = Room::new("net");
    let own = room.at("own");
    room.folder("own");
    room.put("work/deep/plan.txt", "the plan");
    room.put("work/locked.txt", "read only");
    let (plan, locked) = (room.at("work/deep/plan.txt"), room.at("work/locked.txt"));
    let plan_link = net::hold(&plan, number_of(&plan), &own).unwrap();
    assert!(net::is_held(&plan_link) && net::names(&plan_link) == Some(2));
    // Holding it once more changes nothing, and a wrong number holds nothing.
    assert_eq!(net::hold(&plan, number_of(&plan), &own).unwrap(), plan_link);
    assert!(net::hold(&plan, 77, &own).is_err());
    assert_eq!(net::all(&plan, &own), [plan_link.clone()]);
    // While the file is still there it cannot be put back a second time.
    let job = Job::PutBack { what: vec![(plan.clone(), plan_link.clone())] };
    assert_eq!(whys(&go(&job, false)), [Why::NotHere]);

    // It is written to at its old place, and then deleted for good with all around it.
    fs::write(room.file("work/deep/plan.txt"), "a better plan").unwrap();
    fs::remove_dir_all(room.file("work/deep")).unwrap();
    assert_eq!(net::names(&plan_link), Some(1));
    let done = well(&job, false);
    assert_eq!(room.text("work/deep/plan.txt"), "a better plan");
    assert!(net::names(&plan_link).is_none() && done.numbered == 0);

    // Letting go never touches the file itself, not even its marks.
    let mut marks = fs::metadata(room.file("work/locked.txt")).unwrap().permissions();
    marks.set_readonly(true);
    fs::set_permissions(room.file("work/locked.txt"), marks).unwrap();
    let link = net::hold(&locked, number_of(&locked), &own).unwrap();
    assert!(net::let_go(&link));
    assert_eq!(room.text("work/locked.txt"), "read only");
    assert!(fs::metadata(room.file("work/locked.txt")).unwrap().permissions().readonly());
    let mut marks = fs::metadata(room.file("work/locked.txt")).unwrap().permissions();
    #[allow(clippy::permissions_set_readonly_false)]
    marks.set_readonly(false);
    fs::set_permissions(room.file("work/locked.txt"), marks).unwrap();
    assert!(!net::let_go(&locked) && room.file("work/locked.txt").exists());
    net::tidy(&plan, &own);
    assert_eq!(fs::read_dir(room.file("own")).unwrap().count(), 0);
}

#[test]
fn a_folder_is_sorted_and_put_back() {
    let room = Room::new("sort");
    for (name, text) in [("a.mp4", "film"), ("b.mp4", "other film"), ("c.pdf", "page"), ("open.mp4", "being written"), ("Videos/a.mp4", "an older one"), ("stays.txt", "x")] {
        room.put(name, text);
    }
    let before = room.all();
    let mut history = History::default();
    let sort = |by_itself: bool| Job::Sort { into: room.at(""), what: vec![(wide("Videos"), vec![room.at("a.mp4"), room.at("b.mp4"), room.at("open.mp4"), room.at("gone.mp4")]), (wide("Documents"), vec![room.at("c.pdf")]), (wide("Music"), vec![room.at("gone.mp3")])], by_itself };
    let open = fs::File::open(room.file("open.mp4")).unwrap();
    // By itself: what is open waits, what is gone is no trouble, and no folder is made for nothing.
    let job = sort(true);
    let done = go(&job, false);
    assert!(done.troubles.is_empty() && !done.stopped, "{done:?}");
    history.keep(&job, &done);
    let after = room.all();
    assert_eq!(after.keys().map(String::as_str).collect::<Vec<_>>(), ["Documents", r"Documents\c.pdf", "Videos", r"Videos\a (2).mp4", r"Videos\a.mp4", r"Videos\b.mp4", "open.mp4", "stays.txt"]);
    assert_eq!((room.text("Videos/a.mp4"), room.text("Videos/a (2).mp4")), ("an older one".into(), "film".into()));
    let undo = history.undo();
    kept(&mut history, undo, false);
    assert_eq!(room.all(), before);
    let redo = history.redo();
    kept(&mut history, redo, false);
    assert_eq!(room.all(), after);
    drop(open);
    // Asked for: then it says what was not there.
    assert_eq!(whys(&go(&sort(false), false)).len(), 5);
    assert!(room.file("Videos/open.mp4").exists() && !room.file("Music").exists());
}

#[test]
fn made_files_get_free_names_and_keep_the_date() {
    let room = Room::new("make");
    ["1.heic", "2.heic", "bad.heic", "1.jpg"].iter().for_each(|n| room.put(n, n));
    let before = room.all();
    let new = |name: &str| New { from: room.at(&format!("{name}.heic")), into: room.at(""), name: wide(&format!("{name}.jpg")), dated: true };
    let by = Maker::Bytes(std::sync::Arc::new(|n, _| [Ok(b"one".to_vec()), Ok(b"two".to_vec()), Err(Why::CannotRead)][n].clone()));
    let job = Job::Make { what: vec![new("1"), new("2"), new("bad")], folder: None, by: by.clone() };
    let mut history = History::default();
    let done = go(&job, false);
    history.keep(&job, &done);
    assert_eq!((whys(&done), done.numbered), (vec![Why::CannotRead], 1));
    assert_eq!(done.steps, [Step::Copied { to: room.at("1 (2).jpg") }, Step::Copied { to: room.at("2.jpg") }]);
    assert_eq!((room.text("1.jpg"), room.text("1 (2).jpg"), room.text("2.jpg")), ("1.jpg".into(), "one".into(), "two".into()));
    let date = |n: &str| fs::metadata(room.file(n)).unwrap().last_write_time();
    assert_eq!(date("2.jpg"), date("2.heic"));
    let undo = history.undo();
    kept(&mut history, undo, false);
    assert_eq!(room.all(), before);
    // In a folder of their own, which is not left behind if nothing came of it.
    let folder = Some((room.at(""), wide("Pages")));
    let done = go(&Job::Make { what: vec![new("1"), new("2")], folder: folder.clone(), by }, false);
    assert_eq!((done.steps.len(), room.text("Pages/1.jpg"), room.text("Pages/2.jpg")), (3, "one".into(), "two".into()));
    let none = Maker::Bytes(std::sync::Arc::new(|_, _| Err(Why::CannotRead)));
    assert_eq!(go(&Job::Make { what: vec![new("1")], folder: Some((room.at(""), wide("Nothing"))), by: none }, false).steps, []);
    assert!(!room.file("Nothing").exists());
}

#[test]
fn what_writes_its_file_itself_leaves_nothing_half_done() {
    let room = Room::new("writes");
    ["a.mov", "b.mov", "c.mov", "a.mp4"].iter().for_each(|n| room.put(n, n));
    let before = room.all();
    let new = |n: &str| New { from: room.at(&format!("{n}.mov")), into: room.at(""), name: wide(&format!("{n}.mp4")), dated: true };
    let what = vec![new("a"), new("b"), new("c")];
    let at = |half: &Path| std::path::PathBuf::from(String::from_utf16(half).unwrap());
    // One writes its file, one gives its bytes back, and one fails when half of it is there.
    let by = Maker::File(std::sync::Arc::new(move |n, half: &Path, _: &Progress| match n {
        1 => Ok(Some(b"bytes".to_vec())),
        n => {
            fs::write(at(half), "half").unwrap();
            if n == 0 { Ok(None) } else { Err(Why::NoRoom(0, 0)) }
        }
    }));
    let job = Job::Make { what: what.clone(), folder: None, by };
    let mut history = History::default();
    let done = go(&job, false);
    history.keep(&job, &done);
    assert_eq!(whys(&done), [Why::NoRoom(0, 0)]);
    assert_eq!((room.text("a.mp4"), room.text("a (2).mp4"), room.text("b.mp4")), ("a.mp4".into(), "half".into(), "bytes".into()));
    assert_eq!(room.all().len(), before.len() + 2);
    let date = |n: &str| fs::metadata(room.file(n)).unwrap().last_write_time();
    assert_eq!(date("a (2).mp4"), date("a.mov"));
    let undo = history.undo();
    kept(&mut history, undo, false);
    assert_eq!(room.all(), before);
    // Stopped in the middle of the first one.
    let progress = Progress::default();
    let by = Maker::File(std::sync::Arc::new(move |_, half: &Path, progress: &Progress| {
        fs::write(at(half), "half").unwrap();
        progress.stop.store(true, std::sync::atomic::Ordering::Relaxed);
        if progress.goes_on() { Ok(None) } else { Err(Why::Stopped) }
    }));
    let done = run(&Job::Make { what, folder: Some((room.at(""), wide("Small"))), by }, &Rules::of_this_pc(), &progress);
    assert!(done.stopped && room.all() == before, "{done:?}");
}

#[test]
fn only_what_is_new_is_brought() {
    let room = Room::new("bring");
    for (name, text) in [("stick/new.txt", "new"), ("stick/Trip/1.jpg", "one"), ("stick/Trip/2.jpg", "two"), ("stick/both.txt", "newer"), ("stick/old.txt", "older"), ("stick/same.txt", "same"), ("stick/System Volume Information/x", "windows"), ("pc/both.txt", "was"), ("pc/old.txt", "the newer one"), ("pc/same.txt", "same"), ("pc/mine.txt", "mine")] {
        room.put(name, text);
    }
    let date = |name: &str, seconds: u64| fs::File::options().write(true).open(room.file(name)).unwrap().set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000 + seconds)).unwrap();
    for (name, at) in [("stick/both.txt", 100), ("pc/both.txt", 0), ("stick/old.txt", 0), ("pc/old.txt", 100), ("stick/same.txt", 1), ("pc/same.txt", 3600)] {
        date(name, at);
    }
    let news = whats_new(&room.at("stick"), &room.at("pc"), &Progress::default()).unwrap();
    assert_eq!((news.new, news.changed, news.left, news.shut, news.size), (3, 1, 1, 0, 14));
    let before = room.all();
    let mut history = History::default();
    let bring = |into: &str| Job::Bring { from: room.at("stick"), into: room.at(into) };
    let done = go(&bring("pc"), false);
    assert!(done.troubles.is_empty(), "{done:?}");
    history.keep(&bring("pc"), &done);
    assert_eq!(["both.txt", "old.txt", "same.txt", "mine.txt", "new.txt", "Trip/2.jpg"].map(|n| room.text(&format!("pc/{n}"))), ["newer", "the newer one", "same", "mine", "new", "two"]);
    assert!(!room.file("pc/System Volume Information").exists());
    // The second time there is nothing left to do.
    assert_eq!(go(&bring("pc"), false), Done::default());
    let undo = history.undo();
    kept(&mut history, undo, false);
    assert_eq!(room.all(), before);
    // A folder that is not there yet is made, and goes again when it is undone.
    let done = go(&bring("fresh"), false);
    history.keep(&bring("fresh"), &done);
    assert_eq!(room.text("fresh/Trip/1.jpg"), "one");
    let undo = history.undo();
    kept(&mut history, undo, false);
    assert_eq!(room.all(), before);
    assert_eq!(whys(&go(&Job::Bring { from: room.at("nowhere"), into: room.at("pc") }, false)), [Why::NotHere]);
}

#[test]
fn an_automation_moves_copies_and_bins() {
    let room = Room::new("flow");
    for (name, text) in [("in/a.jpg", "a"), ("in/deep/b.jpg", "b"), ("in/open.jpg", "open"), ("in/Trip/1.jpg", "one"), ("out/a.jpg", "another a"), ("in/old.txt", "old"), ("in/new.txt", "newer"), ("copy/new.txt", "was")] {
        room.put(name, text);
    }
    fs::File::options().write(true).open(room.file("copy/new.txt")).unwrap().set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000)).unwrap();
    let before = room.all();
    let flow = |way, all: &[(&str, &str)]| Job::Flow { way, what: all.iter().map(|a| (room.at(a.0), if a.1.is_empty() { Vec::new() } else { room.at(a.1) })).collect(), who: 7, by_itself: true };
    let mut history = History::default();
    // What is open waits, a taken name gets a number, a folder that is not there is made, and a folder goes whole.
    let held = fs::File::open(room.file("in/open.jpg")).unwrap();
    let job = flow(Flow::Move, &[("in/a.jpg", "out/a.jpg"), ("in/deep/b.jpg", "out/new/er/b.jpg"), ("in/open.jpg", "out/open.jpg"), ("in/Trip", "out/Trip"), ("in/gone.jpg", "out/gone.jpg")]);
    let done = go(&job, false);
    assert_eq!(whys(&done), [Why::InUse, Why::NotHere]);
    assert_eq!(["out/a.jpg", "out/a (2).jpg", "out/new/er/b.jpg", "out/Trip/1.jpg", "in/open.jpg"].map(|n| room.text(n)), ["another a", "a", "b", "one", "open"]);
    history.keep(&job, &done);
    let undo = history.undo();
    kept(&mut history, undo, false);
    assert_eq!(room.all(), before);
    // Reading does not stand in the way of a copy. Only a newer one takes the place of an old one.
    let job = flow(Flow::Copy, &[("in/open.jpg", "copy/open.jpg"), ("in/deep/b.jpg", "copy/deep/b.jpg"), ("in/new.txt", "copy/new.txt")]);
    let done = well(&job, false);
    assert_eq!(["copy/open.jpg", "copy/deep/b.jpg", "copy/new.txt", "in/new.txt"].map(|n| room.text(n)), ["open", "b", "newer", "newer"]);
    assert_eq!(done.steps.iter().filter(|s| matches!(s, Step::Binned { .. })).count(), 1);
    assert_eq!(go(&job, false), Done::default());
    room.put("copy/new.txt", "changed there");
    assert_eq!(go(&job, false), Done::default());
    drop(held);
    // A folder that is made for nothing goes again, and nothing goes where something else has the name.
    let done = go(&flow(Flow::Move, &[("in/gone.jpg", "out/x/y/gone.jpg")]), false);
    assert!(done.steps.is_empty() && !room.file("out/x").exists());
    assert_eq!(whys(&go(&flow(Flow::Move, &[("in/a.jpg", "in/new.txt/a.jpg")]), false)), [Why::Taken]);
    let job = flow(Flow::Bin, &[("in/old.txt", "")]);
    let done = well(&job, false);
    assert!(!room.file("in/old.txt").exists() && matches!(done.steps[..], [Step::Binned { .. }]));
    history.keep(&job, &done);
    let undo = history.undo();
    kept(&mut history, undo, false);
    assert_eq!(room.text("in/old.txt"), "old");
}

/// The free app that others will open our locked files with. Without it on this PC, that part is not tested.
fn seven_zip(room: &Room, how: &[&str]) -> Option<(bool, String)> {
    let app = PathBuf::from(r"C:\Program Files\7-Zip\7z.exe");
    let out = Command::new(app).current_dir(&room.0).args(how).output().ok()?;
    Some((out.status.success(), String::from_utf8_lossy(&out.stdout).into_owned()))
}

fn stuff(room: &Room) -> BTreeMap<String, String> {
    room.put("from/Plan für Zoë.txt", "a plan");
    room.put("from/empty.txt", "");
    room.folder("from/nothing here");
    room.put("from/deep/down/long.txt", &"speed is a feature. ".repeat(200_000));
    // Nothing gets smaller here, as in a film, and it is longer than a piece.
    let mut n = 7u64;
    let noise: Vec<u8> = (0..3_000_001).map(|_| { n = n.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1); (n >> 40) as u8 }).collect();
    fs::write(room.file("from/film.mp4"), noise).unwrap();
    (0..40).for_each(|i| room.put(&format!("from/many/{i}.txt"), &format!("number {i}")));
    room.all().into_iter().filter(|(name, _)| name.starts_with("from\\")).map(|(name, what)| (name[5..].to_string(), what)).collect()
}

fn under(room: &Room, top: &str) -> BTreeMap<String, String> {
    let top = format!("{top}\\");
    room.all().into_iter().filter_map(|(name, what)| Some((name.strip_prefix(&top)?.to_string(), what))).collect()
}

#[test]
fn locked_with_a_password() {
    use speed_base::lock::{self, Password};
    use speed_base::packs::Pack;
    use speed_base::zip::Trouble;
    let room = Room::new("lock");
    let right = stuff(&room);
    let word = Password::new(&wide("Straße 7 ü"));
    let job = |old: Old, name: &str| Job::Lock { what: vec![room.at("from")], into: room.at(""), name: wide(name), password: word.clone(), old };
    let begun = std::time::Instant::now();
    let done = well(&job(Old::Stay, "safe.7z"), false);
    println!("locked and read back in {:?}", begun.elapsed());
    assert_eq!((done.steps.len(), under(&room, "from")), (1, right.clone()));
    // Nobody sees a name in it, and nobody opens it without the right password.
    let bytes = fs::read(room.file("safe.7z")).unwrap();
    for name in ["film", "Plan"] {
        let name: Vec<u8> = wide(name).iter().flat_map(|c| c.to_le_bytes()).collect();
        assert!(!bytes.windows(name.len()).any(|w| w == name));
    }
    let at = room.file("safe.7z");
    assert_eq!(Pack::open(&at).err(), Some(Trouble::Locked));
    assert_eq!(Pack::check(&at, &Password::new(&wide("Strasse 7"))), Err(Trouble::Wrong));
    assert_eq!(Pack::check(&at, &word), Ok(()));
    room.folder("out");
    let open = Job::Unpack { zip: room.at("safe.7z"), what: Vec::new(), into: room.at("out") };
    assert_eq!(whys(&go(&open, false)), [Why::Locked]);
    lock::remember(&at, word.clone());
    well(&open, false);
    assert_eq!(under(&room, r"out\from"), right);
    assert!(lock::forget(&at) && !lock::forget(&at));
    assert_eq!(whys(&go(&open, false)), [Why::Locked]);
    // 7-Zip opens it too, and we open what it locks, in each of its ways.
    if let Some((good, said)) = seven_zip(&room, &["x", "-pStraße 7 ü", "-osevened", "safe.7z"]) {
        assert!(good, "{said}");
        assert_eq!(under(&room, r"sevened\from"), right);
        for (n, how) in [&["-t7z", "-mhe=on"][..], &["-t7z"], &["-t7z", "-ms=off", "-mx=0"], &["-tzip", "-mem=AES256"], &["-tzip", "-mem=AES128", "-mx=0"], &["-tzip", "-mem=ZipCrypto"]].iter().enumerate() {
            let name = format!("theirs {n}.{}", &how[0][2..]);
            // 7-Zip only takes plain letters for a zip.
            let word = if n < 3 { word.clone() } else { Password::new(&wide("open 7")) };
            assert!(seven_zip(&room, &[&["a", if n < 3 { "-pStraße 7 ü" } else { "-popen 7" }][..], how, &[&name, "from"]].concat()).unwrap().0);
            let at = room.file(&name);
            assert_eq!((Pack::check(&at, &Password::new(&wide("no"))), Pack::check(&at, &word)), (Err(Trouble::Wrong), Ok(())), "{how:?}");
            let out = format!("out {n}");
            room.folder(&out);
            let open = Job::Unpack { zip: room.at(&name), what: Vec::new(), into: room.at(&out) };
            assert_eq!(whys(&go(&open, false)), [Why::Locked], "{how:?}");
            lock::remember(&at, word.clone());
            well(&open, false);
            assert_eq!(under(&room, &format!(r"{out}\from")), right, "{how:?}");
        }
    }
    // Damaged anywhere: it says so, and never gives something that is not right.
    let bad = room.file("bad.7z");
    lock::remember(&bad, word.clone());
    room.folder("bad");
    for n in 0..12 {
        let mut b = bytes.clone();
        if n % 3 == 0 { b.truncate(bytes.len() * n / 12) } else { b[bytes.len() * n / 12] ^= 0x41 }
        fs::write(&bad, b).unwrap();
        let done = go(&Job::Unpack { zip: room.at("bad.7z"), what: Vec::new(), into: room.at("bad") }, false);
        assert_eq!((done.steps.len(), done.troubles.len(), fs::read_dir(room.file("bad")).unwrap().count()), (0, 1, 0), "{n} {done:?}");
    }
    // One that is in use: nothing is locked, and nothing goes away.
    let open = fs::OpenOptions::new().read(true).share_mode(0).open(room.file("from/many/7.txt")).unwrap();
    let done = go(&job(Old::Gone, "no.7z"), false);
    assert_eq!((whys(&done), done.steps.len(), room.file("no.7z").exists()), (vec![Why::InUse], 0, false));
    drop(open);
    assert_eq!(under(&room, "from"), right);
    // Gone for good, and that cannot be undone, or nothing would be left at all.
    let done = well(&job(Old::Gone, "safe.7z"), false);
    assert_eq!((done.steps.len(), done.count, done.numbered), (0, 1, 1));
    assert!(!room.file("from").exists() && Pack::check(&room.file("safe (2).7z"), &word) == Ok(()));
    // Stopped: nothing of it stays.
    let progress = Progress::default();
    progress.stop.store(true, Relaxed);
    let done = run(&Job::Lock { what: vec![room.at(r"out\from")], into: room.at(""), name: wide("stopped.7z"), password: word, old: Old::Gone }, &rules(false), &progress);
    assert!(done.stopped && done.steps.is_empty() && under(&room, r"out\from") == right && !room.all().keys().any(|n| n.starts_with("stopped")));
}

#[test]
fn into_a_vault_and_out_again() {
    use speed_base::lock::{self, Password};
    use speed_base::packs::Pack;
    use speed_base::zip::Trouble;
    let room = Room::new("vault");
    let right = stuff(&room);
    let word = Password::new(&wide("open sesame"));
    let vault = room.at("Private.vault");
    let keep = |what: Vec<Path>, at: &[&str], old: Old| Job::Keep { what, vault: vault.clone(), at: at.iter().map(|t| t.to_string()).collect(), password: word.clone(), old, over: false };
    let names = |pack: &Pack| pack.all.iter().map(|p| p.path.join("/") + if p.folder { "/" } else { "" }).collect::<std::collections::BTreeSet<_>>();
    let begun = std::time::Instant::now();
    let done = well(&keep(vec![room.at("from")], &[], Old::Bin), false);
    println!("put in in {:?}", begun.elapsed());
    assert_eq!((done.vault.as_ref(), done.kept.len(), room.file("from").exists()), (Some(&vault), 1, false));
    let at = room.file("Private.vault");
    assert!(lock::is_vault_at(&at) && !lock::is_vault_at(&room.0));
    // Nobody can tell what is in it.
    assert!(room.all().iter().filter(|(n, _)| n.starts_with(r"Private.vault\")).all(|(n, _)| n.ends_with(r"\start.7z") || n.ends_with(r"\read me.txt") || lock::is_ours(std::path::Path::new(n).file_name().unwrap())));
    assert_eq!((Pack::open(&at).err(), Pack::check(&at, &Password::new(&wide("open sesam"))), Pack::check(&at, &word)), (Some(Trouble::Locked), Err(Trouble::Wrong), Ok(())));
    lock::remember(&at, word.clone());
    let pack = Pack::open(&at).unwrap();
    assert_eq!((pack.all.len(), pack.odd), (44 + 1, 0), "{:?}", names(&pack));
    assert!(names(&pack).contains("from/nothing here/") && names(&pack).contains("from/deep/down/long.txt"));
    // Out of it again, all or some.
    room.folder("out");
    well(&Job::Unpack { zip: vault.clone(), what: vec![wide("from")], into: room.at("out") }, false);
    well(&Job::Unpack { zip: vault.clone(), what: vec![wide(r"from\many\7.txt")], into: room.at("out") }, false);
    assert_eq!((under(&room, r"out\from"), room.text("out/7.txt")), (right.clone(), "number 7".into()));
    // A name that is there already gets a number, also deeper in it.
    room.put("7.txt", "another");
    let done = well(&keep(vec![room.at("7.txt")], &["from", "many"], Old::Gone), false);
    assert_eq!((done.numbered, done.steps.len(), room.file("7.txt").exists()), (1, 0, false));
    let pack = Pack::open(&at).unwrap();
    // What was changed outside takes the place of the old one, and that is all that goes.
    room.put("7.txt", "changed");
    let (before, holder) = (fs::read_dir(&at).unwrap().count(), pack.file_of(pack.all.iter().find(|p| p.path == ["from", "many", "7.txt"]).unwrap()).unwrap().to_path_buf());
    let Job::Keep { what, vault: v, at: a, password, old, .. } = keep(vec![room.at("7.txt")], &["from", "many"], Old::Gone) else { unreachable!() };
    let done = well(&Job::Keep { what, vault: v, at: a, password, old, over: true }, false);
    assert_eq!((done.numbered, done.over, done.vault, done.steps.len(), holder.exists(), fs::read_dir(&at).unwrap().count()), (0, 1, None, 0, false, before));
    let pack = Pack::open(&at).unwrap();
    assert_eq!(pack.all.iter().filter(|p| p.path == ["from", "many", "7.txt"]).map(|p| p.size).collect::<Vec<_>>(), [7]);
    let new = pack.all.iter().find(|p| p.path == ["from", "many", "7 (2).txt"]).unwrap();
    // One broken file only loses itself.
    let file = pack.file_of(new).unwrap().to_path_buf();
    assert!(file.starts_with(&at));
    fs::write(&file, "broken").unwrap();
    let pack = Pack::open(&at).unwrap();
    assert_eq!((pack.all.len(), pack.odd), (45, 1));
    // The vault itself does not go into it, nor what it is in.
    assert_eq!(whys(&go(&keep(vec![vault.clone(), room.at("")], &[], Old::Gone), false)), [Why::InsideItself; 2]);
    // The first file is gone: any other can tell whether a password is right.
    fs::remove_file(at.join("start.7z")).unwrap();
    assert_eq!((Pack::check(&at, &Password::new(&wide("x"))), Pack::check(&at, &word)), (Err(Trouble::Wrong), Ok(())));
    // One that changed or is in use stays, and what was put in with it does not stay in the vault half.
    room.put("two/a.txt", "a");
    room.put("two/b.txt", "b");
    let open = fs::OpenOptions::new().read(true).share_mode(0).open(room.file("two/b.txt")).unwrap();
    let before = fs::read_dir(&at).unwrap().count();
    let done = go(&keep(vec![room.at("two")], &[], Old::Gone), false);
    assert_eq!((whys(&done), fs::read_dir(&at).unwrap().count()), (vec![Why::InUse], before));
    drop(open);
    assert_eq!((room.text("two/a.txt"), room.text("two/b.txt")), ("a".into(), "b".into()));
    // Undoing brings the old one back, and takes the new one out of the vault.
    let done = well(&keep(vec![room.at("two")], &[], Old::Bin), false);
    assert!(!room.file("two").exists());
    let back = well(&Job::Undo { steps: done.steps }, false);
    assert_eq!((room.text("two/a.txt"), fs::read_dir(&at).unwrap().count(), back.troubles.len()), ("a".into(), before, 0));
    if let Some((good, said)) = seven_zip(&room, &["x", "-popen sesame", "-osevened", r"Private.vault\*.7z"]) {
        assert!(!good && said.contains("Can't open as archive: 1"), "{said}"); // the broken one
        let mut right = right;
        right.insert(r"many\7.txt".into(), "changed".into());
        assert_eq!(under(&room, r"sevened\from"), right);
    }
    lock::forget(&at);
}

#[test]
fn back_to_an_older_version() {
    use speed_change::versions::{Is, all, follow, id_of, keep, let_go, of, tidy};
    let room = Room::new("versions");
    let (plan, own) = (room.at("Work/plan.txt"), room.at("own"));
    let first = |text: &str, date: u64| {
        room.put("Work/plan.txt", text);
        fs::File::options().write(true).open(room.file("Work/plan.txt")).unwrap().set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(date)).unwrap();
    };
    let now = || speed_base::windows::now();
    let hold = || keep(&plan, &of(id_of(&plan), &own), &own, now(), &Progress::default()).unwrap();
    let says = || of(id_of(&plan), &own).iter().map(|k| fs::read_to_string(OsString::from_wide(&k.at)).unwrap()).collect::<Vec<_>>();
    first("one", 1_700_000_000);
    assert!(matches!(hold(), Is::New(k) if k.saved == k.time && k.size == 3));
    assert_eq!(hold(), Is::There);
    // Written again with nothing new in it, it only gets the new date.
    first("one", 1_700_000_500);
    assert!(matches!(hold(), Is::Same(_)));
    assert_eq!((hold(), says()), (Is::There, vec!["one".to_string()]));
    first("two and more", 1_700_001_000);
    assert!(matches!(hold(), Is::New(_)));
    // One with an older date came from elsewhere, and is still the newest one here.
    first("old", 1_600_000_000);
    assert!(matches!(hold(), Is::New(_)));
    assert_eq!(says(), ["old", "two and more", "one"]);
    first("not kept yet", 1_700_002_000);
    let kept = of(id_of(&plan), &own);
    // Back to the first. How it was is a version now as well, and it can be undone.
    let back = |from: &Path, beside: Option<&str>| Job::GoBack { what: plan.clone(), from: from.clone(), beside: beside.map(wide), own: own.clone() };
    let done = well(&back(&kept[2].at, None), false);
    assert_eq!((room.text("Work/plan.txt"), date(&room, "Work/plan.txt")), ("one".into(), kept[2].time));
    assert_eq!(says(), ["not kept yet", "old", "two and more", "one"]);
    assert_eq!(hold(), Is::There);
    assert_eq!(done.steps.len(), 2);
    well(&Job::Undo { steps: done.steps }, false);
    assert_eq!(room.text("Work/plan.txt"), "not kept yet");
    // Next to it, with a name of its own.
    let done = well(&back(&kept[1].at, Some("plan from before.txt")), false);
    assert_eq!((room.text("Work/plan from before.txt"), room.text("Work/plan.txt")), ("two and more".into(), "not kept yet".into()));
    well(&Job::Undo { steps: done.steps }, false);
    // It comes back when the document itself is gone, and stays read only if it was.
    fs::remove_file(room.file("Work/plan.txt")).unwrap();
    well(&back(&kept[0].at, None), false);
    assert_eq!(room.text("Work/plan.txt"), "old");
    well(&Job::ReadOnly { what: vec![plan.clone()], on: true }, false);
    well(&back(&kept[1].at, None), false);
    assert!(fs::metadata(room.file("Work/plan.txt")).unwrap().permissions().readonly());
    well(&Job::ReadOnly { what: vec![plan.clone()], on: false }, false);
    // While an app has it open and shares it with nobody, everything stays as it is.
    let before = room.all();
    let open = fs::File::options().read(true).share_mode(0).open(room.file("Work/plan.txt")).unwrap();
    let done = go(&back(&kept[2].at, None), false);
    drop(open);
    assert_eq!((whys(&done), done.steps.len()), (vec![Why::InUse], 0));
    assert_eq!(room.all(), before);
    // What is no version is never taken for one.
    assert_eq!(whys(&go(&back(&plan, None), false)), [Why::NotHere]);
    // The document moves, and they move with it.
    fs::rename(room.file("Work/plan.txt"), room.file("Work/idea.txt")).unwrap();
    let idea = room.at("Work/idea.txt");
    let moved: Vec<_> = of(id_of(&plan), &own).iter().map(|k| follow(k, &idea, &own).unwrap()).collect();
    assert_eq!((of(id_of(&plan), &own).len(), of(id_of(&idea), &own)), (0, moved.clone()));
    assert_eq!(all(&own).len(), moved.len());
    assert!(moved.iter().all(|k| let_go(&k.at)));
    tidy(&own);
    assert!(!room.file("own/Speed Files net/versions").exists());
    assert_eq!(room.text("Work/idea.txt"), "two and more");
}
