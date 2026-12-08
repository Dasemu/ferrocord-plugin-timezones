//! Parsing of `/tz` and `/time` arguments (pure, host-testable).

use crate::i18n::Lang;

/// Who a command refers to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UserRef {
    /// A mention (`<@id>`, `<@!id>`) or a bare snowflake.
    Id(u64),
    /// `@name`, resolved against names the plugin has seen.
    Name(String),
}

/// A parsed command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cmd {
    Set(UserRef, String),
    Me(String),
    Del(UserRef),
    /// `insert`: put the summary in the composer instead of a toast.
    List {
        insert: bool,
    },
    /// `/time [@user]`
    Time(Option<UserRef>),
    /// Usage problem; its text is the toast.
    Usage(Usage),
}

/// Which usage line to show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Usage {
    Tz,
    Set,
    Del,
    Me,
    Time,
}

impl Usage {
    pub fn text(self, lang: Lang) -> &'static str {
        match self {
            Usage::Tz => lang.usage_tz(),
            Usage::Set => lang.usage_set(),
            Usage::Del => lang.usage_del(),
            Usage::Me => lang.usage_me(),
            Usage::Time => lang.usage_time(),
        }
    }
}

/// The first user reference in `s` and the text after it.
///
/// Accepts `<@123>`, `<@!123>`, a bare 15-20 digit id and `@name` (name = up
/// to the next space). Role (`<@&id>`) and channel mentions are refused.
pub fn parse_user_ref(s: &str) -> Option<(UserRef, &str)> {
    let s = s.trim_start();
    if let Some(inner) = s.strip_prefix("<@") {
        let (id, rest) = inner.split_once('>')?;
        let id = id.strip_prefix('!').unwrap_or(id);
        return Some((UserRef::Id(parse_id(id)?), rest.trim()));
    }
    if let Some(name) = s.strip_prefix('@') {
        let (name, rest) = name.split_once(char::is_whitespace).unwrap_or((name, ""));
        if name.is_empty() || name.starts_with('<') {
            return None;
        }
        return Some((UserRef::Name(name.to_owned()), rest.trim()));
    }
    let (tok, rest) = s.split_once(char::is_whitespace).unwrap_or((s, ""));
    if (15..=20).contains(&tok.len()) {
        return Some((UserRef::Id(parse_id(tok)?), rest.trim()));
    }
    None
}

fn parse_id(s: &str) -> Option<u64> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok().filter(|&n| n != 0)
}

/// `/tz ...`
pub fn parse_tz(args: &str) -> Cmd {
    let args = args.trim();
    let (sub, rest) = args.split_once(char::is_whitespace).unwrap_or((args, ""));
    let rest = rest.trim();
    match sub.to_ascii_lowercase().as_str() {
        "set" => match parse_user_ref(rest) {
            Some((u, zone)) if !zone.is_empty() => Cmd::Set(u, zone.to_owned()),
            _ => Cmd::Usage(Usage::Set),
        },
        "me" | "self" => {
            if rest.is_empty() {
                Cmd::Usage(Usage::Me)
            } else {
                Cmd::Me(rest.to_owned())
            }
        }
        "del" | "delete" | "remove" | "rm" | "clear" => match parse_user_ref(rest) {
            Some((u, _)) => Cmd::Del(u),
            None => Cmd::Usage(Usage::Del),
        },
        "list" | "ls" => Cmd::List {
            insert: matches!(rest.to_ascii_lowercase().as_str(), "insert" | "paste"),
        },
        _ => Cmd::Usage(Usage::Tz),
    }
}

