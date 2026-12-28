//! The older versions of a person's documents. Each is a whole copy, in a folder where only this person can look, with
//! the date that the document had.
//!
//! What a version is called says all there is to know: which document it belongs to, and when it was written. So no
//! list is needed to find them, and if everything else is lost, they are still there.
//!
//! Only versions are ever deleted here, and only by `let_go`, which looks twice whether it is one. A document gets
//! an older version back by `go_back`: how it is now is kept first, and then goes to the recycle bin.

use crate::windows as win;
use crate::{Done, Path, Progress, Rules, Step, Trouble, Why, delete, file, half_name, long, name_of, names, net::NET, number, parent, patiently, set_dates, undo, why, with_free_name};
use std::fs;
use std::io::Read;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::MetadataExt;
use std::sync::atomic::AtomicU64;

const FOLDER: &str = "versions";
/// A name longer than this is cut, but its ending stays.
const NAME: usize = 160;
const READ_ONLY: u32 = 1;

/// One version.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kept {
    pub at: Path,
    /// Which document it is of. See `id_of`.
    pub id: u64,
    /// When the document became like this.
    pub saved: u64,
    pub size: u64,
    /// The date the document had with this in it.
    pub time: u64,
}

/// What came of keeping a document as it is now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Is {
    New(Kept),
    /// It only has another date. This is the version with the same in it.
    Same(Kept),
    /// There is one just like it.
    There,
}

/// What a document is called here, by where it is. Small and capital letters are the same, as they are for Windows.
pub fn id_of(path: &[u16]) -> u64 {
    let small = String::from_utf16_lossy(path).to_lowercase();
    small.encode_utf16().flat_map(u16::to_le_bytes).fold(0xcbf2_9ce4_8422_2325, |sum, b| (sum ^ b as u64).wrapping_mul(0x100_0000_01b3))
}

/// Where all of them are. `own` is the folder where this app keeps its things, and nobody else can look into that. The
/// list of the drives does not go in there.
fn home(own: &[u16]) -> Path {
    [own, &format!("\\{NET}\\{FOLDER}").encode_utf16().collect::<Vec<_>>()].concat()
}

fn folder_of(id: u64, own: &[u16]) -> Path {
    [&home(own)[..], &format!("\\{:02x}", id as u8).encode_utf16().collect::<Vec<_>>()].concat()
}

/// The document and the time in the name of a version, if it is one that was made here.
fn read(at: &[u16]) -> Option<(u64, u64)> {
    let hex = |text: &[u16]| text.iter().all(|c| matches!(c, 48..=57 | 97..=102)).then(|| u64::from_str_radix(&String::from_utf16_lossy(text), 16).ok()).flatten();
    let name = name_of(at);
    if name.len() < 35 || name[16] != 32 || name[33] != 32 || is_half(name) {
        return None;
    }
    let (id, saved) = (hex(&name[..16])?, hex(&name[17..33])?);
    let up = parent(at)?;
    let all = parent(up)?;
    let is = |path: &[u16], text: &str| name_of(path).iter().copied().eq(text.encode_utf16());
    (is(up, &format!("{:02x}", id as u8)) && is(all, FOLDER) && is(parent(all)?, NET)).then_some((id, saved))
}

fn is_half(name: &[u16]) -> bool {
    let mark: Vec<u16> = names::MARK.encode_utf16().collect();
    name.windows(mark.len()).any(|part| part == mark)
}

/// Whether this is a version that was made here, by where it is and what it is called.
pub fn is_version(at: &[u16]) -> bool {
    read(at).is_some()
}

/// What the document was called when this was kept.
pub fn called(at: &[u16]) -> &[u16] {
    name_of(at).get(34..).unwrap_or_default()
}

fn named(id: u64, saved: u64, path: &[u16], own: &[u16]) -> Path {
    let name = name_of(path);
    let end = names::ending_at(name, false);
    let stem = &name[..end.min(NAME)];
    let stem = if stem.last().is_some_and(|c| (0xD800..0xDC00).contains(c)) { &stem[..stem.len() - 1] } else { stem };
    [&folder_of(id, own)[..], &format!("\\{id:016x} {saved:016x} ").encode_utf16().collect::<Vec<_>>(), stem, &name[end..]].concat()
}

