//! What kind of thing a file is, and the drawing each kind has.

use crate::drawings::{self, Drawing};
use speed_base::windows::{DriveKind, Known};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Photo,
    Pdf,
    Document,
    Text,
    Sheet,
    Slides,
    Zip,
    Music,
    Video,
    App,
    Other,
}

/// The part after the last dot, if there is one that looks like an ending.
pub fn ending(name: &str) -> Option<&str> {
    let (stem, end) = name.rsplit_once('.')?;
    (!stem.is_empty() && !end.is_empty() && end.len() <= 10 && end.bytes().all(|b| b.is_ascii_alphanumeric())).then_some(end)
}

pub fn kind(name: &str) -> Kind {
    let end = ending(name).unwrap_or("").to_ascii_lowercase();
    match end.as_str() {
        "jpg" | "jpeg" | "png" | "gif" | "bmp" | "webp" | "heic" | "heif" | "avif" | "tif" | "tiff" | "jfif" | "ico" | "dng" | "cr2" | "nef" | "arw" => Kind::Photo,
        "pdf" => Kind::Pdf,
        "doc" | "docx" | "odt" | "rtf" | "dotx" | "pages" | "epub" => Kind::Document,
        "txt" | "md" | "log" | "ini" | "json" | "xml" | "html" | "htm" | "css" | "js" | "ts" | "rs" | "py" | "c" | "h" | "cpp" | "cs" | "java" | "toml" | "yaml" | "yml" | "srt" => Kind::Text,
        "xls" | "xlsx" | "ods" | "csv" | "xlsm" => Kind::Sheet,
        "ppt" | "pptx" | "odp" | "pps" | "ppsx" => Kind::Slides,
        "zip" | "rar" | "7z" | "gz" | "tar" | "xz" | "tgz" | "bz2" | "tbz2" | "cab" | "iso" => Kind::Zip,
        "mp3" | "wav" | "flac" | "m4a" | "ogg" | "aac" | "wma" | "opus" | "mid" => Kind::Music,
        "mp4" | "mkv" | "avi" | "mov" | "webm" | "wmv" | "m4v" | "flv" | "mpg" | "mpeg" => Kind::Video,
        "exe" | "msi" | "msix" | "appx" | "lnk" | "bat" | "cmd" | "ps1" | "scr" => Kind::App,
        _ => Kind::Other,
    }
}

/// What to call it. Kinds we do not know are named after their ending, which says more than "file".
pub fn called(name: &str) -> String {
    match kind(name) {
        Kind::Photo => "Photo".into(),
        Kind::Pdf => "PDF".into(),
        Kind::Document => "Document".into(),
        Kind::Text => "Text".into(),
        Kind::Sheet => "Spreadsheet".into(),
        Kind::Slides => "Slides".into(),
        Kind::Zip => ending(name).filter(|e| !e.eq_ignore_ascii_case("zip")).map_or("Zip".into(), str::to_uppercase),
        Kind::Music => "Music".into(),
        Kind::Video => "Video".into(),
        Kind::App if name.to_ascii_lowercase().ends_with(".lnk") => "Shortcut".into(),
        Kind::App => "App".into(),
        Kind::Other => ending(name).map_or("File".into(), |e| format!("{} file", e.to_uppercase())),
    }
}

/// Everything needed to draw one thing: the thing itself, and what lies on it.
#[derive(Clone, Copy)]
pub struct Icon {
    pub base: Drawing,
    pub on: Drawing,
}

const fn icon(base: Drawing) -> Icon {
    Icon { base, on: &[] }
}

pub const THIS_PC: Icon = icon(drawings::PC);
pub const USED: Icon = icon(drawings::USED);
pub const FOUND: Icon = icon(drawings::FOUND);
pub const BIGGEST: Icon = icon(drawings::BIGGEST);
pub const TWICE: Icon = icon(drawings::TWICE);
pub const BEST: Icon = icon(drawings::BEST);
pub const HOLLOW: Icon = icon(drawings::HOLLOW);
pub const GONE: Icon = icon(drawings::GONE);
pub const HAPPENED: Icon = icon(drawings::HAPPENED);
pub const OLDER: Icon = icon(drawings::OLDER);
pub const COMPARE: Icon = icon(drawings::COMPARE);

