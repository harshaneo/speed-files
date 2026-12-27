//! Make it fit: files that are too big for a mail or a form get small enough for it. Photos and films get fewer dots,
//! the photos in a PDF too, and songs become MP3. The big ones stay as they are.

use crate::details::long;
use crate::hands::{Do, text};
use crate::kinds::{Kind, kind};
use crate::talk::{Dialog, Part, Sheet, Talk};
use crate::turn::{is_picture, unread, with_end};
use crate::{Act, Files, say};
use speed_base::pdf::pages::{Builder, No, Take, look};
use speed_change::{Job, Maker, New, Path, Progress, Why, name_of, notes, parent, png, read_whole};
use speed_window::{Film, FilmNo, Recipe, Shots, Sound, film_about, film_make, picture_about, picture_small, wide};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

/// The sizes one can choose from, in KB, and what for. Only those that are smaller than what there is are shown.
const SIZES: [(u64, &str); 8] = [
    (500, "For very strict forms"),
    (1000, "For strict forms, like those of offices and schools"),
    (2000, "For photos in forms"),
    (5000, "For forms on websites that take only small files"),
    (10_000, "Goes almost everywhere"),
    (MAIL, "For an email. A mail makes files a third bigger on the way, and many mailboxes take 20 MB"),
    (50_000, "For chats that take bigger files"),
    (100_000, "For chats and drives, with films still looking good"),
];
const MAIL: u64 = 14_000;
/// So many of them at once, at most.
const SHOWN: usize = 5;
#[cfg(test)]
const MB: u64 = 1_000_000;
pub const MANY: usize = 200;
/// A photo with less than this on its longer side is of no use any more. And a film that is lower than this.
const LEAST: (u32, u32) = (320, 144);
/// The first line that is a size.
const FIRST: usize = 10;

/// What a file is, for getting smaller.
#[derive(Clone, Copy, Debug, PartialEq)]
enum What {
    Photo,
    Pdf,
    Film(Film),
    Song(Film),
    /// Nothing can be taken off it.
    Other,
}

#[derive(Clone, Debug, PartialEq)]
struct One {
    path: Path,
    size: u64,
    what: What,
}

/// Whether something could be made smaller here at all.
pub fn may_shrink(name: &[u16]) -> bool {
    is_picture(name) || matches!(kind(&text(name)), Kind::Video | Kind::Music | Kind::Pdf)
}

fn seconds(film: &Film) -> f64 {
    film.long as f64 / 1e7
}

pub fn film_why(no: FilmNo) -> Why {
    match no {
        FilmNo::CannotRead => Why::CannotPlay,
        FilmNo::NoRoom => Why::NoRoom(0, 0),
        FilmNo::Stopped => Why::Stopped,
        FilmNo::Other(n) if n >> 16 == 0x8007 => match n & 0xFFFF {
            2 | 3 => Why::NotHere,
            5 => Why::NotAllowed,
            32 | 33 => Why::InUse,
            n => Why::Other(n),
        },
        FilmNo::Other(_) => Why::CannotPlay,
    }
}

fn look_at(path: Path) -> One {
    let size = std::fs::metadata(text(&path)).map_or(0, |m| m.len());
    let what = match kind(&text(name_of(&path))) {
        _ if is_picture(name_of(&path)) => What::Photo,
        Kind::Pdf => What::Pdf,
        Kind::Video | Kind::Music => match film_about(&path) {
            Ok(film) if film.wide > 0 && film.reads && film.long > 0 => What::Film(film),
            Ok(film) if film.wide == 0 && film.sound && film.long > 0 => What::Song(film),
            _ => What::Other,
        },
        _ => What::Other,
    };
    One { path, size, what }
}

