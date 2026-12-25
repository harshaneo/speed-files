//! The start of the file in your hand, read in the background.

use speed_base::words::{Start, how, start};
use speed_change::{Path, name_of};
use std::collections::VecDeque;
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// So many are kept, so that going up and down a list does not read them again.
const KEPT: usize = 12;

type Lines = Arc<Start>;

#[derive(Default)]
struct Work {
    /// Only the last one asked for matters. The number is when it was changed.
    wish: Option<(Path, u64)>,
    busy: bool,
    known: VecDeque<((Path, u64), Lines)>,
}

pub struct Glance {
    work: Arc<Mutex<Work>>,
    tell: Arc<dyn Fn() + Send + Sync>,
}

impl Glance {
    pub fn new(tell: impl Fn() + Send + Sync + 'static) -> Glance {
        Glance { work: Arc::default(), tell: Arc::new(tell) }
    }

    /// Its start, or None as long as they are not read. A file that cannot be read is empty.
    pub fn get(&self, path: &[u16], time: u64) -> Option<Lines> {
        let mut work = self.work.lock().unwrap();
        if let Some(known) = work.known.iter().find(|k| k.0.1 == time && k.0.0 == path) {
            return Some(known.1.clone());
        }
        work.wish = Some((path.to_vec(), time));
        if !std::mem::replace(&mut work.busy, true) {
            let (all, tell) = (self.work.clone(), self.tell.clone());
            std::thread::spawn(move || {
                loop {
                    let Some(wish) = ({
                        let mut work = all.lock().unwrap();
                        let wish = work.wish.take();
                        work.busy = wish.is_some();
                        wish
                    }) else {
                        return;
                    };
                    let file = PathBuf::from(OsString::from_wide(&wish.0));
                    let how = how(&String::from_utf16_lossy(name_of(&wish.0)));
                    let lines = how.and_then(|how| start(&file, how)).unwrap_or_default();
                    let mut work = all.lock().unwrap();
                    work.known.push_back((wish, Arc::new(lines)));
                    if work.known.len() > KEPT {
                        work.known.pop_front();
                    }
                    drop(work);
                    tell();
                }
            });
        }
        None
    }
}
