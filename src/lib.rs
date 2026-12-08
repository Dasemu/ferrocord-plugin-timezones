//! Timezones: remembers where people are and shows their local time.
//!
//! Pure logic lives in [`tz`], [`cmd`], [`store`], [`view`] and [`i18n`] (all
//! tested on the host); this file is the glue to the Ferrocord plugin ABI.
//!
//! Badges are recomputed on every message (never stored with
//! `decorate_persistent`): they depend on the current zones and the clock
//! settings, so a persisted badge would go stale as soon as either changes.

pub mod cmd;
pub mod i18n;
pub mod store;
pub mod tz;
pub mod view;

use std::collections::VecDeque;

use cmd::{Cmd, UserRef};
use ferrocord_plugin_sdk::prelude::*;
use i18n::Lang;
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
/// Name lookups in flight at once (the oldest is forgotten past this).
const PENDING_MAX: usize = 4;
/// Discord snowflake epoch, to recover a send time from a message id.
const DISCORD_EPOCH_MS: u64 = 1_420_070_400_000;

struct Recent {
    id: u64,
    author: u64,
    ts: u64,
}

/// What to do when a `lookup_users` answer arrives.
enum Pending {
    Set { user: u64, zone: String },
    List { insert: bool },
}

#[derive(Default)]
pub struct Timezones {
    zones: Zones,
    me: Option<u64>,
    recent: VecDeque<Recent>,
    names: VecDeque<(u64, String)>,
    pending: VecDeque<(u64, Pending)>,
    style: Style,
}

/// When a message was sent, from its snowflake id.
fn snowflake_ms(id: u64) -> u64 {
    (id >> 22) + DISCORD_EPOCH_MS
}

impl Timezones {
    fn lang(&self) -> Lang {
        self.style.lang
    }

    fn toast(&self, text: &str) {
        let _ = host::toast(&view::truncate(text, TOAST_MAX));
    }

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

    fn set_me(&mut self, id: u64) {
        if self.me != Some(id) {
            self.me = Some(id);
            let _ = host::kv_set(KEY_ME, id.to_string().as_bytes());
        }
    }

