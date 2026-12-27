//! Every drawing, all our own: real things in solid colour, with a light and a shaded side.
//! The big ones stand on a box of 64, the small signs beside what you can do on one of 24.

use speed_window::Colour;

pub type Drawing = &'static [(Colour, &'static str)];

const WHITE: Colour = 0xFFFFFF;

const BLUE: Colour = 0x1466F0;
const PALE: Colour = 0x8DB9FF;
const SKY: Colour = 0x38B6FF;
const DEEP: Colour = 0x0B1F44;
const YELLOW: Colour = 0xFFC61A;
const LIGHT: Colour = 0xFFDF70;
const AMBER: Colour = 0xE08A00;
const GREEN: Colour = 0x12A150;
const LEAF: Colour = 0x5FD68C;
const RED: Colour = 0xE5261F;
const ROSE: Colour = 0xFF8C82;
const PINK: Colour = 0xD4148A;
const VIOLET: Colour = 0x5B2BE0;
const ORANGE: Colour = 0xF07800;
const STEEL: Colour = 0x8EA4C8;
const SILVER: Colour = 0xDCE6F7;
const SLATE: Colour = 0x53688F;

// ---------- Folders, and what lies on them ----------
pub const FOLDER: Drawing = &[(AMBER, "M4 9h20l6 7h30v36H4z"), (YELLOW, "M1 27h62l-4 30H5z"), (LIGHT, "M1 27h62l-.6 5H1.6z")];
/// A sheet of paper shows as soon as something is in it.
pub const FOLDER_FULL: Drawing = &[(AMBER, "M4 9h20l6 7h30v36H4z"), (WHITE, "M9 20h46v20H9z"), (YELLOW, "M1 27h62l-4 30H5z"), (LIGHT, "M1 27h62l-.6 5H1.6z")];
pub const LINES: Drawing = &[(WHITE, "M35 22h16l9 9v29H35z"), (PALE, "M51 22l9 9h-9z"), (BLUE, "M39 37h17v3H39zM39 43h17v3H39zM39 49h11v3H39z")];
pub const PHOTOS: Drawing = &[(WHITE, "M29 25h33v33H29z"), (SKY, "M32 28h27v23H32z"), (WHITE, "M51 31h5v5h-5z"), (GREEN, "M32 51V44l8-8 8 9 4-4 7 7v3z")];
pub const NOTE: Drawing = &[(PINK, "M37 24h23v25a7 7 0 1 1-5-6.7V32H42v22a7 7 0 1 1-5-6.7z")];
pub const PLAY: Drawing = &[(VIOLET, "M30 26h32v32H30z"), (WHITE, "M42 34l12 8-12 8zM32 29h4v4h-4zM32 37h4v4h-4zM32 45h4v4h-4zM56 29h4v4h-4zM56 37h4v4h-4zM56 45h4v4h-4z")];
pub const DOWN: Drawing = &[(GREEN, "M41 23h12v15h9L47 59 32 38h9z"), (LEAF, "M41 23h4v15h-4z")];
/// A folder that leads elsewhere, and one we may not look into.
pub const ARROW: Drawing = &[(WHITE, "M29 26h33v33H29z"), (BLUE, "M33 39h11v-8l14 11.5-14 11.5v-8H33z")];
pub const LOCK: Drawing = &[(SLATE, "M37 40v-7a8.5 8.5 0 0 1 17 0v7h-5v-7a3.5 3.5 0 0 0-7 0v7z"), (DEEP, "M32 39h27v20H32z"), (YELLOW, "M43 45h5v8h-5z")];

