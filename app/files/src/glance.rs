//! The start of the file in your hand, or all its details, read in the background.

use crate::details::{self, Details};
use speed_base::words::{Start, how, start};
use speed_change::{Path, name_of};
use std::collections::VecDeque;
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// So many are kept, so that going up and down a list does not read them again.
const KEPT: usize = 12;

/// What was asked for: where it is, when it was changed, and whether it is about the details.
type Wish = (Path, u64, bool);

#[derive(Clone)]
enum Known {
    Start(Arc<Start>),
    Details(Arc<Details>),
}

#[derive(Default)]
struct Work {
    /// Only the last one asked for matters.
    wish: Option<Wish>,
    busy: bool,
    known: VecDeque<(Wish, Known)>,
    /// Grows whenever details come or go.
    turn: u64,
}

pub struct Glance {
    work: Arc<Mutex<Work>>,
    tell: Arc<dyn Fn() + Send + Sync>,
}

impl Glance {
    pub fn new(tell: impl Fn() + Send + Sync + 'static) -> Glance {
        Glance { work: Arc::default(), tell: Arc::new(tell) }
    }

    /// Its start, or None as long as it is not read. A file that cannot be read is empty.
    pub fn get(&self, path: &[u16], time: u64) -> Option<Arc<Start>> {
        if let Known::Start(start) = self.ask(path, time, false)? { Some(start) } else { None }
    }

    pub fn details(&self, path: &[u16], time: u64) -> Option<Arc<Details>> {
        if let Known::Details(details) = self.ask(path, time, true)? { Some(details) } else { None }
    }

    /// Whether it is read only, if its details are known already.
    pub fn locked(&self, path: &[u16]) -> Option<bool> {
        self.work.lock().unwrap().known.iter().rev().find_map(|(wish, known)| if let Known::Details(d) = known && wish.0 == path { Some(d.locked) } else { None })?
    }

    pub fn turn(&self) -> u64 {
        self.work.lock().unwrap().turn
    }

    /// The details have to be asked for again.
    pub fn forget(&self) {
        let mut work = self.work.lock().unwrap();
        work.known.retain(|k| !k.0.2);
        work.turn += 1;
    }

    fn ask(&self, path: &[u16], time: u64, about: bool) -> Option<Known> {
        let mut work = self.work.lock().unwrap();
        if let Some(known) = work.known.iter().find(|k| k.0.1 == time && k.0.2 == about && k.0.0 == path) {
            return Some(known.1.clone());
        }
        work.wish = Some((path.to_vec(), time, about));
        if !std::mem::replace(&mut work.busy, true) {
            let (all, tell) = (self.work.clone(), self.tell.clone());
            std::thread::spawn(move || {
                loop {
                    let Some((wish, turn)) = ({
                        let mut work = all.lock().unwrap();
                        let wish = work.wish.take();
                        work.busy = wish.is_some();
                        wish.map(|wish| (wish, work.turn))
                    }) else {
                        return;
                    };
                    let found = if wish.2 {
                        Known::Details(Arc::new(details::of(&wish.0)))
                    } else {
                        let how = how(&String::from_utf16_lossy(name_of(&wish.0)));
                        Known::Start(Arc::new(how.and_then(|how| start(&PathBuf::from(OsString::from_wide(&wish.0)), how)).unwrap_or_default()))
                    };
                    let mut work = all.lock().unwrap();
                    // Something was changed while they were being asked for, so they may be wrong already.
                    if !wish.2 || work.turn == turn {
                        work.turn += wish.2 as u64;
                        work.known.push_back((wish, found));
                        if work.known.len() > KEPT {
                            work.known.pop_front();
                        }
                    }
                    drop(work);
                    tell();
                }
            });
        }
        None
    }
}
