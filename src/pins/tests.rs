use serde_json::{Value, json};

use crate::api::Payload;
use crate::api::script::{Script, answer};
use crate::auth::{Client, Token};
use crate::protocol::{Invocation, Outcome, Pin};
use crate::publish::{World, run};
use crate::release::OWN_KEY;

const NEW: &str = "aaaaaaaaaaa";
const SAID: &str = "bbbbbbbbbbb";
const ONE: &str = "ccccccccccc";
const MANY: &str = "ddddddddddd";
const BOOKED: &str = "eeeeeeeeeee";
const KEPT: &str = "fffffffffff";
const CHANNEL: &str = "UCchannel";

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
        "command": "pins",
        "target": "publish",
        "subject": subject,
        "settings": { "client": path("client_secret.json") },
        "folders": { "machine": path("machine"), "space": path("space") },
        "language": "en"
    }))
    .unwrap()
}

/// A release out under `video`, with `pinned` written and what the plugin
/// kept of it.
fn release(id: &str, video: &str, pinned: &str, kept: Value) -> Value {
    json!({ "release": { "id": id, "url": format!("https://youtu.be/{video}"),
                         "status": "released", "meta": { OWN_KEY: kept } },
            "fields": [{ "key": "title", "value": format!("Song {id}") },
                       { "key": "pinned", "value": pinned }],
            "door_links": ["youtube.com/watch?v="], "date": "2026-12-03",
            "time_zone": "America/Asuncion" })
}

fn releases() -> Value {
    json!([
        release("r-new", NEW, "Listen loud.", json!({ "video": NEW })),
        release("r-said", SAID, "Thank you\nfor listening.", json!({})),
        release("r-one", ONE, "The new words.", json!({})),
        release("r-many", MANY, "Words.", json!({})),
        release("r-booked", BOOKED, "Soon.", json!({})),
        release(
            "r-kept",
            KEPT,
            "Edited words.",
            json!({ "pin": { "id": "Ckept", "text": "Old words." } })
        ),
        release(
            "r-up",
            "ggggggggggg",
            "Up already.",
            json!({ "pin": { "id": "Cup", "text": "Up   already." } })
        ),
        release("r-none", "hhhhhhhhhhh", "", json!({})),
    ])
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

fn channel() -> crate::api::Response {
    answer(
        200,
        json!({"items": [{
            "id": CHANNEL,
            "snippet": { "title": "Example Channel", "publishedAt": "2015-03-02T10:00:00Z" },
            "contentDetails": { "relatedPlaylists": { "uploads": "UUchannel" } },
            "statistics": { "videoCount": "8" }
        }]}),
    )
}

fn video(id: &str, privacy: &str) -> Value {
    json!({ "id": id, "snippet": { "channelId": CHANNEL }, "status": { "privacyStatus": privacy } })
}

/// The threads under a video: `own` the channel's, by id and words, and
/// one of the audience's.
fn under(own: &[(&str, &str)]) -> crate::api::Response {
    let mut items: Vec<Value> = own
        .iter()
        .map(|(id, text)| {
            json!({ "id": id, "snippet": { "topLevelComment": { "snippet": {
                "authorChannelId": { "value": CHANNEL },
                "textOriginal": text, "textDisplay": text } } } })
        })
        .collect();
    items.push(
        json!({ "id": "Caudience", "snippet": { "topLevelComment": { "snippet": {
        "authorChannelId": { "value": "UCsomeone" }, "textOriginal": "Love it" } } } }),
    );
    answer(200, json!({ "items": items }))
}

fn by<'a>(outcome: &'a Outcome, release: &str) -> &'a Pin {
    outcome
        .pins
        .iter()
        .find(|pin| pin.release == release)
        .unwrap_or_else(|| panic!("no pin for {release}"))
}

