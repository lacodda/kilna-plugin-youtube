//! The release kilna hands the plugin, read as what goes to YouTube.

use std::path::{Path, PathBuf};

use jiff::Timestamp;
use jiff::tz::TimeZone;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::protocol::{flag_setting, text_setting};
use crate::text;

/// The key kilna keeps what this plugin returns under, on the release:
/// the plugin's executable's name.
pub const OWN_KEY: &str = "kilna-plugin-youtube";

/// A moment this close or past goes public at once: YouTube refuses to book
/// a video for a moment already gone.
pub const BOOKING_MARGIN_SECONDS: i64 = 15 * 60;

/// What this plugin keeps on the release, under its own key: what it put
/// out, and what YouTube does not say back when asked.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kept {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub video: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel: Option<String>,
    /// The moment it was booked to go public, as sent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub publish_at: Option<String>,
    /// When this plugin sent it; none for a video it found on the channel.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uploaded: Option<String>,
    /// Found on the channel under the release's title, and linked, not sent.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub found: bool,
    /// Declared altered or synthetic: YouTube takes it and never says it
    /// back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub synthetic: Option<bool>,
    /// Declared as carrying paid promotion: likewise write-only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paid_promotion: Option<bool>,
    /// The cover file it wears.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cover: Option<CoverMark>,
    /// A cover is waiting for YouTube to finish the short.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cover_waits: bool,
    /// The playlists it was added to, by name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub playlists: Vec<String>,
    /// The release's pinned comment, as the channel's comment under the
    /// video says it (v0.5.0).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pin: Option<PinMark>,
}

/// The channel's comment that is a release's pinned one, and what it says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PinMark {
    pub id: String,
    pub text: String,
}

impl Kept {
    pub fn of(release: &Value) -> Self {
        release["meta"][OWN_KEY]
            .as_object()
            .and_then(|own| serde_json::from_value(Value::Object(own.clone())).ok())
            .unwrap_or_default()
    }

    pub fn to_map(&self) -> Map<String, Value> {
        match serde_json::to_value(self) {
            Ok(Value::Object(map)) => map,
            _ => Map::new(),
        }
    }
}

/// A cover file as it stood when it was put on: another file, or the same
/// file changed, is put on again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoverMark {
    pub file: String,
    pub size: u64,
    pub modified: i64,
}

impl CoverMark {
    pub fn of(path: &Path) -> Option<Self> {
        let meta = std::fs::metadata(path).ok()?;
        let modified = meta
            .modified()
            .ok()
            .and_then(|at| Timestamp::try_from(at).ok())
            .map_or(0, |at| at.as_second());
        Some(Self {
            file: path.file_name()?.to_string_lossy().into_owned(),
            size: meta.len(),
            modified,
        })
    }
}

/// A playlist a release goes in.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Place {
    /// kilna's id of it, since kilna v0.253.
    pub playlist: Option<String>,
    pub name: String,
    /// YouTube's id of it, read off its page when kilna keeps it.
    pub page: Option<String>,
    /// The text under it there, for one that is made.
    pub description: String,
    /// The release goes before the rest, not after them: the playlist reads
    /// the newest first.
    pub first: bool,
}

impl Place {
    /// The playlists a release goes in: kilna's own, each with its page, or -
    /// from a kilna before v0.253 - the names in the release's field.
    fn every(subject: &Value, settings: &Map<String, Value>) -> Vec<Self> {
        if let Some(handed) = subject["playlists"].as_array() {
            return handed
                .iter()
                .filter_map(|one| {
                    Some(Self {
                        playlist: one["id"].as_str().map(str::to_owned),
                        name: one["title"].as_str()?.trim().to_owned(),
                        page: one["url"].as_str().and_then(text::playlist_of_link),
                        description: one["description"].as_str().unwrap_or_default().to_owned(),
                        first: one["first"].as_bool().unwrap_or(false),
                    })
                })
                .collect();
        }
        let key = text_setting(settings, "playlists_field", "playlists");
        text::list_of(field(subject, &key).as_ref())
            .into_iter()
            .map(|name| Self {
                name,
                ..Self::default()
            })
            .collect()
    }
}

/// One release, as it goes to YouTube.
#[derive(Debug, Clone)]
pub struct Step {
    pub release: String,
    pub title: String,
    pub description: String,
    pub tags: Vec<String>,
    pub playlists: Vec<Place>,
    pub file: Option<PathBuf>,
    pub cover: Option<PathBuf>,
    pub short: bool,
    /// When it goes public.
    pub moment: Option<Timestamp>,
    /// Whose calendar its day is on.
    pub zone: TimeZone,
    pub category: String,
    pub synthetic: bool,
    pub kept: Kept,
}

