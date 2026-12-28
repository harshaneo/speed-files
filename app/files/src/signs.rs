//! Which small sign belongs to what can be done. One list for menus and buttons, so that the same thing always has the
//! same sign, and whoever knows it in one place finds it in all of them.

use crate::drawings::{Drawing, sign::*};
use crate::hands::Do;
use crate::{Act, automate, book, clean, older, secret, stick, tidy, trim};
use speed_change::Way;

/// None for what is only a choice, like a colour or a time. It is known by its words, or has its own colour.
pub fn of(what: Do) -> Option<Drawing> {
    Some(match what {
        Do::Open => OPEN,
        Do::Big => SHOW,
        Do::InTab | Do::NewTab | Do::Reopen => TAB,
        Do::Move | Do::Put => MOVE,
        Do::Copy | Do::Twin | Do::CopyWords | Do::CopyNumber => COPY,
        Do::Rename => RENAME,
        Do::Delete | Do::ForGood | Do::BinBad | Do::Forget | Do::LetGo => DELETE,
        Do::OpenWith => WITH,
        Do::Admin => ADMIN,
        Do::Details | Do::Known | Do::AboutHappened => INFO,
        Do::ReadOnly(true) => NO_PEN,
        Do::ReadOnly(false) => PEN,
        Do::Others => APPS,
        Do::NewFolder | Do::Gather => FOLDER,
        Do::NewFile => NOTE,
        Do::CopyPath | Do::CopyOrigin | Do::CopyWas => ADDRESS,
        Do::ToAddress => TYPE,
        Do::ToCopied => GO_TO,
        Do::CutWords | Do::CutFilm => CUT,
        Do::PasteWords | Do::PutPicture | Do::PutWords => PASTE,
        Do::MarkWords => MARK,
        Do::Pin => PIN,
        Do::Unpin | Do::DropSearch(_) => UNPIN,
        Do::Hidden(true) | Do::Veil(false) => EYE,
        Do::Hidden(false) | Do::Veil(true) => EYE_SHUT,
        Do::Pack => ZIP,
        Do::Unpack => UNZIP,
        Do::Shortcut => SHORTCUT,
        Do::Terminal => TERMINAL,
        Do::NewWindow => WINDOW,
        Do::PickRest | Do::PickMissing => OTHERS,
        Do::PickAll | Do::PickMore | Do::PickExtra | Do::DoSame => PICK,
        Do::Turn(Way::Right) | Do::Flips | Do::CropTurn => TURN,
        Do::Turn(Way::Left) => TURN_LEFT,
        Do::Turn(Way::Across) => FLIP,
        Do::Turn(Way::Over) => FLIP_OVER,
        Do::Crop => CROP,
        Do::CropSave(_) => SAVE,
        Do::Print => PRINT,
        Do::OnDesktop => DESKTOP,
        Do::Number => NUMBER,
        Do::Origin | Do::AskWebsite => GLOBE,
        Do::Becomes => CHANGE,
        Do::Fit => FIT,
        Do::Pages => PAGES,
        Do::Join => JOIN,
        Do::Tidy => TIDY,
        Do::Automate => AUTOMATE,
        Do::Plugged => STICK,
        Do::Viruses | Do::AskSecond => SHIELD,
        Do::More | Do::Rarely => MORE,
        Do::Lock | Do::LockUp => LOCK,
        Do::Unlock => UNLOCK,
        Do::Vault | Do::NewVault => VAULT,
        Do::Show | Do::ShowGone | Do::WasIn | Do::Folders | Do::FoldersOn | Do::FoldersOff => PLAIN,
        Do::TakeOut => EJECT,
        Do::Biggest => BIG,
        Do::Twice => TWICE,
        Do::Best | Do::Why => BEST,
        Do::Grown => FULL,
        Do::Clean => CLEAN,
        Do::ToPhone => PHONE,
        Do::Hollow => EMPTY,
        Do::Gone | Do::AllGone => WHERE_TO,
        Do::Happened => HAPPENED,
        Do::PutBack | Do::DoPutBack => BACK,
        Do::Memory | Do::Further | Do::Work => USED,
        Do::Net => NET,
        Do::LookFurther | Do::KeepSearch => FIND,
        Do::Labels => LABEL,
        Do::Compare | Do::Every => SIDE,
        Do::Older | Do::AboutVersions => USED,
        Do::GoBackTo => BACK,
        Do::CopyOut => SAVE,
        Do::DropVersion => DELETE,
        Do::Undo => UNDO,
        Do::Redo => REDO,
        Do::Slow | Do::Bad => ASK,
        Do::Remember(true) | Do::Hold(true) => START,
        Do::Remember(false) | Do::Hold(false) | Do::Stop | Do::StopAndClose => STOP,
        Do::Pause => PAUSE,
        Do::Again | Do::ReadAgain | Do::Replace => REPEAT,
        // Nothing happens, and one is back where one was.
        Do::Keep => LEFT,
        Do::Hide | Do::Cancel | Do::CropEnd | Do::Clear => CLOSE,
        Do::Trim(step) => match step {
            trim::Step::Save | trim::Step::Song => SAVE,
            trim::Step::First => NEXT,
            trim::Step::Last => PREVIOUS,
            trim::Step::End => CLOSE,
            _ => return None,
        },
        Do::Book(step) => match step {
            book::Step::Save | book::Step::Only => SAVE,
            book::Step::Turn => TURN,
            book::Step::Out => OUT,
            book::Step::Back | book::Step::Again => UNDO,
            book::Step::All | book::Step::Drawn | book::Step::Put => PICK,
            book::Step::Each => COPY,
            book::Step::Sign => RENAME,
            book::Step::Bigger(true) => PLUS,
            book::Step::Bigger(false) => MINUS,
            book::Step::Forget => DELETE,
            book::Step::Nothing | book::Step::End => CLOSE,
            book::Step::Blue(_) => return None,
        },
        _ => return None,
    })
}

