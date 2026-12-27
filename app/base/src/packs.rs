//! One way to look into every kind of file that has others in it: zips, 7z files, and those that Windows itself can
//! read, such as rar.

use crate::lock::{self, Password, Vault};
use crate::seven::{self, Seven};
use crate::windows::Archive;
use crate::zip::{Packed, Seal, Trouble, Zip, clean};
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Whoever takes things out gets them one after the other: the start, the bytes, the end.
pub trait Taker {
    fn start(&mut self, which: &Packed) -> Result<(), Trouble>;
    fn bytes(&mut self, bytes: &[u8]) -> Result<(), Trouble>;
    fn end(&mut self) -> Result<(), Trouble>;
}

enum Kind {
    Zip,
    Seven(Seven),
    Vault(Vault),
    /// Read by a part of Windows, from the start to the end each time.
    Other(PathBuf),
}

pub struct Pack {
    pub all: Vec<Packed>,
    /// How many were left out, because their names lead out of it.
    pub odd: usize,
    /// What it was opened with.
    pub password: Option<Arc<Password>>,
    kind: Kind,
}

/// Whether a file with this name can be looked into.
pub fn can_look(name: &str) -> bool {
    let low = name.to_ascii_lowercase();
    [".zip", ".7z", ".rar", ".tar", ".tgz", ".tar.gz", ".tbz2", ".tar.bz2", ".cab"].iter().any(|end| low.len() > end.len() && low.ends_with(end))
}

impl Pack {
    /// With the password that was typed for it, if there was one.
    pub fn open(path: &Path) -> Result<Pack, Trouble> {
        Pack::open_with(path, lock::password_of(path))
    }

    /// What it is, it says at its start, whatever its name is.
    pub fn open_with(path: &Path, password: Option<Arc<Password>>) -> Result<Pack, Trouble> {
        if lock::is_vault_at(path) {
            let mut vault = Vault::open(path, password.as_ref().ok_or(Trouble::Locked)?)?;
            return Ok(Pack { all: std::mem::take(&mut vault.all), odd: vault.odd, password, kind: Kind::Vault(vault) });
        }
        let mut start = Vec::new();
        File::open(path)?.take(8).read_to_end(&mut start)?;
        if start.starts_with(&seven::START) {
            let mut seven = Seven::open(path, password.as_ref())?;
            return Ok(Pack { all: std::mem::take(&mut seven.all), odd: seven.odd, password, kind: Kind::Seven(seven) });
        }
        let other = start.starts_with(b"Rar!") || start.starts_with(b"MSCF") || start.starts_with(&[0x1F, 0x8B]) || start.starts_with(b"BZh");
        if !other {
            match Zip::open(path) {
                Ok(zip) => return Ok(Pack { all: zip.all, odd: zip.odd, password, kind: Kind::Zip }),
                // One without any mark at its start may still be a tar.
                Err(Trouble::NotAZip) if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip")) => {}
                Err(trouble) => return Err(trouble),
            }
        }
        let only_its_app = |trouble| if trouble == Trouble::Locked { Trouble::OnlyItsApp } else { trouble };
        let mut archive = Archive::open(path).map_err(only_its_app)?;
        let (mut all, mut odd, mut n) = (Vec::new(), 0, 0);
        while let Some(one) = archive.next().map_err(only_its_app)? {
            n += 1;
            if one.link {
                continue;
            }
            match clean(&one.name) {
                Some(path) => all.push(Packed { path, folder: one.folder, size: one.size, small: 0, time: one.time, locked: one.locked, lot: 0, how: 0, sum: 0, at: n - 1, seal: Seal::None }),
                None => odd += 1,
            }
        }
        Ok(Pack { all, odd, password, kind: Kind::Other(path.to_path_buf()) })
    }

    /// Whether something in it cannot be taken out, because nobody typed a password yet.
    pub fn is_shut(&self) -> bool {
        self.password.is_none() && self.can_be_opened() && self.all.iter().any(|p| p.locked)
    }