/// A colour that things can be marked with.
pub struct Label {
    pub name: &'static str,
    pub icon: Icon,
}

/// Their names are also what is kept between starts, so they never change.
pub const LABELS: [Label; 6] = [
    Label { name: "Red", icon: icon(drawings::LABELS[0]) },
    Label { name: "Orange", icon: icon(drawings::LABELS[1]) },
    Label { name: "Yellow", icon: icon(drawings::LABELS[2]) },
    Label { name: "Green", icon: icon(drawings::LABELS[3]) },
    Label { name: "Blue", icon: icon(drawings::LABELS[4]) },
    Label { name: "Violet", icon: icon(drawings::LABELS[5]) },
];

pub fn label(n: u8) -> &'static Label {
    const ALL: &[Label; 6] = &LABELS;
    &ALL[n as usize % ALL.len()]
}
pub const PHONE: Icon = icon(drawings::PHONE);

pub fn drive(kind: DriveKind, can_leave: bool) -> Icon {
    icon(match kind {
        _ if can_leave => drawings::USB,
        DriveKind::Removable => drawings::USB,
        DriveKind::Network => drawings::NET,
        _ => drawings::DISK,
    })
}

/// A folder that has something in it is `full`.
pub fn folder(known: Option<Known>, link: bool, closed: bool, full: bool) -> Icon {
    let on = match known {
        Some(Known::Desktop) => return icon(drawings::DESKTOP),
        Some(Known::Documents) => drawings::LINES,
        Some(Known::Downloads) => drawings::DOWN,
        Some(Known::Pictures) => drawings::PHOTOS,
        Some(Known::Music) => drawings::NOTE,
        Some(Known::Videos) => drawings::PLAY,
        None if closed => drawings::LOCK,
        None if link => drawings::ARROW,
        None => &[],
    };
    Icon { base: if full { drawings::FOLDER_FULL } else { drawings::FOLDER }, on }
}

pub fn file(kind: Kind) -> Icon {
    icon(match kind {
        Kind::Photo => drawings::PHOTO,
        Kind::Pdf => drawings::PDF,
        Kind::Document => drawings::DOCUMENT,
        Kind::Text => drawings::TEXT,
        Kind::Sheet => drawings::SHEET,
        Kind::Slides => drawings::SLIDES,
        Kind::Zip => drawings::ZIP,
        Kind::Music => drawings::MUSIC,
        Kind::Video => drawings::VIDEO,
        Kind::App => drawings::APP,
        Kind::Other => drawings::OTHER,
    })
}

/// What a whole group of this kind is called.
pub fn group(kind: Kind) -> &'static str {
    match kind {
        Kind::Photo => "Photos",
        Kind::Pdf => "PDFs",
        Kind::Document => "Documents",
        Kind::Text => "Texts",
        Kind::Sheet => "Spreadsheets",
        Kind::Slides => "Slides",
        Kind::Zip => "Zips",
        Kind::Music => "Music",
        Kind::Video => "Videos",
        Kind::App => "Apps",
        Kind::Other => "Other files",
    }
}

pub fn known_name(known: Known) -> &'static str {
    match known {
        Known::Desktop => "Desktop",
        Known::Documents => "Documents",
        Known::Downloads => "Downloads",
        Known::Pictures => "Pictures",
        Known::Music => "Music",
        Known::Videos => "Videos",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_of_files() {
        assert_eq!((kind("IMG_2.JPG"), kind("a.b.pdf"), kind("setup.exe"), kind("noending"), kind(".gitignore")), (Kind::Photo, Kind::Pdf, Kind::App, Kind::Other, Kind::Other));
        assert_eq!((called("x.dll"), called("noending"), called("Game.lnk"), called("v1.2 final")), ("DLL file".into(), "File".into(), "Shortcut".into(), "File".into()));
    }
}
