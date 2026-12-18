//! `comments` and `reply` (kilna v0.228): what the audience wrote under the
//! space's channel, and an answer written in kilna put up under it.
//!
//! `comments` reads the channel's threads through the Data API, newest first,
//! back to the day kilna's last read stopped - a unit a hundred threads - and
//! looks again at the threads that still wait in kilna, fifty a unit, to see
//! whether the channel answered them on YouTube meanwhile. A thread whose
//! replies did not all come with it has the rest read, a unit, when none of
//! those that came is the channel's. When the API refuses, the comments
//! under the space's videos are read from their pages by yt-dlp. The
//! channel's own comments are not handed over: they are not the audience's.
//!
//! `reply` posts one answer under its thread, as the channel: fifty units.

use std::collections::{BTreeMap, BTreeSet};

use crate::api::{Api, Failure};
use crate::auth::{Session, Token};
use crate::links::Mine;
use crate::protocol::{Folders, Heard, Invocation, Outcome, Posted, text_setting};
use crate::publish::{World, client_of, on_its_channel};
use crate::quota::{Ledger, cost};
use crate::words::Words;
use crate::youtube::{self, Thread};

pub fn comments(
    call: &Invocation,
    folders: &Folders,
    ledger: &mut Ledger,
    world: &mut World,
    words: Words,
) -> Result<Outcome, Failure> {
    // The release each video is, by the video its link names.
    let mut releases: BTreeMap<String, String> = BTreeMap::new();
    for one in call.subject["releases"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|one| Mine::read(one, &call.settings))
    {
        if let Some(video) = one.video {
            releases.entry(video).or_insert(one.id);
        }
    }
    let since = call.subject["since"]
        .as_str()
        .filter(|day| !day.trim().is_empty());
    let open: Vec<String> = call.subject["open"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|id| id.as_str())
        .map(str::to_owned)
        .collect();

    let mut notes = Vec::new();
    let threads = match by_api(call, folders, ledger, world, words, since, &open) {
        Ok(threads) => threads,
        Err(failure) => {
            let videos: Vec<String> = releases.keys().cloned().collect();
            if videos.is_empty() {
                return Err(failure);
            }
            let program = text_setting(&call.settings, "yt_dlp", "yt-dlp");
            let total = videos.len();
            let tell = world.tell;
            let each = |done: usize| {
                let share = 0.1 + 0.85 * done as f64 / total.max(1) as f64;
                tell(Some(share), &words.reading_comment_pages(done, total));
            };
            tell(Some(0.1), &words.reading_comment_pages(0, total));
            let waiting: BTreeSet<&str> = open.iter().map(String::as_str).collect();
            match (world.comment_pages)(&program, &videos, &each) {
                Ok(found) if !found.is_empty() => {
                    notes.push(words.comments_from_pages(&words.failure(&failure)));
                    found
                        .into_iter()
                        .filter(|thread| {
                            waiting.contains(thread.id.as_str())
                                || since
                                    .is_none_or(|since| thread.day().is_none_or(|day| day >= since))
                        })
                        .collect()
                }
                _ => return Err(failure),
            }
        }
    };

    let heard = heard(threads, &releases);
    let answered = heard.iter().filter(|one| one.reply.is_some()).count();
    let mut message = vec![words.comments_read(heard.len(), answered)];
    message.extend(notes);
    Ok(Outcome {
        message: Some(message.join(" ")),
        comments: heard,
        ..Outcome::default()
    })
}

/// The threads as kilna takes them: the audience's alone, each once, under
/// the release its video is.
fn heard(threads: Vec<Thread>, releases: &BTreeMap<String, String>) -> Vec<Heard> {
    let mut seen = BTreeSet::new();
    threads
        .into_iter()
        .filter(|thread| !thread.by_channel && !thread.body.trim().is_empty())
        .filter(|thread| seen.insert(thread.id.clone()))
        .map(|thread| Heard {
            release: thread
                .video
                .as_ref()
                .and_then(|video| releases.get(video))
                .cloned(),
            url: thread.url(),
            id: thread.id,
            author: thread.author,
            body: thread.body,
            at: thread.at,
            reply: thread.answer,
            channel: thread.channel,
            rough: thread.rough,
        })
        .collect()
}

