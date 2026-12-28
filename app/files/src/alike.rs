//! Tells which photos show the same thing, and which of them came out best. It only counts dots: nothing here knows
//! what is in a photo, who is on it, or what is written there.
//!
//! Two photos are the same scene if most pieces of one are found at nearly the same place in the other. How sharp one
//! is shows in its finest lines: a shaken photo keeps its shapes and loses these.

use speed_window::Seen;

/// The longer side of the small gray picture that is compared.
const SMALL: usize = 96;
/// A piece of it is so many dots wide and high.
const PIECE: usize = 12;
/// So far a whole photo may have moved, in dots of the half as big picture, and each piece beside that.
const MOVED: i32 = 6;
const BESIDE: i32 = 3;
/// A piece with less in it than this is sky or wall, and says nothing.
const PLAIN: f32 = 4.0;
/// So alike is a piece that was found again.
const FOUND: f32 = 0.8;
/// The closer look is so many times finer, and there a piece has to be so alike. Less, because a blurred photo has lost
/// some of it.
const FINER: usize = 4;
const FINE: f32 = 0.7;
/// How sharp a photo is, is counted at these sizes, so that a small one can be compared with a big one.
pub const SIZES: [usize; 3] = [2048, 1024, 512];

/// A gray picture.
#[derive(Clone, Debug, Default, PartialEq)]
struct Gray {
    w: usize,
    h: usize,
    v: Vec<f32>,
}

impl Gray {
    fn of(seen: &Seen) -> Gray {
        let v = seen.dots.as_chunks::<3>().0.iter().map(|d| d[0] as f32 * 0.114 + d[1] as f32 * 0.587 + d[2] as f32 * 0.299).collect();
        Gray { w: seen.wide as usize, h: seen.high as usize, v }
    }

    /// The same, smaller. Every dot counts.
    fn shrunk(&self, w: usize, h: usize) -> Gray {
        let (w, h) = (w.clamp(1, self.w), h.clamp(1, self.h));
        let mut v = Vec::with_capacity(w * h);
        let mut line = vec![0.0f32; w];
        for y in 0..h {
            let (from, to) = (y * self.h / h, ((y + 1) * self.h / h).max(y * self.h / h + 1));
            line.fill(0.0);
            for row in self.v.chunks_exact(self.w).take(to).skip(from) {
                for (x, sum) in line.iter_mut().enumerate() {
                    let (a, b) = (x * self.w / w, ((x + 1) * self.w / w).max(x * self.w / w + 1));
                    *sum += row[a..b].iter().sum::<f32>() / (b - a) as f32;
                }
            }
            v.extend(line.iter().map(|sum| sum / (to - from) as f32));
        }
        Gray { w, h, v }
    }

    fn no_longer_than(&self, most: usize) -> Gray {
        let long = self.w.max(self.h).max(1);
        if long <= most { self.clone() } else { self.shrunk((self.w * most + long / 2) / long, (self.h * most + long / 2) / long) }
    }

    /// How much neighbours differ in this part.
    fn lines(&self, xs: std::ops::Range<usize>, ys: std::ops::Range<usize>) -> f32 {
        let (mut sum, mut many) = (0.0, 0);
        for y in ys.start..ys.end.min(self.h - 1) {
            let (row, below) = (&self.v[y * self.w..][..self.w], &self.v[(y + 1) * self.w..][..self.w]);
            for x in xs.start..xs.end.min(self.w - 1) {
                let (a, b) = (row[x + 1] - row[x], below[x] - row[x]);
                sum += a * a + b * b;
                many += 1;
            }
        }
        sum / many.max(1) as f32
    }
}

/// A gray picture that takes little room, for as long as it waits to be compared.
#[derive(Clone, Debug, PartialEq)]
struct Kept {
    w: usize,
    h: usize,
    v: Vec<u8>,
}

impl Kept {
    fn of(gray: &Gray) -> Kept {
        Kept { w: gray.w, h: gray.h, v: gray.v.iter().map(|v| v.round() as u8).collect() }
    }
}

/// What is kept of a photo to compare it with others.
#[derive(Clone, Debug, PartialEq)]
pub struct Print {
    small: Kept,
    half: Kept,
    /// Which neighbour is brighter, for 64 places. Photos of the same scene have nearly the same number.
    mark: u64,
    /// The colours of nine parts: how blue and how red.
    colours: [[f32; 2]; 9],
}

