//! `links` (kilna v0.226): the space's releases found on the channel.
//!
//! What went out from elsewhere - by hand in YouTube Studio, from a script,
//! before kilna - is matched to its release by title: the channel's name in
//! front and every mark left out, as viewers and the owner write it apart.
//! The day only tells two of one title apart. A private video with no time
//! to go public is a draft: its link would say nothing of going out, and is
//! left until it is booked. Nothing is written: kilna shows what was found,
//! and keeps what the person leaves ticked.

use std::collections::{BTreeMap, HashSet};

use jiff::Timestamp;
use jiff::tz::TimeZone;
use serde_json::{Map, Value};

use crate::api::{Api, Failure};
use crate::auth::{Session, Token};
use crate::protocol::{Folders, Found, Invocation, Left, Outcome};
use crate::publish::{World, client_of, on_its_channel};
use crate::quota::Ledger;
use crate::release::Step;
use crate::text;
use crate::words::Words;
use crate::youtube::{self, Video};

/// A release of the space, as `links` reads it.
#[derive(Debug, Clone)]
pub struct Mine {
    pub id: String,
    pub title: String,
    /// Its link, when it has one: it is not looked for.
    pub url: Option<String>,
    /// The video its link names, when the link is YouTube's.
    pub video: Option<String>,
    /// The day it is planned for.
    pub day: Option<String>,
    pub zone: TimeZone,
    pub short: bool,
}

impl Mine {
    pub fn read(subject: &Value, settings: &Map<String, Value>) -> Option<Self> {
        let step = Step::read(subject, settings)?;
        let url = subject["release"]["url"]
            .as_str()
            .filter(|url| !url.trim().is_empty())
            .map(str::to_owned);
        Some(Self {
            video: url.as_deref().and_then(text::video_of_link),
            url,
            id: step.release,
            title: step.title,
            day: subject["date"].as_str().map(str::to_owned),
            zone: step.zone,
            short: step.short,
        })
    }
}

pub fn links(
    call: &Invocation,
    folders: &Folders,
    ledger: &mut Ledger,
    world: &mut World,
    words: Words,
) -> Result<Outcome, Failure> {
    let client = client_of(call, folders, words)?;
    let token = Token::load(&folders.space)
        .filter(|token| token.client == client.id)
        .ok_or(Failure::SignedOut)?;
    let mine: Vec<Mine> = call.subject["releases"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|one| Mine::read(one, &call.settings))
        .collect();

    let mut session = Session::new(client, token, Some(folders.space.clone()));
    let mut api = Api::new(&mut *world.transport, &mut session, ledger, world.pause);
    (world.tell)(Some(0.05), &words.checking());
    let channel = youtube::mine(&mut api)?.ok_or_else(|| Failure::Local(words.no_channel()))?;
    on_its_channel(&api, &channel, words)?;
    let needs = youtube::listing_cost(channel.videos);
    if !api.ledger.affords(needs) {
        return Err(Failure::DayCannotPay {
            needs,
            left: api.ledger.left(),
        });
    }
    (world.tell)(Some(0.2), &words.reading_channel());
    let videos = match &channel.uploads {
        Some(playlist) => youtube::uploads(&mut api, playlist)?,
        None => Vec::new(),
    };
    let known: HashSet<&str> = mine.iter().filter_map(|one| one.video.as_deref()).collect();
    let linked = videos
        .iter()
        .filter(|video| known.contains(video.id.as_str()))
        .count();
    let (found, left) = matched(&mine, &videos, &channel.title, words);
    Ok(Outcome {
        message: Some(words.links_read(videos.len(), linked)),
        links: found,
        left,
        ..Outcome::default()
    })
}

