//! Places that are not in the list of the drives: the inside of a zip, other PCs, and phones.
//! Each is read when somebody goes there, on a thread of its own, because a PC far away may take long to answer.

use crate::page::Place;
use speed_base::index::{FOLDER, Id, Index, Listing, READ, TOP};
use speed_base::scan::list;
use speed_base::shell::{Seen, look_in, phones};
use speed_base::windows::Reader;
use speed_base::packs::{Pack, can_look};
use speed_base::zip::Trouble;
use speed_change::{Path, join, name_of, parent};
use speed_window::wide;
use std::collections::HashMap;
use std::ffi::OsString;
use std::fs;
use std::os::windows::ffi::OsStringExt;
use std::os::windows::fs::MetadataExt;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// So many places are remembered, for going back and forth.
const MOST: usize = 24;
/// Where phones are found. No drive and no PC is written like this.
const PHONES: &str = "Phones";

/// One of these places, and what tells it from the others.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    /// The whole inside of a zip is read at once.
    Zip(Path),
    /// A folder on another PC or on a phone. It may turn out to be a file.
    Folder(Path),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum From {
    Zip,
    Net,
    Phone,
}

/// What such a place holds, in a list of its own.
pub struct Own {
    pub index: Index,
    /// What the place stands for.
    pub at: Id,
    pub from: From,
    /// Why there is nothing to see.
    pub trouble: Option<&'static str>,
    /// Names in a zip that lead out of it, so they are left out.
    pub odd: usize,
    /// Date and size of the zip. As long as they stay, there is nothing to read again.
    stamp: Option<(u64, u64)>,
}

struct Kept {
    key: Key,
    own: Option<Arc<Own>>,
    reading: bool,
    /// It may have changed, and it is worth a look when somebody goes there.
    old: bool,
    used: Instant,
}

type Real = Mutex<HashMap<Path, Path>>;

pub struct Elsewhere {
    kept: Arc<Mutex<Vec<Kept>>>,
    /// What Windows calls the things on a phone.
    real: Arc<Real>,
    tell: Arc<dyn Fn() + Send + Sync>,
}

pub fn is_phone(path: &[u16]) -> bool {
    let phones = wide(PHONES);
    path.starts_with(&phones) && matches!(path.get(phones.len()), None | Some(92))
}

/// On another PC, or on a phone.
pub fn is_far(path: &[u16]) -> bool {
    path.starts_with(&[92, 92]) || is_phone(path)
}

/// The place that all phones are in.
pub fn all_phones() -> Path {
    wide(PHONES)
}

pub fn key(place: &Place) -> Option<Key> {
    match place {
        Place::Zip(zip, _) => Some(Key::Zip(zip.clone())),
        Place::At(at) if is_far(at) => Some(Key::Folder(at.clone())),
        _ => None,
    }
}

/// Whether a thing with this name can be looked into: a zip, or anything else that is packed like one.
pub fn is_zip(name: &[u16]) -> bool {
    can_look(&String::from_utf16_lossy(name))
}

/// The zip a path goes through, and the way in it.
pub fn in_zip(path: &[u16]) -> Option<(Path, Path)> {
    let cuts = (0..path.len()).filter(|&i| path[i] == 92 && i + 1 < path.len());
    cuts.filter(|&i| is_zip(name_of(&path[..i]))).find(|&i| fs::metadata(real_path(&path[..i])).is_ok_and(|m| m.is_file())).map(|i| (path[..i].to_vec(), path[i + 1..].to_vec()))
}

