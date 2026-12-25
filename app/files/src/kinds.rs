//! What kind of thing a file is, and the icon and colour each kind has.
//! Folders are wide, files are tall, and both have one corner cut at 45 degrees.

use speed_base::windows::Known;
use speed_window::{Rect, rect};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
        "zip" | "rar" | "7z" | "gz" | "tar" | "xz" | "cab" | "iso" => Kind::Zip,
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
        Kind::Zip => "Zip".into(),
        Kind::Music => "Music".into(),
        Kind::Video => "Video".into(),
        Kind::App if name.to_ascii_lowercase().ends_with(".lnk") => "Shortcut".into(),
        Kind::App => "App".into(),
        Kind::Other => ending(name).map_or("File".into(), |e| format!("{} file", e.to_uppercase())),
    }
}

const WIDE: &str = "M4 7h18l7 7h15v27H4z";
const TALL: &str = "M9 4h18l12 12v28H9z";
const DISK: [&str; 2] = ["M4 16h40v28H4z", "M11 33h15v4H11zM33 32h5v5h-5z"];
/// The last part is drawn over the cut in the icon's own colour.
const STICK: [&str; 3] = ["M16 4h16v13h4v27H12V17h4z", "M19 7h10v10H19z", "M21 10h2v3h-2zM25 10h2v3h-2z"];

const LINES: &str = "M16 21h16v3H16zM16 27h16v3H16zM16 33h10v3H16z";
const PHOTO: &str = "M13 36l7-10 5 6 4-5 7 9zM29 19a3 3 0 1 1 0 6 3 3 0 0 1 0-6z";
const PDF: &str = "M16 20h8v8h-8zM27 20h5v3h-5zM27 25h5v3h-5zM16 31h16v3H16z";
const SHEET: &str = "M15 20h7v6h-7zM25 20h8v6h-8zM15 29h7v7h-7zM25 29h8v7h-8z";
const SLIDES: &str = "M14 20h20v13H14zM22 33h4v4h-4z";
const ZIP: &str = "M22 16h4v4h-4zM22 23h4v4h-4zM21 30h6v7h-6z";
const NOTE: &str = "M19 19h13v13a4 4 0 1 1-3-3.9V23h-7v12a4 4 0 1 1-3-3.9z";
const PLAY: &str = "M18 19l15 9-15 9z";
const DOWN: &str = "M22 18h4v8h6l-8 10-8-10h6z";
const SCREEN: &str = "M14 20h20v12H14zM20 34h8v3h-8z";
/// An app: a window with its bar.
const WINDOW: &str = "M15 21h18v4H15zM15 27h18v9H15z";
/// A folder that leads elsewhere, or that we may not look inside.
const ARROW: &str = "M15 25h10v-5l9 8-9 8v-5H15z";
const LOCK: &str = "M17 25h14v11H17zM20 19h8v6h-3v-3h-2v3h-3z";

/// Everything needed to draw one icon: shape, what is cut out of it, and what is drawn into the cut.
#[derive(Clone, Copy)]
pub struct Icon {
    pub shape: &'static str,
    pub cut: &'static str,
    pub over: &'static str,
    /// The part of the drawing to show, so that it stands on its own left and bottom edge.
    pub view: Rect,
}

const fn icon(shape: &'static str, cut: &'static str, left: f32, top: f32) -> Icon {
    Icon { shape, cut, over: "", view: rect(left, top, 48.0, 44.0) }
}

pub fn drive(stick: bool) -> Icon {
    if stick { Icon { over: STICK[2], ..icon(STICK[0], STICK[1], 12.0, 0.0) } } else { icon(DISK[0], DISK[1], 4.0, 0.0) }
}

const PHONE: [&str; 2] = ["M12 2h24v42H12z", "M15 7h18v27H15zM21 37h6v3h-6z"];

pub fn phone() -> Icon {
    icon(PHONE[0], PHONE[1], 12.0, 0.0)
}

/// A screen on its foot.
pub fn this_pc() -> Icon {
    icon("M4 7h40v27H29v5h7v5H12v-5h7v-5H4z", "M10 13h28v15H10z", 4.0, 0.0)
}

pub fn folder(known: Option<Known>, link: bool, closed: bool) -> Icon {
    let cut = match known {
        Some(Known::Desktop) => SCREEN,
        Some(Known::Documents) => LINES,
        Some(Known::Downloads) => DOWN,
        Some(Known::Pictures) => PHOTO,
        Some(Known::Music) => NOTE,
        Some(Known::Videos) => PLAY,
        None if closed => LOCK,
        None if link => ARROW,
        None => "",
    };
    icon(WIDE, cut, 4.0, -3.0)
}

pub fn file(kind: Kind) -> Icon {
    let cut = match kind {
        Kind::Photo => PHOTO,
        Kind::Pdf => PDF,
        Kind::Document => LINES,
        Kind::Text => LINES,
        Kind::Sheet => SHEET,
        Kind::Slides => SLIDES,
        Kind::Zip => ZIP,
        Kind::Music => NOTE,
        Kind::Video => PLAY,
        Kind::App => WINDOW,
        Kind::Other => "",
    };
    icon(TALL, cut, 9.0, 0.0)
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
