//! Passwords, and what they open. The encryption itself is the one in Windows, and what is locked with it is a 7z file
//! like any other: with the password, other apps can open it too.
//!
//! A password is only ever in memory, and wiped there when nobody needs it any more. It is never written anywhere.

use crate::seven::Seven;
use crate::windows::{Aes, Hasher};
use crate::zip::{Packed, Trouble};
use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

/// The hashing is done 2 to the power of this many times for each guess. Others mostly take 19, so guessing is twice
/// as slow here.
pub const TIMES: u8 = 20;
/// More than this would keep a PC busy for minutes, and nobody makes such files.
const MOST_TIMES: u8 = 24;

/// What is known of a file in a vault: its size and date, and what it holds.
type Looked = (u64, u64, Vec<Packed>);

pub struct Password {
    letters: Vec<u16>,
    /// What was made of it already, by what is said about it in the file. Making one takes a moment, on purpose.
    keys: Mutex<Vec<(Vec<u8>, [u8; 32])>>,
    /// Which way of writing it down as bytes was the right one for a zip.
    form: AtomicUsize,
    /// What is in the files of a vault that was opened with it.
    looked: Mutex<HashMap<OsString, Looked>>,
}

/// So that nobody can read it in what is left behind in memory.
fn wipe<T: Default + Copy>(all: &mut [T]) {
    all.fill(T::default());
    std::hint::black_box(all);
}

impl Drop for Password {
    fn drop(&mut self) {
        wipe(&mut self.letters);
        self.keys.lock().unwrap_or_else(|e| e.into_inner()).iter_mut().for_each(|k| wipe(&mut k.1));
    }
}

impl std::fmt::Debug for Password {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Password")
    }
}

impl PartialEq for Password {
    fn eq(&self, other: &Password) -> bool {
        self.letters == other.letters
    }
}

impl Password {
    pub fn new(letters: &[u16]) -> Arc<Password> {
        Arc::new(Password { letters: letters.to_vec(), keys: Mutex::default(), form: AtomicUsize::new(0), looked: Mutex::default() })
    }

    /// The key for a 7z file. `times` and `salt` stand in the file.
    pub fn key(&self, times: u8, salt: &[u8]) -> Result<[u8; 32], Trouble> {
        if times > MOST_TIMES && times != 0x3F {
            return Err(Trouble::Unknown(0x0701));
        }
        let about: Vec<u8> = [&[times], salt].concat();
        let mut keys = self.keys.lock().unwrap();
        if let Some(known) = keys.iter().find(|k| k.0 == about) {
            return Ok(known.1);
        }
        let mut one: Vec<u8> = salt.iter().copied().chain(self.letters.iter().flat_map(|c| c.to_le_bytes())).collect();
        let mut key = [0; 32];
        if times == 0x3F {
            one.resize(32, 0);
            key.copy_from_slice(&one[..32]);
        } else {
            // Salt, password and a number that goes up, all of it again and again in one long hash.
            let from = one.len();
            one.extend([0; 8]);
            const ROW: u64 = 512;
            let mut rows = one.repeat(ROW as usize);
            let mut hash = Hasher::new(256).ok_or(Trouble::Unknown(0x0701))?;
            let (mut n, all, mut good) = (0u64, 1u64 << times, true);
            while n < all && good {
                let some = ROW.min(all - n);
                for (i, one) in rows.chunks_exact_mut(from + 8).take(some as usize).enumerate() {
                    one[from..].copy_from_slice(&(n + i as u64).to_le_bytes());
                }
                good = hash.add(&rows[..some as usize * (from + 8)]);
                n += some;
            }
            wipe(&mut rows);
            key.copy_from_slice(&hash.end().filter(|_| good).ok_or(Trouble::Unknown(0x0701))?);
        }
        wipe(&mut one);
        keys.push((about, key));
        Ok(key)
    }

    /// The salt that this password had last. Only one of ours will do.
    pub fn salt(&self) -> Option<[u8; 16]> {
        self.keys.lock().unwrap().iter().rev().find(|k| k.0[0] == TIMES).and_then(|k| k.0[1..].try_into().ok())
    }

