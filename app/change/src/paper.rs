//! Pictures as pages of a PDF, one for each. A JPEG goes in just as it is, so nothing gets worse.

use crate::{jpeg, png};
use std::io::Write;

/// A4, in the points of a printer. 72 of them are an inch.
const PAGE: (f64, f64) = (595.28, 841.89);
/// White around the picture, so that a printer does not cut it.
const EDGE: f64 = 18.0;

/// One picture, as it is written.
pub struct Leaf {
    /// A JPEG, or a PNG that Windows wrote: with 8 bits for each colour, and nothing to see through.
    pub bytes: Vec<u8>,
    pub wide: u32,
    pub high: u32,
    /// Which side is up, from 1 to 8.
    pub up: u16,
    /// The colours it means, or nothing.
    pub colours: Vec<u8>,
}

/// How many colours a dot of a JPEG has: 1 is gray, 3 is colour, and 4 is for printing.
pub fn inks(file: &[u8]) -> Option<u8> {
    let mut all = jpeg::Pieces::new(file)?;
    std::iter::from_fn(|| all.next()).find(|p| matches!(p.0, 0xC0..=0xCF) && !matches!(p.0, 0xC4 | 0xC8 | 0xCC)).and_then(|p| p.1.get(5).copied())
}

/// How a picture gets to its place on the page: six numbers that turn, flip, stretch and move it.
fn put(up: u16, x: f64, y: f64, w: f64, h: f64) -> [f64; 6] {
    match up {
        2 => [-w, 0.0, 0.0, h, x + w, y],
        3 => [-w, 0.0, 0.0, -h, x + w, y + h],
        4 => [w, 0.0, 0.0, -h, x, y + h],
        5 => [0.0, -h, -w, 0.0, x + w, y + h],
        6 => [0.0, -h, w, 0.0, x, y + h],
        7 => [0.0, h, w, 0.0, x, y],
        8 => [0.0, h, -w, 0.0, x + w, y],
        _ => [w, 0.0, 0.0, h, x, y],
    }
}

/// Writes things one after the other, and remembers where each one starts.
pub struct Writer {
    pub out: Vec<u8>,
    places: Vec<usize>,
}

