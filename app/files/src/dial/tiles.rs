//! The same list as pictures next to each other. The dial and the hand stay as they are: the hand points at the line of
//! the thing it holds, and that thing itself has the colour of the hand.

use super::*;
use crate::Pane;
use speed_change::{is_in, join};

/// The air inside a tile, around its picture and its name.
const AIR: f32 = 8.0;
/// Room for two lines of a name.
const WORDS: f32 = 40.0;
const TITLE: Font = Font { size: 15.0, spacing: 0.0, line: 1.25 };
/// A tile is at least so wide. What is left over makes all of them a little wider.
const LEAST: f32 = 156.0;

/// What a choice between list and tiles belongs to: a folder, or one of the pages that are not a folder.
pub fn key(pane: &Pane) -> Path {
    match &pane.place {
        _ if pane.finding() => wide("*found"),
        Place::At(at) => at.clone(),
        Place::Zip(zip, inside) if inside.is_empty() => zip.clone(),
        Place::Zip(zip, inside) => join(zip, inside),
        Place::Biggest(_) => wide("*biggest"),
        Place::JustUsed => wide("*used"),
        Place::Home => wide("*home"),
    }
}

/// Whether tiles are wanted there. A folder does as the nearest one around it that somebody chose for.
pub fn wanted(chosen: &[(Path, bool)], key: &[u16]) -> bool {
    chosen.iter().filter(|c| is_in(key, &c.0)).max_by_key(|c| c.0.len()).is_some_and(|c| c.1)
}

/// Chooses for a folder and everything in it.
pub fn choose(chosen: &mut Vec<(Path, bool)>, key: Path, tiles: bool) {
    chosen.retain(|c| !is_in(&c.0, &key));
    if wanted(chosen, &key) != tiles {
        chosen.push((key, tiles));
    }
}

/// Where the tiles are: the left of the first one, how wide each is, and how many stand next to each other.
fn grid(area: Rect, lay: &Lay) -> (f32, f32, usize) {
    let left = area.x + lay.rim + 26.0 - AIR;
    let room = area.x + lay.tip + AIR / 2.0 - left;
    let cols = (room / LEAST).floor().max(2.0);
    (left, room / cols, cols as usize)
}

/// How many are in one line, and how tall a line is. A list has one, as tall as a row.
pub fn measure(pane: &mut Pane, area: Rect, lay: &Lay) {
    let before = pane.cols;
    (pane.cols, pane.gap) = (1, GAP);
    if pane.tiles {
        let (_, w, cols) = grid(area, lay);
        (pane.cols, pane.gap) = (cols, (picture(w) + WORDS + AIR * 3.0).round());
    }
    pane.show |= before != pane.cols;
}

fn picture(w: f32) -> f32 {
    ((w - AIR * 2.0) * 0.72).round()
}

/// The first row of the first line that starts with something of this group. None if no line does.
pub fn leads(pane: &Pane, g: usize) -> Option<usize> {
    let (groups, cols) = (&pane.page.groups, pane.cols);
    let first = groups[g].from.div_ceil(cols) * cols;
    let end = groups.get(g + 1).map_or(pane.page.rows.len(), |next| next.from);
    (first < end).then_some(first)
}

