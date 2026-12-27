//! "Send to my phone". This PC shows a square code, the phone's camera opens it, and the phone's own browser loads the
//! files over the Wi-Fi at home. Nothing goes through the internet, and the phone needs no app.
//!
//! For that this program answers like a very small web server, only while the dialog is open, only at the address of
//! this PC in its own network, and only for the picked files. The address has a secret in it that nobody can guess.

use crate::hands::{Do, is_trying, text};
use crate::talk::{Dialog, Part, Sheet, Talk};
use crate::{Act, Files, say, squares};
use speed_change::{Path, name_of};
use std::collections::HashSet;
use std::ffi::OsString;
use std::fs::File;
use std::io::{ErrorKind, Read, Seek, SeekFrom, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, ToSocketAddrs, UdpSocket};
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const SEND: &str = "Send to my phone";
/// More would be a list nobody presses through on a phone.
const MOST: usize = 500;
/// A phone asks for a few things at once. More at once is somebody else.
const AT_ONCE: usize = 12;
const OTHER: usize = 0;

struct One {
    path: PathBuf,
    name: String,
    size: u64,
}

#[derive(Default)]
struct State {
    /// The phone opened the page.
    came: bool,
    /// Which files it has, and how far the newest one is: which, how much of it, and whether it still goes on.
    has: HashSet<usize>,
    going: Option<(usize, u64)>,
}

struct Sender {
    files: Vec<One>,
    secret: String,
    state: Mutex<State>,
    stop: AtomicBool,
    now: AtomicUsize,
    tell: Box<dyn Fn() + Send + Sync>,
}

/// The addresses this PC has in networks at home, the likeliest first.
fn addresses() -> Vec<Ipv4Addr> {
    let mut all = Vec::new();
    // Windows says which way it would go. Nothing is sent for that, and nobody has the address 192.0.2.1.
    if let Ok(way) = UdpSocket::bind("0.0.0.0:0")
        && way.connect("192.0.2.1:9").is_ok()
        && let Ok(SocketAddr::V4(own)) = way.local_addr()
    {
        all.push(*own.ip());
    }
    let name = std::env::var("COMPUTERNAME").unwrap_or_default();
    all.extend((name.as_str(), 0).to_socket_addrs().into_iter().flatten().filter_map(|a| if let IpAddr::V4(v4) = a.ip() { Some(v4) } else { None }));
    // Only what cannot be reached from the internet.
    let mut seen = HashSet::new();
    all.retain(|a| a.is_private() && seen.insert(*a));
    all
}

/// Twelve letters and digits by chance, without those that look alike.
fn secret() -> String {
    use std::hash::{BuildHasher, Hasher};
    const LETTERS: &[u8; 32] = b"abcdefghijkmnpqrstuvwxyz23456789";
    let chance = std::collections::hash_map::RandomState::new().build_hasher().finish();
    (0..12).map(|n| LETTERS[(chance >> (n * 5) & 31) as usize] as char).collect()
}

fn escape(text: &str) -> String {
    text.chars().map(|c| match c {
        '&' => "&amp;".into(),
        '<' => "&lt;".into(),
        '>' => "&gt;".into(),
        '"' => "&quot;".into(),
        '\'' => "&#39;".into(),
        c => c.to_string(),
    }).collect()
}

/// A name as it can stand in an address.
fn percent(text: &str) -> String {
    text.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

/// What a phone can show by itself. Everything else is only saved: a page among the files must not run as if it were ours.
fn kind(name: &str) -> Option<&'static str> {
    let end = name.rsplit_once('.')?.1.to_ascii_lowercase();
    Some(match &end[..] {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "heic" => "image/heic",
        "mp4" | "m4v" => "video/mp4",
        "mov" => "video/quicktime",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "wav" => "audio/wav",
        "pdf" => "application/pdf",
        "txt" => "text/plain; charset=utf-8",
        _ => return None,
    })
}

