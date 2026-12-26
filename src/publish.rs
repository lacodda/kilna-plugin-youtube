//! The calls kilna makes: sign a space in, check it, put a release out -
//! and find its releases on the channel, in `links`.

use std::path::PathBuf;
use std::time::Duration;

use jiff::Timestamp;

use crate::api::{Api, Failure, Transport};
use crate::auth::{self, Client, Session, Token};
use crate::cover;
use crate::journal::Journal;
use crate::playlists;
use crate::protocol::{
    ChannelPlaylist, Folders, Invocation, Outcome, Quota, Released, flag_setting, number_setting,
    text_setting,
};
use crate::quota::{self, Ledger, cost};
use crate::release::{CoverMark, Kept, Place, Step};
use crate::text;
use crate::words::Words;
use crate::youtube::{self, Channel, Listed, Upload, Video};

/// What a run needs of the world; a test hands its own.
/// How the counts of videos are read from their pages: the program, the
/// videos, and what to tell as they are read.
pub type Pages<'a> = dyn Fn(
        &str,
        &[String],
        &dyn Fn(usize),
    ) -> Result<std::collections::BTreeMap<String, crate::youtube::Counts>, String>
    + 'a;

/// Read the comment threads under videos from their pages: the way round a
/// refusal of the API for `comments`.
pub type CommentPages<'a> =
    dyn Fn(&str, &[String], &dyn Fn(usize)) -> Result<Vec<crate::youtube::Thread>, String> + 'a;

pub struct World<'a> {
    pub transport: &'a mut dyn Transport,
    pub pause: &'a dyn Fn(Duration),
    pub open: &'a dyn Fn(&str) -> Result<(), String>,
    pub tell: &'a dyn Fn(Option<f64>, &str),
    /// Read videos' public counts from their pages, by a yt-dlp named by
    /// path or on PATH, saying how many so far (v0.227).
    pub pages: &'a Pages<'a>,
    /// Read the comments under videos from their pages, by the same yt-dlp,
    /// saying how many videos so far (v0.228).
    pub comment_pages: &'a CommentPages<'a>,
    pub now: Timestamp,
    /// The Pacific day the quota is counted on.
    pub quota_day: String,
}

/// How long a sign-in waits for the browser: kilna gives it ten minutes.
const SIGN_IN_WITHIN: Duration = Duration::from_secs(540);
/// How long a short's cover waits for YouTube to finish the short.
const PROCESSING_TRIES: u32 = 20;
const PROCESSING_EVERY: Duration = Duration::from_secs(15);

pub fn run(call: &Invocation, world: &mut World) -> Outcome {
    let words = Words::of(call.language.as_deref());
    if !matches!(
        call.command.as_str(),
        "publish"
            | "sign_in"
            | "check"
            | "links"
            | "numbers"
            | "comments"
            | "reply"
            | "pins"
            | "availability"
            | "set_availability"
            | "playlists"
            | "set_playlists"
    ) {
        return Outcome::failed(words.unknown(&call.command));
    }
    let Some(folders) = &call.folders else {
        return Outcome::failed(words.no_folders());
    };
    let limit = number_setting(&call.settings, "daily_quota", 10_000.0).round() as u32;
    let uploads = number_setting(
        &call.settings,
        "daily_uploads",
        f64::from(quota::UPLOADS_A_DAY),
    )
    .round() as u32;
    let mut ledger = Ledger::open_on(&folders.machine, limit, &world.quota_day).allowing(uploads);
    let done = match call.command.as_str() {
        "publish" => publish(call, folders, &mut ledger, world, words),
        "sign_in" => sign_in(call, folders, &mut ledger, world, words),
        "links" => crate::links::links(call, folders, &mut ledger, world, words),
        "numbers" => crate::numbers::numbers(call, folders, &mut ledger, world, words),
        "comments" => crate::comments::comments(call, folders, &mut ledger, world, words),
        "reply" => crate::comments::reply(call, folders, &mut ledger, world, words),
        "pins" => crate::pins::pins(call, folders, &mut ledger, world, words),
        "availability" => crate::standing::availability(call, folders, &mut ledger, world, words),
        "set_availability" => crate::standing::set(call, folders, &mut ledger, world, words),
        "playlists" => playlists::read(call, folders, &mut ledger, world, words),
        "set_playlists" => playlists::set(call, folders, &mut ledger, world, words),
        _ => check(call, folders, &mut ledger, world, words),
    };
    // The allowance a run stopped at is the one kilna is told of.
    let of_uploads = done.as_ref().is_err_and(Failure::of_uploads);
    let mut outcome = done.unwrap_or_else(|failure| stopped(&failure, world.now, words));
    outcome.quota = Some(if of_uploads {
        Quota {
            used: 0.0,
            left: f64::from(ledger.uploads_left()),
            unit: "uploads".to_owned(),
        }
    } else {
        Quota {
            used: f64::from(ledger.spent),
            left: f64::from(ledger.left()),
            unit: "units".to_owned(),
        }
    });
    outcome
}

