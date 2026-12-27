//! Names for new things: numbers for taken ones, and which names Windows can use at all.

use speed_base::lock::VAULT;

/// The most letters a name may have, as Windows counts them.
const MOST: usize = 255;
/// Stands behind the name of everything that is not whole yet.
pub const MARK: &str = " (not finished)";

const DOT: u16 = 46;

fn is_half(c: Option<&u16>) -> bool {
    c.is_some_and(|c| (0xDC00..0xE000).contains(c))
}

/// Cuts a name so that `more` still fits behind it, but never in the middle of a letter.
fn cut(name: &[u16], more: usize) -> &[u16] {
    let mut end = name.len().min(MOST.saturating_sub(more));
    if end < name.len() && is_half(name.get(end)) {
        end -= 1;
    }
    &name[..end]
}

/// Where the ending of a file starts, with its dot. The same as the length if it has none.
pub fn ending_at(name: &[u16], folder: bool) -> usize {
    if folder {
        // "My (2).vault" is still a vault, "My.vault (2)" would not be.
        let stem = name.len().saturating_sub(VAULT.len());
        return if stem > 0 && name[stem..].iter().zip(VAULT.bytes()).all(|(&c, v)| c | 32 == (v as u16) | 32) { stem } else { name.len() };
    }
    match name.iter().rposition(|&c| c == DOT) {
        // A dot in front hides a file on other systems and is no ending. Nobody has endings with spaces in them.
        Some(dot) if dot > 0 && name.len() - dot <= 12 && !name[dot..].contains(&32) => dot,
        _ => name.len(),
    }
}

/// The name for the `n`th try: "plan.txt", "plan (2).txt", "plan (3).txt". One that has a number already counts on
/// from it, but not from a year.
pub fn numbered(name: &[u16], folder: bool, n: u32) -> Vec<u16> {
    if n <= 1 {
        return name.to_vec();
    }
    let (stem, end) = name.split_at(ending_at(name, folder));
    let text = String::from_utf16_lossy(stem);
    let has = text.strip_suffix(')').and_then(|t| t.rsplit_once(" (")).and_then(|(before, n)| Some((before.encode_utf16().count(), n.parse::<u32>().ok().filter(|n| (2..100).contains(n))?)));
    let (stem, number) = has.map_or((stem, n), |(len, had)| (&stem[..len], had + n - 1));
    let number: Vec<u16> = format!(" ({number})").encode_utf16().collect();
    [cut(stem, number.len() + end.len()), &number, end].concat()
}

/// The name a copy has while it is being made. Nothing opens a file with such an ending by mistake.
pub fn unfinished(name: &[u16], n: u32) -> Vec<u16> {
    let mark: Vec<u16> = if n > 1 { format!("{MARK} {n}") } else { MARK.into() }.encode_utf16().collect();
    [cut(name, mark.len()), &mark].concat()
}

/// Why Windows cannot use a name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NameTrouble {
    Empty,
    /// This letter means something else to Windows.
    Letter(char),
    /// Windows leaves spaces and dots at the end away, so other apps would not find the file.
    End,
    /// Windows keeps this name for itself, such as CON.
    Kept,
    Long,
}

pub fn trouble_with_name(name: &[u16]) -> Option<NameTrouble> {
    if name.is_empty() {
        return Some(NameTrouble::Empty);
    }
    if name.len() > MOST {
        return Some(NameTrouble::Long);
    }
    if let Some(&c) = name.iter().find(|&&c| c < 32 || r#"<>:"/\|?*"#.encode_utf16().any(|bad| bad == c)) {
        return Some(NameTrouble::Letter(char::from_u32(c as u32).unwrap_or(' ')));
    }
    if matches!(name.last(), Some(&(32 | DOT))) {
        return Some(NameTrouble::End);
    }
    let text = String::from_utf16_lossy(name).to_uppercase();
    let stem = text.split('.').next().unwrap_or("").trim_end();
    let port = |start: &str| stem.strip_prefix(start).is_some_and(|n| n.chars().count() == 1 && "123456789¹²³".contains(n));
    (matches!(stem, "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$") || port("COM") || port("LPT")).then_some(NameTrouble::Kept)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wide(t: &str) -> Vec<u16> {
        t.encode_utf16().collect()
    }

    #[test]
    fn numbers() {
        let next = |name: &str, folder, n| String::from_utf16(&numbered(&wide(name), folder, n)).unwrap();
        assert_eq!([next("a.txt", false, 1), next("a.txt", false, 2), next("a (2).txt", false, 2), next("a (2).txt", false, 3)], ["a.txt", "a (2).txt", "a (3).txt", "a (4).txt"]);
        assert_eq!([next("v1.2 final", true, 2), next("v1.2 final", false, 2), next(".gitignore", false, 2), next("no ending", false, 2)], ["v1.2 final (2)", "v1.2 final (2)", ".gitignore (2)", "no ending (2)"]);
        assert_eq!([next("Trip (2019).jpg", false, 2), next("x (0).txt", false, 2), next("(2)", true, 2)], ["Trip (2019) (2).jpg", "x (0) (2).txt", "(2) (2)"]);
        // The longest names stay within the limit and keep their ending. No letter is cut in half.
        let long = wide(&("😀".repeat(125) + "x.jpeg"));
        let made = numbered(&long, false, 2);
        assert!(made.len() <= 255 && made.ends_with(&wide(" (2).jpeg")) && String::from_utf16(&made).is_ok());
        let made = unfinished(&wide(&"😀".repeat(127)), 1);
        assert!(made.len() <= 255 && String::from_utf16(&made).unwrap().ends_with(MARK));
    }

    #[test]
    fn names_windows_can_use() {
        let bad = |name: &str| trouble_with_name(&wide(name));
        for good in ["a", "මගේ ගොනුව.txt", ".gitignore", "console.txt", "com10", "a.b.c", "CONTRACT"] {
            assert_eq!(bad(good), None, "{good}");
        }
        assert_eq!([bad(""), bad("a/b"), bad("a?"), bad("a "), bad("a."), bad("con"), bad("Com1.txt"), bad("lpt9")], [NameTrouble::Empty, NameTrouble::Letter('/'), NameTrouble::Letter('?'), NameTrouble::End, NameTrouble::End, NameTrouble::Kept, NameTrouble::Kept, NameTrouble::Kept].map(Some));
        assert_eq!(bad(&"x".repeat(256)), Some(NameTrouble::Long));
    }
}