/// The form Windows takes for names of any length.
fn long(path: &[u16]) -> Path {
    match path.strip_prefix(&[92, 92]) {
        Some(far) => [&wide(r"\\?\UNC\")[..], far].concat(),
        None => [&wide(r"\\?\")[..], path].concat(),
    }
}

fn real_path(path: &[u16]) -> PathBuf {
    PathBuf::from(OsString::from_wide(&long(path)))
}

impl Elsewhere {
    pub fn new(tell: impl Fn() + Send + Sync + 'static) -> Elsewhere {
        Elsewhere { kept: Arc::default(), real: Arc::default(), tell: Arc::new(tell) }
    }

    /// What is known of a place. If that may be old, or nothing, it is read, and whoever waits is told.
    pub fn get(&self, key: &Key) -> Option<Arc<Own>> {
        let mut kept = self.kept.lock().unwrap();
        let n = match kept.iter().position(|k| k.key == *key) {
            Some(n) => n,
            None => {
                if kept.len() >= MOST
                    && let Some(n) = (0..kept.len()).filter(|&n| !kept[n].reading).min_by_key(|&n| kept[n].used)
                {
                    kept.swap_remove(n);
                }
                kept.push(Kept { key: key.clone(), own: None, reading: false, old: true, used: Instant::now() });
                kept.len() - 1
            }
        };
        let one = &mut kept[n];
        one.used = Instant::now();
        if !one.reading && one.old {
            (one.reading, one.old) = (true, false);
            let (all, real, tell) = (self.kept.clone(), self.real.clone(), self.tell.clone());
            let (key, before) = (key.clone(), one.own.clone());
            std::thread::spawn(move || {
                let own = read(&key, before.as_deref(), &real).map(Arc::new).or(before);
                if let Some(one) = all.lock().unwrap().iter_mut().find(|k| k.key == key) {
                    (one.own, one.reading) = (own, false);
                }
                tell();
            });
        }
        one.own.clone()
    }

    /// Everything here may have changed.
    pub fn refresh(&self) {
        for one in self.kept.lock().unwrap().iter_mut() {
            one.old = true;
        }
    }

    /// How Windows calls something on a phone.
    pub fn real(&self, path: &[u16]) -> Option<Path> {
        self.real.lock().unwrap().get(path).cloned()
    }

    /// The other way round: where something is that Windows calls like this.
    pub fn shown(&self, real: &[u16]) -> Option<Path> {
        self.real.lock().unwrap().iter().find(|r| r.1 == real).map(|r| r.0.clone())
    }
}

/// Reads a place. None if it is as it was before.
fn read(key: &Key, before: Option<&Own>, real: &Real) -> Option<Own> {
    match key {
        Key::Zip(path) => {
            let stamp = fs::metadata(real_path(path)).ok().map(|m| (m.last_write_time(), m.file_size()));
            if stamp.is_some() && before.is_some_and(|b| b.stamp == stamp) {
                return None;
            }
            Some(match Pack::open(&real_path(path)) {
                Ok(zip) => Own { stamp, ..read_zip(path, &zip) },
                Err(trouble) => nothing(
                    path,
                    From::Zip,
                    match trouble {
                        Trouble::Drive(2 | 3) => "This file is not there any more.",
                        Trouble::Drive(5) => "Windows does not let you look in here.",
                        Trouble::Drive(32 | 33) => "Another app is still working on this file.",
                        Trouble::Drive(_) => "This file could not be read.",
                        Trouble::Locked => "This needs a password, and Speed Files cannot ask for one yet.",
                        Trouble::Unknown(_) => "This is packed in a way that Speed Files does not know.",
                        _ => "This file is damaged, or it is not what its name says.",
                    },
                ),
            })
        }
        Key::Folder(path) => Some(read_folder(path, real)),
    }
}

fn nothing(path: &[u16], from: From, trouble: &'static str) -> Own {
    let index = Index::new(&[&String::from_utf16_lossy(path)]);
    Own { index, at: TOP + 1, from, trouble: Some(trouble), odd: 0, stamp: None }
}

#[derive(Default)]
struct Folder {
    /// Name, number of the folder if it is one, size and time.
    inside: Vec<(String, Option<usize>, u64, u64)>,
    known: HashMap<String, usize>,
}

/// A zip only has a long list of whole ways, so the folders are put together first.
fn read_zip(path: &[u16], zip: &Pack) -> Own {
    let mut folders = vec![Folder::default()];
    for one in &zip.all {
        let mut at = 0;
        for (n, name) in one.path.iter().enumerate() {
            let last = n + 1 == one.path.len();
            let place = match folders[at].known.get(name) {
                Some(&place) => place,
                None => {
                    let folder = (!last || one.folder).then_some(folders.len());
                    let place = folders[at].inside.len();
                    folders[at].inside.push((name.clone(), folder, if last { one.size } else { 0 }, if last { one.time } else { 0 }));
                    folders[at].known.insert(name.clone(), place);
                    if folder.is_some() {
                        folders.push(Folder::default());
                    }
                    place
                }
            };
            let it = &mut folders[at].inside[place];
            if last {
                it.3 = one.time;
            }
            match it.1 {
                Some(folder) => at = folder,
                None => break,
            }
        }
    }
    let mut index = Index::new(&[&String::from_utf16_lossy(path)]);
    let mut line = vec![(TOP + 1, 0)];
    let mut listing = Listing::default();
    while let Some((id, folder)) = line.pop() {
        listing.clear();
        for (name, inside, size, time) in &folders[folder].inside {
            listing.push(&wide(name), if inside.is_some() { 0 } else { *size }, *time, if inside.is_some() { FOLDER } else { 0 });
        }
        index.mark(id, READ);
        if let Some(ids) = index.add(id, &listing) {
            line.extend(ids.zip(&folders[folder].inside).filter_map(|(id, one)| Some((id, one.1?))));
        }
    }
    index.add_up();
    Own { index, at: TOP + 1, from: From::Zip, trouble: None, odd: zip.odd, stamp: None }
}

/// Everything in one folder far away.
fn look(path: &[u16], real: &Real, listing: &mut Listing) -> Result<(), u32> {
    listing.clear();
    let server = path.starts_with(&[92, 92]) && !path[2..].contains(&92);
    if !is_phone(path) && !server {
        return list(&long(&join(path, &[])), &mut Reader::default(), listing);
    }
    let seen: Vec<Seen> = if server {
        look_in(path)?
    } else if path == all_phones() {
        phones()
    } else {
        look_in(&real_of(path, real)?)?
    };
    for mut one in seen {
        if server {
            one.name = name_of(&one.real).to_vec(); // without what Windows says about it
        } else {
            real.lock().unwrap().insert(join(path, &one.name), one.real);
        }
        listing.push(&one.name, one.size, one.time, if one.folder { FOLDER } else { 0 });
    }
    Ok(())
}

/// How Windows calls something on a phone. Whatever is above it is looked at first if nobody did yet.
fn real_of(path: &[u16], real: &Real) -> Result<Path, u32> {
    let known = || real.lock().unwrap().get(path).cloned();
    if let Some(real) = known() {
        return Ok(real);
    }
    look(parent(path).ok_or(3u32)?, real, &mut Listing::default())?;
    known().ok_or(3)
}

fn read_folder(path: &[u16], real: &Real) -> Own {
    let from = if is_phone(path) { From::Phone } else { From::Net };
    let mut listing = Listing::default();
    let put = |place: &[u16], listing: &Listing| {
        let mut index = Index::new(&[&String::from_utf16_lossy(place)]);
        index.add(TOP + 1, listing);
        index.mark(TOP + 1, READ);
        index.add_up();
        Own { index, at: TOP + 1, from, trouble: None, odd: 0, stamp: None }
    };
    let error = match look(path, real, &mut listing) {
        Ok(()) => return put(path, &listing),
        Err(error) => error,
    };
    // It may be a file. Its folder knows.
    if let Some(up) = parent(path).filter(|up| up.len() > 2)
        && look(up, real, &mut listing).is_ok()
    {
        let mut own = put(up, &listing);
        if let Some(id) = own.index.child(TOP + 1, name_of(path)).filter(|&id| !own.index.get(id).is(FOLDER)) {
            own.at = id;
            return own;
        }
    }
    let phone = from == From::Phone;
    nothing(
        path,
        from,
        match error & 0xFFFF {
            _ if phone => "Nothing to see. Unlock the phone, and allow it to show its files.",
            5 => "Windows does not let you look in here.",
            86 | 1219 | 1244 | 1326 | 1327 | 1331 => "This PC asks for a name and a password. Sign in to it once in Windows, then come back.",
            2 | 3 | 51 | 53 | 64 | 67 | 121 | 1203 | 1231 | 1232 => "Nothing answers at this address.",
            _ => "This place could not be read.",
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(index: &Index, id: Id) -> String {
        String::from_utf16_lossy(&crate::page::path(index, id))
    }

    #[test]
    fn what_is_where() {
        assert!(is_far(&wide(r"\\server\share")) && is_far(&wide(r"Phones\Mine\DCIM")) && !is_far(&wide(r"C:\Phones")) && !is_far(&wide("Phonesque")));
        assert!(is_zip(&wide("a.ZIP")) && is_zip(&wide("a.7z")) && is_zip(&wide("a.rar")) && !is_zip(&wide(".zip")) && !is_zip(&wide("a.zip.txt")));
        assert_eq!(key(&Place::At(wide(r"C:\a"))), None);
        assert_eq!(key(&Place::At(wide(r"\\a\b"))), Some(Key::Folder(wide(r"\\a\b"))));
    }

    #[test]
    fn a_folder_far_away() {
        // Every PC can reach its own drives the long way round. If this one does not allow it, there is nothing to check.
        let place = std::env::temp_dir().join(format!("speed files far {}", std::process::id()));
        fs::create_dir_all(place.join("inside")).unwrap();
        fs::write(place.join("a.txt"), "hello").unwrap();
        let far = wide(&format!(r"\\localhost\{}", place.to_str().unwrap().replacen(':', "$", 1)));
        let real = Real::default();
        let own = read_folder(&far, &real);
        if own.trouble.is_none() {
            let names: Vec<String> = own.index.inside(own.at).map(|id| text(&own.index, id)).collect();
            assert_eq!(names.len(), 2, "{names:?}");
            let file = join(&far, &wide("a.txt"));
            let one = read_folder(&file, &real);
            assert_eq!((text(&one.index, one.at), one.index.get(one.at).size), (String::from_utf16_lossy(&file), 5));
        }
        assert!(read_folder(&join(&far, &wide("nothing")), &real).trouble.is_some());
        fs::remove_dir_all(&place).unwrap();
    }
}