/// The part of a file that is asked for, from and to before. None if there is no such part.
fn part(asked: Option<&str>, size: u64) -> Option<(u64, u64)> {
    let Some((from, to)) = asked.and_then(|a| a.trim().strip_prefix("bytes=")).filter(|a| !a.contains(',')).and_then(|a| a.split_once('-')) else { return Some((0, size)) };
    let (from, to) = match (from.trim().parse::<u64>(), to.trim().parse::<u64>()) {
        (Ok(from), Ok(to)) => (from, to.saturating_add(1).min(size)),
        (Ok(from), Err(_)) => (from, size),
        (Err(_), Ok(last)) => (size.saturating_sub(last), size),
        _ => return Some((0, size)),
    };
    (from < to).then_some((from, to))
}

const LOOK: &str = "*{box-sizing:border-box}body{margin:0;background:#000;color:#fff;font:17px/1.4 system-ui,sans-serif}header{background:#1466f5;padding:20px 18px}h1{margin:0;font-size:26px;font-weight:600}p{margin:6px 0 0}main{padding:0 18px 30px}li{display:flex;gap:14px;align-items:center;border-bottom:2px solid #1d3b78;padding:12px 0}ul{list-style:none;margin:0;padding:0}.n{flex:1;min-width:0;overflow-wrap:anywhere;color:#fff;text-decoration:none}.n small{display:block;color:#a9c4ff;font-size:14px}.s,button{flex:none;background:#ffc61a;color:#000;border:0;border-radius:0;font:600 17px system-ui,sans-serif;padding:12px 18px;text-decoration:none}button{width:100%;margin:18px 0 6px}";

impl Sender {
    fn page(&self) -> String {
        let all: u64 = self.files.iter().map(|f| f.size).sum();
        let mut rows = String::new();
        for (n, f) in self.files.iter().enumerate() {
            let at = format!("{n}/{}", percent(name_of_text(&f.name)));
            let name = format!("{}<small>{}</small>", escape(&f.name.replace('\\', " / ")), say::size(f.size));
            let name = if kind(&f.name).is_some() { format!("<a class=n href=\"{at}\">{name}</a>") } else { format!("<span class=n>{name}</span>") };
            rows += &format!("<li>{name}<a class=s href=\"{at}?save\" download>Save</a></li>");
        }
        // Phones ask once whether a page may save several files. Then they come one after the other.
        let every = if self.files.len() > 1 { "<button id=all>Save all</button><script>document.getElementById('all').onclick=function(){var s=document.querySelectorAll('.s'),i=0;(function f(){if(i<s.length){s[i++].click();setTimeout(f,900)}})()}</script>" } else { "" };
        format!("<!doctype html><html lang=en><meta charset=utf-8><meta name=viewport content=\"width=device-width,initial-scale=1\"><title>From your PC</title><style>{LOOK}</style><header><h1>From your PC</h1><p>{}, {}. Keep the window on the PC open until you have them.</p></header><main>{every}<ul>{rows}</ul></main></html>", say::many(self.files.len(), "file"), say::size(all))
    }

