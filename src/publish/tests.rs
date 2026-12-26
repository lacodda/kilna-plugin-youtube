use std::path::Path;

use serde_json::{Value, json};

use super::*;
use crate::api::Response;
use crate::api::script::{Script, answer};
use crate::release::OWN_KEY;

/// A space with a client file, a sign-in, a video and a cover.
struct Bench {
    dir: tempfile::TempDir,
}

impl Bench {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("client_secret.json"),
            json!({"installed": {"client_id": Client::example().id, "client_secret": "s"}})
                .to_string(),
        )
        .unwrap();
        Token::example().save(&dir.path().join("space")).unwrap();
        std::fs::write(dir.path().join("video.mp4"), vec![7u8; 1000]).unwrap();
        std::fs::write(dir.path().join("cover.jpg"), b"jpeg bytes").unwrap();
        Self { dir }
    }

    fn path(&self, name: &str) -> String {
        self.dir.path().join(name).to_string_lossy().into_owned()
    }

    fn space(&self) -> std::path::PathBuf {
        self.dir.path().join("space")
    }

    fn call(&self, command: &str, subject: Value) -> Invocation {
        serde_json::from_value(json!({
            "command": command,
            "target": "publish",
            "subject": subject,
            "settings": { "client": self.path("client_secret.json") },
            "folders": { "machine": self.path("machine"), "space": self.path("space") },
            "language": "en"
        }))
        .unwrap()
    }

    fn subject(&self, short: bool, meta: Value) -> Value {
        json!({
            "release": { "id": "rel-1", "meta": meta },
            "fields": [
                { "key": "title", "value": "Dawn Chorus" },
                { "key": "description", "value": "Morning. #dawn" }
            ],
            "door_links": [if short { "youtube.com/shorts/" } else { "youtube.com/watch?v=" }],
            "date": "2026-12-22",
            "time": "10:00",
            "time_zone": "America/Asuncion",
            "at": "2026-12-22T13:00:00Z",
            "file": self.path("video.mp4"),
            "cover": self.path("cover.jpg")
        })
    }

    fn run(&self, call: &Invocation, script: &mut Script) -> Outcome {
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

    fn ledger(&self) -> Ledger {
        Ledger::open_on(&self.dir.path().join("machine"), 10_000, "2026-12-17")
    }
}

fn channel(videos: u32) -> Response {
    answer(
        200,
        json!({"items": [{
            "id": "UCchannel",
            "snippet": { "title": "Example Channel", "customUrl": "@example" },
            "contentDetails": { "relatedPlaylists": { "uploads": "UUchannel" } },
            "statistics": { "videoCount": videos.to_string() }
        }]}),
    )
}

fn with_header(mut response: Response, name: &str, value: &str) -> Response {
    response.headers.push((name.to_owned(), value.to_owned()));
    response
}

fn booked(id: &str) -> Response {
    answer(
        200,
        json!({
            "id": id,
            "snippet": { "title": "Dawn Chorus", "publishedAt": "2026-12-17T12:01:00Z" },
            "status": { "privacyStatus": "private", "publishAt": "2026-12-22T13:00:00Z" }
        }),
    )
}

fn playlists() -> Response {
    answer(
        200,
        json!({"items": [{ "id": "PLwork", "snippet": { "title": "🖤 Deep Work" } }]}),
    )
}

