//! Time zone math without an OS database: a compact table of common zones
//! with their *current* DST rules, plus fixed UTC offsets.
//!
//! The rules are today's rules applied to every year (good for the dates
//! people actually look at; historical rule changes are not modelled).

/// Which weekday-of-month a transition falls on.
#[derive(Clone, Copy)]
enum Day {
    /// Last `weekday` of the month.
    Last(u8),
    /// `n`-th (1-based) `weekday` of the month.
    Nth(u8, u8),
    /// First `weekday` on or after day-of-month `d`.
    OnOrAfter(u8, u8),
}

/// What the clock time of a transition is measured in.
#[derive(Clone, Copy)]
enum Clock {
    Utc,
    /// Local wall time (standard time for the start, DST for the end).
    Wall,
}

#[derive(Clone, Copy)]
struct Edge {
    month: u8,
    day: Day,
    /// Days added after resolving `day` (Israel: Friday before the last Sunday).
    plus_days: i8,
    minute: i32,
    clock: Clock,
}

/// A DST rule: it starts at `start` and ends at `end` (one hour of saving).
#[derive(Clone, Copy)]
struct Rule {
    start: Edge,
    end: Edge,
}

const SUN: u8 = 0;
const THU: u8 = 4;
const FRI: u8 = 5;

/// EU: last Sunday of March to last Sunday of October, 01:00 UTC.
const EU: Rule = Rule {
    start: Edge {
        month: 3,
        day: Day::Last(SUN),
        plus_days: 0,
        minute: 60,
        clock: Clock::Utc,
    },
    end: Edge {
        month: 10,
        day: Day::Last(SUN),
        plus_days: 0,
        minute: 60,
        clock: Clock::Utc,
    },
};
/// US and Canada: second Sunday of March to first Sunday of November, 02:00 local.
const US: Rule = Rule {
    start: Edge {
        month: 3,
        day: Day::Nth(SUN, 2),
        plus_days: 0,
        minute: 120,
        clock: Clock::Wall,
    },
    end: Edge {
        month: 11,
        day: Day::Nth(SUN, 1),
        plus_days: 0,
        minute: 120,
        clock: Clock::Wall,
    },
};
/// Southern-hemisphere Australia: first Sunday of October to first Sunday of April.
const AU: Rule = Rule {
    start: Edge {
        month: 10,
        day: Day::Nth(SUN, 1),
        plus_days: 0,
        minute: 120,
        clock: Clock::Wall,
    },
    end: Edge {
        month: 4,
        day: Day::Nth(SUN, 1),
        plus_days: 0,
        minute: 180,
        clock: Clock::Wall,
    },
};
/// New Zealand: last Sunday of September to first Sunday of April.
const NZ: Rule = Rule {
    start: Edge {
        month: 9,
        day: Day::Last(SUN),
        plus_days: 0,
        minute: 120,
        clock: Clock::Wall,
    },
    end: Edge {
        month: 4,
        day: Day::Nth(SUN, 1),
        plus_days: 0,
        minute: 180,
        clock: Clock::Wall,
    },
};
/// Chile: the first Sunday on or after 2 September (Saturday 24:00 local)
/// to the first Sunday on or after 2 April.
const CL: Rule = Rule {
    start: Edge {
        month: 9,
        day: Day::OnOrAfter(SUN, 2),
        plus_days: 0,
        minute: 240,
        clock: Clock::Utc,
    },
    end: Edge {
        month: 4,
        day: Day::OnOrAfter(SUN, 2),
        plus_days: 0,
        minute: 180,
        clock: Clock::Utc,
    },
};
/// Israel: Friday before the last Sunday of March, 02:00, to the last
/// Sunday of October, 02:00.
const IL: Rule = Rule {
    start: Edge {
        month: 3,
        day: Day::Last(SUN),
        plus_days: -2,
        minute: 120,
        clock: Clock::Wall,
    },
    end: Edge {
        month: 10,
        day: Day::Last(SUN),
        plus_days: 0,
        minute: 120,
        clock: Clock::Wall,
    },
};
/// Egypt: last Friday of April, 00:00, to last Thursday of October, 24:00.
const EG: Rule = Rule {
    start: Edge {
        month: 4,
        day: Day::Last(FRI),
        plus_days: 0,
        minute: 0,
        clock: Clock::Wall,
    },
    end: Edge {
        month: 10,
        day: Day::Last(THU),
        plus_days: 0,
        minute: 1440,
        clock: Clock::Wall,
    },
};

