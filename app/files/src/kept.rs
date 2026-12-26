//! What is kept between starts, next to the chosen look: the list of the drives, and the tabs. It only holds what this
//! person can see on this PC anyway, in a folder that is theirs, and it can be thrown away at any time.

use std::fs;
use std::path::PathBuf;

use speed_window::wide;

const LIST: &str = "Speed Files list.bin";
const WISHES: &str = "Speed Files places.txt";
/// The first line. The number goes up when the lines below it change.
const HEAD: &str = "Speed Files places 1";

/// What the person set up: whether hidden things show, and the folders kept on This PC.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wishes {
    pub hidden: bool,
    pub pins: Vec<Vec<u16>>,
    /// The folders shown as tiles, and those in them that are lists again.
    pub tiles: Vec<(Vec<u16>, bool)>,
}

/// More folders than this are not remembered. The oldest go first.
const TILES: usize = 300;

impl Wishes {
    fn pack(&self) -> Vec<u16> {
        let mut text = wide(HEAD);
        if self.hidden {
            text.extend(wide("\r\nhidden"));
        }
        for pin in &self.pins {
            text.extend(wide("\r\nfolder\t"));
            text.extend(pin);
        }
        for (path, tiles) in &self.tiles[self.tiles.len().saturating_sub(TILES)..] {
            text.extend(wide(if *tiles { "\r\ntiles\t" } else { "\r\nlist\t" }));
            text.extend(path);
        }
        text
    }

    fn unpack(text: &[u16]) -> Option<Wishes> {
        let mut lines = text.split(|&c| c == 10).map(|l| l.strip_suffix(&[13]).unwrap_or(l));
        if lines.next()? != wide(HEAD) {
            return None;
        }
        let mut wishes = Wishes::default();
        for line in lines {
            wishes.hidden |= line == wide("hidden");
            if let Some(pin) = line.strip_prefix(&wide("folder\t")[..])
                && matches!(pin, [_, 58, 92, _, ..] | [92, 92, _, ..])
                && !pin.contains(&0)
            {
                wishes.pins.push(pin.to_vec());
            }
            for (word, tiles) in [("tiles\t", true), ("list\t", false)] {
                if let Some(path) = line.strip_prefix(&wide(word)[..])
                    && matches!(path, [_, 58, ..] | [92, 92, _, ..] | [42, _, ..])
                    && !path.contains(&0)
                {
                    wishes.tiles.push((path.to_vec(), tiles));
                }
            }
        }
        Some(wishes)
    }

    pub fn load() -> Wishes {
        let text = read(WISHES).map(|bytes| bytes.as_chunks::<2>().0.iter().map(|&c| u16::from_le_bytes(c)).collect::<Vec<u16>>());
        text.and_then(|t| Wishes::unpack(t.strip_prefix(&[0xFEFF])?)).unwrap_or_default()
    }

    pub fn keep(&self) -> bool {
        write(WISHES, &std::iter::once(0xFEFF).chain(self.pack()).flat_map(u16::to_le_bytes).collect::<Vec<u8>>())
    }
}

fn file(name: &str) -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("speed.exe").join(name))
}

pub fn read(name: &str) -> Option<Vec<u8>> {
    fs::read(file(name)?).ok()
}

/// The old one stays until the new one is whole, whatever happens in between.
pub fn write(name: &str, bytes: &[u8]) -> bool {
    let Some(file) = file(name) else { return false };
    let new = file.with_extension(format!("{}.new", std::process::id()));
    let _ = file.parent().map(fs::create_dir_all);
    let done = fs::write(&new, bytes).and_then(|()| fs::rename(&new, &file));
    if done.is_err() {
        let _ = fs::remove_file(&new);
    }
    done.is_ok()
}

pub fn load() -> Option<Vec<u8>> {
    read(LIST)
}

pub fn save(list: &[u8]) -> bool {
    write(LIST, list)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wishes() {
        let some = Wishes { hidden: true, pins: vec![wide(r"C:\Work\මගේ 😀"), wide(r"\\server\share")], tiles: vec![(wide("D:"), true), (wide(r"D:\Old"), false), (wide("*found"), true)] };
        assert_eq!(Wishes::unpack(&some.pack()), Some(some));
        assert_eq!(Wishes::unpack(&wide(&format!("{HEAD}\r\nfolder\tC:relative\r\nfolder\t"))), Some(Wishes::default()));
        assert_eq!(Wishes::unpack(&[]), None);
    }
}
