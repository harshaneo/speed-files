//! What is new in one folder compared to another, read from the drives themselves and not from any list: for drives
//! that were just plugged in. Nothing here changes anything.

use super::*;
use std::collections::HashMap;

/// Some drives only keep every second second.
const NEARLY: u64 = 20_000_000;
/// The same drives keep the time on the wall, which jumps by an hour twice a year.
const HOUR: u64 = 36_000_000_000;

/// What the other folder does not have.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct News {
    pub take: Vec<Pair>,
    /// Files that are not there yet, and those that are newer than what is there.
    pub new: usize,
    pub changed: usize,
    pub size: u64,
    /// These are newer in the other folder, or there is something else with their name. They stay as they are.
    pub left: usize,
    /// Folders that could not be looked into.
    pub shut: usize,
}

/// Windows' own things on every drive.
fn is_windows_own(name: &[u16]) -> bool {
    ["System Volume Information", "$RECYCLE.BIN", "FOUND.000"].iter().any(|own| win::same(name, &own.encode_utf16().collect::<Vec<_>>()))
}

struct Seen {
    name: Path,
    about: fs::Metadata,
}

fn look(at: &Path) -> std::io::Result<Vec<Seen>> {
    fs::read_dir(file(at))?.map(|f| f.and_then(|f| Ok(Seen { name: wide_of(&f.file_name()), about: f.metadata()? }))).collect()
}

/// The same size, and nearly the same date.
pub fn are_same(a: (u64, u64), b: (u64, u64)) -> bool {
    let apart = a.1.abs_diff(b.1);
    a.0 == b.0 && (apart <= NEARLY || apart.abs_diff(HOUR) <= NEARLY)
}

pub(super) fn is_same(a: &fs::Metadata, b: &fs::Metadata) -> bool {
    are_same((a.file_size(), a.last_write_time()), (b.file_size(), b.last_write_time()))
}

pub(super) fn is_newer(a: &fs::Metadata, than: &fs::Metadata) -> bool {
    a.last_write_time() > than.last_write_time() + NEARLY
}

/// Everything in `from` that `into` does not have, or only an older one of. `into` need not be there yet.
pub fn whats_new(from: &Path, into: &Path, progress: &Progress) -> Result<News, Why> {
    let mut news = News::default();
    let mut line = vec![(from.clone(), into.clone())];
    let mut first = true;
    while let Some((here, there)) = line.pop() {
        if progress.stop.load(Relaxed) {
            return Err(Why::Stopped);
        }
        let mine = match look(&here) {
            Ok(all) => all,
            Err(e) if first => return Err(why(number(&e))),
            Err(_) => {
                news.shut += 1;
                continue;
            }
        };
        let theirs = match look(&there) {
            Ok(all) => all,
            Err(e) if first && why(number(&e)) == Why::NotHere => Vec::new(),
            Err(e) if first => return Err(why(number(&e))),
            Err(_) => {
                news.shut += 1;
                continue;
            }
        };
        first = false;
        let key = |name: &[u16]| String::from_utf16_lossy(name).to_lowercase();
        let theirs: HashMap<String, Seen> = theirs.into_iter().map(|t| (key(&t.name), t)).collect();
        for one in mine {
            progress.found.fetch_add(1, Relaxed);
            let kind = one.about.file_type();
            if is_windows_own(&one.name) || !kind.is_file() && !kind.is_dir() {
                continue;
            }
            let path = join(&here, &one.name);
            match theirs.get(&key(&one.name)) {
                None => {
                    let (size, files) = if kind.is_dir() {
                        let things = match list(&path, progress) {
                            Ok(things) => things,
                            Err(Why::Stopped) => return Err(Why::Stopped),
                            Err(_) => {
                                news.shut += 1;
                                continue;
                            }
                        };
                        (things.iter().map(|t| t.size).sum(), files_in(&things) as usize)
                    } else {
                        (one.about.file_size(), 1)
                    };
                    news.new += files;
                    news.size += size;
                    news.take.push(Pair { from: path, to: join(&there, &one.name), size, had: Had::Nothing });
                }
                Some(old) if kind.is_dir() && old.about.is_dir() => line.push((path, join(&there, &old.name))),
                Some(old) if kind.is_dir() || !old.about.is_file() => news.left += 1,
                Some(old) if is_same(&one.about, &old.about) => {}
                Some(old) if is_newer(&one.about, &old.about) => {
                    news.changed += 1;
                    news.size += one.about.file_size();
                    news.take.push(Pair { from: path, to: join(&there, &old.name), size: one.about.file_size(), had: Had::File(old.about.file_size(), old.about.last_write_time()) });
                }
                Some(_) => news.left += 1,
            }
        }
    }
    news.take.sort_by(|a, b| parent(&a.to).cmp(&parent(&b.to)));
    Ok(news)
}

/// Copies what is new. Where there is no recycle bin, an old one is gone once the newer one has its place.
pub(super) fn bring(from: &Path, into: &Path, rules: &Rules, progress: &Progress, done: &mut Done) {
    let news = match whats_new(from, into, progress) {
        Ok(news) => news,
        Err(Why::Stopped) => return done.stopped = true,
        Err(why) => return done.troubles.push(Trouble { path: from.clone(), why }),
    };
    if news.take.is_empty() {
        return;
    }
    if fs::metadata(file(into)).is_err() {
        match parent(into).ok_or(Why::Drive).and_then(|up| new_folder(up, name_of(into))) {
            Ok((at, _)) => done.steps.push(Step::Made { at }),
            Err(why) => return done.troubles.push(Trouble { path: into.clone(), why }),
        }
    }
    let for_good = if has_bin(into) { Vec::new() } else { vec![into.clone()] };
    make_same(&news.take, &[], &for_good, rules, progress, done);
}
