//! `playlists` and `set_playlists` (kilna v0.253): the channel's playlists
//! with what is in them, and bringing one to what kilna keeps.
//!
//! `set_playlists` is told how a playlist is to stand, not what to do: it
//! reads the playlist again and makes the fewest changes that get it there.
//! Asked twice it changes nothing the second time, and cut short by the day's
//! quota - a change costs fifty units, two hundred a day - it goes on from
//! where it stopped when asked again.
//!
//! Only kilna's videos are moved about. One no release of the space links
//! stays in its playlist where it stands, and a playlist is never deleted.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde_json::Value;

use crate::api::{Api, Failure};
use crate::links::Mine;
use crate::protocol::{ChannelItem, ChannelPlaylist, Folders, Invocation, Left, Outcome};
use crate::publish::World;
use crate::quota::{Ledger, cost};
use crate::standing::{channel_of, signed_in};
use crate::text;
use crate::words::Words;
use crate::youtube::{self, Entry, Listed};

/// What each change costs, for kilna to say before it is asked for.
pub fn prices() -> BTreeMap<&'static str, f64> {
    ["make", "change", "add", "remove", "move"]
        .into_iter()
        .map(|act| (act, f64::from(cost::WRITE)))
        .collect()
}

/// The space's releases that are videos of the channel.
struct Videos {
    /// The release of each video.
    release: HashMap<String, String>,
    /// The video of each release, and what the release is called.
    video: HashMap<String, (String, String)>,
}

impl Videos {
    fn read(call: &Invocation) -> Self {
        let mut found = Self {
            release: HashMap::new(),
            video: HashMap::new(),
        };
        for subject in call.subject["releases"].as_array().into_iter().flatten() {
            let Some(mine) = Mine::read(subject, &call.settings) else {
                continue;
            };
            if let Some(video) = mine.video {
                found
                    .release
                    .entry(video.clone())
                    .or_insert_with(|| mine.id.clone());
                found.video.insert(mine.id, (video, mine.title));
            }
        }
        found
    }

    fn said(&self, entry: &Entry) -> ChannelItem {
        ChannelItem {
            url: format!("https://www.youtube.com/watch?v={}", entry.video),
            title: entry.title.clone(),
            release: self.release.get(&entry.video).cloned(),
        }
    }
}

/// A playlist's page.
pub fn page_of(id: &str) -> String {
    format!("https://www.youtube.com/playlist?list={id}")
}

/// A playlist as kilna is told it.
pub fn said(
    listed: &Listed,
    playlist: Option<String>,
    items: Option<Vec<ChannelItem>>,
) -> ChannelPlaylist {
    ChannelPlaylist {
        id: listed.id.clone(),
        url: page_of(&listed.id),
        title: listed.title.clone(),
        description: listed.description.clone(),
        state: match listed.privacy.as_deref() {
            Some("private") => "private",
            Some("unlisted") => "unlisted",
            _ => "open",
        },
        playlist,
        featured: None,
        items,
    }
}

/// `playlists`: every playlist of the channel with what is in it. Nothing is
/// changed there.
pub fn read(
    call: &Invocation,
    folders: &Folders,
    ledger: &mut Ledger,
    world: &mut World,
    words: Words,
) -> Result<Outcome, Failure> {
    let videos = Videos::read(call);
    // The ones whose page kilna keeps already: a name may have changed.
    let pages: HashMap<String, String> = call.subject["playlists"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|one| {
            let page = text::playlist_of_link(one["url"].as_str()?)?;
            Some((page, one["id"].as_str()?.to_owned()))
        })
        .collect();
    let mut session = signed_in(call, folders, words)?;
    let mut api = Api::new(&mut *world.transport, &mut session, ledger, world.pause);
    (world.tell)(Some(0.02), &words.checking());
    channel_of(&mut api, words)?;
    let listed = youtube::playlists(&mut api)?;
    let needs = listed.iter().map(youtube::entries_cost).sum::<u32>() + cost::READ;
    if !api.ledger.affords(needs) {
        return Err(Failure::DayCannotPay {
            needs,
            left: api.ledger.left(),
        });
    }
    // The page's sections are the least of what is read: without them the
    // playlists are still worth having.
    let front = youtube::front_page(&mut api).ok();
    let mut found = Vec::new();
    let mut inside = 0;
    for (at, one) in listed.iter().enumerate() {
        let share = 0.05 + 0.95 * at as f64 / listed.len() as f64;
        (world.tell)(Some(share), &words.reading_playlist(&one.title));
        let entries = if one.count == 0 {
            Vec::new()
        } else {
            youtube::entries(&mut api, &one.id)?
        };
        inside += entries.len();
        let items = entries.iter().map(|entry| videos.said(entry)).collect();
        found.push(ChannelPlaylist {
            featured: front.as_ref().map(|ids| ids.contains(&one.id)),
            ..said(one, pages.get(&one.id).cloned(), Some(items))
        });
    }
    Ok(Outcome {
        message: Some(words.playlists_read(found.len(), inside)),
        playlists: found,
        prices: prices(),
        ..Outcome::default()
    })
}