    fn answer(&self, mut to: TcpStream) -> std::io::Result<()> {
        to.set_nonblocking(false)?;
        to.set_read_timeout(Some(Duration::from_secs(8)))?;
        to.set_write_timeout(Some(Duration::from_secs(30)))?;
        let (mut head, mut some) = (Vec::new(), [0u8; 2048]);
        let since = Instant::now();
        while !head.windows(4).any(|w| w == b"\r\n\r\n") {
            let n = to.read(&mut some)?;
            if n == 0 || head.len() > 16_000 || since.elapsed() > Duration::from_secs(10) {
                return Ok(());
            }
            head.extend(&some[..n]);
        }
        let head = String::from_utf8_lossy(&head).into_owned();
        let mut lines = head.split("\r\n");
        let mut first = lines.next().unwrap_or_default().split(' ');
        let (way, address) = (first.next().unwrap_or_default(), first.next().unwrap_or_default());
        let range = lines.filter_map(|l| l.split_once(':')).find(|l| l.0.eq_ignore_ascii_case("range")).map(|l| l.1);
        let say = |to: &mut TcpStream, what: &str, more: &str, body: &str| {
            to.write_all(format!("HTTP/1.1 {what}\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\n{more}\r\n{}", body.len(), if way == "HEAD" { "" } else { body }).as_bytes())
        };
        if way != "GET" && way != "HEAD" {
            return say(&mut to, "405 Method Not Allowed", "", "");
        }
        let (path, asked) = address.split_once('?').unwrap_or((address, ""));
        let mut parts = path.trim_start_matches('/').splitn(3, '/');
        if parts.next() != Some(&self.secret) {
            // Whoever guesses has to wait.
            std::thread::sleep(Duration::from_millis(300));
            return say(&mut to, "404 Not Found", "", "");
        }
        let n = match parts.next() {
            // The names of the files in it are looked for next to it, so it has to end like a folder.
            None => return say(&mut to, "301 Moved Permanently", &format!("Location: /{}/\r\n", self.secret), ""),
            Some("") => {
                self.state.lock().unwrap().came = true;
                (self.tell)();
                let rules = "Content-Type: text/html; charset=utf-8\r\nContent-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'\r\n";
                return say(&mut to, "200 OK", rules, &self.page());
            }
            Some(n) => n.parse::<usize>().ok().filter(|&n| n < self.files.len()),
        };
        let Some(n) = n else { return say(&mut to, "404 Not Found", "", "") };
        let one = &self.files[n];
        let Ok(mut file) = File::open(&one.path) else { return say(&mut to, "410 Gone", "Content-Type: text/plain\r\n", "This file is not there any more, or another program has it.") };
        let size = file.metadata()?.len();
        let Some((from, end)) = part(range, size).or((size == 0).then_some((0, 0))) else { return say(&mut to, "416 Range Not Satisfiable", &format!("Content-Range: bytes */{size}\r\n"), "") };
        let name = name_of_text(&one.name);
        let shown = kind(name).filter(|_| asked != "save");
        let whole = from == 0 && end == size;
        let mut head = format!("HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nAccept-Ranges: bytes\r\nConnection: close\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nX-Content-Type-Options: nosniff\r\nContent-Disposition: {}; filename*=UTF-8''{}\r\n", if whole { "200 OK" } else { "206 Partial Content" }, shown.unwrap_or("application/octet-stream"), end - from, if shown.is_some() { "inline" } else { "attachment" }, percent(name));
        if !whole {
            head += &format!("Content-Range: bytes {from}-{}/{size}\r\n", end - 1);
        }
        to.write_all((head + "\r\n").as_bytes())?;
        if way == "HEAD" {
            return Ok(());
        }
        file.seek(SeekFrom::Start(from))?;
        let (mut at, mut some, mut told) = (from, vec![0u8; 1 << 17], Instant::now());
        while at < end {
            if self.stop.load(Relaxed) {
                return Ok(());
            }
            let want = some.len().min((end - at) as usize);
            let got = file.read(&mut some[..want])?;
            if got == 0 {
                return Ok(()); // it got shorter meanwhile, and the phone notices
            }
            to.write_all(&some[..got])?;
            at += got as u64;
            if told.elapsed() > Duration::from_millis(150) {
                told = Instant::now();
                self.state.lock().unwrap().going = Some((n, at));
                (self.tell)();
            }
        }
        to.flush()?;
        let mut state = self.state.lock().unwrap();
        // Phones look into a film with small parts first. Only a whole one counts.
        if whole {
            state.has.insert(n);
        }
        state.going = state.going.filter(|g| g.0 != n);
        drop(state);
        (self.tell)();
        Ok(())
    }