struct ZoneDef {
    name: &'static str,
    /// Standard offset from UTC, minutes.
    std: i16,
    rule: Option<Rule>,
}

macro_rules! z {
    ($n:expr, $o:expr) => {
        ZoneDef {
            name: $n,
            std: $o,
            rule: None,
        }
    };
    ($n:expr, $o:expr, $r:expr) => {
        ZoneDef {
            name: $n,
            std: $o,
            rule: Some($r),
        }
    };
}

const ZONES: &[ZoneDef] = &[
    // Europe
    z!("Europe/London", 0, EU),
    z!("Europe/Dublin", 0, EU),
    z!("Europe/Lisbon", 0, EU),
    z!("Atlantic/Reykjavik", 0),
    z!("Europe/Madrid", 60, EU),
    z!("Europe/Paris", 60, EU),
    z!("Europe/Berlin", 60, EU),
    z!("Europe/Rome", 60, EU),
    z!("Europe/Amsterdam", 60, EU),
    z!("Europe/Brussels", 60, EU),
    z!("Europe/Vienna", 60, EU),
    z!("Europe/Zurich", 60, EU),
    z!("Europe/Stockholm", 60, EU),
    z!("Europe/Oslo", 60, EU),
    z!("Europe/Copenhagen", 60, EU),
    z!("Europe/Warsaw", 60, EU),
    z!("Europe/Prague", 60, EU),
    z!("Europe/Budapest", 60, EU),
    z!("Europe/Athens", 120, EU),
    z!("Europe/Helsinki", 120, EU),
    z!("Europe/Kyiv", 120, EU),
    z!("Europe/Bucharest", 120, EU),
    z!("Europe/Istanbul", 180),
    z!("Europe/Moscow", 180),
    // Americas
    z!("America/New_York", -300, US),
    z!("America/Toronto", -300, US),
    z!("America/Chicago", -360, US),
    z!("America/Denver", -420, US),
    z!("America/Phoenix", -420),
    z!("America/Los_Angeles", -480, US),
    z!("America/Vancouver", -480, US),
    z!("America/Anchorage", -540, US),
    z!("America/Halifax", -240, US),
    z!("Pacific/Honolulu", -600),
    z!("America/Mexico_City", -360),
    z!("America/Bogota", -300),
    z!("America/Lima", -300),
    z!("America/Caracas", -240),
    z!("America/Santiago", -240, CL),
    z!("America/Sao_Paulo", -180),
    z!("America/Argentina/Buenos_Aires", -180),
    z!("America/Montevideo", -180),
    // Asia
    z!("Asia/Dubai", 240),
    z!("Asia/Tehran", 210),
    z!("Asia/Baghdad", 180),
    z!("Asia/Riyadh", 180),
    z!("Asia/Jerusalem", 120, IL),
    z!("Asia/Karachi", 300),
    z!("Asia/Tashkent", 300),
    z!("Asia/Kolkata", 330),
    z!("Asia/Colombo", 330),
    z!("Asia/Kathmandu", 345),
    z!("Asia/Dhaka", 360),
    z!("Asia/Bangkok", 420),
    z!("Asia/Jakarta", 420),
    z!("Asia/Ho_Chi_Minh", 420),
    z!("Asia/Shanghai", 480),
    z!("Asia/Hong_Kong", 480),
    z!("Asia/Singapore", 480),
    z!("Asia/Taipei", 480),
    z!("Asia/Manila", 480),
    z!("Asia/Tokyo", 540),
    z!("Asia/Seoul", 540),
    // Africa
    z!("Africa/Cairo", 120, EG),
    z!("Africa/Johannesburg", 120),
    z!("Africa/Lagos", 60),
    z!("Africa/Algiers", 60),
    z!("Africa/Nairobi", 180),
    // Oceania
    z!("Australia/Perth", 480),
    z!("Australia/Darwin", 570),
    z!("Australia/Adelaide", 570, AU),
    z!("Australia/Brisbane", 600),
    z!("Australia/Sydney", 600, AU),
    z!("Australia/Melbourne", 600, AU),
    z!("Australia/Hobart", 600, AU),
    z!("Pacific/Auckland", 720, NZ),
    z!("Pacific/Fiji", 720),
    // Plain UTC and fixed offsets are `Zone::Fixed`, not table entries.
];

