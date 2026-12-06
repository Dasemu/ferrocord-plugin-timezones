# Timezones for Ferrocord

A [Ferrocord](https://github.com/FerroApps/Ferrocord) plugin, inspired by
Vencord's Timezones: remember where your friends live and see their local time
next to their messages. It makes no network requests.

## Features

- A small clock badge (`🕒 03:12`) under messages from people you gave a zone.
  Hover it for the zone and UTC offset (`Europe/Madrid (UTC+02:00, DST)`).
- By default the badge shows the person's time **when the message was sent**;
  a setting switches to their time **right now**.
- 24-hour or 12-hour clock.
- Built-in zone table (about 75 common zones, no OS database needed) with each
  zone's current DST rules, plus fixed UTC offsets.

## Commands

| Command | Does |
|---|---|
| `/tz set @user <zone>` | Remember a person's zone. Pick the user with the `@` autocomplete (or paste their id). |
| `/tz me <zone>` | Set your own zone. |
| `/tz del @user` | Forget a person. |
| `/tz list` | Toast with everyone and their time now. `/tz list insert` puts it in the message box instead. |
| `/time @user` | Puts `It's 03:12 for Ana` in the message box. You send it yourself. `/time` alone uses your own zone. |

`<zone>` is an IANA name (`Europe/Madrid`, `America/New_York`; case-insensitive,
a unique city such as `madrid` or `new york` also works) or a UTC offset
(`UTC+5:30`, `GMT-3`, `+0530`, `-8`).

`@name` also works for people whose messages the plugin has seen since it was
enabled. `/tz me` needs your own user id, which the plugin learns the first time
one of your messages is shown (open a channel where you have written).

Zones covered: Europe (EU rule), US and Canada, Mexico, Colombia, Peru, Brazil,
Argentina, Chile, Venezuela, Uruguay, the Middle East, India, Southeast and East
Asia, Egypt, South and East Africa, Australia, New Zealand, Fiji, Hawaii.
Rules are today's rules applied to every date; zones not listed can use a
fixed offset (which does not follow DST).

## Settings

| Setting | Default | |
|---|---|---|
| Show the current local time | off | Badge shows their time now instead of when the message was sent. |
| Clock | 24h | `24h` or `12h`. |

## Permissions

| Permission | Why |
|---|---|
| `read_messages` | To see message authors and send times (read-only) so badges can be drawn. Message text is never looked at, stored or logged. |
| `decorations` | To draw the badge. |
| `storage` | To keep the zones (user id, display name, zone; at most 500 people) and your own user id in the plugin's private store. |
| `composer` | For `/time` and `/tz list insert`, which insert text into the message box. |

No network hosts, no clipboard, no sending. The plugin never sends a message.

## Install

Download `timezones-<version>.ferroplug` from the
[Releases](../../releases) page (check it against the `.sha256`), then in Ferrocord open
**Settings → Plugins → Install from file**, or use the in-app Browse catalog. Enable the
plugin and review the permissions it asks for.

Build it yourself: `rustup target add wasm32-unknown-unknown && ./build.sh`
(writes `dist/timezones-<version>.ferroplug`).

## Limits

- Badges appear on messages the app shows after the plugin is enabled (new
  messages and loaded history pages). Changing a zone refreshes the last 200
  messages seen.
- Stored data is per Ferrocord install; nothing is synced and nothing leaves your
  machine.
- Historical rule changes are not modelled, and a few zones with irregular DST
  (for example Morocco, Paraguay, Newfoundland) are not in the table: use a fixed
  offset for them.

## Privacy

The stored data is exactly what you typed: a Discord user id, a display name
and a zone, for people you added. Delete one with `/tz del`. Nothing is sent anywhere.

## License

MIT, see [LICENSE](LICENSE).