/// The sign of a button.
pub fn on(act: Act) -> Option<Drawing> {
    match act {
        Act::Big(_) => Some(SHOW),
        Act::Next(_, false) => Some(PREVIOUS),
        Act::Next(_, true) => Some(NEXT),
        Act::Open(_) => Some(OPEN),
        Act::Quiet => Some(CLOSE),
        Act::Do(what) | Act::For(_, what) | Act::To(_, what) => of(what),
        _ => None,
    }
}

/// The sign of a button in a dialog. Each dialog has its own numbers for what only it can do.
pub fn in_dialog(which: u8, act: Act) -> Option<Drawing> {
    let Act::Do(Do::Tick(n)) = act else { return on(act) };
    Some(match (which, n) {
        (23, book::JOIN) => JOIN,
        (16, older::GO) => START,
        (16, older::OFF) => STOP,
        (17, older::DROP) => DELETE,
        (20, tidy::NOW) => TIDY,
        (20, tidy::KEEP) | (21, stick::KEEP) => START,
        (20, tidy::STOP) | (21, stick::STOP) | (24, clean::STOP) => STOP,
        (21, stick::NOW) | (22, 0) => COPY,
        (22, 1) => RENAME,
        (24, clean::GO) => CLEAN,
        (26, 0) => FIT,
        (27, secret::GO) => LOCK,
        (30..=32, automate::BACK) => LEFT,
        (30..=32, automate::NEW) => PLUS,
        (30..=32, automate::ONCE | automate::NOW) => ONCE,
        (30..=32, automate::RUN | automate::START) => START,
        (30..=32, automate::STOP | automate::STOP_ALL) => STOP,
        (30..=32, automate::CHANGE) => RENAME,
        (30..=32, automate::DELETE) => DELETE,
        (30..=32, n) if (automate::STARTS..automate::STOPS).contains(&n) => START,
        (30..=32, n) if n >= automate::STOPS => STOP,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_starts_and_what_stops_looks_like_it_everywhere() {
        let same = |a: Option<Drawing>, b: Drawing| a.is_some_and(|a| a == b);
        let tick = |n| Act::Do(Do::Tick(n));
        for n in [automate::START, automate::RUN, automate::STARTS, automate::STARTS + 7] {
            assert!(same(in_dialog(30, tick(n)), START), "{n}");
        }
        for n in [automate::STOP, automate::STOP_ALL, automate::STOPS, automate::STOPS + 7] {
            assert!(same(in_dialog(30, tick(n)), STOP), "{n}");
        }
        assert!(same(in_dialog(20, tick(tidy::STOP)), STOP) && same(in_dialog(21, tick(stick::KEEP)), START));
        // The same number means something else in another dialog, and a line of files has no sign.
        assert!(in_dialog(23, tick(automate::START)).is_none() && in_dialog(30, tick(1000)).is_none());
        assert!(same(of(Do::Stop), STOP) && same(in_dialog(5, Act::Do(Do::Stop)), STOP));
    }

    #[test]
    fn every_drawing_can_be_drawn() {
        let mut many = 0;
        for line in include_str!("drawings.rs").lines().filter(|l| l.contains("&[(")) {
            for path in line.split('"').skip(1).step_by(2) {
                assert!(speed_window::can_draw(path), "{line}");
                many += 1;
            }
        }
        assert!(many > 200, "{many}");
    }
}