#[test]
fn a_release_goes_up_booked_for_its_moment_with_its_cover_and_playlists() {
    let bench = Bench::new();
    let meta = json!({ "playlists": "Deep Work, Evening Walks" });
    let call = bench.call("publish", bench.subject(false, meta));
    let mut script = Script::default();
    script
        .on("GET", "/channels", channel(0))
        .on("GET", "/playlistItems", answer(200, json!({"items": []})))
        .on(
            "POST",
            "/upload/youtube/v3/videos",
            with_header(
                answer(200, json!({})),
                "Location",
                "https://upload.example/session-1",
            ),
        )
        .on("PUT", "upload.example/session-1", booked("abcdefghijk"))
        .on("POST", "/thumbnails/set", answer(200, json!({})))
        .on("GET", "/playlists", playlists())
        .on("POST", "/playlistItems", answer(200, json!({})));

    let outcome = bench.run(&call, &mut script);

    assert_eq!(outcome.error, None, "{:?}", outcome.message);
    let released = outcome.released.unwrap();
    assert_eq!(released.url, "https://www.youtube.com/watch?v=abcdefghijk");
    assert_eq!(released.out_on, None, "booked, not out yet");
    let insert = &script.sent_to("uploadType=resumable")[0];
    let crate::api::Payload::Json(body) = &insert.payload else {
        panic!("json")
    };
    assert_eq!(body["status"]["privacyStatus"], "private");
    assert_eq!(body["status"]["publishAt"], "2026-12-22T13:00:00Z");
    assert_eq!(body["status"]["containsSyntheticMedia"], true);
    assert_eq!(body["snippet"]["tags"], json!(["dawn"]));
    assert_eq!(outcome.meta["video"], "abcdefghijk");
    assert_eq!(outcome.meta["synthetic"], true);
    assert_eq!(outcome.meta["paid_promotion"], false);
    assert_eq!(outcome.meta["cover"]["file"], "cover.jpg");
    assert_eq!(outcome.meta["playlists"], json!(["Deep Work"]));
    let message = outcome.message.unwrap();
    assert!(message.contains("Evening Walks"), "{message}");
    let spent = 1 + 1 + 50 + 1 + 50;
    assert_eq!(
        bench.ledger().uploads_left(),
        99,
        "one upload, counted apart"
    );
    assert_eq!(bench.ledger().used(), spent);
    assert_eq!(outcome.quota.unwrap().used, f64::from(spent));
    assert_eq!(
        Journal::open(&bench.space()).video("rel-1").as_deref(),
        Some("abcdefghijk")
    );
}

/// kilna since v0.253 hands the playlists as it keeps them: by their pages,
/// whatever they are called there, and hears back which ones took the video.
#[test]
fn a_release_goes_in_the_playlists_kilna_hands_over_by_their_pages() {
    let bench = Bench::new();
    let mut subject = bench.subject(false, json!({ "playlists": "not read" }));
    subject["cover"] = json!(null);
    subject["playlists"] = json!([
        { "id": "pl-1", "title": "Roads at night", "first": true,
          "url": "https://www.youtube.com/playlist?list=PLnight" },
        { "id": "pl-2", "title": "Rain, Wind & Snow", "description": "Wet." },
    ]);
    let mut call = bench.call("publish", subject);
    call.settings.insert("make_playlists".into(), json!(true));
    let mut script = Script::default();
    script
        .on("GET", "/channels", channel(0))
        .on("GET", "/playlistItems", answer(200, json!({"items": []})))
        .on(
            "POST",
            "/upload/youtube/v3/videos",
            with_header(
                answer(200, json!({})),
                "Location",
                "https://upload.example/session-1",
            ),
        )
        .on("PUT", "upload.example/session-1", booked("abcdefghijk"))
        .on(
            "GET",
            "/playlists",
            answer(
                200,
                json!({"items": [{ "id": "PLnight", "snippet": { "title": "Night Roads" },
                                   "contentDetails": { "itemCount": 4 } }]}),
            ),
        )
        .on("POST", "/playlistItems", answer(200, json!({ "id": "1" })))
        .on("POST", "/playlists", answer(200, json!({ "id": "PLrain" })))
        .on("POST", "/playlistItems", answer(200, json!({ "id": "2" })));

    let outcome = bench.run(&call, &mut script);

    assert_eq!(outcome.error, None);
    let joined: Vec<(&str, &str)> = outcome
        .playlists
        .iter()
        .map(|one| (one.playlist.as_deref().unwrap(), one.url.as_str()))
        .collect();
    assert_eq!(
        joined,
        [
            ("pl-1", "https://www.youtube.com/playlist?list=PLnight"),
            ("pl-2", "https://www.youtube.com/playlist?list=PLrain"),
        ]
    );
    let put = script
        .sent
        .iter()
        .filter(|one| one.method == "POST" && one.url.contains("/playlistItems"));
    let places: Vec<serde_json::Value> = put
        .map(|one| match &one.payload {
            crate::api::Payload::Json(body) => body["snippet"]["position"].clone(),
            _ => panic!("json"),
        })
        .collect();
    assert_eq!(places, [json!(0), json!(null)], "the newest first in one");
}