/// A run that failed, said - and, when the release can go round it by hand,
/// why it stopped, with the time the quota turns on this machine's clock.
fn stopped(failure: &Failure, now: Timestamp, words: Words) -> Outcome {
    let mut said = words.failure(failure);
    let stop = failure.stop();
    if stop == Some("quota") {
        let at = quota::turns_at(now);
        if !at.is_empty() {
            said = format!("{said} {}", words.turns_here(&at));
        }
    }
    Outcome {
        stop,
        ..Outcome::failed(said)
    }
}

/// The space's channel is the one it signed in to: a sign-in that now
/// reaches another puts nothing on it.
pub(crate) fn on_its_channel(api: &Api, channel: &Channel, words: Words) -> Result<(), Failure> {
    match api.session.token.channel.clone() {
        Some(kept) if kept != channel.id => {
            let was = api.session.token.account.clone().unwrap_or(kept);
            Err(Failure::Local(
                words.another_channel(&was, &channel.account()),
            ))
        }
        _ => Ok(()),
    }
}

pub(crate) fn client_of(
    call: &Invocation,
    folders: &Folders,
    words: Words,
) -> Result<Client, Failure> {
    Client::of_machine(
        &text_setting(&call.settings, "client", ""),
        &folders.machine,
        words,
    )
}

fn sign_in(
    call: &Invocation,
    folders: &Folders,
    ledger: &mut Ledger,
    world: &mut World,
    words: Words,
) -> Result<Outcome, Failure> {
    let client = client_of(call, folders, words)?;
    (world.tell)(None, &words.opening_browser());
    let token = auth::sign_in(
        &mut *world.transport,
        &client,
        words,
        world.open,
        SIGN_IN_WITHIN,
    )?;
    // Not kept until YouTube says which channel it is: a sign-in to an
    // account with no channel leaves the space as it was.
    let mut session = Session::new(client, token, None);
    let channel = {
        let mut api = Api::new(&mut *world.transport, &mut session, ledger, world.pause);
        youtube::mine(&mut api)?
    }
    .ok_or_else(|| Failure::Local(words.no_channel()))?;
    session.token.channel = Some(channel.id.clone());
    session.token.account = Some(channel.account());
    session
        .token
        .save(&folders.space)
        .map_err(|cause| Failure::Local(cause.to_string()))?;
    Ok(Outcome {
        account: Some(channel.account()),
        ..Outcome::default()
    })
}

fn check(
    call: &Invocation,
    folders: &Folders,
    ledger: &mut Ledger,
    world: &mut World,
    words: Words,
) -> Result<Outcome, Failure> {
    let client = client_of(call, folders, words)?;
    // No account is how kilna hears "not signed in", and says it in its own
    // words; the plugin adds only what kilna cannot know.
    let Some(token) = Token::load(&folders.space).filter(|token| token.client == client.id) else {
        return Ok(Outcome::default());
    };
    let mut session = Session::new(client, token, Some(folders.space.clone()));
    let found = {
        let mut api = Api::new(&mut *world.transport, &mut session, ledger, world.pause);
        youtube::mine(&mut api)
    };
    let channel = match found {
        Ok(Some(channel)) => channel,
        Ok(None) => return Err(Failure::Local(words.no_channel())),
        Err(Failure::SignedOut) => {
            return Ok(Outcome {
                message: Some(words.sign_in_lapsed()),
                ..Outcome::default()
            });
        }
        Err(other) => return Err(other),
    };
    let message = match session.token.channel.clone() {
        Some(kept) if kept != channel.id => Some(words.another_channel(
            session.token.account.as_deref().unwrap_or(&kept),
            &channel.account(),
        )),
        _ => {
            session.token.channel = Some(channel.id.clone());
            session.token.account = Some(channel.account());
            session.keep();
            None
        }
    };
    Ok(Outcome {
        account: Some(channel.account()),
        message,
        ..Outcome::default()
    })
}