    /// As bytes, for zips. Nobody ever agreed on how to write letters such as "ä", so there are a few ways.
    pub(crate) fn bytes(&self) -> Vec<Vec<u8>> {
        let text = String::from_utf16_lossy(&self.letters);
        let mut all = vec![text.clone().into_bytes()];
        if !text.is_ascii() {
            all.extend(text.chars().map(|c| u8::try_from(c as u32).ok()).collect::<Option<Vec<u8>>>());
            all.extend(text.chars().map(crate::zip::old_letter).collect::<Option<Vec<u8>>>());
        }
        all
    }

    pub(crate) fn form(&self) -> Vec<u8> {
        let mut all = self.bytes();
        let n = self.form.load(Relaxed).min(all.len() - 1);
        all.swap_remove(n)
    }

    pub(crate) fn set_form(&self, n: usize) {
        self.form.store(n, Relaxed);
    }
}

// ---------- What is locked in a 7z file ----------

/// What a 7z file says about its lock: how often, the salt, and what the first block starts with.
fn about(about: &[u8]) -> Option<(u8, &[u8], [u8; 16])> {
    let (&first, rest) = about.split_first()?;
    let mut start = [0; 16];
    if first & 0xC0 == 0 {
        return Some((first & 0x3F, &[], start));
    }
    let (&second, rest) = rest.split_first()?;
    let (salt, long) = ((first >> 7 & 1) as usize + (second >> 4) as usize, (first >> 6 & 1) as usize + (second & 15) as usize);
    let (salt, rest) = rest.split_at_checked(salt)?;
    start[..long].copy_from_slice(rest.get(..long)?);
    Some((first & 0x3F, salt, start))
}

/// The other way round.
pub fn say_about(salt: &[u8; 16], start: &[u8; 16]) -> Vec<u8> {
    [&[TIMES | 0xC0, 0xFF][..], salt, start].concat()
}

/// Reads what is locked. What comes in is a number of whole blocks.
pub(crate) struct Unlocked {
    from: Box<dyn Read + Send>,
    aes: Aes,
    held: Vec<u8>,
    given: usize,
    left: u64,
}

impl Unlocked {
    pub fn new(from: Box<dyn Read + Send>, says: &[u8], password: &Password, size: u64) -> Result<Unlocked, Trouble> {
        let (times, salt, start) = about(says).ok_or(Trouble::Damaged)?;
        let aes = Aes::new(&password.key(times, salt)?, &start).ok_or(Trouble::Unknown(0x0701))?;
        Ok(Unlocked { from, aes, held: Vec::new(), given: 0, left: size })
    }
}

impl Read for Unlocked {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if self.given == self.held.len() && self.left > 0 {
            self.held.resize(1 << 16, 0);
            let mut n = 0;
            while n < self.held.len() {
                match self.from.read(&mut self.held[n..])? {
                    0 => break,
                    some => n += some,
                }
            }
            self.held.truncate(n / 16 * 16);
            if !self.aes.turn(&mut self.held, false) {
                return Err(io::Error::other("damaged"));
            }
            self.held.truncate(self.left.min(1 << 16) as usize);
            self.left -= self.held.len() as u64;
            self.given = 0;
        }
        let n = out.len().min(self.held.len() - self.given);
        out[..n].copy_from_slice(&self.held[self.given..self.given + n]);
        self.given += n;
        Ok(n)
    }
}

// ---------- The passwords that are known ----------

static KNOWN: Mutex<Vec<(String, Arc<Password>)>> = Mutex::new(Vec::new());

