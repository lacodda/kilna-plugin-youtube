//! `numbers` (kilna v0.227): how the space's releases that are out did on
//! YouTube, by the video each release's own link names.
//!
//! The owner's hybrid of 16.12.2026: the counts everyone sees (views,
//! likes, comments) from the Data API, fifty videos a unit; how they were
//! watched (watch time, the average view, how much of it, subscribers
//! gained) from YouTube Analytics, which only the channel's owner sees and
//! which keeps a quota of its own; and, when the Data API refuses, the
//! counts read from each video's page by yt-dlp. A count YouTube does not say is left out,
//! never sent as nought. Nothing is written: kilna keeps what was read.

use std::collections::BTreeMap;

use crate::api::{Api, Failure};
use crate::auth::{Session, Token};
use crate::links::Mine;
use crate::protocol::{Folders, Invocation, Left, Outcome, Reading, text_setting};
use crate::publish::{World, client_of, on_its_channel};
use crate::quota::Ledger;
use crate::words::Words;
use crate::youtube::{self, Counts, Watched};

/// Where a channel's numbers begin when it does not say the day it was made:
/// the first day YouTube had a video.
const BEGINNING: &str = "2005-04-23";

/// What was read of the videos, by id.
#[derive(Debug, Default)]
struct Read {
    counts: BTreeMap<String, Counts>,
    watched: BTreeMap<String, Watched>,
    notes: Vec<String>,
}

pub fn numbers(
    call: &Invocation,
    folders: &Folders,
    ledger: &mut Ledger,
    world: &mut World,
    words: Words,
) -> Result<Outcome, Failure> {
    let mine: Vec<Mine> = call.subject["releases"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|one| Mine::read(one, &call.settings))
        .collect();
    let mut left = Vec::new();
    let mut asked: Vec<(&Mine, String)> = Vec::new();
    for one in &mine {
        match &one.video {
            Some(video) => asked.push((one, video.clone())),
            None => left.push(Left {
                title: one.title.clone(),
                why: words.not_a_video(),
                release: Some(one.id.clone()),
                url: one.url.clone(),
            }),
        }
    }
    let mut ids: Vec<String> = asked.iter().map(|(_, video)| video.clone()).collect();
    ids.sort();
    ids.dedup();

    let mut read = Read::default();
    if !ids.is_empty()
        && let Err(failure) = by_api(call, folders, ledger, world, words, &ids, &mut read)
    {
        // The pages, for what the API did not read: the counts everyone
        // sees, all the way round a refusal.
        let missing: Vec<String> = ids
            .iter()
            .filter(|id| !read.counts.contains_key(*id))
            .cloned()
            .collect();
        let program = text_setting(&call.settings, "yt_dlp", "yt-dlp");
        let total = missing.len();
        let tell = world.tell;
        let each = |done: usize| {
            let share = 0.2 + 0.75 * done as f64 / total.max(1) as f64;
            tell(Some(share), &words.reading_pages(done, total));
        };
        tell(Some(0.2), &words.reading_pages(0, total));
        match (world.pages)(&program, &missing, &each) {
            Ok(found) if !found.is_empty() || !read.counts.is_empty() => {
                read.counts.extend(found);
                read.notes
                    .push(words.read_from_pages(&words.failure(&failure)));
            }
            _ => return Err(failure),
        }
    }

    let mut numbers = Vec::new();
    for (one, video) in &asked {
        let values = values_of(read.counts.get(video), read.watched.get(video));
        if values.is_empty() {
            left.push(Left {
                title: one.title.clone(),
                why: if read.counts.contains_key(video) {
                    words.no_numbers()
                } else {
                    words.not_on_youtube()
                },
                release: Some(one.id.clone()),
                url: one.url.clone(),
            });
            continue;
        }
        numbers.push(Reading {
            release: one.id.clone(),
            values,
        });
    }
    let mut message = vec![words.numbers_read(numbers.len(), mine.len())];
    message.extend(read.notes);
    Ok(Outcome {
        message: Some(message.join(" ")),
        numbers,
        left,
        ..Outcome::default()
    })
}

/// Read through YouTube's APIs as the space's channel: the counts, then how
/// they were watched. A refusal of the counts is the run's to go round; one
/// of the analytics is said beside the counts.
fn by_api(
    call: &Invocation,
    folders: &Folders,
    ledger: &mut Ledger,
    world: &mut World,
    words: Words,
    ids: &[String],
    read: &mut Read,
) -> Result<(), Failure> {
    let client = client_of(call, folders, words)?;
    let token = Token::load(&folders.space)
        .filter(|token| token.client == client.id)
        .ok_or(Failure::SignedOut)?;
    let mut session = Session::new(client, token, Some(folders.space.clone()));
    let mut api = Api::new(&mut *world.transport, &mut session, ledger, world.pause);
    (world.tell)(Some(0.05), &words.checking());
    let channel = youtube::mine(&mut api)?.ok_or_else(|| Failure::Local(words.no_channel()))?;
    on_its_channel(&api, &channel, words)?;
    let needs = youtube::counts_cost(ids.len());
    if !api.ledger.affords(needs) {
        return Err(Failure::DayCannotPay {
            needs,
            left: api.ledger.left(),
        });
    }
    (world.tell)(Some(0.2), &words.reading_numbers());
    read.counts = youtube::counts(&mut api, ids)?;
    let there: Vec<String> = read.counts.keys().cloned().collect();
    if there.is_empty() {
        return Ok(());
    }
    (world.tell)(Some(0.6), &words.reading_watched());
    let since = channel.since.as_deref().unwrap_or(BEGINNING);
    match youtube::watched(&mut api, &there, since, &world.quota_day) {
        Ok(watched) => read.watched = watched,
        Err(failure) => read.notes.push(words.watched_failed(&failure)),
    }
    Ok(())
}

/// A video's numbers under the keys kilna keeps them by.
fn values_of(counts: Option<&Counts>, watched: Option<&Watched>) -> BTreeMap<String, f64> {
    let mut values = BTreeMap::new();
    let mut put = |key: &str, value: Option<f64>| {
        if let Some(value) = value.filter(|value| value.is_finite()) {
            values.insert(key.to_owned(), value);
        }
    };
    if let Some(counts) = counts {
        let float = |count: Option<u64>| count.map(|count| count as f64);
        put("views", float(counts.views));
        put("likes", float(counts.likes));
        put("comments", float(counts.comments));
    }
    if let Some(watched) = watched {
        put(
            "watch_hours",
            watched
                .minutes
                .map(|minutes| (minutes / 60.0 * 100.0).round() / 100.0),
        );
        put("avg_view_seconds", watched.average_seconds);
        put("avg_view_pct", watched.average_percent);
        put("subscribers", watched.subscribers);
    }
    values
}

#[cfg(test)]
mod tests;