fn look(folder: &[u16], found: &mut Vec<Kept>) {
    for one in fs::read_dir(file(folder)).into_iter().flatten().flatten() {
        let at: Path = folder.iter().copied().chain([92]).chain(one.file_name().encode_wide()).collect();
        if let Some((id, saved)) = read(&at)
            && let Ok(about) = one.metadata()
            && about.is_file()
        {
            found.push(Kept { at, id, saved, size: about.file_size(), time: about.last_write_time() });
        }
    }
}

/// The versions of one document, the newest first.
pub fn of(id: u64, own: &[u16]) -> Vec<Kept> {
    let mut found = Vec::new();
    look(&folder_of(id, own), &mut found);
    found.retain(|k| k.id == id);
    found.sort_by_key(|k| std::cmp::Reverse(k.saved));
    found
}

/// All there are. Mostly there are none, and this is asked before the window shows, so it only looks where something is.
pub fn all(own: &[u16]) -> Vec<Kept> {
    let mut found = Vec::new();
    folders(own).iter().for_each(|f| look(f, &mut found));
    found
}

fn folders(own: &[u16]) -> Vec<Path> {
    let home = home(own);
    let there = fs::read_dir(file(&home)).into_iter().flatten().flatten().map(|one| one.file_name().encode_wide().collect::<Vec<_>>());
    there.filter(|name| name.len() == 2 && name.iter().all(|c| matches!(c, 48..=57 | 97..=102))).map(|name| [&home[..], &[92], &name].concat()).collect()
}

/// Its size and its date now.
fn about(path: &[u16]) -> Result<(u64, u64, u32), Why> {
    let about = fs::symlink_metadata(file(path)).map_err(|e| why(number(&e)))?;
    if about.is_file() { Ok((about.file_size(), about.last_write_time(), about.file_attributes())) } else { Err(Why::NotHere) }
}

fn is_same(a: &[u16], b: &[u16]) -> bool {
    let (Ok(mut a), Ok(mut b)) = (fs::File::open(file(a)), fs::File::open(file(b))) else { return false };
    let (mut one, mut two) = (vec![0; 1 << 16], vec![0; 1 << 16]);
    loop {
        let Ok(n) = a.read(&mut one) else { return false };
        if n == 0 {
            return b.read(&mut two).is_ok_and(|n| n == 0);
        }
        if b.read_exact(&mut two[..n]).is_err() || one[..n] != two[..n] {
            return false;
        }
    }
}

/// Copies a file under a name that says it is not whole, looks at it again, and only then gives it its name.
fn copy(from: &[u16], to: &Path, progress: &Progress) -> Result<(u64, u64), Why> {
    let before = about(from)?;
    let half = half_name(&parent(to).unwrap_or_default().to_vec(), name_of(to));
    win::copy_file(&long(from), &long(&half), &AtomicU64::new(0), &|| progress.goes_on()).map_err(why)?;
    let finish = || {
        // What is read only could not be taken away again.
        win::set_attributes(&long(&half), 0).map_err(why)?;
        fs::OpenOptions::new().write(true).open(file(&half)).and_then(|f| f.sync_all()).map_err(|e| why(number(&e)))?;
        set_dates(&half, before.1, None).map_err(|e| why(number(&e)))?;
        if about(&half)?.0 != before.0 || about(from)? != before {
            return Err(Why::Changed);
        }
        patiently(|| win::rename(&long(&half), &long(to))).map_err(why)
    };
    let result = finish();
    if result.is_err() {
        let _ = fs::remove_file(file(&half));
    }
    result.map(|()| (before.0, before.1))
}