// ---------- The PC and what is on it ----------
pub const PC: Drawing = &[(DEEP, "M3 7h58v41H3z"), (SKY, "M7 11h50v33H7z"), (0x8AD8FF, "M7 11h32L17 44H7z"), (SLATE, "M27 48h10v5H27z"), (STEEL, "M17 53h30v5H17z")];
pub const DESKTOP: Drawing = &[(DEEP, "M3 7h58v41H3z"), (SKY, "M7 11h50v33H7z"), (GREEN, "M7 34h50v10H7z"), (AMBER, "M12 17h7l2 3h9v3H12z"), (YELLOW, "M12 22h18v9H12z"), (WHITE, "M37 17h11v14H37z"), (BLUE, "M39 21h7v2h-7zM39 25h7v2h-7z"), (SLATE, "M27 48h10v5H27z"), (STEEL, "M17 53h30v5H17z")];
pub const DISK: Drawing = &[(SILVER, "M12 17h40l9 19H3z"), (STEEL, "M3 36h58v17H3z"), (SLATE, "M9 43h26v4H9z"), (LEAF, "M49 42h7v6h-7z")];
pub const NET: Drawing = &[(SILVER, "M12 8h40l9 17H3z"), (STEEL, "M3 25h58v15H3z"), (SLATE, "M9 31h26v4H9z"), (LEAF, "M49 30h7v5h-7z"), (BLUE, "M29 40h6v9h22v6H7v-6h22z")];
pub const USB: Drawing = &[(SILVER, "M22 4h20v17H22z"), (SLATE, "M26 9h4v5h-4zM34 9h4v5h-4z"), (ORANGE, "M16 21h32v39H16z"), (YELLOW, "M16 21h8v39h-8z"), (WHITE, "M31 48h10v5H31z")];
pub const PHONE: Drawing = &[(DEEP, "M16 2h32v60H16z"), (SKY, "M20 8h24v42H20z"), (0x8AD8FF, "M20 8h20L20 42z"), (STEEL, "M27 54h10v4H27z")];
pub const USED: Drawing = &[(BLUE, "M4 32a28 28 0 1 1 56 0a28 28 0 1 1-56 0z"), (WHITE, "M11 32a21 21 0 1 1 42 0a21 21 0 1 1-42 0z"), (DEEP, "M29.5 16h5v15l10 6-2.5 4.3L29.5 34z")];
pub const FOUND: Drawing = &[(PALE, "M6 26a20 20 0 1 1 40 0a20 20 0 1 1-40 0z"), (WHITE, "M13 26a13 13 0 1 1 26 0a13 13 0 1 1-26 0z"), (AMBER, "M39 45l6-6 16 16-6 6z")];
pub const BIGGEST: Drawing = &[(LEAF, "M6 38h14v20H6z"), (GREEN, "M25 24h14v34H25z"), (BLUE, "M44 6h14v52H44z")];
/// A folder one can look through, and two that are held next to each other.
pub const HOLLOW: Drawing = &[(AMBER, "M4 9h20l6 7h30v41H4z"), (WHITE, "M10 27h44v24H10z")];
pub const COMPARE: Drawing = &[(AMBER, "M2 6h13l4 5h21v20H2z"), (YELLOW, "M0 17h42l-2.500 18H2.500z"), (GREEN, "M26 31h13l4 5h21v20H26z"), (LEAF, "M22 42h42l-2.500 18H24.500z")];
/// A sheet that only a question is left of.
pub const GONE: Drawing = &[(0xD3E2FB, "M12 4h28l14 14v42H12z"), (0x93B2E4, "M40 4l14 14H40z"), (BLUE, "M22 31a10 10 0 1 1 12.500 9.700V46h-5V36.500h2.500a5 5 0 1 0-5-5.500zM29.500 49h5v5h-5z")];
/// A paper label with a hole for the string, in every colour there is.
pub const LABELS: [Drawing; 6] = [
    &[(RED, TAG), (ROSE, TAG_LIGHT), (WHITE, HOLE)],
    &[(ORANGE, TAG), (0xFFB05C, TAG_LIGHT), (WHITE, HOLE)],
    &[(YELLOW, TAG), (LIGHT, TAG_LIGHT), (WHITE, HOLE)],
    &[(GREEN, TAG), (LEAF, TAG_LIGHT), (WHITE, HOLE)],
    &[(BLUE, TAG), (PALE, TAG_LIGHT), (WHITE, HOLE)],
    &[(VIOLET, TAG), (0xA48BFF, TAG_LIGHT), (WHITE, HOLE)],
];
pub const TAG: &str = "M3 13h38l20 19-20 19H3z";
const TAG_LIGHT: &str = "M3 13h38l7 6.500H3z";
const HOLE: &str = "M37 32a5 5 0 1 1 10 0a5 5 0 1 1-10 0z";
pub const TWICE: Drawing = &[(0x93B2E4, "M8 4h32v42H8z"), (BLUE, "M14 11h20v5H14z"), (0xD3E2FB, "M24 18h32v42H24z"), (BLUE, "M30 25h20v5H30zM30 35h20v4H30zM30 43h20v4H30z")];