#[test]
fn a_video_already_on_the_channel_under_its_title_is_linked_not_sent() {
    let bench = Bench::new();
    let call = bench.call("publish", bench.subject(true, json!({})));
    let mut script = Script::default();
    script
        .on("GET", "/channels", channel(1))
        .on(
            "GET",
            "/playlistItems",
            answer(200, json!({"items": [{
                "snippet": { "title": "dawn  chorus" },
                "contentDetails": { "videoId": "zzzzzzzzzzz", "videoPublishedAt": "2026-12-16T02:00:00Z" }
            }]})),
        )
        .on(
            "GET",
            "/videos",
            answer(200, json!({"items": [{ "id": "zzzzzzzzzzz", "status": { "privacyStatus": "public" } }]})),
        );

    // A link takes no upload: a day that has none left still makes it.
    bench.ledger().exhausted(quota::Count::Uploads);
    let outcome = bench.run(&call, &mut script);

    let released = outcome.released.unwrap();
    assert_eq!(released.url, "https://youtube.com/shorts/zzzzzzzzzzz");
    // Out on its day on the release's calendar: 23:00 the evening before.
    assert_eq!(released.out_on.as_deref(), Some("2026-12-15"));
    assert_eq!(outcome.meta["found"], true);
    assert!(script.sent_to("/upload/").is_empty());
    assert!(outcome.message.unwrap().contains("Linked"));
}

#[test]
fn two_videos_under_its_title_are_left_to_the_person() {
    let bench = Bench::new();
    let call = bench.call("publish", bench.subject(false, json!({})));
    let twin = |id: &str| json!({ "snippet": { "title": "Dawn Chorus" }, "contentDetails": { "videoId": id } });
    let mut script = Script::default();
    script
        .on("GET", "/channels", channel(2))
        .on(
            "GET",
            "/playlistItems",
            answer(
                200,
                json!({"items": [twin("aaaaaaaaaaa"), twin("bbbbbbbbbbb")]}),
            ),
        )
        .on("GET", "/videos", answer(200, json!({"items": []})));
    let outcome = bench.run(&call, &mut script);
    assert!(outcome.error.unwrap().contains("2 videos"));
    assert!(outcome.released.is_none());
}

#[test]
fn a_day_youtube_says_is_spent_stops_the_run_before_anything_is_sent() {
    let bench = Bench::new();
    let call = bench.call("publish", bench.subject(false, json!({})));
    let mut script = Script::default();
    script.on(
        "GET",
        "/channels",
        answer(
            403,
            json!({"error": {"errors": [{"reason": "quotaExceeded"}], "message": "spent"}}),
        ),
    );
    let outcome = bench.run(&call, &mut script);
    let error = outcome.error.unwrap();
    assert!(error.contains("midnight Pacific time"), "{error}");
    assert!(error.contains("on this computer's clock"), "{error}");
    assert_eq!(
        outcome.stop,
        Some("quota"),
        "kilna offers the release by hand"
    );
    assert_eq!(script.sent.len(), 1);
    assert_eq!(bench.ledger().left(), 0, "every space sees the day spent");
}

#[test]
fn a_run_the_day_cannot_finish_sends_nothing() {
    let bench = Bench::new();
    let mut ledger = bench.ledger();
    ledger.spend(9_950);
    let call = bench.call("publish", bench.subject(false, json!({})));
    let mut script = Script::default();
    script.on("GET", "/channels", channel(10));
    let outcome = bench.run(&call, &mut script);
    let error = outcome.error.unwrap();
    assert!(error.contains("49 units left"), "{error}");
    assert_eq!(outcome.stop, Some("quota"));
    assert_eq!(script.sent.len(), 1, "the one-unit check alone");
}

#[test]
fn a_day_with_no_uploads_left_says_so_and_keeps_its_units() {
    let bench = Bench::new();
    let mut call = bench.call("publish", bench.subject(false, json!({})));
    // Raised by Google, or as here cut: what a project may send is a setting.
    call.settings.insert("daily_uploads".to_owned(), json!(1));
    bench.ledger().spend_upload();
    let mut script = Script::default();
    script.on("GET", "/channels", channel(0)).on(
        "GET",
        "/playlistItems",
        answer(200, json!({"items": []})),
    );
    let outcome = bench.run(&call, &mut script);
    let error = outcome.error.unwrap();
    assert!(error.contains("uploads for today"), "{error}");
    assert!(error.contains("on this computer's clock"), "{error}");
    assert_eq!(outcome.stop, Some("quota"));
    let told = outcome.quota.unwrap();
    assert_eq!((told.unit.as_str(), told.left), ("uploads", 0.0));
    assert!(script.sent_to("/upload/").is_empty());
    assert_eq!(bench.ledger().left(), 9_998, "the units are counted apart");
}

#[test]
fn an_upload_youtube_refuses_for_the_day_spends_the_uploads_alone() {
    let bench = Bench::new();
    let call = bench.call("publish", bench.subject(false, json!({})));
    let mut script = Script::default();
    script
        .on("GET", "/channels", channel(0))
        .on("GET", "/playlistItems", answer(200, json!({"items": []})))
        .on(
            "POST",
            "uploadType=resumable",
            answer(
                403,
                json!({"error": {"errors": [{"reason": "quotaExceeded"}], "message": "spent"}}),
            ),
        );
    let outcome = bench.run(&call, &mut script);
    let error = outcome.error.unwrap();
    assert!(error.contains("uploads for today are spent"), "{error}");
    assert_eq!(bench.ledger().uploads_left(), 0);
    assert_eq!(bench.ledger().left(), 9_998);
}

