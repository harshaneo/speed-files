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
pub const COMPARE: Drawing = &[(AMBER, "M2 6h13l4 5h21v20H2z"), (YELLOW, "M0 17h42l-2.5 18H2.5z"), (GREEN, "M26 31h13l4 5h21v20H26z"), (LEAF, "M22 42h42l-2.5 18H24.5z")];
/// A sheet that only a question is left of.
pub const GONE: Drawing = &[(0xD3E2FB, "M12 4h28l14 14v42H12z"), (0x93B2E4, "M40 4l14 14H40z"), (BLUE, "M22 31a10 10 0 1 1 12.5 9.7V46h-5V36.5h2.5a5 5 0 1 0-5-5.5zM29.5 49h5v5h-5z")];
/// The sheet of a calendar, with days on which something came, changed or left.
pub const HAPPENED: Drawing = &[(0xD3E2FB, "M6 10h52v50H6z"), (RED, "M6 8h52v14H6z"), (SLATE, "M16 2h6v12h-6zM42 2h6v12h-6z"), (GREEN, "M13 28h10v10H13z"), (BLUE, "M27 28h10v10H27z"), (0x93B2E4, "M41 28h10v10H41zM27 43h10v10H27z"), (0x93B2E4, "M13 43h10v10H13z"), (ORANGE, "M41 43h10v10H41z")];
/// A sheet with a clock on it, for how it was before.
pub const OLDER: Drawing = &[(0xD3E2FB, "M8 2h28l14 14v42H8z"), (0x93B2E4, "M36 2l14 14H36z"), (BLUE, "M26 44a17 17 0 1 1 34 0a17 17 0 1 1-34 0z"), (WHITE, "M31 44a12 12 0 1 1 24 0a12 12 0 1 1-24 0z"), (DEEP, "M41 35h4v8.5l6 3.6-2 3.4-8-4.8z")];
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
const TAG_LIGHT: &str = "M3 13h38l7 6.5H3z";
const HOLE: &str = "M37 32a5 5 0 1 1 10 0a5 5 0 1 1-10 0z";
pub const TWICE: Drawing = &[(0x93B2E4, "M8 4h32v42H8z"), (BLUE, "M14 11h20v5H14z"), (0xD3E2FB, "M24 18h32v42H24z"), (BLUE, "M30 25h20v5H30zM30 35h20v4H30zM30 43h20v4H30z")];
/// Two photos, and a cup on the front one.
pub const BEST: Drawing = &[(0x93B2E4, "M4 6h40v30H4z"), (0xD3E2FB, "M12 16h48v40H12z"), (BLUE, "M16 20h40v32H16z"), (YELLOW, "M27 24h18v9a9 9 0 0 1-18 0zM34 40h4v5h-4zM29 45h14v4H29z")];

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
    pub const BACK: Drawing = &[(STEEL, "M3 11h18l-2 12H5z"), (GREEN, "M9.5 17V8H6l6-7 6 7h-3.5v9z")];
    pub const ADDRESS: Drawing = &[(BLUE, "M2 4h20v4H2zM2 10.5h20v4H2zM2 17h12v4H2z")];
    pub const LOCK: Drawing = &[(STEEL, "M6 11V7.5a6 6 0 0 1 12 0V11h-3.5V7.5a2.5 2.5 0 0 0-5 0V11z"), (BLUE, "M3 10h18v13H3z"), (YELLOW, "M10.5 14h3v5h-3z")];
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
    /// What happens by itself, as fast as lightning.
    pub const AUTOMATE: Drawing = &[(0x7C4DFF, "M13 0L3 13.5h7L7.5 24 21 9.5h-7.5L18 0z"), (0xBCA4FF, "M13 0L3 13.5h4L17 0z")];
    pub const EJECT: Drawing = &[(GREEN, "M12 2l10 11H2zM2 16h20v5H2z")];

    // ---------- On the strong colour at the very top, and what the looks are called after ----------
    pub const SIDES: Drawing = &[(PALE, "M1 4h10v17H1z"), (YELLOW, "M13 4h10v17H13z")];
    pub const LOOKS: Drawing = &[(PALE, "M0.5 12a11.5 11.5 0 1 1 23 0a11.5 11.5 0 1 1-23 0zM13 17.5a3 3 0 1 1 6 0a3 3 0 1 1-6 0z"), (RED, "M3.5 14a3 3 0 1 1 6 0a3 3 0 1 1-6 0z"), (GREEN, "M6 6.5a3 3 0 1 1 6 0a3 3 0 1 1-6 0z"), (ORANGE, "M13.5 8a3 3 0 1 1 6 0a3 3 0 1 1-6 0z")];
    pub const AS_WINDOWS: Drawing = &[(WHITE, "M3 4h18v12.5H3zM10 16.5h4v2.5h-4zM7 19h10v2H7z"), (DEEP, "M12 6h7v8.5h-7z")];
    pub const SKY_LOOK: Drawing = &[(YELLOW, "M11.5 8a4.5 4.5 0 1 1 9 0a4.5 4.5 0 1 1-9 0z"), (WHITE, "M6.5 20a4 4 0 0 1 0-8a5 5 0 0 1 9.5-1a4.5 4.5 0 0 1 1.5 9z")];
    pub const FIELD_LOOK: Drawing = &[(WHITE, "M11 11h2v11h-2z"), (0xC9F5B8, "M12 17A10 10 0 0 1 2 7A10 10 0 0 1 12 17z"), (YELLOW, "M12 12A10 10 0 0 1 22 2A10 10 0 0 1 12 12z")];
    pub const EVENING_LOOK: Drawing = &[(YELLOW, "M4.5 15a7.5 7.5 0 0 1 15 0z"), (WHITE, "M2.5 16.5h19v2h-19zM6 20h12v2H6z")];
    pub const NIGHT_LOOK: Drawing = &[(YELLOW, "M13.5 3a9.5 9.5 0 1 0 7.5 13.5A9 9 0 0 1 13.5 3z"), (WHITE, "M18.5 4l1.2 2.8L22.5 8l-2.8 1.2L18.5 12l-1.2-2.8L14.5 8l2.8-1.2z")];

    // ---------- To begin and to end ----------
    pub const START: Drawing = &[(GREEN, "M4 1l18 11L4 23z")];
    pub const STOP: Drawing = &[(RED, "M3 3h18v18H3z")];
    pub const PAUSE: Drawing = &[(ORANGE, "M3 2h7v20H3zM14 2h7v20h-7z")];
    pub const ONCE: Drawing = &[(BLUE, "M2 2l13 10L2 22zM17 2h4.5v20H17z")];
    pub const CLOSE: Drawing = &[(0x7088B5, "M4 1l8 8 8-8 3 3-8 8 8 8-3 3-8-8-8 8-3-3 8-8-8-8z")];
    pub const LEFT: Drawing = &[(0x7088B5, "M22 8H12V2L1 12l11 10v-6h10z")];
    pub const PREVIOUS: Drawing = &[(BLUE, "M16 1l4 4-7 7 7 7-4 4L5 12z")];
    pub const NEXT: Drawing = &[(BLUE, "M8 1l11 11L8 23l-4-4 7-7-7-7z")];
    pub const REPEAT: Drawing = &[(BLUE, "M12 4a9.5 9.5 0 1 0 9.5 9.5h-4A5.5 5.5 0 1 1 12 8v4l7-6-7-6z")];
    pub const REDO: Drawing = &[(GREEN, "M14 1v6H9a7.5 7.5 0 0 0 0 15h9v-4.5H9a3 3 0 0 1 0-6h5v6L23 9z")];
    pub const SAVE: Drawing = &[(BLUE, "M1 15h4v4h14v-4h4v8H1z"), (GREEN, "M9 1h6v8h4.5L12 17 4.5 9H9z")];
    pub const PLUS: Drawing = &[(GREEN, "M9.5 2h5v7.5H22v5h-7.5V22h-5v-7.5H2v-5h7.5z")];
    pub const MINUS: Drawing = &[(ORANGE, "M2 9.5h20v5H2z")];

    // ---------- To look at something, and to know more ----------
    pub const SHOW: Drawing = &[(PALE, "M1 2h22v20H1z"), (BLUE, "M13 4h8v8l-2.7-2.7-3.8 3.8-2.6-2.6L15.7 6.7zM11 20H3v-8l2.7 2.7 3.8-3.8 2.6 2.6L8.3 17.3z")];
    pub const INFO: Drawing = &[(BLUE, "M1 12a11 11 0 1 1 22 0a11 11 0 1 1-22 0z"), (WHITE, "M10.2 5h3.6v3.6h-3.6zM10.2 10.5h3.6V19h-3.6z")];
    pub const ASK: Drawing = &[(ORANGE, "M1 12a11 11 0 1 1 22 0a11 11 0 1 1-22 0z"), (WHITE, "M7.5 5h9v8h-3v2.5h-3v-5h3V8h-6zM10.5 17h3v3h-3z")];
    pub const MORE: Drawing = &[(BLUE, "M1 9.5h5v5H1zM9.5 9.5h5v5h-5zM18 9.5h5v5h-5z")];
    pub const EYE: Drawing = &[(BLUE, "M0 12L6 5h12l6 7-6 7H6z"), (WHITE, "M7.5 12a4.5 4.5 0 1 1 9 0a4.5 4.5 0 1 1-9 0z"), (DEEP, "M9.7 12a2.3 2.3 0 1 1 4.6 0a2.3 2.3 0 1 1-4.6 0z")];
    pub const EYE_SHUT: Drawing = &[(STEEL, "M0 12L6 5h12l6 7-6 7H6z"), (WHITE, "M7.5 12a4.5 4.5 0 1 1 9 0a4.5 4.5 0 1 1-9 0z"), (RED, "M3 20.5L18.5 1l3 2.5L6 23z")];
    pub const GLOBE: Drawing = &[(SKY, "M1 12a11 11 0 1 1 22 0a11 11 0 1 1-22 0z"), (GREEN, "M4.5 4.5L11 2.5l2.5 5-3.5 3-1 5-4.5-2-2.5-5zM14 12l7-1 .5 3-4.5 7-3.5-3z")];
    pub const SHIELD: Drawing = &[(GREEN, "M12 0l10 3.5V12l-3 7-7 5-7-5-3-7V3.5z"), (WHITE, "M5.5 11.5l2.5-2.5 2.8 2.8L16 6.5 18.5 9l-7.7 7.7z")];
    pub const ADMIN: Drawing = &[(BLUE, "M12 0l10 3.5V12l-3 7-7 5-7-5-3-7V3.5z"), (YELLOW, "M12 0l10 3.5V12H12zM12 12v12l-7-5-3-7z")];
    pub const NUMBER: Drawing = &[(0x7C4DFF, "M6 2h3.5v20H6zM14.5 2H18v20h-3.5z"), (0x7C4DFF, "M1 6.5h22V10H1zM1 14h22v3.5H1z")];

    // ---------- Windows, addresses and other apps ----------
    pub const WINDOW: Drawing = &[(BLUE, "M1 2h22v5H1z"), (PALE, "M1 7h22v13H1z"), (GREEN, "M15 11h4v4h4v4h-4v4h-4v-4h-4v-4h4z")];
    pub const WITH: Drawing = &[(BLUE, "M1 2h22v5H1z"), (PALE, "M1 7h22v15H1z"), (ORANGE, "M5 12.5h6V9l8 5.5-8 5.5v-3.5H5z")];
    pub const APPS: Drawing = &[(BLUE, "M1 1h10v10H1z"), (GREEN, "M13 1h10v10H13z"), (YELLOW, "M1 13h10v10H1z"), (RED, "M13 13h10v10H13z")];
    pub const TERMINAL: Drawing = &[(SLATE, "M1 3h22v18H1z"), (WHITE, "M4 8l2-2 5.5 5.5L6 17l-2-2 3.5-3.5zM12.5 14.5H19V17h-6.5z")];
    pub const TYPE: Drawing = &[(PALE, "M0 5h24v14H0z"), (BLUE, "M3 10.5h10v3H3z"), (RED, "M15.5 7.5h2.5v9h-2.5z")];
    pub const GO_TO: Drawing = &[(PALE, "M1 1h22v7H1z"), (GREEN, "M2 13.5h10V9.5l11 7-11 7v-4H2z")];
    pub const SHORTCUT: Drawing = &[(PALE, "M3 1h18v22H3z"), (BLUE, "M6.5 19.5V10H12V5.5l7 6-7 6V13H9.5v6.5z")];

    // ---------- Words that are typed ----------
    pub const CUT: Drawing = &[(STEEL, "M4.5 1h3.5l9 14-2.5 1.8z"), (SLATE, "M19.5 1H16L7 15l2.5 1.8z"), (RED, "M1.5 18.5a4.5 4.5 0 1 1 9 0a4.5 4.5 0 1 1-9 0zM4 18.5a2 2 0 1 0 4 0a2 2 0 1 0-4 0z"), (RED, "M13.5 18.5a4.5 4.5 0 1 1 9 0a4.5 4.5 0 1 1-9 0zM16 18.5a2 2 0 1 0 4 0a2 2 0 1 0-4 0z")];
    pub const PASTE: Drawing = &[(AMBER, "M2 3h20v20H2z"), (WHITE, "M5 7h14v13H5z"), (SLATE, "M7 0h10v6H7z"), (BLUE, "M7.5 9.5h9v2.5h-9zM7.5 14.5h9V17h-9z")];
    pub const MARK: Drawing = &[(BLUE, "M0 4h24v16H0z"), (WHITE, "M4 8h13v2.5H4zM4 13.5h9V16H4z")];

    // ---------- On the side, hidden, or with a colour ----------
    pub const PIN: Drawing = &[(STEEL, "M10.6 15h2.8v9h-2.8z"), (RED, "M6 0h12v3.5l-2.5 1.5v5.5L20 14v3.5H4V14l4.5-3.5V5L6 3.5z")];
    pub const UNPIN: Drawing = &[(STEEL, "M6 0h12v3.5l-2.5 1.5v5.5L20 14v3.5h-6.6V24h-2.8v-6.5H4V14l4.5-3.5V5L6 3.5z"), (RED, "M2 20.5L19.5 3l2.5 2.5L4.5 23z")];
    pub const LABEL: Drawing = &[(PINK, "M1 4h13l9 8-9 8H1z"), (WHITE, "M4 10.3h3.4v3.4H4z")];
    pub const OTHERS: Drawing = &[(GREEN, "M1 1h10v10H1zM13 13h10v10H13z"), (PALE, "M13 1h10v10H13zM1 13h10v10H1z")];

    // ---------- Photos, films and papers ----------
    pub const TURN: Drawing = &[(PALE, "M1 11h13v12H1z"), (BLUE, "M5 9V6.5a5.5 5.5 0 0 1 5.5-5.5h4A5.5 5.5 0 0 1 20 6.5V10h4l-6 7-6-7h4V6.5A1.5 1.5 0 0 0 14.5 5h-4A1.5 1.5 0 0 0 9 6.5V9z")];
    pub const TURN_LEFT: Drawing = &[(PALE, "M10 11h13v12H10z"), (BLUE, "M19 9V6.5a5.5 5.5 0 0 0-5.5-5.5h-4A5.5 5.5 0 0 0 4 6.5V10H0l6 7 6-7H8V6.5A1.5 1.5 0 0 1 9.5 5h4A1.5 1.5 0 0 1 15 6.5V9z")];
    pub const FLIP: Drawing = &[(STEEL, "M11 0h2v24h-2z"), (PALE, "M9 3v18H0z"), (BLUE, "M15 3v18h9z")];
    pub const FLIP_OVER: Drawing = &[(STEEL, "M0 11h24v2H0z"), (PALE, "M3 9h18V0z"), (BLUE, "M3 15h18v9z")];
    pub const CROP: Drawing = &[(GREEN, "M4.5 0H8v16h16v3.5H4.5z"), (SLATE, "M0 4.5h19.5V24H16V8H0z")];
    pub const PRINT: Drawing = &[(PALE, "M5 0h14v8H5z"), (SLATE, "M0 7h24v11H0z"), (PALE, "M5 13h14v11H5z"), (BLUE, "M7.5 15.5h9v2h-9zM7.5 19.5h9v2h-9z")];
    pub const DESKTOP: Drawing = &[(SLATE, "M0 1h24v17H0zM5 20.5h14V23H5z"), (SKY, "M2.5 3.5h19v12h-19z"), (GREEN, "M2.5 15.5V13L8 7.5l5 5 3-3 5.5 4.5v1.5z")];
    pub const CHANGE: Drawing = &[(BLUE, "M2 4h11V0l10 6-10 6V8H2z"), (GREEN, "M22 16H11v-4L1 18l10 6v-4h11z")];
    pub const FIT: Drawing = &[(ORANGE, "M10.5 1h3v22h-3z"), (BLUE, "M0 10h3.5V6l6 6-6 6v-4H0zM24 10h-3.5V6l-6 6 6 6v-4H24z")];
    pub const PAGES: Drawing = &[(RED, "M3 0h13l5 5v19H3z"), (ROSE, "M16 0l5 5h-5z"), (WHITE, "M6.5 9h11v2.5h-11zM6.5 14h11v2.5h-11zM6.5 19h7v2.5h-7z")];
    pub const JOIN: Drawing = &[(RED, "M1 0h9v12H1z"), (ORANGE, "M14 0h9v12h-9z"), (GREEN, "M9.5 11h5v5H20l-8 8-8-8h5.5z")];
    pub const OUT: Drawing = &[(PALE, "M3 1h15v22H3z"), (RED, "M10 12h13v5H10z")];

    // ---------- Folders and drives ----------
    pub const PLAIN: Drawing = &[(AMBER, "M2 4h7l2 3h11v3H2z"), (YELLOW, "M2 9h20v12H2z")];
    pub const EMPTY: Drawing = &[(AMBER, "M1 3h8.5l2 3H23v16H1zM4 9v10h16V9z")];
    pub const TIDY: Drawing = &[(STEEL, "M2 0h20v24H2z"), (GREEN, "M4.5 2.5h15v5h-15z"), (YELLOW, "M4.5 9.5h15v5h-15z"), (BLUE, "M4.5 16.5h15v5h-15z"), (WHITE, "M10 4h4v2h-4zM10 11h4v2h-4zM10 18h4v2h-4z")];
    pub const CLEAN: Drawing = &[(ORANGE, "M20 0l4 3-9.5 10.5-4-3.5z"), (SLATE, "M8.5 9L17 16l-2 2.7-9-7.2z"), (YELLOW, "M5 12.5l9 7.2L12 24H0z")];
    pub const FULL: Drawing = &[(PALE, "M1 12a11 11 0 1 1 22 0a11 11 0 1 1-22 0z"), (RED, "M12 12V1a11 11 0 1 1-11 11z")];
    pub const TWICE: Drawing = &[(ORANGE, "M0 4h11v16H0zM13 4h11v16H13z"), (WHITE, "M2.5 7.5h6V10h-6zM2.5 12h6v2.5h-6zM15.5 7.5h6V10h-6zM15.5 12h6v2.5h-6z")];
    pub const BEST: Drawing = &[(YELLOW, "M5 1h14v9a7 7 0 0 1-14 0z"), (ORANGE, "M0 3h4v3a4 4 0 0 0 1.5 3l.8 2.5A7 7 0 0 1 0 5zM24 3h-4v3a4 4 0 0 1-1.500 3l-.8 2.500A7 7 0 0 0 24 5zM10.500 16h3v4h-3z"), (SLATE, "M6 20h12v4H6z")];
    pub const WHERE_TO: Drawing = &[(AMBER, "M1 3h8.5l2 3H23v16H1z"), (WHITE, "M8 8h8.5v6.5h-3v1.5h-3v-4h3V10.5H8zM10.5 17.5h3v2.5h-3z")];
    pub const HAPPENED: Drawing = &[(PALE, "M1 5h22v18H1z"), (RED, "M1 3h22v6H1z"), (SLATE, "M5 0h3v5H5zM16 0h3v5h-3z"), (GREEN, "M4 11.5h4v4H4z"), (BLUE, "M10 11.5h4v4h-4z"), (ORANGE, "M16 17h4v4h-4z")];
    pub const NET: Drawing = &[(RED, "M1 12a11 11 0 1 1 22 0a11 11 0 1 1-22 0zM7 12a5 5 0 1 0 10 0a5 5 0 1 0-10 0z"), (SILVER, "M10 1.2h4v6.3h-4zM10 16.5h4v6.3h-4zM1.2 10h6.3v4H1.2zM16.5 10h6.3v4h-6.3z")];
    pub const STICK: Drawing = &[(STEEL, "M7 0h10v8H7z"), (SLATE, "M9 3h2v2.5H9zM13 3h2v2.5h-2z"), (BLUE, "M4 8h16v16H4z"), (WHITE, "M8.5 12h7v3h-7z")];
    pub const PHONE: Drawing = &[(SLATE, "M5 0h14v24H5z"), (SKY, "M7.5 3h9v16h-9z"), (WHITE, "M10.5 20.5h3v2h-3z")];
    pub const VAULT: Drawing = &[(SLATE, "M0 1h24v20H0zM3 21h5v3H3zM16 21h5v3h-5z"), (STEEL, "M3 4h18v14H3z"), (YELLOW, "M7.5 11a4.5 4.5 0 1 1 9 0a4.5 4.5 0 1 1-9 0z"), (SLATE, "M10.5 11a1.5 1.5 0 1 1 3 0a1.5 1.5 0 1 1-3 0z")];
    pub const UNLOCK: Drawing = &[(STEEL, "M6 10V6.5a6 6 0 0 1 12 0h-3.5a2.5 2.5 0 0 0-5 0V10z"), (BLUE, "M3 10h18v13H3z"), (YELLOW, "M10.5 14h3v5h-3z")];

    // ---------- With a pen ----------
    pub const PEN: Drawing = &[(GREEN, "M3 16.5L14.5 5l4.5 4.5L7.5 21H3z"), (SLATE, "M16 3.5L18.5 1 23 5.5 20.5 8z")];
    pub const NO_PEN: Drawing = &[(STEEL, "M3 16.5L14.5 5l4.5 4.5L7.5 21H3zM16 3.5L18.5 1 23 5.5 20.5 8z"), (RED, "M1 4l3-3 19 19-3 3z")];
}
