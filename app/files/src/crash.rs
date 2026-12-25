//! If the app breaks, a short note of where is kept next to the look and the tabs, so that it can be mended. The note
//! stays on this PC, and it never holds the name or the words of a file.

use crate::kept;
use speed_base::windows::{local, now};
use speed_window::when_it_breaks;
use std::sync::Mutex;

const FILE: &str = "Speed Files crash.txt";
const HEAD: &str = "Speed Files writes here where in its code something went wrong. This stays on your PC and holds no names of your files.\r\nIf you report a problem, copying these lines into the report helps a lot.\r\n";
/// When there is more than this, it starts anew.
const MOST: usize = 16 * 1024;
/// One start of the app writes no more notes than this. The first ones say the most.
const NOTES: usize = 20;

/// How the messages begin that come from the code alone. Any other could hold a piece of a name, so it is left out.
const HARMLESS: [&str; 9] = [
    "index out of bounds: the len is ",
    "range ",
    "slice index ",
    "attempt to ",
    "called `Option::unwrap()` on a `None` value",
    "RefCell already ",
    "already ",
    "panic in a function that cannot unwind",
    "finding stopped half way",
];

pub fn watch() {
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |what| {
        let at = what.location().map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column())).unwrap_or_default();
        let words = what.payload_as_str().unwrap_or_default();
        let harmless = HARMLESS.iter().any(|h| words.starts_with(h));
        note(&format!("{at}, {}", if harmless { words } else { "the message is left out, it could hold a name" }));
        before(what);
    }));
    when_it_breaks(note);
}

fn note(what: &str) {
    static WRITTEN: Mutex<usize> = Mutex::new(0);
    let mut written = WRITTEN.lock().unwrap_or_else(|broken| broken.into_inner());
    if *written == NOTES {
        return;
    }
    *written += 1;
    let t = local(now());
    let mut all = kept::read(FILE).filter(|old| old.len() < MOST).unwrap_or_else(|| HEAD.into());
    all.extend(format!("\r\nVersion {}, {}-{:02}-{:02} {:02}:{:02}\r\n{what}\r\n", env!("CARGO_PKG_VERSION"), t.year, t.month, t.day, t.hour, t.minute).as_bytes());
    // If it cannot be kept, there is nobody left to tell.
    kept::write(FILE, &all);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs itself once more as a program of its own, with its own place to keep things, and lets that one break.
    #[test]
    fn a_note_without_names() {
        if std::env::var_os("SPEED_TEST_BREAK").is_some() {
            watch();
            let name = String::from("sécret plan.txt");
            let _ = std::thread::spawn(move || name[..2].len()).join();
            for _ in 0..NOTES + 5 {
                let _ = std::thread::spawn(|| [1, 2, 3][std::env::args().count() + 90]).join();
            }
            return;
        }
        let place = std::env::temp_dir().join(format!("speed files crash {}", std::process::id()));
        let run = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "crash::tests::a_note_without_names"])
            .env("SPEED_TEST_BREAK", "1")
            .env("LOCALAPPDATA", &place)
            .output()
            .unwrap();
        let text = std::fs::read_to_string(place.join("speed.exe").join(FILE)).unwrap_or_default();
        let _ = std::fs::remove_dir_all(&place);
        assert!(run.status.success());
        assert!(text.starts_with(HEAD) && text.contains("crash.rs:") && text.contains("index out of bounds: the len is 3"), "{text}");
        assert!(text.contains("it could hold a name") && !text.contains("cret"), "{text}");
        assert_eq!(text.matches("Version ").count(), NOTES);
    }
}
