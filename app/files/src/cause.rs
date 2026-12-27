//! Why something takes as long as it does. It is measured and never guessed: what the drives do for all apps together,
//! what this app does itself, and how much of the work got done in the same time.

use crate::say;
use speed_base::windows::{Asked, Built, Drive, DriveKind, Own, Worked, own};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

/// Something that work goes through.
#[derive(Clone, Debug, PartialEq)]
pub enum Through {
    /// Its letter, and what the person calls it.
    Drive(char, String, DriveKind),
    Network,
    Phone,
}

impl Through {
    /// What an address goes through.
    pub fn of(path: &[u16], drives: &[Drive], called: impl Fn(&Drive) -> String) -> Option<Through> {
        if crate::elsewhere::is_phone(path) {
            return Some(Through::Phone);
        }
        if crate::elsewhere::is_far(path) {
            return Some(Through::Network);
        }
        let drive = drives.iter().find(|d| path.first() == Some(&(d.letter as u16)) && path.get(1) == Some(&58))?;
        Some(if drive.kind == DriveKind::Network { Through::Network } else { Through::Drive(drive.letter, called(drive), drive.kind) })
    }
}

/// How far the work is, in bytes and in files.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Far {
    pub bytes: u64,
    pub files: u64,
    pub paused: bool,
}

/// Everything there was to measure at one moment.
#[derive(Clone, Debug, Default)]
struct Mark {
    /// In seconds, without the time in which it was paused.
    at: f64,
    far: Far,
    own: Own,
    drives: Vec<Option<Worked>>,
}

/// What makes it take as long as it does.
#[derive(Clone, Debug, PartialEq)]
pub enum Cause {
    /// Too early to say.
    Early,
    Paused,
    /// Our own work.
    Us,
    /// Other apps use the drive as well, with so many bytes a second.
    Others(String, u64),
    /// Very many small files, of so many bytes each.
    Small(u64),
    /// A drive that is as busy as it can be, how it is made, and the bytes it moves in a second.
    Drive(String, Built, DriveKind, u64),
    Network,
    Phone,
    /// Nothing here is busy, so something else is being waited for.
    Waiting,
}

impl Cause {
    /// What it is, and what can be done about it.
    pub fn says(&self) -> (String, String) {
        let two = |a: &str, b: &str| (a.to_string(), b.to_string());
        match self {
            Cause::Early => two("It just began, so it is too early to say.", "In a few seconds this is measured."),
            Cause::Paused => two("It is paused, so nothing happens until you press Go on.", ""),
            Cause::Us => two("It is Speed Files itself. This is hard work for the processor, and your files and drives wait for it.", "It goes faster when no other app keeps the PC busy."),
            Cause::Others(drive, rate) => (format!("Other apps are using {drive} at the same time, with {} a second.", say::size(*rate)), "It gets faster as soon as they are done, or when you close them.".into()),
            Cause::Small(0) => two("There are very many files. Each one is a step of its own, however small it is.", "Every app needs as long for this. Nothing is wrong with your drive."),
            Cause::Small(each) => (format!("They are very many small files, about {} each. Each one has to be opened and closed, and that takes longer than what is in it.", say::size(*each)), "Every app needs as long for this. Packed into one zip, they travel much faster to a USB drive or another PC.".into()),
            Cause::Drive(name, built, kind, rate) => {
                let busy = format!("{name} is as busy as it can be, with {} a second.", say::size((*rate).max(1000)));
                match () {
                    _ if *kind == DriveKind::Disc => (format!("{busy} Discs are read slowly."), "If it stops for long, the disc may have scratches.".into()),
                    _ if built.card => (format!("{busy} Memory cards are slower than the drives inside a PC."), String::new()),
                    _ if built.usb || *kind == DriveKind::Removable => (format!("{busy} It is plugged in, and most of those are slower than the drives inside a PC."), "If the PC has a faster USB plug, often a blue one, use that.".into()),
                    _ if built.turns == Some(true) => (format!("{busy} It is a hard disk with parts that turn, and those are slower than newer drives."), "It goes faster when only one thing uses it at a time.".into()),
                    _ => (busy, "Nothing is wrong. There is just a lot of it.".into()),
                }
            }
            Cause::Network => two("It goes over the network. How fast that is depends on the cable or the Wi-Fi, and on the other PC.", "A cable is mostly faster than Wi-Fi."),
            Cause::Phone => two("Phones give and take files slowly, one after the other.", "Keep the phone unlocked and plugged in until it is done."),
            Cause::Waiting => two("Neither the drive nor Speed Files is busy. Mostly this means that something looks at every file first, such as a virus check.", "That is no fault of your files. It goes on by itself."),
        }
    }
}

