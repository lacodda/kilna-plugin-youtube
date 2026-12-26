//! The YouTube Data API calls the plugin makes, each with its cost - and
//! the one YouTube Analytics report it reads, which counts against a quota
//! of its own.

use std::collections::{BTreeMap, HashSet};
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::time::Duration;

use serde_json::Value;

use crate::api::{Api, Failure, Payload, Request};
use crate::quota::cost;
use crate::text;

/// The channel a space is signed in to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Channel {
    pub id: String,
    pub title: String,
    pub handle: Option<String>,
    /// The playlist every upload of the channel is in.
    pub uploads: Option<String>,
    pub videos: u32,
    /// The day the channel was made, `YYYY-MM-DD`: where its numbers begin.
    pub since: Option<String>,
}

impl Channel {
    /// The channel as a person reads it.
    pub fn account(&self) -> String {
        match &self.handle {
            Some(handle) => format!("{} ({handle})", self.title),
            None => self.title.clone(),
        }
    }
}

/// The channel behind the sign-in: one unit, the check every run starts
/// with, so that a day already spent stops a run before it sends anything.
pub fn mine(api: &mut Api) -> Result<Option<Channel>, Failure> {
    let body = api.get(
        "channels",
        &[
            ("part", "snippet,contentDetails,statistics"),
            ("mine", "true"),
        ],
        cost::READ,
    )?;
    Ok(body["items"]
        .as_array()
        .and_then(|items| items.first())
        .map(|item| Channel {
            id: item["id"].as_str().unwrap_or_default().to_owned(),
            title: item["snippet"]["title"]
                .as_str()
                .unwrap_or_default()
                .trim()
                .to_owned(),
            handle: item["snippet"]["customUrl"]
                .as_str()
                .filter(|handle| !handle.is_empty())
                .map(str::to_owned),
            uploads: item["contentDetails"]["relatedPlaylists"]["uploads"]
                .as_str()
                .map(str::to_owned),
            videos: item["statistics"]["videoCount"]
                .as_str()
                .and_then(|count| count.parse().ok())
                .unwrap_or(0),
            since: item["snippet"]["publishedAt"]
                .as_str()
                .and_then(|at| at.get(..10))
                .map(str::to_owned),
        }))
}

/// A video of the channel, as far as the plugin reads it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Video {
    pub id: String,
    pub title: String,
    pub privacy: Option<String>,
    pub publish_at: Option<String>,
    pub published: Option<String>,
    pub processing: Option<String>,
}

impl Video {
    fn read(item: &Value) -> Self {
        Self {
            id: item["id"].as_str().unwrap_or_default().to_owned(),
            title: item["snippet"]["title"]
                .as_str()
                .unwrap_or_default()
                .to_owned(),
            privacy: item["status"]["privacyStatus"].as_str().map(str::to_owned),
            publish_at: item["status"]["publishAt"].as_str().map(str::to_owned),
            published: item["snippet"]["publishedAt"].as_str().map(str::to_owned),
            processing: item["processingDetails"]["processingStatus"]
                .as_str()
                .map(str::to_owned),
        }
    }

    pub fn is_public(&self) -> bool {
        self.privacy.as_deref() == Some("public")
    }

    /// Whether YouTube is done with it, one way or the other.
    pub fn processed(&self) -> Option<bool> {
        match self.processing.as_deref() {
            Some("succeeded") => Some(true),
            Some("failed" | "terminated") => Some(false),
            _ => None,
        }
    }
}

const PAGE: usize = 50;

/// What listing every upload of a channel of `videos` costs: a page of the
/// uploads playlist and a page of their states per fifty.
pub fn listing_cost(videos: u32) -> u32 {
    let pages = (videos as usize).div_ceil(PAGE).max(1) as u32;
    pages * 2 * cost::READ
}

