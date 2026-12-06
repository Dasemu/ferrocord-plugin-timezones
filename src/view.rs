//! What gets shown: badge text, tooltips and summaries (pure, host-testable).

use crate::store::Entry;
use crate::tz::{format_time, offset_label};

/// Display settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Style {
    pub h12: bool,
    /// Current time instead of the time the message was sent.
    pub show_current: bool,
}

/// `(badge text, tooltip)` for a message sent at `sent_ms` by `entry`.
pub fn badge(entry: &Entry, sent_ms: u64, now_ms: u64, style: Style) -> (String, String) {
    let at = if style.show_current { now_ms } else { sent_ms };
    let l = entry.zone.at(at);
    let text = format!("\u{1F552} {}", format_time(l.minute_of_day, style.h12));
    let who = if entry.name.is_empty() {
        "Their"
    } else {
        &entry.name
    };
    let when = if style.show_current {
        "time now"
    } else {
        "time when sent"
    };
    let tooltip = format!(
        "{who}: {when}. {} ({}{})",
        entry.zone.name(),
        offset_label(l.offset_min),
        if l.dst { ", DST" } else { "" },
    );
    (text, tooltip)
}

/// "It's 03:12 for Ana".
pub fn its_time(entry: &Entry, now_ms: u64, h12: bool) -> String {
    let t = format_time(entry.zone.at(now_ms).minute_of_day, h12);
    let who = if entry.name.is_empty() {
        "them"
    } else {
        &entry.name
    };
    format!("It's {t} for {who}")
}

/// Cuts `s` to `max` characters, ending with an ellipsis when cut.
pub fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_owned();
    }
    let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
    out.push('\u{2026}');
    out
}

/// A one-line list of people and their time now, fitted to `max` characters
/// (the toast limit), with a "+N more" tail when it does not all fit.
pub fn summary<'a>(
    entries: impl Iterator<Item = &'a Entry>,
    now_ms: u64,
    h12: bool,
    max: usize,
) -> String {
    let mut items: Vec<String> = entries
        .map(|e| {
            let who = if e.name.is_empty() { "?" } else { &e.name };
            format!(
                "{who} {}",
                format_time(e.zone.at(now_ms).minute_of_day, h12)
            )
        })
        .collect();
    if items.is_empty() {
        return "No timezones saved. Use /tz set @user <zone>".into();
    }
    items.sort_by_key(|s| s.to_lowercase());
    let total = items.len();
    let mut out = String::new();
    let mut shown = 0;
    for (i, it) in items.iter().enumerate() {
        let tail_reserve = if i + 1 < total { 12 } else { 0 };
        let add = if out.is_empty() {
            it.clone()
        } else {
            format!(", {it}")
        };
        if out.chars().count() + add.chars().count() + tail_reserve > max && shown > 0 {
            break;
        }
        out.push_str(&add);
        shown += 1;
    }
    if shown < total {
        out.push_str(&format!(" (+{} more)", total - shown));
    }
    truncate(&out, max)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tz::parse_zone;

    fn entry(zone: &str, name: &str) -> Entry {
        Entry {
            user: 1,
            zone: parse_zone(zone).unwrap(),
            name: name.into(),
        }
    }

    // 2025-07-01 01:12 UTC
    const T: u64 = 1_751_332_320_000;

    #[test]
    fn badge_uses_sent_or_current_time() {
        let e = entry("Europe/Madrid", "Ana");
        let sent = Style::default();
        let (text, tip) = badge(&e, T, T + 3_600_000 * 5, sent);
        assert_eq!(text, "\u{1F552} 03:12");
        assert!(
            tip.contains("Europe/Madrid") && tip.contains("UTC+02:00") && tip.contains("DST"),
            "{tip}"
        );
        assert!(tip.contains("when sent"));
        let now = Style {
            show_current: true,
            ..sent
        };
        let (text, tip) = badge(&e, T, T + 3_600_000 * 5, now);
        assert_eq!(text, "\u{1F552} 08:12");
        assert!(tip.contains("time now"));
    }

    #[test]
    fn badge_12h_and_fixed_offset() {
        let e = entry("UTC+5:30", "");
        let (text, tip) = badge(
            &e,
            T,
            0,
            Style {
                h12: true,
                show_current: false,
            },
        );
        assert_eq!(text, "\u{1F552} 6:42 AM");
        assert!(
            tip.starts_with("Their:") && tip.contains("UTC+05:30") && !tip.contains("DST"),
            "{tip}"
        );
        assert!(tip.chars().count() <= 200);
    }

    #[test]
    fn time_sentence() {
        assert_eq!(
            its_time(&entry("Europe/Madrid", "Ana"), T, false),
            "It's 03:12 for Ana"
        );
        assert_eq!(
            its_time(&entry("Europe/Madrid", "Ana"), T, true),
            "It's 3:12 AM for Ana"
        );
        assert_eq!(its_time(&entry("UTC", ""), T, false), "It's 01:12 for them");
    }

    #[test]
    fn summary_fits_the_toast() {
        let es: Vec<Entry> = (0..60)
            .map(|i| entry("UTC", &format!("User{i:02}")))
            .collect();
        let s = summary(es.iter(), T, false, 200);
        assert!(s.chars().count() <= 200, "{s}");
        assert!(s.contains("more)"), "{s}");
        let few = [entry("UTC", "Zed"), entry("Asia/Tokyo", "Amy")];
        assert_eq!(summary(few.iter(), T, false, 200), "Amy 10:12, Zed 01:12");
        assert!(summary(std::iter::empty(), T, false, 200).starts_with("No timezones"));
        assert_eq!(truncate("abcdef", 4), "abc\u{2026}");
    }
}
