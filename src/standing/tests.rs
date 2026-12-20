use serde_json::{Value, json};

use crate::api::script::{Script, answer};
use crate::api::{Payload, Response};
use crate::auth::{Client, Token};
use crate::protocol::{Invocation, Outcome};
use crate::publish::{World, run};
use crate::release::OWN_KEY;
use crate::words::Words;

const CHANNEL: &str = "UCchannel";
const OPEN: &str = "aaaaaaaaaaa";
const LINKED: &str = "bbbbbbbbbbb";
const BOOKED: &str = "ccccccccccc";
const REFUSED: &str = "ddddddddddd";
const MISSING: &str = "eeeeeeeeeee";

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

fn release(id: &str, video: &str, kept: Value) -> Value {
    json!({ "release": { "id": id, "url": format!("https://youtu.be/{video}"),
                         "status": "released", "meta": { OWN_KEY: kept } },
            "fields": [{ "key": "title", "value": id }],
            "door_links": ["youtube.com/watch?v="], "date": "2026-12-03",
            "time_zone": "America/Asuncion" })
}

fn call(dir: &tempfile::TempDir, command: &str, subject: Value) -> Invocation {
    let path = |name: &str| dir.path().join(name).to_string_lossy().into_owned();
    serde_json::from_value(json!({
        "command": command,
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

fn channel() -> Response {
    answer(
        200,
        json!({"items": [{
            "id": CHANNEL,
            "snippet": { "title": "Example Channel" },
            "contentDetails": { "relatedPlaylists": { "uploads": "UUchannel" } },
            "statistics": { "videoCount": "2" }
        }]}),
    )
}

/// One video as `videos.list` says it, with a status that holds what a
/// person set by hand.
fn one(channel: &str, status: Value) -> Response {
    let mut whole = json!({
        "uploadStatus": "processed", "license": "creativeCommon", "embeddable": false,
        "publicStatsViewable": true, "madeForKids": false, "selfDeclaredMadeForKids": false
    });
    for (key, value) in status.as_object().unwrap() {
        whole[key] = value.clone();
    }
    answer(
        200,
        json!({"items": [{ "id": OPEN, "snippet": { "channelId": channel }, "status": whole }]}),
    )
}

/// Each release with how it stands and why.
fn standings(outcome: &Outcome) -> Vec<(&str, &str, Option<&str>)> {
    outcome
        .availability
        .iter()
        .map(|one| (one.release.as_str(), one.state, one.reason.as_deref()))
        .collect()
}

fn left(outcome: &Outcome) -> Vec<(&str, &str)> {
    outcome
        .left
        .iter()
        .map(|one| (one.release.as_deref().unwrap_or_default(), one.why.as_str()))
        .collect()
}

#[test]
fn every_release_is_said_as_youtube_shows_it_and_nothing_is_written() {
    let dir = bench();
    let mut script = Script::default();
    script
        .on("GET", "/channels", channel())
        .on(
            "GET",
            "/videos?part=status",
            answer(
                200,
                json!({"items": [
                    { "id": OPEN, "status": { "privacyStatus": "public", "uploadStatus": "processed" } },
                    { "id": LINKED, "status": { "privacyStatus": "unlisted" } },
                    { "id": BOOKED, "status": { "privacyStatus": "private",
                                                "publishAt": "2026-12-22T13:00:00Z" } },
                    { "id": REFUSED, "status": { "privacyStatus": "public",
                        "uploadStatus": "rejected", "rejectionReason": "copyright" } }
                ]}),
            ),
        )
        .on("GET", "/oembed", answer(404, json!("Not Found")));
    let outcome = run_with(
        &call(
            &dir,
            "availability",
            json!({ "releases": [
                release("open", OPEN, json!({})),
                release("linked", LINKED, json!({})),
                release("booked", BOOKED, json!({})),
                release("refused", REFUSED, json!({})),
                release("gone", MISSING, json!({})),
                { "release": { "id": "elsewhere", "url": "https://example.com/noon", "meta": {} },
                  "fields": [{ "key": "title", "value": "Noon" }], "time_zone": "America/Asuncion" }
            ]}),
        ),
        &mut script,
    );

    assert_eq!(outcome.error, None);
    let booked = Words::En.goes_public("2026-12-22T13:00:00Z".parse().unwrap());
    assert_eq!(
        standings(&outcome),
        [
            ("open", "open", None),
            ("linked", "unlisted", None),
            ("booked", "private", Some(booked.as_str())),
            (
                "refused",
                "private",
                Some("turned down by YouTube: copyright")
            ),
            ("gone", "deleted", None),
        ]
    );
    assert_eq!(
        left(&outcome),
        [("elsewhere", "its link is not a YouTube video")]
    );
    assert_eq!(
        outcome.message.as_deref(),
        Some("YouTube said who can see 5 of 6 releases.")
    );
    assert_eq!(
        outcome.quota.unwrap().used,
        2.0,
        "the channel and one page of states: the card costs nothing"
    );
    assert!(script.sent.iter().all(|one| one.method == "GET"));
    let card = &script.sent_to("/oembed")[0];
    assert!(
        card.url.contains(MISSING) && !card.headers.iter().any(|(name, _)| name == "Authorization"),
        "asked as anyone would"
    );
}

#[test]
fn a_video_that_may_be_another_channel_s_is_not_called_deleted() {
    let dir = bench();
    for (status, gone) in [(401, false), (403, false), (500, false), (400, true)] {
        let mut script = Script::default();
        script
            .on("GET", "/channels", channel())
            .on(
                "GET",
                "/videos?part=status",
                answer(200, json!({"items": []})),
            )
            .on("GET", "/oembed", answer(status, json!("no")));
        let outcome = run_with(
            &call(
                &dir,
                "availability",
                json!({ "releases": [release("r", MISSING, json!({}))] }),
            ),
            &mut script,
        );
        assert_eq!(!outcome.availability.is_empty(), gone, "for {status}");
        if !gone {
            assert_eq!(
                left(&outcome),
                [("r", "not on YouTube: removed, or hidden from this account")]
            );
        }
    }
}

#[test]
fn a_video_the_plugin_put_on_this_channel_is_gone_when_youtube_has_none() {
    let dir = bench();
    let mut script = Script::default();
    script
        .on("GET", "/channels", channel())
        .on(
            "GET",
            "/videos?part=status",
            answer(200, json!({"items": []})),
        )
        // Put up on a channel signed in before: that one may hide it.
        .on("GET", "/oembed", answer(401, json!("Unauthorized")));
    let outcome = run_with(
        &call(
            &dir,
            "availability",
            json!({ "releases": [
                release("mine", MISSING, json!({ "video": MISSING, "channel": CHANNEL })),
                release("theirs", LINKED, json!({ "video": LINKED, "channel": "UCother" })),
            ]}),
        ),
        &mut script,
    );

    assert_eq!(standings(&outcome), [("mine", "deleted", None)]);
    assert_eq!(outcome.left.len(), 1);
    assert_eq!(script.sent_to("/oembed").len(), 1);
}

#[test]
fn closing_sends_back_the_rest_of_the_status_as_it_stood() {
    let dir = bench();
    let mut script = Script::default();
    script
        .on("GET", "/channels", channel())
        .on(
            "GET",
            "/videos?part=snippet%2Cstatus",
            one(CHANNEL, json!({ "privacyStatus": "public" })),
        )
        .on(
            "PUT",
            "/videos?part=status",
            answer(
                200,
                json!({ "id": OPEN, "status": { "privacyStatus": "private" } }),
            ),
        );
    let outcome = run_with(
        &call(
            &dir,
            "set_availability",
            json!({ "release": release("r", OPEN, json!({ "synthetic": false })), "state": "private" }),
        ),
        &mut script,
    );

    assert_eq!(outcome.error, None);
    assert_eq!(standings(&outcome), [("r", "private", None)]);
    let Payload::Json(body) = &script.sent_to("/videos?part=status")[0].payload else {
        panic!("a JSON body");
    };
    assert_eq!(
        body,
        &json!({ "id": OPEN, "status": {
            "privacyStatus": "private", "license": "creativeCommon", "embeddable": false,
            "publicStatsViewable": true, "selfDeclaredMadeForKids": false,
            // What YouTube takes and never says back: as the release keeps it.
            "containsSyntheticMedia": false
        }})
    );
    assert_eq!(outcome.quota.unwrap().used, 52.0);
}

#[test]
fn what_stands_so_already_costs_no_change() {
    let dir = bench();
    let mut script = Script::default();
    script.on("GET", "/channels", channel()).on(
        "GET",
        "/videos?part=snippet%2Cstatus",
        one(CHANNEL, json!({ "privacyStatus": "unlisted" })),
    );
    let outcome = run_with(
        &call(
            &dir,
            "set_availability",
            json!({ "release": release("r", OPEN, json!({})), "state": "unlisted" }),
        ),
        &mut script,
    );

    assert_eq!(standings(&outcome), [("r", "unlisted", None)]);
    assert_eq!(outcome.quota.unwrap().used, 2.0);
}

#[test]
fn what_youtube_answers_is_told_not_what_was_asked() {
    let dir = bench();
    let mut script = Script::default();
    script
        .on("GET", "/channels", channel())
        .on(
            "GET",
            "/videos?part=snippet%2Cstatus",
            one(CHANNEL, json!({ "privacyStatus": "private" })),
        )
        .on(
            "PUT",
            "/videos?part=status",
            answer(
                200,
                json!({ "id": OPEN, "status": { "privacyStatus": "private" } }),
            ),
        );
    let outcome = run_with(
        &call(
            &dir,
            "set_availability",
            json!({ "release": release("r", OPEN, json!({})), "state": "open" }),
        ),
        &mut script,
    );

    assert_eq!(standings(&outcome), [("r", "private", None)]);
}

#[test]
fn another_channel_s_video_is_left_alone() {
    let dir = bench();
    let mut script = Script::default();
    script.on("GET", "/channels", channel()).on(
        "GET",
        "/videos?part=snippet%2Cstatus",
        one("UCother", json!({ "privacyStatus": "public" })),
    );
    let outcome = run_with(
        &call(
            &dir,
            "set_availability",
            json!({ "release": release("r", OPEN, json!({})), "state": "private" }),
        ),
        &mut script,
    );

    assert!(outcome.availability.is_empty());
    assert_eq!(outcome.left.len(), 1);
    assert!(script.sent.iter().all(|one| one.method == "GET"));
}

#[test]
fn nothing_is_ever_deleted() {
    let dir = bench();
    for state in [json!("deleted"), json!("gone"), Value::Null] {
        let mut script = Script::default();
        let outcome = run_with(
            &call(
                &dir,
                "set_availability",
                json!({ "release": release("r", OPEN, json!({})), "state": state }),
            ),
            &mut script,
        );
        assert!(outcome.error.unwrap().contains("never deletes"));
        assert!(script.sent.is_empty(), "YouTube is not asked");
    }
}