/// Every video of the channel with its title and state.
pub fn uploads(api: &mut Api, playlist: &str) -> Result<Vec<Video>, Failure> {
    let mut videos: Vec<Video> = Vec::new();
    let mut token = String::new();
    loop {
        let mut query = vec![
            ("part", "snippet,contentDetails"),
            ("playlistId", playlist),
            ("maxResults", "50"),
        ];
        if !token.is_empty() {
            query.push(("pageToken", token.as_str()));
        }
        let page = api.get("playlistItems", &query, cost::READ)?;
        for item in page["items"].as_array().into_iter().flatten() {
            let id = item["contentDetails"]["videoId"]
                .as_str()
                .unwrap_or_default();
            // Paging may hand a video twice; a deleted one keeps a stub.
            if id.is_empty() || videos.iter().any(|one| one.id == id) {
                continue;
            }
            videos.push(Video {
                id: id.to_owned(),
                title: item["snippet"]["title"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned(),
                published: item["contentDetails"]["videoPublishedAt"]
                    .as_str()
                    .map(str::to_owned),
                ..Video::default()
            });
        }
        match page["nextPageToken"].as_str() {
            Some(next) if !next.is_empty() => token = next.to_owned(),
            _ => break,
        }
    }
    for chunk in videos.chunks_mut(PAGE) {
        let ids: Vec<&str> = chunk.iter().map(|one| one.id.as_str()).collect();
        let joined = ids.join(",");
        let page = api.get("videos", &[("part", "status"), ("id", &joined)], cost::READ)?;
        for item in page["items"].as_array().into_iter().flatten() {
            if let Some(one) = chunk
                .iter_mut()
                .find(|one| item["id"].as_str() == Some(&one.id))
            {
                one.privacy = item["status"]["privacyStatus"].as_str().map(str::to_owned);
                one.publish_at = item["status"]["publishAt"].as_str().map(str::to_owned);
            }
        }
    }
    Ok(videos)
}

/// What everyone sees of a video: its views, likes and comments. A count
/// YouTube does not say - likes hidden, comments turned off - is none, never
/// nought.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    pub views: Option<u64>,
    pub likes: Option<u64>,
    pub comments: Option<u64>,
}

/// Who can see a video, as YouTube says it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct State {
    /// `public`, `unlisted` or `private`.
    pub privacy: Option<String>,
    /// When a private one goes public.
    pub publish_at: Option<String>,
    /// Why YouTube turned it down, when it did: `copyright`, `claim`…
    pub rejected: Option<String>,
}

impl State {
    fn read(status: &Value) -> Self {
        Self {
            privacy: status["privacyStatus"].as_str().map(str::to_owned),
            publish_at: status["publishAt"].as_str().map(str::to_owned),
            rejected: (status["uploadStatus"].as_str() == Some("rejected")).then(|| {
                status["rejectionReason"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned()
            }),
        }
    }
}

/// Who can see these videos, by id: one unit a page of fifty. A video
/// YouTube does not answer for is not there.
pub fn states(api: &mut Api, ids: &[String]) -> Result<BTreeMap<String, State>, Failure> {
    let mut found = BTreeMap::new();
    for chunk in ids.chunks(PAGE) {
        let joined = chunk.join(",");
        let page = api.get("videos", &[("part", "status"), ("id", &joined)], cost::READ)?;
        for item in page["items"].as_array().into_iter().flatten() {
            if let Some(id) = item["id"].as_str() {
                found.insert(id.to_owned(), State::read(&item["status"]));
            }
        }
    }
    Ok(found)
}

/// A video's status whole, and whose it is.
#[derive(Debug, Clone)]
pub struct Status {
    pub channel: String,
    pub state: State,
    pub status: Value,
}

/// One video's status, when YouTube answers for it.
pub fn status_of(api: &mut Api, id: &str) -> Result<Option<Status>, Failure> {
    let page = api.get(
        "videos",
        &[("part", "snippet,status"), ("id", id)],
        cost::READ,
    )?;
    Ok(page["items"]
        .as_array()
        .and_then(|items| items.first())
        .map(|item| Status {
            channel: item["snippet"]["channelId"]
                .as_str()
                .unwrap_or_default()
                .to_owned(),
            state: State::read(&item["status"]),
            status: item["status"].clone(),
        }))
}

/// What of a video's status an update may set: sent back as it stood,
/// because YouTube resets what an update of the part leaves out.
const KEPT_STATUS: [&str; 4] = [
    "license",
    "embeddable",
    "publicStatsViewable",
    "selfDeclaredMadeForKids",
];

/// Open a video to everyone, leave it by link or close it: `privacy` as
/// YouTube names it. A moment it was booked for goes with the change. How
/// it stands after, as YouTube answers.
pub fn set_privacy(
    api: &mut Api,
    id: &str,
    status: &Value,
    privacy: &str,
    synthetic: bool,
) -> Result<State, Failure> {
    let mut next = serde_json::Map::new();
    next.insert("privacyStatus".to_owned(), privacy.into());
    next.insert("containsSyntheticMedia".to_owned(), synthetic.into());
    for key in KEPT_STATUS {
        if let Some(value) = status.get(key).filter(|value| !value.is_null()) {
            next.insert(key.to_owned(), value.clone());
        }
    }
    let answer = api.put(
        "videos",
        &[("part", "status")],
        serde_json::json!({ "id": id, "status": next }),
        cost::WRITE,
    )?;
    Ok(State::read(&answer["status"]))
}

/// What reading the counts of `videos` videos costs: a page of fifty, one
/// unit each.
pub fn counts_cost(videos: usize) -> u32 {
    u32::try_from(videos.div_ceil(PAGE)).unwrap_or(u32::MAX) * cost::READ
}

/// What everyone sees of a video, and who everyone is.
pub type Seen = (Counts, State);

/// The counts of these videos and who can see them, by id: one unit a page
/// of fifty. A video YouTube does not answer for - removed, or hidden from
/// this account - is not there.
pub fn counts(api: &mut Api, ids: &[String]) -> Result<BTreeMap<String, Seen>, Failure> {
    let mut found = BTreeMap::new();
    for chunk in ids.chunks(PAGE) {
        let joined = chunk.join(",");
        let page = api.get(
            "videos",
            &[("part", "statistics,status"), ("id", &joined)],
            cost::READ,
        )?;
        for item in page["items"].as_array().into_iter().flatten() {
            let Some(id) = item["id"].as_str() else {
                continue;
            };
            let count =
                |key: &str| -> Option<u64> { item["statistics"][key].as_str()?.parse().ok() };
            found.insert(
                id.to_owned(),
                (
                    Counts {
                        views: count("viewCount"),
                        likes: count("likeCount"),
                        comments: count("commentCount"),
                    },
                    State::read(&item["status"]),
                ),
            );
        }
    }
    Ok(found)
}

/// How a video was watched, as YouTube Analytics says it over its whole
/// life: what only the channel's owner sees.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Watched {
    pub minutes: Option<f64>,
    pub average_seconds: Option<f64>,
    pub average_percent: Option<f64>,
    pub subscribers: Option<f64>,
}