/// Number of named zones in the table (excluding raw offsets).
pub const ZONE_COUNT: usize = ZONES.len();

// ----- calendar -----------------------------------------------------------

/// Days since 1970-01-01 of a civil date (proleptic Gregorian).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Civil date `(year, month, day)` of a day number.
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// 0 = Sunday .. 6 = Saturday.
fn weekday(days: i64) -> i64 {
    (days + 4).rem_euclid(7)
}

fn days_in_month(y: i64, m: i64) -> i64 {
    days_from_civil(
        if m == 12 { y + 1 } else { y },
        if m == 12 { 1 } else { m + 1 },
        1,
    ) - days_from_civil(y, m, 1)
}

// ----- rules ---------------------------------------------------------------

/// The instant (minutes since the epoch, UTC) a transition happens.
fn edge_utc_min(year: i64, e: &Edge, std: i64, is_start: bool) -> i64 {
    let m = i64::from(e.month);
    let day = match e.day {
        Day::Last(wd) => {
            let last = days_from_civil(year, m, days_in_month(year, m));
            last - (weekday(last) - i64::from(wd)).rem_euclid(7)
        }
        Day::Nth(wd, n) => {
            let first = days_from_civil(year, m, 1);
            first + (i64::from(wd) - weekday(first)).rem_euclid(7) + 7 * (i64::from(n) - 1)
        }
        Day::OnOrAfter(wd, d) => {
            let from = days_from_civil(year, m, i64::from(d));
            from + (i64::from(wd) - weekday(from)).rem_euclid(7)
        }
    } + i64::from(e.plus_days);
    let off = match e.clock {
        Clock::Utc => 0,
        Clock::Wall if is_start => std,
        Clock::Wall => std + 60,
    };
    day * 1440 + i64::from(e.minute) - off
}

fn rule_active(rule: &Rule, std: i64, utc_min: i64) -> bool {
    // The year of the instant in standard time: transitions never sit
    // within hours of New Year, so this picks the right year's rule.
    let (year, _, _) = civil_from_days((utc_min + std).div_euclid(1440));
    let start = edge_utc_min(year, &rule.start, std, true);
    let end = edge_utc_min(year, &rule.end, std, false);
    if rule.start.month < rule.end.month {
        (start..end).contains(&utc_min)
    } else {
        utc_min >= start || utc_min < end
    }
}

// ----- zones ---------------------------------------------------------------

/// A resolved zone: a table entry or a fixed offset.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    Named(u8),
    /// Minutes from UTC, within -12:00..=+14:00.
    Fixed(i16),
}

/// The local time at an instant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Local {
    /// Offset from UTC in minutes (DST included).
    pub offset_min: i32,
    pub dst: bool,
    /// Minutes since local midnight.
    pub minute_of_day: u32,
}

impl Zone {
    /// Canonical text, accepted again by [`parse_zone`].
    pub fn name(self) -> String {
        match self {
            Zone::Named(i) => ZONES[usize::from(i)].name.to_owned(),
            Zone::Fixed(m) => offset_label(i32::from(m)),
        }
    }

    pub fn at(self, utc_ms: u64) -> Local {
        let utc_min = (utc_ms / 60_000) as i64;
        let (std, dst) = match self {
            Zone::Fixed(m) => (i64::from(m), false),
            Zone::Named(i) => {
                let z = &ZONES[usize::from(i)];
                let std = i64::from(z.std);
                (std, z.rule.is_some_and(|r| rule_active(&r, std, utc_min)))
            }
        };
        let offset = std + if dst { 60 } else { 0 };
        Local {
            offset_min: offset as i32,
            dst,
            minute_of_day: (utc_min + offset).rem_euclid(1440) as u32,
        }
    }
}

