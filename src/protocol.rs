//! What kilna hands the plugin, and what the plugin hands back.
//!
//! kilna's plugin protocol 1: `--manifest` prints what the plugin offers,
//! `run` reads one invocation from stdin and prints one outcome to stdout.
//! Since kilna v0.224 a manifest may name a platform it puts releases out
//! on; kilna then asks it to `publish` a release, and to `sign_in` and
//! `check` when it offers them, each with `"target": "publish"` and two
//! folders of the plugin's own: `machine`, for what holds over every space,
//! and `space`, for the open space alone. Since kilna v0.226 a plugin may
//! say why it stopped - `stop` beside `error` - and offer `links`, which
//! finds the space's releases on the platform. Since kilna v0.227 it may
//! offer `numbers`, which reads how the releases that are out did there, and
//! since kilna v0.228 `comments`, which reads what the audience wrote under
//! them, and `reply`, which posts an answer written in kilna. Since kilna
//! v0.229 it may offer `pins`, which looks for the releases whose pinned
//! comment is not up as written, and puts up the ones the person chose.
//! Since kilna v0.249 it may offer `availability`, which reads who can still
//! see the releases there, and `set_availability`, which opens or closes one.
//! Since kilna v0.253 it may offer `playlists`, which reads the channel's
//! playlists with what is in them, and `set_playlists`, which brings one to
//! stand as kilna keeps it; a release put out is then handed the playlists it
//! goes in as kilna keeps them, each with its page. Since kilna v0.257 a
//! setting may be a `file`, chosen in the system's dialog: the OAuth client
//! and the yt-dlp program are. An older kilna cannot read such a manifest,
//! so this plugin needs v0.257.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::quota::UPLOADS_A_DAY;

/// The protocol this plugin speaks.
pub const PROTOCOL_VERSION: u32 = 1;

/// The platform, as kilna names it.
pub const SERVICE: &str = "YouTube";

