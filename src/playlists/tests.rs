use serde_json::{Value, json};

use super::*;
use crate::api::script::{Script, answer};
use crate::api::{Payload, Response};
use crate::auth::{Client, Token};
use crate::publish::{World, run};
use crate::quota::Ledger;

/// Videos by a letter: `a` is the video of the release `a`.
fn video(letter: char) -> String {
    letter.to_string().repeat(11)
}

fn videos(letters: &str) -> Vec<String> {
    letters.chars().map(video).collect()
}

fn standing(letters: &str) -> Vec<Entry> {
    letters
        .chars()
        .enumerate()
        .map(|(at, letter)| Entry {
            entry: format!("{letter}{at}"),
            video: video(letter),
            title: letter.to_string(),
        })
        .collect()
}

/// The changes from one string of videos to another, and what they come to:
/// a capital letter is a video kilna does not know.
fn brought(now: &str, wanted: &str, order: bool) -> (usize, String) {
    let mut there = standing(now);
    let known = |video: &str| video.starts_with(|ch: char| ch.is_ascii_lowercase());
    let todo = changes(&there, &videos(wanted), &known, order);
    for change in &todo {
        match change {
            Change::Remove { entry, .. } => there.retain(|one| one.entry != *entry),
            Change::Add { video, at } => {
                let at = at.unwrap_or(there.len());
                there.insert(
                    at,
                    Entry {
                        entry: format!("new-{video}"),
                        video: video.clone(),
                        title: String::new(),
                    },
                );
            }
            Change::Move { entry, at, .. } => {
                let from = there.iter().position(|one| one.entry == *entry).unwrap();
                let moved = there.remove(from);
                there.insert(*at, moved);
            }
        }
    }
    let after = there.iter().map(|one| &one.video[..1]).collect();
    (todo.len(), after)
}

#[test]
fn the_fewest_changes_bring_a_playlist_to_its_order() {
    for (now, wanted, count, after) in [
        ("abc", "abc", 0, "abc"),
        ("", "abc", 3, "abc"),
        // One taken to the front is one move, not three.
        ("abcd", "dabc", 1, "dabc"),
        ("abcd", "bcda", 1, "bcda"),
        ("abcde", "edcba", 4, "edcba"),
        // Out, in and moved at once.
        ("abx", "cba", 3, "cba"),
        // What kilna does not know stays by its neighbour.
        ("AabB", "ba", 1, "AbaB"),
        ("AB", "ab", 2, "ABab"),
        // Put in before the first that stands.
        ("Ab", "ab", 1, "Aab"),
    ] {
        let (done, stands) = brought(now, wanted, true);
        assert_eq!(stands, after, "{now} to {wanted}");
        assert_eq!(done, count, "{now} to {wanted}");
    }
}

#[test]
fn with_no_order_asked_for_nothing_is_moved() {
    assert_eq!(brought("cab", "abc", false), (0, "cab".into()));
    // A new one goes after the one before it all the same.
    assert_eq!(brought("cab", "adbc", false), (1, "cadb".into()));
}

#[test]
fn a_second_copy_of_a_video_is_the_owner_s_business() {
    assert_eq!(brought("aba", "ab", true), (0, "aba".into()));
    assert_eq!(brought("aba", "b", true), (2, "b".into()));
}

#[test]
fn asked_twice_a_playlist_is_left_as_it_is() {
    for (now, wanted) in [
        ("AbcaB", "cab"),
        ("zyx", "xyz"),
        ("", "ab"),
        ("dAcBb", "abcd"),
    ] {
        let (_, after) = brought(now, wanted, true);
        assert_eq!(brought(&after, wanted, true).0, 0, "{now} to {wanted}");
    }
}

// ---------------------------------------------------------------------------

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

fn release(letter: char) -> Value {
    json!({ "release": { "id": letter.to_string(),
                         "url": format!("https://youtu.be/{}", video(letter)),
                         "status": "released", "meta": {} },
            "fields": [{ "key": "title", "value": format!("Song {letter}") }],
            "door_links": ["youtube.com/watch?v="], "time_zone": "America/Asuncion" })
}

fn releases(letters: &str) -> Vec<Value> {
    letters.chars().map(release).collect()
}

