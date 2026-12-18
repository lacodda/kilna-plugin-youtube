use serde_json::{Value, json};

use crate::api::Payload;
use crate::api::script::{Script, answer};
use crate::auth::{Client, Token};
use crate::protocol::{Invocation, Outcome};
use crate::publish::{World, run};
use crate::youtube::Thread;

const SEEN: &str = "aaaaaaaaaaa";
const GONE: &str = "bbbbbbbbbbb";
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

fn releases() -> Value {
    let release = |id: &str, title: &str, url: &str| {
        json!({ "release": { "id": id, "url": url, "status": "released", "meta": {} },
                "fields": [{ "key": "title", "value": title }],
                "door_links": ["youtube.com/watch?v="], "date": "2026-12-03",
                "time_zone": "America/Asuncion" })
    };
    json!([
        release("r1", "Dawn", &format!("https://youtu.be/{SEEN}")),
        release(
            "r2",
            "Dusk",
            &format!("https://www.youtube.com/watch?v={GONE}")
        ),
    ])
}

type Pages = Result<Vec<Thread>, String>;

fn run_with(call: &Invocation, script: &mut Script, pages: &dyn Fn(&[String]) -> Pages) -> Outcome {
    let comment_pages = |_: &str, videos: &[String], each: &dyn Fn(usize)| {
        let read = pages(videos)?;
        each(videos.len());
        Ok(read)
    };
    let mut world = World {
        transport: script,
        pause: &|_| {},
        open: &|_| Ok(()),
        tell: &|_, _| {},
        pages: &|_, _, _| Err("no yt-dlp here".to_owned()),
        comment_pages: &comment_pages,
        now: "2026-12-17T12:00:00Z".parse().unwrap(),
        quota_day: "2026-12-17".to_owned(),
    };
    run(call, &mut world)
}

fn no_pages(_: &[String]) -> Pages {
    Err("no yt-dlp here".to_owned())
}

fn channel() -> crate::api::Response {
    answer(
        200,
        json!({"items": [{
            "id": CHANNEL,
            "snippet": { "title": "Example Channel", "publishedAt": "2015-03-02T10:00:00Z" },
            "contentDetails": { "relatedPlaylists": { "uploads": "UUchannel" } },
            "statistics": { "videoCount": "2" }
        }]}),
    )
}

/// A comment resource, written by `by` at `at`.
fn comment(by: &str, text: &str, at: &str) -> Value {
    json!({ "snippet": {
        "authorDisplayName": format!("@{by}"),
        "authorChannelId": { "value": by },
        "textDisplay": text, "textOriginal": text, "publishedAt": at
    } })
}

/// A thread under `video`: its first comment, and the replies that came
/// with it out of `total`.
fn thread(id: &str, video: &str, first: Value, replies: Vec<Value>, total: u64) -> Value {
    json!({ "id": id, "snippet": {
        "videoId": video, "totalReplyCount": total, "topLevelComment": first
    }, "replies": { "comments": replies } })
}

fn by_id<'a>(outcome: &'a Outcome, id: &str) -> Option<&'a crate::protocol::Heard> {
    outcome.comments.iter().find(|one| one.id == id)
}