/// What `--manifest` prints.
pub fn manifest() -> Value {
    json!({
        "protocol_version": PROTOCOL_VERSION,
        "name": "YouTube",
        "version": env!("CARGO_PKG_VERSION"),
        "repository": env!("CARGO_PKG_REPOSITORY"),
        "description": "Puts releases out on YouTube: the video with its words, its moment, its cover and its playlists. Each space signs in to its own channel.",
        "descriptions": {
            "ru": "Выкладывает выпуски на YouTube: видео с текстами, моментом выхода, обложкой и плейлистами. Каждое пространство входит в свой канал."
        },
        "publish": { "service": SERVICE, "offers": ["sign_in", "check", "links", "numbers", "comments", "reply", "pins", "availability", "set_availability", "playlists", "set_playlists"] },
        "commands": [],
        "settings": [
            path_setting(setting("client", "file", json!(""), "OAuth client file",
                "Путь к файлу OAuth-клиента",
                "The client_secret.json of your Google Cloud project's desktop OAuth client. Set once: one project serves every channel, and every space on this machine uses the client set last.",
                "client_secret.json настольного OAuth-клиента вашего проекта Google Cloud. Указывается один раз: один проект обслуживает все каналы, и все пространства этой машины берут последний указанный."), &["json"]),
            setting("daily_quota", "number", json!(10000), "Units a day",
                "Единиц в сутки",
                "The project's YouTube Data API quota a day, shared by every space. A cover, a playlist or an answer takes 50, a look at the channel 1; uploads are counted apart.",
                "Квота проекта YouTube Data API в сутки, общая для всех пространств. Обложка, плейлист или ответ берут 50, взгляд на канал - 1; загрузки считаются отдельно."),
            setting("daily_uploads", "number", json!(UPLOADS_A_DAY), "Uploads a day",
                "Загрузок в сутки",
                "How many videos the project may send a day, shared by every space: 100 unless Google raised it.",
                "Сколько видео проект может отправить за сутки, общее для всех пространств: 100, если Google не увеличил."),
            setting("synthetic", "boolean", json!(true), "Declare as made with AI",
                "Отмечать «создано с ИИ»",
                "Marks every video as altered or synthetic content. YouTube does not say it back when asked, so the plugin keeps it in the release.",
                "Отмечает каждое видео как изменённый или синтетический контент. YouTube не возвращает отметку при чтении, поэтому плагин хранит её в выпуске."),
            setting("make_playlists", "boolean", json!(false), "Make missing playlists",
                "Создавать недостающие плейлисты",
                "A playlist the release names and the channel does not have is made, public. Off, it is named in the answer and left out.",
                "Плейлист, который назван в выпуске и которого нет на канале, создаётся публичным. Выключено - называется в ответе и пропускается."),
            setting("category", "text", json!("10"), "Category",
                "Категория",
                "YouTube's category id for every upload: 10 is Music.",
                "Номер категории YouTube для каждой загрузки: 10 - «Музыка»."),
            setting("yt_dlp", "file", json!("yt-dlp"), "yt-dlp program",
                "Программа yt-dlp",
                "When YouTube's API refuses - the day's quota is spent, the space is not signed in - views, likes and comments, and the comments' words, are read from each video's page by yt-dlp: its path, or its name on PATH. Watch time and subscribers need the API.",
                "Когда API YouTube отказывает - квота дня исчерпана, пространство не вошло, - просмотры, лайки, комментарии и их тексты читаются со страницы каждого видео программой yt-dlp: её путь или имя в PATH. Время просмотра и подписки - только через API."),
            setting("title_field", "text", json!("title"), "Title field",
                "Поле заголовка", "The key of the release field the title is read from.",
                "Ключ поля выпуска, из которого берётся заголовок."),
            setting("description_field", "text", json!("description"), "Description field",
                "Поле описания", "The key of the release field the description is read from.",
                "Ключ поля выпуска, из которого берётся описание."),
            setting("tags_field", "text", json!("tags"), "Tags field",
                "Поле тегов", "The key of the release field the tags are read from, comma-separated.",
                "Ключ поля выпуска с тегами через запятую."),
            setting("playlists_field", "text", json!("playlists"), "Playlists field",
                "Поле плейлистов", "The key of the release field, or of its meta, that names its playlists, comma-separated. Read only from a kilna before v0.253: a newer one hands its playlists over itself.",
                "Ключ поля выпуска или его меты, где через запятую названы плейлисты. Нужен только kilna до v0.253: новая передаёт свои плейлисты сама."),
            setting("pinned_field", "text", json!("pinned"), "Pinned comment field",
                "Поле закрепа", "The key of the release field, or of its meta, that holds the comment the channel pins under the video.",
                "Ключ поля выпуска или его меты с комментарием, который канал закрепляет под видео."),
        ],
    })
}

/// A `file` setting that offers only these endings in kilna's dialog.
fn path_setting(mut setting: Value, extensions: &[&str]) -> Value {
    setting["extensions"] = json!(extensions);
    setting
}

#[allow(clippy::too_many_arguments)]
fn setting(
    key: &str,
    kind: &str,
    default: Value,
    label: &str,
    label_ru: &str,
    description: &str,
    description_ru: &str,
) -> Value {
    json!({
        "key": key,
        "type": kind,
        "default": default,
        "label": label,
        "labels": { "ru": label_ru },
        "description": description,
        "descriptions": { "ru": description_ru },
    })
}

/// The plugin's own folders on this machine, as kilna hands them.
#[derive(Debug, Clone, Deserialize)]
pub struct Folders {
    /// What holds over every space: the day's quota.
    pub machine: PathBuf,
    /// What holds for the open space alone: its sign-in.
    pub space: PathBuf,
}

/// One call, as kilna hands it.
#[derive(Debug, Deserialize)]
pub struct Invocation {
    pub command: String,
    #[serde(default)]
    pub target: Option<String>,
    #[serde(default)]
    pub subject: Value,
    #[serde(default)]
    pub settings: Map<String, Value>,
    #[serde(default)]
    pub folders: Option<Folders>,
    /// The base of the window's language tag: `en`, `ru`.
    #[serde(default)]
    pub language: Option<String>,
}

