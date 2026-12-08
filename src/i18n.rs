//! English / Spanish user-facing text, chosen by `LoadInfo.locale`.
//!
//! Anything but `"es"` (including the empty string of older hosts) is English.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Lang {
    #[default]
    En,
    Es,
}

impl Lang {
    pub fn from_locale(locale: &str) -> Self {
        if locale
            .trim()
            .get(..2)
            .is_some_and(|p| p.eq_ignore_ascii_case("es"))
        {
            Lang::Es
        } else {
            Lang::En
        }
    }

    /// `en` or `es` depending on the language.
    pub fn pick<'a>(self, en: &'a str, es: &'a str) -> &'a str {
        match self {
            Lang::En => en,
            Lang::Es => es,
        }
    }

    pub fn usage_tz(self) -> &'static str {
        self.pick(
            "Usage: /tz set @user <zone> | me <zone> | del @user | list. Zone: Europe/Madrid or UTC+5:30",
            "Uso: /tz set @usuario <zona> | me <zona> | del @usuario | list. Zona: Europe/Madrid o UTC+5:30",
        )
    }

    pub fn usage_set(self) -> &'static str {
        self.pick(
            "Usage: /tz set @user <zone>, e.g. /tz set @Ana Europe/Madrid",
            "Uso: /tz set @usuario <zona>, p. ej. /tz set @Ana Europe/Madrid",
        )
    }

    pub fn usage_del(self) -> &'static str {
        self.pick("Usage: /tz del @user", "Uso: /tz del @usuario")
    }

    pub fn usage_me(self) -> &'static str {
        self.pick(
            "Usage: /tz me <zone>, e.g. /tz me America/New_York",
            "Uso: /tz me <zona>, p. ej. /tz me America/New_York",
        )
    }

    pub fn usage_time(self) -> &'static str {
        self.pick("Usage: /time @user", "Uso: /time @usuario")
    }

    /// Placeholder for a person whose name is unknown.
    pub fn unknown_user(self, id: u64) -> String {
        match self {
            Lang::En => format!("user {id}"),
            Lang::Es => format!("usuario {id}"),
        }
    }

    pub fn unknown_zone(self, zone: &str) -> String {
        match self {
            Lang::En => {
                format!("Unknown zone \"{zone}\". Try Europe/Madrid, America/New_York or UTC+5:30")
            }
            Lang::Es => format!(
                "Zona desconocida \"{zone}\". Prueba Europe/Madrid, America/New_York o UTC+5:30"
            ),
        }
    }

    pub fn limit_reached(self, max: usize) -> String {
        match self {
            Lang::En => {
                format!("Limit reached: at most {max} people can be stored. Use /tz del first")
            }
            Lang::Es => format!(
                "Límite alcanzado: se guardan como máximo {max} personas. Usa antes /tz del"
            ),
        }
    }

    pub fn zone_set(self, name: &str, zone: &str, offset: &str, now: &str, saved: bool) -> String {
        match (self, saved) {
            (Lang::En, true) => format!("{name}: {zone} ({offset}), now {now}"),
            (Lang::En, false) => format!("{name}: {zone} ({offset}), now {now}. Could not save"),
            (Lang::Es, true) => format!("{name}: {zone} ({offset}), ahora {now}"),
            (Lang::Es, false) => {
                format!("{name}: {zone} ({offset}), ahora {now}. No se pudo guardar")
            }
        }
    }

    pub fn unknown_name(self) -> &'static str {
        self.pick(
            "I don't know that name yet. Mention the user with the @ picker, or use their id",
            "Aún no conozco ese nombre. Menciona al usuario con el selector @, o usa su id",
        )
    }

    pub fn unknown_me(self) -> &'static str {
        self.pick(
            "I don't know your user id yet. Open a channel where you have sent a message, then retry",
            "Aún no conozco tu id de usuario. Abre un canal donde hayas escrito y reintenta",
        )
    }

    pub fn removed(self, saved: bool) -> &'static str {
        match saved {
            true => self.pick("Timezone removed", "Zona horaria eliminada"),
            false => self.pick(
                "Removed, but could not save",
                "Eliminada, pero no se pudo guardar",
            ),
        }
    }

    pub fn none_stored(self) -> &'static str {
        self.pick(
            "No timezone stored for that user",
            "No hay zona horaria guardada para ese usuario",
        )
    }

    pub fn none_stored_hint(self) -> &'static str {
        self.pick(
            "No timezone stored for that user. Use /tz set @user <zone>",
            "No hay zona horaria guardada para ese usuario. Usa /tz set @usuario <zona>",
        )
    }

    pub fn insert_failed(self) -> &'static str {
        self.pick(
            "Could not insert into the message box",
            "No se pudo insertar en el cuadro de mensaje",
        )
    }

    // view.rs

    pub fn their(self) -> &'static str {
        self.pick("Their", "Esa persona")
    }

    pub fn them(self) -> &'static str {
        self.pick("them", "esa persona")
    }

    pub fn badge_tooltip(
        self,
        who: &str,
        current: bool,
        zone: &str,
        offset: &str,
        dst: bool,
    ) -> String {
        let dst = if dst { ", DST" } else { "" };
        match (self, current) {
            (Lang::En, true) => format!("{who}: time now. {zone} ({offset}{dst})"),
            (Lang::En, false) => format!("{who}: time when sent. {zone} ({offset}{dst})"),
            (Lang::Es, true) => format!("{who}: hora actual. {zone} ({offset}{dst})"),
            (Lang::Es, false) => format!("{who}: hora al enviar. {zone} ({offset}{dst})"),
        }
    }

    pub fn its_time(self, time: &str, who: &str) -> String {
        match self {
            Lang::En => format!("It's {time} for {who}"),
            Lang::Es => format!("Son las {time} para {who}"),
        }
    }

    pub fn more(self, n: usize) -> String {
        match self {
            Lang::En => format!(" (+{n} more)"),
            Lang::Es => format!(" (+{n} más)"),
        }
    }

    pub fn empty_list(self) -> &'static str {
        self.pick(
            "No timezones saved. Use /tz set @user <zone>",
            "No hay zonas guardadas. Usa /tz set @usuario <zona>",
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locale_defaults_to_english() {
        assert_eq!(Lang::from_locale("es"), Lang::Es);
        assert_eq!(Lang::from_locale("es-ES"), Lang::Es);
        assert_eq!(Lang::from_locale("en"), Lang::En);
        assert_eq!(Lang::from_locale(""), Lang::En);
        assert_eq!(Lang::from_locale("fr"), Lang::En);
    }
}