/// Read through the Data API as the space's channel.
fn by_api(
    call: &Invocation,
    folders: &Folders,
    ledger: &mut Ledger,
    world: &mut World,
    words: Words,
    since: Option<&str>,
    open: &[String],
) -> Result<Vec<Thread>, Failure> {
    let client = client_of(call, folders, words)?;
    let token = Token::load(&folders.space)
        .filter(|token| token.client == client.id)
        .ok_or(Failure::SignedOut)?;
    let mut session = Session::new(client, token, Some(folders.space.clone()));
    let mut api = Api::new(&mut *world.transport, &mut session, ledger, world.pause);
    (world.tell)(Some(0.05), &words.checking());
    let channel = youtube::mine(&mut api)?.ok_or_else(|| Failure::Local(words.no_channel()))?;
    on_its_channel(&api, &channel, words)?;
    if !api.ledger.affords(cost::READ) {
        return Err(Failure::DayCannotPay {
            needs: cost::READ,
            left: api.ledger.left(),
        });
    }
    let tell = world.tell;
    tell(Some(0.1), &words.reading_comments(0));
    let mut threads = youtube::threads(&mut api, &channel.id, since, &|read| {
        // Pages come until the day is reached: the bar moves, never fills.
        let share = 0.1 + 0.6 * (1.0 - 1.0 / (1.0 + read as f64 / 200.0));
        tell(Some(share), &words.reading_comments(read));
    })?;

    let read: BTreeSet<&str> = threads.iter().map(|thread| thread.id.as_str()).collect();
    let again: Vec<String> = open
        .iter()
        .filter(|id| !read.contains(id.as_str()))
        .cloned()
        .collect();
    if !again.is_empty() {
        tell(Some(0.75), &words.reading_waiting(again.len()));
        let found = youtube::threads_by_id(&mut api, &channel.id, &again)?;
        threads.extend(found);
    }

    // The rest of a thread's replies, where the channel's answer may be. A
    // refusal here leaves the thread waiting: the next read looks again.
    for thread in threads.iter_mut().filter(|thread| thread.more) {
        if let Ok(answer) = youtube::answer_of(&mut api, &channel.id, &thread.id) {
            thread.answer = answer;
            thread.more = false;
        }
    }
    // Every thread read so is under a video of the signed-in channel.
    let name = Some(channel.title.clone()).filter(|name| !name.is_empty());
    for thread in &mut threads {
        thread.channel.clone_from(&name);
    }
    Ok(threads)
}

pub fn reply(
    call: &Invocation,
    folders: &Folders,
    ledger: &mut Ledger,
    world: &mut World,
    words: Words,
) -> Result<Outcome, Failure> {
    let thread = call.subject["comment"]["id"]
        .as_str()
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .ok_or_else(|| Failure::Local(words.no_thread()))?;
    let text = call.subject["text"]
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .ok_or_else(|| Failure::Local(words.no_answer()))?;
    let client = client_of(call, folders, words)?;
    let token = Token::load(&folders.space)
        .filter(|token| token.client == client.id)
        .ok_or(Failure::SignedOut)?;
    let mut session = Session::new(client, token, Some(folders.space.clone()));
    let mut api = Api::new(&mut *world.transport, &mut session, ledger, world.pause);
    (world.tell)(Some(0.1), &words.checking());
    let channel = youtube::mine(&mut api)?.ok_or_else(|| Failure::Local(words.no_channel()))?;
    on_its_channel(&api, &channel, words)?;
    if !api.ledger.affords(cost::WRITE) {
        return Err(Failure::DayCannotPay {
            needs: cost::WRITE,
            left: api.ledger.left(),
        });
    }
    (world.tell)(Some(0.5), &words.posting());
    let id = youtube::answer(&mut api, thread, text)?;
    Ok(Outcome {
        message: Some(words.answer_posted()),
        posted: Some(Posted {
            id,
            url: call.subject["comment"]["url"].as_str().map(str::to_owned),
        }),
        ..Outcome::default()
    })
}

#[cfg(test)]
mod tests;