/// `UTC+05:30`, `UTC-08:00`, or `UTC` for zero.
pub fn offset_label(offset_min: i32) -> String {
    if offset_min == 0 {
        return "UTC".into();
    }
    let sign = if offset_min < 0 { '-' } else { '+' };
    let a = offset_min.abs();
    format!("UTC{sign}{:02}:{:02}", a / 60, a % 60)
}

/// `h12`: `3:04 PM`, otherwise `15:04`.
pub fn format_time(minute_of_day: u32, h12: bool) -> String {
    let (h, m) = (minute_of_day / 60 % 24, minute_of_day % 60);
    if h12 {
        let suffix = if h < 12 { "AM" } else { "PM" };
        let h = match h % 12 {
            0 => 12,
            x => x,
        };
        format!("{h}:{m:02} {suffix}")
    } else {
        format!("{h:02}:{m:02}")
    }
}

fn norm(s: &str) -> String {
    s.trim()
        .chars()
        .map(|c| match c {
            ' ' | '-' => '_',
            c => c.to_ascii_lowercase(),
        })
        .collect()
}

/// A zone from user input: an IANA name (`Europe/Madrid`, any case, spaces
/// for underscores), a unique city name (`madrid`, `new york`) or a UTC
/// offset (`UTC+5:30`, `GMT-3`, `+0530`, `-8`).
pub fn parse_zone(input: &str) -> Option<Zone> {
    let s = input.trim();
    if s.is_empty() || s.len() > 40 {
        return None;
    }
    if let Some(off) = parse_offset(s) {
        return Some(Zone::Fixed(off));
    }
    let n = norm(s);
    if let Some(i) = ZONES.iter().position(|z| norm(z.name) == n) {
        return Some(Zone::Named(i as u8));
    }
    // City alone, only if it is unambiguous.
    let mut hits = ZONES
        .iter()
        .enumerate()
        .filter(|(_, z)| z.name.rsplit('/').next().is_some_and(|c| norm(c) == n));
    match (hits.next(), hits.next()) {
        (Some((i, _)), None) if n != "utc" => Some(Zone::Named(i as u8)),
        _ => None,
    }
}