/// The same place is written in more than one way.
fn place(path: &Path) -> String {
    let text = path.to_string_lossy().to_lowercase();
    text.strip_prefix(r"\\?\unc\").map(|t| format!(r"\\{t}")).or_else(|| text.strip_prefix(r"\\?\").map(String::from)).unwrap_or(text)
}

/// The password of this file or vault, if somebody typed it and it was right.
pub fn password_of(path: &Path) -> Option<Arc<Password>> {
    let place = place(path);
    KNOWN.lock().unwrap().iter().find(|k| k.0 == place).map(|k| k.1.clone())
}

pub fn remember(path: &Path, password: Arc<Password>) {
    let place = place(path);
    let mut known = KNOWN.lock().unwrap();
    known.retain(|k| k.0 != place);
    known.push((place, password));
}

/// From now on it is locked again. Says whether it was open.
pub fn forget(path: &Path) -> bool {
    let place = place(path);
    let mut known = KNOWN.lock().unwrap();
    let before = known.len();
    known.retain(|k| k.0 != place);
    known.len() < before
}

pub fn forget_all() {
    KNOWN.lock().unwrap().clear();
}

pub fn is_any_open() -> bool {
    !KNOWN.lock().unwrap().is_empty()
}

// ---------- Vaults ----------

/// A vault is a folder with this at the end of its name. Each file in it is a locked 7z file of its own with a name that
/// says nothing, so if one of them breaks, the others do not.
pub const VAULT: &str = ".vault";
/// Shows whether a password is the right one, also if nothing else is in the vault.
pub const START: &str = "start.7z";

pub fn is_vault(name: &OsStr) -> bool {
    let name = name.as_encoded_bytes();
    name.len() > VAULT.len() && name[name.len() - VAULT.len()..].eq_ignore_ascii_case(VAULT.as_bytes())
}

/// Whether there really is a vault here. Somebody may have called a folder of their own like that.
pub fn is_vault_at(path: &Path) -> bool {
    path.file_name().is_some_and(is_vault) && (path.join(START).is_file() || std::fs::read_dir(path).is_ok_and(|all| all.flatten().take(50).any(|one| is_ours(&one.file_name()))))
}

/// Whether a file has a name that a vault gives.
pub fn is_ours(name: &OsStr) -> bool {
    let name = name.as_encoded_bytes();
    name.len() == 19 && name.ends_with(b".7z") && name[..16].iter().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f'))
}

pub(crate) struct Vault {
    pub all: Vec<Packed>,
    /// Files that do not open with the password. They are damaged, or were put there by somebody else.
    pub odd: usize,
    files: Vec<PathBuf>,
    /// Which file each lot is in, and which lot it is there.
    lots: Vec<(usize, usize)>,
}

impl Vault {
    /// Whether this is the password.
    pub fn check(at: &Path, password: &Arc<Password>) -> Result<(), Trouble> {
        let mut said = Seven::open(&at.join(START), Some(password)).map(|_| ());
        // If that one is gone or broken, any other can tell.
        for file in files(at)?.into_iter().take(10) {
            if said.is_ok() {
                break;
            }
            let other = Seven::open(&at.join(&file.0), Some(password)).map(|_| ());
            if !matches!(other, Err(Trouble::Drive(_) | Trouble::Damaged)) {
                said = other;
            }
        }
        said
    }

    pub fn open(at: &Path, password: &Arc<Password>) -> Result<Vault, Trouble> {
        Vault::check(at, password)?;
        let files = files(at)?;
        // Mostly nothing changed but one file.
        let mut looked = password.looked.lock().unwrap();
        looked.retain(|name, was| files.iter().any(|f| f.0 == *name && (f.1, f.2) == (was.0, was.1)));
        let todo: Vec<_> = files.iter().filter(|f| !looked.contains_key(&f.0)).collect();
        let (next, new) = (AtomicUsize::new(0), Mutex::new(Vec::new()));
        let work = || {
            while let Some(file) = todo.get(next.fetch_add(1, Relaxed)) {
                if let Ok(seven) = Seven::open(&at.join(&file.0), Some(password)) {
                    new.lock().unwrap().push((file.0.clone(), (file.1, file.2, seven.all)));
                }
            }
        };
        if todo.len() < 8 { work() } else { std::thread::scope(|s| (0..4).for_each(|_| drop(s.spawn(work)))) }
        looked.extend(new.into_inner().unwrap());
        let mut vault = Vault { all: Vec::new(), odd: 0, files: Vec::new(), lots: Vec::new() };
        for (name, ..) in files {
            let Some((.., all)) = looked.get(&name) else {
                vault.odd += 1;
                continue;
            };
            let mut last = None;
            for one in all {
                if last != Some(one.lot) {
                    vault.lots.push((vault.files.len(), one.lot));
                    last = Some(one.lot);
                }
                vault.all.push(Packed { lot: vault.lots.len() - 1, ..one.clone() });
            }
            vault.files.push(at.join(name));
        }
        Ok(vault)
    }

    /// The locked file that holds one of the things in it.
    pub fn file_of(&self, one: &Packed) -> Option<&Path> {
        self.files.get(self.lots.get(one.lot)?.0).map(PathBuf::as_path)
    }

    pub fn take(&self, lot: usize, things: &[&Packed], password: &Arc<Password>, to: &mut dyn crate::packs::Taker) -> Result<(), Trouble> {
        let &(file, lot) = self.lots.get(lot).ok_or(Trouble::Damaged)?;
        Seven::open(&self.files[file], Some(password))?.take(lot, things, to)
    }
}

/// Every 7z file right in a vault but the first one, with its size and date. By name, so that the order stays.
fn files(at: &Path) -> Result<Vec<(OsString, u64, u64)>, Trouble> {
    use std::os::windows::fs::MetadataExt;
    let mut all = Vec::new();
    for one in std::fs::read_dir(at)? {
        let one = one?;
        let name = one.file_name();
        let low = name.to_string_lossy().to_ascii_lowercase();
        if low.ends_with(".7z") && low != START {
            let about = one.metadata()?;
            if about.is_file() {
                all.push((name, about.len(), about.last_write_time()));
            }
        }
    }
    all.sort();
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::windows::{random, stretch};

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    /// Against numbers that others published.
    #[test]
    fn windows_locks_as_everybody_does() {
        // FIPS 197 and SP 800-38A.
        let mut block = *b"\x00\x11\x22\x33\x44\x55\x66\x77\x88\x99\xaa\xbb\xcc\xdd\xee\xff";
        let key: Vec<u8> = (0..32).collect();
        assert!(Aes::each(&key).unwrap().turn(&mut block, true));
        assert_eq!(hex(&block), "8ea2b7ca516745bfeafc49904b496089");
        // RFC 6070 and RFC 2202.
        assert_eq!(hex(&stretch(b"password", b"salt", 4096, 20).unwrap()), "4b007901b765489abead49d926f721d065a429c1");
        let mut signed = Hasher::signed(b"Jefe").unwrap();
        assert!(signed.add(b"what do ya want for nothing?"));
        assert_eq!(hex(&signed.end().unwrap()), "effcdf6ae5eb2fa2d27416d5f184df9c259a7c79");
        // Piece by piece is the same as in one go, and it comes back.
        let start: [u8; 16] = random().unwrap();
        assert_ne!(start, random().unwrap());
        let data: Vec<u8> = (0..4096u32).map(|i| (i * 7) as u8).collect();
        let (mut one, mut two) = (data.clone(), data.clone());
        assert!(Aes::new(&key, &start).unwrap().turn(&mut one, true));
        let mut aes = Aes::new(&key, &start).unwrap();
        assert!(two.chunks_mut(48).all(|c| aes.turn(c, true)));
        assert!(one == two && one != data);
        assert!(Aes::new(&key, &start).unwrap().turn(&mut one, false) && one == data);
        assert!(!Aes::new(&key, &start).unwrap().turn(&mut one[..15], true));
    }

    #[test]
    fn a_key_takes_a_moment() {
        let begun = std::time::Instant::now();
        let word = Password::new(&[97, 98]);
        let key = word.key(TIMES, &[1; 16]).unwrap();
        println!("one key in {:?}", begun.elapsed());
        assert_eq!((word.key(TIMES, &[1; 16]).unwrap(), word.salt()), (key, Some([1; 16])));
        assert!(word.key(TIMES, &[2; 16]).unwrap() != key && word.key(60, &[]).is_err());
        assert_eq!(format!("{word:?}"), "Password");
    }

    #[test]
    fn known_by_every_way_a_place_is_written() {
        let word = Password::new(&[97]);
        remember(Path::new(r"C:\Some Where\A.vault"), word.clone());
        assert!(password_of(Path::new(r"\\?\c:\some where\a.VAULT")).is_some_and(|w| w == word) && password_of(Path::new(r"C:\Some Where")).is_none());
        assert!(forget(Path::new(r"c:\some where\a.vault")) && password_of(Path::new(r"C:\Some Where\A.vault")).is_none());
        assert!(is_vault(OsStr::new("Private.Vault")) && !is_vault(OsStr::new(".vault")) && !is_vault(OsStr::new("vault")));
        assert!(is_ours(OsStr::new("0123456789abcdef.7z")) && !is_ours(OsStr::new("0123456789abcdeg.7z")) && !is_ours(OsStr::new("a.7z")));
    }
}
