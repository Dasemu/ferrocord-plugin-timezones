//! The per-user zone table and its storage format (pure, host-testable).
//!
//! Stored as text in one key-value entry: a `v1` line, then one
//! `user<TAB>zone<TAB>name` line per person. Unknown or corrupt lines are
//! skipped, so a damaged value never breaks loading.

use crate::tz::{Zone, parse_zone};

/// Most people remembered (keeps the value far below the 64 KiB cap).
pub const MAX_ENTRIES: usize = 500;
/// Longest stored display name, in characters.
pub const MAX_NAME: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub user: u64,
    pub zone: Zone,
    pub name: String,
}

impl Entry {
    /// A real display name (not empty, not the old "user <id>" placeholder).
    pub fn has_name(&self) -> bool {
        let n = self.name.as_str();
        if n.is_empty() {
            return false;
        }
        let rest = n
            .strip_prefix("user ")
            .or_else(|| n.strip_prefix("usuario "));
        !rest.is_some_and(|r| !r.is_empty() && r.bytes().all(|b| b.is_ascii_digit()))
    }
}

#[derive(Debug, Default)]
pub struct Zones {
    entries: Vec<Entry>,
}

/// Why [`Zones::set`] refused.
#[derive(Debug, PartialEq, Eq)]
pub struct Full;

/// A display name safe for the storage format and the UI.
pub fn clean_name(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control())
        .take(MAX_NAME)
        .collect::<String>()
        .trim()
        .to_owned()
}

impl Zones {
    pub fn decode(text: &str) -> Self {
        let mut z = Zones::default();
        for line in text.lines().skip(1) {
            let mut f = line.splitn(3, '\t');
            let (Some(u), Some(zone), name) = (f.next(), f.next(), f.next().unwrap_or("")) else {
                continue;
            };
            let (Ok(user), Some(zone)) = (u.parse::<u64>(), parse_zone(zone)) else {
                continue;
            };
            if z.entries.len() < MAX_ENTRIES && z.get(user).is_none() {
                z.entries.push(Entry {
                    user,
                    zone,
                    name: clean_name(name),
                });
            }
        }
        z
    }

    pub fn encode(&self) -> String {
        let mut s = String::from("v1\n");
        for e in &self.entries {
            s.push_str(&format!("{}\t{}\t{}\n", e.user, e.zone.name(), e.name));
        }
        s
    }

    pub fn get(&self, user: u64) -> Option<&Entry> {
        self.entries.iter().find(|e| e.user == user)
    }

    /// Inserts or replaces; refuses a new person past [`MAX_ENTRIES`].
    pub fn set(&mut self, user: u64, zone: Zone, name: &str) -> Result<(), Full> {
        let name = clean_name(name);
        if let Some(e) = self.entries.iter_mut().find(|e| e.user == user) {
            e.zone = zone;
            e.name = name;
            return Ok(());
        }
        if self.entries.len() >= MAX_ENTRIES {
            return Err(Full);
        }
        self.entries.push(Entry { user, zone, name });
        Ok(())
    }

    pub fn remove(&mut self, user: u64) -> bool {
        let n = self.entries.len();
        self.entries.retain(|e| e.user != user);
        self.entries.len() != n
    }

    /// Updates a stored name; true if it changed.
    pub fn rename(&mut self, user: u64, name: &str) -> bool {
        let name = clean_name(name);
        match self.entries.iter_mut().find(|e| e.user == user) {
            Some(e) if e.name != name && !name.is_empty() => {
                e.name = name;
                true
            }
            _ => false,
        }
    }

    pub fn find_by_name(&self, name: &str) -> Option<u64> {
        self.entries
            .iter()
            .find(|e| e.name.eq_ignore_ascii_case(name))
            .map(|e| e.user)
    }

    pub fn iter(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn z(s: &str) -> Zone {
        parse_zone(s).unwrap()
    }

    #[test]
    fn round_trip() {
        let mut t = Zones::default();
        t.set(1, z("Europe/Madrid"), "Ana").unwrap();
        t.set(2, z("UTC+5:30"), "Bob\tTab\nLine").unwrap();
        let back = Zones::decode(&t.encode());
        assert_eq!(back.len(), 2);
        assert_eq!(back.get(1).unwrap().zone, z("Europe/Madrid"));
        assert_eq!(back.get(2).unwrap().zone, Zone::Fixed(330));
        assert_eq!(back.get(2).unwrap().name, "BobTabLine");
    }

    #[test]
    fn corrupt_input_is_skipped() {
        let t = Zones::decode(
            "v1\nnot a line\n5\tMars/Base\tX\n7\tAsia/Tokyo\tOk\n7\tAsia/Seoul\tDup\n\n9\n",
        );
        assert_eq!(t.len(), 1);
        assert_eq!(t.get(7).unwrap().name, "Ok");
        assert!(Zones::decode("").is_empty());
    }

    #[test]
    fn replace_remove_rename_and_cap() {
        let mut t = Zones::default();
        t.set(1, z("Asia/Tokyo"), "A").unwrap();
        t.set(1, z("Asia/Seoul"), "A2").unwrap();
        assert_eq!(t.len(), 1);
        assert_eq!(t.get(1).unwrap().name, "A2");
        assert!(t.rename(1, "New"));
        assert!(!t.rename(1, "New"));
        assert!(!t.rename(1, ""));
        assert_eq!(t.find_by_name("new"), Some(1));
        assert!(t.remove(1));
        assert!(!t.remove(1));
        for i in 0..MAX_ENTRIES as u64 {
            t.set(i + 1, z("UTC"), "x").unwrap();
        }
        assert_eq!(t.set(99_999, z("UTC"), "x"), Err(Full));
        // Replacing an existing one still works when full.
        t.set(1, z("Asia/Tokyo"), "x").unwrap();
        // Worst-case encoding stays far below the 64 KiB value cap.
        let mut big = Zones::default();
        for i in 0..MAX_ENTRIES as u64 {
            big.set(
                u64::MAX - i,
                z("America/Argentina/Buenos_Aires"),
                &"n".repeat(64),
            )
            .unwrap();
        }

        assert!(big.encode().len() < 60_000);
    }

    #[test]
    fn names_are_cleaned() {
        assert_eq!(clean_name("  Ana\u{7} "), "Ana");
        assert_eq!(clean_name(&"é".repeat(100)).chars().count(), MAX_NAME);
    }
}