/// One change of what is in a playlist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Remove {
        entry: String,
        video: String,
    },
    /// Put a video in at a place; at the end, with none.
    Add {
        video: String,
        at: Option<usize>,
    },
    Move {
        entry: String,
        video: String,
        at: usize,
    },
}

/// The fewest changes that bring `now` to hold `wanted`: what kilna knows
/// and does not want is taken out, what is missing put in by its neighbour,
/// and, when `order` is asked for, as few videos moved as put the rest in
/// their order. A video kilna does not know stays where it stands.
pub fn changes(
    now: &[Entry],
    wanted: &[String],
    known: &dyn Fn(&str) -> bool,
    order: bool,
) -> Vec<Change> {
    let mut done = Vec::new();
    let mut seen = HashSet::new();
    let wanted: Vec<&String> = wanted.iter().filter(|one| seen.insert(*one)).collect();
    let rank: HashMap<&str, usize> = wanted
        .iter()
        .enumerate()
        .map(|(at, video)| (video.as_str(), at))
        .collect();
    let mut standing: Vec<Entry> = Vec::new();
    for one in now {
        if known(&one.video) && !rank.contains_key(one.video.as_str()) {
            done.push(Change::Remove {
                entry: one.entry.clone(),
                video: one.video.clone(),
            });
        } else {
            standing.push(one.clone());
        }
    }
    // The first copy of a video stands for it; a second is left alone.
    let mut met = HashSet::new();
    let held: Vec<usize> = standing
        .iter()
        .filter_map(|one| rank.get(one.video.as_str()).copied())
        .filter(|rank| met.insert(*rank))
        .collect();
    let stays: HashSet<usize> = if order {
        longest_rising(&held).into_iter().collect()
    } else {
        held.iter().copied().collect()
    };
    let place =
        |standing: &[Entry], video: &str| standing.iter().position(|one| one.video == video);
    let mut last: Option<String> = None;
    for (at, video) in wanted.iter().enumerate() {
        if !stays.contains(&at) {
            let moved = place(&standing, video).map(|from| standing.remove(from));
            // After the one before it; before the first that stays, for the
            // ones ahead of it; at the end, with nothing to stand by.
            let to = last
                .as_deref()
                .and_then(|before| place(&standing, before))
                .map(|before| before + 1)
                .or_else(|| {
                    let next = wanted[at + 1..]
                        .iter()
                        .enumerate()
                        .find(|(on, _)| stays.contains(&(at + 1 + on)))?
                        .1;
                    place(&standing, next)
                })
                .unwrap_or(standing.len());
            match moved {
                Some(one) => {
                    done.push(Change::Move {
                        entry: one.entry.clone(),
                        video: one.video.clone(),
                        at: to,
                    });
                    standing.insert(to, one);
                }
                None => {
                    done.push(Change::Add {
                        video: (*video).clone(),
                        at: (to < standing.len()).then_some(to),
                    });
                    standing.insert(
                        to,
                        Entry {
                            video: (*video).clone(),
                            ..Entry::default()
                        },
                    );
                }
            }
        }
        last = Some((*video).clone());
    }
    done
}

/// The longest run of `ranks` that already rises: what need not be moved.
fn longest_rising(ranks: &[usize]) -> Vec<usize> {
    // The last of the best run of each length, and what came before each.
    let mut tails: Vec<usize> = Vec::new();
    let mut before: Vec<Option<usize>> = vec![None; ranks.len()];
    for (at, rank) in ranks.iter().enumerate() {
        let length = tails.partition_point(|tail| ranks[*tail] < *rank);
        before[at] = length.checked_sub(1).map(|shorter| tails[shorter]);
        if length == tails.len() {
            tails.push(at);
        } else {
            tails[length] = at;
        }
    }
    let mut run = Vec::new();
    let mut next = tails.last().copied();
    while let Some(at) = next {
        run.push(ranks[at]);
        next = before[at];
    }
    run.reverse();
    run
}