/// So long is looked at to say what is going on now, and so long before anything is said.
const NOW: f64 = 8.0;
const SOON: f64 = 2.5;
const EVERY: u64 = 1000;

/// From everything that was measured, the first mark being the one from the start.
fn decide(first: &Mark, marks: &VecDeque<Mark>, through: &[Through], built: &[Built]) -> Cause {
    let (Some(from), Some(to)) = (marks.front(), marks.back()) else { return Cause::Early };
    if to.far.paused {
        return Cause::Paused;
    }
    // These two cannot be asked how busy they are, but nothing on a PC is as slow as they are.
    if through.contains(&Through::Phone) {
        return Cause::Phone;
    }
    if through.contains(&Through::Network) {
        return Cause::Network;
    }
    let time = to.at - from.at;
    if time < SOON {
        return Cause::Early;
    }
    let each_second = |bytes: u64| (bytes as f64 / time) as u64;
    let moved = |a: &Mark, b: &Mark| -> u64 { a.drives.iter().zip(&b.drives).filter_map(|(a, b)| Some((b.as_ref()?.read + b.as_ref()?.written).saturating_sub(a.as_ref()?.read + a.as_ref()?.written))).sum() };
    // How busy each drive was, and the busiest of them.
    let busy = |n: usize| -> Option<(f64, u64)> {
        let (a, b) = (from.drives.get(n)?.as_ref()?, to.drives.get(n)?.as_ref()?);
        let all = b.at.saturating_sub(a.at) as f64;
        (all > 0.0).then(|| ((1.0 - b.idle.saturating_sub(a.idle) as f64 / all).clamp(0.0, 1.0), (b.read + b.written).saturating_sub(a.read + a.written)))
    };
    let most = (0..through.len()).filter_map(|n| Some((n, busy(n)?))).max_by(|a, b| a.1.0.total_cmp(&b.1.0));
    let (at, (share, bytes)) = most.unwrap_or((0, (0.0, 0)));
    let name = |n: usize| if let Some(Through::Drive(_, name, _)) = through.get(n) { name.clone() } else { "The drive".into() };

    // What we wrote can reach the drive much later. So others only count for what is too much now and since the start.
    let ours = |a: &Mark, b: &Mark| b.own.bytes.saturating_sub(a.own.bytes);
    let others = moved(from, to).saturating_sub(ours(from, to)).min(moved(first, to).saturating_sub(ours(first, to)));
    if share >= 0.5 && each_second(others) >= 5_000_000 && others * 10 >= moved(from, to) * 4 {
        return Cause::Others(name(at), each_second(others));
    }
    let (files, done) = (to.far.files.saturating_sub(from.far.files), to.far.bytes.saturating_sub(from.far.bytes));
    if files as f64 >= time * 20.0 && done / files.max(1) < 256_000 {
        return Cause::Small(done / files.max(1));
    }
    let cores = to.own.worked.saturating_sub(from.own.worked) as f64 / 1e7 / time;
    if cores >= 0.7 && share < 0.6 {
        return Cause::Us;
    }
    if share >= 0.6 {
        let kind = if let Some(Through::Drive(_, _, kind)) = through.get(at) { *kind } else { DriveKind::Other };
        return Cause::Drive(name(at), built.get(at).copied().unwrap_or_default(), kind, each_second(bytes));
    }
    if cores >= 0.35 { Cause::Us } else { Cause::Waiting }
}

