//! Turning pictures into another kind of file: as JPG for everybody, as PNG, or as a PDF with a page for each. What they
//! are made of stays as it is.

use crate::Files;
use crate::hands::text;
use crate::kinds::{Kind, kind};
use speed_base::windows::sort_key;
use speed_change::paper::{Leaf, inks, pages_of};
use speed_change::{Job, Maker, New, Path, Progress, Why, name_of, names, notes, parent, read_whole};
use speed_window::{Made, Recipe, Shape, Shots, Sound, picture_about, picture_as, wide};
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;

/// More than this do not become one PDF: all of it has to fit into memory.
const MOST: u64 = 1 << 30;
pub const MANY: usize = 500;

/// What a picture can become.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Into {
    Jpg,
    Png,
    Pdf,
    /// Only the sound of a film or a song.
    Mp3,
}

/// How good that is, in bits a second. Hardly anybody hears a difference to more.
pub const MP3: u32 = 256_000;

/// A film, or a song that is something else so far.
pub fn can_be_mp3(name: &[u16]) -> bool {
    matches!(kind(&text(name)), Kind::Video | Kind::Music) && !matches!(&end_of(name)[..], "mp3" | "mid")
}

/// The end of a name in small letters.
fn end_of(name: &[u16]) -> String {
    text(&name[names::ending_at(name, false)..]).trim_start_matches('.').to_lowercase()
}

/// What Windows can read, with or without something from its shop.
pub fn is_picture(name: &[u16]) -> bool {
    matches!(&end_of(name)[..], "jpg" | "jpeg" | "jpe" | "jfif" | "png" | "webp" | "heic" | "heif" | "avif" | "bmp" | "gif" | "tif" | "tiff" | "jxr")
}

/// What these can become that they are not already.
pub fn ways(what: &[Path]) -> Vec<Into> {
    if what.iter().all(|p| can_be_mp3(name_of(p))) {
        return vec![Into::Mp3];
    }
    let ends: Vec<String> = what.iter().map(|p| end_of(name_of(p))).collect();
    let not = |all: &[&str]| ends.iter().any(|e| !all.contains(&&e[..]));
    [(Into::Jpg, not(&["jpg", "jpeg", "jpe", "jfif"])), (Into::Png, not(&["png"])), (Into::Pdf, true)].into_iter().filter(|w| w.1).map(|w| w.0).collect()
}

pub fn with_end(name: &[u16], end: &str) -> Path {
    [&name[..names::ending_at(name, false)], &wide(end)].concat()
}

/// Why Windows could not read it.
pub fn unread(path: &[u16]) -> Why {
    match &end_of(name_of(path))[..] {
        "heic" | "heif" => Why::FromShop("the HEVC Video Extensions"),
        "avif" => Why::FromShop("the free AV1 Video Extension"),
        // One dot, which every Windows can read that can read this kind at all.
        "webp" if picture_about(b"RIFF\x22\0\0\0WEBPVP8 \x16\0\0\0\x30\x01\0\x9D\x01\x2A\x01\0\x01\0\x0E\xC0\xFE\x25\xA4\0\x03\x70\0\0\0\0").is_none() => Why::FromShop("the free WebP Image Extensions"),
        _ => Why::CannotRead,
    }
}

/// The same photo as another kind of file, with the notes of the camera.
fn one(path: &[u16], shape: Shape, progress: &Progress) -> Result<Vec<u8>, Why> {
    let file = read_whole(path)?;
    let go_on = || !progress.stop.load(Relaxed);
    let made = picture_as(&file, 0, shape, notes::up_of(&file), &go_on).ok_or_else(|| if go_on() { unread(path) } else { Why::Stopped })?;
    Ok(match notes::notes_of(&file) {
        Some(notes) => notes::with_notes(made.bytes, &notes, made.wide, made.high),
        None => made.bytes,
    })
}