/// How big each of them may get so that all together are no bigger than `limit`. Small ones stay as they are, and what
/// they leave is for the others. None if those that cannot get smaller are too big already.
fn shares(all: &[One], limit: u64) -> Option<Vec<u64>> {
    // A film needs more than a photo, and a long one more than a short one.
    let weight = |one: &One| match one.what {
        What::Photo => 1.0,
        What::Pdf => 2.0,
        What::Film(film) => 4.0 + seconds(&film) / 15.0,
        What::Song(film) => 1.0 + seconds(&film) / 60.0,
        What::Other => 0.0,
    };
    let mut shares: Vec<Option<u64>> = all.iter().map(|one| (one.what == What::Other).then_some(one.size)).collect();
    let mut left = limit.checked_sub(shares.iter().flatten().sum())? as f64;
    loop {
        let open = || (0..all.len()).filter(|&n| shares[n].is_none());
        let weights: f64 = open().map(|n| weight(&all[n])).sum();
        let small: Vec<usize> = open().filter(|&n| all[n].size as f64 <= left * weight(&all[n]) / weights).collect();
        if small.is_empty() {
            return Some(all.iter().zip(&shares).map(|(one, share)| share.unwrap_or((left * weight(one) / weights) as u64)).collect());
        }
        for n in small {
            shares[n] = Some(all[n].size);
            left -= all[n].size as f64;
        }
    }
}

/// How a film has to be to be about so many bytes: how wide, how high, and how many bits a second for its pictures and
/// for its sound. None if nothing good comes out of it.
fn plan(film: &Film, bytes: u64) -> Option<(u32, u32, u32, u32)> {
    let all = bytes as f64 * 8.0 / seconds(film).max(0.1) * 0.96 - 6000.0;
    let sound = match all {
        _ if !film.sound => 0.0,
        a if a < 700_000.0 => 96_000.0,
        a if a < 2_000_000.0 => 128_000.0,
        _ => 192_000.0,
    };
    // More than this nobody sees any more.
    let (dots, rate) = (f64::from(film.wide) * f64::from(film.high), if film.rate > 0.0 { film.rate } else { 30.0 });
    let rate = if rate > 30.0 { 30.0 + (rate - 30.0) * 0.4 } else { rate };
    let bits = (all - sound).min(dots * rate * 0.25);
    if bits < 60_000.0 {
        return None;
    }
    let smaller = (bits / (rate * 0.075) / dots).sqrt().min(1.0);
    let (wide, high) = shrunk((film.wide, film.high), smaller);
    (wide.min(high) >= LEAST.1.min(film.wide.min(film.high))).then_some((wide, high, bits as u32, sound as u32))
}

/// Smaller, but of the same shape, and in even numbers, as films need them.
fn shrunk(size: (u32, u32), by: f64) -> (u32, u32) {
    let even = |n: f64| ((n / 2.0).round() as u32 * 2).max(2);
    if by >= 1.0 {
        return (size.0 & !1, size.1 & !1);
    }
    let wide = f64::from(size.0) * by;
    // Near the wanted size, the one that keeps the shape best.
    let off = |w: u32| {
        let high = f64::from(w) * f64::from(size.1) / f64::from(size.0);
        (high - f64::from(even(high))).abs() / high
    };
    let from = even(wide * 0.94);
    let best = (from / 2..=even(wide) / 2).rev().map(|half| half * 2).min_by(|&a, &b| off(a).total_cmp(&off(b))).unwrap_or(from);
    (best, even(f64::from(best) * f64::from(size.1) / f64::from(size.0)))
}

/// How much of one file is done, as part of all of them. It never goes back.
struct Far<'a> {
    progress: &'a Progress,
    size: u64,
    told: AtomicU64,
}

impl Far<'_> {
    fn new(progress: &Progress, size: u64) -> Far<'_> {
        Far { progress, size, told: AtomicU64::new(0) }
    }
    fn at(&self, part: f32) -> bool {
        let now = (self.size as f64 * f64::from(part.clamp(0.0, 1.0))) as u64;
        let before = self.told.fetch_max(now, Relaxed);
        self.progress.done.fetch_add(now.saturating_sub(before), Relaxed);
        self.progress.goes_on()
    }
}