#[derive(Default)]
struct Seen {
    first: Option<Mark>,
    marks: VecDeque<Mark>,
    built: Vec<Built>,
}

/// Measures in the background for as long as somebody holds it.
pub struct Watching {
    through: Vec<Through>,
    seen: Arc<Mutex<Seen>>,
}

impl Watching {
    pub fn start(through: Vec<Through>, far: impl Fn() -> Far + Send + 'static) -> Watching {
        let seen: Arc<Mutex<Seen>> = Arc::default();
        let (to, letters) = (Arc::downgrade(&seen), through.iter().map(|t| if let Through::Drive(letter, ..) = t { Some(*letter) } else { None }).collect());
        std::thread::spawn(move || watch(&to, letters, &far));
        Watching { through, seen }
    }

    pub fn cause(&self) -> Cause {
        let seen = self.seen.lock().unwrap();
        seen.first.as_ref().map_or(Cause::Early, |first| decide(first, &seen.marks, &self.through, &seen.built))
    }

    /// The bytes and files of one second, as it goes now.
    pub fn speed(&self) -> Option<(u64, u64)> {
        let seen = self.seen.lock().unwrap();
        let (from, to) = (seen.marks.front()?, seen.marks.back()?);
        let time = to.at - from.at;
        (time >= 1.5 && !to.far.paused).then(|| ((to.far.bytes.saturating_sub(from.far.bytes) as f64 / time) as u64, (to.far.files.saturating_sub(from.far.files) as f64 / time).round() as u64))
    }
}

/// Waits, but not a moment longer than somebody wants to know. Gives whether anybody still does.
fn rest(to: &Weak<Mutex<Seen>>, most: u64) -> bool {
    let since = Instant::now();
    while to.strong_count() > 0 && since.elapsed().as_millis() < most as u128 {
        std::thread::sleep(Duration::from_millis(100));
    }
    to.strong_count() > 0
}

