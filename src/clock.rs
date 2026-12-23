//! "Remind me at 20:15" as a number of minutes from now.
//!
//! A reminder in Omarchy takes minutes and no time of day, and that is all the
//! model was taught. So a time in a reminder is written as "in 40 minutes"
//! before anything else reads the request. The plan shows the wait, which
//! tells the user which 8 o'clock was understood.

use crate::hints::{close_edge, open_edge};

const DAY: u32 = 24 * 60;

/// The time of day in minutes since midnight, and the second.
pub fn now() -> Option<(u32, u32)> {
    extern "C" {
        fn localtime_r(time: *const i64, tm: *mut u64) -> *mut u64;
    }
    let seconds = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_secs() as i64;
    // `struct tm` starts with the second, the minute and the hour, as three
    // 32-bit numbers, and takes less than half of this room.
    let mut tm = [0u64; 16];
    // SAFETY: both pointers are valid for the call, and `tm` is larger than
    // the struct and aligned for it. `time_t` has 64 bits on every platform
    // Makase is built for.
    if unsafe { localtime_r(&seconds, tm.as_mut_ptr()) }.is_null() {
        return None;
    }
    // SAFETY: a `u64` array holds twice as many `i32`, all of them set.
    let fields = unsafe { std::slice::from_raw_parts(tm.as_ptr().cast::<i32>(), 3) };
    let [second, minute, hour] = [fields[0], fields[1], fields[2]].map(|n| n.unsigned_abs());
    (hour < 24 && minute < 60).then_some((hour * 60 + minute, second))
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Half {
    Am,
    Pm,
    /// 24-hour time, as in `20:15` and `08:15`.
    Full,
    Unsaid,
}

/// `5pm`, `8:15`, `20.15`, `noon`: the hour, the minute, and what it says
/// about the half of the day. A number alone counts, as in "at 5".
fn time_in(word: &str) -> Option<(u32, u32, Half, bool)> {
    match word {
        "noon" | "midday" => return Some((12, 0, Half::Full, true)),
        "midnight" => return Some((0, 0, Half::Full, true)),
        _ => {}
    }
    let (digits, half) = [("a.m", Half::Am), ("p.m", Half::Pm), ("am", Half::Am), ("pm", Half::Pm)]
        .iter()
        .find_map(|(end, half)| word.strip_suffix(end).map(|rest| (rest, *half)))
        .unwrap_or((word, Half::Unsaid));
    let (hour, minute) = match digits.split_once([':', '.']) {
        Some((hour, minute)) if minute.len() == 2 => (hour, Some(minute)),
        Some(_) => return None,
        None => (digits, None),
    };
    let number = |text: &str| {
        (!text.is_empty() && text.len() <= 2 && text.bytes().all(|b| b.is_ascii_digit()))
            .then(|| text.parse::<u32>().ok())
            .flatten()
    };
    let (h, m) = (number(hour)?, minute.map_or(Some(0), number)?);
    let half = match half {
        Half::Unsaid if h > 12 || h == 0 || hour.starts_with('0') => Half::Full,
        Half::Am | Half::Pm if h == 0 || h > 12 => return None,
        other => other,
    };
    (h < 24 && m < 60).then_some((h, m, half, minute.is_some() || half != Half::Unsaid))
}

/// Minutes from `now` until that time. `None` when it is not clear which day.
fn wait(hour: u32, minute: u32, half: Half, day: Option<&str>, now: (u32, u32)) -> u32 {
    let am = (hour % 12) * 60 + minute;
    let pm = am + DAY / 2;
    // The next time the clock shows it. A few seconds past counts as past.
    let until = |at: u32| match (at + DAY - now.0) % DAY {
        0 => DAY,
        n => n,
    };
    let tomorrow = |at: u32| at + DAY - now.0;
    match (half, day) {
        (Half::Full, Some("tomorrow")) => tomorrow(hour * 60 + minute),
        (Half::Full, _) => until(hour * 60 + minute),
        (Half::Am, Some("tomorrow")) => tomorrow(am),
        (Half::Pm, Some("tomorrow")) => tomorrow(pm),
        // Nobody means 3 at night without saying so.
        (Half::Unsaid, Some("tomorrow")) => tomorrow(if (7..12).contains(&hour) { am } else { pm }),
        (Half::Am, _) | (Half::Unsaid, Some("morning")) => until(am),
        (Half::Pm, _) | (Half::Unsaid, Some("evening")) => until(pm),
        (Half::Unsaid, Some("night")) if (5..12).contains(&hour) => until(pm),
        (Half::Unsaid, Some("night")) => until(am),
        (Half::Unsaid, _) => until(am).min(until(pm)),
    }
}

/// `request` with each time of day in it as minutes from `now`. A request that
/// is not for a reminder, or that says "in 20 minutes" already, stays as it is.
pub fn as_minutes(request: &str, now: (u32, u32)) -> String {
    const DAYS: &[&str] = &[
        "monday",
        "tuesday",
        "wednesday",
        "thursday",
        "friday",
        "saturday",
        "sunday",
        "mondays",
        "tuesdays",
        "wednesdays",
        "thursdays",
        "fridays",
        "saturdays",
        "sundays",
        "week",
        "month",
        "weekend",
        "weekday",
        "weekdays",
    ];
    let typed: Vec<&str> = request.split(' ').collect();
    let read: Vec<String> = typed.iter().map(|word| close_edge(open_edge(word)).trim_end_matches('?').to_lowercase()).collect();
    let word = |at: usize| read.get(at).map_or("", String::as_str);
    if !read.iter().any(|word| word.starts_with("remind")) || request.starts_with('/') {
        return request.to_string();
    }
    let unit = |word: &str| ["min", "sec", "hour", "hr"].iter().any(|unit| word.starts_with(unit));
    let number = |word: &str| word.starts_with(|c: char| c.is_ascii_digit()) || ["a", "an", "one", "two", "five", "ten", "half"].contains(&word);
    // "in 5" is five minutes, and "in two hours" says so.
    let digit = |word: &str| word.starts_with(|c: char| c.is_ascii_digit());
    let says_how_long = (0..read.len()).any(|at| match word(at) {
        "in" if digit(word(at + 1)) => true,
        "in" | "after" => number(word(at + 1)) && (at + 2..at + 5).any(|at| unit(word(at))),
        _ => false,
    });
    // Which Monday, and every day, are more than a reminder can hold.
    let another_day =
        (1..read.len()).any(|at| DAYS.contains(&word(at)) && ["on", "next", "this", "every"].contains(&word(at - 1))) || read.iter().any(|word| word == "every" || word == "daily");
    if says_how_long || another_day {
        return request.to_string();
    }

    let mut out: Vec<String> = Vec::new();
    let mut at = 0;
    while at < typed.len() {
        match phrase(&read, &typed, at, now) {
            Some((end, minutes)) => {
                let last = typed[end - 1];
                let mark = if last.ends_with(',') { "," } else { "" };
                let unit = if minutes == 1 { "minute" } else { "minutes" };
                out.extend(["in".into(), minutes.to_string(), format!("{unit}{mark}")]);
                at = end;
            }
            None => {
                out.push(typed[at].to_string());
                at += 1;
            }
        }
    }
    out.join(" ")
}

/// A time of day that starts at word `start`, with the day beside it: where
/// it ends, and how many minutes away it is.
fn phrase(read: &[String], typed: &[&str], start: usize, now: (u32, u32)) -> Option<(usize, u32)> {
    let word = |at: usize| read.get(at).map_or("", String::as_str);
    // "today at 5", "tonight at 8", "tomorrow at noon"
    let day_word = |at: usize| -> Option<(&'static str, usize)> {
        match (word(at), word(at + 1), word(at + 2)) {
            ("tomorrow", "morning", _) => Some(("tomorrow", 2)),
            ("tomorrow", _, _) => Some(("tomorrow", 1)),
            ("tonight", _, _) => Some(("night", 1)),
            ("today", _, _) => Some(("today", 1)),
            ("this", "morning", _) | ("in", "the", "morning") => Some(("morning", if word(at) == "in" { 3 } else { 2 })),
            ("this", "afternoon" | "evening", _) => Some(("evening", 2)),
            ("in", "the", "afternoon" | "evening") => Some(("evening", 3)),
            ("at", "night", _) => Some(("night", 2)),
            _ => None,
        }
    };
    let (mut day, mut at) = match day_word(start) {
        Some((day, used)) => (Some(day), start + used),
        None => (None, start),
    };
    // "for 6pm" is a time and "for 6" may be six people.
    let clear = |word: &str| time_in(word).is_some_and(|(.., sure)| sure);
    let led = ["at", "@", "by"].contains(&word(at)) || word(at) == "for" && clear(word(at + 1));
    at += usize::from(led);
    // "@5pm"
    let glued = typed.get(at).is_some_and(|word| word.starts_with('@') && word.len() > 1);
    let bare = word(at).trim_start_matches('@');
    let (hour, minute, mut half, mut sure) = time_in(bare)?;
    let named = matches!(bare, "noon" | "midday" | "midnight");
    at += 1;
    match word(at) {
        "am" | "a.m" if half == Half::Unsaid => (half, sure, at) = (Half::Am, true, at + 1),
        "pm" | "p.m" if half == Half::Unsaid => (half, sure, at) = (Half::Pm, true, at + 1),
        "o'clock" | "oclock" => (sure, at) = (true, at + 1),
        _ => {}
    }
    if day.is_none() {
        if let Some((after, used)) = day_word(at) {
            // "at 5 in the morning" ends there.
            (day, sure, at) = (Some(after), true, at + used);
        }
    }
    // "look at 5 photos" is not a time, and "the 3pm call" says which call.
    let ends = at >= read.len() || typed[at - 1].ends_with([',', '.', ';', '!']) || ["to", "about", "that", "for", "and"].contains(&word(at));
    let said = led
        || glued
        || start > 0 && word(start - 1).starts_with("remind")
        || start > 1 && word(start - 2).starts_with("remind") && word(start - 1) == "me"
        || start == 0
        || day.is_some();
    if !said || !(sure || ends) || (named && !led && day.is_none() && !ends) || !(ends || led || glued || day.is_some()) {
        return None;
    }
    let minutes = wait(hour, minute, half, day, now);
    // Half a minute and more counts as past, so the wait is not too long.
    let minutes = if now.1 >= 30 && minutes > 1 { minutes - 1 } else { minutes };
    Some((at, minutes))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 14:46, a few seconds in.
    const NOW: (u32, u32) = (14 * 60 + 46, 5);

    fn at(text: &str) -> String {
        as_minutes(text, NOW)
    }

    #[test]
    fn a_time_of_day_becomes_a_wait() {
        for (typed, wanted) in [
            ("remind me at 20:15 to call mom", "remind me in 329 minutes to call mom"),
            ("remind me at 5pm to leave", "remind me in 134 minutes to leave"),
            ("Remind me at 5 PM to leave", "Remind me in 134 minutes to leave"),
            ("remind me to call Sam at 8:15 pm", "remind me to call Sam in 329 minutes"),
            ("remind me to stretch at 3", "remind me to stretch in 14 minutes"),
            ("remind me at 5 o'clock to leave", "remind me in 134 minutes to leave"),
            ("remind me @5pm to leave", "remind me in 134 minutes to leave"),
            ("remind me 5pm to leave", "remind me in 134 minutes to leave"),
            ("at 5pm remind me to leave", "in 134 minutes remind me to leave"),
            ("remind me at 5 p.m. to leave", "remind me in 134 minutes to leave"),
            ("set a reminder at midnight to sleep", "set a reminder in 554 minutes to sleep"),
            ("set a reminder for 6pm", "set a reminder in 194 minutes"),
            ("remind me at noon to eat", "remind me in 1274 minutes to eat"),
            // 2 is next at 2 in the morning, and 14:46 has only just been.
            ("remind me at 2 to sleep", "remind me in 674 minutes to sleep"),
            ("remind me at 14:46 to sleep", "remind me in 1440 minutes to sleep"),
            ("remind me at 14:47 to look", "remind me in 1 minute to look"),
            ("remind me at 08:15 to get up", "remind me in 1049 minutes to get up"),
            ("remind me at 8:15 to get up", "remind me in 329 minutes to get up"),
            ("remind me tonight at 8 to call", "remind me in 314 minutes to call"),
            ("remind me at 8 tonight to call", "remind me in 314 minutes to call"),
            ("remind me at 12 tonight to sleep", "remind me in 554 minutes to sleep"),
            ("remind me at 7 in the morning to run", "remind me in 974 minutes to run"),
            ("remind me tomorrow at 9 to run", "remind me in 1094 minutes to run"),
            ("remind me at 9am tomorrow to run", "remind me in 1094 minutes to run"),
            ("remind me tomorrow at 1pm to eat", "remind me in 1334 minutes to eat"),
            // More than a day, which the planner refuses with the range.
            ("remind me tomorrow at 5pm to eat", "remind me in 1574 minutes to eat"),
            ("remind me at 5pm to leave and at 6pm to eat", "remind me in 134 minutes to leave and in 194 minutes to eat"),
            ("remind me at 5pm about the 6pm call", "remind me in 134 minutes about the 6pm call"),
            ("remind me at 5pm, to leave", "remind me in 134 minutes, to leave"),
        ] {
            assert_eq!(at(typed), wanted, "{typed}");
        }
        // The seconds that have gone by come off.
        assert_eq!(as_minutes("remind me at 5pm to go", (14 * 60 + 46, 45)), "remind me in 133 minutes to go");
        assert_eq!(as_minutes("remind me at 14:47 to go", (14 * 60 + 46, 45)), "remind me in 1 minute to go");
    }

    #[test]
    fn everything_else_stays_as_typed() {
        for typed in [
            "remind me in 20 minutes that the meeting is at 3pm",
            "remind me in 1 hour to be at gate 5 at 6",
            "remind me in 5 to eat at 6pm",
            "remind me to look at 5 photos",
            "remind me on monday at 5pm to leave",
            "remind me every day at 5pm to leave",
            "remind me about the 3pm call",
            "remind me to book a table for 6",
            "remind me to leave",
            "remind me at 25:00 to leave",
            "remind me at 13pm to leave",
            "remind me at half past 5 to leave",
            "turn on the night light at 8pm",
            "volume 40",
            "show my reminders",
        ] {
            assert_eq!(at(typed), typed);
        }
    }

    #[test]
    fn the_machine_knows_what_time_it_is() {
        let (minutes, second) = now().unwrap();
        assert!(minutes < DAY && second <= 60);
        // `date` reads the same clock.
        let out = std::process::Command::new("date").arg("+%H %M").output().unwrap();
        let text = String::from_utf8(out.stdout).unwrap();
        let (h, m) = text.trim().split_once(' ').unwrap();
        let theirs = h.parse::<u32>().unwrap() * 60 + m.parse::<u32>().unwrap();
        assert!((theirs + DAY - minutes) % DAY <= 1, "{theirs} {minutes}");
    }
}
