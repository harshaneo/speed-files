//! The number that belongs to exactly one file (SHA-256). Many websites show it next to a download, so that people can see
//! whether what arrived is what was sent. Whoever copied that number is told whether it is the same.

use speed_base::windows::Hasher;
use speed_change::Path;
use speed_window::Bell;
use std::ffi::OsString;
use std::io::Read;
use std::os::windows::ffi::OsStringExt;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Default)]
pub struct Far {
    pub done: u64,
    pub total: u64,
    /// The number, or that it could not be read.
    pub found: Option<Option<String>>,
}

pub struct Number {
    pub path: Path,
    /// What kind of number: 256 as a rule, or the kind that was copied.
    pub kind: u32,
    /// The one on the clipboard.
    pub copied: Option<String>,
    far: Arc<Mutex<Far>>,
    stop: Arc<AtomicBool>,
}

/// Nobody waits for it any more once the dialog is closed.
impl Drop for Number {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
    }
}

/// How each kind is written, by how many letters it has.
const KINDS: [(usize, u32, &str); 4] = [(32, 5, "MD5"), (64, 256, "SHA-256"), (96, 384, "SHA-384"), (128, 512, "SHA-512")];

/// The first such number in a text, and its kind. Often there is a name before or after it.
pub fn in_text(text: &str) -> Option<(String, u32)> {
    text.split(|c: char| !c.is_ascii_alphanumeric()).find_map(|word| {
        let kind = KINDS.iter().find(|k| k.0 == word.len() && word.bytes().all(|b| b.is_ascii_hexdigit()))?;
        Some((word.to_ascii_lowercase(), kind.1))
    })
}

impl Number {
    pub fn start(path: Path, copied: &str, bell: Bell) -> Number {
        let copied = in_text(copied);
        let number = Number { path, kind: copied.as_ref().map_or(256, |c| c.1), copied: copied.map(|c| c.0), far: Arc::default(), stop: Arc::default() };
        let (path, kind, far, stop) = (number.path.clone(), number.kind, number.far.clone(), number.stop.clone());
        std::thread::spawn(move || {
            let found = work_out(&path, kind, &far, &stop, || bell.ring());
            far.lock().unwrap().found = Some(found);
            bell.ring();
        });
        number
    }

    pub fn far(&self) -> Far {
        self.far.lock().unwrap().clone()
    }

    pub fn name(&self) -> &'static str {
        KINDS.iter().find(|k| k.1 == self.kind).map_or("", |k| k.2)
    }
}

fn work_out(path: &[u16], kind: u32, far: &Mutex<Far>, stop: &AtomicBool, tell: impl Fn()) -> Option<String> {
    let mut file = std::fs::File::open(std::path::PathBuf::from(OsString::from_wide(path))).ok()?;
    far.lock().unwrap().total = file.metadata().ok()?.len();
    let mut hasher = Hasher::new(kind)?;
    let mut some = vec![0; 1 << 20];
    let mut told = Instant::now();
    loop {
        let n = file.read(&mut some).ok()?;
        if n == 0 {
            break;
        }
        if stop.load(Relaxed) || !hasher.add(&some[..n]) {
            return None;
        }
        far.lock().unwrap().done += n as u64;
        if told.elapsed() > Duration::from_millis(100) {
            told = Instant::now();
            tell();
        }
    }
    Some(hasher.end()?.iter().map(|b| format!("{b:02x}")).collect())
}

/// The usual number of a file, without telling how far it is.
pub fn sum_of(path: &[u16], stop: &AtomicBool) -> Option<String> {
    work_out(path, 256, &Mutex::default(), stop, || {})
}

/// In groups of eight, which is much easier to compare by eye.
pub fn in_groups(number: &str) -> String {
    number.as_bytes().chunks(8).map(|c| std::str::from_utf8(c).unwrap_or_default()).collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_of_files() {
        let file = std::env::temp_dir().join(format!("speed-files-test-number-{}.txt", std::process::id()));
        std::fs::write(&file, "abc").unwrap();
        let path = crate::wide(file.to_str().unwrap());
        let of = |kind| work_out(&path, kind, &Mutex::default(), &AtomicBool::new(false), || {});
        // As the ones who thought of it say it must be.
        let sha = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert_eq!((of(256).as_deref(), of(5).as_deref()), (Some(sha), Some("900150983cd24fb0d6963f7d28e17f72")));
        std::fs::remove_file(&file).unwrap();
        assert_eq!(of(256), None);
        assert_eq!(in_text(&format!("SHA256: {} *setup.exe", sha.to_uppercase())), Some((sha.into(), 256)));
        assert_eq!((in_text("a phone number 0771234567"), in_text(&sha[1..])), (None, None));
        assert_eq!(in_groups("0123456789abcdef0"), "01234567 89abcdef 0");
    }
}