impl Writer {
    pub fn new() -> Writer {
        Writer { out: b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n".to_vec(), places: Vec::new() }
    }

    /// A number for something that comes later, or now.
    pub fn number(&mut self) -> usize {
        self.places.push(0);
        self.places.len()
    }

    pub fn thing(&mut self, number: usize, what: &[u8]) {
        self.places[number - 1] = self.out.len();
        let _ = write!(self.out, "{number} 0 obj\n");
        self.out.extend(what);
        self.out.extend(b"\nendobj\n");
    }

    pub fn stream(&mut self, number: usize, about: &str, bytes: &[u8]) {
        self.places[number - 1] = self.out.len();
        let _ = write!(self.out, "{number} 0 obj\n<<{about} /Length {}>>\nstream\n", bytes.len());
        self.out.extend(bytes);
        self.out.extend(b"\nendstream\nendobj\n");
    }

    /// The list of where everything is, which stands at the end.
    pub fn end(mut self, root: usize, more: &str) -> Vec<u8> {
        let start = self.out.len();
        let _ = write!(self.out, "xref\n0 {}\n0000000000 65535 f\r\n", self.places.len() + 1);
        for place in &self.places {
            // A number nobody wrote anything for counts as empty.
            let _ = if *place == 0 { write!(self.out, "0000000000 65535 f\r\n") } else { write!(self.out, "{place:010} 00000 n\r\n") };
        }
        let _ = write!(self.out, "trailer\n<</Size {} /Root {root} 0 R{more}>>\nstartxref\n{start}\n%%EOF\n", self.places.len() + 1);
        self.out
    }
}

/// A PDF with one page for each picture. `next` gives them one after the other, so that never all are in memory twice.
pub fn pages_of<E>(mut next: impl FnMut() -> Option<Result<Leaf, E>>) -> Result<Vec<u8>, E> {
    let mut w = Writer::new();
    let (root, tree) = (w.number(), w.number());
    let (mut pages, mut known): (Vec<usize>, Vec<(Vec<u8>, usize)>) = (Vec::new(), Vec::new());
    while let Some(leaf) = next() {
        let leaf = leaf?;
        let (page, drawing, picture) = (w.number(), w.number(), w.number());
        let is_png = png::size(&leaf.bytes).is_some();
        let (packed, gray) = if is_png {
            let mut packed = Vec::new();
            png::pieces(&leaf.bytes).filter(|p| p.0 == b"IDAT").for_each(|p| packed.extend(p.1));
            (packed, leaf.bytes.get(25) == Some(&0))
        } else {
            let gray = inks(&leaf.bytes) == Some(1);
            (leaf.bytes, gray)
        };
        let colours = if gray {
            "/DeviceGray".to_string()
        } else if leaf.colours.is_empty() {
            "/DeviceRGB".to_string()
        } else {
            // Many photos from one camera mean the same colours. They are written once.
            let at = known.iter().find(|k| k.0 == leaf.colours).map(|k| k.1).unwrap_or_else(|| {
                let at = w.number();
                w.stream(at, "/N 3 /Alternate /DeviceRGB", &leaf.colours);
                known.push((leaf.colours.clone(), at));
                at
            });
            format!("[/ICCBased {at} 0 R]")
        };
        let each = if gray { 1 } else { 3 };
        let how = if is_png { format!("/FlateDecode /DecodeParms <</Predictor 15 /Colors {each} /BitsPerComponent 8 /Columns {}>>", leaf.wide) } else { "/DCTDecode".into() };
        w.stream(picture, &format!("/Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace {colours} /BitsPerComponent 8 /Filter {how}", leaf.wide, leaf.high), &packed);

        // The page lies on its side if the picture does. A small picture is not blown up.
        let (wide, high) = if leaf.up >= 5 { (leaf.high, leaf.wide) } else { (leaf.wide, leaf.high) };
        let (wide, high) = (f64::from(wide), f64::from(high));
        let (pw, ph) = if wide > high { (PAGE.1, PAGE.0) } else { PAGE };
        let part = ((pw - 2.0 * EDGE) / wide).min((ph - 2.0 * EDGE) / high).min(0.75);
        let (dw, dh) = (wide * part, high * part);
        let [a, b, c, d, e, f] = put(leaf.up, (pw - dw) / 2.0, (ph - dh) / 2.0, dw, dh);
        w.stream(drawing, "", format!("q {a:.3} {b:.3} {c:.3} {d:.3} {e:.3} {f:.3} cm /P Do Q").as_bytes());
        w.thing(page, format!("<</Type /Page /Parent {tree} 0 R /MediaBox [0 0 {pw} {ph}] /Resources <</XObject <</P {picture} 0 R>>>> /Contents {drawing} 0 R>>").as_bytes());
        pages.push(page);
    }
    w.thing(root, format!("<</Type /Catalog /Pages {tree} 0 R>>").as_bytes());
    let kids: Vec<String> = pages.iter().map(|p| format!("{p} 0 R")).collect();
    w.thing(tree, format!("<</Type /Pages /Count {} /Kids [{}]>>", pages.len(), kids.join(" ")).as_bytes());
    Ok(w.end(root, ""))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_on_its_page() {
        // Where the top left corner of the picture as it is written goes, seen from the top left of its place.
        let at = |up| {
            let [a, b, c, d, e, f] = put(up, 0.0, 0.0, 20.0, 30.0);
            let _ = (a, b);
            (c + e, 30.0 - (d + f))
        };
        assert_eq!([1, 2, 3, 4, 5, 6, 7, 8].map(at), [(0.0, 0.0), (20.0, 0.0), (20.0, 30.0), (0.0, 30.0), (0.0, 0.0), (20.0, 0.0), (20.0, 30.0), (0.0, 30.0)]);
        let dots = crate::Dots { width: 2, height: 1, dots: vec![9; 8] };
        let leaf = |colours: &[u8]| Leaf { bytes: png::png(&dots).unwrap(), wide: 2, high: 1, up: 1, colours: colours.to_vec() };
        let mut all = vec![leaf(b""), leaf(b"same"), leaf(b"same")].into_iter();
        let made = pages_of(|| all.next().map(Ok::<_, ()>)).unwrap();
        let text = String::from_utf8_lossy(&made);
        assert!(text.contains("/Count 3 ") && text.matches("/N 3 ").count() == 1);
        // Everything is where the list at the end says.
        let start: usize = text.rsplit("startxref\n").next().unwrap().lines().next().unwrap().parse().unwrap();
        let list = std::str::from_utf8(&made[start..]).unwrap();
        for (n, line) in list.lines().skip(3).take_while(|l| l.ends_with(" n")).enumerate() {
            let place: usize = line[..10].parse().unwrap();
            assert!(made[place..].starts_with(format!("{} 0 obj", n + 1).as_bytes()), "{n}");
        }
    }
}
