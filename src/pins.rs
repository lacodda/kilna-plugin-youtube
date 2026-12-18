//! `pins` (kilna v0.229): each release's pinned comment, put up under its
//! video as the channel's own comment.
//!
//! kilna asks twice. First it hands the releases that are out, and the
//! plugin looks: a release whose pinned comment it put up before, as the
//! words now say it, is passed over for nothing; the rest are looked for
//! under their videos, a unit each, and come back as `post` - the channel
//! has no comment there - `change` - it has one, saying something else - or
//! `found` - it says the words already. Nothing is written. Then kilna
//! hands the ones the person chose, under `act`, and each is put up or
//! changed in place: fifty units. YouTube lets no program pin a comment,
//! so a new one is pinned by hand; a changed one keeps its pin.

use std::collections::BTreeMap;

use serde_json::{Map, Value};

use crate::api::{Api, Failure};
use crate::auth::{Session, Token};
use crate::links::Mine;
use crate::protocol::{Folders, Invocation, Left, Outcome, Pin, text_setting};
use crate::publish::{World, client_of, on_its_channel};
use crate::quota::{Ledger, cost};
use crate::release::{Kept, PinMark, text_field};
use crate::words::Words;
use crate::youtube::{self, Channel, Standing};

/// A release out with a video and a pinned comment written.
struct Pinned {
    release: String,
    title: String,
    video: String,
    text: String,
    kept: Kept,
}

impl Pinned {
    fn url(&self, comment: &str) -> String {
        format!(
            "https://www.youtube.com/watch?v={}&lc={comment}",
            self.video
        )
    }

    /// What the plugin keeps of the release once `comment` says its words.
    fn meta(&self, comment: &str) -> Map<String, Value> {
        let mut kept = self.kept.clone();
        kept.pin = Some(PinMark {
            id: comment.to_owned(),
            text: self.text.clone(),
        });
        kept.to_map()
    }

    fn left(&self, why: String) -> Left {
        Left {
            title: self.title.clone(),
            why,
            release: Some(self.release.clone()),
            url: None,
        }
    }

    fn pin(&self, how: &'static str) -> Pin {
        Pin {
            release: self.release.clone(),
            how,
            text: self.text.clone(),
            comment: None,
            was: None,
            url: None,
            meta: Map::new(),
        }
    }
}

/// Two texts that say the same, whatever their spaces and line ends.
fn same_text(a: &str, b: &str) -> bool {
    a.split_whitespace().eq(b.split_whitespace())
}

/// The releases handed that are out with a video and a pinned comment.
fn pinned(call: &Invocation) -> Vec<Pinned> {
    let field = text_setting(&call.settings, "pinned_field", "pinned");
    call.subject["releases"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|subject| {
            let mine = Mine::read(subject, &call.settings)?;
            let video = mine.video?;
            let text = text_field(subject, &field);
            (!text.is_empty()).then(|| Pinned {
                release: mine.id,
                title: mine.title,
                video,
                text,
                kept: Kept::of(&subject["release"]),
            })
        })
        .collect()
}

pub fn pins(
    call: &Invocation,
    folders: &Folders,
    ledger: &mut Ledger,
    world: &mut World,
    words: Words,
) -> Result<Outcome, Failure> {
    let every = pinned(call);
    match call.subject["act"].as_array() {
        Some(chosen) => act(call, folders, ledger, world, words, every, chosen),
        None => look(call, folders, ledger, world, words, every),
    }
}

/// Sign in as the space's channel.
fn signed_in(call: &Invocation, folders: &Folders, words: Words) -> Result<Session, Failure> {
    let client = client_of(call, folders, words)?;
    let token = Token::load(&folders.space)
        .filter(|token| token.client == client.id)
        .ok_or(Failure::SignedOut)?;
    Ok(Session::new(client, token, Some(folders.space.clone())))
}

fn channel_of(api: &mut Api, words: Words) -> Result<Channel, Failure> {
    let channel = youtube::mine(api)?.ok_or_else(|| Failure::Local(words.no_channel()))?;
    on_its_channel(api, &channel, words)?;
    Ok(channel)
}