    /// Windows cannot open a locked rar, with or without its password.
    pub fn can_be_opened(&self) -> bool {
        !matches!(self.kind, Kind::Other(_))
    }

    /// For a vault: the file on the drive that holds this one.
    pub fn file_of(&self, one: &Packed) -> Option<&Path> {
        if let Kind::Vault(vault) = &self.kind { vault.file_of(one) } else { None }
    }

    /// Whether this is the password. It takes a moment, so that nobody can try many of them.
    pub fn check(path: &Path, password: &Arc<Password>) -> Result<(), Trouble> {
        if path.is_dir() {
            return Vault::check(path, password);
        }
        let pack = Pack::open_with(path, Some(password.clone()))?;
        match &pack.kind {
            Kind::Zip => crate::zip::check(path, &pack.all, password),
            Kind::Seven(seven) => seven.check(&pack.all),
            _ => Ok(()),
        }
    }

    pub fn is_zip(&self) -> bool {
        matches!(self.kind, Kind::Zip)
    }

    /// How much memory it takes to take out a lot.
    pub fn memory(&self, lot: usize) -> usize {
        match &self.kind {
            Kind::Seven(seven) => seven.memory(lot),
            // Each one was packed on its own, by us.
            _ => 0,
        }
    }

    /// Takes out things of the same lot. Only for those that are no zip.
    pub fn take(&self, lot: usize, things: &[&Packed], to: &mut dyn Taker) -> Result<(), Trouble> {
        let mut things = things.to_vec();
        things.sort_unstable_by_key(|p| p.at);
        match &self.kind {
            Kind::Zip => Err(Trouble::NotAZip),
            Kind::Seven(seven) => seven.take(lot, &things, to),
            Kind::Vault(vault) => vault.take(lot, &things, self.password.as_ref().ok_or(Trouble::Locked)?, to),
            Kind::Other(path) => {
                let mut archive = Archive::open(path)?;
                let mut n = 0;
                for thing in things {
                    loop {
                        archive.next()?.ok_or(Trouble::Damaged)?;
                        n += 1;
                        if n > thing.at {
                            break;
                        }
                    }
                    to.start(thing)?;
                    let mut left = thing.size;
                    archive.read(&mut |bytes| {
                        left = left.checked_sub(bytes.len() as u64).ok_or(Trouble::Damaged)?;
                        to.bytes(bytes)
                    })?;
                    if left > 0 {
                        return Err(Trouble::Damaged);
                    }
                    to.end()?;
                }
                Ok(())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    /// Keeps what comes out, or only counts it.
    #[derive(Default)]
    pub struct Held {
        pub all: BTreeMap<String, Vec<u8>>,
        now: Option<String>,
        size: u64,
    }

    impl Taker for Held {
        fn start(&mut self, which: &Packed) -> Result<(), Trouble> {
            assert!(self.now.is_none());
            self.now = Some(which.path.join("/"));
            self.size = which.size;
            self.all.insert(which.path.join("/"), Vec::new());
            Ok(())
        }
        fn bytes(&mut self, bytes: &[u8]) -> Result<(), Trouble> {
            self.all.get_mut(self.now.as_ref().unwrap()).unwrap().extend_from_slice(bytes);
            Ok(())
        }
        fn end(&mut self) -> Result<(), Trouble> {
            assert_eq!(self.all[&self.now.take().unwrap()].len() as u64, self.size);
            Ok(())
        }
    }

    pub fn all_of(pack: &Pack, wanted: &dyn Fn(&Packed) -> bool) -> Result<Held, Trouble> {
        let mut held = Held::default();
        let mut lots: BTreeMap<usize, Vec<&Packed>> = BTreeMap::new();
        pack.all.iter().filter(|p| !p.folder && wanted(p)).for_each(|p| lots.entry(p.lot).or_default().push(p));
        for (lot, things) in lots {
            pack.take(lot, &things, &mut held)?;
        }
        Ok(held)
    }

    #[test]
    fn names_that_can_be_looked_into() {
        assert!(["a.ZIP", "b.7z", "c.rar", "d.tar.gz", "e.tgz", "f.cab"].iter().all(|n| can_look(n)));
        assert!(![".zip", "zip", "a.iso", "b.gz", "c.docx", "d.txt"].iter().any(|n| can_look(n)));
    }

    /// Goes on where the one before ended, because a crash ends it: SPEED_FROM is the number to start with.
    #[test]
    #[ignore]
    fn damaged_ones() {
        let path = PathBuf::from(std::env::var_os("SPEED_LOOK").unwrap());
        let bytes = std::fs::read(&path).unwrap();
        let bad = std::env::temp_dir().join(format!("speed bad {}", std::process::id()));
        let from: usize = std::env::var("SPEED_FROM").map_or(0, |n| n.parse().unwrap());
        let begun = std::time::Instant::now();
        for n in from..20000 {
            if begun.elapsed().as_secs() > 12 {
                break;
            }
            let mut b = bytes.clone();
            // Half of them near the start, where the lists are.
            let at = (n * 7919 + n / 7) % if n % 2 == 0 { bytes.len().min(400) } else { bytes.len() };
            if n % 5 == 0 { b.truncate(at) } else { b[at] ^= [0x41, 0xFF, 0x01, 0x80][n % 4] }
            std::fs::write(&bad, &b).unwrap();
            println!("{n}");
            if let Ok(pack) = Pack::open(&bad) {
                let _ = all_of(&pack, &|p| p.size < 1 << 26);
            }
        }
        std::fs::remove_file(&bad).unwrap();
        println!("end");
    }

    /// Compares archives that other programs made with what was put in: SPEED_LOOK holds the folders "in" and "packed".
    #[test]
    #[ignore]
    fn against_others() {
        let at = PathBuf::from(std::env::var_os("SPEED_LOOK").unwrap());
        let mut right: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        let mut todo = vec![at.join("in")];
        while let Some(folder) = todo.pop() {
            for one in std::fs::read_dir(folder).unwrap().flatten() {
                if one.path().is_dir() { todo.push(one.path()) } else { drop(right.insert(one.path().strip_prefix(at.join("in")).unwrap().to_string_lossy().replace('\\', "/"), std::fs::read(one.path()).unwrap())) }
            }
        }
        for one in std::fs::read_dir(at.join("packed")).unwrap().flatten() {
            let begun = std::time::Instant::now();
            let password = std::env::var("SPEED_WORD").ok().map(|w| Password::new(&w.encode_utf16().collect::<Vec<_>>()));
            if let Some(password) = &password {
                let wrong = Password::new(&[104, 105]);
                println!("{:<18} wrong password: {:?}, the right one: {:?} in {:?}", "", Pack::check(&one.path(), &wrong), Pack::check(&one.path(), password), begun.elapsed());
            }
            let said = match Pack::open_with(&one.path(), password) {
                Err(trouble) => format!("cannot be opened: {trouble:?}"),
                Ok(pack) if pack.is_zip() => "a zip".into(),
                Ok(pack) => {
                    let opened = begun.elapsed();
                    match all_of(&pack, &|_| true) {
                        Err(trouble) => format!("cannot be unpacked: {trouble:?}"),
                        Ok(held) => {
                            let same = held.all.iter().filter(|(name, bytes)| right.get(*name) == Some(bytes)).count();
                            let part = all_of(&pack, &|p| p.path.last().unwrap() == "hands.rs").unwrap();
                            assert!(part.all.iter().all(|(name, bytes)| right.iter().any(|(n, b)| n.ends_with(name) && b == bytes)) && part.all.len() == 1);
                            format!("{same} of {} right, {} folders, opened in {opened:?}, all in {:?}", held.all.len(), pack.all.iter().filter(|p| p.folder).count(), begun.elapsed())
                        }
                    }
                }
            };
            println!("{:<18} {said}", one.file_name().to_string_lossy());
        }
    }
}