/// How one playlist is to stand, as kilna hands it.
struct Wanted {
    playlist: String,
    /// Its page there; none makes it.
    page: Option<String>,
    /// What it is called, for what is said of it.
    title: String,
    /// What to write there: the name and the text under it.
    words: Option<(String, String)>,
    /// The releases to hold, in their order.
    items: Option<Vec<String>>,
    order: bool,
}

impl Wanted {
    fn read(one: &Value) -> Option<Self> {
        let title = one["title"].as_str().unwrap_or_default().trim().to_owned();
        let page = one["url"].as_str().and_then(text::playlist_of_link);
        let words = one["description"]
            .as_str()
            .map(|description| (title.clone(), description.to_owned()));
        Some(Self {
            playlist: one["playlist"].as_str()?.to_owned(),
            page,
            title,
            words,
            items: one["items"].as_array().map(|items| {
                items
                    .iter()
                    .filter_map(|id| id.as_str().map(str::to_owned))
                    .collect()
            }),
            order: one["order"].as_bool().unwrap_or(false),
        })
    }
}

/// What stopped a run before all of it was done.
enum Cut {
    /// This playlist alone could not be brought there.
    Here(String),
    /// Nothing after it can be done either.
    Everywhere(Failure),
}

impl From<Failure> for Cut {
    fn from(failure: Failure) -> Self {
        match failure {
            Failure::Refused {
                reason, message, ..
            } => Self::Here(if message.is_empty() { reason } else { message }),
            other => Self::Everywhere(other),
        }
    }
}

/// `set_playlists`: each playlist handed is brought to stand as kilna says.
/// What was done before the day's quota or the network ran out is said and
/// kept; the rest is left for the next time.
pub fn set(
    call: &Invocation,
    folders: &Folders,
    ledger: &mut Ledger,
    world: &mut World,
    words: Words,
) -> Result<Outcome, Failure> {
    let videos = Videos::read(call);
    let wanted: Vec<Wanted> = call.subject["playlists"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Wanted::read)
        .collect();
    let mut session = signed_in(call, folders, words)?;
    let mut api = Api::new(&mut *world.transport, &mut session, ledger, world.pause);
    (world.tell)(Some(0.02), &words.checking());
    channel_of(&mut api, words)?;
    let mut listed = youtube::playlists(&mut api)?;

    let mut outcome = Outcome {
        prices: prices(),
        ..Outcome::default()
    };
    let mut made = 0;
    for (at, one) in wanted.iter().enumerate() {
        let from = 0.05 + 0.95 * at as f64 / wanted.len() as f64;
        let run = Run {
            videos: &videos,
            words,
            tell: &|share| {
                (world.tell)(
                    Some(from + share * 0.95 / wanted.len() as f64),
                    &words.setting_playlist(&one.title),
                );
            },
        };
        let cut = run.bring(&mut api, one, &mut listed, &mut outcome, &mut made);
        match cut {
            Ok(()) => {}
            Err(Cut::Here(why)) => outcome.left.push(left(&one.title, why)),
            Err(Cut::Everywhere(failure)) => {
                outcome.stop = failure.stop();
                // Nothing was done at all: the run failed, and says so whole.
                if made == 0 && outcome.playlists.is_empty() {
                    return Err(failure);
                }
                let why = words.failure(&failure);
                for rest in &wanted[at..] {
                    outcome.left.push(left(&rest.title, why.clone()));
                }
                break;
            }
        }
    }
    outcome.message = Some(words.playlists_set(outcome.playlists.len(), made));
    Ok(outcome)
}

fn left(title: &str, why: String) -> Left {
    Left {
        title: title.to_owned(),
        why,
        release: None,
        url: None,
    }
}

struct Run<'a> {
    videos: &'a Videos,
    words: Words,
    tell: &'a dyn Fn(f64),
}