#[test]
fn comments_reads_back_to_the_day_and_looks_again_at_the_waiting() {
    let dir = bench();
    let subject = json!({ "releases": releases(), "since": "2026-12-10", "open": ["Tw"] });
    let mut script = Script::default();
    script
        .on("GET", "/channels", channel())
        .on(
            "GET",
            "/commentThreads?part=snippet%2Creplies&allThreadsRelatedToChannelId=UCchannel",
            answer(
                200,
                json!({ "nextPageToken": "p2", "items": [
                    thread("T1", SEEN, comment("ann", "Love it", "2026-12-15T09:00:00Z"), vec![], 0),
                    thread("T2", GONE, comment("bob", "Again!", "2026-12-12T09:00:00Z"),
                        vec![comment(CHANNEL, "Thank you, Bob", "2026-12-12T10:00:00Z")], 1),
                    thread("T3", SEEN, comment(CHANNEL, "Our own words", "2026-12-11T09:00:00Z"), vec![], 0),
                    thread("T4", SEEN, comment("cy", "So many answers", "2026-12-11T08:00:00Z"),
                        vec![comment("dee", "Agreed", "2026-12-11T09:00:00Z")], 7),
                    thread("Told", SEEN, comment("eve", "Old one", "2026-12-01T09:00:00Z"), vec![], 0)
                ] }),
            ),
        )
        .on(
            "GET",
            "pageToken=p2",
            answer(
                200,
                json!({ "nextPageToken": "p3", "items": [
                    thread("Tolder", SEEN, comment("fay", "Older", "2026-11-20T09:00:00Z"), vec![], 0)
                ] }),
            ),
        )
        .on(
            "GET",
            "/commentThreads?part=snippet%2Creplies&id=Tw",
            answer(
                200,
                json!({ "items": [
                    thread("Tw", "ccccccccccc", comment("gil", "Waiting", "2026-11-02T09:00:00Z"),
                        vec![comment(CHANNEL, "Sorry for the wait", "2026-12-16T09:00:00Z")], 1)
                ] }),
            ),
        )
        .on(
            "GET",
            "/comments?part=snippet&parentId=T4",
            answer(
                200,
                json!({ "items": [
                    comment(CHANNEL, "First answer", "2026-12-11T10:00:00Z"),
                    comment(CHANNEL, "Second answer", "2026-12-12T10:00:00Z"),
                    comment("dee", "Agreed", "2026-12-11T09:00:00Z")
                ] }),
            ),
        );
    let outcome = run_with(&call(&dir, "comments", subject), &mut script, &no_pages);

    assert_eq!(outcome.error, None);
    let ids: Vec<&str> = outcome.comments.iter().map(|one| one.id.as_str()).collect();
    assert_eq!(
        ids,
        ["T1", "T2", "T4", "Tw"],
        "the channel's own and the older are not handed"
    );
    let ann = by_id(&outcome, "T1").unwrap();
    assert_eq!(ann.release.as_deref(), Some("r1"));
    assert_eq!(
        ann.channel.as_deref(),
        Some("Example Channel"),
        "filed under the channel's name"
    );
    assert!(!ann.rough, "YouTube's own record of its day");
    assert_eq!(ann.author.as_deref(), Some("@ann"));
    assert_eq!(ann.at.as_deref(), Some("2026-12-15T09:00:00Z"));
    assert_eq!(
        ann.url.as_deref(),
        Some("https://www.youtube.com/watch?v=aaaaaaaaaaa&lc=T1")
    );
    assert_eq!(ann.reply, None);
    assert_eq!(
        by_id(&outcome, "T2").unwrap().release.as_deref(),
        Some("r2")
    );
    assert_eq!(
        by_id(&outcome, "T2").unwrap().reply.as_deref(),
        Some("Thank you, Bob")
    );
    assert_eq!(
        by_id(&outcome, "T4").unwrap().reply.as_deref(),
        Some("Second answer"),
        "the channel's latest, among the replies that did not come with it"
    );
    let waiting = by_id(&outcome, "Tw").unwrap();
    assert_eq!(waiting.release, None, "under a video kilna did not hand");
    assert_eq!(waiting.reply.as_deref(), Some("Sorry for the wait"));
    assert_eq!(
        outcome.message.as_deref(),
        Some("Read 4 comments, 3 of them answered by the channel.")
    );
    assert_eq!(
        outcome.quota.unwrap().used,
        5.0,
        "the channel, two pages, the waiting, one thread's replies"
    );
    assert!(script.sent.iter().all(|one| one.method == "GET"));
}

#[test]
fn a_first_read_goes_through_the_whole_channel() {
    let dir = bench();
    let subject = json!({ "releases": releases(), "open": [] });
    let mut script = Script::default();
    script
        .on("GET", "/channels", channel())
        .on(
            "GET",
            "/commentThreads",
            answer(
                200,
                json!({ "nextPageToken": "p2", "items": [
                    thread("T1", SEEN, comment("ann", "New", "2026-12-15T09:00:00Z"), vec![], 0)
                ] }),
            ),
        )
        .on(
            "GET",
            "pageToken=p2",
            answer(
                200,
                json!({ "items": [
                    thread("T0", SEEN, comment("bob", "From the start", "2016-01-01T09:00:00Z"), vec![], 0)
                ] }),
            ),
        );
    let outcome = run_with(&call(&dir, "comments", subject), &mut script, &no_pages);

    assert_eq!(outcome.error, None);
    assert_eq!(outcome.comments.len(), 2);
    assert_eq!(script.sent.len(), 3);
}

