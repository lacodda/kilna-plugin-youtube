//! The day's quota of the Cloud project, counted over every space.
//!
//! YouTube gives a project one allowance a day - 10 000 units unless it was
//! raised - and every channel signed in through the project spends from it.
//! The day turns at midnight Pacific time. The plugin keeps what it spent in
//! the machine's folder kilna hands it, so a space that uploads sees what
//! another spent, and refuses a call the day can no longer pay for before
//! it is made: a refusal costs nothing, an upload cut off costs its units.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// What a call costs, as YouTube counts it.
pub mod cost {
    /// A read: `channels.list`, `videos.list`, `playlists.list`,
    /// `playlistItems.list`, `channelSections.list`.
    pub const READ: u32 = 1;
    /// A write: `videos.update`, `thumbnails.set`, and every change of a
    /// playlist or of what is in it.
    pub const WRITE: u32 = 50;
    /// An upload: `videos.insert`.
    pub const UPLOAD: u32 = 1600;
}

/// The zone the quota's day turns in.
const QUOTA_ZONE: &str = "America/Los_Angeles";

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Kept {
    /// The Pacific day, `YYYY-MM-DD`.
    day: String,
    used: u32,
}

/// The ledger, as one run reads and writes it.
#[derive(Debug)]
pub struct Ledger {
    path: PathBuf,
    limit: u32,
    kept: Kept,
    /// What this run spent.
    pub spent: u32,
}

/// The quota's day now.
pub fn quota_day() -> String {
    let zone = jiff::tz::TimeZone::get(QUOTA_ZONE).unwrap_or(jiff::tz::TimeZone::UTC);
    jiff::Timestamp::now().to_zoned(zone).date().to_string()
}

/// When the quota day turns - midnight in California - on this machine's
/// clock, `HH:MM`.
pub fn turns_at(now: jiff::Timestamp) -> String {
    turns_in(now, &jiff::tz::TimeZone::system())
}

fn turns_in(now: jiff::Timestamp, here: &jiff::tz::TimeZone) -> String {
    let pacific = jiff::tz::TimeZone::get(QUOTA_ZONE).unwrap_or(jiff::tz::TimeZone::UTC);
    now.to_zoned(pacific.clone())
        .date()
        .tomorrow()
        .ok()
        .and_then(|day| day.to_zoned(pacific).ok())
        .map(|midnight| {
            midnight
                .timestamp()
                .to_zoned(here.clone())
                .strftime("%H:%M")
                .to_string()
        })
        .unwrap_or_default()
}

impl Ledger {
    /// The ledger as it stands on `day`: what another day spent is gone.
    pub fn open_on(machine: &Path, limit: u32, day: &str) -> Self {
        let path = machine.join("quota.json");
        let kept = std::fs::read_to_string(&path)
            .ok()
            .and_then(|text| serde_json::from_str::<Kept>(&text).ok())
            .filter(|kept| kept.day == day)
            .unwrap_or_else(|| Kept {
                day: day.to_owned(),
                used: 0,
            });
        Self {
            path,
            limit,
            kept,
            spent: 0,
        }
    }

    #[cfg(test)]
    pub fn used(&self) -> u32 {
        self.kept.used
    }

    pub fn left(&self) -> u32 {
        self.limit.saturating_sub(self.kept.used)
    }

    /// Whether the day can still pay for `units`.
    pub fn affords(&self, units: u32) -> bool {
        self.kept.used + units <= self.limit
    }

    /// Count `units` as spent, and keep it at once: a run cut short still
    /// spent them.
    pub fn spend(&mut self, units: u32) {
        self.kept.used += units;
        self.spent += units;
        self.keep();
    }

    /// YouTube said the day is spent: count it so, so that no space asks
    /// again before it turns.
    pub fn exhausted(&mut self) {
        self.kept.used = self.kept.used.max(self.limit);
        self.keep();
    }

    fn keep(&self) {
        if let Some(parent) = self.path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(text) = serde_json::to_string(&self.kept) {
            let landing = self.path.with_extension("json.part");
            if std::fs::write(&landing, text).is_ok() {
                let _ = std::fs::rename(&landing, &self.path);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_one_space_spends_another_sees_the_same_day() {
        let dir = tempfile::tempdir().unwrap();
        let mut one = Ledger::open_on(dir.path(), 10_000, "2026-12-17");
        one.spend(cost::UPLOAD);
        one.spend(cost::WRITE);

        let two = Ledger::open_on(dir.path(), 10_000, "2026-12-17");
        assert_eq!(two.used(), 1650);
        assert_eq!(two.left(), 8350);
        assert!(two.affords(cost::UPLOAD));
        assert_eq!(two.spent, 0);
    }

    #[test]
    fn a_new_day_starts_from_nothing() {
        let dir = tempfile::tempdir().unwrap();
        Ledger::open_on(dir.path(), 10_000, "2026-12-17").spend(9_000);
        assert_eq!(Ledger::open_on(dir.path(), 10_000, "2026-12-18").used(), 0);
    }

    #[test]
    fn a_day_youtube_says_is_spent_refuses_the_next_upload() {
        let dir = tempfile::tempdir().unwrap();
        let mut ledger = Ledger::open_on(dir.path(), 10_000, "2026-12-17");
        ledger.exhausted();
        let again = Ledger::open_on(dir.path(), 10_000, "2026-12-17");
        assert!(!again.affords(cost::READ));
    }

    #[test]
    fn the_day_is_pacific() {
        let day = quota_day();
        assert_eq!(day.len(), 10);
    }

    #[test]
    fn the_day_turns_at_midnight_in_california_on_this_clock() {
        let paraguay = jiff::tz::TimeZone::get("America/Asuncion").unwrap();
        // 18 December, 20:00 in Asuncion is 15:00 in California: the day
        // turns at California's midnight, 05:00 in Asuncion.
        let now: jiff::Timestamp = "2026-12-18T23:00:00Z".parse().unwrap();
        assert_eq!(turns_in(now, &paraguay), "05:00");
        // In July, both on summer time, it is 04:00.
        let now: jiff::Timestamp = "2026-07-18T23:00:00Z".parse().unwrap();
        assert_eq!(turns_in(now, &paraguay), "04:00");
    }
}