#[test]
fn a_look_says_what_to_post_and_change_and_writes_nothing() {
    let dir = bench();
    let mut script = Script::default();
    script
        .on("GET", "/channels", channel())
        .on(
            "GET",
            "/videos?part=snippet%2Cstatus&id=aaaaaaaaaaa%2Cbbbbbbbbbbb%2Cccccccccccc%2Cddddddddddd%2Ceeeeeeeeeee%2Cfffffffffff",
            answer(200, json!({ "items": [
                video(NEW, "public"), video(SAID, "public"), video(ONE, "public"),
                video(MANY, "public"), video(BOOKED, "private"), video(KEPT, "public")
            ] })),
        )
        .on("GET", "videoId=aaaaaaaaaaa", under(&[]))
        .on("GET", "videoId=bbbbbbbbbbb", under(&[("Csaid", "Thank you for listening.")]))
        .on("GET", "videoId=ccccccccccc", under(&[("Cone", "The old words.")]))
        .on("GET", "videoId=ddddddddddd", under(&[("C1", "One."), ("C2", "Two.")]));
    let outcome = run_with(&call(&dir, json!({ "releases": releases() })), &mut script);

    assert_eq!(outcome.error, None);
    assert!(
        script.sent.iter().all(|one| one.method == "GET"),
        "a look writes nothing"
    );

    let new = by(&outcome, "r-new");
    assert_eq!((new.how, new.text.as_str()), ("post", "Listen loud."));
    assert!(new.meta.is_empty(), "nothing is kept of one only looked at");

    let said = by(&outcome, "r-said");
    assert_eq!(
        said.how, "found",
        "the same words, whatever their line ends"
    );
    assert_eq!(said.comment.as_deref(), Some("Csaid"));
    assert_eq!(
        said.meta["pin"],
        json!({ "id": "Csaid", "text": "Thank you\nfor listening." })
    );

    let one = by(&outcome, "r-one");
    assert_eq!(one.how, "change");
    assert_eq!(one.comment.as_deref(), Some("Cone"));
    assert_eq!(one.was.as_deref(), Some("The old words."));
    assert_eq!(
        one.url.as_deref(),
        Some("https://www.youtube.com/watch?v=ccccccccccc&lc=Cone")
    );

    let kept = by(&outcome, "r-kept");
    assert_eq!(
        kept.how, "change",
        "its words changed in kilna since it went up"
    );
    assert_eq!(kept.comment.as_deref(), Some("Ckept"));
    assert_eq!(kept.was.as_deref(), Some("Old words."));
    assert!(
        script.sent_to("videoId=fffffffffff").is_empty(),
        "the plugin knows its comment"
    );

    let left: Vec<(&str, &str)> = outcome
        .left
        .iter()
        .map(|one| (one.release.as_deref().unwrap(), one.why.as_str()))
        .collect();
    assert_eq!(
        left,
        [
            (
                "r-many",
                "The channel has 2 comments under it, and YouTube does not say which is pinned: change that one in Studio."
            ),
            (
                "r-booked",
                "Not public yet: YouTube takes no comment under it until it is."
            ),
        ]
    );
    assert!(
        outcome
            .pins
            .iter()
            .all(|pin| pin.release != "r-up" && pin.release != "r-none"),
        "one up as written, and one with no pinned comment, are not looked at"
    );
    assert_eq!(
        outcome.message.as_deref(),
        Some(
            "To post: 1. To change in place: 2. Up already, as written: 2. Each costs 50 units: 150 in all, of the 9994 today has left."
        )
    );
    assert_eq!(
        outcome.quota.unwrap().used,
        6.0,
        "the channel, the videos, four looks"
    );
}

#[test]
fn a_look_with_everything_up_asks_youtube_nothing() {
    let dir = bench();
    let subject = json!({ "releases": [
        release("r-up", "ggggggggggg", "Up already.", json!({ "pin": { "id": "Cup", "text": "Up already." } })),
        release("r-none", "hhhhhhhhhhh", "  ", json!({})),
    ] });
    let mut script = Script::default();
    let outcome = run_with(&call(&dir, subject), &mut script);

    assert_eq!(outcome.error, None);
    assert!(script.sent.is_empty());
    assert_eq!(
        outcome.message.as_deref(),
        Some("Every pinned comment is up as written: 1.")
    );
}