/// One thing. `y` is the middle of its line.
pub fn draw(s: &mut Scene, me: &Pane, here: &Here, n: usize, y: f32, path: Option<&Path>) {
    let page = &me.page;
    let row = page.rows[n];
    let e = *s.index.get(row.id);
    let (left, w, cols) = grid(here.area, &here.lay);
    let r = rect(left + w * (n % cols) as f32, y - me.gap / 2.0, w, me.gap);
    let (held, act) = (n == me.held, Act::Row(here.i, n));
    let (mut ink, mut ground) = if held { (s.c.on, s.c.hand) } else { (s.c.ink, s.c.ground) };
    // What is dragged would go in here, so it turns around.
    if s.target == Some(act) {
        (ink, ground) = if held { (ground, ink) } else { (s.c.ground, s.c.ink) };
    }
    if held || s.target == Some(act) {
        if s.stands() { s.p.round(r, 24.0, ground) } else { s.p.fill(r, ground) }
    }
    let hidden = row.extra.is_none() && e.is(HIDDEN);
    let away = path.is_some_and(|p| s.hands.is_away(p));
    let ink = if s.c.edges { ink } else if away { mix(ink, ground, 0.4) } else if hidden { mix(ink, ground, 0.65) } else { ink };

    let place = rect(r.x + AIR, r.y + AIR, w - AIR * 2.0, picture(w));
    let photo = s.photo(row.id, place.w).filter(|_| row.extra.is_none());
    let name = row_name(page, s.index, n);
    match photo.as_ref().and_then(|want| here.pictures.get(want)) {
        Some(Some(picture)) => {
            // As big as the place for it, cut at two sides. A small one is not blown up.
            let (pw, ph) = (picture.width as f32 / s.p.scale() * 1.5, picture.height as f32 / s.p.scale() * 1.5);
            let to = if pw < place.w && ph < place.h { rect(place.x + (place.w - pw) / 2.0, place.y + (place.h - ph) / 2.0, pw, ph) } else { place };
            s.p.picture(&picture, to);
            if kinds::kind(&plain(&name)) == Kind::Video {
                // The sign that it plays.
                let (x, y) = (place.x + 20.0, place.bottom() - 20.0);
                s.p.disc(x, y, 13.0, s.c.ground);
                s.p.patch(&[[x - 4.0, y - 6.5], [x + 7.0, y], [x - 4.0, y + 6.5]], s.c.ink);
            }
        }
        other => {
            if let (None, Some(want)) = (other, photo) {
                s.wants.push(want);
            }
            // Right above its name, on the same line at the left.
            let icon = s.icon_of(page, row);
            s.icon(icon, place.x, place.bottom() - 2.0, (place.h * 0.6).min(84.0), ink, ground);
        }
    }
    let picked = path.is_some_and(|p| me.picked.contains(p));
    if picked && (me.picked.len() > 1 || me.picking || !held) {
        let tick = match &s.hands.ticked {
            Some((p, since)) if path == Some(p) => ease(*since, 0.22, s.motion),
            _ => 1.0,
        };
        // On a ground of its own, so it can be seen on any photo.
        s.p.fill(rect(place.right() - 28.0, place.y, 28.0, 28.0), s.c.ground);
        s.check(place.right() - 14.0, place.y + 14.0, tick, s.c.ink);
    }

    let words = s.p.words(&name, TITLE, Some((place.w, 2)));
    let top = place.bottom() + AIR - 2.0;
    s.p.write(&words, place.x, top, ink);
    let under = top + words.h + 1.0;
    let new = s.hands.fresh_since.map(|t| t.elapsed().as_secs_f32()).filter(|_| path.is_some_and(|p| s.hands.fresh.contains(p)));
    if s.over == Some(act) && !held {
        s.p.line(place.x, under + 2.0, words.w, 2.0, ink);
    } else if let Some(t) = new.filter(|t| *t < NEW - 0.1) {
        let part = if s.motion { 1.0 - (1.0 - (t / 0.5).min(1.0)).powi(3) } else { 1.0 };
        s.p.line(place.x, under + 3.0, words.w * part, 3.0, if held { ink } else { s.c.hand });
    }
    s.spot(r, act);
    let (what, size) = (page::what(page, s.index, row), page::size(page, s.index, row));
    let when = if row.extra.is_some() { String::new() } else { say::when(e.time, s.today) };
    let facts = [&what[..], &size, &when, if hidden { "hidden" } else { "" }].into_iter().filter(|f| !f.is_empty()).fold(plain(&name), |all, fact| format!("{all}, {fact}"));
    let on = if me.picked.is_empty() && !me.picking { Some(held) } else { me.can_pick(n).then_some(picked) };
    s.hear(r, Some(act), number((here.i, "row", &page.title, &name)), Thing { role: Role::Row, name: facts, on, count: Some((n + 1, page.rows.len())), ..Thing::default() });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_does_as_the_one_around_it() {
        let mut chosen = Vec::new();
        let at = |path: &str| wide(path);
        choose(&mut chosen, at(r"C:\Pictures"), true);
        assert!(wanted(&chosen, &at(r"C:\Pictures")) && wanted(&chosen, &at(r"C:\Pictures\Coast\Old")));
        assert!(!wanted(&chosen, &at(r"C:\Pictures of cats")) && !wanted(&chosen, &at("C:")) && !wanted(&chosen, &at("*found")));
        choose(&mut chosen, at(r"C:\Pictures\Coast"), false);
        assert!(!wanted(&chosen, &at(r"C:\Pictures\Coast\Old")) && wanted(&chosen, &at(r"C:\Pictures\Winter")));
        // Chosen for all of them again, so nothing of its own is left below.
        choose(&mut chosen, at(r"C:\Pictures"), false);
        assert!(chosen.is_empty());
        choose(&mut chosen, at("*found"), true);
        assert!(wanted(&chosen, &at("*found")) && !wanted(&chosen, &at("*used")));
    }

    #[test]
    fn tiles_fit() {
        for w in (480..2600).step_by(20) {
            for h in [420.0, 700.0, 1440.0] {
                let area = rect(0.0, 0.0, w as f32, h);
                let lay = Lay::of(area.w, h);
                let (left, each, cols) = grid(area, &lay);
                assert!(cols >= 2 && each >= 100.0 && each < LEAST * 1.5, "{w} by {h}: {cols} of {each}");
                assert!(left > lay.rim && left + each * cols as f32 <= lay.tip + AIR);
            }
        }
    }

    #[test]
    fn the_group_that_leads_a_line() {
        let mut pane = Pane::new(Place::Home);
        let row = Row { id: 0, drive: None, known: None, extra: None, recent: false };
        pane.page.rows = vec![row; 10];
        pane.page.groups = [0, 1, 2, 7].map(|from| page::Group { name: String::new(), from }).into();
        pane.cols = 3;
        assert_eq!([0, 1, 2, 3].map(|g| leads(&pane, g)), [Some(0), None, Some(3), Some(9)]);
        pane.cols = 1;
        assert_eq!([0, 1, 2, 3].map(|g| leads(&pane, g)), [Some(0), Some(1), Some(2), Some(7)]);
    }
}
