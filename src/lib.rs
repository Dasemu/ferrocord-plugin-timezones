//! Timezones: remembers where people are and shows their local time.
//!
//! Pure logic lives in [`tz`], [`cmd`], [`store`] and [`view`] (all tested
//! on the host); this file is the glue to the Ferrocord plugin ABI.

pub mod cmd;
pub mod store;
pub mod tz;
pub mod view;

use std::collections::VecDeque;

use cmd::{Cmd, UserRef};
use ferrocord_plugin_sdk::prelude::*;
use store::{Zones, clean_name};
use view::Style;

const KEY_ZONES: &str = "zones";
const KEY_ME: &str = "me";
/// Recent messages kept so decorations can be refreshed after a change.
/// With the `now_ms` call this stays under the 256 host calls per hook.
const RECENT: usize = 200;
/// Author names remembered for `@name` lookups and default labels.
const NAMES: usize = 200;
const TOAST_MAX: usize = 200;

struct Recent {
    id: u64,
    author: u64,
    ts: u64,
}

#[derive(Default)]
pub struct Timezones {
    zones: Zones,
    me: Option<u64>,
    recent: VecDeque<Recent>,
    names: VecDeque<(u64, String)>,
    style: Style,
}

fn toast(text: &str) {
    let _ = host::toast(&view::truncate(text, TOAST_MAX));
}

impl Timezones {
    fn apply_setting(&mut self, key: &str, value: &SettingValue) {
        match (key, value) {
            ("show_current", SettingValue::Bool(b)) => self.style.show_current = *b,
            ("clock", SettingValue::Str(s)) => self.style.h12 = s == "12h",
            _ => {}
        }
    }

    fn save_zones(&self) -> bool {
        host::kv_set(KEY_ZONES, self.zones.encode().as_bytes()).is_ok()
    }

    fn remember_name(&mut self, user: u64, name: &str) {
        let name = clean_name(name);
        if name.is_empty() {
            return;
        }
        if let Some(pos) = self.names.iter().position(|(u, _)| *u == user) {
            self.names.remove(pos);
        }
        self.names.push_back((user, name));
        while self.names.len() > NAMES {
            self.names.pop_front();
        }
    }

    fn known_name(&self, user: u64) -> Option<&str> {
        self.names
            .iter()
            .find(|(u, _)| *u == user)
            .map(|(_, n)| n.as_str())
    }

    /// Records a seen message and decorates it when its author has a zone.
    /// Returns true when stored data changed (names, own id).
    fn observe(&mut self, m: &MessageInfo, now: u64) -> bool {
        let mut dirty = false;
        self.remember_name(m.author_id, &m.author_name);
        if self.zones.rename(m.author_id, &m.author_name) {
            dirty = true;
        }
        if m.mine && self.me != Some(m.author_id) {
            self.me = Some(m.author_id);
            let _ = host::kv_set(KEY_ME, m.author_id.to_string().as_bytes());
        }
        if let Some(i) = self.recent.iter().position(|r| r.id == m.id) {
            self.recent.remove(i);
        }
        self.recent.push_back(Recent {
            id: m.id,
            author: m.author_id,
            ts: m.timestamp_ms,
        });
        while self.recent.len() > RECENT {
            self.recent.pop_front();
        }
        self.decorate(m.id, m.author_id, m.timestamp_ms, now);
        dirty
    }

    fn decorate(&self, id: u64, author: u64, ts: u64, now: u64) {
        let Some(entry) = self.zones.get(author) else {
            return;
        };
        let (text, tooltip) = view::badge(entry, ts, now, self.style);
        let _ = host::decorate(
            id,
            vec![Decoration {
                kind: DecorationKind::Badge,
                text,
                tooltip: Some(tooltip),
            }],
        );
    }

    /// Re-applies decorations of cached messages (all, or one author's).
    /// `cleared` removes this plugin's badges of that author instead.
    fn redecorate(&self, only: Option<u64>, cleared: bool) {
        let now = if self.style.show_current {
            host::now_ms()
        } else {
            0
        };
        for r in self
            .recent
            .iter()
            .filter(|r| only.is_none_or(|u| u == r.author))
        {
            if cleared {
                let _ = host::decorate(r.id, Vec::new());
            } else {
                self.decorate(r.id, r.author, r.ts, now);
            }
        }
    }