/// A photo as a JPEG that is no bigger than this, with the notes of the camera.
fn photo(path: &[u16], file: &[u8], most: u64, go_on: &dyn Fn() -> bool) -> Result<Vec<u8>, Why> {
    let no = || if go_on() { unread(path) } else { Why::Stopped };
    let about = picture_about(file).ok_or_else(no)?;
    let (notes, up, longest) = (notes::notes_of(file), notes::up_of(file), about.wide.max(about.high));
    let (mut side, mut good) = (longest, 0.88);
    for _ in 0..12 {
        let made = picture_small(file, up, side, good, go_on).ok_or_else(no)?;
        let bare = made.bytes.len() as u64;
        let bytes = match &notes {
            Some(notes) => notes::with_notes(made.bytes, notes, made.wide, made.high),
            None => made.bytes,
        };
        if bytes.len() as u64 <= most {
            return Ok(bytes);
        }
        // How big it gets goes with how many dots there are. A little less sharp comes before a lot smaller.
        let less = (most.saturating_sub(bytes.len() as u64 - bare) as f64 / bare as f64).sqrt() * 0.97;
        if good > 0.8 && (f64::from(side) * less) < 2000.0 {
            good = 0.75;
            side = (f64::from(side) * (less * 1.25).min(1.0)) as u32;
        } else {
            side = (f64::from(side) * less.min(0.95)) as u32;
        }
        if side < LEAST.0.min(longest) {
            break;
        }
    }
    Err(Why::CannotShrink)
}

/// A PDF with smaller photos in it.
fn paper(file: &[u8], most: u64, far: &Far) -> Result<Vec<u8>, Why> {
    let why = |no: No| match no {
        No::Locked => Why::Protected,
        No::Broken => Why::Damaged,
        No::Stopped => Why::Stopped,
    };
    let pages = look(file).map_err(why)?.pages.len();
    let takes: Vec<Take> = (0..pages).map(|page| Take { page, turns: 0, ink: None }).collect();
    // Without touching the photos first: some are only written in an old way that needs a lot of room.
    for (n, (most_dots, good)) in [(0, 0.0), (2400, 0.8), (1700, 0.72), (1300, 0.65), (1000, 0.55), (750, 0.5)].into_iter().enumerate() {
        let mut new = Builder::new();
        if most_dots > 0 {
            new.swap = Some(Box::new(move |photo| {
                // Its size is what it is in the file. It is not turned, because the page says how it lies.
                (speed_change::paper::inks(photo)? != 4).then_some(())?;
                picture_small(photo, 1, most_dots, good, &|| true).map(|m| (m.bytes, m.wide, m.high))
            }));
        }
        new.add(file, None, &takes, &|| far.at(n as f32 / 6.0)).map_err(why)?;
        let bytes = new.end(&png::zlib);
        if bytes.len() as u64 <= most {
            return if look(&bytes).is_ok_and(|b| b.pages.len() == pages) { Ok(bytes) } else { Err(Why::Damaged) };
        }
    }
    Err(Why::CannotShrink)
}

/// A film or a song, written to `to` and written again if it got too big.
fn play(one: &One, film: &Film, most: u64, to: &Path, far: &Far) -> Result<(), Why> {
    let mut aim = most as f64;
    for turn in 0..4 {
        let recipe = if film.wide > 0 {
            let (wide, high, bits, sound) = plan(film, aim as u64).ok_or(Why::CannotShrink)?;
            Recipe { part: None, seen: Shots::New { wide, high, bits }, heard: if sound == 0 { Sound::Gone } else { Sound::New(sound) } }
        } else {
            let bits = (aim * 8.0 / seconds(film).max(0.1) * 0.98) as u32;
            if bits < 32_000 {
                return Err(Why::CannotShrink);
            }
            Recipe { part: None, seen: Shots::Gone, heard: Sound::Mp3(bits.min(320_000)) }
        };
        if turn > 0 {
            // The one that got too big is ours, from a moment ago.
            std::fs::remove_file(text(to)).map_err(|_| Why::InUse)?;
        }
        film_make(&one.path, to, &recipe, &|part| far.at(part * 0.98)).map_err(film_why)?;
        let size = std::fs::metadata(text(to)).map_err(|_| Why::NotHere)?.len();
        if size <= most {
            return Ok(());
        }
        aim *= (most as f64 / size as f64) * 0.94;
    }
    Err(Why::CannotShrink)
}