const ANALYTICS: &str = "https://youtubeanalytics.googleapis.com/v2/reports";
/// The most videos one report of YouTube Analytics answers for.
const ANALYTICS_PAGE: usize = 200;

/// How these videos of the space's channel were watched from `since` to
/// `until`, both `YYYY-MM-DD` on Pacific time, by id. YouTube Analytics
/// keeps a quota of its own: nothing is counted against the day's units.
pub fn watched(
    api: &mut Api,
    ids: &[String],
    since: &str,
    until: &str,
) -> Result<BTreeMap<String, Watched>, Failure> {
    let mut found = BTreeMap::new();
    for chunk in ids.chunks(ANALYTICS_PAGE) {
        let filter = format!("video=={}", chunk.join(","));
        let max = chunk.len().to_string();
        let url = crate::api::with_query(
            ANALYTICS,
            &[
                ("ids", "channel==MINE"),
                ("startDate", since),
                ("endDate", until),
                (
                    "metrics",
                    "estimatedMinutesWatched,averageViewDuration,averageViewPercentage,subscribersGained",
                ),
                ("dimensions", "video"),
                ("filters", &filter),
                ("sort", "-estimatedMinutesWatched"),
                ("maxResults", &max),
            ],
        );
        let answer = api.signed(Request::new("GET", url))?;
        if answer.status >= 400 {
            return Err(Failure::of(&answer));
        }
        let body = answer.json();
        let names: Vec<&str> = body["columnHeaders"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|header| header["name"].as_str().unwrap_or_default())
            .collect();
        let at = |name: &str| names.iter().position(|one| *one == name);
        for row in body["rows"].as_array().into_iter().flatten() {
            let cell = |name: &str| at(name).and_then(|index| row.get(index));
            let Some(id) = cell("video").and_then(Value::as_str) else {
                continue;
            };
            let number = |name: &str| cell(name).and_then(Value::as_f64);
            found.insert(
                id.to_owned(),
                Watched {
                    minutes: number("estimatedMinutesWatched"),
                    average_seconds: number("averageViewDuration"),
                    average_percent: number("averageViewPercentage"),
                    subscribers: number("subscribersGained"),
                },
            );
        }
    }
    Ok(found)
}

/// The videos of the channel a release's title names.
pub fn titled<'a>(videos: &'a [Video], title: &str) -> Vec<&'a Video> {
    let key = text::title_key(title);
    videos
        .iter()
        .filter(|one| text::title_key(&one.title) == key)
        .collect()
}

/// One video, when it is still there.
pub fn video(api: &mut Api, id: &str) -> Result<Option<Video>, Failure> {
    let page = api.get(
        "videos",
        &[("part", "snippet,status,processingDetails"), ("id", id)],
        cost::READ,
    )?;
    Ok(page["items"]
        .as_array()
        .and_then(|items| items.first())
        .map(Video::read))
}

/// Ask until YouTube is done with a video, `tries` times `every` apart; the
/// video as it stood last.
pub fn wait_processed(
    api: &mut Api,
    id: &str,
    tries: u32,
    every: Duration,
) -> Result<Option<Video>, Failure> {
    for attempt in 0..tries {
        if attempt > 0 {
            api.pause(every);
        }
        let Some(found) = video(api, id)? else {
            return Ok(None);
        };
        if found.processed().is_some() || attempt + 1 == tries {
            return Ok(Some(found));
        }
    }
    Ok(None)
}