    fn resolve(&self, r: &UserRef) -> Option<u64> {
        match r {
            UserRef::Id(id) => Some(*id),
            UserRef::Name(n) => self.zones.find_by_name(n).or_else(|| {
                self.names
                    .iter()
                    .rev()
                    .find(|(_, x)| x.eq_ignore_ascii_case(n))
                    .map(|(u, _)| *u)
            }),
        }
    }

    fn label_for(&self, user: u64) -> String {
        self.known_name(user)
            .map(str::to_owned)
            .or_else(|| {
                self.zones
                    .get(user)
                    .map(|e| e.name.clone())
                    .filter(|n| !n.is_empty())
            })
            .unwrap_or_else(|| format!("user {user}"))
    }

    fn set_zone(&mut self, user: u64, zone_text: &str) {
        let Some(zone) = tz::parse_zone(zone_text) else {
            toast(&format!(
                "Unknown zone \"{}\". Try Europe/Madrid, America/New_York or UTC+5:30",
                view::truncate(zone_text, 40)
            ));
            return;
        };
        let name = self.label_for(user);
        if self.zones.set(user, zone, &name).is_err() {
            toast(&format!(
                "Limit reached: at most {} people can be stored. Use /tz del first",
                store::MAX_ENTRIES
            ));
            return;
        }
        let l = zone.at(host::now_ms());
        let saved = self.save_zones();
        self.redecorate(Some(user), false);
        let msg = format!(
            "{name}: {} ({}), now {}{}",
            zone.name(),
            tz::offset_label(l.offset_min),
            tz::format_time(l.minute_of_day, self.style.h12),
            if saved { "" } else { ". Could not save" },
        );
        toast(&msg);
    }

    fn run(&mut self, cmd: Cmd, input: &CommandInput) {
        let _ = input;
        match cmd {
            Cmd::Usage(text) => toast(text),
            Cmd::Set(who, zone) => match self.resolve(&who) {
                Some(user) => self.set_zone(user, &zone),
                None => toast(
                    "I don't know that name yet. Mention the user with the @ picker, or use their id",
                ),
            },
            Cmd::Me(zone) => match self.me {
                Some(me) => self.set_zone(me, &zone),
                None => toast(
                    "I don't know your user id yet. Open a channel where you have sent a message, then retry",
                ),
            },
            Cmd::Del(who) => match self.resolve(&who) {
                Some(user) if self.zones.remove(user) => {
                    let saved = self.save_zones();
                    self.redecorate(Some(user), true);
                    toast(&if saved {
                        "Timezone removed".to_owned()
                    } else {
                        "Removed, but could not save".to_owned()
                    });
                }
                _ => toast("No timezone stored for that user"),
            },
            Cmd::List { insert } => {
                let now = host::now_ms();
                if insert {
                    let text = view::summary(self.zones.iter(), now, self.style.h12, 1800);
                    if host::composer_insert(&text).is_err() {
                        toast("Could not insert into the message box");
                    }
                } else {
                    toast(&view::summary(
                        self.zones.iter(),
                        now,
                        self.style.h12,
                        TOAST_MAX,
                    ));
                }
            }
            Cmd::Time(who) => {
                let user = match &who {
                    Some(r) => self.resolve(r),
                    None => self.me,
                };
                match user.and_then(|u| self.zones.get(u)) {
                    Some(e) => {
                        let text = view::its_time(e, host::now_ms(), self.style.h12);
                        if host::composer_insert(&text).is_err() {
                            toast("Could not insert into the message box");
                        }
                    }
                    None => toast("No timezone stored for that user. Use /tz set @user <zone>"),
                }
            }
        }
    }
}

impl Plugin for Timezones {
    fn load(&mut self, info: LoadInfo) {
        for (k, v) in &info.settings {
            self.apply_setting(k, v);
        }
        if let Ok(Some(b)) = host::kv_get(KEY_ZONES) {
            self.zones = Zones::decode(&String::from_utf8_lossy(&b));
        }
        if let Ok(Some(b)) = host::kv_get(KEY_ME) {
            self.me = String::from_utf8_lossy(&b).trim().parse().ok();
        }
    }

    fn on_event(&mut self, event: Event) {
        let now = if self.style.show_current {
            host::now_ms()
        } else {
            0
        };
        let dirty = match event {
            Event::MessageCreate { message } => self.observe(&message, now),
            Event::History { messages, .. } => {
                let mut dirty = false;
                for m in &messages {
                    dirty |= self.observe(m, now);
                }
                dirty
            }
            _ => false,
        };
        if dirty {
            self.save_zones();
        }
    }