/// The job that makes all of them small enough. What fits already goes along as it is, so that all are in one place.
fn job(all: Vec<One>, limit: u64, folder: Path) -> Option<Job> {
    let shares = shares(&all, limit)?;
    let is_small = |n: usize| all[n].size <= shares[n];
    let name = |n: usize| {
        let name = name_of(&all[n].path);
        let end = match all[n].what {
            _ if is_small(n) => return name.to_vec(),
            What::Photo => ".jpg",
            What::Film(_) => ".mp4",
            What::Song(_) => ".mp3",
            _ => ".pdf",
        };
        with_end(name, &if all.len() == 1 { format!(" smaller{end}") } else { end.to_string() })
    };
    let news = (0..all.len()).map(|n| New { from: all[n].path.clone(), into: folder.clone(), name: name(n), dated: true }).collect();
    let folder = (all.len() > 1).then(|| (folder, wide("Small enough")));
    let total: u64 = all.iter().map(|a| a.size).sum();
    let films = Mutex::new(());
    let by = Maker::File(Arc::new(move |n, to: &Path, progress: &Progress| {
        progress.total.store(total, Relaxed);
        let (one, most, far) = (&all[n], shares[n], Far::new(progress, all[n].size));
        let done = match one.what {
            _ if one.size <= most => read_whole(&one.path).map(Some),
            What::Photo => photo(&one.path, &read_whole(&one.path)?, most, &|| progress.goes_on()).map(Some),
            What::Pdf => paper(&read_whole(&one.path)?, most, &far).map(Some),
            What::Film(film) | What::Song(film) => {
                // One at a time, because each of them takes all this PC can do.
                let _one = films.lock().unwrap_or_else(|e| e.into_inner());
                play(one, &film, most, to, &far).map(|()| None)
            }
            What::Other => Err(Why::CannotShrink),
        };
        far.at(1.0);
        done
    }));
    Some(Job::Make { what: news, folder, by })
}

/// The dialog. What is in the files is looked up in the background.
struct Fit {
    known: Arc<Mutex<Option<Vec<One>>>>,
    folder: Path,
    /// The size that was chosen, or none yet.
    pick: Option<usize>,
}

/// The sizes that are of use for something this big: the biggest ones below it.
fn sizes(total: u64) -> std::ops::Range<usize> {
    let end = SIZES.iter().filter(|s| s.0 * 1000 < total).count();
    end.saturating_sub(SHOWN)..end
}

impl Fit {
    /// Mail is what most people want, or else the biggest size there is.
    fn picked(&self, total: u64) -> Option<usize> {
        self.pick.or_else(|| sizes(total).filter(|&n| SIZES[n].0 <= MAIL).last()).or(sizes(total).next())
    }
}

/// "3 photos and 1 film", in the words people use.
fn counted(all: &[One]) -> String {
    let many = |is: fn(&What) -> bool, one: &str| {
        let n = all.iter().filter(|a| is(&a.what)).count();
        (n > 0).then(|| say::many(n, one))
    };
    let parts: Vec<String> = [many(|w| *w == What::Photo, "photo"), many(|w| matches!(w, What::Film(_)), "film"), many(|w| matches!(w, What::Song(_)), "song"), many(|w| *w == What::Pdf, "PDF"), many(|w| *w == What::Other, "other file")].into_iter().flatten().collect();
    match &parts[..] {
        [some @ .., last] if !some.is_empty() => format!("{} and {last}", some.join(", ")),
        all => all.join(""),
    }
}