// ---------- Files ----------
pub const DOCUMENT: Drawing = &[(0xD3E2FB, "M12 4h28l14 14v42H12z"), (0x93B2E4, "M40 4l14 14H40z"), (BLUE, "M18 23h22v6H18zM18 34h30v4H18zM18 42h30v4H18zM18 50h19v4H18z")];
pub const TEXT: Drawing = &[(0xD3E2FB, "M12 4h28l14 14v42H12z"), (0x93B2E4, "M40 4l14 14H40z"), (SLATE, "M18 24h25v3H18zM18 31h30v3H18zM18 38h27v3H18zM18 45h30v3H18zM18 52h16v3H18z")];
pub const SHEET: Drawing = &[(0xD3E2FB, "M12 4h28l14 14v42H12z"), (0x93B2E4, "M40 4l14 14H40z"), (GREEN, "M17 23h32v8H17z"), (WHITE, "M17 33h9v6h-9zM28 33h9v6h-9zM39 33h10v6H39zM17 41h9v6h-9zM39 41h10v6H39zM28 49h9v6h-9zM39 49h10v6H39z"), (LEAF, "M28 41h9v6h-9zM17 49h9v6h-9z")];
pub const PDF: Drawing = &[(RED, "M12 4h28l14 14v42H12z"), (ROSE, "M40 4l14 14H40z"), (WHITE, "M18 26h30v5H18zM18 36h30v5H18zM18 46h18v5H18z")];
pub const SLIDES: Drawing = &[(ORANGE, "M4 10h56v38H4z"), (WHITE, "M9 15h46v28H9z"), (ORANGE, "M15 31h7v8h-7zM26 25h7v14h-7zM37 19h7v20h-7z"), (SLATE, "M29 48h6v6h9v4H20v-4h9z")];
pub const ZIP: Drawing = &[(0xF0C07A, "M12 8h40l8 14H4z"), (0xCC8C3E, "M4 22h56v36H4z"), (0x8A5216, "M27 8h10l1 14v13H26V22z"), (0xFFE3B3, "M41 45h13v7H41z")];
pub const MUSIC: Drawing = &[(PINK, "M12 4h28l14 14v42H12z"), (0xFF9BD3, "M40 4l14 14H40z"), (WHITE, "M25 25h20v20a6 6 0 1 1-4-5.6V31H29v18a6 6 0 1 1-4-5.6z")];
pub const VIDEO: Drawing = &[(VIOLET, "M4 10h56v44H4z"), (WHITE, "M26 22l17 10-17 10zM7 14h6v6H7zM7 25h6v6H7zM7 36h6v6H7zM7 46h6v5H7zM51 14h6v6h-6zM51 25h6v6h-6zM51 36h6v6h-6zM51 46h6v5h-6z")];
pub const PHOTO: Drawing = &[(SILVER, "M2 8h60v48H2z"), (WHITE, "M4 10h56v44H4z"), (SKY, "M6 12h52v36H6z"), (GREEN, "M6 48V38l14-14 14 14 8-8 16 14v4z"), (YELLOW, "M44 16h8v8h-8z")];
pub const APP: Drawing = &[(BLUE, "M4 8h56v48H4z"), (DEEP, "M4 8h56v10H4z"), (WHITE, "M9 11h5v4H9zM17 11h5v4h-5z"), (YELLOW, "M13 25h16v11H13z"), (PALE, "M35 25h16v11H35zM13 41h16v9H13z"), (LEAF, "M35 41h16v9H35z")];
pub const OTHER: Drawing = &[(0xD3E2FB, "M12 4h28l14 14v42H12z"), (0x93B2E4, "M40 4l14 14H40z"), (0x93B2E4, "M18 28h20v4H18zM18 38h28v4H18z")];