/// `UTC`, `GMT`, `Z`, optionally followed by a signed `h`, `hh`, `h:mm`,
/// `hhmm`; or just the signed part. Range -12:00..=+14:00.
pub fn parse_offset(input: &str) -> Option<i16> {
    let up = input.trim().to_ascii_uppercase();
    let (prefixed, rest) = match up.strip_prefix("UTC").or_else(|| up.strip_prefix("GMT")) {
        Some(r) => (true, r.trim()),
        None => (false, up.as_str()),
    };
    if rest.is_empty() {
        // Plain "UTC" / "GMT".
        return prefixed.then_some(0);
    }
    let (sign, digits) = match rest.as_bytes().first()? {
        b'+' => (1, &rest[1..]),
        b'-' => (-1, &rest[1..]),
        // A bare number needs a sign or a UTC/GMT prefix ("5" alone is not an offset).
        b'0'..=b'9' if prefixed => (1, rest),
        _ => return None,
    };
    let (h, m) = match digits.split_once(':') {
        Some((h, m)) => (h, m),
        None if digits.len() == 4 => digits.split_at(2),
        None => (digits, "0"),
    };
    if h.is_empty() || h.len() > 2 || m.len() > 2 || m.is_empty() {
        return None;
    }
    if !h.bytes().chain(m.bytes()).all(|b| b.is_ascii_digit()) {
        return None;
    }
    let (h, m): (i32, i32) = (h.parse().ok()?, m.parse().ok()?);
    if m > 59 {
        return None;
    }
    let total = sign * (h * 60 + m);
    (-720..=840).contains(&total).then_some(total as i16)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// UTC milliseconds of a civil UTC date and time.
    fn utc(y: i64, mo: i64, d: i64, h: i64, mi: i64) -> u64 {
        ((days_from_civil(y, mo, d) * 1440 + h * 60 + mi) * 60_000) as u64
    }

    fn at(zone: &str, t: u64) -> (i32, bool, String) {
        let l = parse_zone(zone).unwrap().at(t);
        (l.offset_min, l.dst, format_time(l.minute_of_day, false))
    }

    #[test]
    fn calendar_round_trip() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(weekday(0), 4); // Thursday
        for d in [-800_000, -1, 0, 19_000, 25_000, 60_000] {
            let (y, m, dd) = civil_from_days(d);
            assert_eq!(days_from_civil(y, m, dd), d);
        }
        assert_eq!(civil_from_days(days_from_civil(2024, 2, 29)), (2024, 2, 29));
    }

    #[test]
    fn madrid_eu_transitions() {
        // 2025: DST starts Sunday 30 March 01:00 UTC, ends Sunday 26 October 01:00 UTC.
        let before = utc(2025, 3, 30, 0, 59);
        let after = utc(2025, 3, 30, 1, 0);
        assert_eq!(at("Europe/Madrid", before), (60, false, "01:59".into()));
        assert_eq!(at("Europe/Madrid", after), (120, true, "03:00".into()));
        let before = utc(2025, 10, 26, 0, 59);
        let after = utc(2025, 10, 26, 1, 0);
        assert_eq!(at("Europe/Madrid", before), (120, true, "02:59".into()));
        assert_eq!(at("Europe/Madrid", after), (60, false, "02:00".into()));
        // The same instants in London (UTC+0 / +1) and Athens (+2 / +3).
        assert_eq!(
            at("Europe/London", utc(2025, 7, 1, 12, 0)),
            (60, true, "13:00".into())
        );
        assert_eq!(
            at("Europe/London", utc(2025, 1, 1, 12, 0)),
            (0, false, "12:00".into())
        );
        assert_eq!(
            at("Europe/Athens", utc(2025, 7, 1, 12, 0)),
            (180, true, "15:00".into())
        );
        // 2026: last Sunday of March is the 29th.
        assert_eq!(at("Europe/Madrid", utc(2026, 3, 29, 1, 0)).0, 120);
        assert_eq!(at("Europe/Madrid", utc(2026, 3, 29, 0, 59)).0, 60);
    }

    #[test]
    fn new_york_us_transitions() {
        // 2025: starts Sunday 9 March 02:00 EST (07:00 UTC), ends Sunday 2 November
        // 02:00 EDT (06:00 UTC).
        assert_eq!(
            at("America/New_York", utc(2025, 3, 9, 6, 59)),
            (-300, false, "01:59".into())
        );
        assert_eq!(
            at("America/New_York", utc(2025, 3, 9, 7, 0)),
            (-240, true, "03:00".into())
        );
        assert_eq!(
            at("America/New_York", utc(2025, 11, 2, 5, 59)),
            (-240, true, "01:59".into())
        );
        assert_eq!(
            at("America/New_York", utc(2025, 11, 2, 6, 0)),
            (-300, false, "01:00".into())
        );
        // Los Angeles transitions at 10:00 / 09:00 UTC.
        assert_eq!(at("America/Los_Angeles", utc(2025, 3, 9, 9, 59)).0, -480);
        assert_eq!(at("America/Los_Angeles", utc(2025, 3, 9, 10, 0)).0, -420);
        assert_eq!(at("America/Los_Angeles", utc(2025, 11, 2, 8, 59)).0, -420);
        assert_eq!(at("America/Los_Angeles", utc(2025, 11, 2, 9, 0)).0, -480);
        // Arizona never changes.
        assert_eq!(at("America/Phoenix", utc(2025, 7, 1, 0, 0)).0, -420);
    }

    #[test]
    fn sydney_southern_hemisphere() {
        // 2025: DST (AEDT +11) ends Sunday 6 April 03:00 local = 16:00 UTC the
        // day before; starts Sunday 5 October 02:00 AEST = 16:00 UTC the day before.
        assert_eq!(
            at("Australia/Sydney", utc(2025, 4, 5, 15, 59)),
            (660, true, "02:59".into())
        );
        assert_eq!(
            at("Australia/Sydney", utc(2025, 4, 5, 16, 0)),
            (600, false, "02:00".into())
        );
        assert_eq!(
            at("Australia/Sydney", utc(2025, 10, 4, 15, 59)),
            (600, false, "01:59".into())
        );
        assert_eq!(
            at("Australia/Sydney", utc(2025, 10, 4, 16, 0)),
            (660, true, "03:00".into())
        );
        // Summer spans New Year; winter does not.
        assert_eq!(at("Australia/Sydney", utc(2026, 1, 1, 0, 0)).0, 660);
        assert_eq!(at("Australia/Sydney", utc(2025, 12, 31, 23, 59)).0, 660);
        assert_eq!(at("Australia/Sydney", utc(2025, 7, 1, 0, 0)).0, 600);
        // Brisbane has no DST.
        assert_eq!(at("Australia/Brisbane", utc(2026, 1, 1, 0, 0)).0, 600);
        // New Zealand: starts last Sunday of September (28 Sep 2025, 14:00 UTC the 27th).
        assert_eq!(at("Pacific/Auckland", utc(2025, 9, 27, 13, 59)).0, 720);
        assert_eq!(at("Pacific/Auckland", utc(2025, 9, 27, 14, 0)).0, 780);
        assert_eq!(at("Pacific/Auckland", utc(2026, 1, 15, 0, 0)).0, 780);
    }

    #[test]
    fn kolkata_has_no_dst() {
        for (y, mo) in [(2025, 1), (2025, 3), (2025, 7), (2025, 10), (2026, 1)] {
            assert_eq!(
                at("Asia/Kolkata", utc(y, mo, 15, 12, 0)),
                (330, false, "17:30".into())
            );
        }
        assert_eq!(at("Asia/Kolkata", utc(2025, 6, 1, 20, 0)).2, "01:30"); // crosses midnight
        assert_eq!(at("Asia/Kathmandu", utc(2025, 6, 1, 0, 0)).2, "05:45");
    }

    #[test]
    fn other_rules() {
        // Israel 2025: starts Friday 28 March 02:00 (00:00 UTC), ends Sunday 26 Oct 02:00 IDT (23:00 UTC 25th).
        assert_eq!(at("Asia/Jerusalem", utc(2025, 3, 27, 23, 59)).0, 120);
        assert_eq!(at("Asia/Jerusalem", utc(2025, 3, 28, 0, 0)).0, 180);
        assert_eq!(at("Asia/Jerusalem", utc(2025, 10, 25, 22, 59)).0, 180);
        assert_eq!(at("Asia/Jerusalem", utc(2025, 10, 25, 23, 0)).0, 120);
        // Egypt 2025: Friday 25 April 00:00 EET (22:00 UTC the 24th) to Thursday 30 Oct 24:00 EEST (21:00 UTC).
        assert_eq!(at("Africa/Cairo", utc(2025, 4, 24, 21, 59)).0, 120);
        assert_eq!(at("Africa/Cairo", utc(2025, 4, 24, 22, 0)).0, 180);
        assert_eq!(at("Africa/Cairo", utc(2025, 10, 30, 20, 59)).0, 180);
        assert_eq!(at("Africa/Cairo", utc(2025, 10, 30, 21, 0)).0, 120);
        // Chile 2025: ends Sunday 6 April 03:00 UTC, starts Sunday 7 Sep 04:00 UTC.
        assert_eq!(at("America/Santiago", utc(2025, 4, 6, 2, 59)).0, -180);
        assert_eq!(at("America/Santiago", utc(2025, 4, 6, 3, 0)).0, -240);
        assert_eq!(at("America/Santiago", utc(2025, 9, 7, 3, 59)).0, -240);
        assert_eq!(at("America/Santiago", utc(2025, 9, 7, 4, 0)).0, -180);
    }

    #[test]
    fn parse_names() {
        let madrid = Some(Zone::Named(
            ZONES
                .iter()
                .position(|z| z.name == "Europe/Madrid")
                .unwrap() as u8,
        ));
        assert_eq!(parse_zone("Europe/Madrid"), madrid);
        assert_eq!(parse_zone("europe/madrid"), madrid);
        assert_eq!(parse_zone("  Madrid "), madrid);
        assert_eq!(
            parse_zone("new york").map(Zone::name).as_deref(),
            Some("America/New_York")
        );
        assert_eq!(
            parse_zone("America/New_York").map(Zone::name).as_deref(),
            Some("America/New_York")
        );
        assert_eq!(
            parse_zone("Buenos Aires").map(Zone::name).as_deref(),
            Some("America/Argentina/Buenos_Aires")
        );
        assert_eq!(parse_zone("Mars/Olympus"), None);
        assert_eq!(parse_zone(""), None);
        assert_eq!(parse_zone("Europe"), None);
        assert_eq!(parse_zone("UTC"), Some(Zone::Fixed(0)));
        assert_eq!(parse_zone(&"x".repeat(100)), None);
        // Every table name round-trips.
        for (i, z) in ZONES.iter().enumerate() {
            assert_eq!(parse_zone(z.name), Some(Zone::Named(i as u8)), "{}", z.name);
        }
        // No duplicate names.
        for (i, a) in ZONES.iter().enumerate() {
            assert!(ZONES[i + 1..].iter().all(|b| b.name != a.name));
        }
        const { assert!(ZONE_COUNT >= 60) };
    }

    #[test]
    fn parse_offsets() {
        assert_eq!(parse_offset("UTC+5:30"), Some(330));
        assert_eq!(parse_offset("utc+05:30"), Some(330));
        assert_eq!(parse_offset("GMT-3"), Some(-180));
        assert_eq!(parse_offset("UTC-08:00"), Some(-480));
        assert_eq!(parse_offset("+0530"), Some(330));
        assert_eq!(parse_offset("UTC+0545"), Some(345));
        assert_eq!(parse_offset("-8"), Some(-480));
        assert_eq!(parse_offset("+14"), Some(840));
        assert_eq!(parse_offset("UTC+14:00"), Some(840));
        assert_eq!(parse_offset("UTC-12"), Some(-720));
        assert_eq!(parse_offset("UTC"), Some(0));
        assert_eq!(parse_offset("GMT"), Some(0));
        assert_eq!(parse_offset("UTC+15"), None);
        assert_eq!(parse_offset("UTC-13"), None);
        assert_eq!(parse_offset("UTC+5:60"), None);
        assert_eq!(parse_offset("UTC+"), None);
        assert_eq!(parse_offset("UTC+abc"), None);
        assert_eq!(parse_offset("UTC+123"), None);
        assert_eq!(parse_offset("5"), None);
        assert_eq!(parse_offset("Z"), None);
        assert_eq!(parse_zone("UTC+5:30"), Some(Zone::Fixed(330)));
        assert_eq!(
            parse_zone("UTC+5:30").map(Zone::name).as_deref(),
            Some("UTC+05:30")
        );
        assert_eq!(
            parse_zone("UTC+00:00").map(Zone::name).as_deref(),
            Some("UTC")
        );
        // Canonical names parse back to the same zone.
        for m in [-720i16, -210, 0, 345, 840] {
            let z = Zone::Fixed(m);
            assert_eq!(parse_zone(&z.name()), Some(z));
        }
        let l = Zone::Fixed(330).at(utc(2025, 1, 1, 0, 0));
        assert_eq!((l.offset_min, l.dst, l.minute_of_day), (330, false, 330));
    }

    #[test]
    fn clock_formats() {
        assert_eq!(format_time(0, false), "00:00");
        assert_eq!(format_time(3 * 60 + 12, false), "03:12");
        assert_eq!(format_time(23 * 60 + 59, false), "23:59");
        assert_eq!(format_time(0, true), "12:00 AM");
        assert_eq!(format_time(5, true), "12:05 AM");
        assert_eq!(format_time(3 * 60 + 12, true), "3:12 AM");
        assert_eq!(format_time(12 * 60, true), "12:00 PM");
        assert_eq!(format_time(12 * 60 + 30, true), "12:30 PM");
        assert_eq!(format_time(15 * 60 + 4, true), "3:04 PM");
        assert_eq!(format_time(23 * 60 + 59, true), "11:59 PM");
        assert_eq!(offset_label(-210), "UTC-03:30");
        assert_eq!(offset_label(330), "UTC+05:30");
    }
}