/// Keeps a document as it is now. `there` are the versions of it, the newest first.
pub fn keep(path: &[u16], there: &[Kept], own: &[u16], now: u64, progress: &Progress) -> Result<Is, Why> {
    let (size, time, _) = about(path)?;
    if there.iter().any(|k| (k.size, k.time) == (size, time)) {
        return Ok(Is::There);
    }
    let newest = there.first();
    if let Some(last) = newest.filter(|k| k.size == size && is_same(path, &k.at)) {
        // Many apps write a file again with nothing new in it.
        set_dates(&last.at, time, None).map_err(|e| why(number(&e)))?;
        return Ok(Is::Same(Kept { time, ..last.clone() }));
    }
    let id = id_of(path);
    let home = home(own);
    let folder = folder_of(id, own);
    if !fs::metadata(file(&folder)).is_ok_and(|m| m.is_dir()) {
        let new = fs::metadata(file(&home)).is_err();
        fs::create_dir_all(file(&folder)).map_err(|e| why(number(&e)))?;
        if new {
            let _ = win::set_attributes(&long(parent(&home).unwrap_or_default()), 0x2 | 0x10); // it does not show
        }
    }
    // A document that was put there from elsewhere may be older than the one before it.
    let last = newest.map_or(0, |k| k.saved);
    let saved = if time > last && time <= now { time } else { now.max(last + 1) };
    let at = named(id, saved, path, own);
    let (size, time) = copy(path, &at, progress)?;
    Ok(Is::New(Kept { at, id, saved, size, time }))
}

/// Takes a version away for good.
pub fn let_go(at: &[u16]) -> bool {
    is_version(at) && fs::symlink_metadata(file(at)).is_ok_and(|m| m.is_file()) && fs::remove_file(file(at)).is_ok()
}

/// The document has another place or name now, and its versions go with it. None if this one could not.
pub fn follow(kept: &Kept, path: &[u16], own: &[u16]) -> Option<Kept> {
    if !is_version(&kept.at) {
        return None;
    }
    let id = id_of(path);
    let at = named(id, kept.saved, path, own);
    fs::create_dir_all(file(&folder_of(id, own))).ok()?;
    win::rename(&long(&kept.at), &long(&at)).ok()?;
    Some(Kept { at, id, ..kept.clone() })
}

/// Takes away what was not finished when the power failed, and the empty folders.
pub fn tidy(own: &[u16]) {
    for folder in folders(own) {
        for one in fs::read_dir(file(&folder)).into_iter().flatten().flatten() {
            if is_half(&one.file_name().encode_wide().collect::<Vec<_>>()) {
                let _ = fs::remove_file(one.path());
            }
        }
        let _ = fs::remove_dir(file(&folder)); // only an empty one goes
    }
    let _ = fs::remove_dir(file(&home(own)));
}

/// Puts an older version in the place of the document, or next to it with a name of its own. In its place, how the
/// document is now is kept as a version too, and goes to the recycle bin.
pub(crate) fn go_back(what: &Path, from: &Path, beside: Option<&[u16]>, own: &[u16], rules: &Rules, progress: &Progress, done: &mut Done) {
    if let Err(why) = bring(what, from, beside, own, rules, progress, done) {
        if why == Why::Stopped {
            done.stopped = true;
        } else {
            done.troubles.push(Trouble { path: what.clone(), why });
        }
    }
}

fn bring(what: &Path, from: &Path, beside: Option<&[u16]>, own: &[u16], rules: &Rules, progress: &Progress, done: &mut Done) -> Result<(), Why> {
    rules.allow(what)?;
    if !is_version(from) {
        return Err(Why::NotHere);
    }
    let into = parent(what).ok_or(Why::NoPlace)?.to_vec();
    if !fs::metadata(file(&into)).is_ok_and(|m| m.is_dir()) {
        return Err(Why::NoPlace);
    }
    let size = about(from)?.0;
    if let Some(free) = win::room(&long(&into)).filter(|&free| free < size) {
        return Err(Why::NoRoom(size, free));
    }
    // Whole and safe next to where it goes. Until it has its name, nothing else is touched.
    let half = half_name(&into, name_of(what));
    copy(from, &half, progress)?;
    let result = match beside {
        Some(name) => with_free_name(&into, name, false, |to| win::rename(&long(&half), &long(to))).map(|(to, numbered)| {
            done.numbered = numbered as usize;
            done.steps.push(Step::Copied { to });
        }),
        None => take_place(what, &half, own, rules, progress, done),
    };
    if result.is_err() {
        let _ = fs::remove_file(file(&half));
    }
    result
}

