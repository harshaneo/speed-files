//! Keeps the tabs between starts, next to the chosen look. Only where each side was and how it was sorted: no words
//! that were typed, and nothing of drives that can be pulled out.

use crate::page::{Place, Sort};
use crate::{Pane, Tab, kept};
use speed_window::wide;
use std::sync::Mutex;
use std::sync::mpsc::{Sender, channel};
use std::thread::JoinHandle;

const FILE: &str = "Speed Files tabs.txt";
/// The first line. The number goes up when the lines below it change.
const HEAD: &str = "Speed Files tabs 1";

/// One line for each tab, and below it one for each side:
/// `side`, whether it is the one that was used last or a hidden one, how it was sorted, and where it was.
/// `stays` says whether a path is on a drive that may be remembered.
pub fn pack(tabs: &[Tab], now: usize, stays: impl Fn(&[u16]) -> bool) -> Vec<u16> {
    let may = |pane: &Pane| match &pane.place {
        Place::At(at) => stays(at),
        Place::Compare(at, ..) => stays(at),
        Place::Biggest(at) | Place::Twice(at) | Place::Best(at) | Place::Hollow(at) | Place::Gone(at) | Place::Happened(at) | Place::Grown(at) | Place::Versions(at) => at.is_empty() || stays(at),
        Place::Zip(..) => false,
        Place::Home | Place::JustUsed | Place::Label(_) => true,
    };
    let mut text = wide(HEAD);
    let mut line = |words: &[&[u16]]| {
        text.extend(wide("\r\n"));
        text.extend(words.join(&9));
    };
    for (n, tab) in tabs.iter().enumerate() {
        // A tab with nothing to remember is left out. If only one side is like that, it starts at This PC.
        if !tab.panes.iter().any(may) {
            continue;
        }
        line(&[&wide("tab"), &wide(if n == now { "here" } else { "" })]);
        let sides = tab.panes.iter().enumerate().map(|(i, p)| (p, if i == tab.active { "here" } else { "" }));
        for (pane, which) in sides.chain(tab.spare.iter().filter(|p| may(p)).map(|p| (p, "hidden"))) {
            let sort = Sort::WORDS.iter().find(|s| s.0 == pane.sort).map_or("newest", |s| s.1);
            let place = match &pane.place {
                Place::At(at) if stays(at) => at.clone(),
                // It opens as the folder it is about.
                Place::Biggest(at) | Place::Twice(at) | Place::Best(at) | Place::Hollow(at) | Place::Gone(at) | Place::Happened(at) | Place::Grown(at) | Place::Versions(at) | Place::Compare(at, ..) if !at.is_empty() && stays(at) => at.clone(),
                Place::JustUsed => wide("used"),
                _ => wide("home"),
            };
            line(&[&wide("side"), &wide(which), &wide(sort), &place]);
        }
    }
    text
}

/// The tabs, and which one was open. None if there are none, or if this is not what we wrote.
pub fn unpack(text: &[u16]) -> Option<(Vec<Tab>, usize)> {
    let mut lines = text.split(|&c| c == 10).map(|l| l.strip_suffix(&[13]).unwrap_or(l));
    if lines.next()? != wide(HEAD) {
        return None;
    }
    let (mut tabs, mut now): (Vec<Tab>, usize) = (Vec::new(), 0);
    for line in lines {
        let words: Vec<&[u16]> = line.split(|&c| c == 9).collect();
        let is = |n: usize, word: &str| words.get(n).is_some_and(|w| *w == wide(word));
        if is(0, "tab") {
            if is(1, "here") {
                now = tabs.len();
            }
            tabs.push(Tab { panes: Vec::new(), active: 0, spare: None });
        } else if is(0, "side")
            && let ([_, _, _, place], Some(tab)) = (&words[..], tabs.last_mut())
        {
            let place = match *place {
                [letter, 58, rest @ ..] if u8::try_from(*letter).is_ok_and(|l| l.is_ascii_alphabetic()) && (rest.is_empty() || rest[0] == 92) && !rest.contains(&0) => Place::At(place.to_vec()),
                _ if is(3, "used") => Place::JustUsed,
                _ => Place::Home,
            };
            let mut pane = Pane::new(place);
            pane.sort = Sort::WORDS.iter().find(|s| is(2, s.1)).map_or(Sort::Newest, |s| s.0);
            if is(1, "hidden") {
                tab.spare = Some(pane);
            } else if tab.panes.len() < 2 {
                if is(1, "here") {
                    tab.active = tab.panes.len();
                }
                tab.panes.push(pane);
            }
        }
    }
    // Something may be damaged. Whatever makes sense is used.
    let before = tabs.iter().take(now).filter(|t| !t.panes.is_empty()).count();
    tabs.retain(|t| !t.panes.is_empty());
    for tab in &mut tabs {
        tab.spare.take_if(|_| tab.panes.len() == 2);
    }
    (!tabs.is_empty()).then(|| (before.min(tabs.len() - 1), tabs)).map(|(now, tabs)| (tabs, now))
}