/// What will come of it, and whether it can be done at all.
fn outlook(all: &[One], limit: u64) -> (String, bool) {
    let total: u64 = all.iter().map(|a| a.size).sum();
    if total <= limit {
        return ("That fits already. Nothing has to get smaller.".into(), false);
    }
    let Some(shares) = shares(all, limit) else {
        return ("What cannot get smaller is too big for this already. A zip or Send to my phone may help.".into(), false);
    };
    let mut words = Vec::new();
    for (one, &share) in all.iter().zip(&shares).filter(|(one, share)| one.size > **share) {
        let name = say::cut(&text(name_of(&one.path)), 40);
        match one.what {
            What::Film(film) => match plan(&film, share) {
                None => return (format!("{name} is {} long. That is too much for this size: nobody could see anything in it. Take a bigger size, or cut a piece out first.", long(film.long.saturating_sub(5_000_000))), false),
                Some((w, h, ..)) if w.min(h) < 360 && film.wide.min(film.high) > w.min(h) => words.push(format!("{name} gets {w} by {h} dots, which is fine on a phone and poor on a big screen.")),
                Some((w, h, ..)) if (w, h) != shrunk((film.wide, film.high), 1.0) => words.push(format!("{name} gets {w} by {h} dots.")),
                Some(_) => words.push(format!("{name} keeps all its {} by {} dots.", film.wide, film.high)),
            },
            What::Song(film) if (share * 8) as f64 / seconds(&film) < 33_000.0 => return (format!("{name} is too long for this size."), false),
            What::Song(film) if (share * 8) as f64 / seconds(&film) < 100_000.0 => words.push(format!("{name} will not sound good any more.")),
            _ => {}
        }
    }
    if words.len() > 3 {
        words = vec![format!("The films get smaller pictures. The smallest gets about {}.", say::size(all.iter().zip(&shares).filter(|(o, _)| matches!(o.what, What::Film(_))).map(|(_, s)| *s).min().unwrap_or(0)))];
    }
    if words.is_empty() && all.iter().any(|a| a.what == What::Pdf) {
        words.push("In a PDF only photos can get smaller. If there are too few of them, it says so and stays as it was.".into());
    }
    (words.join(" "), true)
}

impl Dialog for Fit {
    fn sheet(&self, _: &Files) -> Option<Sheet> {
        let known = self.known.lock().unwrap();
        let close = |text: &str| (text.to_string(), Act::Do(Do::Hide));
        let Some(all) = &*known else {
            return Some(Sheet { which: 26, title: "Make it fit".into(), parts: vec![Part::Words("Looking at what is in it.".into())], buttons: vec![close("Cancel")] });
        };
        let total: u64 = all.iter().map(|a| a.size).sum();
        let title = match &all[..] {
            [one] => format!("Make {} fit", say::cut(&text(name_of(&one.path)), 50)),
            _ => "Make them fit".into(),
        };
        let mut parts = vec![Part::Words(match &all[..] {
            [One { what: What::Film(film) | What::Song(film), .. }] => format!("It is {}, and {} long. How big may it be?", say::size(total), long(film.long.saturating_sub(5_000_000))),
            [_] => format!("It is {}. How big may it be?", say::size(total)),
            _ => format!("{}, {} together. How big may all of them be together?", counted(all), say::size(total)),
        })];
        let Some(pick) = self.picked(total) else {
            parts = vec![Part::Words(format!("{} only {}. That fits almost everywhere already.", if all.len() == 1 { "It is" } else { "Together they are" }, say::size(total)))];
            return Some(Sheet { which: 26, title, parts, buttons: vec![close("Close")] });
        };
        parts.extend(sizes(total).map(|n| Part::one_of(n == pick, format!("Up to {}", say::size(SIZES[n].0 * 1000)), SIZES[n].1, FIRST + n)));
        let (words, can) = outlook(all, SIZES[pick].0 * 1000);
        if !words.is_empty() {
            parts.push(Part::Words(words));
        }
        parts.push(Part::Soft(if all.len() == 1 { "It becomes a new file next to it. This one stays as it is.".into() } else { "They go into a new folder called \u{201c}Small enough\u{201d}. These stay as they are.".into() }));
        let mut buttons = vec![close("Cancel")];
        if can {
            buttons.push(("Make it fit".into(), Act::Do(Do::Tick(0))));
        }
        Some(Sheet { which: 26, title, parts, buttons })
    }