/// `/time [@user]`
pub fn parse_time(args: &str) -> Cmd {
    let args = args.trim();
    if args.is_empty() || args.eq_ignore_ascii_case("me") {
        return Cmd::Time(None);
    }
    match parse_user_ref(args) {
        Some((u, _)) => Cmd::Time(Some(u)),
        None => Cmd::Usage(Usage::Time),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: u64 = 123_456_789_012_345_678;

    #[test]
    fn mentions() {
        assert_eq!(
            parse_user_ref("<@123456789012345678> Europe/Madrid"),
            Some((UserRef::Id(ID), "Europe/Madrid"))
        );
        assert_eq!(
            parse_user_ref("<@!123456789012345678>  UTC+2 "),
            Some((UserRef::Id(ID), "UTC+2"))
        );
        assert_eq!(
            parse_user_ref("<@123456789012345678>"),
            Some((UserRef::Id(ID), ""))
        );
        assert_eq!(
            parse_user_ref("123456789012345678 Asia/Tokyo"),
            Some((UserRef::Id(ID), "Asia/Tokyo"))
        );
        assert_eq!(
            parse_user_ref("@Ana new york"),
            Some((UserRef::Name("Ana".into()), "new york"))
        );
        assert_eq!(
            parse_user_ref("@Ana"),
            Some((UserRef::Name("Ana".into()), ""))
        );
    }

    #[test]
    fn rejects_non_users() {
        assert_eq!(parse_user_ref("<@&123456789012345678> x"), None); // role
        assert_eq!(parse_user_ref("<#123456789012345678>"), None); // channel
        assert_eq!(parse_user_ref("<@abc>"), None);
        assert_eq!(parse_user_ref("<@>"), None);
        assert_eq!(parse_user_ref("<@0>"), None);
        assert_eq!(parse_user_ref("<@99999999999999999999999>"), None); // overflow
        assert_eq!(parse_user_ref("<@123"), None); // unterminated
        assert_eq!(parse_user_ref("@"), None);
        assert_eq!(parse_user_ref("Ana"), None);
        assert_eq!(parse_user_ref("12345"), None); // too short for an id
        assert_eq!(parse_user_ref(""), None);
    }

    #[test]
    fn tz_subcommands() {
        assert_eq!(
            parse_tz("set <@123456789012345678> Europe/Madrid"),
            Cmd::Set(UserRef::Id(ID), "Europe/Madrid".into())
        );
        assert_eq!(
            parse_tz("SET @Ana UTC+5:30"),
            Cmd::Set(UserRef::Name("Ana".into()), "UTC+5:30".into())
        );
        assert_eq!(
            parse_tz("set <@123456789012345678>"),
            Cmd::Usage(Usage::Set)
        );
        assert_eq!(parse_tz("set"), Cmd::Usage(Usage::Set));
        assert_eq!(
            parse_tz("me America/New_York"),
            Cmd::Me("America/New_York".into())
        );
        assert_eq!(parse_tz("me"), Cmd::Usage(Usage::Me));
        assert_eq!(
            parse_tz("del <@123456789012345678>"),
            Cmd::Del(UserRef::Id(ID))
        );
        assert_eq!(
            parse_tz("remove @Ana"),
            Cmd::Del(UserRef::Name("Ana".into()))
        );
        assert_eq!(parse_tz("del"), Cmd::Usage(Usage::Del));
        assert_eq!(parse_tz("list"), Cmd::List { insert: false });
        assert_eq!(parse_tz("list insert"), Cmd::List { insert: true });
        assert_eq!(parse_tz(""), Cmd::Usage(Usage::Tz));
        assert_eq!(parse_tz("nonsense"), Cmd::Usage(Usage::Tz));
    }

    #[test]
    fn time_command() {
        assert_eq!(parse_time(""), Cmd::Time(None));
        assert_eq!(parse_time("me"), Cmd::Time(None));
        assert_eq!(
            parse_time("<@123456789012345678>"),
            Cmd::Time(Some(UserRef::Id(ID)))
        );
        assert_eq!(
            parse_time("@Ana"),
            Cmd::Time(Some(UserRef::Name("Ana".into())))
        );
        assert!(matches!(parse_time("hello"), Cmd::Usage(_)));
    }
}