#[test]
fn with_the_api_refused_the_comments_are_read_from_the_pages() {
    let dir = bench();
    std::fs::remove_file(dir.path().join("space").join("token.json")).unwrap();
    let subject = json!({ "releases": releases(), "since": "2026-12-10", "open": ["Tw"] });
    let page = |id: &str, by_channel: bool, at: &str, answer: Option<&str>| Thread {
        id: id.to_owned(),
        video: Some(SEEN.to_owned()),
        author: Some("@someone".to_owned()),
        by_channel,
        body: format!("words of {id}"),
        at: Some(at.to_owned()),
        answer: answer.map(str::to_owned),
        more: false,
        channel: Some("Example Channel".to_owned()),
        rough: true,
    };
    let read = |videos: &[String]| -> Pages {
        assert_eq!(videos, [SEEN.to_owned(), GONE.to_owned()]);
        Ok(vec![
            page("T1", false, "2026-12-15T00:00:00Z", None),
            page("T3", true, "2026-12-15T00:00:00Z", None),
            page("Told", false, "2026-12-01T00:00:00Z", None),
            page("Tw", false, "2026-11-01T00:00:00Z", Some("Answered there")),
        ])
    };
    let mut script = Script::default();
    let outcome = run_with(&call(&dir, "comments", subject), &mut script, &read);

    assert_eq!(outcome.error, None);
    assert_eq!(outcome.stop, None);
    let ids: Vec<&str> = outcome.comments.iter().map(|one| one.id.as_str()).collect();
    assert_eq!(ids, ["T1", "Tw"], "since the day, and the waiting");
    assert_eq!(
        by_id(&outcome, "Tw").unwrap().reply.as_deref(),
        Some("Answered there")
    );
    assert!(by_id(&outcome, "T1").unwrap().rough);
    assert_eq!(
        by_id(&outcome, "T1").unwrap().channel.as_deref(),
        Some("Example Channel")
    );
    assert!(
        outcome
            .message
            .unwrap()
            .contains("read from the pages of the space's videos"),
    );
    assert!(script.sent.is_empty());
}

#[test]
fn with_no_yt_dlp_a_refusal_stops_the_read_as_it_is() {
    let dir = bench();
    std::fs::remove_file(dir.path().join("space").join("token.json")).unwrap();
    let subject = json!({ "releases": releases(), "open": [] });
    let outcome = run_with(
        &call(&dir, "comments", subject),
        &mut Script::default(),
        &no_pages,
    );

    assert_eq!(outcome.stop, Some("signed_out"));
    assert!(outcome.comments.is_empty());
}

#[test]
fn reply_posts_the_answer_under_its_thread_as_the_channel() {
    let dir = bench();
    let subject = json!({
        "comment": { "id": "T1", "url": "https://www.youtube.com/watch?v=aaaaaaaaaaa&lc=T1",
                     "body": "Love it" },
        "text": "  Thank you!  "
    });
    let mut script = Script::default();
    script.on("GET", "/channels", channel()).on(
        "POST",
        "/comments?part=snippet",
        answer(200, json!({ "id": "T1.R9" })),
    );
    let outcome = run_with(&call(&dir, "reply", subject), &mut script, &no_pages);

    assert_eq!(outcome.error, None);
    let posted = outcome.posted.unwrap();
    assert_eq!(posted.id, "T1.R9");
    assert_eq!(
        posted.url.as_deref(),
        Some("https://www.youtube.com/watch?v=aaaaaaaaaaa&lc=T1")
    );
    let Payload::Json(body) = &script.sent_to("/comments")[0].payload else {
        panic!("the answer goes as JSON");
    };
    assert_eq!(
        body,
        &json!({ "snippet": { "parentId": "T1", "textOriginal": "Thank you!" } })
    );
    assert_eq!(
        outcome.quota.unwrap().used,
        51.0,
        "the channel and the post"
    );
}

#[test]
fn reply_with_nothing_to_say_asks_nothing() {
    let dir = bench();
    let subject = json!({ "comment": { "id": "T1" }, "text": "   " });
    let mut script = Script::default();
    let outcome = run_with(&call(&dir, "reply", subject), &mut script, &no_pages);

    assert_eq!(
        outcome.error.as_deref(),
        Some("The answer is empty: write it first.")
    );
    assert!(script.sent.is_empty());
}
