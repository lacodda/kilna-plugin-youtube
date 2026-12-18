use serde_json::{Value, json};

use super::*;
use crate::api::script::{Script, answer};
use crate::auth::Client;
use crate::protocol::Invocation;
use crate::publish::run;

fn asuncion() -> TimeZone {
    TimeZone::get("America/Asuncion").unwrap()
}

fn release(id: &str, title: &str, day: &str) -> Mine {
    Mine {
        id: id.to_owned(),
        title: title.to_owned(),
        url: None,
        video: None,
        day: Some(day.to_owned()),
        zone: asuncion(),
        short: false,
    }
}

fn public(id: &str, title: &str, at: &str) -> Video {
    Video {
        id: id.to_owned(),
        title: title.to_owned(),
        privacy: Some("public".to_owned()),
        published: Some(at.to_owned()),
        ..Video::default()
    }
}

fn booked(id: &str, title: &str, at: &str) -> Video {
    Video {
        id: id.to_owned(),
        title: title.to_owned(),
        privacy: Some("private".to_owned()),
        publish_at: Some(at.to_owned()),
        ..Video::default()
    }
}

const CHANNEL: &str = "Example Channel";

#[test]
fn a_title_is_matched_without_the_channel_s_name_or_any_mark() {
    assert_eq!(
        link_key("Example Channel - Dawn Chorus (Live)", CHANNEL),
        link_key("dawn chorus: live", CHANNEL)
    );
    assert_eq!(link_key("Example Channel", CHANNEL), "example channel");
    assert_eq!(link_key("Вечер — у моря!", CHANNEL), "вечер у моря");
}

#[test]
fn a_release_is_found_by_its_title_and_said_out_on_the_day_it_went() {
    let mine = [release("r1", "Dawn Chorus (Live)", "2026-12-03")];
    // 21:00 in UTC is 18:00 in Asuncion: the same day.
    let videos = [public(
        "v1",
        "Example Channel - Dawn Chorus Live",
        "2026-12-03T21:00:00Z",
    )];
    let (found, left) = matched(&mine, &videos, CHANNEL, Words::En);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].release, "r1");
    assert_eq!(found[0].url, "https://www.youtube.com/watch?v=v1");
    assert_eq!(found[0].out_on.as_deref(), Some("2026-12-03"));
    assert_eq!(found[0].note, None);
    assert!(left.is_empty());
}

#[test]
fn a_booked_video_is_linked_with_no_day_out() {
    let mut short = release("r1", "Dusk", "2026-12-20");
    short.short = true;
    let videos = [booked("v1", "Dusk", "2026-12-20T21:00:00Z")];
    let (found, _) = matched(&[short], &videos, CHANNEL, Words::En);
    assert_eq!(found[0].out_on, None);
    assert_eq!(found[0].url, "https://youtube.com/shorts/v1");
}

#[test]
fn a_video_out_on_another_day_is_linked_and_the_day_said() {
    let mine = [release("r1", "Dusk", "2026-12-03")];
    let videos = [public("v1", "Dusk", "2026-12-05T21:00:00Z")];
    let (found, _) = matched(&mine, &videos, CHANNEL, Words::En);
    assert_eq!(found[0].out_on.as_deref(), Some("2026-12-05"));
    assert_eq!(found[0].note.as_deref(), Some("on YouTube on 2026-12-05"));
}

#[test]
fn two_of_one_title_are_told_apart_by_their_day_and_by_nothing_else() {
    let mine = [
        release("r1", "Rain", "2026-12-03"),
        release("r2", "Rain", "2026-12-10"),
        release("r3", "Rain", "2026-12-17"),
    ];
    let videos = [
        public("v1", "Rain", "2026-12-03T21:00:00Z"),
        public("v2", "Rain", "2026-12-10T21:00:00Z"),
    ];
    let (found, left) = matched(&mine, &videos, CHANNEL, Words::En);
    let pairs: Vec<(&str, &str)> = found
        .iter()
        .map(|one| (one.release.as_str(), one.url.as_str()))
        .collect();
    assert_eq!(
        pairs,
        [
            ("r1", "https://www.youtube.com/watch?v=v1"),
            ("r2", "https://www.youtube.com/watch?v=v2")
        ]
    );
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].release.as_deref(), Some("r3"));
    assert!(
        left[0].why.contains("2 videos of this title"),
        "{}",
        left[0].why
    );
}

#[test]
fn a_draft_is_left_until_it_is_booked() {
    let mine = [release("r1", "Dawn", "2026-12-20")];
    let draft = Video {
        id: "v1".to_owned(),
        title: "Dawn".to_owned(),
        privacy: Some("private".to_owned()),
        ..Video::default()
    };
    let (found, left) = matched(&mine, &[draft], CHANNEL, Words::En);
    assert!(found.is_empty());
    assert_eq!(left.len(), 1);
    assert!(left[0].why.contains("link it once it is booked"));
    assert_eq!(
        left[0].url.as_deref(),
        Some("https://www.youtube.com/watch?v=v1")
    );
}