#[test]
fn words_youtube_would_refuse_are_said_before_a_unit_is_spent() {
    let bench = Bench::new();
    let mut subject = bench.subject(false, json!({}));
    subject["fields"][0]["value"] = json!("Dawn <live>");
    let call = bench.call("publish", subject);
    let mut script = Script::default();
    let outcome = bench.run(&call, &mut script);
    assert!(outcome.error.unwrap().contains("< or >"));
    assert_eq!(
        outcome.stop, None,
        "the release's own failure: by hand would not help"
    );
    assert!(script.sent.is_empty());
}

#[test]
fn a_short_s_cover_waits_for_youtube_to_finish_it() {
    let bench = Bench::new();
    let call = bench.call("publish", bench.subject(true, json!({})));
    let mut script = Script::default();
    script
        .on("GET", "/channels", channel(0))
        .on("GET", "/playlistItems", answer(200, json!({"items": []})))
        .on(
            "POST",
            "/upload/youtube/v3/videos",
            with_header(
                answer(200, json!({})),
                "Location",
                "https://upload.example/s",
            ),
        )
        .on("PUT", "upload.example/s", booked("sssssssssss"));
    for _ in 0..PROCESSING_TRIES {
        script.on(
            "GET",
            "/videos",
            answer(200, json!({"items": [{ "id": "sssssssssss", "processingDetails": { "processingStatus": "processing" } }]})),
        );
    }
    let outcome = bench.run(&call, &mut script);
    assert_eq!(
        outcome.released.unwrap().url,
        "https://youtube.com/shorts/sssssssssss"
    );
    assert_eq!(outcome.meta["cover_waits"], true);
    assert!(outcome.meta.get("cover").is_none());
    assert!(script.sent_to("/thumbnails/").is_empty());
}

#[test]
fn a_release_put_out_before_sends_only_what_is_left() {
    let bench = Bench::new();
    let meta =
        json!({ OWN_KEY: { "video": "sssssssssss", "cover_waits": true, "synthetic": true } });
    let call = bench.call("publish", bench.subject(true, meta));
    let mut script = Script::default();
    script
        .on("GET", "/channels", channel(1))
        .on(
            "GET",
            "/videos",
            answer(
                200,
                json!({"items": [{
                    "id": "sssssssssss",
                    "snippet": { "title": "Dawn Chorus" },
                    "status": { "privacyStatus": "private", "publishAt": "2026-12-22T13:00:00Z" },
                    "processingDetails": { "processingStatus": "succeeded" }
                }]}),
            ),
        )
        .on("POST", "/thumbnails/set", answer(200, json!({})));
    let outcome = bench.run(&call, &mut script);
    assert!(script.sent_to("/upload/youtube/v3/videos").is_empty());
    assert!(outcome.meta.get("cover_waits").is_none());
    assert_eq!(outcome.meta["cover"]["file"], "cover.jpg");
    assert_eq!(outcome.meta["synthetic"], true, "what was kept stays kept");
    assert_eq!(outcome.released.unwrap().out_on, None);
}

#[test]
fn an_upload_cut_short_goes_on_where_it_broke_off() {
    let bench = Bench::new();
    let mark = CoverMark::of(Path::new(&bench.path("video.mp4"))).unwrap();
    Journal::open(&bench.space()).started("rel-1", mark, "https://upload.example/old");
    let mut subject = bench.subject(false, json!({}));
    subject["cover"] = Value::Null;
    let call = bench.call("publish", subject);
    let mut script = Script::default();
    script
        .on("GET", "/channels", channel(5))
        .on(
            "PUT",
            "upload.example/old",
            with_header(answer(308, json!({})), "Range", "bytes=0-499"),
        )
        .on("PUT", "upload.example/old", booked("rrrrrrrrrrr"));
    let outcome = bench.run(&call, &mut script);
    assert_eq!(outcome.error, None, "{:?}", outcome.message);
    let last = script.sent.last().unwrap();
    assert!(
        last.headers
            .iter()
            .any(|(name, value)| name == "Content-Range" && value == "bytes 500-999/1000")
    );
    assert!(
        script.sent_to("uploadType=resumable").is_empty(),
        "no second upload opened"
    );
    assert_eq!(bench.ledger().used(), 1);
}