/// How much of a file goes in one request of a resumable upload: a
/// multiple of 256 KiB, as YouTube asks.
pub const CHUNK: u64 = 8 * 1024 * 1024;

fn media_type(file: &Path) -> &'static str {
    match file
        .extension()
        .map(|one| one.to_string_lossy().to_lowercase())
        .as_deref()
    {
        Some("mp4" | "m4v") => "video/mp4",
        Some("mov") => "video/quicktime",
        Some("webm") => "video/webm",
        Some("mkv") => "video/x-matroska",
        Some("avi") => "video/x-msvideo",
        _ => "application/octet-stream",
    }
}

/// How far a resumable upload got, from its `Range` answer: the next byte
/// to send.
fn next_byte(range: Option<&str>) -> u64 {
    range
        .and_then(|range| range.rsplit('-').next())
        .and_then(|last| last.trim().parse::<u64>().ok())
        .map_or(0, |last| last + 1)
}

/// Where a resumable upload stands, as YouTube says it.
enum Stands {
    At(u64),
    Done(Video),
    Gone,
}

/// What happened to a resumable upload.
pub enum Upload {
    Done(Video),
    /// The session YouTube held is gone: a new one is needed.
    Expired,
}

/// Open a resumable upload of `file` with what `videos.insert` is sent: the
/// call that takes one of the day's uploads. Its address.
pub fn open_upload(api: &mut Api, file: &Path, size: u64, body: Value) -> Result<String, Failure> {
    let url = Api::upload_url(
        "videos",
        &[
            ("uploadType", "resumable"),
            ("part", "snippet,status,paidProductPlacementDetails"),
        ],
    );
    let request = Request::new("POST", url)
        .header("X-Upload-Content-Length", size.to_string())
        .header("X-Upload-Content-Type", media_type(file))
        .payload(Payload::Json(body));
    let answer = api.open_upload(request)?;
    answer
        .header("Location")
        .map(str::to_owned)
        .ok_or_else(|| Failure::Refused {
            status: answer.status,
            reason: "noSession".to_owned(),
            message: "YouTube opened no upload".to_owned(),
        })
}

/// Send `file` to an open upload - from its start when it was opened a
/// moment ago, else from where YouTube says it holds it - riding out a
/// dropped connection or a busy server.
pub fn send_file(
    api: &mut Api,
    session: &str,
    file: &Path,
    size: u64,
    fresh: bool,
    progress: &dyn Fn(f64),
) -> Result<Upload, Failure> {
    let kind = media_type(file);
    let mut reader =
        std::fs::File::open(file).map_err(|cause| Failure::Local(cause.to_string()))?;
    let ask = |api: &mut Api| -> Result<Stands, Failure> {
        let request = Request::new("PUT", session)
            .header("Content-Range", format!("bytes */{size}"))
            .payload(Payload::Bytes {
                data: Vec::new(),
                kind: kind.to_owned(),
            });
        let answer = api.signed(request)?;
        match answer.status {
            308 => Ok(Stands::At(next_byte(answer.header("Range")))),
            200 | 201 => Ok(Stands::Done(Video::read(&answer.json()))),
            404 | 410 => Ok(Stands::Gone),
            _ => Err(Failure::of(&answer)),
        }
    };
    let mut at = if fresh {
        0
    } else {
        match ask(api)? {
            Stands::At(at) => at,
            Stands::Done(video) => return Ok(Upload::Done(video)),
            Stands::Gone => return Ok(Upload::Expired),
        }
    };
    let mut failures = 0u32;
    loop {
        progress(at as f64 / size.max(1) as f64);
        let end = (at + CHUNK).min(size);
        let mut data = vec![0u8; (end - at) as usize];
        reader
            .seek(SeekFrom::Start(at))
            .and_then(|_| reader.read_exact(&mut data))
            .map_err(|cause| Failure::Local(cause.to_string()))?;
        let request = Request::new("PUT", session)
            .header("Content-Range", format!("bytes {at}-{}/{size}", end - 1))
            .payload(Payload::Bytes {
                data,
                kind: kind.to_owned(),
            });
        let sent = api.signed(request);
        let broke = match &sent {
            Ok(answer) => answer.status >= 500,
            Err(Failure::Network(_)) => true,
            Err(_) => false,
        };
        if broke {
            failures += 1;
            if failures > 6 {
                return match sent {
                    Ok(answer) => Err(Failure::of_upload(&answer)),
                    Err(failure) => Err(failure),
                };
            }
            api.pause(Duration::from_secs(2u64.pow(failures.min(6))));
            at = match ask(api)? {
                Stands::At(at) => at,
                Stands::Done(video) => return Ok(Upload::Done(video)),
                Stands::Gone => return Ok(Upload::Expired),
            };
            continue;
        }
        let answer = sent?;
        match answer.status {
            200 | 201 => {
                progress(1.0);
                return Ok(Upload::Done(Video::read(&answer.json())));
            }
            308 => {
                failures = 0;
                at = next_byte(answer.header("Range"));
            }
            404 | 410 => return Ok(Upload::Expired),
            _ => {
                let failure = Failure::of_upload(&answer);
                if let Failure::Quota(count) = failure {
                    api.ledger.exhausted(count);
                }
                return Err(failure);
            }
        }
    }
}