/// The file a release takes, there and not empty.
fn ready_file(step: &Step, words: Words) -> Result<(PathBuf, u64, CoverMark), Failure> {
    let path = step
        .file
        .clone()
        .ok_or_else(|| Failure::Local(words.no_video()))?;
    let missing = || Failure::Local(words.no_file(&path.display().to_string()));
    let size = std::fs::metadata(&path)
        .ok()
        .filter(|meta| meta.is_file() && meta.len() > 0)
        .map(|meta| meta.len())
        .ok_or_else(missing)?;
    let mark = CoverMark::of(&path).ok_or_else(missing)?;
    Ok((path, size, mark))
}

/// What the run may spend after the upload: the cover, and a short's wait
/// for it; the playlists, read once and each added to - made first when
/// missing ones are made.
fn extras(step: &Step, make: bool) -> u32 {
    let mut units = 0;
    if step.cover.is_some() {
        units += cost::WRITE;
        if step.short {
            units += PROCESSING_TRIES * cost::READ;
        }
    }
    if !step.playlists.is_empty() {
        let each = if make { 2 * cost::WRITE } else { cost::WRITE };
        units += cost::READ + step.playlists.len() as u32 * each;
    }
    units
}

/// How a video came to be the release's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Came {
    /// This run sent it.
    Sent,
    /// It was on the channel under the release's title.
    Found,
    /// An earlier run put it out.
    Again,
}

fn publish(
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
    let step = Step::read(&call.subject, &call.settings)
        .ok_or_else(|| Failure::Local(words.bad_subject()))?;
    let problems = text::problems(&step.title, &step.description);
    if !problems.is_empty() {
        let said: Vec<String> = problems.iter().map(|one| words.problem(one)).collect();
        return Err(Failure::Local(words.not_sent(&said.join("; "))));
    }
    let make = flag_setting(&call.settings, "make_playlists", false);
    let mut journal = Journal::open(&folders.space);
    let known = step
        .kept
        .video
        .clone()
        .or_else(|| journal.video(&step.release));
    if known.is_none() {
        // Said before a unit is spent.
        ready_file(&step, words)?;
    }

    let mut session = Session::new(client, token, Some(folders.space.clone()));
    let pause = world.pause;
    let mut api = Api::new(&mut *world.transport, &mut session, ledger, pause);
    (world.tell)(Some(0.02), &words.checking());
    let channel = youtube::mine(&mut api)?.ok_or_else(|| Failure::Local(words.no_channel()))?;
    on_its_channel(&api, &channel, words)?;

    if let Some(id) = known {
        match youtube::video(&mut api, &id)? {
            Some(video) => {
                return Ok(finish(
                    &mut api,
                    world.tell,
                    world.now,
                    words,
                    &step,
                    &channel,
                    video,
                    Came::Again,
                    make,
                ));
            }
            // Gone from the channel: it is put out anew.
            None => journal.forget(&step.release),
        }
    }

    let (path, size, mark) = ready_file(&step, words)?;
    let resume = journal.session(&step.release, &mark);
    // The whole run is paid for before anything is listed or sent: a run
    // the day cannot finish stops here, not halfway. The day's uploads are
    // asked for only where one is opened: a video already on the channel is
    // linked without any.
    let listing = if resume.is_none() {
        youtube::listing_cost(channel.videos)
    } else {
        0
    };
    let needs = listing + extras(&step, make);
    if !api.ledger.affords(needs) {
        return Err(Failure::DayCannotPay {
            needs,
            left: api.ledger.left(),
        });
    }

    // An upload taken up again is this release's own; anything else is
    // first looked for on the channel, where the owner may have put it.
    if resume.is_none()
        && let Some(playlist) = channel.uploads.clone()
    {
        (world.tell)(Some(0.05), &words.looking());
        let videos = youtube::uploads(&mut api, &playlist)?;
        let found = youtube::titled(&videos, &step.title);
        match found.as_slice() {
            [] => {}
            [one] => {
                let video = (*one).clone();
                return Ok(finish(
                    &mut api,
                    world.tell,
                    world.now,
                    words,
                    &step,
                    &channel,
                    video,
                    Came::Found,
                    make,
                ));
            }
            many => return Err(Failure::Local(words.twins(many.len(), &step.title))),
        }
    }

    (world.tell)(Some(0.08), &words.sending());
    let tell = world.tell;
    let sending = words.sending();
    let progress = |share: f64| tell(Some(0.08 + share * 0.77), &sending);
    let mut open = resume;
    let video = loop {
        let (address, fresh) = match open.take() {
            Some(address) => (address, false),
            None => {
                let address = youtube::open_upload(&mut api, &path, size, step.body(world.now))?;
                journal.started(&step.release, mark.clone(), &address);
                (address, true)
            }
        };
        match youtube::send_file(&mut api, &address, &path, size, fresh, &progress)? {
            Upload::Done(video) => break video,
            // The upload an earlier run left open is gone: a new one.
            Upload::Expired if !fresh => journal.forget(&step.release),
            Upload::Expired => {
                journal.forget(&step.release);
                return Err(Failure::Refused {
                    status: 404,
                    reason: "uploadExpired".to_owned(),
                    message: "YouTube dropped the upload it had just opened".to_owned(),
                });
            }
        }
    };
    journal.sent(&step.release, &video.id);
    Ok(finish(
        &mut api,
        world.tell,
        world.now,
        words,
        &step,
        &channel,
        video,
        Came::Sent,
        make,
    ))
}

