use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::api::script::{Script, answer};
use crate::auth::{Client, Token};
use crate::protocol::{Invocation, Outcome};
use crate::publish::{World, run};
use crate::quota::Ledger;
use crate::youtube::Counts;

const SEEN: &str = "aaaaaaaaaaa";
const GONE: &str = "bbbbbbbbbbb";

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

fn call(dir: &tempfile::TempDir) -> Invocation {
    let path = |name: &str| dir.path().join(name).to_string_lossy().into_owned();
    let release = |id: &str, title: &str, url: &str| {
        json!({ "release": { "id": id, "url": url, "status": "released", "meta": {} },
                "fields": [{ "key": "title", "value": title }],
                "door_links": ["youtube.com/watch?v="], "date": "2026-12-03",
                "time_zone": "America/Asuncion" })
    };
    serde_json::from_value(json!({
        "command": "numbers",
        "target": "publish",
        "subject": { "releases": [
            release("r1", "Dawn", &format!("https://youtu.be/{SEEN}")),
            release("r2", "Dusk", &format!("https://www.youtube.com/watch?v={GONE}")),
            release("r3", "Noon", "https://example.com/noon"),
        ]},
        "settings": { "client": path("client_secret.json") },
        "folders": { "machine": path("machine"), "space": path("space") },
        "language": "en"
    }))
    .unwrap()
}

type Read = Result<BTreeMap<String, Counts>, String>;

fn run_with(call: &Invocation, script: &mut Script, pages: &dyn Fn(&[String]) -> Read) -> Outcome {
    let pages = |_: &str, videos: &[String], each: &dyn Fn(usize)| {
        let read = pages(videos)?;
        each(read.len());
        Ok(read)
    };
    let mut world = World {
        transport: script,
        pause: &|_| {},
        open: &|_| Ok(()),
        tell: &|_, _| {},
        pages: &pages,
        comment_pages: &|_, _, _| Err("no yt-dlp here".to_owned()),
        now: "2026-12-17T12:00:00Z".parse().unwrap(),
        quota_day: "2026-12-17".to_owned(),
    };
    run(call, &mut world)
}

fn no_pages(_: &[String]) -> Read {
    Err("no yt-dlp here".to_owned())
}

fn seen_on_its_page(videos: &[String]) -> Read {
    assert_eq!(videos, [SEEN.to_owned(), GONE.to_owned()]);
    Ok(BTreeMap::from([(
        SEEN.to_owned(),
        Counts {
            views: Some(1600),
            likes: None,
            comments: Some(8),
        },
    )]))
}

fn channel() -> crate::api::Response {
    answer(
        200,
        json!({"items": [{
            "id": "UCchannel",
            "snippet": { "title": "Example Channel", "publishedAt": "2015-03-02T10:00:00Z" },
            "contentDetails": { "relatedPlaylists": { "uploads": "UUchannel" } },
            "statistics": { "videoCount": "2" }
        }]}),
    )
}

fn counts() -> crate::api::Response {
    answer(
        200,
        json!({"items": [
            { "id": SEEN, "statistics": { "viewCount": "1520", "commentCount": "7" },
              "status": { "privacyStatus": "unlisted" } }
        ]}),
    )
}

fn values(outcome: &Outcome, release: &str) -> BTreeMap<String, f64> {
    outcome
        .numbers
        .iter()
        .find(|one| one.release == release)
        .map(|one| one.values.clone())
        .unwrap_or_default()
}

fn lefts(outcome: &Outcome) -> Vec<(String, String)> {
    outcome
        .left
        .iter()
        .map(|one| (one.release.clone().unwrap_or_default(), one.why.clone()))
        .collect()
}

#[test]
fn numbers_reads_the_counts_then_how_they_were_watched_and_writes_nothing() {
    let dir = bench();
    let mut script = Script::default();
    script
        .on("GET", "/channels", channel())
        .on("GET", "/videos?part=statistics%2Cstatus", counts())
        .on("GET", "/oembed", answer(404, json!("Not Found")))
        .on(
            "GET",
            "youtubeanalytics.googleapis.com/v2/reports",
            answer(
                200,
                json!({
                    "columnHeaders": [
                        { "name": "video" }, { "name": "estimatedMinutesWatched" },
                        { "name": "averageViewDuration" }, { "name": "averageViewPercentage" },
                        { "name": "subscribersGained" }
                    ],
                    "rows": [[SEEN, 750, 95, 41.5, 3]]
                }),
            ),
        );
    let outcome = run_with(&call(&dir), &mut script, &no_pages);

    assert_eq!(outcome.error, None);
    assert_eq!(
        values(&outcome, "r1"),
        BTreeMap::from([
            ("views".to_owned(), 1520.0),
            ("comments".to_owned(), 7.0),
            ("watch_hours".to_owned(), 12.5),
            ("avg_view_seconds".to_owned(), 95.0),
            ("avg_view_pct".to_owned(), 41.5),
            ("subscribers".to_owned(), 3.0),
        ]),
        "likes YouTube does not say are left out, not nought"
    );
    let left = lefts(&outcome);
    assert_eq!(left.len(), 2);
    assert!(left.contains(&("r2".to_owned(), "deleted on YouTube".to_owned())));
    assert!(left.contains(&(
        "r3".to_owned(),
        "its link is not a YouTube video".to_owned()
    )));
    // Who can see each comes with the same answer (kilna v0.249).
    let standings: Vec<(&str, &str)> = outcome
        .availability
        .iter()
        .map(|one| (one.release.as_str(), one.state))
        .collect();
    assert_eq!(standings, [("r1", "unlisted"), ("r2", "deleted")]);
    assert_eq!(
        outcome.message.as_deref(),
        Some("Read the numbers of 1 of 3 releases.")
    );
    assert_eq!(
        outcome.quota.unwrap().used,
        2.0,
        "the channel and one page of counts"
    );
    let report = &script.sent_to("v2/reports")[0].url;
    assert!(
        report.contains("startDate=2015-03-02") && report.contains("endDate=2026-12-17"),
        "{report}"
    );
    assert!(
        report.contains(SEEN) && !report.contains(GONE),
        "only what is there"
    );
    assert!(script.sent.iter().all(|one| one.method == "GET"));
}

