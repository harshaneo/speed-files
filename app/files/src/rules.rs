//! What Speed Files does by itself, because the person said so once: folders that tidy themselves, and drives that are
//! copied when they are plugged in. Kept in a file of its own, in plain words, next to the other things we keep.

use crate::kept::{read, write};
use speed_change::{Path, is_in};
use speed_window::wide;

const RULES: &str = "Speed Files rules.txt";
const HEAD: &str = "Speed Files rules 1";

/// A folder that keeps itself tidy, and which groups of files get a folder in it. See `tidy::GROUPS`.
#[derive(Clone, Debug, PartialEq)]
pub struct Tidy {
    pub at: Path,
    pub groups: u8,
}

/// What happens when a drive is plugged in.
#[derive(Clone, Debug, PartialEq)]
pub struct Stick {
    /// Windows' number for the drive. It stays the same until somebody formats it.
    pub serial: u32,
    /// What it is called, to talk about it while it is away.
    pub name: String,
    /// From the drive to this PC, or the other way.
    pub to_pc: bool,
    /// The folder on this PC.
    pub here: Path,
    /// Whether it asks each time before it copies.
    pub asks: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rules {
    pub tidy: Vec<Tidy>,
    pub sticks: Vec<Stick>,
    /// Files that the person put into a tidy folder by hand. They stay there.
    pub alone: Vec<Path>,
}

/// More than this are not remembered. The oldest go first.
const MOST_ALONE: usize = 3000;

fn is_path(path: &[u16]) -> bool {
    matches!(path, [_, 58, 92, _, ..]) && !path.contains(&0)
}

impl Rules {
    fn pack(&self) -> Vec<u16> {
        let mut text = wide(HEAD);
        let mut line = |head: String, path: &[u16]| {
            text.extend(wide(&format!("\r\n{head}\t")));
            text.extend(path);
        };
        self.tidy.iter().for_each(|t| line(format!("tidy\t{}", t.groups), &t.at));
        for s in &self.sticks {
            line(format!("drive\t{:08x}\t{}\t{}\t{}", s.serial, if s.to_pc { "to here" } else { "from here" }, if s.asks { "ask" } else { "go" }, s.name.replace(['\t', '\r', '\n'], " ")), &s.here);
        }
        self.alone[self.alone.len().saturating_sub(MOST_ALONE)..].iter().for_each(|p| line("leave".into(), p));
        text
    }

    /// A line that is not whole is left out. Then nothing happens by itself, which is better than the wrong thing.
    fn unpack(text: &[u16]) -> Option<Rules> {
        let mut lines = text.split(|&c| c == 10).map(|l| l.strip_suffix(&[13]).unwrap_or(l));
        if lines.next()? != wide(HEAD) {
            return None;
        }
        let mut rules = Rules::default();
        for line in lines {
            let words: Vec<&[u16]> = line.split(|&c| c == 9).collect();
            let word = |n: usize| String::from_utf16_lossy(words[n]);
            let Some(at) = words.last().filter(|p| is_path(p)).map(|p| p.to_vec()) else { continue };
            match (word(0).as_str(), words.len()) {
                ("tidy", 3) => rules.tidy.extend(word(1).parse().ok().filter(|&g| g > 0).map(|groups| Tidy { at, groups })),
                ("leave", 2) => rules.alone.push(at),
                ("drive", 6) => {
                    let (Ok(serial), Some(to_pc), Some(asks)) = (u32::from_str_radix(&word(1), 16), [("to here", true), ("from here", false)].iter().find(|w| w.0 == word(2)).map(|w| w.1), [("ask", true), ("go", false)].iter().find(|w| w.0 == word(3)).map(|w| w.1)) else { continue };
                    rules.sticks.push(Stick { serial, name: word(4), to_pc, here: at, asks });
                }
                _ => {}
            }
        }
        Some(rules)
    }

    pub fn load() -> Rules {
        let text = read(RULES).map(|bytes| bytes.as_chunks::<2>().0.iter().map(|&c| u16::from_le_bytes(c)).collect::<Vec<u16>>());
        text.and_then(|t| Rules::unpack(t.strip_prefix(&[0xFEFF])?)).unwrap_or_default()
    }

    /// When they were kept last. Another window may have changed them.
    pub fn kept_at() -> Option<std::time::SystemTime> {
        crate::kept::changed(RULES)
    }

    pub fn keep(&self) -> bool {
        write(RULES, &std::iter::once(0xFEFF).chain(self.pack()).flat_map(u16::to_le_bytes).collect::<Vec<u8>>())
    }

    /// A folder has a new place, with everything in it. Gives whether that has to do with any rule.
    pub fn follow(&mut self, from: &[u16], to: &[u16]) -> bool {
        let mut any = false;
        for path in self.tidy.iter_mut().map(|t| &mut t.at).chain(self.sticks.iter_mut().map(|s| &mut s.here)).filter(|p| is_in(p, from)) {
            *path = [to, &path[from.len()..]].concat();
            any = true;
        }
        any
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_are_kept() {
        let rules = Rules {
            tidy: vec![Tidy { at: wide(r"C:\Users\Me\Downloads"), groups: 7 }, Tidy { at: wide(r"D:\Töne"), groups: 63 }],
            sticks: vec![Stick { serial: 0xA1B2_00FF, name: "KINGSTON (red)".into(), to_pc: true, here: wide(r"C:\Users\Me\Pictures\From the stick"), asks: true }, Stick { serial: 7, name: String::new(), to_pc: false, here: wide(r"C:\Work"), asks: false }],
            alone: vec![wide(r"C:\Users\Me\Downloads\film.mp4")],
        };
        assert_eq!(Rules::unpack(&rules.pack()), Some(rules.clone()));
        assert_eq!(Rules::unpack(&wide("something else")), None);
        // Whatever is not whole is left out, and never does something.
        let broken = format!("{HEAD}\r\ntidy\t0\tC:\\a\r\ntidy\tx\tC:\\a\r\ntidy\t3\tDownloads\r\ndrive\t12\tto there\task\tn\tC:\\a\r\ndrive\t12\tto here\task\tC:\\a\r\ntidy\t300\tC:\\a\r\n\r\ntidy\t1\tC:\\good");
        assert_eq!(Rules::unpack(&wide(&broken)), Some(Rules { tidy: vec![Tidy { at: wide(r"C:\good"), groups: 1 }], ..Rules::default() }));
        let mut moved = rules;
        assert!(moved.follow(&wide(r"C:\Users"), &wide(r"D:\People")) && !moved.follow(&wide(r"C:\Users"), &wide(r"D:\x")));
        assert_eq!(moved.tidy[0].at, wide(r"D:\People\Me\Downloads"));
    }
}
