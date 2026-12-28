//! Sizes, dates and numbers in plain words.

use speed_base::windows::{Local, local};

pub const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// 118,638
/// A long name, as far as there is room for it on a button.
pub fn cut(name: &str, most: usize) -> String {
    if name.chars().count() <= most { name.into() } else { format!("{}\u{2026}", name.chars().take(most - 1).collect::<String>().trim_end()) }
}

pub fn count(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, d) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(d);
    }
    out
}

/// "1 thing", "2 things"
pub fn many(n: usize, one: &str) -> String {
    format!("{} {one}{}", count(n), if n == 1 { "" } else { "s" })
}

/// 7.1 but 53, in every size.
pub fn size(bytes: u64) -> String {
    let short = |n: f64| if n >= 9.95 { format!("{n:.0}") } else { format!("{n:.1}") };
    let n = bytes as f64;
    match bytes {
        0 => "nothing yet".into(),
        999_500_000_000.. => format!("{} TB", short(n / 1e12)),
        999_500_000.. => format!("{} GB", short(n / 1e9)),
        999_500.. => format!("{} MB", short(n / 1e6)),
        _ => format!("{} KB", (n / 1e3).round().max(1.0)),
    }
}

/// How long something still takes, in steps that people can follow: "about 2 minutes left".
pub fn left(seconds: f64) -> String {
    match seconds {
        5400.0.. => format!("about {} left", many((seconds / 3600.0).round() as usize, "hour")),
        55.0.. => format!("about {} left", many((seconds / 60.0).round() as usize, "minute")),
        7.5.. => format!("about {} seconds left", (seconds / 5.0).ceil() as usize * 5),
        _ => "a few seconds left".into(),
    }
}

/// Days since long ago, so that days can be counted between two dates.
pub fn day(d: Local) -> i64 {
    // The year starts in March, so the odd day of February comes last.
    let (y, m) = if d.month > 2 { (d.year as i64, d.month as i64 - 3) } else { (d.year as i64 - 1, d.month as i64 + 9) };
    y * 365 + y / 4 - y / 100 + y / 400 + (m * 153 + 2) / 5 + d.day as i64
}

pub fn month(n: u16) -> &'static str {
    MONTHS[(n as usize).clamp(1, 12) - 1]
}

pub fn when(time: u64, now: Local) -> String {
    if time == 0 {
        return String::new();
    }
    let d = local(time);
    match day(now) - day(d) {
        0 => format!("today {:02}:{:02}", d.hour, d.minute),
        1 => "yesterday".into(),
        days @ 2..=6 => format!("{days} days ago"),
        _ => format!("{} {} {}", d.day, MONTHS[(d.month as usize).clamp(1, 12) - 1], d.year),
    }
}

/// The same for a narrow column: "13:48", "20 Dec", or "20 Dec 2025".
pub fn short(time: u64, now: Local) -> String {
    if time == 0 {
        return String::new();
    }
    let d = local(time);
    let month = MONTHS[(d.month as usize).clamp(1, 12) - 1];
    match () {
        _ if day(now) == day(d) => format!("{:02}:{:02}", d.hour, d.minute),
        _ if d.year == now.year => format!("{} {month}", d.day),
        _ => format!("{} {month} {}", d.day, d.year),
    }
}

/// The same where the day stands above it: "13:48" in the last days, and after that the day.
pub fn clock(time: u64, now: Local) -> String {
    let d = local(time);
    if (0..7).contains(&(day(now) - day(d))) { format!("{:02}:{:02}", d.hour, d.minute) } else { short(time, now) }
}

/// "3 Dec 2026"
pub fn date(time: u64) -> String {
    let d = local(time);
    format!("{} {} {}", d.day, month(d.month), d.year)
}