impl Print {
    /// The very same photo always has the very same one.
    pub fn mark(&self) -> u64 {
        self.mark
    }

    /// How many of the 64 places are different.
    pub fn off(&self, other: &Print) -> u32 {
        (self.mark ^ other.mark).count_ones()
    }
}

/// How well a photo came out.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Quality {
    /// How sharp, at each of `SIZES`. Zero where the photo is smaller than that.
    pub sharp: [f32; 3],
    /// From 0 for black to 255 for white.
    pub light: f32,
    /// How much of it is wholly white or black, up to 1.
    pub lost: f32,
}

impl Print {
    pub fn new(seen: &Seen) -> Option<Print> {
        if seen.wide < 32 || seen.high < 32 {
            return None;
        }
        let gray = Gray::of(seen);
        let small = gray.no_longer_than(SMALL);
        let half = small.shrunk(small.w / 2, small.h / 2);
        let nine = gray.shrunk(9, 8);
        let mark = (0..64).fold(0, |all, n| all << 1 | u64::from(nine.v[n / 8 * 9 + n % 8] < nine.v[n / 8 * 9 + n % 8 + 1]));
        let mut colours = [[0.0; 2]; 9];
        // Next to how light it is there, or a darker photo would seem to have other colours.
        let mut many = [0.0f32; 9];
        let (w, h) = (seen.wide as usize, seen.high as usize);
        for (n, d) in seen.dots.as_chunks::<3>().0.iter().enumerate().step_by((w * h / 20_000).max(1)) {
            let part = (n / w) * 3 / h * 3 + (n % w) * 3 / w;
            colours[part][0] += d[0] as f32 - d[1] as f32;
            colours[part][1] += d[2] as f32 - d[1] as f32;
            many[part] += d.iter().map(|&d| d as f32).sum::<f32>() / 3.0 + 8.0;
        }
        colours.iter_mut().zip(many).for_each(|(c, many)| *c = c.map(|c| c / many.max(1.0) * 128.0));
        Some(Print { small: Kept::of(&small), half: Kept::of(&half), mark, colours })
    }
}

/// How alike two parts of two pictures are, from -1 to 1, whatever their light is. `None` if there is nothing in it.
fn alike(a: &Kept, b: &Kept, (x, y): (usize, usize), (w, h): (usize, usize), (dx, dy): (i32, i32), plain: f32) -> Option<f32> {
    let (bx, by) = (usize::try_from(x as i32 + dx).ok()?, usize::try_from(y as i32 + dy).ok()?);
    if bx + w > b.w || by + h > b.h || x + w > a.w || y + h > a.h {
        return None;
    }
    let (mut sa, mut sb, mut aa, mut bb, mut ab) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for line in 0..h {
        for (&p, &q) in a.v[(y + line) * a.w + x..][..w].iter().zip(&b.v[(by + line) * b.w + bx..][..w]) {
            let (p, q) = (p as f32, q as f32);
            sa += p;
            sb += q;
            aa += p * p;
            bb += q * q;
            ab += p * q;
        }
    }
    let n = (w * h) as f32;
    let (va, vb) = (aa / n - (sa / n).powi(2), bb / n - (sb / n).powi(2));
    if va < plain * plain {
        return None;
    }
    Some((ab / n - sa / n * sb / n) / (va * vb.max(0.01)).sqrt())
}

/// Where each piece of a photo is in the other one, line by line. None for a piece that says nothing or was not found.
#[derive(Clone, Debug, Default)]
pub struct Found {
    pub share: f32,
    whole: f32,
    /// How far the whole photo has moved, and each piece.
    all: (i32, i32),
    pieces: Vec<Option<(i32, i32)>>,
}

/// A closer look at a photo that may have a twin.
pub struct Close {
    pub print: Print,
    mid: Kept,
    /// How blue and how red, next to how light it is there.
    tint: [Gray; 2],
}

impl Close {
    pub fn new(seen: &Seen) -> Option<Close> {
        let print = Print::new(seen)?;
        let gray = Gray::of(seen);
        let mid = Kept::of(&gray.no_longer_than(SMALL * FINER));
        let light = gray.shrunk(print.small.w, print.small.h);
        let tint = [0, 2].map(|which| {
            let v = seen.dots.as_chunks::<3>().0.iter().map(|d| d[which] as f32 - d[1] as f32).collect();
            let mut one = Gray { w: gray.w, h: gray.h, v }.shrunk(light.w, light.h);
            one.v.iter_mut().zip(&light.v).for_each(|(t, l)| *t *= 128.0 / (l + 4.0));
            one
        });
        Some(Close { print, mid, tint })
    }