    /// Answers until it is stopped.
    fn serve(self: Arc<Sender>, door: TcpListener) {
        let _ = door.set_nonblocking(true);
        while !self.stop.load(Relaxed) {
            match door.accept() {
                Ok((to, _)) if self.now.load(Relaxed) < AT_ONCE => {
                    self.now.fetch_add(1, Relaxed);
                    let me = self.clone();
                    std::thread::spawn(move || {
                        let _ = me.answer(to);
                        me.now.fetch_sub(1, Relaxed);
                    });
                }
                Ok(_) => {}
                Err(e) if e.kind() == ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(40)),
                Err(_) => std::thread::sleep(Duration::from_millis(200)),
            }
        }
    }
}

/// The name without the folders in front.
fn name_of_text(name: &str) -> &str {
    name.rsplit('\\').next().unwrap_or(name)
}

/// The picked files, and all files in the picked folders. The second says whether there are more than fit. It stops
/// looking then, and after two seconds: the window waits for it.
fn gather(what: &[Path]) -> (Vec<One>, bool) {
    let (mut all, since) = (Vec::new(), Instant::now());
    let mut ways: Vec<(PathBuf, String)> = what.iter().rev().map(|p| (PathBuf::from(OsString::from_wide(p)), text(name_of(p)))).collect();
    while let Some((path, name)) = ways.pop() {
        // Links in folders are not followed, they could go in a circle.
        let Ok(about) = std::fs::symlink_metadata(&path) else { continue };
        if about.is_dir() {
            let mut kids: Vec<_> = std::fs::read_dir(&path).into_iter().flatten().flatten().map(|e| (e.path(), format!(r"{name}\{}", e.file_name().to_string_lossy()))).collect();
            kids.sort_by(|a, b| b.1.to_lowercase().cmp(&a.1.to_lowercase()));
            ways.extend(kids);
        } else if about.is_file() {
            if all.len() == MOST {
                return (all, true);
            }
            all.push(One { path, name, size: about.len() });
        }
        if since.elapsed() > Duration::from_secs(2) && !ways.is_empty() {
            return (all, true);
        }
    }
    (all, false)
}

struct Phone {
    sender: Arc<Sender>,
    addresses: Vec<SocketAddr>,
    which: usize,
    more: bool,
    since: Instant,
}

impl Drop for Phone {
    fn drop(&mut self) {
        self.sender.stop.store(true, Relaxed);
    }
}

impl Dialog for Phone {
    fn sheet(&self, _: &Files) -> Option<Sheet> {
        let s = &self.sender;
        let address = format!("http://{}/{}/", self.addresses[self.which], s.secret);
        let state = s.state.lock().unwrap();
        let what = match &s.files[..] {
            [one] => say::cut(&one.name, 50),
            all => say::many(all.len(), "file"),
        };
        let mut parts = Vec::new();
        if let Some(code) = squares::code(&address) {
            parts.push(Part::Squares { side: code.side, dark: code.dark, says: format!("A square code for the phone's camera. It stands for {address}") });
        }
        if !state.came {
            parts.push(Part::Words("Point the camera of your phone at it and open what it finds. The phone has to be in the same Wi-Fi as this PC.".into()));
            parts.push(Part::Fact("Or type", address));
            parts.push(Part::Soft("If Windows asks whether Speed Files may use the network, allow it for private networks. It does not go through the internet, but others in the same Wi-Fi could read along, so do not use it in a caf\u{e9}.".into()));
            if self.addresses.len() > 1 && self.since.elapsed() > Duration::from_secs(1) {
                parts.push(Part::line("The phone does not find it", "This PC is in more than one network. Press to try the next one.", format!("{} of {}", self.which + 1, self.addresses.len()), OTHER));
            }
        } else if state.has.len() == s.files.len() {
            parts.push(Part::Words(if s.files.len() == 1 { "Your phone has it.".into() } else { "Your phone has all of them.".into() }));
        } else {
            let words = match (state.going, state.has.len()) {
                (Some((n, _)), _) => format!("Sending {}.", say::cut(&s.files[n].name, 50)),
                (None, 0) => "Your phone is here. Choose there what to save.".into(),
                (None, has) => format!("Your phone has {} of {}.", say::count(has), say::count(s.files.len())),
            };
            parts.push(Part::Words(words));
            let bar = state.going.map_or(0.0, |(n, at)| at as f32 / s.files[n].size.max(1) as f32);
            parts.push(Part::Bar(if s.files.len() == 1 { bar } else { (state.has.len() as f32 + bar) / s.files.len() as f32 }.min(1.0)));
        }
        if self.more {
            parts.push(Part::Soft(format!("There are more files than fit here. Only the first {} are sent. If you make a zip of them first, it is one file.", say::count(s.files.len()))));
        }
        let over = state.has.len() == s.files.len();
        Some(Sheet { which: 25, title: if over { "It is there".into() } else { format!("Send {what} to your phone") }, parts, buttons: vec![(if over { "Close" } else { "Stop sending" }.into(), Act::Do(Do::Hide))] })
    }