fn run_with(
    dir: &tempfile::TempDir,
    command: &str,
    subject: Value,
    script: &mut Script,
) -> Outcome {
    let path = |name: &str| dir.path().join(name).to_string_lossy().into_owned();
    let call = serde_json::from_value(json!({
        "command": command,
        "target": "publish",
        "subject": subject,
        "settings": { "client": path("client_secret.json") },
        "folders": { "machine": path("machine"), "space": path("space") },
        "language": "en"
    }))
    .unwrap();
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
    run(&call, &mut world)
}

fn channel() -> Response {
    answer(
        200,
        json!({"items": [{
            "id": Token::example().channel.unwrap_or_else(|| "UCexample".into()),
            "snippet": { "title": "Example Channel" },
            "contentDetails": { "relatedPlaylists": { "uploads": "UUchannel" } },
            "statistics": { "videoCount": "2" }
        }]}),
    )
}

fn listed(id: &str, title: &str, count: usize) -> Value {
    json!({ "id": id, "snippet": { "title": title, "description": "Old words.",
                                   "defaultLanguage": "en" },
            "status": { "privacyStatus": "public" },
            "contentDetails": { "itemCount": count } })
}

fn inside(letters: &str) -> Response {
    let items: Vec<Value> = standing(letters)
        .iter()
        .map(|one| {
            json!({ "id": one.entry, "snippet": { "title": one.title },
                    "contentDetails": { "videoId": one.video } })
        })
        .collect();
    answer(200, json!({ "items": items }))
}

fn refused(status: u16, reason: &str) -> Response {
    answer(
        status,
        json!({"error": {"errors": [{"reason": reason}], "message": reason}}),
    )
}

fn body_of(script: &Script, at: usize) -> Value {
    match &script.sent[at].payload {
        Payload::Json(body) => body.clone(),
        _ => panic!("json"),
    }
}

/// A playlist's videos by their letters.
fn letters(playlist: &ChannelPlaylist) -> String {
    let items = playlist.items.as_ref().unwrap();
    items
        .iter()
        .map(|one| one.url.chars().last().unwrap())
        .collect()
}

#[test]
fn every_playlist_is_read_with_what_is_in_it_and_whose_it_is() {
    let dir = bench();
    let mut script = Script::default();
    script
        .on("GET", "/channels", channel())
        .on(
            "GET",
            "/playlists?",
            answer(
                200,
                json!({"items": [listed("PLnight", "🌌 Night Roads", 2), listed("PLnew", "Deep Work", 0)]}),
            ),
        )
        .on(
            "GET",
            "/channelSections?",
            answer(
                200,
                json!({"items": [
                    { "id": "uploads" },
                    { "id": "row", "contentDetails": { "playlists": ["PLnight", "PLgone"] } }
                ]}),
            ),
        )
        .on("GET", "/playlistItems", inside("aZ"));
    let outcome = run_with(
        &dir,
        "playlists",
        json!({ "releases": releases("ab"),
                "playlists": [{ "id": "pl-1", "title": "Roads at night",
                                "url": "https://youtube.com/playlist?list=PLnight&si=x" },
                              { "id": "pl-2", "title": "Deep Work", "url": null }] }),
        &mut script,
    );

    assert_eq!(outcome.error, None);
    let [night, new] = &outcome.playlists[..] else {
        panic!("two playlists")
    };
    assert_eq!(night.playlist.as_deref(), Some("pl-1"), "by its page");
    assert_eq!(night.url, "https://www.youtube.com/playlist?list=PLnight");
    assert_eq!(
        (night.state, night.description.as_str()),
        ("open", "Old words.")
    );
    let items = night.items.as_ref().unwrap();
    assert_eq!(items[0].release.as_deref(), Some("a"));
    assert_eq!(items[1].release, None, "a video of no release");
    assert_eq!(new.playlist, None, "kilna tells it by its name");
    assert_eq!(new.items.as_ref().unwrap().len(), 0);
    assert_eq!(outcome.prices["add"], 50.0);
    assert_eq!(
        (night.featured, new.featured),
        (Some(true), Some(false)),
        "the front page shows one"
    );
    assert_eq!(outcome.quota.unwrap().used, 4.0, "an empty one is not read");
    assert!(script.sent.iter().all(|one| one.method == "GET"));
}