    fn tint_of(&self, x: usize, y: usize) -> Option<[f32; 2]> {
        let one = |t: &Gray| {
            let rows = t.v.chunks_exact(t.w).skip(y).take(PIECE);
            (x + PIECE <= t.w && y + PIECE <= t.h).then(|| rows.map(|r| r[x..x + PIECE].iter().sum::<f32>()).sum::<f32>() / (PIECE * PIECE) as f32)
        };
        Some([one(&self.tint[0])?, one(&self.tint[1])?])
    }
}

/// Looks at every piece again, much finer, and at its colour. Gives how much of the photo is really the same.
pub fn really(a: &Close, b: &Close) -> f32 {
    let found = same_scene(&a.print, &b.print);
    let small = &a.print.small;
    let across = small.w / PIECE;
    let (mut good, mut all) = (0, 0);
    for (n, moved) in found.pieces.iter().enumerate() {
        let (x, y) = (n % across * PIECE, n / across * PIECE);
        let (dx, dy) = moved.unwrap_or(found.all);
        let (bx, by) = (x as i32 + dx, y as i32 + dy);
        if bx < 0 || by < 0 {
            continue;
        }
        let (Some(one), Some(other)) = (a.tint_of(x, y), b.tint_of(bx as usize, by as usize)) else { continue };
        // Where it is nearly black there are no colours to tell apart.
        let dark = a.print.small.v[(y + PIECE / 2) * small.w + x + PIECE / 2].min(b.print.small.v.get((by as usize + PIECE / 2) * b.print.small.w + bx as usize + PIECE / 2).copied().unwrap_or(0)) < 24;
        let same_colour = dark || (one[0] - other[0]).abs() + (one[1] - other[1]).abs() < 40.0;
        // Four finer pieces for each one.
        let half = PIECE * FINER / 2;
        for part in 0..4 {
            let at = (x * FINER + part % 2 * half, y * FINER + part / 2 * half);
            let mut most: Option<f32> = None;
            let near = FINER as i32;
            for my in -near..=near {
                for mx in -near..=near {
                    let is = alike(&a.mid, &b.mid, at, (half, half), (dx * near + mx, dy * near + my), PLAIN);
                    most = is.map_or(most, |is| Some(most.map_or(is, |m| m.max(is))));
                }
            }
            if most.is_some() || !same_colour {
                all += 1;
                good += usize::from(same_colour && most.is_some_and(|m| m > FINE));
            }
        }
    }
    if all < 12 { if found.whole > 0.98 && found.share > 0.0 { found.whole } else { 0.0 } } else { good as f32 / all as f32 }
}

/// How much of a photo is found again in the other one, from 0 to 1, and how alike the two are as a whole.
pub fn same_scene(a: &Print, b: &Print) -> Found {
    let wide = |p: &Print| p.small.w as f32 / p.small.h as f32;
    if (wide(a) / wide(b)).ln().abs() > 0.04 {
        return Found::default();
    }
    // First how far the whole photo has moved, then each piece near that.
    let (w, h) = (a.half.w.min(b.half.w), a.half.h.min(b.half.h));
    let mut best = (-1.0, (0, 0));
    for dy in -MOVED..=MOVED {
        for dx in -MOVED..=MOVED {
            let part = (w - dx.unsigned_abs() as usize, h.saturating_sub(dy.unsigned_abs() as usize));
            let from = ((-dx).max(0) as usize, (-dy).max(0) as usize);
            if let Some(is) = alike(&a.half, &b.half, from, part, (dx, dy), 1.0) && is > best.0 {
                best = (is, (dx, dy));
            }
        }
    }
    let (whole, (dx, dy)) = best;
    let (mut found, mut all, mut pieces) = (0, 0, Vec::new());
    for y in (0..a.small.h.saturating_sub(PIECE - 1)).step_by(PIECE) {
        for x in (0..a.small.w.saturating_sub(PIECE - 1)).step_by(PIECE) {
            let mut most: Option<(f32, (i32, i32))> = None;
            for by in -BESIDE..=BESIDE {
                for bx in -BESIDE..=BESIDE {
                    let to = (dx * 2 + bx, dy * 2 + by);
                    if let Some(is) = alike(&a.small, &b.small, (x, y), (PIECE, PIECE), to, PLAIN)
                        && most.is_none_or(|m| is > m.0)
                    {
                        most = Some((is, to));
                    }
                }
            }
            all += usize::from(most.is_some());
            let good = most.filter(|m| m.0 > FOUND);
            found += usize::from(good.is_some());
            pieces.push(good.map(|m| m.1));
        }
    }
    let far = a.colours.iter().zip(&b.colours).map(|(a, b)| (a[0] - b[0]).abs() + (a[1] - b[1]).abs()).sum::<f32>() / 9.0;
    // The same shapes in quite other colours are another thing: the red shirt and the blue one.
    let share = if far > 45.0 { 0.0 } else if all < 6 { if whole > 0.97 { whole } else { 0.0 } } else { found as f32 / all as f32 };
    Found { share, whole, all: (dx * 2, dy * 2), pieces }
}

