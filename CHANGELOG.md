# Changelog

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