    fn press(&mut self, _: usize, _: &mut Files) -> bool {
        self.which = (self.which + 1) % self.addresses.len();
        false
    }
}

impl Files {
    pub fn send_to_phone(&mut self, what: Vec<Path>) {
        let (files, more) = gather(&what);
        if files.is_empty() {
            return self.tell("There is no file in it to send.");
        }
        // While only trying out, nobody but this PC can come.
        let own = if is_trying() { vec![Ipv4Addr::LOCALHOST] } else { addresses() };
        let doors: Vec<TcpListener> = own.iter().filter_map(|&a| TcpListener::bind((a, 0)).ok()).collect();
        let addresses: Vec<SocketAddr> = doors.iter().filter_map(|d| d.local_addr().ok()).collect();
        if addresses.is_empty() {
            return self.tell("This PC is in no Wi-Fi or network right now, so the phone cannot reach it.");
        }
        let bell = self.window.bell();
        let sender = Arc::new(Sender { files, secret: secret(), state: Mutex::default(), stop: AtomicBool::new(false), now: AtomicUsize::new(0), tell: Box::new(move || bell.ring()) });
        for door in doors {
            let sender = sender.clone();
            std::thread::spawn(move || sender.serve(door));
        }
        self.open_talk(Talk::Own(Box::new(Phone { sender, addresses, which: 0, more, since: Instant::now() })));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use speed_window::wide;

    /// Asks like a browser, only on this PC itself.
    fn ask(at: SocketAddr, line: &str, more: &str) -> (String, Vec<u8>) {
        let mut to = TcpStream::connect(at).unwrap();
        to.write_all(format!("{line} HTTP/1.1\r\nHost: x\r\n{more}\r\n").as_bytes()).unwrap();
        let mut all = Vec::new();
        to.read_to_end(&mut all).unwrap();
        let cut = all.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
        (String::from_utf8_lossy(&all[..cut]).into_owned(), all[cut..].to_vec())
    }

    #[test]
    fn a_phone_gets_the_files_and_nothing_else() {
        let room = std::env::temp_dir().join(format!("speed-phone-{}", std::process::id()));
        std::fs::create_dir_all(room.join(r"Trip\more")).unwrap();
        let film: Vec<u8> = (0..500_000u32).map(|n| (n * 7 >> 3) as u8).collect();
        std::fs::write(room.join(r"Trip\more\Film & co.mp4"), &film).unwrap();
        std::fs::write(room.join(r"Trip\<b>page</b>.html".replace(['<', '>', '/'], "_")), "<script>1</script>").unwrap();
        std::fs::write(room.join("Größe 東京.txt"), "hello").unwrap();
        std::fs::write(room.join("private.txt"), "not picked").unwrap();
        let path = |name: &str| wide(room.join(name).to_str().unwrap());
        let (files, more) = gather(&[path("Größe 東京.txt"), path("Trip")]);
        assert_eq!((files.iter().map(|f| &f.name[..]).collect::<Vec<_>>(), more), (vec!["Größe 東京.txt", r"Trip\_b_page__b_.html", r"Trip\more\Film & co.mp4"], false));

        let sender = Arc::new(Sender { files, secret: secret(), state: Mutex::default(), stop: AtomicBool::new(false), now: AtomicUsize::new(0), tell: Box::new(|| {}) });
        let door = TcpListener::bind("127.0.0.1:0").unwrap();
        let (at, key) = (door.local_addr().unwrap(), sender.secret.clone());
        let serves = { let sender = sender.clone(); std::thread::spawn(move || sender.serve(door)) };

        let (head, page) = ask(at, &format!("GET /{key}/"), "");
        let page = String::from_utf8(page).unwrap();
        assert!(head.starts_with("HTTP/1.1 200") && page.contains("Film &amp; co.mp4") && page.contains("2/Film%20%26%20co.mp4?save") && page.contains("Save all") && !page.contains("private"));
        assert!(ask(at, &format!("GET /{key}"), "").0.contains(&format!("Location: /{key}/\r\n")));
        assert_eq!(ask(at, &format!("GET /{key}/2/x"), "Range: bytes=0-1\r\n").1, film[..2]);
        assert!(sender.state.lock().unwrap().has.is_empty(), "a look into it is not the whole film");
        let (head, body) = ask(at, &format!("GET /{key}/2/Film%20%26%20co.mp4"), "");
        assert!(head.contains("video/mp4") && head.contains("inline; filename*=UTF-8''Film%20%26%20co.mp4") && body == film);
        assert_eq!(sender.state.lock().unwrap().has, HashSet::from([2]));
        let (head, body) = ask(at, &format!("GET /{key}/2/x"), "Range: bytes=1000-1999\r\n");
        assert!(head.starts_with("HTTP/1.1 206") && head.contains("Content-Range: bytes 1000-1999/500000") && body == film[1000..2000]);
        // A page among the files is only ever saved, never shown as if it were ours.
        assert!(ask(at, &format!("GET /{key}/1/x"), "").0.contains("attachment"));
        assert!(ask(at, &format!("GET /{key}/0/x?save"), "").0.contains("attachment; filename*=UTF-8''Gr%C3%B6%C3%9Fe%20%E6%9D%B1%E4%BA%AC.txt"));
        assert!(ask(at, &format!("HEAD /{key}/2/x"), "").1.is_empty());
        for wrong in ["GET /", "GET /aaaaaaaaaaaa/", &format!("GET /{key}/3/x"), &format!("GET /{key}/../private.txt"), &format!("GET /{key}/private.txt")] {
            let (head, body) = ask(at, wrong, "");
            assert!(head.starts_with("HTTP/1.1 404") && body.is_empty(), "{wrong}");
        }
        assert!(ask(at, &format!("POST /{key}/"), "").0.starts_with("HTTP/1.1 405"));
        sender.stop.store(true, Relaxed);
        serves.join().unwrap();
        assert!(TcpStream::connect(at).is_err(), "nobody answers any more");
        std::fs::create_dir(room.join("many")).unwrap();
        (0..MOST + 5).for_each(|n| std::fs::write(room.join(format!(r"many\{n}.txt")), "").unwrap());
        let (files, more) = gather(&[path("many")]);
        assert_eq!((files.len(), more), (MOST, true));
        std::fs::remove_dir_all(&room).unwrap();
    }

    #[test]
    fn parts_of_a_file() {
        assert_eq!(part(None, 10), Some((0, 10)));
        assert_eq!(part(Some(" bytes=0-0"), 10), Some((0, 1)));
        assert_eq!(part(Some("bytes=5-"), 10), Some((5, 10)));
        assert_eq!(part(Some("bytes=-3"), 10), Some((7, 10)));
        assert_eq!(part(Some("bytes=2-99"), 10), Some((2, 10)));
        assert_eq!(part(Some("bytes=10-"), 10), None);
        assert_eq!(part(Some("nonsense"), 10), Some((0, 10)));
        assert_eq!(secret().len(), 12);
        assert_ne!(secret(), secret());
    }
}