impl Run<'_> {
    /// Bring one playlist there. How it stands after is said even when it was
    /// cut short: kilna goes on from that.
    fn bring(
        &self,
        api: &mut Api,
        one: &Wanted,
        listed: &mut Vec<Listed>,
        outcome: &mut Outcome,
        made: &mut usize,
    ) -> Result<(), Cut> {
        (self.tell)(0.0);
        let found = match &one.page {
            Some(page) => listed.iter().position(|there| there.id == *page),
            // Asked to make one the channel has by that name: it is that one.
            None => {
                let key = text::playlist_key(&one.title);
                listed
                    .iter()
                    .position(|there| text::playlist_key(&there.title) == key)
            }
        };
        let at = match found {
            Some(at) => at,
            None if one.page.is_some() => return Err(Cut::Here(self.words.playlist_gone())),
            None => {
                let description = one.words.as_ref().map_or("", |(_, text)| text.as_str());
                let id = youtube::make_playlist(api, &one.title, description)?;
                *made += 1;
                listed.push(Listed {
                    id,
                    title: one.title.clone(),
                    description: description.to_owned(),
                    ..Listed::default()
                });
                listed.len() - 1
            }
        };
        if let Some((title, description)) = &one.words {
            let there = &listed[at];
            if there.title != *title || there.description != *description {
                let there = Listed {
                    title: title.clone(),
                    description: description.clone(),
                    ..there.clone()
                };
                youtube::change_playlist(api, &there)?;
                *made += 1;
                listed[at] = there;
            }
        }
        let mut standing = None;
        let cut = match &one.items {
            None => Ok(()),
            Some(items) => {
                let mut now = if listed[at].count == 0 {
                    Vec::new()
                } else {
                    youtube::entries(api, &listed[at].id)?
                };
                let cut = self.fill(api, &listed[at].id, &mut now, items, one, outcome, made);
                listed[at].count = now.len() as u32;
                standing = Some(now.iter().map(|entry| self.videos.said(entry)).collect());
                cut
            }
        };
        outcome
            .playlists
            .push(said(&listed[at], Some(one.playlist.clone()), standing));
        cut
    }

    /// Make the changes one at a time, `now` kept as the playlist stands
    /// after each and the rest worked out anew from it: a video YouTube will
    /// not take is left out, and the others find their places without it.
    #[allow(clippy::too_many_arguments)]
    fn fill(
        &self,
        api: &mut Api,
        playlist: &str,
        now: &mut Vec<Entry>,
        items: &[String],
        one: &Wanted,
        outcome: &mut Outcome,
        made: &mut usize,
    ) -> Result<(), Cut> {
        let mut wanted: Vec<String> = items
            .iter()
            .filter_map(|release| self.videos.video.get(release))
            .map(|(video, _)| video.clone())
            .collect();
        let known = |video: &str| self.videos.release.contains_key(video);
        // YouTube keeps the playlist in an order of its own.
        let mut sorts_itself = false;
        let total = changes(now, &wanted, &known, one.order).len();
        let mut done = 0;
        while let Some(change) = changes(now, &wanted, &known, one.order && !sorts_itself)
            .into_iter()
            .next()
        {
            (self.tell)(f64::from(done.min(total as u32)) / total.max(1) as f64);
            match change {
                Change::Remove { entry, .. } => {
                    youtube::take_out(api, &entry)?;
                    now.retain(|one| one.entry != entry);
                }
                Change::Add { video, at } => {
                    let at = at.filter(|_| !sorts_itself);
                    match youtube::put_in(api, playlist, &video, at) {
                        Ok(entry) => {
                            let title = self.title_of(&video);
                            let entry = Entry {
                                entry,
                                video,
                                title,
                            };
                            now.insert(at.unwrap_or(now.len()), entry);
                        }
                        Err(failure) if at.is_some() && keeps_its_order(&failure) => {
                            sorts_itself = true;
                            continue;
                        }
                        Err(failure) => match Cut::from(failure) {
                            Cut::Here(why) => {
                                outcome.left.push(Left {
                                    release: self.videos.release.get(&video).cloned(),
                                    ..left(
                                        &self.title_of(&video),
                                        self.words.not_put_in(&one.title, &why),
                                    )
                                });
                                wanted.retain(|one| *one != video);
                                continue;
                            }
                            cut => return Err(cut),
                        },
                    }
                }
                Change::Move { entry, video, at } => {
                    match youtube::shift(api, playlist, &entry, &video, at) {
                        Err(failure) if keeps_its_order(&failure) => {
                            sorts_itself = true;
                            continue;
                        }
                        other => other?,
                    }
                    if let Some(from) = now.iter().position(|one| one.entry == entry) {
                        let moved = now.remove(from);
                        now.insert(at, moved);
                    }
                }
            }
            done += 1;
            *made += 1;
        }
        if sorts_itself && one.order {
            outcome
                .left
                .push(left(&one.title, self.words.playlist_sorts_itself()));
        }
        Ok(())
    }

    fn title_of(&self, video: &str) -> String {
        self.videos
            .release
            .get(video)
            .and_then(|release| self.videos.video.get(release))
            .map(|(_, title)| title.clone())
            .unwrap_or_default()
    }
}

/// YouTube keeps this playlist in an order of its own, by date or by views:
/// nothing can be given a place in it until that is turned off in Studio.
pub fn keeps_its_order(failure: &Failure) -> bool {
    matches!(failure, Failure::Refused { reason, .. } if reason == "manualSortRequired")
}

#[cfg(test)]
mod tests;