/// Put a cover on a video.
pub fn set_cover(api: &mut Api, id: &str, bytes: Vec<u8>, kind: &str) -> Result<(), Failure> {
    let url = Api::upload_url(
        "thumbnails/set",
        &[("videoId", id), ("uploadType", "media")],
    );
    let request = Request::new("POST", url).payload(Payload::Bytes {
        data: bytes,
        kind: kind.to_owned(),
    });
    api.call(request, cost::WRITE).map(|_| ())
}

/// A playlist of the channel.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Listed {
    pub id: String,
    pub title: String,
    pub description: String,
    /// `public`, `unlisted` or `private`.
    pub privacy: Option<String>,
    /// The language its words are in, when the owner said one.
    pub language: Option<String>,
    /// How many videos are in it.
    pub count: u32,
}

/// The channel's playlists. The ones YouTube makes for every channel -
/// uploads, likes - are not among them.
pub fn playlists(api: &mut Api) -> Result<Vec<Listed>, Failure> {
    let mut found: Vec<Listed> = Vec::new();
    let mut token = String::new();
    loop {
        let mut query = vec![
            ("part", "snippet,status,contentDetails"),
            ("mine", "true"),
            ("maxResults", "50"),
        ];
        if !token.is_empty() {
            query.push(("pageToken", token.as_str()));
        }
        let page = api.get("playlists", &query, cost::READ)?;
        for item in page["items"].as_array().into_iter().flatten() {
            let snippet = &item["snippet"];
            let (Some(title), Some(id)) = (snippet["title"].as_str(), item["id"].as_str()) else {
                continue;
            };
            if found.iter().any(|one| one.id == id) {
                continue;
            }
            found.push(Listed {
                id: id.to_owned(),
                title: title.to_owned(),
                description: snippet["description"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned(),
                privacy: item["status"]["privacyStatus"].as_str().map(str::to_owned),
                language: snippet["defaultLanguage"].as_str().map(str::to_owned),
                count: item["contentDetails"]["itemCount"]
                    .as_u64()
                    .and_then(|count| u32::try_from(count).ok())
                    .unwrap_or_default(),
            });
        }
        match page["nextPageToken"].as_str() {
            Some(next) if !next.is_empty() => token = next.to_owned(),
            _ => return Ok(found),
        }
    }
}

/// The playlists on the channel's front page: the ones its sections show, one
/// to a section or several.
pub fn front_page(api: &mut Api) -> Result<HashSet<String>, Failure> {
    let query = [("part", "contentDetails"), ("mine", "true")];
    let page = api.get("channelSections", &query, cost::READ)?;
    let sections = page["items"].as_array().into_iter().flatten();
    Ok(sections
        .flat_map(|one| {
            one["contentDetails"]["playlists"]
                .as_array()
                .into_iter()
                .flatten()
        })
        .filter_map(|id| id.as_str().map(str::to_owned))
        .collect())
}

/// Something in a playlist: its place is its place in the list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Entry {
    /// YouTube's id of its being there, which taking it out names.
    pub entry: String,
    pub video: String,
    pub title: String,
}

/// What reading a playlist costs: a unit a page of fifty, none for one with
/// nothing in it.
pub fn entries_cost(playlist: &Listed) -> u32 {
    (playlist.count as usize).div_ceil(PAGE) as u32 * cost::READ
}

