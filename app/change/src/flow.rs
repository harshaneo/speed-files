//! What an automation found to do: single files and folders that go to a place of their own each. By the same rules as
//! everything else here: nothing is replaced but a copy by a newer one, and what goes away goes to the recycle bin.

use super::*;
use crate::bring::{is_newer, is_same};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow {
    /// Taken names get a number.
    Move,
    /// Only what is not there yet, and what is newer. An old one goes to the recycle bin, if there is one.
    Copy,
    Bin,
}

/// Whether nobody is just writing it. To be taken away it must not be open at all.
fn is_quiet(path: &Path, flow: Flow) -> bool {
    const READ: u32 = 1;
    let share = if flow == Flow::Copy { READ } else { 0 };
    match fs::File::options().read(true).share_mode(share).open(file(path)) {
        Ok(_) => true,
        // A folder is not opened like a file. What in it is open is found out when it goes.
        Err(_) => fs::symlink_metadata(file(path)).is_ok_and(|m| m.is_dir()),
    }
}

/// Makes the folder and those it is in, if they are not there yet.
fn make_way(at: &Path, done: &mut Done) -> Result<(), Why> {
    if let Ok(m) = fs::metadata(file(at)) {
        return if m.is_dir() { Ok(()) } else { Err(Why::Taken) };
    }
    let up = parent(at).ok_or(Why::NoPlace)?.to_vec();
    make_way(&up, done)?;
    if names::trouble_with_name(name_of(at)).is_some() {
        return Err(Why::BadName);
    }
    match fs::create_dir(file(at)) {
        Ok(()) => done.steps.push(Step::Made { at: at.clone() }),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(why(number(&e))),
    }
    Ok(())
}

pub(super) fn flow(way: Flow, what: &[(Path, Path)], by_itself: bool, rules: &Rules, progress: &Progress, done: &mut Done) {
    let mut ready: Vec<&(Path, Path)> = Vec::new();
    for one in what {
        if !by_itself || is_quiet(&one.0, way) {
            ready.push(one);
        } else {
            done.troubles.push(Trouble { path: one.0.clone(), why: if fs::symlink_metadata(file(&one.0)).is_ok() { Why::InUse } else { Why::NotHere } });
        }
    }
    let goal = |one: &(Path, Path)| parent(&one.1).unwrap_or_default().to_vec();
    ready.sort_by_cached_key(|one| goal(one));
    let mut take: Vec<Pair> = Vec::new();
    for group in ready.chunk_by(|a, b| goal(a) == goal(b)) {
        if progress.stop.load(Relaxed) {
            done.stopped = true;
            break;
        }
        if way == Flow::Bin {
            delete(&group.iter().map(|g| g.0.clone()).collect::<Vec<_>>(), rules, progress, done);
            continue;
        }
        let into = goal(group[0]);
        let before = done.steps.len();
        // What is there already is known before any folder is made for it.
        let pairs: Vec<Pair> = if way == Flow::Copy { group.iter().filter_map(|one| pair(one, done)).collect() } else { Vec::new() };
        if way == Flow::Copy && pairs.is_empty() {
            continue;
        }
        if let Err(why) = rules.allow(&group[0].1).and_then(|()| make_way(&into, done)) {
            done.troubles.push(Trouble { path: into, why });
        } else if way == Flow::Copy {
            take.extend(pairs);
            continue;
        } else {
            let made = done.steps.len();
            place_all(&group.iter().map(|g| g.0.clone()).collect::<Vec<_>>(), &into, true, rules, progress, done);
            if done.steps.len() > made {
                continue;
            }
        }
        empty_again(before, done);
    }
    if !take.is_empty() {
        let mut bins: Vec<(u16, bool)> = Vec::new();
        for pair in &take {
            if !bins.iter().any(|b| b.0 == pair.to[0]) {
                bins.push((pair.to[0], has_bin(&pair.to)));
            }
        }
        let for_good: Vec<Path> = bins.iter().filter(|b| !b.1).map(|b| vec![b.0, 58]).collect();
        let made = done.steps.len();
        make_same(&take, &[], &for_good, rules, progress, done);
        if done.steps.len() == made && done.replaced.is_empty() {
            empty_again(0, done);
        }
    }
    done.stopped |= progress.stop.load(Relaxed);
}

/// Folders that were made for nothing go again.
fn empty_again(from: usize, done: &mut Done) {
    while done.steps.len() > from
        && let Some(Step::Made { at }) = done.steps.last()
        && fs::remove_dir(file(at)).is_ok()
    {
        done.steps.pop();
    }
}

/// What there is to copy, if anything.
fn pair((from, to): &(Path, Path), done: &mut Done) -> Option<Pair> {
    let about = match fs::symlink_metadata(file(from)) {
        Ok(m) if m.is_file() => m,
        Ok(_) => return None,
        Err(e) => {
            done.troubles.push(Trouble { path: from.clone(), why: why(number(&e)) });
            return None;
        }
    };
    let had = match fs::symlink_metadata(file(to)) {
        Err(_) => Had::Nothing,
        Ok(m) if !m.is_file() => {
            done.troubles.push(Trouble { path: from.clone(), why: Why::Taken });
            return None;
        }
        Ok(m) if is_same(&about, &m) || !is_newer(&about, &m) => return None,
        Ok(m) => Had::File(m.file_size(), m.last_write_time()),
    };
    Some(Pair { from: from.clone(), to: to.clone(), size: about.file_size(), had })
}