#[test]
fn a_dropped_connection_is_ridden_out() {
    let bench = Bench::new();
    let mut subject = bench.subject(false, json!({}));
    subject["cover"] = Value::Null;
    let call = bench.call("publish", subject);
    let mut script = Script::default();
    script
        .on("GET", "/channels", channel(0))
        .on("GET", "/playlistItems", answer(200, json!({"items": []})))
        .on(
            "POST",
            "/upload/youtube/v3/videos",
            with_header(
                answer(200, json!({})),
                "Location",
                "https://upload.example/s",
            ),
        )
        .fails("PUT", "upload.example/s", "connection reset")
        .on(
            "PUT",
            "upload.example/s",
            with_header(answer(308, json!({})), "Range", "bytes=0-99"),
        )
        .on("PUT", "upload.example/s", booked("ddddddddddd"));
    let outcome = bench.run(&call, &mut script);
    assert_eq!(
        outcome.released.unwrap().url,
        "https://www.youtube.com/watch?v=ddddddddddd"
    );
}

#[test]
fn a_space_never_signed_in_is_told_so() {
    let bench = Bench::new();
    std::fs::remove_file(bench.space().join("token.json")).unwrap();
    let mut script = Script::default();
    let checked = bench.run(&bench.call("check", json!({})), &mut script);
    assert_eq!(checked.error, None);
    assert!(checked.account.is_none());
    assert_eq!(checked.message, None, "kilna says it in its own words");
    let published = bench.run(
        &bench.call("publish", bench.subject(false, json!({}))),
        &mut script,
    );
    assert!(published.error.unwrap().contains("not signed in"));
    assert_eq!(published.stop, Some("signed_out"));
    assert!(script.sent.is_empty());
}

#[test]
fn a_check_names_the_channel_for_one_unit() {
    let bench = Bench::new();
    let mut script = Script::default();
    script.on("GET", "/channels", channel(3));
    let checked = bench.run(&bench.call("check", json!({})), &mut script);
    assert_eq!(
        checked.account.as_deref(),
        Some("Example Channel (@example)")
    );
    assert_eq!(checked.quota.unwrap().used, 1.0);
}

#[test]
fn a_call_from_a_kilna_without_folders_is_refused() {
    let bench = Bench::new();
    let mut call = bench.call("check", json!({}));
    call.folders = None;
    let outcome = bench.run(&call, &mut Script::default());
    assert!(outcome.error.unwrap().contains("older than 0.224"));
}

#[test]
fn a_release_with_no_day_goes_public_now_and_is_out_today() {
    let bench = Bench::new();
    let mut subject = bench.subject(false, json!({}));
    for key in ["date", "time", "at", "cover"] {
        subject[key] = Value::Null;
    }
    let call = bench.call("publish", subject);
    let mut script = Script::default();
    script
        .on("GET", "/channels", channel(0))
        .on("GET", "/playlistItems", answer(200, json!({"items": []})))
        .on(
            "POST",
            "/upload/youtube/v3/videos",
            with_header(
                answer(200, json!({})),
                "Location",
                "https://upload.example/now",
            ),
        )
        .on(
            "PUT",
            "upload.example/now",
            answer(
                200,
                json!({
                    "id": "nnnnnnnnnnn",
                    "snippet": { "title": "Dawn Chorus", "publishedAt": "2026-12-17T12:01:00Z" },
                    "status": { "privacyStatus": "public" }
                }),
            ),
        );
    let outcome = bench.run(&call, &mut script);
    let insert = &script.sent_to("uploadType=resumable")[0];
    let crate::api::Payload::Json(body) = &insert.payload else {
        panic!("json")
    };
    assert_eq!(body["status"]["privacyStatus"], "public");
    assert!(body["status"].get("publishAt").is_none());
    assert_eq!(
        outcome.released.unwrap().out_on.as_deref(),
        Some("2026-12-17")
    );
}

#[test]
fn a_sign_in_google_no_longer_honours_is_said_as_lapsed() {
    let bench = Bench::new();
    let mut token = Token::example();
    token.access = None;
    token.save(&bench.space()).unwrap();
    let mut script = Script::default();
    script.on(
        "POST",
        "oauth2.googleapis.com/token",
        answer(400, json!({"error": "invalid_grant"})),
    );
    let checked = bench.run(&bench.call("check", json!({})), &mut script);
    assert_eq!(checked.error, None);
    assert!(checked.account.is_none());
    assert!(
        checked
            .message
            .unwrap()
            .contains("withdrawn or has run out")
    );
    assert_eq!(bench.ledger().left(), 10_000);
}