impl Quality {
    pub fn new(seen: &Seen) -> Quality {
        let gray = Gray::of(seen);
        let many = gray.v.len().max(1) as f32;
        let lost = gray.v.iter().filter(|&&v| !(3.0..=252.0).contains(&v)).count() as f32 / many;
        let light = gray.v.iter().sum::<f32>() / many;
        let mut sharp = [0.0; 3];
        let mut now = gray;
        for (n, size) in SIZES.into_iter().enumerate() {
            // A photo that is only a little smaller counts too.
            if now.w.max(now.h) * 10 < size * 9 {
                continue;
            }
            now = now.no_longer_than(size);
            sharp[n] = sharpness(&now);
        }
        Quality { sharp, light, lost }
    }
}

/// How strong the finest lines are, next to the light and dark of the whole photo. Only where there is something to see: a
/// photo with a soft background is as sharp as what stands in front of it.
fn sharpness(gray: &Gray) -> f32 {
    const ACROSS: usize = 16;
    let step = gray.w.max(gray.h).div_ceil(ACROSS) / 4 * 4;
    if step < 16 || gray.w < step || gray.h < step {
        return 0.0;
    }
    let coarse = gray.shrunk(gray.w / 4, gray.h / 4);
    let mut pieces: Vec<(f32, f32)> = Vec::new();
    for y in (0..=gray.h - step).step_by(step) {
        for x in (0..=gray.w - step).step_by(step) {
            let c = step / 4;
            pieces.push((gray.lines(x..x + step, y..y + step), coarse.lines(x / 4..x / 4 + c, y / 4..y / 4 + c)));
        }
    }
    // The grain of a photo taken in the dark is in every piece, also in the emptiest.
    let mut fine: Vec<f32> = pieces.iter().map(|p| p.0).collect();
    fine.sort_unstable_by(f32::total_cmp);
    let grain = fine[fine.len() / 20];
    pieces.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
    pieces.truncate((pieces.len() / 5).max(1));
    let fine = pieces.iter().map(|p| (p.0 - grain).max(0.0)).sum::<f32>() / pieces.len() as f32;
    // Next to how much light and dark there is in all of it, so that a darker photo is not taken for a softer one.
    let all = gray.no_longer_than(SMALL);
    let many = all.v.len() as f32;
    let middle = all.v.iter().sum::<f32>() / many;
    let depth = all.v.iter().map(|v| (v - middle).powi(2)).sum::<f32>() / many;
    (fine / depth.max(1.0)).sqrt()
}

/// A photo that is to be judged next to others of the same scene.
#[derive(Clone, Copy, Debug)]
pub struct Shot {
    pub quality: Quality,
    pub full: (u32, u32),
    pub size: u64,
    pub time: u64,
}

/// What is said of a photo next to the others.
#[derive(Clone, Debug, PartialEq)]
pub struct Said {
    /// Its number in the list that was given.
    pub which: usize,
    pub says: String,
    /// How much can be seen in it next to the best one, up to 1.
    pub detail: f32,
}