    /// The logged-in user: asked from the host (works before any message
    /// was seen); falls back to the id learned from our own messages.
    fn my_id(&mut self) -> Option<u64> {
        if let Some(u) = host::self_user() {
            self.set_me(u.id);
            self.remember_name(u.id, &u.name);
        }
        self.me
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

    /// A real name for `user` (seen in a message, or stored with the zone).
    fn real_name(&self, user: u64) -> Option<&str> {
        self.known_name(user).or_else(|| {
            self.zones
                .get(user)
                .filter(|e| e.has_name())
                .map(|e| e.name.as_str())
        })
    }

    /// Records a seen message and decorates it when its author has a zone.
    /// Returns true when stored data changed (names, own id).
    fn observe(&mut self, m: &MessageInfo, now: u64) -> bool {
        self.track(
            m.id,
            m.author_id,
            Some(&m.author_name),
            m.timestamp_ms,
            m.mine,
            now,
        )
    }

    fn track(
        &mut self,
        id: u64,
        author: u64,
        name: Option<&str>,
        ts: u64,
        mine: bool,
        now: u64,
    ) -> bool {
        let mut dirty = false;
        if let Some(name) = name {
            self.remember_name(author, name);
            if self.zones.rename(author, name) {
                dirty = true;
            }
        }
        if mine {
            self.set_me(author);
        }
        if let Some(i) = self.recent.iter().position(|r| r.id == id) {
            self.recent.remove(i);
        }
        self.recent.push_back(Recent { id, author, ts });
        while self.recent.len() > RECENT {
            self.recent.pop_front();
        }
        self.decorate(id, author, ts, now);
        dirty
    }

    /// An edited message loses its decorations in the app: draw them again.
    fn on_update(&mut self, id: u64, author: Option<u64>, name: Option<&str>, mine: bool) -> bool {
        let known = self.recent.iter().find(|r| r.id == id);
        let Some(author) = author.or(known.map(|r| r.author)) else {
            return false;
        };
        let ts = known.map_or_else(|| snowflake_ms(id), |r| r.ts);
        let now = if self.style.show_current {
            host::now_ms()
        } else {
            0
        };
        self.track(id, author, name, ts, mine, now)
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
        self.real_name(user)
            .map(str::to_owned)
            .unwrap_or_else(|| self.lang().unknown_user(user))
    }

    /// Asks the app for names it already knows; the answer comes to
    /// [`Plugin::users`]. False when the lookup could not be started.
    fn request_names(&mut self, ids: &[u64], guild_id: Option<u64>, then: Pending) -> bool {
        let Ok(request) = host::lookup_users(ids, guild_id) else {
            return false;
        };
        self.pending.push_back((request, then));
        while self.pending.len() > PENDING_MAX {
            self.pending.pop_front();
        }
        true
    }

    fn set_zone(&mut self, user: u64, zone_text: &str) {
        let lang = self.lang();
        let Some(zone) = tz::parse_zone(zone_text) else {
            self.toast(&lang.unknown_zone(&view::truncate(zone_text, 40)));
            return;
        };
        let name = self.label_for(user);
        // An unknown person is stored nameless (shown "?") until a message
        // or lookup gives the real name.
        let stored = if self.real_name(user).is_some() {
            name.as_str()
        } else {
            ""
        };
        if self.zones.set(user, zone, stored).is_err() {
            self.toast(&lang.limit_reached(store::MAX_ENTRIES));
            return;
        }
        let l = zone.at(host::now_ms());
        let saved = self.save_zones();
        self.redecorate(Some(user), false);
        let msg = lang.zone_set(
            &name,
            &zone.name(),
            &tz::offset_label(l.offset_min),
            &tz::format_time(l.minute_of_day, self.style.h12),
            saved,
        );
        self.toast(&msg);
    }

    /// `/tz list`, after names are as resolved as they will get.
    fn show_list(&mut self, insert: bool) {
        let lang = self.lang();
        let now = host::now_ms();
        if insert {
            let text = view::summary(self.zones.iter(), now, self.style.h12, 1800, lang);
            if host::composer_insert(&text).is_err() {
                self.toast(lang.insert_failed());
            }
        } else {
            let text = view::summary(self.zones.iter(), now, self.style.h12, TOAST_MAX, lang);
            self.toast(&text);
        }
    }

    fn list(&mut self, insert: bool, guild_id: Option<u64>) {
        // Names seen in messages first; only the rest is asked of the app.
        let mut renamed = false;
        let mut unnamed = Vec::new();
        for (user, name) in self
            .zones
            .iter()
            .filter(|e| !e.has_name())
            .map(|e| (e.user, self.known_name(e.user).map(str::to_owned)))
            .collect::<Vec<_>>()
        {
            match name {
                Some(n) => renamed |= self.zones.rename(user, &n),
                None => unnamed.push(user),
            }
        }
        if renamed {
            self.save_zones();
        }
        unnamed.truncate(100);
        if !unnamed.is_empty() && self.request_names(&unnamed, guild_id, Pending::List { insert }) {
            return;
        }
        self.show_list(insert);
    }

    fn run(&mut self, cmd: Cmd, input: &CommandInput) {
        let lang = self.lang();
        match cmd {
            Cmd::Usage(u) => self.toast(u.text(lang)),
            Cmd::Set(who, zone) => match self.resolve(&who) {
                Some(user) => {
                    if self.real_name(user).is_none()
                        && self.request_names(
                            &[user],
                            input.guild_id,
                            Pending::Set {
                                user,
                                zone: zone.clone(),
                            },
                        )
                    {
                        return;
                    }
                    self.set_zone(user, &zone);
                }
                None => self.toast(lang.unknown_name()),
            },
            Cmd::Me(zone) => match self.my_id() {
                Some(me) => self.set_zone(me, &zone),
                None => self.toast(lang.unknown_me()),
            },
            Cmd::Del(who) => match self.resolve(&who) {
                Some(user) if self.zones.remove(user) => {
                    let saved = self.save_zones();
                    self.redecorate(Some(user), true);
                    self.toast(lang.removed(saved));
                }
                _ => self.toast(lang.none_stored()),
            },
            Cmd::List { insert } => self.list(insert, input.guild_id),
            Cmd::Time(who) => {
                let user = match &who {
                    Some(r) => self.resolve(r),
                    None => self.my_id(),
                };
                match user.and_then(|u| self.zones.get(u)) {
                    Some(e) => {
                        let text = view::its_time(e, host::now_ms(), self.style.h12, lang);
                        if host::composer_insert(&text).is_err() {
                            self.toast(lang.insert_failed());
                        }
                    }
                    None => self.toast(lang.none_stored_hint()),
                }
            }
        }
    }
}

impl Plugin for Timezones {
    fn load(&mut self, info: LoadInfo) {
        self.style.lang = Lang::from_locale(&info.locale);
        for (k, v) in &info.settings {
            self.apply_setting(k, v);
        }
        if let Ok(Some(b)) = host::kv_get(KEY_ZONES) {
            self.zones = Zones::decode(&String::from_utf8_lossy(&b));
        }
        if let Ok(Some(b)) = host::kv_get(KEY_ME) {
            self.me = String::from_utf8_lossy(&b).trim().parse().ok();
        }
        // The host's answer beats the id remembered from an earlier run
        // (another account may be logged in now).
        if let Some(id) = info.self_user_id {
            self.set_me(id);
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
            Event::MessageUpdate {
                id,
                author_id,
                author_name,
                mine,
                ..
            } => self.on_update(id, author_id, author_name.as_deref(), mine),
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

    fn users(&mut self, result: UsersResult) {
        let Some(i) = self
            .pending
            .iter()
            .position(|(id, _)| *id == result.request_id)
        else {
            return;
        };
        let Some((_, then)) = self.pending.remove(i) else {
            return;
        };
        let mut renamed = false;
        for u in &result.users {
            self.remember_name(u.id, &u.name);
            renamed |= self.zones.rename(u.id, &u.name);
        }
        match then {
            Pending::Set { user, zone } => {
                // set_zone saves, redecorates this person and toasts.
                self.set_zone(user, &zone);
            }
            Pending::List { insert } => {
                if renamed {
                    self.save_zones();
                    self.redecorate(None, false);
                }
                self.show_list(insert);
            }
        }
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
    use ferrocord_plugin_sdk::abi::{
        self, DecorateReq, SelfUser, TextReq, UserInfo, UserLookupReq, op,
    };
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

    fn self_user_reply(id: u64, name: &str) {
        testing::reply(Ok(abi::encode(&SelfUser {
            id,
            name: name.into(),
        })
        .unwrap()));
    }

    fn lookups(calls: &[(i32, Vec<u8>)]) -> Vec<UserLookupReq> {
        calls
            .iter()
            .filter(|(o, _)| *o == op::LOOKUP_USERS)
            .map(|(_, b)| abi::decode(b).unwrap())
            .collect()
    }

    fn user(id: u64, name: &str) -> UserInfo {
        UserInfo {
            id,
            name: name.into(),
            ..Default::default()
        }
    }

    #[test]
    fn me_falls_back_to_the_id_learned_from_a_message() {
        let mut p = Timezones::default();
        testing::take_calls();
        cmd(&mut p, "tz", "me Asia/Tokyo");
        assert!(toasts(&testing::take_calls())[0].contains("user id"));
        p.on_event(Event::MessageCreate {
            message: msg(1, ME, "Me", true),
        });
        assert_eq!(p.me, Some(ME));
        testing::take_calls();
        // self_user answers nothing (empty reply): the learned id is used.
        testing::reply(Ok(Vec::new()));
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
    fn me_works_at_once_with_the_id_from_load() {
        let mut p = Timezones::default();
        testing::take_calls();
        p.load(LoadInfo {
            self_user_id: Some(ME),
            ..Default::default()
        });
        assert_eq!(p.me, Some(ME));
        assert!(
            testing::take_calls().iter().any(|(o, _)| *o == op::KV_SET),
            "remembered for later"
        );
        // self_user is asked too and agrees.
        self_user_reply(ME, "Me");
        now(T);
        cmd(&mut p, "tz", "me Asia/Tokyo");
        let calls = testing::take_calls();
        assert!(p.zones.get(ME).is_some());
        assert_eq!(p.zones.get(ME).unwrap().name, "Me");
        assert!(toasts(&calls)[0].contains("Me") && toasts(&calls)[0].contains("Asia/Tokyo"));
    }

    #[test]
    fn me_asks_the_host_before_any_message() {
        let mut p = Timezones::default();
        testing::take_calls();
        self_user_reply(ME, "Me");
        now(T);
        cmd(&mut p, "tz", "me UTC+1");
        assert_eq!(p.me, Some(ME));
        assert_eq!(p.zones.get(ME).unwrap().name, "Me");
        // /time without an argument works from the same source.
        testing::take_calls();
        self_user_reply(ME, "Me");
        now(T);
        cmd(&mut p, "time", "");
        assert!(
            testing::take_calls()
                .iter()
                .any(|(o, _)| *o == op::COMPOSER_INSERT)
        );
    }

    #[test]
    fn load_id_replaces_a_stale_remembered_one() {
        testing::take_calls();
        testing::reply(Ok(Vec::new()));
        testing::reply(Ok(abi::encode(
            &ferrocord_plugin_sdk::serde_bytes::ByteBuf::from(b"5".to_vec()),
        )
        .unwrap()));
        let mut p = Timezones::default();
        p.load(LoadInfo {
            self_user_id: Some(ME),
            ..Default::default()
        });
        assert_eq!(p.me, Some(ME));
    }

    #[test]
    fn set_asks_the_app_for_an_unseen_name() {
        let mut p = Timezones::default();
        testing::take_calls();
        testing::reply(Ok(abi::encode(&7u64).unwrap()));
        p.command(CommandInput {
            name: "tz".into(),
            args: format!("set <@{ANA}> Europe/Madrid"),
            channel_id: 1,
            guild_id: Some(42),
        });
        let calls = testing::take_calls();
        let l = lookups(&calls);
        assert_eq!(l.len(), 1);
        assert_eq!(
            (l[0].user_ids.clone(), l[0].guild_id),
            (vec![ANA], Some(42))
        );
        assert!(
            toasts(&calls).is_empty() && p.zones.is_empty(),
            "waits for the answer"
        );

        now(T);
        p.users(UsersResult {
            request_id: 7,
            guild_id: Some(42),
            users: vec![user(ANA, "Ana")],
        });
        let calls = testing::take_calls();
        assert!(
            toasts(&calls)[0].starts_with("Ana: Europe/Madrid"),
            "{:?}",
            toasts(&calls)
        );
        assert_eq!(p.zones.get(ANA).unwrap().name, "Ana");
        assert!(p.pending.is_empty());

        // An answer nobody asked for is ignored.
        p.users(UsersResult {
            request_id: 99,
            ..Default::default()
        });
        assert!(testing::take_calls().is_empty());
    }

    #[test]
    fn set_without_an_answer_name_uses_the_placeholder() {
        let mut p = Timezones::default();
        testing::take_calls();
        testing::reply(Ok(abi::encode(&8u64).unwrap()));
        cmd(&mut p, "tz", &format!("set <@{ANA}> UTC+2"));
        testing::take_calls();
        now(T);
        p.users(UsersResult {
            request_id: 8,
            ..Default::default()
        });
        let t = toasts(&testing::take_calls());
        assert!(t[0].starts_with(&format!("user {ANA}:")), "{t:?}");
        // Stored nameless, so a later lookup / message can name it.
        assert!(!p.zones.get(ANA).unwrap().has_name());
    }

    #[test]
    fn set_goes_ahead_when_the_lookup_cannot_start() {
        let mut p = Timezones::default();
        testing::take_calls();
        testing::reply(Err(-1));
        now(T);
        cmd(&mut p, "tz", &format!("set <@{ANA}> UTC+2"));
        assert!(p.zones.get(ANA).is_some());
        assert!(p.pending.is_empty());
    }

    #[test]
    fn list_names_people_through_a_lookup() {
        let mut p = Timezones::default();
        p.zones
            .set(ANA, tz::parse_zone("Europe/Madrid").unwrap(), "")
            .unwrap();
        // Old 1.0.0 placeholder names count as unnamed too.
        p.zones
            .set(5, tz::parse_zone("Asia/Tokyo").unwrap(), "user 5")
            .unwrap();
        p.zones
            .set(6, tz::parse_zone("UTC").unwrap(), "Bea")
            .unwrap();
        testing::take_calls();
        testing::reply(Ok(abi::encode(&3u64).unwrap()));
        cmd(&mut p, "tz", "list");
        let calls = testing::take_calls();
        let l = lookups(&calls);
        assert_eq!(l[0].user_ids, vec![ANA, 5]);
        assert!(toasts(&calls).is_empty());

        testing::reply(Ok(Vec::new())); // kv_set of the renamed entries
        now(T);
        p.users(UsersResult {
            request_id: 3,
            guild_id: None,
            users: vec![user(ANA, "Ana"), user(5, "Kei")],
        });
        let t = toasts(&testing::take_calls());
        assert_eq!(t, ["Ana 03:12, Bea 01:12, Kei 10:12"]);
    }

    #[test]
    fn list_uses_names_seen_in_messages_without_asking() {
        let mut p = Timezones::default();
        p.zones
            .set(ANA, tz::parse_zone("UTC").unwrap(), "")
            .unwrap();
        p.remember_name(ANA, "Ana");
        testing::take_calls();
        testing::reply(Ok(Vec::new())); // kv_set of the renamed entry
        now(T);
        cmd(&mut p, "tz", "list");
        let calls = testing::take_calls();
        assert!(lookups(&calls).is_empty());
        assert_eq!(toasts(&calls), ["Ana 01:12"]);
    }

    #[test]
    fn edited_messages_get_their_badge_back() {
        let mut p = Timezones::default();
        p.zones
            .set(ANA, tz::parse_zone("Europe/Madrid").unwrap(), "Ana")
            .unwrap();
        testing::take_calls();
        let edit = |id, author| Event::MessageUpdate {
            id,
            channel_id: 1,
            content: Some("edited".into()),
            old_content: None,
            author_id: author,
            author_name: Some("Ana".into()),
            guild_id: None,
            mine: false,
        };
        // Not seen before: the author comes with the event, the send time
        // from the snowflake (2025-07-01 01:12 UTC).
        let id = (T - DISCORD_EPOCH_MS) << 22;
        p.on_event(edit(id, Some(ANA)));
        let d = decorations(&testing::take_calls());
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].message_id, id);
        assert_eq!(d[0].decorations[0].text, "\u{1F552} 03:12");

        // Without an author the cached message still resolves it.
        p.on_event(Event::MessageCreate {
            message: msg(9, ANA, "Ana", false),
        });
        testing::take_calls();
        p.on_event(edit(9, None));
        assert_eq!(decorations(&testing::take_calls())[0].message_id, 9);

        // Nothing known, nothing drawn; other people get no badge.
        p.on_event(edit(10, None));
        p.on_event(edit(11, Some(5)));
        assert!(decorations(&testing::take_calls()).is_empty());
    }

    #[test]
    fn spanish_locale_translates_text() {
        let mut p = Timezones::default();
        testing::take_calls();
        p.load(LoadInfo {
            locale: "es".into(),
            ..Default::default()
        });
        testing::take_calls();
        cmd(&mut p, "tz", "nonsense");
        assert!(toasts(&testing::take_calls())[0].starts_with("Uso:"));
        cmd(&mut p, "tz", &format!("set <@{ANA}> Narnia"));
        // lookup fails (empty reply) and the zone is rejected in Spanish.
        let t = toasts(&testing::take_calls());
        assert!(t[0].starts_with("Zona desconocida"), "{t:?}");
        now(T);
        testing::take_calls();
        p.zones
            .set(ANA, tz::parse_zone("UTC").unwrap(), "Ana")
            .unwrap();
        now(T);
        cmd(&mut p, "time", &format!("<@{ANA}>"));
        let ins: Vec<_> = testing::take_calls()
            .into_iter()
            .filter(|(o, _)| *o == op::COMPOSER_INSERT)
            .collect();
        assert_eq!(
            abi::decode::<TextReq>(&ins[0].1).unwrap().text,
            "Son las 01:12 para Ana"
        );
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