/// The pages for one file. Mostly it is one, but a scan can have more.
fn leaves(path: &[u16], go_on: &dyn Fn() -> bool) -> Result<Vec<Leaf>, Why> {
    let file = read_whole(path)?;
    let no = || if go_on() { unread(path) } else { Why::Stopped };
    let about = picture_about(&file).ok_or_else(no)?;
    let up = notes::up_of(&file);
    let leaf = |m: Made, up| Leaf { bytes: m.bytes, wide: m.wide, high: m.high, up, colours: m.colours };
    // A JPEG goes in as it is, except those with four inks for printing.
    if matches!(inks(&file), Some(1 | 3)) {
        return Ok(vec![leaf(Made { bytes: file, ..about }, up)]);
    }
    let end = end_of(name_of(path));
    // What was a photo before stays one. Everything else is drawn or written, and stays exact.
    let shape = if matches!(&end[..], "heic" | "heif" | "avif" | "webp" | "jpg" | "jpeg" | "jpe" | "jfif") { Shape::Jpg } else { Shape::Paper };
    let pages = if matches!(&end[..], "tif" | "tiff") { about.pages.max(1) } else { 1 };
    (0..pages).map(|n| picture_as(&file, n, shape, up, go_on).map(|m| leaf(m, 1)).ok_or_else(no)).collect()
}

/// As a person would sort them: 2 before 10.
pub fn by_name(what: &mut [Path]) {
    what.sort_by_cached_key(|p| {
        let mut key = Vec::new();
        sort_key(name_of(p), &mut key);
        key
    });
}

impl Files {
    pub fn turn_into(&mut self, mut what: Vec<Path>, into: Into) {
        if into == Into::Mp3 {
            what.retain(|p| can_be_mp3(name_of(p)));
            let news = what.iter().map(|p| New { from: p.clone(), into: parent(p).unwrap_or(p).to_vec(), name: with_end(name_of(p), ".mp3"), dated: true }).collect();
            return self.order(crate::trim::film_job(news, Recipe { part: None, seen: Shots::Gone, heard: Sound::Mp3(MP3) }));
        }
        what.retain(|p| is_picture(name_of(p)));
        let Some(first) = what.first().cloned() else { return };
        let folder = parent(&first).unwrap_or(&first).to_vec();
        if into != Into::Pdf {
            let (end, shape) = if into == Into::Jpg { (".jpg", Shape::Jpg) } else { (".png", Shape::Png) };
            // Those that are of this kind already are left out.
            what.retain(|p| ways(std::slice::from_ref(p)).contains(&into));
            let news = what.iter().map(|p| New { from: p.clone(), into: parent(p).unwrap_or(p).to_vec(), name: with_end(name_of(p), end), dated: true }).collect();
            let by = Maker::Bytes(Arc::new(move |n, progress: &Progress| one(&what[n], shape, progress)));
            return self.order(Job::Make { what: news, folder: None, by });
        }
        let size: u64 = what.iter().filter_map(|p| std::fs::metadata(text(p)).ok()).map(|m| m.len()).sum();
        if size > MOST {
            return self.tell("That is too much for one PDF. Pick fewer photos, up to 1 GB together.");
        }
        by_name(&mut what);
        let name = if what.len() == 1 { with_end(name_of(&first), ".pdf") } else { wide("Photos.pdf") };
        let new = New { from: what[0].clone(), into: folder, name, dated: false };
        let by = Maker::Bytes(Arc::new(move |_, progress: &Progress| {
            let go_on = || !progress.stop.load(Relaxed);
            let (mut rest, mut ready) = (what.iter(), Vec::new().into_iter());
            pages_of(|| {
                loop {
                    if let Some(leaf) = ready.next() {
                        return Some(Ok(leaf));
                    }
                    match leaves(rest.next()?, &go_on) {
                        Ok(more) => ready = more.into_iter(),
                        Err(why) => return Some(Err(why)),
                    }
                }
            })
        }));
        self.order(Job::Make { what: vec![new], folder: None, by });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_they_can_become() {
        let all = |names: &[&str]| ways(&names.iter().map(|n| wide(&format!(r"C:\a\{n}"))).collect::<Vec<_>>());
        assert_eq!(all(&["a.JPG", "b.jpeg"]), [Into::Png, Into::Pdf]);
        assert_eq!(all(&["a.jpg", "b.png"]), [Into::Jpg, Into::Png, Into::Pdf]);
        assert_eq!(all(&["a.heic"]), [Into::Jpg, Into::Png, Into::Pdf]);
        assert!(is_picture(&wide("a.b.WebP")) && !is_picture(&wide("webp")) && !is_picture(&wide("a.txt")));
        assert_eq!(with_end(&wide("my.photo.heic"), ".jpg"), wide("my.photo.jpg"));
    }
}