/// From the best one to the worst, and why.
pub fn judge(shots: &[Shot]) -> Vec<Said> {
    let long = |s: &Shot| s.full.0.max(s.full.1) as f32;
    let top = shots.iter().map(long).fold(1.0, f32::max);
    let is_big = |s: &Shot| long(s) >= top * 0.7;
    // Compared at a size that all of these have.
    let at = |some: &dyn Fn(&Shot) -> bool| (0..SIZES.len()).find(|&n| shots.iter().filter(|s| some(s)).all(|s| s.quality.sharp[n] > 0.0));
    let first = at(&is_big);
    let most = first.map_or(0.0, |n| shots.iter().filter(|s| is_big(s)).map(|s| s.quality.sharp[n]).fold(0.0, f32::max));
    let sharp: Vec<f32> = shots.iter().map(|s| match first {
        Some(n) if is_big(s) && most > 0.0 => s.quality.sharp[n] / most,
        _ => 1.0,
    }).collect();
    let mut detail: Vec<f32> = shots.iter().zip(&sharp).map(|(s, sharp)| sharp * long(s) / top).collect();
    // If a small one is clearly sharper at its own size, then the big ones only are big.
    let better = shots.iter().enumerate().filter(|(_, s)| !is_big(s)).filter_map(|(n, s)| {
        let at = (0..SIZES.len()).find(|&n| s.quality.sharp[n] > 0.0)?;
        let big = shots.iter().filter(|s| is_big(s)).map(|s| s.quality.sharp[at]).fold(0.0, f32::max);
        Some((n, s.quality.sharp[at] / big.max(0.001))).filter(|b| big > 0.0 && b.1 > 1.4)
    }).max_by(|a, b| a.1.total_cmp(&b.1));
    if let Some((n, times)) = better {
        detail.iter_mut().for_each(|d| *d = (*d / times).min(0.95));
        detail[n] = 1.0;
    }
    let light = shots.iter().map(|s| s.quality.light).fold(0.0, f32::max);
    let darker = |s: &Shot| s.quality.light < light * 0.72;
    let least = shots.iter().map(|s| s.quality.lost).fold(1.0, f32::min);
    let washed = |s: &Shot| s.quality.lost > least + 0.12;
    let score = |n: usize| detail[n] * if darker(&shots[n]) { 0.85 } else { 1.0 } * if washed(&shots[n]) { 0.7 } else { 1.0 };
    let mut order: Vec<usize> = (0..shots.len()).collect();
    order.sort_by(|&a, &b| score(b).total_cmp(&score(a)));
    // Nobody sees a difference this small. Then the biggest one counts, and after that the first one.
    let Some(&lead) = order.first() else { return Vec::new() };
    let even = order.iter().take_while(|&&n| score(n) > score(lead) * 0.94).count();
    order[..even].sort_by_key(|&n| (std::cmp::Reverse((shots[n].full.0 as u64 * shots[n].full.1 as u64, shots[n].size)), shots[n].time));
    let best = order[0];
    order.iter().map(|&n| {
        let s = &shots[n];
        let says = if n == best {
            let others: Vec<usize> = (0..shots.len()).filter(|&o| o != best).collect();
            let all = |is: &dyn Fn(usize) -> bool| others.iter().all(|&o| is(o));
            match () {
                _ if better.is_some_and(|b| b.0 == best) => "Small, but sharper",
                _ if all(&|o| detail[o] < detail[best] * 0.9 && is_big(&shots[o])) => "The sharpest",
                _ if all(&|o| !is_big(&shots[o])) => "The biggest",
                _ if all(&|o| detail[o] < detail[best] * 0.9) => "The sharpest and biggest",
                _ if all(&|o| darker(&shots[o]) || detail[o] < detail[best] * 0.9) => "Sharp, best light",
                _ if all(&|o| washed(&shots[o]) || darker(&shots[o]) || detail[o] < detail[best] * 0.9) => "Sharp, not washed out",
                _ => "As sharp as any",
            }.to_string()
        } else {
            let part = sharp[n] / sharp[best].max(0.01);
            match () {
                _ if !is_big(s) => "Smaller",
                _ if part < 0.62 => "Blurred",
                _ if part < 0.9 => "Not as sharp",
                _ if darker(s) => "Darker",
                _ if washed(s) => "Partly washed out",
                _ => "Nearly as good",
            }.to_string()
        };
        Said { which: n, says, detail: (detail[n] / detail[best].max(0.01)).min(1.0) }
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use speed_window::picture_seen;
    use std::time::{Duration, Instant};

    /// On photos of which the right answer is known: `SPEED_TEST_PHOTOS` is a folder with files called `group-kind`.
    #[test]
    #[ignore = "needs a folder of photos"]
    fn how_good_it_is() {
        let folder = std::env::var("SPEED_TEST_PHOTOS").unwrap();
        let mut names: Vec<String> = std::fs::read_dir(&folder).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
        names.sort();
        let next = std::sync::atomic::AtomicUsize::new(0);
        let all = std::sync::Mutex::new(Vec::new());
        std::thread::scope(|scope| {
            for _ in 0..3 {
                scope.spawn(|| {
                    while let Some(name) = names.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                        let file = std::fs::read(format!("{folder}/{name}")).unwrap();
                        let a = Instant::now();
                        let seen = picture_seen(&file, 1, 2048).unwrap();
                        let b = Instant::now();
                        let little = picture_seen(&file, 1, 192).unwrap();
                        let c = Instant::now();
                        let print = (Print::new(&little).unwrap(), Close::new(&seen).unwrap());
                        let d = Instant::now();
                        let quality = Quality::new(&seen);
                        let (group, kind) = name.split('.').next().unwrap().split_once('-').unwrap();
                        all.lock().unwrap().push((group.to_string(), kind.to_string(), print, Shot { quality, full: seen.full, size: file.len() as u64, time: 0 }, [b - a, c - b, d - c, d.elapsed()]));
                    }
                });
            }
        });
        let mut all = all.into_inner().unwrap();
        all.sort_by(|a, b| (&a.0, &a.1).cmp(&(&b.0, &b.1)));
        let times: Vec<Duration> = (0..4).map(|n| all.iter().map(|a| a.4[n]).sum::<Duration>() / all.len() as u32).collect();
        println!("each: read big {:?}, read small {:?}, print {:?}, quality {:?}", times[0], times[1], times[2], times[3]);
        let since = Instant::now();
        let (mut right, mut wrong) = (Vec::new(), Vec::new());
        for (n, a) in all.iter().enumerate() {
            for b in &all[n + 1..] {
                let share = same_scene(&a.2.0, &b.2.0).share;
                let fine = if share >= 0.45 { really(&a.2.1, &b.2.1) } else { 0.0 };
                let one = (fine, share, a.2.0.off(&b.2.0), format!("{}-{} {}-{}", a.0, a.1, b.0, b.1));
                if a.0 == b.0 { right.push(one) } else { wrong.push(one) }
            }
        }
        println!("{} pairs, {:?} each", right.len() + wrong.len(), since.elapsed() / (right.len() + wrong.len()) as u32);
        right.sort_by(|a, b| a.0.total_cmp(&b.0));
        wrong.sort_by(|a, b| b.0.total_cmp(&a.0));
        // Two groups are named once.
        let mut told = std::collections::HashSet::new();
        let groups = |s: &str| s.split(' ').map(|n| n.split('-').next().unwrap().to_string()).collect::<Vec<_>>();
        let few = |all: &[(f32, f32, u32, String)]| all.iter().take(30).map(|r| format!("{:.2} {:.2} {} {}", r.0, r.1, r.2, r.3)).collect::<Vec<_>>().join(" | ");
        println!("SAME {}", few(&right));
        wrong.retain(|w| told.insert(groups(&w.3)));
        println!("OTHER {}", few(&wrong));
        for least in [0.3, 0.4, 0.5, 0.6, 0.7, 0.8] {
            println!("AT {least}: {} of {} found, {} groups wrongly", right.iter().filter(|r| r.0 >= least).count(), right.len(), wrong.iter().filter(|r| r.0 >= least).count());
        }
        let mut far = [0; 65];
        right.iter().for_each(|r| far[r.2 as usize] += 1);
        println!("MARKS {far:?}");
        for set in all.chunk_by(|a, b| a.0 == b.0).filter(|s| s.len() == 7) {
            let shots: Vec<Shot> = set.iter().map(|a| a.3).collect();
            println!("KIND {}: {}", set[0].0, judge(&shots).iter().map(|s| format!("{} {:.0} {}", set[s.which].1, s.detail * 100.0, s.says)).collect::<Vec<_>>().join(" | "));
        }
        for kind in ["sharp", "soft", "shaken", "moved", "tilted", "small", "dark"] {
            print!("KIND {kind:7}");
            for a in all.iter().filter(|a| a.1 == kind) {
                let best = all.iter().find(|b| b.0 == a.0 && b.1 == "sharp").unwrap();
                let Some(at) = a.3.quality.sharp.iter().position(|&s| s > 0.0) else { continue };
                print!(" {:3.0}", a.3.quality.sharp[at] / best.3.quality.sharp[at] * 100.0);
            }
            println!();
        }
    }
}