/// Where a release went out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Released {
    pub url: String,
    /// The day it is out on its own calendar; none for a video kept private
    /// with no moment to go public.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub out_on: Option<String>,
}

/// A release found on the channel, as `links` says it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Found {
    pub release: String,
    pub url: String,
    /// The day it is out, for a public video; none for one booked.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub out_on: Option<String>,
    /// What the channel calls it.
    pub title: String,
    /// That it went out on another day than planned.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// What `links` left without a link, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Left {
    pub title: String,
    pub why: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub release: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

/// What a run spent of the day's allowance: `used` is this run's, which
/// kilna adds to the month it counts, and `left` what the project's day
/// still holds over every space. No `limit`: kilna holds a month against
/// it, and YouTube's is a day's.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Quota {
    pub used: f64,
    pub left: f64,
    pub unit: String,
}

/// What the plugin answers.
#[derive(Debug, Default, Serialize)]
pub struct Outcome {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub released: Option<Released>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    #[serde(skip_serializing_if = "Map::is_empty")]
    pub meta: Map<String, Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quota: Option<Quota>,
    /// Why the run stopped, beside `error`: `quota` or `signed_out` - the
    /// release can still go out by hand, and kilna offers that.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stop: Option<&'static str>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<Found>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub left: Vec<Left>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub numbers: Vec<Reading>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub comments: Vec<Heard>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub posted: Option<Posted>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub pins: Vec<Pin>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub availability: Vec<Standing>,
    /// The channel's playlists, as `playlists` read them or `set_playlists`
    /// left them; the ones a release was put in, as `publish` says them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub playlists: Vec<ChannelPlaylist>,
    /// What each change of a playlist costs, in the quota's unit.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub prices: BTreeMap<&'static str, f64>,
}

impl Outcome {
    pub fn failed(message: String) -> Self {
        Self {
            error: Some(message),
            ..Self::default()
        }
    }
}

/// A comment the audience wrote, as `comments` hands it to kilna: the first
/// comment of a thread, and the channel's answer under it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Heard {
    /// The thread, by YouTube's id.
    pub id: String,
    /// The release it is under, when it is under one kilna handed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub release: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    pub body: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// The channel's latest answer under it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reply: Option<String>,
    /// The name of the channel it was written on: the word kilna files it
    /// under.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub channel: Option<String>,
    /// Its day is the page's reckoning, not YouTube's record: kilna keeps a
    /// day the person gave before over it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub rough: bool,
}

/// A release's pinned comment, as `pins` found it or left it: `post`,
/// `change` or `found` when it looked; `posted` or `changed` once done.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Pin {
    pub release: String,
    pub how: &'static str,
    /// The words it says, or will.
    pub text: String,
    /// The channel's comment under the video: the one to change, or the
    /// one found or put up.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comment: Option<String>,
    /// What the comment to change says there now.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub was: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// What the plugin keeps of the release, whole, for kilna to keep under
    /// the plugin's name: none for one only looked at.
    #[serde(skip_serializing_if = "Map::is_empty")]
    pub meta: Map<String, Value>,
}

/// Who can still see a release on YouTube: `open`, `unlisted`, `private` or
/// `deleted`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Standing {
    pub release: String,
    pub state: &'static str,
    /// What there is to say of it: when a booked one goes public, why
    /// YouTube turned one down.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// A playlist of the channel, as it stands there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChannelPlaylist {
    /// YouTube's id of it.
    pub id: String,
    /// Its page.
    pub url: String,
    pub title: String,
    pub description: String,
    /// `open`, `unlisted` or `private`.
    pub state: &'static str,
    /// The one of kilna's it is, when kilna keeps its page or asked for it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub playlist: Option<String>,
    /// Whether it stands on the channel's front page (kilna v1.24); none when
    /// that was not looked for.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub featured: Option<bool>,
    /// What is in it, in its order; none when it was not read.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub items: Option<Vec<ChannelItem>>,
}