// ---------- Signs, on a box of 24 ----------
pub mod sign {
    use super::*;

    pub const OPEN: Drawing = &[(BLUE, "M2 8h10V2l11 10-11 10v-6H2z")];
    pub const RENAME: Drawing = &[(ORANGE, "M3 16.5L14.5 5l4.5 4.5L7.5 21H3z"), (RED, "M16 3.5L18.5 1 23 5.5 20.5 8z")];
    pub const MOVE: Drawing = &[(AMBER, "M2 4h7l2 3h11v3H2z"), (YELLOW, "M2 9h20v12H2z"), (BLUE, "M7 13h5v-3l7 5-7 5v-3H7z")];
    pub const COPY: Drawing = &[(PALE, "M2 1h13v16H2z"), (BLUE, "M9 7h13v16H9z")];
    pub const ZIP: Drawing = &[(0xF0C07A, "M5 3h14l3 6H2z"), (0xCC8C3E, "M2 9h20v13H2z"), (0x8A5216, "M10 3h4v11h-4z")];
    pub const UNZIP: Drawing = &[(0xCC8C3E, "M2 12h20v11H2z"), (GREEN, "M9.5 10V7H6l6-7 6 7h-3.5v3z")];
    pub const BACK: Drawing = &[(STEEL, "M3 11h18l-2 12H5z"), (GREEN, "M9.500 17V8H6l6-7 6 7h-3.500v9z")];
    pub const ADDRESS: Drawing = &[(BLUE, "M2 4h20v4H2zM2 10.5h20v4H2zM2 17h12v4H2z")];
    pub const LOCK: Drawing = &[(SLATE, "M6 11V7.5a6 6 0 0 1 12 0V11h-3.5V7.5a2.5 2.5 0 0 0-5 0V11z"), (DEEP, "M3 10h18v13H3z"), (YELLOW, "M10.5 14h3v5h-3z")];
    pub const DELETE: Drawing = &[(RED, "M4 8h16l-2 15H6z"), (0xA31510, "M2 3h7V1h6v2h7v4H2z")];
    pub const FIND: Drawing = &[(BLUE, "M1 9.5a8.5 8.5 0 1 1 17 0a8.5 8.5 0 1 1-17 0zM5 9.5a4.5 4.5 0 1 1 9 0a4.5 4.5 0 1 1-9 0z"), (AMBER, "M13.5 16.5l3-3 7 7-3 3z")];
    pub const PICK: Drawing = &[(GREEN, "M1 13l4-4 5 5L20 4l4 4-14 14z")];
    pub const NOTE: Drawing = &[(PALE, "M3 1h15v21H3z"), (BLUE, "M6 5h9v2.5H6zM6 10h9v2.5H6z"), (GREEN, "M15 12h4v4h4v4h-4v4h-4v-4h-4v-4h4z")];
    pub const FOLDER: Drawing = &[(AMBER, "M2 4h7l2 3h11v3H2z"), (YELLOW, "M2 9h20v12H2z"), (GREEN, "M15 12h4v4h4v4h-4v4h-4v-4h-4v-4h4z")];
    pub const BIG: Drawing = &[(LEAF, "M2 14h5v8H2z"), (GREEN, "M9.5 8h5v14h-5z"), (BLUE, "M17 2h5v20h-5z")];
    pub const UNDO: Drawing = &[(ORANGE, "M10 1v6h5a7.5 7.5 0 0 1 0 15H6v-4.5h9a3 3 0 0 0 0-6h-5v6L1 9z")];
    pub const TAB: Drawing = &[(BLUE, "M1 9h7V4h9v5h6v12H1z")];
    pub const SIDE: Drawing = &[(PALE, "M1 4h10v17H1z"), (BLUE, "M13 4h10v17H13z")];
    pub const USED: Drawing = &[(BLUE, "M1 12a11 11 0 1 1 22 0a11 11 0 1 1-22 0z"), (WHITE, "M10.5 5h3v6l4.5 3-1.7 2.5-5.8-3.8z")];
    pub const EJECT: Drawing = &[(GREEN, "M12 2l10 11H2zM2 16h20v5H2z")];
}