/// What is in a playlist, in its order.
pub fn entries(api: &mut Api, playlist: &str) -> Result<Vec<Entry>, Failure> {
    let mut found: Vec<Entry> = Vec::new();
    let mut token = String::new();
    loop {
        let mut query = vec![
            ("part", "snippet,contentDetails"),
            ("playlistId", playlist),
            ("maxResults", "50"),
        ];
        if !token.is_empty() {
            query.push(("pageToken", token.as_str()));
        }
        let page = api.get("playlistItems", &query, cost::READ)?;
        for item in page["items"].as_array().into_iter().flatten() {
            let (Some(entry), Some(video)) = (
                item["id"].as_str(),
                item["contentDetails"]["videoId"].as_str(),
            ) else {
                continue;
            };
            // Paging may hand one twice.
            if found.iter().any(|one| one.entry == entry) {
                continue;
            }
            found.push(Entry {
                entry: entry.to_owned(),
                video: video.to_owned(),
                title: item["snippet"]["title"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned(),
            });
        }
        match page["nextPageToken"].as_str() {
            Some(next) if !next.is_empty() => token = next.to_owned(),
            _ => return Ok(found),
        }
    }
}

/// Make a public playlist: its id.
pub fn make_playlist(api: &mut Api, name: &str, description: &str) -> Result<String, Failure> {
    let body = serde_json::json!({
        "snippet": { "title": name, "description": description },
        "status": { "privacyStatus": "public" },
    });
    let made = api.post(
        "playlists",
        &[("part", "snippet,status")],
        body,
        cost::WRITE,
    )?;
    made["id"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| Failure::Refused {
            status: 200,
            reason: "noPlaylist".to_owned(),
            message: "YouTube made no playlist".to_owned(),
        })
}

/// Write a playlist's name and the text under it. The language its words are
/// in goes back with them: YouTube drops what an update of the part leaves
/// out.
pub fn change_playlist(api: &mut Api, playlist: &Listed) -> Result<(), Failure> {
    let mut snippet = serde_json::json!({
        "title": playlist.title,
        "description": playlist.description,
    });
    if let Some(language) = &playlist.language {
        snippet["defaultLanguage"] = language.as_str().into();
    }
    let body = serde_json::json!({ "id": playlist.id, "snippet": snippet });
    api.put("playlists", &[("part", "snippet")], body, cost::WRITE)
        .map(|_| ())
}

/// Put a video in a playlist, at a place or at its end: the id of its being
/// there. A playlist made a moment ago may answer its first video with a
/// conflict: it is asked once more a few seconds on.
pub fn put_in(
    api: &mut Api,
    playlist: &str,
    video: &str,
    at: Option<usize>,
) -> Result<String, Failure> {
    let mut snippet = serde_json::json!({
        "playlistId": playlist,
        "resourceId": { "kind": "youtube#video", "videoId": video },
    });
    if let Some(at) = at {
        snippet["position"] = at.into();
    }
    let body = serde_json::json!({ "snippet": snippet });
    let send = |api: &mut Api| {
        api.post(
            "playlistItems",
            &[("part", "snippet")],
            body.clone(),
            cost::WRITE,
        )
    };
    let put = match send(api) {
        Err(Failure::Refused { status: 409, .. }) => {
            api.pause(Duration::from_secs(5));
            send(api)
        }
        other => other,
    }?;
    Ok(put["id"].as_str().unwrap_or_default().to_owned())
}

/// Give something in a playlist another place.
pub fn shift(
    api: &mut Api,
    playlist: &str,
    entry: &str,
    video: &str,
    at: usize,
) -> Result<(), Failure> {
    let body = serde_json::json!({
        "id": entry,
        "snippet": {
            "playlistId": playlist,
            "resourceId": { "kind": "youtube#video", "videoId": video },
            "position": at,
        },
    });
    api.put("playlistItems", &[("part", "snippet")], body, cost::WRITE)
        .map(|_| ())
}

/// Take something out of a playlist: the video stays on the channel. One
/// that is out already is out.
pub fn take_out(api: &mut Api, entry: &str) -> Result<(), Failure> {
    match api.delete("playlistItems", &[("id", entry)], cost::WRITE) {
        Err(Failure::Refused { status: 404, .. }) => Ok(()),
        other => other,
    }
}

/// A comment thread under one of the channel's videos: its first comment,
/// and the channel's own answer under it when the channel gave one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Thread {
    /// The thread, by YouTube's id: its first comment's id.
    pub id: String,
    /// The video it is under.
    pub video: Option<String>,
    pub author: Option<String>,
    /// Whether the channel itself wrote it: not one the audience wrote.
    pub by_channel: bool,
    /// What it says, as plain text.
    pub body: String,
    /// When it was written, an RFC 3339 instant.
    pub at: Option<String>,
    /// The channel's latest answer under it, among the replies read.
    pub answer: Option<String>,
    /// It has more replies than were read with it, and none of those read is
    /// the channel's: the answer may be among the rest.
    pub more: bool,
    /// The name of the channel whose video it is under.
    pub channel: Option<String>,
    /// Its day is the page's reckoning - "3 weeks ago" - not YouTube's record.
    pub rough: bool,
}

impl Thread {
    /// The day it was written, `YYYY-MM-DD`.
    pub fn day(&self) -> Option<&str> {
        self.at.as_deref().and_then(|at| at.get(..10))
    }