/// A video in a playlist of the channel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChannelItem {
    pub url: String,
    pub title: String,
    /// The release of kilna's it is; none for a video kilna does not know.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub release: Option<String>,
}

/// An answer `reply` put up on YouTube.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Posted {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

/// What `numbers` read of one release, under the keys kilna keeps a
/// release's numbers by: none it was not told is sent.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Reading {
    pub release: String,
    pub values: BTreeMap<String, f64>,
}

/// Say how far along a run is, on stderr, as kilna reads it: a share from
/// 0 to 1 when there is one, and a line.
pub fn progress(share: Option<f64>, message: &str) {
    let line = json!({ "progress": share, "message": message });
    let mut err = std::io::stderr().lock();
    let _ = writeln!(err, "{line}");
    let _ = err.flush();
}

/// A setting as text, or its default.
pub fn text_setting(settings: &Map<String, Value>, key: &str, default: &str) -> String {
    match settings.get(key) {
        Some(Value::String(text)) if !text.trim().is_empty() => text.trim().to_owned(),
        _ => default.to_owned(),
    }
}

/// A setting as a yes or no, or its default.
pub fn flag_setting(settings: &Map<String, Value>, key: &str, default: bool) -> bool {
    settings
        .get(key)
        .and_then(Value::as_bool)
        .unwrap_or(default)
}

/// A setting as a number, or its default.
pub fn number_setting(settings: &Map<String, Value>, key: &str, default: f64) -> f64 {
    settings
        .get(key)
        .and_then(Value::as_f64)
        .filter(|value| *value > 0.0)
        .unwrap_or(default)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_manifest_names_the_platform_and_what_it_offers() {
        let manifest = manifest();
        assert_eq!(manifest["publish"]["service"], "YouTube");
        assert_eq!(
            manifest["publish"]["offers"],
            json!([
                "sign_in",
                "check",
                "links",
                "numbers",
                "comments",
                "reply",
                "pins",
                "availability",
                "set_availability",
                "playlists",
                "set_playlists"
            ])
        );
        assert_eq!(manifest["commands"], json!([]));
        let keys: Vec<&str> = manifest["settings"]
            .as_array()
            .unwrap()
            .iter()
            .map(|one| one["key"].as_str().unwrap())
            .collect();
        assert!(keys.contains(&"client") && keys.contains(&"daily_quota"));
        assert!(keys.contains(&"daily_uploads"));
        let of = |key: &str| {
            manifest["settings"]
                .as_array()
                .unwrap()
                .iter()
                .find(|one| one["key"] == key)
                .unwrap()
                .clone()
        };
        // Chosen in kilna's dialog (v0.257): the client among JSON files, the
        // program among every file - a name on PATH is still written by hand.
        assert_eq!(of("client")["type"], "file");
        assert_eq!(of("client")["extensions"], json!(["json"]));
        assert_eq!(of("yt_dlp")["type"], "file");
        assert!(of("yt_dlp").get("extensions").is_none());
    }

    #[test]
    fn settings_fall_back_to_their_defaults() {
        let mut settings = Map::new();
        settings.insert("title_field".into(), json!("  "));
        settings.insert("synthetic".into(), json!(false));
        assert_eq!(text_setting(&settings, "title_field", "title"), "title");
        assert!(!flag_setting(&settings, "synthetic", true));
        assert!(flag_setting(&settings, "make_playlists", true));
        assert_eq!(number_setting(&settings, "daily_quota", 10000.0), 10000.0);
    }

    #[test]
    fn a_call_reads_its_folders() {
        let call: Invocation = serde_json::from_value(json!({
            "command": "check", "target": "publish", "subject": {},
            "folders": { "machine": "C:/m", "space": "C:/m/spaces/a" }
        }))
        .unwrap();
        assert_eq!(call.folders.unwrap().space, PathBuf::from("C:/m/spaces/a"));
    }
}