fn take_place(what: &Path, half: &Path, own: &[u16], rules: &Rules, progress: &Progress, done: &mut Done) -> Result<(), Why> {
    let place = || patiently(|| win::rename(&long(half), &long(what))).map_err(why);
    let was = match about(what) {
        Err(Why::NotHere) => {
            place()?;
            done.steps.push(Step::Copied { to: what.clone() });
            return Ok(());
        }
        was => was?,
    };
    let kept = keep(what, &of(id_of(what), own), own, speed_base::windows::now(), progress);
    if kept == Err(Why::Stopped) {
        return Err(Why::Stopped);
    }
    let mut old = Done::default();
    delete(std::slice::from_ref(what), rules, progress, &mut old);
    if old.stopped {
        return Err(Why::Stopped);
    }
    let carry = |at: &[u16]| {
        if was.2 & READ_ONLY != 0 {
            let _ = win::set_attributes(&long(at), READ_ONLY);
        }
    };
    match old.troubles.first().map(|t| t.why) {
        None => match place() {
            Ok(()) => {
                carry(what);
                done.steps.append(&mut old.steps);
                done.steps.push(Step::Copied { to: what.clone() });
                Ok(())
            }
            Err(why) => {
                // Then the document comes back, and all is as it was.
                let mut back = Done::default();
                undo(&old.steps, rules, &Progress::default(), &mut back);
                if !back.left.is_empty() || !back.troubles.is_empty() {
                    done.steps.append(&mut old.steps);
                }
                Err(why)
            }
        },
        // There is no recycle bin. How it is now can still be had, but only if it was kept just now.
        Some(Why::NoBin | Why::TooBigForBin | Why::BinCannot) => {
            kept?;
            if about(what)? != was {
                return Err(Why::Changed);
            }
            let aside = half_name(&parent(what).unwrap_or_default().to_vec(), name_of(what));
            patiently(|| win::rename(&long(what), &long(&aside))).map_err(why)?;
            if let Err(why) = place() {
                let _ = patiently(|| win::rename(&long(&aside), &long(what)));
                return Err(why);
            }
            carry(what);
            let _ = win::set_attributes(&long(&aside), 0);
            let _ = fs::remove_file(file(&aside));
            done.replaced.push(what.clone());
            Ok(())
        }
        Some(why) => Err(why),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wide(text: &str) -> Path {
        text.encode_utf16().collect()
    }

    #[test]
    fn only_our_own_versions() {
        let own = wide(r"C:\Own");
        let at = named(0x3f, 0x1d, &wide(r"D:\Work\plan.docx"), &own);
        assert_eq!(String::from_utf16_lossy(&at), r"C:\Own\Speed Files net\versions\3f\000000000000003f 000000000000001d plan.docx");
        assert_eq!((read(&at), called(&at)), (Some((0x3f, 0x1d)), &wide("plan.docx")[..]));
        // Neither one of these is ever taken away, and least of all the second names of the safety net.
        for no in [
            r"D:\Work\plan.docx",
            r"C:\Own\Speed Files net\3f\000000000000003f 000000000000001d plan.docx",
            r"C:\Own\Speed Files net\versions\40\000000000000003f 000000000000001d plan.docx",
            r"C:\Own\Speed Files net\versions\3f\000000000000003f plan.docx",
            r"C:\Own\Speed Files net\versions\3f\000000000000003f 000000000000001d ",
            r"C:\Own\Speed Files net\versions\3f\000000000000003f 000000000000001d plan.docx (not finished)",
            r"C:\Own\versions\3f\000000000000003f 000000000000001d plan.docx",
            "",
        ] {
            assert!(!is_version(&wide(no)) && !let_go(&wide(no)), "{no}");
        }
        assert!(!crate::net::is_held(&at));
        // A very long name keeps its ending, so that it is still known what is in it.
        let long = named(1, 2, &wide(&format!(r"D:\{}.docx", "a".repeat(250))), &own);
        assert!(is_version(&long) && name_of(&long).len() < 200 && String::from_utf16_lossy(&long).ends_with("a.docx"));
        assert_eq!(id_of(&wide(r"D:\Work\Plan.docx")), id_of(&wide(r"d:\work\PLAN.DOCX")));
        assert_ne!(id_of(&wide(r"D:\Work\Plan.docx")), id_of(&wide(r"D:\Work\Plan2.docx")));
    }
}