#[test]
fn a_playlist_is_brought_to_stand_as_kilna_keeps_it() {
    let dir = bench();
    let mut script = Script::default();
    script
        .on("GET", "/channels", channel())
        .on(
            "GET",
            "/playlists?",
            answer(200, json!({"items": [listed("PLnight", "Night Roads", 3)]})),
        )
        .on("PUT", "/playlists?part=snippet", answer(200, json!({})))
        .on("GET", "/playlistItems", inside("axZ"))
        .on("DELETE", "/playlistItems?id=x1", answer(204, json!(null)))
        .on(
            "POST",
            "/playlistItems",
            answer(200, json!({ "id": "b-new" })),
        );
    let outcome = run_with(
        &dir,
        "set_playlists",
        json!({ "releases": releases("abx"),
                "playlists": [{ "playlist": "pl-1", "title": "🌌 Night Roads",
                                "url": "https://www.youtube.com/playlist?list=PLnight",
                                "description": "Slow, after dark.",
                                "items": ["b", "a"], "order": true }] }),
        &mut script,
    );

    assert_eq!(outcome.error, None);
    assert_eq!(outcome.left, []);
    let [night] = &outcome.playlists[..] else {
        panic!("one playlist")
    };
    assert_eq!(night.title, "🌌 Night Roads");
    assert_eq!(letters(night), "baZ");
    assert_eq!(
        body_of(&script, 2)["snippet"],
        json!({ "title": "🌌 Night Roads", "description": "Slow, after dark.",
                "defaultLanguage": "en" }),
        "the language goes back with the words"
    );
    let put = body_of(&script, 5);
    assert_eq!(put["snippet"]["position"], 0);
    assert_eq!(put["snippet"]["resourceId"]["videoId"], video('b'));
    assert_eq!(outcome.quota.unwrap().used, 3.0 + 150.0);
}

#[test]
fn one_the_channel_lacks_is_made_once_and_filled() {
    let dir = bench();
    let mut script = Script::default();
    script
        .on("GET", "/channels", channel())
        .on("GET", "/playlists?", answer(200, json!({"items": []})))
        .on(
            "POST",
            "/playlists?",
            answer(200, json!({ "id": "PLfresh" })),
        )
        // Made a moment ago, it may answer its first video with a conflict.
        .on(
            "POST",
            "/playlistItems",
            refused(409, "SERVICE_UNAVAILABLE"),
        )
        .on(
            "POST",
            "/playlistItems",
            answer(200, json!({ "id": "a-new" })),
        );
    let outcome = run_with(
        &dir,
        "set_playlists",
        json!({ "releases": releases("a"),
                "playlists": [{ "playlist": "pl-1", "title": "First Light", "url": null,
                                "description": "Dawn.", "items": ["a"], "order": true }] }),
        &mut script,
    );

    assert_eq!(outcome.left, []);
    assert_eq!(outcome.playlists[0].playlist.as_deref(), Some("pl-1"));
    assert_eq!(
        outcome.playlists[0].url,
        "https://www.youtube.com/playlist?list=PLfresh"
    );
    assert_eq!(letters(&outcome.playlists[0]), "a");
    let made = body_of(&script, 2);
    assert_eq!(made["snippet"]["description"], "Dawn.");
    assert_eq!(made["status"]["privacyStatus"], "public");
}

#[test]
fn a_video_youtube_will_not_take_is_said_and_the_rest_go_in() {
    let dir = bench();
    let mut script = Script::default();
    script
        .on("GET", "/channels", channel())
        .on(
            "GET",
            "/playlists?",
            answer(200, json!({"items": [listed("PLnight", "Night Roads", 0)]})),
        )
        .on("POST", "/playlistItems", refused(404, "videoNotFound"))
        .on(
            "POST",
            "/playlistItems",
            answer(200, json!({ "id": "b-new" })),
        );
    let outcome = run_with(
        &dir,
        "set_playlists",
        json!({ "releases": releases("ab"),
                "playlists": [{ "playlist": "pl-1", "title": "Night Roads",
                                "items": ["a", "b"], "order": true }] }),
        &mut script,
    );

    assert_eq!(letters(&outcome.playlists[0]), "b");
    assert_eq!(outcome.left[0].release.as_deref(), Some("a"));
    assert_eq!(
        outcome.left[0].why,
        "not put in “Night Roads”: videoNotFound"
    );
    assert_eq!(outcome.stop, None);
}

