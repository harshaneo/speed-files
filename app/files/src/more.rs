//! What other apps and Windows add to a right click. A helper asks for it, which is this program once more without a window.
//! It tells what there is, waits for a number, does that one, and is gone.

use speed_change::Path;
use speed_window::{Bell, Extra, extras_of, let_in_front};
use std::ffi::OsString;
use std::io::{BufRead, BufReader, Write};
use std::os::windows::ffi::OsStringExt;
use std::os::windows::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

/// The first word for a helper. No path looks like this.
pub const WORD: &str = "--more-from-windows";
const NO_WINDOW: u32 = 0x0800_0000;
/// A way to start a program has room for so many letters, less what we need ourselves.
const ROOM: usize = 30_000;

#[derive(Default)]
pub struct More {
    child: Option<Child>,
    /// None as long as the helper has not answered.
    found: Arc<Mutex<Option<Vec<Extra>>>>,
}

impl More {
    /// Starts asking about these. The bell rings when the answer is there. False if they are too many.
    pub fn ask(&mut self, what: &[Path], bell: Bell) -> bool {
        self.leave();
        if what.iter().map(|p| p.len() + 3).sum::<usize>() > ROOM {
            return false;
        }
        let Ok(program) = std::env::current_exe() else { return false };
        let words = what.iter().map(|p| OsString::from_wide(p));
        let Ok(mut child) = Command::new(program).arg(WORD).args(words).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).creation_flags(NO_WINDOW).spawn() else { return false };
        self.found = Arc::default();
        let found = self.found.clone();
        if let Some(out) = child.stdout.take() {
            std::thread::spawn(move || {
                let mut all = Vec::new();
                for line in BufReader::new(out).lines().map_while(Result::ok) {
                    if line == "end" {
                        break;
                    }
                    all.extend(from_line(&line));
                }
                *found.lock().unwrap() = Some(all);
                bell.ring();
            });
        }
        self.child = Some(child);
        true
    }

    pub fn is_asking(&self) -> bool {
        self.child.is_some()
    }

    pub fn found(&self) -> Option<Vec<Extra>> {
        self.found.lock().unwrap().clone()
    }

    /// Has the helper do one of them.
    pub fn choose(&mut self, n: usize) -> bool {
        let Some(mut child) = self.child.take() else { return false };
        let_in_front(child.id());
        let told = child.stdin.take().is_some_and(|mut to| writeln!(to, "{n}").is_ok());
        // Somebody has to notice when it is done.
        std::thread::spawn(move || child.wait());
        told
    }

    /// Nothing was chosen. The helper has only looked so far, so it can stop at any moment.
    pub fn leave(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            std::thread::spawn(move || child.wait());
        }
    }
}

impl Drop for More {
    fn drop(&mut self) {
        self.leave();
    }
}

fn to_line(extra: &Extra) -> String {
    let inside = extra.inside.map_or(String::new(), |n| n.to_string());
    format!("{inside}\t{}\t{}", extra.opens as u8, extra.text.replace(['\n', '\r', '\t'], " "))
}

fn from_line(line: &str) -> Option<Extra> {
    let mut parts = line.splitn(3, '\t');
    let (inside, opens, text) = (parts.next()?, parts.next()?, parts.next()?);
    Some(Extra { inside: inside.parse().ok(), opens: opens == "1", text: text.into() })
}

/// All the helper does.
pub fn help(what: Vec<Path>) {
    extras_of(&what, |all| {
        let mut out = std::io::stdout();
        let text: String = all.iter().map(|e| to_line(e) + "\n").collect();
        out.write_all((text + "end\n").as_bytes()).and_then(|()| out.flush()).ok()?;
        let mut answer = String::new();
        std::io::stdin().read_line(&mut answer).ok()?;
        answer.trim().parse().ok()
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_there_and_back() {
        for extra in [Extra { text: "Scan with Defender".into(), inside: None, opens: false }, Extra { text: "Pack to \"a\"".into(), inside: Some(3), opens: true }] {
            assert_eq!(from_line(&to_line(&extra)), Some(extra));
        }
        assert_eq!(from_line("nonsense"), None);
    }
}