#[test]
fn analytics_turned_off_is_said_and_the_counts_kept() {
    let dir = bench();
    let mut script = Script::default();
    script
        .on("GET", "/channels", channel())
        .on("GET", "/videos?part=statistics%2Cstatus", counts())
        .on("GET", "/oembed", answer(403, json!("Forbidden")))
        .on(
            "GET",
            "v2/reports",
            answer(
                403,
                json!({"error": { "code": 403,
                    "message": "YouTube Analytics API has not been used in project 1 before or it is disabled.",
                    "errors": [{ "reason": "accessNotConfigured" }], "status": "PERMISSION_DENIED" }}),
            ),
        );
    let outcome = run_with(&call(&dir), &mut script, &no_pages);

    assert_eq!(outcome.error, None);
    assert_eq!(values(&outcome, "r1").get("views"), Some(&1520.0));
    assert_eq!(values(&outcome, "r1").get("watch_hours"), None);
    let message = outcome.message.unwrap();
    assert!(
        message.contains("turned on in your Google Cloud project"),
        "{message}"
    );
}

#[test]
fn a_spent_day_reads_the_pages_instead() {
    let dir = bench();
    let mut ledger = Ledger::open_on(&dir.path().join("machine"), 10_000, "2026-12-17");
    ledger.spend(9_999);
    let mut script = Script::default();
    script.on("GET", "/channels", channel());
    let outcome = run_with(&call(&dir), &mut script, &seen_on_its_page);

    assert_eq!(outcome.error, None);
    assert_eq!(outcome.stop, None);
    assert_eq!(
        values(&outcome, "r1"),
        BTreeMap::from([("views".to_owned(), 1600.0), ("comments".to_owned(), 8.0)])
    );
    let message = outcome.message.unwrap();
    assert!(
        message.contains("quota for today") && message.contains("from each video's page"),
        "{message}"
    );
    assert_eq!(
        script.sent.len(),
        1,
        "the channel, then nothing more of the API"
    );
}

#[test]
fn a_space_not_signed_in_reads_the_pages_and_asks_nothing_of_the_api() {
    let dir = bench();
    std::fs::remove_file(dir.path().join("space").join("token.json")).unwrap();
    let mut script = Script::default();
    let outcome = run_with(&call(&dir), &mut script, &seen_on_its_page);

    assert_eq!(outcome.error, None);
    assert_eq!(values(&outcome, "r1").get("views"), Some(&1600.0));
    assert!(script.sent.is_empty());
}

#[test]
fn with_no_yt_dlp_a_refusal_stops_the_run_as_it_is() {
    let dir = bench();
    std::fs::remove_file(dir.path().join("space").join("token.json")).unwrap();
    let mut script = Script::default();
    let outcome = run_with(&call(&dir), &mut script, &no_pages);

    assert_eq!(outcome.stop, Some("signed_out"));
    assert!(outcome.numbers.is_empty());
}

#[test]
fn nothing_with_a_video_link_asks_nothing() {
    let dir = bench();
    let mut call = call(&dir);
    call.subject = json!({ "releases": [
        { "release": { "id": "r3", "url": "https://example.com/noon", "meta": {} },
          "fields": [{ "key": "title", "value": "Noon" }],
          "door_links": ["youtube.com/watch?v="], "time_zone": "America/Asuncion" }
    ]});
    let mut script = Script::default();
    let outcome = run_with(&call, &mut script, &no_pages);

    assert_eq!(outcome.error, None);
    assert!(outcome.numbers.is_empty());
    assert_eq!(outcome.left.len(), 1);
    assert!(script.sent.is_empty());
    let _: Value = serde_json::to_value(&outcome).unwrap();
}
