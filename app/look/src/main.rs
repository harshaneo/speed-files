//! look speed [threads] [places]   times everything on the real drives
//! look check places               compares what we found with a second, separate way of reading
//! look kept                         times packing the list, unpacking it and checking it again
//! look start                        times a start with the list from last time, and checks that it ends up right
//!
//! It shows numbers only, never the names of anyone's files.

use speed_base::index::{CLOSED, FOLDER, Id, Index, LINK, Listing, TOP};
use speed_base::order::{By, sorted};
use speed_base::scan::{Closed, check_all, list, scan};
use speed_base::shelf::{Keeping, Shelf};
use speed_base::{find, kept, names, windows};
use std::collections::{BTreeMap, HashMap};
use std::os::windows::ffi::OsStringExt;
use std::os::windows::fs::MetadataExt;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args[..] {
        ["speed", threads, ref places @ ..] => speed(threads.parse().expect("how many helpers"), places),
        ["check", ref places @ ..] if !places.is_empty() => check(places),
        ["kept"] => kept_list(),
        ["start"] => start(),
        _ => println!("look speed <helpers> [places]\nlook check <places>\nlook kept\nlook start"),
    }
}

fn ms(from: Instant) -> String {
    format!("{:.1} ms", from.elapsed().as_secs_f64() * 1000.0)
}

fn why(closed: &[Closed]) -> BTreeMap<u32, usize> {
    closed.iter().fold(BTreeMap::new(), |mut m, c| {
        *m.entry(c.error).or_default() += 1;
        m
    })
}

fn speed(threads: usize, places: &[&str]) {
    let t = Instant::now();
    let drives = windows::drives();
    println!("drives: {} in {}", drives.len(), ms(t));
    let letters: Vec<String> = drives.iter().map(|d| format!("{}:", d.letter)).collect();
    let places = if places.is_empty() { letters.iter().map(String::as_str).collect() } else { places.to_vec() };

    let t = Instant::now();
    let (mut index, closed) = scan(&places, threads, &AtomicBool::new(false));
    let folders = index.entries().iter().filter(|e| e.is(FOLDER)).count();
    println!("read with {threads} helpers in {}: {} things, {folders} of them folders, {:.1} MB of memory", ms(t), index.len(), index.memory() as f64 / 1e6);
    println!("could not look inside {} folders (by Windows error number: {:?})", closed.len(), why(&closed));
    for d in &drives {
        if let Some(id) = index.inside(TOP).find(|&id| names::text(index.name(id)) == format!("{}:", d.letter)) {
            println!("  {}: found {:.1} GB, Windows says {:.1} GB used", d.letter, index.get(id).size as f64 / 1e9, (d.total - d.free) as f64 / 1e9);
        }
    }
    let t = Instant::now();
    index.add_up();
    println!("add up every folder: {}", ms(t));

    let biggest = (0..index.len() as Id).max_by_key(|&id| index.inside(id).len()).unwrap_or(TOP);
    for by in [By::Name, By::Newest, By::Biggest] {
        let t = Instant::now();
        let n = sorted(&index, biggest, by).len();
        println!("fullest folder, {n} things, {by:?}: {}", ms(t));
    }
    for typed in ["a", "photo", "report 2024", "zqxj", "e e e e"] {
        let mut times: Vec<f64> = (0..9)
            .map(|_| {
                let t = Instant::now();
                std::hint::black_box(find::find(&index, typed, 200));
                t.elapsed().as_secs_f64() * 1000.0
            })
            .collect();
        times.sort_by(f64::total_cmp);
        println!("find \"{typed}\": {} hits, usually {:.1} ms, slowest {:.1} ms", find::find(&index, typed, 200).total, times[4], times[8]);
    }
}

fn kept_list() {
    let places: Vec<kept::Mark> = windows::drives().iter().filter(|d| !d.can_leave).map(|d| (format!("{}:", d.letter), d.serial)).collect();
    let letters: Vec<&str> = places.iter().map(|p| p.0.as_str()).collect();
    let (index, _) = scan(&letters, 8, &AtomicBool::new(false));
    let t = Instant::now();
    let bytes = kept::pack(&index, &places, &[], 1);
    println!("pack {} things: {}, {:.1} MB", index.len(), ms(t), bytes.len() as f64 / 1e6);
    for _ in 0..3 {
        let t = Instant::now();
        let again = kept::unpack(&bytes).expect("it should come back");
        println!("unpack: {}, {} things", ms(t), again.index.len());
    }
    let again = kept::unpack(&bytes).expect("it should come back").index;
    let same = index.len() == again.len() && index.get(TOP).size == again.get(TOP).size;
    println!("same number and size: {same}");
    let (again, changed) = (std::sync::RwLock::new(again), AtomicBool::new(false));
    let start = again.read().unwrap().inside(TOP).collect();
    let t = Instant::now();
    check_all(&again, start, 8, &changed);
    println!("check every folder again: {}, something was different: {}", ms(t), changed.load(std::sync::atomic::Ordering::Relaxed));
}

/// The list is only kept in memory.
static KEPT: Mutex<Option<Vec<u8>>> = Mutex::new(None);