    /// Where it stands on YouTube.
    pub fn url(&self) -> Option<String> {
        let video = self.video.as_deref()?;
        Some(format!(
            "https://www.youtube.com/watch?v={video}&lc={}",
            self.id
        ))
    }
}

/// The most threads one page of `commentThreads` holds.
const THREADS_PAGE: &str = "100";

/// The channel's latest answer among `replies`, each a comment resource.
fn answer_among(replies: &[Value], channel: &str) -> Option<String> {
    replies
        .iter()
        .map(|reply| &reply["snippet"])
        .filter(|snippet| snippet["authorChannelId"]["value"].as_str() == Some(channel))
        .max_by(|a, b| {
            a["publishedAt"]
                .as_str()
                .unwrap_or("")
                .cmp(b["publishedAt"].as_str().unwrap_or(""))
        })
        .and_then(|snippet| {
            snippet["textOriginal"]
                .as_str()
                .or_else(|| snippet["textDisplay"].as_str())
        })
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty())
}

/// A `commentThread` resource read, for the channel `channel`.
fn thread_of(item: &Value, channel: &str) -> Option<Thread> {
    let id = item["id"].as_str()?.to_owned();
    let snippet = &item["snippet"];
    let first = &snippet["topLevelComment"]["snippet"];
    let replies: Vec<Value> = item["replies"]["comments"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let answer = answer_among(&replies, channel);
    let total = snippet["totalReplyCount"].as_u64().unwrap_or(0);
    Some(Thread {
        id,
        video: snippet["videoId"]
            .as_str()
            .or_else(|| first["videoId"].as_str())
            .map(str::to_owned),
        author: first["authorDisplayName"].as_str().map(str::to_owned),
        by_channel: first["authorChannelId"]["value"].as_str() == Some(channel),
        body: first["textDisplay"]
            .as_str()
            .or_else(|| first["textOriginal"].as_str())
            .unwrap_or("")
            .to_owned(),
        at: first["publishedAt"].as_str().map(str::to_owned),
        more: answer.is_none() && total > replies.len() as u64,
        answer,
        channel: None,
        rough: false,
    })
}

/// The threads under the videos of `channel`, newest first, back to the day
/// `since` - every one, without it - a unit a page of a hundred; `each` is
/// told how many are read so far. Reading stops after a page whose every
/// thread is older than `since`: the order is YouTube's, and a thread an
/// old one's reply brought up does not end the read early.
pub fn threads(
    api: &mut Api,
    channel: &str,
    since: Option<&str>,
    each: &dyn Fn(usize),
) -> Result<Vec<Thread>, Failure> {
    let mut found = Vec::new();
    let mut token: Option<String> = None;
    loop {
        let mut query = vec![
            ("part", "snippet,replies"),
            ("allThreadsRelatedToChannelId", channel),
            ("maxResults", THREADS_PAGE),
            ("order", "time"),
            ("textFormat", "plainText"),
        ];
        if let Some(token) = &token {
            query.push(("pageToken", token));
        }
        let page = api.get("commentThreads", &query, cost::READ)?;
        let mut any_since = false;
        for item in page["items"].as_array().into_iter().flatten() {
            let Some(thread) = thread_of(item, channel) else {
                continue;
            };
            let old = since.is_some_and(|since| thread.day().is_some_and(|day| day < since));
            if !old {
                any_since = true;
                found.push(thread);
            }
        }
        each(found.len());
        token = page["nextPageToken"].as_str().map(str::to_owned);
        if token.is_none() || (since.is_some() && !any_since) {
            return Ok(found);
        }
    }
}

/// The threads named, fifty a unit: the ones that wait, looked at again. A
/// thread gone from YouTube is not there.
pub fn threads_by_id(api: &mut Api, channel: &str, ids: &[String]) -> Result<Vec<Thread>, Failure> {
    let mut found = Vec::new();
    for chunk in ids.chunks(PAGE) {
        let joined = chunk.join(",");
        let page = api.get(
            "commentThreads",
            &[
                ("part", "snippet,replies"),
                ("id", &joined),
                ("textFormat", "plainText"),
            ],
            cost::READ,
        )?;
        found.extend(
            page["items"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|item| thread_of(item, channel)),
        );
    }
    Ok(found)
}

/// The channel's latest answer among every reply of `thread`, a unit: for a
/// thread with more replies than came with it.
pub fn answer_of(api: &mut Api, channel: &str, thread: &str) -> Result<Option<String>, Failure> {
    let page = api.get(
        "comments",
        &[
            ("part", "snippet"),
            ("parentId", thread),
            ("maxResults", THREADS_PAGE),
            ("textFormat", "plainText"),
        ],
        cost::READ,
    )?;
    let replies: Vec<Value> = page["items"].as_array().cloned().unwrap_or_default();
    Ok(answer_among(&replies, channel))
}

/// Whether a video is public, and the channel it is on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Standing {
    pub public: bool,
    pub channel: String,
}

