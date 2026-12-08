# Changelog

## 1.1.0

Requires Ferrocord 0.23.0 or newer (the catalog sets `min_app_version`).

- `/tz me` and `/time` work immediately: the plugin uses the user id Ferrocord
  provides (`LoadInfo.self_user_id` / `self_user`) instead of waiting for one of
  your own messages to appear. The old way remains as a fallback.
- `/tz set <@id>` and `/tz list` resolve names with `lookup_users` instead of
  showing "user <id>" for people the plugin has not seen yet. Entries stored
  nameless (or with the old placeholder) are named on `/tz list`.
- Edited messages get their badge back (`message_update`, uses `author_id`).
- English and Spanish text, chosen by the app language.
- Manifest: `events` now includes `message_update`. No new permissions.

## 1.0.0

First release.

- `/tz set @user <zone>`, `/tz me <zone>`, `/tz del @user`, `/tz list`, `/time @user`.
- A clock badge under messages from people with a stored zone (their time when
  the message was sent, or their time right now), with the zone and UTC offset
  in the tooltip.
- Settings: 24h / 12h clock, "show the current time instead of the sent time".
- Built-in table of ~75 common zones with their current DST rules (EU, US/Canada,
  Australia, New Zealand, Chile, Israel, Egypt) plus fixed `UTC+h[:mm]` offsets.
- No network access; zones are stored locally (up to 500 people).