/// A title as the channel and the release are matched by: the channel's name
/// in front dropped, every mark dropped, case folded.
pub fn link_key(title: &str, channel: &str) -> String {
    let words = |text: &str| {
        text.to_lowercase()
            .split(|ch: char| !ch.is_alphanumeric())
            .filter(|word| !word.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
    };
    let title = words(title);
    let channel = words(channel);
    if channel.is_empty() {
        return title;
    }
    match title.strip_prefix(&format!("{channel} ")) {
        Some(rest) if !rest.is_empty() => rest.to_owned(),
        _ => title,
    }
}

/// The day a video goes, or went, public, on the release's clock.
fn day_of(video: &Video, zone: &TimeZone) -> Option<String> {
    video
        .publish_at
        .as_deref()
        .or(video.published.as_deref())?
        .parse::<Timestamp>()
        .ok()
        .map(|at| at.to_zoned(zone.clone()).date().to_string())
}

fn is_draft(video: &Video) -> bool {
    video.privacy.as_deref() == Some("private") && video.publish_at.is_none()
}

/// The space's releases with no link, matched to the channel's videos no
/// release links: what was found, and what was left and why.
pub fn matched(
    mine: &[Mine],
    videos: &[Video],
    channel: &str,
    words: Words,
) -> (Vec<Found>, Vec<Left>) {
    let linked: HashSet<&str> = mine.iter().filter_map(|one| one.video.as_deref()).collect();
    let free: Vec<&Video> = videos
        .iter()
        .filter(|video| !linked.contains(video.id.as_str()))
        .collect();
    let mut by_title: BTreeMap<String, Vec<&Video>> = BTreeMap::new();
    for video in free.iter().filter(|video| !is_draft(video)) {
        by_title
            .entry(link_key(&video.title, channel))
            .or_default()
            .push(video);
    }
    let mut open: BTreeMap<String, Vec<&Mine>> = BTreeMap::new();
    for one in mine
        .iter()
        .filter(|one| one.url.is_none() && !one.title.trim().is_empty())
    {
        open.entry(link_key(&one.title, channel))
            .or_default()
            .push(one);
    }

    let mut found: Vec<Found> = Vec::new();
    let mut left: Vec<Left> = Vec::new();
    let mut taken: HashSet<&str> = HashSet::new();
    let pair = |one: &Mine, video: &Video, found: &mut Vec<Found>| {
        let seen = day_of(video, &one.zone);
        let note = match (&one.day, &seen) {
            (Some(planned), Some(seen)) if planned != seen => Some(words.link_other_day(seen)),
            _ => None,
        };
        found.push(Found {
            release: one.id.clone(),
            url: text::link_for(one.short, &video.id),
            out_on: if video.is_public() { seen } else { None },
            title: video.title.clone(),
            note,
        });
    };
    for (key, releases) in &open {
        let Some(candidates) = by_title.get(key) else {
            continue;
        };
        if let ([one], [video]) = (releases.as_slice(), candidates.as_slice()) {
            taken.insert(video.id.as_str());
            pair(one, video, &mut found);
            continue;
        }
        for one in releases {
            let on_its_day: Vec<&&Video> = candidates
                .iter()
                .filter(|video| one.day.is_some() && day_of(video, &one.zone) == one.day)
                .collect();
            match on_its_day.as_slice() {
                [video] if !taken.contains(video.id.as_str()) => {
                    taken.insert(video.id.as_str());
                    pair(one, video, &mut found);
                }
                [_] => left.push(Left {
                    title: one.title.clone(),
                    why: words.link_taken(),
                    release: Some(one.id.clone()),
                    url: None,
                }),
                _ => left.push(Left {
                    title: one.title.clone(),
                    why: words.link_twins(candidates.len()),
                    release: Some(one.id.clone()),
                    url: None,
                }),
            }
        }
    }
    for video in &free {
        if taken.contains(video.id.as_str()) {
            continue;
        }
        let why = if is_draft(video) {
            words.link_draft()
        } else if open.contains_key(&link_key(&video.title, channel)) {
            // Its title's releases were said above.
            continue;
        } else {
            words.link_stray()
        };
        left.push(Left {
            title: video.title.clone(),
            why,
            release: None,
            url: Some(text::link_for(false, &video.id)),
        });
    }
    (found, left)
}

#[cfg(test)]
mod tests;