/// Everything after the video is on the channel: what it wears, where it is
/// listed, what kilna keeps. Nothing here fails the run - the video is out,
/// and its link must reach kilna; what did not go is said.
#[allow(clippy::too_many_arguments)]
fn finish(
    api: &mut Api,
    tell: &dyn Fn(Option<f64>, &str),
    now: Timestamp,
    words: Words,
    step: &Step,
    channel: &Channel,
    video: Video,
    came: Came,
    make: bool,
) -> Outcome {
    let mut kept: Kept = step.kept.clone();
    let mut notes = Vec::new();
    let link = text::link_for(step.short, &video.id);
    kept.video = Some(video.id.clone());
    kept.channel = Some(channel.id.clone());
    if video.publish_at.is_some() || came != Came::Again {
        kept.publish_at.clone_from(&video.publish_at);
    }
    match came {
        Came::Sent => {
            kept.found = false;
            kept.uploaded = Some(now.to_string());
            kept.synthetic = Some(step.synthetic);
            kept.paid_promotion = Some(false);
            notes.push(words.sent(&link));
            if step.synthetic {
                notes.push(words.declared());
            }
        }
        Came::Found => {
            kept.found = true;
            notes.push(words.already_there(&link));
        }
        Came::Again => {}
    }
    let mut joined = Vec::new();
    // A video found on the channel is the owner's own: linked, nothing put
    // on it.
    if !kept.found {
        cover_on(api, tell, words, step, &video, &mut kept, &mut notes);
        joined = playlists_on(api, words, step, &video, &mut kept, &mut notes, make);
    }
    if notes.is_empty() {
        notes.push(words.nothing_left(&link));
    }
    let out_on = video.is_public().then(|| {
        let published = video
            .published
            .as_deref()
            .and_then(|at| at.parse::<Timestamp>().ok())
            .unwrap_or(now);
        step.day_of(published)
    });
    Outcome {
        message: Some(notes.join(" ")),
        released: Some(Released { url: link, out_on }),
        meta: kept.to_map(),
        playlists: joined,
        ..Outcome::default()
    }
}

fn why(words: Words, failure: &Failure) -> String {
    match failure {
        Failure::Refused { reason, .. } if !reason.is_empty() => reason.clone(),
        other => words.failure(other),
    }
}

