//! The thing in your hand, as big as the window. The arrow keys go on to the next one, and Space or Escape goes back.

use super::*;
use crate::draw::EDGE;

const TITLE: Font = Font { size: 28.0, spacing: -0.015, line: 1.1 };

/// Fills the window below `top`. What was asked for in the frame before is still in `s.wants`.
pub fn draw(s: &mut Scene, pane: &mut Pane, i: usize, area: Rect, top: f32, pictures: &Pictures, glance: &Glance, step: f32) {
    (pane.dial, pane.held) = (None, pane.held.min(pane.page.rows.len().saturating_sub(1)));
    s.spot(area, Act::Pane(i));
    s.pen = s.c.ink;
    let details = pane.card.can.iter().find(|c| c.1 == Do::Details).cloned();
    let mut buttons: Buttons = [("Previous", Act::Next(i, false)), ("Next", Act::Next(i, true)), (pane.card.open.unwrap_or("Open"), Act::Open(i)), ("Back to the list", Act::Big(i))].map(|(text, act)| (text.into(), act, false)).into();
    if let Some((text, act, on)) = details {
        buttons.insert(3, (text, Act::To(i, act), on));
    }
    let all: f32 = buttons.iter().map(|b| s.width(&b.0).max(24.0) + s.gap()).sum::<f32>() - s.gap();
    // In a small window the name has a line of its own.
    let beside = area.w - EDGE * 2.0 - all >= 260.0;
    let right = area.right() - EDGE;
    let room = if beside { right - all - 24.0 - area.x - EDGE } else { right - area.x - EDGE };
    let title = s.p.words(&wide(&pane.card.title), TITLE, Some((room, 1)));
    let (x, mut y) = (area.x + EDGE, top + 2.0);
    s.p.write(&title, x, y + (TALL - title.h) / 2.0, s.c.ink);
    s.hear_words(rect(x, y, title.w, TALL), &pane.card.title);
    let fact = if pane.picked.is_empty() { format!("{} of {}. {}", pane.held + 1, pane.page.rows.len(), pane.card.fact) } else { pane.card.fact.clone() };
    let from = title.w + 18.0;
    if room - from >= 120.0 {
        let words = s.p.words(&wide(&fact), SMALL, Some((room - from, 1)));
        s.p.write(&words, x + from, y + (TALL - words.h) / 2.0 + 3.0, s.c.ink);
        s.hear_words(rect(x + from, y, words.w, TALL), &fact);
    }
    if !beside {
        y += TALL;
    }
    let from = if beside { right - all } else { x };
    s.flow(&buttons, (from, y), (from, y), right + 1.0);
    y += TALL + 6.0;
    let mut read = std::mem::take(&mut pane.read);
    read.away();
    look_inside(s, pane, i, rect(x, y, area.w - EDGE * 2.0, area.bottom() - y - EDGE), pictures, glance, &mut read, step, true);
    pane.read = read;
    // The ones before and after it are fetched already, so going on takes no time.
    for n in [pane.held + 1, pane.held.wrapping_sub(1)] {
        if let Some(row) = pane.page.rows.get(n).filter(|r| r.extra.is_none())
            && let Some(want) = s.photo(row.id, area.w)
            && pictures.get(&want).is_none()
        {
            s.wants.push(want);
        }
    }
}