    fn command(&mut self, input: CommandInput) {
        let cmd = match input.name.as_str() {
            "tz" => cmd::parse_tz(&input.args),
            "time" => cmd::parse_time(&input.args),
            _ => return,
        };
        self.run(cmd, &input);
    }

    fn setting_changed(&mut self, key: String, value: SettingValue) {
        self.apply_setting(&key, &value);
        self.redecorate(None, false);
    }
}

register_plugin!(Timezones);

#[cfg(test)]
mod tests {
    use super::*;
    use ferrocord_plugin_sdk::abi::{self, DecorateReq, TextReq, op};
    use host::testing;

    const ANA: u64 = 111_111_111_111_111_111;
    const ME: u64 = 222_222_222_222_222_222;
    // 2025-07-01 01:12 UTC
    const T: u64 = 1_751_332_320_000;

    fn now(ms: u64) {
        testing::reply(Ok(abi::encode(&ms).unwrap()));
    }

    fn msg(id: u64, author: u64, name: &str, mine: bool) -> MessageInfo {
        MessageInfo {
            id,
            author_id: author,
            author_name: name.into(),
            timestamp_ms: T,
            mine,
            ..Default::default()
        }
    }

    fn cmd(p: &mut Timezones, name: &str, args: &str) {
        p.command(CommandInput {
            name: name.into(),
            args: args.into(),
            channel_id: 1,
            guild_id: None,
        });
    }

    fn decorations(calls: &[(i32, Vec<u8>)]) -> Vec<DecorateReq> {
        calls
            .iter()
            .filter(|(o, _)| *o == op::DECORATE)
            .map(|(_, b)| abi::decode(b).unwrap())
            .collect()
    }

    fn toasts(calls: &[(i32, Vec<u8>)]) -> Vec<String> {
        calls
            .iter()
            .filter(|(o, _)| *o == op::TOAST)
            .map(|(_, b)| abi::decode::<TextReq>(b).unwrap().text)
            .collect()
    }