fn watch(to: &Weak<Mutex<Seen>>, letters: Vec<Option<char>>, far: &dyn Fn() -> Far) {
    // Most jobs are over before anybody could ask, and those do not need a drive to be looked at.
    let before = own();
    if !rest(to, 400) {
        return;
    }
    let volumes: Vec<Option<Asked>> = letters.into_iter().map(|l| l.and_then(Asked::new)).collect();
    let built = volumes.iter().map(|v| v.as_ref().map(Asked::built).unwrap_or_default()).collect();
    let drives: Vec<Option<Asked>> = volumes.into_iter().map(|v| v.map(Asked::whole)).collect();
    if let Some(seen) = to.upgrade() {
        seen.lock().unwrap().built = built;
    }
    let (since, mut rested, mut last) = (Instant::now(), 0.0, 0.0);
    loop {
        let mark = {
            let (now, far) = (since.elapsed().as_secs_f64(), far());
            if far.paused {
                rested += now - last;
            }
            last = now;
            // Two letters can be on one drive, and what it does counts once.
            let mut counted = Vec::new();
            let drives = drives.iter().map(|d| d.as_ref()?.worked().filter(|w| !counted.contains(&w.which)).inspect(|w| counted.push(w.which))).collect();
            Mark { at: now - rested, far, own: own(), drives }
        };
        let Some(seen) = to.upgrade() else { return };
        let mut seen = seen.lock().unwrap();
        // While it is paused time stands still, and what others do then is not held against them.
        if mark.far.paused {
            seen.first = Some(mark.clone());
            seen.marks.clear();
        }
        seen.first.get_or_insert_with(|| Mark { own: before, ..mark.clone() });
        let at = mark.at;
        seen.marks.push_back(mark);
        while seen.marks.get(1).is_some_and(|m| at - m.at >= NOW) {
            seen.marks.pop_front();
        }
        drop(seen);
        if !rest(to, EVERY) {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two moments, five seconds apart: how far the work was, what we moved, how long we worked, and what the drive did.
    fn two(files: u64, bytes: u64, ours: u64, cores: f64, disk: u64, busy: f64) -> (Mark, VecDeque<Mark>) {
        let worked = |bytes, at: u64, idle| Some(Worked { which: 0, read: 0, written: bytes, idle, at });
        let from = Mark { at: 0.0, drives: vec![worked(0, 0, 0)], ..Mark::default() };
        let to = Mark { at: 5.0, far: Far { bytes, files, paused: false }, own: Own { bytes: ours, worked: (cores * 5e7) as u64 }, drives: vec![worked(disk, 50_000_000, (5e7 * (1.0 - busy)) as u64)] };
        (from.clone(), [from, to].into())
    }

    #[test]
    fn the_right_one_is_named() {
        let through = [Through::Drive('D', "D: Drive".into(), DriveKind::Fixed)];
        let turns = Built { turns: Some(true), ..Built::default() };
        let of = |(first, marks): (Mark, VecDeque<Mark>)| decide(&first, &marks, &through, &[turns]);
        // One big file on a slow disk. Copying reads it and writes it.
        assert_eq!(of(two(0, 450_000_000, 900_000_000, 0.1, 900_000_000, 0.98)), Cause::Drive("D: Drive".into(), turns, DriveKind::Fixed, 180_000_000));
        // The same, but most of what the disk does is for somebody else.
        assert_eq!(of(two(0, 100_000_000, 200_000_000, 0.1, 900_000_000, 0.98)), Cause::Others("D: Drive".into(), 140_000_000));
        // Many small files, on a drive that is busy with them.
        assert_eq!(of(two(2000, 18_000_000, 36_000_000, 0.4, 40_000_000, 0.7)), Cause::Small(9000));
        assert_eq!(of(two(2000, 0, 0, 0.4, 0, 0.2)), Cause::Small(0));
        // Packing keeps the processor busy, and nothing else.
        assert_eq!(of(two(3, 300_000_000, 400_000_000, 3.5, 400_000_000, 0.2)), Cause::Us);
        // Nobody does anything.
        assert_eq!(of(two(3, 1_000_000, 2_000_000, 0.02, 2_000_000, 0.03)), Cause::Waiting);
    }

    #[test]
    fn nobody_is_blamed_for_what_we_wrote_before() {
        // In these five seconds we did nothing, but the drive still puts down what we gave it before.
        let (from, mut marks) = two(0, 0, 0, 0.0, 500_000_000, 0.9);
        let mut first = from.clone();
        first.at = -20.0;
        marks.iter_mut().for_each(|m| m.own.bytes += 2_000_000_000);
        let through = [Through::Drive('D', "D: Drive".into(), DriveKind::Fixed)];
        assert!(matches!(decide(&first, &marks, &through, &[Built::default()]), Cause::Drive(..)));
    }

    #[test]
    fn some_things_need_no_measuring() {
        let (first, marks) = two(0, 1, 1, 0.0, 1, 0.0);
        assert_eq!(decide(&first, &marks, &[Through::Phone], &[]), Cause::Phone);
        assert_eq!(decide(&first, &marks, &[Through::Network], &[]), Cause::Network);
        assert_eq!(decide(&first, &VecDeque::new(), &[], &[]), Cause::Early);
        let mut paused = marks.clone();
        paused[1].far.paused = true;
        assert_eq!(decide(&first, &paused, &[Through::Phone], &[]), Cause::Paused);
        // Every one of them can be read out, and none ends without a full stop.
        for cause in [Cause::Early, Cause::Paused, Cause::Us, Cause::Others("D: Drive".into(), 20_000_000), Cause::Small(0), Cause::Small(900), Cause::Network, Cause::Phone, Cause::Waiting, Cause::Drive("D: Drive".into(), Built { usb: true, ..Built::default() }, DriveKind::Removable, 0)] {
            let (what, help) = cause.says();
            assert!(what.ends_with('.') && (help.is_empty() || help.ends_with('.')), "{what} {help}");
        }
    }
}