/// What reading the standing of `videos` videos costs: a unit a page of
/// fifty.
pub fn standings_cost(videos: usize) -> u32 {
    counts_cost(videos)
}

/// The standing of these videos, by id: a unit a page of fifty. A video
/// YouTube does not answer for is not there.
pub fn standings(api: &mut Api, ids: &[String]) -> Result<BTreeMap<String, Standing>, Failure> {
    let mut found = BTreeMap::new();
    for chunk in ids.chunks(PAGE) {
        let joined = chunk.join(",");
        let page = api.get(
            "videos",
            &[("part", "snippet,status"), ("id", &joined)],
            cost::READ,
        )?;
        for item in page["items"].as_array().into_iter().flatten() {
            let Some(id) = item["id"].as_str() else {
                continue;
            };
            found.insert(
                id.to_owned(),
                Standing {
                    public: item["status"]["privacyStatus"].as_str() == Some("public"),
                    channel: item["snippet"]["channelId"]
                        .as_str()
                        .unwrap_or_default()
                        .to_owned(),
                },
            );
        }
    }
    Ok(found)
}

/// The channel's own comments under `video`, each its id and its words,
/// among the newest hundred threads: a unit.
pub fn own_comments(
    api: &mut Api,
    video: &str,
    channel: &str,
) -> Result<Vec<(String, String)>, Failure> {
    let page = api.get(
        "commentThreads",
        &[
            ("part", "snippet"),
            ("videoId", video),
            ("maxResults", THREADS_PAGE),
            ("order", "time"),
            ("textFormat", "plainText"),
        ],
        cost::READ,
    )?;
    Ok(page["items"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| {
            let first = &item["snippet"]["topLevelComment"]["snippet"];
            if first["authorChannelId"]["value"].as_str() != Some(channel) {
                return None;
            }
            let id = item["id"].as_str()?.to_owned();
            // Its own words, as typed: YouTube hands them to their author.
            let text = first["textOriginal"]
                .as_str()
                .or_else(|| first["textDisplay"].as_str())
                .unwrap_or("")
                .to_owned();
            Some((id, text))
        })
        .collect())
}

/// Post `text` under `video` as the signed-in channel, a comment of its
/// own: fifty units. Its id.
pub fn post_comment(api: &mut Api, video: &str, text: &str) -> Result<String, Failure> {
    let body = serde_json::json!({
        "snippet": {
            "videoId": video,
            "topLevelComment": { "snippet": { "textOriginal": text } }
        }
    });
    let made = api.post("commentThreads", &[("part", "snippet")], body, cost::WRITE)?;
    made["id"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| Failure::Refused {
            status: 200,
            reason: "noComment".to_owned(),
            message: "YouTube kept no comment".to_owned(),
        })
}

/// Give the channel's comment `id` the words `text`, in place: fifty units.
/// It keeps its place and its pin.
pub fn change_comment(api: &mut Api, id: &str, text: &str) -> Result<(), Failure> {
    let body = serde_json::json!({ "id": id, "snippet": { "textOriginal": text } });
    api.put("comments", &[("part", "snippet")], body, cost::WRITE)?;
    Ok(())
}

/// Post `text` under `thread`, as the signed-in channel. The answer's id.
pub fn answer(api: &mut Api, thread: &str, text: &str) -> Result<String, Failure> {
    let body = serde_json::json!({
        "snippet": { "parentId": thread, "textOriginal": text }
    });
    let made = api.post("comments", &[("part", "snippet")], body, cost::WRITE)?;
    made["id"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| Failure::Refused {
            status: 200,
            reason: "noComment".to_owned(),
            message: "YouTube kept no answer".to_owned(),
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_listing_cost_counts_pages_of_fifty_twice() {
        assert_eq!(listing_cost(0), 2);
        assert_eq!(listing_cost(50), 2);
        assert_eq!(listing_cost(51), 4);
        assert_eq!(listing_cost(320), 14);
    }

    #[test]
    fn an_upload_goes_on_from_the_byte_after_the_range_youtube_holds() {
        assert_eq!(next_byte(Some("bytes=0-8388607")), 8_388_608);
        assert_eq!(next_byte(None), 0);
    }

    #[test]
    fn a_title_finds_its_video_whatever_its_dashes() {
        let videos = vec![
            Video {
                id: "a".into(),
                title: "Dawn Chorus – Live".into(),
                ..Video::default()
            },
            Video {
                id: "b".into(),
                title: "Other".into(),
                ..Video::default()
            },
        ];
        let found = titled(&videos, "dawn chorus - live");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].id, "a");
    }
}