/// What a field of the release holds: its own field first, as the profile
/// fills it, then its meta.
fn field(subject: &Value, key: &str) -> Option<Value> {
    let own = subject["fields"].as_array().and_then(|fields| {
        fields
            .iter()
            .find(|one| one["key"].as_str() == Some(key))
            .and_then(|one| one["value"].as_str())
            .filter(|value| !value.trim().is_empty())
            .map(|value| Value::String(value.to_owned()))
    });
    own.or_else(|| {
        subject["release"]["meta"]
            .get(key)
            .filter(|value| !value.is_null())
            .cloned()
    })
}

pub fn text_field(subject: &Value, key: &str) -> String {
    match field(subject, key) {
        Some(Value::String(text)) => text.trim().to_owned(),
        Some(Value::Null) | None => String::new(),
        Some(other) => other.to_string(),
    }
}

fn path_of(value: &Value) -> Option<PathBuf> {
    value
        .as_str()
        .filter(|path| !path.trim().is_empty())
        .map(PathBuf::from)
}

/// The zone a release's day is on: its own, else this machine's.
pub fn zone_of(subject: &Value) -> TimeZone {
    subject["time_zone"]
        .as_str()
        .and_then(|name| TimeZone::get(name).ok())
        .unwrap_or_else(TimeZone::system)
}

/// When a release goes public: the instant kilna worked out, else its day
/// at its time - noon when it names none - on its zone's clock, summer time
/// counted as the zone counts it on that day.
pub fn moment_of(subject: &Value, zone: &TimeZone) -> Option<Timestamp> {
    if let Some(at) = subject["at"]
        .as_str()
        .and_then(|at| at.parse::<Timestamp>().ok())
    {
        return Some(at);
    }
    let date = subject["date"].as_str()?;
    let time = subject["time"].as_str().unwrap_or("12:00");
    let civil: jiff::civil::DateTime = format!("{date}T{time}").parse().ok()?;
    civil
        .to_zoned(zone.clone())
        .ok()
        .map(|zoned| zoned.timestamp())
}