#[test]
fn the_chosen_are_posted_and_changed_and_what_is_kept_is_whole() {
    let dir = bench();
    let subject = json!({
        "releases": releases(),
        "act": [
            { "release": "r-new", "how": "post" },
            { "release": "r-one", "how": "change", "comment": "Cone" },
            { "release": "r-kept", "how": "change" },
            { "release": "r-unknown", "how": "post" }
        ]
    });
    let mut script = Script::default();
    script
        .on("GET", "/channels", channel())
        .on(
            "POST",
            "/commentThreads?part=snippet",
            answer(200, json!({ "id": "Cnew" })),
        )
        .on(
            "PUT",
            "/comments?part=snippet",
            answer(200, json!({ "id": "Cone" })),
        )
        .on(
            "PUT",
            "/comments?part=snippet",
            answer(200, json!({ "id": "Ckept" })),
        );
    let outcome = run_with(&call(&dir, subject), &mut script);

    assert_eq!(outcome.error, None);
    let new = by(&outcome, "r-new");
    assert_eq!(new.how, "posted");
    assert_eq!(
        new.url.as_deref(),
        Some("https://www.youtube.com/watch?v=aaaaaaaaaaa&lc=Cnew")
    );
    assert_eq!(new.meta["video"], json!(NEW), "what was kept before stays");
    assert_eq!(
        new.meta["pin"],
        json!({ "id": "Cnew", "text": "Listen loud." })
    );
    assert_eq!(by(&outcome, "r-one").how, "changed");
    assert_eq!(
        by(&outcome, "r-kept").meta["pin"],
        json!({ "id": "Ckept", "text": "Edited words." })
    );
    assert_eq!(outcome.pins.len(), 3, "a release not handed is passed over");

    let Payload::Json(posted) = &script.sent_to("/commentThreads")[0].payload else {
        panic!("the comment goes as JSON");
    };
    assert_eq!(
        posted,
        &json!({ "snippet": { "videoId": NEW, "topLevelComment": { "snippet": { "textOriginal": "Listen loud." } } } })
    );
    let Payload::Json(changed) = &script.sent_to("/comments")[1].payload else {
        panic!("the words go as JSON");
    };
    assert_eq!(
        changed,
        &json!({ "id": "Ckept", "snippet": { "textOriginal": "Edited words." } }),
        "the comment it put up before, named by what it kept"
    );
    assert!(
        outcome
            .message
            .unwrap()
            .contains("open each new one, and choose Pin")
    );
    assert_eq!(outcome.quota.unwrap().used, 151.0);
}

#[test]
fn a_pinned_comment_taken_down_there_goes_up_anew() {
    let dir = bench();
    let subject =
        json!({ "releases": releases(), "act": [{ "release": "r-kept", "how": "change" }] });
    let mut script = Script::default();
    script
        .on("GET", "/channels", channel())
        .on(
            "PUT",
            "/comments?part=snippet",
            answer(404, json!({ "error": { "errors": [{ "reason": "commentNotFound" }], "message": "Gone" } })),
        )
        .on("POST", "/commentThreads?part=snippet", answer(200, json!({ "id": "Cagain" })));
    let outcome = run_with(&call(&dir, subject), &mut script);

    let again = by(&outcome, "r-kept");
    assert_eq!(again.how, "posted", "to be pinned by hand again");
    assert_eq!(again.meta["pin"]["id"], "Cagain");
    assert!(outcome.left.is_empty());
}

#[test]
fn a_day_spent_midway_keeps_what_went_up_and_leaves_the_rest() {
    let dir = bench();
    std::fs::create_dir_all(dir.path().join("machine")).unwrap();
    let subject = json!({
        "releases": releases(),
        "act": [
            { "release": "r-new", "how": "post" },
            { "release": "r-one", "how": "change", "comment": "Cone" },
            { "release": "r-kept", "how": "change" }
        ]
    });
    let quota_exceeded = answer(
        403,
        json!({ "error": { "errors": [{ "reason": "quotaExceeded" }], "message": "Quota" } }),
    );
    let mut script = Script::default();
    script
        .on("GET", "/channels", channel())
        .on(
            "POST",
            "/commentThreads?part=snippet",
            answer(200, json!({ "id": "Cnew" })),
        )
        .on("PUT", "/comments?part=snippet", quota_exceeded);
    let outcome = run_with(&call(&dir, subject), &mut script);

    assert_eq!(outcome.error, None, "what went up is kept");
    assert_eq!(outcome.pins.len(), 1);
    assert_eq!(by(&outcome, "r-new").how, "posted");
    let left: Vec<&str> = outcome
        .left
        .iter()
        .map(|one| one.release.as_deref().unwrap())
        .collect();
    assert_eq!(left, ["r-one", "r-kept"]);
    assert!(outcome.left[1].why.contains("quota"));
    assert_eq!(
        script.sent.len(),
        3,
        "nothing is tried after the day is spent"
    );
}

#[test]
fn a_look_signed_out_stops_as_signed_out() {
    let dir = bench();
    std::fs::remove_file(dir.path().join("space").join("token.json")).unwrap();
    let outcome = run_with(
        &call(&dir, json!({ "releases": releases() })),
        &mut Script::default(),
    );
    assert_eq!(outcome.stop, Some("signed_out"));
    assert!(outcome.pins.is_empty());
}
