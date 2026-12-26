//! The day's quota of the Cloud project, counted over every space.
//!
//! YouTube gives a project two allowances a day - 100 uploads, and 10 000
//! units for everything else, unless they were raised - and every channel
//! signed in through the project spends from them. The day turns at midnight
//! Pacific time. The plugin keeps what it spent in the machine's folder kilna
//! hands it, so a space that uploads sees what another spent, and refuses a
//! call the day can no longer pay for before it is made: a refusal costs
//! nothing, an upload cut off costs its place among the day's.
//!
//! An upload took 1 600 of the units once; YouTube counts it apart since 2026
//! (<https://developers.google.com/youtube/v3/determine_quota_cost>).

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
}

/// The uploads a project may open a day unless Google raised them.
pub const UPLOADS_A_DAY: u32 = 100;

/// Which of the day's two allowances a call spends from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Count {
    /// Everything but an upload, in units.
    Units,
    /// `videos.insert`, one by one.
    Uploads,
}

/// The zone the quota's day turns in.
const QUOTA_ZONE: &str = "America/Los_Angeles";

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Kept {
    /// The Pacific day, `YYYY-MM-DD`.
    day: String,
    used: u32,
    #[serde(default)]
    uploads: u32,
}

/// The ledger, as one run reads and writes it.
#[derive(Debug)]
pub struct Ledger {
    path: PathBuf,
    limit: u32,
    uploads_limit: u32,
    kept: Kept,
    /// The units this run spent.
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
                uploads: 0,
            });
        Self {
            path,
            limit,
            uploads_limit: UPLOADS_A_DAY,
            kept,
            spent: 0,
        }
    }

    /// The same ledger, of a project allowed `uploads` a day.
    pub fn allowing(mut self, uploads: u32) -> Self {
        self.uploads_limit = uploads;
        self
    }

    #[cfg(test)]
    pub fn used(&self) -> u32 {
        self.kept.used
    }

    pub fn left(&self) -> u32 {
        self.limit.saturating_sub(self.kept.used)
    }

    /// The uploads the day still has.
    pub fn uploads_left(&self) -> u32 {
        self.uploads_limit.saturating_sub(self.kept.uploads)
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

    /// Count one upload as opened, and keep it at once.
    pub fn spend_upload(&mut self) {
        self.kept.uploads += 1;
        self.keep();
    }

    /// YouTube said an allowance is spent: count it so, so that no space asks
    /// again before the day turns. The other one still pays.
    pub fn exhausted(&mut self, count: Count) {
        match count {
            Count::Units => self.kept.used = self.kept.used.max(self.limit),
            Count::Uploads => self.kept.uploads = self.kept.uploads.max(self.uploads_limit),
        }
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
        one.spend_upload();
        one.spend(cost::WRITE);

        let two = Ledger::open_on(dir.path(), 10_000, "2026-12-17");
        assert_eq!(two.used(), 50, "an upload takes none of the units");
        assert_eq!(two.left(), 9950);
        assert_eq!(two.uploads_left(), 99);
        assert_eq!(two.spent, 0);
    }

    #[test]
    fn the_two_allowances_run_out_apart() {
        let dir = tempfile::tempdir().unwrap();
        let mut ledger = Ledger::open_on(dir.path(), 10_000, "2026-12-17").allowing(2);
        ledger.spend_upload();
        ledger.spend_upload();
        assert_eq!(ledger.uploads_left(), 0);
        assert!(ledger.affords(cost::WRITE));

        let mut other = Ledger::open_on(dir.path(), 10_000, "2026-12-18").allowing(2);
        other.exhausted(Count::Units);
        assert_eq!((other.left(), other.uploads_left()), (0, 2));
    }

    #[test]
    fn a_day_kept_before_uploads_were_counted_is_read() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("quota.json"),
            r#"{"day":"2026-12-17","used":1650}"#,
        )
        .unwrap();
        let ledger = Ledger::open_on(dir.path(), 10_000, "2026-12-17");
        assert_eq!((ledger.left(), ledger.uploads_left()), (8350, 100));
    }

    #[test]
    fn a_new_day_starts_from_nothing() {
        let dir = tempfile::tempdir().unwrap();
        Ledger::open_on(dir.path(), 10_000, "2026-12-17").spend(9_000);
        assert_eq!(Ledger::open_on(dir.path(), 10_000, "2026-12-18").used(), 0);
    }

    #[test]
    fn a_day_youtube_says_is_spent_refuses_the_next_call() {
        let dir = tempfile::tempdir().unwrap();
        let mut ledger = Ledger::open_on(dir.path(), 10_000, "2026-12-17");
        ledger.exhausted(Count::Units);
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