impl Step {
    pub fn read(subject: &Value, settings: &Map<String, Value>) -> Option<Self> {
        let release = &subject["release"];
        let id = release["id"].as_str()?.to_owned();
        let title = text_field(subject, &text_setting(settings, "title_field", "title"));
        let description = text_field(
            subject,
            &text_setting(settings, "description_field", "description"),
        );
        let tags =
            text::list_of(field(subject, &text_setting(settings, "tags_field", "tags")).as_ref());
        let door_links: Vec<String> = subject["door_links"]
            .as_array()
            .map(|links| {
                links
                    .iter()
                    .filter_map(|link| link.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();
        let zone = zone_of(subject);
        Some(Self {
            release: id,
            tags: text::tags_of(&tags, &description),
            title,
            description,
            playlists: Place::every(subject, settings),
            file: path_of(&subject["file"]),
            cover: path_of(&subject["cover"]).filter(|path| path.is_file()),
            short: text::is_short(&door_links),
            moment: moment_of(subject, &zone),
            zone,
            category: text_setting(settings, "category", "10"),
            synthetic: flag_setting(settings, "synthetic", true),
            kept: Kept::of(release),
        })
    }

    /// Its moment, when it is far enough ahead to be booked; a release with
    /// no day, or with its moment gone, goes public now.
    pub fn booked(&self, now: Timestamp) -> Option<Timestamp> {
        self.moment
            .filter(|moment| moment.as_second() > now.as_second() + BOOKING_MARGIN_SECONDS)
    }

    /// What `videos.insert` is sent.
    pub fn body(&self, now: Timestamp) -> Value {
        let mut status = serde_json::json!({
            "privacyStatus": "public",
            "selfDeclaredMadeForKids": false,
            "containsSyntheticMedia": self.synthetic,
        });
        if let Some(at) = self.booked(now) {
            status["privacyStatus"] = "private".into();
            status["publishAt"] = at.to_string().into();
        }
        serde_json::json!({
            "snippet": {
                "title": self.title,
                "description": self.description,
                "tags": self.tags,
                "categoryId": self.category,
            },
            "status": status,
            "paidProductPlacementDetails": { "hasPaidProductPlacement": false },
        })
    }

    /// The day an instant falls on, on the release's calendar.
    pub fn day_of(&self, at: Timestamp) -> String {
        at.to_zoned(self.zone.clone()).date().to_string()
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn subject() -> Value {
        json!({
            "release": {
                "id": "rel-1",
                "meta": {
                    "tags": "dawn, night",
                    "playlists": ["🖤 Deep Work", "Evening Walks"],
                    OWN_KEY: { "video": "abcdefghijk", "playlists": ["Evening Walks"] }
                }
            },
            "fields": [
                { "key": "title", "value": "Dawn Chorus (audio)" },
                { "key": "description", "value": "Morning. #dawn" },
                { "key": "tags", "value": "" }
            ],
            "door_links": ["youtube.com/shorts/"],
            "date": "2026-12-22",
            "time": "10:00",
            "time_zone": "America/Asuncion",
            "at": "2026-12-22T13:00:00Z",
            "file": "C:/no/such/video.mp4",
            "cover": null
        })
    }

    #[test]
    fn a_step_reads_its_fields_first_and_its_meta_after() {
        let step = Step::read(&subject(), &Map::new()).unwrap();
        assert_eq!(step.release, "rel-1");
        assert_eq!(step.title, "Dawn Chorus (audio)");
        assert_eq!(step.tags, ["dawn", "night"]);
        let names: Vec<&str> = step.playlists.iter().map(|one| one.name.as_str()).collect();
        assert_eq!(names, ["🖤 Deep Work", "Evening Walks"]);
        assert!(step.short);
        assert_eq!(step.kept.video.as_deref(), Some("abcdefghijk"));
        assert_eq!(step.kept.playlists, ["Evening Walks"]);
        assert_eq!(step.moment.unwrap().to_string(), "2026-12-22T13:00:00Z");
    }

    /// A name with a comma in it was two playlists in the field's text; kilna
    /// since v0.253 hands each over whole, with its page.
    #[test]
    fn the_playlists_kilna_hands_over_go_before_the_names_in_the_field() {
        let mut subject = subject();
        subject["playlists"] = json!([
            { "id": "pl-1", "title": "Rain, Wind & Snow", "first": true,
              "url": "https://youtube.com/playlist?list=PLrain&si=x", "description": "Wet." },
            { "id": "pl-2", "title": "Deep Work", "url": null, "description": null },
        ]);
        let step = Step::read(&subject, &Map::new()).unwrap();
        assert_eq!(
            step.playlists,
            [
                Place {
                    playlist: Some("pl-1".into()),
                    name: "Rain, Wind & Snow".into(),
                    page: Some("PLrain".into()),
                    description: "Wet.".into(),
                    first: true,
                },
                Place {
                    playlist: Some("pl-2".into()),
                    name: "Deep Work".into(),
                    ..Place::default()
                },
            ]
        );
    }

    #[test]
    fn a_settings_field_names_where_the_words_are() {
        let mut settings = Map::new();
        settings.insert("title_field".into(), json!("description"));
        let step = Step::read(&subject(), &settings).unwrap();
        assert_eq!(step.title, "Morning. #dawn");
    }

    #[test]
    fn without_kilna_s_instant_the_day_is_read_on_its_zone_with_summer_time() {
        let zone = TimeZone::get("America/New_York").unwrap();
        let winter = json!({ "date": "2027-01-15", "time": "10:00" });
        let summer = json!({ "date": "2027-07-15", "time": "10:00" });
        assert_eq!(
            moment_of(&winter, &zone).unwrap().to_string(),
            "2027-01-15T15:00:00Z"
        );
        assert_eq!(
            moment_of(&summer, &zone).unwrap().to_string(),
            "2027-07-15T14:00:00Z"
        );
        // 02:30 on the night the clocks jump does not exist: it is read as
        // the zone reads it, an hour on.
        let gap = json!({ "date": "2027-03-14", "time": "02:30" });
        assert_eq!(
            moment_of(&gap, &zone).unwrap().to_string(),
            "2027-03-14T07:30:00Z"
        );
        let noon = json!({ "date": "2027-01-15" });
        assert_eq!(
            moment_of(&noon, &zone).unwrap().to_string(),
            "2027-01-15T17:00:00Z"
        );
        assert_eq!(moment_of(&json!({}), &zone), None);
    }

    #[test]
    fn a_moment_ahead_is_booked_and_one_gone_goes_public_now() {
        let step = Step::read(&subject(), &Map::new()).unwrap();
        let before: Timestamp = "2026-12-20T00:00:00Z".parse().unwrap();
        let body = step.body(before);
        assert_eq!(body["status"]["privacyStatus"], "private");
        assert_eq!(body["status"]["publishAt"], "2026-12-22T13:00:00Z");
        assert_eq!(body["status"]["containsSyntheticMedia"], true);
        assert_eq!(
            body["paidProductPlacementDetails"]["hasPaidProductPlacement"],
            false
        );
        assert_eq!(body["snippet"]["categoryId"], "10");

        let late: Timestamp = "2026-12-22T12:50:00Z".parse().unwrap();
        let body = step.body(late);
        assert_eq!(body["status"]["privacyStatus"], "public");
        assert!(body["status"].get("publishAt").is_none());
    }

    #[test]
    fn a_day_is_on_the_release_s_calendar() {
        let step = Step::read(&subject(), &Map::new()).unwrap();
        let late_evening: Timestamp = "2026-12-23T02:00:00Z".parse().unwrap();
        assert_eq!(step.day_of(late_evening), "2026-12-22");
    }

    #[test]
    fn what_is_kept_round_trips_through_the_release_meta() {
        let kept = Kept {
            video: Some("abcdefghijk".into()),
            synthetic: Some(true),
            paid_promotion: Some(false),
            playlists: vec!["Evening Walks".into()],
            ..Kept::default()
        };
        let release = json!({ "meta": { OWN_KEY: Value::Object(kept.to_map()) } });
        assert_eq!(Kept::of(&release), kept);
        assert!(!kept.to_map().contains_key("cover_waits"));
    }
}