fn look(
    call: &Invocation,
    folders: &Folders,
    ledger: &mut Ledger,
    world: &mut World,
    words: Words,
    every: Vec<Pinned>,
) -> Result<Outcome, Failure> {
    // One put up before, as the words now say it, costs nothing to pass over.
    let (up, due): (Vec<Pinned>, Vec<Pinned>) = every.into_iter().partition(|one| {
        one.kept
            .pin
            .as_ref()
            .is_some_and(|pin| same_text(&pin.text, &one.text))
    });
    if due.is_empty() {
        return Ok(Outcome {
            message: Some(words.pins_up(up.len())),
            ..Outcome::default()
        });
    }
    let mut session = signed_in(call, folders, words)?;
    let mut api = Api::new(&mut *world.transport, &mut session, ledger, world.pause);
    (world.tell)(Some(0.05), &words.checking());
    let channel = channel_of(&mut api, words)?;
    let videos: Vec<String> = due.iter().map(|one| one.video.clone()).collect();
    let needs = youtube::standings_cost(videos.len());
    if !api.ledger.affords(needs) {
        return Err(Failure::DayCannotPay {
            needs,
            left: api.ledger.left(),
        });
    }
    let standings: BTreeMap<String, Standing> = youtube::standings(&mut api, &videos)?;

    let mut outcome = Outcome::default();
    let total = due.len();
    for (done, one) in due.iter().enumerate() {
        (world.tell)(
            Some(0.1 + 0.85 * done as f64 / total as f64),
            &words.looking_under(done, total),
        );
        let why = match standings.get(&one.video) {
            None => Some(words.pin_no_video()),
            Some(standing) if standing.channel != channel.id => Some(words.pin_other_channel()),
            Some(standing) if !standing.public => Some(words.pin_not_public()),
            Some(_) => None,
        };
        if let Some(why) = why {
            outcome.left.push(one.left(why));
            continue;
        }
        // One put up before, with other words now: changed where it stands.
        if let Some(kept) = &one.kept.pin {
            outcome.pins.push(Pin {
                comment: Some(kept.id.clone()),
                was: Some(kept.text.clone()),
                url: Some(one.url(&kept.id)),
                ..one.pin("change")
            });
            continue;
        }
        if !api.ledger.affords(cost::READ) {
            outcome
                .left
                .push(one.left(words.failure(&Failure::DayCannotPay {
                    needs: cost::READ,
                    left: api.ledger.left(),
                })));
            continue;
        }
        let own = youtube::own_comments(&mut api, &one.video, &channel.id)?;
        if let Some((id, _)) = own.iter().find(|(_, text)| same_text(text, &one.text)) {
            outcome.pins.push(Pin {
                comment: Some(id.clone()),
                url: Some(one.url(id)),
                meta: one.meta(id),
                ..one.pin("found")
            });
            continue;
        }
        match own.as_slice() {
            [] => outcome.pins.push(one.pin("post")),
            [(id, text)] => outcome.pins.push(Pin {
                comment: Some(id.clone()),
                was: Some(text.clone()),
                url: Some(one.url(id)),
                ..one.pin("change")
            }),
            several => outcome
                .left
                .push(one.left(words.pin_crowded(several.len()))),
        }
    }
    let count = |how: &str| outcome.pins.iter().filter(|pin| pin.how == how).count();
    let (post, change, found) = (count("post"), count("change"), count("found"));
    let units = u32::try_from(post + change).unwrap_or(u32::MAX) * cost::WRITE;
    outcome.message =
        Some(words.pins_looked(post, change, found + up.len(), units, api.ledger.left()));
    Ok(outcome)
}

fn act(
    call: &Invocation,
    folders: &Folders,
    ledger: &mut Ledger,
    world: &mut World,
    words: Words,
    every: Vec<Pinned>,
    chosen: &[Value],
) -> Result<Outcome, Failure> {
    let by_release: BTreeMap<&str, &Pinned> = every
        .iter()
        .map(|one| (one.release.as_str(), one))
        .collect();
    let chosen: Vec<(&Pinned, &str, Option<&str>)> = chosen
        .iter()
        .filter_map(|one| {
            let pinned = by_release.get(one["release"].as_str()?)?;
            let how = one["how"].as_str()?;
            Some((*pinned, how, one["comment"].as_str()))
        })
        .collect();
    if chosen.is_empty() {
        return Ok(Outcome {
            message: Some(words.pins_done(0, 0)),
            ..Outcome::default()
        });
    }
    let mut session = signed_in(call, folders, words)?;
    let mut api = Api::new(&mut *world.transport, &mut session, ledger, world.pause);
    (world.tell)(Some(0.05), &words.checking());
    channel_of(&mut api, words)?;

    let mut outcome = Outcome::default();
    let total = chosen.len();
    // A failure that stops one stops the rest the same way: the day spent,
    // the sign-in gone. What was put up before it is kept all the same.
    let mut stopped: Option<String> = None;
    for (done, (one, how, comment)) in chosen.into_iter().enumerate() {
        (world.tell)(
            Some(0.1 + 0.85 * done as f64 / total as f64),
            &words.posting_pins(done, total),
        );
        if let Some(why) = &stopped {
            outcome.left.push(one.left(why.clone()));
            continue;
        }
        let comment = comment.or(one.kept.pin.as_ref().map(|pin| pin.id.as_str()));
        let put = match (how, comment) {
            ("change", Some(id)) => match youtube::change_comment(&mut api, id, &one.text) {
                Ok(()) => Ok(("changed", id.to_owned())),
                // The comment was taken down there since: kilna still says
                // the release has one, so it goes up anew.
                Err(Failure::Refused { status: 404, .. }) => {
                    youtube::post_comment(&mut api, &one.video, &one.text).map(|id| ("posted", id))
                }
                Err(failure) => Err(failure),
            },
            _ => youtube::post_comment(&mut api, &one.video, &one.text).map(|id| ("posted", id)),
        };
        match put {
            Ok((how, id)) => outcome.pins.push(Pin {
                comment: Some(id.clone()),
                url: Some(one.url(&id)),
                meta: one.meta(&id),
                ..one.pin(how)
            }),
            Err(failure) => {
                let why = words.failure(&failure);
                if failure.stop().is_some() {
                    stopped = Some(why.clone());
                }
                outcome.left.push(one.left(why));
            }
        }
    }
    let count = |how: &str| outcome.pins.iter().filter(|pin| pin.how == how).count();
    outcome.message = Some(words.pins_done(count("posted"), count("changed")));
    Ok(outcome)
}

#[cfg(test)]
mod tests;
