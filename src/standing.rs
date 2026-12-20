//! `availability` and `set_availability` (kilna v0.249): who can still see
//! the space's releases that are out on YouTube, and opening or closing one.
//!
//! YouTube says a video's state to its owner, and of anyone's video that is
//! not private. A video it does not answer for at all is gone - or private on
//! another channel, which it does not tell apart. Two things do: what the
//! plugin itself kept of a video it put on this channel, and YouTube's oEmbed
//! address, which answers "not found" only for a video that is not there.
//! Neither costs a unit. With no such word the release is left out, and says
//! why: a video is called deleted only for sure.
//!
//! Nothing is deleted from here: kilna never asks for it, and a deletion
//! cannot be taken back.

use std::collections::BTreeMap;

use jiff::Timestamp;

use crate::api::{Api, Failure, Request, with_query};
use crate::auth::{Session, Token};
use crate::links::Mine;
use crate::protocol::{Folders, Invocation, Left, Outcome, Standing, flag_setting};
use crate::publish::{World, client_of, on_its_channel};
use crate::quota::{Ledger, cost};
use crate::release::Kept;
use crate::words::Words;
use crate::youtube::{self, Channel, State};

/// YouTube's public card of a video, asked without the sign-in.
const OEMBED: &str = "https://www.youtube.com/oembed";

/// A release that is out, with the video its link names.
pub struct Asked {
    pub mine: Mine,
    pub video: String,
    /// What the plugin kept of it: a video of its channel, when it put it up.
    kept: Kept,
}

impl Asked {
    /// Every release handed whose link is a video; the rest are said under
    /// `left`.
    pub fn every(call: &Invocation, words: Words, left: &mut Vec<Left>) -> Vec<Self> {
        let mut asked = Vec::new();
        for subject in call.subject["releases"].as_array().into_iter().flatten() {
            let Some(mine) = Mine::read(subject, &call.settings) else {
                continue;
            };
            match mine.video.clone() {
                Some(video) => asked.push(Self {
                    mine,
                    video,
                    kept: Kept::of(&subject["release"]),
                }),
                None => left.push(left_out(&mine, words.not_a_video())),
            }
        }
        asked
    }

    /// Whether the plugin knows the video was put on `channel`: the
    /// channel's own video is never hidden from it.
    fn was_on(&self, channel: &Channel) -> bool {
        self.kept.video.as_ref() == Some(&self.video)
            && self.kept.channel.as_ref() == Some(&channel.id)
    }
}

pub fn left_out(mine: &Mine, why: String) -> Left {
    Left {
        title: mine.title.clone(),
        why,
        release: Some(mine.id.clone()),
        url: mine.url.clone(),
    }
}

/// How a video stands, in kilna's words, and what there is to say of it.
fn standing(release: &str, state: &State, now: Timestamp, words: Words) -> Option<Standing> {
    let said = |state: &'static str, reason: Option<String>| {
        Some(Standing {
            release: release.to_owned(),
            state,
            reason,
        })
    };
    // A video YouTube turned down is seen by no one, whatever it was set to.
    if let Some(why) = &state.rejected {
        return said("private", Some(words.rejected(why)));
    }
    match state.privacy.as_deref()? {
        "public" => said("open", None),
        "unlisted" => said("unlisted", None),
        "private" => {
            let booked = state
                .publish_at
                .as_deref()
                .and_then(|at| at.parse::<Timestamp>().ok())
                .filter(|at| *at > now);
            said("private", booked.map(|at| words.goes_public(at)))
        }
        _ => None,
    }
}

/// How each release asked after stands, from what YouTube said of the
/// videos: the ones it said nothing of are told gone from hidden, and what
/// cannot be told is left out with why.
pub fn told(
    api: &mut Api,
    channel: &Channel,
    asked: &[Asked],
    states: &BTreeMap<String, State>,
    now: Timestamp,
    words: Words,
) -> (Vec<Standing>, Vec<Left>) {
    let mut standings = Vec::new();
    let mut left = Vec::new();
    for one in asked {
        let found = match states.get(&one.video) {
            Some(state) => standing(&one.mine.id, state, now, words),
            None if one.was_on(channel) || not_there(api, &one.video) => Some(Standing {
                release: one.mine.id.clone(),
                state: "deleted",
                reason: None,
            }),
            None => None,
        };
        match found {
            Some(found) => standings.push(found),
            None => left.push(left_out(&one.mine, words.not_on_youtube())),
        }
    }
    (standings, left)
}

/// Whether YouTube holds no such video at all. Its card of a private one is
/// refused, not missing; a failure to ask says nothing.
fn not_there(api: &mut Api, video: &str) -> bool {
    let watch = format!("https://www.youtube.com/watch?v={video}");
    let url = with_query(OEMBED, &[("format", "json"), ("url", &watch)]);
    matches!(api.unsigned(Request::new("GET", url)), Ok(answer) if matches!(answer.status, 400 | 404))
}

