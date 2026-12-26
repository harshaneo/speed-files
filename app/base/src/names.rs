//! Names exactly as they are, and a plain form of them for finding.
//!
//! Windows lets a file have a name that is not proper text (half of a two-part character). Such names are rare
//! but real, and a file explorer that cannot open or show them loses files. So names are kept as bytes that can
//! always be turned back into the very same name.

use crate::windows;

/// Adds a Windows name to `out`. Proper text becomes UTF-8; a stray half becomes three bytes that UTF-8 never uses.
pub fn push(name: &[u16], out: &mut Vec<u8>) {
    for c in char::decode_utf16(name.iter().copied()) {
        match c {
            Ok(c) => out.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes()),
            Err(half) => {
                let n = half.unpaired_surrogate();
                out.extend([0xED, 0x80 | (n >> 6 & 0x3F) as u8, 0x80 | (n & 0x3F) as u8]);
            }
        }
    }
}

/// The exact Windows name again.
pub fn wide(name: &[u8], out: &mut Vec<u16>) {
    if let Ok(text) = std::str::from_utf8(name) {
        out.extend(text.encode_utf16());
        return;
    }
    let mut rest = name;
    while !rest.is_empty() {
        let good = match std::str::from_utf8(rest) {
            Ok(_) => rest.len(),
            Err(e) => e.valid_up_to(),
        };
        let (text, more) = rest.split_at(good);
        out.extend(String::from_utf8_lossy(text).encode_utf16());
        // What stops the text is always one of our three-byte halves.
        let [_, b, c, after @ ..] = more else { return };
        out.push(0xD000 | u16::from(b & 0x3F) << 6 | u16::from(c & 0x3F));
        rest = after;
    }
}

/// The name for showing on screen. A stray half is shown as �.
pub fn text(name: &[u8]) -> String {
    let mut units = Vec::new();
    wide(name, &mut units);
    String::from_utf16_lossy(&units)
}

/// One bit for each letter in a plain name. A name without all the letters of a word cannot hold that word, and this
/// says so without looking at the name itself.
pub fn letters(plain: &[u8]) -> u32 {
    plain.iter().fold(0, |all, &b| {
        all | 1 << match b {
            b'a'..=b'z' => b - b'a',
            b'0'..=b'9' => 26 + b % 4,
            b'.' | b' ' | b'_' | b'-' => 30,
            _ => 31,
        }
    })
}

/// Adds the plain form: small letters, no accents. "Résumé" and "RESUME" both become "resume".
pub fn push_plain(name: &[u16], out: &mut Vec<u8>) {
    if name.iter().all(|&c| c < 0x80) {
        out.extend(name.iter().map(|&c| (c as u8).to_ascii_lowercase()));
        return;
    }
    let split = windows::split_accents(name);
    let units = split.as_deref().unwrap_or(name);
    let mut plain = Vec::with_capacity(units.len());
    for c in char::decode_utf16(units.iter().copied()) {
        match c {
            Ok('\u{300}'..='\u{36F}') => {}
            Ok(c) => c.to_lowercase().filter(|c| !matches!(c, '\u{300}'..='\u{36F}')).for_each(|c| plain.extend_from_slice(c.encode_utf16(&mut [0; 2]))),
            Err(half) => plain.push(half.unpaired_surrogate()),
        }
    }
    push(&plain, out);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn there_and_back(name: &[u16]) {
        let (mut bytes, mut again) = (Vec::new(), Vec::new());
        push(name, &mut bytes);
        wide(&bytes, &mut again);
        assert_eq!(again, name, "{name:x?}");
    }

    #[test]
    fn every_name_comes_back_the_same() {
        for unit in 1..=0xFFFF {
            there_and_back(&[unit]);
            there_and_back(&[0x61, unit, 0xE9, unit, 0x7A]);
        }
        there_and_back(&[0xD83D, 0xDE00]); // a whole emoji
        there_and_back(&[0xDE00, 0xD83D, 0xD83D, 0xDE00, 0xD83D]); // halves the wrong way round, then a whole one
    }

    #[test]
    fn plain_form() {
        let plain = |s: &str| {
            let mut out = Vec::new();
            push_plain(&s.encode_utf16().collect::<Vec<_>>(), &mut out);
            String::from_utf8(out).unwrap()
        };
        assert_eq!(plain("RESUME.PDF"), "resume.pdf");
        assert_eq!(plain("Résumé.pdf"), "resume.pdf");
        assert_eq!(plain("re\u{301}sume\u{301}"), "resume");
        assert_eq!(plain("ÅNGSTRÖM İ"), "angstrom i");
        // Vowel signs are split up too. That is fine, because what is typed is split the same way.
        assert!(plain("මගේ ගොනුව 2.txt").contains(&plain("ගොනුව")));
        assert_eq!(plain("ගේ"), plain("ගෙ\u{DCA}"));
        assert_ne!(plain("ගේ"), plain("ගො"));
        assert_eq!(plain("日本 😀"), "日本 😀");
    }
}