    #[test]
    fn set_then_messages_get_a_badge() {
        let mut p = Timezones::default();
        testing::take_calls();
        p.on_event(Event::MessageCreate {
            message: msg(1, ANA, "Ana", false),
        });
        assert!(
            decorations(&testing::take_calls()).is_empty(),
            "no zone, no badge"
        );

        now(T);
        cmd(&mut p, "tz", &format!("set <@{ANA}> Europe/Madrid"));
        let calls = testing::take_calls();
        // The earlier message is refreshed, and the toast reports the result.
        let d = decorations(&calls);
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].message_id, 1);
        assert_eq!(d[0].decorations[0].text, "\u{1F552} 03:12");
        let t = toasts(&calls);
        assert_eq!(t.len(), 1, "one toast per hook");
        assert!(
            t[0].contains("Ana") && t[0].contains("Europe/Madrid") && t[0].contains("03:12"),
            "{t:?}"
        );
        assert!(calls.iter().any(|(o, _)| *o == op::KV_SET), "persisted");

        p.on_event(Event::MessageCreate {
            message: msg(2, ANA, "Ana", false),
        });
        let d = decorations(&testing::take_calls());
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].message_id, 2);
        assert!(
            d[0].decorations[0]
                .tooltip
                .as_deref()
                .unwrap()
                .contains("UTC+02:00")
        );
    }

    #[test]
    fn settings_switch_format_and_clock_source() {
        let mut p = Timezones::default();
        p.zones
            .set(ANA, tz::parse_zone("Europe/Madrid").unwrap(), "Ana")
            .unwrap();
        testing::take_calls();
        p.on_event(Event::History {
            channel_id: 1,
            messages: vec![msg(1, ANA, "Ana", false), msg(2, 5, "X", false)],
        });
        assert_eq!(
            decorations(&testing::take_calls()).len(),
            1,
            "only zoned authors"
        );

        p.setting_changed("clock".into(), SettingValue::Str("12h".into()));
        assert_eq!(
            decorations(&testing::take_calls())[0].decorations[0].text,
            "\u{1F552} 3:12 AM"
        );

        now(T + 5 * 3_600_000);
        p.setting_changed("show_current".into(), SettingValue::Bool(true));
        assert_eq!(
            decorations(&testing::take_calls())[0].decorations[0].text,
            "\u{1F552} 8:12 AM"
        );
    }

    #[test]
    fn del_clears_badges_and_unknown_zone_is_reported() {
        let mut p = Timezones::default();
        p.zones
            .set(ANA, tz::parse_zone("UTC").unwrap(), "Ana")
            .unwrap();
        p.on_event(Event::MessageCreate {
            message: msg(1, ANA, "Ana", false),
        });
        testing::take_calls();
        cmd(&mut p, "tz", &format!("del <@{ANA}>"));
        let calls = testing::take_calls();
        let d = decorations(&calls);
        assert_eq!(d.len(), 1);
        assert!(d[0].decorations.is_empty());
        assert!(p.zones.is_empty());

        cmd(&mut p, "tz", &format!("set <@{ANA}> Narnia/Cair"));
        let t = toasts(&testing::take_calls());
        assert!(t[0].starts_with("Unknown zone"), "{t:?}");
        assert!(p.zones.is_empty());
    }

    #[test]
    fn me_needs_a_known_id_and_name_lookup_works() {
        let mut p = Timezones::default();
        testing::take_calls();
        cmd(&mut p, "tz", "me Asia/Tokyo");
        assert!(toasts(&testing::take_calls())[0].contains("user id"));
        p.on_event(Event::MessageCreate {
            message: msg(1, ME, "Me", true),
        });
        assert_eq!(p.me, Some(ME));
        testing::take_calls();
        now(T);
        cmd(&mut p, "tz", "me Asia/Tokyo");
        assert!(p.zones.get(ME).is_some());
        testing::take_calls();
        // @name works for people seen in messages.
        p.on_event(Event::MessageCreate {
            message: msg(2, ANA, "Ana", false),
        });
        now(T);
        cmd(&mut p, "tz", "set @ana UTC-3");
        assert_eq!(p.zones.get(ANA).unwrap().zone, tz::Zone::Fixed(-180));
    }

    #[test]
    fn time_inserts_into_the_composer() {
        let mut p = Timezones::default();
        p.zones
            .set(ANA, tz::parse_zone("Europe/Madrid").unwrap(), "Ana")
            .unwrap();
        testing::take_calls();
        now(T);
        cmd(&mut p, "time", &format!("<@{ANA}>"));
        let calls = testing::take_calls();
        let ins: Vec<_> = calls
            .iter()
            .filter(|(o, _)| *o == op::COMPOSER_INSERT)
            .collect();
        assert_eq!(ins.len(), 1);
        assert_eq!(
            abi::decode::<TextReq>(&ins[0].1).unwrap().text,
            "It's 03:12 for Ana"
        );

        cmd(&mut p, "time", "<@999999999999999999>");
        assert!(toasts(&testing::take_calls())[0].contains("No timezone"));
    }

    #[test]
    fn list_toast_and_insert() {
        let mut p = Timezones::default();
        p.zones
            .set(1, tz::parse_zone("Asia/Tokyo").unwrap(), "Amy")
            .unwrap();
        testing::take_calls();
        now(T);
        cmd(&mut p, "tz", "list");
        assert_eq!(toasts(&testing::take_calls()), ["Amy 10:12"]);
        now(T);
        cmd(&mut p, "tz", "list insert");
        let calls = testing::take_calls();
        assert!(calls.iter().any(|(o, _)| *o == op::COMPOSER_INSERT));
        assert!(toasts(&calls).is_empty());
    }

    #[test]
    fn load_restores_storage_and_settings() {
        let mut src = Zones::default();
        src.set(ANA, tz::parse_zone("Asia/Kolkata").unwrap(), "Ana")
            .unwrap();
        testing::take_calls();
        testing::reply(Ok(abi::encode(
            &ferrocord_plugin_sdk::serde_bytes::ByteBuf::from(src.encode().into_bytes()),
        )
        .unwrap()));
        testing::reply(Ok(abi::encode(
            &ferrocord_plugin_sdk::serde_bytes::ByteBuf::from(ME.to_string().into_bytes()),
        )
        .unwrap()));
        let mut p = Timezones::default();
        let mut info = LoadInfo::default();
        info.settings
            .insert("clock".into(), SettingValue::Str("12h".into()));
        info.settings
            .insert("show_current".into(), SettingValue::Bool(true));
        p.load(info);
        assert_eq!(
            p.zones.get(ANA).unwrap().zone,
            tz::parse_zone("Asia/Kolkata").unwrap()
        );
        assert_eq!(p.me, Some(ME));
        assert!(p.style.h12 && p.style.show_current);
    }
}
