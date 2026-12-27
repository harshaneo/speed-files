//! The thing in your hand as big as there is room beside the panel. The arrow keys go on to the next one, and Space or
//! Escape goes back.

use crate::about::{fetch, look_inside, name};
use crate::draw::{EDGE, SMALL, Scene, TALL};
use crate::glance::Glance;
use crate::hands::{Do, turns};
use crate::elsewhere::From;
use crate::{Act, Pane, say};
use speed_change::{Way, name_of};
use speed_window::{Font, Pictures, Rect, rect, wide};

pub const TITLE: Font = Font { size: 28.0, spacing: -0.015, line: 1.1 };

pub fn draw(s: &mut Scene, pane: &mut Pane, i: usize, area: Rect, pictures: &Pictures, glance: &Glance, step: f32) {
    pane.held = pane.held.min(pane.page.rows.len().saturating_sub(1));
    s.spot(area, Act::Pane(i));
    s.pen = s.c.ink;
    let mut buttons = vec![("Previous", Act::Next(i, false)), ("Next", Act::Next(i, true)), ("Open it", Act::Open(i)), ("Back", Act::Big(i))];
    if pane.card.can_tell {
        buttons.insert(3, ("Details", Act::To(i, Do::Details)));
        if pane.card.photo.is_some() && pane.card.path.as_ref().is_some_and(|p| turns(name_of(p))) && matches!(pane.page.from(), None | Some(From::Net)) {
            buttons.splice(3..3, [("Turn", Act::To(i, Do::Turn(Way::Right))), ("Flip", Act::To(i, Do::Turn(Way::Across))), ("Crop", Act::To(i, Do::Crop))]);
        }
    }
    let buttons: Vec<(String, Act, bool)> = buttons.into_iter().map(|(text, act)| (text.into(), act, act == Act::To(i, Do::Details) && pane.card.about)).collect();
    let all: f32 = buttons.iter().map(|b| s.width(&b.0).max(24.0) + 20.0).sum::<f32>() - 20.0;
    // In a small window the name has a line of its own.
    let beside = area.w - EDGE * 2.0 - all >= 260.0;
    let right = area.right() - EDGE;
    let (x, mut y) = (area.x + EDGE, area.y + 10.0);
    let room = if beside { right - all - 24.0 - x } else { right - x };
    let title = wide(&pane.card.title);
    let at = format!("{} of {}", say::count(pane.held + 1), say::count(pane.page.rows.len()));
    let count = s.p.words(&wide(&at), SMALL, None);
    let used = name(s, &title, TITLE, rect(x, y, room - count.w - 18.0, TALL));
    s.hear_words(rect(x, y, used, TALL), &format!("{}, {at}", pane.card.title));
    s.p.write(&count, x + used + 18.0, y + (TALL - count.h) / 2.0 + 3.0, s.c.soft);
    if !beside {
        y += TALL;
    }
    let from = if beside { right - all } else { x };
    let (_, end) = s.flow(&buttons, (from, y), (from, y), right + 1.0);
    y = end + TALL + 6.0;
    let mut read = std::mem::take(&mut pane.read);
    look_inside(s, pane, i, rect(x, y, area.w - EDGE * 2.0, area.bottom() - y - 20.0), (pictures, glance), &mut read, step, true);
    pane.read = read;
    // The ones before and after it are fetched already, so going on takes no time.
    for n in [pane.held + 1, pane.held.wrapping_sub(1)] {
        fetch(s, pane, n, area.w, pictures);
    }
}