fn start() {
    let open = || {
        let keeping = Keeping {
            sticks: None,
            first: Vec::new(),
            heed: false,
            load: || KEPT.lock().unwrap().clone(),
            save: |list| {
                *KEPT.lock().unwrap() = Some(list.to_vec());
                true
            },
        };
        let (t, shelf) = (Instant::now(), Shelf::open(None, Some(keeping), || {}));
        while shelf.is_counting() || shelf.is_checking() || shelf.index.read().unwrap().is_empty() {
            std::thread::sleep(Duration::from_millis(1));
        }
        (ms(t), shelf)
    };
    println!("the first time: {}", open().0);
    while KEPT.lock().unwrap().is_none() {
        std::thread::sleep(Duration::from_millis(5));
    }
    std::thread::sleep(Duration::from_secs(5)); // something always changes on a PC
    for journals in [true, true, false] {
        if !journals {
            let list = kept::unpack(KEPT.lock().unwrap().as_ref().unwrap()).unwrap();
            *KEPT.lock().unwrap() = Some(kept::pack(&list.index, &list.places, &[], list.time));
        }
        let (took, shelf) = open();
        println!("again, {}: right after {took}", if journals { "with what the journals say" } else { "looking at every folder" });
        // Then everything is looked at once more, and compared. A PC is never quite still, so a few may differ.
        let again = shelf.index.read().unwrap().tidied().0;
        let (mut reader, mut listing) = (windows::Reader::default(), Listing::default());
        let folders: Vec<Id> = (1..again.len() as Id).filter(|&id| again.get(id).flags & (FOLDER | LINK | CLOSED) == FOLDER).collect();
        let mut other = 0;
        for &id in &folders {
            other += (list(&again.path(id), &mut reader, &mut listing).is_ok() && !again.is_as_before(id, &listing)) as usize;
        }
        println!("  of {} folders, {other} are different by now", folders.len());
    }
}

#[derive(Default, Debug)]
struct Outcome {
    folders: usize,
    same: usize,
    bytes: u64,
    we_missed: usize,
    only_we_have: usize,
    different_size: usize,
    different_time: usize,
    different_kind: usize,
    closed_to_both: usize,
    closed_to_one: usize,
}

/// Goes through every folder again with Rust's own standard way of listing, which asks Windows a different question.
fn check(places: &[&str]) {
    let (index, _) = scan(places, 8, &AtomicBool::new(false));
    let folders: Vec<Id> = (1..index.len() as Id).filter(|&id| index.get(id).flags & (FOLDER | LINK) == FOLDER).collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let outcomes: Vec<Outcome> = std::thread::scope(|s| {
        let jobs: Vec<_> = (0..8)
            .map(|_| {
                s.spawn(|| {
                    let mut o = Outcome::default();
                    while let Some(&id) = folders.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                        compare(&index, id, &mut o);
                    }
                    o
                })
            })
            .collect();
        jobs.into_iter().map(|j| j.join().unwrap()).collect()
    });
    let mut all = Outcome::default();
    for o in outcomes {
        all.folders += o.folders;
        all.same += o.same;
        all.bytes += o.bytes;
        all.we_missed += o.we_missed;
        all.only_we_have += o.only_we_have;
        all.different_size += o.different_size;
        all.different_time += o.different_time;
        all.different_kind += o.different_kind;
        all.closed_to_both += o.closed_to_both;
        all.closed_to_one += o.closed_to_one;
    }
    println!("{all:#?}\nour total: {} bytes", index.get(TOP).size);
}

fn compare(index: &Index, folder: Id, o: &mut Outcome) {
    o.folders += 1;
    let path = std::ffi::OsString::from_wide(&index.path(folder));
    let closed = index.get(folder).is(CLOSED);
    let Ok(list) = std::fs::read_dir(path) else {
        if closed { o.closed_to_both += 1 } else { o.closed_to_one += 1 }
        return;
    };
    if closed {
        o.closed_to_one += 1;
        return;
    }
    let mut ours: HashMap<Vec<u16>, Id> = index
        .inside(folder)
        .map(|id| {
            let mut name = Vec::new();
            names::wide(index.name(id), &mut name);
            (name, id)
        })
        .collect();
    for theirs in list.flatten() {
        use std::os::windows::ffi::OsStrExt;
        let Some(id) = ours.remove(&theirs.file_name().encode_wide().collect::<Vec<_>>()) else {
            o.we_missed += 1;
            continue;
        };
        let (Ok(meta), e) = (theirs.metadata(), index.get(id)) else { continue };
        let folder = meta.file_attributes() & windows::FOLDER != 0;
        if folder != e.is(FOLDER) || meta.is_symlink() != e.is(LINK) {
            o.different_kind += 1;
        } else if !folder && !meta.is_symlink() && if meta.file_attributes() & (windows::HAS_HOLES | windows::NOT_ON_THIS_PC) == windows::HAS_HOLES { meta.file_size() < e.size } else { meta.file_size() != e.size } {
            o.different_size += 1;
        } else if meta.last_write_time() != e.time {
            o.different_time += 1;
        } else {
            o.same += 1;
            o.bytes += if folder || meta.is_symlink() { 0 } else { e.size };
        }
    }
    o.only_we_have += ours.len();
}