    fn press(&mut self, n: usize, files: &mut Files) -> bool {
        if n >= FIRST {
            self.pick = Some((n - FIRST).min(SIZES.len() - 1));
            return false;
        }
        let Some(all) = self.known.lock().unwrap().take() else { return false };
        let Some(pick) = self.picked(all.iter().map(|a| a.size).sum()) else { return true };
        if let Some(job) = job(all, SIZES[pick].0 * 1000, self.folder.clone()) {
            files.order(job);
        }
        true
    }
}

impl Files {
    pub fn make_it_fit(&mut self, what: Vec<Path>) {
        let Some(folder) = what.first().and_then(|p| parent(p)).map(|p| p.to_vec()) else { return };
        let (known, bell) = (Arc::new(Mutex::new(None)), self.window.bell());
        let into = known.clone();
        std::thread::spawn(move || {
            let all = what.into_iter().map(look_at).collect();
            *into.lock().unwrap() = Some(all);
            bell.ring();
        });
        self.open_talk(Talk::Own(Box::new(Fit { known, folder, pick: None })));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(name: &str, size: u64, what: What) -> One {
        One { path: wide(name), size, what }
    }
    fn film(wide: u32, high: u32, seconds: u64) -> Film {
        Film { wide, high, long: seconds * 10_000_000, sound: true, rate: 30.0, reads: true, keeps: true, bits: 0 }
    }

    #[test]
    fn everybody_gets_a_share() {
        let photos: Vec<One> = [4, 5, 1].map(|mb| one("a.jpg", mb * MB, What::Photo)).into();
        assert_eq!(shares(&photos, 20 * MB).unwrap(), [4 * MB, 5 * MB, MB]);
        // The small one stays as it is, and the others share the rest.
        assert_eq!(shares(&photos, 5 * MB).unwrap(), [2 * MB, 2 * MB, MB]);
        let other = [one("a.jpg", 4 * MB, What::Photo), one("b.docx", 3 * MB, What::Other)];
        assert_eq!(shares(&other, 5 * MB).unwrap(), [2 * MB, 3 * MB]);
        assert_eq!(shares(&other, 2 * MB), None);
        let mixed = [one("a.mp4", 400 * MB, What::Film(film(1920, 1080, 60))), one("a.jpg", 4 * MB, What::Photo)];
        let got = shares(&mixed, 14 * MB).unwrap();
        assert!(got[0] > 10 * MB && got[1] > MB && got.iter().sum::<u64>() <= 14 * MB, "{got:?}");
    }

    #[test]
    fn only_sizes_of_use() {
        let shown = |mb: u64| sizes(mb * MB).map(|n| SIZES[n].0).collect::<Vec<_>>();
        assert_eq!((shown(3), shown(22)), (vec![500, 1000, 2000], vec![1000, 2000, 5000, 10_000, 14_000]));
        assert_eq!((shown(400), sizes(400_000).len()), (vec![5000, 10_000, 14_000, 50_000, 100_000], 0));
        let fit = Fit { known: Arc::default(), folder: Vec::new(), pick: None };
        let first = |mb: u64| fit.picked(mb * MB).map(|n| SIZES[n].0);
        assert_eq!((first(3), first(22), first(400)), (Some(2000), Some(14_000), Some(14_000)));
    }

    #[test]
    fn how_a_film_gets_small() {
        // A minute in 14 MB is still sharp, five of them are small, and two hours are nothing any more.
        let (wide, high, bits, sound) = plan(&film(1920, 1080, 60), 14 * MB).unwrap();
        assert!(high >= 600 && wide * 9 == high * 16 && bits > 1_400_000 && sound == 128_000, "{wide} {high} {bits}");
        let (_, high, ..) = plan(&film(1920, 1080, 300), 14 * MB).unwrap();
        assert!((200..=360).contains(&high), "{high}");
        assert_eq!(plan(&film(1920, 1080, 7200), 14 * MB), None);
        // It never gets bigger than it was.
        assert_eq!(plan(&film(640, 360, 5), 14 * MB).map(|p| (p.0, p.1)), Some((640, 360)));
        let (wide, high, ..) = plan(&film(1080, 1920, 60), 14 * MB).unwrap();
        assert!(high > wide && wide * 16 == high * 9, "{wide} {high}");
    }

    /// A picture in which every few dots are of another colour.
    fn busy(wide: u32, high: u32) -> Vec<u8> {
        let mut dice = 7u32;
        let mut colours = vec![0u32; (wide / 4 * (high / 4)) as usize];
        colours.iter_mut().for_each(|c| {
            dice = dice.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            *c = dice >> 8;
        });
        let mut bmp = [b"BM".to_vec(), (54 + wide * high * 4).to_le_bytes().to_vec(), vec![0; 4], 54u32.to_le_bytes().to_vec(), 40u32.to_le_bytes().to_vec(), wide.to_le_bytes().to_vec(), high.to_le_bytes().to_vec(), vec![1, 0, 32, 0], vec![0; 24]].concat();
        (0..high).for_each(|y| (0..wide).for_each(|x| bmp.extend((colours[(y / 4 * (wide / 4) + x / 4) as usize] | 0xFF00_0000).to_le_bytes())));
        speed_window::picture_as(&bmp, 0, speed_window::Shape::Jpg, 1, &|| true).unwrap().bytes
    }

    #[test]
    fn a_gray_page_stays_gray() {
        // A gray PNG, by hand: the size, 8 bits, only gray.
        let (wide, high) = (1600u32, 1200u32);
        let mut dice = 3u32;
        let raw: Vec<u8> = (0..high).flat_map(|_| {
            std::iter::once(0).chain((0..wide).map(|_| {
                dice = dice.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (dice >> 24) as u8
            }).collect::<Vec<_>>())
        }).collect();
        let mut gray = b"\x89PNG\r\n\x1a\n".to_vec();
        png::part(&mut gray, b"IHDR", &[&wide.to_be_bytes()[..], &high.to_be_bytes(), &[8, 0, 0, 0, 0]].concat());
        png::part(&mut gray, b"IDAT", &png::zlib(&raw));
        png::part(&mut gray, b"IEND", &[]);
        let gray = speed_window::picture_as(&gray, 0, speed_window::Shape::Jpg, 1, &|| true).unwrap().bytes;
        let leaf = |bytes: Vec<u8>| speed_change::paper::Leaf { bytes, wide, high, up: 1, colours: Vec::new() };
        let mut leaves = vec![leaf(gray), leaf(busy(wide, high))].into_iter();
        let file = speed_change::paper::pages_of(|| leaves.next().map(Ok::<_, Why>)).unwrap();
        let inks = |file: &[u8]| -> Vec<u8> { (0..file.len() - 3).filter(|&n| file[n..n + 3] == [0xFF, 0xD8, 0xFF]).filter_map(|n| speed_change::paper::inks(&file[n..])).collect() };
        let progress = Progress::default();
        let small = paper(&file, file.len() as u64 / 3, &Far::new(&progress, 1000)).unwrap();
        assert_eq!((inks(&file), inks(&small)), (vec![1, 3], vec![1, 3]));
        assert!(small.len() * 3 <= file.len() && !small.windows(12).any(|w| w == b"/Width 1600 "));
        // Without a photo in it, there is nothing to take off.
        assert_eq!(paper(&file, 2000, &Far::new(&progress, 1000)), Err(Why::CannotShrink));
        assert_eq!(paper(b"%PDF-1.7 nothing", 2000, &Far::new(&progress, 1000)), Err(Why::Damaged));
    }

    #[test]
    fn it_really_fits() {
        // With this set, what was made stays, to look at.
        let kept = std::env::var("FITS").ok();
        let room = kept.clone().map_or_else(|| std::env::temp_dir().join(format!("speed fits {}", std::process::id())), std::path::PathBuf::from);
        std::fs::create_dir_all(&room).unwrap();
        let at = |name: &str| wide(&room.join(name).to_string_lossy());
        std::fs::write(room.join("holiday.jpg"), busy(2400, 1600)).unwrap();
        std::fs::write(room.join("letter.docx"), vec![7u8; 100_000]).unwrap();
        let leaf = speed_change::paper::Leaf { bytes: busy(2000, 2800), wide: 2000, high: 2800, up: 1, colours: Vec::new() };
        let mut leaves = vec![leaf].into_iter();
        std::fs::write(room.join("scan.pdf"), speed_change::paper::pages_of(|| leaves.next().map(Ok::<_, Why>)).unwrap()).unwrap();
        speed_window::film_made_up(&at("beach.mp4"), (1280, 720), 250, 20_000_000, 0, 0, true).unwrap();
        let names = ["holiday.jpg", "letter.docx", "scan.pdf", "beach.mp4"];
        let all: Vec<One> = names.iter().map(|n| look_at(at(n))).collect();
        println!("{:?}", all.iter().map(|a| (a.size, a.what)).collect::<Vec<_>>());
        let limit = 5 * MB;
        let progress = Progress::default();
        let done = speed_change::run(&job(all.clone(), limit, at("").to_vec()).unwrap(), &speed_change::Rules::of_this_pc(), &progress);
        assert_eq!(done.troubles, []);
        let made: Vec<(String, u64)> = ["holiday.jpg", "letter.docx", "scan.pdf", "beach.mp4"].iter().map(|n| (n.to_string(), std::fs::metadata(room.join("Small enough").join(n)).unwrap().len())).collect();
        println!("{made:?} {:?}", progress.done);
        let sum: u64 = made.iter().map(|m| m.1).sum();
        assert!(sum <= limit && sum > limit * 6 / 10 && made[1].1 == 100_000);
        assert_eq!(progress.done.load(Relaxed), progress.total.load(Relaxed));
        assert_eq!(look(&std::fs::read(room.join("Small enough/scan.pdf")).unwrap()).unwrap().pages.len(), 1);
        // One alone gets its place next to the old one. And a film for which there is no room says so.
        let done = speed_change::run(&job(vec![all[3].clone()], 2 * MB, at("").to_vec()).unwrap(), &speed_change::Rules::of_this_pc(), &Progress::default());
        assert_eq!(done.troubles, []);
        assert!(std::fs::metadata(room.join("beach smaller.mp4")).unwrap().len() <= 2 * MB);
        let done = speed_change::run(&job(vec![all[3].clone()], 100_000, at("").to_vec()).unwrap(), &speed_change::Rules::of_this_pc(), &Progress::default());
        assert_eq!((done.steps.len(), done.troubles[0].why), (0, Why::CannotShrink));
        // Only what was asked for is there, and nothing half done.
        assert_eq!(std::fs::read_dir(&room).unwrap().count(), 6);
        if kept.is_none() {
            let _ = std::fs::remove_dir_all(&room);
        }
    }
}