/// Sign in as the space's channel.
pub fn signed_in(call: &Invocation, folders: &Folders, words: Words) -> Result<Session, Failure> {
    let client = client_of(call, folders, words)?;
    let token = Token::load(&folders.space)
        .filter(|token| token.client == client.id)
        .ok_or(Failure::SignedOut)?;
    Ok(Session::new(client, token, Some(folders.space.clone())))
}

pub fn channel_of(api: &mut Api, words: Words) -> Result<Channel, Failure> {
    let channel = youtube::mine(api)?.ok_or_else(|| Failure::Local(words.no_channel()))?;
    on_its_channel(api, &channel, words)?;
    Ok(channel)
}

/// `availability`: how every release handed stands on YouTube. Nothing is
/// changed there.
pub fn availability(
    call: &Invocation,
    folders: &Folders,
    ledger: &mut Ledger,
    world: &mut World,
    words: Words,
) -> Result<Outcome, Failure> {
    let mut left = Vec::new();
    let asked = Asked::every(call, words, &mut left);
    let handed = asked.len() + left.len();
    let mut standings = Vec::new();
    if !asked.is_empty() {
        let mut session = signed_in(call, folders, words)?;
        let mut api = Api::new(&mut *world.transport, &mut session, ledger, world.pause);
        (world.tell)(Some(0.05), &words.checking());
        let channel = channel_of(&mut api, words)?;
        let mut ids: Vec<String> = asked.iter().map(|one| one.video.clone()).collect();
        ids.sort();
        ids.dedup();
        let needs = youtube::counts_cost(ids.len());
        if !api.ledger.affords(needs) {
            return Err(Failure::DayCannotPay {
                needs,
                left: api.ledger.left(),
            });
        }
        (world.tell)(Some(0.2), &words.reading_standings());
        let states = youtube::states(&mut api, &ids)?;
        let (found, missing) = told(&mut api, &channel, &asked, &states, world.now, words);
        standings = found;
        left.extend(missing);
    }
    Ok(Outcome {
        message: Some(words.standings_read(standings.len(), handed)),
        availability: standings,
        left,
        ..Outcome::default()
    })
}

/// `set_availability`: one release opened to everyone, left by link or
/// closed. The rest of the video's status is sent back as it stood: YouTube
/// drops what an update leaves out.
pub fn set(
    call: &Invocation,
    folders: &Folders,
    ledger: &mut Ledger,
    world: &mut World,
    words: Words,
) -> Result<Outcome, Failure> {
    let privacy = match call.subject["state"].as_str() {
        Some("open") => "public",
        Some("unlisted") => "unlisted",
        Some("private") => "private",
        _ => return Err(Failure::Local(words.never_deletes())),
    };
    let subject = &call.subject["release"];
    let mine =
        Mine::read(subject, &call.settings).ok_or_else(|| Failure::Local(words.bad_subject()))?;
    let stays = |why: String| {
        Ok(Outcome {
            left: vec![left_out(&mine, why)],
            ..Outcome::default()
        })
    };
    let Some(video) = mine.video.clone() else {
        return stays(words.not_a_video());
    };
    let kept = Kept::of(&subject["release"]);

    let mut session = signed_in(call, folders, words)?;
    let mut api = Api::new(&mut *world.transport, &mut session, ledger, world.pause);
    (world.tell)(Some(0.1), &words.checking());
    let channel = channel_of(&mut api, words)?;
    let needs = cost::READ + cost::WRITE;
    if !api.ledger.affords(needs) {
        return Err(Failure::DayCannotPay {
            needs,
            left: api.ledger.left(),
        });
    }
    (world.tell)(Some(0.4), &words.reading_standings());
    let Some(found) = youtube::status_of(&mut api, &video)? else {
        let asked = Asked { mine, video, kept };
        let (availability, left) = told(
            &mut api,
            &channel,
            &[asked],
            &BTreeMap::new(),
            world.now,
            words,
        );
        return Ok(Outcome {
            availability,
            left,
            ..Outcome::default()
        });
    };
    if found.channel != channel.id {
        return stays(words.pin_other_channel());
    }
    let state = if found.state.privacy.as_deref() == Some(privacy) {
        found.state
    } else {
        (world.tell)(Some(0.7), &words.setting_standing());
        // Declared as made with AI is the one mark YouTube takes and never
        // says back: what the plugin kept of the video, else the setting.
        let synthetic = kept
            .synthetic
            .unwrap_or_else(|| flag_setting(&call.settings, "synthetic", true));
        youtube::set_privacy(&mut api, &video, &found.status, privacy, synthetic)?
    };
    let Some(now) = standing(&mine.id, &state, world.now, words) else {
        return stays(words.not_on_youtube());
    };
    Ok(Outcome {
        availability: vec![now],
        ..Outcome::default()
    })
}

#[cfg(test)]
mod tests;