pub fn load() -> Option<(Vec<Tab>, usize)> {
    let bytes = kept::read(FILE)?;
    let text: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|&c| u16::from_le_bytes(c)).collect();
    unpack(text.strip_prefix(&[0xFEFF])?)
}

/// Writes the tabs down whenever they change, on a thread of its own, so that no click ever waits for the drive.
pub struct Keeper {
    last: Mutex<Vec<u16>>,
    to: Mutex<Option<Sender<Vec<u16>>>>,
    writer: Mutex<Option<JoinHandle<()>>>,
}

impl Keeper {
    pub fn start() -> Keeper {
        let (to, from) = channel::<Vec<u16>>();
        let writer = std::thread::spawn(move || {
            while let Ok(mut text) = from.recv() {
                while let Ok(newer) = from.try_recv() {
                    text = newer;
                }
                // The mark in front tells other apps how to read it. If it cannot be kept, nothing else is wrong.
                kept::write(FILE, &std::iter::once(0xFEFF).chain(text).flat_map(u16::to_le_bytes).collect::<Vec<u8>>());
            }
        });
        Keeper { last: Mutex::default(), to: Mutex::new(Some(to)), writer: Mutex::new(Some(writer)) }
    }

    /// With `anyway` also if nothing changed, because another window may have written since.
    pub fn keep(&self, text: Vec<u16>, anyway: bool) {
        let mut last = self.last.lock().unwrap();
        if (anyway || *last != text)
            && let Some(to) = &*self.to.lock().unwrap()
        {
            last.clone_from(&text);
            let _ = to.send(text);
        }
    }

    /// Comes back when the last tabs are written down.
    pub fn finish(&self) {
        drop(self.to.lock().unwrap().take());
        if let Some(writer) = self.writer.lock().unwrap().take() {
            let _ = writer.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(path: &str) -> Place {
        Place::At(wide(path))
    }

    /// The sides of a tab, which one was used last, and the hidden one.
    type Plain = (Vec<(Place, Sort)>, usize, Option<Place>);

    /// Everything that is remembered, in a form that can be compared.
    fn plain(tabs: &[Tab]) -> Vec<Plain> {
        tabs.iter().map(|t| (t.panes.iter().map(|p| (p.place.clone(), p.sort)).collect(), t.active, t.spare.as_ref().map(|p| p.place.clone()))).collect()
    }

    fn some() -> Vec<Tab> {
        let mut two = Tab::new(at(r"C:\Work\මගේ 😀"));
        two.panes.push(Pane::new(at("D:")));
        (two.active, two.panes[1].sort) = (1, Sort::Biggest);
        let mut hidden = Tab::new(Place::JustUsed);
        hidden.spare = Some(Pane::new(at(r"C:\Old")));
        let mut half = Tab::new(Place::At([&wide(r"C:\")[..], &[0x61, 0xD800]].concat())); // Windows allows half a letter
        half.panes[0].sort = Sort::NameBack;
        vec![Tab::new(Place::Home), two, hidden, half]
    }

    #[test]
    fn there_and_back() {
        let tabs = some();
        for now in 0..tabs.len() {
            let (back, open) = unpack(&pack(&tabs, now, |_| true)).unwrap();
            assert_eq!((plain(&back), open), (plain(&tabs), now));
        }
    }

    #[test]
    fn drives_that_can_leave_are_not_remembered() {
        let mut tabs = some();
        tabs.insert(1, Tab::new(at(r"D:\private\letter.txt")));
        tabs[3].spare = Some(Pane::new(at(r"D:\private")));
        let text = pack(&tabs, 1, |p| p[0] == 67);
        assert!(!String::from_utf16_lossy(&text).contains("D:"));
        let (back, open) = unpack(&text).unwrap();
        assert_eq!((back.len(), open), (4, 0)); // the open one is not remembered, so it starts at the first
        assert_eq!((&back[1].panes[1].place, back[1].active), (&Place::Home, 1));
        assert!(back[2].spare.is_none());
        // Nothing at all to remember.
        assert!(unpack(&pack(&tabs[1..2], 0, |_| false)).is_none());
    }

    #[test]
    fn damaged_does_no_harm() {
        let whole = pack(&some(), 3, |_| true);
        for cut in 0..whole.len() {
            let _ = unpack(&whole[..cut]);
            for bad in [0, 9, 10, 58, 0xFFFF] {
                let mut text = whole.clone();
                text[cut] = bad;
                if let Some((tabs, open)) = unpack(&text) {
                    assert!(open < tabs.len() && tabs.iter().all(|t| matches!(t.panes.len(), 1 | 2) && t.active < t.panes.len()));
                }
            }
        }
        assert!(unpack(&[]).is_none() && unpack(&wide("something else")).is_none());
        let odd = |line: &str| unpack(&wide(&format!("{HEAD}\r\ntab\there\r\n{line}"))).map(|(tabs, _)| tabs[0].panes[0].place.clone());
        assert_eq!(odd("side\there\tnewest\tCON"), Some(Place::Home));
        assert_eq!(odd(r"side	here	newest	C:relative"), Some(Place::Home));
        assert_eq!(odd("side\there"), None);
    }
}