/// The day something happened, for a list of days: each of the last ones by its name, then the months, then the years.
pub fn on_day(time: u64, now: Local) -> String {
    const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    const DAYS: [&str; 7] = ["Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday", "Monday"];
    let d = local(time);
    let month = MONTHS[(d.month as usize).clamp(1, 12) - 1];
    match day(now) - day(d) {
        ..0 => "After today".into(),
        0 => "Today".into(),
        1 => "Yesterday".into(),
        2..=6 => format!("{} {} {month}", DAYS[day(d).rem_euclid(7) as usize], d.day),
        _ if (d.year, d.month) == (now.year, now.month) => format!("Earlier in {month}"),
        _ if d.year == now.year => month.into(),
        _ => d.year.to_string(),
    }
}

/// The group a date belongs to.
pub fn age(time: u64, now: Local) -> String {
    let d = local(time);
    match day(now) - day(d) {
        ..0 => "After today".into(), // made while the clock was wrong
        0 => "Today".into(),
        1 => "Yesterday".into(),
        2..=6 => "Past 7 days".into(),
        7..=30 => "Past 30 days".into(),
        _ if d.year == now.year => "This year".into(),
        _ => d.year.to_string(),
    }
}

pub fn bulk(bytes: u64) -> &'static str {
    match bytes {
        1_000_000_000.. => "Over 1 GB",
        100_000_000.. => "Over 100 MB",
        10_000_000.. => "Over 10 MB",
        1_000_000.. => "Over 1 MB",
        _ => "Under 1 MB",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words() {
        assert_eq!([count(7), count(1000), count(118_638), count(1_000_000)], ["7", "1,000", "118,638", "1,000,000"]);
        assert_eq!((many(1, "thing"), many(0, "thing")), ("1 thing".into(), "0 things".into()));
        let sizes = [(0, "nothing yet"), (1, "1 KB"), (1499, "1 KB"), (999_499, "999 KB"), (999_500, "1.0 MB"), (7_100_000, "7.1 MB"), (9_949_999, "9.9 MB"), (9_950_000, "10 MB"), (53_200_000_000, "53 GB"), (2_000_000_000_000, "2.0 TB")];
        sizes.iter().for_each(|(n, text)| assert_eq!(size(*n), *text));
    }

    #[test]
    fn a_list_of_days() {
        let at = |month, day, hour| speed_base::windows::from_local([2026, month, day, hour, 0, 0]);
        let now = local(at(12, 28, 15));
        let all = [((12, 28, 9), "Today"), ((12, 27, 9), "Yesterday"), ((12, 26, 23), "Saturday 26 December"), ((12, 22, 1), "Tuesday 22 December"), ((12, 21, 9), "Earlier in December"), ((11, 30, 9), "November"), ((12, 29, 1), "After today")];
        all.iter().for_each(|((m, d, h), says)| assert_eq!(on_day(at(*m, *d, *h), now), *says));
        assert_eq!((clock(at(12, 22, 1), now), clock(at(12, 21, 9), now), date(at(1, 3, 9))), ("01:00".into(), "21 Dec".into(), "3 Jan 2026".into()));
    }

    #[test]
    fn days() {
        let d = |year, month, day| Local { year, month, day, ..Local::default() };
        assert_eq!(day(d(2026, 3, 1)) - day(d(2026, 2, 28)), 1);
        assert_eq!(day(d(2024, 3, 1)) - day(d(2024, 2, 28)), 2);
        assert_eq!(day(d(2026, 1, 1)) - day(d(2025, 12, 31)), 1);
        assert_eq!(day(d(2026, 12, 24)) - day(d(2025, 12, 24)), 365);
        assert_eq!(day(d(2001, 1, 1)) - day(d(2000, 1, 1)), 366);
        let noon = 134_000_000_000_000_000; // some day in 2025
        let (today, a_day) = (local(noon), 24 * 3600 * 10_000_000);
        assert_eq!([noon + 3 * a_day, noon, noon - a_day, noon - 6 * a_day, noon - 30 * a_day].map(|t| age(t, today)), ["After today", "Today", "Yesterday", "Past 7 days", "Past 30 days"]);
    }
}