#[test]
fn what_is_linked_is_not_looked_at_again_and_a_stray_is_said() {
    let mut linked = release("r1", "Dawn", "2026-12-03");
    linked.url = Some("https://youtu.be/v1".to_owned());
    linked.video = Some("v1".to_owned());
    let videos = [
        public("v1", "Dawn", "2026-12-03T21:00:00Z"),
        public("v2", "Old Song", "2025-01-03T21:00:00Z"),
    ];
    let (found, left) = matched(&[linked], &videos, CHANNEL, Words::En);
    assert!(found.is_empty());
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].title, "Old Song");
    assert!(left[0].why.contains("no release of this space"));
}

/// A space signed in, as the publish bench keeps one.
fn bench() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("client_secret.json"),
        json!({"installed": {"client_id": Client::example().id, "client_secret": "s"}}).to_string(),
    )
    .unwrap();
    Token::example().save(&dir.path().join("space")).unwrap();
    dir
}

fn call(dir: &tempfile::TempDir, subject: Value) -> Invocation {
    let path = |name: &str| dir.path().join(name).to_string_lossy().into_owned();
    serde_json::from_value(json!({
        "command": "links",
        "target": "publish",
        "subject": subject,
        "settings": { "client": path("client_secret.json") },
        "folders": { "machine": path("machine"), "space": path("space") },
        "language": "en"
    }))
    .unwrap()
}

fn run_with(call: &Invocation, script: &mut Script) -> Outcome {
    let mut world = World {
        transport: script,
        pause: &|_| {},
        open: &|_| Ok(()),
        tell: &|_, _| {},
        pages: &|_, _, _| Err("no yt-dlp here".to_owned()),
        comment_pages: &|_, _, _| Err("no yt-dlp here".to_owned()),
        now: "2026-12-17T12:00:00Z".parse().unwrap(),
        quota_day: "2026-12-17".to_owned(),
    };
    run(call, &mut world)
}

fn releases() -> Value {
    json!({ "releases": [
        { "release": { "id": "r1", "meta": {} }, "fields": [{ "key": "title", "value": "Dawn" }],
          "door_links": ["youtube.com/watch?v="], "date": "2026-12-03", "time_zone": "America/Asuncion" },
        { "release": { "id": "r2", "url": "https://youtu.be/v2", "meta": {} },
          "fields": [{ "key": "title", "value": "Dusk" }],
          "door_links": ["youtube.com/watch?v="], "date": "2026-12-04", "time_zone": "America/Asuncion" }
    ]})
}

#[test]
fn links_reads_the_channel_once_for_what_it_costs_and_writes_nothing() {
    let dir = bench();
    let mut script = Script::default();
    script
        .on(
            "GET",
            "/channels",
            answer(
                200,
                json!({"items": [{
                    "id": "UCchannel",
                    "snippet": { "title": CHANNEL, "customUrl": "@example" },
                    "contentDetails": { "relatedPlaylists": { "uploads": "UUchannel" } },
                    "statistics": { "videoCount": "2" }
                }]}),
            ),
        )
        .on(
            "GET",
            "/playlistItems",
            answer(
                200,
                json!({"items": [
                    { "snippet": { "title": "Example Channel - Dawn" },
                      "contentDetails": { "videoId": "v1", "videoPublishedAt": "2026-12-03T21:00:00Z" } },
                    { "snippet": { "title": "Dusk" },
                      "contentDetails": { "videoId": "v2", "videoPublishedAt": "2026-12-04T21:00:00Z" } }
                ]}),
            ),
        )
        .on(
            "GET",
            "/videos",
            answer(
                200,
                json!({"items": [
                    { "id": "v1", "status": { "privacyStatus": "public" } },
                    { "id": "v2", "status": { "privacyStatus": "public" } }
                ]}),
            ),
        );
    let outcome = run_with(&call(&dir, releases()), &mut script);
    assert_eq!(outcome.error, None);
    assert_eq!(outcome.links.len(), 1);
    assert_eq!(outcome.links[0].release, "r1");
    assert_eq!(outcome.links[0].out_on.as_deref(), Some("2026-12-03"));
    assert!(outcome.left.is_empty());
    let message = outcome.message.unwrap();
    assert!(message.contains("holds 2 videos; 1 of them"), "{message}");
    assert_eq!(
        outcome.quota.unwrap().used,
        3.0,
        "the channel and one page of two"
    );
    assert!(
        script.sent.iter().all(|one| one.method == "GET"),
        "nothing written"
    );
}

#[test]
fn links_for_a_space_not_signed_in_stops_as_signed_out() {
    let dir = bench();
    std::fs::remove_file(dir.path().join("space").join("token.json")).unwrap();
    let mut script = Script::default();
    let outcome = run_with(&call(&dir, releases()), &mut script);
    assert_eq!(outcome.stop, Some("signed_out"));
    assert!(script.sent.is_empty());
}

#[test]
fn links_the_day_cannot_pay_for_stops_as_quota_after_one_unit() {
    let dir = bench();
    let mut ledger = Ledger::open_on(&dir.path().join("machine"), 10_000, "2026-12-17");
    ledger.spend(9_999);
    let mut script = Script::default();
    script.on(
        "GET",
        "/channels",
        answer(
            200,
            json!({"items": [{ "id": "UCchannel", "snippet": { "title": CHANNEL },
                "contentDetails": { "relatedPlaylists": { "uploads": "UUchannel" } },
                "statistics": { "videoCount": "120" } }]}),
        ),
    );
    let outcome = run_with(&call(&dir, releases()), &mut script);
    assert_eq!(outcome.stop, Some("quota"));
    assert_eq!(script.sent.len(), 1);
}