#[test]
fn one_youtube_sorts_by_itself_is_filled_and_not_moved_about() {
    let dir = bench();
    let mut script = Script::default();
    script
        .on("GET", "/channels", channel())
        .on(
            "GET",
            "/playlists?",
            answer(200, json!({"items": [listed("PLnight", "Night Roads", 2)]})),
        )
        .on("GET", "/playlistItems", inside("ba"))
        .on("POST", "/playlistItems", refused(400, "manualSortRequired"))
        .on(
            "POST",
            "/playlistItems",
            answer(200, json!({ "id": "c-new" })),
        );
    let outcome = run_with(
        &dir,
        "set_playlists",
        json!({ "releases": releases("abc"),
                "playlists": [{ "playlist": "pl-1", "title": "Night Roads",
                                "items": ["c", "a", "b"], "order": true }] }),
        &mut script,
    );

    assert_eq!(letters(&outcome.playlists[0]), "bac");
    assert!(body_of(&script, 4)["snippet"]["position"].is_null());
    assert_eq!(outcome.left.len(), 1);
    assert!(
        outcome.left[0]
            .why
            .contains("sorts this playlist by itself")
    );

    // Nothing to put in: the first move says the same.
    let mut script = Script::default();
    script
        .on("GET", "/channels", channel())
        .on(
            "GET",
            "/playlists?",
            answer(200, json!({"items": [listed("PLnight", "Night Roads", 2)]})),
        )
        .on("GET", "/playlistItems", inside("ba"))
        .on("PUT", "/playlistItems", refused(400, "manualSortRequired"));
    let outcome = run_with(
        &dir,
        "set_playlists",
        json!({ "releases": releases("ab"),
                "playlists": [{ "playlist": "pl-1", "title": "Night Roads",
                                "items": ["a", "b"], "order": true }] }),
        &mut script,
    );
    assert_eq!(letters(&outcome.playlists[0]), "ba");
    assert_eq!(outcome.left.len(), 1);
}

#[test]
fn a_day_that_runs_out_keeps_what_was_done_and_says_what_was_not() {
    let dir = bench();
    // Enough for two changes of five.
    Ledger::open_on(&dir.path().join("machine"), 10_000, "2026-12-17").spend(10_000 - 110);
    let mut script = Script::default();
    script
        .on("GET", "/channels", channel())
        .on(
            "GET",
            "/playlists?",
            answer(
                200,
                json!({"items": [listed("PLnight", "Night Roads", 0), listed("PLwork", "Deep Work", 0)]}),
            ),
        )
        .on("POST", "/playlistItems", answer(200, json!({ "id": "1" })))
        .on("POST", "/playlistItems", answer(200, json!({ "id": "2" })));
    let outcome = run_with(
        &dir,
        "set_playlists",
        json!({ "releases": releases("abc"),
                "playlists": [
                    { "playlist": "pl-1", "title": "Night Roads", "items": ["a", "b", "c"] },
                    { "playlist": "pl-2", "title": "Deep Work", "items": ["a", "b"] }] }),
        &mut script,
    );

    assert_eq!(outcome.error, None, "what was done is kept");
    assert_eq!(outcome.stop, Some("quota"));
    assert_eq!(outcome.playlists.len(), 1);
    assert_eq!(letters(&outcome.playlists[0]), "ab");
    let left: Vec<&str> = outcome.left.iter().map(|one| one.title.as_str()).collect();
    assert_eq!(left, ["Night Roads", "Deep Work"]);
}

#[test]
fn a_page_that_leads_nowhere_makes_no_second_playlist() {
    let dir = bench();
    let mut script = Script::default();
    script.on("GET", "/channels", channel()).on(
        "GET",
        "/playlists?",
        answer(200, json!({"items": []})),
    );
    let outcome = run_with(
        &dir,
        "set_playlists",
        json!({ "releases": releases("a"),
                "playlists": [{ "playlist": "pl-1", "title": "Night Roads", "items": ["a"],
                                "url": "https://www.youtube.com/playlist?list=PLgone" }] }),
        &mut script,
    );
    assert!(outcome.playlists.is_empty());
    assert!(outcome.left[0].why.contains("no such playlist any more"));
}