fn cover_on(
    api: &mut Api,
    tell: &dyn Fn(Option<f64>, &str),
    words: Words,
    step: &Step,
    video: &Video,
    kept: &mut Kept,
    notes: &mut Vec<String>,
) {
    let Some(path) = &step.cover else {
        return;
    };
    let Some(mark) = CoverMark::of(path) else {
        return;
    };
    if kept.cover.as_ref() == Some(&mark) {
        kept.cover_waits = false;
        return;
    }
    // A short wears its cover only when it is put on after YouTube has
    // processed it; any sooner, Shorts show a frame of the video instead.
    if step.short {
        let processed = match video.processed() {
            Some(done) => Some(done),
            None => {
                tell(Some(0.88), &words.waiting_processing());
                match youtube::wait_processed(api, &video.id, PROCESSING_TRIES, PROCESSING_EVERY) {
                    Ok(found) => found.and_then(|one| one.processed()),
                    Err(failure) => {
                        kept.cover_waits = true;
                        notes.push(words.after_upload(words.the_cover(), &words.failure(&failure)));
                        return;
                    }
                }
            }
        };
        match processed {
            Some(true) => {}
            Some(false) => {
                notes.push(words.processing_failed());
                return;
            }
            None => {
                kept.cover_waits = true;
                notes.push(words.cover_waits());
                return;
            }
        }
    }
    tell(Some(0.92), &words.sending());
    let fitted = match cover::fit(path) {
        Ok(fitted) => fitted,
        Err(cause) => {
            notes.push(words.cover_not_set(&cause));
            return;
        }
    };
    match youtube::set_cover(api, &video.id, fitted.0, fitted.1) {
        Ok(()) => {
            kept.cover = Some(mark);
            kept.cover_waits = false;
            notes.push(words.cover_set());
        }
        Err(failure) => notes.push(words.cover_not_set(&why(words, &failure))),
    }
}

/// Put the video in the playlists it goes in and is not in yet. Which ones
/// they are there, each with its page, is what kilna keeps of them.
fn playlists_on(
    api: &mut Api,
    words: Words,
    step: &Step,
    video: &Video,
    kept: &mut Kept,
    notes: &mut Vec<String>,
    make: bool,
) -> Vec<ChannelPlaylist> {
    let mut wanted: Vec<&Place> = Vec::new();
    for place in &step.playlists {
        let key = text::playlist_key(&place.name);
        let done = kept
            .playlists
            .iter()
            .any(|one| text::playlist_key(one) == key);
        let twice = wanted
            .iter()
            .any(|one| text::playlist_key(&one.name) == key);
        if !done && !twice && !key.is_empty() {
            wanted.push(place);
        }
    }
    let mut joined = Vec::new();
    if wanted.is_empty() {
        return joined;
    }
    let failed =
        |failure: &Failure| words.after_upload(words.the_playlists(), &words.failure(failure));
    let mut listed = match youtube::playlists(api) {
        Ok(listed) => listed,
        Err(failure) => {
            notes.push(failed(&failure));
            return joined;
        }
    };
    let mut added = Vec::new();
    let mut missing = Vec::new();
    for place in wanted {
        // By its page first: it may go by another name there.
        let key = text::playlist_key(&place.name);
        let found = place
            .page
            .as_ref()
            .and_then(|page| listed.iter().find(|one| one.id == *page))
            .or_else(|| {
                listed
                    .iter()
                    .find(|one| text::playlist_key(&one.title) == key)
            })
            .cloned();
        let there = match found {
            Some(there) => there,
            None if make => {
                let made = youtube::make_playlist(api, &place.name, &place.description);
                match made {
                    Ok(id) => {
                        let there = Listed {
                            id,
                            title: place.name.clone(),
                            description: place.description.clone(),
                            ..Listed::default()
                        };
                        listed.push(there.clone());
                        there
                    }
                    Err(failure) => {
                        notes.push(failed(&failure));
                        break;
                    }
                }
            }
            None => {
                missing.push(place.name.clone());
                continue;
            }
        };
        let at = (place.first && there.count > 0).then_some(0);
        let put = match youtube::put_in(api, &there.id, &video.id, at) {
            Err(failure) if at.is_some() && playlists::keeps_its_order(&failure) => {
                youtube::put_in(api, &there.id, &video.id, None)
            }
            other => other,
        };
        match put {
            Ok(_) => {
                kept.playlists.push(place.name.clone());
                added.push(place.name.clone());
                joined.push(playlists::said(&there, place.playlist.clone(), None));
            }
            Err(failure) => {
                notes.push(failed(&failure));
                break;
            }
        }
    }
    if !added.is_empty() {
        notes.push(words.added_to(&added.join(", ")));
    }
    if !missing.is_empty() {
        notes.push(words.no_playlist(&missing.join(", ")));
    }
    joined
}

#[cfg(test)]
mod tests;
